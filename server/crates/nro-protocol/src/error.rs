use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProtocolError {
    UnexpectedEof { needed: usize, remaining: usize },
    InvalidBoolean(u8),
    InvalidModifiedUtf8 { offset: usize, reason: &'static str },
    UtfPayloadTooLarge(usize),
    PayloadTooLarge { size: usize, maximum: usize },
    InvalidFrame(&'static str),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof { needed, remaining } => {
                write!(formatter, "need {needed} bytes but only {remaining} remain")
            }
            Self::InvalidBoolean(value) => write!(formatter, "invalid boolean byte {value}"),
            Self::InvalidModifiedUtf8 { offset, reason } => {
                write!(formatter, "invalid modified UTF-8 at {offset}: {reason}")
            }
            Self::UtfPayloadTooLarge(size) => {
                write!(formatter, "modified UTF-8 payload is too large: {size}")
            }
            Self::PayloadTooLarge { size, maximum } => {
                write!(formatter, "payload size {size} exceeds maximum {maximum}")
            }
            Self::InvalidFrame(reason) => write!(formatter, "invalid frame: {reason}"),
        }
    }
}

impl std::error::Error for ProtocolError {}
