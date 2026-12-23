//! Byte-level protocol primitives compatible with Java `DataInputStream`.

mod command;
mod error;
mod message;
mod modified_utf8;

pub use command::{Command, FrameLength};
pub use error::ProtocolError;
pub use message::{Message, MessagePayload, MessageReader, MessageWriter};
pub use modified_utf8::{decode_modified_utf8, encode_modified_utf8, encode_modified_utf8_into};
