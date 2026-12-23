use crate::{ProtocolError, decode_modified_utf8, encode_modified_utf8_into};
use std::{ops::Deref, sync::Arc};

#[derive(Clone, Debug, Default)]
pub struct MessagePayload {
    bytes: Arc<[u8]>,
    wide_stats: Option<Arc<[u8]>>,
    wide_economy: Option<Arc<[u8]>>,
    wide_numbers: Option<Arc<[u8]>>,
    extended_item_options: Option<Box<MessagePayload>>,
}

impl PartialEq for MessagePayload {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl Eq for MessagePayload {}

impl MessagePayload {
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

impl Deref for MessagePayload {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        &self.bytes
    }
}

impl AsRef<[u8]> for MessagePayload {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

impl From<Vec<u8>> for MessagePayload {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            bytes: bytes.into(),
            wide_stats: None,
            wide_economy: None,
            wide_numbers: None,
            extended_item_options: None,
        }
    }
}

impl PartialEq<Vec<u8>> for MessagePayload {
    fn eq(&self, other: &Vec<u8>) -> bool {
        self.as_ref() == other.as_slice()
    }
}

impl PartialEq<MessagePayload> for Vec<u8> {
    fn eq(&self, other: &MessagePayload) -> bool {
        self.as_slice() == other.as_ref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub command: i8,
    pub payload: MessagePayload,
}

impl Message {
    #[must_use]
    pub fn new(command: i8, payload: Vec<u8>) -> Self {
        Self {
            command,
            payload: payload.into(),
        }
    }

    #[must_use]
    pub fn reader(&self) -> MessageReader<'_> {
        MessageReader::new(&self.payload)
    }

    #[must_use]
    pub fn with_wide_stats(self) -> Self {
        self.with_wide_numbers(true, false)
    }

    #[must_use]
    pub fn with_item_option_extension(mut self, extended: Self) -> Self {
        debug_assert_eq!(self.command, extended.command);
        self.payload.extended_item_options = Some(Box::new(extended.payload));
        self
    }

    #[must_use]
    pub fn with_extended_item_options(mut self, enabled: bool) -> Self {
        if enabled && let Some(payload) = self.payload.extended_item_options.take() {
            self.payload = *payload;
        }
        self
    }

    #[must_use]
    pub fn with_wide_numbers(mut self, stats: bool, economy: bool) -> Self {
        let selected = match (stats, economy) {
            (true, true) => &mut self.payload.wide_numbers,
            (true, false) => &mut self.payload.wide_stats,
            (false, true) => &mut self.payload.wide_economy,
            (false, false) => return self,
        };
        if let Some(bytes) = selected.take() {
            self.payload.bytes = bytes;
        }
        self
    }
}

#[derive(Clone, Debug)]
pub struct MessageReader<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl<'a> MessageReader<'a> {
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, cursor: 0 }
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.cursor
    }

    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.bytes.len() - self.cursor
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], ProtocolError> {
        if self.remaining() < count {
            return Err(ProtocolError::UnexpectedEof {
                needed: count,
                remaining: self.remaining(),
            });
        }
        let start = self.cursor;
        self.cursor += count;
        Ok(&self.bytes[start..self.cursor])
    }

    pub fn read_u8(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.take(1)?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8, ProtocolError> {
        Ok(i8::from_be_bytes([self.read_u8()?]))
    }

    pub fn read_bool(&mut self) -> Result<bool, ProtocolError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(ProtocolError::InvalidBoolean(value)),
        }
    }

    pub fn read_u16(&mut self) -> Result<u16, ProtocolError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_i16(&mut self) -> Result<i16, ProtocolError> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_i32(&mut self) -> Result<i32, ProtocolError> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes(
            bytes.try_into().expect("slice length checked"),
        ))
    }

    pub fn read_i64(&mut self) -> Result<i64, ProtocolError> {
        let bytes = self.take(8)?;
        Ok(i64::from_be_bytes(
            bytes.try_into().expect("slice length checked"),
        ))
    }

    pub fn read_utf(&mut self) -> Result<String, ProtocolError> {
        let size = usize::from(self.read_u16()?);
        decode_modified_utf8(self.take(size)?)
    }

    pub fn read_remaining(&mut self) -> &'a [u8] {
        let remaining = &self.bytes[self.cursor..];
        self.cursor = self.bytes.len();
        remaining
    }
}

#[derive(Clone, Debug, Default)]
pub struct MessageWriter {
    bytes: Vec<u8>,
    stat_fields: Vec<(usize, usize, i64)>,
    economy_fields: Vec<(usize, usize, i64)>,
    item_option_fields: Vec<(usize, u16)>,
}

impl MessageWriter {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            stat_fields: Vec::new(),
            economy_fields: Vec::new(),
            item_option_fields: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
            stat_fields: Vec::new(),
            economy_fields: Vec::new(),
            item_option_fields: Vec::new(),
        }
    }

    pub fn write_u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn write_item_option_id(&mut self, value: i16) {
        if let Ok(legacy) = u8::try_from(value)
            && legacy < u8::MAX
        {
            self.write_u8(legacy);
        } else if let Ok(extended) = u16::try_from(value) {
            self.item_option_fields.push((self.bytes.len(), extended));
            self.write_u8(73);
        } else {
            self.write_u8(73);
        }
    }

    pub fn write_i8(&mut self, value: i8) {
        self.bytes.push(value.to_be_bytes()[0]);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.bytes.push(u8::from(value));
    }

    pub fn write_u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i16(&mut self, value: i16) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_stat_i64(&mut self, value: i64) {
        self.stat_fields.push((self.bytes.len(), 4, value));
        self.write_i32(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    }

    pub fn write_stat_i64_legacy_i16(&mut self, value: i64) {
        self.stat_fields.push((self.bytes.len(), 2, value));
        self.write_i16(value.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16);
    }

    pub fn write_economy_i64(&mut self, value: i64) {
        self.economy_fields.push((self.bytes.len(), 4, value));
        self.write_i32(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    }

    pub fn write_utf(&mut self, value: &str) -> Result<(), ProtocolError> {
        let start_offset = self.bytes.len();
        self.bytes.extend_from_slice(&[0, 0]);
        encode_modified_utf8_into(value, &mut self.bytes)?;
        let encoded_len = self.bytes.len() - start_offset - 2;
        let u16_len = u16::try_from(encoded_len)
            .map_err(|_| ProtocolError::UtfPayloadTooLarge(encoded_len))?;
        let len_bytes = u16_len.to_be_bytes();
        self.bytes[start_offset] = len_bytes[0];
        self.bytes[start_offset + 1] = len_bytes[1];
        Ok(())
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    #[must_use]
    pub fn into_inner(self) -> Vec<u8> {
        self.bytes
    }

    #[must_use]
    pub fn into_message(mut self, command: i8) -> Message {
        let item_option_fields = std::mem::take(&mut self.item_option_fields);
        let extended_item_options = if item_option_fields.is_empty() {
            None
        } else {
            let mut expanded =
                MessageWriter::with_capacity(self.bytes.len() + item_option_fields.len() * 2);
            let mut cursor = 0;
            for &(offset, value) in &item_option_fields {
                expanded.write_bytes(&self.bytes[cursor..offset]);
                expanded.write_u8(u8::MAX);
                expanded.write_u16(value);
                cursor = offset + 1;
            }
            expanded.write_bytes(&self.bytes[cursor..]);
            let relocate = |fields: &[(usize, usize, i64)]| {
                fields
                    .iter()
                    .map(|&(offset, width, value)| {
                        let extra =
                            item_option_fields.partition_point(|field| field.0 < offset) * 2;
                        (offset + extra, width, value)
                    })
                    .collect()
            };
            expanded.stat_fields = relocate(&self.stat_fields);
            expanded.economy_fields = relocate(&self.economy_fields);
            Some(Box::new(expanded.into_message(command).payload))
        };
        let encode_wide = |fields: &[(usize, usize, i64)]| -> Option<Arc<[u8]>> {
            if fields.is_empty() {
                return None;
            }
            let mut bytes = Vec::with_capacity(self.bytes.len() + fields.len() * 6);
            let mut cursor = 0;
            for &(offset, legacy_width, value) in fields {
                bytes.extend_from_slice(&self.bytes[cursor..offset]);
                bytes.extend_from_slice(&value.to_be_bytes());
                cursor = offset + legacy_width;
            }
            bytes.extend_from_slice(&self.bytes[cursor..]);
            Some(bytes.into())
        };
        let wide_stats = encode_wide(&self.stat_fields);
        let wide_economy = encode_wide(&self.economy_fields);
        let wide_numbers = if self.stat_fields.is_empty() {
            wide_economy.clone()
        } else if self.economy_fields.is_empty() {
            wide_stats.clone()
        } else {
            let mut fields = self.stat_fields.clone();
            fields.extend_from_slice(&self.economy_fields);
            fields.sort_unstable_by_key(|field| field.0);
            encode_wide(&fields)
        };
        Message {
            command,
            payload: MessagePayload {
                bytes: self.bytes.into(),
                wide_stats,
                wide_economy,
                wide_numbers,
                extended_item_options,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_item_options_preserve_framing_with_every_numeric_capability_combination() {
        let mut writer = MessageWriter::new();
        writer.write_u8(7);
        writer.write_stat_i64(90_000);
        writer.write_item_option_id(273);
        writer.write_i16(12);
        writer.write_item_option_id(14);
        writer.write_economy_i64(5_000_000_000);
        writer.write_item_option_id(276);
        writer.write_stat_i64_legacy_i16(50_000);
        writer.write_bool(true);
        let message = writer.into_message(-36);
        for extended in [false, true] {
            for stats in [false, true] {
                for economy in [false, true] {
                    let selected = message
                        .clone()
                        .with_extended_item_options(extended)
                        .with_wide_numbers(stats, economy);
                    let mut reader = selected.reader();
                    assert_eq!(reader.read_u8().unwrap(), 7);
                    assert_eq!(
                        if stats {
                            reader.read_i64().unwrap()
                        } else {
                            i64::from(reader.read_i32().unwrap())
                        },
                        90_000
                    );
                    assert_eq!(reader.read_u8().unwrap(), if extended { 255 } else { 73 });
                    if extended {
                        assert_eq!(reader.read_u16().unwrap(), 273);
                    }
                    assert_eq!(reader.read_i16().unwrap(), 12);
                    assert_eq!(reader.read_u8().unwrap(), 14);
                    assert_eq!(
                        if economy {
                            reader.read_i64().unwrap()
                        } else {
                            i64::from(reader.read_i32().unwrap())
                        },
                        if economy {
                            5_000_000_000
                        } else {
                            i64::from(i32::MAX)
                        }
                    );
                    assert_eq!(reader.read_u8().unwrap(), if extended { 255 } else { 73 });
                    if extended {
                        assert_eq!(reader.read_u16().unwrap(), 276);
                    }
                    assert_eq!(
                        if stats {
                            reader.read_i64().unwrap()
                        } else {
                            i64::from(reader.read_i16().unwrap())
                        },
                        if stats { 50_000 } else { i64::from(i16::MAX) }
                    );
                    assert!(reader.read_bool().unwrap());
                    assert_eq!(reader.remaining(), 0);
                }
            }
        }
    }

    #[test]
    fn extended_item_option_boundary_keeps_legacy_ids_and_uses_escape_for_255_and_above() {
        let mut writer = MessageWriter::new();
        for option_id in [0, 73, 254, 255, 276, i16::MAX, -1] {
            writer.write_item_option_id(option_id);
        }
        let message = writer.into_message(-36);
        assert_eq!(message.payload, vec![0, 73, 254, 73, 73, 73, 73]);
        assert_eq!(
            message.with_extended_item_options(true).payload,
            vec![0, 73, 254, 255, 0, 255, 255, 1, 20, 255, 127, 255, 73]
        );
    }

    #[test]
    fn reads_and_writes_big_endian_values() {
        let mut writer = MessageWriter::new();
        writer.write_i8(-3);
        writer.write_bool(true);
        writer.write_i16(-1234);
        writer.write_i32(0x1234_5678);
        writer.write_i64(-9);
        writer.write_utf("NRO\0€").unwrap();

        let bytes = writer.into_inner();
        let mut reader = MessageReader::new(&bytes);
        assert_eq!(reader.read_i8().unwrap(), -3);
        assert!(reader.read_bool().unwrap());
        assert_eq!(reader.read_i16().unwrap(), -1234);
        assert_eq!(reader.read_i32().unwrap(), 0x1234_5678);
        assert_eq!(reader.read_i64().unwrap(), -9);
        assert_eq!(reader.read_utf().unwrap(), "NRO\0€");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn wide_stats_preserve_ids_framing_and_legacy_numeric_widths() {
        let mut writer = MessageWriter::new();
        writer.write_u8(14);
        writer.write_i32(-123);
        writer.write_stat_i64(5_000_000_000);
        writer.write_bool(true);
        writer.write_stat_i64_legacy_i16(3_000_000_000);
        writer.write_utf("tail").unwrap();
        writer.write_stat_i64(-4_000_000_000);
        let legacy = writer.into_message(-30);
        let mut reader = legacy.reader();
        assert_eq!(reader.read_u8().unwrap(), 14);
        assert_eq!(reader.read_i32().unwrap(), -123);
        assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        assert!(reader.read_bool().unwrap());
        assert_eq!(reader.read_i16().unwrap(), i16::MAX);
        assert_eq!(reader.read_utf().unwrap(), "tail");
        assert_eq!(reader.read_i32().unwrap(), i32::MIN);
        assert_eq!(reader.remaining(), 0);
        let wide = legacy.clone().with_wide_stats();
        let mut reader = wide.reader();
        assert_eq!(reader.read_u8().unwrap(), 14);
        assert_eq!(reader.read_i32().unwrap(), -123);
        assert_eq!(reader.read_i64().unwrap(), 5_000_000_000);
        assert!(reader.read_bool().unwrap());
        assert_eq!(reader.read_i64().unwrap(), 3_000_000_000);
        assert_eq!(reader.read_utf().unwrap(), "tail");
        assert_eq!(reader.read_i64().unwrap(), -4_000_000_000);
        assert_eq!(reader.remaining(), 0);
        assert_eq!(wide.clone().with_wide_stats(), wide);
        assert_eq!(legacy.payload.len() + 14, wide.payload.len());
    }

    #[test]
    fn wide_stats_leave_unmarked_messages_unchanged() {
        let mut writer = MessageWriter::new();
        writer.write_i32(123);
        writer.write_i64(5_000_000_000);
        let message = writer.into_message(-30);
        assert_eq!(message.clone().with_wide_stats(), message);
        assert_eq!(message.payload.len(), 12);
    }

    #[test]
    fn rejects_truncated_values() {
        let mut reader = MessageReader::new(&[0x12]);
        assert!(matches!(
            reader.read_i16(),
            Err(ProtocolError::UnexpectedEof { .. })
        ));
    }
}
