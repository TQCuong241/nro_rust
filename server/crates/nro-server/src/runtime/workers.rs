use super::{RuntimeHandler, error::RuntimeError, unix_time_millis};
use crate::{
    AppConfig,
    logging::{self, Level},
    world_bosses::WorldBossBootstrapReport,
};
use nro_content::{ContentRuntime, ContentTick};
use nro_data::GameCatalog;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const GLOBAL_CHAT_TICK: Duration = Duration::from_millis(500);

pub(crate) fn log_world_boss_bootstrap(report: &WorldBossBootstrapReport) {
    logging::event(
        Level::Info,
        "boss",
        "world_bootstrapped",
        &[
            ("manifests", report.manifests.to_string()),
            ("registered", report.registered.to_string()),
            ("requested_spawns", report.requested_spawns.to_string()),
            ("spawned", report.spawned.to_string()),
            ("skipped_dynamic", report.skipped_dynamic.to_string()),
            ("skipped_duplicate", report.skipped_duplicate.to_string()),
            ("skipped_invalid", report.skipped_invalid.to_string()),
        ],
    );
    for warning in &report.warnings {
        logging::event(
            Level::Warn,
            "boss",
            "world_projection_warning",
            &[("detail", warning.clone())],
        );
    }
}

pub(crate) fn join_background_workers(
    content_thread: Option<thread::JoinHandle<ContentMetrics>>,
    global_chat_thread: thread::JoinHandle<GlobalChatMetrics>,
    autosave_thread: Option<thread::JoinHandle<AutosaveMetrics>>,
) -> Result<(), RuntimeError> {
    let mut first_error = None;
    if let Some(content_thread) = content_thread {
        match content_thread.join() {
            Ok(metrics) => log_content_metrics(&metrics),
            Err(_) => {
                remember_shutdown_error(&mut first_error, RuntimeError::WorkerPanic("content"));
            }
        }
    }
    match global_chat_thread.join() {
        Ok(metrics) => log_global_chat_metrics(&metrics),
        Err(_) => {
            remember_shutdown_error(&mut first_error, RuntimeError::WorkerPanic("global chat"));
        }
    }
    if let Some(autosave_thread) = autosave_thread {
        match autosave_thread.join() {
            Ok(metrics) => log_autosave_metrics(&metrics),
            Err(_) => {
                remember_shutdown_error(&mut first_error, RuntimeError::WorkerPanic("autosave"));
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

pub(crate) fn spawn_content_runtime(
    catalog: &GameCatalog,
    config: &AppConfig,
    running: &Arc<AtomicBool>,
) -> Result<Option<thread::JoinHandle<ContentMetrics>>, io::Error> {
    if !config.features.content {
        logging::event(Level::Warn, "content", "disabled_by_feature_flag", &[]);
        return Ok(None);
    }
    let mut content = ContentRuntime::from_catalog(catalog);
    log_content_tick("bootstrapped", &content.bootstrap(unix_time_millis()));
    let content_running = Arc::clone(running);
    let content_tick = config.content_tick;
    thread::Builder::new()
        .name("nro-content".to_owned())
        .spawn(move || run_content_loop(content, content_running.as_ref(), content_tick))
        .map(Some)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ContentMetrics {
    ticks: u64,
    events: u64,
    maximum_tick: Duration,
}

pub(crate) fn run_content_loop(
    mut content: ContentRuntime,
    running: &AtomicBool,
    tick_interval: Duration,
) -> ContentMetrics {
    let mut metrics = ContentMetrics::default();
    while running.load(Ordering::Acquire) {
        let started = Instant::now();
        let tick = content.tick(unix_time_millis());
        metrics.ticks = metrics.ticks.saturating_add(1);
        metrics.events = metrics
            .events
            .saturating_add(u64::try_from(tick.event_count()).unwrap_or(u64::MAX));
        log_content_tick("tick", &tick);
        let elapsed = started.elapsed();
        metrics.maximum_tick = metrics.maximum_tick.max(elapsed);
        if let Some(remaining) = tick_interval.checked_sub(elapsed) {
            thread::sleep(remaining);
        }
    }
    metrics
}

pub(crate) fn log_content_tick(action: &str, tick: &ContentTick) {
    if tick.is_empty() {
        return;
    }
    logging::event(
        Level::Info,
        "content",
        action,
        &[
            ("boss_events", tick.boss_events.len().to_string()),
            ("schedule_events", tick.schedule_events.len().to_string()),
        ],
    );
}

pub(crate) fn log_content_metrics(metrics: &ContentMetrics) {
    logging::event(
        Level::Info,
        "content",
        "stopped",
        &[
            ("ticks", metrics.ticks.to_string()),
            ("events", metrics.events.to_string()),
            ("max_tick_us", metrics.maximum_tick.as_micros().to_string()),
        ],
    );
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GlobalChatMetrics {
    broadcasts: u64,
    mabu_hatches: u64,
    pet_chats: u64,
    pet_fusions: u64,
    timed_item_expiries: u64,
    maximum_dispatch: Duration,
}

pub(crate) fn spawn_global_chat_runtime(
    handler: Arc<RuntimeHandler>,
    running: Arc<AtomicBool>,
) -> Result<thread::JoinHandle<GlobalChatMetrics>, io::Error> {
    thread::Builder::new()
        .name("nro-global-chat".to_owned())
        .spawn(move || run_global_chat_loop(handler.as_ref(), running.as_ref()))
}

pub(super) fn global_runtime_wait_duration(
    global_delay: Duration,
    owner_delay: Option<Duration>,
) -> Duration {
    owner_delay
        .map_or(global_delay, |delay| global_delay.min(delay))
        .min(Duration::from_millis(100))
}

pub(crate) fn run_global_chat_loop(
    handler: &RuntimeHandler,
    running: &AtomicBool,
) -> GlobalChatMetrics {
    let mut metrics = GlobalChatMetrics::default();
    let mut next_dispatch = Instant::now() + GLOBAL_CHAT_TICK;
    while running.load(Ordering::Acquire) {
        let started = Instant::now();
        let scheduled = handler.dispatch_due_runtime_actions(started);
        metrics.mabu_hatches = metrics.mabu_hatches.saturating_add(scheduled.mabu_hatches);
        metrics.pet_chats = metrics.pet_chats.saturating_add(scheduled.pet_chats);
        metrics.pet_fusions = metrics.pet_fusions.saturating_add(scheduled.pet_fusions);
        metrics.timed_item_expiries = metrics
            .timed_item_expiries
            .saturating_add(scheduled.timed_item_expiries);
        if started >= next_dispatch {
            if handler.dispatch_next_global_chat(started) {
                metrics.broadcasts = metrics.broadcasts.saturating_add(1);
            }
            next_dispatch = Instant::now() + GLOBAL_CHAT_TICK;
        }
        metrics.maximum_dispatch = metrics.maximum_dispatch.max(started.elapsed());
        let remaining = global_runtime_wait_duration(
            next_dispatch.saturating_duration_since(Instant::now()),
            handler.next_owner_update_delay(unix_time_millis()),
        );
        if !remaining.is_zero() {
            thread::sleep(remaining);
        }
    }
    metrics
}

pub(crate) fn log_global_chat_metrics(metrics: &GlobalChatMetrics) {
    logging::event(
        Level::Info,
        "chat",
        "global_stopped",
        &[
            ("broadcasts", metrics.broadcasts.to_string()),
            ("mabu_hatches", metrics.mabu_hatches.to_string()),
            ("pet_chats", metrics.pet_chats.to_string()),
            ("pet_fusions", metrics.pet_fusions.to_string()),
            (
                "timed_item_expiries",
                metrics.timed_item_expiries.to_string(),
            ),
            (
                "max_dispatch_us",
                metrics.maximum_dispatch.as_micros().to_string(),
            ),
        ],
    );
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AutosaveBatch {
    pub attempted: u64,
    pub saved: u64,
    pub failed: u64,
    pub snapshot_duration: Duration,
    pub snapshot_lock_maximum: Duration,
    pub save_duration: Duration,
    pub lock_wait_duration: Duration,
}

impl AutosaveBatch {
    pub(crate) fn add(&mut self, other: Self) {
        self.attempted = self.attempted.saturating_add(other.attempted);
        self.saved = self.saved.saturating_add(other.saved);
        self.failed = self.failed.saturating_add(other.failed);
        self.snapshot_duration = self
            .snapshot_duration
            .saturating_add(other.snapshot_duration);
        self.snapshot_lock_maximum = self.snapshot_lock_maximum.max(other.snapshot_lock_maximum);
        self.save_duration = self.save_duration.saturating_add(other.save_duration);
        self.lock_wait_duration = self
            .lock_wait_duration
            .saturating_add(other.lock_wait_duration);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AutosaveMetrics {
    pub runs: u64,
    pub attempted: u64,
    pub saved: u64,
    pub failed: u64,
    pub maximum_run: Duration,
    pub snapshot_duration: Duration,
    pub snapshot_lock_maximum: Duration,
    pub save_duration: Duration,
    pub lock_wait_duration: Duration,
}

pub(crate) fn spawn_autosave_runtime(
    handler: Arc<RuntimeHandler>,
    running: Arc<AtomicBool>,
    interval: Duration,
) -> Result<Option<thread::JoinHandle<AutosaveMetrics>>, io::Error> {
    if handler.repository.is_none() {
        logging::event(
            Level::Warn,
            "persistence",
            "autosave_disabled_without_database",
            &[],
        );
        return Ok(None);
    }
    thread::Builder::new()
        .name("nro-autosave".to_owned())
        .spawn(move || run_autosave_loop(handler.as_ref(), running.as_ref(), interval))
        .map(Some)
}

pub(crate) fn run_autosave_loop(
    handler: &RuntimeHandler,
    running: &AtomicBool,
    interval: Duration,
) -> AutosaveMetrics {
    let mut metrics = AutosaveMetrics::default();
    let mut next_run = Instant::now() + interval;
    while running.load(Ordering::Acquire) {
        let remaining = next_run.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            thread::sleep(remaining.min(Duration::from_millis(100)));
            continue;
        }
        let started = Instant::now();
        let batch = handler.autosave_active_players();
        let elapsed = started.elapsed();
        metrics.runs = metrics.runs.saturating_add(1);
        metrics.attempted = metrics.attempted.saturating_add(batch.attempted);
        metrics.saved = metrics.saved.saturating_add(batch.saved);
        metrics.failed = metrics.failed.saturating_add(batch.failed);
        metrics.maximum_run = metrics.maximum_run.max(elapsed);
        metrics.snapshot_duration = batch.snapshot_duration;
        metrics.snapshot_lock_maximum = batch.snapshot_lock_maximum;
        metrics.save_duration = batch.save_duration;
        metrics.lock_wait_duration = batch.lock_wait_duration;
        if let Ok(mut live) = handler.autosave_metrics.lock() {
            *live = metrics;
        }
        if batch.attempted > 0 {
            logging::event(
                if batch.failed == 0 {
                    Level::Info
                } else {
                    Level::Warn
                },
                "persistence",
                "autosave_batch",
                &[
                    ("attempted", batch.attempted.to_string()),
                    ("saved", batch.saved.to_string()),
                    ("failed", batch.failed.to_string()),
                    ("elapsed_ms", elapsed.as_millis().to_string()),
                    (
                        "snapshot_lock_max_us",
                        batch.snapshot_lock_maximum.as_micros().to_string(),
                    ),
                ],
            );
        }
        if metrics.runs.is_multiple_of(60) && batch.failed == 0 {
            let started = Instant::now();
            match handler.compact_players() {
                Ok(()) => {
                    logging::event(
                        Level::Info,
                        "persistence",
                        "journal_compacted",
                        &[("elapsed_ms", started.elapsed().as_millis().to_string())],
                    );
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "persistence",
                    "journal_compaction_failed",
                    &[("error", error.to_string())],
                ),
            }
        }
        next_run = Instant::now() + interval;
    }
    metrics
}

pub(crate) fn log_autosave_metrics(metrics: &AutosaveMetrics) {
    logging::event(
        Level::Info,
        "persistence",
        "autosave_stopped",
        &[
            ("runs", metrics.runs.to_string()),
            ("attempted", metrics.attempted.to_string()),
            ("saved", metrics.saved.to_string()),
            ("failed", metrics.failed.to_string()),
            ("max_run_ms", metrics.maximum_run.as_millis().to_string()),
        ],
    );
}

pub(crate) fn remember_shutdown_error(first_error: &mut Option<RuntimeError>, error: RuntimeError) {
    logging::event(
        Level::Error,
        "shutdown",
        "worker_failed",
        &[("error", error.to_string())],
    );
    if first_error.is_none() {
        *first_error = Some(error);
    }
}

#[cfg(test)]
#[path = "owner_deadline_tests_v1.rs"]
mod owner_deadline_tests;
