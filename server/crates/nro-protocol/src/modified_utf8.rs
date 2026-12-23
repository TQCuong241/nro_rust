use crate::ProtocolError;

pub fn encode_modified_utf8_into(value: &str, output: &mut Vec<u8>) -> Result<(), ProtocolError> {
    if value.is_ascii() && !value.as_bytes().contains(&0) {
        if value.len() > usize::from(u16::MAX) {
            return Err(ProtocolError::UtfPayloadTooLarge(value.len()));
        }
        output.extend_from_slice(value.as_bytes());
        return Ok(());
    }
    let start_len = output.len();
    for unit in value.encode_utf16() {
        match unit {
            0 => output.extend_from_slice(&[0xC0, 0x80]),
            0x0001..=0x007F => output.push(u8::try_from(unit).expect("ASCII unit fits u8")),
            0x0080..=0x07FF => {
                output
                    .push(u8::try_from(0xC0 | ((unit >> 6) & 0x1F)).expect("masked value fits u8"));
                output.push(u8::try_from(0x80 | (unit & 0x3F)).expect("masked value fits u8"));
            }
            _ => {
                output.push(
                    u8::try_from(0xE0 | ((unit >> 12) & 0x0F)).expect("masked value fits u8"),
                );
                output
                    .push(u8::try_from(0x80 | ((unit >> 6) & 0x3F)).expect("masked value fits u8"));
                output.push(u8::try_from(0x80 | (unit & 0x3F)).expect("masked value fits u8"));
            }
        }
        if output.len().saturating_sub(start_len) > usize::from(u16::MAX) {
            return Err(ProtocolError::UtfPayloadTooLarge(
                output.len().saturating_sub(start_len),
            ));
        }
    }
    Ok(())
}

pub fn encode_modified_utf8(value: &str) -> Result<Vec<u8>, ProtocolError> {
    let mut encoded = Vec::with_capacity(value.len());
    encode_modified_utf8_into(value, &mut encoded)?;
    Ok(encoded)
}

pub fn decode_modified_utf8(bytes: &[u8]) -> Result<String, ProtocolError> {
    if bytes.is_ascii() && !bytes.contains(&0) {
        return Ok(String::from_utf8(bytes.to_vec()).expect("valid ASCII is valid UTF-8"));
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut offset = 0;

    while offset < bytes.len() {
        let first = bytes[offset];
        match first {
            0x01..=0x7F => {
                units.push(u16::from(first));
                offset += 1;
            }
            0xC0..=0xDF => {
                let second = continuation(bytes, offset, 1)?;
                let unit = (u16::from(first & 0x1F) << 6) | u16::from(second & 0x3F);
                if unit == 0 {
                    if first != 0xC0 || second != 0x80 {
                        return invalid(offset, "invalid NUL encoding");
                    }
                } else if unit < 0x80 {
                    return invalid(offset, "overlong two-byte sequence");
                }
                units.push(unit);
                offset += 2;
            }
            0xE0..=0xEF => {
                let second = continuation(bytes, offset, 1)?;
                let third = continuation(bytes, offset, 2)?;
                let unit = (u16::from(first & 0x0F) << 12)
                    | (u16::from(second & 0x3F) << 6)
                    | u16::from(third & 0x3F);
                if unit < 0x0800 {
                    return invalid(offset, "overlong three-byte sequence");
                }
                units.push(unit);
                offset += 3;
            }
            _ => return invalid(offset, "unsupported leading byte"),
        }
    }

    String::from_utf16(&units).map_err(|_| ProtocolError::InvalidModifiedUtf8 {
        offset: 0,
        reason: "unpaired UTF-16 surrogate",
    })
}

fn continuation(bytes: &[u8], start: usize, relative: usize) -> Result<u8, ProtocolError> {
    let offset = start + relative;
    let Some(&byte) = bytes.get(offset) else {
        return invalid(start, "truncated sequence");
    };
    if byte & 0xC0 != 0x80 {
        return invalid(offset, "invalid continuation byte");
    }
    Ok(byte)
}

fn invalid<T>(offset: usize, reason: &'static str) -> Result<T, ProtocolError> {
    Err(ProtocolError::InvalidModifiedUtf8 { offset, reason })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_java_modified_utf8_fixture() {
        let encoded = encode_modified_utf8("A\0€").unwrap();
        assert_eq!(encoded, [0x41, 0xC0, 0x80, 0xE2, 0x82, 0xAC]);
        assert_eq!(decode_modified_utf8(&encoded).unwrap(), "A\0€");
    }

    #[test]
    fn supplementary_char_uses_cesu8_surrogate_pair() {
        let encoded = encode_modified_utf8("😀").unwrap();
        assert_eq!(encoded, [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]);
        assert_eq!(decode_modified_utf8(&encoded).unwrap(), "😀");
    }

    #[test]
    fn rejects_raw_nul() {
        assert!(decode_modified_utf8(&[0]).is_err());
    }
}
