use crate::{CipherState, NetworkError};
use nro_protocol::{Command, FrameLength, Message, ProtocolError};

#[derive(Clone, Copy, Debug)]
pub struct FrameCodec {
    max_payload: usize,
}

impl FrameCodec {
    #[must_use]
    pub const fn new(max_payload: usize) -> Self {
        Self { max_payload }
    }

    #[must_use]
    pub const fn max_payload(self) -> usize {
        self.max_payload
    }

    pub fn encode_plain(self, message: &Message) -> Result<Vec<u8>, NetworkError> {
        self.validate_size(message.payload.len())?;
        let size =
            u16::try_from(message.payload.len()).map_err(|_| ProtocolError::PayloadTooLarge {
                size: message.payload.len(),
                maximum: usize::from(u16::MAX),
            })?;
        let mut wire = Vec::with_capacity(message.payload.len() + 3);
        Self::encode_plain_validated(message, size, &mut wire);
        Ok(wire)
    }

    #[allow(dead_code)]
    pub(crate) fn encode_plain_into(
        self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        self.validate_size(message.payload.len())?;
        let size =
            u16::try_from(message.payload.len()).map_err(|_| ProtocolError::PayloadTooLarge {
                size: message.payload.len(),
                maximum: usize::from(u16::MAX),
            })?;
        wire.clear();
        wire.reserve(message.payload.len() + 3);
        Self::encode_plain_validated(message, size, wire);
        Ok(())
    }

    pub(crate) fn encode_plain_append(
        self,
        message: &Message,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        self.validate_size(message.payload.len())?;
        let size =
            u16::try_from(message.payload.len()).map_err(|_| ProtocolError::PayloadTooLarge {
                size: message.payload.len(),
                maximum: usize::from(u16::MAX),
            })?;
        wire.reserve(message.payload.len() + 3);
        Self::encode_plain_validated(message, size, wire);
        Ok(())
    }

    fn encode_plain_validated(message: &Message, size: u16, wire: &mut Vec<u8>) {
        wire.extend_from_slice(&message.command.to_be_bytes());
        wire.extend_from_slice(&size.to_be_bytes());
        wire.extend_from_slice(&message.payload);
    }

    pub fn decode_plain(self, wire: &[u8]) -> Result<(Message, usize), NetworkError> {
        if wire.len() < 3 {
            return Err(ProtocolError::UnexpectedEof {
                needed: 3,
                remaining: wire.len(),
            }
            .into());
        }
        let command = i8::from_be_bytes([wire[0]]);
        let size = usize::from(u16::from_be_bytes([wire[1], wire[2]]));
        self.validate_size(size)?;
        let frame_size = size + 3;
        if wire.len() < frame_size {
            return Err(ProtocolError::UnexpectedEof {
                needed: frame_size,
                remaining: wire.len(),
            }
            .into());
        }
        Ok((
            Message::new(command, wire[3..frame_size].to_vec()),
            frame_size,
        ))
    }

    pub fn encode_standard_encrypted(
        self,
        message: &Message,
        cipher: &mut CipherState,
    ) -> Result<Vec<u8>, NetworkError> {
        self.validate_standard_size(message.payload.len())?;
        let mut wire = Vec::with_capacity(message.payload.len() + 3);
        self.encode_standard_encrypted_into(message, cipher, &mut wire)?;
        Ok(wire)
    }

    fn encode_standard_encrypted_into(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        let size = self.validate_standard_size(message.payload.len())?;
        wire.clear();
        wire.reserve(message.payload.len() + 3);
        wire.push(cipher.encrypt_write(message.command.to_be_bytes()[0]));
        for byte in size.to_be_bytes() {
            wire.push(cipher.encrypt_write(byte));
        }
        let start = wire.len();
        wire.extend_from_slice(&message.payload);
        cipher.encrypt_slice(&mut wire[start..]);
        Ok(())
    }

    pub fn decode_standard_encrypted(
        self,
        wire: &[u8],
        cipher: &mut CipherState,
    ) -> Result<(Message, usize), NetworkError> {
        if wire.len() < 3 {
            return Err(ProtocolError::UnexpectedEof {
                needed: 3,
                remaining: wire.len(),
            }
            .into());
        }
        let command = i8::from_be_bytes([cipher.decrypt_read(wire[0])]);
        let size = usize::from(u16::from_be_bytes([
            cipher.decrypt_read(wire[1]),
            cipher.decrypt_read(wire[2]),
        ]));
        self.validate_size(size)?;
        let frame_size = size + 3;
        if wire.len() < frame_size {
            return Err(ProtocolError::UnexpectedEof {
                needed: frame_size,
                remaining: wire.len(),
            }
            .into());
        }
        let mut payload = wire[3..frame_size].to_vec();
        cipher.decrypt_slice(&mut payload);
        Ok((Message::new(command, payload), frame_size))
    }

    pub fn encode_server_encrypted(
        self,
        message: &Message,
        cipher: &mut CipherState,
    ) -> Result<Vec<u8>, NetworkError> {
        let payload_size = message.payload.len();
        let header_size = match Command(message.command).server_frame_length() {
            FrameLength::Standard16 => {
                self.validate_standard_size(payload_size)?;
                3
            }
            FrameLength::Extended24 => {
                self.validate_extended_size(payload_size)?;
                4
            }
        };
        let mut wire = Vec::with_capacity(payload_size + header_size);
        self.encode_server_encrypted_into(message, cipher, &mut wire)?;
        Ok(wire)
    }

    pub(crate) fn encode_server_encrypted_into(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        match Command(message.command).server_frame_length() {
            FrameLength::Standard16 => self.encode_standard_encrypted_into(message, cipher, wire),
            FrameLength::Extended24 => self.encode_extended_encrypted_into(message, cipher, wire),
        }
    }

    pub(crate) fn encode_server_encrypted_append(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        match Command(message.command).server_frame_length() {
            FrameLength::Standard16 => self.encode_standard_encrypted_append(message, cipher, wire),
            FrameLength::Extended24 => self.encode_extended_encrypted_append(message, cipher, wire),
        }
    }

    fn encode_standard_encrypted_append(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        let size = self.validate_standard_size(message.payload.len())?;
        wire.reserve(message.payload.len() + 3);
        wire.push(cipher.encrypt_write(message.command.to_be_bytes()[0]));
        for byte in size.to_be_bytes() {
            wire.push(cipher.encrypt_write(byte));
        }
        let start = wire.len();
        wire.extend_from_slice(&message.payload);
        cipher.encrypt_slice(&mut wire[start..]);
        Ok(())
    }

    fn encode_extended_encrypted_append(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        let size = message.payload.len();
        self.validate_extended_size(size)?;
        wire.reserve(size + 4);
        wire.push(cipher.encrypt_write(message.command.to_be_bytes()[0]));
        let size_bytes = u32::try_from(size)
            .expect("24-bit payload size fits u32")
            .to_le_bytes();
        for byte in &size_bytes[..3] {
            wire.push(cipher.encrypt_write(*byte).wrapping_sub(128));
        }
        let start = wire.len();
        wire.extend_from_slice(&message.payload);
        cipher.encrypt_slice(&mut wire[start..]);
        Ok(())
    }

    pub fn decode_server_encrypted(
        self,
        wire: &[u8],
        cipher: &mut CipherState,
    ) -> Result<(Message, usize), NetworkError> {
        let Some(&command_wire) = wire.first() else {
            return Err(ProtocolError::UnexpectedEof {
                needed: 1,
                remaining: 0,
            }
            .into());
        };
        let command = i8::from_be_bytes([cipher.decrypt_read(command_wire)]);
        match Command(command).server_frame_length() {
            FrameLength::Standard16 => self.decode_standard_after_command(wire, cipher, command),
            FrameLength::Extended24 => self.decode_extended_after_command(wire, cipher, command),
        }
    }

    fn encode_extended_encrypted_into(
        self,
        message: &Message,
        cipher: &mut CipherState,
        wire: &mut Vec<u8>,
    ) -> Result<(), NetworkError> {
        let size = message.payload.len();
        self.validate_extended_size(size)?;
        wire.clear();
        wire.reserve(size + 4);
        wire.push(cipher.encrypt_write(message.command.to_be_bytes()[0]));
        let size_bytes = u32::try_from(size)
            .expect("24-bit payload size fits u32")
            .to_le_bytes();
        for byte in &size_bytes[..3] {
            wire.push(cipher.encrypt_write(*byte).wrapping_sub(128));
        }
        let start = wire.len();
        wire.extend_from_slice(&message.payload);
        cipher.encrypt_slice(&mut wire[start..]);
        Ok(())
    }

    fn decode_standard_after_command(
        self,
        wire: &[u8],
        cipher: &mut CipherState,
        command: i8,
    ) -> Result<(Message, usize), NetworkError> {
        if wire.len() < 3 {
            return Err(ProtocolError::UnexpectedEof {
                needed: 3,
                remaining: wire.len(),
            }
            .into());
        }
        let size = usize::from(u16::from_be_bytes([
            cipher.decrypt_read(wire[1]),
            cipher.decrypt_read(wire[2]),
        ]));
        self.decode_payload(wire, cipher, command, size, 3)
    }

    fn decode_extended_after_command(
        self,
        wire: &[u8],
        cipher: &mut CipherState,
        command: i8,
    ) -> Result<(Message, usize), NetworkError> {
        if wire.len() < 4 {
            return Err(ProtocolError::UnexpectedEof {
                needed: 4,
                remaining: wire.len(),
            }
            .into());
        }
        let low = usize::from(cipher.decrypt_read(wire[1].wrapping_add(128)));
        let middle = usize::from(cipher.decrypt_read(wire[2].wrapping_add(128)));
        let high = usize::from(cipher.decrypt_read(wire[3].wrapping_add(128)));
        self.decode_payload(wire, cipher, command, low | (middle << 8) | (high << 16), 4)
    }

    fn decode_payload(
        self,
        wire: &[u8],
        cipher: &mut CipherState,
        command: i8,
        size: usize,
        header_size: usize,
    ) -> Result<(Message, usize), NetworkError> {
        self.validate_size(size)?;
        let frame_size = header_size + size;
        if wire.len() < frame_size {
            return Err(ProtocolError::UnexpectedEof {
                needed: frame_size,
                remaining: wire.len(),
            }
            .into());
        }
        let mut payload = wire[header_size..frame_size].to_vec();
        cipher.decrypt_slice(&mut payload);
        Ok((Message::new(command, payload), frame_size))
    }

    fn validate_size(self, size: usize) -> Result<(), NetworkError> {
        if size > self.max_payload {
            return Err(ProtocolError::PayloadTooLarge {
                size,
                maximum: self.max_payload,
            }
            .into());
        }
        Ok(())
    }

    fn validate_standard_size(self, size: usize) -> Result<u16, NetworkError> {
        self.validate_size(size)?;
        u16::try_from(size).map_err(|_| {
            ProtocolError::PayloadTooLarge {
                size,
                maximum: usize::from(u16::MAX),
            }
            .into()
        })
    }

    fn validate_extended_size(self, size: usize) -> Result<(), NetworkError> {
        self.validate_size(size)?;
        if size > 0xFF_FFFF {
            return Err(ProtocolError::PayloadTooLarge {
                size,
                maximum: 0xFF_FFFF,
            }
            .into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEST_KEY: &[u8] = b"NguyenDucVuEntertainment";
    use nro_protocol::MessageWriter;

    #[test]
    fn plain_key_request_round_trip() {
        let codec = FrameCodec::new(1024);
        let wire = [0xE5, 0x00, 0x00];
        let (message, used) = codec.decode_plain(&wire).unwrap();
        assert_eq!(message, Message::new(-27, vec![]));
        assert_eq!(used, wire.len());
        assert_eq!(codec.encode_plain(&message).unwrap(), wire);
    }

    #[test]
    fn encrypted_login_matches_golden_vector() {
        let mut writer = MessageWriter::new();
        writer.write_i8(0);
        writer.write_utf("test").unwrap();
        writer.write_utf("1234").unwrap();
        let message = writer.into_message(-29);
        let codec = FrameCodec::new(1024);
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        let wire = codec
            .encode_standard_encrypted(&message, &mut cipher)
            .unwrap();
        assert_eq!(
            wire,
            [
                0xAD, 0x67, 0x78, 0x79, 0x65, 0x6A, 0x30, 0x10, 0x10, 0x22, 0x75, 0x41, 0x5F, 0x46,
                0x56, 0x46,
            ]
        );
    }

    #[test]
    fn extended_server_frame_round_trips() {
        let message = Message::new(-32, vec![0xAA; 70_000]);
        let codec = FrameCodec::new(100_000);
        let mut encoder = CipherState::new(TEST_KEY).unwrap();
        let wire = codec
            .encode_server_encrypted(&message, &mut encoder)
            .unwrap();
        let mut decoder = CipherState::new(TEST_KEY).unwrap();
        let (decoded_message, used) = codec.decode_server_encrypted(&wire, &mut decoder).unwrap();
        assert_eq!(decoded_message, message);
        assert_eq!(used, wire.len());
    }

    #[test]
    fn rejects_oversized_payload_before_allocation() {
        let codec = FrameCodec::new(3);
        let error = codec.decode_plain(&[1, 0, 4, 0, 0, 0, 0]).unwrap_err();
        assert!(matches!(
            error,
            NetworkError::Protocol(ProtocolError::PayloadTooLarge { .. })
        ));
    }

    #[test]
    fn encrypted_encode_into_reuses_the_destination_buffer() {
        let codec = FrameCodec::new(1_024);
        let message = Message::new(1, vec![1, 2, 3, 4]);
        let mut expected_cipher = CipherState::new(TEST_KEY).unwrap();
        let expected = codec
            .encode_server_encrypted(&message, &mut expected_cipher)
            .unwrap();

        let mut wire = Vec::with_capacity(128);
        let original_capacity = wire.capacity();
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        codec
            .encode_server_encrypted_into(&message, &mut cipher, &mut wire)
            .unwrap();

        assert_eq!(wire, expected);
        assert_eq!(wire.capacity(), original_capacity);
        assert_eq!(cipher, expected_cipher);
    }

    #[test]
    fn rejected_encode_does_not_mutate_cipher_or_reusable_buffer() {
        let codec = FrameCodec::new(3);
        let message = Message::new(1, vec![1, 2, 3, 4]);
        let mut wire = vec![9, 8, 7];
        let original_wire = wire.clone();
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        let original_cipher = cipher.clone();

        let error = codec
            .encode_server_encrypted_into(&message, &mut cipher, &mut wire)
            .unwrap_err();

        assert!(matches!(
            error,
            NetworkError::Protocol(ProtocolError::PayloadTooLarge { .. })
        ));
        assert_eq!(wire, original_wire);
        assert_eq!(cipher, original_cipher);
    }
}
