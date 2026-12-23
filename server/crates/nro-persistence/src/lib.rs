//! Repository contracts for the native `NoSQL` runtime.

mod legacy_player;

mod mariadb_cli;
mod mongodb_repo;
mod nosql_player;
mod radar_codec;

pub use radar_codec::{decode_radar_cards, encode_radar_cards};

pub use legacy_player::{
    decode_player_dump_row, decode_player_row, decode_player_row_at, encode_black_ball_rewards,
    encode_charms, encode_intrinsic, encode_inventory, encode_item_time, encode_item_time_at,
    encode_items_bag, encode_items_body, encode_items_box, encode_location, encode_mabu_egg,
    encode_magic_tree, encode_main_task, encode_pet, encode_points, encode_skill_shortcuts,
    encode_skills, encode_social_contacts,
};

pub use mariadb_cli::MariaDbCliRepository;
pub use mongodb_repo::{MongoDbConfig, MongoDbRepository};
pub use nosql_player::encode_player_document;

use nro_domain::{
    AccountId, ClanId, Gender, ItemOption, ItemStack, ItemTemplateId, PlayerId, PlayerSnapshot,
};
use std::{
    collections::HashMap,
    fmt,
    path::PathBuf,
    sync::{Arc, RwLock},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthOutcome {
    Success(AccountRecord),
    PasswordMismatch,
    AccountNotFound,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountRecord {
    pub id: AccountId,
    pub username: String,
    pub banned: bool,
    pub active: bool,
    pub is_admin: bool,
    pub vip_level: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AdminAccountMutation {
    SetBan(bool),
    SetActive(bool),
    AdjustBalance { amount: i64 },
    BanIp { ip: String },
    BanCloneIps { threshold: usize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminAccountMutationResult {
    pub affected: usize,
    pub username: Option<String>,
    pub cash: Option<i64>,
    pub danap: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AccountRegistrationOutcome {
    Created(AccountRecord),
    UsernameTaken,
}

pub trait AccountRepository: Send + Sync {
    fn find_by_username(&self, username: &str) -> Result<Option<AccountRecord>, PersistenceError>;

    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError>;

    fn authenticate_detailed(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AuthOutcome, PersistenceError> {
        match self.authenticate(username, password)? {
            Some(account) => Ok(AuthOutcome::Success(account)),
            None => {
                if self.find_by_username(username)?.is_some() {
                    Ok(AuthOutcome::PasswordMismatch)
                } else {
                    Ok(AuthOutcome::AccountNotFound)
                }
            }
        }
    }

    fn admin_mutate_account(
        &self,
        username: Option<&str>,
        mutation: &AdminAccountMutation,
    ) -> Result<AdminAccountMutationResult, PersistenceError> {
        let _ = (username, mutation);
        Err(PersistenceError::Unavailable(
            "account administration is not supported by this repository".to_owned(),
        ))
    }

    fn update_login_metadata(
        &self,
        account_id: AccountId,
        server_login: i32,
        ip_address: Option<&str>,
        last_time_login: Option<&str>,
    ) -> Result<(), PersistenceError> {
        let _ = (account_id, server_login, ip_address, last_time_login);
        Ok(())
    }

    fn register_account(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AccountRegistrationOutcome, PersistenceError> {
        let _ = (username, password);
        Err(PersistenceError::Unavailable(
            "account registration is not supported by this repository".to_owned(),
        ))
    }
}

#[derive(Default)]
pub struct MemoryAccountRepository {
    accounts: RwLock<HashMap<String, (AccountRecord, String)>>,
}

impl fmt::Debug for MemoryAccountRepository {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryAccountRepository")
            .field(
                "account_count",
                &self
                    .accounts
                    .read()
                    .expect("memory repository poisoned")
                    .len(),
            )
            .finish()
    }
}

impl MemoryAccountRepository {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, account: AccountRecord, password: String) {
        let username_key = account.username.to_lowercase();
        self.accounts
            .write()
            .expect("memory repository poisoned")
            .insert(username_key, (account, password));
    }
}

impl AccountRepository for MemoryAccountRepository {
    fn find_by_username(&self, username: &str) -> Result<Option<AccountRecord>, PersistenceError> {
        Ok(self
            .accounts
            .read()
            .expect("memory repository poisoned")
            .get(&username.to_lowercase())
            .map(|(account, _)| account.clone()))
    }

    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError> {
        match self.authenticate_detailed(username, password)? {
            AuthOutcome::Success(record) => Ok(Some(record)),
            _ => Ok(None),
        }
    }

    fn authenticate_detailed(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AuthOutcome, PersistenceError> {
        let accounts = self.accounts.read().expect("memory repository poisoned");
        if let Some((record, expected)) = accounts.get(&username.to_lowercase()) {
            if expected == password {
                Ok(AuthOutcome::Success(record.clone()))
            } else {
                Ok(AuthOutcome::PasswordMismatch)
            }
        } else {
            Ok(AuthOutcome::AccountNotFound)
        }
    }
}

pub trait PlayerRepository: Send + Sync {
    fn load_by_account(
        &self,
        account_id: AccountId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError>;

    fn load_by_id(&self, player_id: PlayerId) -> Result<Option<PlayerSnapshot>, PersistenceError>;

    fn load_by_name(&self, name: &str) -> Result<Option<PlayerSnapshot>, PersistenceError>;

    fn save(&self, player: &PlayerSnapshot, expected_version: u64)
    -> Result<u64, PersistenceError>;

    fn save_batch(&self, players: &[(&PlayerSnapshot, u64)]) -> Vec<Result<u64, PersistenceError>> {
        players
            .iter()
            .map(|(player, expected_version)| self.save(player, *expected_version))
            .collect()
    }

    fn save_batch_atomic(
        &self,
        players: &[(&PlayerSnapshot, u64)],
    ) -> Result<Vec<u64>, PersistenceError> {
        let results = self.save_batch(players);
        let mut versions = Vec::with_capacity(results.len());
        for res in results {
            versions.push(res?);
        }
        Ok(versions)
    }

    fn create(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsignmentRecord {
    pub id: i32,
    pub player_id: PlayerId,
    pub tab: u8,
    pub item_id: ItemTemplateId,
    pub gold_price: i64,
    pub ruby_price: i64,
    pub quantity: i64,
    pub options: Vec<ItemOption>,
    pub listed_at_ms: u64,
    pub sold: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClanMemberRecord {
    pub id: PlayerId,
    pub name: String,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub role: u8,
    pub power: i64,
    pub donate: i32,
    pub receive_donate: i32,
    pub clan_point: i32,
    pub member_point: i32,
    pub join_time: i32,
    pub ask_pea_time: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClanRecord {
    pub id: ClanId,
    pub name: String,
    pub name2: String,
    pub slogan: String,
    pub img_id: u8,
    pub power_point: i64,
    pub max_member: u8,
    pub clan_point: i32,
    pub level: u8,
    pub members: Vec<ClanMemberRecord>,
    pub create_time: i32,
}

pub trait ClanRepository: Send + Sync {
    fn load_clans(&self) -> Result<Vec<ClanRecord>, PersistenceError>;
    fn save_clan(&self, clan: &ClanRecord) -> Result<ClanId, PersistenceError>;
    fn delete_clan(&self, clan_id: ClanId) -> Result<(), PersistenceError>;
    fn save_player_and_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan: &ClanRecord,
    ) -> Result<(u64, ClanId), PersistenceError>;
    fn save_player_and_delete_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan_id: ClanId,
    ) -> Result<u64, PersistenceError>;
}

pub trait ConsignmentRepository: Send + Sync {
    fn load_consignment(&self) -> Result<Vec<ConsignmentRecord>, PersistenceError>;

    fn save_consignment(&self, records: &[ConsignmentRecord]) -> Result<(), PersistenceError>;

    fn save_player_and_consignment(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        records: &[ConsignmentRecord],
    ) -> Result<u64, PersistenceError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewPlayer {
    pub account_id: AccountId,
    pub name: String,
    pub gender: Gender,
    pub head: i16,
}

const VIETNAMESE_PLAYER_NAME_LETTERS: &str = concat!(
    "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊ",
    "ÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ",
    "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩị",
    "òóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ",
);

fn is_supported_player_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || VIETNAMESE_PLAYER_NAME_LETTERS.contains(character)
        || matches!(character, ' ' | '_' | '-')
}

#[must_use]
pub fn player_name_key(name: &str) -> String {
    name.to_lowercase()
}

#[must_use]
pub fn player_names_equal(left: &str, right: &str) -> bool {
    player_name_key(left) == player_name_key(right)
}

impl NewPlayer {
    pub fn validate(&self) -> Result<(), PersistenceError> {
        let name_trimmed = self.name.trim();
        let name_length = name_trimmed.chars().count();
        if !(1..=30).contains(&name_length)
            || self.name != name_trimmed
            || self.name.contains("  ")
            || !name_trimmed.chars().all(is_supported_player_name_character)
        {
            return Err(PersistenceError::InvalidData(
                "player name must contain 1-30 letters, digits or single spaces".to_owned(),
            ));
        }
        if self.head < 0 {
            return Err(PersistenceError::InvalidData(
                "player head must be non-negative".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub enum PersistenceError {
    Unavailable(String),
    InvalidData(String),
    Conflict {
        player_id: PlayerId,
        expected: u64,
        actual: u64,
    },
    DuplicateName,
}

impl fmt::Display for PersistenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(formatter, "persistence unavailable: {reason}"),
            Self::InvalidData(reason) => write!(formatter, "invalid persisted data: {reason}"),
            Self::Conflict {
                player_id,
                expected,
                actual,
            } => write!(
                formatter,
                "player {player_id} version conflict: expected {expected}, actual {actual}"
            ),
            Self::DuplicateName => formatter.write_str("player name already exists"),
        }
    }
}

impl std::error::Error for PersistenceError {}

#[derive(Debug, Default)]
pub struct MemoryPlayerRepository {
    players: RwLock<HashMap<AccountId, PlayerSnapshot>>,
}

impl MemoryPlayerRepository {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, player: PlayerSnapshot) {
        self.players
            .write()
            .expect("memory repository poisoned")
            .insert(player.account_id, player);
    }
}

impl PlayerRepository for MemoryPlayerRepository {
    fn load_by_account(
        &self,
        account_id: AccountId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        Ok(self
            .players
            .read()
            .expect("memory repository poisoned")
            .get(&account_id)
            .cloned())
    }

    fn load_by_id(&self, player_id: PlayerId) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        Ok(self
            .players
            .read()
            .expect("memory repository poisoned")
            .values()
            .find(|player| player.id == player_id)
            .cloned())
    }

    fn load_by_name(&self, name: &str) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        Ok(self
            .players
            .read()
            .expect("memory repository poisoned")
            .values()
            .find(|player| player_names_equal(&player.name, name))
            .cloned())
    }

    fn save(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
    ) -> Result<u64, PersistenceError> {
        player
            .validate()
            .map_err(|error| PersistenceError::InvalidData(error.to_string()))?;
        let mut players = self.players.write().expect("memory repository poisoned");
        if let Some(current) = players.get(&player.account_id) {
            if current.version != expected_version {
                return Err(PersistenceError::Conflict {
                    player_id: player.id,
                    expected: expected_version,
                    actual: current.version,
                });
            }
        } else if expected_version != 0 {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: 0,
            });
        }
        let next_version = expected_version
            .checked_add(1)
            .ok_or_else(|| PersistenceError::InvalidData("version overflow".to_owned()))?;
        let mut next = player.clone();
        next.version = next_version;
        players.insert(next.account_id, next);
        Ok(next_version)
    }

    fn save_batch_atomic(
        &self,
        players: &[(&PlayerSnapshot, u64)],
    ) -> Result<Vec<u64>, PersistenceError> {
        if players.is_empty() {
            return Ok(Vec::new());
        }
        for (player, expected_version) in players {
            player
                .validate()
                .map_err(|error| PersistenceError::InvalidData(error.to_string()))?;
            if *expected_version == u64::MAX {
                return Err(PersistenceError::InvalidData("version overflow".to_owned()));
            }
        }
        let mut state = self.players.write().expect("memory repository poisoned");
        for (player, expected_version) in players {
            if let Some(current) = state.get(&player.account_id) {
                if current.version != *expected_version {
                    return Err(PersistenceError::Conflict {
                        player_id: player.id,
                        expected: *expected_version,
                        actual: current.version,
                    });
                }
            } else if *expected_version != 0 {
                return Err(PersistenceError::Conflict {
                    player_id: player.id,
                    expected: *expected_version,
                    actual: 0,
                });
            }
        }
        let mut next_versions = Vec::with_capacity(players.len());
        for (player, expected_version) in players {
            let next_version = expected_version + 1;
            let mut next = (*player).clone();
            next.version = next_version;
            state.insert(next.account_id, next);
            next_versions.push(next_version);
        }
        Ok(next_versions)
    }

    fn create(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError> {
        player.validate()?;
        let mut players = self.players.write().expect("memory repository poisoned");
        if players.contains_key(&player.account_id) {
            return Err(PersistenceError::InvalidData(
                "player already exists".to_owned(),
            ));
        }
        if players
            .values()
            .any(|existing| player_names_equal(&existing.name, &player.name))
        {
            return Err(PersistenceError::DuplicateName);
        }
        let id = PlayerId(
            players
                .values()
                .map(|existing| existing.id.0)
                .max()
                .unwrap_or_default()
                .checked_add(1)
                .ok_or_else(|| PersistenceError::InvalidData("player id overflow".to_owned()))?,
        );
        players.insert(player.account_id, new_player_snapshot(player, id));
        Ok(id)
    }
}

pub(crate) fn new_player_snapshot(player: &NewPlayer, id: PlayerId) -> PlayerSnapshot {
    let gender: i8 = match player.gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    };
    let base_health = if gender == 0 { 200 } else { 100 };
    let base_energy = if gender == 1 { 200 } else { 100 };
    PlayerSnapshot {
        id,
        account_id: player.account_id,
        clan_id: None,
        name: player.name.clone(),
        gender: player.gender,
        head: player.head,
        has_tennis_spaceship: false,
        account_protection_enabled: false,
        rebirth_count: 0,
        magic_tree: nro_domain::MagicTreeState::default(),
        charms: nro_domain::CharmState::default(),
        fusion_points: nro_domain::FusionPointBonuses::default(),
        intrinsic: nro_domain::IntrinsicState::default(),
        item_time: nro_domain::ItemTimeState::default(),
        map_id: nro_domain::MapId(39 + i16::from(gender)),
        zone_id: nro_domain::ZoneId(0),
        position: nro_domain::Position { x: 100, y: 384 },
        hp: base_health,
        max_hp: base_health,
        mp: base_energy,
        max_mp: base_energy,
        limit_power: 0,
        power: 2_000,
        potential: 2_000,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: base_health,
        base_mp: base_energy,
        base_damage: if gender == 2 { 15 } else { 10 },
        base_defense: 0,
        base_critical: 0,
        point_state: nro_domain::PointCalculationState::default(),
        activity_points: 0,
        gold: 2_000_000,
        gems: 1_000,
        ruby: 0,
        coupon: 0,
        event_currency: 0,
        event_points: nro_domain::EventPointState::default(),
        black_ball_rewards: nro_domain::BlackBallRewardState::default(),
        used_gift_codes: Vec::new(),
        radar_cards: Vec::new(),
        friends: Vec::new(),
        enemies: Vec::new(),
        equipment: starter_equipment(player.gender),
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        inventory: Vec::new(),
        inventory_capacity: 20,
        inventory_slot_created_at_ms: vec![0; 20],
        box_items: vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(12),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 14,
                param: 1,
            }],
            created_at_ms: 0,
        }],
        box_capacity: 20,
        box_slot_created_at_ms: vec![0; 20],
        main_task: nro_domain::MainTaskProgress::default(),
        mabu_egg: None,
        pet: None,
        skills: default_skills(player.gender),
        skill_shortcuts: default_skill_shortcuts(player.gender),
        selected_skill: Some(nro_domain::SkillTemplateId(match player.gender {
            Gender::Earth => 0,
            Gender::Namek => 2,
            Gender::Saiyan => 4,
        })),
        version: 0,
    }
}

fn default_skill_shortcuts(gender: Gender) -> [i8; 10] {
    let first = match gender {
        Gender::Earth => 4,
        Gender::Namek => 2,
        Gender::Saiyan => 0,
    };
    [first, -1, -1, -1, -1, -1, -1, -1, -1, -1]
}

fn starter_equipment(gender: Gender) -> Vec<ItemStack> {
    let (body_armor, body_pants, defense, pants_hp) = match gender {
        Gender::Earth => (0, 6, 2, 30),
        Gender::Namek => (1, 7, 2, 20),
        Gender::Saiyan => (2, 8, 3, 20),
    };
    vec![
        ItemStack {
            slot: 0,
            template_id: ItemTemplateId(body_armor),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 47,
                param: defense,
            }],
            created_at_ms: 0,
        },
        ItemStack {
            slot: 1,
            template_id: ItemTemplateId(body_pants),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 6,
                param: pants_hp,
            }],
            created_at_ms: 0,
        },
    ]
}

fn default_skills(gender: Gender) -> Vec<nro_domain::LearnedSkill> {
    let ids: &[i16] = match gender {
        Gender::Earth => &[0, 1, 6, 9, 10, 20, 22, 19],
        Gender::Namek => &[2, 3, 7, 11, 12, 17, 18, 19],
        Gender::Saiyan => &[4, 5, 8, 13, 14, 21, 23, 19],
    };
    ids.iter()
        .enumerate()
        .map(|(index, id)| nro_domain::LearnedSkill {
            template_id: nro_domain::SkillTemplateId(*id),
            point: u8::from(index == 0),
            last_used_at_ms: 0,
            current_level: 0,
        })
        .collect()
}

#[derive(Clone, Eq, PartialEq)]
pub struct MariaDbConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub executable: PathBuf,
    password: String,
}

impl MariaDbConfig {
    pub fn from_env() -> Result<Option<Self>, PersistenceError> {
        let Some(username) = env_optional("NRO_DB_USER")? else {
            return Ok(None);
        };
        Ok(Some(Self {
            host: env_optional("NRO_DB_HOST")?.unwrap_or_else(|| "127.0.0.1".to_owned()),
            port: env_optional("NRO_DB_PORT")?
                .map(|value| value.parse())
                .transpose()
                .map_err(|_| PersistenceError::InvalidData("NRO_DB_PORT must be a u16".to_owned()))?
                .unwrap_or(3306),
            database: env_optional("NRO_DB_NAME")?.unwrap_or_else(|| "nrochill".to_owned()),
            username,
            executable: env_optional("NRO_MARIADB_CLI")?.map_or_else(
                || PathBuf::from(r"C:\Program Files\MariaDB 10.11\bin\mariadb.exe"),
                PathBuf::from,
            ),
            password: env_optional("NRO_DB_PASSWORD")?.unwrap_or_default(),
        }))
    }

    #[must_use]
    pub(crate) fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for MariaDbConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MariaDbConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database", &self.database)
            .field("username", &self.username)
            .field("executable", &self.executable)
            .field("password", &"<redacted>")
            .finish()
    }
}

fn env_optional(name: &str) -> Result<Option<String>, PersistenceError> {
    match std::env::var(name) {
        Ok(value) if value.is_empty() => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(PersistenceError::InvalidData(format!("{name}: {error}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{Gender, MapId, Position, ZoneId};

    fn player() -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(1),
            account_id: AccountId(2),
            clan_id: None,
            name: "broly".to_owned(),
            gender: Gender::Saiyan,
            head: 6,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: nro_domain::MagicTreeState::default(),
            charms: nro_domain::CharmState::default(),
            fusion_points: nro_domain::FusionPointBonuses::default(),
            intrinsic: nro_domain::IntrinsicState::default(),
            item_time: nro_domain::ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position::default(),
            hp: 100,
            max_hp: 100,
            mp: 100,
            max_mp: 100,
            limit_power: 0,
            power: 1_000,
            potential: 0,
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
            event_points: nro_domain::EventPointState::default(),
            black_ball_rewards: nro_domain::BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            inventory: Vec::new(),
            inventory_capacity: 20,
            inventory_slot_created_at_ms: vec![0; 20],
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: nro_domain::MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        }
    }

    #[test]
    fn optimistic_save_detects_stale_snapshot() {
        let repository = MemoryPlayerRepository::new();
        let snapshot = player();
        assert_eq!(repository.save(&snapshot, 0).unwrap(), 1);
        assert!(matches!(
            repository.save(&snapshot, 0),
            Err(PersistenceError::Conflict { actual: 1, .. })
        ));
    }

    #[test]
    fn memory_account_lookup_matches_mariadb_case_insensitive_username_behavior() {
        let repository = MemoryAccountRepository::new();
        repository.insert(
            AccountRecord {
                id: AccountId(7),
                username: "TestUser".to_owned(),
                banned: false,
                active: true,
                is_admin: false,
                vip_level: 0,
            },
            "CaseSensitivePassword".to_owned(),
        );

        assert!(
            repository
                .authenticate("testuser", "CaseSensitivePassword")
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .authenticate("TESTUSER", "casesensitivepassword")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn new_players_start_at_first_main_task_for_every_gender() {
        let repository = MemoryPlayerRepository::new();
        for (gender_code, gender) in [Gender::Earth, Gender::Namek, Gender::Saiyan]
            .into_iter()
            .enumerate()
        {
            let account_id = AccountId(100 + i64::try_from(gender_code).unwrap());
            repository
                .create(&NewPlayer {
                    account_id,
                    name: format!("newplayer{gender_code}"),
                    gender,
                    head: 0,
                })
                .unwrap();
            let player = repository.load_by_account(account_id).unwrap().unwrap();

            assert_eq!(player.main_task.id, 0);
            assert_eq!(player.main_task.index, 0);
            assert_eq!(player.main_task.count, 0);
            assert_eq!(player.main_task.last_updated_at_ms, 0);
            assert_eq!(player.main_task.java_code(), Some(0));
            assert_eq!(player.map_id, nro_domain::MapId(39 + gender_code as i16));
        }
    }

    #[test]
    fn saving_existing_players_preserves_main_task_progress() {
        let repository = MemoryPlayerRepository::new();
        let account_id = AccountId(103);
        repository
            .create(&NewPlayer {
                account_id,
                name: "existingtask".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(account_id).unwrap().unwrap();
        player.main_task = nro_domain::MainTaskProgress {
            id: 21,
            index: 2,
            count: 3,
            last_updated_at_ms: 1_234,
        };
        repository.save(&player, player.version).unwrap();

        let loaded = repository.load_by_account(account_id).unwrap().unwrap();
        assert_eq!(loaded.main_task, player.main_task);
    }

    #[test]
    fn new_players_reserve_java_title_effect_slots() {
        let player = NewPlayer {
            account_id: AccountId(7),
            name: "effect-ready".to_owned(),
            gender: Gender::Earth,
            head: 0,
        };
        let snapshot = new_player_snapshot(&player, PlayerId(9));

        assert_eq!(snapshot.equipment_capacity, 13);
        assert_eq!(snapshot.equipment_slot_created_at_ms, [0; 13]);
    }

    #[test]
    fn memory_create_rejects_duplicate_account_and_case_insensitive_name() {
        let repository = MemoryPlayerRepository::new();
        let original = NewPlayer {
            account_id: AccountId(7),
            name: "PlayerA".to_owned(),
            gender: Gender::Earth,
            head: 0,
        };
        repository.create(&original).unwrap();

        let same_account = NewPlayer {
            account_id: original.account_id,
            name: "PlayerB".to_owned(),
            ..original.clone()
        };
        assert!(matches!(
            repository.create(&same_account),
            Err(PersistenceError::InvalidData(_))
        ));

        let same_name = NewPlayer {
            account_id: AccountId(8),
            name: "playera".to_owned(),
            ..original
        };
        assert!(matches!(
            repository.create(&same_name),
            Err(PersistenceError::DuplicateName)
        ));
    }

    #[test]
    fn player_name_validation_accepts_vietnamese_letters() {
        let valid = NewPlayer {
            account_id: AccountId(7),
            name: "TrầnCường".to_owned(),
            gender: Gender::Earth,
            head: 0,
        };
        assert!(valid.validate().is_ok());

        let valid_space = NewPlayer {
            name: "Trần Quang Cường".to_owned(),
            ..valid.clone()
        };
        assert!(valid_space.validate().is_ok());

        for invalid_name in ["Đức!Anh", "  Trần Cường", "Trần  Cường", "玩家角色名"]
        {
            let invalid = NewPlayer {
                name: invalid_name.to_owned(),
                ..valid.clone()
            };
            assert!(matches!(
                invalid.validate(),
                Err(PersistenceError::InvalidData(_))
            ));
        }
    }

    #[test]
    fn memory_create_rejects_vietnamese_name_with_different_case() {
        let repository = MemoryPlayerRepository::new();
        let original = NewPlayer {
            account_id: AccountId(7),
            name: "TrầnAnh".to_owned(),
            gender: Gender::Earth,
            head: 0,
        };
        repository.create(&original).unwrap();

        let duplicate = NewPlayer {
            account_id: AccountId(8),
            name: "trầnanh".to_owned(),
            ..original
        };
        assert!(matches!(
            repository.create(&duplicate),
            Err(PersistenceError::DuplicateName)
        ));
    }
}

#[derive(Debug, Default)]
pub struct MemoryGameRepository {
    pub accounts: MemoryAccountRepository,
    pub players: MemoryPlayerRepository,
}

impl MemoryGameRepository {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn save_player_and_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan: &ClanRecord,
    ) -> Result<(u64, ClanId), PersistenceError> {
        let clan_id = if clan.id.0 < 0 { ClanId(1) } else { clan.id };
        let mut p = player.clone();
        if clan.id.0 < 0 {
            p.clan_id = Some(clan_id);
        } else {
            if let Some(player_clan_id) = player.clan_id {
                if player_clan_id != clan_id {
                    return Err(PersistenceError::InvalidData(
                        "player.clan_id does not match the clan being saved".to_owned(),
                    ));
                }
            }
            p.clan_id = player.clan_id;
        }
        let new_v = self.players.save(&p, expected_version)?;
        Ok((new_v, clan_id))
    }

    pub fn save_player_and_delete_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        _clan_id: ClanId,
    ) -> Result<u64, PersistenceError> {
        let mut p = player.clone();
        p.clan_id = None;
        self.players.save(&p, expected_version)
    }
}

#[derive(Debug)]
pub enum GameRepository {
    MariaDb(MariaDbCliRepository),
    MongoDb(Box<MongoDbRepository>),
    Memory(Arc<MemoryGameRepository>),
}

impl GameRepository {
    pub fn compact_players(&self) -> Result<(), PersistenceError> {
        match self {
            Self::MongoDb(repo) => repo.compact_players(),
            _ => Ok(()),
        }
    }
}

impl AccountRepository for GameRepository {
    fn find_by_username(&self, username: &str) -> Result<Option<AccountRecord>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.find_by_username(username),
            Self::MongoDb(repo) => repo.find_by_username(username),
            Self::Memory(repo) => repo.accounts.find_by_username(username),
        }
    }

    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.authenticate(username, password),
            Self::MongoDb(repo) => repo.authenticate(username, password),
            Self::Memory(repo) => repo.accounts.authenticate(username, password),
        }
    }

    fn admin_mutate_account(
        &self,
        username: Option<&str>,
        mutation: &AdminAccountMutation,
    ) -> Result<AdminAccountMutationResult, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.admin_mutate_account(username, mutation),
            Self::MongoDb(repo) => repo.admin_mutate_account(username, mutation),
            Self::Memory(_) => Err(PersistenceError::Unavailable(
                "admin mutation not supported in memory repo".to_owned(),
            )),
        }
    }

    fn update_login_metadata(
        &self,
        account_id: AccountId,
        server_login: i32,
        ip_address: Option<&str>,
        last_time_login: Option<&str>,
    ) -> Result<(), PersistenceError> {
        match self {
            Self::MariaDb(repo) => {
                repo.update_login_metadata(account_id, server_login, ip_address, last_time_login)
            }
            Self::MongoDb(repo) => {
                repo.update_login_metadata(account_id, server_login, ip_address, last_time_login)
            }
            Self::Memory(_) => Ok(()),
        }
    }

    fn register_account(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AccountRegistrationOutcome, PersistenceError> {
        match self {
            Self::MongoDb(repo) => repo.register_account(username, password),
            Self::MariaDb(_) => Err(PersistenceError::Unavailable(
                "MariaDB account registration via game packet not supported".to_owned(),
            )),
            Self::Memory(_) => Err(PersistenceError::Unavailable(
                "Memory account registration not supported".to_owned(),
            )),
        }
    }
}

impl PlayerRepository for GameRepository {
    fn load_by_account(
        &self,
        account_id: AccountId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.load_by_account(account_id),
            Self::MongoDb(repo) => repo.load_by_account(account_id),
            Self::Memory(repo) => repo.players.load_by_account(account_id),
        }
    }

    fn load_by_id(&self, player_id: PlayerId) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.load_by_id(player_id),
            Self::MongoDb(repo) => repo.load_by_id(player_id),
            Self::Memory(repo) => repo.players.load_by_id(player_id),
        }
    }

    fn load_by_name(&self, name: &str) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.load_by_name(name),
            Self::MongoDb(repo) => repo.load_by_name(name),
            Self::Memory(repo) => repo.players.load_by_name(name),
        }
    }

    fn save(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
    ) -> Result<u64, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.save(player, expected_version),
            Self::MongoDb(repo) => repo.save(player, expected_version),
            Self::Memory(repo) => repo.players.save(player, expected_version),
        }
    }

    fn save_batch(&self, players: &[(&PlayerSnapshot, u64)]) -> Vec<Result<u64, PersistenceError>> {
        match self {
            Self::MariaDb(repo) => repo.save_batch(players),
            Self::MongoDb(repo) => repo.save_batch(players),
            Self::Memory(repo) => repo.players.save_batch(players),
        }
    }

    fn save_batch_atomic(
        &self,
        players: &[(&PlayerSnapshot, u64)],
    ) -> Result<Vec<u64>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.save_batch_atomic(players),
            Self::MongoDb(repo) => repo.save_batch_atomic(players),
            Self::Memory(repo) => repo.players.save_batch_atomic(players),
        }
    }

    fn create(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.create(player),
            Self::MongoDb(repo) => repo.create(player),
            Self::Memory(repo) => repo.players.create(player),
        }
    }
}

impl ConsignmentRepository for GameRepository {
    fn load_consignment(&self) -> Result<Vec<ConsignmentRecord>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.load_consignment(),
            Self::MongoDb(repo) => repo.load_consignment(),
            Self::Memory(_) => Ok(Vec::new()),
        }
    }

    fn save_consignment(&self, records: &[ConsignmentRecord]) -> Result<(), PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.save_consignment(records),
            Self::MongoDb(repo) => repo.save_consignment(records),
            Self::Memory(_) => Ok(()),
        }
    }

    fn save_player_and_consignment(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        records: &[ConsignmentRecord],
    ) -> Result<u64, PersistenceError> {
        match self {
            Self::MariaDb(repo) => {
                repo.save_player_and_consignment(player, expected_version, records)
            }
            Self::MongoDb(repo) => {
                repo.save_player_and_consignment(player, expected_version, records)
            }
            Self::Memory(repo) => repo.players.save(player, expected_version),
        }
    }
}

impl ClanRepository for GameRepository {
    fn load_clans(&self) -> Result<Vec<ClanRecord>, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.load_clans(),
            Self::MongoDb(repo) => repo.load_clans(),
            Self::Memory(_) => Ok(Vec::new()),
        }
    }

    fn save_clan(&self, clan: &ClanRecord) -> Result<ClanId, PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.save_clan(clan),
            Self::MongoDb(repo) => repo.save_clan(clan),
            Self::Memory(_) => Ok(clan.id),
        }
    }

    fn delete_clan(&self, clan_id: ClanId) -> Result<(), PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.delete_clan(clan_id),
            Self::MongoDb(repo) => repo.delete_clan(clan_id),
            Self::Memory(_) => Ok(()),
        }
    }

    fn save_player_and_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan: &ClanRecord,
    ) -> Result<(u64, ClanId), PersistenceError> {
        match self {
            Self::MariaDb(repo) => repo.save_player_and_clan(player, expected_version, clan),
            Self::MongoDb(repo) => repo.save_player_and_clan(player, expected_version, clan),
            Self::Memory(repo) => repo.save_player_and_clan(player, expected_version, clan),
        }
    }

    fn save_player_and_delete_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan_id: ClanId,
    ) -> Result<u64, PersistenceError> {
        match self {
            Self::MariaDb(repo) => {
                repo.save_player_and_delete_clan(player, expected_version, clan_id)
            }
            Self::MongoDb(repo) => {
                repo.save_player_and_delete_clan(player, expected_version, clan_id)
            }
            Self::Memory(repo) => {
                repo.save_player_and_delete_clan(player, expected_version, clan_id)
            }
        }
    }
}
