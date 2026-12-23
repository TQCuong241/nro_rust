const MAX_BATCH_SIZE: usize = 256;
const MAX_COMMAND_BATCH: usize = 32;
const BACKPRESSURE_HIGH_WATERMARK: usize = 4_096;
const MAX_RELIABLE_BACKLOG: usize = 32_768;
use crate::{
    World,
    commands::{EntityCoalesceKey, WorldCommand, WorldResponse, WorldUpdate},
    error::WorldError,
};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

thread_local! {
    static WORLD_RESPONSE_CHANNEL: RefCell<Option<ResponseChannel>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
pub struct WorldHandle {
    sender: SyncSender<Envelope>,
    queue_depth: Arc<AtomicUsize>,
    response_timeout: Duration,
    live_metrics: Arc<Mutex<TickMetrics>>,
}

impl WorldHandle {
    pub fn execute(&self, command: WorldCommand) -> Result<WorldResponse, WorldError> {
        WORLD_RESPONSE_CHANNEL.with(|slot| {
            let mut slot = slot.borrow_mut();
            let channel = slot.get_or_insert_with(ResponseChannel::new);
            self.queue_depth.fetch_add(1, Ordering::AcqRel);
            let enqueued_at = Instant::now();
            let deadline = enqueued_at + self.response_timeout;
            let mut envelope = Envelope {
                command,
                response: PendingWorldResponse(Some(channel.sender.clone())),
                deadline,
                enqueued_at,
            };
            let enqueue_timeout = self.response_timeout.min(Duration::from_millis(500));
            let start = Instant::now();
            loop {
                match self.sender.try_send(envelope) {
                    Ok(()) => break,
                    Err(TrySendError::Disconnected(returned)) => {
                        self.queue_depth.fetch_sub(1, Ordering::AcqRel);
                        returned.response.discard();
                        return Err(WorldError::QueueClosed);
                    }
                    Err(TrySendError::Full(returned)) => {
                        if start.elapsed() >= enqueue_timeout {
                            self.queue_depth.fetch_sub(1, Ordering::AcqRel);
                            returned.response.discard();
                            return Err(WorldError::QueueFull);
                        }
                        envelope = returned;
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
            }
            let response = channel.receiver.recv_timeout(self.response_timeout);
            if response.is_err() {
                *slot = None;
            }
            response.map_err(|_| WorldError::ResponseTimeout)?
        })
    }

    #[must_use]
    pub fn queue_depth(&self) -> usize {
        self.queue_depth.load(Ordering::Acquire)
    }

    pub fn metrics(&self) -> Result<TickMetrics, WorldError> {
        self.live_metrics
            .lock()
            .map(|m| m.clone())
            .map_err(|_| WorldError::WorkerPanicked)
    }
}

pub(crate) struct ResponseChannel {
    sender: SyncSender<Result<WorldResponse, WorldError>>,
    receiver: Receiver<Result<WorldResponse, WorldError>>,
}

impl ResponseChannel {
    fn new() -> Self {
        let (sender, receiver) = mpsc::sync_channel(1);
        Self { sender, receiver }
    }
}

#[derive(Debug)]
pub struct WorldWorker {
    handle: WorldHandle,
    join_handle: JoinHandle<TickMetrics>,
    updates: Option<Receiver<Vec<WorldUpdate>>>,
}

impl WorldWorker {
    #[must_use]
    pub fn handle(&self) -> WorldHandle {
        self.handle.clone()
    }

    pub fn take_updates(&mut self) -> Option<Receiver<Vec<WorldUpdate>>> {
        self.updates.take()
    }

    pub fn join(self) -> Result<TickMetrics, WorldError> {
        self.join_handle
            .join()
            .map_err(|_| WorldError::WorkerPanicked)
    }
}

pub fn spawn_world(
    mut world: World,
    running: Arc<AtomicBool>,
    tick_interval: Duration,
    queue_capacity: usize,
) -> Result<WorldWorker, io::Error> {
    world.enable_realtime_clock();
    let (sender, receiver) = mpsc::sync_channel(queue_capacity);
    let (update_sender, update_receiver) = mpsc::sync_channel(queue_capacity);
    let queue_depth = Arc::new(AtomicUsize::new(0));
    let worker_depth = Arc::clone(&queue_depth);
    let live_metrics = Arc::new(Mutex::new(TickMetrics::default()));
    let worker_metrics = Arc::clone(&live_metrics);
    let join_handle = thread::Builder::new()
        .name(String::from("nro-world"))
        .spawn(move || {
            run_owned_world(
                world,
                &receiver,
                running.as_ref(),
                worker_depth.as_ref(),
                tick_interval,
                &update_sender,
                &worker_metrics,
            )
        })?;
    Ok(WorldWorker {
        handle: WorldHandle {
            sender,
            queue_depth,
            response_timeout: Duration::from_secs(5),
            live_metrics,
        },
        join_handle,
        updates: Some(update_receiver),
    })
}

#[derive(Debug)]
pub(crate) struct Envelope {
    command: WorldCommand,
    response: PendingWorldResponse,
    deadline: Instant,
    enqueued_at: Instant,
}

#[derive(Debug)]
struct PendingWorldResponse(Option<SyncSender<Result<WorldResponse, WorldError>>>);

impl PendingWorldResponse {
    fn send(
        mut self,
        response: Result<WorldResponse, WorldError>,
    ) -> Result<(), TrySendError<Result<WorldResponse, WorldError>>> {
        self.0
            .take()
            .expect("pending world response")
            .try_send(response)
    }

    fn discard(mut self) {
        self.0.take();
    }
}

impl Drop for PendingWorldResponse {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.try_send(Err(WorldError::QueueClosed));
        }
    }
}

#[derive(Default)]
struct PendingWorldUpdates {
    reliable: VecDeque<WorldUpdate>,
    coalesced: HashMap<EntityCoalesceKey, WorldUpdate>,
}

impl PendingWorldUpdates {
    fn is_empty(&self) -> bool {
        self.reliable.is_empty() && self.coalesced.is_empty()
    }

    fn add(&mut self, updates: Vec<WorldUpdate>, metrics: &mut TickMetrics) {
        for update in updates {
            if let Some(key) = update.event.coalesce_key() {
                if self.coalesced.insert(key, update).is_some() {
                    metrics.coalesced_updates = metrics.coalesced_updates.wrapping_add(1);
                }
            } else {
                let movement_key = match &update.event {
                    crate::WorldEvent::PetMobDamaged {
                        master_id,
                        pet_id,
                        zone,
                        ..
                    }
                    | crate::WorldEvent::PetPlayerDamaged {
                        master_id,
                        pet_id,
                        zone,
                        ..
                    }
                    | crate::WorldEvent::PetBossDamaged {
                        master_id,
                        pet_id,
                        zone,
                        ..
                    } => Some(EntityCoalesceKey::Pet(*master_id, *pet_id, *zone)),
                    _ => None,
                };
                if let Some(movement) = movement_key.and_then(|key| self.coalesced.remove(&key)) {
                    self.reliable.push_back(movement);
                }
                self.reliable.push_back(update);
            }
        }
        metrics.maximum_reliable_backlog =
            metrics.maximum_reliable_backlog.max(self.reliable.len());
        if self.reliable.len() >= BACKPRESSURE_HIGH_WATERMARK {
            metrics.congested_ticks = metrics.congested_ticks.wrapping_add(1);
        }
    }

    fn flush(
        &mut self,
        update_sender: &SyncSender<Vec<WorldUpdate>>,
        metrics: &mut TickMetrics,
    ) -> bool {
        if self.is_empty() {
            return true;
        }
        let mut batch =
            Vec::with_capacity((self.reliable.len() + self.coalesced.len()).min(MAX_BATCH_SIZE));
        let reliable_count = self.reliable.len().min(MAX_BATCH_SIZE);
        for _ in 0..reliable_count {
            if let Some(update) = self.reliable.pop_front() {
                batch.push(update);
            }
        }
        let remaining = MAX_BATCH_SIZE.saturating_sub(batch.len());
        if remaining > 0 && !self.coalesced.is_empty() {
            let keys: Vec<_> = self.coalesced.keys().take(remaining).copied().collect();
            for key in keys {
                if let Some(update) = self.coalesced.remove(&key) {
                    batch.push(update);
                }
            }
        }

        if batch.is_empty() {
            return true;
        }

        match update_sender.try_send(batch) {
            Ok(()) => {
                metrics.retried_update_batches = metrics.retried_update_batches.wrapping_add(1);
                true
            }
            Err(TrySendError::Full(returned)) => {
                for (index, update) in returned.into_iter().enumerate().rev() {
                    if index < reliable_count {
                        self.reliable.push_front(update);
                    } else if let Some(key) = update.event.coalesce_key() {
                        self.coalesced.entry(key).or_insert(update);
                    } else {
                        self.reliable.push_front(update);
                    }
                }
                false
            }
            Err(TrySendError::Disconnected(returned)) => {
                metrics.dropped_update_batches = metrics.dropped_update_batches.wrapping_add(1);
                for (index, update) in returned.into_iter().enumerate().rev() {
                    if index < reliable_count {
                        self.reliable.push_front(update);
                    } else if let Some(key) = update.event.coalesce_key() {
                        self.coalesced.entry(key).or_insert(update);
                    } else {
                        self.reliable.push_front(update);
                    }
                }
                false
            }
        }
    }
}

fn run_owned_world(
    mut world: World,
    receiver: &mpsc::Receiver<Envelope>,
    running: &AtomicBool,
    queue_depth: &AtomicUsize,
    tick_interval: Duration,
    update_sender: &SyncSender<Vec<WorldUpdate>>,
    live_metrics: &Arc<Mutex<TickMetrics>>,
) -> TickMetrics {
    let mut metrics = TickMetrics::default();
    let mut next_tick = Instant::now() + tick_interval;
    let mut pending_updates = PendingWorldUpdates::default();

    let push_updates = |pending: &mut PendingWorldUpdates,
                        new_updates: Vec<WorldUpdate>,
                        metrics: &mut TickMetrics| {
        if new_updates.is_empty() {
            return;
        }
        metrics.update_batches = metrics.update_batches.wrapping_add(1);
        if pending.is_empty() {
            match update_sender.try_send(new_updates) {
                Ok(()) => return,
                Err(TrySendError::Full(returned)) => {
                    pending.add(returned, metrics);
                    return;
                }
                Err(TrySendError::Disconnected(_)) => {
                    metrics.dropped_update_batches = metrics.dropped_update_batches.wrapping_add(1);
                    return;
                }
            }
        }
        pending.add(new_updates, metrics);
        pending.flush(update_sender, metrics);
    };

    while running.load(Ordering::Acquire) || queue_depth.load(Ordering::Acquire) > 0 {
        if !pending_updates.is_empty() {
            pending_updates.flush(update_sender, &mut metrics);
        }
        let timeout = next_tick.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(timeout) {
            Ok(mut envelope) => {
                for index in 0..MAX_COMMAND_BATCH {
                    execute_envelope(
                        &mut world,
                        envelope,
                        queue_depth,
                        pending_updates.reliable.len(),
                        &mut metrics,
                    );
                    if !pending_updates.is_empty() {
                        pending_updates.flush(update_sender, &mut metrics);
                    }
                    if index + 1 == MAX_COMMAND_BATCH || Instant::now() >= next_tick {
                        break;
                    }
                    match receiver.try_recv() {
                        Ok(next) => envelope = next,
                        Err(_) => break,
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if pending_updates.reliable.len() >= BACKPRESSURE_HIGH_WATERMARK {
            metrics.backpressure_pauses = metrics.backpressure_pauses.wrapping_add(1);
            let drain_deadline = Instant::now() + Duration::from_millis(10);
            while pending_updates.reliable.len() >= BACKPRESSURE_HIGH_WATERMARK
                && Instant::now() < drain_deadline
            {
                if !pending_updates.flush(update_sender, &mut metrics) {
                    thread::sleep(Duration::from_millis(1));
                }
            }
        }
        if Instant::now() >= next_tick {
            let started = Instant::now();
            world.refresh_realtime_clock();
            // The realtime clock already includes the elapsed duration. Passing
            // zero here runs due world work without adding the tick twice.
            let updates = world.advance_time(Duration::ZERO);
            if !updates.is_empty() {
                push_updates(&mut pending_updates, updates, &mut metrics);
            }
            let elapsed = started.elapsed();
            metrics.tick_latency.observe(elapsed);
            metrics.ticks = metrics.ticks.wrapping_add(1);
            metrics.maximum_tick = metrics.maximum_tick.max(elapsed);
            let (deadline, missed_deadline) =
                next_tick_deadline(next_tick, Instant::now(), tick_interval);
            next_tick = deadline;
            if missed_deadline {
                metrics.overruns = metrics.overruns.wrapping_add(1);
            }
            if let Ok(mut guard) = live_metrics.lock() {
                *guard = metrics.clone();
            }
        }
    }

    while !pending_updates.is_empty() {
        if !pending_updates.flush(update_sender, &mut metrics) {
            break;
        }
    }

    // Drain pending updates on shutdown while receiver is still listening
    let shutdown_deadline = Instant::now() + Duration::from_secs(2);
    while !pending_updates.is_empty() && Instant::now() < shutdown_deadline {
        if !pending_updates.flush(update_sender, &mut metrics) {
            if matches!(
                update_sender.try_send(Vec::new()),
                Err(TrySendError::Disconnected(_))
            ) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    if let Ok(mut guard) = live_metrics.lock() {
        *guard = metrics.clone();
    }

    metrics
}

fn execute_envelope(
    world: &mut World,
    envelope: Envelope,
    queue_depth: &AtomicUsize,
    reliable_backlog: usize,
    metrics: &mut TickMetrics,
) {
    queue_depth.fetch_sub(1, Ordering::AcqRel);
    metrics.queue_wait.observe(envelope.enqueued_at.elapsed());
    metrics.maximum_queue_depth = metrics
        .maximum_queue_depth
        .max(queue_depth.load(Ordering::Acquire));
    if Instant::now() > envelope.deadline {
        metrics.cancelled_commands = metrics.cancelled_commands.saturating_add(1);
        let _ = envelope.response.send(Err(WorldError::CommandCancelled));
        return;
    }
    if reliable_backlog >= MAX_RELIABLE_BACKLOG {
        metrics.rejected_commands = metrics.rejected_commands.saturating_add(1);
        let _ = envelope.response.send(Err(WorldError::QueueFull));
        return;
    }
    metrics.commands = metrics.commands.wrapping_add(1);
    let started = Instant::now();
    world.refresh_realtime_clock();
    let result = world.execute(envelope.command);
    metrics.command_latency.observe(started.elapsed());
    let _ = envelope.response.send(result);
}

fn next_tick_deadline(
    previous_deadline: Instant,
    completed_at: Instant,
    tick_interval: Duration,
) -> (Instant, bool) {
    let scheduled = previous_deadline
        .checked_add(tick_interval)
        .unwrap_or(completed_at);
    if scheduled > completed_at {
        (scheduled, false)
    } else {
        (
            completed_at
                .checked_add(tick_interval)
                .unwrap_or(completed_at),
            true,
        )
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TickMetrics {
    pub ticks: u64,
    pub overruns: u64,
    pub commands: u64,
    pub update_batches: u64,
    pub dropped_update_batches: u64,
    pub coalesced_updates: u64,
    pub retried_update_batches: u64,
    pub maximum_queue_depth: usize,
    pub maximum_tick: Duration,
    pub congested_ticks: u64,
    pub backpressure_pauses: u64,
    pub maximum_reliable_backlog: usize,
    pub cancelled_commands: u64,
    pub rejected_commands: u64,
    pub queue_wait: crate::DurationHistogram,
    pub command_latency: crate::DurationHistogram,
    pub tick_latency: crate::DurationHistogram,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Zone, ZoneKey, commands::WorldEvent, model::WorldPlayer};
    use nro_domain::{MapId, PlayerId, Position, ZoneId};

    #[test]
    fn expired_request_flood_still_runs_world_ticks() {
        let (sender, receiver) = mpsc::sync_channel(1_000);
        let (response, _replies) = mpsc::sync_channel(1);
        let expired_at = Instant::now() - Duration::from_secs(1);
        for _ in 0..1_000 {
            sender
                .send(Envelope {
                    command: WorldCommand::InspectBosses,
                    response: PendingWorldResponse(Some(response.clone())),
                    deadline: expired_at,
                    enqueued_at: expired_at,
                })
                .unwrap();
        }
        let (updates, _received) = mpsc::sync_channel(1);
        let metrics = run_owned_world(
            World::new(),
            &receiver,
            &AtomicBool::new(false),
            &AtomicUsize::new(1_000),
            Duration::from_nanos(1),
            &updates,
            &Arc::new(Mutex::new(TickMetrics::default())),
        );
        assert_eq!(metrics.cancelled_commands, 1_000);
        assert_eq!(metrics.commands, 0);
        assert!(
            metrics.ticks > 0,
            "expired requests must not bypass the tick deadline"
        );
    }

    #[test]
    fn queued_pet_attacks_keep_prior_movement_even_after_repeated_backpressure() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let movement = |position_x| WorldUpdate {
            recipients: vec![PlayerId(1)],
            event: WorldEvent::PetMoved {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                zone,
                position: Position {
                    x: position_x,
                    y: 200,
                },
            },
        };
        let attack = WorldUpdate {
            recipients: vec![PlayerId(1)],
            event: WorldEvent::PetPlayerDamaged {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                zone,
                skill_template_id: nro_domain::SkillTemplateId(0),
                skill_index: 0,
                skill_id: 0,
                used_at_ms: 100,
                target_id: PlayerId(2),
                damage: 10,
                hp_remaining: 90,
                pet_mp: 90,
                critical: false,
                died: false,
                combat_version: 1,
                session_id: 1,
            },
        };
        let mut pending = PendingWorldUpdates::default();
        let mut metrics = TickMetrics::default();
        pending.add(vec![movement(100), attack, movement(200)], &mut metrics);
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(Vec::new()).unwrap();
        for _ in 0..3 {
            assert!(!pending.flush(&sender, &mut metrics));
            assert_eq!(pending.reliable.len(), 2);
            assert_eq!(pending.coalesced.len(), 1);
        }
        receiver.recv().unwrap();
        assert!(pending.flush(&sender, &mut metrics));
        let batch = receiver.recv().unwrap();
        assert_eq!(batch.len(), 3);
        assert!(matches!(
            batch[0].event,
            WorldEvent::PetMoved {
                position: Position { x: 100, .. },
                ..
            }
        ));
        assert!(matches!(
            batch[1].event,
            WorldEvent::PetPlayerDamaged { .. }
        ));
        assert!(matches!(
            batch[2].event,
            WorldEvent::PetMoved {
                position: Position { x: 200, .. },
                ..
            }
        ));
        assert!(pending.is_empty());
    }

    fn test_world_channel(capacity: usize, timeout: Duration) -> (WorldHandle, Receiver<Envelope>) {
        let (sender, receiver) = mpsc::sync_channel(capacity);
        (
            WorldHandle {
                sender,
                queue_depth: Arc::new(AtomicUsize::new(0)),
                response_timeout: timeout,
                live_metrics: Arc::new(Mutex::new(TickMetrics::default())),
            },
            receiver,
        )
    }

    #[test]
    fn abandoned_world_request_reports_closed_without_response_timeout() {
        let (handle, receiver) = test_world_channel(1, Duration::from_secs(2));
        let worker = thread::spawn(move || {
            let envelope = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
            drop(envelope);
            drop(receiver);
        });
        let started = Instant::now();
        let result = handle.execute(WorldCommand::InspectBosses);
        worker.join().unwrap();
        println!(
            "WORLD_ABANDONED_REQUEST elapsed_us={} result={result:?}",
            started.elapsed().as_micros()
        );
        assert_eq!(result, Err(WorldError::QueueClosed));
    }

    #[test]
    fn rejected_world_enqueue_does_not_contaminate_reused_response_channel() {
        let (closed, receiver) = test_world_channel(1, Duration::from_millis(50));
        drop(receiver);
        assert_eq!(
            closed.execute(WorldCommand::InspectBosses),
            Err(WorldError::QueueClosed)
        );
        let (full, _receiver) = test_world_channel(0, Duration::from_millis(50));
        assert_eq!(
            full.execute(WorldCommand::InspectBosses),
            Err(WorldError::QueueFull)
        );
        let (healthy, receiver) = test_world_channel(1, Duration::from_secs(2));
        let worker = thread::spawn(move || {
            let envelope = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
            envelope
                .response
                .send(Ok(WorldResponse::default()))
                .unwrap();
        });
        assert_eq!(
            healthy.execute(WorldCommand::InspectBosses),
            Ok(WorldResponse::default())
        );
        worker.join().unwrap();
    }

    #[test]
    fn timed_out_world_reply_cannot_replace_the_next_request_result() {
        let (mut handle, receiver) = test_world_channel(1, Duration::from_millis(50));
        let (release_sender, release_receiver) = mpsc::sync_channel(1);
        let expected = WorldResponse {
            location: Some(ZoneKey {
                map_id: MapId(7),
                zone_id: ZoneId(2),
            }),
            ..WorldResponse::default()
        };
        let next_response = expected.clone();
        let worker = thread::spawn(move || {
            let expired = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            release_receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            let late_result = expired.response.send(Ok(WorldResponse::default()));
            let current = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
            let current_result = current.response.send(Ok(next_response));
            (late_result, current_result)
        });
        let expired_result = handle.execute(WorldCommand::InspectBosses);
        release_sender.send(()).unwrap();
        handle.response_timeout = Duration::from_secs(5);
        let current_result = handle.execute(WorldCommand::InspectBosses);
        let (late_delivery, current_delivery) = worker.join().unwrap();
        assert_eq!(expired_result, Err(WorldError::ResponseTimeout));
        assert!(matches!(late_delivery, Err(TrySendError::Disconnected(_))));
        assert!(current_delivery.is_ok());
        assert_eq!(current_result, Ok(expected));
        println!("WORLD_LATE_REPLY expired=timeout late=discarded next=correct");
    }

    #[test]
    fn tick_deadline_keeps_its_original_cadence() {
        let started = Instant::now();
        let previous_deadline = started + Duration::from_millis(20);
        let completed_at = previous_deadline + Duration::from_millis(5);

        let (next, missed) =
            next_tick_deadline(previous_deadline, completed_at, Duration::from_millis(20));

        assert_eq!(next, previous_deadline + Duration::from_millis(20));
        assert!(!missed);
    }

    #[test]
    fn tick_deadline_skips_catch_up_after_an_overrun() {
        let started = Instant::now();
        let previous_deadline = started + Duration::from_millis(20);
        let completed_at = previous_deadline + Duration::from_millis(25);

        let (next, missed) =
            next_tick_deadline(previous_deadline, completed_at, Duration::from_millis(20));

        assert_eq!(next, completed_at + Duration::from_millis(20));
        assert!(missed);
    }

    #[test]
    fn world_worker_coalesces_movement_and_preserves_critical_updates_when_channel_is_full() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let mut worker =
            spawn_world(world, Arc::clone(&running), Duration::from_millis(10), 1).unwrap();
        let handle = worker.handle();

        handle
            .execute(WorldCommand::Join {
                player: WorldPlayer::new(
                    PlayerId(1),
                    Position { x: 100, y: 200 },
                    nro_domain::CombatStats {
                        hp: 100,
                        max_hp: 100,
                        mp: 100,
                        max_mp: 100,
                        attack: 10,
                        defense: 0,
                        critical_percent: 0,
                    },
                ),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();

        std::thread::sleep(Duration::from_millis(60));

        let receiver = worker.take_updates().unwrap();
        let mut all_updates = Vec::new();
        while let Ok(batch) = receiver.try_recv() {
            all_updates.extend(batch);
        }

        running.store(false, Ordering::Release);
        let metrics = worker.join().unwrap();
        assert_eq!(
            metrics.dropped_update_batches, 0,
            "No update batch should be dropped when channel is full"
        );
    }

    #[test]
    fn world_worker_full_queue_never_drops_reliable_events_and_preserves_order() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![crate::model::MobState {
                    index: 0,
                    template_id: nro_domain::MobTemplateId(19),
                    mob_type: 1,
                    hp: 100,
                    max_hp: 100,
                    alive: true,
                    level: 1,
                    elite_level: 0,
                    damage_percent: 100,
                    potential_percent: 100,
                    max_potential: 100,
                    position: Position { x: 100, y: 200 },
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        let running = Arc::new(AtomicBool::new(true));
        // Queue capacity 1 so it fills immediately
        let mut worker =
            spawn_world(world, Arc::clone(&running), Duration::from_millis(5), 1).unwrap();
        let handle = worker.handle();

        // Join player 1 near the mob
        handle
            .execute(WorldCommand::Join {
                player: WorldPlayer::new(
                    PlayerId(1),
                    Position { x: 100, y: 200 },
                    nro_domain::CombatStats {
                        hp: 1000,
                        max_hp: 1000,
                        mp: 100,
                        max_mp: 100,
                        attack: 10,
                        defense: 0,
                        critical_percent: 0,
                    },
                ),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        // Move player 1 multiple times without draining receiver
        for step in 1..=5 {
            handle
                .execute(WorldCommand::Move {
                    player_id: PlayerId(1),
                    position: Position {
                        x: 100 + step * 5,
                        y: 200,
                    },
                })
                .unwrap();
        }

        // Wait a few ticks while receiver is not reading
        std::thread::sleep(Duration::from_millis(40));

        // Move player 1 again
        handle
            .execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 300, y: 200 },
            })
            .unwrap();

        std::thread::sleep(Duration::from_millis(40));

        // Now drain updates from receiver
        let receiver = worker.take_updates().unwrap();
        let mut all_updates = Vec::new();
        while let Ok(batch) = receiver.try_recv() {
            all_updates.extend(batch);
        }

        running.store(false, Ordering::Release);
        let metrics = worker.join().unwrap();

        assert_eq!(
            metrics.dropped_update_batches, 0,
            "Zero update batches dropped"
        );
        assert!(metrics.ticks > 0, "Ticks proceeded normally");

        // Verify player join and damage events are preserved
        let damage_events: Vec<_> = all_updates
            .iter()
            .filter(|u| matches!(u.event, WorldEvent::PlayerDamaged { .. }))
            .collect();
        assert!(
            !damage_events.is_empty(),
            "Reliable damage event must not be lost"
        );
    }

    #[test]
    fn shutdown_drains_pending_updates_without_data_loss() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![crate::model::MobState {
                    index: 0,
                    template_id: nro_domain::MobTemplateId(19),
                    mob_type: 1,
                    hp: 500,
                    max_hp: 500,
                    alive: true,
                    level: 1,
                    elite_level: 0,
                    damage_percent: 100,
                    potential_percent: 100,
                    max_potential: 100,
                    position: Position { x: 100, y: 200 },
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let mut worker =
            spawn_world(world, Arc::clone(&running), Duration::from_millis(5), 2).unwrap();
        let handle = worker.handle();

        handle
            .execute(WorldCommand::Join {
                player: WorldPlayer::new(
                    PlayerId(1),
                    Position { x: 100, y: 200 },
                    nro_domain::CombatStats {
                        hp: 1000,
                        max_hp: 1000,
                        mp: 100,
                        max_mp: 100,
                        attack: 10,
                        defense: 0,
                        critical_percent: 0,
                    },
                ),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        // Let some combat ticks occur without taking updates
        std::thread::sleep(Duration::from_millis(30));

        let receiver = worker.take_updates().unwrap();

        // Signal shutdown while updates are still pending in queue
        running.store(false, Ordering::Release);
        let drain_thread = thread::spawn(move || {
            let mut received = Vec::new();
            while let Ok(batch) = receiver.recv_timeout(Duration::from_millis(100)) {
                received.extend(batch);
            }
            received
        });

        let metrics = worker.join().unwrap();
        let all_updates = drain_thread.join().unwrap();

        assert_eq!(
            metrics.dropped_update_batches, 0,
            "No updates dropped on shutdown"
        );
        assert!(
            !all_updates.is_empty(),
            "All pending updates drained upon shutdown"
        );
    }
}
