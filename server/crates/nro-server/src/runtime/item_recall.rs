use crate::runtime::json_escape_runtime;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct RecalledItemDetail {
    pub player_id: i64,
    pub player_name: String,
    pub location: String, // "bag" or "box"
    pub slot: u16,
    pub template_id: i16,
    pub quantity: i64,
    pub created_at_ms: u64,
}

impl RecalledItemDetail {
    #[must_use]
    pub fn to_json(&self) -> String {
        format!(
            r#"{{"player_id":{},"player_name":"{}","location":"{}","slot":{},"template_id":{},"quantity":{},"created_at_ms":{}}}"#,
            self.player_id,
            json_escape_runtime(&self.player_name),
            self.location,
            self.slot,
            self.template_id,
            self.quantity,
            self.created_at_ms
        )
    }
}

#[derive(Clone, Debug)]
pub struct ItemRecallAuditLog {
    pub timestamp_ms: u64,
    pub target_player_id: Option<i64>,
    pub target_template_id: Option<i16>,
    pub target_slot: Option<u16>,
    pub target_created_at_ms: Option<u64>,
    pub dry_run: bool,
    pub reason: String,
    pub items_found: usize,
    pub items_removed: usize,
    pub affected_items: Vec<RecalledItemDetail>,
}

impl ItemRecallAuditLog {
    #[must_use]
    pub fn to_json(&self) -> String {
        let items_json = self
            .affected_items
            .iter()
            .map(RecalledItemDetail::to_json)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"timestamp_ms":{},"target_player_id":{},"target_template_id":{},"target_slot":{},"target_created_at_ms":{},"dry_run":{},"reason":"{}","items_found":{},"items_removed":{},"affected_items":[{}]}}"#,
            self.timestamp_ms,
            self.target_player_id
                .map_or("null".to_owned(), |v| v.to_string()),
            self.target_template_id
                .map_or("null".to_owned(), |v| v.to_string()),
            self.target_slot
                .map_or("null".to_owned(), |v| v.to_string()),
            self.target_created_at_ms
                .map_or("null".to_owned(), |v| v.to_string()),
            self.dry_run,
            json_escape_runtime(&self.reason),
            self.items_found,
            self.items_removed,
            items_json,
        )
    }

    pub fn append_to_file(&self, runtime_dir: &Path) {
        if nro_database::storage::enabled() {
            if let Err(error) = nro_database::storage::append_json("item_recalls", &self.to_json())
            {
                eprintln!("MongoDB item recall audit failed: {error}");
            }
            return;
        }
        let _ = std::fs::create_dir_all(runtime_dir);
        let path = runtime_dir.join("item_recalls.ndjson");
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(file, "{}", self.to_json());
        }
    }
}
