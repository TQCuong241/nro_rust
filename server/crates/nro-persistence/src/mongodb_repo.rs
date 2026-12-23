use crate::{
    AccountRecord, AccountRegistrationOutcome, AccountRepository, AdminAccountMutation,
    AdminAccountMutationResult, ConsignmentRecord, ConsignmentRepository, NewPlayer,
    PersistenceError, PlayerRepository, new_player_snapshot,
};
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use nro_domain::{
    AccountId, CharmState, ClanId, FragmentAffix, FragmentQuality, FragmentStat, Gender,
    IntrinsicState, ItemTimeState, MabuEggState, PetSnapshot, PlayerId, PlayerSnapshot,
    SkillTemplateId, TECHNIQUE_STORAGE_VERSION, TechniqueCore, TechniqueFragment, TechniqueState,
    cap_equipment_star_options, equipment_star_param_within_limit,
};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct MongoDbConfig {
    pub connection_uri: String,
    pub database_name: String,
    pub use_change_journal: bool,
}

impl Default for MongoDbConfig {
    fn default() -> Self {
        Self {
            connection_uri: "mongodb://127.0.0.1:27017".to_string(),
            database_name: "nrochill".to_string(),
            use_change_journal: false,
        }
    }
}

#[derive(Debug)]
pub struct MongoDbRepository {
    native: Option<std::sync::Arc<native::NativeStore>>,
    transaction_accounts: Option<RwLock<Vec<String>>>,
    native_next_account_id: AtomicI64,
    config: MongoDbConfig,
    accounts: RwLock<HashMap<String, (AccountRecord, String)>>,
    players: RwLock<HashMap<AccountId, PlayerSnapshot>>,
    player_id_index: RwLock<HashMap<PlayerId, AccountId>>,
    player_name_index: RwLock<HashMap<String, AccountId>>,
    player_extras: RwLock<HashMap<AccountId, Vec<OpaquePlayerField>>>,
    versions: RwLock<HashMap<AccountId, u64>>,
    consignment: RwLock<Vec<ConsignmentRecord>>,
    clans: RwLock<HashMap<nro_domain::ClanId, crate::ClanRecord>>,
    data_dir: RwLock<Option<PathBuf>>,
    accounts_fingerprint: RwLock<Option<FileFingerprint>>,
    players_fingerprint: RwLock<Option<FileFingerprint>>,
    journal_fingerprint: RwLock<Option<FileFingerprint>>,
    journal_committed_length: AtomicU64,
    journal_write_failed: AtomicBool,
    write_lock: std::sync::Mutex<()>,
    password_workers: AtomicUsize,
    next_player_id: AtomicI64,
    next_clan_id: AtomicI64,
    #[cfg(test)]
    account_file_reads: AtomicUsize,
    #[cfg(test)]
    player_file_reads: AtomicUsize,
}

const TRANSACTION_MARKER: &str = ".nro-persistence.transaction";
const ACCOUNTS_FILE: &str = "accounts.json";
const ACCOUNT_LOCK_FILE: &str = ".nro-accounts.lock";
const ADMIN_MUTATION_LOCK: &str = ".nro-admin-mutation.lock";
const ACCOUNT_TRANSACTION_MARKER: &str = ".nro-account-registration.transaction";
const ACCOUNT_TRANSACTION_TEMPORARY: &str = ".nro-account-registration.tmp";
const ACCOUNT_TRANSACTION_BACKUP: &str = ".nro-account-registration.bak";
const MAX_PASSWORD_WORKERS: usize = 8;
const PLAYERS_FILE: &str = "players.json";
const CONSIGNMENT_FILE: &str = "consignment_market.json";
const CLANS_FILE: &str = "clan.json";
const MAX_STABLE_FILE_READ_ATTEMPTS: usize = 3;

/// Metadata used to avoid reparsing unchanged JSON files on every repository call.
///
/// Length plus both timestamps catches normal in-place writes and atomic replacements. If a
/// filesystem cannot provide a modification timestamp, the file is deliberately treated as
/// uncacheable so external edits can never become permanently invisible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileFingerprint {
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PersistenceTransaction {
    Players,
    Consignment,
    Clans,
    PlayersAndConsignment,
    PlayersAndClans,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TransactionPhase {
    Prepared,
    Committed,
}

#[derive(Debug)]
struct TransactionMarker {
    transaction: PersistenceTransaction,
    phase: TransactionPhase,
    existing_files: Vec<String>,
}

impl PersistenceTransaction {
    const fn name(self) -> &'static str {
        match self {
            Self::Players => "players",
            Self::Consignment => "consignment",
            Self::Clans => "clans",
            Self::PlayersAndConsignment => "players+consignment",
            Self::PlayersAndClans => "players+clans",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "players" => Some(Self::Players),
            "consignment" => Some(Self::Consignment),
            "clans" => Some(Self::Clans),
            "players+consignment" => Some(Self::PlayersAndConsignment),
            "players+clans" => Some(Self::PlayersAndClans),
            _ => None,
        }
    }

    const fn file_names(self) -> &'static [&'static str] {
        match self {
            Self::Players => &[PLAYERS_FILE],
            Self::Consignment => &[CONSIGNMENT_FILE],
            Self::Clans => &[CLANS_FILE],
            Self::PlayersAndConsignment => &[PLAYERS_FILE, CONSIGNMENT_FILE],
            Self::PlayersAndClans => &[PLAYERS_FILE, CLANS_FILE],
        }
    }
}

#[derive(Clone, Debug)]
struct StagedFile {
    destination: PathBuf,
    temporary: PathBuf,
    backup: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpaquePlayerField {
    name: String,
    raw_value: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct StoredPlayerDocument {
    snapshot: PlayerSnapshot,
    extras: Vec<OpaquePlayerField>,
}

type StablePlayerDocuments = (Vec<StoredPlayerDocument>, Option<FileFingerprint>);

struct PasswordWorkGuard<'a>(&'a AtomicUsize);

impl Drop for PasswordWorkGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl StagedFile {
    fn new(data_dir: &Path, file_name: &str) -> Self {
        Self {
            destination: data_dir.join(file_name),
            temporary: data_dir.join(format!("{file_name}.tmp")),
            backup: data_dir.join(format!("{file_name}.bak")),
        }
    }
}

#[allow(clippy::too_many_lines)]
fn read_json_documents(file_path: &Path) -> Result<Vec<String>, PersistenceError> {
    let content = std::fs::read_to_string(file_path)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", file_path.display())))?;
    let trimmed = content.strip_prefix('\u{feff}').unwrap_or(&content).trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut docs = Vec::new();
    let mut current_obj = String::new();
    let mut depth = 0_usize;
    let mut delimiters = Vec::new();
    let mut in_string = false;
    let mut escape = false;
    let mut top_level_array = false;
    let mut array_closed = false;
    let mut array_expects_value = false;
    let mut ndjson_separator_seen = true;

    for ch in trimmed.chars() {
        if escape {
            escape = false;
            if depth > 0 {
                current_obj.push(ch);
            }
            continue;
        }
        if ch == '\\' && in_string {
            escape = true;
            if depth > 0 {
                current_obj.push(ch);
            }
            continue;
        }
        if ch == '"' {
            if depth == 0 {
                return Err(invalid(format!(
                    "{} contains a top-level value that is not an object",
                    file_path.display()
                )));
            }
            in_string = !in_string;
            current_obj.push(ch);
            continue;
        }
        if !in_string {
            if depth == 0 && !top_level_array && ch.is_whitespace() {
                if !docs.is_empty() {
                    ndjson_separator_seen = true;
                }
                continue;
            }
            if ch == '{' {
                if depth == 0 {
                    if array_closed || (top_level_array && !array_expects_value) {
                        return Err(invalid(format!(
                            "{} contains invalid top-level JSON object separation",
                            file_path.display()
                        )));
                    }
                    if !top_level_array && !docs.is_empty() && !ndjson_separator_seen {
                        return Err(invalid(format!(
                            "{} contains adjacent top-level JSON objects without a separator",
                            file_path.display()
                        )));
                    }
                    ndjson_separator_seen = false;
                    if top_level_array {
                        array_expects_value = false;
                    }
                }
                delimiters.push(ch);
                depth += 1;
                current_obj.push(ch);
                continue;
            } else if ch == '}' {
                if delimiters.pop() != Some('{') || depth == 0 {
                    return Err(invalid(format!(
                        "{} contains an unmatched closing brace",
                        file_path.display()
                    )));
                }
                depth -= 1;
                current_obj.push(ch);
                if depth == 0 {
                    docs.push(current_obj.clone());
                    current_obj.clear();
                }
                continue;
            } else if ch == '[' {
                if depth == 0 {
                    if top_level_array || array_closed || !docs.is_empty() {
                        return Err(invalid(format!(
                            "{} contains an invalid top-level array",
                            file_path.display()
                        )));
                    }
                    top_level_array = true;
                    array_expects_value = true;
                }
                delimiters.push(ch);
                if depth > 0 {
                    current_obj.push(ch);
                }
                continue;
            } else if ch == ']' {
                if delimiters.pop() != Some('[') {
                    return Err(invalid(format!(
                        "{} contains an unmatched closing bracket",
                        file_path.display()
                    )));
                }
                if depth > 0 {
                    current_obj.push(ch);
                } else {
                    if !top_level_array || array_closed || (array_expects_value && !docs.is_empty())
                    {
                        return Err(invalid(format!(
                            "{} contains an invalid top-level array ending",
                            file_path.display()
                        )));
                    }
                    array_closed = true;
                }
                continue;
            } else if depth == 0 && ch == ',' {
                if !top_level_array || array_closed || array_expects_value || docs.is_empty() {
                    return Err(invalid(format!(
                        "{} contains an invalid top-level comma",
                        file_path.display()
                    )));
                }
                array_expects_value = true;
                continue;
            } else if depth == 0 && !ch.is_whitespace() {
                return Err(invalid(format!(
                    "{} contains data outside a JSON object",
                    file_path.display()
                )));
            }
        }
        if depth > 0 {
            current_obj.push(ch);
        }
    }
    if depth != 0 || !delimiters.is_empty() || in_string || escape {
        return Err(invalid(format!(
            "{} contains a truncated or unbalanced JSON document",
            file_path.display()
        )));
    }
    if top_level_array && !array_closed {
        return Err(invalid(format!(
            "{} contains an unterminated top-level array",
            file_path.display()
        )));
    }
    Ok(docs)
}

fn read_player_documents(file_path: &Path) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
    read_player_documents_at(file_path, unix_time_millis())
}

#[path = "mongodb/journal.rs"]
mod journal;

fn read_player_documents_at(
    file_path: &Path,
    legacy_rebase_ms: u64,
) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
    let docs = read_json_documents(file_path)?;
    decode_player_documents(&docs, file_path, legacy_rebase_ms)
}

fn decode_player_documents(
    docs: &[String],
    file_path: &Path,
    legacy_rebase_ms: u64,
) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
    let players: Vec<StoredPlayerDocument> = docs
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let top_level_fields = parse_top_level_object_fields(line).map_err(|error| {
                invalid(format!(
                    "{} document {} is malformed: {error}",
                    file_path.display(),
                    index + 1
                ))
            })?;
            let legacy_account_protection = decode_legacy_account_protection(&top_level_fields)?;
            let mut player = parse_player_line_with_fields(&top_level_fields, legacy_rebase_ms)
                .ok_or_else(|| {
                    invalid(format!(
                        "{} document {} is not a supported player document",
                        file_path.display(),
                        index + 1
                    ))
                })?;
            if let Some(enabled) = legacy_account_protection {
                // Until Rust owns the full `baovetaikhoan` tuple, either
                // representation can only enable protection. This prevents a
                // stale false projection from failing open while preserving the
                // raw Java field byte-for-byte.
                player.account_protection_enabled |= enabled;
            }
            // Repair legacy slot metadata before enforcing runtime invariants.
            player.ensure_valid_capacities();
            player.validate().map_err(|error| {
                invalid(format!(
                    "{} document {} contains an invalid player snapshot \
                     (player_id={}, account_id={}, name={:?}): {error}",
                    file_path.display(),
                    index + 1,
                    player.id,
                    player.account_id,
                    player.name,
                ))
            })?;
            let extras = top_level_fields
                .into_iter()
                .filter(|field| !is_owned_player_field(&field.name))
                .collect();
            Ok(StoredPlayerDocument {
                snapshot: player,
                extras,
            })
        })
        .collect::<Result<_, _>>()?;
    let mut account_ids = HashSet::with_capacity(players.len());
    let mut player_ids = HashSet::with_capacity(players.len());
    let mut player_names = HashSet::with_capacity(players.len());
    for document in &players {
        let player = &document.snapshot;
        if !account_ids.insert(player.account_id) {
            return Err(invalid(format!(
                "{} contains duplicate account id {}",
                file_path.display(),
                player.account_id
            )));
        }
        if !player_ids.insert(player.id) {
            return Err(invalid(format!(
                "{} contains duplicate player id {}",
                file_path.display(),
                player.id
            )));
        }
        if !player_names.insert(crate::player_name_key(&player.name)) {
            return Err(invalid(format!(
                "{} contains duplicate player name {}",
                file_path.display(),
                player.name
            )));
        }
    }
    Ok(players)
}

#[cfg(test)]
fn read_player_snapshots(file_path: &Path) -> Result<Vec<PlayerSnapshot>, PersistenceError> {
    read_player_documents(file_path).map(|documents| {
        documents
            .into_iter()
            .map(|document| document.snapshot)
            .collect()
    })
}

// Canonical order matters because the legacy projection helpers scan from the
// start of a document. Rebuilding only these fields in encoder order prevents
// nested keys inside opaque values from shadowing canonical player fields.
const OWNED_PLAYER_FIELDS: &[&str] = &[
    "_id",
    "account_id",
    "name",
    "gender",
    "head",
    "clan_id",
    "has_tennis_spaceship",
    "account_protection_enabled",
    "gold",
    "gems",
    "ruby",
    "coupon",
    "event_currency",
    "power",
    "rebirth_count",
    "potential",
    "stamina",
    "max_stamina",
    "hp",
    "max_hp",
    "mp",
    "max_mp",
    "inventory_count",
    "equipment_count",
    "box_count",
    "location",
    "wallet",
    "stats",
    "fusion_points",
    "hp_point_fusion",
    "mp_point_fusion",
    "dame_point_fusion",
    "friends",
    "enemies",
    "equipment",
    "inventory",
    "box_items",
    "magic_tree",
    "charms",
    "intrinsic",
    "item_time",
    "main_task",
    "noel_2026",
    "daily_task",
    "martial_arts",
    "mabu_egg",
    "pet",
    "skills",
    "skill_shortcuts",
    "selected_skill",
    "event_points",
    "black_ball_rewards",
    "used_gift_codes",
    "radar_cards",
    "data_card",
    "version",
    // Legacy aliases that this parser actually projects into the canonical
    // fields above. Other Java fields stay opaque until they have a real
    // PlayerSnapshot projection.
    "have_tennis_space_ship",
    "data_inventory",
    "data_item_time",
    "data_black_ball",
    "event_point_boss",
    "giftcode",
    "map_id",
    "zone_id",
    "x",
    "y",
];

fn owned_player_field_rank(name: &str) -> Option<usize> {
    OWNED_PLAYER_FIELDS
        .iter()
        .position(|candidate| *candidate == name)
}

fn is_owned_player_field(name: &str) -> bool {
    owned_player_field_rank(name).is_some()
}

fn typed_player_document(fields: &[OpaquePlayerField]) -> String {
    let mut fields = fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            if field.name == "fusion_points" {
                return None;
            }
            owned_player_field_rank(&field.name).map(|rank| (rank, index, field))
        })
        .collect::<Vec<_>>();
    fields.sort_unstable_by_key(|(rank, index, _)| (*rank, *index));

    let mut document = String::from("{");
    for (index, (_, _, field)) in fields.into_iter().enumerate() {
        if index > 0 {
            document.push(',');
        }
        write_player_json_string(&mut document, &field.name);
        document.push(':');
        document.push_str(&field.raw_value);
    }
    document.push('}');
    document
}

fn write_player_json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if control <= '\u{001f}' => {
                write!(output, "\\u{:04x}", u32::from(control))
                    .expect("writing to a String cannot fail");
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

fn encode_stored_player(
    player: &PlayerSnapshot,
    extras: &HashMap<AccountId, Vec<OpaquePlayerField>>,
) -> String {
    let fields = extras
        .get(&player.account_id)
        .into_iter()
        .flatten()
        .map(|field| (field.name.as_str(), field.raw_value.as_str()));
    crate::nosql_player::encode_player_document_with_raw_fields(player, fields)
}

fn decode_legacy_account_protection(
    fields: &[OpaquePlayerField],
) -> Result<Option<bool>, PersistenceError> {
    let mut values = fields.iter().filter(|field| field.name == "baovetaikhoan");
    let Some(field) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(invalid(
            "player document contains duplicate baovetaikhoan fields",
        ));
    }
    crate::legacy_player::decode_account_protection_enabled(&field.raw_value).map(Some)
}

fn parse_top_level_object_fields(
    document: &str,
) -> Result<Vec<OpaquePlayerField>, PersistenceError> {
    JsonCursor::new(document).parse_top_level_fields()
}

struct JsonCursor<'a> {
    source: &'a str,
    cursor: usize,
}

impl<'a> JsonCursor<'a> {
    const MAX_DEPTH: usize = 128;

    const fn new(source: &'a str) -> Self {
        Self { source, cursor: 0 }
    }

    fn parse_top_level_fields(mut self) -> Result<Vec<OpaquePlayerField>, PersistenceError> {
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

    fn parse_value(&mut self, depth: usize) -> Result<(), PersistenceError> {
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

    fn parse_object(&mut self, depth: usize) -> Result<(), PersistenceError> {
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

    fn parse_array(&mut self, depth: usize) -> Result<(), PersistenceError> {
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

    fn parse_string(&mut self) -> Result<String, PersistenceError> {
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

    fn parse_string_escape(&mut self, decoded: &mut String) -> Result<(), PersistenceError> {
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

    fn parse_hex_quad(&mut self) -> Result<u16, PersistenceError> {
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

    fn parse_literal(&mut self, literal: &str) -> Result<(), PersistenceError> {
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

    fn parse_number(&mut self) -> Result<(), PersistenceError> {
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

    fn finish_document(&mut self) -> Result<(), PersistenceError> {
        self.skip_whitespace();
        if self.cursor == self.source.len() {
            Ok(())
        } else {
            Err(invalid("player document contains trailing data"))
        }
    }

    fn skip_whitespace(&mut self) {
        while self
            .peek_byte()
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.cursor += 1;
        }
    }

    fn expect_byte(&mut self, expected: u8, reason: &'static str) -> Result<(), PersistenceError> {
        if self.consume_byte(expected) {
            Ok(())
        } else {
            Err(invalid(reason))
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek_byte() == Some(expected) {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    fn peek_byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.cursor).copied()
    }
}

#[path = "mongodb/native.rs"]
mod native;

impl MongoDbRepository {
    pub fn connect(config: MongoDbConfig) -> Result<Self, PersistenceError> {
        let native = native::NativeStore::connect(&config)?;
        native.sync_id_counters()?;
        let mut repository = Self::new(config);
        repository.native = Some(std::sync::Arc::new(native));
        Ok(repository)
    }

    fn account_documents(&self, path: &Path) -> Result<Vec<String>, PersistenceError> {
        match &self.transaction_accounts {
            Some(documents) => Ok(documents
                .read()
                .expect("transaction accounts poisoned")
                .clone()),
            None => read_json_documents(path),
        }
    }

    fn account_lock(&self, path: &Path) -> Result<Option<File>, PersistenceError> {
        if self.transaction_accounts.is_some() {
            Ok(None)
        } else {
            acquire_exclusive_file_lock(path).map(Some)
        }
    }

    fn recover_accounts(&self, path: &Path) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            Ok(())
        } else {
            recover_account_transaction(path)
        }
    }

    fn replace_account_documents(
        &self,
        path: &Path,
        documents: &[String],
    ) -> Result<Option<FileFingerprint>, PersistenceError> {
        if let Some(memory) = &self.transaction_accounts {
            *memory.write().expect("transaction accounts poisoned") = documents.to_vec();
            Ok(None)
        } else {
            replace_accounts_file(path, documents)
        }
    }
    #[must_use]
    pub fn new(config: MongoDbConfig) -> Self {
        Self {
            config,
            native: None,
            transaction_accounts: None,
            native_next_account_id: AtomicI64::new(0),
            accounts: RwLock::new(HashMap::new()),
            players: RwLock::new(HashMap::new()),
            player_id_index: RwLock::new(HashMap::new()),
            player_name_index: RwLock::new(HashMap::new()),
            player_extras: RwLock::new(HashMap::new()),
            versions: RwLock::new(HashMap::new()),
            consignment: RwLock::new(Vec::new()),
            clans: RwLock::new(HashMap::new()),
            data_dir: RwLock::new(None),
            accounts_fingerprint: RwLock::new(None),
            players_fingerprint: RwLock::new(None),
            journal_fingerprint: RwLock::new(None),
            journal_committed_length: AtomicU64::new(0),
            journal_write_failed: AtomicBool::new(false),
            write_lock: std::sync::Mutex::new(()),
            password_workers: AtomicUsize::new(0),
            next_player_id: AtomicI64::new(10_000),
            next_clan_id: AtomicI64::new(0),
            #[cfg(test)]
            account_file_reads: AtomicUsize::new(0),
            #[cfg(test)]
            player_file_reads: AtomicUsize::new(0),
        }
    }

    pub fn from_data_dir(data_dir: &Path, config: MongoDbConfig) -> Result<Self, PersistenceError> {
        let repo = Self::new(config);
        repo.load_from_dir(data_dir)?;
        Ok(repo)
    }

    pub fn load_from_dir(&self, data_dir: &Path) -> Result<(), PersistenceError> {
        let mongo_dir = resolve_mongodb_data_dir(data_dir)?;
        recover_incomplete_transaction(&mongo_dir)?;
        *self.data_dir.write().expect("data dir lock poisoned") = Some(mongo_dir.clone());
        *self
            .accounts_fingerprint
            .write()
            .expect("accounts fingerprint lock poisoned") = None;
        *self
            .players_fingerprint
            .write()
            .expect("players fingerprint lock poisoned") = None;
        *self
            .journal_fingerprint
            .write()
            .expect("journal fingerprint lock poisoned") = None;
        self.refresh_accounts_from_disk_locked()?;
        self.load_players_file(&mongo_dir)?;
        self.load_clans_file(&mongo_dir)?;
        self.load_consignment_file(&mongo_dir)
    }

    fn load_accounts_file(&self, mongo_dir: &Path) -> Result<(), PersistenceError> {
        let accounts_file = mongo_dir.join(ACCOUNTS_FILE);
        #[cfg(test)]
        self.account_file_reads.fetch_add(1, Ordering::Relaxed);
        let (docs, fingerprint) = if self.transaction_accounts.is_some() {
            (self.account_documents(&accounts_file)?, None)
        } else {
            read_stable_json_documents(&accounts_file)?
        };
        let accounts = parse_account_documents(&accounts_file, &docs)?;
        *self.accounts.write().expect("accounts lock poisoned") = accounts;
        *self
            .accounts_fingerprint
            .write()
            .expect("accounts fingerprint lock poisoned") = fingerprint;
        Ok(())
    }

    fn accounts_file_needs_refresh(&self) -> Result<bool, PersistenceError> {
        let Some(data_dir) = self
            .data_dir
            .read()
            .expect("data dir lock poisoned")
            .clone()
        else {
            return Ok(false);
        };
        if path_exists(&data_dir.join(ACCOUNT_TRANSACTION_MARKER))?
            || path_exists(&data_dir.join(ACCOUNT_TRANSACTION_TEMPORARY))?
            || path_exists(&data_dir.join(ACCOUNT_TRANSACTION_BACKUP))?
        {
            return Ok(true);
        }
        cached_file_is_current(&data_dir.join(ACCOUNTS_FILE), &self.accounts_fingerprint)
            .map(|current| !current)
    }

    fn ensure_accounts_current(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        if self.accounts_file_needs_refresh()? {
            let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
            self.refresh_accounts_from_disk_locked()?;
        }
        Ok(())
    }

    fn refresh_accounts_from_disk_locked(&self) -> Result<(), PersistenceError> {
        let Some(data_dir) = self
            .data_dir
            .read()
            .expect("data dir lock poisoned")
            .clone()
        else {
            return Ok(());
        };
        let _account_lock = acquire_exclusive_file_lock(&data_dir.join(ACCOUNT_LOCK_FILE))?;
        recover_account_transaction(&data_dir)?;
        if cached_file_is_current(&data_dir.join(ACCOUNTS_FILE), &self.accounts_fingerprint)? {
            return Ok(());
        }
        self.load_accounts_file(&data_dir)
    }

    fn load_players_file(&self, mongo_dir: &Path) -> Result<(), PersistenceError> {
        let players_file = mongo_dir.join(PLAYERS_FILE);
        let (mut documents, fingerprint) = self.read_player_documents_stable(&players_file)?;
        let journal_file = mongo_dir.join("players.journal");
        if journal_file.is_file() {
            journal::overlay_journal_documents(
                &mut documents,
                self.read_player_journal_stable(&journal_file)?,
            );
        }
        let account_ids = self
            .accounts
            .read()
            .expect("accounts lock poisoned")
            .values()
            .map(|(account, _)| account.id)
            .collect::<HashSet<_>>();
        if let Some(player) = documents
            .iter()
            .map(|document| &document.snapshot)
            .find(|player| !account_ids.contains(&player.account_id))
        {
            return Err(invalid(format!(
                "{} contains player {} for unknown account id {}",
                players_file.display(),
                player.id,
                player.account_id
            )));
        }
        let mut max_player_id = 9_999_i64;
        let mut players = HashMap::with_capacity(documents.len());
        let mut id_index = HashMap::with_capacity(documents.len());
        let mut name_index = HashMap::with_capacity(documents.len());
        let mut versions = HashMap::with_capacity(documents.len());
        let mut extras = HashMap::with_capacity(documents.len());
        for document in documents {
            let player = document.snapshot;
            max_player_id = max_player_id.max(player.id.0);
            id_index.insert(player.id, player.account_id);
            name_index.insert(crate::player_name_key(&player.name), player.account_id);
            extras.insert(player.account_id, document.extras);
            versions.insert(player.account_id, player.version);
            players.insert(player.account_id, player);
        }
        *self.players.write().expect("players lock poisoned") = players;
        *self
            .player_id_index
            .write()
            .expect("player_id_index lock poisoned") = id_index;
        *self
            .player_name_index
            .write()
            .expect("player_name_index lock poisoned") = name_index;
        *self.versions.write().expect("versions lock poisoned") = versions;
        *self
            .player_extras
            .write()
            .expect("player extras lock poisoned") = extras;
        *self
            .players_fingerprint
            .write()
            .expect("players fingerprint lock poisoned") = fingerprint;
        self.next_player_id
            .store(max_player_id.saturating_add(1), Ordering::Relaxed);
        Ok(())
    }

    fn load_clans_file(&self, mongo_dir: &Path) -> Result<(), PersistenceError> {
        let clans_file = mongo_dir.join(CLANS_FILE);
        if clans_file.is_file() {
            let docs = read_json_documents(&clans_file)?;
            let mut max_clan_id = -1_i64;
            let mut clan_map = HashMap::new();
            for (index, line) in docs.iter().enumerate() {
                let clan = parse_clan_line(line).ok_or_else(|| {
                    invalid(format!(
                        "{} document {} is not a supported clan document",
                        clans_file.display(),
                        index + 1
                    ))
                })?;
                if clan.id.0 < 0 {
                    return Err(invalid(format!(
                        "{} document {} contains a negative clan id",
                        clans_file.display(),
                        index + 1
                    )));
                }
                max_clan_id = max_clan_id.max(clan.id.0);
                if clan_map.insert(clan.id, clan).is_some() {
                    return Err(invalid(format!(
                        "{} contains a duplicate clan id",
                        clans_file.display()
                    )));
                }
            }
            *self.clans.write().expect("clans lock poisoned") = clan_map;
            self.next_clan_id
                .store(max_clan_id.saturating_add(1), Ordering::Relaxed);
        }
        Ok(())
    }

    fn load_consignment_file(&self, mongo_dir: &Path) -> Result<(), PersistenceError> {
        let consignment_file = mongo_dir.join(CONSIGNMENT_FILE);
        if consignment_file.is_file() {
            let docs = read_json_documents(&consignment_file)?;
            let mut records = Vec::new();
            for (index, line) in docs.iter().enumerate() {
                records.push(parse_consignment_line(line).ok_or_else(|| {
                    invalid(format!(
                        "{} document {} is not a supported consignment document",
                        consignment_file.display(),
                        index + 1
                    ))
                })?);
            }
            *self.consignment.write().expect("consignment lock poisoned") = records;
        }
        Ok(())
    }

    #[must_use]
    pub fn config(&self) -> &MongoDbConfig {
        &self.config
    }

    pub fn insert_account(&self, record: AccountRecord, password: String) {
        let mut lock = self.accounts.write().expect("accounts lock poisoned");
        lock.insert(record.username.to_lowercase(), (record, password));
    }

    pub fn upgrade_password_hash(
        &self,
        _account_id: AccountId,
        username: &str,
        plain_password: &str,
    ) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_accounts(
                &self.config,
                nro_database::bson::doc! {"_nro_username_key": username.to_lowercase()},
                |repository| {
                    repository.upgrade_password_hash(_account_id, username, plain_password)
                },
            );
        }
        let new_hash = hash_account_password(plain_password)?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        let _admin_mutation_lock = self.account_lock(&data_dir.join(ADMIN_MUTATION_LOCK))?;
        let _account_lock = self.account_lock(&data_dir.join(ACCOUNT_LOCK_FILE))?;
        self.recover_accounts(&data_dir)?;
        let accounts_file = data_dir.join(ACCOUNTS_FILE);
        let mut documents = self.account_documents(&accounts_file)?;
        let mut changed = false;
        for document in &mut documents {
            let doc_user = extract_json_str(document, r#""username":"#);
            if doc_user.as_deref().map(str::to_ascii_lowercase).as_deref() == Some(username) {
                changed |=
                    replace_json_value(document, r#""password":"#, format!("\"{new_hash}\""));
                break;
            }
        }
        if changed {
            let fp = self.replace_account_documents(&data_dir, &documents)?;
            *self
                .accounts_fingerprint
                .write()
                .expect("accounts fingerprint lock poisoned") = fp;
            if let Ok(mut accounts) = self.accounts.write()
                && let Some((rec, _)) = accounts.get_mut(username)
            {
                *accounts.get_mut(username).unwrap() = (rec.clone(), new_hash);
            }
        }
        Ok(())
    }

    pub fn register_account(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AccountRegistrationOutcome, PersistenceError> {
        if let Some(native) = &self.native {
            return native.register_account(username, password, &self.password_workers);
        }
        validate_new_account_credentials(username, password)?;
        let encoded_password = {
            let _password_worker = acquire_password_worker(&self.password_workers)
                .ok_or_else(|| unavailable("password hashing capacity is busy"))?;
            hash_account_password(password)?
        };
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        let _admin_mutation_lock = self.account_lock(&data_dir.join(ADMIN_MUTATION_LOCK))?;
        let _account_lock = self.account_lock(&data_dir.join(ACCOUNT_LOCK_FILE))?;
        self.recover_accounts(&data_dir)?;

        let accounts_file = data_dir.join(ACCOUNTS_FILE);
        let mut documents = self.account_documents(&accounts_file)?;
        let parsed = parse_account_documents(&accounts_file, &documents)?;
        let username_key = username.to_lowercase();
        if parsed.contains_key(&username_key) {
            *self.accounts.write().expect("accounts lock poisoned") = parsed;
            return Ok(AccountRegistrationOutcome::UsernameTaken);
        }

        let next_id = parsed
            .values()
            .map(|(account, _)| account.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| invalid("account id space is exhausted"))?;
        let next_id = next_id.max(self.native_next_account_id.load(Ordering::Relaxed));
        let account = AccountRecord {
            id: AccountId(next_id),
            username: username.to_owned(),
            banned: false,
            active: false,
            is_admin: false,
            vip_level: 0,
        };
        documents.push(encode_registered_account(&account, &encoded_password));
        self.replace_account_documents(&data_dir, &documents)?;
        self.load_accounts_file(&data_dir)?;
        Ok(AccountRegistrationOutcome::Created(account))
    }

    /// Apply a small, auditable set of account operations used by the admin UI.
    /// The accounts file is replaced transactionally, so a failed write never
    /// leaves a partially updated document behind.
    #[allow(clippy::too_many_lines)]
    pub fn admin_mutate_account(
        &self,
        username: Option<&str>,
        mutation: &AdminAccountMutation,
    ) -> Result<AdminAccountMutationResult, PersistenceError> {
        if let Some(native) = &self.native {
            let filter = match mutation {
                AdminAccountMutation::SetBan(_)
                | AdminAccountMutation::SetActive(_)
                | AdminAccountMutation::AdjustBalance { .. } => {
                    let Some(target) = username.map(str::trim) else {
                        return Err(invalid("account username cannot be empty"));
                    };
                    if target.is_empty() {
                        return Err(invalid("account username cannot be empty"));
                    }
                    nro_database::bson::doc! { "_nro_username_key": target.to_ascii_lowercase() }
                }
                AdminAccountMutation::BanIp { ip } => {
                    nro_database::bson::doc! { "ip_address": ip }
                }
                AdminAccountMutation::BanCloneIps { .. } => nro_database::bson::doc! {},
            };
            return native.run_accounts(&self.config, filter, |repository| {
                repository.admin_mutate_account(username, mutation)
            });
        }
        let username_key = username.map(|value| value.trim().to_ascii_lowercase());
        if username_key.as_deref().is_some_and(str::is_empty) {
            return Err(invalid("account username cannot be empty"));
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        let _admin_mutation_lock = self.account_lock(&data_dir.join(ADMIN_MUTATION_LOCK))?;
        let _account_lock = self.account_lock(&data_dir.join(ACCOUNT_LOCK_FILE))?;
        self.recover_accounts(&data_dir)?;

        let accounts_file = data_dir.join(ACCOUNTS_FILE);
        let mut documents = self.account_documents(&accounts_file)?;
        let clone_ips = if let AdminAccountMutation::BanCloneIps { .. } = mutation {
            let mut counts = HashMap::<String, usize>::new();
            for document in &documents {
                if account_is_founder(document) {
                    continue;
                }
                if let Some(ip) = extract_json_str(document, r#""ip_address":"#)
                    .filter(|ip| !ip.is_empty() && ip != "127.0.0.1" && ip != "::1")
                {
                    *counts.entry(ip).or_default() += 1;
                }
            }
            Some(counts)
        } else {
            None
        };

        let mut affected = 0usize;
        let mut selected_username = None;
        let mut selected_cash = None;
        let mut selected_danap = None;
        for document in &mut documents {
            let document_username = extract_json_str(document, r#""username":"#);
            let matches_username = username_key
                .as_deref()
                .zip(document_username.as_deref())
                .is_some_and(|(wanted, current)| wanted == current.to_ascii_lowercase());
            let founder = account_is_founder(document);
            let mut changed = false;
            match mutation {
                AdminAccountMutation::SetBan(banned) if matches_username && !founder => {
                    changed |=
                        replace_json_value(document, r#""ban":"#, if *banned { "1" } else { "0" });
                }
                AdminAccountMutation::SetActive(active) if matches_username => {
                    changed |= replace_json_value(
                        document,
                        r#""active":"#,
                        if *active { "1" } else { "0" },
                    );
                }
                AdminAccountMutation::AdjustBalance { amount } if matches_username => {
                    let cash = extract_json_num(document, r#""cash":"#).unwrap_or(0).max(0);
                    let next_cash = cash.saturating_add(*amount).max(0);
                    changed |= replace_json_value(document, r#""cash":"#, next_cash.to_string());
                    if *amount > 0 {
                        let danap = extract_json_num(document, r#""danap":"#)
                            .unwrap_or(0)
                            .max(0);
                        let next_danap = danap.saturating_add(*amount).max(0);
                        changed |=
                            replace_json_value(document, r#""danap":"#, next_danap.to_string());
                    }
                }
                AdminAccountMutation::BanIp { ip } if !founder => {
                    let current_ip = extract_json_str(document, r#""ip_address":"#);
                    if current_ip.as_deref() == Some(ip.as_str()) {
                        changed |= replace_json_value(document, r#""ban":"#, "1");
                    }
                }
                AdminAccountMutation::BanCloneIps { threshold } if !founder => {
                    let current_ip = extract_json_str(document, r#""ip_address":"#);
                    if current_ip
                        .as_deref()
                        .and_then(|ip| clone_ips.as_ref()?.get(ip).copied())
                        .is_some_and(|count| count > *threshold)
                    {
                        changed |= replace_json_value(document, r#""ban":"#, "1");
                    }
                }
                _ => {}
            }
            if matches_username {
                selected_username = document_username;
                selected_cash = extract_json_num(document, r#""cash":"#);
                selected_danap = extract_json_num(document, r#""danap":"#);
            }
            if changed {
                affected = affected.saturating_add(1);
            }
        }

        if affected > 0 {
            self.replace_account_documents(&data_dir, &documents)?;
            self.load_accounts_file(&data_dir)?;
        }
        Ok(AdminAccountMutationResult {
            affected,
            username: selected_username,
            cash: selected_cash,
            danap: selected_danap,
        })
    }

    pub fn update_account_login_metadata(
        &self,
        account_id: AccountId,
        server_login: i32,
        ip_address: Option<&str>,
        last_time_login: Option<&str>,
    ) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_accounts(
                &self.config,
                nro_database::bson::doc! {"_id": account_id.0},
                |repository| {
                    repository.update_account_login_metadata(
                        account_id,
                        server_login,
                        ip_address,
                        last_time_login,
                    )
                },
            );
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        let _admin_mutation_lock = self.account_lock(&data_dir.join(ADMIN_MUTATION_LOCK))?;
        let _account_lock = self.account_lock(&data_dir.join(ACCOUNT_LOCK_FILE))?;
        self.recover_accounts(&data_dir)?;

        let accounts_file = data_dir.join(ACCOUNTS_FILE);
        let mut documents = self.account_documents(&accounts_file)?;
        let mut changed = false;
        for document in &mut documents {
            let doc_id = extract_json_num(document, r#""_id":"#)
                .or_else(|| extract_json_num(document, r#""id":"#));
            if doc_id == Some(account_id.0) {
                changed |= set_or_replace_json_value(
                    document,
                    r#""server_login":"#,
                    server_login.to_string(),
                );
                if let Some(ip) = ip_address {
                    changed |= set_or_replace_json_value(
                        document,
                        r#""ip_address":"#,
                        format!(r#""{ip}""#),
                    );
                }
                if let Some(time) = last_time_login {
                    changed |= set_or_replace_json_value(
                        document,
                        r#""last_time_login":"#,
                        format!(r#""{time}""#),
                    );
                }
                break;
            }
        }
        if changed {
            let fp = self.replace_account_documents(&data_dir, &documents)?;
            *self
                .accounts_fingerprint
                .write()
                .expect("accounts fingerprint lock poisoned") = fp;
        }
        Ok(())
    }

    pub fn insert_player(&self, player: PlayerSnapshot) {
        let account_id = player.account_id;
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut lock = self.players.write().expect("players lock poisoned");
        self.player_extras
            .write()
            .expect("player extras lock poisoned")
            .entry(account_id)
            .or_default();
        versions.insert(account_id, player.version);
        lock.insert(account_id, player);
    }

    #[allow(clippy::unused_self)]
    fn read_player_documents_stable(
        &self,
        players_file: &Path,
    ) -> Result<StablePlayerDocuments, PersistenceError> {
        #[cfg(test)]
        self.player_file_reads.fetch_add(1, Ordering::Relaxed);
        for attempt in 0..MAX_STABLE_FILE_READ_ATTEMPTS {
            let before = file_fingerprint(players_file).map_err(|error| {
                unavailable(format!(
                    "cannot inspect {}: {error}",
                    players_file.display()
                ))
            })?;
            let documents = read_player_documents(players_file)?;
            let after = file_fingerprint(players_file).map_err(|error| {
                unavailable(format!(
                    "cannot inspect {}: {error}",
                    players_file.display()
                ))
            })?;
            if before.is_none() || before == after {
                return Ok((documents, after));
            }
            if attempt + 1 == MAX_STABLE_FILE_READ_ATTEMPTS {
                break;
            }
        }
        Err(unavailable(format!(
            "{} changed repeatedly while it was being read",
            players_file.display()
        )))
    }

    fn players_file_needs_refresh(&self) -> Result<bool, PersistenceError> {
        let data_dir = self
            .data_dir
            .read()
            .expect("data dir lock poisoned")
            .clone();
        let Some(data_dir) = data_dir else {
            return Ok(false);
        };
        if path_exists(&data_dir.join(TRANSACTION_MARKER))? {
            return Ok(true);
        }
        let players_file = data_dir.join(PLAYERS_FILE);
        let journal_file = data_dir.join("players.journal");
        let players_changed = !cached_file_is_current(&players_file, &self.players_fingerprint)?;
        let journal_changed = if journal_file.is_file() {
            !cached_file_is_current(&journal_file, &self.journal_fingerprint)?
        } else {
            self.journal_fingerprint
                .read()
                .expect("journal fingerprint lock poisoned")
                .is_some()
        };
        Ok(players_changed || journal_changed)
    }

    fn ensure_players_current(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        if self.journal_write_failed.load(Ordering::Acquire) {
            return Err(unavailable(
                "journal rollback failed; restart and verify storage before continuing",
            ));
        }
        if self.players_file_needs_refresh()? {
            let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
            self.merge_players_from_disk_locked(&[])?;
        }
        Ok(())
    }

    fn read_changed_players_locked(
        &self,
    ) -> Result<Option<StablePlayerDocuments>, PersistenceError> {
        if self.journal_write_failed.load(Ordering::Acquire) {
            return Err(unavailable("journal rollback failed; repository disabled"));
        }
        let data_dir = self
            .data_dir
            .read()
            .expect("data dir lock poisoned")
            .clone();
        let Some(data_dir) = data_dir else {
            return Ok(None);
        };
        recover_incomplete_transaction(&data_dir)?;
        let players_file = data_dir.join(PLAYERS_FILE);
        let journal_file = data_dir.join("players.journal");
        let players_changed = !cached_file_is_current(&players_file, &self.players_fingerprint)?;
        let journal_changed = if journal_file.is_file() {
            !cached_file_is_current(&journal_file, &self.journal_fingerprint)?
        } else {
            self.journal_fingerprint
                .read()
                .expect("journal fingerprint lock poisoned")
                .is_some()
        };
        if !players_changed && !journal_changed {
            return Ok(None);
        }
        let (mut documents, fingerprint) = self.read_player_documents_stable(&players_file)?;
        if journal_file.is_file() {
            journal::overlay_journal_documents(
                &mut documents,
                self.read_player_journal_stable(&journal_file)?,
            );
        } else {
            self.journal_committed_length.store(0, Ordering::Release);
            *self
                .journal_fingerprint
                .write()
                .expect("journal fingerprint lock poisoned") = None;
        }
        Ok(Some((documents, fingerprint)))
    }

    fn merge_players_from_disk_locked(
        &self,
        protected_accounts: &[AccountId],
    ) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let Some((snapshots, fingerprint)) = self.read_changed_players_locked()? else {
            return Ok(());
        };

        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        let mut id_index = self
            .player_id_index
            .write()
            .expect("player_id_index lock poisoned");
        let mut name_index = self
            .player_name_index
            .write()
            .expect("player_name_index lock poisoned");
        let mut next_player_id = self.next_player_id.load(Ordering::Relaxed);
        let mut extras = self
            .player_extras
            .write()
            .expect("player extras lock poisoned");
        let mut to_apply = Vec::with_capacity(snapshots.len());
        for document in snapshots {
            let snapshot = document.snapshot;
            let account_id = snapshot.account_id;
            next_player_id = next_player_id.max(snapshot.id.0.saturating_add(1));
            if protected_accounts.contains(&account_id) && players.contains_key(&account_id) {
                continue;
            }
            to_apply.push((account_id, snapshot, document.extras));
        }

        for (account_id, snapshot, _) in &to_apply {
            if let Some(existing) = players.get(account_id) {
                if existing.id != snapshot.id && id_index.get(&existing.id) == Some(account_id) {
                    id_index.remove(&existing.id);
                }
                let old_name_key = crate::player_name_key(&existing.name);
                let new_name_key = crate::player_name_key(&snapshot.name);
                if old_name_key != new_name_key && name_index.get(&old_name_key) == Some(account_id)
                {
                    name_index.remove(&old_name_key);
                }
            }
        }

        for (account_id, mut snapshot, document_extras) in to_apply {
            let version = versions
                .get(&account_id)
                .copied()
                .unwrap_or(snapshot.version);
            snapshot.version = version;
            versions.insert(account_id, version);
            extras.insert(account_id, document_extras);
            id_index.insert(snapshot.id, account_id);
            name_index.insert(crate::player_name_key(&snapshot.name), account_id);
            players.insert(account_id, snapshot);
        }
        self.next_player_id
            .fetch_max(next_player_id, Ordering::Relaxed);
        *self
            .players_fingerprint
            .write()
            .expect("players fingerprint lock poisoned") = fingerprint;
        Ok(())
    }

    fn read_player_journal_stable(
        &self,
        path: &Path,
    ) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
        for _ in 0..MAX_STABLE_FILE_READ_ATTEMPTS {
            let before = file_fingerprint(path).map_err(|error| unavailable(error.to_string()))?;
            let replay = journal::read_journal(path);
            let after = file_fingerprint(path).map_err(|error| unavailable(error.to_string()))?;
            if before == after {
                let replay = replay?;
                self.journal_committed_length
                    .store(replay.committed_length, Ordering::Release);
                *self
                    .journal_fingerprint
                    .write()
                    .expect("journal fingerprint lock poisoned") = after;
                return Ok(replay.documents);
            }
        }
        Err(unavailable(
            "journal changed during recovery; refusing an inconsistent read",
        ))
    }

    fn persist_player_journal_locked(
        &self,
        saved_players: &[&PlayerSnapshot],
    ) -> Result<(), PersistenceError> {
        if saved_players.is_empty() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        let journal_path = data_dir.join("players.journal");
        let extras = self
            .player_extras
            .read()
            .expect("player extras lock poisoned");
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&journal_path)
            .map_err(|error| unavailable(format!("cannot open players.journal: {error}")))?;
        let committed_length = self.journal_committed_length.load(Ordering::Acquire);
        let actual_length = file
            .metadata()
            .map_err(|error| unavailable(error.to_string()))?
            .len();
        if actual_length < committed_length {
            return Err(unavailable("journal was shortened unexpectedly"));
        }
        if actual_length != committed_length {
            OpenOptions::new()
                .write(true)
                .open(&journal_path)
                .and_then(|repair| {
                    repair
                        .set_len(committed_length)
                        .and_then(|()| repair.sync_all())
                })
                .map_err(|error| {
                    unavailable(format!("cannot remove incomplete journal tail: {error}"))
                })?;
        }
        let mut next_length = committed_length;
        self.commit_journal_append(&mut file, &journal_path, committed_length, |file| {
            journal::write_journal_transaction(file, saved_players, &extras)?;
            next_length = file.metadata()?.len();
            file.sync_all()?;
            sync_directory(&data_dir).map_err(io::Error::other)
        })?;
        self.journal_committed_length
            .store(next_length, Ordering::Release);
        *self
            .journal_fingerprint
            .write()
            .expect("journal fingerprint lock poisoned") =
            file_fingerprint(&journal_path).ok().flatten();
        Ok(())
    }

    fn commit_journal_append(
        &self,
        file: &mut File,
        journal_path: &Path,
        previous_length: u64,
        append: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> Result<(), PersistenceError> {
        if let Err(error) = append(file) {
            let rollback = OpenOptions::new()
                .write(true)
                .open(journal_path)
                .and_then(|repair| {
                    repair
                        .set_len(previous_length)
                        .and_then(|()| repair.sync_all())
                });
            if let Err(rollback_error) = rollback {
                self.journal_write_failed.store(true, Ordering::Release);
                return Err(unavailable(format!(
                    "journal write failed: {error}; rollback failed: {rollback_error}; repository disabled"
                )));
            }
            return Err(unavailable(format!("journal write rolled back: {error}")));
        }
        Ok(())
    }

    fn persist_player_mutations_locked(
        &self,
        saved_players: &[&PlayerSnapshot],
    ) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        if self.config.use_change_journal {
            self.persist_player_journal_locked(saved_players)
        } else {
            self.persist_players_locked()
        }
    }

    pub fn compact_players(&self) -> Result<(), PersistenceError> {
        if self.native.is_some() {
            return Ok(());
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let journal_path = data_dir.join("players.journal");
        if !journal_path.is_file() {
            return Ok(());
        }
        if self.players_file_needs_refresh()? {
            self.load_players_file(&data_dir)?;
        }
        self.persist_players_locked()?;
        fs::remove_file(&journal_path)
            .map_err(|error| unavailable(format!("cannot remove compacted journal: {error}")))?;
        sync_directory(&data_dir)?;
        self.journal_committed_length.store(0, Ordering::Release);
        *self
            .journal_fingerprint
            .write()
            .expect("journal fingerprint lock poisoned") = None;
        Ok(())
    }

    pub fn create_backup(&self, backup_dir: &Path) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.backup(backup_dir, false);
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        fs::create_dir_all(backup_dir).map_err(|e| unavailable(e.to_string()))?;
        for file_name in [
            PLAYERS_FILE,
            CONSIGNMENT_FILE,
            CLANS_FILE,
            ACCOUNTS_FILE,
            "players.journal",
        ] {
            let src = data_dir.join(file_name);
            if src.is_file() {
                fs::copy(&src, backup_dir.join(file_name))
                    .map_err(|e| unavailable(e.to_string()))?;
            }
        }
        Ok(())
    }

    pub fn restore_backup(&self, backup_dir: &Path) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.backup(backup_dir, true);
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let data_dir = self.data_directory()?;
        for file_name in [
            PLAYERS_FILE,
            CONSIGNMENT_FILE,
            CLANS_FILE,
            ACCOUNTS_FILE,
            "players.journal",
        ] {
            let src = backup_dir.join(file_name);
            let dst = data_dir.join(file_name);
            if src.is_file() {
                fs::copy(&src, &dst).map_err(|e| unavailable(e.to_string()))?;
            } else if dst.is_file() {
                let _ = fs::remove_file(&dst);
            }
        }
        *self
            .players_fingerprint
            .write()
            .expect("players fingerprint lock poisoned") = None;
        *self
            .accounts_fingerprint
            .write()
            .expect("accounts fingerprint lock poisoned") = None;
        *self
            .journal_fingerprint
            .write()
            .expect("journal fingerprint lock poisoned") = None;
        self.load_players_file(&data_dir)?;
        Ok(())
    }

    fn persist_players_locked(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let staged = StagedFile::new(&data_dir, PLAYERS_FILE);
        let players = self.players.read().expect("players lock poisoned");
        let mut snapshots = players.values().collect::<Vec<_>>();
        snapshots.sort_by_key(|player| player.id.0);
        let extras = self
            .player_extras
            .read()
            .expect("player extras lock poisoned");
        write_staged_file(&staged, |file| {
            for player in &snapshots {
                writeln!(file, "{}", encode_stored_player(player, &extras))?;
            }
            Ok(())
        })?;
        commit_staged_files(&data_dir, PersistenceTransaction::Players, &[staged])?;
        let fingerprint = file_fingerprint(&data_dir.join(PLAYERS_FILE))
            .ok()
            .flatten();
        self.cache_committed_players_fingerprint(fingerprint);
        Ok(())
    }

    fn persist_consignment_locked(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let staged = StagedFile::new(&data_dir, CONSIGNMENT_FILE);
        let records = self.consignment.read().expect("consignment lock poisoned");
        write_staged_file(&staged, |file| {
            for record in records.iter() {
                writeln!(file, "{}", encode_consignment_record(record))?;
            }
            Ok(())
        })?;
        commit_staged_files(&data_dir, PersistenceTransaction::Consignment, &[staged])
    }

    fn persist_players_and_consignment_locked(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let players_staged = StagedFile::new(&data_dir, PLAYERS_FILE);
        let consignment_staged = StagedFile::new(&data_dir, CONSIGNMENT_FILE);
        let players = self.players.read().expect("players lock poisoned");
        let mut snapshots = players.values().collect::<Vec<_>>();
        snapshots.sort_by_key(|player| player.id.0);
        let extras = self
            .player_extras
            .read()
            .expect("player extras lock poisoned");
        let records = self.consignment.read().expect("consignment lock poisoned");

        write_staged_file(&players_staged, |file| {
            for player in &snapshots {
                writeln!(file, "{}", encode_stored_player(player, &extras))?;
            }
            Ok(())
        })?;
        if let Err(error) = write_staged_file(&consignment_staged, |file| {
            for record in records.iter() {
                writeln!(file, "{}", encode_consignment_record(record))?;
            }
            Ok(())
        }) {
            remove_if_exists(&players_staged.temporary)?;
            return Err(error);
        }
        // computed after commit
        commit_staged_files(
            &data_dir,
            PersistenceTransaction::PlayersAndConsignment,
            &[players_staged, consignment_staged],
        )?;
        let fingerprint = file_fingerprint(&data_dir.join(PLAYERS_FILE))
            .ok()
            .flatten();
        self.cache_committed_players_fingerprint(fingerprint);
        Ok(())
    }

    fn persist_players_and_clans_locked(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let players_staged = StagedFile::new(&data_dir, PLAYERS_FILE);
        let clans_staged = StagedFile::new(&data_dir, CLANS_FILE);
        let players = self.players.read().expect("players lock poisoned");
        let mut snapshots = players.values().collect::<Vec<_>>();
        snapshots.sort_by_key(|player| player.id.0);
        let extras = self
            .player_extras
            .read()
            .expect("player extras lock poisoned");
        let clans = self.clans.read().expect("clans lock poisoned");
        let mut clan_records = clans.values().collect::<Vec<_>>();
        clan_records.sort_by_key(|c| c.id.0);

        write_staged_file(&players_staged, |file| {
            for player in &snapshots {
                writeln!(file, "{}", encode_stored_player(player, &extras))?;
            }
            Ok(())
        })?;
        if let Err(error) = write_staged_file(&clans_staged, |file| {
            for record in &clan_records {
                writeln!(file, "{}", encode_clan_document(record))?;
            }
            Ok(())
        }) {
            let _ = remove_if_exists(&players_staged.temporary);
            return Err(error);
        }

        commit_staged_files(
            &data_dir,
            PersistenceTransaction::PlayersAndClans,
            &[players_staged, clans_staged],
        )?;
        let fingerprint = file_fingerprint(&data_dir.join(PLAYERS_FILE))
            .ok()
            .flatten();
        self.cache_committed_players_fingerprint(fingerprint);
        Ok(())
    }

    fn cache_committed_players_fingerprint(&self, fingerprint: Option<FileFingerprint>) {
        // rediscover our own write. If metadata cannot be read reliably, `None`
        // preserves the existing fail-safe refresh behavior.
        *self
            .players_fingerprint
            .write()
            .expect("players fingerprint lock poisoned") = fingerprint;
    }

    fn persist_clans_locked(&self) -> Result<(), PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(());
        }
        let data_dir = self.data_directory()?;
        recover_incomplete_transaction(&data_dir)?;
        let staged = StagedFile::new(&data_dir, CLANS_FILE);
        let clans = self.clans.read().expect("clans lock poisoned");
        let mut snapshots = clans.values().collect::<Vec<_>>();
        snapshots.sort_unstable_by_key(|clan| clan.id.0);
        write_staged_file(&staged, |file| {
            for clan in &snapshots {
                writeln!(file, "{}", encode_clan_document(clan))?;
            }
            Ok(())
        })?;
        commit_staged_files(&data_dir, PersistenceTransaction::Clans, &[staged])
    }

    fn data_directory(&self) -> Result<PathBuf, PersistenceError> {
        if self.transaction_accounts.is_some() {
            return Ok(PathBuf::from("__mongodb_transaction__"));
        }
        if self.journal_write_failed.load(Ordering::Acquire) {
            return Err(unavailable(
                "journal rollback failed; restart and verify storage before continuing",
            ));
        }
        self.data_dir
            .read()
            .expect("data dir lock poisoned")
            .clone()
            .ok_or_else(|| unavailable("NoSQL data directory is not configured"))
    }
}

fn encode_consignment_record(record: &ConsignmentRecord) -> String {
    let mut document = String::with_capacity(192 + record.options.len().saturating_mul(24));
    write!(
        document,
        r#"{{"_id":{},"player_id":{},"tab":{},"item_id":{},"gold_price":{},"ruby_price":{},"quantity":{},"options":["#,
        record.id,
        record.player_id.0,
        record.tab,
        record.item_id.0,
        record.gold_price,
        record.ruby_price,
        record.quantity
    )
    .expect("writing to String cannot fail");
    for (index, option) in record.options.iter().enumerate() {
        if index != 0 {
            document.push(',');
        }
        write!(
            document,
            r#"{{"id":{},"param":{}}}"#,
            option.option_id, option.param
        )
        .expect("writing to String cannot fail");
    }
    write!(
        document,
        r#"],"listed_at_ms":{},"sold":{}}}"#,
        record.listed_at_ms, record.sold
    )
    .expect("writing to String cannot fail");
    document
}

fn write_staged_file(
    staged: &StagedFile,
    write_contents: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), PersistenceError> {
    remove_if_exists(&staged.temporary)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staged.temporary)
        .map_err(|error| {
            unavailable(format!(
                "cannot create {}: {error}",
                staged.temporary.display()
            ))
        })?;
    if let Err(error) = write_contents(&mut file).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&staged.temporary);
        return Err(unavailable(format!(
            "cannot write {}: {error}",
            staged.temporary.display()
        )));
    }
    Ok(())
}

fn commit_staged_files(
    data_dir: &Path,
    transaction: PersistenceTransaction,
    staged_files: &[StagedFile],
) -> Result<(), PersistenceError> {
    let marker = data_dir.join(TRANSACTION_MARKER);
    let mut existing_files = Vec::new();
    for staged in staged_files {
        let file_name = staged
            .destination
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                invalid(format!(
                    "{} does not have a valid UTF-8 file name",
                    staged.destination.display()
                ))
            })?;
        if staged.destination.is_file() {
            existing_files.push(file_name.to_owned());
        }
    }
    let transaction_marker = TransactionMarker {
        transaction,
        phase: TransactionPhase::Prepared,
        existing_files,
    };
    write_transaction_marker(&marker, &transaction_marker)?;

    let result: Result<(), PersistenceError> = (|| {
        for staged in staged_files {
            remove_if_exists(&staged.backup)?;
            if staged.destination.is_file() {
                fs::rename(&staged.destination, &staged.backup).map_err(|error| {
                    unavailable(format!(
                        "cannot back up {} to {}: {error}",
                        staged.destination.display(),
                        staged.backup.display()
                    ))
                })?;
            }
        }
        for staged in staged_files {
            fs::rename(&staged.temporary, &staged.destination).map_err(|error| {
                unavailable(format!(
                    "cannot move {} to {}: {error}",
                    staged.temporary.display(),
                    staged.destination.display()
                ))
            })?;
        }
        Ok(())
    })();

    if let Err(error) = result {
        if let Err(rollback_error) =
            rollback_staged_files(staged_files, &transaction_marker.existing_files)
        {
            return Err(unavailable(format!(
                "{error}; rollback also failed: {rollback_error}"
            )));
        }
        remove_if_exists(&marker)?;
        return Err(error);
    }

    sync_directory(data_dir)?;
    mark_transaction_committed(&marker)?;
    let _ = cleanup_committed_transaction(data_dir, staged_files, &marker);
    Ok(())
}

fn write_transaction_marker(
    marker: &Path,
    transaction: &TransactionMarker,
) -> Result<(), PersistenceError> {
    let existing_files = transaction.existing_files.join(",");
    let contents = format!(
        "0\ntransaction={}\nexisting={existing_files}\n",
        transaction.transaction.name()
    );
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", marker.display())))?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot write {}: {error}", marker.display())))
}

fn mark_transaction_committed(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", marker.display())))?;
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(b"1"))
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot commit {}: {error}", marker.display())))
}

fn rollback_staged_files(
    staged_files: &[StagedFile],
    existing_files: &[String],
) -> Result<(), PersistenceError> {
    for staged in staged_files {
        if staged.backup.is_file() {
            remove_if_exists(&staged.destination)?;
            fs::rename(&staged.backup, &staged.destination).map_err(|error| {
                unavailable(format!(
                    "cannot restore {} from {}: {error}",
                    staged.destination.display(),
                    staged.backup.display()
                ))
            })?;
        } else if !staged_file_existed(staged, existing_files) {
            remove_if_exists(&staged.destination)?;
        }
        remove_if_exists(&staged.temporary)?;
    }
    Ok(())
}

fn recover_incomplete_transaction(data_dir: &Path) -> Result<(), PersistenceError> {
    let marker = data_dir.join(TRANSACTION_MARKER);
    if !marker.is_file() {
        return Ok(());
    }
    let marker_contents = fs::read_to_string(&marker)
        .map_err(|error| unavailable(format!("cannot read {}: {error}", marker.display())))?;
    let transaction_marker = parse_transaction_marker(&marker, &marker_contents)?;
    let staged_files = transaction_marker
        .transaction
        .file_names()
        .iter()
        .map(|file_name| StagedFile::new(data_dir, file_name))
        .collect::<Vec<_>>();
    match transaction_marker.phase {
        TransactionPhase::Prepared => {
            rollback_staged_files(&staged_files, &transaction_marker.existing_files)?;
            remove_if_exists(&marker)?;
            sync_directory(data_dir)
        }
        TransactionPhase::Committed => {
            cleanup_committed_transaction(data_dir, &staged_files, &marker)
        }
    }
}

fn parse_transaction_marker(
    marker_path: &Path,
    contents: &str,
) -> Result<TransactionMarker, PersistenceError> {
    let mut transaction = None;
    let mut phase = None;
    let mut existing_files = Vec::new();
    for (index, line) in contents.lines().enumerate() {
        if index == 0 {
            phase = match line {
                "0" => Some(TransactionPhase::Prepared),
                "1" => Some(TransactionPhase::Committed),
                _ => None,
            };
            continue;
        }
        if let Some(value) = line.strip_prefix("transaction=") {
            transaction = PersistenceTransaction::parse(value);
        } else if let Some(value) = line.strip_prefix("existing=") {
            existing_files.extend(
                value
                    .split(',')
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    let transaction = transaction.ok_or_else(|| {
        invalid(format!(
            "{} contains an invalid transaction marker",
            marker_path.display()
        ))
    })?;
    let phase = phase.ok_or_else(|| {
        invalid(format!(
            "{} contains an invalid transaction phase",
            marker_path.display()
        ))
    })?;
    for file_name in &existing_files {
        if !transaction.file_names().contains(&file_name.as_str()) {
            return Err(invalid(format!(
                "{} references an unexpected file: {file_name}",
                marker_path.display()
            )));
        }
    }
    Ok(TransactionMarker {
        transaction,
        phase,
        existing_files,
    })
}

fn cleanup_committed_transaction(
    data_dir: &Path,
    staged_files: &[StagedFile],
    marker: &Path,
) -> Result<(), PersistenceError> {
    for staged in staged_files {
        remove_if_exists(&staged.backup)?;
        remove_if_exists(&staged.temporary)?;
    }
    remove_if_exists(marker)?;
    sync_directory(data_dir)
}

fn staged_file_existed(staged: &StagedFile, existing_files: &[String]) -> bool {
    staged
        .destination
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| existing_files.iter().any(|existing| existing == name))
}

fn remove_if_exists(path: &Path) -> Result<(), PersistenceError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(unavailable(format!(
            "cannot remove {}: {error}",
            path.display()
        ))),
    }
}

#[cfg(windows)]
fn sync_directory(data_dir: &Path) -> Result<(), PersistenceError> {
    fs::metadata(data_dir)
        .map(|_| ())
        .map_err(|error| unavailable(format!("cannot inspect {}: {error}", data_dir.display())))
}

#[cfg(not(windows))]
fn sync_directory(data_dir: &Path) -> Result<(), PersistenceError> {
    File::open(data_dir)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| unavailable(format!("cannot sync {}: {error}", data_dir.display())))
}

fn resolve_mongodb_data_dir(data_dir: &Path) -> Result<PathBuf, PersistenceError> {
    let nested = data_dir.join("mongodb");
    for candidate in [nested.as_path(), data_dir] {
        if candidate.join("accounts.json").is_file()
            && (candidate.join(PLAYERS_FILE).is_file()
                || candidate.join(format!("{PLAYERS_FILE}.bak")).is_file())
        {
            return Ok(candidate.to_path_buf());
        }
    }
    Err(unavailable(format!(
        "NoSQL files were not found; expected accounts.json and players.json in {} or {}",
        nested.display(),
        data_dir.display()
    )))
}

fn invalid(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::InvalidData(reason.into())
}

fn unix_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn unavailable(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::Unavailable(reason.into())
}

fn copy_persistence_error(error: &PersistenceError) -> PersistenceError {
    match error {
        PersistenceError::Unavailable(reason) => PersistenceError::Unavailable(reason.clone()),
        PersistenceError::InvalidData(reason) => PersistenceError::InvalidData(reason.clone()),
        PersistenceError::Conflict {
            player_id,
            expected,
            actual,
        } => PersistenceError::Conflict {
            player_id: *player_id,
            expected: *expected,
            actual: *actual,
        },
        PersistenceError::DuplicateName => PersistenceError::DuplicateName,
    }
}

fn ensure_player_identity(
    existing: Option<&PlayerSnapshot>,
    candidate: &PlayerSnapshot,
) -> Result<(), PersistenceError> {
    let existing = existing.ok_or_else(|| invalid("cannot save a player that does not exist"))?;
    if existing.id != candidate.id
        || existing.account_id != candidate.account_id
        || existing.name != candidate.name
    {
        return Err(invalid(format!(
            "player identity does not match persisted player {}",
            existing.id
        )));
    }
    Ok(())
}

fn extract_json_str(line: &str, key: &str) -> Option<String> {
    let start = json_value_start(line, key)?;
    if line.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    parse_json_string_at(line, start).map(|(value, _)| value)
}

fn parse_json_string_at(line: &str, start: usize) -> Option<(String, usize)> {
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
                        cursor += 4;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if line.get(cursor + 1..cursor + 3) == Some(r"\u") {
                                let low_hex = line.get(cursor + 3..cursor + 7)?;
                                let low_code = u16::from_str_radix(low_hex, 16).ok()?;
                                if (0xDC00..=0xDFFF).contains(&low_code) {
                                    cursor += 7;
                                    let scalar = 0x10000
                                        + (((u32::from(code) - 0xD800) << 10)
                                            | (u32::from(low_code) - 0xDC00));
                                    output.push(char::from_u32(scalar)?);
                                    continue;
                                }
                            }
                            return None;
                        }
                        output.push(char::from_u32(u32::from(code))?);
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

fn parse_json_string_values(array: &str) -> Option<Vec<String>> {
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

fn extract_json_num(line: &str, key: &str) -> Option<i64> {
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

fn json_number_or<T>(line: &str, key: &str, default: T) -> Option<T>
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
enum OptionalJsonNumber<T> {
    MissingOrNull,
    Value(T),
}

fn json_optional_number<T>(line: &str, key: &str) -> Option<OptionalJsonNumber<T>>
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

fn json_value_is_null(line: &str, key: &str) -> bool {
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

fn extract_json_bool(line: &str, key: &str) -> Option<bool> {
    let value = &line[json_value_start(line, key)?..];
    if value.starts_with("true") {
        Some(true)
    } else if value.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_object_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    balanced_json_slice(line, json_value_start(line, key)?, b'{', b'}')
}

fn json_last_object_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let key_without_colon = key.strip_suffix(':').unwrap_or(key);
    let key_pos = line.rfind(key_without_colon)?;
    let start = value_start_after_key(line, key_pos + key_without_colon.len(), key.ends_with(':'))?;
    balanced_json_slice(line, start, b'{', b'}')
}

fn json_array_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    balanced_json_slice(line, json_value_start(line, key)?, b'[', b']')
}

fn json_value_start(line: &str, key: &str) -> Option<usize> {
    let key_without_colon = key.strip_suffix(':').unwrap_or(key).trim_matches('"');
    let bytes = line.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"' {
            let start = cursor + 1;
            cursor += 1;
            while cursor < bytes.len() {
                if bytes[cursor] == b'\\' {
                    cursor += 2;
                } else if bytes[cursor] == b'"' {
                    break;
                } else {
                    cursor += 1;
                }
            }
            if cursor >= bytes.len() {
                return None;
            }
            let end = cursor;
            cursor += 1;
            let mut colon_cursor = cursor;
            while colon_cursor < bytes.len() && bytes[colon_cursor].is_ascii_whitespace() {
                colon_cursor += 1;
            }
            if colon_cursor < bytes.len() && bytes[colon_cursor] == b':' {
                let candidate = line.get(start..end)?;
                if candidate == key_without_colon {
                    colon_cursor += 1;
                    while colon_cursor < bytes.len() && bytes[colon_cursor].is_ascii_whitespace() {
                        colon_cursor += 1;
                    }
                    return Some(colon_cursor);
                }
            }
            continue;
        }
        cursor += 1;
    }
    None
}

fn value_start_after_key(line: &str, mut cursor: usize, has_colon: bool) -> Option<usize> {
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

fn balanced_json_slice(line: &str, start: usize, open: u8, close: u8) -> Option<&str> {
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

fn parse_integer_array(value: &str) -> Option<Vec<i64>> {
    let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

fn parse_technique_values(values: &[i64]) -> Option<TechniqueState> {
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

fn parse_item_collection(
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
    let capacity = capacity.max(max_slot);
    slot_times.resize(capacity, 0);
    Some((items, capacity, slot_times))
}

fn parse_account_documents(
    accounts_file: &Path,
    documents: &[String],
) -> Result<HashMap<String, (AccountRecord, String)>, PersistenceError> {
    let mut account_ids = HashSet::with_capacity(documents.len());
    let mut usernames = HashSet::with_capacity(documents.len());
    let mut accounts = HashMap::with_capacity(documents.len());
    for (index, line) in documents.iter().enumerate() {
        let (account, password) = parse_account_line(line).ok_or_else(|| {
            invalid(format!(
                "{} document {} is not a supported account document",
                accounts_file.display(),
                index + 1
            ))
        })?;
        if !account_ids.insert(account.id) {
            return Err(invalid(format!(
                "{} contains duplicate account id {}",
                accounts_file.display(),
                account.id
            )));
        }
        let username = account.username.to_lowercase();
        if !usernames.insert(username.clone()) {
            return Err(invalid(format!(
                "{} contains duplicate username {}",
                accounts_file.display(),
                account.username
            )));
        }
        accounts.insert(username, (account, password));
    }
    Ok(accounts)
}

fn validate_new_account_credentials(
    username: &str,
    password: &str,
) -> Result<(), PersistenceError> {
    if !(4..=32).contains(&username.len())
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(invalid(
            "account username must contain 4-32 ASCII letters, digits or underscore",
        ));
    }
    if !(5..=64).contains(&password.len()) || !password.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err(invalid(
            "account password must contain 5-64 visible ASCII characters",
        ));
    }
    Ok(())
}

pub(crate) fn hash_account_password(password: &str) -> Result<String, PersistenceError> {
    let mut salt_bytes = [0_u8; 16];
    getrandom::fill(&mut salt_bytes)
        .map_err(|error| unavailable(format!("cannot generate password salt: {error}")))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|error| unavailable(format!("cannot encode password salt: {error}")))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| unavailable(format!("cannot hash account password: {error}")))
}

fn acquire_password_worker(workers: &AtomicUsize) -> Option<PasswordWorkGuard<'_>> {
    workers
        .try_update(Ordering::AcqRel, Ordering::Acquire, |active| {
            (active < MAX_PASSWORD_WORKERS).then_some(active + 1)
        })
        .ok()
        .map(|_| PasswordWorkGuard(workers))
}

fn verify_stored_password(
    stored_password: &str,
    candidate: &str,
    password_workers: &AtomicUsize,
) -> Result<bool, PersistenceError> {
    if stored_password.starts_with("$argon2") {
        let password_worker = acquire_password_worker(password_workers)
            .ok_or_else(|| unavailable("password verification capacity is busy"))?;
        let stored = stored_password;
        let cand = candidate;
        let outcome = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = password_worker;
                    PasswordHash::new(stored).is_ok_and(|hash| {
                        Argon2::default()
                            .verify_password(cand.as_bytes(), &hash)
                            .is_ok()
                    })
                })
                .join()
        });
        return outcome.map_err(|_| unavailable("password worker panicked"));
    }
    Ok(constant_time_password_eq(
        stored_password.as_bytes(),
        candidate.as_bytes(),
    ))
}

pub(crate) fn constant_time_password_eq(left: &[u8], right: &[u8]) -> bool {
    let maximum = left.len().max(right.len());
    let mut difference = left.len() ^ right.len();
    for index in 0..maximum {
        difference |= usize::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }
    difference == 0
}

fn encode_registered_account(account: &AccountRecord, password_hash: &str) -> String {
    let created_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    format!(
        r#"{{"_id":{},"username":"{}","password":"{}","email":null,"create_time_unix":{},"update_time_unix":{},"ban":0,"point_post":0,"last_post":0,"role":-1,"is_admin":0,"active":0,"thoi_vang":0,"server_login":-1,"bd_player":1,"is_gift_box":0,"gift_time":0,"reward":null,"cash":0,"danap":0,"token":null,"xsrf_token":null,"newpass":null,"luotquay":0,"vang":0,"event_point":0,"vip":0,"mkc2":null,"admin":0,"gioithieu":0,"gmail":null,"DiemDanh":0}}"#,
        account.id.0, account.username, password_hash, created_at, created_at
    )
}

fn acquire_exclusive_file_lock(path: &Path) -> Result<File, PersistenceError> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", path.display())))?;
    file.lock()
        .map_err(|error| unavailable(format!("cannot lock {}: {error}", path.display())))?;
    Ok(file)
}

fn replace_accounts_file(
    data_dir: &Path,
    documents: &[String],
) -> Result<Option<FileFingerprint>, PersistenceError> {
    let destination = data_dir.join(ACCOUNTS_FILE);
    let temporary = data_dir.join(ACCOUNT_TRANSACTION_TEMPORARY);
    let backup = data_dir.join(ACCOUNT_TRANSACTION_BACKUP);
    let marker = data_dir.join(ACCOUNT_TRANSACTION_MARKER);
    remove_if_exists(&temporary)?;
    remove_if_exists(&backup)?;

    let mut temporary_file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", temporary.display())))?;
    let write_result = (|| -> io::Result<()> {
        for document in documents {
            writeln!(temporary_file, "{document}")?;
        }
        temporary_file.sync_all()
    })();
    if let Err(error) = write_result {
        drop(temporary_file);
        let _ = fs::remove_file(&temporary);
        return Err(unavailable(format!(
            "cannot write {}: {error}",
            temporary.display()
        )));
    }
    drop(temporary_file);

    write_account_transaction_marker(&marker)?;
    if let Err(error) = fs::rename(&destination, &backup) {
        let _ = fs::remove_file(&temporary);
        let _ = fs::remove_file(&marker);
        return Err(unavailable(format!(
            "cannot back up {} to {}: {error}",
            destination.display(),
            backup.display()
        )));
    }
    if let Err(error) = fs::rename(&temporary, &destination) {
        let rollback = fs::rename(&backup, &destination);
        let _ = fs::remove_file(&marker);
        return match rollback {
            Ok(()) => Err(unavailable(format!(
                "cannot replace {}: {error}",
                destination.display()
            ))),
            Err(rollback_error) => Err(unavailable(format!(
                "cannot replace {}: {error}; rollback failed: {rollback_error}",
                destination.display()
            ))),
        };
    }
    sync_directory(data_dir)?;
    mark_account_transaction_committed(&marker)?;
    let _ = remove_if_exists(&backup);
    let _ = remove_if_exists(&temporary);
    let _ = remove_if_exists(&marker);
    let _ = sync_directory(data_dir);
    let fingerprint = file_fingerprint(&destination).map_err(|e| unavailable(e.to_string()))?;
    Ok(fingerprint)
}

fn write_account_transaction_marker(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", marker.display())))?;
    file.write_all(b"0\n")
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot write {}: {error}", marker.display())))
}

fn mark_account_transaction_committed(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", marker.display())))?;
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(b"1"))
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot commit {}: {error}", marker.display())))
}

fn recover_account_transaction(data_dir: &Path) -> Result<(), PersistenceError> {
    let destination = data_dir.join(ACCOUNTS_FILE);
    let temporary = data_dir.join(ACCOUNT_TRANSACTION_TEMPORARY);
    let backup = data_dir.join(ACCOUNT_TRANSACTION_BACKUP);
    let marker = data_dir.join(ACCOUNT_TRANSACTION_MARKER);
    if !marker.is_file() {
        if !destination.is_file() && backup.is_file() {
            fs::rename(&backup, &destination).map_err(|error| {
                unavailable(format!(
                    "cannot restore {} from {}: {error}",
                    destination.display(),
                    backup.display()
                ))
            })?;
        } else if destination.is_file() {
            remove_if_exists(&backup)?;
        }
        remove_if_exists(&temporary)?;
        return Ok(());
    }

    let phase = fs::read_to_string(&marker)
        .map_err(|error| unavailable(format!("cannot read {}: {error}", marker.display())))?;
    match phase.lines().next() {
        Some("0") => {
            if backup.is_file() {
                remove_if_exists(&destination)?;
                fs::rename(&backup, &destination).map_err(|error| {
                    unavailable(format!(
                        "cannot restore {} from {}: {error}",
                        destination.display(),
                        backup.display()
                    ))
                })?;
            }
        }
        Some("1") if destination.is_file() => {}
        Some("1") => {
            return Err(invalid(format!(
                "committed account transaction is missing {}",
                destination.display()
            )));
        }
        _ => {
            return Err(invalid(format!(
                "{} contains an invalid account transaction phase",
                marker.display()
            )));
        }
    }
    remove_if_exists(&temporary)?;
    remove_if_exists(&backup)?;
    remove_if_exists(&marker)?;
    sync_directory(data_dir)
}

fn parse_account_line(line: &str) -> Option<(AccountRecord, String)> {
    let id_val =
        extract_json_num(line, r#""_id":"#).or_else(|| extract_json_num(line, r#""id":"#))?;
    let username = extract_json_str(line, r#""username":"#)?;
    let password = extract_json_str(line, r#""password":"#)?;
    let banned = extract_json_num(line, r#""ban":"#).unwrap_or(0) != 0;
    let is_admin = extract_json_num(line, r#""is_admin":"#).unwrap_or(0) != 0
        || extract_json_num(line, r#""admin":"#).unwrap_or(0) != 0;
    let active = match json_number_or(line, r#""active":"#, 0_i8)? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let vip_level = json_number_or(line, r#""vip":"#, 0_i32)?;

    Some((
        AccountRecord {
            id: AccountId(id_val),
            username,
            banned,
            active,
            is_admin,
            vip_level,
        },
        password,
    ))
}

fn parse_consignment_line(line: &str) -> Option<ConsignmentRecord> {
    let mut options = Vec::new();
    if let Some(array) = json_array_slice(line, r#""options":"#) {
        let mut cursor = 0usize;
        while let Some(relative) = array[cursor..].find(r#"{"id":"#) {
            let start = cursor + relative;
            let object = balanced_json_slice(array, start, b'{', b'}')?;
            options.push(nro_domain::ItemOption {
                option_id: i16::try_from(extract_json_num(object, r#""id":"#)?).ok()?,
                param: i32::try_from(extract_json_num(object, r#""param":"#)?).ok()?,
            });
            cursor = start + object.len();
        }
    }
    cap_equipment_star_options(&mut options);
    Some(ConsignmentRecord {
        id: i32::try_from(
            extract_json_num(line, r#""_id":"#).or_else(|| extract_json_num(line, r#""id":"#))?,
        )
        .ok()?,
        player_id: PlayerId(extract_json_num(line, r#""player_id":"#)?),
        tab: u8::try_from(extract_json_num(line, r#""tab":"#)?).ok()?,
        item_id: nro_domain::ItemTemplateId(
            i16::try_from(extract_json_num(line, r#""item_id":"#)?).ok()?,
        ),
        gold_price: extract_json_num(line, r#""gold_price":"#)?,
        ruby_price: extract_json_num(line, r#""ruby_price":"#)?,
        quantity: extract_json_num(line, r#""quantity":"#)?,
        options,
        listed_at_ms: u64::try_from(extract_json_num(line, r#""listed_at_ms":"#)?).ok()?,
        sold: extract_json_bool(line, r#""sold":"#).unwrap_or(false),
    })
}

fn parse_items_json(json_slice: &str) -> Option<Vec<nro_domain::ItemStack>> {
    let mut items = Vec::new();
    let Some(items_array) = json_array_slice(json_slice, r#""items":"#) else {
        return json_value_start(json_slice, r#""items":"#)
            .is_none()
            .then_some(items);
    };
    let items_array_str = items_array.strip_prefix('[')?.strip_suffix(']')?;

    let mut pos = 0;
    while let Some(item_start) = items_array_str[pos..].find('{') {
        let abs_start = pos + item_start;
        let mut depth = 0;
        let mut abs_end = None;
        for (idx, b) in items_array_str[abs_start..].bytes().enumerate() {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    abs_end = Some(abs_start + idx);
                    break;
                }
            }
        }
        let abs_end = abs_end?;
        let item_str = &items_array_str[abs_start..=abs_end];
        pos = abs_end + 1;

        let slot = json_number_or(item_str, r#""slot":"#, 0_u16)?;
        let template_id = json_number_or(item_str, r#""template_id":"#, 0_i16)?;
        let quantity = json_number_or(item_str, r#""quantity":"#, 1_i64)?;
        let created_at_ms = json_number_or(item_str, r#""created_at_ms":"#, 0_u64)?;

        if template_id < 0 {
            continue;
        }

        let mut options = Vec::new();
        if let Some(options_array) = json_array_slice(item_str, r#""options":"#) {
            let mut opt_pos = 1_usize;
            while let Some(relative) = options_array[opt_pos..].find('{') {
                let o_abs = opt_pos + relative;
                let o_str = balanced_json_slice(options_array, o_abs, b'{', b'}')?;
                opt_pos = o_abs + o_str.len();
                let option_id = json_number_or(o_str, r#""id":"#, 0_i16)?;
                let param = json_number_or(o_str, r#""param":"#, 0_i32)?;
                options.push(nro_domain::ItemOption { option_id, param });
            }
        }
        cap_equipment_star_options(&mut options);

        items.push(nro_domain::ItemStack {
            slot,
            template_id: nro_domain::ItemTemplateId(template_id),
            quantity,
            options,
            created_at_ms,
        });
    }
    Some(items)
}

fn parse_skills_json(json_slice: &str) -> Option<Vec<nro_domain::LearnedSkill>> {
    let skills: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_str(json_slice).ok()?;
    skills
        .into_iter()
        .map(|skill| {
            let unsigned = |name: &str| skill.get(name).map_or(Some(0), serde_json::Value::as_u64);
            Some(nro_domain::LearnedSkill {
                template_id: SkillTemplateId(
                    i16::try_from(skill.get("template_id")?.as_i64()?).ok()?,
                ),
                point: u8::try_from(unsigned("point")?).ok()?,
                last_used_at_ms: unsigned("last_used_at_ms")?,
                current_level: i16::try_from(
                    skill
                        .get("current_level")
                        .map_or(Some(0), serde_json::Value::as_i64)?,
                )
                .ok()?,
            })
        })
        .collect()
}

fn parse_pet_json(json_slice: &str) -> Option<PetSnapshot> {
    let pet_str = json_last_object_slice(json_slice, r#""pet":"#)?;

    let type_pet = json_number_or(pet_str, r#""type_pet":"#, 0_i8)?;
    let gender_num = json_number_or(pet_str, r#""gender":"#, 0_i8)?;
    let name = extract_json_str(pet_str, r#""name":"#).unwrap_or_else(|| "Đệ tử".to_string());
    let fusion_type = json_number_or(pet_str, r#""fusion_type":"#, 0_i8)?;
    let fusion_remaining_ms = json_number_or(pet_str, r#""fusion_remaining_ms":"#, 0_u64)?;
    let status = json_number_or(pet_str, r#""status":"#, 0_i8)?;
    let limit_power = json_number_or(pet_str, r#""limit_power":"#, 0_i8)?;
    let power = extract_json_num(pet_str, r#""power":"#).unwrap_or(0);
    let potential = extract_json_num(pet_str, r#""potential":"#).unwrap_or(0);
    let stamina = json_number_or(pet_str, r#""stamina":"#, 0_i16)?;
    let max_stamina = json_number_or(pet_str, r#""max_stamina":"#, 0_i16)?;
    let base_health = extract_json_num(pet_str, r#""base_hp":"#).unwrap_or(0);
    let base_energy = extract_json_num(pet_str, r#""base_mp":"#).unwrap_or(0);
    let base_damage = extract_json_num(pet_str, r#""base_damage":"#).unwrap_or(0);
    let base_defense = json_number_or(pet_str, r#""base_defense":"#, 0_i64)?;
    let base_critical = json_number_or(pet_str, r#""base_critical":"#, 0_i32)?;
    let hp = extract_json_num(pet_str, r#""hp":"#).unwrap_or(0);
    let mp = extract_json_num(pet_str, r#""mp":"#).unwrap_or(0);

    let (equipment, equipment_capacity, equipment_slot_created_at_ms) =
        if pet_str.contains(r#""equipment":"#) {
            parse_item_collection(pet_str, r#""equipment":"#, 6)?
        } else {
            (Vec::new(), 6, vec![0; 6])
        };

    let skills = match json_array_slice(pet_str, r#""skills":"#) {
        Some(skills) => parse_skills_json(skills)?,
        None => Vec::new(),
    };

    Some(PetSnapshot {
        type_pet,
        gender: gender_num,
        name,
        fusion_type,
        fusion_remaining_ms,
        status,
        limit_power,
        power,
        potential,
        stamina,
        max_stamina,
        base_hp: base_health,
        base_mp: base_energy,
        base_damage,
        base_defense,
        base_critical,
        point_state: nro_domain::PointCalculationState::default(),
        hp,
        mp,
        equipment,
        equipment_capacity,
        equipment_slot_created_at_ms,
        skills,
    })
}

#[cfg(test)]
fn parse_player_line(line: &str) -> Option<PlayerSnapshot> {
    parse_player_line_at(line, unix_time_millis())
}

#[cfg(test)]
fn parse_player_line_at(line: &str, legacy_rebase_ms: u64) -> Option<PlayerSnapshot> {
    let fields = parse_top_level_object_fields(line).ok()?;
    let legacy_account_protection = decode_legacy_account_protection(&fields).ok()?;
    let mut player = parse_player_line_with_fields(&fields, legacy_rebase_ms)?;
    if let Some(enabled) = legacy_account_protection {
        player.account_protection_enabled |= enabled;
    }
    Some(player)
}

fn parse_player_line_with_fields(
    fields: &[OpaquePlayerField],
    legacy_rebase_ms: u64,
) -> Option<PlayerSnapshot> {
    let typed_document = typed_player_document(fields);
    let line = typed_document.as_str();
    let id_val =
        extract_json_num(line, r#""_id":"#).or_else(|| extract_json_num(line, r#""id":"#))?;
    let account_id_val = extract_json_num(line, r#""account_id":"#)?;
    let name = extract_json_str(line, r#""name":"#)?;
    let gender_num = json_number_or(line, r#""gender":"#, 0_i8)?;
    let head = json_number_or(line, r#""head":"#, 0_i16)?;

    let gender = Gender::try_from(gender_num).unwrap_or(Gender::Earth);
    let new_player = NewPlayer {
        account_id: AccountId(account_id_val),
        name,
        gender,
        head,
    };
    let mut snapshot = new_player_snapshot(&new_player, PlayerId(id_val));
    snapshot.rebirth_count = unique_raw_json_field(fields, "rebirth_count")
        .ok()?
        .map_or(Some(0), |raw| raw.trim().parse::<u8>().ok())?;
    if snapshot.rebirth_count > nro_domain::MAX_REBIRTHS {
        return None;
    }
    parse_player_scalars(line, &mut snapshot)?;
    parse_player_collections(line, &mut snapshot)?;
    parse_player_states(line, &mut snapshot)?;
    snapshot.fusion_points = fusion_points_from_fields(fields)?;
    parse_player_progression(line, &mut snapshot, legacy_rebase_ms)?;
    snapshot.event_points.boss_hunt = unique_raw_json_field(fields, "event_point_boss")
        .ok()?
        .map_or(Some(0), |raw| raw.parse::<i32>().ok())?;
    if let Some(points) = unique_raw_json_field(fields, "event_points").ok()? {
        let point_fields = parse_top_level_object_fields(points).ok()?;
        snapshot.event_points.boss_hunt = unique_raw_json_field(&point_fields, "boss_hunt")
            .ok()?
            .map_or(Some(snapshot.event_points.boss_hunt), |raw| {
            raw.parse::<i32>().ok()
        })?;
    }
    let mut account_protection = fields
        .iter()
        .filter(|field| field.name == "account_protection_enabled");
    if let Some(field) = account_protection.next() {
        snapshot.account_protection_enabled = match field.raw_value.trim() {
            "true" => true,
            "false" => false,
            _ => return None,
        };
        if account_protection.next().is_some() {
            return None;
        }
    }
    Some(snapshot)
}

fn parse_player_scalars(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    snapshot.has_tennis_spaceship = extract_json_bool(line, r#""has_tennis_spaceship":"#)
        .unwrap_or_else(|| {
            extract_json_num(line, r#""have_tennis_space_ship":"#).unwrap_or(0) != 0
        });

    if line.contains(r#""data_inventory":"#) {
        let nums = parse_integer_array(json_array_slice(line, r#""data_inventory":"#)?)?;
        if !(3..=5).contains(&nums.len()) {
            return None;
        }
        snapshot.gold = nums[0];
        snapshot.gems = nums[1];
        snapshot.ruby = nums[2];
        snapshot.coupon = nums.get(3).copied().unwrap_or_default();
        snapshot.event_currency = nums.get(4).copied().unwrap_or_default();
    }
    if let Some(gold) = extract_json_num(line, r#""gold":"#) {
        snapshot.gold = gold;
    }
    if let Some(gems) = extract_json_num(line, r#""gems":"#) {
        snapshot.gems = gems;
    }
    if let Some(ruby) = extract_json_num(line, r#""ruby":"#) {
        snapshot.ruby = ruby;
    }
    if let Some(coupon) = extract_json_num(line, r#""coupon":"#) {
        snapshot.coupon = coupon;
    }
    if let Some(event_currency) = extract_json_num(line, r#""event_currency":"#) {
        snapshot.event_currency = event_currency;
    }
    if let Some(power) = extract_json_num(line, r#""power":"#) {
        snapshot.power = power;
    }
    if let Some(potential) = extract_json_num(line, r#""potential":"#) {
        snapshot.potential = potential;
    }
    if let Some(stamina) = extract_json_num(line, r#""stamina":"#) {
        snapshot.stamina = i16::try_from(stamina).ok()?;
    }
    if let Some(max_stamina) = extract_json_num(line, r#""max_stamina":"#) {
        snapshot.max_stamina = i16::try_from(max_stamina).ok()?;
    }
    if let Some(hp) = extract_json_num(line, r#""hp":"#) {
        snapshot.hp = hp;
    }
    if let Some(max_hp) = extract_json_num(line, r#""max_hp":"#) {
        snapshot.max_hp = max_hp;
    }
    if let Some(mp) = extract_json_num(line, r#""mp":"#) {
        snapshot.mp = mp;
    }
    if let Some(max_mp) = extract_json_num(line, r#""max_mp":"#) {
        snapshot.max_mp = max_mp;
    }
    if line.contains(r#""version":"#) {
        snapshot.version = json_number_or(line, r#""version":"#, snapshot.version)?;
    }
    if let Some(map_id) = extract_json_num(line, r#""map_id":"#) {
        snapshot.map_id = nro_domain::MapId(i16::try_from(map_id).ok()?);
    }
    if let Some(zone_id) = extract_json_num(line, r#""zone_id":"#) {
        let safe_zone = if zone_id > 30 {
            0
        } else {
            i16::try_from(zone_id).ok()?
        };
        snapshot.zone_id = nro_domain::ZoneId(safe_zone);
    }
    if let Some(x) = extract_json_num(line, r#""x":"#) {
        snapshot.position.x = i16::try_from(x).ok()?;
    }
    if let Some(y) = extract_json_num(line, r#""y":"#) {
        snapshot.position.y = i16::try_from(y).ok()?;
    }

    if let Some(stats) = json_object_slice(line, r#""stats":"#) {
        snapshot.limit_power = json_number_or(stats, r#""limit_power":"#, 0_i8)?;
        snapshot.base_hp = extract_json_num(stats, r#""base_hp":"#).unwrap_or(snapshot.base_hp);
        snapshot.base_mp = extract_json_num(stats, r#""base_mp":"#).unwrap_or(snapshot.base_mp);
        snapshot.base_damage =
            extract_json_num(stats, r#""base_damage":"#).unwrap_or(snapshot.base_damage);
        snapshot.base_defense = json_number_or(stats, r#""base_defense":"#, snapshot.base_defense)?;
        snapshot.base_critical =
            json_number_or(stats, r#""base_critical":"#, snapshot.base_critical)?;
        snapshot.activity_points =
            extract_json_num(stats, r#""activity_points":"#).unwrap_or(snapshot.activity_points);
    }
    Some(())
}

fn parse_player_collections(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    if line.contains(r#""friends":"#) {
        snapshot.friends =
            crate::legacy_player::decode_social_contacts(json_array_slice(line, r#""friends":"#)?)
                .ok()?;
    }
    if line.contains(r#""enemies":"#) {
        snapshot.enemies =
            crate::legacy_player::decode_social_contacts(json_array_slice(line, r#""enemies":"#)?)
                .ok()?;
    }
    if line.contains(r#""equipment":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""equipment":"#, 13)?;
        snapshot.equipment = items;
        snapshot.equipment_capacity = capacity;
        snapshot.equipment_slot_created_at_ms = slot_times;
    }
    if line.contains(r#""inventory":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""inventory":"#, 20)?;
        snapshot.inventory = items;
        snapshot.inventory_capacity = capacity;
        snapshot.inventory_slot_created_at_ms = slot_times;
    }
    if line.contains(r#""box_items":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""box_items":"#, 20)?;
        snapshot.box_items = items;
        snapshot.box_capacity = capacity;
        snapshot.box_slot_created_at_ms = slot_times;
    }
    Some(())
}

fn fusion_coefficient_from_fields(fields: &[OpaquePlayerField], name: &str) -> Option<i32> {
    let mut matches = fields.iter().filter(|field| field.name == name);
    let value = matches.next();
    if matches.next().is_some() {
        return None;
    }
    value.map_or(Some(0), |field| field.raw_value.trim().parse().ok())
}

fn fusion_points_from_fields(
    fields: &[OpaquePlayerField],
) -> Option<nro_domain::FusionPointBonuses> {
    for name in [
        "fusion_points",
        "hp_point_fusion",
        "mp_point_fusion",
        "dame_point_fusion",
    ] {
        if fields
            .iter()
            .filter(|field| field.name == name)
            .take(2)
            .count()
            > 1
        {
            return None;
        }
    }
    Some(
        if let Some(canonical) = fields.iter().find(|field| field.name == "fusion_points") {
            let coefficients = parse_top_level_object_fields(&canonical.raw_value).ok()?;
            nro_domain::FusionPointBonuses {
                hp: fusion_coefficient_from_fields(&coefficients, "hp")?,
                mp: fusion_coefficient_from_fields(&coefficients, "mp")?,
                damage: fusion_coefficient_from_fields(&coefficients, "damage")?,
            }
        } else {
            nro_domain::FusionPointBonuses {
                hp: fusion_coefficient_from_fields(fields, "hp_point_fusion")?,
                mp: fusion_coefficient_from_fields(fields, "mp_point_fusion")?,
                damage: fusion_coefficient_from_fields(fields, "dame_point_fusion")?,
            }
        },
    )
}

fn parse_player_states(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    if let Some(clan_val) = extract_json_num(line, r#""clan_id":"#)
        && clan_val >= 0
    {
        snapshot.clan_id = Some(ClanId(clan_val));
    }

    if line.contains(r#""magic_tree":"#) {
        let tree_str = json_object_slice(line, r#""magic_tree":"#)?;
        snapshot.magic_tree.level =
            json_number_or(tree_str, r#""level":"#, snapshot.magic_tree.level)?;
        snapshot.magic_tree.current_peas = json_number_or(
            tree_str,
            r#""current_peas":"#,
            snapshot.magic_tree.current_peas,
        )?;
        snapshot.magic_tree.is_upgrading =
            extract_json_bool(tree_str, r#""is_upgrading":"#).unwrap_or(false);
        snapshot.magic_tree.last_harvest_at_ms = json_number_or(
            tree_str,
            r#""last_harvest_at_ms":"#,
            snapshot.magic_tree.last_harvest_at_ms,
        )?;
        snapshot.magic_tree.last_upgrade_at_ms = json_number_or(
            tree_str,
            r#""last_upgrade_at_ms":"#,
            snapshot.magic_tree.last_upgrade_at_ms,
        )?;
    }

    if line.contains(r#""charms":"#) {
        let charms = json_object_slice(line, r#""charms":"#)?;
        snapshot.charms = CharmState {
            wisdom_until_ms: json_number_or(charms, r#""wisdom_until_ms":"#, 0_i64)?,
            strength_until_ms: json_number_or(charms, r#""strength_until_ms":"#, 0_i64)?,
            armor_until_ms: json_number_or(charms, r#""armor_until_ms":"#, 0_i64)?,
            heroic_until_ms: json_number_or(charms, r#""heroic_until_ms":"#, 0_i64)?,
            immortality_until_ms: json_number_or(charms, r#""immortality_until_ms":"#, 0_i64)?,
            endurance_until_ms: json_number_or(charms, r#""endurance_until_ms":"#, 0_i64)?,
            attraction_until_ms: json_number_or(charms, r#""attraction_until_ms":"#, 0_i64)?,
            disciple_until_ms: json_number_or(charms, r#""disciple_until_ms":"#, 0_i64)?,
            wisdom_x3_until_ms: json_number_or(charms, r#""wisdom_x3_until_ms":"#, 0_i64)?,
            wisdom_x4_until_ms: json_number_or(charms, r#""wisdom_x4_until_ms":"#, 0_i64)?,
            aura_until_ms: json_number_or(charms, r#""aura_until_ms":"#, 0_i64)?,
        };
    }

    if line.contains(r#""intrinsic":"#) {
        let intrinsic = json_object_slice(line, r#""intrinsic":"#)?;
        let technique = if intrinsic.contains(r#""technique":"#) {
            let values = parse_integer_array(json_array_slice(intrinsic, r#""technique":"#)?)?;
            parse_technique_values(&values)?
        } else {
            TechniqueState::default()
        };
        snapshot.intrinsic = IntrinsicState {
            id: json_number_or(intrinsic, r#""id":"#, 0_i16)?,
            param1: json_number_or(intrinsic, r#""param1":"#, 0_i16)?,
            param2: json_number_or(intrinsic, r#""param2":"#, 0_i16)?,
            count_open: json_number_or(intrinsic, r#""count_open":"#, 0_u8)?,
            effect_active: extract_json_bool(intrinsic, r#""effect_active":"#).unwrap_or(false),
            skill_id: json_number_or(intrinsic, r#""skill_id":"#, 0_i32)?,
            cooldown_ms: json_number_or(intrinsic, r#""cooldown_ms":"#, 0_i32)?,
            last_used_at_ms: json_number_or(intrinsic, r#""last_used_at_ms":"#, 0_u64)?,
            technique,
        };
    }
    Some(())
}

fn parse_item_time_projection(
    line: &str,
    key: &str,
    legacy_rebase_ms: u64,
) -> Option<ItemTimeState> {
    let value_start = json_value_start(line, key)?;
    match line.as_bytes().get(value_start).copied()? {
        b'[' => {
            let values = parse_integer_array(json_array_slice(line, key)?)?;
            ItemTimeState::from_legacy(&values, legacy_rebase_ms).ok()
        }
        b'{' => {
            let object = json_object_slice(line, key)?;
            let fields = parse_top_level_object_fields(object).ok()?;
            if fields.iter().any(|field| {
                !matches!(
                    field.name.as_str(),
                    "legacy_values"
                        | "rebased_at_ms"
                        | "holy_water_multiplier"
                        | "holy_water_until_ms"
                )
            }) {
                return None;
            }
            let values =
                parse_integer_array(unique_raw_json_field(&fields, "legacy_values").ok()??)?;
            let rebased_at_ms = unique_raw_json_field(&fields, "rebased_at_ms")
                .ok()?
                .map_or(Some(legacy_rebase_ms), |raw| raw.parse::<u64>().ok())?;
            let holy_water_multiplier =
                unique_raw_json_field(&fields, "holy_water_multiplier").ok()?;
            let holy_water_until_ms = unique_raw_json_field(&fields, "holy_water_until_ms").ok()?;
            let (holy_water_multiplier, holy_water_until_ms) =
                match (holy_water_multiplier, holy_water_until_ms) {
                    (None, None) => (0, 0),
                    (Some(multiplier), Some(until_ms)) => (
                        multiplier.parse::<u8>().ok()?,
                        until_ms.parse::<u64>().ok()?,
                    ),
                    _ => return None,
                };
            ItemTimeState::from_persisted(
                &values,
                rebased_at_ms,
                holy_water_multiplier,
                holy_water_until_ms,
            )
            .ok()
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DuplicateJsonField;

fn unique_raw_json_field<'a>(
    fields: &'a [OpaquePlayerField],
    name: &str,
) -> Result<Option<&'a str>, DuplicateJsonField> {
    let mut matches = fields.iter().filter(|field| field.name == name);
    let value = matches.next().map(|field| field.raw_value.as_str());
    if matches.next().is_some() {
        Err(DuplicateJsonField)
    } else {
        Ok(value)
    }
}

#[allow(clippy::too_many_lines)]
fn parse_player_progression(
    line: &str,
    snapshot: &mut PlayerSnapshot,
    legacy_rebase_ms: u64,
) -> Option<()> {
    if json_value_start(line, r#""item_time":"#).is_some() {
        snapshot.item_time = parse_item_time_projection(line, r#""item_time":"#, legacy_rebase_ms)?;
    } else if json_value_start(line, r#""data_item_time":"#).is_some() {
        snapshot.item_time =
            parse_item_time_projection(line, r#""data_item_time":"#, legacy_rebase_ms)?;
    }

    if line.contains(r#""noel_2026":"#) {
        let obj=json_object_slice(line,r#""noel_2026":"#)?;
        let n=&mut snapshot.item_time.noel;
        n.free_wish=json_number_or::<u8>(obj,r#""free":"#,0)?!=0;
        n.day=json_number_or(obj,r#""day":"#,0)?;
        n.candies=json_number_or(obj,r#""candy":"#,0)?;
        n.hard_today=json_number_or(obj,r#""today":"#,0)?;
        n.hard_total=json_number_or(obj,r#""total":"#,0)?;
        n.detector_until=json_number_or(obj,r#""radar":"#,0)?;
        n.npc_gifts=json_number_or(obj,r#""npc":"#,0)?;
        n.boss_points=json_number_or(obj,r#""boss":"#,0)?;
        n.stars=json_number_or(obj,r#""stars":"#,0)?;
        n.costume_mask=json_number_or(obj,r#""costume_mask":"#,0u8)? & nro_domain::NoelProgress::ALL_COSTUMES;
        n.chosen_costume=json_number_or(obj,r#""chosen_costume":"#,0u8)?;
        // Before the collection update the seventh 10-star item granted the ring.
        n.legacy_ice_ring=json_number_or(obj,r#""legacy_ice_ring":"#,u8::from(n.stars >= 7))? != 0;
        n.dup_points=json_number_or(obj,r#""dup_points":"#,0u16)?;
        n.milestones=json_number_or(obj,r#""milestones":"#,0)?;
        n.claimed=json_number_or(obj,r#""claimed":"#,0)?;
        n.destruction=json_number_or(obj,r#""destruction":"#,0)?;
        n.blue_boxes=json_number_or(obj,r#""blue_boxes":"#,0)?;
        n.balls[0]=json_number_or(obj,r#""b0":"#,0)?;
        n.balls[1]=json_number_or(obj,r#""b1":"#,0)?;
        n.balls[2]=json_number_or(obj,r#""b2":"#,0)?;
        n.balls[3]=json_number_or(obj,r#""b3":"#,0)?;
        n.balls[4]=json_number_or(obj,r#""b4":"#,0)?;
        n.balls[5]=json_number_or(obj,r#""b5":"#,0)?;
        n.balls[6]=json_number_or(obj,r#""b6":"#,0)?;
        n.scores[0]=json_number_or(obj,r#""s0":"#,0)?;
        n.scores[1]=json_number_or(obj,r#""s1":"#,0)?;
        n.scores[2]=json_number_or(obj,r#""s2":"#,0)?;
        n.buffs[0]=json_number_or(obj,r#""f0":"#,0)?;
        n.buffs[1]=json_number_or(obj,r#""f1":"#,0)?;
        n.buffs[2]=json_number_or(obj,r#""f2":"#,0)?;
        n.buffs[3]=json_number_or(obj,r#""f3":"#,0)?;
    }
    if line.contains(r#""daily_task":"#) {
        let obj = json_object_slice(line, r#""daily_task":"#)?;
        let daily = &mut snapshot.item_time.daily_task;
        daily.day = json_number_or(obj, r#""day":"#, 0)?;
        daily.claimed = json_number_or::<u8>(obj, r#""claimed":"#, 0)?.min(nro_domain::DAILY_TASK_LIMIT);
        let template_id = json_number_or::<i32>(obj, r#""template_id":"#, -1)?;
        let difficulty = json_number_or::<u8>(obj, r#""difficulty":"#, 0)?;
        let mob_id = json_number_or::<i16>(obj, r#""mob_id":"#, -1)?;
        let target = json_number_or::<i64>(obj, r#""target":"#, 0)?;
        if template_id >= 0 && difficulty < 5 && target > 0 {
            daily.assignment = Some(nro_domain::DailyTaskAssignment {
                template_id, difficulty, target,
                mob_id: (mob_id >= 0).then_some(nro_domain::MobTemplateId(mob_id)),
                count: json_number_or::<i64>(obj, r#""count":"#, 0)?.clamp(0, target),
            });
        }
    }
    if line.contains(r#""martial_arts":"#) {
        let obj = json_object_slice(line, r#""martial_arts":"#)?;
        snapshot.item_time.martial_arts = nro_domain::MartialArtsProgress {
            day: json_number_or(obj, r#""day":"#, 0)?,
            round: json_number_or::<u8>(obj, r#""round":"#, 0)?.min(11),
            chest_claimed: extract_json_bool(obj, r#""chest_claimed":"#).unwrap_or(false),
            super_losses_today: json_number_or::<u8>(obj, r#""super_losses_today":"#, 0)?.min(3),
        };
    }

    if line.contains(r#""main_task":"#) {
        let task_str = json_object_slice(line, r#""main_task":"#)?;
        snapshot.main_task.id = json_number_or(task_str, r#""id":"#, snapshot.main_task.id)?;
        snapshot.main_task.index =
            json_number_or(task_str, r#""index":"#, snapshot.main_task.index)?;
        snapshot.main_task.count =
            json_number_or(task_str, r#""count":"#, snapshot.main_task.count)?;
        snapshot.main_task.last_updated_at_ms = json_number_or(
            task_str,
            r#""last_updated_at_ms":"#,
            snapshot.main_task.last_updated_at_ms,
        )?;
    }

    if line.contains(r#""mabu_egg":"#) && !json_value_is_null(line, r#""mabu_egg":"#) {
        let egg = json_object_slice(line, r#""mabu_egg":"#)?;
        snapshot.mabu_egg = Some(MabuEggState {
            created_at_ms: json_number_or(egg, r#""created_at_ms":"#, 0_u64)?,
            incubation_ms: json_number_or(egg, r#""incubation_ms":"#, 0_u64)?,
        });
    }

    if let Some(position) = line.rfind(r#""pet":"#) {
        let pet_value = &line[position..];
        if !json_value_is_null(pet_value, r#""pet":"#) {
            snapshot.pet = Some(parse_pet_json(line)?);
        }
    }

    if let Some(position) = line.rfind(r#""skills":"#) {
        // The player document also contains pet.skills. The player-level field is
        // written later, so parse the last occurrence instead of the nested one.
        let player_progression = &line[position..];
        let skills = json_array_slice(player_progression, r#""skills":"#)?;
        snapshot.skills = parse_skills_json(skills)?;
    }
    if line.contains(r#""skill_shortcuts":"#) {
        let shortcuts = parse_integer_array(json_array_slice(line, r#""skill_shortcuts":"#)?)?;
        if shortcuts.len() == 10 {
            for (slot, value) in snapshot.skill_shortcuts.iter_mut().zip(shortcuts) {
                *slot = i8::try_from(value).ok()?;
            }
        } else {
            return None;
        }
    }
    snapshot.selected_skill = match json_optional_number::<i16>(line, r#""selected_skill":"#)? {
        OptionalJsonNumber::MissingOrNull => None,
        OptionalJsonNumber::Value(value) => Some(SkillTemplateId(value)),
    };

    if line.contains(r#""event_points":"#) {
        let points = json_object_slice(line, r#""event_points":"#)?;
        snapshot.event_points.lucky_money = json_number_or(
            points,
            r#""lucky_money":"#,
            snapshot.event_points.lucky_money,
        )?;
        snapshot.event_points.fireworks =
            json_number_or(points, r#""fireworks":"#, snapshot.event_points.fireworks)?;
    }
    if line.contains(r#""black_ball_rewards":"#) {
        let rewards = json_object_slice(line, r#""black_ball_rewards":"#)?;
        let expires = parse_integer_array(json_array_slice(rewards, r#""expires_at_ms":"#)?)?;
        let claimed = parse_integer_array(json_array_slice(rewards, r#""last_claimed_at_ms":"#)?)?;
        let quantities = parse_integer_array(json_array_slice(rewards, r#""quantities":"#)?)?;
        if expires.len() != 7 || claimed.len() != 7 || quantities.len() != 7 {
            return None;
        }
        for index in 0..7 {
            snapshot.black_ball_rewards.expires_at_ms[index] =
                u64::try_from(expires[index]).ok()?;
            snapshot.black_ball_rewards.last_claimed_at_ms[index] =
                u64::try_from(claimed[index]).ok()?;
            snapshot.black_ball_rewards.quantities[index] =
                i32::try_from(quantities[index]).ok()?.max(0);
        }
    } else if line.contains(r#""data_black_ball":"#) {
        let legacy = json_array_slice(line, r#""data_black_ball":"#)
            .map(str::to_owned)
            .or_else(|| extract_json_str(line, r#""data_black_ball":"#))?;
        snapshot.black_ball_rewards =
            crate::legacy_player::parse_black_ball_rewards(&legacy).ok()?;
    }
    for key in [r#""radar_cards":"#, r#""data_card":"#] {
        if line.contains(key) {
            let encoded = json_array_slice(line, key)
                .map(str::to_owned)
                .or_else(|| extract_json_str(line, key))?;
            snapshot.radar_cards = crate::decode_radar_cards(&encoded).ok()?;
            break;
        }
    }
    let used_gift_codes = if line.contains(r#""used_gift_codes":"#) {
        parse_json_string_values(json_array_slice(line, r#""used_gift_codes":"#)?)?
    } else if line.contains(r#""giftcode":"#) {
        if let Some(array) = json_array_slice(line, r#""giftcode":"#) {
            parse_json_string_values(array)?
        } else {
            let encoded = extract_json_str(line, r#""giftcode":"#)?;
            parse_json_string_values(&encoded)?
        }
    } else {
        Vec::new()
    };
    let mut seen_gift_codes = HashSet::with_capacity(used_gift_codes.len());
    snapshot.used_gift_codes = used_gift_codes
        .into_iter()
        .map(|code| code.trim().to_ascii_uppercase())
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 40
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                && seen_gift_codes.insert(code.clone())
        })
        .collect();
    Some(())
}

impl AccountRepository for MongoDbRepository {
    fn find_by_username(&self, username: &str) -> Result<Option<AccountRecord>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.find_account(username);
        }
        self.ensure_accounts_current()?;

        Ok(self
            .accounts
            .read()
            .expect("accounts lock poisoned")
            .get(&username.to_lowercase())
            .map(|(record, _)| record.clone()))
    }

    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError> {
        match self.authenticate_detailed(username, password)? {
            crate::AuthOutcome::Success(record) => Ok(Some(record)),
            _ => Ok(None),
        }
    }

    fn authenticate_detailed(
        &self,
        username: &str,
        password: &str,
    ) -> Result<crate::AuthOutcome, PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_accounts(
                &self.config,
                nro_database::bson::doc! {"_nro_username_key": username.to_lowercase()},
                |repository| repository.authenticate_detailed(username, password),
            );
        }
        self.ensure_accounts_current()?;

        let candidate = self
            .accounts
            .read()
            .expect("accounts lock poisoned")
            .get(&username.to_lowercase())
            .cloned();
        if let Some((record, expected_password)) = candidate {
            if verify_stored_password(&expected_password, password, &self.password_workers)? {
                if !expected_password.starts_with("$argon2") {
                    let _ =
                        self.upgrade_password_hash(record.id, &username.to_lowercase(), password);
                }
                Ok(crate::AuthOutcome::Success(record))
            } else {
                Ok(crate::AuthOutcome::PasswordMismatch)
            }
        } else {
            Ok(crate::AuthOutcome::AccountNotFound)
        }
    }

    fn update_login_metadata(
        &self,
        account_id: AccountId,
        server_login: i32,
        ip_address: Option<&str>,
        last_time_login: Option<&str>,
    ) -> Result<(), PersistenceError> {
        self.update_account_login_metadata(account_id, server_login, ip_address, last_time_login)
    }

    fn register_account(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AccountRegistrationOutcome, PersistenceError> {
        MongoDbRepository::register_account(self, username, password)
    }
}

impl PlayerRepository for MongoDbRepository {
    fn load_by_account(
        &self,
        account_id: AccountId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.load_player(nro_database::bson::doc! {"account_id": account_id.0});
        }
        self.ensure_players_current()?;

        let versions = self.versions.read().expect("versions lock poisoned");
        let players = self.players.read().expect("players lock poisoned");
        let version = versions.get(&account_id).copied().unwrap_or(0);
        let player = players.get(&account_id).map(|p| {
            let mut snapshot = p.clone();
            snapshot.version = version;
            snapshot
        });
        Ok(player)
    }

    fn load_by_id(&self, player_id: PlayerId) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.load_player(nro_database::bson::doc! {"_id": player_id.0});
        }
        self.ensure_players_current()?;

        let account_id = {
            let id_index = self
                .player_id_index
                .read()
                .expect("player_id_index lock poisoned");
            id_index.get(&player_id).copied()
        };
        if let Some(account_id) = account_id {
            let versions = self.versions.read().expect("versions lock poisoned");
            let players = self.players.read().expect("players lock poisoned");
            if let Some(player) = players.get(&account_id) {
                if player.id == player_id {
                    let mut snapshot = player.clone();
                    snapshot.version = versions.get(&account_id).copied().unwrap_or(0);
                    return Ok(Some(snapshot));
                }
            }
        }
        let versions = self.versions.read().expect("versions lock poisoned");
        let players = self.players.read().expect("players lock poisoned");
        Ok(players
            .values()
            .find(|player| player.id == player_id)
            .map(|player| {
                let mut snapshot = player.clone();
                snapshot.version = versions.get(&player.account_id).copied().unwrap_or(0);
                snapshot
            }))
    }

    fn load_by_name(&self, name: &str) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.load_player(
                nro_database::bson::doc! {"_nro_name_key": crate::player_name_key(name)},
            );
        }
        self.ensure_players_current()?;
        let name_key = crate::player_name_key(name);
        let account_id = {
            let name_index = self
                .player_name_index
                .read()
                .expect("player_name_index lock poisoned");
            name_index.get(&name_key).copied()
        };
        if let Some(account_id) = account_id {
            let versions = self.versions.read().expect("versions lock poisoned");
            let players = self.players.read().expect("players lock poisoned");
            if let Some(player) = players.get(&account_id) {
                if crate::player_names_equal(&player.name, name) {
                    let mut snapshot = player.clone();
                    snapshot.version = versions.get(&account_id).copied().unwrap_or(0);
                    return Ok(Some(snapshot));
                }
            }
        }
        let versions = self.versions.read().expect("versions lock poisoned");
        let players = self.players.read().expect("players lock poisoned");
        Ok(players
            .values()
            .find(|player| crate::player_names_equal(&player.name, name))
            .map(|player| {
                let mut snapshot = player.clone();
                snapshot.version = versions.get(&player.account_id).copied().unwrap_or(0);
                snapshot
            }))
    }

    fn save(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
    ) -> Result<u64, PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_players(&self.config, [player.account_id], |repository| {
                repository.save(player, expected_version)
            });
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        self.merge_players_from_disk_locked(&[player.account_id])?;
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        ensure_player_identity(players.get(&player.account_id), player)?;
        let current_version = versions.get(&player.account_id).copied().unwrap_or(0);

        if current_version != expected_version {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: current_version,
            });
        }

        let new_version = expected_version
            .checked_add(1)
            .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;
        let previous_player = players.get(&player.account_id).cloned();
        let previous_version = versions.get(&player.account_id).copied();
        let mut snapshot = player.clone();
        snapshot.version = new_version;
        self.player_id_index
            .write()
            .expect("player_id_index lock poisoned")
            .insert(snapshot.id, snapshot.account_id);
        self.player_name_index
            .write()
            .expect("player_name_index lock poisoned")
            .insert(crate::player_name_key(&snapshot.name), snapshot.account_id);
        players.insert(player.account_id, snapshot.clone());
        versions.insert(player.account_id, new_version);
        drop(players);
        drop(versions);
        if let Err(error) = self.persist_player_mutations_locked(&[&snapshot]) {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            let mut id_index = self
                .player_id_index
                .write()
                .expect("player_id_index lock poisoned");
            let mut name_index = self
                .player_name_index
                .write()
                .expect("player_name_index lock poisoned");
            if let Some(previous_player) = previous_player {
                id_index.insert(previous_player.id, previous_player.account_id);
                name_index.insert(
                    crate::player_name_key(&previous_player.name),
                    previous_player.account_id,
                );
                players.insert(player.account_id, previous_player);
            } else {
                id_index.remove(&snapshot.id);
                name_index.remove(&crate::player_name_key(&snapshot.name));
                players.remove(&player.account_id);
            }
            if let Some(previous_version) = previous_version {
                versions.insert(player.account_id, previous_version);
            } else {
                versions.remove(&player.account_id);
            }
            return Err(error);
        }
        Ok(new_version)
    }

    fn save_batch(
        &self,
        requested: &[(&PlayerSnapshot, u64)],
    ) -> Vec<Result<u64, PersistenceError>> {
        if let Some(native) = &self.native {
            return match native.run_players(
                &self.config,
                requested.iter().map(|(player, _)| player.account_id),
                |repository| Ok(repository.save_batch(requested)),
            ) {
                Ok(results) => results,
                Err(error) => requested
                    .iter()
                    .map(|_| Err(unavailable(error.to_string())))
                    .collect(),
            };
        }
        if requested.is_empty() {
            return Vec::new();
        }

        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let protected_accounts = {
            let versions = self.versions.read().expect("versions lock poisoned");
            let players = self.players.read().expect("players lock poisoned");
            let mut simulated_versions = HashMap::with_capacity(requested.len());
            let mut protected = Vec::with_capacity(requested.len());
            let mut protected_set = HashSet::with_capacity(requested.len());
            for &(player, expected_version) in requested {
                let current_version = simulated_versions
                    .get(&player.account_id)
                    .copied()
                    .or_else(|| versions.get(&player.account_id).copied())
                    .unwrap_or(0);
                let Some(new_version) = expected_version.checked_add(1) else {
                    continue;
                };
                if current_version == expected_version
                    && ensure_player_identity(players.get(&player.account_id), player).is_ok()
                {
                    simulated_versions.insert(player.account_id, new_version);
                    if protected_set.insert(player.account_id) {
                        protected.push(player.account_id);
                    }
                }
            }
            protected
        };
        if let Err(error) = self.merge_players_from_disk_locked(&protected_accounts) {
            return requested
                .iter()
                .map(|_| Err(copy_persistence_error(&error)))
                .collect();
        }
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        let mut results = Vec::with_capacity(requested.len());
        let mut accepted = Vec::new();
        let mut committed_snapshots = Vec::with_capacity(requested.len());

        for &(player, expected_version) in requested {
            if let Err(error) = ensure_player_identity(players.get(&player.account_id), player) {
                results.push(Err(error));
                continue;
            }
            let current_version = versions.get(&player.account_id).copied().unwrap_or(0);
            if current_version != expected_version {
                results.push(Err(PersistenceError::Conflict {
                    player_id: player.id,
                    expected: expected_version,
                    actual: current_version,
                }));
                continue;
            }
            let Some(new_version) = expected_version.checked_add(1) else {
                results.push(Err(PersistenceError::InvalidData(
                    "version overflow".to_owned(),
                )));
                continue;
            };
            let previous_player = players.get(&player.account_id).cloned();
            let previous_version = versions.get(&player.account_id).copied();
            let mut snapshot = player.clone();
            snapshot.version = new_version;
            players.insert(player.account_id, snapshot.clone());
            versions.insert(player.account_id, new_version);
            accepted.push((
                results.len(),
                player.account_id,
                previous_player,
                previous_version,
            ));
            committed_snapshots.push(snapshot);
            results.push(Ok(new_version));
        }
        drop(players);
        drop(versions);

        if accepted.is_empty() {
            return results;
        }
        let latest_snapshots: HashMap<_, _> = committed_snapshots
            .iter()
            .map(|snapshot| (snapshot.account_id, snapshot))
            .collect();
        let batch_snapshots: Vec<&PlayerSnapshot> = latest_snapshots.into_values().collect();
        if let Err(error) = self.persist_player_mutations_locked(&batch_snapshots) {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            let error_message = error.to_string();
            for (result_index, account_id, previous_player, previous_version) in
                accepted.into_iter().rev()
            {
                if let Some(previous_player) = previous_player {
                    players.insert(account_id, previous_player);
                } else {
                    players.remove(&account_id);
                }
                if let Some(previous_version) = previous_version {
                    versions.insert(account_id, previous_version);
                } else {
                    versions.remove(&account_id);
                }
                results[result_index] = Err(PersistenceError::Unavailable(error_message.clone()));
            }
        } else {
            let mut id_index = self
                .player_id_index
                .write()
                .expect("player_id_index lock poisoned");
            let mut name_index = self
                .player_name_index
                .write()
                .expect("player_name_index lock poisoned");
            for player in &batch_snapshots {
                id_index.insert(player.id, player.account_id);
                name_index.insert(crate::player_name_key(&player.name), player.account_id);
            }
        }
        results
    }

    fn save_batch_atomic(
        &self,
        requested: &[(&PlayerSnapshot, u64)],
    ) -> Result<Vec<u64>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_players(
                &self.config,
                requested.iter().map(|(player, _)| player.account_id),
                |repository| repository.save_batch_atomic(requested),
            );
        }
        if requested.is_empty() {
            return Ok(Vec::new());
        }
        let mut unique_accounts = HashSet::with_capacity(requested.len());
        for &(player, expected_version) in requested {
            if !unique_accounts.insert(player.account_id) {
                return Err(invalid("atomic batch contains duplicate accounts"));
            }
            player
                .validate()
                .map_err(|error| PersistenceError::InvalidData(error.to_string()))?;
            if expected_version == u64::MAX {
                return Err(PersistenceError::InvalidData("version overflow".to_owned()));
            }
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let accounts: Vec<AccountId> = requested.iter().map(|(p, _)| p.account_id).collect();
        self.merge_players_from_disk_locked(&accounts)?;

        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");

        let mut next_versions = Vec::with_capacity(requested.len());
        for &(player, expected_version) in requested {
            ensure_player_identity(players.get(&player.account_id), player)?;
            let current_version = versions.get(&player.account_id).copied().unwrap_or(0);
            if current_version != expected_version {
                return Err(PersistenceError::Conflict {
                    player_id: player.id,
                    expected: expected_version,
                    actual: current_version,
                });
            }
            let next_version = expected_version
                .checked_add(1)
                .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;
            next_versions.push(next_version);
        }

        let mut previous_states = Vec::with_capacity(requested.len());
        let mut committed_snapshots = Vec::with_capacity(requested.len());
        for (index, &(player, _)) in requested.iter().enumerate() {
            let next_version = next_versions[index];
            let prev_p = players.get(&player.account_id).cloned();
            let prev_v = versions.get(&player.account_id).copied();
            previous_states.push((player.account_id, prev_p, prev_v));
            let mut snapshot = player.clone();
            snapshot.version = next_version;
            players.insert(player.account_id, snapshot.clone());
            versions.insert(player.account_id, next_version);
            committed_snapshots.push(snapshot);
        }
        drop(players);
        drop(versions);

        let atomic_snapshots: Vec<&PlayerSnapshot> = committed_snapshots.iter().collect();
        if let Err(error) = self.persist_player_mutations_locked(&atomic_snapshots) {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            for (account_id, prev_p, prev_v) in previous_states {
                if let Some(p) = prev_p {
                    players.insert(account_id, p);
                } else {
                    players.remove(&account_id);
                }
                if let Some(v) = prev_v {
                    versions.insert(account_id, v);
                } else {
                    versions.remove(&account_id);
                }
            }
            return Err(error);
        }
        let mut id_index = self
            .player_id_index
            .write()
            .expect("player_id_index lock poisoned");
        let mut name_index = self
            .player_name_index
            .write()
            .expect("player_name_index lock poisoned");
        for player in &committed_snapshots {
            id_index.insert(player.id, player.account_id);
            name_index.insert(crate::player_name_key(&player.name), player.account_id);
        }
        Ok(next_versions)
    }

    fn create(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError> {
        if let Some(native) = &self.native {
            return native.create_player(player);
        }
        player
            .validate()
            .map_err(|e| PersistenceError::InvalidData(e.to_string()))?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        self.merge_players_from_disk_locked(&[player.account_id])?;
        let mut players = self.players.write().expect("players lock poisoned");
        if players.contains_key(&player.account_id) {
            return Err(PersistenceError::InvalidData(
                "player already exists".to_string(),
            ));
        }
        let name_key = crate::player_name_key(&player.name);
        if self
            .player_name_index
            .read()
            .expect("player_name_index lock poisoned")
            .contains_key(&name_key)
        {
            return Err(PersistenceError::DuplicateName);
        }
        let id_value = self.next_player_id.load(Ordering::Relaxed);
        let next_player_id = id_value
            .checked_add(1)
            .ok_or_else(|| invalid("player id overflow"))?;
        self.next_player_id.store(next_player_id, Ordering::Relaxed);
        let id = PlayerId(id_value);
        let snapshot = new_player_snapshot(player, id);
        players.insert(player.account_id, snapshot.clone());
        self.player_id_index
            .write()
            .expect("player_id_index lock poisoned")
            .insert(id, player.account_id);
        self.player_name_index
            .write()
            .expect("player_name_index lock poisoned")
            .insert(name_key.clone(), player.account_id);
        self.player_extras
            .write()
            .expect("player extras lock poisoned")
            .insert(player.account_id, Vec::new());
        drop(players);
        if let Err(error) = self.persist_player_mutations_locked(&[&snapshot]) {
            self.players
                .write()
                .expect("players lock poisoned")
                .remove(&player.account_id);
            self.player_id_index
                .write()
                .expect("player_id_index lock poisoned")
                .remove(&id);
            self.player_name_index
                .write()
                .expect("player_name_index lock poisoned")
                .remove(&name_key);
            self.player_extras
                .write()
                .expect("player extras lock poisoned")
                .remove(&player.account_id);
            self.next_player_id.store(id.0, Ordering::Relaxed);
            return Err(error);
        }
        Ok(id)
    }
}

impl ConsignmentRepository for MongoDbRepository {
    fn load_consignment(&self) -> Result<Vec<ConsignmentRecord>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.load_consignment();
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let lock = self.consignment.read().expect("consignment lock poisoned");
        Ok(lock.clone())
    }

    fn save_consignment(&self, records: &[ConsignmentRecord]) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_consignment(&self.config, |repository| {
                repository.save_consignment(records)
            });
        }
        validate_consignment_star_limits(records)?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let previous_records = {
            let mut lock = self.consignment.write().expect("consignment lock poisoned");
            std::mem::replace(&mut *lock, records.to_vec())
        };
        if let Err(error) = self.persist_consignment_locked() {
            *self.consignment.write().expect("consignment lock poisoned") = previous_records;
            return Err(error);
        }
        Ok(())
    }

    fn save_player_and_consignment(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        records: &[ConsignmentRecord],
    ) -> Result<u64, PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_player_and_consignment(
                &self.config,
                player.account_id,
                |repository| repository.save_player_and_consignment(player, expected_version, records),
            );
        }
        validate_consignment_star_limits(records)?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        self.merge_players_from_disk_locked(&[player.account_id])?;
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        ensure_player_identity(players.get(&player.account_id), player)?;
        let current_version = versions.get(&player.account_id).copied().unwrap_or(0);
        if current_version != expected_version {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: current_version,
            });
        }

        let new_version = expected_version
            .checked_add(1)
            .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;
        let mut consignment = self.consignment.write().expect("consignment lock poisoned");
        let previous_player = players.get(&player.account_id).cloned();
        let previous_version = versions.get(&player.account_id).copied();
        let previous_consignment = consignment.clone();

        let mut snapshot = player.clone();
        snapshot.version = new_version;
        players.insert(player.account_id, snapshot);
        versions.insert(player.account_id, new_version);
        *consignment = records.to_vec();
        drop(consignment);
        drop(players);
        drop(versions);

        if let Err(error) = self.persist_players_and_consignment_locked() {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            let mut consignment = self.consignment.write().expect("consignment lock poisoned");
            if let Some(previous_player) = previous_player {
                players.insert(player.account_id, previous_player);
            } else {
                players.remove(&player.account_id);
            }
            if let Some(previous_version) = previous_version {
                versions.insert(player.account_id, previous_version);
            } else {
                versions.remove(&player.account_id);
            }
            *consignment = previous_consignment;
            return Err(error);
        }
        Ok(new_version)
    }
}

fn json_value_end(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    match bytes.get(start).copied()? {
        b'"' => parse_json_string_at(line, start).map(|(_, end)| end),
        b'{' => balanced_json_slice(line, start, b'{', b'}').map(|slice| start + slice.len()),
        b'[' => balanced_json_slice(line, start, b'[', b']').map(|slice| start + slice.len()),
        _ => {
            let mut end = start;
            while let Some(byte) = bytes.get(end).copied() {
                if byte.is_ascii_whitespace() || matches!(byte, b',' | b'}' | b']') {
                    break;
                }
                end += 1;
            }
            (end > start).then_some(end)
        }
    }
}

fn replace_json_value(line: &mut String, key: &str, replacement: impl AsRef<str>) -> bool {
    let Some(start) = json_value_start(line, key) else {
        return false;
    };
    let Some(end) = json_value_end(line, start) else {
        return false;
    };
    let replacement = replacement.as_ref();
    if line.get(start..end) == Some(replacement) {
        return false;
    }
    line.replace_range(start..end, replacement);
    true
}

fn set_or_replace_json_value(line: &mut String, key: &str, replacement: impl AsRef<str>) -> bool {
    let replacement = replacement.as_ref();
    if replace_json_value(line, key, replacement) {
        return true;
    }
    if json_value_start(line, key).is_some() {
        return false;
    }
    if let Some(pos) = line.rfind('}') {
        let trimmed = line[..pos].trim_end();
        let comma = if trimmed.ends_with('{') { "" } else { "," };
        line.insert_str(pos, &format!("{comma}{key}{replacement}"));
        return true;
    }
    false
}

fn account_is_founder(line: &str) -> bool {
    extract_json_num(line, r#""isFounder":"#).unwrap_or(0) != 0
        || extract_json_num(line, r#""is_founder":"#).unwrap_or(0) != 0
        || extract_json_bool(line, r#""isFounder":"#).unwrap_or(false)
        || extract_json_bool(line, r#""is_founder":"#).unwrap_or(false)
}

fn validate_consignment_star_limits(records: &[ConsignmentRecord]) -> Result<(), PersistenceError> {
    if records
        .iter()
        .all(|record| record.options.iter().all(equipment_star_param_within_limit))
    {
        Ok(())
    } else {
        Err(invalid(
            "consignment equipment stars must be between 0 and 9",
        ))
    }
}

fn file_fingerprint(path: &Path) -> io::Result<Option<FileFingerprint>> {
    let metadata = fs::metadata(path)?;
    let Ok(modified) = metadata.modified() else {
        return Ok(None);
    };
    Ok(Some(FileFingerprint {
        length: metadata.len(),
        modified,
        created: metadata.created().ok(),
    }))
}

fn cached_file_is_current(
    path: &Path,
    cached: &RwLock<Option<FileFingerprint>>,
) -> Result<bool, PersistenceError> {
    let current = match file_fingerprint(path) {
        Ok(current) => current,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(unavailable(format!(
                "cannot inspect {}: {error}",
                path.display()
            )));
        }
    };
    let Some(current) = current else {
        return Ok(false);
    };
    Ok(cached
        .read()
        .expect("file fingerprint lock poisoned")
        .is_some_and(|fingerprint| fingerprint == current))
}

fn path_exists(path: &Path) -> Result<bool, PersistenceError> {
    path.try_exists()
        .map_err(|error| unavailable(format!("cannot inspect {}: {error}", path.display())))
}

fn read_stable_json_documents(
    file_path: &Path,
) -> Result<(Vec<String>, Option<FileFingerprint>), PersistenceError> {
    for attempt in 0..MAX_STABLE_FILE_READ_ATTEMPTS {
        let before = file_fingerprint(file_path).map_err(|error| {
            unavailable(format!("cannot inspect {}: {error}", file_path.display()))
        })?;
        let documents = read_json_documents(file_path)?;
        let after = file_fingerprint(file_path).map_err(|error| {
            unavailable(format!("cannot inspect {}: {error}", file_path.display()))
        })?;

        // With no reliable timestamp we preserve correctness by accepting this read but never
        // caching it. Filesystems with reliable metadata must remain unchanged for the full read.
        if before.is_none() || before == after {
            return Ok((documents, after));
        }
        if attempt + 1 == MAX_STABLE_FILE_READ_ATTEMPTS {
            break;
        }
    }
    Err(unavailable(format!(
        "{} changed repeatedly while it was being read",
        file_path.display()
    )))
}

impl crate::ClanRepository for MongoDbRepository {
    fn load_clans(&self) -> Result<Vec<crate::ClanRecord>, PersistenceError> {
        if let Some(native) = &self.native {
            return native.load_clans();
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let clans = self.clans.read().expect("clans lock poisoned");
        Ok(clans.values().cloned().collect())
    }

    fn save_clan(&self, clan: &crate::ClanRecord) -> Result<nro_domain::ClanId, PersistenceError> {
        if let Some(native) = &self.native {
            return native.save_clan(clan);
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let mut clans = self.clans.write().expect("clans lock poisoned");
        let mut clan_to_save = clan.clone();
        if clan_to_save.id.0 < -1 {
            return Err(invalid("clan creation sentinel must be -1"));
        }
        let allocated_id = clan_to_save.id.0 == -1;
        let previous_next_clan_id = self.next_clan_id.load(Ordering::Relaxed);
        let next_available_id = clans
            .keys()
            .filter(|id| id.0 >= 0)
            .map(|id| id.0)
            .max()
            .map_or(Ok(0), |id| {
                id.checked_add(1).ok_or_else(|| invalid("clan id overflow"))
            })?
            .max(previous_next_clan_id);
        if allocated_id {
            let next_clan_id = next_available_id
                .checked_add(1)
                .ok_or_else(|| invalid("clan id overflow"))?;
            self.next_clan_id.store(next_clan_id, Ordering::Relaxed);
            clan_to_save.id = nro_domain::ClanId(next_available_id);
        } else {
            let next_clan_id = clan_to_save
                .id
                .0
                .checked_add(1)
                .ok_or_else(|| invalid("clan id overflow"))?
                .max(next_available_id);
            self.next_clan_id.store(next_clan_id, Ordering::Relaxed);
        }
        let clan_id = clan_to_save.id;
        let previous_clan = clans.insert(clan_id, clan_to_save);
        drop(clans);
        if let Err(error) = self.persist_clans_locked() {
            let mut clans = self.clans.write().expect("clans lock poisoned");
            if let Some(previous_clan) = previous_clan {
                clans.insert(clan_id, previous_clan);
            } else {
                clans.remove(&clan_id);
            }
            self.next_clan_id
                .store(previous_next_clan_id, Ordering::Relaxed);
            return Err(error);
        }
        Ok(clan_id)
    }

    fn delete_clan(&self, clan_id: nro_domain::ClanId) -> Result<(), PersistenceError> {
        if let Some(native) = &self.native {
            return native.delete_clan(clan_id);
        }
        if clan_id.0 < 0 {
            return Err(invalid("cannot delete a negative clan id"));
        }
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        let mut clans = self.clans.write().expect("clans lock poisoned");
        let previous_clan = clans.remove(&clan_id);
        drop(clans);
        if let Err(error) = self.persist_clans_locked() {
            if let Some(previous_clan) = previous_clan {
                self.clans
                    .write()
                    .expect("clans lock poisoned")
                    .insert(clan_id, previous_clan);
            }
            return Err(error);
        }
        Ok(())
    }

    fn save_player_and_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan: &crate::ClanRecord,
    ) -> Result<(u64, nro_domain::ClanId), PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_player_and_clan(
                &self.config,
                player.account_id,
                clan.id,
                |repository| repository.save_player_and_clan(player, expected_version, clan),
            );
        }
        player
            .validate()
            .map_err(|e| PersistenceError::InvalidData(e.to_string()))?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        self.merge_players_from_disk_locked(&[player.account_id])?;
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        ensure_player_identity(players.get(&player.account_id), player)?;
        let current_version = versions.get(&player.account_id).copied().unwrap_or(0);
        if current_version != expected_version {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: current_version,
            });
        }
        let new_version = expected_version
            .checked_add(1)
            .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;

        let mut clans = self.clans.write().expect("clans lock poisoned");
        let mut clan_to_save = clan.clone();
        if clan_to_save.id.0 < -1 {
            return Err(invalid("clan creation sentinel must be -1"));
        }
        if clan_to_save.id.0 >= 0 {
            if let Some(player_clan_id) = player.clan_id {
                if player_clan_id != clan_to_save.id {
                    return Err(invalid(
                        "player.clan_id does not match the clan being saved",
                    ));
                }
            }
        }
        let allocated_id = clan_to_save.id.0 == -1;
        let previous_next_clan_id = self.next_clan_id.load(Ordering::Relaxed);
        let next_available_id = clans
            .keys()
            .filter(|id| id.0 >= 0)
            .map(|id| id.0)
            .max()
            .map_or(Ok(0), |id| {
                id.checked_add(1).ok_or_else(|| invalid("clan id overflow"))
            })?
            .max(previous_next_clan_id);
        if allocated_id {
            let next_clan_id = next_available_id
                .checked_add(1)
                .ok_or_else(|| invalid("clan id overflow"))?;
            self.next_clan_id.store(next_clan_id, Ordering::Relaxed);
            clan_to_save.id = nro_domain::ClanId(next_available_id);
        }
        let clan_id = clan_to_save.id;

        let mut candidate_player = player.clone();
        if allocated_id {
            candidate_player.clan_id = Some(clan_id);
        } else {
            candidate_player.clan_id = player.clan_id;
        }
        candidate_player.version = new_version;

        let previous_player = players.insert(player.account_id, candidate_player.clone());
        let previous_version = versions.insert(player.account_id, new_version);
        let previous_clan = clans.insert(clan_id, clan_to_save);
        self.player_id_index
            .write()
            .expect("player_id_index lock poisoned")
            .insert(candidate_player.id, candidate_player.account_id);
        self.player_name_index
            .write()
            .expect("player_name_index lock poisoned")
            .insert(
                crate::player_name_key(&candidate_player.name),
                candidate_player.account_id,
            );

        drop(players);
        drop(versions);
        drop(clans);

        if let Err(error) = self.persist_players_and_clans_locked() {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            let mut clans = self.clans.write().expect("clans lock poisoned");
            if let Some(p) = previous_player {
                players.insert(player.account_id, p);
            } else {
                players.remove(&player.account_id);
            }
            if let Some(v) = previous_version {
                versions.insert(player.account_id, v);
            } else {
                versions.remove(&player.account_id);
            }
            if let Some(c) = previous_clan {
                clans.insert(clan_id, c);
            } else {
                clans.remove(&clan_id);
            }
            if allocated_id {
                self.next_clan_id
                    .store(previous_next_clan_id, Ordering::Relaxed);
            }
            return Err(error);
        }
        Ok((new_version, clan_id))
    }

    fn save_player_and_delete_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan_id: nro_domain::ClanId,
    ) -> Result<u64, PersistenceError> {
        if let Some(native) = &self.native {
            return native.run_player_and_clan(
                &self.config,
                player.account_id,
                clan_id,
                |repository| repository.save_player_and_delete_clan(player, expected_version, clan_id),
            );
        }
        player
            .validate()
            .map_err(|e| PersistenceError::InvalidData(e.to_string()))?;
        let _write_guard = self.write_lock.lock().expect("NoSQL write lock poisoned");
        self.merge_players_from_disk_locked(&[player.account_id])?;
        let mut versions = self.versions.write().expect("versions lock poisoned");
        let mut players = self.players.write().expect("players lock poisoned");
        ensure_player_identity(players.get(&player.account_id), player)?;
        let current_version = versions.get(&player.account_id).copied().unwrap_or(0);
        if current_version != expected_version {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: current_version,
            });
        }
        let new_version = expected_version
            .checked_add(1)
            .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;

        let mut clans = self.clans.write().expect("clans lock poisoned");
        let previous_clan = clans.remove(&clan_id);

        let mut candidate_player = player.clone();
        candidate_player.clan_id = None;
        candidate_player.version = new_version;

        let previous_player = players.insert(player.account_id, candidate_player);
        let previous_version = versions.insert(player.account_id, new_version);

        drop(players);
        drop(versions);
        drop(clans);

        if let Err(error) = self.persist_players_and_clans_locked() {
            let mut versions = self.versions.write().expect("versions lock poisoned");
            let mut players = self.players.write().expect("players lock poisoned");
            let mut clans = self.clans.write().expect("clans lock poisoned");
            if let Some(p) = previous_player {
                players.insert(player.account_id, p);
            } else {
                players.remove(&player.account_id);
            }
            if let Some(v) = previous_version {
                versions.insert(player.account_id, v);
            } else {
                versions.remove(&player.account_id);
            }
            if let Some(c) = previous_clan {
                clans.insert(clan_id, c);
            }
            return Err(error);
        }
        Ok(new_version)
    }
}

fn parse_clan_line(line: &str) -> Option<crate::ClanRecord> {
    let id = extract_json_num(line, r#""_id":"#).or_else(|| extract_json_num(line, r#""id":"#))?;
    let name = extract_json_scalar_string(line, r#""NAME":"#)
        .or_else(|| extract_json_scalar_string(line, r#""name":"#))?;
    let name2 = extract_json_str(line, r#""NAME_2":"#)
        .or_else(|| extract_json_str(line, r#""name2":"#))
        .unwrap_or_default();
    let slogan = extract_json_str(line, r#""slogan":"#).unwrap_or_default();
    let img_id = u8::try_from(extract_json_num(line, r#""img_id":"#).unwrap_or(0)).unwrap_or(0);
    let power_point = extract_json_num(line, r#""power_point":"#).unwrap_or(0);
    let max_member =
        u8::try_from(extract_json_num(line, r#""max_member":"#).unwrap_or(10)).unwrap_or(10);
    let clan_point =
        i32::try_from(extract_json_num(line, r#""clan_point":"#).unwrap_or(0)).unwrap_or(0);
    let level = u8::try_from(
        extract_json_num(line, r#""LEVEL":"#)
            .or_else(|| extract_json_num(line, r#""level":"#))
            .unwrap_or(1),
    )
    .unwrap_or(1);

    let members = parse_clan_members_array(line)?;

    Some(crate::ClanRecord {
        id: nro_domain::ClanId(id),
        name,
        name2,
        slogan,
        img_id,
        power_point,
        max_member,
        clan_point,
        level,
        members,
        create_time: i32::try_from(
            extract_json_num(line, r#""create_time_unix":"#)
                .or_else(|| extract_json_num(line, r#""create_time":"#))
                .unwrap_or(0),
        )
        .unwrap_or(0),
    })
}

fn extract_json_scalar_string(line: &str, key: &str) -> Option<String> {
    extract_json_str(line, key)
        .or_else(|| extract_json_num(line, key).map(|value| value.to_string()))
}

fn parse_clan_members_array(line: &str) -> Option<Vec<crate::ClanMemberRecord>> {
    decode_clan_members(json_array_slice(line, r#""members":"#)?)
}

pub(crate) fn decode_clan_members(value: &str) -> Option<Vec<crate::ClanMemberRecord>> {
    let array = value.trim();
    if balanced_json_slice(array, 0, b'[', b']')? != array {
        return None;
    }
    let mut members = Vec::new();
    let mut cursor = 1_usize;
    loop {
        while matches!(
            array.as_bytes().get(cursor),
            Some(b' ' | b'\t' | b'\r' | b'\n')
        ) {
            cursor += 1;
        }
        if array.as_bytes().get(cursor) == Some(&b']') {
            return (cursor + 1 == array.len()).then_some(members);
        }
        let (member_document, next) = if array.as_bytes().get(cursor) == Some(&b'"') {
            parse_json_string_at(array, cursor)?
        } else if array.as_bytes().get(cursor) == Some(&b'{') {
            let member_slice = balanced_json_slice(array, cursor, b'{', b'}')?;
            let next = cursor + member_slice.len();
            (member_slice.to_owned(), next)
        } else {
            return None;
        };
        members.push(parse_clan_member(&member_document)?);
        cursor = next;

        while matches!(
            array.as_bytes().get(cursor),
            Some(b' ' | b'\t' | b'\r' | b'\n')
        ) {
            cursor += 1;
        }
        match array.as_bytes().get(cursor) {
            Some(b',') => {
                cursor += 1;
                while matches!(
                    array.as_bytes().get(cursor),
                    Some(b' ' | b'\t' | b'\r' | b'\n')
                ) {
                    cursor += 1;
                }
                if array.as_bytes().get(cursor) == Some(&b']') {
                    return None;
                }
            }
            Some(b']') if cursor + 1 == array.len() => return Some(members),
            _ => return None,
        }
    }
}

fn parse_clan_member(str_val: &str) -> Option<crate::ClanMemberRecord> {
    let id = extract_json_num(str_val, r#""id":"#)?;
    let name = extract_json_str(str_val, r#""name":"#)?;
    let head = json_number_or(str_val, r#""head":"#, 0_i16)?;
    let body = json_number_or(str_val, r#""body":"#, 0_i16)?;
    let leg = json_number_or(str_val, r#""leg":"#, 0_i16)?;
    let role = json_number_or(str_val, r#""role":"#, 1_u8)?;
    let power = extract_json_num(str_val, r#""power":"#).unwrap_or(0);
    let donate = json_number_or(str_val, r#""donate":"#, 0_i32)?;
    let receive_donate = json_number_or(str_val, r#""receive_donate":"#, 0_i32)?;
    let clan_point = json_number_or(str_val, r#""clan_point":"#, 0_i32)?;
    let member_point = json_number_or(str_val, r#""member_point":"#, 0_i32)?;
    let join_time = json_number_or(str_val, r#""join_time":"#, 0_i32)?;
    let ask_pea_time = json_number_or(str_val, r#""ask_pea_time":"#, 0_i64)?;

    Some(crate::ClanMemberRecord {
        id: nro_domain::PlayerId(id),
        name,
        head,
        body,
        leg,
        role,
        power,
        donate,
        receive_donate,
        clan_point,
        member_point,
        join_time,
        ask_pea_time,
    })
}

fn encode_clan_document(clan: &crate::ClanRecord) -> String {
    let mut document = String::with_capacity(256 + clan.members.len().saturating_mul(192));
    write!(
        document,
        r#"{{"_id":{},"name":"{}","name2":"{}","slogan":"{}","img_id":{},"power_point":{},"max_member":{},"clan_point":{},"level":{},"create_time":{},"members":"#,
        clan.id.0,
        crate::legacy_player::escape_json_string(&clan.name),
        crate::legacy_player::escape_json_string(&clan.name2),
        crate::legacy_player::escape_json_string(&clan.slogan),
        clan.img_id,
        clan.power_point,
        clan.max_member,
        clan.clan_point,
        clan.level,
        clan.create_time
    )
    .expect("writing to String cannot fail");
    document.push_str(&encode_clan_members(&clan.members));
    document.push('}');
    document
}

pub(crate) fn encode_clan_members(members: &[crate::ClanMemberRecord]) -> String {
    let mut encoded = String::with_capacity(2 + members.len().saturating_mul(192));
    encoded.push('[');
    for (index, member) in members.iter().enumerate() {
        if index != 0 {
            encoded.push(',');
        }
        write!(
            encoded,
            r#"{{"role":{},"receive_donate":{},"member_point":{},"body":{},"join_time":{},"leg":{},"head":{},"ask_pea_time":{},"name":"{}","clan_point":{},"id":{},"donate":{},"power":{}}}"#,
            member.role,
            member.receive_donate,
            member.member_point,
            member.body,
            member.join_time,
            member.leg,
            member.head,
            member.ask_pea_time,
            crate::legacy_player::escape_json_string(&member.name),
            member.clan_point,
            member.id.0,
            member.donate,
            member.power
        )
        .expect("writing to String cannot fail");
    }
    encoded.push(']');
    encoded
}

#[cfg(test)]
#[cfg(test)]
#[path = "mongodb/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mongodb/journal_regression_tests.rs"]
mod journal_regression_tests;

#[cfg(test)]
#[path = "wide_stats_persistence_tests.rs"]
mod wide_stats_persistence_tests;

#[cfg(test)]
#[path = "mongodb/skill_codec_tests.rs"]
mod skill_codec_tests;
