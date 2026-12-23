use nro_data::GameCatalog;
use nro_domain::{
    Currency, InventoryItem, ItemOption, MAX_EQUIPMENT_STARS, PlayerSnapshot, Wallet,
    equipment_star_param_within_limit,
};
use nro_services::EconomyService;
use std::collections::HashSet;
use std::fmt::{self, Write as _};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::time::Duration;
#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};

const ADMIN_MUTATION_LOCK: &str = ".nro-admin-mutation.lock";
const GIFT_CODE_REPLACEMENT_BACKUP: &str = ".nro-giftcode-replacement.backup";
const GIFT_CODE_REPLACEMENT_MARKER: &str = ".nro-giftcode-replacement.prepared";
const GIFT_CODE_REPLACEMENT_TEMPORARY: &str = ".nro-giftcode-replacement.tmp";
const ADMIN_REPLACEMENT_MARKERS: [&str; 3] = [
    ".nro-admin-replacement.staging",
    ".nro-admin-replacement.prepared",
    ".nro-admin-replacement.committed",
];
const MAX_GIFT_CODE_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_GIFT_CODE_REWARDS: usize = 64;
const MAX_GIFT_CODE_OPTIONS: usize = 32;
const MAX_JSON_DEPTH: usize = 64;
const LEGACY_TIMEZONE_OFFSET_SECONDS: i64 = 7 * 60 * 60;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GiftCodeRewardReceipt {
    pub name: String,
    pub quantity: i64,
}
#[derive(Clone, Debug)]
pub struct GiftCodeClaim {
    pub player: PlayerSnapshot,
    pub code: String,
    pub rewards: Vec<GiftCodeRewardReceipt>,
    pub inventory_changed: bool,
    pub currency_changed: bool,
    path: PathBuf,
    documents: Vec<StoredGiftCode>,
    #[allow(dead_code)]
    original_documents: Vec<StoredGiftCode>,
    count_changed: bool,
    lock_file: Option<std::sync::Arc<File>>,
}

impl GiftCodeClaim {
    pub fn commit_claim(&mut self) -> Result<(), GiftCodeError> {
        if nro_database::storage::enabled() {
            return Ok(());
        }
        if self.count_changed {
            let marker_path = self
                .path
                .parent()
                .unwrap_or(Path::new("."))
                .join(".nro-giftcode-claim.tx");
            let marker_content = format!(
                "{}
{}
",
                self.player.id.0, self.code
            );
            fs::write(&marker_path, marker_content).map_err(GiftCodeError::Io)?;
            if let Err(error) = write_gift_code_collection(&self.path, &self.documents) {
                let _ = fs::remove_file(&marker_path);
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn finish_claim(&mut self) -> Result<(), GiftCodeError> {
        if nro_database::storage::enabled() {
            self.lock_file = None;
            return Ok(());
        }
        let marker_path = self
            .path
            .parent()
            .unwrap_or(Path::new("."))
            .join(".nro-giftcode-claim.tx");
        let _ = fs::remove_file(&marker_path);
        self.lock_file = None;
        Ok(())
    }

    pub fn rollback_claim(&mut self) -> Result<(), GiftCodeError> {
        if nro_database::storage::enabled() {
            self.lock_file = None;
            return Ok(());
        }
        if self.count_changed {
            let content = read_bounded_file(&self.path)?;
            let mut docs = parse_gift_code_collection(&content)?;
            let normalized = normalize_code(&self.code);
            if let Some(stored) = docs
                .iter_mut()
                .find(|d| normalize_code(&d.definition.code) == normalized)
            {
                stored.definition.count_left = stored.definition.count_left.saturating_add(1);
                set_object_number(
                    &mut stored.document,
                    "count_left",
                    stored.definition.count_left,
                )?;
                write_gift_code_collection(&self.path, &docs)?;
            }
            let marker_path = self
                .path
                .parent()
                .unwrap_or(Path::new("."))
                .join(".nro-giftcode-claim.tx");
            let _ = fs::remove_file(&marker_path);
        }
        self.lock_file = None;
        Ok(())
    }
}

#[derive(Debug)]
pub enum GiftCodeError {
    InvalidInput,
    NotFound,
    Exhausted,
    Expired,
    AlreadyUsed,
    MemberRequired,
    InventoryFull,
    Busy,
    InvalidData(String),
    Io(io::Error),
}

impl GiftCodeError {
    #[must_use]
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::InvalidInput => "Mã quà tặng không hợp lệ",
            Self::NotFound => "Mã quà tặng không tồn tại",
            Self::Exhausted => "Mã quà tặng đã hết lượt sử dụng",
            Self::Expired => "Mã quà tặng đã hết hạn",
            Self::AlreadyUsed => "Bạn đã sử dụng mã quà tặng này rồi",
            Self::MemberRequired => "Bạn cần kích hoạt thành viên để sử dụng mã này",
            Self::InventoryFull => "Hành trang không đủ chỗ để nhận quà",
            Self::Busy => "Dữ liệu mã quà tặng đang được cập nhật, vui lòng thử lại",
            Self::InvalidData(_) | Self::Io(_) => {
                "Mã quà tặng đang gặp lỗi dữ liệu, vui lòng báo quản trị viên"
            }
        }
    }
}

impl fmt::Display for GiftCodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput => formatter.write_str("invalid gift code input"),
            Self::NotFound => formatter.write_str("gift code does not exist"),
            Self::Exhausted => formatter.write_str("gift code has no uses left"),
            Self::Expired => formatter.write_str("gift code is expired"),
            Self::AlreadyUsed => formatter.write_str("gift code was already used by this player"),
            Self::MemberRequired => formatter.write_str("gift code requires an active account"),
            Self::InventoryFull => formatter.write_str("gift code rewards do not fit inventory"),
            Self::Busy => formatter.write_str("gift code data is busy"),
            Self::InvalidData(reason) => write!(formatter, "invalid gift code data: {reason}"),
            Self::Io(error) => write!(formatter, "gift code I/O error: {error}"),
        }
    }
}

impl std::error::Error for GiftCodeError {}

impl From<io::Error> for GiftCodeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GiftCodeReward {
    template_id: i32,
    quantity: i64,
    options: Vec<ItemOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GiftCodeDefinition {
    id: i32,
    code: String,
    count_left: i32,
    expires_at_ms: u64,
    member_only: bool,
    rewards: Vec<GiftCodeReward>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct StoredGiftCode {
    definition: GiftCodeDefinition,
    document: Vec<(String, JsonValue)>,
}

pub fn validate_gift_code_document(document: &str) -> Result<(), GiftCodeError> {
    let mut parser = JsonParser::new(document);
    let value = parser.parse_value(0)?;
    parser.skip_whitespace();
    if !parser.is_finished() {
        return Err(GiftCodeError::InvalidData(
            "document contains trailing JSON data".to_owned(),
        ));
    }
    let JsonValue::Object(object) = value else {
        return Err(GiftCodeError::InvalidData(
            "giftcode document must be an object".to_owned(),
        ));
    };
    decode_gift_code(&object).map(|_| ())
}

pub fn validate_gift_code_collection(content: &str) -> Result<(), GiftCodeError> {
    let documents = parse_gift_code_collection(content)?;
    validate_unique_gift_codes(&documents)
}

pub fn prepare_gift_code_claim(
    data_directory: &Path,
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    entered_code: &str,
    member_active: bool,
    now_ms: u64,
) -> Result<GiftCodeClaim, GiftCodeError> {
    let normalized_code = normalize_code(entered_code).ok_or(GiftCodeError::InvalidInput)?;
    if player
        .used_gift_codes
        .iter()
        .filter_map(|code| normalize_code(code))
        .any(|code| code == normalized_code)
    {
        return Err(GiftCodeError::AlreadyUsed);
    }
    let mongodb_directory = resolve_mongodb_directory(data_directory);
    fs::create_dir_all(&mongodb_directory)?;
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(mongodb_directory.join(ADMIN_MUTATION_LOCK))?;
    match lock_file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(GiftCodeError::Busy),
        Err(TryLockError::Error(error)) => return Err(GiftCodeError::Io(error)),
    }
    if !nro_database::storage::enabled()
        && (ADMIN_REPLACEMENT_MARKERS
            .iter()
            .any(|marker| mongodb_directory.join(marker).exists())
            || mongodb_directory.join(".nro-giftcode-claim.tx").exists())
    {
        return Err(GiftCodeError::Busy);
    }

    let path = mongodb_directory.join("giftcode.json");
    recover_gift_code_replacement(&path)?;
    let content = read_bounded_file(&path)?;
    let mut documents = parse_gift_code_collection(&content)?;
    validate_unique_gift_codes(&documents)?;
    let original_documents = documents.clone();

    let (code, rewards, count_changed) = {
        let stored = documents
            .iter_mut()
            .find(|stored| {
                normalize_code(&stored.definition.code).as_deref() == Some(&normalized_code)
            })
            .ok_or(GiftCodeError::NotFound)?;
        if stored.definition.count_left == 0 {
            return Err(GiftCodeError::Exhausted);
        }
        if stored.definition.expires_at_ms <= now_ms {
            return Err(GiftCodeError::Expired);
        }
        if stored.definition.member_only && !member_active {
            return Err(GiftCodeError::MemberRequired);
        }

        let count_changed = stored.definition.count_left > 0;
        if count_changed {
            stored.definition.count_left -= 1;
            set_object_number(
                &mut stored.document,
                "count_left",
                stored.definition.count_left,
            )?;
        }
        (
            stored.definition.code.clone(),
            stored.definition.rewards.clone(),
            count_changed,
        )
    };

    let (mut candidate, receipts, inventory_changed, currency_changed) =
        apply_rewards(catalog, player, &rewards, now_ms)?;
    candidate.used_gift_codes.push(normalized_code);
    candidate.validate().map_err(|error| {
        GiftCodeError::InvalidData(format!("rewarded player snapshot is invalid: {error}"))
    })?;

    Ok(GiftCodeClaim {
        player: candidate,
        code,
        rewards: receipts,
        inventory_changed,
        currency_changed,
        path,
        documents,
        original_documents,
        count_changed,
        lock_file: Some(std::sync::Arc::new(lock_file)),
    })
}

pub fn claim_gift_code(
    data_directory: &Path,
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    entered_code: &str,
    member_active: bool,
    now_ms: u64,
) -> Result<GiftCodeClaim, GiftCodeError> {
    let mut claim = prepare_gift_code_claim(
        data_directory,
        catalog,
        player,
        entered_code,
        member_active,
        now_ms,
    )?;
    claim.commit_claim()?;
    claim.finish_claim()?;
    Ok(claim)
}

fn apply_rewards(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    rewards: &[GiftCodeReward],
    now_ms: u64,
) -> Result<(PlayerSnapshot, Vec<GiftCodeRewardReceipt>, bool, bool), GiftCodeError> {
    let mut candidate = player.clone();
    let mut wallet = Wallet {
        gold: candidate.gold,
        gems: candidate.gems,
        ruby: candidate.ruby,
        coupon: candidate.coupon,
        event: candidate.event_currency,
    };
    let mut receipts = Vec::with_capacity(rewards.len());
    let mut inventory_changed = false;
    let mut currency_changed = false;

    for reward in rewards {
        let quantity = i64::from(reward.quantity);
        let currency = match reward.template_id {
            -1 => Some((Currency::Gold, "vàng")),
            -2 => Some((Currency::Gems, "ngọc xanh")),
            -3 => Some((Currency::Ruby, "ngọc hồng")),
            _ => None,
        };
        if let Some((currency, name)) = currency {
            wallet.credit(currency, quantity).map_err(|error| {
                GiftCodeError::InvalidData(format!("cannot credit {name}: {error}"))
            })?;
            receipts.push(GiftCodeRewardReceipt {
                name: name.to_owned(),
                quantity,
            });
            currency_changed = true;
            continue;
        }

        let template_id = i16::try_from(reward.template_id).map_err(|_| {
            GiftCodeError::InvalidData(format!(
                "reward item id {} is outside the client range",
                reward.template_id
            ))
        })?;
        let template = catalog
            .items
            .get(&nro_domain::ItemTemplateId(template_id))
            .ok_or_else(|| {
                GiftCodeError::InvalidData(format!("reward item {template_id} does not exist"))
            })?;
        let max_stack = nro_domain::item_stack_limit(template.id);
        let mut opts = reward.options.clone();
        if opts.is_empty() {
            opts.push(nro_domain::ItemOption {
                option_id: 73,
                param: 0,
            });
        }
        EconomyService::deliver_item(
            &mut candidate,
            InventoryItem {
                template_id: template.id,
                quantity: reward.quantity,
                options: opts,
                created_at_ms: now_ms,
            },
            template.is_up_to_up,
            max_stack,
        )
        .map_err(|error| match error {
            nro_services::ServiceError::Economy(
                nro_domain::EconomyError::InventoryFull | nro_domain::EconomyError::StackLimit,
            ) => GiftCodeError::InventoryFull,
            _ => GiftCodeError::InvalidData(format!(
                "cannot deliver reward item {template_id}: {error}"
            )),
        })?;
        receipts.push(GiftCodeRewardReceipt {
            name: template.name.clone(),
            quantity,
        });
        inventory_changed = true;
    }

    candidate.gold = wallet.gold;
    candidate.gems = wallet.gems;
    candidate.ruby = wallet.ruby;
    candidate.coupon = wallet.coupon;
    candidate.event_currency = wallet.event;
    Ok((candidate, receipts, inventory_changed, currency_changed))
}

fn read_bounded_file(path: &Path) -> Result<String, GiftCodeError> {
    if nro_database::storage::enabled() {
        let body = nro_database::storage::read(path)?;
        if body.len() as u64 > MAX_GIFT_CODE_FILE_BYTES {
            return Err(GiftCodeError::InvalidData("Gift codes exceed 16 MB".into()));
        }
        return Ok(body);
    }
    let metadata = fs::metadata(path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            GiftCodeError::InvalidData("giftcode.json does not exist".to_owned())
        } else {
            GiftCodeError::Io(error)
        }
    })?;
    if metadata.len() > MAX_GIFT_CODE_FILE_BYTES {
        return Err(GiftCodeError::InvalidData(
            "giftcode.json exceeds 16 MB".to_owned(),
        ));
    }
    fs::read_to_string(path).map_err(GiftCodeError::Io)
}

fn parse_gift_code_collection(content: &str) -> Result<Vec<StoredGiftCode>, GiftCodeError> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut parser = JsonParser::new(content);
    parser.skip_whitespace();
    if parser.is_finished() {
        return Ok(Vec::new());
    }

    let values = if parser.peek() == Some(b'[') {
        let JsonValue::Array(values) = parser.parse_value(0)? else {
            unreachable!("array prefix must parse as an array");
        };
        parser.skip_whitespace();
        if !parser.is_finished() {
            return Err(GiftCodeError::InvalidData(
                "giftcode array contains trailing data".to_owned(),
            ));
        }
        values
    } else {
        let mut values = Vec::new();
        while !parser.is_finished() {
            values.push(parser.parse_value(0)?);
            parser.skip_whitespace();
        }
        values
    };

    values
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            let JsonValue::Object(document) = value else {
                return Err(GiftCodeError::InvalidData(format!(
                    "giftcode document {} is not an object",
                    index + 1
                )));
            };
            let definition = decode_gift_code(&document).map_err(|error| {
                GiftCodeError::InvalidData(format!("document {}: {error}", index + 1))
            })?;
            Ok(StoredGiftCode {
                definition,
                document,
            })
        })
        .collect()
}

fn validate_unique_gift_codes(documents: &[StoredGiftCode]) -> Result<(), GiftCodeError> {
    let mut ids = HashSet::with_capacity(documents.len());
    let mut codes = HashSet::with_capacity(documents.len());
    for stored in documents {
        if !ids.insert(stored.definition.id) {
            return Err(GiftCodeError::InvalidData(format!(
                "duplicate giftcode id {}",
                stored.definition.id
            )));
        }
        let code = normalize_code(&stored.definition.code).ok_or_else(|| {
            GiftCodeError::InvalidData(format!(
                "giftcode {} has an invalid code",
                stored.definition.id
            ))
        })?;
        if !codes.insert(code) {
            return Err(GiftCodeError::InvalidData(format!(
                "duplicate giftcode code {}",
                stored.definition.code
            )));
        }
    }
    Ok(())
}

fn decode_gift_code(object: &[(String, JsonValue)]) -> Result<GiftCodeDefinition, GiftCodeError> {
    let id = object_i32(object, "_id")?;
    let code = object_string(object, "code")?.to_owned();
    if normalize_code(&code).is_none() {
        return Err(GiftCodeError::InvalidData(
            "code must contain 1-40 ASCII letters, digits, '-' or '_'".to_owned(),
        ));
    }
    let count_left = object_i32(object, "count_left")?;
    if count_left < -1 {
        return Err(GiftCodeError::InvalidData(
            "count_left must be -1 or greater".to_owned(),
        ));
    }
    let created = object_string(object, "datecreate")?;
    let created_at_ms = parse_legacy_datetime_ms(created).ok_or_else(|| {
        GiftCodeError::InvalidData("datecreate must use YYYY-MM-DD HH:MM:SS".to_owned())
    })?;
    let expired = object_string(object, "expired")?;
    let expires_at_ms = parse_legacy_datetime_ms(expired).ok_or_else(|| {
        GiftCodeError::InvalidData("expired must use YYYY-MM-DD HH:MM:SS".to_owned())
    })?;
    if expires_at_ms <= created_at_ms {
        return Err(GiftCodeError::InvalidData(
            "expired must be later than datecreate".to_owned(),
        ));
    }
    let gift_type = object_i32(object, "type")?;
    if !matches!(gift_type, 0 | 1) {
        return Err(GiftCodeError::InvalidData("type must be 0 or 1".to_owned()));
    }
    let detail = object_value(object, "detail")?;
    let JsonValue::Array(detail) = detail else {
        return Err(GiftCodeError::InvalidData(
            "detail must be an array".to_owned(),
        ));
    };
    if detail.is_empty() || detail.len() > MAX_GIFT_CODE_REWARDS {
        return Err(GiftCodeError::InvalidData(format!(
            "detail must contain 1-{MAX_GIFT_CODE_REWARDS} rewards"
        )));
    }
    let rewards = detail
        .iter()
        .map(decode_reward)
        .collect::<Result<Vec<_>, _>>()?;
    let mut reward_ids = HashSet::with_capacity(rewards.len());
    if rewards
        .iter()
        .any(|reward| !reward_ids.insert(reward.template_id))
    {
        return Err(GiftCodeError::InvalidData(
            "detail contains duplicate reward temp_id values".to_owned(),
        ));
    }
    Ok(GiftCodeDefinition {
        id,
        code,
        count_left,
        expires_at_ms,
        member_only: gift_type == 1,
        rewards,
    })
}

fn decode_reward(value: &JsonValue) -> Result<GiftCodeReward, GiftCodeError> {
    let JsonValue::Object(object) = value else {
        return Err(GiftCodeError::InvalidData(
            "reward must be an object".to_owned(),
        ));
    };
    let template_id = object_i32(object, "temp_id")?;
    if template_id < -3 || template_id > i32::from(i16::MAX) {
        return Err(GiftCodeError::InvalidData(format!(
            "reward temp_id {template_id} is invalid"
        )));
    }
    let quantity = object_i64(object, "quantity")?;
    if quantity <= 0 {
        return Err(GiftCodeError::InvalidData(
            "reward quantity must be positive".to_owned(),
        ));
    }
    let options = match object_optional_value(object, "options")? {
        None | Some(JsonValue::Null) => Vec::new(),
        Some(JsonValue::Array(options)) => {
            if options.len() > MAX_GIFT_CODE_OPTIONS {
                return Err(GiftCodeError::InvalidData(format!(
                    "reward options exceed {MAX_GIFT_CODE_OPTIONS}"
                )));
            }
            options
                .iter()
                .map(|value| {
                    let JsonValue::Object(option) = value else {
                        return Err(GiftCodeError::InvalidData(
                            "reward option must be an object".to_owned(),
                        ));
                    };
                    Ok(ItemOption {
                        option_id: i16::try_from(object_i32(option, "id")?).map_err(|_| {
                            GiftCodeError::InvalidData("reward option id is outside i16".to_owned())
                        })?,
                        param: object_i32(option, "param")?,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        Some(_) => {
            return Err(GiftCodeError::InvalidData(
                "reward options must be an array".to_owned(),
            ));
        }
    };
    if !options.iter().all(equipment_star_param_within_limit) {
        return Err(GiftCodeError::InvalidData(format!(
            "equipment stars exceed {MAX_EQUIPMENT_STARS}"
        )));
    }
    Ok(GiftCodeReward {
        template_id,
        quantity,
        options,
    })
}

fn object_value<'a>(
    object: &'a [(String, JsonValue)],
    key: &str,
) -> Result<&'a JsonValue, GiftCodeError> {
    object_optional_value(object, key)?
        .ok_or_else(|| GiftCodeError::InvalidData(format!("missing field {key}")))
}

fn object_optional_value<'a>(
    object: &'a [(String, JsonValue)],
    key: &str,
) -> Result<Option<&'a JsonValue>, GiftCodeError> {
    let mut matches = object.iter().filter(|(name, _)| name == key);
    let value = matches.next().map(|(_, value)| value);
    if matches.next().is_some() {
        return Err(GiftCodeError::InvalidData(format!("duplicate field {key}")));
    }
    Ok(value)
}

fn object_string<'a>(
    object: &'a [(String, JsonValue)],
    key: &str,
) -> Result<&'a str, GiftCodeError> {
    match object_value(object, key)? {
        JsonValue::String(value) => Ok(value),
        _ => Err(GiftCodeError::InvalidData(format!(
            "field {key} must be a string"
        ))),
    }
}

fn object_i64(object: &[(String, JsonValue)], key: &str) -> Result<i64, GiftCodeError> {
    match object_value(object, key)? {
        JsonValue::Number(value) => value
            .parse()
            .map_err(|_| GiftCodeError::InvalidData(format!("field {key} must be an i64"))),
        _ => Err(GiftCodeError::InvalidData(format!(
            "field {key} must be a number"
        ))),
    }
}

fn object_i32(object: &[(String, JsonValue)], key: &str) -> Result<i32, GiftCodeError> {
    match object_value(object, key)? {
        JsonValue::Number(value) => value
            .parse()
            .map_err(|_| GiftCodeError::InvalidData(format!("field {key} must be an i32"))),
        _ => Err(GiftCodeError::InvalidData(format!(
            "field {key} must be a number"
        ))),
    }
}

fn set_object_number(
    object: &mut [(String, JsonValue)],
    key: &str,
    value: i32,
) -> Result<(), GiftCodeError> {
    let mut found = false;
    for (name, stored) in object {
        if name == key {
            if found {
                return Err(GiftCodeError::InvalidData(format!("duplicate field {key}")));
            }
            *stored = JsonValue::Number(value.to_string());
            found = true;
        }
    }
    if !found {
        return Err(GiftCodeError::InvalidData(format!("missing field {key}")));
    }
    Ok(())
}

fn write_gift_code_collection(
    path: &Path,
    documents: &[StoredGiftCode],
) -> Result<(), GiftCodeError> {
    let parent = path
        .parent()
        .ok_or_else(|| GiftCodeError::InvalidData("giftcode path has no parent".to_owned()))?;
    recover_gift_code_replacement(path)?;
    let temporary = parent.join(GIFT_CODE_REPLACEMENT_TEMPORARY);
    let backup = parent.join(GIFT_CODE_REPLACEMENT_BACKUP);
    let marker = parent.join(GIFT_CODE_REPLACEMENT_MARKER);
    let mut output = String::new();
    for stored in documents {
        write_json_value(&JsonValue::Object(stored.document.clone()), &mut output);
        output.push('\n');
    }

    if nro_database::storage::enabled() {
        return nro_database::storage::write(path, &output).map_err(GiftCodeError::Io);
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let write_result = file
        .write_all(output.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(GiftCodeError::Io(error));
    }
    durable_copy(path, &backup)?;
    write_marker(&marker)?;
    sync_directory(parent)?;
    if let Err(error) = replace_file(&temporary, path)
        .and_then(|()| sync_file(path))
        .and_then(|()| sync_directory(parent))
    {
        let rollback = recover_gift_code_replacement(path);
        return match rollback {
            Ok(()) => Err(GiftCodeError::Io(error)),
            Err(rollback) => Err(GiftCodeError::InvalidData(format!(
                "giftcode replacement failed: {error}; rollback failed: {rollback}"
            ))),
        };
    }
    if let Err(error) = remove_file_if_exists(&marker) {
        let rollback = recover_gift_code_replacement(path);
        return match rollback {
            Ok(()) => Err(error),
            Err(rollback) => Err(GiftCodeError::InvalidData(format!(
                "giftcode commit marker could not be removed: {error}; rollback failed: {rollback}"
            ))),
        };
    }
    // Once the marker is gone the replacement is committed; leftover backup
    // cleanup is recoverable and must not turn a successful claim into a retry.
    let _ = remove_file_if_exists(&backup);
    let _ = sync_directory(parent);
    Ok(())
}

fn recover_gift_code_replacement(path: &Path) -> Result<(), GiftCodeError> {
    if nro_database::storage::enabled() {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| GiftCodeError::InvalidData("giftcode path has no parent".to_owned()))?;
    let temporary = parent.join(GIFT_CODE_REPLACEMENT_TEMPORARY);
    let backup = parent.join(GIFT_CODE_REPLACEMENT_BACKUP);
    let marker = parent.join(GIFT_CODE_REPLACEMENT_MARKER);
    if marker.try_exists()? {
        if !backup.try_exists()? {
            return Err(GiftCodeError::InvalidData(
                "giftcode replacement marker exists without a backup".to_owned(),
            ));
        }
        remove_file_if_exists(path)?;
        fs::rename(&backup, path)?;
        sync_file(path)?;
        remove_file_if_exists(&temporary)?;
        remove_file_if_exists(&marker)?;
        sync_directory(parent)?;
        return Ok(());
    }

    if !path.try_exists()? && backup.try_exists()? {
        fs::rename(&backup, path)?;
        sync_file(path)?;
    } else {
        remove_file_if_exists(&backup)?;
    }
    remove_file_if_exists(&temporary)?;
    sync_directory(parent)?;
    Ok(())
}

fn durable_copy(source: &Path, destination: &Path) -> Result<(), GiftCodeError> {
    remove_file_if_exists(destination)?;
    fs::copy(source, destination)?;
    sync_file(destination)?;
    Ok(())
}

fn write_marker(path: &Path) -> Result<(), GiftCodeError> {
    let mut marker = OpenOptions::new().write(true).create_new(true).open(path)?;
    marker.write_all(b"prepared\n")?;
    marker.sync_all()?;
    Ok(())
}

fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        replace_file_windows(source, destination)
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(source, destination)
    }
}

#[cfg(target_os = "windows")]
fn replace_file_windows(source: &Path, destination: &Path) -> io::Result<()> {
    clear_readonly_file(destination)?;
    let mut last_error = None;
    for attempt in 0..8 {
        match remove_file_if_exists_io(destination) {
            Ok(()) => match fs::rename(source, destination) {
                Ok(()) => return Ok(()),
                Err(error) => last_error = Some(error),
            },
            Err(delete_error) if delete_error.kind() == io::ErrorKind::PermissionDenied => {
                match overwrite_file(source, destination) {
                    Ok(()) => return Ok(()),
                    Err(overwrite_error) => {
                        last_error = Some(io::Error::new(
                            overwrite_error.kind(),
                            format!(
                                "cannot delete destination ({delete_error}); in-place overwrite also failed ({overwrite_error})"
                            ),
                        ));
                    }
                }
            }
            Err(error) => return Err(error),
        }
        if attempt < 7 {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("Windows file replacement failed")))
}

#[cfg(target_os = "windows")]
fn clear_readonly_file(path: &Path) -> io::Result<()> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut permissions = metadata.permissions();
    if permissions.readonly() {
        // On Windows this only clears FILE_ATTRIBUTE_READONLY; Unix mode bits are unaffected.
        let readonly = false;
        permissions.set_readonly(readonly);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn overwrite_file(source: &Path, destination: &Path) -> io::Result<()> {
    clear_readonly_file(destination)?;
    let mut source_file = File::open(source)?;
    let mut destination_file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(destination)?;
    io::copy(&mut source_file, &mut destination_file)?;
    destination_file.sync_all()?;
    drop(destination_file);
    remove_file_if_exists_io(source)?;
    sync_file(destination)
}

fn sync_file(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    #[cfg(not(target_os = "windows"))]
    let file = File::open(path)?;
    file.sync_all()
}

fn remove_file_if_exists(path: &Path) -> Result<(), GiftCodeError> {
    remove_file_if_exists_io(path).map_err(GiftCodeError::Io)
}

fn remove_file_if_exists_io(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn write_json_value(value: &JsonValue, output: &mut String) {
    match value {
        JsonValue::Null => output.push_str("null"),
        JsonValue::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        JsonValue::Number(value) => output.push_str(value),
        JsonValue::String(value) => write_json_string(value, output),
        JsonValue::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_json_value(value, output);
            }
            output.push(']');
        }
        JsonValue::Object(fields) => {
            output.push('{');
            for (index, (name, value)) in fields.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_json_string(name, output);
                output.push(':');
                write_json_value(value, output);
            }
            output.push('}');
        }
    }
}

fn write_json_string(value: &str, output: &mut String) {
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
            character if character <= '\u{001f}' => {
                write!(output, "\\u{:04x}", u32::from(character))
                    .expect("writing JSON to String cannot fail");
            }
            character => output.push(character),
        }
    }
    output.push('"');
}

fn normalize_code(code: &str) -> Option<String> {
    let code = code.trim();
    (!code.is_empty()
        && code.len() <= 40
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
    .then(|| code.to_ascii_uppercase())
}

fn resolve_mongodb_directory(data_directory: &Path) -> PathBuf {
    let nested = data_directory.join("mongodb");
    if nested.is_dir() || nested.join("giftcode.json").is_file() {
        nested
    } else {
        data_directory.to_path_buf()
    }
}

fn parse_legacy_datetime_ms(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.len() < 19 || !value.is_ascii() {
        return None;
    }
    let main = &value[..19];
    let bytes = main.as_bytes();
    let suffix = &value[19..];
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(b' ' | b'T'))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
        || (!suffix.is_empty()
            && (!suffix.starts_with('.')
                || suffix.len() == 1
                || !suffix[1..].bytes().all(|byte| byte.is_ascii_digit())))
    {
        return None;
    }
    let year = main[0..4].parse::<i64>().ok()?;
    let month = main[5..7].parse::<u32>().ok()?;
    let day = main[8..10].parse::<u32>().ok()?;
    let hour = main[11..13].parse::<u32>().ok()?;
    let minute = main[14..16].parse::<u32>().ok()?;
    let second = main[17..19].parse::<u32>().ok()?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let seconds = days_from_civil(year, month, day)
        .checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3_600)?
        .checked_add(i64::from(minute) * 60)?
        .checked_add(i64::from(second))?
        .checked_sub(LEGACY_TIMEZONE_OFFSET_SECONDS)?;
    u64::try_from(seconds).ok()?.checked_mul(1_000)
}

const fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let adjusted_year = year - if month <= 2 { 1 } else { 0 };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = i64::from(month) + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(not(target_os = "windows"))]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(target_os = "windows")]
fn sync_directory(path: &Path) -> io::Result<()> {
    fs::metadata(path).map(|_| ())
}

#[cfg(test)]
fn unix_time_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos())
}

struct JsonParser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    position: usize,
}

impl<'a> JsonParser<'a> {
    const fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            position: 0,
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, GiftCodeError> {
        if depth > MAX_JSON_DEPTH {
            return Err(self.invalid("JSON nesting is too deep"));
        }
        self.skip_whitespace();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonValue::Number),
            Some(_) => Err(self.invalid("invalid JSON value")),
            None => Err(self.invalid("missing JSON value")),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, GiftCodeError> {
        self.expect(b'{', "missing '{'")?;
        self.skip_whitespace();
        let mut fields = Vec::new();
        if self.consume(b'}') {
            return Ok(JsonValue::Object(fields));
        }
        loop {
            self.skip_whitespace();
            let name = self.parse_string()?;
            if fields.iter().any(|(existing, _)| existing == &name) {
                return Err(self.invalid(&format!("duplicate JSON field {name}")));
            }
            self.skip_whitespace();
            self.expect(b':', "missing ':' after field name")?;
            let value = self.parse_value(depth)?;
            fields.push((name, value));
            self.skip_whitespace();
            if self.consume(b'}') {
                return Ok(JsonValue::Object(fields));
            }
            self.expect(b',', "missing ',' between object fields")?;
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, GiftCodeError> {
        self.expect(b'[', "missing '['")?;
        self.skip_whitespace();
        let mut values = Vec::new();
        if self.consume(b']') {
            return Ok(JsonValue::Array(values));
        }
        loop {
            values.push(self.parse_value(depth)?);
            self.skip_whitespace();
            if self.consume(b']') {
                return Ok(JsonValue::Array(values));
            }
            self.expect(b',', "missing ',' between array values")?;
        }
    }

    fn parse_string(&mut self) -> Result<String, GiftCodeError> {
        self.expect(b'"', "JSON string must start with a quote")?;
        let mut output = String::new();
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.position += 1;
                    return Ok(output);
                }
                b'\\' => {
                    self.position += 1;
                    let escape = self
                        .peek()
                        .ok_or_else(|| self.invalid("truncated string escape"))?;
                    self.position += 1;
                    match escape {
                        b'"' => output.push('"'),
                        b'\\' => output.push('\\'),
                        b'/' => output.push('/'),
                        b'b' => output.push('\u{0008}'),
                        b'f' => output.push('\u{000c}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'u' => output.push(self.parse_unicode_escape()?),
                        _ => return Err(self.invalid("invalid string escape")),
                    }
                }
                0x00..=0x1f => return Err(self.invalid("control character in JSON string")),
                _ => {
                    let character = self.source[self.position..]
                        .chars()
                        .next()
                        .ok_or_else(|| self.invalid("invalid UTF-8"))?;
                    output.push(character);
                    self.position += character.len_utf8();
                }
            }
        }
        Err(self.invalid("unterminated JSON string"))
    }

    fn parse_unicode_escape(&mut self) -> Result<char, GiftCodeError> {
        let first = self.read_hex_quad()?;
        if (0xd800..=0xdbff).contains(&first) {
            if self.peek() != Some(b'\\') || self.bytes.get(self.position + 1) != Some(&b'u') {
                return Err(self.invalid("incomplete Unicode surrogate pair"));
            }
            self.position += 2;
            let second = self.read_hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err(self.invalid("invalid Unicode surrogate pair"));
            }
            let codepoint =
                0x1_0000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00);
            char::from_u32(codepoint).ok_or_else(|| self.invalid("invalid Unicode code point"))
        } else if (0xdc00..=0xdfff).contains(&first) {
            Err(self.invalid("invalid Unicode surrogate pair"))
        } else {
            char::from_u32(u32::from(first))
                .ok_or_else(|| self.invalid("invalid Unicode code point"))
        }
    }

    fn read_hex_quad(&mut self) -> Result<u16, GiftCodeError> {
        if self.position + 4 > self.bytes.len() {
            return Err(self.invalid("truncated Unicode escape"));
        }
        let mut value = 0_u16;
        for _ in 0..4 {
            let digit = hex_value(self.bytes[self.position])
                .ok_or_else(|| self.invalid("invalid Unicode escape"))?;
            value = value * 16 + u16::from(digit);
            self.position += 1;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<String, GiftCodeError> {
        let start = self.position;
        self.consume(b'-');
        match self.peek() {
            Some(b'0') => {
                self.position += 1;
                if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    return Err(self.invalid("JSON number has a leading zero"));
                }
            }
            Some(b'1'..=b'9') => {
                self.position += 1;
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.position += 1;
                }
            }
            _ => return Err(self.invalid("invalid JSON number")),
        }
        if self.consume(b'.') {
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(self.invalid("invalid JSON fraction"));
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.position += 1;
            }
        }
        if self.peek().is_some_and(|byte| matches!(byte, b'e' | b'E')) {
            self.position += 1;
            if self.peek().is_some_and(|byte| matches!(byte, b'+' | b'-')) {
                self.position += 1;
            }
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(self.invalid("invalid JSON exponent"));
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.position += 1;
            }
        }
        Ok(self.source[start..self.position].to_owned())
    }

    fn parse_literal(
        &mut self,
        literal: &[u8],
        value: JsonValue,
    ) -> Result<JsonValue, GiftCodeError> {
        if self.bytes.get(self.position..self.position + literal.len()) == Some(literal) {
            self.position += literal.len();
            Ok(value)
        } else {
            Err(self.invalid("invalid JSON literal"))
        }
    }

    fn skip_whitespace(&mut self) {
        while self
            .peek()
            .is_some_and(|byte| matches!(byte, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.position += 1;
        }
    }

    fn expect(&mut self, expected: u8, message: &str) -> Result<(), GiftCodeError> {
        if self.consume(expected) {
            Ok(())
        } else {
            Err(self.invalid(message))
        }
    }

    fn consume(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    const fn is_finished(&self) -> bool {
        self.position == self.bytes.len()
    }

    fn invalid(&self, reason: &str) -> GiftCodeError {
        GiftCodeError::InvalidData(format!(
            "JSON error at byte {}: {reason}",
            self.position + 1
        ))
    }
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn recover_pending_gift_code_claims(
    data_directory: &Path,
    repo: Option<&nro_persistence::GameRepository>,
) -> Result<(), GiftCodeError> {
    if nro_database::storage::enabled() {
        return Ok(());
    }
    let mongodb_directory = resolve_mongodb_directory(data_directory);
    let marker_path = mongodb_directory.join(".nro-giftcode-claim.tx");
    if !marker_path.is_file() {
        return Ok(());
    }

    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(mongodb_directory.join(ADMIN_MUTATION_LOCK))
        .map_err(GiftCodeError::Io)?;
    match lock_file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(GiftCodeError::Busy),
        Err(TryLockError::Error(error)) => return Err(GiftCodeError::Io(error)),
    }

    let content = fs::read_to_string(&marker_path).map_err(GiftCodeError::Io)?;
    let mut lines = content.lines();
    let Some(player_id_str) = lines.next() else {
        return Err(GiftCodeError::InvalidData("Empty claim marker".to_owned()));
    };
    let Some(code_str) = lines.next() else {
        return Err(GiftCodeError::InvalidData(
            "Missing gift code in claim marker".to_owned(),
        ));
    };
    let player_id = player_id_str.trim().parse::<i64>().map_err(|e| {
        GiftCodeError::InvalidData(format!("Invalid player ID in claim marker: {e}"))
    })?;
    let normalized = normalize_code(code_str).ok_or_else(|| {
        GiftCodeError::InvalidData("Empty normalized gift code in claim marker".to_owned())
    })?;

    let mut player_has_code = false;
    if let Some(repo) = repo {
        let player =
            nro_persistence::PlayerRepository::load_by_id(repo, nro_domain::PlayerId(player_id))
                .map_err(|e| {
                    GiftCodeError::InvalidData(format!(
                        "Repository read error during recovery: {e}"
                    ))
                })?;
        if let Some(p) = player {
            if p.used_gift_codes
                .iter()
                .any(|c| normalize_code(c).as_deref() == Some(normalized.as_str()))
            {
                player_has_code = true;
            }
        }
    }

    if player_has_code {
        fs::remove_file(&marker_path).map_err(GiftCodeError::Io)?;
        return Ok(());
    }

    let path = mongodb_directory.join("giftcode.json");
    if !path.is_file() {
        return Err(GiftCodeError::NotFound);
    }
    let content = read_bounded_file(&path)?;
    let mut docs = parse_gift_code_collection(&content)?;
    let stored = docs
        .iter_mut()
        .find(|d| normalize_code(&d.definition.code).as_deref() == Some(normalized.as_str()))
        .ok_or(GiftCodeError::NotFound)?;
    stored.definition.count_left = stored.definition.count_left.saturating_add(1);
    set_object_number(
        &mut stored.document,
        "count_left",
        stored.definition.count_left,
    )?;
    write_gift_code_collection(&path, &docs)?;

    fs::remove_file(&marker_path).map_err(GiftCodeError::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{
        AccountId, CharmState, EventPointState, Gender, IntrinsicState, ItemTemplateId,
        ItemTimeState, MagicTreeState, MainTaskProgress, MapId, PlayerId, Position, ZoneId,
    };

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "nro-giftcode-{name}-{}-{}",
                std::process::id(),
                unix_time_nanos()
            ));
            fs::create_dir_all(path.join("mongodb")).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn player() -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(45),
            account_id: AccountId(691),
            clan_id: None,
            name: "GokuBro".to_owned(),
            gender: Gender::Earth,
            head: 0,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: nro_domain::FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position { x: 100, y: 100 },
            hp: 100,
            max_hp: 100,
            mp: 100,
            max_mp: 100,
            limit_power: 0,
            power: 2_000,
            potential: 2_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            activity_points: 0,
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event_currency: 0,
            event_points: EventPointState::default(),
            black_ball_rewards: nro_domain::BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            inventory: Vec::new(),
            inventory_capacity: 20,
            inventory_slot_created_at_ms: vec![0; 20],
            box_items: Vec::new(),
            box_capacity: 20,
            box_slot_created_at_ms: vec![0; 20],
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        }
    }

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            ItemTemplateId(457),
            ItemTemplate {
                id: ItemTemplateId(457),
                name: "Thỏi vàng".to_owned(),
                item_type: 7,
                gender: 3,
                description: String::new(),
                level: 0,
                power_required: 0,
                icon_id: 0,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
        catalog
    }

    fn write_codes(directory: &Path, count_left: i32, item_quantity: i32) {
        fs::write(
            directory.join("mongodb/giftcode.json"),
            format!(
                r#"{{"_id":1,"code":"LIVE2026","count_left":{count_left},"detail":[{{"temp_id":-1,"quantity":500000000,"options":[]}},{{"temp_id":457,"quantity":{item_quantity},"options":[{{"id":30,"param":1}}]}}],"datecreate":"2026-08-23 00:00:00","expired":"2099-12-31 23:59:59","type":0}}
"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn gift_code_item_stack_limit_accepts_9999_without_fragmenting_the_bag() {
        let mut catalog = catalog();
        let mut template = catalog.items[&ItemTemplateId(457)].clone();
        template.id = ItemTemplateId(194);
        catalog.items.insert(template.id, template);
        let mut player = player();
        player.inventory.clear();
        player.inventory_capacity = 1;
        player.inventory_slot_created_at_ms = vec![0];
        let mut reward = GiftCodeReward {
            template_id: 194,
            quantity: 9_999,
            options: Vec::new(),
        };
        let (received, _, _, _) = apply_rewards(&catalog, &player, &[reward.clone()], 100).unwrap();
        assert_eq!(received.inventory.len(), 1);
        assert_eq!(received.inventory[0].quantity, 9_999);
        reward.quantity = 10_000;
        assert!(matches!(
            apply_rewards(&catalog, &player, &[reward], 100),
            Err(GiftCodeError::InventoryFull)
        ));
        assert!(player.inventory.is_empty());
    }

    #[test]
    fn validates_admin_giftcode_documents() {
        let valid = r#"{"_id":1,"code":"OK_2026","count_left":10,"detail":[{"temp_id":457,"quantity":1,"options":[]}],"datecreate":"2026-01-01 00:00:00","expired":"2099-01-01 00:00:00","type":0}"#;
        assert!(validate_gift_code_document(valid).is_ok());
        assert!(
            validate_gift_code_document(&valid.replace("\"quantity\":1", "\"quantity\":0"))
                .is_err()
        );
        assert!(validate_gift_code_collection(&format!("{valid}\n{valid}\n")).is_err());
        assert!(validate_gift_code_document(&valid.replace("2099", "20é9")).is_err());
    }

    #[test]
    fn claim_is_persisted_and_same_player_cannot_reuse_code() {
        let directory = TestDirectory::new("claim");
        write_codes(&directory.0, 2, 3);
        let claim =
            claim_gift_code(&directory.0, &catalog(), &player(), " live2026 ", true, 0).unwrap();
        assert_eq!(claim.player.gold, 500_000_000);
        assert_eq!(claim.player.inventory[0].template_id, ItemTemplateId(457));
        assert_eq!(claim.player.inventory[0].quantity, 3);
        assert_eq!(claim.player.used_gift_codes, ["LIVE2026"]);
        assert!(claim.inventory_changed);
        assert!(claim.currency_changed);
        let persisted = fs::read_to_string(directory.0.join("mongodb/giftcode.json")).unwrap();
        assert!(persisted.contains(r#""count_left":1"#));

        assert!(matches!(
            claim_gift_code(&directory.0, &catalog(), &claim.player, "LIVE2026", true, 0),
            Err(GiftCodeError::AlreadyUsed)
        ));
    }

    #[test]
    fn every_claim_reads_the_latest_admin_data() {
        let directory = TestDirectory::new("hot-reload");
        write_codes(&directory.0, 2, 1);
        let first =
            claim_gift_code(&directory.0, &catalog(), &player(), "LIVE2026", true, 0).unwrap();
        assert_eq!(first.player.inventory[0].quantity, 1);

        write_codes(&directory.0, 7, 9);
        let mut another = player();
        another.id = PlayerId(46);
        another.account_id = AccountId(692);
        let second =
            claim_gift_code(&directory.0, &catalog(), &another, "LIVE2026", true, 0).unwrap();
        assert_eq!(second.player.inventory[0].quantity, 9);
        let persisted = fs::read_to_string(directory.0.join("mongodb/giftcode.json")).unwrap();
        assert!(persisted.contains(r#""count_left":6"#));
    }

    #[test]
    fn member_only_and_expired_codes_fail_without_decrementing() {
        let directory = TestDirectory::new("guards");
        let path = directory.0.join("mongodb/giftcode.json");
        fs::write(
            &path,
            r#"{"_id":1,"code":"VIP","count_left":2,"detail":[{"temp_id":-2,"quantity":5,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2099-01-01 00:00:00","type":1}
{"_id":2,"code":"OLD","count_left":2,"detail":[{"temp_id":-2,"quantity":5,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2020-01-02 00:00:00","type":0}
"#,
        )
        .unwrap();
        let res = claim_gift_code(&directory.0, &catalog(), &player(), "VIP", false, 0);
        assert!(matches!(res, Err(GiftCodeError::MemberRequired)));
        assert!(matches!(
            claim_gift_code(&directory.0, &catalog(), &player(), "OLD", true, u64::MAX),
            Err(GiftCodeError::Expired)
        ));
        let persisted = fs::read_to_string(path).unwrap();
        assert_eq!(persisted.matches(r#""count_left":2"#).count(), 2);
    }

    #[test]
    fn gift_code_claim_rollback_restores_count_left() {
        let directory = TestDirectory::new("rollback");
        write_codes(&directory.0, 5, 1);
        let mut claim =
            prepare_gift_code_claim(&directory.0, &catalog(), &player(), "LIVE2026", true, 0)
                .unwrap();
        assert!(claim.commit_claim().is_ok());
        let intermediate = fs::read_to_string(directory.0.join("mongodb/giftcode.json")).unwrap();
        assert!(intermediate.contains(r#""count_left":4"#));

        // Simulate player save failure and trigger rollback
        assert!(claim.rollback_claim().is_ok());
        let restored = fs::read_to_string(directory.0.join("mongodb/giftcode.json")).unwrap();
        assert!(restored.contains(r#""count_left":5"#));
    }

    #[test]
    fn test_gift_code_contended_last_claim_at_most_one_succeeds() {
        let directory = TestDirectory::new("contended");
        write_codes(&directory.0, 1, 1);

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let mut handles = Vec::new();

        for i in 0..4 {
            let dir = directory.0.clone();
            let b = std::sync::Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                let mut p = player();
                p.id = PlayerId(100 + i);
                p.account_id = AccountId(200 + i);
                b.wait();
                claim_gift_code(&dir, &catalog(), &p, "LIVE2026", true, 0)
            }));
        }

        let mut success_count = 0;
        let mut failure_count = 0;
        for h in handles {
            match h.join().unwrap() {
                Ok(_) => success_count += 1,
                Err(GiftCodeError::Exhausted | GiftCodeError::Busy) => failure_count += 1,
                Err(other) => panic!("unexpected error: {:?}", other),
            }
        }

        assert_eq!(
            success_count, 1,
            "exactly one claimant must succeed on code with 1 use left"
        );
        assert_eq!(failure_count, 3, "other claimants must be rejected");

        let content = fs::read_to_string(directory.0.join("mongodb/giftcode.json")).unwrap();
        assert!(content.contains(r#""count_left":0"#));
    }

    #[test]
    fn test_gift_code_rollback_does_not_clobber_concurrent_admin_edits() {
        let directory = TestDirectory::new("targeted-rollback");
        write_codes(&directory.0, 1, 1);

        let mut claim =
            prepare_gift_code_claim(&directory.0, &catalog(), &player(), "LIVE2026", true, 0)
                .unwrap();
        assert!(claim.commit_claim().is_ok());

        // Concurrent admin edit: Admin adds a new gift code NEW2026 to the file
        let path = directory.0.join("mongodb/giftcode.json");
        let content = fs::read_to_string(&path).unwrap();
        let mut docs = parse_gift_code_collection(&content).unwrap();
        let extra_docs = parse_gift_code_collection(r#"{"_id":999,"code":"NEW2026","count_left":50,"detail":[{"temp_id":457,"quantity":1,"options":[]}],"datecreate":"2026-01-01 00:00:00","expired":"2099-01-01 00:00:00","type":0}"#).unwrap();
        docs.extend(extra_docs);
        write_gift_code_collection(&path, &docs).unwrap();

        // Rollback claim on CODE1
        assert!(claim.rollback_claim().is_ok());

        // Verify: CODE1 count is restored to 1, AND NEW2026 is still present with count 50!
        let reloaded_content = fs::read_to_string(&path).unwrap();
        let reloaded_docs = parse_gift_code_collection(&reloaded_content).unwrap();

        let live_code = reloaded_docs
            .iter()
            .find(|d| d.definition.code == "LIVE2026")
            .unwrap();
        assert_eq!(
            live_code.definition.count_left, 1,
            "CODE1 count must be restored"
        );

        let admin_code = reloaded_docs
            .iter()
            .find(|d| d.definition.code == "NEW2026")
            .unwrap();
        assert_eq!(
            admin_code.definition.count_left, 50,
            "concurrent admin code must not be wiped out by rollback"
        );
    }

    #[test]
    fn gift_claim_must_fail_if_recovery_marker_cannot_be_written() {
        let directory = TestDirectory::new("gift-marker");
        let storage = directory.0.join("mongodb");
        fs::write(storage.join("giftcode.json"), r#"{"_id":1,"code":"AUDIT2026","count_left":2,"detail":[{"temp_id":-1,"quantity":100,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2099-12-31 23:59:59","type":0}"#).unwrap();
        let mut claim =
            prepare_gift_code_claim(&directory.0, &catalog(), &player(), "AUDIT2026", true, 0)
                .unwrap();
        fs::create_dir(storage.join(".nro-giftcode-claim.tx")).unwrap();
        let result = claim.commit_claim();
        let persisted = fs::read_to_string(storage.join("giftcode.json")).unwrap();
        assert!(
            result.is_err(),
            "claim reports success without a recovery marker; stored counter: {persisted}"
        );
        assert!(
            persisted.contains(r#""count_left":2"#),
            "counter must not be decremented when marker write fails"
        );
    }

    #[test]
    fn gift_recovery_must_keep_marker_when_counter_cannot_be_recovered() {
        let directory = TestDirectory::new("gift-recovery");
        let storage = directory.0.join("mongodb");
        fs::write(storage.join("giftcode.json"), "invalid JSON").unwrap();
        let marker = storage.join(".nro-giftcode-claim.tx");
        fs::write(
            &marker,
            format!(
                "{}
AUDIT2026
",
                player().id.0
            ),
        )
        .unwrap();
        let result = recover_pending_gift_code_claims(&directory.0, None);
        assert!(
            result.is_err() && marker.is_file(),
            "failed recovery is reported as success and the recovery marker is removed"
        );
    }

    #[test]
    fn gift_recovery_cleans_marker_without_refunding_if_player_already_has_code() {
        use nro_persistence::PlayerRepository;
        let directory = TestDirectory::new("gift-already-claimed");
        let storage = directory.0.join("mongodb");
        fs::write(storage.join("giftcode.json"), r#"{"_id":1,"code":"AUDIT2026","count_left":1,"detail":[{"temp_id":-1,"quantity":100,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2099-12-31 23:59:59","type":0}"#).unwrap();

        let mem_repo = std::sync::Arc::new(nro_persistence::MemoryGameRepository::new());
        let game_repo = nro_persistence::GameRepository::Memory(mem_repo);
        let p = player();
        let _ = game_repo
            .create(&nro_persistence::NewPlayer {
                account_id: p.account_id,
                name: p.name.clone(),
                gender: p.gender,
                head: p.head,
            })
            .unwrap();
        let mut live = game_repo.load_by_account(p.account_id).unwrap().unwrap();
        live.used_gift_codes.push("audit2026".to_owned());
        let _ = game_repo.save(&live, live.version).unwrap();

        let marker = storage.join(".nro-giftcode-claim.tx");
        fs::write(
            &marker,
            format!(
                "{}
AUDIT2026
",
                live.id.0
            ),
        )
        .unwrap();

        let result = recover_pending_gift_code_claims(&directory.0, Some(&game_repo));
        assert!(
            result.is_ok(),
            "recovery must succeed when player already has code"
        );
        assert!(!marker.exists(), "marker must be cleaned up");

        let persisted = fs::read_to_string(storage.join("giftcode.json")).unwrap();
        assert!(
            persisted.contains(r#""count_left":1"#),
            "counter must not be refunded if player already got code"
        );
    }

    #[test]
    fn gift_recovery_refunds_counter_when_player_did_not_receive_code() {
        use nro_persistence::PlayerRepository;
        let directory = TestDirectory::new("gift-refund");
        let storage = directory.0.join("mongodb");
        fs::write(storage.join("giftcode.json"), r#"{"_id":1,"code":"AUDIT2026","count_left":1,"detail":[{"temp_id":-1,"quantity":100,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2099-12-31 23:59:59","type":0}"#).unwrap();

        let mem_repo = std::sync::Arc::new(nro_persistence::MemoryGameRepository::new());
        let game_repo = nro_persistence::GameRepository::Memory(mem_repo);
        let p = player();
        let created_id = game_repo
            .create(&nro_persistence::NewPlayer {
                account_id: p.account_id,
                name: p.name.clone(),
                gender: p.gender,
                head: p.head,
            })
            .unwrap();

        let marker = storage.join(".nro-giftcode-claim.tx");
        fs::write(
            &marker,
            format!(
                "{}
AUDIT2026
",
                created_id.0
            ),
        )
        .unwrap();

        let result = recover_pending_gift_code_claims(&directory.0, Some(&game_repo));
        assert!(result.is_ok(), "recovery must succeed");
        assert!(!marker.exists(), "marker must be cleaned up");

        let persisted = fs::read_to_string(storage.join("giftcode.json")).unwrap();
        assert!(
            persisted.contains(r#""count_left":2"#),
            "counter must be refunded by 1"
        );

        let result2 = recover_pending_gift_code_claims(&directory.0, Some(&game_repo));
        assert!(result2.is_ok());
        let persisted2 = fs::read_to_string(storage.join("giftcode.json")).unwrap();
        assert!(
            persisted2.contains(r#""count_left":2"#),
            "counter must not double refund"
        );
    }

    #[test]
    fn gift_code_with_custom_costume_options_validates_and_delivers_all_stats() {
        let directory = TestDirectory::new("gift-custom-opts");
        let storage = directory.0.join("mongodb");
        let doc = r#"{"_id":99,"code":"CTVIP2026","count_left":10,"detail":[{"temp_id":1228,"quantity":1,"options":[{"id":50,"param":30},{"id":77,"param":30},{"id":103,"param":30},{"id":95,"param":15},{"id":96,"param":15},{"id":14,"param":10},{"id":93,"param":7}]}],"datecreate":"2026-01-01 00:00:00","expired":"2099-12-31 23:59:59","type":0}"#;
        validate_gift_code_document(doc).expect("custom option giftcode document must validate");
        fs::write(storage.join("giftcode.json"), format!("{doc}\n")).unwrap();

        let mut catalog = catalog();
        let mut costume = catalog.items[&ItemTemplateId(457)].clone();
        costume.id = ItemTemplateId(1228);
        costume.name = "Cải trang Siêu VIP".to_owned();
        costume.item_type = 5;
        costume.is_up_to_up = false;
        catalog.items.insert(costume.id, costume);

        let claim = claim_gift_code(
            &directory.0,
            &catalog,
            &player(),
            "CTVIP2026",
            false,
            1_767_225_600_000,
        )
        .expect("claim with custom costume options must succeed");

        assert_eq!(claim.player.inventory.len(), 1);
        let item = &claim.player.inventory[0];
        assert_eq!(item.template_id, ItemTemplateId(1228));
        assert_eq!(item.quantity, 1);
        assert_eq!(
            item.options,
            vec![
                ItemOption { option_id: 50, param: 30 },
                ItemOption { option_id: 77, param: 30 },
                ItemOption { option_id: 103, param: 30 },
                ItemOption { option_id: 95, param: 15 },
                ItemOption { option_id: 96, param: 15 },
                ItemOption { option_id: 14, param: 10 },
                ItemOption { option_id: 93, param: 7 },
            ]
        );
    }
}
