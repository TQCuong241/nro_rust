use super::{helpers::invalid, player_codec::{parse_items_json, OpaquePlayerField}};
use crate::PersistenceError;
use nro_domain::{
    TECHNIQUE_STORAGE_VERSION,CharmState, FragmentAffix, FragmentQuality, FragmentStat, IntrinsicState, ItemTimeState, MabuEggState, TechniqueCore, TechniqueFragment, TechniqueState};

pub(crate) fn parse_top_level_object_fields(
    document: &str,
) -> Result<Vec<OpaquePlayerField>, PersistenceError> {
    JsonCursor::new(document).parse_top_level_fields()
}

pub(crate) struct JsonCursor<'a> {
    source: &'a str,
    cursor: usize,
}

impl<'a> JsonCursor<'a> {
    const MAX_DEPTH: usize = 128;

    const fn new(source: &'a str) -> Self {
        Self { source, cursor: 0 }
    }

    pub(crate) fn parse_top_level_fields(mut self) -> Result<Vec<OpaquePlayerField>, PersistenceError> {
        self.skip_whitespace();
        self.expect_byte(b'{', "player document must start with an object")?;
        self.skip_whitespace();
        let mut fields = Vec::new();
        if self.consume_byte(b'}') {
            self.finish_document()?;
            return Ok(fields);
        }

        loop {
            let name = self.parse_string()?;
            self.skip_whitespace();
            self.expect_byte(b':', "player field name must be followed by ':'")?;
            self.skip_whitespace();
            let value_start = self.cursor;
            self.parse_value(0)?;
            let raw_value = self
                .source
                .get(value_start..self.cursor)
                .ok_or_else(|| invalid("player field value is not valid UTF-8"))?
                .to_owned();
            fields.push(OpaquePlayerField { name, raw_value });

            self.skip_whitespace();
            if self.consume_byte(b'}') {
                self.finish_document()?;
                return Ok(fields);
            }
            self.expect_byte(b',', "player fields must be separated by ','")?;
            self.skip_whitespace();
            if self.peek_byte() == Some(b'}') {
                return Err(invalid("player document contains a trailing comma"));
            }
        }
    }

    pub(crate) fn parse_value(&mut self, depth: usize) -> Result<(), PersistenceError> {
        if depth > Self::MAX_DEPTH {
            return Err(invalid("player JSON nesting is too deep"));
        }
        match self.peek_byte() {
            Some(b'"') => self.parse_string().map(|_| ()),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b't') => self.parse_literal("true"),
            Some(b'f') => self.parse_literal("false"),
            Some(b'n') => self.parse_literal("null"),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(invalid("player field contains an invalid JSON value")),
            None => Err(invalid("player field value is missing")),
        }
    }

    pub(crate) fn parse_object(&mut self, depth: usize) -> Result<(), PersistenceError> {
        self.expect_byte(b'{', "JSON object must start with '{'")?;
        self.skip_whitespace();
        if self.consume_byte(b'}') {
            return Ok(());
        }
        loop {
            self.parse_string()?;
            self.skip_whitespace();
            self.expect_byte(b':', "JSON object key must be followed by ':'")?;
            self.skip_whitespace();
            self.parse_value(depth)?;
            self.skip_whitespace();
            if self.consume_byte(b'}') {
                return Ok(());
            }
            self.expect_byte(b',', "JSON object fields must be separated by ','")?;
            self.skip_whitespace();
            if self.peek_byte() == Some(b'}') {
                return Err(invalid("JSON object contains a trailing comma"));
            }
        }
    }

    pub(crate) fn parse_array(&mut self, depth: usize) -> Result<(), PersistenceError> {
        self.expect_byte(b'[', "JSON array must start with '['")?;
        self.skip_whitespace();
        if self.consume_byte(b']') {
            return Ok(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_whitespace();
            if self.consume_byte(b']') {
                return Ok(());
            }
            self.expect_byte(b',', "JSON array values must be separated by ','")?;
            self.skip_whitespace();
            if self.peek_byte() == Some(b']') {
                return Err(invalid("JSON array contains a trailing comma"));
            }
        }
    }

    pub(crate) fn parse_string(&mut self) -> Result<String, PersistenceError> {
        self.expect_byte(b'"', "JSON string must start with a quote")?;
        let mut decoded = String::new();
        loop {
            let byte = self
                .peek_byte()
                .ok_or_else(|| invalid("JSON string is unterminated"))?;
            match byte {
                b'"' => {
                    self.cursor += 1;
                    return Ok(decoded);
                }
                b'\\' => {
                    self.cursor += 1;
                    self.parse_string_escape(&mut decoded)?;
                }
                0x00..=0x1f => return Err(invalid("JSON string contains a control byte")),
                _ => {
                    let character = self
                        .source
                        .get(self.cursor..)
                        .and_then(|tail| tail.chars().next())
                        .ok_or_else(|| invalid("JSON string is not valid UTF-8"))?;
                    decoded.push(character);
                    self.cursor += character.len_utf8();
                }
            }
        }
    }

    pub(crate) fn parse_string_escape(&mut self, decoded: &mut String) -> Result<(), PersistenceError> {
        let escaped = self
            .peek_byte()
            .ok_or_else(|| invalid("JSON string contains a truncated escape"))?;
        self.cursor += 1;
        match escaped {
            b'"' => decoded.push('"'),
            b'\\' => decoded.push('\\'),
            b'/' => decoded.push('/'),
            b'b' => decoded.push('\u{0008}'),
            b'f' => decoded.push('\u{000c}'),
            b'n' => decoded.push('\n'),
            b'r' => decoded.push('\r'),
            b't' => decoded.push('\t'),
            b'u' => {
                let first = self.parse_hex_quad()?;
                let code_point = if (0xd800..=0xdbff).contains(&first) {
                    if !self.consume_byte(b'\\') || !self.consume_byte(b'u') {
                        return Err(invalid("JSON high surrogate has no low surrogate"));
                    }
                    let second = self.parse_hex_quad()?;
                    if !(0xdc00..=0xdfff).contains(&second) {
                        return Err(invalid("JSON high surrogate has an invalid low surrogate"));
                    }
                    0x1_0000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00)
                } else {
                    if (0xdc00..=0xdfff).contains(&first) {
                        return Err(invalid("JSON string contains an unpaired low surrogate"));
                    }
                    u32::from(first)
                };
                decoded.push(
                    char::from_u32(code_point)
                        .ok_or_else(|| invalid("JSON Unicode escape is invalid"))?,
                );
            }
            _ => return Err(invalid("JSON string contains an invalid escape")),
        }
        Ok(())
    }

    pub(crate) fn parse_hex_quad(&mut self) -> Result<u16, PersistenceError> {
        let end = self
            .cursor
            .checked_add(4)
            .ok_or_else(|| invalid("JSON Unicode escape is too long"))?;
        let value = self
            .source
            .get(self.cursor..end)
            .ok_or_else(|| invalid("JSON Unicode escape is truncated"))?;
        if !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid("JSON Unicode escape is invalid"));
        }
        self.cursor = end;
        u16::from_str_radix(value, 16).map_err(|_| invalid("JSON Unicode escape is invalid"))
    }

    pub(crate) fn parse_literal(&mut self, literal: &str) -> Result<(), PersistenceError> {
        if self
            .source
            .get(self.cursor..)
            .is_some_and(|tail| tail.starts_with(literal))
        {
            self.cursor += literal.len();
            Ok(())
        } else {
            Err(invalid("player field contains an invalid JSON literal"))
        }
    }

    pub(crate) fn parse_number(&mut self) -> Result<(), PersistenceError> {
        self.consume_byte(b'-');
        match self.peek_byte() {
            Some(b'0') => {
                self.cursor += 1;
                if self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                    return Err(invalid("JSON number contains a leading zero"));
                }
            }
            Some(b'1'..=b'9') => {
                self.cursor += 1;
                while self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.cursor += 1;
                }
            }
            _ => return Err(invalid("JSON number has no integer component")),
        }

        if self.consume_byte(b'.') {
            if !self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(invalid("JSON number has no fractional digits"));
            }
            while self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                self.cursor += 1;
            }
        }
        if self
            .peek_byte()
            .is_some_and(|byte| matches!(byte, b'e' | b'E'))
        {
            self.cursor += 1;
            if self
                .peek_byte()
                .is_some_and(|byte| matches!(byte, b'+' | b'-'))
            {
                self.cursor += 1;
            }
            if !self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(invalid("JSON number has no exponent digits"));
            }
            while self.peek_byte().is_some_and(|byte| byte.is_ascii_digit()) {
                self.cursor += 1;
            }
        }
        Ok(())
    }

    pub(crate) fn finish_document(&mut self) -> Result<(), PersistenceError> {
        self.skip_whitespace();
        if self.cursor == self.source.len() {
            Ok(())
        } else {
            Err(invalid("player document contains trailing data"))
        }
    }

    pub(crate) fn skip_whitespace(&mut self) {
        while self
            .peek_byte()
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.cursor += 1;
        }
    }

    pub(crate) fn expect_byte(&mut self, expected: u8, reason: &'static str) -> Result<(), PersistenceError> {
        if self.consume_byte(expected) {
            Ok(())
        } else {
            Err(invalid(reason))
        }
    }

    pub(crate) fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek_byte() == Some(expected) {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    pub(crate) fn peek_byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.cursor).copied()
    }
}

pub(crate) fn extract_json_str(line: &str, key: &str) -> Option<String> {
    let start = json_value_start(line, key)?;
    if line.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    parse_json_string_at(line, start).map(|(value, _)| value)
}

pub(crate) fn parse_json_string_at(line: &str, start: usize) -> Option<(String, usize)> {
    let bytes = line.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut cursor = start + 1;
    let mut output = String::new();
    while let Some(&byte) = bytes.get(cursor) {
        match byte {
            b'"' => return Some((output, cursor + 1)),
            b'\\' => {
                cursor += 1;
                let escaped = *bytes.get(cursor)?;
                match escaped {
                    b'"' => output.push('"'),
                    b'\\' => output.push('\\'),
                    b'/' => output.push('/'),
                    b'b' => output.push('\u{0008}'),
                    b'f' => output.push('\u{000c}'),
                    b'n' => output.push('\n'),
                    b'r' => output.push('\r'),
                    b't' => output.push('\t'),
                    b'u' => {
                        let hex = line.get(cursor + 1..cursor + 5)?;
                        let code = u16::from_str_radix(hex, 16).ok()?;
                        output.push(char::from_u32(u32::from(code))?);
                        cursor += 4;
                    }
                    _ => return None,
                }
                cursor += 1;
            }
            0x00..=0x1f => return None,
            _ => {
                let character = line.get(cursor..)?.chars().next()?;
                output.push(character);
                cursor += character.len_utf8();
            }
        }
    }
    None
}

pub(crate) fn parse_json_string_values(array: &str) -> Option<Vec<String>> {
    let bytes = array.as_bytes();
    if bytes.first() != Some(&b'[') || bytes.last() != Some(&b']') {
        return None;
    }
    let mut cursor = 1_usize;
    let mut values = Vec::new();
    loop {
        while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b']') {
            return Some(values);
        }
        if !values.is_empty() {
            if bytes.get(cursor) != Some(&b',') {
                return None;
            }
            cursor += 1;
            while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
                cursor += 1;
            }
        }
        let (value, next) = parse_json_string_at(array, cursor)?;
        values.push(value);
        cursor = next;
    }
}

pub(crate) fn extract_json_num(line: &str, key: &str) -> Option<i64> {
    let start = json_value_start(line, key)?;
    let slice = &line[start..];
    let end = slice
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(slice.len());
    if end == 0 {
        return None;
    }
    slice[..end].parse().ok()
}

pub(crate) fn json_number_or<T>(line: &str, key: &str, default: T) -> Option<T>
where
    T: TryFrom<i64>,
{
    if json_value_start(line, key).is_some() {
        T::try_from(extract_json_num(line, key)?).ok()
    } else {
        Some(default)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OptionalJsonNumber<T> {
    MissingOrNull,
    Value(T),
}

pub(crate) fn json_optional_number<T>(line: &str, key: &str) -> Option<OptionalJsonNumber<T>>
where
    T: TryFrom<i64>,
{
    if json_value_start(line, key).is_none() || json_value_is_null(line, key) {
        return Some(OptionalJsonNumber::MissingOrNull);
    }
    T::try_from(extract_json_num(line, key)?)
        .ok()
        .map(OptionalJsonNumber::Value)
}

pub(crate) fn json_value_is_null(line: &str, key: &str) -> bool {
    let Some(position) = json_value_start(line, key) else {
        return false;
    };
    let value = &line[position..];
    let Some(rest) = value.strip_prefix("null") else {
        return false;
    };
    matches!(
        rest.trim_start().as_bytes().first(),
        None | Some(b',' | b'}' | b']')
    )
}

pub(crate) fn extract_json_bool(line: &str, key: &str) -> Option<bool> {
    let value = &line[json_value_start(line, key)?..];
    if value.starts_with("true") {
        Some(true)
    } else if value.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub(crate) fn json_object_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    balanced_json_slice(line, json_value_start(line, key)?, b'{', b'}')
}

pub(crate) fn json_last_object_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let key_without_colon = key.strip_suffix(':').unwrap_or(key);
    let key_pos = line.rfind(key_without_colon)?;
    let start = value_start_after_key(line, key_pos + key_without_colon.len(), key.ends_with(':'))?;
    balanced_json_slice(line, start, b'{', b'}')
}

pub(crate) fn json_array_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    balanced_json_slice(line, json_value_start(line, key)?, b'[', b']')
}

pub(crate) fn json_value_start(line: &str, key: &str) -> Option<usize> {
    let key_without_colon = key.strip_suffix(':').unwrap_or(key);
    let key_pos = line.find(key_without_colon)?;
    value_start_after_key(line, key_pos + key_without_colon.len(), key.ends_with(':'))
}

pub(crate) fn value_start_after_key(line: &str, mut cursor: usize, has_colon: bool) -> Option<usize> {
    while line
        .as_bytes()
        .get(cursor)
        .is_some_and(u8::is_ascii_whitespace)
    {
        cursor += 1;
    }
    if has_colon {
        if line.as_bytes().get(cursor) != Some(&b':') {
            return None;
        }
        cursor += 1;
        while line
            .as_bytes()
            .get(cursor)
            .is_some_and(u8::is_ascii_whitespace)
        {
            cursor += 1;
        }
    }
    Some(cursor)
}

pub(crate) fn balanced_json_slice(line: &str, start: usize, open: u8, close: u8) -> Option<&str> {
    let bytes = line.as_bytes();
    if bytes.get(start) != Some(&open) {
        return None;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in bytes[start..].iter().copied().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        if byte == b'"' {
            in_string = true;
        } else if byte == open {
            depth += 1;
        } else if byte == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return line.get(start..=start + offset);
            }
        }
    }
    None
}

pub(crate) fn parse_integer_array(value: &str) -> Option<Vec<i64>> {
    let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

pub(crate) fn parse_technique_values(values: &[i64]) -> Option<TechniqueState> {
    const VALUES_PER_FRAGMENT: usize = 1 + 4 * 3;
    const LEGACY_VALUES: usize = 1 + 4 * VALUES_PER_FRAGMENT;
    const VERSIONED_VALUES: usize = LEGACY_VALUES + 1;
    if values.is_empty() {
        return Some(TechniqueState::default());
    }
    if !matches!(values.len(), LEGACY_VALUES | VERSIONED_VALUES) {
        return None;
    }
    let versioned = values.len() == VERSIONED_VALUES;
    if versioned && values[LEGACY_VALUES] != TECHNIQUE_STORAGE_VERSION {
        return None;
    }
    let core = TechniqueCore::try_from(u8::try_from(values[0]).ok()?).ok()?;
    let mut fragments = [TechniqueFragment::default(); 4];
    let mut cursor = 1;
    for fragment in &mut fragments {
        fragment.reroll_count = u16::try_from(values[cursor]).ok()?;
        cursor += 1;
        for affix in &mut fragment.affixes {
            let stat = FragmentStat::try_from(u8::try_from(values[cursor]).ok()?).ok()?;
            let stored_value = i16::try_from(values[cursor + 1]).ok()?;
            let value = if versioned {
                stored_value
            } else {
                stored_value.saturating_mul(10)
            };
            let quality = FragmentQuality::try_from(u8::try_from(values[cursor + 2]).ok()?).ok()?;
            let locked = match values[cursor + 3] {
                0 => false,
                1 => true,
                _ => return None,
            };
            *affix = FragmentAffix {
                stat,
                value,
                quality,
                locked,
            };
            cursor += 4;
        }
    }
    Some(TechniqueState { core, fragments })
}

pub(crate) fn parse_item_collection(
    line: &str,
    key: &str,
    default_capacity: usize,
) -> Option<(Vec<nro_domain::ItemStack>, usize, Vec<u64>)> {
    let section = json_object_slice(line, key)?;
    let items = parse_items_json(section)?;
    let capacity = json_number_or(section, r#""capacity":"#, default_capacity)?;
    let mut slot_times = if section.contains(r#""slot_created_at_ms":"#) {
        parse_integer_array(json_array_slice(section, r#""slot_created_at_ms":"#)?)?
            .into_iter()
            .map(u64::try_from)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
    } else {
        Vec::new()
    };
    let max_slot = items
        .iter()
        .map(|item| usize::from(item.slot) + 1)
        .max()
        .unwrap_or(0);
    let capacity = capacity.max(max_slot).max(default_capacity);
    slot_times.resize(capacity, 0);
    Some((items, capacity, slot_times))
}

