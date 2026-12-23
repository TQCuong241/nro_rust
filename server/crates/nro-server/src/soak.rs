use crate::AppConfig;
use nro_data::{DataError, GameCatalog};
use nro_domain::{CombatStats, MapId, PlayerId, Position, ZoneId};
use nro_world::{
    TickMetrics, World, WorldCommand, WorldError, WorldHandle, WorldPlayer, spawn_world,
};
use std::{
    fmt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SoakReport {
    pub clients: usize,
    pub operations: u64,
    pub errors: u64,
    pub elapsed: Duration,
    pub operations_per_second: u64,
    pub latency_p50: Duration,
    pub latency_p95: Duration,
    pub latency_p99: Duration,
    pub latency_max: Duration,
    pub tick_metrics: TickMetrics,
}

impl SoakReport {
    #[must_use]
    pub const fn passed(&self) -> bool {
        self.errors == 0 && self.tick_metrics.dropped_update_batches == 0
    }
}

pub fn run_soak(
    config: &AppConfig,
    clients: usize,
    operations_per_client: usize,
) -> Result<SoakReport, SoakError> {
    if clients == 0 || operations_per_client == 0 {
        return Err(SoakError::InvalidWorkload);
    }
    let operations = clients
        .checked_mul(operations_per_client)
        .ok_or(SoakError::WorkloadTooLarge)?;
    if operations > 10_000_000 {
        return Err(SoakError::WorkloadTooLarge);
    }

    let catalog = GameCatalog::from_nosql_dir(&config.data_directory)?;
    let assignments = build_assignments(&catalog, clients)?;
    let world = World::from_catalog(&catalog)?;
    let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let mut worker = spawn_world(
        world,
        Arc::clone(&running),
        config.world_tick,
        config.world_queue_capacity,
    )?;
    let updates = worker
        .take_updates()
        .expect("new world worker owns update receiver");
    let update_drain = thread::spawn(move || while updates.recv().is_ok() {});
    let handle = worker.handle();

    for (index, &(map_id, zone_id)) in assignments.iter().enumerate() {
        handle.execute(WorldCommand::Join {
            player: synthetic_player(player_id(index)?),
            map_id,
            preferred_zone: Some(zone_id),
        })?;
    }

    let measurements = run_movement_load(&handle, clients, operations_per_client, operations)?;

    for index in 0..clients {
        handle.execute(WorldCommand::Leave {
            player_id: player_id(index)?,
        })?;
    }
    running.store(false, Ordering::Release);
    let tick_metrics = worker.join()?;
    update_drain
        .join()
        .map_err(|_| SoakError::WorkerPanic("update drain"))?;

    let LoadMeasurements {
        elapsed,
        errors,
        mut latencies,
    } = measurements;
    latencies.sort_unstable();
    let completed = u64::try_from(latencies.len()).unwrap_or(u64::MAX);
    let operations_per_second = if elapsed.is_zero() {
        completed
    } else {
        let rate = u128::from(completed).saturating_mul(1_000_000_000) / elapsed.as_nanos().max(1);
        u64::try_from(rate).unwrap_or(u64::MAX)
    };

    Ok(SoakReport {
        clients,
        operations: completed,
        errors,
        elapsed,
        operations_per_second,
        latency_p50: percentile(&latencies, 50),
        latency_p95: percentile(&latencies, 95),
        latency_p99: percentile(&latencies, 99),
        latency_max: latencies.last().copied().unwrap_or_default(),
        tick_metrics,
    })
}

struct LoadMeasurements {
    elapsed: Duration,
    errors: u64,
    latencies: Vec<Duration>,
}

fn run_movement_load(
    handle: &WorldHandle,
    clients: usize,
    operations_per_client: usize,
    operations: usize,
) -> Result<LoadMeasurements, SoakError> {
    let next_client = Arc::new(AtomicUsize::new(0));
    let errors = Arc::new(AtomicU64::new(0));
    let latencies = Arc::new(Mutex::new(Vec::with_capacity(operations)));
    let thread_count = thread::available_parallelism()
        .map_or(1, usize::from)
        .saturating_mul(2)
        .min(clients);
    let started = Instant::now();
    let mut load_threads = Vec::with_capacity(thread_count);

    for _ in 0..thread_count {
        let handle = handle.clone();
        let next_client = Arc::clone(&next_client);
        let errors = Arc::clone(&errors);
        let latencies = Arc::clone(&latencies);
        load_threads.push(thread::spawn(move || {
            loop {
                let client = next_client.fetch_add(1, Ordering::AcqRel);
                if client >= clients {
                    break;
                }
                let Ok(id) = player_id(client) else {
                    errors.fetch_add(1, Ordering::AcqRel);
                    continue;
                };
                let mut local_latencies = Vec::with_capacity(operations_per_client);
                for operation in 0..operations_per_client {
                    let command_started = Instant::now();
                    if handle
                        .execute(WorldCommand::Move {
                            player_id: id,
                            position: synthetic_position(client, operation),
                        })
                        .is_err()
                    {
                        errors.fetch_add(1, Ordering::AcqRel);
                    }
                    local_latencies.push(command_started.elapsed());
                }
                latencies
                    .lock()
                    .expect("soak latency registry poisoned")
                    .extend(local_latencies);
            }
        }));
    }
    for load_thread in load_threads {
        load_thread
            .join()
            .map_err(|_| SoakError::WorkerPanic("load client"))?;
    }
    let latencies = Arc::try_unwrap(latencies)
        .map_err(|_| SoakError::WorkerPanic("latency ownership"))?
        .into_inner()
        .map_err(|_| SoakError::WorkerPanic("latency registry"))?;
    Ok(LoadMeasurements {
        elapsed: started.elapsed(),
        errors: errors.load(Ordering::Acquire),
        latencies,
    })
}

fn build_assignments(
    catalog: &GameCatalog,
    clients: usize,
) -> Result<Vec<(MapId, ZoneId)>, SoakError> {
    let mut maps: Vec<_> = catalog.maps.values().collect();
    maps.sort_unstable_by_key(|map| map.id);
    let mut assignments = Vec::with_capacity(clients);
    for map in maps {
        let Ok(capacity) = usize::try_from(map.max_players_per_zone) else {
            continue;
        };
        for zone in 0..map.zones {
            for _ in 0..capacity {
                assignments.push((map.id, ZoneId(zone)));
                if assignments.len() == clients {
                    return Ok(assignments);
                }
            }
        }
    }
    Err(SoakError::InsufficientWorldCapacity {
        requested: clients,
        available: assignments.len(),
    })
}

fn synthetic_player(id: PlayerId) -> WorldPlayer {
    WorldPlayer::new(
        id,
        Position { x: 100, y: 384 },
        CombatStats {
            hp: 1_000,
            max_hp: 1_000,
            mp: 1_000,
            max_mp: 1_000,
            attack: 100,
            defense: 0,
            critical_percent: 0,
        },
    )
}

fn player_id(index: usize) -> Result<PlayerId, SoakError> {
    let value = i64::try_from(index)
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or(SoakError::WorkloadTooLarge)?;
    Ok(PlayerId(value))
}

fn synthetic_position(client: usize, operation: usize) -> Position {
    let x = (client.wrapping_mul(31) ^ operation.wrapping_mul(17)) % 1_600;
    let y = 120 + (client.wrapping_mul(13) ^ operation.wrapping_mul(7)) % 360;
    Position {
        x: i16::try_from(x).unwrap_or_default(),
        y: i16::try_from(y).unwrap_or_default(),
    }
}

fn percentile(values: &[Duration], percentile: usize) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let index = values
        .len()
        .saturating_mul(percentile)
        .div_ceil(100)
        .saturating_sub(1)
        .min(values.len() - 1);
    values[index]
}

#[derive(Debug)]
pub enum SoakError {
    InvalidWorkload,
    WorkloadTooLarge,
    InsufficientWorldCapacity { requested: usize, available: usize },
    Data(DataError),
    World(WorldError),
    Io(std::io::Error),
    WorkerPanic(&'static str),
}

impl fmt::Display for SoakError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWorkload => {
                formatter.write_str("soak clients and operations must be positive")
            }
            Self::WorkloadTooLarge => formatter.write_str("soak workload is too large"),
            Self::InsufficientWorldCapacity {
                requested,
                available,
            } => write!(
                formatter,
                "soak requested {requested} clients but world capacity is {available}"
            ),
            Self::Data(error) => error.fmt(formatter),
            Self::World(error) => error.fmt(formatter),
            Self::Io(error) => error.fmt(formatter),
            Self::WorkerPanic(worker) => write!(formatter, "soak {worker} worker panicked"),
        }
    }
}

impl std::error::Error for SoakError {}

impl From<DataError> for SoakError {
    fn from(error: DataError) -> Self {
        Self::Data(error)
    }
}

impl From<WorldError> for SoakError {
    fn from(error: WorldError) -> Self {
        Self::World(error)
    }
}

impl From<std::io::Error> for SoakError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_soak_has_no_command_or_update_loss() {
        let mut config = AppConfig::from_env().unwrap();
        let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        config.data_directory = workspace.join("data");
        config.world_tick = Duration::from_millis(2);
        let report = run_soak(&config, 8, 25).unwrap();
        assert!(report.passed());
        assert_eq!(report.operations, 200);
        assert_eq!(report.errors, 0);
        assert_eq!(report.tick_metrics.commands, 216);
    }
}
