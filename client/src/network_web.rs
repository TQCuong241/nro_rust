use crate::{
    clock::Instant,
    protocol::{
        ClientFrameStream, HandshakeInfo, build_client_type, build_finish_update,
        build_handshake_request, decode_handshake_key,
    },
};
use nro_protocol::{Command, Message};
use std::{collections::VecDeque, time::Duration};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(8);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PENDING_OUTBOUND: usize = 256;
const MAX_READS_PER_FRAME: usize = 32;
const MAX_MESSAGES_PER_FRAME: usize = 256;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn nro_socket_open() -> u32;
    fn nro_socket_read(id: u32, output: *mut u8, capacity: usize) -> i32;
    fn nro_socket_send(id: u32, bytes: *const u8, len: usize) -> i32;
    fn nro_socket_close(id: u32);
}

#[unsafe(no_mangle)]
pub extern "C" fn nro_socket_crate_version() -> i32 {
    1
}

#[derive(Debug)]
pub enum NetworkEvent {
    Connecting(String),
    Connected(String),
    HandshakeComplete(HandshakeInfo),
    Message(Message),
    Disconnected(String),
    Error(String),
}

#[derive(Default)]
pub struct NetworkSession {
    id: u32,
    endpoint: String,
    connected: bool,
    stream: ClientFrameStream,
    dimensions: (i32, i32, u8),
    events: Vec<NetworkEvent>,
    pending: VecDeque<Message>,
    started_at: Option<Instant>,
    last_sent_at: Option<Instant>,
    traffic_bytes: usize,
    ping_ms: Option<u32>,
}

impl NetworkSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn ping_ms(&self) -> Option<u32> {
        self.ping_ms
    }

    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    pub const fn is_handshake_complete(&self) -> bool {
        self.stream.has_key()
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub const fn total_traffic_kb(&self) -> f32 {
        self.traffic_bytes as f32 / 1024.0
    }

    pub fn connect(&mut self, _host: &str, _port: u16, width: i32, height: i32, zoom: u8) {
        // The browser always uses the same-origin gateway. Server selections
        // cannot redirect that gateway to a different TCP address.
        self.close();
        self.events.clear();
        self.dimensions = (width, height, zoom);
        self.endpoint = "/game".to_owned();
        self.traffic_bytes = 0;
        self.id = unsafe { nro_socket_open() };
        if self.id == 0 {
            self.events
                .push(NetworkEvent::Error("Không thể mở kết nối web.".into()));
        } else {
            self.started_at = Some(Instant::now());
            self.events
                .push(NetworkEvent::Connecting(self.endpoint.clone()));
        }
    }

    fn write(&mut self, message: &Message) -> Result<(), String> {
        let wire = self.stream.encode_outgoing(message)?;
        if unsafe { nro_socket_send(self.id, wire.as_ptr(), wire.len()) } != 1 {
            // The cipher advances during encode. End the session on failure
            // so that subsequent packets cannot use a mismatched write cursor.
            return Err("Không thể gửi dữ liệu qua kết nối web.".into());
        }
        self.last_sent_at = Some(Instant::now());
        self.traffic_bytes += wire.len();
        Ok(())
    }

    pub fn send(&mut self, message: Message) -> bool {
        if self.id == 0 {
            return false;
        }
        if !self.is_handshake_complete() {
            if self.pending.len() == MAX_PENDING_OUTBOUND {
                return false;
            }
            self.pending.push_back(message);
            return true;
        }
        match self.write(&message) {
            Ok(()) => true,
            Err(error) => {
                self.close();
                self.events.push(NetworkEvent::Error(error));
                false
            }
        }
    }

    fn receive_message(&mut self, message: Message) -> Result<(), String> {
        if message.command == Command::HANDSHAKE.0 && !self.stream.has_key() {
            let info = decode_handshake_key(&message).map_err(|error| error.to_string())?;
            self.stream.set_key(&info.key)?;
            let (width, height, zoom) = self.dimensions;
            let profile =
                build_client_type(width, height, zoom).map_err(|error| error.to_string())?;
            self.write(&profile)?;
            while let Some(message) = self.pending.pop_front() {
                self.write(&message)?;
            }
            self.ping_ms = self
                .started_at
                .take()
                .map(|start| start.elapsed().as_millis().clamp(1, 9_999) as u32);
            self.events.push(NetworkEvent::HandshakeComplete(info));
        } else {
            self.events.push(NetworkEvent::Message(message));
        }
        Ok(())
    }

    fn poll_socket(&mut self) -> Result<(), String> {
        if self
            .started_at
            .is_some_and(|start| start.elapsed() >= CONNECT_TIMEOUT)
        {
            return Err("Kết nối máy chủ quá lâu. Vui lòng thử lại.".into());
        }
        let mut buffer = [0; 32_768];
        let mut reads = 0;
        let mut messages = 0;
        while messages < MAX_MESSAGES_PER_FRAME {
            if let Some(message) = self.stream.next_message()? {
                self.receive_message(message)?;
                messages += 1;
                continue;
            }
            if reads == MAX_READS_PER_FRAME {
                break;
            }
            let count = unsafe { nro_socket_read(self.id, buffer.as_mut_ptr(), buffer.len()) };
            match count {
                -2 => break,
                -1 => {
                    self.close();
                    self.events.push(NetworkEvent::Disconnected(
                        "Kết nối máy chủ đã đóng.".into(),
                    ));
                    break;
                }
                0..=32_768 => {
                    if !self.connected {
                        self.connected = true;
                        self.events
                            .push(NetworkEvent::Connected(self.endpoint.clone()));
                        self.write(&build_handshake_request())?;
                    }
                    if count == 0 {
                        break;
                    }
                    self.traffic_bytes += count as usize;
                    self.stream.push_incoming_bytes(&buffer[..count as usize]);
                    reads += 1;
                }
                _ => return Err("Kích thước gói dữ liệu web không hợp lệ.".into()),
            }
        }
        if self.is_handshake_complete()
            && self
                .last_sent_at
                .is_some_and(|last| last.elapsed() >= HEARTBEAT_INTERVAL)
        {
            self.write(&build_finish_update())?;
        }
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<NetworkEvent> {
        if self.id != 0 {
            if let Err(error) = self.poll_socket() {
                self.close();
                self.events.push(NetworkEvent::Error(error));
            }
        }
        std::mem::take(&mut self.events)
    }

    pub fn close(&mut self) {
        let id = std::mem::take(&mut self.id);
        if id != 0 {
            unsafe { nro_socket_close(id) };
        }
        self.connected = false;
        self.stream = ClientFrameStream::new();
        self.pending.clear();
        self.started_at = None;
        self.last_sent_at = None;
        self.ping_ms = None;
    }
}

impl Drop for NetworkSession {
    fn drop(&mut self) {
        self.close();
    }
}
