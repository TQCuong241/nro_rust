use crate::{CipherState, FrameCodec, NetworkError, encode_key_payload};
use nro_protocol::{Command, FrameLength, Message, ProtocolError};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream},
};

const SESSION_KEY_LENGTH: usize = 24;
const INITIAL_READ_BUFFER_CAPACITY: usize = 4_096;
const MAX_RETAINED_READ_CAPACITY: usize = 64 * 1024;

#[derive(Debug)]
pub struct SessionIo {
    stream: TcpStream,
    state: SessionCodec,
}

#[derive(Debug)]
pub(crate) struct SessionCodec {
    codec: FrameCodec,
    cipher: Option<CipherState>,
    read_buffer: Vec<u8>,
    read_start: usize,
}

#[cfg(test)]
#[derive(Debug)]
pub(crate) enum ReadPoll {
    Message(Message),
    Progress,
    Idle,
}

impl SessionIo {
    #[must_use]
    pub fn new(stream: TcpStream, max_payload: usize) -> Self {
        Self {
            stream,
            state: SessionCodec::new(max_payload),
        }
    }

    #[must_use]
    pub const fn handshake_completed(&self) -> bool {
        self.state.handshake_completed()
    }

    pub fn read_client_message(&mut self) -> Result<Message, NetworkError> {
        let mut command_wire = [0_u8; 1];
        self.stream.read_exact(&mut command_wire)?;
        let command = if let Some(cipher) = &mut self.state.cipher {
            i8::from_be_bytes([cipher.decrypt_read(command_wire[0])])
        } else {
            i8::from_be_bytes(command_wire)
        };

        let mut size_wire = [0_u8; 2];
        self.stream.read_exact(&mut size_wire)?;
        if let Some(cipher) = &mut self.state.cipher {
            size_wire[0] = cipher.decrypt_read(size_wire[0]);
            size_wire[1] = cipher.decrypt_read(size_wire[1]);
        }
        let size = usize::from(u16::from_be_bytes(size_wire));
        if size > self.state.codec.max_payload() {
            return Err(ProtocolError::PayloadTooLarge {
                size,
                maximum: self.state.codec.max_payload(),
            }
            .into());
        }
        let mut payload = vec![0_u8; size];
        self.stream.read_exact(&mut payload)?;
        if let Some(cipher) = &mut self.state.cipher {
            for byte in &mut payload {
                *byte = cipher.decrypt_read(*byte);
            }
        }
        Ok(Message::new(command, payload))
    }

    pub fn write_server_message(&mut self, message: &Message) -> Result<(), NetworkError> {
        let wire = self.encode_server_message(message)?;
        self.stream.write_all(&wire)?;
        self.stream.flush()?;
        Ok(())
    }

    pub fn complete_handshake(&mut self) -> Result<(), NetworkError> {
        let wire = self.complete_handshake_frame()?;
        self.stream.write_all(&wire)?;
        self.stream.flush()?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn set_nonblocking(&self, nonblocking: bool) -> Result<(), NetworkError> {
        self.stream.set_nonblocking(nonblocking)?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn poll_client_message(&mut self) -> Result<ReadPoll, NetworkError> {
        if let Some(message) = self.state.decode_buffered_message()? {
            return Ok(ReadPoll::Message(message));
        }
        let mut buffer = [0_u8; 8_192];
        match self.stream.read(&mut buffer) {
            Ok(0) => Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "client closed the connection",
            )
            .into()),
            Ok(read) => {
                self.state.push_read_bytes(&buffer[..read])?;
                Ok(self
                    .state
                    .decode_buffered_message()?
                    .map_or(ReadPoll::Progress, ReadPoll::Message))
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(ReadPoll::Idle)
            }
            Err(error) => Err(error.into()),
        }
    }

    #[cfg(test)]
    pub(crate) fn try_write(&mut self, wire: &[u8]) -> Result<Option<usize>, NetworkError> {
        match self.stream.write(wire) {
            Ok(0) => Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "client stopped accepting data",
            )
            .into()),
            Ok(written) => Ok(Some(written)),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn encode_server_message(
        &mut self,
        message: &Message,
    ) -> Result<Vec<u8>, NetworkError> {
        self.state.encode_server_message(message)
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn encode_server_message_into(
        &mut self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        self.state.encode_server_message_into(message, wire)
    }

    #[cfg(test)]
    pub(crate) fn encode_server_message_append(
        &mut self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        self.state.encode_server_message_append(message, wire)
    }

    pub(crate) fn complete_handshake_frame(&mut self) -> Result<Vec<u8>, NetworkError> {
        self.state.complete_handshake_frame()
    }

    pub fn shutdown(&self) -> Result<(), NetworkError> {
        self.stream.shutdown(Shutdown::Both)?;
        Ok(())
    }

    pub fn write_raw_server_frame_for_test(
        &mut self,
        message: &Message,
        frame_length: FrameLength,
    ) -> Result<(), NetworkError> {
        if !self.handshake_completed() {
            return Err(NetworkError::HandshakeRequired);
        }
        if frame_length != Command(message.command).server_frame_length() {
            return Err(
                ProtocolError::InvalidFrame("command uses a different length format").into(),
            );
        }
        self.write_server_message(message)
    }
}

impl SessionCodec {
    #[must_use]
    pub(crate) fn new(max_payload: usize) -> Self {
        Self {
            codec: FrameCodec::new(max_payload),
            cipher: None,
            read_buffer: Vec::with_capacity(INITIAL_READ_BUFFER_CAPACITY),
            read_start: 0,
        }
    }

    #[must_use]
    pub(crate) const fn handshake_completed(&self) -> bool {
        self.cipher.is_some()
    }

    #[must_use]
    pub(crate) fn has_buffered_bytes(&self) -> bool {
        self.read_buffer.len() > self.read_start
    }

    pub(crate) fn push_read_bytes(&mut self, bytes: &[u8]) -> Result<(), NetworkError> {
        const MAX_UNPROCESSED_READ_BYTES: usize = 64 * 1024;
        let current_unprocessed = self.read_buffer.len().saturating_sub(self.read_start);
        let next_unprocessed = current_unprocessed.saturating_add(bytes.len());
        let max_unprocessed = self.codec.max_payload().max(MAX_UNPROCESSED_READ_BYTES);
        if next_unprocessed > max_unprocessed {
            return Err(NetworkError::ReadBufferOverflow {
                size: next_unprocessed,
                maximum: max_unprocessed,
            });
        }
        self.read_buffer.extend_from_slice(bytes);
        Ok(())
    }

    pub(crate) fn encode_server_message(
        &mut self,
        message: &Message,
    ) -> Result<Vec<u8>, NetworkError> {
        if let Some(cipher) = &mut self.cipher {
            self.codec.encode_server_encrypted(message, cipher)
        } else {
            self.codec.encode_plain(message)
        }
    }

    #[allow(dead_code)]
    pub(crate) fn encode_server_message_into(
        &mut self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        if let Some(cipher) = &mut self.cipher {
            self.codec
                .encode_server_encrypted_into(message, cipher, wire)
        } else {
            self.codec.encode_plain_into(message, wire)
        }
    }

    pub(crate) fn encode_server_message_append(
        &mut self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        if let Some(cipher) = &mut self.cipher {
            self.codec
                .encode_server_encrypted_append(message, cipher, wire)
        } else {
            self.codec.encode_plain_append(message, wire)
        }
    }

    pub(crate) fn complete_handshake_frame(&mut self) -> Result<Vec<u8>, NetworkError> {
        if self.handshake_completed() {
            return Err(NetworkError::HandshakeAlreadyCompleted);
        }
        let mut session_key = [0_u8; SESSION_KEY_LENGTH];
        getrandom::fill(&mut session_key).map_err(|error| {
            std::io::Error::other(format!("cannot generate a random session key: {error}"))
        })?;
        let response = Message::new(Command::HANDSHAKE.0, encode_key_payload(&session_key)?);
        let wire = self.codec.encode_plain(&response)?;
        self.cipher = Some(CipherState::new(&session_key)?);
        Ok(wire)
    }

    pub(crate) fn decode_buffered_message(&mut self) -> Result<Option<Message>, NetworkError> {
        let wire = &self.read_buffer[self.read_start..];
        if wire.len() < 3 {
            return Ok(None);
        }
        let payload_size = if let Some(cipher) = &self.cipher {
            usize::from(u16::from_be_bytes([
                cipher.peek_decrypt_read(1, wire[1]),
                cipher.peek_decrypt_read(2, wire[2]),
            ]))
        } else {
            usize::from(u16::from_be_bytes([wire[1], wire[2]]))
        };
        if payload_size > self.codec.max_payload() {
            return Err(ProtocolError::PayloadTooLarge {
                size: payload_size,
                maximum: self.codec.max_payload(),
            }
            .into());
        }
        let frame_size = payload_size.saturating_add(3);
        if wire.len() < frame_size {
            return Ok(None);
        }
        let (message, used) = if let Some(cipher) = &mut self.cipher {
            self.codec
                .decode_standard_encrypted(&wire[..frame_size], cipher)?
        } else {
            self.codec.decode_plain(&wire[..frame_size])?
        };
        self.read_start = self.read_start.saturating_add(used);
        if self.read_start == self.read_buffer.len() {
            if self.read_buffer.capacity() > MAX_RETAINED_READ_CAPACITY {
                self.read_buffer = Vec::with_capacity(INITIAL_READ_BUFFER_CAPACITY);
            } else {
                self.read_buffer.clear();
            }
            self.read_start = 0;
        } else if self.read_start >= 8_192 {
            let remaining = self.read_buffer.len() - self.read_start;
            if self.read_buffer.capacity() > MAX_RETAINED_READ_CAPACITY {
                let mut compacted = Vec::with_capacity(remaining.max(INITIAL_READ_BUFFER_CAPACITY));
                compacted.extend_from_slice(&self.read_buffer[self.read_start..]);
                self.read_buffer = compacted;
            } else {
                self.read_buffer.copy_within(self.read_start.., 0);
                self.read_buffer.truncate(remaining);
            }
            self.read_start = 0;
        }
        Ok(Some(message))
    }
}
