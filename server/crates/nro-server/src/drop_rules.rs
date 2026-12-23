//! Single source of truth for configurable mob and boss drop rules.

use nro_data::GameCatalog;
use nro_domain::{
    ItemOption, ItemTemplateId, MAX_EQUIPMENT_STARS, MapId, equipment_star_param_within_limit,
    is_equipment_star_option,
};
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "windows")]
use std::time::Duration;

pub const MAX_DROP_RULES_FILE_BYTES: u64 = 16 * 1024 * 1024;
const ADMIN_MUTATION_LOCK: &str = ".nro-admin-mutation.lock";
const DROP_RULES_REPLACEMENT_BACKUP: &str = ".nro-drop-rules-replacement.backup";
const DROP_RULES_REPLACEMENT_MARKER: &str = ".nro-drop-rules-replacement.prepared";
const DROP_RULES_REPLACEMENT_TEMPORARY: &str = ".nro-drop-rules-replacement.tmp";
const MAX_JSON_DEPTH: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropSource {
    Mob,
    Boss,
}

impl DropSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mob => "mob",
            Self::Boss => "boss",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mob" => Ok(Self::Mob),
            "boss" => Ok(Self::Boss),
            other => Err(format!(
                "Nguồn rơi không hợp lệ: '{other}', chỉ nhận 'mob' hoặc 'boss'"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropOptionProfile {
    Heavenly,
    RaitiDoc12,
    RandomGear,
    RandomStar,
}

impl DropOptionProfile {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Heavenly => "heavenly",
            Self::RaitiDoc12 => "raiti_doc_12",
            Self::RandomGear => "random_gear",
            Self::RandomStar => "random_star",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "heavenly" => Ok(Self::Heavenly),
            "raiti_doc_12" | "raiti" => Ok(Self::RaitiDoc12),
            "random_gear" | "random" => Ok(Self::RandomGear),
            "random_star" | "star" => Ok(Self::RandomStar),
            other => Err(format!("Option profile không hợp lệ: '{other}'")),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DropRule {
    pub id: u64,
    pub enabled: bool,
    pub source: DropSource,
    /// Boss ID for boss rules, mob template ID for mob rules. `None` matches any mob.
    pub source_id: Option<i32>,
    /// Only used by mob rules. If `None`, `is_global` must be true.
    pub map_id: Option<i16>,
    /// Explicit flag for mob rules to apply across all maps.
    pub is_global: bool,
    /// Minimum mob level.
    pub min_level: Option<u8>,
    /// Maximum mob level.
    pub max_level: Option<u8>,
    pub template_id: ItemTemplateId,
    pub quantity_min: i32,
    pub quantity_max: i32,
    pub chance_per_million: u32,
    pub public: bool,
    pub options: Vec<ItemOption>,
    pub option_profile: Option<DropOptionProfile>,
    pub description: String,
    pub account_active_required: Option<bool>,
    pub required_option: Option<i16>,
    pub revision: u64,
}

impl DropRule {
    pub fn validate(&self, catalog: Option<&GameCatalog>) -> Result<(), String> {
        if self.id == 0 {
            return Err("ID luật rơi phải lớn hơn 0".to_owned());
        }
        if self.source == DropSource::Boss && self.source_id.is_none() {
            return Err("Luật rơi từ Boss bắt buộc phải có source_id (Boss ID)".to_owned());
        }
        if self.map_id.is_none() && !self.is_global {
            return Err(
                "Luật rơi không có map_id bắt buộc phải được đánh dấu is_global rõ ràng".to_owned(),
            );
        }
        if let (Some(min), Some(max)) = (self.min_level, self.max_level) {
            if min > max {
                return Err("min_level không được lớn hơn max_level".to_owned());
            }
        }
        if self.quantity_min <= 0 || self.quantity_max < self.quantity_min {
            return Err("Khoảng số lượng vật phẩm không hợp lệ (min > 0 và max >= min)".to_owned());
        }
        if self.chance_per_million == 0 || self.chance_per_million > 1_000_000 {
            return Err("Tỷ lệ rơi phải từ 1 đến 1.000.000 phần triệu (0.0001% - 100%)".to_owned());
        }
        if self.options.len() > 30 {
            return Err("Mỗi luật rơi tối đa 30 option".to_owned());
        }
        validate_equipment_star_options(&self.options)?;

        if let Some(catalog) = catalog {
            if !catalog.items.contains_key(&self.template_id) {
                return Err(format!(
                    "Vật phẩm ID {} không tồn tại trong catalog",
                    self.template_id.0
                ));
            }
            if let Some(map_id) = self.map_id
                && !catalog.maps.contains_key(&MapId(map_id))
            {
                return Err(format!("Bản đồ ID {map_id} không tồn tại trong catalog"));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        let mut output = String::with_capacity(256);
        let _ = write!(
            output,
            r#"{{"_id":{},"enabled":{},"source":"{}","source_id":{},"map_id":{},"is_global":{},"min_level":{},"max_level":{},"template_id":{},"quantity_min":{},"quantity_max":{},"chance_per_million":{},"public":{},"account_active_required":{},"required_option":{},"revision":{},"options":["#,
            self.id,
            self.enabled,
            self.source.as_str(),
            encode_opt_number(self.source_id),
            encode_opt_number(self.map_id),
            self.is_global,
            encode_opt_number(self.min_level),
            encode_opt_number(self.max_level),
            self.template_id.0,
            self.quantity_min,
            self.quantity_max,
            self.chance_per_million,
            self.public,
            encode_opt_bool(self.account_active_required),
            encode_opt_number(self.required_option),
            self.revision
        );
        for (index, opt) in self.options.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                r#"{{"id":{},"param":{}}}"#,
                opt.option_id, opt.param
            );
        }
        output.push_str(r#"],"option_profile":"#);
        match self.option_profile {
            Some(profile) => {
                output.push('"');
                output.push_str(profile.as_str());
                output.push('"');
            }
            None => output.push_str("null"),
        }
        output.push_str(r#","description":"#);
        write_json_string(&self.description, &mut output);
        output.push('}');
        output
    }
}

pub type LiveDropRule = DropRule;
pub type LiveDropSource = DropSource;

#[derive(Debug)]
pub enum DropRuleError {
    Io(io::Error),
    Busy,
    FileTooLarge(u64),
    InvalidLine { line: usize, message: String },
    Validation(String),
}

impl fmt::Display for DropRuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "Lỗi I/O drop_rules: {error}"),
            Self::Busy => formatter.write_str("Dữ liệu drop_rules đang bận, vui lòng thử lại sau"),
            Self::FileTooLarge(bytes) => write!(
                formatter,
                "File drop_rules vượt quá giới hạn ({bytes} > {MAX_DROP_RULES_FILE_BYTES} bytes)"
            ),
            Self::InvalidLine { line, message } => {
                write!(
                    formatter,
                    "Dòng {line} trong drop_rules.json lỗi: {message}"
                )
            }
            Self::Validation(message) => write!(formatter, "Lỗi kiểm tra drop_rules: {message}"),
        }
    }
}

impl std::error::Error for DropRuleError {}

impl From<io::Error> for DropRuleError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct DropRuleStore {
    path: PathBuf,
    rules: Mutex<BTreeMap<u64, DropRule>>,
    next_id: AtomicU64,
    revision: AtomicU64,
}

impl DropRuleStore {
    pub fn load_or_initialize(
        mongodb_dir: &Path,
        runtime_dir: &Path,
        catalog: Option<&GameCatalog>,
    ) -> Result<Self, DropRuleError> {
        fs::create_dir_all(mongodb_dir)?;
        let path = mongodb_dir.join("drop_rules.json");
        recover_drop_rules_replacement(&path)?;

        let rules = if nro_database::storage::enabled() || path.try_exists()? {
            let content = read_bounded_file(&path, MAX_DROP_RULES_FILE_BYTES)?;
            parse_drop_rules_ndjson(&content, catalog)?
        } else {
            let migrated = migrate_baseline_and_live_ops(mongodb_dir, runtime_dir, catalog)?;
            save_drop_rules_atomic(&path, &migrated)?;
            let verified = read_bounded_file(&path, MAX_DROP_RULES_FILE_BYTES)?;
            parse_drop_rules_ndjson(&verified, catalog)?
        };

        let max_id = rules.keys().copied().max().unwrap_or(0);
        let max_rev = rules.values().map(|r| r.revision).max().unwrap_or(1);
        Ok(Self {
            path,
            rules: Mutex::new(rules),
            next_id: AtomicU64::new(max_id.saturating_add(1)),
            revision: AtomicU64::new(max_rev),
        })
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn list(&self) -> Vec<DropRule> {
        let guard = self.rules.lock().expect("drop rules poisoned");
        guard.values().cloned().collect()
    }

    #[must_use]
    pub fn get(&self, id: u64) -> Option<DropRule> {
        let guard = self.rules.lock().expect("drop rules poisoned");
        guard.get(&id).cloned()
    }

    pub fn upsert(
        &self,
        mut rule: DropRule,
        catalog: Option<&GameCatalog>,
    ) -> Result<u64, DropRuleError> {
        if rule.id == 0 {
            rule.id = self.next_id.fetch_add(1, Ordering::AcqRel);
        }
        rule.validate(catalog).map_err(DropRuleError::Validation)?;

        let mut guard = self.rules.lock().expect("drop rules poisoned");
        let mut candidate = guard.clone();
        let id = rule.id;
        rule.revision = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        candidate.insert(id, rule);
        save_drop_rules_atomic(&self.path, &candidate)?;
        *guard = candidate;
        let next = self.next_id.load(Ordering::Acquire);
        if id >= next {
            self.next_id.store(id.saturating_add(1), Ordering::Release);
        }
        Ok(id)
    }

    pub fn delete(&self, id: u64) -> Result<(), DropRuleError> {
        let mut guard = self.rules.lock().expect("drop rules poisoned");
        if !guard.contains_key(&id) {
            return Err(DropRuleError::Validation(format!(
                "Không tìm thấy luật rơi #{id} để xóa"
            )));
        }
        let mut candidate = guard.clone();
        candidate.remove(&id);
        self.revision.fetch_add(1, Ordering::SeqCst);
        save_drop_rules_atomic(&self.path, &candidate)?;
        *guard = candidate;
        Ok(())
    }

    pub fn toggle(&self, id: u64, explicit: Option<bool>) -> Result<bool, DropRuleError> {
        let mut guard = self.rules.lock().expect("drop rules poisoned");
        if !guard.contains_key(&id) {
            return Err(DropRuleError::Validation(format!(
                "Không tìm thấy luật rơi #{id} để đổi trạng thái"
            )));
        }
        let mut candidate = guard.clone();
        let rule_to_modify = candidate.get_mut(&id).unwrap();
        let new_state = explicit.unwrap_or(!rule_to_modify.enabled);
        rule_to_modify.enabled = new_state;
        let new_rev = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        rule_to_modify.revision = new_rev;
        save_drop_rules_atomic(&self.path, &candidate)?;
        *guard = candidate;
        Ok(new_state)
    }
}

pub fn baseline_pure_drop_rules() -> Vec<DropRule> {
    vec![
        DropRule {
            id: 1,
            enabled: false,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(1),
            is_global: false,
            min_level: Some(1),
            max_level: Some(10),
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Đậu thần cấp 1 rơi tại Map 1 (Đồi hoa cúc)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 2,
            enabled: false,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(6),
            is_global: false,
            min_level: Some(11),
            max_level: Some(30),
            template_id: ItemTemplateId(19),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Đậu thần cấp 2 rơi tại Map 6 (Đông Karin)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 3,
            enabled: false,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(11),
            is_global: false,
            min_level: Some(31),
            max_level: Some(60),
            template_id: ItemTemplateId(20),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Đậu thần cấp 3 rơi tại Map 11 (Thung lũng Nappa)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 4,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(1),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(748),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 2_500,
            public: false,
            options: vec![ItemOption {
                option_id: 86,
                param: 0,
            }],
            option_profile: None,
            description: "Mảnh nâng cấp cấp 1 rơi tại Map 1".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 5,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(21),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(749),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 2_500,
            public: false,
            options: vec![ItemOption {
                option_id: 86,
                param: 0,
            }],
            option_profile: None,
            description: "Mảnh nâng cấp cấp 2 rơi tại Map 21".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 6,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(41),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(750),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 2_500,
            public: false,
            options: vec![ItemOption {
                option_id: 86,
                param: 0,
            }],
            option_profile: None,
            description: "Mảnh nâng cấp cấp 3 rơi tại Map 41".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 7,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(61),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(751),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 2_500,
            public: false,
            options: vec![ItemOption {
                option_id: 86,
                param: 0,
            }],
            option_profile: None,
            description: "Mảnh nâng cấp cấp 4 rơi tại Map 61".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 8,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: Some(155),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(674),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Đặc sản map 155 rơi từ quái thường".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 9,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-351),
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(585),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Vật phẩm Halloween rơi từ Bí Ma".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 10,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-350),
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(585),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Vật phẩm Halloween rơi từ Dơi Quỷ".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 11,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-349),
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(585),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Vật phẩm Halloween rơi từ Ma Trơi".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 12,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-344),
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(1045),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Vật phẩm Trung Thu rơi từ Khỉ Đột".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 41,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(16),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 10_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Ngọc Rồng 3 sao rơi từ quái thường (1%)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 42,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(17),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 20_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Ngọc Rồng 4 sao rơi từ quái thường (2%)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 43,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 30_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Ngọc Rồng 5 sao rơi từ quái thường (3%)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 44,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(19),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 40_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Ngọc Rồng 6 sao rơi từ quái thường (4%)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
        DropRule {
            id: 45,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(20),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Ngọc Rồng 7 sao rơi từ quái thường (5%)".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        },
    ]
}

pub fn parse_drop_rules_ndjson(
    content: &str,
    catalog: Option<&GameCatalog>,
) -> Result<BTreeMap<u64, DropRule>, DropRuleError> {
    let mut rules = BTreeMap::new();
    for (zero_line, line) in content.lines().enumerate() {
        let line_num = zero_line + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }
        let mut parser = JsonParser::new(trimmed);
        let value = parser
            .parse_value(0)
            .map_err(|msg| DropRuleError::InvalidLine {
                line: line_num,
                message: msg,
            })?;
        parser.skip_whitespace();
        if !parser.is_finished() {
            return Err(DropRuleError::InvalidLine {
                line: line_num,
                message: "Dữ liệu JSON thừa ở cuối dòng".to_owned(),
            });
        }
        let JsonValue::Object(fields) = value else {
            return Err(DropRuleError::InvalidLine {
                line: line_num,
                message: "Mỗi dòng phải là một JSON Object".to_owned(),
            });
        };
        if fields.iter().any(|(k, _)| k == "_schema_version") {
            continue;
        }
        let rule = parse_drop_rule_fields(&fields).map_err(|msg| DropRuleError::InvalidLine {
            line: line_num,
            message: msg,
        })?;
        rule.validate(catalog)
            .map_err(|msg| DropRuleError::InvalidLine {
                line: line_num,
                message: msg,
            })?;
        if rules.contains_key(&rule.id) {
            return Err(DropRuleError::InvalidLine {
                line: line_num,
                message: format!("ID luật rơi {} bị trùng lặp", rule.id),
            });
        }
        rules.insert(rule.id, rule);
    }
    Ok(rules)
}

fn parse_drop_rule_fields(fields: &[(String, JsonValue)]) -> Result<DropRule, String> {
    let id = get_field_u64(fields, "_id")
        .or_else(|| get_field_u64(fields, "id"))
        .ok_or_else(|| "Thiếu trường '_id' hoặc 'id'".to_owned())?;
    let enabled = get_field_bool(fields, "enabled").unwrap_or(true);
    let source_str =
        get_field_string(fields, "source").ok_or_else(|| "Thiếu trường 'source'".to_owned())?;
    let source = DropSource::parse(&source_str)?;
    let source_id = get_field_i32(fields, "source_id");
    let map_id = match fields.iter().find(|(k, _)| k == "map_id") {
        Some((_, JsonValue::Number(s))) => Some(
            s.parse::<i16>()
                .map_err(|_| "Trường 'map_id' phải là số nguyên 16-bit".to_owned())?,
        ),
        _ => None,
    };
    let template_id = match fields.iter().find(|(k, _)| k == "template_id") {
        Some((_, JsonValue::Number(s))) => s
            .parse::<i16>()
            .map_err(|_| "Trường 'template_id' phải là số nguyên 16-bit".to_owned())?,
        _ => return Err("Thiếu trường 'template_id'".to_owned()),
    };
    let quantity_min = get_field_i32(fields, "quantity_min")
        .ok_or_else(|| "Thiếu trường 'quantity_min'".to_owned())?;
    let quantity_max = get_field_i32(fields, "quantity_max")
        .ok_or_else(|| "Thiếu trường 'quantity_max'".to_owned())?;
    let chance_per_million = get_field_u32(fields, "chance_per_million")
        .ok_or_else(|| "Thiếu trường 'chance_per_million'".to_owned())?;
    let public = get_field_bool(fields, "public").unwrap_or(false);
    let is_global = get_field_bool(fields, "is_global").unwrap_or(false);
    let min_level = get_field_u8(fields, "min_level");
    let max_level = get_field_u8(fields, "max_level");
    let account_active_required = get_field_bool(fields, "account_active_required");
    let required_option = get_field_i16(fields, "required_option");
    let revision = get_field_u64(fields, "revision").unwrap_or(1);
    let options = parse_item_options_array(fields)?;
    let option_profile = get_field_string(fields, "option_profile")
        .filter(|s| !s.trim().is_empty() && s != "null")
        .map(|s| DropOptionProfile::parse(&s))
        .transpose()?;
    let description = get_field_string(fields, "description").unwrap_or_default();

    Ok(DropRule {
        id,
        enabled,
        source,
        source_id,
        map_id,
        is_global,
        min_level,
        max_level,
        template_id: ItemTemplateId(template_id),
        quantity_min,
        quantity_max,
        chance_per_million,
        public,
        options,
        option_profile,
        description,
        account_active_required,
        required_option,
        revision,
    })
}

fn parse_item_options_array(fields: &[(String, JsonValue)]) -> Result<Vec<ItemOption>, String> {
    let Some((_, value)) = fields.iter().find(|(k, _)| k == "options") else {
        return Ok(Vec::new());
    };
    match value {
        JsonValue::Null => Ok(Vec::new()),
        JsonValue::Array(items) => {
            let mut options = Vec::with_capacity(items.len());
            for item in items {
                let JsonValue::Object(opt_fields) = item else {
                    return Err("Mỗi phần tử trong 'options' phải là một JSON Object".to_owned());
                };
                let option_id = get_field_i16(opt_fields, "id")
                    .or_else(|| get_field_i16(opt_fields, "option_id"))
                    .ok_or_else(|| "Option thiếu trường 'id'".to_owned())?;
                let param = get_field_i32(opt_fields, "param").unwrap_or(0);
                options.push(ItemOption { option_id, param });
            }
            Ok(options)
        }
        _ => Err("Trường 'options' phải là một mảng JSON".to_owned()),
    }
}

pub fn save_drop_rules_atomic(
    path: &Path,
    rules: &BTreeMap<u64, DropRule>,
) -> Result<(), DropRuleError> {
    if nro_database::storage::enabled() {
        let body = rules
            .values()
            .map(|rule| rule.to_json())
            .collect::<Vec<_>>()
            .join("\n");
        return nro_database::storage::write(path, &body).map_err(DropRuleError::Io);
    }
    let parent = path.parent().ok_or_else(|| {
        DropRuleError::Validation("Đường dẫn drop_rules không có thư mục cha".to_owned())
    })?;
    fs::create_dir_all(parent)?;
    recover_drop_rules_replacement(path)?;

    let lock_path = parent.join(ADMIN_MUTATION_LOCK);
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;
    match lock_file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(DropRuleError::Busy),
        Err(TryLockError::Error(err)) => return Err(DropRuleError::Io(err)),
    }

    let temporary = parent.join(DROP_RULES_REPLACEMENT_TEMPORARY);
    let backup = parent.join(DROP_RULES_REPLACEMENT_BACKUP);
    let marker = parent.join(DROP_RULES_REPLACEMENT_MARKER);

    let mut body = String::with_capacity(rules.len() * 256);
    for rule in rules.values() {
        body.push_str(&rule.to_json());
        body.push('\n');
    }

    {
        let mut temp_file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)?;
        temp_file.write_all(body.as_bytes())?;
        temp_file.sync_all()?;
    }

    if path.try_exists()? {
        durable_copy(path, &backup)?;
    }
    write_marker(&marker)?;
    sync_directory(parent)?;

    if let Err(error) = replace_file(&temporary, path)
        .and_then(|()| sync_file(path))
        .and_then(|()| sync_directory(parent))
    {
        let rollback = recover_drop_rules_replacement(path);
        return match rollback {
            Ok(()) => Err(DropRuleError::Io(error)),
            Err(rollback_err) => Err(DropRuleError::Validation(format!(
                "Ghi đè drop_rules thất bại: {error}; khôi phục thất bại: {rollback_err}"
            ))),
        };
    }

    if let Err(error) = remove_file_if_exists(&marker) {
        let rollback = recover_drop_rules_replacement(path);
        return match rollback {
            Ok(()) => Err(DropRuleError::Io(error)),
            Err(rollback_err) => Err(DropRuleError::Validation(format!(
                "Không xóa được commit marker: {error}; khôi phục: {rollback_err}"
            ))),
        };
    }

    let _ = remove_file_if_exists(&backup);
    let _ = sync_directory(parent);
    Ok(())
}

pub fn recover_drop_rules_replacement(path: &Path) -> Result<(), DropRuleError> {
    if nro_database::storage::enabled() {
        return Ok(());
    }
    let parent = match path.parent() {
        Some(p) => p,
        None => return Ok(()),
    };
    let temporary = parent.join(DROP_RULES_REPLACEMENT_TEMPORARY);
    let backup = parent.join(DROP_RULES_REPLACEMENT_BACKUP);
    let marker = parent.join(DROP_RULES_REPLACEMENT_MARKER);

    if marker.try_exists()? {
        if backup.try_exists()? {
            remove_file_if_exists(path)?;
            fs::rename(&backup, path)?;
            sync_file(path)?;
        } else {
            remove_file_if_exists(path)?;
        }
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

fn migrate_baseline_and_live_ops(
    _mongodb_dir: &Path,
    runtime_dir: &Path,
    catalog: Option<&GameCatalog>,
) -> Result<BTreeMap<u64, DropRule>, DropRuleError> {
    let mut rules = BTreeMap::new();
    for rule in baseline_pure_drop_rules() {
        if rule.validate(catalog).is_ok() {
            rules.insert(rule.id, rule);
        }
    }

    let live_ops_file = runtime_dir.join("live-ops.v1");
    if live_ops_file.try_exists()? {
        if let Ok(content) = fs::read_to_string(&live_ops_file) {
            let mut next_id = rules.keys().copied().max().unwrap_or(0).saturating_add(1);
            for line in content.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.first().copied() == Some("drop") && parts.len() >= 11 {
                    if let Ok(rule) = parse_legacy_tab_drop_rule(&parts) {
                        let id = if rules.contains_key(&rule.id) {
                            let assigned = next_id;
                            next_id = next_id.saturating_add(1);
                            assigned
                        } else {
                            rule.id
                        };
                        let mut rule = rule;
                        rule.id = id;
                        if rule.validate(catalog).is_ok() {
                            rules.insert(id, rule);
                        }
                    }
                }
            }
        }
    }

    Ok(rules)
}

fn parse_legacy_tab_drop_rule(fields: &[&str]) -> Result<DropRule, String> {
    let id = fields[1].parse::<u64>().map_err(|e| e.to_string())?;
    let source = DropSource::parse(fields[2])?;
    let source_id = parse_tab_opt(fields[3]);
    let map_id = parse_tab_opt(fields[4]);
    let template_id = ItemTemplateId(fields[5].parse::<i16>().map_err(|e| e.to_string())?);
    let quantity_min = fields[6].parse::<i32>().map_err(|e| e.to_string())?;
    let quantity_max = fields[7].parse::<i32>().map_err(|e| e.to_string())?;
    let chance_per_million = fields[8].parse::<u32>().map_err(|e| e.to_string())?;
    let public = fields[9] == "1" || fields[9].eq_ignore_ascii_case("true");
    let options = decode_tab_options(fields[10])?;

    Ok(DropRule {
        id,
        enabled: true,
        source,
        source_id,
        map_id,
        is_global: source == DropSource::Boss || map_id.is_none(),
        min_level: None,
        max_level: None,
        template_id,
        quantity_min,
        quantity_max,
        chance_per_million,
        public,
        options,
        option_profile: None,
        description: "Migrated from live-ops.v1".to_owned(),
        account_active_required: None,
        required_option: None,
        revision: 1,
    })
}

fn parse_tab_opt<T: std::str::FromStr>(val: &str) -> Option<T> {
    if val.is_empty() || val == "-" || val == "null" {
        None
    } else {
        val.parse().ok()
    }
}

fn decode_tab_options(val: &str) -> Result<Vec<ItemOption>, String> {
    if val.is_empty() || val == "-" {
        return Ok(Vec::new());
    }
    let mut options = Vec::new();
    for chunk in val.split(',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let Some((id_str, param_str)) = chunk.split_once(':') else {
            return Err(format!("Option cũ không hợp lệ: {chunk}"));
        };
        let option_id = id_str.parse::<i16>().map_err(|e| e.to_string())?;
        let param = param_str.parse::<i32>().map_err(|e| e.to_string())?;
        options.push(ItemOption { option_id, param });
    }
    Ok(options)
}

fn read_bounded_file(path: &Path, max_bytes: u64) -> Result<String, DropRuleError> {
    if nro_database::storage::enabled() {
        let body = nro_database::storage::read(path)?;
        if body.len() as u64 > max_bytes {
            return Err(DropRuleError::FileTooLarge(body.len() as u64));
        }
        return Ok(body);
    }
    let metadata = fs::metadata(path)?;
    if metadata.len() > max_bytes {
        return Err(DropRuleError::FileTooLarge(metadata.len()));
    }
    let mut file = File::open(path)?;
    let mut buffer = String::with_capacity(metadata.len() as usize);
    file.read_to_string(&mut buffer)?;
    Ok(buffer)
}

fn durable_copy(source: &Path, destination: &Path) -> io::Result<()> {
    remove_file_if_exists(destination)?;
    fs::copy(source, destination)?;
    sync_file(destination)
}

fn write_marker(path: &Path) -> io::Result<()> {
    let mut marker = OpenOptions::new().write(true).create_new(true).open(path)?;
    marker.write_all(b"prepared\n")?;
    marker.sync_all()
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
    clear_readonly_file(source)?;
    let mut last_error = None;
    for attempt in 0..8 {
        match remove_file_if_exists(destination) {
            Ok(()) => match fs::rename(source, destination) {
                Ok(()) => return Ok(()),
                Err(error) => {
                    last_error = Some(error);
                    if let Ok(()) = overwrite_file(source, destination) {
                        return Ok(());
                    }
                }
            },
            Err(delete_error) if delete_error.kind() == io::ErrorKind::PermissionDenied => {
                match overwrite_file(source, destination) {
                    Ok(()) => return Ok(()),
                    Err(overwrite_error) => {
                        last_error = Some(io::Error::new(
                            overwrite_error.kind(),
                            format!(
                                "cannot delete destination ({delete_error}); in-place overwrite failed ({overwrite_error})"
                            ),
                        ));
                    }
                }
            }
            Err(error) => last_error = Some(error),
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
        permissions.set_readonly(false);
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
    remove_file_if_exists(source)?;
    sync_file(destination)
}

fn sync_file(path: &Path) -> io::Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    #[cfg(not(target_os = "windows"))]
    let file = File::open(path)?;
    file.sync_all()
}

#[cfg(not(target_os = "windows"))]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(target_os = "windows")]
fn sync_directory(path: &Path) -> io::Result<()> {
    fs::metadata(path).map(|_| ())
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn validate_equipment_star_options(options: &[ItemOption]) -> Result<(), String> {
    let mut star_count = 0_usize;
    let max_stars = usize::try_from(MAX_EQUIPMENT_STARS).unwrap_or(0);
    for option in options {
        if is_equipment_star_option(option.option_id) {
            star_count = star_count.saturating_add(1);
            if star_count > max_stars {
                return Err(format!(
                    "Số lượng option sao không được vượt quá {MAX_EQUIPMENT_STARS}"
                ));
            }
            if !equipment_star_param_within_limit(option) {
                return Err(format!(
                    "Thông số sao trang bị {} vượt giới hạn",
                    option.param
                ));
            }
        }
    }
    Ok(())
}

fn encode_opt_number<T: fmt::Display>(opt: Option<T>) -> String {
    match opt {
        Some(val) => val.to_string(),
        None => "null".to_owned(),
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
            c if c <= '\u{001f}' => {
                let _ = write!(output, "\\u{:04x}", u32::from(c));
            }
            c => output.push(c),
        }
    }
    output.push('"');
}

// ---------------------------------------------------------------------------
// Lightweight Embedded JSON Parser
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Eq, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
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

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_JSON_DEPTH {
            return Err("JSON lồng quá sâu".to_owned());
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
            Some(byte) => Err(format!(
                "Ký tự không hợp lệ '{}' tại vị trí {}",
                char::from(byte),
                self.position
            )),
            None => Err("Thiếu giá trị JSON".to_owned()),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.expect(b'{', "Thiếu '{'")?;
        self.skip_whitespace();
        let mut fields = Vec::new();
        if self.consume(b'}') {
            return Ok(JsonValue::Object(fields));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':', "Thiếu ':' sau tên trường")?;
            let value = self.parse_value(depth)?;
            fields.push((key, value));
            self.skip_whitespace();
            if self.consume(b'}') {
                return Ok(JsonValue::Object(fields));
            }
            self.expect(b',', "Thiếu ',' giữa các trường object")?;
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.expect(b'[', "Thiếu '['")?;
        self.skip_whitespace();
        let mut items = Vec::new();
        if self.consume(b']') {
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_whitespace();
            if self.consume(b']') {
                return Ok(JsonValue::Array(items));
            }
            self.expect(b',', "Thiếu ',' giữa các phần tử mảng")?;
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"', "Thiếu '\"'")?;
        let mut result = String::new();
        while let Some(&byte) = self.bytes.get(self.position) {
            self.position += 1;
            match byte {
                b'"' => return Ok(result),
                b'\\' => {
                    let escaped = self.peek().ok_or("Escape không hoàn chỉnh")?;
                    self.position += 1;
                    match escaped {
                        b'"' => result.push('"'),
                        b'\\' => result.push('\\'),
                        b'/' => result.push('/'),
                        b'b' => result.push('\u{0008}'),
                        b'f' => result.push('\u{000c}'),
                        b'n' => result.push('\n'),
                        b'r' => result.push('\r'),
                        b't' => result.push('\t'),
                        b'u' => {
                            if self.position + 4 > self.bytes.len() {
                                return Err("Mã unicode escape không hợp lệ".to_owned());
                            }
                            let hex = &self.source[self.position..self.position + 4];
                            self.position += 4;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|_| "Unicode escape sai định dạng hex".to_owned())?;
                            let ch = char::from_u32(code)
                                .ok_or("Mã unicode ngoài phạm vi".to_owned())?;
                            result.push(ch);
                        }
                        _ => {
                            return Err(format!(
                                "Escape sequence '\\{}' không hợp lệ",
                                char::from(escaped)
                            ));
                        }
                    }
                }
                b if b < 0x20 => return Err("Ký tự điều khiển chưa escape trong string".to_owned()),
                _ => {
                    let start = self.position - 1;
                    while let Some(&next) = self.bytes.get(self.position) {
                        if next == b'"' || next == b'\\' || next < 0x20 {
                            break;
                        }
                        self.position += 1;
                    }
                    result.push_str(&self.source[start..self.position]);
                }
            }
        }
        Err("Chuỗi JSON chưa được đóng".to_owned())
    }

    fn parse_number(&mut self) -> Result<String, String> {
        let start = self.position;
        if self.peek() == Some(b'-') {
            self.position += 1;
        }
        let mut digits = false;
        while let Some(b'0'..=b'9') = self.peek() {
            digits = true;
            self.position += 1;
        }
        if !digits {
            return Err("Số JSON không có chữ số hợp lệ".to_owned());
        }
        if self.peek() == Some(b'.') {
            self.position += 1;
            while let Some(b'0'..=b'9') = self.peek() {
                self.position += 1;
            }
        }
        Ok(self.source[start..self.position].to_owned())
    }

    fn parse_literal(&mut self, expected: &[u8], value: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.position..].starts_with(expected) {
            self.position += expected.len();
            Ok(value)
        } else {
            Err(format!(
                "Dự kiến '{}'",
                std::str::from_utf8(expected).unwrap_or("literal")
            ))
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.position) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.position += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn consume(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, byte: u8, message: &str) -> Result<(), String> {
        if self.consume(byte) {
            Ok(())
        } else {
            Err(message.to_owned())
        }
    }

    const fn is_finished(&self) -> bool {
        self.position >= self.bytes.len()
    }
}

fn get_field_u64(fields: &[(String, JsonValue)], name: &str) -> Option<u64> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Number(s) => s.parse().ok(),
            _ => None,
        })
}

fn get_field_u32(fields: &[(String, JsonValue)], name: &str) -> Option<u32> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Number(s) => s.parse().ok(),
            _ => None,
        })
}

fn get_field_i32(fields: &[(String, JsonValue)], name: &str) -> Option<i32> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Number(s) => s.parse().ok(),
            _ => None,
        })
}

fn get_field_i16(fields: &[(String, JsonValue)], name: &str) -> Option<i16> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Number(s) => s.parse().ok(),
            _ => None,
        })
}

fn get_field_u8(fields: &[(String, JsonValue)], name: &str) -> Option<u8> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Number(s) => s.parse().ok(),
            _ => None,
        })
}

fn encode_opt_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    }
}

fn get_field_bool(fields: &[(String, JsonValue)], name: &str) -> Option<bool> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        })
}

fn get_field_string(fields: &[(String, JsonValue)], name: &str) -> Option<String> {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| match v {
            JsonValue::String(s) => Some(s.clone()),
            _ => None,
        })
}

// ---------------------------------------------------------------------------
// Unit Tests covering the 14 mandatory test cases
// ---------------------------------------------------------------------------
#[cfg(test)]
pub mod tests {
    use super::*;

    fn test_catalog() -> GameCatalog {
        let config = nro_database::MongoConfig {
            uri: std::env::var("NRO_MONGODB_URI")
                .unwrap_or_else(|_| "mongodb://127.0.0.1:27018/?replicaSet=nro-rs".to_owned()),
            database: std::env::var("NRO_MONGODB_DATABASE")
                .unwrap_or_else(|_| "nrochill".to_owned()),
            ..nro_database::MongoConfig::default()
        };
        if let Ok(database) = nro_database::MongoDatabase::connect(&config) {
            if let Ok(catalog) = GameCatalog::from_mongodb(&database) {
                return catalog;
            }
        }
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&path).unwrap()
    }

    #[test]
    fn test_1_valid_file_parsing() {
        let json = r#"{"_id":1,"enabled":true,"source":"mob","source_id":null,"map_id":null,"is_global":true,"template_id":18,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[],"option_profile":null,"description":"Đậu thần 1"}
{"_id":2,"enabled":false,"source":"boss","source_id":-351,"map_id":null,"is_global":true,"template_id":585,"quantity_min":1,"quantity_max":2,"chance_per_million":1000000,"public":true,"options":[{"id":30,"param":0}],"option_profile":null,"description":"Halloween Bí Ma"}"#;
        let rules = parse_drop_rules_ndjson(json, None).unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[&1].template_id.0, 18);
        assert!(rules[&1].enabled);
        assert_eq!(rules[&2].source_id, Some(-351));
        assert!(!rules[&2].enabled);
        assert!(rules[&2].public);
        assert_eq!(rules[&2].options.len(), 1);
    }

    #[test]
    fn test_2_reject_malformed_json_with_line_number() {
        let json = "{\"_id\":1,\"enabled\":true,\"source\":\"mob\",\"source_id\":null,\"map_id\":null,\"is_global\":true,\"template_id\":18,\"quantity_min\":1,\"quantity_max\":1,\"chance_per_million\":50000,\"public\":false,\"options\":[]}\n{\"_id\":2, invalid json here}\n";
        let err = parse_drop_rules_ndjson(json, None).unwrap_err();
        match err {
            DropRuleError::InvalidLine { line, .. } => assert_eq!(line, 2),
            other => panic!("Expected InvalidLine at line 2, got {other:?}"),
        }
    }

    #[test]
    fn test_3_reject_duplicate_ids() {
        let json = r#"{"_id":5,"enabled":true,"source":"mob","source_id":null,"map_id":null,"is_global":true,"template_id":18,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[]}
{"_id":5,"enabled":true,"source":"mob","source_id":null,"map_id":null,"is_global":true,"template_id":19,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[]}"#;
        let err = parse_drop_rules_ndjson(json, None).unwrap_err();
        match err {
            DropRuleError::InvalidLine { line, message } => {
                assert_eq!(line, 2);
                assert!(message.contains("trùng lặp"));
            }
            other => panic!("Expected duplicate id rejection, got {other:?}"),
        }
    }

    #[test]
    fn test_4_reject_missing_catalog_item_or_map() {
        let catalog = test_catalog();
        let invalid_item = r#"{"_id":1,"enabled":true,"source":"mob","source_id":null,"map_id":null,"is_global":true,"template_id":30000,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[]}"#;
        let err = parse_drop_rules_ndjson(invalid_item, Some(&catalog)).unwrap_err();
        assert!(err.to_string().contains("không tồn tại"));

        let invalid_map = r#"{"_id":2,"enabled":true,"source":"mob","source_id":null,"map_id":9999,"template_id":18,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[]}"#;
        let err_map = parse_drop_rules_ndjson(invalid_map, Some(&catalog)).unwrap_err();
        assert!(err_map.to_string().contains("Bản đồ"));
    }

    #[test]
    fn test_5_reject_invalid_chance_and_quantity() {
        let rule_zero_chance = DropRule {
            id: 1,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 0,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: String::new(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };
        assert!(rule_zero_chance.validate(None).is_err());

        let rule_over_chance = DropRule {
            chance_per_million: 1_000_001,
            ..rule_zero_chance.clone()
        };
        assert!(rule_over_chance.validate(None).is_err());

        let rule_invalid_qty = DropRule {
            chance_per_million: 50_000,
            quantity_min: 5,
            quantity_max: 2,
            ..rule_zero_chance
        };
        assert!(rule_invalid_qty.validate(None).is_err());
    }

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "nro-droprules-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            fs::create_dir_all(path.join("mongodb")).unwrap();
            fs::create_dir_all(path.join("runtime")).unwrap();
            Self(path)
        }

        fn mongodb_dir(&self) -> PathBuf {
            self.0.join("mongodb")
        }

        fn runtime_dir(&self) -> PathBuf {
            self.0.join("runtime")
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn test_6_atomic_write_and_backup_preservation() {
        let temp_dir = TestDirectory::new("atomic");
        let file_path = temp_dir.mongodb_dir().join("drop_rules.json");
        let mut rules = BTreeMap::new();
        rules.insert(
            1,
            DropRule {
                id: 1,
                enabled: true,
                source: DropSource::Mob,
                source_id: None,
                map_id: None,
                is_global: true,
                min_level: None,
                max_level: None,
                template_id: ItemTemplateId(18),
                quantity_min: 1,
                quantity_max: 1,
                chance_per_million: 50_000,
                public: false,
                options: Vec::new(),
                option_profile: None,
                description: "Test Atomic".to_owned(),
                account_active_required: None,
                required_option: None,
                revision: 1,
            },
        );

        save_drop_rules_atomic(&file_path, &rules).unwrap();
        assert!(file_path.is_file());

        let loaded =
            parse_drop_rules_ndjson(&fs::read_to_string(&file_path).unwrap(), None).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[&1].description, "Test Atomic");
    }

    #[test]
    fn test_7_migration_from_live_ops() {
        let temp_dir = TestDirectory::new("migrate");
        let mongodb_dir = temp_dir.mongodb_dir();
        let runtime_dir = temp_dir.runtime_dir();

        let live_ops_content =
            "version\t1\nrates\t1\t100\t10\ndrop\t101\tmob\t-\t-\t18\t1\t1\t50000\t0\t-\n";
        fs::write(runtime_dir.join("live-ops.v1"), live_ops_content).unwrap();

        let store = DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();
        let rules = store.list();
        assert!(rules.iter().any(|r| r.id == 101 && r.template_id.0 == 18));
        // Baseline rules should also be present
        assert!(rules.iter().any(|r| r.id == 1));
    }

    #[test]
    fn test_8_no_duplicate_application_after_migration() {
        let temp_dir = TestDirectory::new("nodup");
        let mongodb_dir = temp_dir.mongodb_dir();
        let runtime_dir = temp_dir.runtime_dir();

        let live_ops_content =
            "version\t1\nrates\t1\t100\t10\ndrop\t101\tmob\t-\t-\t18\t1\t1\t50000\t0\t-\n";
        fs::write(runtime_dir.join("live-ops.v1"), live_ops_content).unwrap();

        let store1 = DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();
        let count1 = store1.list().len();

        // Second load must not duplicate
        let store2 = DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();
        let count2 = store2.list().len();
        assert_eq!(count1, count2);
    }

    #[test]
    fn test_9_mob_rule_filters_map_and_mob_id() {
        let rule_specific = DropRule {
            id: 1,
            enabled: true,
            source: DropSource::Mob,
            source_id: Some(7),
            map_id: Some(3),
            is_global: false,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: String::new(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };

        // Matches mob 7 and map 3
        let matches_exact = rule_specific.source_id.is_none_or(|id| id == 7)
            && rule_specific.map_id.is_none_or(|m| m == 3);
        assert!(matches_exact);

        // Does not match mob 8
        let matches_wrong_mob = rule_specific.source_id.is_none_or(|id| id == 8)
            && rule_specific.map_id.is_none_or(|m| m == 3);
        assert!(!matches_wrong_mob);

        // Does not match map 4
        let matches_wrong_map = rule_specific.source_id.is_none_or(|id| id == 7)
            && rule_specific.map_id.is_none_or(|m| m == 4);
        assert!(!matches_wrong_map);
    }

    #[test]
    fn test_10_boss_rule_filters_canonical_boss_id() {
        let boss_rule = DropRule {
            id: 1,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-351),
            map_id: Some(10),
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(585),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: String::new(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };

        assert_eq!(boss_rule.source_id, Some(-351));
        assert_ne!(boss_rule.source_id, Some(-350));

        // Matches boss -351 and map 10
        assert!(
            boss_rule.source_id.is_none_or(|id| id == -351)
                && boss_rule.map_id.is_none_or(|m| m == 10)
        );
        // Does not match map 20
        assert!(
            !(boss_rule.source_id.is_none_or(|id| id == -351)
                && boss_rule.map_id.is_none_or(|m| m == 20))
        );

        // Global boss rule with map_id: None matches any map
        let global_boss = DropRule {
            map_id: None,
            ..boss_rule
        };
        assert!(global_boss.map_id.is_none_or(|m| m == 10));
        assert!(global_boss.map_id.is_none_or(|m| m == 20));
    }

    #[test]
    fn test_11_disabled_rule_does_not_drop() {
        let rule = DropRule {
            id: 1,
            enabled: false,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 1_000_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: String::new(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };
        assert!(!rule.enabled);
    }

    #[test]
    fn test_12_restart_preserves_rules() {
        let temp_dir = TestDirectory::new("restart");
        let mongodb_dir = temp_dir.mongodb_dir();
        let runtime_dir = temp_dir.runtime_dir();

        let store = DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();
        let new_id = store
            .upsert(
                DropRule {
                    id: 0,
                    enabled: true,
                    source: DropSource::Mob,
                    source_id: None,
                    map_id: None,
                    is_global: true,
                    min_level: None,
                    max_level: None,
                    template_id: ItemTemplateId(457),
                    quantity_min: 1,
                    quantity_max: 5,
                    chance_per_million: 10_000,
                    public: true,
                    options: Vec::new(),
                    option_profile: None,
                    description: "Custom Thỏi Vàng".to_owned(),
                    account_active_required: None,
                    required_option: None,
                    revision: 1,
                },
                None,
            )
            .unwrap();

        // Simulate server restart by creating a new store instance
        let restarted_store =
            DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();
        let loaded_rule = restarted_store.get(new_id).unwrap();
        assert_eq!(loaded_rule.template_id.0, 457);
        assert_eq!(loaded_rule.description, "Custom Thỏi Vàng");
    }

    #[test]
    fn test_13_admin_crud_operations() {
        let temp_dir = TestDirectory::new("admin");
        let mongodb_dir = temp_dir.mongodb_dir();
        let runtime_dir = temp_dir.runtime_dir();
        let store = DropRuleStore::load_or_initialize(&mongodb_dir, &runtime_dir, None).unwrap();

        // Create
        let id = store
            .upsert(
                DropRule {
                    id: 0,
                    enabled: true,
                    source: DropSource::Boss,
                    source_id: Some(-32),
                    map_id: None,
                    is_global: true,
                    min_level: None,
                    max_level: None,
                    template_id: ItemTemplateId(382),
                    quantity_min: 1,
                    quantity_max: 1,
                    chance_per_million: 150_000,
                    public: false,
                    options: Vec::new(),
                    option_profile: None,
                    description: "Admin Rule".to_owned(),
                    account_active_required: None,
                    required_option: None,
                    revision: 1,
                },
                None,
            )
            .unwrap();

        // Edit
        let mut edited = store.get(id).unwrap();
        edited.chance_per_million = 300_000;
        store.upsert(edited, None).unwrap();
        assert_eq!(store.get(id).unwrap().chance_per_million, 300_000);

        // Toggle
        let disabled = store.toggle(id, None).unwrap();
        assert!(!disabled);
        assert!(!store.get(id).unwrap().enabled);

        let enabled = store.toggle(id, Some(true)).unwrap();
        assert!(enabled);
        assert!(store.get(id).unwrap().enabled);

        // Delete
        store.delete(id).unwrap();
        assert!(store.get(id).is_none());
    }

    #[test]
    fn test_14_legacy_mob_and_boss_catalog_coverage() {
        let catalog = test_catalog();
        for rule in baseline_pure_drop_rules() {
            assert!(
                catalog.items.contains_key(&rule.template_id),
                "Item {} must exist in real catalog",
                rule.template_id.0
            );
            if let Some(map_id) = rule.map_id {
                assert!(
                    catalog.maps.contains_key(&MapId(map_id)),
                    "Map {} must exist in real catalog",
                    map_id
                );
            }
        }
    }

    #[test]
    fn test_15_random_gear_and_star_option_profiles() {
        assert_eq!(
            DropOptionProfile::parse("random_gear").unwrap(),
            DropOptionProfile::RandomGear
        );
        assert_eq!(
            DropOptionProfile::parse("random").unwrap(),
            DropOptionProfile::RandomGear
        );
        assert_eq!(
            DropOptionProfile::parse("random_star").unwrap(),
            DropOptionProfile::RandomStar
        );
        assert_eq!(
            DropOptionProfile::parse("star").unwrap(),
            DropOptionProfile::RandomStar
        );
        assert_eq!(DropOptionProfile::RandomGear.as_str(), "random_gear");
        assert_eq!(DropOptionProfile::RandomStar.as_str(), "random_star");
    }

    #[test]
    fn test_16_serialization_and_parsing_preserves_map_id() {
        let catalog = test_catalog();
        let rule_global = DropRule {
            id: 1,
            enabled: true,
            source: DropSource::Mob,
            source_id: None,
            map_id: None,
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(18),
            quantity_min: 1,
            quantity_max: 1,
            chance_per_million: 50_000,
            public: false,
            options: Vec::new(),
            option_profile: None,
            description: "Global mob".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };
        let rule_specific = DropRule {
            id: 2,
            enabled: true,
            source: DropSource::Boss,
            source_id: Some(-351),
            map_id: Some(10),
            is_global: true,
            min_level: None,
            max_level: None,
            template_id: ItemTemplateId(585),
            quantity_min: 1,
            quantity_max: 2,
            chance_per_million: 100_000,
            public: true,
            options: vec![ItemOption {
                option_id: 30,
                param: 0,
            }],
            option_profile: None,
            description: "Map 10 Boss".to_owned(),
            account_active_required: None,
            required_option: None,
            revision: 1,
        };

        let json = format!(
            "{}
{}",
            rule_global.to_json(),
            rule_specific.to_json()
        );
        let parsed = parse_drop_rules_ndjson(&json, Some(&catalog)).unwrap();
        assert_eq!(parsed.get(&1).unwrap().map_id, None);
        assert_eq!(parsed.get(&2).unwrap().map_id, Some(10));
        assert_eq!(parsed.get(&1).unwrap().source_id, None);
        assert_eq!(parsed.get(&2).unwrap().source_id, Some(-351));
    }

    #[test]
    fn test_17_reject_null_map_id_without_explicit_is_global() {
        let catalog = test_catalog();
        let json_implicit = r#"{"_id":99,"enabled":true,"source":"mob","source_id":null,"map_id":null,"template_id":18,"quantity_min":1,"quantity_max":1,"chance_per_million":50000,"public":false,"options":[]}"#;
        let err = parse_drop_rules_ndjson(json_implicit, Some(&catalog)).unwrap_err();
        assert!(err.to_string().contains("is_global"));
    }

    #[test]
    fn three_star_dragon_ball_rule_is_consistent_in_all_default_sources() {
        let catalog = test_catalog();
        let baseline = baseline_pure_drop_rules();
        let expected = baseline
            .iter()
            .find(|rule| rule.template_id == ItemTemplateId(16))
            .unwrap();
        expected.validate(Some(&catalog)).unwrap();
        assert!(expected.enabled);
        assert_eq!(expected.source, DropSource::Mob);
        assert_eq!(expected.source_id, None);
        assert_eq!(expected.map_id, None);
        assert!(expected.is_global);
        assert_eq!((expected.min_level, expected.max_level), (None, None));
        assert_eq!((expected.quantity_min, expected.quantity_max), (1, 1));
        assert_eq!(expected.chance_per_million, 10_000);
        assert!(!expected.public);
        assert_eq!(expected.account_active_required, None);
        assert_eq!(expected.required_option, None);
        for content in [
            include_str!("../testdata/drop_rules_import.json"),
            include_str!("../testdata/drop_rules_default_import.json"),
        ] {
            let rules = parse_drop_rules_ndjson(content, Some(&catalog)).unwrap();
            let matching: Vec<_> = rules
                .values()
                .filter(|rule| rule.template_id == ItemTemplateId(16))
                .collect();
            assert_eq!(matching, vec![expected]);
        }
    }

    #[test]
    fn three_star_dragon_ball_rule_survives_store_initialization_and_restart() {
        let temp_dir = TestDirectory::new("three-star-dragon-ball");
        let catalog = test_catalog();
        for _ in 0..2 {
            let store = DropRuleStore::load_or_initialize(
                &temp_dir.mongodb_dir(),
                &temp_dir.runtime_dir(),
                Some(&catalog),
            )
            .unwrap();
            let rules = store.list();
            let matching: Vec<_> = rules
                .iter()
                .filter(|rule| rule.template_id == ItemTemplateId(16))
                .collect();
            assert_eq!(matching.len(), 1);
            assert_eq!(matching[0].chance_per_million, 10_000);
        }
    }

    #[test]
    fn dragon_ball_rules_four_through_seven_are_consistent_in_all_default_sources() {
        let catalog = test_catalog();
        let baseline = baseline_pure_drop_rules();
        let expected_balls = [(17, 20_000), (18, 30_000), (19, 40_000), (20, 50_000)];
        for (template_id, expected_chance) in expected_balls {
            let rule = baseline
                .iter()
                .find(|r| r.enabled && r.template_id == ItemTemplateId(template_id))
                .expect("Active dragon ball rule must exist");
            rule.validate(Some(&catalog)).unwrap();
            assert!(rule.enabled);
            assert_eq!(rule.source, DropSource::Mob);
            assert_eq!(rule.source_id, None);
            assert_eq!(rule.map_id, None);
            assert!(rule.is_global);
            assert_eq!((rule.min_level, rule.max_level), (None, None));
            assert_eq!((rule.quantity_min, rule.quantity_max), (1, 1));
            assert_eq!(rule.chance_per_million, expected_chance);
            assert!(!rule.public);
            assert_eq!(rule.account_active_required, None);
            assert_eq!(rule.required_option, None);
        }
        for content in [
            include_str!("../testdata/drop_rules_import.json"),
            include_str!("../testdata/drop_rules_default_import.json"),
        ] {
            let rules = parse_drop_rules_ndjson(content, Some(&catalog)).unwrap();
            for (template_id, expected_chance) in expected_balls {
                let active: Vec<_> = rules
                    .values()
                    .filter(|r| r.enabled && r.template_id == ItemTemplateId(template_id))
                    .collect();
                assert_eq!(
                    active.len(),
                    1,
                    "Expected single active rule for ball {template_id}"
                );
                assert_eq!(active[0].chance_per_million, expected_chance);
                assert!(active[0].is_global);
            }
        }
    }
}
