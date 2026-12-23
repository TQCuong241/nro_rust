//! Core game types that do not depend on network or persistence details.

mod beerus_set;
mod clan;
mod combat;
mod cooler_capsule;
pub mod costume_awakening;
mod inventory;
mod npoint;
mod radar;
mod rebirth;
pub mod santa_consumables;
mod senzu_bean;
mod training_armor;
pub mod van_hon_phien;
pub mod world_boss_rewards;

pub use beerus_set::{BEERUS_SET_OPTION_IDS, beerus_set_bonus_percent, beerus_set_piece_count};
pub use clan::ClanBonuses;
pub use cooler_capsule::{
    CAPSULE_2_BUFF_IDS, CAPSULE_2_CRYSTALS, CAPSULE_2_DROP_PER_THOUSAND, CAPSULE_2_ICON_ID,
    CAPSULE_2_MAX_GOLD, CAPSULE_2_MIN_GOLD, CAPSULE_2_TEMPLATE_ID, CAPSULE_DETECTOR_2_ICON_ID,
    CAPSULE_DETECTOR_2_PRICE, CAPSULE_DETECTOR_2_TEMPLATE_ID, COOLER_BUNMA_MAP_ID,
    COOLER_BUNMA_NPC_ID, COOLER_BUNMA_SHOP_ID, COOLER_BUNMA_SHOP_TAB_ID, is_cold_planet_map,
};
pub use npoint::{FusionPointBonuses, PointCalculationState, PointRecoveryRates};
pub use radar::{MAX_RADAR_CARDS, MAX_RADAR_LEVEL, RadarCard, RadarOption};
pub use rebirth::{MAX_REBIRTHS, REBIRTH_BONUS_PERCENT, REBIRTH_REQUIRED_POWER, RebirthError};
pub use senzu_bean::{
    SENZU_BEAN_11_BUFF_DURATION_MS, SENZU_BEAN_11_BUFF_PERCENT, SENZU_BEAN_11_ICON_ID,
    SENZU_BEAN_11_RECOVERY, SENZU_BEAN_11_TEMPLATE_ID, SENZU_BEAN_11_TREE_ICON_ID,
};
pub use training_armor::{
    MAX_TRAINING_ARMOR_MINUTES,
    TRAINING_ARMOR_4_ICON_ID, TRAINING_ARMOR_4_TEMPLATE_ID, TRAINING_ARMOR_5_ICON_ID,
    TRAINING_ARMOR_5_TEMPLATE_ID, TrainingArmorLocation,
};

pub use combat::{
    ActiveSkill, CombatError, CombatStats, DamageResult, JAVA_COOLDOWN_TOLERANCE_MS, ManaUseType,
    SkillSpec, apply_java_damage_variance, calculate_java_damage,
    calculate_java_teleport_base_damage, calculate_java_teleport_damage,
};
pub use inventory::{
    CRYSTAL_STAR_COUNT_OPTION_ID, Currency, DEFAULT_ITEM_STACK_LIMIT,
    EQUIPMENT_STAR_COUNT_OPTION_ID, EconomyError, GOOD_CHILD_TICKET_TEMPLATE_ID, Inventory,
    InventoryItem, ItemOption, MAX_EQUIPMENT_STARS, ShopOffer, Wallet, buy_item,
    buy_item_with_item_payment, cap_equipment_star_options, combine_items,
    equipment_star_param_within_limit, is_equipment_star_option, options_equivalent, sell_item,
    trade_items,
};

use std::fmt;

pub const MAX_GAME_VALUE: i64 = 2_000_000_000_000;
pub const CHILL_COIN_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1705);

#[must_use]
pub const fn item_stack_limit(template_id: ItemTemplateId) -> i64 {
    match template_id.0 {
        1705 => MAX_GAME_VALUE,
        457 => 100_000_000,
        _ => DEFAULT_ITEM_STACK_LIMIT,
    }
}

macro_rules! id_type {
    ($name:ident, $inner:ty) => {
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(pub $inner);

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
}

id_type!(AccountId, i64);
id_type!(PlayerId, i64);
id_type!(ClanId, i64);
id_type!(MapId, i16);
id_type!(ZoneId, i16);
id_type!(ItemTemplateId, i16);
id_type!(SkillTemplateId, i16);
pub const SKILL_TAI_TAO_NANG_LUONG: SkillTemplateId = SkillTemplateId(8);
id_type!(MobTemplateId, i16);
id_type!(NpcTemplateId, i16);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LearnedSkill {
    pub template_id: SkillTemplateId,
    pub point: u8,
    pub last_used_at_ms: u64,
    pub current_level: i16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Position {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gender {
    Earth,
    Namek,
    Saiyan,
}

#[must_use]
pub const fn is_home_map(map_id: MapId) -> bool {
    matches!(map_id.0, 21..=23)
}

#[must_use]
pub const fn home_map_for_gender(gender: Gender) -> MapId {
    match gender {
        Gender::Earth => MapId(21),
        Gender::Namek => MapId(22),
        Gender::Saiyan => MapId(23),
    }
}

impl TryFrom<i8> for Gender {
    type Error = DomainError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Earth),
            1 => Ok(Self::Namek),
            2 => Ok(Self::Saiyan),
            _ => Err(DomainError::InvalidGender(value)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i8)]
pub enum PetStatus {
    Follow = 0,
    Protect = 1,
    Attack = 2,
    GoHome = 3,
    Fusion = 4,
    Htvv = 5,
}

impl TryFrom<i8> for PetStatus {
    type Error = DomainError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Follow),
            1 => Ok(Self::Protect),
            2 => Ok(Self::Attack),
            3 => Ok(Self::GoHome),
            4 => Ok(Self::Fusion),
            5 => Ok(Self::Htvv),
            _ => Err(DomainError::InvalidPetStatus(value)),
        }
    }
}

impl From<PetStatus> for i8 {
    fn from(status: PetStatus) -> Self {
        status as i8
    }
}

impl PetStatus {
    #[must_use]
    pub const fn is_world_present(self) -> bool {
        matches!(self, Self::Follow | Self::Protect | Self::Attack)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    InvalidGender(i8),
    InvalidPetStatus(i8),
    InvalidName,
    InvalidQuantity,
    InsufficientFunds,
    InventoryFull,
    ArithmeticOverflow,
}

impl fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGender(value) => write!(formatter, "Hành tinh không hợp lệ: {value}"),
            Self::InvalidPetStatus(value) => {
                write!(formatter, "Trạng thái đệ tử không hợp lệ: {value}")
            }
            Self::InvalidName => formatter.write_str("Tên nhân vật không hợp lệ"),
            Self::InvalidQuantity => formatter.write_str("Số lượng không hợp lệ"),
            Self::InsufficientFunds => formatter.write_str("Bạn không đủ tiền"),
            Self::InventoryFull => formatter.write_str("Hành trang đã đầy"),
            Self::ArithmeticOverflow => formatter.write_str("Giá trị vượt quá giới hạn cho phép"),
        }
    }
}

impl std::error::Error for DomainError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemStack {
    pub slot: u16,
    pub template_id: ItemTemplateId,
    pub quantity: i64,
    pub options: Vec<ItemOption>,
    pub created_at_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DerivedPlayerStats {
    pub max_hp: i64,
    pub max_mp: i64,
    pub attack: i64,
    pub defense: i64,
    pub critical: i64,
}

impl DerivedPlayerStats {
    #[must_use]
    pub fn capped(mut self) -> Self {
        self.max_hp = self.max_hp.clamp(1, MAX_GAME_VALUE);
        self.max_mp = self.max_mp.clamp(1, MAX_GAME_VALUE);
        self.attack = self.attack.clamp(0, MAX_GAME_VALUE);
        self.defense = self.defense.clamp(0, MAX_GAME_VALUE);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MainTaskProgress {
    pub id: i16,
    pub index: u8,
    pub count: i16,
    pub last_updated_at_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MabuEggState {
    pub created_at_ms: u64,
    pub incubation_ms: u64,
}

const LEGACY_ITEM_TIME_FIELDS: usize = 36;
#[cfg(test)]
const ITEM_TIME_CAPSULE_DETECTOR_INDEX: usize = 11;
const ITEM_TIME_TDLT_INDEX: usize = 16;
#[cfg(test)]
const ITEM_TIME_DEMON_TAIL_INDEX: usize = 19;
const ITEM_TIME_RX_INDEX: usize = 20;
#[cfg(test)]
const ITEM_TIME_DISCIPLE_DOUBLE_INDEX: usize = 25;
#[cfg(test)]
const ITEM_TIME_MASK_INDEX: usize = 26;
const ITEM_TIME_ICON_INDICES: [usize; 4] = [13, 15, 22, 28];
pub const LEGACY_TIMED_ITEM_DURATION_MS: u64 = 30 * 60 * 1_000;
pub const BLACK_BALL_BLESSING_DURATION_MS: u64 = 30 * 60 * 1_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlackBallBlessing {
    HpMpX3,
    HpMpX5,
    HpMpX7,
    DamageX3,
    DamageX5,
}

impl BlackBallBlessing {
    #[must_use]
    pub const fn hp_mp_multiplier(self) -> u8 {
        match self {
            Self::HpMpX3 => 3,
            Self::HpMpX5 => 5,
            Self::HpMpX7 => 7,
            Self::DamageX3 | Self::DamageX5 => 1,
        }
    }

    #[must_use]
    pub const fn damage_multiplier(self) -> u8 {
        match self {
            Self::DamageX3 => 3,
            Self::DamageX5 => 5,
            Self::HpMpX3 | Self::HpMpX5 | Self::HpMpX7 => 1,
        }
    }
}

/// Stable slots from Java's persisted `data_item_time` array.
///
/// The enum deliberately excludes minute-based auto-training and dragon-bone
/// timers so every value exposed here uses milliseconds.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LegacyItemTimeEffect {
    Blood,
    SuperBlood,
    Energy,
    SuperEnergy,
    CellArmor,
    SuperCellArmor,
    Rage,
    SuperRage,
    Anonymous,
    SuperAnonymous,
    PowerUnlock,
    CapsuleDetector,
    SecondaryDetector,
    Meal,
    Commeson,
    MabuBattleProtection,
    DemonTail,
    Meal2,
    RiceCooker,
    DiscipleDouble,
    Mask,
    Meal3,
    PeachPreserve,
    ApricotPreserve,
    BanhTet,
    BanhChung,
    Clover,
    SenzuBean11,
    EquipmentDropTicket,
}

impl LegacyItemTimeEffect {
    #[must_use]
    const fn index(self) -> usize {
        match self {
            Self::Blood => 0,
            Self::SuperBlood => 1,
            Self::Energy => 2,
            Self::SuperEnergy => 3,
            Self::CellArmor => 4,
            Self::SuperCellArmor => 5,
            Self::Rage => 6,
            Self::SuperRage => 7,
            Self::Anonymous => 8,
            Self::SuperAnonymous => 9,
            Self::PowerUnlock => 10,
            Self::CapsuleDetector => 11,
            Self::SecondaryDetector => 12,
            Self::Meal => 14,
            Self::Commeson => 17,
            Self::MabuBattleProtection => 18,
            Self::DemonTail => 19,
            Self::Meal2 => 21,
            Self::RiceCooker => 24,
            Self::DiscipleDouble => 25,
            Self::Mask => 26,
            Self::Meal3 => 27,
            Self::PeachPreserve => 29,
            Self::ApricotPreserve => 30,
            Self::BanhTet => 31,
            Self::BanhChung => 32,
            Self::Clover => 33,
            Self::SenzuBean11 => 34,
            Self::EquipmentDropTicket => 35,
        }
    }

    #[must_use]
    const fn icon_index(self) -> Option<usize> {
        match self {
            Self::Meal => Some(15),
            Self::Meal2 => Some(22),
            Self::Meal3 => Some(28),
            _ => None,
        }
    }
}

pub const TECHNIQUE_FRAGMENT_COUNT: usize = 4;
pub const TECHNIQUE_AFFIX_COUNT: usize = 3;
pub const TECHNIQUE_STORAGE_VERSION: i64 = 2;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum TechniqueCore {
    #[default]
    None = 0,
    Destruction = 1,
    Light = 2,
    Truth = 3,
    Rage = 4,
    Rebirth = 5,
    Enlightenment = 6,
    GoldenMoney = 7,
    Combo = 8,
}

impl TryFrom<u8> for TechniqueCore {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Destruction),
            2 => Ok(Self::Light),
            3 => Ok(Self::Truth),
            4 => Ok(Self::Rage),
            5 => Ok(Self::Rebirth),
            6 => Ok(Self::Enlightenment),
            7 => Ok(Self::GoldenMoney),
            8 => Ok(Self::Combo),
            _ => Err(DomainError::InvalidQuantity),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum FragmentStat {
    #[default]
    Empty = 0,
    BaseHpPercent = 1,
    BaseMpPercent = 2,
    AttackPercent = 3,
    CriticalDamagePercent = 4,
    CriticalChance = 5,
    HpLeechPercent = 6,
    MpLeechPercent = 7,
    DamageReductionPercent = 8,
    DodgeChance = 9,
    ReflectDamagePercent = 10,
}

impl TryFrom<u8> for FragmentStat {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Empty),
            1 => Ok(Self::BaseHpPercent),
            2 => Ok(Self::BaseMpPercent),
            3 => Ok(Self::AttackPercent),
            4 => Ok(Self::CriticalDamagePercent),
            5 => Ok(Self::CriticalChance),
            6 => Ok(Self::HpLeechPercent),
            7 => Ok(Self::MpLeechPercent),
            8 => Ok(Self::DamageReductionPercent),
            9 => Ok(Self::DodgeChance),
            10 => Ok(Self::ReflectDamagePercent),
            _ => Err(DomainError::InvalidQuantity),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum FragmentQuality {
    #[default]
    White = 0,
    Green = 1,
    Blue = 2,
    Purple = 3,
    Orange = 4,
    Red = 5,
}

impl TryFrom<u8> for FragmentQuality {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::White),
            1 => Ok(Self::Green),
            2 => Ok(Self::Blue),
            3 => Ok(Self::Purple),
            4 => Ok(Self::Orange),
            5 => Ok(Self::Red),
            _ => Err(DomainError::InvalidQuantity),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FragmentAffix {
    pub stat: FragmentStat,
    /// Percentage in tenths: 1 = 0.1%, 30 = 3.0%.
    pub value: i16,
    pub quality: FragmentQuality,
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TechniqueFragment {
    pub reroll_count: u16,
    pub affixes: [FragmentAffix; TECHNIQUE_AFFIX_COUNT],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TechniqueState {
    pub core: TechniqueCore,
    pub fragments: [TechniqueFragment; TECHNIQUE_FRAGMENT_COUNT],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IntrinsicBonuses {
    pub id: i16,
    pub param1: i16,
}

impl IntrinsicBonuses {
    #[must_use]
    pub fn damage_percent(self, skill: SkillTemplateId, is_monkey: bool) -> i16 {
        if matches!(
            (self.id, skill.0),
            (1, 0) | (2, 1) | (8, 2) | (9, 3) | (13, 17) | (16, 4) | (17, 5)
        ) || (self.id == 18 && is_monkey)
        {
            self.param1.max(0)
        } else {
            0
        }
    }

    #[must_use]
    pub fn cooldown_reduction_percent(self, skill: SkillTemplateId) -> i16 {
        if matches!(
            (self.id, skill.0),
            (3, 6)
                | (4, 10)
                | (5 | 15 | 20, 19)
                | (10, 7)
                | (11, 11)
                | (12, 12)
                | (19, 14)
                | (21, 21)
        ) {
            self.param1.clamp(0, 100)
        } else {
            0
        }
    }

    #[must_use]
    pub fn next_attack_percent(self, skill: SkillTemplateId) -> i16 {
        if matches!((self.id, skill.0), (6, 20) | (7, 22) | (14, 18) | (22, 23)) {
            self.param1.max(0)
        } else {
            0
        }
    }

    #[must_use]
    pub fn guarantees_critical(self, hp: i64, max_hp: i64) -> bool {
        self.id == 25
            && max_hp > 0
            && self.param1 > 0
            && i128::from(hp) * 100 <= i128::from(max_hp) * i128::from(self.param1)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TechniqueBonuses {
    pub intrinsic: IntrinsicBonuses,
    pub base_hp_percent: i16,
    pub base_mp_percent: i16,
    pub attack_percent: i16,
    pub critical_damage_percent: i16,
    pub critical_chance: i16,
    pub hp_leech_percent: i16,
    pub mp_leech_percent: i16,
    pub damage_reduction_percent: i16,
    pub dodge_chance: i16,
    pub reflect_damage_percent: i16,
    pub boss_damage_percent: i16,
    pub mob_damage_percent: i16,
}

/// Runtime effects granted by activation equipment in body slots 0 through 4.
/// Values mirror the legacy Java set counters while keeping combat consumers
/// independent from item-option IDs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ActivationSetBonuses {
    pub max_hp_percent: i16,
    pub max_mp_percent: i16,
    pub attack_percent: i16,
    pub critical_percent: i16,
    /// Extra critical damage in whole percentages.
    pub critical_damage_percent: i16,
    pub damage_reduction_percent: i16,
    pub luck_bonus: i16,
    pub gold_drop_percent: i16,
    pub potential_multiplier: i16,
    pub solar_flare_duration_percent: i16,
    pub solar_flare_immune: bool,
    pub monkey_duration_percent: i16,
    pub self_destruct_range_bonus: i16,
    pub kaioken_hp_cost_percent: i16,
    pub masenko_cooldown_reduction_percent: i16,
    pub frieza_cooldown_reduction_percent: i16,
    pub all_skill_cooldown_reduction_percent: i16,
    pub punch_max_hp_percent: i16,
    pub immortal_egg_minion: bool,
    pub champa_registered: bool,
    dragon_punch_damage_percent: i16,
    kamejoko_damage_percent: i16,
    galick_damage_percent: i16,
    atomic_damage_percent: i16,
    makankosappo_damage_percent: i16,
    masenko_damage_percent: i16,
    chain_damage_percent: i16,
    kaioken_damage_percent: i16,
    self_destruct_damage_percent: i16,
    spirit_bomb_damage_percent: i16,
    egg_minion_damage_percent: i16,
    lien_hoan_damage_percent: i16,
    skill_visuals: u8,
}

impl ActivationSetBonuses {
    #[must_use]
    pub const fn skill_visuals(self) -> u8 {
        self.skill_visuals
    }

    #[must_use]
    pub const fn skill_damage_percent(self, skill: SkillTemplateId) -> i16 {
        match skill.0 {
            0 => self.dragon_punch_damage_percent,
            1 => self.kamejoko_damage_percent,
            2 => self.lien_hoan_damage_percent,
            3 => self.masenko_damage_percent,
            4 => self.galick_damage_percent,
            5 => self.atomic_damage_percent,
            9 => self.kaioken_damage_percent,
            10 => self.spirit_bomb_damage_percent,
            11 => self.makankosappo_damage_percent,
            12 => self.egg_minion_damage_percent,
            14 => self.self_destruct_damage_percent,
            17 => self.chain_damage_percent,
            _ => 0,
        }
    }

    #[must_use]
    pub const fn cooldown_reduction_percent(&self, skill: SkillTemplateId) -> i16 {
        let base = match skill.0 {
            1 | 5 => self.frieza_cooldown_reduction_percent,
            3 => {
                if self.frieza_cooldown_reduction_percent > 0 {
                    self.frieza_cooldown_reduction_percent
                } else {
                    self.masenko_cooldown_reduction_percent
                }
            }
            _ => 0,
        };
        let total = base.saturating_add(self.all_skill_cooldown_reduction_percent);
        if total > 80 { 80 } else { total }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IntrinsicState {
    pub id: i16,
    pub param1: i16,
    pub param2: i16,
    pub count_open: u8,
    pub effect_active: bool,
    pub skill_id: i32,
    pub cooldown_ms: i32,
    pub last_used_at_ms: u64,
    pub technique: TechniqueState,
}

impl IntrinsicState {
    #[must_use]
    pub const fn progression_bonus_percent(self) -> i16 {
        let legacy = if self.id == 24 && self.param1 > 0 {
            self.param1
        } else {
            0
        };
        legacy.saturating_add(
            if matches!(self.technique.core, TechniqueCore::Enlightenment) {
                50
            } else {
                0
            },
        )
    }

    #[must_use]
    pub const fn dropped_gold_bonus_percent(self) -> i16 {
        let legacy = if self.id == 23 && self.param1 > 0 {
            self.param1
        } else {
            0
        };
        legacy.saturating_add(
            if matches!(self.technique.core, TechniqueCore::GoldenMoney) {
                50
            } else {
                0
            },
        )
    }

    #[must_use]
    pub fn technique_bonuses(self) -> TechniqueBonuses {
        let mut bonuses = TechniqueBonuses {
            intrinsic: IntrinsicBonuses {
                id: self.id,
                param1: self.param1,
            },
            ..TechniqueBonuses::default()
        };
        for affix in self
            .technique
            .fragments
            .iter()
            .flat_map(|fragment| fragment.affixes)
        {
            let value = affix.value.max(0);
            match affix.stat {
                FragmentStat::Empty => {}
                FragmentStat::BaseHpPercent => {
                    bonuses.base_hp_percent = bonuses.base_hp_percent.saturating_add(value);
                }
                FragmentStat::BaseMpPercent => {
                    bonuses.base_mp_percent = bonuses.base_mp_percent.saturating_add(value);
                }
                FragmentStat::AttackPercent => {
                    bonuses.attack_percent = bonuses.attack_percent.saturating_add(value);
                }
                FragmentStat::CriticalDamagePercent => {
                    bonuses.critical_damage_percent =
                        bonuses.critical_damage_percent.saturating_add(value);
                }
                FragmentStat::CriticalChance => {
                    bonuses.critical_chance = bonuses.critical_chance.saturating_add(value);
                }
                FragmentStat::HpLeechPercent => {
                    bonuses.hp_leech_percent = bonuses.hp_leech_percent.saturating_add(value);
                }
                FragmentStat::MpLeechPercent => {
                    bonuses.mp_leech_percent = bonuses.mp_leech_percent.saturating_add(value);
                }
                FragmentStat::DamageReductionPercent => {
                    bonuses.damage_reduction_percent =
                        bonuses.damage_reduction_percent.saturating_add(value);
                }
                FragmentStat::DodgeChance => {
                    bonuses.dodge_chance = bonuses.dodge_chance.saturating_add(value);
                }
                FragmentStat::ReflectDamagePercent => {
                    bonuses.reflect_damage_percent =
                        bonuses.reflect_damage_percent.saturating_add(value);
                }
            }
        }
        bonuses.base_hp_percent = bonuses.base_hp_percent.min(600);
        bonuses.base_mp_percent = bonuses.base_mp_percent.min(600);
        bonuses.attack_percent = bonuses.attack_percent.min(600);
        bonuses.critical_damage_percent = bonuses.critical_damage_percent.min(750);
        bonuses.critical_chance = bonuses.critical_chance.min(300);
        bonuses.hp_leech_percent = bonuses.hp_leech_percent.min(200);
        bonuses.mp_leech_percent = bonuses.mp_leech_percent.min(200);
        bonuses.damage_reduction_percent = bonuses.damage_reduction_percent.min(350);
        bonuses.dodge_chance = bonuses.dodge_chance.min(250);
        bonuses.reflect_damage_percent = bonuses.reflect_damage_percent.min(250);
        bonuses
    }

    #[must_use]
    pub const fn core_damage_percent(self, skill: SkillTemplateId) -> i16 {
        match (self.technique.core, skill.0) {
            (TechniqueCore::Destruction, 14)
            | (TechniqueCore::Light, 3 | 11)
            | (TechniqueCore::Truth, 1)
            | (TechniqueCore::Combo, 17 | 25) => 150,
            _ => 0,
        }
    }

    #[must_use]
    pub const fn core_cooldown_reduction_percent(self, skill: SkillTemplateId) -> i16 {
        if matches!(self.technique.core, TechniqueCore::Rebirth) && matches!(skill.0, 6 | 7) {
            50
        } else {
            0
        }
    }

    #[must_use]
    pub const fn healing_bonus_percent(self) -> i16 {
        if matches!(self.technique.core, TechniqueCore::Rebirth) {
            50
        } else {
            0
        }
    }

    #[must_use]
    pub const fn guarantees_low_hp_critical(self, hp: i64, max_hp: i64) -> bool {
        matches!(self.technique.core, TechniqueCore::Rage)
            && max_hp > 0
            && hp.saturating_mul(100) <= max_hp.saturating_mul(30)
    }
}

/// Persisted Karin / Kami / Kaio practice progression, offline auto-train,
/// Super Divine Water one-time guard, CDRD state, and Lucky Spin counters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PracticeState {
    /// Unlocked practice/challenge tier:
    /// 0 = Thần Mèo Karin (20/m), 1 = Yajirô (40/m), 2 = Mr. PôPô (80/m),
    /// 3 = Thượng Đế (160/m), 4 = Khỉ Bubbles (320/m),
    /// 5 = Thần Vũ Trụ (640/m), 6 = Tổ sư Kaio (1280/m), 7 = Đã vượt qua toàn bộ (1280/m)
    pub progress: u8,
    pub auto_train_registered: bool,
    pub auto_train_map_id: i16,
    pub last_logout_ms: u64,
    pub super_divine_water_claimed: bool,
    /// Con đường rắn độc: 0 = Chưa vào, 1 = Đã hoàn thành về gặp Karin, 2 = Đã nhận đậu từ Karin
    pub cdrd_status: u8,
    pub cdrd_day: u32,
    pub cdrd_entries_today: u8,
    pub lucky_spin_count: u32,
}

impl PracticeState {
    pub const MAX_PROGRESS: u8 = 7;

    #[must_use]
    pub const fn rate_for_tier(tier: u8) -> i64 {
        match tier {
            0 => 20,
            1 => 40,
            2 => 80,
            3 => 160,
            4 => 320,
            5 => 640,
            _ => 1_280,
        }
    }

    #[must_use]
    pub const fn rate_per_minute(self) -> i64 {
        Self::rate_for_tier(self.progress)
    }

    #[must_use]
    pub const fn is_default(self) -> bool {
        self.progress == 0
            && !self.auto_train_registered
            && self.auto_train_map_id == 0
            && self.last_logout_ms == 0
            && !self.super_divine_water_claimed
            && self.cdrd_status == 0
            && self.cdrd_day == 0
            && self.cdrd_entries_today == 0
            && self.lucky_spin_count == 0
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MartialArtsProgress {
    pub day: u64,
    pub round: u8,
    pub chest_claimed: bool,
    pub super_losses_today: u8,
}

impl MartialArtsProgress {
    #[must_use]
    pub fn for_day(self, day: u64) -> Self {
        if self.day == day {
            self
        } else {
            Self { day, ..Self::default() }
        }
    }
}

pub const DAILY_TASK_LIMIT: u8 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DailyTaskAssignment {
    pub template_id: i32,
    pub difficulty: u8,
    pub mob_id: Option<MobTemplateId>,
    pub count: i64,
    pub target: i64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DailyTaskProgress {
    pub day: u64,
    pub claimed: u8,
    pub assignment: Option<DailyTaskAssignment>,
}

impl DailyTaskProgress {
    #[must_use]
    pub fn for_day(self, day: u64) -> Self {
        if self.day == day {
            self
        } else {
            Self { day, ..Self::default() }
        }
    }

    pub fn record(&mut self, day: u64, mob_id: Option<MobTemplateId>, amount: i64) -> bool {
        if self.day != day || amount <= 0 {
            return false;
        }
        let Some(task) = self.assignment.as_mut() else {
            return false;
        };
        if task.mob_id != mob_id || task.count >= task.target {
            return false;
        }
        task.count = task.count.saturating_add(amount).min(task.target);
        task.count == task.target
    }
}

/// Legacy `data_item_time` values rebased at load time.
///
/// Java stores remaining durations instead of absolute deadlines. Keeping the
/// original units lets Rust round-trip old rows while timers continue to age.
#[derive(Clone, Debug, Eq, PartialEq)]
#[derive(Default, Copy)]
pub struct NoelProgress {
    pub day:u64,
    pub balls:[u8;7],
    pub candies:u16,
    pub hard_today:u16,
    pub hard_total:u32,
    pub free_wish:bool,
    pub detector_until:u64,
    pub scores:[u32;3],
    pub npc_gifts:u64,
    pub boss_points:u32,
    pub stars:u8,
    /// Bits 0..6 mark unique event costumes. Duplicates and expired copies do not change it.
    pub costume_mask: u8,
    /// 0 until redeemed, then the one-based index of the chosen permanent costume.
    pub chosen_costume: u8,
    pub legacy_ice_ring: bool,
    /// Tinh Hoa Trụ Cột earned from duplicate Trụ Cột box openings (used to reroll/upgrade permanent Trụ Cột).
    pub dup_points: u16,
    pub milestones:u8,
    pub claimed:u8,
    pub destruction:u8,
    pub blue_boxes:u8,
    pub buffs:[u64;4],
}
impl NoelProgress {
    pub const ALL_COSTUMES: u8 = 0b0111_1111;

    #[must_use]
    pub fn collection_count(&self) -> u32 {
        (self.costume_mask & Self::ALL_COSTUMES).count_ones()
    }

    #[must_use]
    pub fn collection_complete(&self) -> bool {
        self.costume_mask & Self::ALL_COSTUMES == Self::ALL_COSTUMES
    }

    #[must_use]
    pub fn has_ice_ring(&self) -> bool {
        self.legacy_ice_ring || self.collection_complete()
    }

    /// Permanent passive +% HP/KI/SĐ from unique Trụ Cột collected (always active).
    /// 3/7 -> +3%, 5/7 -> +6%, 7/7 -> +10%.
    #[must_use]
    pub fn collection_stat_percent(&self) -> i64 {
        match self.collection_count() {
            7 => 10,
            5..=6 => 6,
            3..=4 => 3,
            _ => 0,
        }
    }

    /// Permanent passive +% Sát thương chí mạng (STCM) unlocked at 7/7 Trụ Cột.
    #[must_use]
    pub fn collection_crit_damage_percent(&self) -> i16 {
        if self.collection_complete() { 5 } else { 0 }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemTimeState {
    legacy_values: [i64; LEGACY_ITEM_TIME_FIELDS],
    rebased_at_ms: u64,
    holy_water_multiplier: u8,
    holy_water_until_ms: u64,
    // Black Star dragon blessings are runtime-only in Java and disappear on restart.
    black_ball_blessing: Option<BlackBallBlessing>,
    black_ball_blessing_until_ms: u64,
    whistle_hp_percent: u16,
    whistle_until_ms: u64,
    monkey_level: u8,
    monkey_until_ms: u64,
    practice: PracticeState,
    pub martial_arts: MartialArtsProgress,
    pub daily_task: DailyTaskProgress,
    pub noel: NoelProgress,
}

impl Default for ItemTimeState {
    fn default() -> Self {
        Self {
            legacy_values: [0; LEGACY_ITEM_TIME_FIELDS],
            rebased_at_ms: 0,
            holy_water_multiplier: 0,
            holy_water_until_ms: 0,
            black_ball_blessing: None,
            black_ball_blessing_until_ms: 0,
            whistle_hp_percent: 0,
            whistle_until_ms: 0,
            monkey_level: 0,
            monkey_until_ms: 0,
            practice: PracticeState::default(),
            martial_arts: MartialArtsProgress::default(),
            daily_task: DailyTaskProgress::default(),
            noel: Default::default(),
        }
    }
}

impl ItemTimeState {
    #[must_use]
    pub const fn practice(&self) -> PracticeState {
        self.practice
    }

    pub fn practice_mut(&mut self) -> &mut PracticeState {
        &mut self.practice
    }
    pub fn set_whistle_hp_bonus(&mut self, percent: u16, until_ms: u64) {
        self.whistle_hp_percent = percent;
        self.whistle_until_ms = until_ms;
    }

    #[must_use]
    pub fn whistle_hp_bonus_at(&self, now_ms: u64) -> u16 {
        if now_ms <= self.whistle_until_ms {
            self.whistle_hp_percent
        } else {
            0
        }
    }

    pub fn set_monkey_bonus(&mut self, level: u8, until_ms: u64) {
        self.monkey_level = level;
        self.monkey_until_ms = until_ms;
    }

    #[must_use]
    pub fn monkey_level_at(&self, now_ms: u64) -> u8 {
        if now_ms <= self.monkey_until_ms {
            self.monkey_level
        } else {
            0
        }
    }

    pub fn from_legacy(values: &[i64], now_ms: u64) -> Result<Self, DomainError> {
        if values.len() < 10 || values.len() > LEGACY_ITEM_TIME_FIELDS {
            return Err(DomainError::InvalidQuantity);
        }
        let mut legacy_values = [0; LEGACY_ITEM_TIME_FIELDS];
        legacy_values[..values.len()].copy_from_slice(values);
        for (index, value) in legacy_values.iter_mut().enumerate() {
            if !ITEM_TIME_ICON_INDICES.contains(&index) {
                *value = (*value).max(0);
            }
        }
        Ok(Self {
            legacy_values,
            rebased_at_ms: now_ms,
            holy_water_multiplier: 0,
            holy_water_until_ms: 0,
            black_ball_blessing: None,
            black_ball_blessing_until_ms: 0,
            whistle_hp_percent: 0,
            whistle_until_ms: 0,
            monkey_level: 0,
            monkey_until_ms: 0,
            practice: PracticeState::default(),
            martial_arts: MartialArtsProgress::default(),
            daily_task: DailyTaskProgress::default(),
            noel: Default::default(),
        })
    }

    /// Restore the absolute persistence representation used by the `NoSQL`
    /// backend. Legacy values remain anchored at `rebased_at_ms`, while holy
    /// water already uses an absolute deadline.
    pub fn from_persisted(
        values: &[i64],
        rebased_at_ms: u64,
        holy_water_multiplier: u8,
        holy_water_until_ms: u64,
    ) -> Result<Self, DomainError> {
        let mut state = Self::from_legacy(values, rebased_at_ms)?;
        match (holy_water_multiplier, holy_water_until_ms) {
            (0, 0) => Ok(state),
            (2 | 5 | 7 | 10 | 15, 1..=u64::MAX) => {
                state.holy_water_multiplier = holy_water_multiplier;
                state.holy_water_until_ms = holy_water_until_ms;
                Ok(state)
            }
            _ => Err(DomainError::InvalidQuantity),
        }
    }

    #[must_use]
    pub const fn rebased_at_ms(&self) -> u64 {
        self.rebased_at_ms
    }

    #[must_use]
    pub const fn persisted_holy_water_multiplier(&self) -> u8 {
        self.holy_water_multiplier
    }

    #[must_use]
    pub const fn holy_water_until_ms(&self) -> u64 {
        self.holy_water_until_ms
    }

    #[must_use]
    pub fn black_ball_blessing_at(&self, now_ms: u64) -> Option<BlackBallBlessing> {
        (self.black_ball_blessing_until_ms > now_ms)
            .then_some(self.black_ball_blessing)
            .flatten()
    }

    #[must_use]
    pub const fn black_ball_blessing_until_ms(&self) -> u64 {
        self.black_ball_blessing_until_ms
    }

    pub fn activate_black_ball_blessing(
        &mut self,
        blessing: BlackBallBlessing,
        now_ms: u64,
    ) -> Result<(), DomainError> {
        if self.black_ball_blessing_at(now_ms).is_some() {
            return Err(DomainError::InvalidQuantity);
        }
        self.black_ball_blessing = Some(blessing);
        self.black_ball_blessing_until_ms = now_ms
            .checked_add(BLACK_BALL_BLESSING_DURATION_MS)
            .ok_or(DomainError::ArithmeticOverflow)?;
        Ok(())
    }

    pub fn clear_black_ball_blessing(&mut self) -> bool {
        let changed =
            self.black_ball_blessing.take().is_some() || self.black_ball_blessing_until_ms != 0;
        self.black_ball_blessing_until_ms = 0;
        changed
    }

    #[must_use]
    pub fn legacy_values_at(&self, now_ms: u64) -> [i64; LEGACY_ITEM_TIME_FIELDS] {
        let elapsed_ms = now_ms.saturating_sub(self.rebased_at_ms);
        let elapsed_minutes = i64::try_from(elapsed_ms / 60_000).unwrap_or(i64::MAX);
        let elapsed_ms = i64::try_from(elapsed_ms).unwrap_or(i64::MAX);
        let mut values = self.legacy_values;
        for (index, value) in values.iter_mut().enumerate() {
            if ITEM_TIME_ICON_INDICES.contains(&index) {
                continue;
            }
            let elapsed = if matches!(index, ITEM_TIME_TDLT_INDEX | ITEM_TIME_RX_INDEX) {
                elapsed_minutes
            } else {
                elapsed_ms
            };
            *value = value.saturating_sub(elapsed).max(0);
        }
        values
    }

    #[must_use]
    pub fn legacy_effect_active(&self, effect: LegacyItemTimeEffect, now_ms: u64) -> bool {
        self.legacy_effect_remaining_ms(effect, now_ms) > 0
    }

    #[must_use]
    pub fn legacy_effect_remaining_ms(&self, effect: LegacyItemTimeEffect, now_ms: u64) -> u64 {
        self.remaining_ms(effect.index(), now_ms)
    }

    #[must_use]
    pub fn legacy_effect_icon(&self, effect: LegacyItemTimeEffect) -> Option<i16> {
        let index = effect.icon_index()?;
        i16::try_from(self.legacy_values[index])
            .ok()
            .filter(|icon| *icon > 0)
    }

    pub fn activate_legacy_effect(
        &mut self,
        effect: LegacyItemTimeEffect,
        remaining_ms: u64,
        now_ms: u64,
    ) {
        self.set_remaining_ms(effect.index(), remaining_ms, now_ms);
    }

    pub fn activate_legacy_meal(
        &mut self,
        effect: LegacyItemTimeEffect,
        remaining_ms: u64,
        icon_id: i16,
        now_ms: u64,
    ) -> Result<Option<i16>, DomainError> {
        let icon_index = effect.icon_index().ok_or(DomainError::InvalidQuantity)?;
        if icon_id <= 0 {
            return Err(DomainError::InvalidQuantity);
        }
        let previous_icon = self.legacy_effect_icon(effect);
        self.set_remaining_ms(effect.index(), remaining_ms, now_ms);
        self.legacy_values[icon_index] = i64::from(icon_id);
        Ok(previous_icon)
    }

    pub fn clear_expired_legacy_effects(&mut self, now_ms: u64) {
        let values = self.legacy_values_at(now_ms);
        self.legacy_values = values;
        self.rebased_at_ms = now_ms;
        for (index, value) in self.legacy_values.iter_mut().enumerate() {
            if !ITEM_TIME_ICON_INDICES.contains(&index) && *value <= 0 {
                *value = 0;
            }
        }
    }

    pub fn clear_legacy_effect(&mut self, effect: LegacyItemTimeEffect, now_ms: u64) {
        self.set_remaining_ms(effect.index(), 0, now_ms);
    }

    #[must_use]
    pub fn demon_tail_active(&self, now_ms: u64) -> bool {
        self.legacy_effect_active(LegacyItemTimeEffect::DemonTail, now_ms)
    }

    #[must_use]
    pub fn capsule_detector_active(&self, now_ms: u64) -> bool {
        self.legacy_effect_active(LegacyItemTimeEffect::CapsuleDetector, now_ms)
    }

    #[must_use]
    pub fn disciple_double_active(&self, now_ms: u64) -> bool {
        self.legacy_effect_active(LegacyItemTimeEffect::DiscipleDouble, now_ms)
    }

    #[must_use]
    pub fn mask_active(&self, now_ms: u64) -> bool {
        self.legacy_effect_active(LegacyItemTimeEffect::Mask, now_ms)
    }

    #[must_use]
    pub fn clover_active(&self, now_ms: u64) -> bool {
        self.legacy_effect_active(LegacyItemTimeEffect::Clover, now_ms)
    }

    #[must_use]
    pub fn demon_tail_remaining_ms(&self, now_ms: u64) -> u64 {
        self.legacy_effect_remaining_ms(LegacyItemTimeEffect::DemonTail, now_ms)
    }

    #[must_use]
    pub fn capsule_detector_remaining_ms(&self, now_ms: u64) -> u64 {
        self.legacy_effect_remaining_ms(LegacyItemTimeEffect::CapsuleDetector, now_ms)
    }

    #[must_use]
    pub fn disciple_double_remaining_ms(&self, now_ms: u64) -> u64 {
        self.legacy_effect_remaining_ms(LegacyItemTimeEffect::DiscipleDouble, now_ms)
    }

    #[must_use]
    pub fn mask_remaining_ms(&self, now_ms: u64) -> u64 {
        self.legacy_effect_remaining_ms(LegacyItemTimeEffect::Mask, now_ms)
    }

    #[must_use]
    pub fn auto_training_active(&self, now_ms: u64) -> bool {
        self.auto_training_remaining_minutes(now_ms) > 0
    }

    #[must_use]
    pub fn auto_training_remaining_minutes(&self, now_ms: u64) -> u64 {
        u64::try_from(self.remaining_value(ITEM_TIME_TDLT_INDEX, now_ms)).unwrap_or_default()
    }

    #[must_use]
    pub fn auto_training_remaining_ms(&self, now_ms: u64) -> u64 {
        self.auto_training_remaining_minutes(now_ms)
            .saturating_mul(60_000)
    }

    pub fn activate_demon_tail(&mut self, now_ms: u64) {
        self.activate_legacy_effect(
            LegacyItemTimeEffect::DemonTail,
            LEGACY_TIMED_ITEM_DURATION_MS,
            now_ms,
        );
    }

    pub fn activate_capsule_detector(&mut self, now_ms: u64) {
        self.activate_legacy_effect(
            LegacyItemTimeEffect::CapsuleDetector,
            LEGACY_TIMED_ITEM_DURATION_MS,
            now_ms,
        );
    }

    pub fn activate_disciple_double(&mut self, now_ms: u64) {
        self.activate_legacy_effect(
            LegacyItemTimeEffect::DiscipleDouble,
            LEGACY_TIMED_ITEM_DURATION_MS,
            now_ms,
        );
    }

    pub fn activate_mask(&mut self, now_ms: u64) {
        self.activate_legacy_effect(
            LegacyItemTimeEffect::Mask,
            LEGACY_TIMED_ITEM_DURATION_MS,
            now_ms,
        );
    }

    pub fn activate_auto_training(&mut self, remaining_minutes: u64, now_ms: u64) {
        self.set_remaining_value(ITEM_TIME_TDLT_INDEX, remaining_minutes, now_ms);
    }

    pub fn clear_auto_training(&mut self, now_ms: u64) {
        self.set_remaining_value(ITEM_TIME_TDLT_INDEX, 0, now_ms);
    }

    #[must_use]
    pub const fn holy_water_multiplier(&self, now_ms: u64) -> u8 {
        if self.holy_water_until_ms > now_ms {
            self.holy_water_multiplier
        } else {
            0
        }
    }

    #[must_use]
    pub const fn holy_water_remaining_ms(&self, now_ms: u64) -> u64 {
        if self.holy_water_multiplier(now_ms) > 0 {
            self.holy_water_until_ms.saturating_sub(now_ms)
        } else {
            0
        }
    }

    #[must_use]
    pub const fn holy_water_penalty_percent(&self, now_ms: u64) -> u8 {
        match self.holy_water_multiplier(now_ms) {
            2 => 25,
            5 => 35,
            7 => 45,
            10 => 65,
            15 => 85,
            _ => 0,
        }
    }

    pub fn activate_holy_water(
        &mut self,
        multiplier: u8,
        until_ms: u64,
    ) -> Result<(), DomainError> {
        if !matches!(multiplier, 2 | 5 | 7 | 10 | 15) || until_ms == 0 {
            return Err(DomainError::InvalidQuantity);
        }
        self.holy_water_multiplier = multiplier;
        self.holy_water_until_ms = until_ms;
        Ok(())
    }

    pub fn clear_holy_water(&mut self) {
        self.holy_water_multiplier = 0;
        self.holy_water_until_ms = 0;
    }

    fn remaining_value(&self, index: usize, now_ms: u64) -> i64 {
        self.legacy_values_at(now_ms)[index]
    }

    fn remaining_ms(&self, index: usize, now_ms: u64) -> u64 {
        u64::try_from(self.remaining_value(index, now_ms)).unwrap_or_default()
    }

    fn set_remaining_ms(&mut self, index: usize, remaining_ms: u64, now_ms: u64) {
        self.legacy_values = self.legacy_values_at(now_ms);
        self.legacy_values[index] = i64::try_from(remaining_ms).unwrap_or(i64::MAX);
        self.rebased_at_ms = now_ms;
    }

    fn set_remaining_value(&mut self, index: usize, remaining: u64, now_ms: u64) {
        self.legacy_values = self.legacy_values_at(now_ms);
        self.legacy_values[index] = i64::try_from(remaining).unwrap_or(i64::MAX);
        self.rebased_at_ms = now_ms;
    }
}

/// Persisted disciple/pet aggregate from the legacy `player.pet` column.
/// Runtime pet AI is intentionally separate from this storage representation.
#[must_use]
pub const fn is_admin_pet_type(type_pet: i8) -> bool {
    matches!(type_pet, 11 | 12)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PetSnapshot {
    pub type_pet: i8,
    pub gender: i8,
    pub name: String,
    pub fusion_type: i8,
    pub fusion_remaining_ms: u64,
    pub status: i8,
    pub limit_power: i8,
    pub power: i64,
    pub potential: i64,
    pub stamina: i16,
    pub max_stamina: i16,
    pub base_hp: i64,
    pub base_mp: i64,
    pub base_damage: i64,
    pub base_defense: i64,
    pub base_critical: i32,
    pub point_state: PointCalculationState,
    pub hp: i64,
    pub mp: i64,
    pub equipment: Vec<ItemStack>,
    pub equipment_capacity: usize,
    pub equipment_slot_created_at_ms: Vec<u64>,
    pub skills: Vec<LearnedSkill>,
}

impl PetSnapshot {
    #[must_use]
    pub fn effective_luck_percent(&self) -> u16 {
        let total = equipment_luck_percent(&self.equipment)
            .saturating_add(self.activation_set_bonuses().luck_bonus.max(0) as u32);
        u16::try_from(total).unwrap_or(u16::MAX)
    }

    #[must_use]
    pub fn point_recovery_rates(&self) -> PointRecoveryRates {
        self.point_state.recovery_rates()
    }

    #[must_use]
    pub fn derived_stats(&self) -> DerivedPlayerStats {
        if let Some(stats) = self.point_state.calculated_stats() {
            return stats.capped();
        }
        derive_equipment_stats(
            self.base_hp,
            self.base_mp,
            self.base_damage,
            self.base_defense,
            i64::from(self.base_critical),
            &self.equipment,
            false,
        )
        .capped()
    }

    #[must_use]
    pub fn activation_set_bonuses(&self) -> ActivationSetBonuses {
        activation_bonuses_from_counts(self.point_state.clothes_counts(), &self.equipment)
    }

    pub fn setup_clothes(&mut self) {
        self.point_state.setup_clothes(&self.equipment);
    }

    #[must_use]
    pub fn activation_set_piece_count(&self, kind: ActivationSetKind) -> u8 {
        self.point_state.clothes_counts()[kind as usize]
    }

    pub fn refresh_derived_vitals(&mut self) {
        self.base_hp = self.base_hp.clamp(0, MAX_GAME_VALUE);
        self.base_mp = self.base_mp.clamp(0, MAX_GAME_VALUE);
        self.base_damage = self.base_damage.clamp(0, MAX_GAME_VALUE);
        self.base_defense = self.base_defense.clamp(0, MAX_GAME_VALUE);
        self.point_state.calculate(
            npoint::PointBase::pet(self),
            &self.equipment,
            &[],
            self.equipment_capacity,
            false,
            &[],
        );
        let stats = self.derived_stats();
        self.hp = self.hp.clamp(0, stats.max_hp);
        self.mp = self.mp.clamp(0, stats.max_mp);
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if self.power < 0
            || self.potential < 0
            || self.base_hp < 0
            || self.base_mp < 0
            || self.base_damage < 0
            || self.base_defense < 0
            || self.base_critical < 0
            || self.hp < 0
            || self.mp < 0
            || self.equipment_slot_created_at_ms.len() != self.equipment_capacity
            || !item_slots_are_valid(&self.equipment, self.equipment_capacity)
        {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(())
    }
}

impl MainTaskProgress {
    #[must_use]
    pub fn java_code(self) -> Option<i32> {
        (self.id >= 0).then(|| (i32::from(self.id) << 11) + i32::from(self.index) * 2)
    }
}

impl Default for MainTaskProgress {
    fn default() -> Self {
        Self {
            id: 0,
            index: 0,
            count: 0,
            last_updated_at_ms: 0,
        }
    }
}

impl ItemStack {
    pub fn new(template_id: ItemTemplateId, quantity: i64) -> Result<Self, DomainError> {
        if quantity <= 0 {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(Self {
            slot: 0,
            template_id,
            quantity,
            options: Vec::new(),
            created_at_ms: 0,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EventPointState {
    pub lucky_money: i32,
    pub fireworks: i32,
    pub boss_hunt: i32,
}

impl EventPointState {
    pub fn add_boss_hunt(&mut self, points: i32) {
        self.boss_hunt = self.boss_hunt.wrapping_add(points);
    }

    pub fn subtract_boss_hunt(&mut self, points: i32) {
        self.boss_hunt = self.boss_hunt.wrapping_sub(points);
    }
}

pub const BLACK_BALL_REWARD_DURATION_MS: u64 = 79_200_000;

/// Persistent passive rewards earned from the seven Black Star Dragon Balls.
///
/// Array index zero is the one-star ball. The layout intentionally mirrors the
/// legacy Java `data_black_ball` rows so migrated accounts keep their rewards.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BlackBallRewardState {
    pub expires_at_ms: [u64; 7],
    pub last_claimed_at_ms: [u64; 7],
    pub quantities: [i32; 7],
}

impl BlackBallRewardState {
    #[must_use]
    pub fn is_active(self, star: u8, now_ms: u64) -> bool {
        let Some(index) = star.checked_sub(1).map(usize::from) else {
            return false;
        };
        self.expires_at_ms
            .get(index)
            .is_some_and(|expires_at| *expires_at > now_ms)
    }

    pub fn award(&mut self, star: u8, now_ms: u64) -> Result<(), DomainError> {
        let index = star
            .checked_sub(1)
            .map(usize::from)
            .filter(|index| *index < self.expires_at_ms.len())
            .ok_or(DomainError::InvalidQuantity)?;
        self.quantities[index] = if self.expires_at_ms[index] > now_ms {
            self.quantities[index].saturating_add(1).max(1)
        } else {
            1
        };
        self.expires_at_ms[index] = now_ms.saturating_add(BLACK_BALL_REWARD_DURATION_MS);
        Ok(())
    }

    #[must_use]
    pub fn combat_bonuses_at(self, now_ms: u64) -> TechniqueBonuses {
        let mut bonuses = TechniqueBonuses::default();
        if self.is_active(3, now_ms) {
            bonuses.hp_leech_percent = 350;
        }
        if self.is_active(4, now_ms) {
            bonuses.reflect_damage_percent = 350;
        }
        if self.is_active(5, now_ms) {
            bonuses.critical_damage_percent = 350;
        }
        if self.is_active(7, now_ms) {
            bonuses.dodge_chance = 140;
        }
        bonuses
    }
}

/// Persisted Java-compatible entry in a player's friend or enemy list.
///
/// Online state is deliberately not stored here: the Java server derives it
/// from the active-session registry whenever it builds the social-list packet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SocialContact {
    pub id: PlayerId,
    pub name: String,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub bag: i8,
    pub power: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerSnapshot {
    pub id: PlayerId,
    pub account_id: AccountId,
    pub clan_id: Option<ClanId>,
    pub name: String,
    pub gender: Gender,
    pub head: i16,
    pub has_tennis_spaceship: bool,
    /// Legacy account-protection flag (`player.baovetaikhoan[1]`).
    ///
    /// Rust does not toggle the protection code yet, but it must retain and
    /// enforce the enabled state so migrated accounts cannot bypass Java's
    /// protected economy actions.
    pub account_protection_enabled: bool,
    pub rebirth_count: u8,
    pub magic_tree: MagicTreeState,
    pub charms: CharmState,
    pub intrinsic: IntrinsicState,
    pub fusion_points: FusionPointBonuses,
    pub item_time: ItemTimeState,
    pub map_id: MapId,
    pub zone_id: ZoneId,
    pub position: Position,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub limit_power: i8,
    pub power: i64,
    pub potential: i64,
    pub stamina: i16,
    pub max_stamina: i16,
    pub base_hp: i64,
    pub base_mp: i64,
    pub base_damage: i64,
    pub base_defense: i64,
    pub base_critical: i32,
    pub point_state: PointCalculationState,
    pub activity_points: i64,
    pub gold: i64,
    pub gems: i64,
    pub ruby: i64,
    pub coupon: i64,
    pub event_currency: i64,
    pub event_points: EventPointState,
    pub black_ball_rewards: BlackBallRewardState,
    pub used_gift_codes: Vec<String>,
    pub radar_cards: Vec<RadarCard>,
    pub friends: Vec<SocialContact>,
    pub enemies: Vec<SocialContact>,
    pub equipment: Vec<ItemStack>,
    pub equipment_capacity: usize,
    pub equipment_slot_created_at_ms: Vec<u64>,
    pub inventory: Vec<ItemStack>,
    pub inventory_capacity: usize,
    pub inventory_slot_created_at_ms: Vec<u64>,
    pub box_items: Vec<ItemStack>,
    pub box_capacity: usize,
    pub box_slot_created_at_ms: Vec<u64>,
    pub main_task: MainTaskProgress,
    pub mabu_egg: Option<MabuEggState>,
    pub pet: Option<PetSnapshot>,
    pub skills: Vec<LearnedSkill>,
    pub skill_shortcuts: [i8; 10],
    pub selected_skill: Option<SkillTemplateId>,
    pub version: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MagicTreeState {
    pub level: u8,
    pub current_peas: i32,
    pub is_upgrading: bool,
    pub last_harvest_at_ms: u64,
    pub last_upgrade_at_ms: u64,
}

impl Default for MagicTreeState {
    fn default() -> Self {
        Self {
            level: 1,
            current_peas: 5,
            is_upgrading: false,
            last_harvest_at_ms: 0,
            last_upgrade_at_ms: 0,
        }
    }
}

impl MagicTreeState {
    pub const MAX_LEVEL: u8 = 11;

    pub fn validate(self) -> Result<(), DomainError> {
        if !(1..=Self::MAX_LEVEL).contains(&self.level) || self.current_peas < 0 {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(())
    }
}

pub const AURA_CHARM_ITEM_ID: ItemTemplateId = ItemTemplateId(1801);
pub const AURA_CHARM_ICON_ID: i16 = 22_789;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CharmState {
    pub wisdom_until_ms: i64,
    pub strength_until_ms: i64,
    pub armor_until_ms: i64,
    pub heroic_until_ms: i64,
    pub immortality_until_ms: i64,
    pub endurance_until_ms: i64,
    pub attraction_until_ms: i64,
    pub disciple_until_ms: i64,
    pub wisdom_x3_until_ms: i64,
    pub wisdom_x4_until_ms: i64,
    pub aura_until_ms: i64,
}

impl CharmState {
    #[must_use]
    pub const fn deadline(self, template_id: ItemTemplateId) -> Option<i64> {
        match template_id.0 {
            213 => Some(self.wisdom_until_ms),
            214 => Some(self.strength_until_ms),
            215 => Some(self.armor_until_ms),
            216 => Some(self.heroic_until_ms),
            217 => Some(self.immortality_until_ms),
            218 => Some(self.endurance_until_ms),
            219 => Some(self.attraction_until_ms),
            522 => Some(self.disciple_until_ms),
            671 => Some(self.wisdom_x3_until_ms),
            672 => Some(self.wisdom_x4_until_ms),
            id if id == AURA_CHARM_ITEM_ID.0 => Some(self.aura_until_ms),
            _ => None,
        }
    }

    #[must_use]
    pub fn active_at(self, template_id: ItemTemplateId, now_ms: u64) -> bool {
        self.deadline(template_id)
            .is_some_and(|deadline| deadline > i64::from_ne_bytes(now_ms.to_ne_bytes()))
    }

    pub fn add_minutes(
        &mut self,
        template_id: ItemTemplateId,
        minutes: u64,
        now_ms: u64,
    ) -> Result<(), DomainError> {
        if minutes == 0 {
            return Err(DomainError::InvalidQuantity);
        }
        let deadline = match template_id.0 {
            213 => &mut self.wisdom_until_ms,
            214 => &mut self.strength_until_ms,
            215 => &mut self.armor_until_ms,
            216 => &mut self.heroic_until_ms,
            217 => &mut self.immortality_until_ms,
            218 => &mut self.endurance_until_ms,
            219 => &mut self.attraction_until_ms,
            522 => &mut self.disciple_until_ms,
            671 => &mut self.wisdom_x3_until_ms,
            672 => &mut self.wisdom_x4_until_ms,
            id if id == AURA_CHARM_ITEM_ID.0 => &mut self.aura_until_ms,
            _ => return Err(DomainError::InvalidQuantity),
        };
        let duration_ms = i64::try_from(
            minutes
                .checked_mul(60_000)
                .ok_or(DomainError::ArithmeticOverflow)?,
        )
        .map_err(|_| DomainError::ArithmeticOverflow)?;
        let now_ms = i64::from_ne_bytes(now_ms.to_ne_bytes());
        *deadline = (*deadline).max(now_ms).wrapping_add(duration_ms);
        Ok(())
    }
}

impl PlayerSnapshot {
    #[must_use]
    pub const fn practice(&self) -> PracticeState {
        self.item_time.practice()
    }

    pub fn practice_mut(&mut self) -> &mut PracticeState {
        self.item_time.practice_mut()
    }

    pub fn reset_point_calculation_state(&mut self) {
        let clan_bonuses = self.point_state.clan_bonuses();
        self.point_state = PointCalculationState::default();
        self.point_state.set_clan_bonuses(clan_bonuses);
        if let Some(pet) = &mut self.pet {
            pet.point_state = PointCalculationState::default();
        }
    }

    #[must_use]
    pub fn point_recovery_rates(&self) -> PointRecoveryRates {
        self.point_state.recovery_rates()
    }

    #[must_use]
    pub fn movement_speed(&self) -> u8 {
        if let Some(speed) = self.point_state.calculated_speed() {
            return speed;
        }
        let Some(porata2) = self
            .pet
            .as_ref()
            .filter(|pet| pet.fusion_type == 8)
            .and_then(|_| npoint::porata2_item(&self.inventory))
        else {
            return equipment_movement_speed(&self.equipment);
        };
        items_movement_speed(std::iter::once(porata2).chain(self.equipment.iter()))
    }

    #[must_use]
    pub fn derived_stats(&self) -> DerivedPlayerStats {
        self.derived_stats_at(unix_time_millis())
    }

    #[must_use]
    pub fn derived_stats_at(&self, now_ms: u64) -> DerivedPlayerStats {
        let mut stats = self.point_state.calculated_stats().unwrap_or_else(|| {
            derive_equipment_stats_for_point(
                npoint::PointBase::player(self, now_ms),
                &self.equipment,
                npoint::PointEffects::initial(&self.equipment, true),
                self.pet
                    .as_ref()
                    .filter(|pet| pet.fusion_type == 8)
                    .and_then(|_| npoint::porata2_item(&self.inventory)),
                &self.active_radar_options(),
            )
        });
        let monkey_level = self.item_time.monkey_level_at(now_ms);
        if monkey_level > 0 {
            stats.max_hp = add_percent(stats.max_hp, i64::from(monkey_level + 3) * 10);
        }
        let [fusion_hp, fusion_mp] = self
            .point_state
            .calculated_fusion_vitals()
            .unwrap_or_else(|| npoint::PointBase::player(self, now_ms).fusion_vitals);
        stats.max_hp = stats.max_hp.saturating_add(fusion_hp);
        stats.max_mp = stats.max_mp.saturating_add(fusion_mp);
        let technique = self.intrinsic.technique_bonuses();
        stats.max_hp = stats.max_hp.saturating_add(
            self.base_hp
                .saturating_mul(i64::from(technique.base_hp_percent))
                / 1_000,
        );
        stats.max_mp = stats.max_mp.saturating_add(
            self.base_mp
                .saturating_mul(i64::from(technique.base_mp_percent))
                / 1_000,
        );
        stats.attack = stats.attack.saturating_add(
            self.base_damage
                .saturating_mul(i64::from(technique.attack_percent))
                / 1_000,
        );
        if monkey_level > 0 {
            stats.attack = add_percent(stats.attack, i64::from(monkey_level + 3));
        }

        self.apply_timed_stat_effects(&mut stats, now_ms);
        self.apply_black_ball_stat_effects(&mut stats, now_ms);
        let buffs=self.item_time.noel.buffs;
        if buffs[0]>now_ms{stats.max_hp=add_percent(stats.max_hp,10);}
        if buffs[1]>now_ms{stats.defense=add_percent(stats.defense,10);}
        if buffs[2]>now_ms{stats.attack=add_percent(stats.attack,10);}
        if buffs[3]>now_ms{stats.critical=stats.critical.saturating_add(5);}
        let noel_collection_pct = self.item_time.noel.collection_stat_percent();
        if noel_collection_pct > 0 {
            stats.max_hp = add_percent(stats.max_hp, noel_collection_pct);
            stats.max_mp = add_percent(stats.max_mp, noel_collection_pct);
            stats.attack = add_percent(stats.attack, noel_collection_pct);
        }
        self.clan_bonuses().apply_stats(&mut stats);
        let rebirth_percent = i64::from(self.rebirth_bonus_percent());
        stats.max_hp = add_percent(stats.max_hp, rebirth_percent);
        stats.max_mp = add_percent(stats.max_mp, rebirth_percent);
        stats.attack = add_percent(stats.attack, rebirth_percent);
        stats.capped()
    }

    fn apply_timed_stat_effects(&self, stats: &mut DerivedPlayerStats, now_ms: u64) {
        let item_time = &self.item_time;
        let active = |effect| item_time.legacy_effect_active(effect, now_ms);
        let meal2_icon = item_time.legacy_effect_icon(LegacyItemTimeEffect::Meal2);
        let meal3_icon = item_time.legacy_effect_icon(LegacyItemTimeEffect::Meal3);

        if active(LegacyItemTimeEffect::SenzuBean11) {
            stats.max_hp = add_percent(stats.max_hp, SENZU_BEAN_11_BUFF_PERCENT);
            stats.max_mp = add_percent(stats.max_mp, SENZU_BEAN_11_BUFF_PERCENT);
            stats.attack = add_percent(stats.attack, SENZU_BEAN_11_BUFF_PERCENT);
        }

        if active(LegacyItemTimeEffect::Meal2) && meal2_icon == Some(8_062) {
            stats.max_hp = add_percent(stats.max_hp, 5);
        }
        if active(LegacyItemTimeEffect::Meal3) && meal3_icon == Some(8_244) {
            stats.max_hp = add_percent(stats.max_hp, 10);
        }
        if active(LegacyItemTimeEffect::Meal) {
            stats.attack = add_percent(stats.attack, 10);
        }

        let penalty = i64::from(self.item_time.holy_water_penalty_percent(now_ms));
        if penalty > 0 {
            stats.max_hp = reduce_percent(stats.max_hp, penalty).max(1);
            stats.max_mp = reduce_percent(stats.max_mp, penalty).max(1);
            stats.attack = reduce_percent(stats.attack, penalty).max(0);
        }

        let blood_percent = 100 * i64::from(active(LegacyItemTimeEffect::Blood))
            + 120 * i64::from(active(LegacyItemTimeEffect::SuperBlood));
        stats.max_hp = add_percent(stats.max_hp, blood_percent).max(1);
        let energy_percent = 100 * i64::from(active(LegacyItemTimeEffect::Energy))
            + 120 * i64::from(active(LegacyItemTimeEffect::SuperEnergy));
        stats.max_mp = add_percent(stats.max_mp, energy_percent).max(1);

        let whistle_percent = self.item_time.whistle_hp_bonus_at(now_ms);
        if whistle_percent > 0 {
            stats.max_hp = add_percent(stats.max_hp, i64::from(whistle_percent));
        }

        if active(LegacyItemTimeEffect::Meal2) && meal2_icon == Some(8_060) {
            stats.attack = add_percent(stats.attack, 5);
        }
        let rage_percent = 100 * i64::from(active(LegacyItemTimeEffect::Rage))
            + 120 * i64::from(active(LegacyItemTimeEffect::SuperRage));
        stats.attack = add_percent(stats.attack, rage_percent);
        for (effect, percent) in [
            (LegacyItemTimeEffect::PeachPreserve, 20),
            (LegacyItemTimeEffect::BanhTet, 15),
            (LegacyItemTimeEffect::BanhChung, 25),
            (LegacyItemTimeEffect::ApricotPreserve, 20),
        ] {
            if active(effect) {
                stats.attack = add_percent(stats.attack, percent);
            }
        }
        if active(LegacyItemTimeEffect::Meal3) && meal3_icon == Some(8_247) {
            stats.attack = add_percent(stats.attack, 10);
        }
        if active(LegacyItemTimeEffect::Meal3) && meal3_icon == Some(8_246) {
            stats.defense = add_percent(stats.defense, 10);
        }
        if active(LegacyItemTimeEffect::Meal3) && meal3_icon == Some(8_244) {
            stats.critical = stats.critical.saturating_add(5);
        }
        if active(LegacyItemTimeEffect::BanhTet) {
            stats.critical = stats.critical.saturating_add(15);
        }
        if active(LegacyItemTimeEffect::BanhChung) {
            stats.critical = stats.critical.saturating_add(25);
        }
    }

    fn apply_black_ball_stat_effects(&self, stats: &mut DerivedPlayerStats, now_ms: u64) {
        if self.black_ball_rewards.is_active(1, now_ms) {
            stats.attack = add_percent(stats.attack, 21);
        }
        if self.black_ball_rewards.is_active(2, now_ms) {
            stats.max_hp = add_percent(stats.max_hp, 35).max(1);
        }
        if self.black_ball_rewards.is_active(6, now_ms) {
            stats.max_mp = add_percent(stats.max_mp, 40).max(1);
        }
        if (85..=91).contains(&self.map_id.0)
            && let Some(blessing) = self.item_time.black_ball_blessing_at(now_ms)
        {
            stats.max_hp = stats
                .max_hp
                .saturating_mul(i64::from(blessing.hp_mp_multiplier()))
                .max(1);
            stats.max_mp = stats
                .max_mp
                .saturating_mul(i64::from(blessing.hp_mp_multiplier()))
                .max(1);
            stats.attack = stats
                .attack
                .saturating_mul(i64::from(blessing.damage_multiplier()));
        }
    }

    #[must_use]
    pub fn combat_technique_bonuses_at(&self, now_ms: u64) -> TechniqueBonuses {
        let mut bonuses = self.intrinsic.technique_bonuses();
        let clan = self.clan_bonuses();
        bonuses.critical_damage_percent = bonuses.critical_damage_percent.saturating_add(
            i16::try_from(clan.critical_damage_percent.saturating_mul(10)).unwrap_or(i16::MAX),
        );
        let noel_crit_dmg = self.item_time.noel.collection_crit_damage_percent();
        if noel_crit_dmg > 0 {
            bonuses.critical_damage_percent = bonuses
                .critical_damage_percent
                .saturating_add(noel_crit_dmg.saturating_mul(10));
        }
        bonuses.hp_leech_percent = bonuses.hp_leech_percent.saturating_add(
            i16::try_from(clan.hp_leech_percent.saturating_mul(10)).unwrap_or(i16::MAX),
        );
        bonuses.mp_leech_percent = bonuses.mp_leech_percent.saturating_add(
            i16::try_from(clan.mp_leech_percent.saturating_mul(10)).unwrap_or(i16::MAX),
        );
        let equipment = equipment_technique_bonuses(&self.equipment);
        bonuses.critical_damage_percent = bonuses
            .critical_damage_percent
            .saturating_add(equipment.critical_damage_percent);
        bonuses.hp_leech_percent = bonuses
            .hp_leech_percent
            .saturating_add(equipment.hp_leech_percent);
        bonuses.mp_leech_percent = bonuses
            .mp_leech_percent
            .saturating_add(equipment.mp_leech_percent);
        bonuses.damage_reduction_percent = bonuses
            .damage_reduction_percent
            .saturating_add(equipment.damage_reduction_percent);
        bonuses.dodge_chance = bonuses.dodge_chance.saturating_add(equipment.dodge_chance);
        bonuses.reflect_damage_percent = bonuses
            .reflect_damage_percent
            .saturating_add(equipment.reflect_damage_percent);
        bonuses.boss_damage_percent = bonuses
            .boss_damage_percent
            .saturating_add(equipment.boss_damage_percent);
        bonuses.mob_damage_percent = bonuses
            .mob_damage_percent
            .saturating_add(equipment.mob_damage_percent);
        let black_ball = self.black_ball_rewards.combat_bonuses_at(now_ms);
        bonuses.critical_damage_percent = bonuses
            .critical_damage_percent
            .saturating_add(black_ball.critical_damage_percent);
        bonuses.hp_leech_percent = bonuses
            .hp_leech_percent
            .saturating_add(black_ball.hp_leech_percent);
        bonuses.reflect_damage_percent = bonuses
            .reflect_damage_percent
            .saturating_add(black_ball.reflect_damage_percent);
        bonuses.dodge_chance = bonuses.dodge_chance.saturating_add(black_ball.dodge_chance);
        bonuses
    }

    #[must_use]
    pub fn activation_set_bonuses(&self) -> ActivationSetBonuses {
        activation_bonuses_from_counts(self.point_state.clothes_counts(), &self.equipment)
    }

    #[must_use]
    pub fn effective_luck_percent(&self) -> u16 {
        let mut equipment_luck = equipment_luck_percent(&self.equipment);
        let clan_luck = u32::from(self.clan_bonuses().luck_percent);
        let mut activation_luck = self.activation_set_bonuses().luck_bonus.max(0) as u32;
        if let Some(pet) = &self.pet {
            equipment_luck = equipment_luck.saturating_add(equipment_luck_percent(&pet.equipment));
            activation_luck =
                activation_luck.max(pet.activation_set_bonuses().luck_bonus.max(0) as u32);
        }
        let total = equipment_luck
            .saturating_add(clan_luck)
            .saturating_add(activation_luck);
        u16::try_from(total).unwrap_or(u16::MAX)
    }

    #[must_use]
    pub fn effective_item_drop_rate(&self, base_percent: u16) -> u16 {
        let rate = u64::from(base_percent) * (100 + u64::from(self.effective_luck_percent())) / 100;
        u16::try_from(rate).unwrap_or(u16::MAX)
    }

    pub fn setup_clothes(&mut self) {
        self.point_state.setup_clothes(&self.equipment);
    }

    #[must_use]
    pub fn activation_set_piece_count(&self, kind: ActivationSetKind) -> u8 {
        self.point_state.clothes_counts()[kind as usize]
    }

    pub fn bind_point_item_types(
        &mut self,
        item_types: impl IntoIterator<Item = (ItemTemplateId, i8)>,
    ) {
        let mut templates = item_types
            .into_iter()
            .filter_map(|(template, item_type)| (item_type == 32).then_some(template))
            .collect::<Vec<_>>();
        templates.sort_unstable();
        templates.dedup();
        if let Some(pet) = &mut self.pet {
            pet.point_state
                .bind_train_armor_templates(templates.clone());
        }
        self.point_state.bind_train_armor_templates(templates);
    }

    #[must_use]
    pub fn pet_derived_stats_at(&self, now_ms: u64) -> Option<DerivedPlayerStats> {
        let mut stats = self.pet.as_ref()?.derived_stats();
        if self
            .item_time
            .legacy_effect_active(LegacyItemTimeEffect::Meal, now_ms)
        {
            stats.attack = add_percent(stats.attack, 10);
        }
        Some(stats)
    }
}

#[must_use]
pub fn equipment_wears_invisibility(equipment: &[ItemStack]) -> bool {
    equipment
        .iter()
        .flat_map(|item| &item.options)
        .any(|option| option.option_id == 105)
}

fn equipment_movement_speed(equipment: &[ItemStack]) -> u8 {
    items_movement_speed(equipment.iter())
}

fn items_movement_speed<'item>(items: impl Iterator<Item = &'item ItemStack>) -> u8 {
    let percent = items
        .flat_map(|item| &item.options)
        .filter(|option| matches!(option.option_id, 16 | 114 | 148))
        .fold(0_i32, |total, option| total.wrapping_add(option.param));
    5_i32
        .wrapping_add(3_i32.wrapping_mul(percent / 100))
        .to_be_bytes()[3]
}

fn reduce_percent(value: i64, percent: i64) -> i64 {
    value.saturating_sub(value.saturating_mul(percent) / 100)
}

fn add_percent(value: i64, percent: i64) -> i64 {
    (i128::from(value) + i128::from(value) * i128::from(percent) / 100)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn multiply_percent(value: i64, percent: i64) -> i64 {
    (i128::from(value) * i128::from(percent) / 100)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn derive_equipment_stats(
    base_health: i64,
    base_energy: i64,
    base_damage: i64,
    base_defense: i64,
    base_critical: i64,
    equipment: &[ItemStack],
    is_player: bool,
) -> DerivedPlayerStats {
    derive_equipment_stats_for_point(
        npoint::PointBase {
            health: base_health,
            energy: base_energy,
            damage: base_damage,
            defense: base_defense,
            critical: base_critical as i32,
            pet_fusion_percent: 0,
            pet_fusion_mp_from_previous: false,
            fusion_additions: [0; 3],
            fusion_vitals: [0; 2],
            fused_damage: 0,
            porata2_active: false,
        },
        equipment,
        npoint::PointEffects::initial(equipment, is_player),
        None,
        &[],
    )
    .capped()
}

fn derive_equipment_stats_for_point(
    base: npoint::PointBase,
    equipment: &[ItemStack],
    effects: npoint::PointEffects,
    porata2: Option<&ItemStack>,
    radar_options: &[ItemOption],
) -> DerivedPlayerStats {
    let mut hp_add = 0_i64;
    let mut mp_add = 0_i64;
    let mut attack_add = 0_i64;
    let mut defense_add = 0_i64;
    let mut critical_add = 0_i32;
    let mut hp_percent = Vec::new();
    let mut mp_percent = Vec::new();
    let mut attack_percent = Vec::new();
    let mut attack_reduction = effects.train_attack_reduction;
    let mut sexy_attack_percent = 0_i32;
    let mut ordered_equipment = equipment.iter().collect::<Vec<_>>();
    ordered_equipment.sort_by_key(|item| item.slot);

    for option in porata2
        .into_iter()
        .chain(ordered_equipment)
        .flat_map(|item| &item.options)
        .chain(radar_options)
    {
        let param = option.param;
        match option.option_id {
            0 => attack_add = attack_add.saturating_add(i64::from(param)),
            2 => {
                let value = i64::from(param).saturating_mul(1_000);
                hp_add = hp_add.saturating_add(value);
                mp_add = mp_add.saturating_add(value);
            }
            6 => hp_add = hp_add.saturating_add(i64::from(param)),
            7 => mp_add = mp_add.saturating_add(i64::from(param)),
            14 => critical_add = critical_add.wrapping_add(param),
            22 => hp_add = hp_add.saturating_add(i64::from(param).saturating_mul(1_000)),
            23 => mp_add = mp_add.saturating_add(i64::from(param).saturating_mul(1_000)),
            47 => defense_add = defense_add.saturating_add(i64::from(param)),
            48 => {
                hp_add = hp_add.saturating_add(i64::from(param));
                mp_add = mp_add.saturating_add(i64::from(param));
            }
            49 | 50 | 147 => attack_percent.push(i64::from(param)),
            77 => hp_percent.push(i64::from(param)),
            103 => mp_percent.push(i64::from(param)),
            117 => sexy_attack_percent = sexy_attack_percent.max(param),
            156 => attack_reduction = attack_reduction.wrapping_add(50),
            176 if effects.is_player => attack_percent.push(10),
            _ => {}
        }
    }

    if effects.train_attack_percent != 0 {
        attack_percent.push(effects.train_attack_percent);
    }
    let mut health_limit =
        apply_java_percentages(java_equipment_base(base.health, hp_add), &hp_percent);
    let mut energy_limit =
        apply_java_percentages(java_equipment_base(base.energy, mp_add), &mp_percent);
    let count = |kind: ActivationSetKind| effects.counts[kind as usize];
    if count(ActivationSetKind::Nappa) == 5 {
        health_limit = java_add_percent(health_limit, 80);
    }
    if count(ActivationSetKind::CadicM) >= 2 {
        health_limit = java_add_percent(health_limit, 20);
    }
    if effects.worldcup {
        health_limit = java_add_percent(health_limit, 10);
    }
    if effects.seal_flags[1] {
        health_limit = java_add_percent(health_limit, 15);
    }
    if count(ActivationSetKind::OcTieu) == 5 {
        energy_limit = energy_limit.saturating_mul(2);
    }
    if effects.seal_flags[2] {
        energy_limit = java_add_percent(energy_limit, 15);
    }
    if effects.worldcup {
        energy_limit = energy_limit.saturating_add(multiply_percent(effects.previous_mp_max, 10));
    }
    health_limit = java_add_percent(health_limit, base.pet_fusion_percent);
    health_limit = health_limit.saturating_add(base.fusion_additions[0]);
    energy_limit = if base.pet_fusion_mp_from_previous {
        energy_limit.saturating_add(multiply_percent(
            effects.previous_mp_max,
            base.pet_fusion_percent,
        ))
    } else {
        java_add_percent(energy_limit, base.pet_fusion_percent)
    };
    energy_limit = energy_limit.saturating_add(base.fusion_additions[1]);
    let mut attack = apply_java_percentages(
        java_equipment_base(base.damage, attack_add),
        &attack_percent,
    );
    attack = java_add_percent(attack, base.pet_fusion_percent);
    attack = attack.saturating_add(base.fusion_additions[2]);
    if effects.seal_flags[0] {
        attack = java_add_percent(attack, 15);
    }
    if effects.worldcup {
        attack = java_add_percent(attack, 10);
    }
    if effects.gogeta {
        health_limit = java_add_percent(health_limit, 10);
        energy_limit = java_add_percent(energy_limit, 10);
        attack = java_add_percent(attack, 10);
    }
    attack = attack.saturating_add(base.fused_damage);
    attack = attack.saturating_add(multiply_percent(attack, i64::from(sexy_attack_percent)));
    attack = attack.saturating_sub(multiply_percent(attack, i64::from(attack_reduction)));
    let activation = activation_bonuses_from_counts(effects.counts, equipment);
    let attack = add_percent(attack, i64::from(activation.attack_percent));
    let banner_bonuses = van_hon_phien::bonuses(equipment);
    let stat_percent = banner_bonuses.stat_percent;
    DerivedPlayerStats {
        max_hp: add_percent(health_limit, stat_percent).max(1),
        max_mp: add_percent(energy_limit, stat_percent).max(1),
        attack: add_percent(attack, stat_percent).max(0),
        defense: apply_java_percentages(
            base.defense.saturating_mul(4).saturating_add(defense_add),
            &radar_options
                .iter()
                .filter(|option| option.option_id == 94)
                .map(|option| i64::from(option.param))
                .collect::<Vec<_>>(),
        )
        .max(0),
        critical: i64::from(
            base.critical
                .wrapping_add(critical_add)
                .wrapping_add(i32::from(activation.critical_percent)),
        )
        .saturating_add(banner_bonuses.critical_chance)
        .max(0),
    }
}

fn java_add_percent(value: i64, percent: i64) -> i64 {
    add_percent(value, percent)
}

fn java_equipment_base(base: i64, equipment_add: i64) -> i64 {
    base.saturating_add(equipment_add)
}

/// Item options use whole percentage points (for example `5` means 5%),
/// while `TechniqueBonuses` stores tenths of a percentage point.  Keep this
/// conversion in one place so stats granted by a nạm Sao Pha Lê option are
/// applied exactly like the same option granted by an intrinsic effect.
fn equipment_technique_bonuses(equipment: &[ItemStack]) -> TechniqueBonuses {
    let banner = van_hon_phien::bonuses(equipment);
    let tenths = |percent: i64| i16::try_from(percent.saturating_mul(10)).unwrap_or(i16::MAX);
    let mut bonuses = TechniqueBonuses {
        critical_damage_percent: tenths(banner.critical_damage_percent),
        hp_leech_percent: tenths(banner.leech_percent),
        mp_leech_percent: tenths(banner.leech_percent),
        ..TechniqueBonuses::default()
    };
    for option in equipment.iter().flat_map(|item| &item.options) {
        let value = option.param.max(0).saturating_mul(10);
        let value = i16::try_from(value).unwrap_or(i16::MAX);
        match option.option_id {
            5 | 293 => {
                bonuses.critical_damage_percent =
                    bonuses.critical_damage_percent.saturating_add(value);
            }
            94 | 289 => {
                bonuses.damage_reduction_percent =
                    bonuses.damage_reduction_percent.saturating_add(value);
            }
            95 | 153 => bonuses.hp_leech_percent = bonuses.hp_leech_percent.saturating_add(value),
            96 | 160 => bonuses.mp_leech_percent = bonuses.mp_leech_percent.saturating_add(value),
            97 => {
                bonuses.reflect_damage_percent =
                    bonuses.reflect_damage_percent.saturating_add(value);
            }
            19 => bonuses.mob_damage_percent = bonuses.mob_damage_percent.saturating_add(value),
            204 | 291 => bonuses.boss_damage_percent = bonuses.boss_damage_percent.saturating_add(value),
            108 => bonuses.dodge_chance = bonuses.dodge_chance.saturating_add(value),
            _ => {}
        }
    }
    bonuses
}

fn equipment_luck_percent(equipment: &[ItemStack]) -> u32 {
    equipment
        .iter()
        .flat_map(|item| &item.options)
        .filter(|option| option.option_id == 236)
        .fold(0_u32, |total, option| {
            total.saturating_add(option.param.max(0) as u32)
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActivationSetKind {
    Songoku,
    TienShinhan,
    Kirin,
    Picolo,
    OcTieu,
    PikkoroDaimao,
    Kakarot,
    Cadic,
    Nappa,
    Kaioken,
    Slug,
    DamageReduction,
    Nail,
    CadicM,
    UniverseKaio,
    Gohan,
    Goten,
    Frieza,
    Cumber,
    Champa,
}

pub fn activation_set_bonuses(equipment: &[ItemStack]) -> ActivationSetBonuses {
    activation_bonuses_from_counts(activation_set_counts(equipment), equipment)
}

fn activation_bonuses_from_counts(
    counts: [u8; 20],
    equipment: &[ItemStack],
) -> ActivationSetBonuses {
    let count = |kind: ActivationSetKind| counts[kind as usize];
    let universe_kaio = count(ActivationSetKind::UniverseKaio);
    let nail = count(ActivationSetKind::Nail);
    let cadic_m = count(ActivationSetKind::CadicM);
    let cumber = count(ActivationSetKind::Cumber);
    let beerus = beerus_set_bonus_percent(beerus_set_piece_count(equipment));
    let mut bonuses = ActivationSetBonuses {
        max_hp_percent: {
            let nappa = if count(ActivationSetKind::Nappa) == 5 {
                180
            } else {
                100
            };
            let cadic = if cadic_m >= 2 { 120 } else { 100 };
            nappa * cadic / 100 - 100
        },
        max_mp_percent: if count(ActivationSetKind::OcTieu) == 5 {
            100
        } else {
            0
        },
        attack_percent: beerus + if cumber == 5 { 20 } else { 0 },
        critical_percent: if cumber == 5 {
            100
        } else if universe_kaio >= 2 {
            20
        } else {
            0
        },
        critical_damage_percent: beerus
            + if cumber == 5 {
                100
            } else if nail >= 2 {
                20
            } else {
                0
            },
        damage_reduction_percent: if count(ActivationSetKind::DamageReduction) == 5 {
            80
        } else {
            0
        },
        luck_bonus: if count(ActivationSetKind::Gohan) == 5 {
            500
        } else {
            0
        },
        gold_drop_percent: if count(ActivationSetKind::Gohan) == 5 {
            250
        } else {
            0
        },
        potential_multiplier: if count(ActivationSetKind::Goten) == 5 {
            5
        } else {
            0
        },
        solar_flare_duration_percent: if count(ActivationSetKind::TienShinhan) == 5 {
            100
        } else {
            0
        },
        solar_flare_immune: equipment
            .iter()
            .any(|item| item.options.iter().any(|option| option.option_id == 116)),
        monkey_duration_percent: if count(ActivationSetKind::Cadic) == 5 {
            400
        } else {
            0
        },
        self_destruct_range_bonus: if cadic_m >= 2 { 200 } else { 0 },
        kaioken_hp_cost_percent: if universe_kaio == 5 {
            3
        } else if universe_kaio == 4 {
            5
        } else {
            10
        },
        masenko_cooldown_reduction_percent: if nail == 5 {
            50
        } else if nail == 4 {
            20
        } else {
            0
        },
        frieza_cooldown_reduction_percent: if count(ActivationSetKind::Frieza) == 5 {
            80
        } else {
            0
        },
        all_skill_cooldown_reduction_percent: 0,
        punch_max_hp_percent: 0,
        immortal_egg_minion: count(ActivationSetKind::PikkoroDaimao) == 5,
        champa_registered: count(ActivationSetKind::Champa) == 5,
        dragon_punch_damage_percent: 0,
        kamejoko_damage_percent: if count(ActivationSetKind::Songoku) == 5 {
            100
        } else {
            0
        },
        galick_damage_percent: if count(ActivationSetKind::Kakarot) == 5 {
            100
        } else {
            0
        },
        atomic_damage_percent: 0,
        makankosappo_damage_percent: if count(ActivationSetKind::Picolo) == 5 {
            50
        } else {
            0
        },
        masenko_damage_percent: if nail == 5 { 50 } else { 0 },
        chain_damage_percent: if count(ActivationSetKind::Slug) == 5 {
            50
        } else {
            0
        },
        kaioken_damage_percent: if count(ActivationSetKind::Kaioken) == 5 {
            50
        } else if universe_kaio == 5 {
            30
        } else {
            0
        },
        self_destruct_damage_percent: if cadic_m == 5 {
            40
        } else if cadic_m == 4 {
            20
        } else {
            0
        },
        spirit_bomb_damage_percent: if count(ActivationSetKind::Kirin) == 5 {
            100
        } else {
            0
        },
        egg_minion_damage_percent: if count(ActivationSetKind::PikkoroDaimao) == 5 {
            100
        } else {
            0
        },
        lien_hoan_damage_percent: 0,
        skill_visuals: u8::from(cadic_m == 5)
            | (u8::from(count(ActivationSetKind::Kaioken) == 5) << 1)
            | (u8::from(count(ActivationSetKind::Slug) == 5) << 2),
    };
    // Apply Special Awakening options (278..=292) from equipped permanent event costumes.
    for option in equipment.iter().flat_map(|item| &item.options) {
        let val = i16::try_from(option.param.max(0)).unwrap_or(i16::MAX);
        match option.option_id {
            278 => bonuses.kamejoko_damage_percent = bonuses.kamejoko_damage_percent.saturating_add(val),
            279 => bonuses.spirit_bomb_damage_percent = bonuses.spirit_bomb_damage_percent.saturating_add(val),
            280 => bonuses.kaioken_damage_percent = bonuses.kaioken_damage_percent.saturating_add(val),
            281 => bonuses.dragon_punch_damage_percent = bonuses.dragon_punch_damage_percent.saturating_add(val),
            282 => bonuses.chain_damage_percent = bonuses.chain_damage_percent.saturating_add(val),
            283 => bonuses.makankosappo_damage_percent = bonuses.makankosappo_damage_percent.saturating_add(val),
            284 => bonuses.egg_minion_damage_percent = bonuses.egg_minion_damage_percent.saturating_add(val),
            285 => bonuses.lien_hoan_damage_percent = bonuses.lien_hoan_damage_percent.saturating_add(val),
            286 => bonuses.self_destruct_damage_percent = bonuses.self_destruct_damage_percent.saturating_add(val),
            287 => bonuses.atomic_damage_percent = bonuses.atomic_damage_percent.saturating_add(val),
            288 => bonuses.galick_damage_percent = bonuses.galick_damage_percent.saturating_add(val),
            290 => bonuses.punch_max_hp_percent = bonuses.punch_max_hp_percent.saturating_add(val),
            292 => {
                bonuses.all_skill_cooldown_reduction_percent = bonuses
                    .all_skill_cooldown_reduction_percent
                    .saturating_add(val);
            }
            _ => {}
        }
    }
    bonuses
}

fn activation_set_counts(equipment: &[ItemStack]) -> [u8; 20] {
    let mut counts = [0_u8; 20];
    for slot in 0..5_u16 {
        let Some(item) = equipment.iter().find(|item| item.slot == slot) else {
            break;
        };
        let legacy = item
            .options
            .iter()
            .find_map(|option| match option.option_id {
                129 | 141 => Some(ActivationSetKind::Songoku),
                127 | 139 => Some(ActivationSetKind::TienShinhan),
                128 | 140 => Some(ActivationSetKind::Kirin),
                130 | 142 => Some(ActivationSetKind::Picolo),
                131 | 143 => Some(ActivationSetKind::OcTieu),
                132 | 144 => Some(ActivationSetKind::PikkoroDaimao),
                133 | 136 => Some(ActivationSetKind::Kakarot),
                134 | 137 => Some(ActivationSetKind::Cadic),
                135 | 138 => Some(ActivationSetKind::Nappa),
                250 | 253 => Some(ActivationSetKind::Kaioken),
                251 | 254 => Some(ActivationSetKind::Slug),
                252 | 255 => Some(ActivationSetKind::DamageReduction),
                _ => None,
            });
        let newer = item
            .options
            .iter()
            .find_map(|option| match option.option_id {
                237..=240 => Some(ActivationSetKind::Nail),
                241..=244 => Some(ActivationSetKind::CadicM),
                245..=248 => Some(ActivationSetKind::UniverseKaio),
                _ => None,
            });
        let extension = item
            .options
            .iter()
            .find_map(|option| match option.option_id {
                233 | 234 => Some(ActivationSetKind::Gohan),
                263 | 264 => Some(ActivationSetKind::Goten),
                265 | 266 => Some(ActivationSetKind::Frieza),
                267 | 268 => Some(ActivationSetKind::Cumber),
                269..=272 => Some(ActivationSetKind::Champa),
                _ => None,
            });
        for kind in legacy.into_iter().chain(newer).chain(extension) {
            counts[kind as usize] = counts[kind as usize].saturating_add(1);
        }
    }
    counts
}

impl PlayerSnapshot {
    pub fn refresh_derived_vitals(&mut self) {
        self.refresh_derived_vitals_at(unix_time_millis());
    }

    pub fn refresh_derived_vitals_at(&mut self, now_ms: u64) {
        self.base_hp = self.base_hp.clamp(0, MAX_GAME_VALUE);
        self.base_mp = self.base_mp.clamp(0, MAX_GAME_VALUE);
        self.base_damage = self.base_damage.clamp(0, MAX_GAME_VALUE);
        self.base_defense = self.base_defense.clamp(0, MAX_GAME_VALUE);
        self.gold = self.gold.clamp(0, MAX_GAME_VALUE);
        self.gems = self.gems.clamp(0, MAX_GAME_VALUE);
        self.ruby = self.ruby.clamp(0, MAX_GAME_VALUE);
        if let Some(pet) = &mut self.pet {
            pet.refresh_derived_vitals();
        }
        self.point_state.calculate(
            npoint::PointBase::player(self, now_ms),
            &self.equipment,
            &self.inventory,
            self.equipment_capacity,
            true,
            &self.active_radar_options(),
        );
        let stats = self.derived_stats_at(now_ms);
        self.max_hp = stats.max_hp;
        self.max_mp = stats.max_mp;
        self.hp = self.hp.clamp(0, self.max_hp);
        self.mp = self.mp.clamp(0, self.max_mp);
        self.point_state.set_previous_mp_max(self.max_mp);
        self.point_state.refresh_recovery_rates(stats);
        if let Some(pet) = &self.pet
            && self.equipment_capacity >= 6
            && pet.equipment_capacity >= 6
        {
            let owner_skin = self.equipment.iter().find(|item| item.slot == 5);
            let pet_skin = pet.equipment.iter().find(|item| item.slot == 5);
            self.point_state.set_gogeta(matches!(
                owner_skin
                    .zip(pet_skin)
                    .map(|(owner, pet)| (owner.template_id.0, pet.template_id.0)),
                Some((1693, 1553) | (1553, 1693))
            ));
        }
    }

    pub fn ensure_valid_capacities(&mut self) {
        let max_equipment_slot = self
            .equipment
            .iter()
            .map(|item| usize::from(item.slot))
            .max()
            .map_or(0, |max| max + 1);
        self.equipment_capacity = max_equipment_slot
            .max(self.equipment_capacity)
            .max(self.equipment_slot_created_at_ms.len());
        self.equipment_slot_created_at_ms
            .resize(self.equipment_capacity, 0);

        sanitize_container_slots(
            &mut self.inventory,
            &mut self.inventory_capacity,
            &mut self.inventory_slot_created_at_ms,
        );

        sanitize_container_slots(
            &mut self.box_items,
            &mut self.box_capacity,
            &mut self.box_slot_created_at_ms,
        );

        if let Some(pet) = &mut self.pet {
            let max_pet_equip_slot = pet
                .equipment
                .iter()
                .map(|item| usize::from(item.slot))
                .max()
                .map_or(0, |max| max + 1);
            pet.equipment_capacity = max_pet_equip_slot
                .max(pet.equipment_capacity)
                .max(pet.equipment_slot_created_at_ms.len());
            pet.equipment_slot_created_at_ms
                .resize(pet.equipment_capacity, 0);
        }
    }

    pub fn validate_item_credit(
        &self,
        template_id: ItemTemplateId,
        quantity: i64,
    ) -> Result<(), DomainError> {
        if template_id == CHILL_COIN_TEMPLATE_ID {
            let total = self
                .inventory
                .iter()
                .chain(&self.box_items)
                .chain(&self.equipment)
                .filter(|item| item.template_id == template_id)
                .try_fold(quantity, |total, item| total.checked_add(item.quantity))
                .ok_or(DomainError::ArithmeticOverflow)?;
            if !(0..=MAX_GAME_VALUE).contains(&total) {
                return Err(DomainError::InvalidQuantity);
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        self.validate_item_credit(CHILL_COIN_TEMPLATE_ID, 0)?;
        let name_len = self.name.chars().count();
        if !(1..=30).contains(&name_len) {
            return Err(DomainError::InvalidName);
        }
        if self.rebirth_count > MAX_REBIRTHS {
            return Err(DomainError::InvalidQuantity);
        }
        if self.hp < 0 || self.max_hp < 1 || self.mp < 0 || self.max_mp < 1 {
            return Err(DomainError::ArithmeticOverflow);
        }
        if self.used_gift_codes.iter().any(|code| {
            code.is_empty()
                || code.len() > 40
                || !code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        }) {
            return Err(DomainError::InvalidQuantity);
        }
        let mut gift_codes = std::collections::HashSet::with_capacity(self.used_gift_codes.len());
        if self
            .used_gift_codes
            .iter()
            .map(|code| code.to_ascii_uppercase())
            .any(|code| !gift_codes.insert(code))
        {
            return Err(DomainError::InvalidQuantity);
        }
        self.magic_tree.validate()?;
        self.validate_radar_cards()?;
        if let Some(pet) = &self.pet {
            pet.validate()?;
        }
        for fragment in self.intrinsic.technique.fragments {
            if fragment.affixes.iter().filter(|affix| affix.locked).count() > 2
                || fragment.affixes.iter().any(|affix| {
                    (matches!(affix.stat, FragmentStat::Empty) && affix.value != 0)
                        || (!matches!(affix.stat, FragmentStat::Empty) && affix.value <= 0)
                })
            {
                return Err(DomainError::InvalidQuantity);
            }
        }
        if !item_slots_are_valid(&self.equipment, self.equipment_capacity)
            || self.equipment_slot_created_at_ms.len() != self.equipment_capacity
        {
            return Err(DomainError::InvalidQuantity);
        }
        if !item_slots_are_valid(&self.inventory, self.inventory_capacity)
            || self.inventory_slot_created_at_ms.len() != self.inventory_capacity
        {
            return Err(DomainError::InvalidQuantity);
        }
        if !item_slots_are_valid(&self.box_items, self.box_capacity)
            || self.box_slot_created_at_ms.len() != self.box_capacity
        {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(())
    }
}

fn unix_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn apply_java_percentages(mut value: i64, percentages: &[i64]) -> i64 {
    for percentage in percentages {
        value = add_percent(value, *percentage);
    }
    value
}

fn sanitize_container_slots(
    items: &mut Vec<ItemStack>,
    capacity: &mut usize,
    slot_created_at_ms: &mut Vec<u64>,
) {
    let max_slot = items
        .iter()
        .map(|item| usize::from(item.slot))
        .max()
        .map_or(0, |max| max + 1);
    *capacity = max_slot.max(*capacity).max(slot_created_at_ms.len());
    slot_created_at_ms.resize(*capacity, 0);

    let mut used_slots = std::collections::BTreeSet::new();
    let mut to_reassign = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let slot = usize::from(item.slot);
        if slot < *capacity && used_slots.insert(slot) {
            // Valid and unique slot
        } else {
            to_reassign.push(idx);
        }
    }

    if !to_reassign.is_empty() {
        let mut next_free_slot = 0;
        for idx in to_reassign {
            while used_slots.contains(&next_free_slot) {
                next_free_slot += 1;
            }
            if next_free_slot >= *capacity {
                *capacity = next_free_slot + 1;
                slot_created_at_ms.resize(*capacity, 0);
            }
            used_slots.insert(next_free_slot);
            items[idx].slot = u16::try_from(next_free_slot).unwrap_or(u16::MAX);
            if let Some(created) = slot_created_at_ms.get_mut(next_free_slot) {
                if *created == 0 {
                    *created = items[idx].created_at_ms;
                }
            }
            next_free_slot += 1;
        }
    }
}

fn item_slots_are_valid(items: &[ItemStack], capacity: usize) -> bool {
    let mut slots: Vec<_> = items.iter().map(|item| item.slot).collect();
    slots.sort_unstable();
    items.iter().all(|item| {
        item.quantity > 0
            && usize::from(item.slot) < capacity
            && item.options.iter().all(equipment_star_param_within_limit)
    }) && !slots.windows(2).any(|pair| pair[0] == pair[1])
}

#[cfg(test)]
mod npoint_arithmetic_tests;

#[cfg(test)]
mod npoint_clothes_phase_tests;

#[cfg(test)]
mod wide_stats_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_hunt_counter_matches_all_279_original_java_rows() {
        let mut sequences = std::collections::HashMap::new();
        let mut checked = 0;
        for row in include_str!("../testdata/boss_hunt_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let initial = EventPointState {
                boss_hunt: fields[2].parse().unwrap(),
                fireworks: fields[7].parse().unwrap(),
                lucky_money: fields[8].parse().unwrap(),
            };
            let mut independent = initial;
            let state = if fields[1].starts_with("sequence-") {
                sequences
                    .entry(fields[0].parse::<usize>().unwrap() / 31)
                    .or_insert(initial)
            } else {
                &mut independent
            };
            assert_eq!(
                state.boss_hunt, initial.boss_hunt,
                "before case={}",
                fields[0]
            );
            match fields[1] {
                "add" | "base" | "sequence-add" => state.add_boss_hunt(fields[3].parse().unwrap()),
                "subtract" | "sequence-subtract" => {
                    state.subtract_boss_hunt(fields[3].parse().unwrap())
                }
                other => panic!("unknown original BHM operation {other}"),
            }
            assert_eq!(
                state.boss_hunt.to_string(),
                fields[4],
                "after case={}",
                fields[0]
            );
            assert_eq!(
                state.fireworks, initial.fireworks,
                "fireworks case={}",
                fields[0]
            );
            assert_eq!(
                state.lucky_money, initial.lucky_money,
                "lucky money case={}",
                fields[0]
            );
            assert_eq!(
                fields[4], fields[10],
                "original BHM save binding case={}",
                fields[0]
            );
            assert_eq!(
                fields[5], fields[6],
                "original wallet isolation case={}",
                fields[0]
            );
            checked += 1;
        }
        assert_eq!(checked, 279);
        assert_eq!(sequences.len(), 9);
    }

    #[test]
    fn rejects_unknown_gender() {
        assert_eq!(Gender::try_from(3), Err(DomainError::InvalidGender(3)));
    }

    #[test]
    fn rejects_zero_item_quantity() {
        assert_eq!(
            ItemStack::new(ItemTemplateId(1), 0),
            Err(DomainError::InvalidQuantity)
        );
    }

    #[test]
    fn black_ball_rewards_expire_and_expose_all_combat_bonuses() {
        let now_ms = 10_000;
        let mut rewards = BlackBallRewardState::default();
        for star in 1..=7 {
            rewards.award(star, now_ms).unwrap();
        }

        assert!(rewards.is_active(1, now_ms));
        assert_eq!(
            rewards.expires_at_ms,
            [now_ms + BLACK_BALL_REWARD_DURATION_MS; 7]
        );
        assert_eq!(rewards.quantities, [1; 7]);
        let bonuses = rewards.combat_bonuses_at(now_ms);
        assert_eq!(bonuses.hp_leech_percent, 350);
        assert_eq!(bonuses.reflect_damage_percent, 350);
        assert_eq!(bonuses.critical_damage_percent, 350);
        assert_eq!(bonuses.dodge_chance, 140);

        rewards.award(1, now_ms + 1).unwrap();
        assert_eq!(rewards.quantities[0], 2);
        assert!(!rewards.is_active(1, now_ms + BLACK_BALL_REWARD_DURATION_MS + 2));
        assert!(rewards.award(0, now_ms).is_err());
        assert!(rewards.award(8, now_ms).is_err());
    }

    #[test]
    fn black_ball_dragon_blessing_is_temporary_and_single_choice() {
        let now_ms = 10_000;
        let mut state = ItemTimeState::default();
        state
            .activate_black_ball_blessing(BlackBallBlessing::HpMpX7, now_ms)
            .unwrap();

        assert_eq!(
            state.black_ball_blessing_at(now_ms),
            Some(BlackBallBlessing::HpMpX7)
        );
        assert_eq!(
            state.black_ball_blessing_until_ms(),
            now_ms + BLACK_BALL_BLESSING_DURATION_MS
        );
        assert!(
            state
                .activate_black_ball_blessing(BlackBallBlessing::DamageX5, now_ms + 1)
                .is_err()
        );
        assert_eq!(
            state.black_ball_blessing_at(now_ms + BLACK_BALL_BLESSING_DURATION_MS),
            None
        );
        assert!(state.clear_black_ball_blessing());
        assert!(!state.clear_black_ball_blessing());
    }

    #[test]
    fn pet_validation_accepts_equipment_boosted_vitals() {
        let pet = PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 1,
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
            point_state: crate::PointCalculationState::default(),
            hp: 150,
            mp: 125,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        };

        assert_eq!(pet.validate(), Ok(()));
    }

    #[test]
    fn pet_equipment_uses_the_same_core_stat_projection_as_player_equipment() {
        let equipment = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(0),
            quantity: 1,
            options: vec![
                ItemOption {
                    option_id: 6,
                    param: 30,
                },
                ItemOption {
                    option_id: 47,
                    param: 3,
                },
                ItemOption {
                    option_id: 50,
                    param: 10,
                },
                ItemOption {
                    option_id: 50,
                    param: 20,
                },
            ],
            created_at_ms: 0,
        }];
        let expected = derive_equipment_stats(200, 100, 10, 2, 1, &equipment, false);
        let pet = PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 2_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 200,
            base_mp: 100,
            base_damage: 10,
            base_defense: 2,
            base_critical: 1,
            point_state: crate::PointCalculationState::default(),
            hp: 230,
            mp: 100,
            equipment,
            equipment_capacity: 1,
            equipment_slot_created_at_ms: vec![0],
            skills: Vec::new(),
        };
        assert_eq!(pet.derived_stats(), expected);
    }

    #[test]
    fn activation_sets_require_contiguous_body_pieces_and_apply_legacy_bonuses() {
        let set = |option_id| {
            (0..5_u16)
                .map(|slot| ItemStack {
                    slot,
                    template_id: ItemTemplateId(i16::try_from(slot).unwrap()),
                    quantity: 1,
                    options: vec![ItemOption {
                        option_id,
                        param: 0,
                    }],
                    created_at_ms: 0,
                })
                .collect::<Vec<_>>()
        };

        let nappa = set(135);
        assert_eq!(
            derive_equipment_stats(1_000, 500, 100, 0, 0, &nappa, true).max_hp,
            1_800
        );

        let songoku = activation_set_bonuses(&set(129));
        assert_eq!(songoku.skill_damage_percent(SkillTemplateId(1)), 100);

        let mut broken = set(129);
        broken.remove(2);
        assert_eq!(
            activation_set_bonuses(&broken).skill_damage_percent(SkillTemplateId(1)),
            0
        );
    }

    #[test]
    fn staged_activation_sets_unlock_two_four_and_five_piece_effects() {
        let equipment = (0..5_u16)
            .map(|slot| ItemStack {
                slot,
                template_id: ItemTemplateId(i16::try_from(slot).unwrap()),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 237,
                    param: 0,
                }],
                created_at_ms: 0,
            })
            .collect::<Vec<_>>();
        let bonuses = activation_set_bonuses(&equipment);
        assert_eq!(bonuses.critical_damage_percent, 20);
        assert_eq!(bonuses.masenko_cooldown_reduction_percent, 50);
        assert_eq!(bonuses.skill_damage_percent(SkillTemplateId(3)), 50);
    }

    #[test]
    fn charm_time_starts_from_now_then_extends_an_active_deadline() {
        let mut charms = CharmState::default();
        charms.add_minutes(ItemTemplateId(213), 60, 1_000).unwrap();
        assert_eq!(charms.wisdom_until_ms, 3_601_000);
        charms.add_minutes(ItemTemplateId(213), 30, 2_000).unwrap();
        assert_eq!(charms.wisdom_until_ms, 5_401_000);
        assert_eq!(charms.deadline(ItemTemplateId(213)), Some(5_401_000));
        assert_eq!(charms.deadline(ItemTemplateId(999)), None);
    }

    #[test]
    fn charm_shop_durations_match_all_original_4800_signed_deadline_steps() {
        let templates = [213, 214, 215, 216, 217, 218, 219, 522, 671, 672];
        let mut checked = 0;
        for row in include_str!("../../nro-server/testdata/charm_shop_deadlines_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let values = fields[23]
                .split(';')
                .map(|value| value.parse::<i64>().unwrap())
                .collect::<Vec<_>>();
            let mut charms = CharmState {
                wisdom_until_ms: values[0],
                strength_until_ms: values[1],
                armor_until_ms: values[2],
                heroic_until_ms: values[3],
                immortality_until_ms: values[4],
                endurance_until_ms: values[5],
                attraction_until_ms: values[6],
                disciple_until_ms: values[7],
                wisdom_x3_until_ms: values[8],
                wisdom_x4_until_ms: values[9],
                aura_until_ms: 0,
            };
            if fields[16] != fields[20] {
                let minutes = match fields[3] {
                    "6" => 60,
                    "7" => 480,
                    "8" => 43_200,
                    _ => unreachable!(),
                };
                charms
                    .add_minutes(
                        ItemTemplateId(fields[6].parse().unwrap()),
                        minutes,
                        fields[13].parse().unwrap(),
                    )
                    .unwrap();
            }
            let actual = templates
                .iter()
                .map(|template| {
                    charms
                        .deadline(ItemTemplateId(*template))
                        .unwrap()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(";");
            assert_eq!(actual, fields[24], "case={}/{}", fields[0], fields[1]);
            checked += 1;
        }
        assert_eq!(checked, 4800);
    }

    #[test]
    fn negative_and_wrapped_charm_deadlines_are_not_active_at_positive_clock() {
        let mut charms = CharmState {
            wisdom_until_ms: i64::MIN,
            strength_until_ms: -1,
            armor_until_ms: i64::MIN,
            heroic_until_ms: -1,
            immortality_until_ms: i64::MIN,
            endurance_until_ms: -1,
            attraction_until_ms: i64::MIN,
            disciple_until_ms: -1,
            wisdom_x3_until_ms: i64::MIN,
            wisdom_x4_until_ms: -1,
            aura_until_ms: -1,
        };
        for template in [213, 214, 215, 216, 217, 218, 219, 522, 671, 672, 999] {
            assert!(!charms.active_at(ItemTemplateId(template), 1));
        }
        charms.wisdom_until_ms = i64::MAX;
        assert!(charms.active_at(ItemTemplateId(213), 1));
        assert!(!charms.active_at(ItemTemplateId(213), u64::try_from(i64::MAX).unwrap()));
    }

    #[test]
    fn legacy_item_time_ages_timers_without_changing_icons() {
        let mut values = [0_i64; LEGACY_ITEM_TIME_FIELDS];
        values[ITEM_TIME_TDLT_INDEX] = 10;
        values[ITEM_TIME_CAPSULE_DETECTOR_INDEX] = 90_000;
        values[ITEM_TIME_DEMON_TAIL_INDEX] = 120_000;
        values[ITEM_TIME_DISCIPLE_DOUBLE_INDEX] = 60_000;
        values[ITEM_TIME_MASK_INDEX] = 180_000;
        values[15] = 7_149;
        let state = ItemTimeState::from_legacy(&values, 1_000).unwrap();

        assert!(state.demon_tail_active(60_999));
        assert!(state.capsule_detector_active(60_999));
        assert!(!state.disciple_double_active(61_000));
        assert!(state.mask_active(61_000));
        let aged = state.legacy_values_at(61_000);
        assert_eq!(aged[ITEM_TIME_TDLT_INDEX], 9);
        assert_eq!(aged[ITEM_TIME_CAPSULE_DETECTOR_INDEX], 30_000);
        assert_eq!(aged[ITEM_TIME_DEMON_TAIL_INDEX], 60_000);
        assert_eq!(aged[15], 7_149);
    }

    #[test]
    fn persisted_item_time_restores_absolute_baselines_and_holy_water() {
        let mut values = [0_i64; LEGACY_ITEM_TIME_FIELDS];
        values[ITEM_TIME_DEMON_TAIL_INDEX] = 120_000;
        values[15] = 7_149;
        let state = ItemTimeState::from_persisted(&values, 50_000, 7, 250_000).unwrap();

        assert_eq!(state.rebased_at_ms(), 50_000);
        assert_eq!(state.legacy_values_at(50_000), values);
        assert_eq!(state.demon_tail_remaining_ms(110_000), 60_000);
        assert_eq!(state.persisted_holy_water_multiplier(), 7);
        assert_eq!(state.holy_water_multiplier(249_999), 7);
        assert_eq!(state.holy_water_until_ms(), 250_000);
        assert!(ItemTimeState::from_persisted(&values, 50_000, 0, 1).is_err());
        assert!(ItemTimeState::from_persisted(&values, 50_000, 3, 250_000).is_err());
        assert!(ItemTimeState::from_persisted(&values, 50_000, 7, 0).is_err());
    }

    #[test]
    fn item_time_and_intrinsic_expose_progression_modifiers() {
        let mut state = ItemTimeState::default();
        state.activate_holy_water(7, 2_000).unwrap();
        assert_eq!(state.holy_water_multiplier(1_999), 7);
        assert_eq!(state.holy_water_penalty_percent(1_999), 45);
        assert_eq!(state.holy_water_remaining_ms(1_500), 500);
        assert_eq!(state.holy_water_multiplier(2_000), 0);
        state.activate_capsule_detector(3_000);
        state.activate_demon_tail(3_000);
        state.activate_disciple_double(3_000);
        state.activate_mask(3_000);
        assert_eq!(
            state.demon_tail_remaining_ms(3_001),
            LEGACY_TIMED_ITEM_DURATION_MS - 1
        );
        assert!(state.capsule_detector_active(3_001));
        assert!(state.disciple_double_active(3_001));
        assert!(state.mask_active(3_001));
        assert_eq!(
            IntrinsicState {
                id: 24,
                param1: 15,
                ..IntrinsicState::default()
            }
            .progression_bonus_percent(),
            15
        );
    }

    #[test]
    fn java_intrinsic_gold_and_progression_bonuses_are_restored() {
        let mut intrinsic = IntrinsicState {
            id: 23,
            param1: 125,
            ..IntrinsicState::default()
        };
        assert_eq!(intrinsic.dropped_gold_bonus_percent(), 125);
        assert_eq!(intrinsic.progression_bonus_percent(), 0);
        intrinsic.id = 24;
        intrinsic.param1 = 20;
        assert_eq!(intrinsic.progression_bonus_percent(), 20);
        assert_eq!(intrinsic.dropped_gold_bonus_percent(), 0);
    }

    #[test]
    fn technique_affixes_aggregate_with_caps_and_cores_target_expected_skills() {
        let mut intrinsic = IntrinsicState::default();
        intrinsic.technique.core = TechniqueCore::Truth;
        intrinsic.technique.fragments[0].affixes = [
            FragmentAffix {
                stat: FragmentStat::AttackPercent,
                value: 18,
                quality: FragmentQuality::Red,
                locked: false,
            },
            FragmentAffix {
                stat: FragmentStat::CriticalDamagePercent,
                value: 13,
                quality: FragmentQuality::Orange,
                locked: false,
            },
            FragmentAffix {
                stat: FragmentStat::HpLeechPercent,
                value: 10,
                quality: FragmentQuality::Red,
                locked: false,
            },
        ];
        for fragment in &mut intrinsic.technique.fragments[1..] {
            fragment.affixes[0] = FragmentAffix {
                stat: FragmentStat::HpLeechPercent,
                value: 10,
                quality: FragmentQuality::Red,
                locked: false,
            };
        }

        let bonuses = intrinsic.technique_bonuses();
        assert_eq!(bonuses.attack_percent, 18);
        assert_eq!(bonuses.critical_damage_percent, 13);
        assert_eq!(bonuses.hp_leech_percent, 40);
        assert_eq!(intrinsic.core_damage_percent(SkillTemplateId(1)), 150);
        assert_eq!(intrinsic.core_damage_percent(SkillTemplateId(3)), 0);

        intrinsic.technique.core = TechniqueCore::Combo;
        assert_eq!(intrinsic.core_damage_percent(SkillTemplateId(17)), 150);
        assert_eq!(intrinsic.core_damage_percent(SkillTemplateId(25)), 150);
        assert_eq!(intrinsic.core_damage_percent(SkillTemplateId(1)), 0);

        intrinsic.technique.core = TechniqueCore::Rebirth;
        assert_eq!(intrinsic.healing_bonus_percent(), 50);
        assert_eq!(
            intrinsic.core_cooldown_reduction_percent(SkillTemplateId(6)),
            50
        );
        assert_eq!(
            intrinsic.core_cooldown_reduction_percent(SkillTemplateId(1)),
            0
        );
    }

    #[test]
    fn equipped_crystal_options_feed_combat_technique_bonuses() {
        let equipment = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            options: vec![
                ItemOption {
                    option_id: 5,
                    param: 5,
                },
                ItemOption {
                    option_id: 94,
                    param: 2,
                },
                ItemOption {
                    option_id: 95,
                    param: 5,
                },
                ItemOption {
                    option_id: 96,
                    param: 3,
                },
                ItemOption {
                    option_id: 97,
                    param: 4,
                },
                ItemOption {
                    option_id: 108,
                    param: 2,
                },
            ],
            created_at_ms: 0,
        }];
        let bonuses = equipment_technique_bonuses(&equipment);
        assert_eq!(bonuses.critical_damage_percent, 50);
        assert_eq!(bonuses.damage_reduction_percent, 20);
        assert_eq!(bonuses.hp_leech_percent, 50);
        assert_eq!(bonuses.mp_leech_percent, 30);
        assert_eq!(bonuses.reflect_damage_percent, 40);
        assert_eq!(bonuses.dodge_chance, 20);
    }

    #[test]
    fn equipped_option_116_grants_solar_flare_immunity() {
        let equipment = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 116,
                param: 0,
            }],
            created_at_ms: 0,
        }];
        assert!(activation_set_bonuses(&equipment).solar_flare_immune);
        assert!(!activation_set_bonuses(&[]).solar_flare_immune);
    }

    #[test]
    fn monkey_bonus_all_levels_and_set_durations_use_the_strict_java_expiry_boundary() {
        let mut state = ItemTimeState::default();
        assert_eq!(state.monkey_level_at(0), 0);
        for point in 1..=7 {
            for multiplier in [1, 5] {
                let deadline = (u64::from(point) + 5) * 10_000 * multiplier;
                state.set_monkey_bonus(point, deadline);
                assert_eq!(state.monkey_level_at(deadline - 1), point);
                assert_eq!(state.monkey_level_at(deadline), point);
                assert_eq!(state.monkey_level_at(deadline + 1), 0);
                state.set_monkey_bonus(0, deadline);
                assert_eq!(state.monkey_level_at(deadline), 0);
            }
        }
    }

    #[test]
    fn movement_speed_matches_java_integer_steps_and_byte_wrapping() {
        assert_eq!(equipment_movement_speed(&[]), 5);
        for (percent, expected) in [
            (0, 5),
            (99, 5),
            (100, 8),
            (199, 8),
            (200, 11),
            (-99, 5),
            (-100, 2),
            (-200, 255),
            (4_100, 128),
        ] {
            let mut item = ItemStack::new(ItemTemplateId(1), 1).unwrap();
            item.options = vec![ItemOption {
                option_id: 16,
                param: percent,
            }];
            assert_eq!(
                equipment_movement_speed(&[item]),
                expected,
                "percent={percent}"
            );
        }
        let mut item = ItemStack::new(ItemTemplateId(1), 1).unwrap();
        item.options = vec![
            ItemOption {
                option_id: 16,
                param: 50,
            },
            ItemOption {
                option_id: 114,
                param: 50,
            },
            ItemOption {
                option_id: 148,
                param: 99,
            },
            ItemOption {
                option_id: 1,
                param: 10_000,
            },
        ];
        assert_eq!(equipment_movement_speed(&[item]), 8);
    }

    #[test]
    fn whistle_bonus_all_levels_uses_the_strict_java_expiry_boundary() {
        let mut state = ItemTimeState::default();
        assert_eq!(state.whistle_hp_bonus_at(0), 0);
        for point in 1..=7 {
            let percent = (point + 3) * 10;
            state.set_whistle_hp_bonus(percent, 30_000);
            assert_eq!(state.whistle_hp_bonus_at(29_999), percent);
            assert_eq!(state.whistle_hp_bonus_at(30_000), percent);
            assert_eq!(state.whistle_hp_bonus_at(30_001), 0);
            state.set_whistle_hp_bonus(0, 30_000);
            assert_eq!(state.whistle_hp_bonus_at(30_000), 0);
        }
    }

    #[test]
    fn holy_water_reduces_runtime_combat_stats_without_changing_base_values() {
        let mut player = PlayerSnapshot {
            id: PlayerId(1),
            account_id: AccountId(1),
            clan_id: None,
            name: "tester".to_owned(),
            gender: Gender::Earth,
            head: 0,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position { x: 0, y: 0 },
            hp: 1_000,
            max_hp: 1_000,
            mp: 800,
            max_mp: 800,
            limit_power: 0,
            power: 0,
            potential: 0,
            stamina: 0,
            max_stamina: 0,
            base_hp: 1_000,
            base_mp: 800,
            base_damage: 400,
            base_defense: 0,
            base_critical: 0,
            point_state: crate::PointCalculationState::default(),
            activity_points: 0,
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event_currency: 0,
            event_points: EventPointState::default(),
            black_ball_rewards: BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            inventory: Vec::new(),
            inventory_capacity: 0,
            inventory_slot_created_at_ms: Vec::new(),
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        };
        player.item_time.activate_holy_water(5, 2_000).unwrap();

        assert_eq!(
            player.derived_stats_at(1_000),
            DerivedPlayerStats {
                max_hp: 650,
                max_mp: 520,
                attack: 260,
                defense: 0,
                critical: 0,
            }
        );
        assert_eq!(player.derived_stats_at(2_000).max_hp, 1_000);
        player.refresh_derived_vitals_at(1_000);
        assert_eq!((player.hp, player.max_hp), (650, 650));
        assert_eq!((player.mp, player.max_mp), (520, 520));
        assert_eq!(
            (player.base_hp, player.base_mp, player.base_damage),
            (1_000, 800, 400)
        );
        player.item_time.set_whistle_hp_bonus(40, 3_000);
        assert_eq!(player.derived_stats_at(2_500).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_000).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_001).max_hp, 1_000);
        player.item_time.set_monkey_bonus(1, 3_500);
        assert_eq!(player.derived_stats_at(2_500).max_hp, 1_960);
        assert_eq!(player.derived_stats_at(2_500).attack, 416);
        assert_eq!(player.derived_stats_at(3_000).max_hp, 1_960);
        assert_eq!(player.derived_stats_at(3_001).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_500).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_501).max_hp, 1_000);
        player.item_time.set_monkey_bonus(1, 3_000);
        player.item_time.set_whistle_hp_bonus(40, 3_500);
        assert_eq!(player.derived_stats_at(3_000).max_hp, 1_960);
        assert_eq!(player.derived_stats_at(3_001).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_500).max_hp, 1_400);
        assert_eq!(player.derived_stats_at(3_501).max_hp, 1_000);
        assert_eq!(player.base_hp, 1_000);
    }

    #[test]
    fn equipment_options_derive_java_core_stats_in_order() {
        let mut player = PlayerSnapshot {
            id: PlayerId(1),
            account_id: AccountId(1),
            clan_id: None,
            name: "tester".to_owned(),
            gender: Gender::Earth,
            head: 0,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position::default(),
            hp: 250,
            max_hp: 250,
            mp: 100,
            max_mp: 100,
            limit_power: 0,
            power: 2_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 200,
            base_mp: 100,
            base_damage: 10,
            base_defense: 2,
            base_critical: 1,
            point_state: crate::PointCalculationState::default(),
            activity_points: 0,
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event_currency: 0,
            event_points: EventPointState::default(),
            black_ball_rewards: BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(0),
                quantity: 1,
                options: vec![
                    ItemOption {
                        option_id: 6,
                        param: 30,
                    },
                    ItemOption {
                        option_id: 47,
                        param: 3,
                    },
                    ItemOption {
                        option_id: 50,
                        param: 10,
                    },
                    ItemOption {
                        option_id: 50,
                        param: 20,
                    },
                ],
                created_at_ms: 0,
            }],
            equipment_capacity: 1,
            equipment_slot_created_at_ms: vec![0],
            inventory: Vec::new(),
            inventory_capacity: 0,
            inventory_slot_created_at_ms: Vec::new(),
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        };

        assert_eq!(
            player.derived_stats(),
            DerivedPlayerStats {
                max_hp: 230,
                max_mp: 100,
                attack: 13,
                defense: 11,
                critical: 1,
            }
        );
        player.refresh_derived_vitals();
        assert_eq!((player.hp, player.max_hp), (230, 230));
    }

    #[test]
    fn active_disciple_fusion_adds_pet_hp_mp_and_attack_only() {
        let mut player = PlayerSnapshot {
            id: PlayerId(1),
            account_id: AccountId(1),
            clan_id: None,
            name: "fusioner".to_owned(),
            gender: Gender::Earth,
            head: 0,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position::default(),
            hp: 100,
            max_hp: 100,
            mp: 120,
            max_mp: 120,
            limit_power: 0,
            power: 2_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 120,
            base_damage: 20,
            base_defense: 2,
            base_critical: 1,
            point_state: crate::PointCalculationState::default(),
            activity_points: 0,
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event_currency: 0,
            event_points: EventPointState::default(),
            black_ball_rewards: BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            inventory: Vec::new(),
            inventory_capacity: 0,
            inventory_slot_created_at_ms: Vec::new(),
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: Some(PetSnapshot {
                type_pet: 0,
                gender: 0,
                name: "Disciple".to_owned(),
                fusion_type: 4,
                fusion_remaining_ms: 600_000,
                status: i8::from(PetStatus::Fusion),
                limit_power: 0,
                power: 1_500,
                potential: 0,
                stamina: 1_000,
                max_stamina: 1_000,
                base_hp: 50,
                base_mp: 60,
                base_damage: 7,
                base_defense: 9,
                base_critical: 10,
                point_state: crate::PointCalculationState::default(),
                hp: 50,
                mp: 60,
                equipment: Vec::new(),
                equipment_capacity: 0,
                equipment_slot_created_at_ms: Vec::new(),
                skills: Vec::new(),
            }),
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        };

        assert_eq!(
            player.derived_stats(),
            DerivedPlayerStats {
                max_hp: 150,
                max_mp: 180,
                attack: 27,
                defense: 8,
                critical: 1,
            }
        );
        player.pet.as_mut().unwrap().fusion_type = 0;
        assert_eq!(player.derived_stats().max_hp, 100);
    }

    #[test]
    fn comprehensive_activation_sets_verification_all_sets() {
        let make_set = |option_id: i16, count: u16| {
            (0..count)
                .map(|slot| ItemStack {
                    slot,
                    template_id: ItemTemplateId(i16::try_from(slot).unwrap()),
                    quantity: 1,
                    options: vec![ItemOption {
                        option_id,
                        param: 0,
                    }],
                    created_at_ms: 0,
                })
                .collect::<Vec<_>>()
        };

        let nappa_full = make_set(135, 5);
        assert_eq!(activation_set_bonuses(&nappa_full).max_hp_percent, 80);
        let nappa_four = make_set(135, 4); // 4 pieces missing 1
        assert_eq!(activation_set_bonuses(&nappa_four).max_hp_percent, 0);

        let octieu_131 = make_set(131, 5);
        assert_eq!(activation_set_bonuses(&octieu_131).max_mp_percent, 100);
        assert_eq!(
            activation_set_bonuses(&octieu_131).skill_damage_percent(SkillTemplateId(2)),
            0
        );
        let octieu_143 = make_set(143, 5);
        assert_eq!(activation_set_bonuses(&octieu_143).max_mp_percent, 100);

        let picolo_130 = make_set(130, 5);
        assert_eq!(activation_set_bonuses(&picolo_130).max_mp_percent, 0);
        assert_eq!(
            activation_set_bonuses(&picolo_130).skill_damage_percent(SkillTemplateId(11)),
            50
        );
        let picolo_142 = make_set(142, 5);
        assert_eq!(activation_set_bonuses(&picolo_142).max_mp_percent, 0);
        assert_eq!(
            activation_set_bonuses(&picolo_142).skill_damage_percent(SkillTemplateId(11)),
            50
        );

        let slug_251 = make_set(251, 5);
        assert_eq!(
            activation_set_bonuses(&slug_251).skill_damage_percent(SkillTemplateId(17)),
            50
        );
        let slug_254 = make_set(254, 5);
        assert_eq!(
            activation_set_bonuses(&slug_254).skill_damage_percent(SkillTemplateId(17)),
            50
        );

        let yamcha_250 = make_set(250, 5);
        assert_eq!(
            activation_set_bonuses(&yamcha_250).skill_damage_percent(SkillTemplateId(9)),
            50
        );
        let yamcha_253 = make_set(253, 5);
        assert_eq!(
            activation_set_bonuses(&yamcha_253).skill_damage_percent(SkillTemplateId(9)),
            50
        );

        // 6. Broly: 252/255 -> 80% damage reduction
        let broly_252 = make_set(252, 5);
        assert_eq!(
            activation_set_bonuses(&broly_252).damage_reduction_percent,
            80
        );
        let broly_255 = make_set(255, 5);
        assert_eq!(
            activation_set_bonuses(&broly_255).damage_reduction_percent,
            80
        );
        let broly_four = make_set(252, 4);
        assert_eq!(
            activation_set_bonuses(&broly_four).damage_reduction_percent,
            0
        );

        // 7. CadicM: 241..244 -> self destruct +40% (5pcs), +20% (4pcs)
        let cadic_5 = make_set(241, 5);
        assert_eq!(
            activation_set_bonuses(&cadic_5).skill_damage_percent(SkillTemplateId(14)),
            40
        );
        assert_eq!(
            activation_set_bonuses(&cadic_5).self_destruct_range_bonus,
            200
        );
        assert_eq!(activation_set_bonuses(&cadic_5).max_hp_percent, 20);
        let cadic_4 = make_set(241, 4);
        assert_eq!(
            activation_set_bonuses(&cadic_4).skill_damage_percent(SkillTemplateId(14)),
            20
        );

        // 8. Gohan: 233/234 -> luck +500, gold +250
        let gohan_233 = make_set(233, 5);
        assert_eq!(activation_set_bonuses(&gohan_233).luck_bonus, 500);
        assert_eq!(activation_set_bonuses(&gohan_233).gold_drop_percent, 250);

        // 9. Goten: 263/264 -> potential multiplier x5
        let goten_263 = make_set(263, 5);
        assert_eq!(activation_set_bonuses(&goten_263).potential_multiplier, 5);

        // 10. Frieza: 265/266 -> -80% cooldown for Kamejoko (1), Masenko (3), Antomic (5)
        let frieza_265 = make_set(265, 5);
        assert_eq!(
            activation_set_bonuses(&frieza_265).cooldown_reduction_percent(SkillTemplateId(1)),
            80
        );
        assert_eq!(
            activation_set_bonuses(&frieza_265).cooldown_reduction_percent(SkillTemplateId(3)),
            80
        );
        assert_eq!(
            activation_set_bonuses(&frieza_265).cooldown_reduction_percent(SkillTemplateId(5)),
            80
        );
        assert_eq!(
            activation_set_bonuses(&frieza_265).cooldown_reduction_percent(SkillTemplateId(4)),
            0
        );

        // 11. Cumber: 267/268 -> attack +20%, crit +100, crit dmg +100
        let cumber_267 = make_set(267, 5);
        assert_eq!(activation_set_bonuses(&cumber_267).attack_percent, 20);
        assert_eq!(activation_set_bonuses(&cumber_267).critical_percent, 100);
        assert_eq!(
            activation_set_bonuses(&cumber_267).critical_damage_percent,
            100
        );

        // 12. Champa: 269..272 -> registered, no-op bonuses
        let champa_269 = make_set(269, 5);
        assert!(activation_set_bonuses(&champa_269).champa_registered);
        assert_eq!(activation_set_bonuses(&champa_269).max_hp_percent, 0);
        assert_eq!(activation_set_bonuses(&champa_269).max_mp_percent, 0);
        assert_eq!(activation_set_bonuses(&champa_269).attack_percent, 0);

        // 13. Non-contiguous body slot check
        let mut non_contiguous = make_set(135, 5);
        non_contiguous[2].slot = 10; // slot 2 moved to 10
        assert_eq!(activation_set_bonuses(&non_contiguous).max_hp_percent, 0);

        // 14. Unequip drops bonus immediately
        let mut unequipped = make_set(135, 5);
        assert_eq!(activation_set_bonuses(&unequipped).max_hp_percent, 80);
        unequipped.pop(); // remove 1 item -> 4 items left
        assert_eq!(activation_set_bonuses(&unequipped).max_hp_percent, 0);

        // 15. Idempotent recalculation (does not stack)
        let stats_1 = derive_equipment_stats(1_000, 500, 100, 0, 0, &cumber_267, true);
        let stats_2 = derive_equipment_stats(1_000, 500, 100, 0, 0, &cumber_267, true);
        assert_eq!(stats_1, stats_2);
        assert_eq!(stats_1.attack, 120); // 100 + 20%
        assert_eq!(stats_1.critical, 100); // 0 + 100 crit
    }

    #[test]
    fn test_ensure_valid_capacities_sanitizes_duplicate_and_overflowing_slots() {
        let mut player = PlayerSnapshot {
            id: PlayerId(1),
            account_id: AccountId(1),
            clan_id: None,
            name: "SlotTester".to_owned(),
            gender: Gender::Earth,
            head: 0,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: MagicTreeState::default(),
            charms: CharmState::default(),
            fusion_points: FusionPointBonuses::default(),
            intrinsic: IntrinsicState::default(),
            item_time: ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position { x: 0, y: 0 },
            hp: 1_000,
            max_hp: 1_000,
            mp: 800,
            max_mp: 800,
            limit_power: 0,
            power: 0,
            potential: 0,
            stamina: 0,
            max_stamina: 0,
            base_hp: 1_000,
            base_mp: 800,
            base_damage: 400,
            base_defense: 0,
            base_critical: 0,
            point_state: crate::PointCalculationState::default(),
            activity_points: 0,
            gold: 0,
            gems: 0,
            ruby: 0,
            coupon: 0,
            event_currency: 0,
            event_points: EventPointState::default(),
            black_ball_rewards: BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            inventory: vec![
                ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(193),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 100,
                },
                ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(194),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 200,
                },
                ItemStack {
                    slot: 50,
                    template_id: ItemTemplateId(457),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 300,
                },
            ],
            inventory_capacity: 20,
            inventory_slot_created_at_ms: vec![0; 20],
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        };

        assert!(player.validate().is_err());
        player.ensure_valid_capacities();
        assert!(player.validate().is_ok());
        let slots: std::collections::BTreeSet<_> =
            player.inventory.iter().map(|it| it.slot).collect();
        assert_eq!(slots.len(), 3);
        for it in &player.inventory {
            assert!((usize::from(it.slot)) < player.inventory_capacity);
        }
    }
}
