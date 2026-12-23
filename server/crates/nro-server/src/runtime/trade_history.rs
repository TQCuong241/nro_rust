use crate::runtime::json_escape_runtime;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub const MAX_IN_MEMORY_TRADES: usize = 1_000;
pub const MAX_HISTORY_FILE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeItemRecord {
    pub slot: u16,
    pub template_id: i16,
    pub quantity: i64,
}

impl TradeItemRecord {
    #[must_use]
    pub fn to_json(&self) -> String {
        format!(
            r#"{{"slot":{},"template_id":{},"quantity":{}}}"#,
            self.slot, self.template_id, self.quantity
        )
    }

    #[must_use]
    pub fn from_json(s: &str) -> Option<Self> {
        let slot = u16::try_from(extract_u64(s, r#""slot":"#)?).ok()?;
        let template_id = i16::try_from(extract_i64(s, r#""template_id":"#)?).ok()?;
        let quantity = extract_i64(s, r#""quantity":"#)?;
        Some(Self {
            slot,
            template_id,
            quantity,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeHistoryRecord {
    pub trade_id: u64,
    pub timestamp_ms: u64,
    pub player_a_id: i64,
    pub player_a_name: String,
    pub player_b_id: i64,
    pub player_b_name: String,
    pub player_a_gold: i64,
    pub player_b_gold: i64,
    pub player_a_items: Vec<TradeItemRecord>,
    pub player_b_items: Vec<TradeItemRecord>,
}

impl TradeHistoryRecord {
    #[must_use]
    pub fn to_json(&self) -> String {
        let a_items = self
            .player_a_items
            .iter()
            .map(TradeItemRecord::to_json)
            .collect::<Vec<_>>()
            .join(",");
        let b_items = self
            .player_b_items
            .iter()
            .map(TradeItemRecord::to_json)
            .collect::<Vec<_>>()
            .join(",");

        format!(
            r#"{{"trade_id":{},"timestamp_ms":{},"player_a_id":{},"player_a_name":"{}","player_b_id":{},"player_b_name":"{}","player_a_gold":{},"player_b_gold":{},"player_a_items":[{}],"player_b_items":[{}]}}"#,
            self.trade_id,
            self.timestamp_ms,
            self.player_a_id,
            json_escape_runtime(&self.player_a_name),
            self.player_b_id,
            json_escape_runtime(&self.player_b_name),
            self.player_a_gold,
            self.player_b_gold,
            a_items,
            b_items,
        )
    }

    #[must_use]
    pub fn from_json(line: &str) -> Option<Self> {
        let trade_id = extract_u64(line, r#""trade_id":"#)?;
        let timestamp_ms = extract_u64(line, r#""timestamp_ms":"#).unwrap_or(0);
        let player_a_id = extract_i64(line, r#""player_a_id":"#)?;
        let player_a_name = extract_escaped_str(line, r#""player_a_name":""#).unwrap_or_default();
        let player_b_id = extract_i64(line, r#""player_b_id":"#)?;
        let player_b_name = extract_escaped_str(line, r#""player_b_name":""#).unwrap_or_default();
        let player_a_gold = extract_i64(line, r#""player_a_gold":"#).unwrap_or(0);
        let player_b_gold = extract_i64(line, r#""player_b_gold":"#).unwrap_or(0);
        let player_a_items = extract_items(line, r#""player_a_items":"#);
        let player_b_items = extract_items(line, r#""player_b_items":"#);

        Some(Self {
            trade_id,
            timestamp_ms,
            player_a_id,
            player_a_name,
            player_b_id,
            player_b_name,
            player_a_gold,
            player_b_gold,
            player_a_items,
            player_b_items,
        })
    }
}

fn extract_u64(source: &str, key: &str) -> Option<u64> {
    let start = source.find(key)? + key.len();
    let rest = &source[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn extract_i64(source: &str, key: &str) -> Option<i64> {
    let start = source.find(key)? + key.len();
    let rest = &source[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn extract_escaped_str(source: &str, key: &str) -> Option<String> {
    let start = source.find(key)? + key.len();
    let bytes = &source.as_bytes()[start..];
    let mut result = Vec::with_capacity(32);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                if i + 1 >= bytes.len() {
                    return None;
                }
                match bytes[i + 1] {
                    b'"' => result.push(b'"'),
                    b'\\' => result.push(b'\\'),
                    b'/' => result.push(b'/'),
                    b'n' => result.push(b'\n'),
                    b'r' => result.push(b'\r'),
                    b't' => result.push(b'\t'),
                    other => {
                        result.push(b'\\');
                        result.push(other);
                    }
                }
                i += 2;
            }
            b'"' => return String::from_utf8(result).ok(),
            b => {
                result.push(b);
                i += 1;
            }
        }
    }
    None
}

fn extract_items(source: &str, key: &str) -> Vec<TradeItemRecord> {
    let Some(start) = source.find(key) else {
        return Vec::new();
    };
    let rest = &source[start + key.len()..];
    let Some(bracket_start) = rest.find('[') else {
        return Vec::new();
    };
    let after_bracket = &rest[bracket_start + 1..];
    let Some(bracket_end) = after_bracket.find(']') else {
        return Vec::new();
    };
    let content = &after_bracket[..bracket_end];
    if content.trim().is_empty() {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut depth = 0;
    let mut item_start = None;
    for (i, b) in content.bytes().enumerate() {
        match b {
            b'{' => {
                if depth == 0 {
                    item_start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(start_idx) = item_start {
                        if let Some(item) = TradeItemRecord::from_json(&content[start_idx..=i]) {
                            items.push(item);
                        }
                    }
                    item_start = None;
                }
            }
            _ => {}
        }
    }
    items
}

#[derive(Clone, Debug, Default)]
pub struct TradeHistoryStore {
    records: Arc<Mutex<VecDeque<TradeHistoryRecord>>>,
}

impl TradeHistoryStore {
    pub fn load_from_dir(runtime_dir: &Path) -> Self {
        let mut queue = VecDeque::new();
        if let Some(database) = nro_database::storage::database() {
            if let Err(error) = database.ensure_collection("trade_history") {
                crate::logging::event(
                    crate::logging::Level::Warn,
                    "trade_history",
                    "ensure_collection_failed",
                    &[("error", error.to_string())],
                );
            } else {
                let _ = database
                    .database()
                    .run_command(nro_database::bson::doc! {
                        "createIndexes": "trade_history",
                        "indexes": [{
                            "key": { "timestamp_ms": -1, "_id": -1 },
                            "name": "trade_history_ts_desc",
                        }]
                    })
                    .run();
                match database
                    .collection("trade_history")
                    .find(nro_database::bson::doc! {})
                    .sort(nro_database::bson::doc! {"timestamp_ms":-1,"_id":-1})
                    .limit(MAX_IN_MEMORY_TRADES as i64)
                    .run()
                {
                    Ok(rows) => {
                        for row in rows {
                            let Ok(row) = row else { continue };
                            let Ok(body) = nro_database::legacy_json(&row) else {
                                continue;
                            };
                            if let Some(record) = TradeHistoryRecord::from_json(&body) {
                                queue.push_front(record);
                            }
                        }
                    }
                    Err(error) => {
                        crate::logging::event(
                            crate::logging::Level::Warn,
                            "trade_history",
                            "load_failed",
                            &[("error", error.to_string())],
                        );
                    }
                }
            }
            return Self {
                records: Arc::new(Mutex::new(queue)),
            };
        }
        let rot_path = runtime_dir.join("trade_history.ndjson.1");
        if let Ok(file) = fs::File::open(&rot_path) {
            let reader = BufReader::new(file);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(record) = TradeHistoryRecord::from_json(&line) {
                    if queue.len() >= MAX_IN_MEMORY_TRADES {
                        queue.pop_front();
                    }
                    queue.push_back(record);
                }
            }
        }
        let path = runtime_dir.join("trade_history.ndjson");
        if let Ok(file) = fs::File::open(&path) {
            let reader = BufReader::new(file);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(record) = TradeHistoryRecord::from_json(&line) {
                    if queue.len() >= MAX_IN_MEMORY_TRADES {
                        queue.pop_front();
                    }
                    queue.push_back(record);
                }
            }
        }
        Self {
            records: Arc::new(Mutex::new(queue)),
        }
    }

    pub fn record_trade(
        &self,
        runtime_dir: &Path,
        record: TradeHistoryRecord,
    ) -> Result<(), io::Error> {
        if let Some(database) = nro_database::storage::database() {
            let fields: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&record.to_json()).map_err(io::Error::other)?;
            let document =
                nro_database::bson::Document::try_from(fields).map_err(io::Error::other)?;
            database
                .collection("trade_history")
                .insert_one(document)
                .run()
                .map_err(io::Error::other)?;
        }
        let mut queue = self.records.lock().expect("trade history lock poisoned");
        if queue.len() >= MAX_IN_MEMORY_TRADES {
            queue.pop_front();
        }
        queue.push_back(record.clone());
        drop(queue);

        if nro_database::storage::enabled() {
            return Ok(());
        }
        fs::create_dir_all(runtime_dir)?;
        let path = runtime_dir.join("trade_history.ndjson");
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() >= MAX_HISTORY_FILE_BYTES {
                let rot_path = runtime_dir.join("trade_history.ndjson.1");
                let _ = fs::remove_file(&rot_path);
                let _ = fs::rename(&path, &rot_path);
            }
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(record.to_json().as_bytes())?;
        file.write_all(b"\n")?;
        file.flush()?;
        Ok(())
    }

    #[must_use]
    pub fn query(
        &self,
        player_id: Option<i64>,
        search_name: Option<&str>,
        limit: usize,
    ) -> Vec<TradeHistoryRecord> {
        let queue = self.records.lock().expect("trade history lock poisoned");
        let mut matches = Vec::new();
        let search = search_name.map(str::to_lowercase);
        for item in queue.iter().rev() {
            if let Some(pid) = player_id {
                if item.player_a_id != pid && item.player_b_id != pid {
                    continue;
                }
            }
            if let Some(ref s) = search {
                let a_match = item.player_a_name.to_lowercase().contains(s);
                let b_match = item.player_b_name.to_lowercase().contains(s);
                if !a_match && !b_match {
                    continue;
                }
            }
            matches.push(item.clone());
            if matches.len() >= limit {
                break;
            }
        }
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trade_history_roundtrips_vietnamese_utf8_names() {
        let record = TradeHistoryRecord {
            trade_id: 99,
            timestamp_ms: 1_795_680_000_000,
            player_a_id: 101,
            player_a_name: "Cường \"Bro\" Đẹp Trai".to_owned(),
            player_b_id: 202,
            player_b_name: "Ngọc Rồng 3 Sao".to_owned(),
            player_a_gold: 500_000,
            player_b_gold: 0,
            player_a_items: vec![TradeItemRecord {
                slot: 3,
                template_id: 14,
                quantity: 1,
            }],
            player_b_items: Vec::new(),
        };
        let encoded = record.to_json();
        let decoded = TradeHistoryRecord::from_json(&encoded)
            .expect("UTF-8 trade history record must decode cleanly");
        assert_eq!(decoded.trade_id, record.trade_id);
        assert_eq!(decoded.player_a_name, record.player_a_name);
        assert_eq!(decoded.player_b_name, record.player_b_name);
        assert_eq!(decoded.player_a_gold, record.player_a_gold);
        assert_eq!(decoded.player_a_items.len(), 1);
        assert_eq!(decoded.player_a_items[0].slot, 3);
        assert_eq!(decoded.player_a_items[0].template_id, 14);
    }
}
