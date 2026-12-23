use crate::NetworkError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CipherState {
    key: Vec<u8>,
    read_cursor: usize,
    write_cursor: usize,
}

impl CipherState {
    pub fn new(key: &[u8]) -> Result<Self, NetworkError> {
        if key.is_empty() {
            return Err(NetworkError::EmptySessionKey);
        }
        Ok(Self {
            key: key.to_vec(),
            read_cursor: 0,
            write_cursor: 0,
        })
    }

    #[must_use]
    pub const fn read_cursor(&self) -> usize {
        self.read_cursor
    }

    #[must_use]
    pub const fn write_cursor(&self) -> usize {
        self.write_cursor
    }

    pub fn decrypt_read(&mut self, byte: u8) -> u8 {
        let decoded = byte ^ self.key[self.read_cursor];
        self.read_cursor += 1;
        if self.read_cursor == self.key.len() {
            self.read_cursor = 0;
        }
        decoded
    }

    pub fn encrypt_write(&mut self, byte: u8) -> u8 {
        let encoded = byte ^ self.key[self.write_cursor];
        self.write_cursor += 1;
        if self.write_cursor == self.key.len() {
            self.write_cursor = 0;
        }
        encoded
    }

    /// Decode a byte relative to the current read cursor without advancing it.
    ///
    /// Frame parsing uses this to inspect an encrypted header before the whole
    /// payload has arrived. Keeping the probe read-only avoids cloning the
    /// session key for every partial socket read.
    #[must_use]
    pub(crate) fn peek_decrypt_read(&self, offset: usize, byte: u8) -> u8 {
        byte ^ self.key[(self.read_cursor + offset) % self.key.len()]
    }

    pub fn decrypt_slice(&mut self, buf: &mut [u8]) {
        xor_slice(&self.key, &mut self.read_cursor, buf);
    }

    pub fn encrypt_slice(&mut self, buf: &mut [u8]) {
        xor_slice(&self.key, &mut self.write_cursor, buf);
    }
}

fn xor_slice(key: &[u8], cursor: &mut usize, buffer: &mut [u8]) {
    let mut offset = 0;
    while offset < buffer.len() {
        let available = key.len() - *cursor;
        let chunk_len = available.min(buffer.len() - offset);
        let buffer_chunk = &mut buffer[offset..offset + chunk_len];
        let key_chunk = &key[*cursor..*cursor + chunk_len];
        for (byte, key_byte) in buffer_chunk.iter_mut().zip(key_chunk) {
            *byte ^= key_byte;
        }
        offset += chunk_len;
        *cursor += chunk_len;
        if *cursor == key.len() {
            *cursor = 0;
        }
    }
}

pub fn encode_key_payload(key: &[u8]) -> Result<Vec<u8>, NetworkError> {
    if key.is_empty() {
        return Err(NetworkError::EmptySessionKey);
    }
    let length =
        u8::try_from(key.len()).map_err(|_| NetworkError::SessionKeyTooLarge(key.len()))?;
    let mut payload = Vec::with_capacity(key.len() + 1);
    payload.push(length);
    payload.push(key[0]);
    for pair in key.windows(2) {
        payload.push(pair[1] ^ pair[0]);
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_KEY: &[u8] = b"NguyenDucVuEntertainment";

    #[test]
    fn key_payload_matches_java() {
        assert_eq!(
            encode_key_payload(TEST_KEY).unwrap(),
            [
                0x18, 0x4E, 0x29, 0x12, 0x0C, 0x1C, 0x0B, 0x2A, 0x31, 0x16, 0x35, 0x23, 0x30, 0x2B,
                0x1A, 0x11, 0x17, 0x06, 0x15, 0x08, 0x07, 0x03, 0x08, 0x0B, 0x1A,
            ]
        );
    }

    #[test]
    fn read_and_write_cursors_are_independent() {
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        let encrypted = cipher.encrypt_write(0xE3);
        assert_eq!(cipher.write_cursor(), 1);
        assert_eq!(cipher.read_cursor(), 0);
        assert_eq!(cipher.decrypt_read(encrypted), 0xE3);
        assert_eq!(cipher.read_cursor(), 1);
    }

    #[test]
    fn peek_does_not_advance_the_read_cursor() {
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        let first = 0xA5;
        let second = 0x5A;
        assert_eq!(cipher.peek_decrypt_read(0, first), first ^ TEST_KEY[0]);
        assert_eq!(cipher.peek_decrypt_read(1, second), second ^ TEST_KEY[1]);
        assert_eq!(cipher.read_cursor(), 0);
        assert_eq!(cipher.decrypt_read(first), first ^ TEST_KEY[0]);
    }

    #[test]
    fn slice_cipher_wraps_the_key_without_changing_results() {
        let mut buffer = vec![0xA5; TEST_KEY.len() * 3 + 5];
        let original = buffer.clone();
        let mut cipher = CipherState::new(TEST_KEY).unwrap();
        cipher.encrypt_slice(&mut buffer);
        assert_eq!(cipher.write_cursor(), 5);

        let mut decoder = CipherState::new(TEST_KEY).unwrap();
        decoder.decrypt_slice(&mut buffer);
        assert_eq!(buffer, original);
        assert_eq!(decoder.read_cursor(), 5);
    }
}
