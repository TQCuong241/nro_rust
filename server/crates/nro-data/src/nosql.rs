use crate::{
    DataError,
    records::{CatalogRecord, CatalogValue},
};
use std::path::Path;

pub(crate) fn parse_collection(
    directory: &Path,
    table: &str,
    required: bool,
) -> Result<Vec<CatalogRecord>, DataError> {
    let path = directory.join(format!("{table}.json"));
    if !path.is_file() {
        return if required {
            Err(DataError::MissingCollection(path.display().to_string()))
        } else {
            Ok(Vec::new())
        };
    }

    let content = std::fs::read_to_string(&path).map_err(DataError::Io)?;
    let documents = split_documents(&content);
    if required && documents.is_empty() {
        return Err(nosql_error(&path, 0, "collection is empty"));
    }

    documents
        .into_iter()
        .enumerate()
        .map(|(index, document)| parse_document(&path, table, index + 1, document))
        .collect()
}

fn split_documents(content: &str) -> Vec<&str> {
    let line_documents = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    if !line_documents.is_empty()
        && line_documents
            .iter()
            .all(|line| line.starts_with('{') && line.ends_with('}'))
    {
        return line_documents;
    }

    let bytes = content.as_bytes();
    let mut documents = Vec::new();
    let mut start = None;
    let mut depth = 0_u32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate() {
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
        match byte {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth = depth.saturating_add(1);
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some(document_start) = start.take()
                {
                    documents.push(content[document_start..=index].trim());
                }
            }
            _ => {}
        }
    }
    documents
}

pub(crate) fn parse_document(
    path: &Path,
    table: &str,
    document_index: usize,
    document: &str,
) -> Result<CatalogRecord, DataError> {
    let document = document.trim();
    let bytes = document.as_bytes();
    if bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
        return Err(nosql_error(
            path,
            document_index,
            "document phải là một JSON object",
        ));
    }

    let mut cursor = 1_usize;
    let mut columns = Vec::new();
    let mut row = Vec::new();
    loop {
        skip_whitespace(bytes, &mut cursor);
        if bytes.get(cursor) == Some(&b'}') {
            break;
        }
        if !columns.is_empty() {
            if bytes.get(cursor) != Some(&b',') {
                return Err(nosql_error(
                    path,
                    document_index,
                    "expected a comma between fields",
                ));
            }
            cursor += 1;
            skip_whitespace(bytes, &mut cursor);
        }

        let key = parse_string(path, document_index, document, &mut cursor)?;
        skip_whitespace(bytes, &mut cursor);
        if bytes.get(cursor) != Some(&b':') {
            return Err(nosql_error(
                path,
                document_index,
                "expected a colon after field name",
            ));
        }
        cursor += 1;
        skip_whitespace(bytes, &mut cursor);

        let value = parse_value(path, document_index, document, &mut cursor)?;
        let column = if key == "_id" { "id".to_owned() } else { key };
        if columns
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&column))
        {
            return Err(nosql_error(
                path,
                document_index,
                &format!("duplicate field {column}"),
            ));
        }
        columns.push(column);
        row.push(value);
    }

    Ok(CatalogRecord {
        table: table.to_owned(),
        columns,
        rows: vec![row],
    })
}

fn parse_value(
    path: &Path,
    document_index: usize,
    document: &str,
    cursor: &mut usize,
) -> Result<CatalogValue, DataError> {
    let bytes = document.as_bytes();
    match bytes.get(*cursor) {
        Some(b'"') => parse_string(path, document_index, document, cursor).map(CatalogValue::Text),
        Some(b'[' | b'{') => {
            let start = *cursor;
            let end = find_balanced_value(document, start).ok_or_else(|| {
                nosql_error(path, document_index, "JSON nested value không kết thúc")
            })?;
            *cursor = end + 1;
            Ok(CatalogValue::Text(document[start..=end].to_owned()))
        }
        Some(_) => {
            let start = *cursor;
            while bytes
                .get(*cursor)
                .is_some_and(|byte| !matches!(byte, b',' | b'}'))
            {
                *cursor += 1;
            }
            let value = document[start..*cursor].trim();
            if value.eq_ignore_ascii_case("null") {
                Ok(CatalogValue::Null)
            } else if value.is_empty() {
                Err(nosql_error(path, document_index, "field value is empty"))
            } else {
                Ok(CatalogValue::Text(value.to_owned()))
            }
        }
        None => Err(nosql_error(path, document_index, "field value is missing")),
    }
}

fn find_balanced_value(document: &str, start: usize) -> Option<usize> {
    find_balanced_value_strict(document, start)
        .or_else(|| find_balanced_value_loose(document, start))
}

fn find_balanced_value_strict(document: &str, start: usize) -> Option<usize> {
    let bytes = document.as_bytes();
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate().skip(start) {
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
        match byte {
            b'"' => in_string = true,
            b'[' => stack.push(b']'),
            b'{' => stack.push(b'}'),
            b']' | b'}' => {
                if stack.pop() != Some(byte) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_balanced_value_loose(document: &str, start: usize) -> Option<usize> {
    let mut stack = Vec::new();
    for (index, &byte) in document.as_bytes().iter().enumerate().skip(start) {
        match byte {
            b'[' => stack.push(b']'),
            b'{' => stack.push(b'}'),
            b']' | b'}' => {
                if stack.pop() != Some(byte) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_string(
    path: &Path,
    document_index: usize,
    document: &str,
    cursor: &mut usize,
) -> Result<String, DataError> {
    let bytes = document.as_bytes();
    if bytes.get(*cursor) != Some(&b'"') {
        return Err(nosql_error(
            path,
            document_index,
            "expected a quoted string",
        ));
    }
    *cursor += 1;
    let mut output = Vec::new();
    while let Some(&byte) = bytes.get(*cursor) {
        *cursor += 1;
        match byte {
            b'"' => {
                return String::from_utf8(output).map_err(|_| {
                    nosql_error(path, document_index, " chuỗi chứa UTF-8 không hợp lệ")
                });
            }
            b'\\' => {
                let escaped = *bytes.get(*cursor).ok_or_else(|| {
                    nosql_error(path, document_index, "chuỗi kết thúc bằng escape")
                })?;
                *cursor += 1;
                match escaped {
                    b'"' | b'\\' | b'/' => output.push(escaped),
                    b'b' => output.push(8),
                    b'f' => output.push(12),
                    b'n' => output.push(b'\n'),
                    b'r' => output.push(b'\r'),
                    b't' => output.push(b'\t'),
                    b'u' => push_unicode_escape(path, document_index, bytes, cursor, &mut output)?,
                    _ => {
                        return Err(nosql_error(
                            path,
                            document_index,
                            "chuỗi chứa escape không được hỗ trợ",
                        ));
                    }
                }
            }
            0..=31 => {
                return Err(nosql_error(
                    path,
                    document_index,
                    "chuỗi chứa ký tự điều khiển không được escape",
                ));
            }
            _ => output.push(byte),
        }
    }
    Err(nosql_error(
        path,
        document_index,
        "chuỗi kết thúc không hợp lệ",
    ))
}

fn push_unicode_escape(
    path: &Path,
    document_index: usize,
    bytes: &[u8],
    cursor: &mut usize,
    output: &mut Vec<u8>,
) -> Result<(), DataError> {
    let first = parse_hex_quad(path, document_index, bytes, cursor)?;
    let codepoint = if (0xD800..=0xDBFF).contains(&first) {
        if bytes.get(*cursor..*cursor + 2) != Some(b"\\u") {
            return Err(nosql_error(
                path,
                document_index,
                "high surrogate không có low surrogate",
            ));
        }
        *cursor += 2;
        let second = parse_hex_quad(path, document_index, bytes, cursor)?;
        if !(0xDC00..=0xDFFF).contains(&second) {
            return Err(nosql_error(
                path,
                document_index,
                "low surrogate không hợp lệ",
            ));
        }
        0x1_0000 + (u32::from(first - 0xD800) << 10) + u32::from(second - 0xDC00)
    } else {
        u32::from(first)
    };
    let character = char::from_u32(codepoint)
        .ok_or_else(|| nosql_error(path, document_index, "Unicode escape không hợp lệ"))?;
    let mut encoded = [0_u8; 4];
    output.extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
    Ok(())
}

fn parse_hex_quad(
    path: &Path,
    document_index: usize,
    bytes: &[u8],
    cursor: &mut usize,
) -> Result<u16, DataError> {
    let digits = bytes
        .get(*cursor..*cursor + 4)
        .ok_or_else(|| nosql_error(path, document_index, "Unicode escape bị cắt"))?;
    let mut value = 0_u16;
    for &digit in digits {
        value = value
            .checked_mul(16)
            .and_then(|current| {
                char::from(digit)
                    .to_digit(16)
                    .and_then(|digit| u16::try_from(digit).ok())
                    .map(|digit| current + digit)
            })
            .ok_or_else(|| nosql_error(path, document_index, "Unicode escape không hợp lệ"))?;
    }
    *cursor += 4;
    Ok(value)
}

fn skip_whitespace(bytes: &[u8], cursor: &mut usize) {
    while bytes.get(*cursor).is_some_and(u8::is_ascii_whitespace) {
        *cursor += 1;
    }
}

fn nosql_error(path: &Path, document: usize, reason: &str) -> DataError {
    DataError::NoSql {
        path: path.display().to_string(),
        document,
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ndjson_fields_and_normalizes_mongo_id() {
        let insert = parse_document(
            Path::new("item_template.json"),
            "item_template",
            1,
            r#"{"_id":7,"NAME":"Goku \"SSJ\"","tags":[1,true,null]}"#,
        )
        .unwrap();
        assert_eq!(insert.columns, ["id", "NAME", "tags"]);
        assert_eq!(insert.text(&insert.rows[0], "id").unwrap(), "7");
        assert_eq!(
            insert.text(&insert.rows[0], "name").unwrap(),
            "Goku \"SSJ\""
        );
        assert_eq!(
            insert.text(&insert.rows[0], "tags").unwrap(),
            "[1,true,null]"
        );
    }

    #[test]
    fn accepts_legacy_nested_catalog_values() {
        let insert = parse_document(
            Path::new("map_template.json"),
            "map_template",
            1,
            r#"{"_id":0,"waypoints":["["A",1,2]","["B",3,4]"],"skills":["{"id":1,"info":"x"}"]}"#,
        )
        .unwrap();
        assert!(
            insert
                .text(&insert.rows[0], "waypoints")
                .unwrap()
                .contains('A')
        );
        assert!(
            insert
                .text(&insert.rows[0], "skills")
                .unwrap()
                .contains("\"id\":1")
        );
    }

    #[test]
    fn splits_pretty_printed_json_arrays() {
        let input = "[\n  {\n    \"_id\": 1\n  },\n  {\"_id\": 2}\n]";
        assert_eq!(split_documents(input).len(), 2);
    }
}
