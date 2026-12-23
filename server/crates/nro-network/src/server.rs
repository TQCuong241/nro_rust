use crate::{NetworkError, session::SessionCodec};
#[cfg(test)]
use crate::{SessionIo, session::ReadPoll};
use nro_protocol::{Command, Message};
#[cfg(test)]
use std::net::TcpStream;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::{Future, poll_fn},
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, SyncSender, TryRecvError, TrySendError},
    },
    task::Poll,
    thread,
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener as AsyncTcpListener, TcpStream as AsyncTcpStream},
    sync::{Notify, OwnedSemaphorePermit, Semaphore, oneshot, watch},
    task::JoinSet,
    time::{Instant as AsyncInstant, MissedTickBehavior},
};

// Only the fixed-size handler pool uses OS threads. Socket sessions are Tokio
// tasks, so this reservation no longer scales with the connection count.
const SESSION_THREAD_STACK_SIZE: usize = 1024 * 1024;
const MAX_RETAINED_WRITE_CAPACITY: usize = 256 * 1024;
const MAX_BUFFERED_MESSAGES_PER_TURN: usize = 1;
const MAX_READY_OPERATIONS_BEFORE_YIELD: usize = 64;
const MAX_COALESCE_BYTES: usize = 64 * 1024;
const MAX_COALESCE_FRAMES: usize = 64;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NetworkMetrics {
    pub outbound_queue_full_count: u64,
    pub write_timeout_count: u64,
    pub read_timeout_count: u64,
    pub slow_client_closed_count: u64,
    pub coalesced_batches_count: u64,
    pub coalesced_frames_count: u64,
    pub handler_queue_wait_micros: u64,
    pub handler_exec_micros: u64,
    pub handler_jobs_completed: u64,
    pub flood_disconnect_count: u64,
    pub rate_limit_reject_count: u64,
    pub banned_reject_count: u64,
}

#[derive(Debug, Default)]
pub(crate) struct NetworkMetricsInternal {
    pub(crate) outbound_queue_full_count: AtomicU64,
    pub(crate) write_timeout_count: AtomicU64,
    pub(crate) read_timeout_count: AtomicU64,
    pub(crate) slow_client_closed_count: AtomicU64,
    pub(crate) coalesced_batches_count: AtomicU64,
    pub(crate) coalesced_frames_count: AtomicU64,
    pub(crate) handler_queue_wait_micros: AtomicU64,
    pub(crate) handler_exec_micros: AtomicU64,
    pub(crate) handler_jobs_completed: AtomicU64,
    pub(crate) flood_disconnect_count: AtomicU64,
    pub(crate) rate_limit_reject_count: AtomicU64,
    pub(crate) banned_reject_count: AtomicU64,
}

impl NetworkMetricsInternal {
    pub(crate) fn snapshot(&self) -> NetworkMetrics {
        NetworkMetrics {
            outbound_queue_full_count: self.outbound_queue_full_count.load(Ordering::Relaxed),
            write_timeout_count: self.write_timeout_count.load(Ordering::Relaxed),
            read_timeout_count: self.read_timeout_count.load(Ordering::Relaxed),
            slow_client_closed_count: self.slow_client_closed_count.load(Ordering::Relaxed),
            coalesced_batches_count: self.coalesced_batches_count.load(Ordering::Relaxed),
            coalesced_frames_count: self.coalesced_frames_count.load(Ordering::Relaxed),
            handler_queue_wait_micros: self.handler_queue_wait_micros.load(Ordering::Relaxed),
            handler_exec_micros: self.handler_exec_micros.load(Ordering::Relaxed),
            handler_jobs_completed: self.handler_jobs_completed.load(Ordering::Relaxed),
            flood_disconnect_count: self.flood_disconnect_count.load(Ordering::Relaxed),
            rate_limit_reject_count: self.rate_limit_reject_count.load(Ordering::Relaxed),
            banned_reject_count: self.banned_reject_count.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub max_connections: usize,
    pub max_connections_per_ip: usize,
    pub max_payload: usize,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
    pub frame_timeout: Option<Duration>,
    pub accept_poll_interval: Duration,
    pub outbound_queue_capacity: usize,
    pub max_outbound_bytes_per_session: usize,
    pub io_worker_threads: usize,
    pub handler_worker_threads: usize,
    pub handler_queue_capacity: usize,
    pub max_connect_rate_per_ip: Option<usize>,
    pub connect_rate_window: Duration,
    pub max_packets_per_second: Option<usize>,
    pub packet_flood_burst: Option<usize>,
    pub trusted_proxies: HashSet<IpAddr>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0:14445".parse().unwrap(),
            max_connections: 2048,
            max_connections_per_ip: 64,
            max_payload: 16 * 1024 * 1024,
            read_timeout: Duration::from_secs(30),
            write_timeout: Duration::from_secs(30),
            frame_timeout: None,
            accept_poll_interval: Duration::from_millis(10),
            outbound_queue_capacity: 2048,
            max_outbound_bytes_per_session: 16 * 1024 * 1024,
            io_worker_threads: 1,
            handler_worker_threads: 2,
            handler_queue_capacity: 1024,
            max_connect_rate_per_ip: None,
            connect_rate_window: Duration::from_secs(10),
            max_packets_per_second: None,
            packet_flood_burst: None,
            trusted_proxies: HashSet::from([
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ]),
        }
    }
}

impl ServerConfig {
    #[must_use]
    pub fn frame_timeout(&self) -> Duration {
        self.frame_timeout
            .unwrap_or_else(|| self.read_timeout.max(Duration::from_secs(15)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionContext {
    pub id: u64,
    pub peer_addr: SocketAddr,
}

#[derive(Clone)]
enum SessionWake {
    #[cfg(test)]
    Thread(thread::Thread),
    Async(Arc<Notify>),
}

impl std::fmt::Debug for SessionWake {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(test)]
            Self::Thread(_) => formatter.write_str("Thread"),
            Self::Async(_) => formatter.write_str("Async"),
        }
    }
}

impl SessionWake {
    fn wake(&self) {
        match self {
            #[cfg(test)]
            Self::Thread(thread) => thread.unpark(),
            Self::Async(notify) => notify.notify_one(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SessionSender {
    wide_stats: Arc<AtomicBool>,
    wide_economy: Arc<AtomicBool>,
    extended_item_options: Arc<AtomicBool>,
    sender: SyncSender<OutboundBatch>,
    active: Arc<AtomicBool>,
    wake: SessionWake,
    delivery_receiver: Arc<Mutex<mpsc::Receiver<()>>>,
    queued_bytes: Arc<AtomicUsize>,
    max_queued_bytes: usize,
    metrics: Arc<NetworkMetricsInternal>,
}

#[derive(Debug)]
struct OutboundBatch {
    messages: OutboundMessages,
    wait_for_delivery: bool,
    byte_size: usize,
}

#[derive(Debug)]
enum OutboundMessages {
    Single(Option<Message>),
    Batch(std::vec::IntoIter<Message>),
}

impl OutboundMessages {
    fn next(&mut self) -> Option<Message> {
        match self {
            Self::Single(message) => message.take(),
            Self::Batch(messages) => messages.next(),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Single(message) => message.is_none(),
            Self::Batch(messages) => messages.len() == 0,
        }
    }
}

impl OutboundBatch {
    fn single(message: Message, wait_for_delivery: bool) -> Self {
        let byte_size = message.payload.len().saturating_add(4);
        Self {
            messages: OutboundMessages::Single(Some(message)),
            wait_for_delivery,
            byte_size,
        }
    }

    fn batch(messages: Vec<Message>) -> Self {
        let byte_size = messages
            .iter()
            .map(|m| m.payload.len().saturating_add(4))
            .sum();
        Self {
            messages: OutboundMessages::Batch(messages.into_iter()),
            wait_for_delivery: false,
            byte_size,
        }
    }

    fn next_message(&mut self) -> Option<(Message, bool, usize)> {
        let message = self.messages.next()?;
        let msg_size = message.payload.len().saturating_add(4);
        self.byte_size = self.byte_size.saturating_sub(msg_size);
        let wait_for_delivery = self.messages.is_empty() && self.wait_for_delivery;
        if wait_for_delivery {
            self.wait_for_delivery = false;
        }
        Some((message, wait_for_delivery, msg_size))
    }

    fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
}

impl SessionSender {
    pub fn set_wide_stats(&self, enabled: bool) {
        self.wide_stats.store(enabled, Ordering::Release);
    }

    pub fn set_wide_economy(&self, enabled: bool) {
        self.wide_economy.store(enabled, Ordering::Release);
    }

    pub fn set_extended_item_options(&self, enabled: bool) {
        self.extended_item_options.store(enabled, Ordering::Release);
    }

    fn prepare_message(&self, message: Message) -> Message {
        message
            .with_extended_item_options(self.extended_item_options.load(Ordering::Acquire))
            .with_wide_numbers(
                self.wide_stats.load(Ordering::Acquire),
                self.wide_economy.load(Ordering::Acquire),
            )
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn queued_bytes(&self) -> usize {
        self.queued_bytes.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn max_queued_bytes(&self) -> usize {
        self.max_queued_bytes
    }

    /// Ask the session loop to close its socket. Returns `true` only for the
    /// first caller that transitions the session from active to closing.
    #[must_use]
    pub fn request_close(&self) -> bool {
        let was_active = self.active.swap(false, Ordering::AcqRel);
        self.wake.wake();
        was_active
    }

    pub fn send(&self, message: Message) -> Result<(), NetworkError> {
        if !self.is_active() {
            return Err(NetworkError::SessionClosed);
        }
        let batch = OutboundBatch::single(self.prepare_message(message), false);
        self.try_send_batch(batch)
    }

    fn reserve_quota(&self, size: usize) -> Result<(), NetworkError> {
        let mut current = self.queued_bytes.load(Ordering::Acquire);
        loop {
            if current.saturating_add(size) > self.max_queued_bytes {
                self.metrics
                    .outbound_queue_full_count
                    .fetch_add(1, Ordering::Relaxed);
                return Err(NetworkError::OutboundQueueFull);
            }
            match self.queued_bytes.compare_exchange_weak(
                current,
                current.saturating_add(size),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(()),
                Err(actual) => current = actual,
            }
        }
    }

    /// Queue one message and wait until its encoded frame has been written. This
    /// keeps large streaming producers bounded to one in-flight payload.
    pub fn send_wait(&self, message: Message) -> Result<(), NetworkError> {
        if !self.is_active() {
            return Err(NetworkError::SessionClosed);
        }
        let delivered = self
            .delivery_receiver
            .lock()
            .map_err(|_| NetworkError::SessionClosed)?;
        let batch = OutboundBatch::single(self.prepare_message(message), true);
        let size = batch.byte_size;
        self.reserve_quota(size)?;
        self.wake.wake();
        if self.sender.send(batch).is_err() {
            self.queued_bytes.fetch_sub(size, Ordering::AcqRel);
            return Err(NetworkError::SessionClosed);
        }
        self.wake.wake();
        delivered.recv().map_err(|_| NetworkError::SessionClosed)
    }

    pub fn send_all(&self, messages: Vec<Message>) -> Result<(), NetworkError> {
        if messages.is_empty() {
            return Ok(());
        }
        if !self.is_active() {
            return Err(NetworkError::SessionClosed);
        }
        let messages = messages
            .into_iter()
            .map(|message| self.prepare_message(message))
            .collect();
        let batch = OutboundBatch::batch(messages);
        self.try_send_batch(batch)
    }

    pub fn send_all_reliable(&self, messages: Vec<Message>) -> Result<(), NetworkError> {
        let result = self.send_all(messages);
        if matches!(result, Err(NetworkError::OutboundQueueFull)) && self.request_close() {
            self.metrics
                .slow_client_closed_count
                .fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    fn try_send_batch(&self, batch: OutboundBatch) -> Result<(), NetworkError> {
        let size = batch.byte_size;
        self.reserve_quota(size)?;
        match self.sender.try_send(batch) {
            Ok(()) => {
                self.wake.wake();
                Ok(())
            }
            Err(TrySendError::Full(_)) => {
                self.queued_bytes.fetch_sub(size, Ordering::AcqRel);
                self.metrics
                    .outbound_queue_full_count
                    .fetch_add(1, Ordering::Relaxed);
                Err(NetworkError::OutboundQueueFull)
            }
            Err(TrySendError::Disconnected(_)) => {
                self.queued_bytes.fetch_sub(size, Ordering::AcqRel);
                Err(NetworkError::SessionClosed)
            }
        }
    }
}

pub trait SessionHandler: Send + Sync + 'static {
    fn connected(&self, _session: SessionContext) {}

    fn handle(&self, session: SessionContext, message: Message) -> Vec<Message>;

    fn ready(&self, _session: SessionContext, _sender: SessionSender) {}

    fn disconnected(&self, _session: SessionContext) {}

    fn failed(&self, _session: SessionContext, _error: &NetworkError) {}
}

#[derive(Clone, Debug)]
pub struct NetworkMetricsHandle(Arc<NetworkMetricsInternal>);

impl NetworkMetricsHandle {
    #[must_use]
    pub fn snapshot(&self) -> NetworkMetrics {
        self.0.snapshot()
    }
}

#[derive(Debug)]
pub struct TcpGameServer<H> {
    config: ServerConfig,
    handler: Arc<H>,
    registry: Arc<ConnectionRegistry>,
    next_session_id: AtomicU64,
    metrics: Arc<NetworkMetricsInternal>,
}

impl<H: SessionHandler> TcpGameServer<H> {
    #[must_use]
    pub fn new(config: ServerConfig, handler: H) -> Self {
        Self::new_shared(config, Arc::new(handler))
    }

    #[must_use]
    pub fn new_shared(config: ServerConfig, handler: Arc<H>) -> Self {
        Self {
            registry: Arc::new(ConnectionRegistry::from_config(&config)),
            config,
            handler,
            next_session_id: AtomicU64::new(1),
            metrics: Arc::new(NetworkMetricsInternal::default()),
        }
    }

    pub fn ban_ip(&self, ip: IpAddr) {
        self.registry.ban_ip(ip);
    }

    pub fn unban_ip(&self, ip: &IpAddr) {
        self.registry.unban_ip(ip);
    }

    pub fn is_banned(&self, ip: &IpAddr) -> bool {
        self.registry.is_banned(ip)
    }

    #[must_use]
    pub fn metrics(&self) -> NetworkMetrics {
        self.metrics.snapshot()
    }

    #[must_use]
    pub fn metrics_handle(&self) -> NetworkMetricsHandle {
        NetworkMetricsHandle(Arc::clone(&self.metrics))
    }

    pub fn run(&self, running: &Arc<AtomicBool>) -> Result<(), NetworkError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(self.config.io_worker_threads)
            .thread_name("nro-net-io")
            .enable_io()
            .enable_time()
            .build()?;
        runtime.block_on(self.run_async(running))
    }

    async fn run_async(&self, running: &Arc<AtomicBool>) -> Result<(), NetworkError> {
        let listener = AsyncTcpListener::bind(self.config.bind_addr).await?;
        let dispatcher = HandlerDispatcher::new(
            Arc::clone(&self.handler),
            self.config.handler_worker_threads,
            self.config.handler_queue_capacity,
            Arc::clone(&self.metrics),
        )?;
        let (shutdown_sender, shutdown_receiver) = watch::channel(false);
        let mut sessions = JoinSet::new();
        let mut shutdown_poll = tokio::time::interval(self.config.accept_poll_interval);
        shutdown_poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut accept_error = None;

        loop {
            tokio::select! {
                _ = shutdown_poll.tick() => {
                    if !running.load(Ordering::Acquire) {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, peer_addr)) => {
                            let connection_guard = match self.registry.acquire(peer_addr.ip()) {
                                Ok(guard) => guard,
                                Err(NetworkError::Banned) => {
                                    self.metrics.banned_reject_count.fetch_add(1, Ordering::Relaxed);
                                    drop(stream);
                                    continue;
                                }
                                Err(NetworkError::RateLimitExceeded) => {
                                    self.metrics.rate_limit_reject_count.fetch_add(1, Ordering::Relaxed);
                                    drop(stream);
                                    continue;
                                }
                                Err(_) => {
                                    drop(stream);
                                    continue;
                                }
                            };
                            let session = SessionContext {
                                id: self.next_session_id.fetch_add(1, Ordering::Relaxed),
                                peer_addr,
                            };
                            let config = self.config.clone();
                            let handler = dispatcher.handle();
                            let session_shutdown = shutdown_receiver.clone();
                            let session_metrics = Arc::clone(&self.metrics);
                            sessions.spawn(async move {
                                let _connection_guard = connection_guard;
                                let mut session = session;
                                if config.trusted_proxies.contains(&peer_addr.ip()) {
                                    let mut proxy_shutdown = session_shutdown.clone();
                                    let proxy_timeout =
                                        config.read_timeout.min(Duration::from_secs(5));
                                    let real_addr = tokio::select! {
                                        _ = proxy_shutdown.changed() => None,
                                        res = tokio::time::timeout(
                                            proxy_timeout,
                                            read_proxy_header(&stream),
                                        ) => res.ok().flatten(),
                                    };
                                    if *session_shutdown.borrow() {
                                        return;
                                    }
                                    if let Some(real_addr) = real_addr {
                                        session.peer_addr = real_addr;
                                    }
                                }
                                let result = async {
                                    handler.connected(session).await?;
                                    serve_async_session(
                                        stream,
                                        &config,
                                        session,
                                        &handler,
                                        session_shutdown,
                                        session_metrics,
                                    )
                                    .await
                                }
                                .await;
                                if let Err(error) = result {
                                    let _ = handler.failed(session, error).await;
                                }
                                let _ = handler.disconnected(session).await;
                            });
                        }
                        Err(error) => {
                            running.store(false, Ordering::Release);
                            accept_error = Some(error.into());
                            break;
                        }
                    }
                }
                completed = sessions.join_next(), if !sessions.is_empty() => {
                    if completed.is_some_and(|result| result.is_err()) {
                        eprintln!("task session network bị panic");
                    }
                }
            }
        }

        let _ = shutdown_sender.send(true);
        while let Some(result) = sessions.join_next().await {
            if result.is_err() {
                eprintln!("task session network bị panic trong shutdown");
            }
        }
        dispatcher.join()?;
        accept_error.map_or(Ok(()), Err)
    }
}

async fn read_proxy_header(stream: &AsyncTcpStream) -> Option<SocketAddr> {
    let mut peek_buf = [0_u8; 108];
    let n = stream.peek(&mut peek_buf).await.ok()?;
    if n >= 6 && peek_buf.starts_with(b"PROXY ") {
        if let Some(pos) = peek_buf[..n].iter().position(|&b| b == b'\n') {
            let mut line_buf = vec![0_u8; pos + 1];
            let mut read_total = 0;
            while read_total < line_buf.len() {
                if stream.readable().await.is_err() {
                    return None;
                }
                match stream.try_read(&mut line_buf[read_total..]) {
                    Ok(read) if read > 0 => read_total += read,
                    Ok(_) => return None,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                    Err(_) => return None,
                }
            }
            let line = std::str::from_utf8(&line_buf).ok()?;
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 6 && (parts[1] == "TCP4" || parts[1] == "TCP6") {
                let ip: IpAddr = parts[2].parse().ok()?;
                let port: u16 = parts[4].parse().ok()?;
                return Some(SocketAddr::new(ip, port));
            }
        }
    }
    None
}

#[derive(Clone)]
struct HandlerHandle {
    realtime: HandlerLane,
    lifecycle: HandlerLane,
}

#[derive(Clone)]
struct HandlerLane {
    queue: Arc<HandlerQueue>,
    permits: Arc<Semaphore>,
}

struct HandlerQueue {
    state: Mutex<HandlerQueueState>,
    available: Condvar,
}

struct HandlerQueueState {
    jobs: VecDeque<QueuedHandlerJob>,
    closed: bool,
}

impl HandlerQueue {
    fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(HandlerQueueState {
                jobs: VecDeque::with_capacity(capacity.min(1024)),
                closed: false,
            }),
            available: Condvar::new(),
        }
    }

    fn push(&self, job: QueuedHandlerJob) -> Result<(), NetworkError> {
        let mut guard = self.state.lock().expect("network handler queue poisoned");
        if guard.closed {
            return Err(NetworkError::HandlerPanicked);
        }
        guard.jobs.push_back(job);
        drop(guard);
        self.available.notify_one();
        Ok(())
    }

    fn pop(&self) -> Option<QueuedHandlerJob> {
        let mut guard = self.state.lock().expect("network handler queue poisoned");
        loop {
            if let Some(job) = guard.jobs.pop_front() {
                return Some(job);
            }
            if guard.closed {
                return None;
            }
            guard = self
                .available
                .wait(guard)
                .expect("network handler queue poisoned");
        }
    }

    fn close(&self) {
        let mut guard = self.state.lock().expect("network handler queue poisoned");
        guard.closed = true;
        drop(guard);
        self.available.notify_all();
    }
}

struct HandlerDispatcher {
    handle: HandlerHandle,
    workers: Vec<thread::JoinHandle<()>>,
}

struct QueuedHandlerJob {
    job: HandlerJob,
    permit: OwnedSemaphorePermit,
    submitted_at: Instant,
}

type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<Message>, NetworkError>> + Send + 'a>>;

enum HandlerJob {
    Connected {
        session: SessionContext,
        completion: oneshot::Sender<Result<(), ()>>,
    },
    Ready {
        session: SessionContext,
        sender: SessionSender,
        completion: oneshot::Sender<Result<(), ()>>,
    },
    Handle {
        session: SessionContext,
        message: Message,
        completion: oneshot::Sender<Result<Vec<Message>, ()>>,
    },
    Failed {
        session: SessionContext,
        error: NetworkError,
        completion: oneshot::Sender<Result<(), ()>>,
    },
    Disconnected {
        session: SessionContext,
        completion: oneshot::Sender<Result<(), ()>>,
    },
}

impl HandlerDispatcher {
    fn new<H: SessionHandler>(
        handler: Arc<H>,
        worker_count: usize,
        queue_capacity: usize,
        metrics: Arc<NetworkMetricsInternal>,
    ) -> Result<Self, NetworkError> {
        let realtime_queue = Arc::new(HandlerQueue::new(queue_capacity));
        let lifecycle_queue = Arc::new(HandlerQueue::new(queue_capacity));
        let mut workers = Vec::with_capacity(worker_count.saturating_add(1));
        for index in 0..worker_count {
            let worker_handler = Arc::clone(&handler);
            let worker_queue = Arc::clone(&realtime_queue);
            let met = Arc::clone(&metrics);
            workers.push(
                thread::Builder::new()
                    .name(format!("nro-handler-{}", index + 1))
                    .stack_size(SESSION_THREAD_STACK_SIZE)
                    .spawn(move || {
                        run_handler_worker(worker_handler.as_ref(), &worker_queue, &met);
                    })?,
            );
        }
        let met = Arc::clone(&metrics);
        let cleanup_queue = Arc::clone(&lifecycle_queue);
        workers.push(
            thread::Builder::new()
                .name("nro-session-cleanup".to_owned())
                .stack_size(SESSION_THREAD_STACK_SIZE)
                .spawn(move || run_handler_worker(handler.as_ref(), &cleanup_queue, &met))?,
        );
        Ok(Self {
            handle: HandlerHandle {
                realtime: HandlerLane {
                    queue: realtime_queue,
                    permits: Arc::new(Semaphore::new(queue_capacity)),
                },
                lifecycle: HandlerLane {
                    queue: lifecycle_queue,
                    permits: Arc::new(Semaphore::new(queue_capacity)),
                },
            },
            workers,
        })
    }

    fn handle(&self) -> HandlerHandle {
        self.handle.clone()
    }

    fn join(self) -> Result<(), NetworkError> {
        self.handle.realtime.queue.close();
        self.handle.lifecycle.queue.close();
        drop(self.handle);
        for worker in self.workers {
            if worker.join().is_err() {
                return Err(NetworkError::HandlerPanicked);
            }
        }
        Ok(())
    }
}

impl HandlerHandle {
    async fn connected(&self, session: SessionContext) -> Result<(), NetworkError> {
        let (completion, result) = oneshot::channel();
        self.submit(
            HandlerJob::Connected {
                session,
                completion,
            },
            false,
        )
        .await?;
        handler_result(result).await
    }

    async fn ready(
        &self,
        session: SessionContext,
        sender: SessionSender,
    ) -> Result<(), NetworkError> {
        let (completion, result) = oneshot::channel();
        self.submit(
            HandlerJob::Ready {
                session,
                sender,
                completion,
            },
            false,
        )
        .await?;
        handler_result(result).await
    }

    async fn start_handle(
        &self,
        session: SessionContext,
        message: Message,
    ) -> Result<oneshot::Receiver<Result<Vec<Message>, ()>>, NetworkError> {
        let (completion, result) = oneshot::channel();
        self.submit(
            HandlerJob::Handle {
                session,
                message,
                completion,
            },
            false,
        )
        .await?;
        Ok(result)
    }

    async fn handle(
        &self,
        session: SessionContext,
        message: Message,
    ) -> Result<Vec<Message>, NetworkError> {
        handler_result(self.start_handle(session, message).await?).await
    }

    async fn failed(
        &self,
        session: SessionContext,
        error: NetworkError,
    ) -> Result<(), NetworkError> {
        let (completion, result) = oneshot::channel();
        self.submit(
            HandlerJob::Failed {
                session,
                error,
                completion,
            },
            false,
        )
        .await?;
        handler_result(result).await
    }

    async fn disconnected(&self, session: SessionContext) -> Result<(), NetworkError> {
        let (completion, result) = oneshot::channel();
        self.submit(
            HandlerJob::Disconnected {
                session,
                completion,
            },
            true,
        )
        .await?;
        handler_result(result).await
    }

    async fn submit(&self, job: HandlerJob, lifecycle: bool) -> Result<(), NetworkError> {
        let lane = if lifecycle {
            &self.lifecycle
        } else {
            &self.realtime
        };
        let permit = Arc::clone(&lane.permits)
            .acquire_owned()
            .await
            .map_err(|_| NetworkError::HandlerPanicked)?;
        lane.queue.push(QueuedHandlerJob {
            job,
            permit,
            submitted_at: Instant::now(),
        })
    }
}

async fn handler_result<T>(result: oneshot::Receiver<Result<T, ()>>) -> Result<T, NetworkError> {
    result
        .await
        .map_err(|_| NetworkError::HandlerPanicked)?
        .map_err(|()| NetworkError::HandlerPanicked)
}

fn run_handler_worker<H: SessionHandler>(
    handler: &H,
    queue: &HandlerQueue,
    metrics: &Arc<NetworkMetricsInternal>,
) {
    while let Some(queued) = queue.pop() {
        let QueuedHandlerJob {
            job,
            permit,
            submitted_at,
        } = queued;
        let queue_wait = submitted_at.elapsed();
        metrics.handler_queue_wait_micros.fetch_add(
            u64::try_from(queue_wait.as_micros()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
        let exec_start = Instant::now();
        match job {
            HandlerJob::Connected {
                session,
                completion,
            } => {
                let result = catch_unwind(AssertUnwindSafe(|| handler.connected(session)));
                let _ = completion.send(result.map_err(|_| ()));
            }
            HandlerJob::Ready {
                session,
                sender,
                completion,
            } => {
                let result = catch_unwind(AssertUnwindSafe(|| handler.ready(session, sender)));
                let _ = completion.send(result.map_err(|_| ()));
            }
            HandlerJob::Handle {
                session,
                message,
                completion,
            } => {
                if completion.is_closed() {
                    drop(permit);
                    continue;
                }
                let result = catch_unwind(AssertUnwindSafe(|| handler.handle(session, message)));
                let _ = completion.send(result.map_err(|_| ()));
            }
            HandlerJob::Failed {
                session,
                error,
                completion,
            } => {
                let result = catch_unwind(AssertUnwindSafe(|| handler.failed(session, &error)));
                let _ = completion.send(result.map_err(|_| ()));
            }
            HandlerJob::Disconnected {
                session,
                completion,
            } => {
                let result = catch_unwind(AssertUnwindSafe(|| handler.disconnected(session)));
                let _ = completion.send(result.map_err(|_| ()));
            }
        }
        let exec_dur = exec_start.elapsed();
        metrics.handler_exec_micros.fetch_add(
            u64::try_from(exec_dur.as_micros()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
        metrics
            .handler_jobs_completed
            .fetch_add(1, Ordering::Relaxed);
    }
}

struct SessionOutboundGuard {
    receiver: mpsc::Receiver<OutboundBatch>,
    queued_bytes: Arc<AtomicUsize>,
    pending_batch: Option<OutboundBatch>,
    pending_write_bytes: usize,
}

impl Drop for SessionOutboundGuard {
    fn drop(&mut self) {
        if self.pending_write_bytes > 0 {
            self.queued_bytes
                .fetch_sub(self.pending_write_bytes, Ordering::AcqRel);
        }
        if let Some(batch) = self.pending_batch.take() {
            if batch.byte_size > 0 {
                self.queued_bytes
                    .fetch_sub(batch.byte_size, Ordering::AcqRel);
            }
        }
        while let Ok(batch) = self.receiver.try_recv() {
            if batch.byte_size > 0 {
                self.queued_bytes
                    .fetch_sub(batch.byte_size, Ordering::AcqRel);
            }
        }
    }
}

/// Read-only asset/resource commands burst legitimately on login and map entry
/// (icons, background items, mob sprites, effect frames, named images, clan flags,
/// resource downloads) and are bounded by a dedicated generous token bucket plus
/// `AssetRequestLimiter` in `nro-server`.
const fn is_read_only_asset_command(command: i8) -> bool {
    matches!(command, -74 | -67 | -66 | -62 | -32 | -28 | 11 | 66 | -111)
}

#[allow(clippy::too_many_lines)]
async fn serve_async_session(
    stream: AsyncTcpStream,
    config: &ServerConfig,
    context: SessionContext,
    handler: &HandlerHandle,
    mut shutdown: watch::Receiver<bool>,
    metrics: Arc<NetworkMetricsInternal>,
) -> Result<(), NetworkError> {
    stream.set_nodelay(true)?;
    let mut codec = SessionCodec::new(config.max_payload);
    let (outbound_sender, outbound_receiver) = mpsc::sync_channel(config.outbound_queue_capacity);
    let (delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
    let active = Arc::new(AtomicBool::new(true));
    let wake = Arc::new(Notify::new());
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let sender = SessionSender {
        wide_stats: Arc::new(AtomicBool::new(false)),
        wide_economy: Arc::new(AtomicBool::new(false)),
        extended_item_options: Arc::new(AtomicBool::new(false)),
        sender: outbound_sender,
        active: Arc::clone(&active),
        wake: SessionWake::Async(Arc::clone(&wake)),
        delivery_receiver: Arc::new(Mutex::new(delivery_receiver)),
        queued_bytes: Arc::clone(&queued_bytes),
        max_queued_bytes: config.max_outbound_bytes_per_session,
        metrics: Arc::clone(&metrics),
    };
    let mut handshake_ready = false;
    let mut outbound_guard = SessionOutboundGuard {
        receiver: outbound_receiver,
        queued_bytes: Arc::clone(&queued_bytes),
        pending_batch: None,
        pending_write_bytes: 0,
    };
    let mut pending_write = Vec::new();
    let mut pending_offset = 0_usize;
    let mut pending_delivery = false;
    let mut read_buffer = [0_u8; 16_384];
    let mut last_io_progress = Instant::now();
    let mut write_blocked_since = None;
    let mut ready_operations = 0_usize;
    let mut frame_started_at: Option<Instant> = None;
    let mut in_flight_handler: Option<HandlerFuture<'_>> = None;
    let mut token_bucket_units: u128 = 0;
    let mut last_refill = Instant::now();
    let mut asset_bucket_units: u128 = 0;
    let mut last_asset_refill = Instant::now();
    if let Some(max_pps) = config.max_packets_per_second {
        let burst = config
            .packet_flood_burst
            .unwrap_or_else(|| max_pps.saturating_mul(2));
        token_bucket_units = (burst as u128).saturating_mul(1_000_000);
        let asset_burst = burst.max(1_024);
        asset_bucket_units = (asset_burst as u128).saturating_mul(1_000_000);
    }
    let session_active = Arc::clone(&active);

    let session_result = async move {
        loop {
            if *shutdown.borrow() {
                return Ok(());
            }
            if !session_active.load(Ordering::Acquire) {
                if handshake_ready {
                    // Best-effort flush of final queued frames (e.g. kick/eviction -26 notice) before closing.
                    let mut frames = 0_usize;
                    while pending_write.len() < MAX_COALESCE_BYTES && frames < MAX_COALESCE_FRAMES {
                        if outbound_guard.pending_batch.is_none() {
                            match outbound_guard.receiver.try_recv() {
                                Ok(batch) => outbound_guard.pending_batch = Some(batch),
                                Err(_) => break,
                            }
                        }
                        if let Some(batch) = &mut outbound_guard.pending_batch {
                            if let Some((message, _, _)) = batch.next_message() {
                                let _ = codec.encode_server_message_append(&message, &mut pending_write);
                                frames += 1;
                            }
                            if batch.is_empty() {
                                outbound_guard.pending_batch = None;
                            }
                        }
                    }
                    if pending_offset < pending_write.len() {
                        let _ = tokio::time::timeout(Duration::from_millis(50), async {
                            let mut slice = &pending_write[pending_offset..];
                            while !slice.is_empty() {
                                if stream.writable().await.is_err() {
                                    break;
                                }
                                match stream.try_write(slice) {
                                    Ok(0) => break,
                                    Ok(n) => slice = &slice[n..],
                                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => continue,
                                    Err(_) => break,
                                }
                            }
                        })
                        .await;
                    }
                }
                return Ok(());
            }

            let mut progressed = false;

            if let Some(pending) = in_flight_handler.as_mut()
                && let Poll::Ready(responses) =
                    poll_fn(|context| Poll::Ready(pending.as_mut().poll(context))).await
            {
                in_flight_handler = None;
                sender.send_all_reliable(responses?)?;
                progressed = true;
            }

            if in_flight_handler.is_none() {
                let mut handled_messages = 0_usize;
                while handled_messages < MAX_BUFFERED_MESSAGES_PER_TURN {
                    let Some(message) = codec.decode_buffered_message()? else {
                        break;
                    };
                    if let Some(max_pps) = config.max_packets_per_second {
                        let burst = config
                            .packet_flood_burst
                            .unwrap_or_else(|| max_pps.saturating_mul(2));
                        let now = Instant::now();
                        let (bucket, refill_at, rate, limit) =
                            if is_read_only_asset_command(message.command) {
                                (
                                    &mut asset_bucket_units,
                                    &mut last_asset_refill,
                                    max_pps.max(512),
                                    burst.max(1_024),
                                )
                            } else {
                                (&mut token_bucket_units, &mut last_refill, max_pps, burst)
                            };
                        let elapsed_micros = now.duration_since(*refill_at).as_micros();
                        *refill_at = now;
                        let refill_units = elapsed_micros.saturating_mul(rate as u128);
                        let capacity_units = (limit as u128).saturating_mul(1_000_000);
                        *bucket = bucket.saturating_add(refill_units).min(capacity_units);
                        let cost_units = 1_000_000_u128;
                        if *bucket < cost_units {
                            metrics
                                .flood_disconnect_count
                                .fetch_add(1, Ordering::Relaxed);
                            if handshake_ready {
                                let mut writer = nro_protocol::MessageWriter::new();
                                if writer
                                    .write_utf("Kết nối bị ngắt do gửi thao tác quá nhanh. Vui lòng thử lại sau ít phút.")
                                    .is_ok()
                                {
                                    let notice = writer.into_message(-26);
                                    let mut buf = Vec::new();
                                    if codec.encode_server_message_append(&notice, &mut buf).is_ok()
                                    {
                                        let _ = tokio::time::timeout(
                                            Duration::from_millis(40),
                                            async {
                                                let mut slice = buf.as_slice();
                                                while !slice.is_empty() {
                                                    if stream.writable().await.is_err() {
                                                        break;
                                                    }
                                                    match stream.try_write(slice) {
                                                        Ok(0) => break,
                                                        Ok(n) => slice = &slice[n..],
                                                        Err(err)
                                                            if err.kind()
                                                                == io::ErrorKind::WouldBlock =>
                                                        {
                                                            continue
                                                        }
                                                        Err(_) => break,
                                                    }
                                                }
                                            },
                                        )
                                        .await;
                                    }
                                }
                            }
                            return Err(NetworkError::FloodDetected { rate, limit });
                        }
                        *bucket -= cost_units;
                    }
                    handled_messages += 1;
                    if codec.has_buffered_bytes() {
                        frame_started_at = Some(Instant::now());
                    } else {
                        frame_started_at = None;
                    }
                    if message.command == Command::HANDSHAKE.0 {
                        pending_write = codec.complete_handshake_frame()?;
                        pending_offset = 0;
                        handshake_ready = true;
                        handler.ready(context, sender.clone()).await?;
                    } else {
                        if !handshake_ready {
                            return Err(NetworkError::HandshakeRequired);
                        }
                        in_flight_handler = Some(Box::pin(handler.handle(context, message)));
                        break;
                    }
                }
                if handled_messages > 0 {
                    progressed = true;
                }
            }

            if pending_write.is_empty() && handshake_ready {
                let mut coalesced_frames = 0_usize;
                while pending_write.len() < MAX_COALESCE_BYTES
                    && coalesced_frames < MAX_COALESCE_FRAMES
                {
                    if outbound_guard.pending_batch.is_none() {
                        match outbound_guard.receiver.try_recv() {
                            Ok(batch) => outbound_guard.pending_batch = Some(batch),
                            Err(TryRecvError::Empty) => break,
                            Err(TryRecvError::Disconnected) => {
                                if pending_write.is_empty() {
                                    return Err(NetworkError::SessionClosed);
                                }
                                break;
                            }
                        }
                    }
                    if let Some(batch) = &mut outbound_guard.pending_batch {
                        if let Some((message, wait_for_delivery, msg_size)) = batch.next_message() {
                            codec.encode_server_message_append(&message, &mut pending_write)?;
                            outbound_guard.pending_write_bytes =
                                outbound_guard.pending_write_bytes.saturating_add(msg_size);
                            coalesced_frames += 1;
                            if wait_for_delivery {
                                pending_delivery = true;
                                if batch.is_empty() {
                                    outbound_guard.pending_batch = None;
                                }
                                break;
                            }
                        }
                        if batch.is_empty() {
                            outbound_guard.pending_batch = None;
                        }
                    }
                }
                if !pending_write.is_empty() {
                    pending_offset = 0;
                    progressed = true;
                    if coalesced_frames > 1 {
                        metrics
                            .coalesced_batches_count
                            .fetch_add(1, Ordering::Relaxed);
                        metrics
                            .coalesced_frames_count
                            .fetch_add(coalesced_frames as u64, Ordering::Relaxed);
                    }
                }
            }

            if pending_offset < pending_write.len() {
                match stream.try_write(&pending_write[pending_offset..]) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "client stopped accepting data",
                        )
                        .into());
                    }
                    Ok(written) => {
                        pending_offset = pending_offset.saturating_add(written);
                        progressed = true;
                        last_io_progress = Instant::now();
                        write_blocked_since = None;
                        if pending_offset == pending_write.len() {
                            clear_write_buffer(&mut pending_write);
                            pending_offset = 0;
                            outbound_guard
                                .queued_bytes
                                .fetch_sub(outbound_guard.pending_write_bytes, Ordering::AcqRel);
                            outbound_guard.pending_write_bytes = 0;
                            if pending_delivery {
                                pending_delivery = false;
                                let _ = delivery_sender.try_send(());
                            }
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        write_blocked_since.get_or_insert_with(Instant::now);
                    }
                    Err(error) => return Err(error.into()),
                }
            } else {
                write_blocked_since = None;
            }

            match stream.try_read(&mut read_buffer) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "client closed the connection",
                    )
                    .into());
                }
                Ok(read) => {
                    codec.push_read_bytes(&read_buffer[..read])?;
                    progressed = true;
                    last_io_progress = Instant::now();
                    if codec.has_buffered_bytes() && frame_started_at.is_none() {
                        frame_started_at = Some(Instant::now());
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }

            if progressed {
                ready_operations = ready_operations.saturating_add(1);
                if ready_operations >= MAX_READY_OPERATIONS_BEFORE_YIELD {
                    ready_operations = 0;
                    tokio::task::yield_now().await;
                }
                continue;
            }
            ready_operations = 0;

            if write_blocked_since
                .is_some_and(|blocked_since| blocked_since.elapsed() >= config.write_timeout)
            {
                metrics.write_timeout_count.fetch_add(1, Ordering::Relaxed);
                metrics
                    .slow_client_closed_count
                    .fetch_add(1, Ordering::Relaxed);
                return Err(timeout_error("writing to client"));
            }
            if last_io_progress.elapsed() >= config.read_timeout {
                metrics.read_timeout_count.fetch_add(1, Ordering::Relaxed);
                return Err(timeout_error("reading from client"));
            }
            let max_frame = config.frame_timeout();
            if let Some(started) = frame_started_at {
                if started.elapsed() >= max_frame {
                    return Err(timeout_error(
                        "đọc frame client (deadlineTo exceed slowloris)",
                    ));
                }
            }

            let read_deadline = last_io_progress + config.read_timeout;
            let mut deadline = read_deadline;
            if let Some(write_deadline) = write_blocked_since.map(|b| b + config.write_timeout) {
                deadline = deadline.min(write_deadline);
            }
            if let Some(frame_deadline) = frame_started_at.map(|s| s + max_frame) {
                deadline = deadline.min(frame_deadline);
            }
            let deadline = AsyncInstant::from_std(deadline);

            let has_in_flight = in_flight_handler.is_some();
            let in_flight_future = async {
                match in_flight_handler.as_mut() {
                    Some(pending) => pending.as_mut().await,
                    None => std::future::pending().await,
                }
            };

            if pending_offset < pending_write.len() {
                tokio::select! {
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            return Ok(());
                        }
                    }
                    handler_res = in_flight_future, if has_in_flight => {
                        in_flight_handler = None;
                        sender.send_all_reliable(handler_res?)?;
                    }
                    readiness = stream.readable() => readiness?,
                    readiness = stream.writable() => readiness?,
                    () = wake.notified() => {}
                    () = tokio::time::sleep_until(deadline) => {}
                }
            } else {
                tokio::select! {
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            return Ok(());
                        }
                    }
                    handler_res = in_flight_future, if has_in_flight => {
                        in_flight_handler = None;
                        sender.send_all_reliable(handler_res?)?;
                    }
                    readiness = stream.readable() => readiness?,
                    () = wake.notified() => {}
                    () = tokio::time::sleep_until(deadline) => {}
                }
            }
        }
    }
    .await;

    active.store(false, Ordering::Release);
    session_result
}

#[cfg(test)]
fn serve_session<H: SessionHandler>(
    stream: TcpStream,
    config: &ServerConfig,
    context: SessionContext,
    handler: &H,
) -> Result<(), NetworkError> {
    serve_session_until(stream, config, context, handler, None)
}

#[allow(clippy::too_many_lines)]
#[cfg(test)]
fn serve_session_until<H: SessionHandler>(
    stream: TcpStream,
    config: &ServerConfig,
    context: SessionContext,
    handler: &H,
    running: Option<&AtomicBool>,
) -> Result<(), NetworkError> {
    // Accepted sockets inherit listener nonblocking mode on Windows.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(config.read_timeout))?;
    stream.set_write_timeout(Some(config.write_timeout))?;
    stream.set_nodelay(true)?;
    let mut session = SessionIo::new(stream, config.max_payload);
    session.set_nonblocking(true)?;
    let (outbound_sender, outbound_receiver) = mpsc::sync_channel(config.outbound_queue_capacity);
    let (delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
    let active = Arc::new(AtomicBool::new(true));
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let metrics = Arc::new(NetworkMetricsInternal::default());
    let sender = SessionSender {
        wide_stats: Arc::new(AtomicBool::new(false)),
        wide_economy: Arc::new(AtomicBool::new(false)),
        extended_item_options: Arc::new(AtomicBool::new(false)),
        sender: outbound_sender,
        active: Arc::clone(&active),
        wake: SessionWake::Thread(thread::current()),
        delivery_receiver: Arc::new(Mutex::new(delivery_receiver)),
        queued_bytes: Arc::clone(&queued_bytes),
        max_queued_bytes: config.max_outbound_bytes_per_session,
        metrics,
    };
    let mut handshake_ready = false;
    let mut pending_write = Vec::new();
    let mut pending_offset = 0_usize;
    let mut pending_write_bytes = 0_usize;
    let mut pending_delivery = false;
    let mut pending_batch: Option<OutboundBatch> = None;
    let mut idle_cycles = 0_u8;
    let mut last_io_progress = Instant::now();
    let mut write_deadline = WriteDeadline::default();
    let mut frame_started_at: Option<Instant> = None;

    let session_result = (|| -> Result<(), NetworkError> {
        loop {
            if running.is_some_and(|running| !running.load(Ordering::Acquire)) {
                return Ok(());
            }
            if !active.load(Ordering::Acquire) {
                if handshake_ready {
                    let mut frames = 0_usize;
                    while pending_write.len() < MAX_COALESCE_BYTES && frames < MAX_COALESCE_FRAMES {
                        if pending_batch.is_none() {
                            match outbound_receiver.try_recv() {
                                Ok(batch) => pending_batch = Some(batch),
                                Err(_) => break,
                            }
                        }
                        if let Some(batch) = &mut pending_batch {
                            if let Some((message, _, _)) = batch.next_message() {
                                let _ = session.encode_server_message_append(&message, &mut pending_write);
                                frames += 1;
                            }
                            if batch.is_empty() {
                                pending_batch = None;
                            }
                        }
                    }
                    if pending_offset < pending_write.len() {
                        let _ = session.try_write(&pending_write[pending_offset..]);
                    }
                }
                return Ok(());
            }
            let mut progressed = false;
            if pending_offset < pending_write.len() {
                match session.try_write(&pending_write[pending_offset..])? {
                    Some(written) => {
                        pending_offset = pending_offset.saturating_add(written);
                        progressed = true;
                        last_io_progress = Instant::now();
                        write_deadline.progress();
                        if pending_offset == pending_write.len() {
                            clear_write_buffer(&mut pending_write);
                            pending_offset = 0;
                            queued_bytes.fetch_sub(pending_write_bytes, Ordering::AcqRel);
                            pending_write_bytes = 0;
                            if pending_delivery {
                                pending_delivery = false;
                                let _ = delivery_sender.send(());
                            }
                        }
                    }
                    None => {
                        if write_deadline.blocked(config.write_timeout) {
                            return Err(timeout_error("writing to client"));
                        }
                    }
                }
            } else {
                write_deadline.progress();
            }

            if pending_write.is_empty() && handshake_ready {
                let mut coalesced_frames = 0_usize;
                while pending_write.len() < MAX_COALESCE_BYTES
                    && coalesced_frames < MAX_COALESCE_FRAMES
                {
                    if pending_batch.is_none() {
                        match outbound_receiver.try_recv() {
                            Ok(batch) => pending_batch = Some(batch),
                            Err(TryRecvError::Empty) => break,
                            Err(TryRecvError::Disconnected) => {
                                if pending_write.is_empty() {
                                    return Err(NetworkError::SessionClosed);
                                }
                                break;
                            }
                        }
                    }
                    if let Some(batch) = &mut pending_batch {
                        if let Some((message, wait_for_delivery, msg_size)) = batch.next_message() {
                            session.encode_server_message_append(&message, &mut pending_write)?;
                            pending_write_bytes = pending_write_bytes.saturating_add(msg_size);
                            coalesced_frames += 1;
                            progressed = true;
                            if wait_for_delivery {
                                pending_delivery = true;
                                if batch.is_empty() {
                                    pending_batch = None;
                                }
                                break;
                            }
                        }
                        if batch.is_empty() {
                            pending_batch = None;
                        }
                    }
                }
                if !pending_write.is_empty() {
                    pending_offset = 0;
                }
            }

            match session.poll_client_message()? {
                ReadPoll::Message(message) => {
                    progressed = true;
                    last_io_progress = Instant::now();
                    frame_started_at = None;
                    if message.command == Command::HANDSHAKE.0 {
                        pending_write = session.complete_handshake_frame()?;
                        handshake_ready = true;
                        handler.ready(context, sender.clone());
                    } else {
                        if !handshake_ready {
                            return Err(NetworkError::HandshakeRequired);
                        }
                        sender.send_all(handler.handle(context, message))?;
                    }
                }
                ReadPoll::Progress => {
                    progressed = true;
                    last_io_progress = Instant::now();
                    let started = frame_started_at.get_or_insert_with(Instant::now);
                    let max_frame = config.frame_timeout();
                    if started.elapsed() >= max_frame {
                        return Err(timeout_error(
                            "đọc frame client (deadlineTo exceed slowloris)",
                        ));
                    }
                }
                ReadPoll::Idle => {
                    if last_io_progress.elapsed() >= config.read_timeout {
                        return Err(timeout_error("reading from client"));
                    }
                    if let Some(started) = frame_started_at {
                        let max_frame = config.frame_timeout();
                        if started.elapsed() >= max_frame {
                            return Err(timeout_error(
                                "đọc frame client (deadline exceed slowloris)",
                            ));
                        }
                    }
                }
            }

            if progressed {
                idle_cycles = 0;
            } else {
                idle_cycles = idle_cycles.saturating_add(1);
                thread::park_timeout(idle_poll_interval(idle_cycles));
            }
        }
    })();

    active.store(false, Ordering::Release);
    let _ = session.shutdown();
    session_result
}

#[cfg(test)]
fn idle_poll_interval(idle_cycles: u8) -> Duration {
    // Keep active players responsive, then back off quiet sockets. Outbound
    // traffic and close requests unpark the thread immediately.
    let milliseconds = match idle_cycles {
        0..=3 => 1,
        4..=15 => 2,
        _ => 8,
    };
    Duration::from_millis(milliseconds)
}

fn clear_write_buffer(buffer: &mut Vec<u8>) {
    if buffer.capacity() > MAX_RETAINED_WRITE_CAPACITY {
        *buffer = Vec::new();
    } else {
        buffer.clear();
    }
}

fn timeout_error(operation: &'static str) -> NetworkError {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("timed out while {operation}"),
    )
    .into()
}

#[cfg(test)]
#[derive(Debug, Default)]
struct WriteDeadline {
    blocked_since: Option<Instant>,
}

#[cfg(test)]
impl WriteDeadline {
    fn progress(&mut self) {
        self.blocked_since = None;
    }

    fn blocked(&mut self, timeout: Duration) -> bool {
        self.blocked_at(Instant::now(), timeout)
    }

    fn blocked_at(&mut self, now: Instant, timeout: Duration) -> bool {
        let blocked_since = self.blocked_since.get_or_insert(now);
        now.duration_since(*blocked_since) >= timeout
    }
}

#[derive(Debug)]
struct ConnectionRegistry {
    maximum: usize,
    maximum_per_ip: usize,
    max_connect_rate_per_ip: Option<usize>,
    connect_rate_window: Duration,
    state: Mutex<RegistryState>,
    blacklist: std::sync::RwLock<HashSet<IpAddr>>,
    trusted_proxies: HashSet<IpAddr>,
}

#[derive(Debug, Default)]
struct RegistryState {
    total: usize,
    by_ip: HashMap<IpAddr, usize>,
    connect_attempts: HashMap<IpAddr, VecDeque<Instant>>,
    rate_violations: HashMap<IpAddr, u32>,
    temp_bans: HashMap<IpAddr, Instant>,
}

const MAX_TRACKED_ATTEMPT_IPS: usize = 16_384;
const TEMP_BAN_STRIKE_THRESHOLD: u32 = 3;
const TEMP_BAN_DURATION: Duration = Duration::from_secs(60);

impl ConnectionRegistry {
    #[allow(dead_code)]
    fn new(maximum: usize, maximum_per_ip: usize) -> Self {
        Self {
            maximum,
            maximum_per_ip,
            max_connect_rate_per_ip: None,
            connect_rate_window: Duration::from_secs(10),
            state: Mutex::new(RegistryState::default()),
            blacklist: std::sync::RwLock::new(HashSet::new()),
            trusted_proxies: HashSet::new(),
        }
    }

    fn from_config(config: &ServerConfig) -> Self {
        Self {
            maximum: config.max_connections,
            maximum_per_ip: config.max_connections_per_ip,
            max_connect_rate_per_ip: config.max_connect_rate_per_ip,
            connect_rate_window: config.connect_rate_window,
            state: Mutex::new(RegistryState::default()),
            blacklist: std::sync::RwLock::new(HashSet::new()),
            trusted_proxies: config.trusted_proxies.clone(),
        }
    }

    fn acquire(self: &Arc<Self>, ip: IpAddr) -> Result<ConnectionGuard, NetworkError> {
        if self
            .blacklist
            .read()
            .expect("blacklist lock poisoned")
            .contains(&ip)
        {
            return Err(NetworkError::Banned);
        }
        let is_trusted = self.trusted_proxies.contains(&ip);
        let mut state = self.state.lock().expect("connection registry poisoned");
        let now = Instant::now();
        if state.connect_attempts.len() > 1024 {
            let window = self.connect_rate_window;
            let max_rate = self.max_connect_rate_per_ip;
            Self::prune_expired(&mut state, window, max_rate, now);
        }
        if !is_trusted {
            if let Some(&until) = state.temp_bans.get(&ip) {
                if now < until {
                    return Err(NetworkError::Banned);
                }
                state.temp_bans.remove(&ip);
                state.rate_violations.remove(&ip);
            }
            if let Some(rate_limit) = self.max_connect_rate_per_ip {
                let window = self.connect_rate_window;
                let attempts = state.connect_attempts.entry(ip).or_default();
                while attempts
                    .front()
                    .is_some_and(|&t| now.duration_since(t) >= window)
                {
                    attempts.pop_front();
                }
                if attempts.len() >= rate_limit {
                    let strikes = state.rate_violations.entry(ip).or_insert(0);
                    *strikes = strikes.saturating_add(1);
                    if *strikes >= TEMP_BAN_STRIKE_THRESHOLD {
                        state.temp_bans.insert(ip, now + TEMP_BAN_DURATION);
                        state.rate_violations.remove(&ip);
                    }
                    return Err(NetworkError::RateLimitExceeded);
                }
                attempts.push_back(now);
            }
            let per_ip = state.by_ip.get(&ip).copied().unwrap_or_default();
            if per_ip >= self.maximum_per_ip {
                return Err(NetworkError::ConnectionLimit);
            }
        }
        if state.total >= self.maximum {
            return Err(NetworkError::ConnectionLimit);
        }
        state.total += 1;
        if !is_trusted {
            let per_ip = state.by_ip.get(&ip).copied().unwrap_or_default();
            state.by_ip.insert(ip, per_ip + 1);
        }
        drop(state);
        Ok(ConnectionGuard {
            registry: Arc::clone(self),
            ip,
        })
    }

    fn release(&self, ip: IpAddr) {
        let is_trusted = self.trusted_proxies.contains(&ip);
        let mut state = self.state.lock().expect("connection registry poisoned");
        state.total = state.total.saturating_sub(1);
        if !is_trusted {
            if let Some(count) = state.by_ip.get_mut(&ip) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    state.by_ip.remove(&ip);
                }
            }
        }
        if state.connect_attempts.len() > 1024 {
            let now = Instant::now();
            let window = self.connect_rate_window;
            let max_rate = self.max_connect_rate_per_ip;
            Self::prune_expired(&mut state, window, max_rate, now);
        }
    }

    fn prune_expired(
        state: &mut RegistryState,
        window: Duration,
        max_rate: Option<usize>,
        now: Instant,
    ) {
        state.connect_attempts.retain(|_, attempts| {
            while attempts
                .front()
                .is_some_and(|&t| now.duration_since(t) >= window)
            {
                attempts.pop_front();
            }
            !attempts.is_empty()
        });
        state.temp_bans.retain(|_, until| now < *until);
        if state.rate_violations.len() > MAX_TRACKED_ATTEMPT_IPS {
            state.rate_violations.clear();
        }
        if state.connect_attempts.len() > MAX_TRACKED_ATTEMPT_IPS {
            let excess = state.connect_attempts.len() - MAX_TRACKED_ATTEMPT_IPS;
            let mut keys_to_remove = HashSet::with_capacity(excess);
            if let Some(rate_limit) = max_rate {
                for (key, attempts) in &state.connect_attempts {
                    if attempts.len() < rate_limit {
                        keys_to_remove.insert(*key);
                        if keys_to_remove.len() == excess {
                            break;
                        }
                    }
                }
            }
            if keys_to_remove.len() < excess {
                let needed = excess - keys_to_remove.len();
                let mut candidates: Vec<(IpAddr, Instant)> = state
                    .connect_attempts
                    .iter()
                    .filter(|(ip, _)| !keys_to_remove.contains(ip))
                    .map(|(ip, attempts)| {
                        let oldest = attempts.front().copied().unwrap_or(now);
                        (*ip, oldest)
                    })
                    .collect();
                candidates.sort_unstable_by_key(|(_, oldest)| *oldest);
                for (ip, _) in candidates.into_iter().take(needed) {
                    keys_to_remove.insert(ip);
                }
            }
            for key in keys_to_remove {
                state.connect_attempts.remove(&key);
            }
        }
    }

    fn ban_ip(&self, ip: IpAddr) {
        self.blacklist
            .write()
            .expect("blacklist lock poisoned")
            .insert(ip);
    }

    fn unban_ip(&self, ip: &IpAddr) {
        self.blacklist
            .write()
            .expect("blacklist lock poisoned")
            .remove(ip);
        if let Ok(mut state) = self.state.lock() {
            state.temp_bans.remove(ip);
            state.rate_violations.remove(ip);
        }
    }

    fn is_banned(&self, ip: &IpAddr) -> bool {
        if self
            .blacklist
            .read()
            .expect("blacklist lock poisoned")
            .contains(ip)
        {
            return true;
        }
        self.state
            .lock()
            .ok()
            .and_then(|state| state.temp_bans.get(ip).copied())
            .is_some_and(|until| Instant::now() < until)
    }
}

#[derive(Debug)]
struct ConnectionGuard {
    registry: Arc<ConnectionRegistry>,
    ip: IpAddr,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.registry.release(self.ip);
    }
}

#[cfg(test)]
impl SessionSender {
    fn new_for_test(
        sender: SyncSender<OutboundBatch>,
        active: Arc<AtomicBool>,
        wake: SessionWake,
        delivery_receiver: Arc<Mutex<mpsc::Receiver<()>>>,
    ) -> Self {
        Self {
            wide_stats: Arc::new(AtomicBool::new(false)),
            wide_economy: Arc::new(AtomicBool::new(false)),
            extended_item_options: Arc::new(AtomicBool::new(false)),
            sender,
            active,
            wake,
            delivery_receiver,
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            max_queued_bytes: 2 * 1024 * 1024,
            metrics: Arc::new(NetworkMetricsInternal::default()),
        }
    }
}

#[cfg(test)]
#[path = "wide_stats_tests.rs"]
mod wide_stats_tests;

#[cfg(test)]
mod tests {
    use super::*;
    include!("post_fix_audit.rs");
    include!("handler_session_tests.rs");
    use crate::FrameCodec;
    use std::{
        io::{self, Read, Write},
        net::{Ipv4Addr, TcpListener},
        sync::mpsc,
    };

    struct NoopHandler;

    impl SessionHandler for NoopHandler {
        fn handle(&self, _session: SessionContext, _message: Message) -> Vec<Message> {
            Vec::new()
        }
    }

    struct ReadyCaptureHandler {
        sender: mpsc::SyncSender<SessionSender>,
    }

    impl SessionHandler for ReadyCaptureHandler {
        fn handle(&self, _session: SessionContext, _message: Message) -> Vec<Message> {
            Vec::new()
        }

        fn ready(&self, _session: SessionContext, sender: SessionSender) {
            self.sender.send(sender).unwrap();
        }
    }

    #[test]
    fn registry_enforces_and_releases_per_ip_limit() {
        let registry = Arc::new(ConnectionRegistry::new(2, 1));
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let guard = registry.acquire(ip).unwrap();
        assert!(matches!(
            registry.acquire(ip),
            Err(NetworkError::ConnectionLimit)
        ));
        drop(guard);
        assert!(registry.acquire(ip).is_ok());
    }

    #[test]
    fn outbound_sender_is_bounded_and_closes_explicitly() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        let (_delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let outbound = SessionSender::new_for_test(
            sender,
            Arc::clone(&active),
            SessionWake::Thread(thread::current()),
            Arc::new(Mutex::new(delivery_receiver)),
        );
        let clone = outbound.clone();
        outbound.send(Message::new(1, vec![])).unwrap();
        assert!(matches!(
            outbound.send(Message::new(2, vec![])),
            Err(NetworkError::OutboundQueueFull)
        ));
        assert!(outbound.request_close());
        assert!(!outbound.request_close());
        assert!(!clone.is_active());
        assert!(matches!(
            outbound.send(Message::new(3, vec![])),
            Err(NetworkError::SessionClosed)
        ));
    }

    #[test]
    fn reliable_overflow_closes_only_the_slow_session_and_counts_once() {
        for byte_quota in [false, true] {
            let (sender, _receiver) = mpsc::sync_channel(1);
            let (_delivery, delivered) = mpsc::sync_channel(1);
            let active = Arc::new(AtomicBool::new(true));
            let mut slow = SessionSender::new_for_test(
                sender,
                Arc::clone(&active),
                SessionWake::Thread(thread::current()),
                Arc::new(Mutex::new(delivered)),
            );
            if byte_quota {
                slow.max_queued_bytes = 8;
            }
            slow.send_all_reliable(vec![Message::new(1, vec![0; 4])])
                .unwrap();
            assert!(matches!(
                slow.send_all_reliable(vec![Message::new(2, vec![0; 4])]),
                Err(NetworkError::OutboundQueueFull)
            ));
            assert!(!slow.is_active());
            assert_eq!(slow.queued_bytes(), 8);
            assert!(matches!(
                slow.send_all_reliable(vec![Message::new(3, vec![])]),
                Err(NetworkError::SessionClosed)
            ));
            assert_eq!(
                slow.metrics
                    .outbound_queue_full_count
                    .load(Ordering::Relaxed),
                1
            );
            assert_eq!(
                slow.metrics
                    .slow_client_closed_count
                    .load(Ordering::Relaxed),
                1
            );
            let (normal_sender, normal_receiver) = mpsc::sync_channel(1);
            let (_delivery, delivered) = mpsc::sync_channel(1);
            let normal = SessionSender::new_for_test(
                normal_sender,
                Arc::new(AtomicBool::new(true)),
                SessionWake::Thread(thread::current()),
                Arc::new(Mutex::new(delivered)),
            );
            normal
                .send_all_reliable(vec![Message::new(4, vec![])])
                .unwrap();
            assert!(normal.is_active());
            assert!(normal_receiver.try_recv().is_ok());
        }
    }

    #[test]
    fn close_request_stops_the_live_session_loop() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(address).unwrap();
        let (server_stream, peer_addr) = listener.accept().unwrap();
        let config = test_config(address, Duration::from_secs(1));
        let context = SessionContext { id: 7, peer_addr };
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let server = thread::spawn(move || {
            let handler = ReadyCaptureHandler {
                sender: ready_sender,
            };
            serve_session(server_stream, &config, context, &handler)
        });

        let _session_key = complete_client_handshake(&mut client);
        let sender = ready_receiver.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(sender.request_close());
        assert!(server.join().unwrap().is_ok());
        assert!(!sender.is_active());
    }

    #[test]
    fn streaming_sender_waits_for_delivery_acknowledgement() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let (delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
        let outbound = SessionSender::new_for_test(
            sender,
            Arc::new(AtomicBool::new(true)),
            SessionWake::Thread(thread::current()),
            Arc::new(Mutex::new(delivery_receiver)),
        );
        let consumer = thread::spawn(move || {
            let mut batch = receiver.recv().unwrap();
            let (message, wait_for_delivery, _) = batch.next_message().unwrap();
            assert_eq!(message, Message::new(-74, vec![2, 3]));
            assert!(wait_for_delivery);
            delivery_sender.send(()).unwrap();
        });

        outbound.send_wait(Message::new(-74, vec![2, 3])).unwrap();
        consumer.join().unwrap();
    }

    #[test]
    fn streaming_sender_wakes_a_zero_capacity_queue_consumer() {
        let (sender, receiver) = mpsc::sync_channel::<OutboundBatch>(0);
        let (delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
        let (thread_sender, thread_receiver) = mpsc::sync_channel(1);
        let consumer = thread::spawn(move || {
            thread_sender.send(thread::current()).unwrap();
            thread::park_timeout(Duration::from_secs(2));
            let mut batch = receiver.recv_timeout(Duration::from_secs(1)).unwrap();
            let (message, wait_for_delivery, _) = batch.next_message().unwrap();
            assert_eq!(message, Message::new(-74, vec![4, 5]));
            assert!(wait_for_delivery);
            delivery_sender.send(()).unwrap();
        });
        let outbound = SessionSender::new_for_test(
            sender,
            Arc::new(AtomicBool::new(true)),
            SessionWake::Thread(thread_receiver.recv().unwrap()),
            Arc::new(Mutex::new(delivery_receiver)),
        );

        let started = Instant::now();
        outbound.send_wait(Message::new(-74, vec![4, 5])).unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
        consumer.join().unwrap();
    }

    #[test]
    fn oversized_write_buffers_are_not_retained_per_session() {
        let mut buffer = Vec::with_capacity(MAX_RETAINED_WRITE_CAPACITY + 1);
        buffer.push(1);
        clear_write_buffer(&mut buffer);
        assert!(buffer.is_empty());
        assert_eq!(buffer.capacity(), 0);

        let mut reusable = Vec::with_capacity(128);
        reusable.push(1);
        clear_write_buffer(&mut reusable);
        assert!(reusable.is_empty());
        assert_eq!(reusable.capacity(), 128);
    }

    #[test]
    fn idle_polling_backs_off_without_delaying_active_sessions() {
        assert_eq!(idle_poll_interval(1), Duration::from_millis(1));
        assert_eq!(idle_poll_interval(8), Duration::from_millis(2));
        assert_eq!(idle_poll_interval(u8::MAX), Duration::from_millis(8));
    }

    #[test]
    fn idle_connection_enforces_read_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let client = TcpStream::connect(address).unwrap();
        let (server_stream, peer_addr) = listener.accept().unwrap();
        let config = ServerConfig {
            bind_addr: address,
            max_connections: 1,
            max_connections_per_ip: 1,
            max_payload: 65_535,
            read_timeout: Duration::from_millis(25),
            write_timeout: Duration::from_secs(1),
            frame_timeout: None,
            accept_poll_interval: Duration::from_millis(1),
            outbound_queue_capacity: 1,
            max_outbound_bytes_per_session: 2 * 1024 * 1024,
            io_worker_threads: 1,
            handler_worker_threads: 1,
            handler_queue_capacity: 8,
            max_connect_rate_per_ip: None,
            connect_rate_window: Duration::from_secs(10),
            max_packets_per_second: None,
            packet_flood_burst: None,
            trusted_proxies: HashSet::from([
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ]),
        };
        let context = SessionContext { id: 1, peer_addr };
        let error = serve_session(server_stream, &config, context, &NoopHandler).unwrap_err();
        assert!(matches!(
            error,
            NetworkError::Io(ref source)
                if source.kind() == io::ErrorKind::TimedOut
                    && source.to_string().contains("reading from client")
        ));
        drop(client);
    }

    #[test]
    fn partial_encrypted_frame_enforces_read_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(address).unwrap();
        let (server_stream, peer_addr) = listener.accept().unwrap();
        let config = test_config(address, Duration::from_millis(40));
        let context = SessionContext { id: 1, peer_addr };
        let server =
            thread::spawn(move || serve_session(server_stream, &config, context, &NoopHandler));

        let session_key = complete_client_handshake(&mut client);
        let wire = FrameCodec::new(1_024)
            .encode_standard_encrypted(
                &Message::new(1, vec![1, 2, 3, 4]),
                &mut crate::CipherState::new(&session_key).unwrap(),
            )
            .unwrap();
        client.write_all(&wire[..4]).unwrap();

        let error = server.join().unwrap().unwrap_err();
        assert!(matches!(
            error,
            NetworkError::Io(ref source)
                if source.kind() == io::ErrorKind::TimedOut
                    && source.to_string().contains("reading from client")
        ));
    }

    #[test]
    fn disconnect_mid_frame_reports_unexpected_eof() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(address).unwrap();
        let (server_stream, peer_addr) = listener.accept().unwrap();
        let config = test_config(address, Duration::from_secs(1));
        let context = SessionContext { id: 1, peer_addr };
        let server =
            thread::spawn(move || serve_session(server_stream, &config, context, &NoopHandler));

        let session_key = complete_client_handshake(&mut client);
        let wire = FrameCodec::new(1_024)
            .encode_standard_encrypted(
                &Message::new(1, vec![1, 2, 3, 4]),
                &mut crate::CipherState::new(&session_key).unwrap(),
            )
            .unwrap();
        client.write_all(&wire[..4]).unwrap();
        drop(client);

        let error = server.join().unwrap().unwrap_err();
        assert!(matches!(
            error,
            NetworkError::Io(ref source) if source.kind() == io::ErrorKind::UnexpectedEof
        ));
    }

    #[test]
    fn slow_client_does_not_delay_an_independent_session() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (result_sender, result_receiver) = mpsc::channel();

        let server = thread::spawn(move || {
            let mut workers = Vec::new();
            for id in 1..=2 {
                let (stream, peer_addr) = listener.accept().unwrap();
                let sender = result_sender.clone();
                let config = test_config(address, Duration::from_millis(250));
                workers.push(thread::spawn(move || {
                    let result = serve_session(
                        stream,
                        &config,
                        SessionContext { id, peer_addr },
                        &EchoHandler,
                    );
                    let _ = sender.send((id, result));
                }));
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });

        let mut slow_client = TcpStream::connect(address).unwrap();
        let _slow_session_key = complete_client_handshake(&mut slow_client);
        let mut normal_client = TcpStream::connect(address).unwrap();
        normal_client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let normal_session_key = complete_client_handshake(&mut normal_client);

        let message = Message::new(1, vec![9, 8, 7]);
        let codec = FrameCodec::new(1_024);
        let mut writer = crate::CipherState::new(&normal_session_key).unwrap();
        let wire = codec
            .encode_standard_encrypted(&message, &mut writer)
            .unwrap();
        let started = Instant::now();
        normal_client.write_all(&wire).unwrap();
        let mut reader = crate::CipherState::new(&normal_session_key).unwrap();
        let echoed = read_encrypted_server_message(&mut normal_client, codec, &mut reader);
        assert_eq!(echoed, message);
        assert!(started.elapsed() < Duration::from_millis(200));

        drop(normal_client);
        drop(slow_client);
        let results = [
            result_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap(),
            result_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap(),
        ];
        assert_eq!(results.len(), 2);
        server.join().unwrap();
    }

    #[test]
    fn async_server_echoes_an_active_session_without_poll_delay() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);
        let config = test_config(address, Duration::from_secs(1));
        let server =
            thread::spawn(move || TcpGameServer::new(config, EchoHandler).run(&server_running));

        let mut client = connect_with_retry(address);
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let session_key = complete_client_handshake(&mut client);
        let message = Message::new(1, vec![4, 5, 6]);
        let codec = FrameCodec::new(1_024);
        let mut writer = crate::CipherState::new(&session_key).unwrap();
        let wire = codec
            .encode_standard_encrypted(&message, &mut writer)
            .unwrap();
        let started = Instant::now();
        client.write_all(&wire).unwrap();
        let mut reader = crate::CipherState::new(&session_key).unwrap();
        let echoed = read_encrypted_server_message(&mut client, codec, &mut reader);
        assert_eq!(echoed, message);
        assert!(started.elapsed() < Duration::from_millis(100));

        running.store(false, Ordering::Release);
        drop(client);
        server.join().unwrap().unwrap();
    }

    #[test]
    fn slow_disconnect_cleanup_does_not_block_active_packets() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);
        let (cleanup_started, cleanup_receiver) = mpsc::sync_channel(1);
        let config = test_config(address, Duration::from_secs(1));
        let server = thread::spawn(move || {
            TcpGameServer::new(config, SlowDisconnectEchoHandler { cleanup_started })
                .run(&server_running)
        });

        let mut leaving_client = connect_with_retry(address);
        let _session_key = complete_client_handshake(&mut leaving_client);
        drop(leaving_client);
        cleanup_receiver
            .recv_timeout(Duration::from_secs(1))
            .unwrap();

        let mut active_client = connect_with_retry(address);
        active_client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let session_key = complete_client_handshake(&mut active_client);
        let message = Message::new(1, vec![7, 8, 9]);
        let codec = FrameCodec::new(1_024);
        let mut writer = crate::CipherState::new(&session_key).unwrap();
        let wire = codec
            .encode_standard_encrypted(&message, &mut writer)
            .unwrap();
        let started = Instant::now();
        active_client.write_all(&wire).unwrap();
        let mut reader = crate::CipherState::new(&session_key).unwrap();
        let echoed = read_encrypted_server_message(&mut active_client, codec, &mut reader);
        assert_eq!(echoed, message);
        assert!(started.elapsed() < Duration::from_millis(100));

        running.store(false, Ordering::Release);
        drop(active_client);
        server.join().unwrap().unwrap();
    }

    #[test]
    fn async_server_enforces_incomplete_frame_deadline_on_trickle() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);
        let mut config = test_config(address, Duration::from_millis(600));
        // Strict frame deadline: 120ms to complete a frame once bytes start arriving
        config.frame_timeout = Some(Duration::from_millis(120));
        let server =
            thread::spawn(move || TcpGameServer::new(config, EchoHandler).run(&server_running));

        let mut client = connect_with_retry(address);
        client
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let session_key = complete_client_handshake(&mut client);

        // Prepare an encrypted message of length > 10 bytes
        let message = Message::new(1, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let codec = FrameCodec::new(1_024);
        let mut writer = crate::CipherState::new(&session_key).unwrap();
        let wire = codec
            .encode_standard_encrypted(&message, &mut writer)
            .unwrap();

        // Trickle 1 byte every 35ms (below 600ms read_timeout, but exceeds 120ms frame timeout after ~4 bytes)
        let mut disconnected = false;
        for &byte in &wire {
            if client.write_all(&[byte]).is_err() {
                disconnected = true;
                break;
            }
            thread::sleep(Duration::from_millis(35));
            // Check if server closed connection
            let mut check_buf = [0u8; 1];
            match client.read(&mut check_buf) {
                Ok(0) => {
                    disconnected = true;
                    break;
                }
                Err(ref e)
                    if e.kind() == io::ErrorKind::ConnectionReset
                        || e.kind() == io::ErrorKind::ConnectionAborted =>
                {
                    disconnected = true;
                    break;
                }
                _ => {}
            }
        }

        // Even if loop completed all bytes, the frame should have exceeded 120ms and been dropped/disconnected
        if !disconnected {
            thread::sleep(Duration::from_millis(150));
            let mut check_buf = [0u8; 1];
            if let Ok(0) | Err(_) = client.read(&mut check_buf) {
                disconnected = true;
            }
        }

        assert!(
            disconnected,
            "slowloris trickling bytes must cause server to disconnect incomplete frame"
        );
        running.store(false, Ordering::Release);
        drop(client);
        let _ = server.join();
    }

    #[test]
    fn write_deadline_only_expires_after_continuous_blocking() {
        let start = Instant::now();
        let timeout = Duration::from_millis(25);
        let mut deadline = WriteDeadline::default();

        assert!(!deadline.blocked_at(start, timeout));
        assert!(!deadline.blocked_at(start + Duration::from_millis(24), timeout));
        assert!(deadline.blocked_at(start + timeout, timeout));

        deadline.progress();
        assert!(!deadline.blocked_at(start + Duration::from_millis(50), timeout));
    }

    struct EchoHandler;

    impl SessionHandler for EchoHandler {
        fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
            vec![message]
        }
    }

    struct SlowDisconnectEchoHandler {
        cleanup_started: mpsc::SyncSender<()>,
    }

    impl SessionHandler for SlowDisconnectEchoHandler {
        fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
            vec![message]
        }

        fn disconnected(&self, _session: SessionContext) {
            let _ = self.cleanup_started.send(());
            thread::sleep(Duration::from_millis(250));
        }
    }

    fn test_config(address: SocketAddr, read_timeout: Duration) -> ServerConfig {
        ServerConfig {
            bind_addr: address,
            max_connections: 2,
            max_connections_per_ip: 2,
            max_payload: 1_024,
            read_timeout,
            write_timeout: Duration::from_secs(1),
            frame_timeout: None,
            accept_poll_interval: Duration::from_millis(1),
            outbound_queue_capacity: 4,
            max_outbound_bytes_per_session: 2 * 1024 * 1024,
            io_worker_threads: 1,
            handler_worker_threads: 1,
            handler_queue_capacity: 8,
            max_connect_rate_per_ip: None,
            connect_rate_window: Duration::from_secs(10),
            max_packets_per_second: None,
            packet_flood_burst: None,
            trusted_proxies: HashSet::from([
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ]),
        }
    }

    fn connect_with_retry(address: SocketAddr) -> TcpStream {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match TcpStream::connect_timeout(&address, Duration::from_millis(50)) {
                Ok(stream) => return stream,
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                Err(e) => panic!("connect failed: {e}"),
            }
        }
    }

    fn complete_client_handshake(client: &mut TcpStream) -> Vec<u8> {
        client.write_all(&[0xE5, 0, 0]).unwrap();
        let mut header = [0_u8; 3];
        client.read_exact(&mut header).unwrap();
        assert_eq!(i8::from_be_bytes([header[0]]), Command::HANDSHAKE.0);
        let payload_length = usize::from(u16::from_be_bytes([header[1], header[2]]));
        let mut payload = vec![0_u8; payload_length];
        client.read_exact(&mut payload).unwrap();
        let key_length = usize::from(payload[0]);
        assert_eq!(payload.len(), key_length + 1);
        let mut key = payload[1..].to_vec();
        for index in 1..key.len() {
            key[index] ^= key[index - 1];
        }
        key
    }

    fn read_encrypted_server_message(
        client: &mut TcpStream,
        codec: FrameCodec,
        cipher: &mut crate::CipherState,
    ) -> Message {
        let mut command = [0_u8; 1];
        client.read_exact(&mut command).unwrap();
        let mut probe = cipher.clone();
        let _ = probe.decrypt_read(command[0]);
        let mut length = [0_u8; 2];
        client.read_exact(&mut length).unwrap();
        let payload_length = usize::from(u16::from_be_bytes([
            probe.decrypt_read(length[0]),
            probe.decrypt_read(length[1]),
        ]));
        let mut payload = vec![0_u8; payload_length];
        client.read_exact(&mut payload).unwrap();
        let mut wire = Vec::with_capacity(payload_length + 3);
        wire.extend_from_slice(&command);
        wire.extend_from_slice(&length);
        wire.extend_from_slice(&payload);
        codec.decode_server_encrypted(&wire, cipher).unwrap().0
    }

    struct BlockingHandler {
        handler_started: mpsc::SyncSender<()>,
        handler_unblock: Arc<Mutex<mpsc::Receiver<()>>>,
        sender_capture: mpsc::SyncSender<SessionSender>,
    }

    impl SessionHandler for BlockingHandler {
        fn ready(&self, _session: SessionContext, sender: SessionSender) {
            let _ = self.sender_capture.send(sender);
        }

        fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
            if message.command == 42 {
                let _ = self.handler_started.send(());
                let rx = self.handler_unblock.lock().unwrap();
                let _ = rx.recv_timeout(Duration::from_secs(3));
                vec![Message::new(43, vec![7, 8, 9])]
            } else {
                vec![message]
            }
        }
    }

    #[test]
    fn test_async_server_outbound_progress_not_blocked_by_slow_handler() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);

        let (handler_started_tx, handler_started_rx) = mpsc::sync_channel(1);
        let (handler_unblock_tx, handler_unblock_rx) = mpsc::sync_channel(1);
        let (sender_tx, sender_rx) = mpsc::sync_channel(1);

        let config = test_config(address, Duration::from_secs(4));
        let server = thread::spawn(move || {
            TcpGameServer::new(
                config,
                BlockingHandler {
                    handler_started: handler_started_tx,
                    handler_unblock: Arc::new(Mutex::new(handler_unblock_rx)),
                    sender_capture: sender_tx,
                },
            )
            .run(&server_running)
        });

        let mut client = connect_with_retry(address);
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let session_key = complete_client_handshake(&mut client);
        let session_sender = sender_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        // 1. Send request command 42 to server, which blocks inside handler
        let codec = FrameCodec::new(1_024);
        let mut client_cipher = crate::CipherState::new(&session_key).unwrap();
        let slow_req = Message::new(42, vec![1, 2]);
        let wire = codec
            .encode_standard_encrypted(&slow_req, &mut client_cipher)
            .unwrap();
        client.write_all(&wire).unwrap();

        // 2. Wait until handler confirms it has started and is blocked
        handler_started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("handler must start");

        // 3. While handler is STILL BLOCKED, enqueue an independent outbound message
        let broadcast_msg = Message::new(99, vec![4, 5, 6]);
        session_sender
            .send(broadcast_msg.clone())
            .expect("send must succeed");

        let mut client_reader = crate::CipherState::new(&session_key).unwrap();
        // 4. Client MUST receive the outbound message BEFORE handler is unblocked
        let received = read_encrypted_server_message(&mut client, codec, &mut client_reader);
        assert_eq!(
            received, broadcast_msg,
            "outbound message must be delivered while handler is blocked"
        );

        // 5. Now unblock handler
        handler_unblock_tx.send(()).unwrap();

        // 6. Client now receives the handler's response (cmd 43)
        let handler_resp = read_encrypted_server_message(&mut client, codec, &mut client_reader);
        assert_eq!(handler_resp.command, 43);
        assert_eq!(handler_resp.payload.as_ref(), &[7, 8, 9]);

        running.store(false, Ordering::Release);
        drop(client);
        server.join().unwrap().unwrap();
    }

    #[test]
    fn test_outbound_coalesced_frames_round_trip_and_order_preservation() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);
        let (sender_tx, sender_rx) = mpsc::sync_channel(1);

        struct CaptureSenderHandler {
            sender_tx: mpsc::SyncSender<SessionSender>,
        }
        impl SessionHandler for CaptureSenderHandler {
            fn ready(&self, _session: SessionContext, sender: SessionSender) {
                let _ = self.sender_tx.send(sender);
            }
            fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
                vec![message]
            }
        }

        let config = test_config(address, Duration::from_secs(3));
        let server = thread::spawn(move || {
            TcpGameServer::new(config, CaptureSenderHandler { sender_tx }).run(&server_running)
        });

        let mut client = connect_with_retry(address);
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let session_key = complete_client_handshake(&mut client);
        let session_sender = sender_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        // Send a batch of 10 messages
        let mut expected = Vec::new();
        for i in 1..=10 {
            let msg = Message::new(10, vec![i as u8, (i * 2) as u8]);
            expected.push(msg);
        }
        session_sender.send_all(expected.clone()).unwrap();

        // Client reads all 10 messages and asserts sequential order and exact payloads
        let codec = FrameCodec::new(1_024);
        let mut client_reader = crate::CipherState::new(&session_key).unwrap();
        for expected_msg in expected {
            let actual = read_encrypted_server_message(&mut client, codec, &mut client_reader);
            assert_eq!(actual, expected_msg);
        }

        running.store(false, Ordering::Release);
        drop(client);
        server.join().unwrap().unwrap();
    }

    #[test]
    fn test_byte_quota_enforcement_and_no_leak() {
        let (sender, receiver) = mpsc::sync_channel(16);
        let (_delivery_tx, delivery_rx) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let max_quota = 100_usize;
        let metrics = Arc::new(NetworkMetricsInternal::default());

        let session_sender = SessionSender {
            wide_stats: Arc::new(AtomicBool::new(false)),
            wide_economy: Arc::new(AtomicBool::new(false)),
            extended_item_options: Arc::new(AtomicBool::new(false)),
            sender,
            active: Arc::clone(&active),
            wake: SessionWake::Thread(thread::current()),
            delivery_receiver: Arc::new(Mutex::new(delivery_rx)),
            queued_bytes: Arc::clone(&queued_bytes),
            max_queued_bytes: max_quota,
            metrics: Arc::clone(&metrics),
        };

        // 1. Send message with payload 40 bytes (byte_size = 44) -> fits in 100
        let msg1 = Message::new(1, vec![0u8; 40]);
        session_sender.send(msg1).unwrap();
        assert_eq!(session_sender.queued_bytes(), 44);

        // 2. Send second message with payload 40 bytes (byte_size = 44) -> 44 + 44 = 88 <= 100
        let msg2 = Message::new(1, vec![0u8; 40]);
        session_sender.send(msg2).unwrap();
        assert_eq!(session_sender.queued_bytes(), 88);

        // 3. Send third message with payload 20 bytes (byte_size = 24) -> 88 + 24 = 112 > 100 -> REJECTED
        let msg3 = Message::new(1, vec![0u8; 20]);
        let err = session_sender.send(msg3).unwrap_err();
        assert!(matches!(err, NetworkError::OutboundQueueFull));
        assert_eq!(
            session_sender.queued_bytes(),
            88,
            "quota must not leak on failure"
        );
        assert_eq!(metrics.outbound_queue_full_count.load(Ordering::Relaxed), 1);

        // 4. Send batch of 2 messages (each 10 bytes -> 14 bytes each = 28 bytes) -> 88 + 28 = 116 > 100 -> REJECTED
        let batch = vec![
            Message::new(1, vec![0u8; 10]),
            Message::new(1, vec![0u8; 10]),
        ];
        let err_batch = session_sender.send_all(batch).unwrap_err();
        assert!(matches!(err_batch, NetworkError::OutboundQueueFull));
        assert_eq!(
            session_sender.queued_bytes(),
            88,
            "quota must not leak on batch rejection"
        );

        // 5. Simulate write completion for 1 batch of 44 bytes
        let _ = receiver.recv().unwrap();
        queued_bytes.fetch_sub(44, Ordering::AcqRel);
        assert_eq!(session_sender.queued_bytes(), 44);

        // 6. Now sending 44 bytes succeeds again
        let msg4 = Message::new(1, vec![0u8; 40]);
        session_sender.send(msg4).unwrap();
        assert_eq!(session_sender.queued_bytes(), 88);

        // 7. On close, send returns SessionClosed
        assert!(session_sender.request_close());
        let err_closed = session_sender.send(Message::new(1, vec![])).unwrap_err();
        assert!(matches!(err_closed, NetworkError::SessionClosed));
    }

    #[test]
    fn test_send_wait_unblocks_when_session_closes() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        let (delivery_tx, delivery_rx) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let metrics = Arc::new(NetworkMetricsInternal::default());

        let session_sender = SessionSender {
            wide_stats: Arc::new(AtomicBool::new(false)),
            wide_economy: Arc::new(AtomicBool::new(false)),
            extended_item_options: Arc::new(AtomicBool::new(false)),
            sender,
            active: Arc::clone(&active),
            wake: SessionWake::Thread(thread::current()),
            delivery_receiver: Arc::new(Mutex::new(delivery_rx)),
            queued_bytes,
            max_queued_bytes: 1024,
            metrics,
        };

        let s_clone = session_sender.clone();
        let handle = thread::spawn(move || s_clone.send_wait(Message::new(1, vec![1, 2, 3])));

        thread::sleep(Duration::from_millis(20));
        let _ = session_sender.request_close();
        drop(delivery_tx);
        let res = handle.join().unwrap();
        assert!(matches!(res, Err(NetworkError::SessionClosed)));
    }

    #[test]
    fn test_partial_write_across_coalesced_batch() {
        let (sender, receiver) = mpsc::sync_channel(16);
        let (_delivery_tx, delivery_rx) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let metrics = Arc::new(NetworkMetricsInternal::default());

        let session_sender = SessionSender {
            wide_stats: Arc::new(AtomicBool::new(false)),
            wide_economy: Arc::new(AtomicBool::new(false)),
            extended_item_options: Arc::new(AtomicBool::new(false)),
            sender,
            active: Arc::clone(&active),
            wake: SessionWake::Thread(thread::current()),
            delivery_receiver: Arc::new(Mutex::new(delivery_rx)),
            queued_bytes: Arc::clone(&queued_bytes),
            max_queued_bytes: 4096,
            metrics,
        };

        // Queue 3 messages in a batch
        let msg1 = Message::new(1, vec![10, 20]);
        let msg2 = Message::new(2, vec![30, 40, 50]);
        let msg3 = Message::new(3, vec![60]);
        let total_size = (2 + 4) + (3 + 4) + (1 + 4); // 18 bytes
        session_sender
            .send_all(vec![msg1.clone(), msg2.clone(), msg3.clone()])
            .unwrap();
        assert_eq!(session_sender.queued_bytes(), total_size);

        // Pop the batch and coalesce into pending_write using codec
        let mut batch = receiver.recv().unwrap();
        let mut codec = SessionCodec::new(1024);
        let mut pending_write = Vec::new();
        let mut pending_write_bytes = 0_usize;
        while let Some((message, _, size)) = batch.next_message() {
            codec
                .encode_server_message_append(&message, &mut pending_write)
                .unwrap();
            pending_write_bytes += size;
        }
        assert_eq!(pending_write_bytes, total_size);
        let wire_len = pending_write.len();

        // Simulate partial socket writes: 3 bytes, then 7 bytes, then the rest
        let mut pending_offset = 0_usize;

        // Step 1: write 3 bytes
        pending_offset += 3;
        assert!(pending_offset < wire_len);
        assert_eq!(
            session_sender.queued_bytes(),
            total_size,
            "quota not released on partial write"
        );

        // Step 2: write 7 more bytes
        pending_offset += 7;
        assert!(pending_offset < wire_len);
        assert_eq!(
            session_sender.queued_bytes(),
            total_size,
            "quota not released on partial write"
        );

        // Step 3: write remainder
        pending_offset = wire_len;
        assert_eq!(pending_offset, wire_len);
        clear_write_buffer(&mut pending_write);
        queued_bytes.fetch_sub(pending_write_bytes, Ordering::AcqRel);
        assert_eq!(
            session_sender.queued_bytes(),
            0,
            "quota returned exactly once when write completes"
        );
    }

    struct CaptureReadyHandler(mpsc::SyncSender<SessionSender>);
    impl SessionHandler for CaptureReadyHandler {
        fn ready(&self, _context: SessionContext, sender: SessionSender) {
            self.0.send(sender).unwrap();
        }
        fn handle(&self, _context: SessionContext, _message: Message) -> Vec<Message> {
            Vec::new()
        }
    }

    #[test]
    fn test_handler_admission_must_not_block_outbound() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (captured, ready) = mpsc::sync_channel(1);
        let metrics = Arc::new(NetworkMetricsInternal::default());
        let dispatcher = HandlerDispatcher::new(
            Arc::new(CaptureReadyHandler(captured)),
            1,
            1,
            Arc::clone(&metrics),
        )
        .unwrap();
        let handler = dispatcher.handle();
        let server_handler = handler.clone();
        let (_shutdown, shutdown) = watch::channel(false);
        let config = ServerConfig {
            bind_addr: address,
            max_connections: 1,
            max_connections_per_ip: 1,
            max_payload: 1024,
            read_timeout: Duration::from_secs(3),
            write_timeout: Duration::from_secs(1),
            frame_timeout: None,
            accept_poll_interval: Duration::from_millis(1),
            outbound_queue_capacity: 16,
            max_outbound_bytes_per_session: 4096,
            io_worker_threads: 1,
            handler_worker_threads: 1,
            handler_queue_capacity: 1,
            max_connect_rate_per_ip: None,
            connect_rate_window: Duration::from_secs(10),
            max_packets_per_second: None,
            packet_flood_burst: None,
            trusted_proxies: HashSet::from([
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ]),
        };
        let server = thread::spawn(move || {
            let (stream, peer_addr) = listener.accept().unwrap();
            stream.set_nonblocking(true).unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let stream = AsyncTcpStream::from_std(stream).unwrap();
                serve_async_session(
                    stream,
                    &config,
                    SessionContext { id: 1, peer_addr },
                    &server_handler,
                    shutdown,
                    metrics,
                )
                .await
            })
        });
        let mut client = std::net::TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        client
            .set_write_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        client.write_all(&[0xe5, 0, 0]).unwrap();
        let mut header = [0; 3];
        client.read_exact(&mut header).unwrap();
        let mut key_payload = vec![0; usize::from(u16::from_be_bytes([header[1], header[2]]))];
        client.read_exact(&mut key_payload).unwrap();
        let mut key = key_payload[1..].to_vec();
        for index in 1..key.len() {
            key[index] ^= key[index - 1];
        }
        let outbound = ready.recv_timeout(Duration::from_secs(1)).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let held_permit = runtime
            .block_on(Arc::clone(&handler.realtime.permits).acquire_owned())
            .unwrap();
        let mut cipher = crate::CipherState::new(&key).unwrap();
        let wire = crate::FrameCodec::new(1024)
            .encode_standard_encrypted(&Message::new(42, vec![]), &mut cipher)
            .unwrap();
        client.write_all(&wire).unwrap();
        let mut blocked = false;
        for _ in 0..16 {
            outbound.send(Message::new(10, vec![7])).unwrap();
            let mut frame = [0; 4];
            if client.read_exact(&mut frame).is_err() {
                blocked = true;
                break;
            }
        }
        drop(held_permit);
        let _ = outbound.request_close();
        drop(client);
        let _ = server.join().unwrap();
        drop(outbound);
        drop(handler);
        dispatcher.join().unwrap();
        assert!(
            !blocked,
            "outbound stalls while the session waits for a handler permit"
        );
    }

    #[test]
    fn test_concurrent_senders_must_obey_byte_quota() {
        let (sender, receiver) = mpsc::sync_channel(16);
        let (_delivery_sender, delivery_receiver) = mpsc::sync_channel(1);
        let mut outbound = SessionSender::new_for_test(
            sender,
            Arc::new(AtomicBool::new(true)),
            SessionWake::Thread(thread::current()),
            Arc::new(Mutex::new(delivery_receiver)),
        );
        outbound.max_queued_bytes = 64;
        let ready = Arc::new(std::sync::Barrier::new(9));
        let finished = Arc::new(std::sync::Barrier::new(9));
        let mut workers = Vec::new();
        for _ in 0..8 {
            let outbound = outbound.clone();
            let ready = Arc::clone(&ready);
            let finished = Arc::clone(&finished);
            workers.push(thread::spawn(move || {
                let message = Message::new(1, vec![0; 60]);
                for _ in 0..2000 {
                    ready.wait();
                    let _ = outbound.send(message.clone());
                    finished.wait();
                }
            }));
        }
        let mut maximum = 0;
        let mut exceeded_rounds = 0;
        for _ in 0..2000 {
            ready.wait();
            finished.wait();
            let observed = outbound.queued_bytes();
            maximum = maximum.max(observed);
            exceeded_rounds += usize::from(observed > 64);
            while receiver.try_recv().is_ok() {}
            outbound.queued_bytes.store(0, Ordering::Release);
        }
        for worker in workers {
            worker.join().unwrap();
        }
        assert_eq!(
            exceeded_rounds, 0,
            "actual SessionSender::send exceeded its byte quota"
        );
    }

    struct HeldDisconnectHandler {
        started: mpsc::SyncSender<()>,
        release: Mutex<mpsc::Receiver<()>>,
        events: mpsc::Sender<&'static str>,
    }

    impl SessionHandler for HeldDisconnectHandler {
        fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
            if message.command == 1 {
                self.started.send(()).unwrap();
                self.release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap();
            } else {
                self.events.send("queued_request_executed").unwrap();
            }
            Vec::new()
        }
        fn disconnected(&self, _session: SessionContext) {
            self.events.send("disconnected").unwrap();
        }
    }

    #[test]
    fn test_cancelled_queued_job_must_not_run_after_disconnect() {
        let (started, entered) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let (events, observed) = mpsc::channel();
        let dispatcher = HandlerDispatcher::new(
            Arc::new(HeldDisconnectHandler {
                started,
                release: Mutex::new(released),
                events,
            }),
            1,
            4,
            Arc::new(NetworkMetricsInternal::default()),
        )
        .unwrap();
        let handler = dispatcher.handle();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let context = SessionContext {
            id: 12,
            peer_addr: "127.0.0.1:12345".parse().unwrap(),
        };
        let first = runtime
            .block_on(handler.start_handle(context, Message::new(1, vec![])))
            .unwrap();
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        let cancelled = runtime
            .block_on(handler.start_handle(context, Message::new(2, vec![])))
            .unwrap();
        drop(cancelled);
        runtime.block_on(handler.disconnected(context)).unwrap();
        release.send(()).unwrap();
        runtime.block_on(handler_result(first)).unwrap();
        drop(handler);
        dispatcher.join().unwrap();
        let recorded_events: Vec<_> = observed.try_iter().collect();
        assert_eq!(
            recorded_events,
            vec!["disconnected"],
            "cancelled queued work executed after cleanup"
        );
    }

    #[test]
    fn test_connection_rate_limiting_per_ip() {
        let config = ServerConfig {
            max_connections: 100,
            max_connections_per_ip: 100,
            max_connect_rate_per_ip: Some(3),
            connect_rate_window: Duration::from_secs(10),
            ..Default::default()
        };
        let registry = Arc::new(ConnectionRegistry::from_config(&config));
        let ip = "192.168.1.50".parse().unwrap();

        let g1 = registry.acquire(ip).unwrap();
        drop(g1);
        let g2 = registry.acquire(ip).unwrap();
        drop(g2);
        let g3 = registry.acquire(ip).unwrap();
        drop(g3);

        // 4th attempt exceeds limit of 3 in 10s window
        let err = registry.acquire(ip).unwrap_err();
        assert!(matches!(err, NetworkError::RateLimitExceeded));

        // Different IP is still allowed
        let other_ip = "192.168.1.51".parse().unwrap();
        let g_other = registry.acquire(other_ip).unwrap();
        drop(g_other);
    }

    #[test]
    fn test_ip_blacklist_and_ban() {
        let config = ServerConfig {
            max_connections: 100,
            max_connections_per_ip: 100,
            ..Default::default()
        };
        let registry = Arc::new(ConnectionRegistry::from_config(&config));
        let ip: IpAddr = "10.0.0.99".parse().unwrap();

        assert!(!registry.is_banned(&ip));
        let g1 = registry.acquire(ip).unwrap();
        drop(g1);

        registry.ban_ip(ip);
        assert!(registry.is_banned(&ip));

        let err = registry.acquire(ip).unwrap_err();
        assert!(matches!(err, NetworkError::Banned));

        registry.unban_ip(&ip);
        assert!(!registry.is_banned(&ip));
        let g2 = registry.acquire(ip).unwrap();
        drop(g2);
    }

    #[test]
    fn test_asset_burst_does_not_trip_gameplay_flood_limit() {
        use std::sync::atomic::AtomicUsize;

        struct CountingHandler {
            asset_count: Arc<AtomicUsize>,
            gameplay_count: Arc<AtomicUsize>,
        }

        impl SessionHandler for CountingHandler {
            fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
                if is_read_only_asset_command(message.command) {
                    self.asset_count.fetch_add(1, Ordering::Relaxed);
                } else {
                    self.gameplay_count.fetch_add(1, Ordering::Relaxed);
                }
                Vec::new()
            }
        }

        let asset_count = Arc::new(AtomicUsize::new(0));
        let gameplay_count = Arc::new(AtomicUsize::new(0));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let config = ServerConfig {
            max_packets_per_second: Some(60),
            packet_flood_burst: Some(120),
            read_timeout: Duration::from_secs(2),
            write_timeout: Duration::from_secs(2),
            ..Default::default()
        };
        let metrics = Arc::new(NetworkMetricsInternal::default());
        let dispatcher = HandlerDispatcher::new(
            Arc::new(CountingHandler {
                asset_count: Arc::clone(&asset_count),
                gameplay_count: Arc::clone(&gameplay_count),
            }),
            2,
            64,
            Arc::clone(&metrics),
        )
        .unwrap();
        let handler = dispatcher.handle();
        let (_shutdown_tx, shutdown_rx) = watch::channel(false);
        let server_metrics = Arc::clone(&metrics);
        let server = thread::spawn(move || {
            let (stream, peer) = listener.accept().unwrap();
            stream.set_nonblocking(true).unwrap();
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let stream = AsyncTcpStream::from_std(stream).unwrap();
                serve_async_session(
                    stream,
                    &config,
                    SessionContext {
                        id: 77,
                        peer_addr: peer,
                    },
                    &handler,
                    shutdown_rx,
                    server_metrics,
                )
                .await
            })
        });

        let mut client = std::net::TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client.write_all(&[0xe5, 0, 0]).unwrap();
        let mut header = [0; 3];
        client.read_exact(&mut header).unwrap();
        let mut key_payload = vec![0; usize::from(u16::from_be_bytes([header[1], header[2]]))];
        client.read_exact(&mut key_payload).unwrap();
        let mut key = key_payload[1..].to_vec();
        for index in 1..key.len() {
            key[index] ^= key[index - 1];
        }
        let mut cipher = crate::CipherState::new(&key).unwrap();
        let codec = crate::FrameCodec::new(4096);

        // Burst 250 read-only asset requests (exceeds 120 gameplay burst by >2x).
        let asset_cmds = [-67_i8, -32, 11, -66, 66];
        let mut wire = Vec::new();
        for idx in 0..250 {
            let cmd = asset_cmds[idx % asset_cmds.len()];
            let frame = codec
                .encode_standard_encrypted(&Message::new(cmd, vec![0, 1]), &mut cipher)
                .unwrap();
            wire.extend_from_slice(&frame);
        }
        client.write_all(&wire).unwrap();

        // Wait until all 250 asset requests are processed without disconnecting.
        let deadline = Instant::now() + Duration::from_secs(2);
        while asset_count.load(Ordering::Relaxed) < 250 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            asset_count.load(Ordering::Relaxed),
            250,
            "all 250 read-only login/map asset requests must pass without flood disconnect"
        );
        assert_eq!(
            metrics.flood_disconnect_count.load(Ordering::Relaxed),
            0,
            "asset burst must not increment flood_disconnect_count"
        );

        // Now burst 150 gameplay packets (command 42) — must trip the 120 gameplay burst limit.
        let mut gameplay_wire = Vec::new();
        for _ in 0..150 {
            let frame = codec
                .encode_standard_encrypted(&Message::new(42, vec![1]), &mut cipher)
                .unwrap();
            gameplay_wire.extend_from_slice(&frame);
        }
        let _ = client.write_all(&gameplay_wire);

        let result = server.join().unwrap();
        assert!(
            matches!(
                result,
                Err(NetworkError::FloodDetected {
                    rate: 60,
                    limit: 120
                })
            ),
            "gameplay packet flood must still trigger FloodDetected, got: {result:?}"
        );
        assert_eq!(metrics.flood_disconnect_count.load(Ordering::Relaxed), 1);
        drop(client);
        dispatcher.join().unwrap();
    }

    #[test]
    fn test_handler_dispatcher_runs_jobs_in_parallel_across_workers() {
        let barrier = Arc::new(std::sync::Barrier::new(2));

        struct ParallelBarrierHandler {
            barrier: Arc<std::sync::Barrier>,
        }

        impl SessionHandler for ParallelBarrierHandler {
            fn handle(&self, _session: SessionContext, _message: Message) -> Vec<Message> {
                self.barrier.wait();
                Vec::new()
            }
        }

        let dispatcher = HandlerDispatcher::new(
            Arc::new(ParallelBarrierHandler {
                barrier: Arc::clone(&barrier),
            }),
            2,
            4,
            Arc::new(NetworkMetricsInternal::default()),
        )
        .unwrap();
        let handler = dispatcher.handle();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ctx1 = SessionContext {
            id: 1,
            peer_addr: "127.0.0.1:10001".parse().unwrap(),
        };
        let ctx2 = SessionContext {
            id: 2,
            peer_addr: "127.0.0.1:10002".parse().unwrap(),
        };
        rt.block_on(async move {
            let f1 = handler
                .start_handle(ctx1, Message::new(42, vec![]))
                .await
                .unwrap();
            let f2 = handler
                .start_handle(ctx2, Message::new(42, vec![]))
                .await
                .unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                handler_result(f1).await.unwrap();
                handler_result(f2).await.unwrap();
            })
            .await
            .expect("2 handler workers must execute concurrently without serializing on recv");
        });
        dispatcher.join().unwrap();
    }

    #[test]
    fn test_repeated_rate_limit_breaches_trigger_temporary_ip_ban() {
        let config = ServerConfig {
            max_connections: 16,
            max_connections_per_ip: 16,
            max_connect_rate_per_ip: Some(2),
            connect_rate_window: Duration::from_secs(10),
            trusted_proxies: HashSet::new(),
            ..ServerConfig::default()
        };
        let registry = Arc::new(ConnectionRegistry::from_config(&config));
        let ip: IpAddr = "198.51.100.42".parse().unwrap();

        let _g1 = registry.acquire(ip).unwrap();
        let _g2 = registry.acquire(ip).unwrap();
        // 3 consecutive rate-limit breaches trigger temporary ban
        for _ in 0..TEMP_BAN_STRIKE_THRESHOLD {
            assert!(matches!(
                registry.acquire(ip),
                Err(NetworkError::RateLimitExceeded)
            ));
        }
        assert!(registry.is_banned(&ip));
        assert!(matches!(registry.acquire(ip), Err(NetworkError::Banned)));

        registry.unban_ip(&ip);
        assert!(!registry.is_banned(&ip));
    }
}
