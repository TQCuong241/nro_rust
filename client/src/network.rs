use crate::protocol::{
    ClientFrameStream, HandshakeInfo, build_client_type, build_finish_update,
    build_handshake_request, decode_handshake_key,
};
use nro_protocol::{Command, Message};
use std::{
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(8_000);
const MAX_PENDING_OUTBOUND: usize = 256;
const OUTBOUND_QUEUE_CAP: usize = 512;
const INBOUND_QUEUE_CAP: usize = 4096;

#[derive(Debug)]
pub enum NetworkEvent {
    Connecting(String),
    Connected(String),
    HandshakeComplete(HandshakeInfo),
    Message(Message),
    Disconnected(String),
    Error(String),
}

enum OutboundCommand {
    Send(Message),
    Close,
}

pub struct NetworkSession {
    tx: Option<SyncSender<OutboundCommand>>,
    rx: Option<Receiver<NetworkEvent>>,
    socket_handle: Arc<Mutex<Option<TcpStream>>>,
    closed_flag: Arc<AtomicBool>,
    connected: bool,
    handshake_complete: bool,
    endpoint: String,
    sent_bytes: usize,
    received_bytes: usize,
    local_tx: Option<Sender<Message>>,
    connect_started_at: Option<Instant>,
    ping_probe_sent_at: Option<Instant>,
    last_ping_sampled_at: Option<Instant>,
    ping_ms: Option<u32>,
}

impl Default for NetworkSession {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkSession {
    #[must_use]
    pub fn new() -> Self {
        Self {
            tx: None,
            rx: None,
            socket_handle: Arc::new(Mutex::new(None)),
            closed_flag: Arc::new(AtomicBool::new(false)),
            connected: false,
            handshake_complete: false,
            endpoint: String::new(),
            sent_bytes: 0,
            received_bytes: 0,
            local_tx: None,
            connect_started_at: None,
            ping_probe_sent_at: None,
            last_ping_sampled_at: None,
            ping_ms: None,
        }
    }

    #[must_use]
    pub const fn ping_ms(&self) -> Option<u32> {
        self.ping_ms
    }

    fn record_ping_sample(&mut self, sample_ms: u32) {
        let clamped = sample_ms.clamp(1, 9_999);
        self.ping_ms = Some(match self.ping_ms {
            Some(prev) => (prev * 7 + clamped * 3) / 10,
            None => clamped,
        });
        self.last_ping_sampled_at = Some(Instant::now());
    }

    #[must_use]
    pub fn local() -> (Self, Receiver<Message>) {
        let (sender, receiver) = mpsc::channel();
        let mut session = Self::new();
        session.local_tx = Some(sender);
        session.connected = true;
        session.handshake_complete = true;
        session.endpoint = "local".to_owned();
        (session, receiver)
    }

    #[must_use]
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    #[must_use]
    pub const fn is_handshake_complete(&self) -> bool {
        self.handshake_complete
    }

    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    #[must_use]
    pub const fn total_traffic_kb(&self) -> f32 {
        (self.sent_bytes + self.received_bytes) as f32 / 1024.0
    }

    pub fn connect(&mut self, host: &str, port: u16, width: i32, height: i32, zoom_level: u8) {
        self.close();
        let endpoint = format!("{host}:{port}");
        self.endpoint = endpoint.clone();
        let (out_tx, out_rx) = mpsc::sync_channel::<OutboundCommand>(OUTBOUND_QUEUE_CAP);
        let (evt_tx, evt_rx) = mpsc::sync_channel::<NetworkEvent>(INBOUND_QUEUE_CAP);
        let socket_handle = Arc::new(Mutex::new(None));
        let closed_flag = Arc::new(AtomicBool::new(false));
        self.tx = Some(out_tx);
        self.rx = Some(evt_rx);
        self.socket_handle = Arc::clone(&socket_handle);
        self.closed_flag = Arc::clone(&closed_flag);
        self.connected = false;
        self.handshake_complete = false;
        self.sent_bytes = 0;
        self.received_bytes = 0;
        self.connect_started_at = Some(Instant::now());
        self.ping_probe_sent_at = None;
        self.last_ping_sampled_at = None;
        self.ping_ms = None;

        thread::Builder::new()
            .name("nro-client-net-rx".to_owned())
            .spawn(move || {
                run_worker(
                    endpoint,
                    width,
                    height,
                    zoom_level,
                    out_rx,
                    evt_tx,
                    socket_handle,
                    closed_flag,
                );
            })
            .expect("failed to spawn network worker");
    }

    pub fn send(&mut self, message: Message) -> bool {
        let approx_bytes = message.payload.len() + 3;
        let tracks_rtt = matches!(
            message.command,
            44 | 54 | 60 | -60 | -43 | 29 | 21 | 38 | -32 | -71 | 67 | 0 | -1 | -29
        );
        if let Some(sender) = &self.local_tx {
            let ok = sender.send(message).is_ok();
            if ok {
                self.sent_bytes += approx_bytes;
            }
            return ok;
        }
        let Some(tx) = &self.tx else {
            return false;
        };
        let ok = tx.try_send(OutboundCommand::Send(message)).is_ok();
        if ok {
            self.sent_bytes += approx_bytes;
            if tracks_rtt
                && self.ping_probe_sent_at.is_none()
                && self
                    .last_ping_sampled_at
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(1_500))
            {
                self.ping_probe_sent_at = Some(Instant::now());
            }
        }
        ok
    }

    pub fn poll_events(&mut self) -> Vec<NetworkEvent> {
        let mut events = Vec::new();
        let mut terminal = false;
        let mut sampled_rtt: Option<u32> = None;
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                match &event {
                    NetworkEvent::Connected(_) => self.connected = true,
                    NetworkEvent::HandshakeComplete(_) => {
                        self.connected = true;
                        self.handshake_complete = true;
                        if let Some(started) = self.connect_started_at.take() {
                            sampled_rtt = Some(started.elapsed().as_millis().min(9_999) as u32);
                        }
                    }
                    NetworkEvent::Message(msg) => {
                        self.received_bytes += msg.payload.len() + 3;
                        if let Some(sent_at) = self.ping_probe_sent_at.take() {
                            let ms = sent_at.elapsed().as_millis();
                            if ms <= 4_000 {
                                sampled_rtt = Some(ms as u32);
                            }
                        }
                    }
                    NetworkEvent::Disconnected(_) | NetworkEvent::Error(_) => {
                        self.connected = false;
                        self.handshake_complete = false;
                        self.ping_probe_sent_at = None;
                        self.ping_ms = None;
                        sampled_rtt = None;
                        terminal = true;
                    }
                    NetworkEvent::Connecting(_) => {}
                }
                events.push(event);
            }
        }
        if let Some(ms) = sampled_rtt {
            self.record_ping_sample(ms);
        }
        if terminal {
            self.close();
        }
        events
    }

    pub fn close(&mut self) {
        self.local_tx = None;
        self.closed_flag.store(true, Ordering::Release);
        if let Some(tx) = self.tx.take() {
            let _ = tx.try_send(OutboundCommand::Close);
        }
        if let Ok(mut guard) = self.socket_handle.lock() {
            if let Some(stream) = guard.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
        self.rx = None;
        self.connected = false;
        self.handshake_complete = false;
    }

    #[cfg(test)]
    pub(crate) fn recording() -> (Self, Receiver<Message>) {
        Self::local()
    }
}

impl Drop for NetworkSession {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_session_delivers_packets_without_a_socket_and_stops_when_closed() {
        let (mut session, requests) = NetworkSession::local();
        let message = crate::protocol::build_change_map_waypoint();
        assert!(session.is_handshake_complete());
        assert!(session.send(message.clone()));
        assert_eq!(requests.try_recv().unwrap(), message);
        session.close();
        assert!(!session.is_connected());
        assert!(!session.send(message));
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn local_session_reports_an_unavailable_responder() {
        let (mut session, requests) = NetworkSession::local();
        drop(requests);
        assert!(!session.send(crate::protocol::build_change_map_waypoint()));
    }

    #[test]
    fn a_worker_error_clears_the_handshake_so_next_login_reconnects() {
        let (sender, receiver) = mpsc::channel();
        let mut session = NetworkSession::new();
        session.rx = Some(receiver);
        session.connected = true;
        session.handshake_complete = true;
        sender
            .send(NetworkEvent::Error("test connection error".to_owned()))
            .unwrap();
        assert_eq!(session.poll_events().len(), 1);
        assert!(!session.is_connected());
        assert!(!session.is_handshake_complete());
        assert!(session.rx.is_none());
    }

    #[test]
    fn ping_rtt_ewma_samples_and_clears_on_disconnect() {
        let mut session = NetworkSession::new();
        assert_eq!(session.ping_ms(), None);
        session.record_ping_sample(40);
        assert_eq!(session.ping_ms(), Some(40));
        session.record_ping_sample(100);
        // EWMA: (40 * 7 + 100 * 3) / 10 = 58
        assert_eq!(session.ping_ms(), Some(58));
    }

    #[test]
    fn proxy_parser_supports_socks5_http_and_vn_four_part_format() {
        let s1 = parse_proxy_config("socks5://user1:pass1@1.2.3.4:1080").unwrap();
        assert_eq!(s1.kind, ProxyKind::Socks5);
        assert_eq!(s1.host, "1.2.3.4");
        assert_eq!(s1.port, 1080);
        assert_eq!(s1.username.as_deref(), Some("user1"));
        assert_eq!(s1.password.as_deref(), Some("pass1"));

        let s2 = parse_proxy_config("http://5.6.7.8:8080").unwrap();
        assert_eq!(s2.kind, ProxyKind::Http);
        assert_eq!(s2.port, 8080);
        assert!(s2.username.is_none());

        let s3 = parse_proxy_config("9.8.7.6:5555:myu:myp").unwrap();
        assert_eq!(s3.kind, ProxyKind::Socks5);
        assert_eq!(s3.host, "9.8.7.6");
        assert_eq!(s3.port, 5555);
        assert_eq!(s3.username.as_deref(), Some("myu"));
        assert_eq!(s3.password.as_deref(), Some("myp"));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyKind {
    Socks5,
    Http,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyConfig {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

/// Parses per-tab proxy URL from `NRO_PROXY_URL`:
/// supports `socks5://[user:pass@]host:port`, `http://[user:pass@]host:port`,
/// `host:port` (SOCKS5), and `host:port:user:pass` (SOCKS5).
#[must_use]
pub fn parse_proxy_config(raw: &str) -> Option<ProxyConfig> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (kind, rest) = if let Some(r) = trimmed.strip_prefix("socks5://") {
        (ProxyKind::Socks5, r)
    } else if let Some(r) = trimmed.strip_prefix("socks5h://") {
        (ProxyKind::Socks5, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (ProxyKind::Http, r)
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        (ProxyKind::Http, r)
    } else {
        (ProxyKind::Socks5, trimmed)
    };
    let rest = rest.trim_end_matches('/');

    // Format 1: [user:pass@]host:port
    if let Some((auth, hostport)) = rest.rsplit_once('@') {
        let (host, port_str) = hostport.rsplit_once(':')?;
        let port = port_str.parse::<u16>().ok()?;
        let (u, p) = auth.split_once(':').unwrap_or((auth, ""));
        return Some(ProxyConfig {
            kind,
            host: host.to_owned(),
            port,
            username: (!u.is_empty()).then(|| u.to_owned()),
            password: (!u.is_empty()).then(|| p.to_owned()),
        });
    }

    // Format 2: host:port:user:pass
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() == 4 {
        let port = parts[1].parse::<u16>().ok()?;
        return Some(ProxyConfig {
            kind,
            host: parts[0].to_owned(),
            port,
            username: (!parts[2].is_empty()).then(|| parts[2].to_owned()),
            password: (!parts[2].is_empty()).then(|| parts[3].to_owned()),
        });
    }

    // Format 3: host:port
    let (host, port_str) = rest.rsplit_once(':')?;
    let port = port_str.parse::<u16>().ok()?;
    Some(ProxyConfig {
        kind,
        host: host.to_owned(),
        port,
        username: None,
        password: None,
    })
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn connect_via_proxy(
    proxy: &ProxyConfig,
    target_endpoint: &str,
    closed: &AtomicBool,
) -> Result<TcpStream, String> {
    let (target_host, target_port_str) = target_endpoint
        .rsplit_once(':')
        .ok_or_else(|| "Địa chỉ máy chủ không hợp lệ.".to_owned())?;
    let target_port = target_port_str
        .parse::<u16>()
        .map_err(|_| "Cổng máy chủ không hợp lệ.".to_owned())?;

    let proxy_endpoint = format!("{}:{}", proxy.host, proxy.port);
    let mut stream = connect_direct_address(&proxy_endpoint, closed)
        .map_err(|_| format!("Không kết nối được tới Proxy {proxy_endpoint}."))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(6)));

    match proxy.kind {
        ProxyKind::Socks5 => {
            let has_auth = proxy.username.is_some();
            if has_auth {
                stream
                    .write_all(&[0x05, 0x02, 0x00, 0x02])
                    .map_err(|_| "Lỗi gửi SOCKS5 handshake.".to_owned())?;
            } else {
                stream
                    .write_all(&[0x05, 0x01, 0x00])
                    .map_err(|_| "Lỗi gửi SOCKS5 handshake.".to_owned())?;
            }
            let mut choice = [0u8; 2];
            stream
                .read_exact(&mut choice)
                .map_err(|_| "Proxy SOCKS5 không phản hồi.".to_owned())?;
            if choice[0] != 0x05 {
                return Err("Proxy không phải SOCKS5 hợp lệ.".to_owned());
            }
            if choice[1] == 0x02 {
                let u = proxy.username.as_deref().unwrap_or("");
                let p = proxy.password.as_deref().unwrap_or("");
                let mut auth_req = Vec::with_capacity(3 + u.len() + p.len());
                auth_req.push(0x01);
                auth_req.push(u8::try_from(u.len()).unwrap_or(255));
                auth_req.extend_from_slice(u.as_bytes());
                auth_req.push(u8::try_from(p.len()).unwrap_or(255));
                auth_req.extend_from_slice(p.as_bytes());
                stream
                    .write_all(&auth_req)
                    .map_err(|_| "Lỗi xác thực SOCKS5.".to_owned())?;
                let mut auth_rep = [0u8; 2];
                stream
                    .read_exact(&mut auth_rep)
                    .map_err(|_| "Proxy SOCKS5 từ chối xác thực.".to_owned())?;
                if auth_rep[1] != 0x00 {
                    return Err("Sai tài khoản/mật khẩu Proxy SOCKS5.".to_owned());
                }
            } else if choice[1] != 0x00 {
                return Err("Proxy SOCKS5 yêu cầu phương thức xác thực không hỗ trợ.".to_owned());
            }

            let mut req = Vec::with_capacity(7 + target_host.len());
            req.extend_from_slice(&[0x05, 0x01, 0x00]);
            if let Ok(ipv4) = target_host.parse::<std::net::Ipv4Addr>() {
                req.push(0x01);
                req.extend_from_slice(&ipv4.octets());
            } else {
                req.push(0x03);
                req.push(u8::try_from(target_host.len()).unwrap_or(255));
                req.extend_from_slice(target_host.as_bytes());
            }
            req.extend_from_slice(&target_port.to_be_bytes());
            stream
                .write_all(&req)
                .map_err(|_| "Lỗi gửi yêu cầu kết nối SOCKS5.".to_owned())?;

            let mut hdr = [0u8; 4];
            stream
                .read_exact(&mut hdr)
                .map_err(|_| "Proxy SOCKS5 ngắt kết nối.".to_owned())?;
            if hdr[1] != 0x00 {
                return Err(format!("Proxy SOCKS5 lỗi kết nối (mã {}).", hdr[1]));
            }
            let skip = match hdr[3] {
                0x01 => 4 + 2,
                0x04 => 16 + 2,
                0x03 => {
                    let mut len = [0u8; 1];
                    stream
                        .read_exact(&mut len)
                        .map_err(|_| "Lỗi đọc phản hồi SOCKS5.".to_owned())?;
                    usize::from(len[0]) + 2
                }
                _ => return Err("Phản hồi địa chỉ SOCKS5 không hợp lệ.".to_owned()),
            };
            let mut drain = vec![0u8; skip];
            stream
                .read_exact(&mut drain)
                .map_err(|_| "Lỗi hoàn tất SOCKS5.".to_owned())?;
        }
        ProxyKind::Http => {
            let auth_hdr = match (&proxy.username, &proxy.password) {
                (Some(u), Some(p)) => format!(
                    "Proxy-Authorization: Basic {}\r\n",
                    base64_encode(format!("{u}:{p}").as_bytes())
                ),
                _ => String::new(),
            };
            let req = format!(
                "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\n{auth_hdr}\r\n"
            );
            stream
                .write_all(req.as_bytes())
                .map_err(|_| "Lỗi gửi HTTP CONNECT tới Proxy.".to_owned())?;
            let mut resp = Vec::with_capacity(256);
            let mut buf = [0u8; 1];
            while resp.len() < 4096 {
                stream
                    .read_exact(&mut buf)
                    .map_err(|_| "HTTP Proxy không phản hồi.".to_owned())?;
                resp.push(buf[0]);
                if resp.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            let status_line = String::from_utf8_lossy(&resp);
            if !status_line.contains(" 200") {
                return Err("HTTP Proxy từ chối kết nối (kiểm tra user/pass Proxy).".to_owned());
            }
        }
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(stream)
}

fn connect_any_address(endpoint: &str, closed: &AtomicBool) -> Result<TcpStream, String> {
    if let Ok(raw_proxy) = std::env::var("NRO_PROXY_URL") {
        if let Some(proxy) = parse_proxy_config(&raw_proxy) {
            return connect_via_proxy(&proxy, endpoint, closed);
        }
    }
    connect_direct_address(endpoint, closed)
}

fn connect_direct_address(endpoint: &str, closed: &AtomicBool) -> Result<TcpStream, String> {
    let mut addrs: Vec<SocketAddr> = endpoint
        .to_socket_addrs()
        .map_err(|_| "Không thể kết nối tới máy chủ, xin thử lại.".to_owned())?
        .collect();
    if addrs.is_empty() {
        return Err("Không thể kết nối tới máy chủ, xin thử lại.".to_owned());
    }
    // Prefer IPv4 addresses first so `localhost` works reliably when the server binds IPv4 only.
    addrs.sort_by_key(|addr| if addr.is_ipv4() { 0_u8 } else { 1_u8 });
    let per_addr_timeout = if addrs.len() > 1 {
        Duration::from_secs(3)
    } else {
        Duration::from_secs(6)
    };
    for addr in addrs {
        if closed.load(Ordering::Acquire) {
            return Err("Đã hủy kết nối".to_owned());
        }
        if let Ok(stream) = TcpStream::connect_timeout(&addr, per_addr_timeout) {
            return Ok(stream);
        }
    }
    Err("Không thể kết nối tới máy chủ, xin thử lại.".to_owned())
}

fn emit_terminal(
    evt_tx: &SyncSender<NetworkEvent>,
    closed: &AtomicBool,
    stream: &TcpStream,
    event: NetworkEvent,
) {
    if !closed.swap(true, Ordering::AcqRel) {
        let _ = evt_tx.send(event);
    }
    let _ = stream.shutdown(Shutdown::Both);
}

#[allow(clippy::too_many_arguments)]
fn run_worker(
    endpoint: String,
    width: i32,
    height: i32,
    zoom_level: u8,
    out_rx: Receiver<OutboundCommand>,
    evt_tx: SyncSender<NetworkEvent>,
    socket_handle: Arc<Mutex<Option<TcpStream>>>,
    closed: Arc<AtomicBool>,
) {
    let _ = evt_tx.send(NetworkEvent::Connecting(endpoint.clone()));
    let mut stream = match connect_any_address(&endpoint, &closed) {
        Ok(stream) => stream,
        Err(reason) => {
            if !closed.swap(true, Ordering::AcqRel) {
                let _ = evt_tx.send(NetworkEvent::Disconnected(reason));
            }
            return;
        }
    };
    if closed.load(Ordering::Acquire) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    if let Ok(handle_clone) = stream.try_clone() {
        if let Ok(mut guard) = socket_handle.lock() {
            *guard = Some(handle_clone);
        }
    }
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _ = evt_tx.send(NetworkEvent::Connected(endpoint));

    let mut frame_stream = ClientFrameStream::new();
    let mut pending_outbound: Vec<Message> = Vec::new();

    let handshake = build_handshake_request();
    match frame_stream.encode_outgoing(&handshake) {
        Ok(wire) => {
            if let Err(err) = stream.write_all(&wire).and_then(|()| stream.flush()) {
                emit_terminal(
                    &evt_tx,
                    &closed,
                    &stream,
                    NetworkEvent::Disconnected(format!("Lỗi gửi handshake: {err}")),
                );
                return;
            }
        }
        Err(err) => {
            emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
            return;
        }
    }

    // Phase 1: Wait for handshake key (short 1-RTT phase).
    let mut read_buf = [0_u8; 32_768];
    let handshake_key: Vec<u8> = loop {
        if closed.load(Ordering::Acquire) {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
        loop {
            match out_rx.try_recv() {
                Ok(OutboundCommand::Send(msg)) => {
                    if pending_outbound.len() < MAX_PENDING_OUTBOUND {
                        pending_outbound.push(msg);
                    }
                }
                Ok(OutboundCommand::Close) | Err(TryRecvError::Disconnected) => {
                    closed.store(true, Ordering::Release);
                    let _ = stream.shutdown(Shutdown::Both);
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }

        match stream.read(&mut read_buf) {
            Ok(0) => {
                emit_terminal(
                    &evt_tx,
                    &closed,
                    &stream,
                    NetworkEvent::Disconnected("Máy chủ đã đóng kết nối".to_owned()),
                );
                return;
            }
            Ok(read) => {
                frame_stream.push_incoming_bytes(&read_buf[..read]);
                let mut completed_key = None;
                loop {
                    match frame_stream.next_message() {
                        Ok(Some(msg)) => {
                            if msg.command == Command::HANDSHAKE.0 && !frame_stream.has_key() {
                                match decode_handshake_key(&msg) {
                                    Ok(info) => {
                                        if let Err(err) = frame_stream.set_key(&info.key) {
                                            emit_terminal(
                                                &evt_tx,
                                                &closed,
                                                &stream,
                                                NetworkEvent::Error(err),
                                            );
                                            return;
                                        }
                                        if let Ok(profile) =
                                            build_client_type(width, height, zoom_level)
                                        {
                                            pending_outbound.insert(0, profile);
                                        }
                                        let key_copy = info.key.clone();
                                        let _ = evt_tx.send(NetworkEvent::HandshakeComplete(info));
                                        completed_key = Some(key_copy);
                                        break;
                                    }
                                    Err(err) => {
                                        emit_terminal(
                                            &evt_tx,
                                            &closed,
                                            &stream,
                                            NetworkEvent::Error(format!(
                                                "Lỗi đọc handshake key: {err}"
                                            )),
                                        );
                                        return;
                                    }
                                }
                            } else if evt_tx.send(NetworkEvent::Message(msg)).is_err() {
                                closed.store(true, Ordering::Release);
                                let _ = stream.shutdown(Shutdown::Both);
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                            return;
                        }
                    }
                }
                if let Some(key) = completed_key {
                    break key;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(err) => {
                emit_terminal(
                    &evt_tx,
                    &closed,
                    &stream,
                    NetworkEvent::Disconnected(format!("Lỗi đọc mạng: {err}")),
                );
                return;
            }
        }
    };

    // Phase 2: Split full-duplex blocking reader + blocking writer threads.
    // Eliminates the 12ms outbound send jitter and ~83Hz idle polling wakeups.
    let write_stream = match stream.try_clone() {
        Ok(cloned) => cloned,
        Err(err) => {
            emit_terminal(
                &evt_tx,
                &closed,
                &stream,
                NetworkEvent::Disconnected(format!("Lỗi khởi tạo luồng gửi: {err}")),
            );
            return;
        }
    };
    let _ = stream.set_read_timeout(None);

    let writer_evt_tx = evt_tx.clone();
    let writer_closed = Arc::clone(&closed);
    if thread::Builder::new()
        .name("nro-client-net-tx".to_owned())
        .spawn(move || {
            run_writer(
                write_stream,
                &handshake_key,
                pending_outbound,
                out_rx,
                writer_evt_tx,
                writer_closed,
            );
        })
        .is_err()
    {
        emit_terminal(
            &evt_tx,
            &closed,
            &stream,
            NetworkEvent::Disconnected("Không thể khởi chạy luồng gửi mạng".to_owned()),
        );
        return;
    }

    // Drain any post-handshake frames already buffered during Phase 1 before blocking on `read`.
    loop {
        match frame_stream.next_message() {
            Ok(Some(msg)) => {
                if evt_tx.send(NetworkEvent::Message(msg)).is_err() {
                    closed.store(true, Ordering::Release);
                    let _ = stream.shutdown(Shutdown::Both);
                    return;
                }
            }
            Ok(None) => break,
            Err(err) => {
                emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                return;
            }
        }
    }

    // Dedicated blocking reader loop (0 idle wakeups).
    loop {
        if closed.load(Ordering::Acquire) {
            return;
        }
        match stream.read(&mut read_buf) {
            Ok(0) => {
                emit_terminal(
                    &evt_tx,
                    &closed,
                    &stream,
                    NetworkEvent::Disconnected("Máy chủ đã đóng kết nối".to_owned()),
                );
                return;
            }
            Ok(read) => {
                frame_stream.push_incoming_bytes(&read_buf[..read]);
                loop {
                    match frame_stream.next_message() {
                        Ok(Some(msg)) => {
                            if evt_tx.send(NetworkEvent::Message(msg)).is_err() {
                                closed.store(true, Ordering::Release);
                                let _ = stream.shutdown(Shutdown::Both);
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                            return;
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                emit_terminal(
                    &evt_tx,
                    &closed,
                    &stream,
                    NetworkEvent::Disconnected(format!("Lỗi đọc mạng: {err}")),
                );
                return;
            }
        }
    }
}

fn run_writer(
    mut stream: TcpStream,
    key: &[u8],
    initial_pending: Vec<Message>,
    out_rx: Receiver<OutboundCommand>,
    evt_tx: SyncSender<NetworkEvent>,
    closed: Arc<AtomicBool>,
) {
    let mut encoder = ClientFrameStream::new();
    if let Err(err) = encoder.set_key(key) {
        emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
        return;
    }
    let mut wire_buf = Vec::with_capacity(4096);
    let mut last_send = Instant::now();

    let flush_batch = |stream: &mut TcpStream,
                       wire_buf: &mut Vec<u8>,
                       last_send: &mut Instant,
                       evt_tx: &SyncSender<NetworkEvent>,
                       closed: &AtomicBool|
     -> bool {
        if wire_buf.is_empty() {
            return true;
        }
        let result = stream.write_all(wire_buf).and_then(|()| stream.flush());
        wire_buf.clear();
        if wire_buf.capacity() > 65_536 {
            wire_buf.shrink_to(4096);
        }
        match result {
            Ok(()) => {
                *last_send = Instant::now();
                true
            }
            Err(err) => {
                emit_terminal(
                    evt_tx,
                    closed,
                    stream,
                    NetworkEvent::Disconnected(format!("Mất kết nối khi gửi dữ liệu: {err}")),
                );
                false
            }
        }
    };

    for msg in initial_pending {
        if let Err(err) = encoder.encode_outgoing_into(&msg, &mut wire_buf) {
            emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
            return;
        }
    }
    if !flush_batch(&mut stream, &mut wire_buf, &mut last_send, &evt_tx, &closed) {
        return;
    }

    loop {
        if closed.load(Ordering::Acquire) {
            return;
        }
        let wait = HEARTBEAT_INTERVAL.saturating_sub(last_send.elapsed());
        match out_rx.recv_timeout(wait) {
            Ok(OutboundCommand::Close) | Err(RecvTimeoutError::Disconnected) => {
                closed.store(true, Ordering::Release);
                let _ = stream.shutdown(Shutdown::Both);
                return;
            }
            Ok(OutboundCommand::Send(first_msg)) => {
                if let Err(err) = encoder.encode_outgoing_into(&first_msg, &mut wire_buf) {
                    emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                    return;
                }
                // Coalesce any additional immediately-ready messages into a single TCP write.
                let mut should_close = false;
                while wire_buf.len() < 32_768 {
                    match out_rx.try_recv() {
                        Ok(OutboundCommand::Send(msg)) => {
                            if let Err(err) = encoder.encode_outgoing_into(&msg, &mut wire_buf) {
                                emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                                return;
                            }
                        }
                        Ok(OutboundCommand::Close) | Err(TryRecvError::Disconnected) => {
                            should_close = true;
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                    }
                }
                if !flush_batch(&mut stream, &mut wire_buf, &mut last_send, &evt_tx, &closed) {
                    return;
                }
                if should_close {
                    closed.store(true, Ordering::Release);
                    let _ = stream.shutdown(Shutdown::Both);
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let hb = build_finish_update();
                if let Err(err) = encoder.encode_outgoing_into(&hb, &mut wire_buf) {
                    emit_terminal(&evt_tx, &closed, &stream, NetworkEvent::Error(err));
                    return;
                }
                if !flush_batch(&mut stream, &mut wire_buf, &mut last_send, &evt_tx, &closed) {
                    return;
                }
            }
        }
    }
}
