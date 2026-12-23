use nro_protocol::ProtocolError;
use std::{fmt, io};

#[derive(Debug)]
pub enum NetworkError {
    Io(io::Error),
    Protocol(ProtocolError),
    EmptySessionKey,
    SessionKeyTooLarge(usize),
    HandshakeAlreadyCompleted,
    HandshakeRequired,
    ConnectionLimit,
    RateLimitExceeded,
    FloodDetected { rate: usize, limit: usize },
    Banned,
    OutboundQueueFull,
    SessionClosed,
    HandlerPanicked,
    WriterPanicked,
    ReadBufferOverflow { size: usize, maximum: usize },
}

impl fmt::Display for NetworkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "lỗi I/O network: {error}"),
            Self::Protocol(error) => error.fmt(formatter),
            Self::EmptySessionKey => formatter.write_str("key không được để trống"),
            Self::SessionKeyTooLarge(size) => write!(formatter, "key quá lớn: {size}"),
            Self::HandshakeAlreadyCompleted => formatter.write_str("handshake đã hoàn tất"),
            Self::HandshakeRequired => formatter.write_str("handshake là bắt buộc"),
            Self::ConnectionLimit => formatter.write_str("đã đạt đến giới hạn kết nối"),
            Self::RateLimitExceeded => formatter.write_str("đã vượt quá giới hạn rate kết nối"),
            Self::FloodDetected { rate, limit } => {
                write!(
                    formatter,
                    "packet flood detected: exceeded {rate} msg/sec (burst {limit})"
                )
            }
            Self::Banned => formatter.write_str("bị cấm"),
            Self::OutboundQueueFull => formatter.write_str("outbound queue đầy"),
            Self::SessionClosed => formatter.write_str("session đã đóng"),
            Self::HandlerPanicked => formatter.write_str("handler worker bị panic"),
            Self::WriterPanicked => formatter.write_str("writer bị panic"),
            Self::ReadBufferOverflow { size, maximum } => {
                write!(
                    formatter,
                    "buffer read chưa xử lý vượt quá giới hạn: {size} > {maximum}"
                )
            }
        }
    }
}

impl std::error::Error for NetworkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Protocol(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for NetworkError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ProtocolError> for NetworkError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}
