use crate::item_transfer::{ItemTransferError, add_item, compact_slots};
use nro_data::GameCatalog;
use nro_domain::santa_consumables::{
    EQUIPMENT_DROP_TICKET_DURATION_MS, EQUIPMENT_DROP_TICKET_ICON_ID,
    EQUIPMENT_DROP_TICKET_TEMPLATE_ID,
};
use nro_domain::{
    CAPSULE_2_TEMPLATE_ID, CAPSULE_DETECTOR_2_ICON_ID, CAPSULE_DETECTOR_2_TEMPLATE_ID, Gender,
    ItemOption, ItemStack, ItemTemplateId, LEGACY_TIMED_ITEM_DURATION_MS, LearnedSkill,
    LegacyItemTimeEffect, PetSnapshot, PetStatus, PlayerSnapshot, SENZU_BEAN_11_BUFF_DURATION_MS,
    SENZU_BEAN_11_ICON_ID, SENZU_BEAN_11_RECOVERY, SENZU_BEAN_11_TEMPLATE_ID, SkillTemplateId,
    Wallet,
};
use std::fmt;

#[path = "test_game.rs"]
pub mod test_game;

#[path = "capsule_two.rs"]
mod capsule_two;

#[path = "santa_consumables.rs"]
mod santa_consumables;
pub use santa_consumables::{SantaConsumableOutcome, use_santa_consumable};

const BEAN_ITEM_TYPE: i8 = 6;
const CLASSIC_SKILL_BOOK_TYPE: i8 = 7;
const SINGLE_LEVEL_SKILL_BOOK_TYPE: i8 = 37;
const SATELLITE_ITEM_TYPE: i8 = 22;
pub const ROAST_CHICKEN_TEMPLATE_ID: i16 = 74;
const GRAPE_FULL_TEMPLATE_ID: i16 = 211;
const GRAPE_PARTIAL_TEMPLATE_ID: i16 = 212;
pub const MYSTERIOUS_CAPSULE_TEMPLATE_ID: i16 = 380;
pub const GOLD_BAR_TEMPLATE_ID: i16 = 457;
pub const GOLD_PER_BAR: i64 = 500_000_000;
const PET_SKILL_REPLACEMENT_BOX_TEMPLATE_ID: i16 = 1753;
pub const KRAI_CAPSULE_TEMPLATE_ID: i16 = 1732;
pub const KRAI_CURRENCY_TEMPLATE_ID: i16 = 1705;
const KRAI_CAPSULE_REWARD_QUANTITY: i64 = 100;
const RANDOM_REWARD_BOXES: [i16; 11] = [
    1757, 1758, 1759, 1576, 1560, 1626, 628, 648, 736, 1440, 1453,
];
const NORMAL_PET_BODY_SLOTS: usize = 6;
const NORMAL_PET_SKILL_SLOTS: usize = 4;
const JAVA_BUFF_DURATION_MS: u64 = 10 * 60 * 1_000;
const JAVA_EVENT_BUFF_DURATION_MS: u64 = 60 * 60 * 1_000;
const JAVA_MEAL3_DURATION_MS: u64 = 20 * 60 * 1_000;
const MAX_TIMED_ITEM_DURATION_MS: u64 = 300 * 60 * 1_000;

/// Java keeps disciple skill-upgrade books outside the normal skill-book type.
const PET_SKILL_BOOKS: [(i16, usize); 4] = [(402, 0), (403, 1), (404, 2), (759, 3)];

/// Event items that replace an already learned disciple skill.
///
/// The slot numbers are the Java `playerSkill.skills` indexes.  The target
/// skill is learned at level one and the item is consumed only after the
/// replacement has been validated.
const PET_SKILL_REPLACEMENTS: [(i16, usize, i16); 9] = [
    (1744, 1, 1),  // Kamejoko
    (1745, 1, 5),  // Antomic
    (1746, 1, 3),  // Masenko
    (1747, 2, 6),  // Thai Duong Ha San
    (1748, 2, 8),  // Tai Tao Nang Luong
    (1749, 2, 9),  // Kaioken
    (1750, 3, 13), // Bien Khi
    (1751, 3, 12), // De Trung
    (1752, 3, 19), // Khien Nang Luong
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BagItemSelection {
    Slot(usize),
    Template(ItemTemplateId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerItemContainer {
    Body,
    Bag,
}

impl TryFrom<i8> for PlayerItemContainer {
    type Error = ItemUseError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Body),
            1 => Ok(Self::Bag),
            _ => Err(ItemUseError::InvalidContainer(value)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemUseOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub hp_recovered: i64,
    pub mp_recovered: i64,
    pub stamina_recovered: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimedItemUseOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub icon_id: i16,
    pub remaining_ms: u64,
    pub holy_water_multiplier: Option<u8>,
    pub state_key: TimedItemStateKey,
    pub replaced_icon_id: Option<i16>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TimedItemStateKey {
    Noel(u8),
    HolyWater,
    Legacy(LegacyItemTimeEffect),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActiveTimedItemState {
    pub state_key: TimedItemStateKey,
    pub icon_id: i16,
    pub remaining_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemDiscardOutcome {
    pub discarded_template_id: ItemTemplateId,
    pub bag_changed: bool,
    pub body_changed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillBookOutcome {
    pub skill_template_id: SkillTemplateId,
    pub skill_id: i16,
    pub point: u8,
    pub learned_new: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetSkillUpgradeOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub skill_template_id: SkillTemplateId,
    pub skill_id: i16,
    pub point: u8,
    pub cooldown_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetSkillReplacementOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub skill_template_id: SkillTemplateId,
    pub skill_id: i16,
    pub skill_index: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetSkillReplacementBoxOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: ItemTemplateId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KraiCapsuleOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: ItemTemplateId,
    pub rewarded_quantity: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BeanPackOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub bean_template_id: ItemTemplateId,
    pub bean_quantity: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoldBarUseAmount {
    Fixed(i64),
    Maximum,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GoldBarUseOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub bars_used: i64,
    pub gold_added: i64,
    pub gold_after: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MysteriousCapsuleOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: Option<ItemTemplateId>,
    pub gold_rewarded: i64,
    pub source_icon_id: i16,
    pub reward_icon_id: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RandomRewardBoxOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: ItemTemplateId,
    pub rewarded_quantity: i64,
    pub source_icon_id: i16,
    pub reward_icon_id: i16,
    pub show_open_effect: bool,
    pub lucky_money_points_added: i32,
    pub firework_points_added: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NormalPetChangeOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub pet_gender: i8,
    pub selected_skill_template_id: SkillTemplateId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AutoTrainingOutcome {
    pub enabled: bool,
    pub remaining_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SuperDivineWaterOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub killed_player: bool,
    pub power_added: i64,
    pub potential_added: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DivineSetBoxOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_ids: Vec<ItemTemplateId>,
    pub planet: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActivationSetBoxOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: ItemTemplateId,
    pub planet: u8,
    pub set_index: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DivineSkhChoiceCapsuleOutcome {
    pub consumed_template_id: ItemTemplateId,
    pub rewarded_template_id: ItemTemplateId,
    pub planet: u8,
    pub slot_index: u8,
    pub set_index: u8,
    pub set_label: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SatellitePlacementOutcome {
    pub template_id: ItemTemplateId,
    pub options: Vec<nro_domain::ItemOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ItemUseError {
    InvalidContainer(i8),
    InvalidSlot,
    EmptySlot,
    UnknownTemplate(i16),
    InsufficientPower,
    UnsupportedItemType(i8),
    UnsupportedTimedItem(i16),
    TimedEffectConflict {
        active_multiplier: u8,
        requested_multiplier: u8,
    },
    TimedMealAlreadyActive,
    TimedDurationLimit,
    TrainingArmorUnavailable,
    TrainingArmorTimeLimit,
    ProtectedItem,
    BeanUnavailable,
    StaminaAboveHalf,
    SkillBookGenderMismatch,
    UnsupportedSkillBook(i16),
    UnsupportedSatellite(i16),
    InvalidSkillBookLevel(i8),
    SkillUnavailable(SkillTemplateId),
    SkillAlreadyMaxed(SkillTemplateId),
    SkillLevelRequired {
        expected: u8,
        found: u8,
    },
    UnsupportedPetSkillBook(i16),
    UnsupportedKraiCapsule(i16),
    UnsupportedGoldBar(i16),
    InvalidGoldBarQuantity,
    GoldLimitReached,
    UnsupportedMysteriousCapsule(i16),
    UnsupportedRewardBox(i16),
    UnsupportedNormalPetChange(i16),
    UnsupportedAutoTrainingItem(i16),
    AutoTrainingDurationMissing,
    UnsupportedSuperDivineWater(i16),
    MissingPowerLimit(i8),
    UnsupportedDivineSetBox(i16),
    InvalidPlanet(u8),
    InvalidActivationSet {
        planet: u8,
        set_index: u8,
    },
    PetUnavailable,
    PetSkillUnavailable(usize),
    PetSkillAlreadyMaxed(usize),
    PetSkillNotLearned(usize),
    InventoryFull,
    InventorySpaceRequired(usize),
    InvalidState,
}

impl fmt::Display for ItemUseError {
    #[allow(clippy::too_many_lines)]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidContainer(container) => {
                write!(formatter, "Ngăn chứa vật phẩm không hợp lệ: {container}")
            }
            Self::InvalidSlot => formatter.write_str("Vị trí vật phẩm không hợp lệ"),
            Self::EmptySlot => formatter.write_str("Ô vật phẩm đang trống"),
            Self::UnknownTemplate(template_id) => {
                write!(formatter, "Không tìm thấy dữ liệu vật phẩm {template_id}")
            }
            Self::InsufficientPower => {
                formatter.write_str("Chưa đủ sức mạnh để sử dụng vật phẩm này")
            }
            Self::UnsupportedItemType(item_type) => {
                write!(formatter, "Loại vật phẩm {item_type} hiện chưa được hỗ trợ")
            }
            Self::UnsupportedTimedItem(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm có thời hạn {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::TimedEffectConflict {
                active_multiplier,
                requested_multiplier,
            } => write!(
                formatter,
                "Nước thánh x{active_multiplier} đang có hiệu lực, không thể dùng loại x{requested_multiplier}"
            ),
            Self::TimedMealAlreadyActive => {
                formatter.write_str("Chỉ có thể sử dụng 1 loại thức ăn cùng lúc")
            }
            Self::TimedDurationLimit => formatter.write_str(
                "Thời gian tăng phúc tối đa là 300 phút. Hãy chờ đủ thời gian để dùng thêm; vật phẩm chưa bị trừ.",
            ),
            Self::TrainingArmorUnavailable => {
                formatter.write_str("Bạn cần mặc giáp tập luyện hoặc có hiệu lực giáp đang chạy")
            }
            Self::TrainingArmorTimeLimit => write!(
                formatter,
                "Giáp tập luyện đã đạt giới hạn {} phút",
                nro_domain::MAX_TRAINING_ARMOR_MINUTES
            ),
            Self::ProtectedItem => formatter.write_str("Không thể vứt bỏ vật phẩm này"),
            Self::BeanUnavailable => formatter.write_str("Không tìm thấy đậu thần"),
            Self::StaminaAboveHalf => {
                formatter.write_str("Thể lực vẫn còn trên 50%, không cần dùng")
            }
            Self::SkillBookGenderMismatch => {
                formatter.write_str("Sách võ công này thuộc hành tinh khác")
            }
            Self::UnsupportedSkillBook(template_id) => {
                write!(
                    formatter,
                    "Sách kỹ năng {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::UnsupportedSatellite(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm vệ tinh {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::InvalidSkillBookLevel(level) => {
                write!(formatter, "Cấp sách kỹ năng không hợp lệ: {level}")
            }
            Self::SkillUnavailable(template_id) => {
                write!(formatter, "Không tìm thấy dữ liệu kỹ năng {template_id}")
            }
            Self::SkillAlreadyMaxed(template_id) => {
                write!(formatter, "Kỹ năng {template_id} đã đạt cấp tối đa")
            }
            Self::SkillLevelRequired { expected, found } => {
                write!(
                    formatter,
                    "Bạn cần học kỹ năng cấp {expected} trước khi học cấp {found}"
                )
            }
            Self::UnsupportedPetSkillBook(template_id) => {
                write!(
                    formatter,
                    "Sách kỹ năng đệ tử {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::UnsupportedKraiCapsule(template_id) => {
                write!(
                    formatter,
                    "Capsule Krai {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::UnsupportedGoldBar(template_id) => {
                write!(formatter, "vật phẩm {template_id} không phải Thỏi vàng")
            }
            Self::InvalidGoldBarQuantity => {
                formatter.write_str("số Thỏi vàng muốn dùng không hợp lệ")
            }
            Self::GoldLimitReached => {
                formatter.write_str("Vàng của bạn đã đạt giới hạn 2.000.000.000.000")
            }
            Self::UnsupportedMysteriousCapsule(template_id) => {
                write!(
                    formatter,
                    "Capsule bí ẩn {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::UnsupportedRewardBox(template_id) => {
                write!(formatter, "Hộp quà {template_id} hiện chưa được hỗ trợ")
            }
            Self::UnsupportedNormalPetChange(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm đổi đệ tử {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::UnsupportedAutoTrainingItem(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm tự động luyện tập {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::AutoTrainingDurationMissing => {
                formatter.write_str("Vật phẩm không có thời gian luyện tập tự động")
            }
            Self::UnsupportedSuperDivineWater(template_id) => {
                write!(
                    formatter,
                    "Vật phẩm siêu thần thủy {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::MissingPowerLimit(limit_power) => {
                write!(formatter, "Không tìm thấy giới hạn sức mạnh {limit_power}")
            }
            Self::UnsupportedDivineSetBox(template_id) => {
                write!(
                    formatter,
                    "Hộp quà bộ trang bị {template_id} hiện chưa được hỗ trợ"
                )
            }
            Self::InvalidPlanet(planet) => write!(formatter, "Hành tinh không hợp lệ: {planet}"),
            Self::InvalidActivationSet { planet, set_index } => write!(
                formatter,
                "Bộ kích hoạt {set_index} không phù hợp với hành tinh {planet}"
            ),
            Self::PetUnavailable => formatter.write_str("Đệ tử không khả dụng"),
            Self::PetSkillUnavailable(index) => {
                write!(formatter, "Ô kỹ năng đệ tử {index} chưa khả dụng")
            }
            Self::PetSkillAlreadyMaxed(index) => {
                write!(formatter, "Ô kỹ năng đệ tử {index} đã đạt cấp tối đa")
            }
            Self::PetSkillNotLearned(index) => {
                write!(formatter, "Đệ tử chưa học kỹ năng ở ô {index}")
            }
            Self::InventoryFull => formatter.write_str("Hành trang đã đầy"),
            Self::InventorySpaceRequired(slots) => {
                write!(formatter, "Hành trang cần ít nhất {slots} ô trống")
            }
            Self::InvalidState => formatter.write_str("Dữ liệu sử dụng vật phẩm không hợp lệ"),
        }
    }
}

impl std::error::Error for ItemUseError {}

pub fn discard_item_name(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    container: PlayerItemContainer,
    slot: usize,
) -> Result<String, ItemUseError> {
    let item = container_item(player, container, slot)?;
    if item.template_id.0 == 570 {
        return Err(ItemUseError::ProtectedItem);
    }
    catalog
        .items
        .get(&item.template_id)
        .map(|template| template.name.clone())
        .ok_or(ItemUseError::UnknownTemplate(item.template_id.0))
}

pub fn discard_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    container: PlayerItemContainer,
    slot: usize,
    now_ms: u64,
) -> Result<ItemDiscardOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let item = container_item(&next, container, slot)?;
    let discarded_template_id = item.template_id;
    if discarded_template_id.0 == 570 {
        return Err(ItemUseError::ProtectedItem);
    }
    if !catalog.items.contains_key(&discarded_template_id) {
        return Err(ItemUseError::UnknownTemplate(discarded_template_id.0));
    }

    let (bag_changed, body_changed) = match container {
        PlayerItemContainer::Body => {
            let index = next
                .equipment
                .iter()
                .position(|item| usize::from(item.slot) == slot)
                .ok_or(ItemUseError::EmptySlot)?;
            next.equipment.remove(index);
            next.equipment_slot_created_at_ms[slot] = now_ms;
            next.refresh_derived_vitals();
            (false, true)
        }
        PlayerItemContainer::Bag => {
            let index = next
                .inventory
                .iter()
                .position(|item| usize::from(item.slot) == slot)
                .ok_or(ItemUseError::EmptySlot)?;
            next.inventory.remove(index);
            next.inventory_slot_created_at_ms[slot] = now_ms;
            compact_slots(
                &mut next.inventory,
                next.inventory_capacity,
                &mut next.inventory_slot_created_at_ms,
            )
            .map_err(|_| ItemUseError::InvalidState)?;
            (true, false)
        }
    };

    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(ItemDiscardOutcome {
        discarded_template_id,
        bag_changed,
        body_changed,
    })
}

pub fn selected_bag_item_type(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    selection: BagItemSelection,
) -> Result<i8, ItemUseError> {
    let item = selected_item(player, selection)?;
    catalog
        .items
        .get(&item.template_id)
        .map(|template| template.item_type)
        .ok_or(ItemUseError::UnknownTemplate(item.template_id.0))
}

pub fn selected_bag_item_slot(
    player: &PlayerSnapshot,
    selection: BagItemSelection,
) -> Result<usize, ItemUseError> {
    let slot = usize::from(selected_item(player, selection)?.slot);
    if slot >= player.inventory_capacity {
        return Err(ItemUseError::InvalidSlot);
    }
    Ok(slot)
}

pub fn selected_bag_item_template_id(
    player: &PlayerSnapshot,
    selection: BagItemSelection,
) -> Result<ItemTemplateId, ItemUseError> {
    Ok(selected_item(player, selection)?.template_id)
}

pub fn place_satellite_bag_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<SatellitePlacementOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let selected_slot = usize::from(selected.slot);
    let template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if template.item_type != SATELLITE_ITEM_TYPE {
        return Err(ItemUseError::UnsupportedItemType(template.item_type));
    }
    if !matches!(selected.template_id.0, 342..=345) {
        return Err(ItemUseError::UnsupportedSatellite(selected.template_id.0));
    }
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }

    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = SatellitePlacementOutcome {
        template_id: selected.template_id,
        options: selected.options,
    };
    *player = next;
    Ok(outcome)
}

#[must_use]
pub const fn is_timed_item_template(template_id: ItemTemplateId) -> bool {
    template_id.0 == CAPSULE_DETECTOR_2_TEMPLATE_ID.0
        || template_id.0 == EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0
        || matches!(
            template_id.0,
            379
                | 381..=385
                | 579
                | 638
                | 663..=667
                | 752
                | 753
                | 764
                | 880..=882
                | 889
                | 899
                | 900
                | 902
                | 903
                | 1045
                | 1150..=1154
                | 1195
                | 1196
                | 1233
                | 1628
                | 1635
                | 1727..=1731
                | 2160
        )
}

#[must_use]
pub fn active_timed_item_states(player: &PlayerSnapshot, now_ms: u64) -> Vec<ActiveTimedItemState> {
    let mut states = Vec::new();
    let n=player.item_time.noel;
    for (i,end) in n.buffs.into_iter().chain([n.detector_until]).enumerate(){
        if end>now_ms{
            states.push(ActiveTimedItemState{state_key:TimedItemStateKey::Noel(i as u8),icon_id:[10848,10849,10850,10851,434][i],remaining_ms:end-now_ms});
        }
    }
    let holy_water_remaining = player.item_time.holy_water_remaining_ms(now_ms);
    if holy_water_remaining > 0 {
        let icon_id = match player.item_time.holy_water_multiplier(now_ms) {
            2 => 21_881,
            5 => 21_878,
            7 => 21_879,
            10 => 21_880,
            15 => 21_876,
            _ => 0,
        };
        if icon_id > 0 {
            states.push(ActiveTimedItemState {
                state_key: TimedItemStateKey::HolyWater,
                icon_id,
                remaining_ms: holy_water_remaining,
            });
        }
    }

    for (effect, fixed_icon) in [
        (LegacyItemTimeEffect::Blood, Some(2_755)),
        (LegacyItemTimeEffect::SuperBlood, Some(10_714)),
        (LegacyItemTimeEffect::Energy, Some(2_756)),
        (LegacyItemTimeEffect::SuperEnergy, Some(10_715)),
        (LegacyItemTimeEffect::CellArmor, Some(2_757)),
        (LegacyItemTimeEffect::SuperCellArmor, Some(10_712)),
        (LegacyItemTimeEffect::Rage, Some(2_754)),
        (LegacyItemTimeEffect::SuperRage, Some(10_716)),
        (LegacyItemTimeEffect::Anonymous, Some(2_760)),
        (LegacyItemTimeEffect::SuperAnonymous, Some(10_717)),
        (LegacyItemTimeEffect::CapsuleDetector, Some(2_758)),
        (
            LegacyItemTimeEffect::SecondaryDetector,
            Some(CAPSULE_DETECTOR_2_ICON_ID),
        ),
        (LegacyItemTimeEffect::Meal, None),
        (LegacyItemTimeEffect::Commeson, Some(5_829)),
        (LegacyItemTimeEffect::MabuBattleProtection, Some(3_778)),
        (LegacyItemTimeEffect::DemonTail, Some(5_072)),
        (LegacyItemTimeEffect::Meal2, None),
        (LegacyItemTimeEffect::RiceCooker, Some(11_173)),
        (LegacyItemTimeEffect::DiscipleDouble, Some(13_540)),
        (LegacyItemTimeEffect::Mask, Some(7_149)),
        (LegacyItemTimeEffect::Meal3, None),
        (LegacyItemTimeEffect::PeachPreserve, Some(10_905)),
        (LegacyItemTimeEffect::ApricotPreserve, Some(10_904)),
        (LegacyItemTimeEffect::BanhTet, Some(7_079)),
        (LegacyItemTimeEffect::BanhChung, Some(7_080)),
        (LegacyItemTimeEffect::Clover, Some(13_618)),
        (
            LegacyItemTimeEffect::SenzuBean11,
            Some(SENZU_BEAN_11_ICON_ID),
        ),
        (
            LegacyItemTimeEffect::EquipmentDropTicket,
            Some(EQUIPMENT_DROP_TICKET_ICON_ID),
        ),
    ] {
        let remaining_ms = player.item_time.legacy_effect_remaining_ms(effect, now_ms);
        if remaining_ms == 0 {
            continue;
        }
        let icon_id = fixed_icon.or_else(|| player.item_time.legacy_effect_icon(effect));
        if let Some(icon_id) = icon_id.filter(|icon| *icon > 0) {
            states.push(ActiveTimedItemState {
                state_key: TimedItemStateKey::Legacy(effect),
                icon_id,
                remaining_ms,
            });
        }
    }
    states
}

pub fn use_timed_bag_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<TimedItemUseOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let selected_slot = usize::from(selected.slot);
    let template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }

    let (holy_water_multiplier, state_key, remaining_ms, replaced_icon_id) =
        match timed_item_effect(selected.template_id) {
            Some(TimedItemEffect::Legacy(effect, duration_ms)) => {
                let remaining_ms = stacked_timed_item_duration(
                    next.item_time.legacy_effect_remaining_ms(effect, now_ms),
                    duration_ms,
                )?;
                next.item_time
                    .activate_legacy_effect(effect, remaining_ms, now_ms);
                (None, TimedItemStateKey::Legacy(effect), remaining_ms, None)
            }
            Some(TimedItemEffect::Meal(effect, duration_ms, exclusive)) => {
                let same_icon = next.item_time.legacy_effect_icon(effect) == Some(template.icon_id);
                let current_ms = next.item_time.legacy_effect_remaining_ms(effect, now_ms);
                if exclusive && current_ms > 0 && !same_icon {
                    return Err(ItemUseError::TimedMealAlreadyActive);
                }
                let remaining_ms = stacked_timed_item_duration(
                    if same_icon { current_ms } else { 0 },
                    duration_ms,
                )?;
                let replaced_icon_id = next
                    .item_time
                    .activate_legacy_meal(effect, remaining_ms, template.icon_id, now_ms)
                    .map_err(|_| ItemUseError::InvalidState)?;
                (
                    None,
                    TimedItemStateKey::Legacy(effect),
                    remaining_ms,
                    replaced_icon_id,
                )
            }
            Some(TimedItemEffect::HolyWater(multiplier)) => {
                let active = next.item_time.holy_water_multiplier(now_ms);
                if active != 0 && active != multiplier {
                    return Err(ItemUseError::TimedEffectConflict {
                        active_multiplier: active,
                        requested_multiplier: multiplier,
                    });
                }
                let remaining_ms = stacked_timed_item_duration(
                    next.item_time.holy_water_remaining_ms(now_ms),
                    LEGACY_TIMED_ITEM_DURATION_MS,
                )?;
                let until_ms = now_ms
                    .checked_add(remaining_ms)
                    .ok_or(ItemUseError::InvalidState)?;
                next.item_time
                    .activate_holy_water(multiplier, until_ms)
                    .map_err(|_| ItemUseError::InvalidState)?;
                (
                    Some(multiplier),
                    TimedItemStateKey::HolyWater,
                    remaining_ms,
                    None,
                )
            }
            None => return Err(ItemUseError::UnsupportedTimedItem(selected.template_id.0)),
        };

    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    next.refresh_derived_vitals_at(now_ms);
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = TimedItemUseOutcome {
        consumed_template_id: selected.template_id,
        icon_id: template.icon_id,
        remaining_ms,
        holy_water_multiplier,
        state_key,
        replaced_icon_id,
    };
    *player = next;
    Ok(outcome)
}

fn stacked_timed_item_duration(remaining_ms: u64, duration_ms: u64) -> Result<u64, ItemUseError> {
    remaining_ms
        .checked_add(duration_ms)
        .filter(|total_ms| *total_ms <= MAX_TIMED_ITEM_DURATION_MS)
        .ok_or(ItemUseError::TimedDurationLimit)
}

pub fn use_bag_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<ItemUseOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?;
    let selected_template_id = selected.template_id;
    let selected_slot = usize::from(selected.slot);
    let template = catalog
        .items
        .get(&selected_template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected_template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    if matches!(
        selected_template_id.0,
        GRAPE_FULL_TEMPLATE_ID | GRAPE_PARTIAL_TEMPLATE_ID
    ) {
        let outcome = use_grape_item(&mut next, selected_template_id, selected_slot, now_ms)?;
        *player = next;
        return Ok(outcome);
    }
    if selected_template_id.0 == ROAST_CHICKEN_TEMPLATE_ID {
        let outcome = use_roast_chicken(&mut next, selected_slot, now_ms)?;
        *player = next;
        return Ok(outcome);
    }
    if template.item_type != BEAN_ITEM_TYPE {
        return Err(ItemUseError::UnsupportedItemType(template.item_type));
    }

    let preferred_slot =
        (selected_template_id == SENZU_BEAN_11_TEMPLATE_ID).then_some(selected_slot);
    let outcome = use_senzu_bean(catalog, &mut next, preferred_slot, now_ms)?;
    *player = next;
    Ok(outcome)
}

pub fn consume_generic_bag_item(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<ItemTemplateId, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let consumed_template_id = selected.template_id;
    *player = next;
    Ok(consumed_template_id)
}

fn use_roast_chicken(
    player: &mut PlayerSnapshot,
    selected_slot: usize,
    now_ms: u64,
) -> Result<ItemUseOutcome, ItemUseError> {
    player.refresh_derived_vitals();
    let health_before = player.hp;
    let energy_before = player.mp;
    player.hp = player.max_hp;
    player.mp = player.max_mp;
    if let Some(pet) = player.pet.as_mut()
        && pet.hp > 0
        && PetStatus::try_from(pet.status).is_ok_and(PetStatus::is_world_present)
    {
        pet.refresh_derived_vitals();
        let derived = pet.derived_stats();
        pet.hp = derived.max_hp;
        pet.mp = derived.max_mp;
    }
    consume_selected_inventory_item(player, selected_slot, now_ms)?;
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    Ok(ItemUseOutcome {
        consumed_template_id: ItemTemplateId(ROAST_CHICKEN_TEMPLATE_ID),
        hp_recovered: player.hp.saturating_sub(health_before),
        mp_recovered: player.mp.saturating_sub(energy_before),
        stamina_recovered: 0,
    })
}

fn use_grape_item(
    player: &mut PlayerSnapshot,
    selected_template_id: ItemTemplateId,
    selected_slot: usize,
    now_ms: u64,
) -> Result<ItemUseOutcome, ItemUseError> {
    let max_stamina = player.max_stamina;
    if max_stamina <= 0 {
        return Err(ItemUseError::InvalidState);
    }
    // Keep Java's integer percentage check: grapes are only usable at or
    // below half stamina.
    if (i32::from(player.stamina) * 100) / i32::from(max_stamina) > 50 {
        return Err(ItemUseError::StaminaAboveHalf);
    }
    let stamina_before = player.stamina;
    player.stamina = if selected_template_id.0 == GRAPE_FULL_TEMPLATE_ID {
        max_stamina
    } else {
        player
            .stamina
            .saturating_add(max_stamina / 5)
            .min(max_stamina)
    };
    consume_selected_inventory_item(player, selected_slot, now_ms)?;
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    Ok(ItemUseOutcome {
        consumed_template_id: selected_template_id,
        hp_recovered: 0,
        mp_recovered: 0,
        stamina_recovered: player.stamina.saturating_sub(stamina_before),
    })
}

fn use_senzu_bean(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    preferred_slot: Option<usize>,
    now_ms: u64,
) -> Result<ItemUseOutcome, ItemUseError> {
    player.refresh_derived_vitals_at(now_ms);
    let (bean, bean_level) = find_senzu_bean(catalog, player, preferred_slot, |_, _| true)?;
    let consumed_template_id = bean.template_id;
    let slot = usize::from(bean.slot);
    let recovery = senzu_bean_recovery(bean);
    let healing_bonus = i64::from(player.intrinsic.healing_bonus_percent().max(0));
    let recovery = recovery.saturating_add(recovery.saturating_mul(healing_bonus) / 100);
    let health_before = player.hp;
    let energy_before = player.mp;
    if consumed_template_id == SENZU_BEAN_11_TEMPLATE_ID {
        player.item_time.activate_legacy_effect(
            LegacyItemTimeEffect::SenzuBean11,
            SENZU_BEAN_11_BUFF_DURATION_MS,
            now_ms,
        );
        player.refresh_derived_vitals_at(now_ms);
    }
    player.hp = player.hp.saturating_add(recovery).clamp(0, player.max_hp);
    player.mp = player.mp.saturating_add(recovery).clamp(0, player.max_mp);

    if let Some(pet) = player.pet.as_mut()
        && pet.hp > 0
        && PetStatus::try_from(pet.status).is_ok_and(PetStatus::is_world_present)
    {
        pet.refresh_derived_vitals();
        let derived = pet.derived_stats();
        pet.hp = pet.hp.saturating_add(recovery).clamp(0, derived.max_hp);
        pet.mp = pet.mp.saturating_add(recovery).clamp(0, derived.max_mp);
        recover_pet_stamina(pet, bean_level);
    }

    consume_selected_inventory_item(player, slot, now_ms)?;

    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    Ok(ItemUseOutcome {
        consumed_template_id,
        hp_recovered: player.hp.saturating_sub(health_before),
        mp_recovered: player.mp.saturating_sub(energy_before),
        stamina_recovered: 0,
    })
}

/// Consumes a bean for the disciple. Live HP and KI are restored by the world.
pub fn consume_pet_senzu_bean(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<i64, ItemUseError> {
    let pet = player.pet.as_ref().ok_or(ItemUseError::InvalidState)?;
    let needs_stamina = pet.stamina <= 0 && pet.max_stamina > 0;
    let (bean, level) = find_senzu_bean(catalog, player, None, |bean, template| {
        i64::from(template.power_required) <= player.power
            && (senzu_bean_recovery(bean) > 0 || (needs_stamina && template.level > 0))
    })?;
    let recovery = senzu_bean_recovery(bean).max(0);
    consume_selected_inventory_item(player, usize::from(bean.slot), now_ms)?;
    if let Some(pet) = player.pet.as_mut() {
        recover_pet_stamina(pet, level);
    }
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    Ok(recovery)
}

fn find_senzu_bean<'a>(
    catalog: &GameCatalog,
    player: &'a PlayerSnapshot,
    preferred_slot: Option<usize>,
    eligible: impl Fn(&ItemStack, &nro_data::ItemTemplate) -> bool,
) -> Result<(&'a ItemStack, i8), ItemUseError> {
    player
        .inventory
        .iter()
        .filter_map(|bean| {
            let template = catalog.items.get(&bean.template_id)?;
            (template.item_type == BEAN_ITEM_TYPE
                && preferred_slot.is_none_or(|slot| usize::from(bean.slot) == slot)
                && eligible(bean, template))
            .then_some((bean, template.level.max(0)))
        })
        .min_by_key(|(bean, _)| bean.slot)
        .ok_or(ItemUseError::BeanUnavailable)
}

fn senzu_bean_recovery(bean: &ItemStack) -> i64 {
    if bean.template_id == SENZU_BEAN_11_TEMPLATE_ID {
        return SENZU_BEAN_11_RECOVERY;
    }
    bean.options
        .iter()
        .find_map(|option| match option.option_id {
            2 => Some(i64::from(option.param).saturating_mul(1_000)),
            48 => Some(i64::from(option.param)),
            _ => None,
        })
        .unwrap_or_default()
}

fn recover_pet_stamina(pet: &mut PetSnapshot, bean_level: i8) {
    pet.stamina = pet
        .stamina
        .saturating_add(i16::from(bean_level).saturating_mul(100))
        .clamp(0, pet.max_stamina.max(0));
}

pub fn learn_skill_book(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<SkillBookOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?;
    let selected_slot = usize::from(selected.slot);
    let selected_template_id = selected.template_id;
    let template = catalog
        .items
        .get(&selected_template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected_template_id.0))?;
    if !matches!(
        template.item_type,
        CLASSIC_SKILL_BOOK_TYPE | SINGLE_LEVEL_SKILL_BOOK_TYPE
    ) {
        return Err(ItemUseError::UnsupportedItemType(template.item_type));
    }
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let class_id = gender_code(next.gender);
    if template.gender != 3 && template.gender != class_id {
        return Err(ItemUseError::SkillBookGenderMismatch);
    }
    let skill_template_id = match template.item_type {
        CLASSIC_SKILL_BOOK_TYPE => classic_skill_book_template(selected_template_id)
            .ok_or(ItemUseError::UnsupportedSkillBook(selected_template_id.0))?,
        SINGLE_LEVEL_SKILL_BOOK_TYPE => (template.part >= 0)
            .then_some(SkillTemplateId(template.part))
            .ok_or(ItemUseError::UnsupportedSkillBook(selected_template_id.0))?,
        _ => unreachable!("skill-book item type was validated above"),
    };
    let point = u8::try_from(template.level)
        .ok()
        .filter(|point| *point > 0)
        .ok_or(ItemUseError::InvalidSkillBookLevel(template.level))?;
    let skill_template = catalog
        .skills
        .get(&(class_id, skill_template_id))
        .ok_or(ItemUseError::SkillUnavailable(skill_template_id))?;
    let max_point = u8::try_from(skill_template.max_point)
        .map_err(|_| ItemUseError::SkillUnavailable(skill_template_id))?;
    let skill_index = next
        .skills
        .iter()
        .position(|skill| skill.template_id == skill_template_id);
    let current_point = skill_index.map_or(0, |index| next.skills[index].point);
    if current_point >= max_point {
        return Err(ItemUseError::SkillAlreadyMaxed(skill_template_id));
    }
    let expected_point = current_point.saturating_add(1);
    if point != expected_point {
        return Err(ItemUseError::SkillLevelRequired {
            expected: expected_point,
            found: point,
        });
    }
    let skill_id = catalog
        .skill_level(class_id, skill_template_id, point)
        .map(|(_, level)| level.skill_id)
        .ok_or(ItemUseError::SkillUnavailable(skill_template_id))?;

    if let Some(skill_index) = skill_index {
        next.skills[skill_index].point = point;
        next.skills[skill_index].last_used_at_ms = 0;
        next.skills[skill_index].current_level = 0;
    } else {
        next.skills.push(LearnedSkill {
            template_id: skill_template_id,
            point,
            last_used_at_ms: 0,
            current_level: 0,
        });
    }
    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;

    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = SkillBookOutcome {
        skill_template_id,
        skill_id,
        point,
        learned_new: current_point == 0,
    };
    *player = next;
    Ok(outcome)
}

/// Return the Java skill slot represented by a disciple skill-upgrade book.
#[must_use]
pub fn pet_skill_book_index(item_template_id: ItemTemplateId) -> Option<usize> {
    PET_SKILL_BOOKS
        .iter()
        .find_map(|(template_id, index)| (*template_id == item_template_id.0).then_some(*index))
}

/// Return the disciple skill slot and replacement template represented by an
/// event item.
#[must_use]
pub fn pet_skill_replacement_index(
    item_template_id: ItemTemplateId,
) -> Option<(usize, SkillTemplateId)> {
    PET_SKILL_REPLACEMENTS
        .iter()
        .find_map(|(template_id, index, skill_template_id)| {
            (*template_id == item_template_id.0)
                .then_some((*index, SkillTemplateId(*skill_template_id)))
        })
}

/// Upgrade one disciple skill and consume exactly one matching book.
///
/// The mutation is performed on a clone so malformed pet data, missing skill
/// levels, and inventory errors leave the live snapshot untouched.
pub fn upgrade_pet_skill(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<PetSkillUpgradeOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?;
    let selected_template_id = selected.template_id;
    let selected_slot = usize::from(selected.slot);
    let skill_index = pet_skill_book_index(selected_template_id).ok_or(
        ItemUseError::UnsupportedPetSkillBook(selected_template_id.0),
    )?;
    let template = catalog
        .items
        .get(&selected_template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected_template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let (skill_template_id, point, cooldown_ms) = {
        let pet = next.pet.as_mut().ok_or(ItemUseError::PetUnavailable)?;
        let skill = pet
            .skills
            .get_mut(skill_index)
            .ok_or(ItemUseError::PetSkillUnavailable(skill_index))?;
        let point = skill
            .point
            .checked_add(1)
            .ok_or(ItemUseError::PetSkillAlreadyMaxed(skill_index))?;
        if point > 7 {
            return Err(ItemUseError::PetSkillAlreadyMaxed(skill_index));
        }
        let skill_template_id = skill.template_id;
        let (_, level) = catalog
            .skill_level_any_class(skill_template_id, point)
            .ok_or(ItemUseError::SkillUnavailable(skill_template_id))?;
        skill.point = point;
        skill.last_used_at_ms = 0;
        skill.current_level = 0;
        let cooldown_ms = if skill_index == 1 {
            1_000
        } else {
            level.cooldown_ms
        };
        (skill_template_id, point, cooldown_ms)
    };
    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let skill_id = catalog
        .skill_level_any_class(skill_template_id, point)
        .map(|(_, level)| level.skill_id)
        .ok_or(ItemUseError::SkillUnavailable(skill_template_id))?;
    let outcome = PetSkillUpgradeOutcome {
        consumed_template_id: selected_template_id,
        skill_template_id,
        skill_id,
        point,
        cooldown_ms,
    };
    *player = next;
    Ok(outcome)
}

/// Replace one already learned disciple skill and consume exactly one item.
///
/// Java checks the wrong slot for some items and lets item 1749 fall through
/// into the next branch. Rust validates and updates the target slot directly,
/// then commits the cloned snapshot only after every operation succeeds.
pub fn replace_pet_skill(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<PetSkillReplacementOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let selected_template_id = selected.template_id;
    let selected_slot = usize::from(selected.slot);
    let (skill_index, skill_template_id) = pet_skill_replacement_index(selected_template_id)
        .ok_or(ItemUseError::UnsupportedPetSkillBook(
            selected_template_id.0,
        ))?;
    let template = catalog
        .items
        .get(&selected_template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected_template_id.0))?;
    if i64::from(template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }

    let skill_id = catalog
        .skill_level_any_class(skill_template_id, 1)
        .map(|(_, level)| level.skill_id)
        .ok_or(ItemUseError::SkillUnavailable(skill_template_id))?;
    {
        let pet = next.pet.as_mut().ok_or(ItemUseError::PetUnavailable)?;
        let current = pet
            .skills
            .get(skill_index)
            .ok_or(ItemUseError::PetSkillUnavailable(skill_index))?;
        if current.point == 0 {
            return Err(ItemUseError::PetSkillNotLearned(skill_index));
        }
        if catalog
            .skill_level_any_class(current.template_id, current.point)
            .is_none()
        {
            return Err(ItemUseError::SkillUnavailable(current.template_id));
        }
        pet.skills[skill_index] = LearnedSkill {
            template_id: skill_template_id,
            point: 1,
            last_used_at_ms: 0,
            current_level: 0,
        };
    }

    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = PetSkillReplacementOutcome {
        consumed_template_id: selected_template_id,
        skill_template_id,
        skill_id,
        skill_index,
    };
    *player = next;
    Ok(outcome)
}

/// Open item 1753 and deliver one of the nine disciple-skill replacement
/// items. Java requires a free bag slot before consuming the box, so Rust
/// preserves that check even when the box itself would otherwise free a slot.
pub fn open_pet_skill_replacement_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<PetSkillReplacementBoxOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != PET_SKILL_REPLACEMENT_BOX_TEMPLATE_ID {
        return Err(ItemUseError::UnsupportedPetSkillBook(
            selected.template_id.0,
        ));
    }
    let box_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(box_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    if next.inventory.len() >= next.inventory_capacity {
        return Err(ItemUseError::InventoryFull);
    }

    let reward_count =
        u64::try_from(PET_SKILL_REPLACEMENTS.len()).map_err(|_| ItemUseError::InvalidState)?;
    let reward_index =
        usize::try_from(seed % reward_count).map_err(|_| ItemUseError::InvalidState)?;
    let rewarded_template_id = ItemTemplateId(PET_SKILL_REPLACEMENTS[reward_index].0);
    let selected_slot = usize::from(selected.slot);
    consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        ItemStack {
            slot: 0,
            template_id: rewarded_template_id,
            quantity: 1,
            options: vec![nro_domain::ItemOption {
                option_id: 30,
                param: 1,
            }],
            created_at_ms: now_ms,
        },
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = PetSkillReplacementBoxOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
    };
    *player = next;
    Ok(outcome)
}

/// Open Java item 1732 and grant one stack of 100 Xu Krai (item 1705).
///
/// The Java branch checks for a free bag slot before doing either mutation,
/// even when an existing Xu Krai stack could absorb the reward.  Keep that
/// ordering and commit only the cloned snapshot after the reward is valid.
pub fn open_krai_capsule(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<KraiCapsuleOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != KRAI_CAPSULE_TEMPLATE_ID {
        return Err(ItemUseError::UnsupportedKraiCapsule(selected.template_id.0));
    }
    catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    catalog
        .items
        .get(&ItemTemplateId(KRAI_CURRENCY_TEMPLATE_ID))
        .ok_or(ItemUseError::UnknownTemplate(KRAI_CURRENCY_TEMPLATE_ID))?;
    if next.inventory.len() >= next.inventory_capacity {
        return Err(ItemUseError::InventoryFull);
    }

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        ItemStack {
            slot: 0,
            template_id: ItemTemplateId(KRAI_CURRENCY_TEMPLATE_ID),
            quantity: KRAI_CAPSULE_REWARD_QUANTITY,
            options: vec![nro_domain::ItemOption {
                option_id: 30,
                param: 1,
            }],
            created_at_ms: now_ms,
        },
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    let outcome = KraiCapsuleOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id: ItemTemplateId(KRAI_CURRENCY_TEMPLATE_ID),
        rewarded_quantity: KRAI_CAPSULE_REWARD_QUANTITY,
    };
    *player = next;
    Ok(outcome)
}

#[must_use]
pub const fn bean_pack_reward(
    template_id: ItemTemplateId,
) -> Option<(ItemTemplateId, i64, i16, i32)> {
    let (bean_id, opt_id, param) = match template_id.0 {
        293 => (13, 48, 100),
        294 => (60, 48, 500),
        295 => (61, 2, 2),
        296 => (62, 2, 4),
        297 => (63, 2, 8),
        298 => (64, 2, 16),
        299 => (65, 2, 32),
        596 => (352, 2, 64),
        597 => (523, 2, 128),
        _ => return None,
    };
    Some((ItemTemplateId(bean_id), 30, opt_id, param))
}

pub fn open_bean_pack(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<BeanPackOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let selected = selected_item(player, selection)?.clone();
    let (bean_id, quantity, opt_id, param) =
        bean_pack_reward(selected.template_id).ok_or(ItemUseError::UnsupportedItemType(27))?;

    catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    catalog
        .items
        .get(&bean_id)
        .ok_or(ItemUseError::UnknownTemplate(bean_id.0))?;

    let reward_item = ItemStack {
        slot: 0,
        template_id: bean_id,
        quantity,
        options: vec![ItemOption {
            option_id: opt_id,
            param,
        }],
        created_at_ms: now_ms,
    };

    let mut candidate = player.clone();
    consume_selected_inventory_item(&mut candidate, usize::from(selected.slot), now_ms)?;
    let add_res = add_item(
        catalog,
        &mut candidate.inventory,
        candidate.inventory_capacity,
        &mut candidate.inventory_slot_created_at_ms,
        reward_item,
    );
    match add_res {
        Ok(_) => {
            *player = candidate;
            Ok(BeanPackOutcome {
                consumed_template_id: selected.template_id,
                bean_template_id: bean_id,
                bean_quantity: quantity,
            })
        }
        Err(ItemTransferError::InventoryFull) => Err(ItemUseError::InventoryFull),
        Err(_) => Err(ItemUseError::InvalidState),
    }
}

/// Exchange item 457 for gold while preserving Java's wallet ceiling.
pub fn use_gold_bars(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    amount: GoldBarUseAmount,
    now_ms: u64,
) -> Result<GoldBarUseOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != GOLD_BAR_TEMPLATE_ID {
        return Err(ItemUseError::UnsupportedGoldBar(selected.template_id.0));
    }
    catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;

    let remaining_gold = Wallet::GOLD_LIMIT.saturating_sub(next.gold);
    if remaining_gold <= 0 {
        return Err(ItemUseError::GoldLimitReached);
    }
    let requested_bars = match amount {
        GoldBarUseAmount::Fixed(quantity) if quantity <= 0 => {
            return Err(ItemUseError::InvalidGoldBarQuantity);
        }
        GoldBarUseAmount::Fixed(quantity) => quantity,
        GoldBarUseAmount::Maximum => selected.quantity,
    };
    let bars_to_limit = i64::try_from(
        remaining_gold
            .saturating_add(GOLD_PER_BAR - 1)
            .checked_div(GOLD_PER_BAR)
            .ok_or(ItemUseError::InvalidState)?,
    )
    .map_err(|_| ItemUseError::InvalidState)?;
    let bars_used = requested_bars.min(selected.quantity).min(bars_to_limit);
    if bars_used <= 0 {
        return Err(ItemUseError::InvalidGoldBarQuantity);
    }
    let gold_added = i64::from(bars_used)
        .saturating_mul(GOLD_PER_BAR)
        .min(remaining_gold);

    consume_selected_inventory_quantity(&mut next, usize::from(selected.slot), bars_used, now_ms)?;
    next.gold = next.gold.saturating_add(gold_added).min(Wallet::GOLD_LIMIT);
    next.validate().map_err(|_| ItemUseError::InvalidState)?;

    let outcome = GoldBarUseOutcome {
        consumed_template_id: selected.template_id,
        bars_used,
        gold_added,
        gold_after: next.gold,
    };
    *player = next;
    Ok(outcome)
}

/// Open Java item 380 ("Viên Capsule kì bí").
///
/// Java requires one free bag slot before it rolls either gold or a timed
/// consumable. The cloned snapshot keeps the operation atomic if a catalog or
/// inventory invariant is broken.
pub fn open_mysterious_capsule(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<MysteriousCapsuleOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    if selected_item(player, selection)?.template_id == CAPSULE_2_TEMPLATE_ID {
        return capsule_two::open(catalog, player, selection, now_ms, seed);
    }
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != MYSTERIOUS_CAPSULE_TEMPLATE_ID {
        return Err(ItemUseError::UnsupportedMysteriousCapsule(
            selected.template_id.0,
        ));
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    if next.inventory.len() >= next.inventory_capacity {
        return Err(ItemUseError::InventoryFull);
    }

    // Java chooses uniformly from four gold outcomes and five item outcomes.
    // The first four template ids in its local array are only sent as the gold
    // effect icon, so do not accidentally deliver those placeholder items.
    let roll = seed % 9;
    let (rewarded_template_id, gold_rewarded, reward_icon_id) = if roll < 4 {
        let rolled_gold = i64::try_from(5_000 + seed.rotate_left(29) % 15_001)
            .map_err(|_| ItemUseError::InvalidState)?;
        let gold_before = next.gold;
        next.gold = next
            .gold
            .saturating_add(rolled_gold)
            .min(Wallet::GOLD_LIMIT);
        (None, next.gold.saturating_sub(gold_before), 930)
    } else {
        let rewarded_template_id =
            ItemTemplateId(381 + i16::try_from(roll - 4).map_err(|_| ItemUseError::InvalidState)?);
        let reward_template = catalog
            .items
            .get(&rewarded_template_id)
            .ok_or(ItemUseError::UnknownTemplate(rewarded_template_id.0))?;
        (Some(rewarded_template_id), 0, reward_template.icon_id)
    };

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    if let Some(rewarded_template_id) = rewarded_template_id {
        add_item(
            catalog,
            &mut next.inventory,
            next.inventory_capacity,
            &mut next.inventory_slot_created_at_ms,
            ItemStack {
                slot: 0,
                template_id: rewarded_template_id,
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 73,
                    param: 0,
                }],
                created_at_ms: now_ms,
            },
        )
        .map_err(|error| map_item_transfer_error(&error))?;
    }
    next.validate().map_err(|_| ItemUseError::InvalidState)?;

    let outcome = MysteriousCapsuleOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
        gold_rewarded,
        source_icon_id: source_template.icon_id,
        reward_icon_id,
    };
    *player = next;
    Ok(outcome)
}

/// Replace the current disciple with a fresh normal disciple while preserving
/// only Java's power-limit tier. The item is consumed only after the complete
/// aggregate validates.
pub fn change_normal_pet(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<NormalPetChangeOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != 401 {
        return Err(ItemUseError::UnsupportedNormalPetChange(
            selected.template_id.0,
        ));
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let old_pet = next.pet.as_ref().ok_or(ItemUseError::PetUnavailable)?;
    let limit_power = old_pet.limit_power;
    let pet_gender = old_pet.gender.saturating_add(1).rem_euclid(3);
    let mut rng = RewardRng::new(seed ^ 0x4010_4010_4010_4010);
    let initial_health = i64::from(rng.range_i32(40, 105)).saturating_mul(20);
    let initial_energy = i64::from(rng.range_i32(40, 105)).saturating_mul(20);
    let base_damage = i64::from(rng.range_i32(20, 45));
    let base_defense = i64::from(rng.range_i32(9, 50));
    let base_critical = rng.range_i32(0, 2);
    let selected_skill_template_id = SkillTemplateId(if rng.chance(1, 2) { 0 } else { 2 });
    let mut skills = Vec::with_capacity(NORMAL_PET_SKILL_SLOTS);
    skills.push(LearnedSkill {
        template_id: selected_skill_template_id,
        point: 1,
        last_used_at_ms: 0,
        current_level: 0,
    });
    skills.extend((1..NORMAL_PET_SKILL_SLOTS).map(|_| LearnedSkill {
        template_id: SkillTemplateId(-1),
        point: 0,
        last_used_at_ms: 0,
        current_level: 0,
    }));

    next.pet = Some(PetSnapshot {
        type_pet: 0,
        gender: pet_gender,
        name: "$Đệ tử".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(PetStatus::Follow),
        limit_power,
        power: 2_000,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: initial_health,
        base_mp: initial_energy,
        base_damage,
        base_defense,
        base_critical,
        point_state: nro_domain::PointCalculationState::default(),
        hp: initial_health,
        mp: initial_energy,
        equipment: Vec::new(),
        equipment_capacity: NORMAL_PET_BODY_SLOTS,
        equipment_slot_created_at_ms: vec![0; NORMAL_PET_BODY_SLOTS],
        skills,
    });
    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    next.refresh_derived_vitals_at(now_ms);
    next.validate().map_err(|_| ItemUseError::InvalidState)?;

    *player = next;
    Ok(NormalPetChangeOutcome {
        consumed_template_id: selected.template_id,
        pet_gender,
        selected_skill_template_id,
    })
}

/// Toggle the reusable auto-training item. Java stores its duration in option
/// `1` and moves the currently active whole minutes back into that option when
/// training is disabled.
pub fn toggle_auto_training(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<AutoTrainingOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if !matches!(selected.template_id.0, 521 | 1523 | 1524) {
        return Err(ItemUseError::UnsupportedAutoTrainingItem(
            selected.template_id.0,
        ));
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let item = next
        .inventory
        .iter_mut()
        .find(|item| item.slot == selected.slot)
        .ok_or(ItemUseError::EmptySlot)?;
    let duration = item
        .options
        .iter_mut()
        .find(|option| option.option_id == 1)
        .ok_or(ItemUseError::AutoTrainingDurationMissing)?;

    let outcome = if next.item_time.auto_training_active(now_ms) {
        let remaining_minutes = next.item_time.auto_training_remaining_minutes(now_ms);
        duration.param = duration
            .param
            .saturating_add(i32::try_from(remaining_minutes).unwrap_or(i32::MAX));
        next.item_time.clear_auto_training(now_ms);
        AutoTrainingOutcome {
            enabled: false,
            remaining_ms: 0,
        }
    } else {
        let available_minutes = u64::try_from(duration.param)
            .ok()
            .filter(|minutes| *minutes > 0)
            .ok_or(ItemUseError::AutoTrainingDurationMissing)?;
        let available_seconds = available_minutes.saturating_mul(60);
        let remaining_item_minutes = available_seconds
            .saturating_sub(32_767)
            .checked_div(60)
            .unwrap_or_default();
        duration.param = i32::try_from(remaining_item_minutes).unwrap_or(i32::MAX);
        let active_seconds = available_seconds.min(32_767);
        next.item_time
            .activate_auto_training(active_seconds / 60, now_ms);
        AutoTrainingOutcome {
            enabled: true,
            remaining_ms: active_seconds.saturating_mul(1_000),
        }
    };
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(outcome)
}

pub fn use_super_divine_water(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<SuperDivineWaterOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    let gain = match selected.template_id.0 {
        727 => 10_000_000,
        728 => 50_000_000,
        template_id => return Err(ItemUseError::UnsupportedSuperDivineWater(template_id)),
    };
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let limit_index = usize::try_from(next.limit_power)
        .map_err(|_| ItemUseError::MissingPowerLimit(next.limit_power))?;
    let power_limit = catalog
        .power_limits
        .get(limit_index)
        .ok_or(ItemUseError::MissingPowerLimit(next.limit_power))?
        .power;

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    let killed_player = seed % 100 < 50;
    let (power_added, potential_added) = if killed_player {
        next.hp = 0;
        (0, 0)
    } else if next.power >= power_limit {
        (0, 0)
    } else {
        next.power = next.power.saturating_add(gain);
        next.potential = next.potential.saturating_add(gain);
        (gain, gain)
    };
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(SuperDivineWaterOutcome {
        consumed_template_id: selected.template_id,
        killed_player,
        power_added,
        potential_added,
    })
}

pub fn open_divine_set_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    planet: u8,
    now_ms: u64,
    seed: u64,
) -> Result<DivineSetBoxOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id.0 != 1228 {
        return Err(ItemUseError::UnsupportedDivineSetBox(
            selected.template_id.0,
        ));
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let frees_slot = usize::from(selected.quantity <= 1);
    let empty_slots = next
        .inventory_capacity
        .checked_sub(next.inventory.len())
        .ok_or(ItemUseError::InvalidState)?
        + frees_slot;
    if empty_slots < 5 {
        return Err(ItemUseError::InventorySpaceRequired(5));
    }

    let mut rng = RewardRng::new(seed ^ 0x1228_1228_1228_1228);
    let rewards = divine_set_rewards(planet, now_ms, &mut rng)?;
    let rewarded_template_ids = rewards.iter().map(|item| item.template_id).collect();
    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    for reward in rewards {
        add_item(
            catalog,
            &mut next.inventory,
            next.inventory_capacity,
            &mut next.inventory_slot_created_at_ms,
            reward,
        )
        .map_err(|error| map_item_transfer_error(&error))?;
    }
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(DivineSetBoxOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_ids,
        planet,
    })
}

pub fn open_activation_set_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    planet: u8,
    set_index: u8,
    now_ms: u64,
    seed: u64,
) -> Result<ActivationSetBoxOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if !matches!(selected.template_id.0, 1703 | 1704) {
        return Err(ItemUseError::UnsupportedDivineSetBox(
            selected.template_id.0,
        ));
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }
    let frees_slot = usize::from(selected.quantity <= 1);
    let empty_slots = next
        .inventory_capacity
        .checked_sub(next.inventory.len())
        .ok_or(ItemUseError::InvalidState)?
        + frees_slot;
    if empty_slots < 1 {
        return Err(ItemUseError::InventorySpaceRequired(1));
    }

    let mut rng =
        RewardRng::new(seed ^ u64::from(selected.template_id.0.unsigned_abs()).rotate_left(31));
    let (pool, set_options) = activation_set_definition(selected.template_id.0, planet, set_index)?;
    let rewarded_template_id = ItemTemplateId(rng.pick(pool));
    let template = catalog
        .items
        .get(&rewarded_template_id)
        .ok_or(ItemUseError::UnknownTemplate(rewarded_template_id.0))?;
    let mut options =
        activation_equipment_options(template.item_type, selected.template_id.0, &mut rng)?;
    options.push(option(set_options.0, 0));
    options.push(option(set_options.1, 0));
    options.push(option(30, 0));
    let reward = reward_item(rewarded_template_id.0, now_ms, options);

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        reward,
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(ActivationSetBoxOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
        planet,
        set_index,
    })
}

/// Atomically consumes 1 `Capsule Thần Linh SKH Tự Chọn` (`1849`) and awards the exact chosen
/// Thần Linh piece (planet + slot + Activation Set).
pub fn open_divine_skh_choice_capsule(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    planet: u8,
    slot_index: u8,
    set_index: u8,
    now_ms: u64,
    seed: u64,
) -> Result<DivineSkhChoiceCapsuleOutcome, ItemUseError> {
    use nro_domain::world_boss_rewards::{
        DIVINE_GEAR_BY_PLANET, DIVINE_SKH_CHOICE_CAPSULE_ID, skh_choices_for_planet,
    };

    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if selected.template_id != DIVINE_SKH_CHOICE_CAPSULE_ID {
        return Err(ItemUseError::UnsupportedDivineSetBox(
            selected.template_id.0,
        ));
    }
    let Some(planet_pool) = DIVINE_GEAR_BY_PLANET.get(usize::from(planet)) else {
        return Err(ItemUseError::InvalidPlanet(planet));
    };
    let Some(&reward_id_raw) = planet_pool.get(usize::from(slot_index)) else {
        return Err(ItemUseError::InvalidState);
    };
    let choices = skh_choices_for_planet(planet);
    let Some(choice) = choices.get(usize::from(set_index)) else {
        return Err(ItemUseError::InvalidActivationSet { planet, set_index });
    };

    let frees_slot = usize::from(selected.quantity <= 1);
    let empty_slots = next
        .inventory_capacity
        .checked_sub(next.inventory.len())
        .ok_or(ItemUseError::InvalidState)?
        + frees_slot;
    if empty_slots < 1 {
        return Err(ItemUseError::InventorySpaceRequired(1));
    }

    let rewarded_template_id = ItemTemplateId(reward_id_raw);
    let template = catalog
        .items
        .get(&rewarded_template_id)
        .ok_or(ItemUseError::UnknownTemplate(rewarded_template_id.0))?;
    let mut rng = RewardRng::new(
        seed ^ u64::from(DIVINE_SKH_CHOICE_CAPSULE_ID.0.unsigned_abs()).rotate_left(31)
            ^ u64::from(planet).rotate_left(7)
            ^ u64::from(slot_index).rotate_left(13)
            ^ u64::from(set_index).rotate_left(19),
    );
    let mut options = if template.item_type == 4 {
        vec![option(21, 19), option(14, rng.range_i32(10, 16))]
    } else {
        activation_equipment_options(template.item_type, 1703, &mut rng)?
    };
    for &opt_id in choice.option_ids {
        options.push(option(opt_id, 0));
    }
    options.push(option(30, 0));
    let reward = reward_item(rewarded_template_id.0, now_ms, options);

    consume_selected_inventory_item(&mut next, usize::from(selected.slot), now_ms)?;
    add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        reward,
    )
    .map_err(|error| map_item_transfer_error(&error))?;
    next.validate().map_err(|_| ItemUseError::InvalidState)?;
    *player = next;
    Ok(DivineSkhChoiceCapsuleOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id,
        planet,
        slot_index,
        set_index,
        set_label: choice.label,
    })
}

fn divine_set_rewards(
    planet: u8,
    now_ms: u64,
    rng: &mut RewardRng,
) -> Result<Vec<ItemStack>, ItemUseError> {
    let items = match planet {
        0 => [555, 556, 562, 563, 561],
        1 => [557, 558, 564, 565, 561],
        2 => [559, 560, 566, 567, 561],
        _ => return Err(ItemUseError::InvalidPlanet(planet)),
    };
    let shirt = match planet {
        0 => rng.range_i32(800, 999),
        1 => rng.range_i32(900, 999),
        2 => rng.range_i32(950, 1_149),
        _ => unreachable!(),
    };
    let (pants_min, pants_max) = match planet {
        0 => (47, 51),
        1 => (45, 49),
        2 => (42, 49),
        _ => unreachable!(),
    };
    let gloves = match planet {
        0 => rng.range_i32(3_500, 4_699),
        1 => rng.range_i32(3_300, 4_399),
        2 => rng.range_i32(3_500, 4_899),
        _ => unreachable!(),
    };
    let (shoes_min, shoes_max) = match planet {
        0 => (42, 46),
        1 => (47, 51),
        2 => (45, 48),
        _ => unreachable!(),
    };
    let with_common = |mut options: Vec<ItemOption>| {
        options.push(option(21, 18));
        options.push(option(30, 1));
        options
    };
    Ok(vec![
        reward_item(items[0], now_ms, with_common(vec![option(47, shirt)])),
        reward_item(
            items[1],
            now_ms,
            with_common(vec![
                option(22, rng.range_i32(pants_min, pants_max)),
                option(27, rng.range_i32(pants_min, pants_max).saturating_mul(150)),
            ]),
        ),
        reward_item(items[2], now_ms, with_common(vec![option(0, gloves)])),
        reward_item(
            items[3],
            now_ms,
            with_common(vec![
                option(23, rng.range_i32(shoes_min, shoes_max)),
                option(28, rng.range_i32(shoes_min, shoes_max).saturating_mul(150)),
            ]),
        ),
        reward_item(
            items[4],
            now_ms,
            with_common(vec![option(14, rng.range_i32(14, 17))]),
        ),
    ])
}

/// Build a single reward using the same pools and stats as the normal set boxes.
/// The caller debits the capsule (or prize credit) in the same transaction.
pub fn noel_gear(catalog:&GameCatalog,planet:u8,destruction:bool,slot:usize,set:Option<u8>,seed:u64)->Result<(i16,Vec<ItemOption>),ItemUseError>{
    let kind=if destruction{1704}else{1703};
    let (pool,pair)=activation_set_definition(kind,planet,set.unwrap_or(0))?;
    let id=*pool.get(slot).ok_or(ItemUseError::InvalidState)?;
    let t=catalog.items.get(&ItemTemplateId(id)).ok_or(ItemUseError::UnknownTemplate(id))?;
    let mut options=activation_equipment_options(t.item_type,kind,&mut RewardRng::new(seed))?;
    if set.is_some(){options.extend([option(pair.0,0),option(pair.1,0),option(30,0)]);}
    Ok((id,options))
}

fn activation_set_definition(
    box_template_id: i16,
    planet: u8,
    set_index: u8,
) -> Result<(&'static [i16; 5], (i16, i16)), ItemUseError> {
    const DIVINE_EARTH: [i16; 5] = [555, 556, 562, 563, 561];
    const DIVINE_NAMEK: [i16; 5] = [557, 558, 564, 565, 561];
    const DIVINE_SAIYAN: [i16; 5] = [559, 560, 566, 567, 561];
    const DESTRUCTION_EARTH: [i16; 5] = [650, 651, 657, 658, 656];
    const DESTRUCTION_NAMEK: [i16; 5] = [652, 653, 659, 660, 656];
    const DESTRUCTION_SAIYAN: [i16; 5] = [654, 655, 661, 662, 656];
    let pool = match (box_template_id, planet) {
        (1703, 0) => &DIVINE_EARTH,
        (1703, 1) => &DIVINE_NAMEK,
        (1703, 2) => &DIVINE_SAIYAN,
        (1704, 0) => &DESTRUCTION_EARTH,
        (1704, 1) => &DESTRUCTION_NAMEK,
        (1704, 2) => &DESTRUCTION_SAIYAN,
        (_, 0..=2) => return Err(ItemUseError::UnsupportedDivineSetBox(box_template_id)),
        _ => return Err(ItemUseError::InvalidPlanet(planet)),
    };
    let options = match (planet, set_index) {
        (0, 0) => (127, 139),
        (0, 1) => (128, 140),
        (0, 2) => (129, 141),
        (1, 0) => (130, 142),
        (1, 1) => (131, 143),
        (1, 2) => (132, 144),
        (1, 3) => (251, 254),
        (2, 0) => (133, 136),
        (2, 1) => (134, 137),
        (2, 2) => (135, 138),
        _ => return Err(ItemUseError::InvalidActivationSet { planet, set_index }),
    };
    Ok((pool, options))
}

fn activation_equipment_options(
    item_type: i8,
    box_template_id: i16,
    rng: &mut RewardRng,
) -> Result<Vec<ItemOption>, ItemUseError> {
    let divine = box_template_id == 1703;
    let requirement = if divine { 19 } else { 80 };
    let stat = match (divine, item_type) {
        (true, 0) => option(47, rng.range_i32(800, 1_200)),
        (true, 1) => option(22, rng.range_i32(24, 28)),
        (true, 2) => option(0, rng.range_i32(5_500, 7_800)),
        (true, 3) => option(23, rng.range_i32(23, 29)),
        (true, 4) => option(14, rng.range_i32(1, 14)),
        (false, 0) => option(47, rng.range_i32(1_200, 2_100)),
        (false, 1) => option(22, rng.range_i32(60, 80)),
        (false, 2) => option(0, rng.range_i32(8_500, 11_000)),
        (false, 3) => option(23, rng.range_i32(59, 82)),
        (false, 4) => option(14, rng.range_i32(5, 18)),
        _ => return Err(ItemUseError::InvalidState),
    };
    Ok(vec![option(21, requirement), stat])
}

#[must_use]
pub fn is_random_reward_box_template(template_id: ItemTemplateId) -> bool {
    RANDOM_REWARD_BOXES.contains(&template_id.0)
        || crate::test_game::is_test_costume_box(template_id)
}

/// Open the bounded Java reward boxes migrated in the post-gate item batch.
///
/// Explicit Java free-slot requirements are kept. Older branches that could
/// consume a box after a failed delivery are made atomic on the cloned player
/// snapshot so a full bag cannot destroy the reward.
pub fn open_random_reward_box(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
    seed: u64,
) -> Result<RandomRewardBoxOutcome, ItemUseError> {
    player.validate().map_err(|_| ItemUseError::InvalidState)?;
    let mut next = player.clone();
    let selected = selected_item(&next, selection)?.clone();
    if !is_random_reward_box_template(selected.template_id) {
        return Err(ItemUseError::UnsupportedRewardBox(selected.template_id.0));
    }
    if crate::test_game::is_test_costume_box(selected.template_id) {
        return crate::test_game::open_test_costume_box(
            catalog,
            player,
            crate::test_game::TestGameConfig::default(),
            selection,
            now_ms,
            seed,
        )
        .map_err(|e| match e {
            crate::test_game::TestGameError::Item(err) => err,
            _ => ItemUseError::InvalidState,
        });
    }
    let source_template = catalog
        .items
        .get(&selected.template_id)
        .ok_or(ItemUseError::UnknownTemplate(selected.template_id.0))?;
    if i64::from(source_template.power_required) > next.power {
        return Err(ItemUseError::InsufficientPower);
    }

    let required_empty_slots = match selected.template_id.0 {
        648 | 736 | 1757 | 1758 | 1759 | 1576 => 2,
        1626 => 1,
        _ => 0,
    };
    let empty_slots = next
        .inventory_capacity
        .checked_sub(next.inventory.len())
        .ok_or(ItemUseError::InvalidState)?;
    if empty_slots < required_empty_slots {
        return Err(ItemUseError::InventorySpaceRequired(required_empty_slots));
    }

    let mut rng =
        RewardRng::new(seed ^ u64::from(selected.template_id.0.unsigned_abs()).rotate_left(23));
    let reward = random_reward_for_box(selected.template_id.0, now_ms, &mut rng)?;
    let reward_template = catalog
        .items
        .get(&reward.template_id)
        .ok_or(ItemUseError::UnknownTemplate(reward.template_id.0))?;
    let selected_slot = usize::from(selected.slot);

    if required_empty_slots == 0 {
        add_item(
            catalog,
            &mut next.inventory,
            next.inventory_capacity,
            &mut next.inventory_slot_created_at_ms,
            reward.clone(),
        )
        .map_err(|error| map_item_transfer_error(&error))?;
        consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
    } else {
        consume_selected_inventory_item(&mut next, selected_slot, now_ms)?;
        add_item(
            catalog,
            &mut next.inventory,
            next.inventory_capacity,
            &mut next.inventory_slot_created_at_ms,
            reward.clone(),
        )
        .map_err(|error| map_item_transfer_error(&error))?;
    }

    let (lucky_money_points_added, firework_points_added) = match selected.template_id.0 {
        1757 | 1758 => (1, 0),
        1576 => (0, 1),
        _ => (0, 0),
    };
    next.event_points.lucky_money = next
        .event_points
        .lucky_money
        .wrapping_add(lucky_money_points_added);
    next.event_points.fireworks = next
        .event_points
        .fireworks
        .wrapping_add(firework_points_added);
    if matches!(selected.template_id.0, 648 | 736) {
        next.event_currency = next.event_currency.saturating_add(1);
    }
    next.validate().map_err(|_| ItemUseError::InvalidState)?;

    let outcome = RandomRewardBoxOutcome {
        consumed_template_id: selected.template_id,
        rewarded_template_id: reward.template_id,
        rewarded_quantity: reward.quantity,
        source_icon_id: source_template.icon_id,
        reward_icon_id: reward_template.icon_id,
        show_open_effect: matches!(
            selected.template_id.0,
            648 | 736 | 1757 | 1758 | 1759 | 1576
        ),
        lucky_money_points_added,
        firework_points_added,
    };
    *player = next;
    Ok(outcome)
}

fn random_reward_for_box(
    box_template_id: i16,
    now_ms: u64,
    rng: &mut RewardRng,
) -> Result<ItemStack, ItemUseError> {
    let reward = match box_template_id {
        1757 | 1758 => lunar_lucky_money_reward(now_ms, rng),
        1759 => lunar_zodiac_reward(now_ms, rng),
        1576 => lunar_firework_reward(now_ms, rng),
        1560 => dragon_ball_chest_reward(now_ms, rng),
        1626 => event_accessory_reward(now_ms, rng),
        648 => christmas_box_reward(now_ms, rng),
        736 => five_star_box_reward(now_ms, rng),
        628 => reward_item(
            rng.range_i16(618, 626),
            now_ms,
            vec![
                option(93, 30),
                option(50, 15),
                option(77, 15),
                option(103, 15),
                option(149, 1),
            ],
        ),
        1440 => reward_item(rng.range_i16(441, 447), now_ms, vec![option(93, 30)]),
        1453 => reward_item(rng.range_i16(1416, 1422), now_ms, vec![option(93, 30)]),
        _ => return Err(ItemUseError::UnsupportedRewardBox(box_template_id)),
    };
    Ok(reward)
}

fn five_star_box_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    match rng.range_i32(1, 100) {
        1..=50 => reward_item(rng.pick(&[20, 19, 18, 17]), now_ms, Vec::new()),
        51..=70 => reward_item_quantity(861, i64::from(rng.range_i32(10, 30)), now_ms, Vec::new()),
        71..=80 => reward_item(987, now_ms, vec![option(30, 1)]),
        81..=90 => {
            let mut options = vec![option(89, 1), option(30, 1)];
            if rng.chance(950, 1_000) {
                options.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(795, now_ms, options)
        }
        91..=95 => {
            let mut stats = vec![
                option(77, rng.range_i32(5, 9)),
                option(103, rng.range_i32(5, 9)),
                option(147, rng.range_i32(5, 9)),
            ];
            if rng.chance(1, 100) {
                let index = usize::try_from(rng.next_u64() % 3).unwrap_or_default();
                stats[index].param = 10;
            }
            stats.push(option(30, 1));
            if rng.chance(995, 1_000) {
                stats.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(954, now_ms, stats)
        }
        _ => {
            let mut options = vec![
                option(76, 1),
                option(77, 28),
                option(103, 25),
                option(147, 24),
            ];
            if rng.chance(995, 1_000) {
                options.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(680, now_ms, options)
        }
    }
}

fn christmas_box_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    match rng.range_i32(1, 100) {
        1..=50 => christmas_junk_reward(now_ms, rng),
        51..=70 => reward_item_quantity(861, i64::from(rng.range_i32(10, 30)), now_ms, Vec::new()),
        71..=80 => christmas_event_item_reward(now_ms, rng),
        81..=90 => {
            let mut options = vec![option(89, 1), option(30, 1)];
            if rng.chance(950, 1_000) {
                options.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(746, now_ms, options)
        }
        91..=95 => {
            let mut stats = vec![
                option(77, rng.range_i32(5, 29)),
                option(103, rng.range_i32(5, 29)),
                option(147, rng.range_i32(5, 29)),
            ];
            if rng.chance(1, 100) {
                let index = usize::try_from(rng.next_u64() % 3).unwrap_or_default();
                stats[index].param = 10;
            }
            stats.push(option(30, 1));
            if rng.chance(995, 1_000) {
                stats.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(745, now_ms, stats)
        }
        _ => {
            let mut options = vec![
                option(77, rng.range_i32(15, 51)),
                option(103, rng.range_i32(15, 51)),
                option(147, rng.range_i32(15, 20)),
                option(95, rng.range_i32(15, 51)),
                option(5, rng.range_i32(1, 30)),
                option(106, 0),
            ];
            if rng.chance(995, 1_000) {
                options.push(option(93, rng.range_i32(1, 3)));
            }
            reward_item(rng.range_i16(386, 394), now_ms, options)
        }
    }
}

fn christmas_junk_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    const REWARDS: [i16; 23] = [
        585, 704, 379, 384, 385, 381, 828, 829, 830, 831, 832, 833, 834, 835, 836, 837, 838, 839,
        840, 841, 842, 934, 935,
    ];
    let template_id = if rng.chance(1, 100) {
        956
    } else {
        rng.pick(&REWARDS)
    };
    reward_item(template_id, now_ms, Vec::new())
}

fn christmas_event_item_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    // The live Rust catalog does not contain the Java-only 20xx templates, so
    // select from the same branch's templates that are actually deliverable.
    const REWARDS: [i16; 7] = [954, 955, 952, 953, 924, 860, 742];
    const PRIMARY_OPTIONS: [i16; 7] = [77, 80, 81, 103, 50, 94, 5];
    const BONUS_OPTIONS: [i16; 8] = [14, 16, 17, 19, 27, 28, 47, 87];
    let param = rng.range_i32(5, 15);
    let mut options = vec![option(rng.pick(&PRIMARY_OPTIONS), param)];
    if rng.chance(1, 100) {
        options.push(option(rng.pick(&BONUS_OPTIONS), param));
    }
    if rng.chance(999, 1_000) {
        options.push(option(93, rng.range_i32(1, 7)));
    }
    options.push(option(30, 0));
    reward_item(rng.pick(&REWARDS), now_ms, options)
}

fn lunar_lucky_money_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    match rng.range_i32(1, 100) {
        1..=20 => rated_reward(
            1478,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 19)),
                option(77, rng.range_i32(5, 19)),
                option(103, rng.range_i32(5, 19)),
            ],
            rng,
        ),
        21..=40 => rated_reward(
            rng.range_i16(1484, 1486),
            now_ms,
            vec![
                option(50, rng.range_i32(5, 29)),
                option(77, rng.range_i32(5, 29)),
                option(103, rng.range_i32(5, 29)),
                option(14, 10),
                option(101, rng.range_i32(40, 49)),
                option(95, rng.range_i32(20, 29)),
            ],
            rng,
        ),
        41..=60 => rated_reward(
            1477,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 9)),
                option(77, rng.range_i32(5, 9)),
                option(103, rng.range_i32(5, 9)),
                option(84, 0),
            ],
            rng,
        ),
        61..=80 => rated_reward(
            1483,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 29)),
                option(77, rng.range_i32(5, 29)),
                option(103, rng.range_i32(5, 29)),
                option(14, 10),
                option(101, rng.range_i32(40, 49)),
                option(95, rng.range_i32(20, 29)),
            ],
            rng,
        ),
        _ => reward_item(rng.range_i16(1074, 1083), now_ms, Vec::new()),
    }
}

fn lunar_zodiac_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    match rng.range_i32(1, 100) {
        1..=20 => reward_item(
            rng.range_i16(754, 756),
            now_ms,
            vec![
                option(77, 30),
                option(27, 50),
                option(50, 20),
                option(93, rng.range_i32(1, 7)),
            ],
        ),
        21..=40 => reward_item(
            rng.range_i16(952, 953),
            now_ms,
            vec![
                option(77, 22),
                option(103, 22),
                option(50, 23),
                option(94, 10),
                option(27, 11),
                option(93, rng.range_i32(1, 7)),
            ],
        ),
        61..=80 => rated_reward(
            1760,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 14)),
                option(77, rng.range_i32(5, 14)),
                option(103, rng.range_i32(5, 14)),
            ],
            rng,
        ),
        _ => reward_item(rng.range_i16(1074, 1083), now_ms, Vec::new()),
    }
}

fn lunar_firework_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    match rng.range_i32(1, 100) {
        1..=20 | 81..=100 => rated_reward(
            1502,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 19)),
                option(77, rng.range_i32(5, 19)),
                option(103, rng.range_i32(5, 19)),
            ],
            rng,
        ),
        21..=40 => rated_reward(
            1760,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 19)),
                option(77, rng.range_i32(5, 19)),
                option(103, rng.range_i32(5, 19)),
            ],
            rng,
        ),
        41..=60 => rated_reward(
            1487,
            now_ms,
            vec![
                option(50, rng.range_i32(5, 19)),
                option(77, rng.range_i32(5, 19)),
                option(103, rng.range_i32(5, 19)),
                option(84, rng.range_i32(5, 19)),
            ],
            rng,
        ),
        _ => rated_reward(
            rng.range_i16(1498, 1500),
            now_ms,
            vec![
                option(50, rng.range_i32(5, 34)),
                option(77, rng.range_i32(5, 34)),
                option(103, rng.range_i32(5, 34)),
                option(14, 10),
                option(101, rng.range_i32(40, 49)),
                option(95, rng.range_i32(20, 29)),
            ],
            rng,
        ),
    }
}

fn dragon_ball_chest_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    const VIP_REWARDS: [i16; 9] = [1682, 1683, 1688, 1689, 1677, 1678, 1013, 1021, 1022];
    if rng.chance(80, 100) {
        return reward_item(rng.range_i16(14, 20), now_ms, vec![option(30, 1)]);
    }
    if rng.chance(80, 100) {
        const NORMAL_REWARDS: [i16; 6] = [220, 221, 222, 223, 224, 225];
        return reward_item(rng.pick(&NORMAL_REWARDS), now_ms, vec![option(30, 1)]);
    }
    reward_item(
        rng.pick(&VIP_REWARDS),
        now_ms,
        vec![
            option(93, 30),
            option(50, 10),
            option(77, 10),
            option(103, 10),
            option(101, 10),
        ],
    )
}

fn event_accessory_reward(now_ms: u64, rng: &mut RewardRng) -> ItemStack {
    // Java passes `2` to nextInt for a three-entry array, making item 942
    // unreachable. Select all intended entries here while keeping its options.
    const REWARDS: [i16; 3] = [856, 943, 942];
    let template_id = rng.pick(&REWARDS);
    let mut options = match template_id {
        856 => vec![option(50, 10), option(77, 10), option(103, 10)],
        943 => vec![option(50, 10)],
        942 => vec![option(77, 10), option(103, 10)],
        _ => Vec::new(),
    };
    if rng.chance(95, 100) {
        options.push(option(93, rng.range_i32(1, 5)));
    }
    reward_item(template_id, now_ms, options)
}

fn rated_reward(
    template_id: i16,
    now_ms: u64,
    mut options: Vec<ItemOption>,
    rng: &mut RewardRng,
) -> ItemStack {
    if rng.chance(995, 1000) {
        options.push(option(93, rng.range_i32(1, 3)));
    }
    reward_item(template_id, now_ms, options)
}

fn reward_item(template_id: i16, now_ms: u64, options: Vec<ItemOption>) -> ItemStack {
    reward_item_quantity(template_id, 1, now_ms, options)
}

fn reward_item_quantity(
    template_id: i16,
    quantity: i64,
    now_ms: u64,
    options: Vec<ItemOption>,
) -> ItemStack {
    ItemStack {
        slot: 0,
        template_id: ItemTemplateId(template_id),
        quantity,
        options,
        created_at_ms: now_ms,
    }
}

const fn option(option_id: i16, param: i32) -> ItemOption {
    ItemOption { option_id, param }
}

pub(crate) struct RewardRng {
    state: u64,
}

impl RewardRng {
    pub(crate) const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    pub(crate) fn range_i32(&mut self, min: i32, max: i32) -> i32 {
        let width = u64::try_from(i64::from(max) - i64::from(min) + 1).unwrap_or(1);
        min.saturating_add(i32::try_from(self.next_u64() % width).unwrap_or_default())
    }

    fn range_i16(&mut self, min: i16, max: i16) -> i16 {
        i16::try_from(self.range_i32(i32::from(min), i32::from(max))).unwrap_or(min)
    }

    pub(crate) fn chance(&mut self, numerator: u64, denominator: u64) -> bool {
        denominator != 0 && self.next_u64() % denominator < numerator
    }

    fn pick<const N: usize>(&mut self, values: &[i16; N]) -> i16 {
        let index =
            usize::try_from(self.next_u64() % u64::try_from(N).unwrap_or(1)).unwrap_or_default();
        values[index]
    }
}

fn classic_skill_book_template(item_template_id: ItemTemplateId) -> Option<SkillTemplateId> {
    let id = item_template_id.0;
    let template_id = match id {
        66..=72 => 0,
        79..=84 | 86 => 2,
        87..=93 => 4,
        94..=100 => 1,
        101..=107 => 3,
        108..=114 => 5,
        115..=121 => 6,
        122..=128 => 7,
        129..=135 => 8,
        300..=306 => 9,
        307..=313 => 10,
        314..=320 => 13,
        321..=327 => 14,
        328..=334 => 11,
        335..=341 => 12,
        434..=440 => 19,
        474..=480 => 18,
        481..=487 => 17,
        488..=494 => 20,
        495..=501 => 22,
        502..=508 => 23,
        509..=515 => 21,
        _ => return None,
    };
    Some(SkillTemplateId(template_id))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TimedItemEffect {
    Legacy(LegacyItemTimeEffect, u64),
    Meal(LegacyItemTimeEffect, u64, bool),
    HolyWater(u8),
}

#[allow(clippy::too_many_lines)]
const fn timed_item_effect(template_id: ItemTemplateId) -> Option<TimedItemEffect> {
    if template_id.0 == EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0 {
        return Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::EquipmentDropTicket,
            EQUIPMENT_DROP_TICKET_DURATION_MS,
        ));
    }
    if template_id.0 == CAPSULE_DETECTOR_2_TEMPLATE_ID.0 {
        return Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SecondaryDetector,
            LEGACY_TIMED_ITEM_DURATION_MS,
        ));
    }
    match template_id.0 {
        379 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::CapsuleDetector,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        381 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Rage,
            JAVA_BUFF_DURATION_MS,
        )),
        382 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Blood,
            JAVA_BUFF_DURATION_MS,
        )),
        383 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Energy,
            JAVA_BUFF_DURATION_MS,
        )),
        384 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::CellArmor,
            JAVA_BUFF_DURATION_MS,
        )),
        385 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Anonymous,
            JAVA_BUFF_DURATION_MS,
        )),
        579 | 1045 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::DemonTail,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        638 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Commeson,
            JAVA_EVENT_BUFF_DURATION_MS,
        )),
        663..=667 => Some(TimedItemEffect::Meal(
            LegacyItemTimeEffect::Meal,
            JAVA_BUFF_DURATION_MS,
            false,
        )),
        752 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::BanhTet,
            JAVA_EVENT_BUFF_DURATION_MS,
        )),
        753 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::BanhChung,
            JAVA_EVENT_BUFF_DURATION_MS,
        )),
        764 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Mask,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        880..=882 => Some(TimedItemEffect::Meal(
            LegacyItemTimeEffect::Meal2,
            JAVA_BUFF_DURATION_MS,
            true,
        )),
        889 | 899 | 900 | 902 | 903 => Some(TimedItemEffect::Meal(
            LegacyItemTimeEffect::Meal3,
            JAVA_MEAL3_DURATION_MS,
            true,
        )),
        1150 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SuperRage,
            JAVA_BUFF_DURATION_MS,
        )),
        1151 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SuperEnergy,
            JAVA_BUFF_DURATION_MS,
        )),
        1152 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SuperBlood,
            JAVA_BUFF_DURATION_MS,
        )),
        1153 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SuperCellArmor,
            JAVA_BUFF_DURATION_MS,
        )),
        1154 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::SuperAnonymous,
            JAVA_BUFF_DURATION_MS,
        )),
        1195 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::PeachPreserve,
            JAVA_BUFF_DURATION_MS,
        )),
        1196 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::ApricotPreserve,
            JAVA_BUFF_DURATION_MS,
        )),
        1233 | 2160 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::RiceCooker,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        1628 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::DiscipleDouble,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        1635 => Some(TimedItemEffect::Legacy(
            LegacyItemTimeEffect::Clover,
            LEGACY_TIMED_ITEM_DURATION_MS,
        )),
        1727 => Some(TimedItemEffect::HolyWater(5)),
        1728 => Some(TimedItemEffect::HolyWater(7)),
        1729 => Some(TimedItemEffect::HolyWater(10)),
        1730 => Some(TimedItemEffect::HolyWater(15)),
        1731 => Some(TimedItemEffect::HolyWater(2)),
        _ => None,
    }
}

fn consume_selected_inventory_item(
    player: &mut PlayerSnapshot,
    selected_slot: usize,
    now_ms: u64,
) -> Result<(), ItemUseError> {
    let item_index = player
        .inventory
        .iter()
        .position(|item| usize::from(item.slot) == selected_slot)
        .ok_or(ItemUseError::EmptySlot)?;
    if player.inventory[item_index].quantity > 1 {
        player.inventory[item_index].quantity -= 1;
        return Ok(());
    }
    if selected_slot >= player.inventory_capacity
        || player.inventory_slot_created_at_ms.len() != player.inventory_capacity
    {
        return Err(ItemUseError::InvalidState);
    }
    player.inventory.remove(item_index);
    player.inventory_slot_created_at_ms[selected_slot] = now_ms;
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )
    .map_err(|_| ItemUseError::InvalidState)
}

fn consume_selected_inventory_quantity(
    player: &mut PlayerSnapshot,
    selected_slot: usize,
    quantity: i64,
    now_ms: u64,
) -> Result<(), ItemUseError> {
    if quantity <= 0 {
        return Err(ItemUseError::InvalidGoldBarQuantity);
    }
    let item_index = player
        .inventory
        .iter()
        .position(|item| usize::from(item.slot) == selected_slot)
        .ok_or(ItemUseError::EmptySlot)?;
    if player.inventory[item_index].quantity < quantity {
        return Err(ItemUseError::InvalidGoldBarQuantity);
    }
    if player.inventory[item_index].quantity > quantity {
        player.inventory[item_index].quantity -= quantity;
        return Ok(());
    }
    if selected_slot >= player.inventory_capacity
        || player.inventory_slot_created_at_ms.len() != player.inventory_capacity
    {
        return Err(ItemUseError::InvalidState);
    }
    player.inventory.remove(item_index);
    player.inventory_slot_created_at_ms[selected_slot] = now_ms;
    compact_slots(
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
    )
    .map_err(|_| ItemUseError::InvalidState)
}

fn map_item_transfer_error(error: &ItemTransferError) -> ItemUseError {
    match error {
        ItemTransferError::InventoryFull => ItemUseError::InventoryFull,
        ItemTransferError::UnknownTemplate(template_id) => {
            ItemUseError::UnknownTemplate(*template_id)
        }
        _ => ItemUseError::InvalidState,
    }
}

fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn selected_item(
    player: &PlayerSnapshot,
    selection: BagItemSelection,
) -> Result<&ItemStack, ItemUseError> {
    match selection {
        BagItemSelection::Slot(slot) => {
            if slot >= player.inventory_capacity {
                return Err(ItemUseError::InvalidSlot);
            }
            player
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
                .ok_or(ItemUseError::EmptySlot)
        }
        BagItemSelection::Template(template_id) => player
            .inventory
            .iter()
            .filter(|item| item.template_id == template_id)
            .min_by_key(|item| item.slot)
            .ok_or(ItemUseError::EmptySlot),
    }
}

fn container_item(
    player: &PlayerSnapshot,
    container: PlayerItemContainer,
    slot: usize,
) -> Result<&ItemStack, ItemUseError> {
    let (items, capacity) = match container {
        PlayerItemContainer::Body => (&player.equipment, player.equipment_capacity),
        PlayerItemContainer::Bag => (&player.inventory, player.inventory_capacity),
    };
    if slot >= capacity {
        return Err(ItemUseError::InvalidSlot);
    }
    items
        .iter()
        .find(|item| usize::from(item.slot) == slot)
        .ok_or(ItemUseError::EmptySlot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{
        AccountId, EventPointState, Gender, ItemOption, LearnedSkill, PetSnapshot, SkillTemplateId,
    };
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::collections::HashSet;

    include!("timed_item_stacking_tests.rs");
    include!("capsule_two_tests.rs");

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for template in [
            template(13, 6),
            template(60, 6),
            template(193, 27),
            template(194, 12),
            template(342, 22),
            template(GOLD_BAR_TEMPLATE_ID, 27),
            template(570, 12),
            template(1705, 27),
            template(1732, 29),
        ] {
            catalog.items.insert(template.id, template);
        }
        catalog
    }

    fn real_catalog() -> GameCatalog {
        let dump = std::env::var_os("NRO_TEST_CATALOG_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
            });
        GameCatalog::from_nosql_dir(&dump).unwrap()
    }

    #[test]
    fn santa_crystal_capsule_consumes_one_item_and_rolls_the_flat_crystals() {
        use nro_domain::santa_consumables::CRYSTAL_CAPSULE_TEMPLATE_ID;
        let mut catalog = GameCatalog::default();
        let capsule = template(CRYSTAL_CAPSULE_TEMPLATE_ID.0, 27);
        catalog.items.insert(capsule.id, capsule);
        for (id, _, _) in nro_domain::CAPSULE_2_CRYSTALS {
            let crystal = template(id, 30);
            catalog.items.insert(crystal.id, crystal);
        }
        let mut original = player();
        original
            .inventory
            .push(item(0, CRYSTAL_CAPSULE_TEMPLATE_ID.0, 2, 73, 0));
        let mut hits = 0;
        let mut rewards = std::collections::BTreeSet::new();
        for seed in 0..1_000 {
            let mut player = original.clone();
            let outcome =
                use_santa_consumable(&catalog, &mut player, BagItemSelection::Slot(0), 100, seed)
                    .unwrap();
            assert_eq!(player.inventory[0].quantity, 1);
            if let SantaConsumableOutcome::Crystal(Some(id)) = outcome {
                let (_, option_id, param) = nro_domain::CAPSULE_2_CRYSTALS
                    .into_iter()
                    .find(|(reward, _, _)| *reward == id.0)
                    .unwrap();
                assert_eq!(player.inventory[1].template_id, id);
                assert_eq!(player.inventory[1].options, [option(option_id, param)]);
                rewards.insert(id.0);
                hits += 1;
            } else {
                assert_eq!(outcome, SantaConsumableOutcome::Crystal(None));
                assert_eq!(player.inventory.len(), 1);
            }
        }
        assert_eq!(rewards, [1790, 1791, 1792].into());
        assert!(
            (70..=130).contains(&hits),
            "expected about 100 wins, got {hits}"
        );
    }

    #[test]
    fn santa_equipment_drop_ticket_lasts_thirty_minutes_and_survives_reload() {
        let mut catalog = GameCatalog::default();
        let mut ticket = template(EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0, 27);
        ticket.icon_id = EQUIPMENT_DROP_TICKET_ICON_ID;
        catalog.items.insert(ticket.id, ticket);
        let mut player = player();
        let effect = LegacyItemTimeEffect::EquipmentDropTicket;
        let now = 1_000;
        player.item_time = nro_domain::ItemTimeState::from_legacy(&[0; 35], now).unwrap();
        player
            .inventory
            .push(item(0, EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0, 1, 73, 0));

        let outcome =
            use_timed_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), now).unwrap();
        assert_eq!(outcome.state_key, TimedItemStateKey::Legacy(effect));
        assert_eq!(outcome.remaining_ms, 30 * 60_000);
        assert_eq!(outcome.icon_id, EQUIPMENT_DROP_TICKET_ICON_ID);
        assert!(player.inventory.is_empty());

        let saved_at = now + 60_000;
        let restored = nro_domain::ItemTimeState::from_persisted(
            &player.item_time.legacy_values_at(saved_at),
            saved_at,
            0,
            0,
        )
        .unwrap();
        player.item_time = restored;
        assert_eq!(
            player.item_time.legacy_effect_remaining_ms(effect, saved_at),
            29 * 60_000
        );
        assert!(active_timed_item_states(&player, saved_at).iter().any(|state| {
            state.state_key == TimedItemStateKey::Legacy(effect)
                && state.icon_id == EQUIPMENT_DROP_TICKET_ICON_ID
        }));
        assert!(
            player
                .item_time
                .legacy_effect_active(effect, now + 30 * 60_000 - 1)
        );
        assert!(
            !player
                .item_time
                .legacy_effect_active(effect, now + 30 * 60_000)
        );
    }

    fn template(id: i16, item_type: i8) -> ItemTemplate {
        ItemTemplate {
            id: ItemTemplateId(id),
            name: format!("item {id}"),
            item_type,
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
        }
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "tester".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.inventory.clear();
        player.inventory_slot_created_at_ms.fill(0);
        player.hp = 50;
        player.mp = 10;
        player
    }

    fn pet_with_skills() -> PetSnapshot {
        PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 2_000_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: vec![
                LearnedSkill {
                    template_id: SkillTemplateId(0),
                    point: 1,
                    last_used_at_ms: 77,
                    current_level: 4,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(1),
                    point: 1,
                    last_used_at_ms: 88,
                    current_level: 4,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(6),
                    point: 1,
                    last_used_at_ms: 99,
                    current_level: 4,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(9),
                    point: 1,
                    last_used_at_ms: 111,
                    current_level: 4,
                },
            ],
        }
    }

    fn item(slot: u16, template_id: i16, quantity: i64, option_id: i16, param: i32) -> ItemStack {
        ItemStack {
            slot,
            template_id: ItemTemplateId(template_id),
            quantity,
            options: vec![ItemOption { option_id, param }],
            created_at_ms: u64::from(slot) * 10,
        }
    }

    #[test]
    fn bean_use_consumes_the_first_stack_and_compacts_like_java() {
        let mut player = player();
        player.inventory.extend([
            item(2, 13, 1, 48, 25),
            item(7, 60, 2, 2, 1),
            item(9, 194, 1, 73, 0),
        ]);
        player.inventory_slot_created_at_ms[2] = 20;
        player.inventory_slot_created_at_ms[7] = 70;
        player.inventory_slot_created_at_ms[9] = 90;

        let outcome =
            use_bag_item(&catalog(), &mut player, BagItemSelection::Slot(7), 900).unwrap();

        assert_eq!(outcome.consumed_template_id, ItemTemplateId(13));
        assert_eq!((outcome.hp_recovered, outcome.mp_recovered), (25, 25));
        assert_eq!((player.hp, player.mp), (75, 35));
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(60));
        assert_eq!(player.inventory[0].slot, 0);
        assert_eq!(player.inventory[1].template_id, ItemTemplateId(194));
        assert_eq!(player.inventory[1].slot, 1);
        assert_eq!(player.inventory_slot_created_at_ms[2], 900);
    }

    fn senzu_bean_11_setup() -> (GameCatalog, PlayerSnapshot) {
        let mut catalog = catalog();
        let mut bean = template(SENZU_BEAN_11_TEMPLATE_ID.0, BEAN_ITEM_TYPE);
        bean.level = 11;
        bean.icon_id = SENZU_BEAN_11_ICON_ID;
        catalog.items.insert(bean.id, bean);
        let mut player = player();
        player.equipment.clear();
        player.equipment_slot_created_at_ms.fill(0);
        player.base_hp = 4_000_000;
        player.base_mp = 5_000_000;
        player.base_damage = 1_000;
        player.refresh_derived_vitals_at(1_000);
        player.hp = 10;
        player.mp = 20;
        player
            .inventory
            .push(item(0, SENZU_BEAN_11_TEMPLATE_ID.0, 3, 2, 1_000));
        (catalog, player)
    }

    #[test]
    fn senzu_bean_11_heals_a_million_and_buffs_three_stats_until_exact_expiry() {
        let (catalog, mut player) = senzu_bean_11_setup();
        let baseline = player.derived_stats_at(1_000);
        let outcome =
            use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
        assert_eq!(
            (outcome.hp_recovered, outcome.mp_recovered),
            (1_000_000, 1_000_000)
        );
        assert_eq!((player.hp, player.mp), (1_000_010, 1_000_020));
        let boosted = player.derived_stats_at(180_999);
        assert_eq!(boosted.max_hp, baseline.max_hp * 115 / 100);
        assert_eq!(boosted.max_mp, baseline.max_mp * 115 / 100);
        assert_eq!(boosted.attack, baseline.attack * 115 / 100);
        assert_eq!(player.derived_stats_at(181_000), baseline);
        let timers = active_timed_item_states(&player, 1_000);
        assert_eq!(timers.len(), 1);
        assert_eq!(timers[0].icon_id, SENZU_BEAN_11_ICON_ID);
        assert_eq!(timers[0].remaining_ms, 180_000);
        assert!(active_timed_item_states(&player, 181_000).is_empty());
    }

    #[test]
    fn senzu_bean_11_reuse_refreshes_instead_of_stacking_and_caps_recovery() {
        let (catalog, mut player) = senzu_bean_11_setup();
        let baseline = player.derived_stats_at(1_000);
        player.hp = baseline.max_hp;
        player.mp = baseline.max_mp;
        use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
        let boosted = player.derived_stats_at(1_000);
        assert_eq!((player.hp, player.mp), (boosted.max_hp, boosted.max_mp));
        use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 61_000).unwrap();
        assert_eq!(player.derived_stats_at(61_000), boosted);
        assert_eq!(
            player
                .item_time
                .legacy_effect_remaining_ms(LegacyItemTimeEffect::SenzuBean11, 61_000),
            180_000
        );
        assert_eq!(player.derived_stats_at(240_999), boosted);
        player.refresh_derived_vitals_at(241_000);
        assert_eq!(player.derived_stats_at(241_000), baseline);
        assert_eq!((player.hp, player.mp), (baseline.max_hp, baseline.max_mp));
        assert_eq!(player.inventory[0].quantity, 1);
    }

    #[test]
    fn senzu_bean_11_selection_does_not_consume_an_earlier_lower_level_stack() {
        let (catalog, mut player) = senzu_bean_11_setup();
        player.inventory[0].slot = 2;
        player.inventory.push(item(0, 13, 2, 48, 100));
        let outcome =
            use_bag_item(&catalog, &mut player, BagItemSelection::Slot(2), 1_000).unwrap();
        assert_eq!(outcome.consumed_template_id, SENZU_BEAN_11_TEMPLATE_ID);
        assert!(player.inventory.iter().all(|bean| bean.quantity == 2));
        use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 2_000).unwrap();
        assert_eq!(
            player
                .item_time
                .legacy_effect_remaining_ms(LegacyItemTimeEffect::SenzuBean11, 2_000),
            179_000
        );
    }

    #[test]
    fn bean_use_restores_a_world_present_disciple_like_java() {
        let catalog = real_catalog();
        let mut player = player();
        let mut pet = pet_with_skills();
        pet.hp = 10;
        pet.mp = 20;
        pet.stamina = 0;
        player.pet = Some(pet);
        player.inventory.push(item(2, 60, 1, 48, 25));
        player.inventory_slot_created_at_ms[2] = 20;

        use_bag_item(&catalog, &mut player, BagItemSelection::Slot(2), 900).unwrap();

        let pet = player.pet.as_ref().unwrap();
        assert_eq!((pet.hp, pet.mp, pet.stamina), (35, 45, 200));

        let mut home_pet = pet.clone();
        home_pet.status = i8::from(PetStatus::GoHome);
        home_pet.hp = 10;
        home_pet.mp = 20;
        home_pet.stamina = 0;
        player.pet = Some(home_pet);
        player.inventory.push(item(2, 60, 1, 48, 25));
        player.inventory_slot_created_at_ms[2] = 20;

        use_bag_item(&catalog, &mut player, BagItemSelection::Slot(2), 901).unwrap();

        let home_pet = player.pet.as_ref().unwrap();
        assert_eq!((home_pet.hp, home_pet.mp, home_pet.stamina), (10, 20, 0));
    }

    #[test]
    fn grapes_restore_stamina_at_or_below_java_half_threshold() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.stamina = 500;
        player.max_stamina = 1_000;
        player.inventory.push(item(4, 212, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome = use_bag_item(&catalog, &mut player, BagItemSelection::Slot(4), 900).unwrap();

        assert_eq!(outcome.consumed_template_id, ItemTemplateId(212));
        assert_eq!(outcome.stamina_recovered, 200);
        assert_eq!(player.stamina, 700);
        assert!(player.inventory.is_empty());
        assert_eq!(player.inventory_slot_created_at_ms[4], 900);
    }

    #[test]
    fn grapes_reject_above_half_without_consuming_item() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.stamina = 510;
        player.max_stamina = 1_000;
        player.inventory.push(item(4, 211, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let before = player.clone();

        assert_eq!(
            use_bag_item(&catalog, &mut player, BagItemSelection::Slot(4), 900),
            Err(ItemUseError::StaminaAboveHalf)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn unsupported_item_use_rolls_back_the_snapshot() {
        let mut player = player();
        player.inventory.push(item(3, 194, 1, 73, 0));
        player.inventory_slot_created_at_ms[3] = 30;
        let before = player.clone();

        assert_eq!(
            use_bag_item(
                &catalog(),
                &mut player,
                BagItemSelection::Template(ItemTemplateId(194)),
                900,
            ),
            Err(ItemUseError::UnsupportedItemType(12))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn generic_consumption_keeps_capacity_metadata_when_last_item_is_removed() {
        let mut player = player();
        player.inventory.push(item(4, 193, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 444;

        let consumed =
            consume_generic_bag_item(&catalog(), &mut player, BagItemSelection::Slot(4), 900)
                .unwrap();

        assert_eq!(consumed, ItemTemplateId(193));
        assert!(player.inventory.is_empty());
        assert_eq!(
            player.inventory_slot_created_at_ms.len(),
            player.inventory_capacity
        );
        assert_eq!(player.inventory_slot_created_at_ms[4], 900);
        player.validate().unwrap();
    }

    #[test]
    fn generic_consumption_decrements_a_stack_without_shrinking_metadata() {
        let mut player = player();
        player.inventory.push(item(4, 193, 2, 0, 0));
        player.inventory_slot_created_at_ms[4] = 444;

        consume_generic_bag_item(&catalog(), &mut player, BagItemSelection::Slot(4), 900).unwrap();

        assert_eq!(player.inventory[0].quantity, 1);
        assert_eq!(player.inventory[0].slot, 4);
        assert_eq!(player.inventory_slot_created_at_ms[4], 444);
        assert_eq!(
            player.inventory_slot_created_at_ms.len(),
            player.inventory_capacity
        );
        player.validate().unwrap();
    }

    #[test]
    fn satellite_placement_consumes_one_item_and_preserves_drop_options() {
        let mut player = player();
        player.inventory.push(item(3, 342, 2, 73, 7));
        player.inventory_slot_created_at_ms[3] = 30;

        let outcome =
            place_satellite_bag_item(&catalog(), &mut player, BagItemSelection::Slot(3), 900)
                .unwrap();

        assert_eq!(outcome.template_id, ItemTemplateId(342));
        assert_eq!(
            outcome.options,
            vec![ItemOption {
                option_id: 73,
                param: 7
            }]
        );
        assert_eq!(player.inventory[0].quantity, 1);
        assert_eq!(player.inventory[0].slot, 3);
    }

    #[test]
    fn bag_discard_compacts_slots_and_protected_item_rolls_back() {
        let mut player = player();
        player
            .inventory
            .extend([item(2, 194, 1, 73, 0), item(9, 13, 1, 48, 25)]);
        player.inventory_slot_created_at_ms[2] = 20;
        player.inventory_slot_created_at_ms[9] = 90;

        let outcome =
            discard_item(&catalog(), &mut player, PlayerItemContainer::Bag, 2, 900).unwrap();
        assert!(outcome.bag_changed && !outcome.body_changed);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(13));
        assert_eq!(player.inventory[0].slot, 0);
        assert_eq!(player.inventory_slot_created_at_ms[2], 900);

        player.inventory.push(item(3, 570, 1, 73, 0));
        player.inventory_slot_created_at_ms[3] = 30;
        let before = player.clone();
        assert_eq!(
            discard_item(&catalog(), &mut player, PlayerItemContainer::Bag, 3, 901,),
            Err(ItemUseError::ProtectedItem)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn classic_skill_books_upgrade_in_order_without_losing_items_on_error() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory.push(item(4, 67, 2, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome =
            learn_skill_book(&catalog, &mut player, BagItemSelection::Slot(4), 900).unwrap();
        assert_eq!(outcome.skill_template_id, SkillTemplateId(0));
        assert_eq!(outcome.point, 2);
        assert!(!outcome.learned_new);
        assert_eq!(player.skills[0].point, 2);
        assert_eq!(player.inventory[0].quantity, 1);

        player.inventory.push(item(5, 69, 1, 0, 0));
        player.inventory_slot_created_at_ms[5] = 50;
        let before = player.clone();
        assert_eq!(
            learn_skill_book(&catalog, &mut player, BagItemSelection::Slot(5), 901),
            Err(ItemUseError::SkillLevelRequired {
                expected: 3,
                found: 4,
            })
        );
        assert_eq!(player, before);
    }

    #[test]
    fn type_37_skill_book_adds_the_catalog_part_skill_atomically() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory.push(item(4, 1341, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome =
            learn_skill_book(&catalog, &mut player, BagItemSelection::Slot(4), 900).unwrap();

        assert_eq!(outcome.skill_template_id, SkillTemplateId(24));
        assert_eq!(outcome.point, 1);
        assert!(outcome.learned_new);
        assert_eq!(
            player
                .skills
                .iter()
                .find(|skill| skill.template_id == SkillTemplateId(24))
                .map(|skill| skill.point),
            Some(1)
        );
        assert!(player.inventory.is_empty());
        assert_eq!(player.inventory_slot_created_at_ms[4], 900);
    }

    #[test]
    fn type_37_skill_book_rejects_the_wrong_class_without_consuming_it() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory.push(item(4, 1342, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let before = player.clone();

        assert_eq!(
            learn_skill_book(&catalog, &mut player, BagItemSelection::Slot(4), 900),
            Err(ItemUseError::SkillBookGenderMismatch)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn disciple_skill_book_upgrades_slot_two_with_java_cooldown_and_consumes_one() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.power = 2_000_000;
        player.pet = Some(pet_with_skills());
        player.inventory.push(item(4, 403, 2, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome =
            upgrade_pet_skill(&catalog, &mut player, BagItemSelection::Slot(4), 900).unwrap();

        assert_eq!(outcome.consumed_template_id, ItemTemplateId(403));
        assert_eq!(outcome.skill_template_id, SkillTemplateId(1));
        assert_eq!(outcome.point, 2);
        assert_eq!(outcome.cooldown_ms, 1_000);
        let pet = player.pet.as_ref().unwrap();
        assert_eq!(pet.skills[1].point, 2);
        assert_eq!(pet.skills[1].last_used_at_ms, 0);
        assert_eq!(player.inventory[0].quantity, 1);
    }

    #[test]
    fn disciple_skill_book_max_level_rolls_back_pet_and_inventory() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        let mut pet = pet_with_skills();
        pet.skills[3].point = 7;
        player.pet = Some(pet);
        player.inventory.push(item(4, 759, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let before = player.clone();

        assert_eq!(
            upgrade_pet_skill(&catalog, &mut player, BagItemSelection::Slot(4), 900),
            Err(ItemUseError::PetSkillAlreadyMaxed(3))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn disciple_skill_replacement_items_map_to_the_java_target_slots() {
        for (item_template_id, expected_index, expected_skill_template_id) in [
            (1744, 1, 1),
            (1745, 1, 5),
            (1746, 1, 3),
            (1747, 2, 6),
            (1748, 2, 8),
            (1749, 2, 9),
            (1750, 3, 13),
            (1751, 3, 12),
            (1752, 3, 19),
        ] {
            assert_eq!(
                pet_skill_replacement_index(ItemTemplateId(item_template_id)),
                Some((expected_index, SkillTemplateId(expected_skill_template_id)))
            );
        }
    }

    #[test]
    fn disciple_skill_replacement_resets_only_the_target_slot_and_consumes_one() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.pet = Some(pet_with_skills());
        player.inventory.push(item(4, 1749, 2, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome =
            replace_pet_skill(&catalog, &mut player, BagItemSelection::Slot(4), 900).unwrap();

        assert_eq!(outcome.consumed_template_id, ItemTemplateId(1749));
        assert_eq!(outcome.skill_index, 2);
        assert_eq!(outcome.skill_template_id, SkillTemplateId(9));
        let pet = player.pet.as_ref().unwrap();
        assert_eq!(pet.skills[2].template_id, SkillTemplateId(9));
        assert_eq!(pet.skills[2].point, 1);
        assert_eq!(pet.skills[2].last_used_at_ms, 0);
        assert_eq!(pet.skills[2].current_level, 0);
        assert_eq!(pet.skills[3].template_id, SkillTemplateId(9));
        assert_eq!(pet.skills[3].last_used_at_ms, 111);
        assert_eq!(player.inventory[0].quantity, 1);
    }

    #[test]
    fn disciple_skill_replacement_requires_the_target_slot_and_rolls_back() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        let mut pet = pet_with_skills();
        pet.skills[3].point = 0;
        player.pet = Some(pet);
        player.inventory.push(item(4, 1752, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let before = player.clone();

        assert_eq!(
            replace_pet_skill(&catalog, &mut player, BagItemSelection::Slot(4), 900),
            Err(ItemUseError::PetSkillNotLearned(3))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn disciple_skill_replacement_box_delivers_one_seeded_non_tradeable_book() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory.push(item(4, 1753, 1, 0, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome = open_pet_skill_replacement_box(
            &catalog,
            &mut player,
            BagItemSelection::Slot(4),
            900,
            4,
        )
        .unwrap();

        assert_eq!(outcome.consumed_template_id, ItemTemplateId(1753));
        assert_eq!(outcome.rewarded_template_id, ItemTemplateId(1748));
        assert_eq!(player.inventory.len(), 1);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(1748));
        assert_eq!(player.inventory[0].quantity, 1);
        assert_eq!(
            player.inventory[0].options,
            vec![ItemOption {
                option_id: 30,
                param: 1
            }]
        );
    }

    #[test]
    fn disciple_skill_replacement_box_requires_a_preexisting_empty_slot() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory = (0..player.inventory_capacity)
            .map(|slot| {
                item(
                    u16::try_from(slot).unwrap(),
                    if slot == 0 { 1753 } else { 13 },
                    1,
                    0,
                    0,
                )
            })
            .collect();
        let before = player.clone();

        assert_eq!(
            open_pet_skill_replacement_box(
                &catalog,
                &mut player,
                BagItemSelection::Slot(0),
                900,
                0,
            ),
            Err(ItemUseError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn krai_capsule_grants_100_currency_and_consumes_exactly_one() {
        let mut player = player();
        player.inventory.extend([
            item(2, KRAI_CAPSULE_TEMPLATE_ID, 2, 0, 0),
            item(7, KRAI_CURRENCY_TEMPLATE_ID, 50, 30, 1),
        ]);
        player.inventory_slot_created_at_ms[2] = 20;
        player.inventory_slot_created_at_ms[7] = 70;

        let outcome =
            open_krai_capsule(&catalog(), &mut player, BagItemSelection::Slot(2), 900).unwrap();

        assert_eq!(
            outcome,
            KraiCapsuleOutcome {
                consumed_template_id: ItemTemplateId(KRAI_CAPSULE_TEMPLATE_ID),
                rewarded_template_id: ItemTemplateId(KRAI_CURRENCY_TEMPLATE_ID),
                rewarded_quantity: 100,
            }
        );
        assert_eq!(player.inventory.len(), 2);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(1732));
        assert_eq!(player.inventory[0].quantity, 1);
        assert_eq!(player.inventory[1].template_id, ItemTemplateId(1705));
        assert_eq!(player.inventory[1].quantity, 150);
        assert_eq!(
            player.inventory[1].options,
            vec![ItemOption {
                option_id: 30,
                param: 1,
            }]
        );
    }

    #[test]
    fn krai_capsule_requires_a_preexisting_empty_slot_and_rolls_back() {
        let mut player = player();
        player.inventory = (0..player.inventory_capacity)
            .map(|slot| {
                item(
                    u16::try_from(slot).unwrap(),
                    if slot == 0 {
                        KRAI_CAPSULE_TEMPLATE_ID
                    } else {
                        13
                    },
                    1,
                    0,
                    0,
                )
            })
            .collect();
        let before = player.clone();

        assert_eq!(
            open_krai_capsule(&catalog(), &mut player, BagItemSelection::Slot(0), 900,),
            Err(ItemUseError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn gold_bar_fixed_amount_adds_500_million_per_bar() {
        let mut player = player();
        player.gold = 0;
        player
            .inventory
            .push(item(2, GOLD_BAR_TEMPLATE_ID, 10, 0, 0));
        player.inventory_slot_created_at_ms[2] = 20;

        let outcome = use_gold_bars(
            &catalog(),
            &mut player,
            BagItemSelection::Slot(2),
            GoldBarUseAmount::Fixed(5),
            900,
        )
        .unwrap();

        assert_eq!(outcome.bars_used, 5);
        assert_eq!(outcome.gold_added, 2_500_000_000);
        assert_eq!(outcome.gold_after, 2_500_000_000);
        assert_eq!(player.inventory[0].quantity, 5);
    }

    #[test]
    fn gold_bar_maximum_only_consumes_enough_to_reach_wallet_limit() {
        let mut player = player();
        player.gold = Wallet::GOLD_LIMIT - 750_000_000;
        player
            .inventory
            .push(item(2, GOLD_BAR_TEMPLATE_ID, 10, 0, 0));
        player.inventory_slot_created_at_ms[2] = 20;

        let outcome = use_gold_bars(
            &catalog(),
            &mut player,
            BagItemSelection::Slot(2),
            GoldBarUseAmount::Maximum,
            900,
        )
        .unwrap();

        assert_eq!(outcome.bars_used, 2);
        assert_eq!(outcome.gold_added, 750_000_000);
        assert_eq!(player.gold, Wallet::GOLD_LIMIT);
        assert_eq!(player.inventory[0].quantity, 8);
    }

    #[test]
    fn gold_bar_at_wallet_limit_does_not_consume_the_item() {
        let mut player = player();
        player.gold = Wallet::GOLD_LIMIT;
        player
            .inventory
            .push(item(2, GOLD_BAR_TEMPLATE_ID, 10, 0, 0));
        player.inventory_slot_created_at_ms[2] = 20;
        let before = player.clone();

        assert_eq!(
            use_gold_bars(
                &catalog(),
                &mut player,
                BagItemSelection::Slot(2),
                GoldBarUseAmount::Fixed(1),
                900,
            ),
            Err(ItemUseError::GoldLimitReached)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn mysterious_capsule_delivers_java_item_branch_atomically() {
        let catalog = real_catalog();
        let mut player = player();
        player
            .inventory
            .push(item(2, MYSTERIOUS_CAPSULE_TEMPLATE_ID, 2, 73, 0));
        player.inventory_slot_created_at_ms[2] = 20;

        let outcome =
            open_mysterious_capsule(&catalog, &mut player, BagItemSelection::Slot(2), 900, 4)
                .unwrap();

        assert_eq!(outcome.rewarded_template_id, Some(ItemTemplateId(381)));
        assert_eq!(outcome.gold_rewarded, 0);
        assert_eq!(player.inventory.len(), 2);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(381));
        assert_eq!(player.inventory[1].template_id, ItemTemplateId(380));
        assert_eq!(player.inventory[1].quantity, 1);
        assert_eq!(
            player.inventory[1].options,
            vec![ItemOption {
                option_id: 73,
                param: 0,
            }]
        );
    }

    #[test]
    fn mysterious_capsule_gold_branch_clamps_at_java_limit() {
        let catalog = real_catalog();
        let mut player = player();
        player.gold = Wallet::GOLD_LIMIT - 100;
        player
            .inventory
            .push(item(2, MYSTERIOUS_CAPSULE_TEMPLATE_ID, 1, 73, 0));
        player.inventory_slot_created_at_ms[2] = 20;

        let outcome =
            open_mysterious_capsule(&catalog, &mut player, BagItemSelection::Slot(2), 900, 0)
                .unwrap();

        assert_eq!(outcome.rewarded_template_id, None);
        assert_eq!(outcome.gold_rewarded, 100);
        assert_eq!(outcome.reward_icon_id, 930);
        assert_eq!(player.gold, Wallet::GOLD_LIMIT);
        assert!(player.inventory.is_empty());
    }

    #[test]
    fn mysterious_capsule_keeps_java_free_slot_requirement() {
        let catalog = real_catalog();
        let mut player = player();
        player.inventory = (0..player.inventory_capacity)
            .map(|slot| {
                item(
                    u16::try_from(slot).unwrap(),
                    if slot == 0 {
                        MYSTERIOUS_CAPSULE_TEMPLATE_ID
                    } else {
                        13
                    },
                    1,
                    73,
                    0,
                )
            })
            .collect();
        let before = player.clone();

        assert_eq!(
            open_mysterious_capsule(&catalog, &mut player, BagItemSelection::Slot(0), 900, 4,),
            Err(ItemUseError::InventoryFull)
        );
        assert_eq!(player, before);
    }

    #[test]
    fn random_reward_boxes_match_java_reward_domains_and_event_points() {
        let catalog = real_catalog();
        for (box_id, expected_lucky_money, expected_fireworks, show_effect) in [
            (1757, 11, 20, true),
            (1758, 11, 20, true),
            (1759, 10, 20, true),
            (1576, 10, 21, true),
            (1560, 10, 20, false),
            (1626, 10, 20, false),
            (628, 10, 20, false),
            (1440, 10, 20, false),
            (1453, 10, 20, false),
        ] {
            let mut player = player();
            player.event_points = EventPointState {
                lucky_money: 10,
                fireworks: 20,
                boss_hunt: 77,
            };
            player.inventory.push(item(0, box_id, 1, 0, 0));
            player.inventory_slot_created_at_ms[0] = 100;

            let outcome = open_random_reward_box(
                &catalog,
                &mut player,
                BagItemSelection::Slot(0),
                900,
                0x00C0_FFEE,
            )
            .unwrap();

            assert_eq!(outcome.consumed_template_id, ItemTemplateId(box_id));
            assert_eq!(outcome.rewarded_quantity, 1);
            assert_eq!(outcome.show_open_effect, show_effect);
            assert_eq!(
                outcome.lucky_money_points_added,
                i32::from(matches!(box_id, 1757 | 1758))
            );
            assert_eq!(outcome.firework_points_added, i32::from(box_id == 1576));
            assert_eq!(
                outcome.source_icon_id,
                catalog.items[&ItemTemplateId(box_id)].icon_id
            );
            assert_eq!(
                outcome.reward_icon_id,
                catalog.items[&outcome.rewarded_template_id].icon_id
            );
            assert!(match box_id {
                1757 | 1758 => matches!(
                    outcome.rewarded_template_id.0,
                    1477 | 1478 | 1483 | 1074..=1083 | 1484..=1486
                ),
                1759 => matches!(
                    outcome.rewarded_template_id.0,
                    754..=756 | 952..=953 | 1074..=1083 | 1760
                ),
                1576 => matches!(outcome.rewarded_template_id.0, 1487 | 1498..=1502 | 1760),
                1560 => matches!(
                    outcome.rewarded_template_id.0,
                    14..=20
                        | 220..=225
                        | 1677..=1678
                        | 1682..=1683
                        | 1688..=1689
                        | 1013
                        | 1021..=1022
                ),
                1626 => matches!(outcome.rewarded_template_id.0, 856 | 942 | 943),
                628 => matches!(outcome.rewarded_template_id.0, 618..=626),
                1440 => matches!(outcome.rewarded_template_id.0, 441..=447),
                1453 => matches!(outcome.rewarded_template_id.0, 1416..=1422),
                _ => false,
            });
            assert_eq!(
                player.event_points,
                EventPointState {
                    lucky_money: expected_lucky_money,
                    fireworks: expected_fireworks,
                    boss_hunt: 77,
                }
            );
            assert!(
                !player
                    .inventory
                    .iter()
                    .any(|item| item.template_id.0 == box_id)
            );
            assert!(
                player
                    .inventory
                    .iter()
                    .any(|item| item.template_id == outcome.rewarded_template_id)
            );
        }
    }

    #[test]
    fn random_reward_box_seed_is_replayable() {
        let catalog = real_catalog();
        let mut first = player();
        first.inventory.push(item(0, 1757, 1, 0, 0));
        let mut second = first.clone();

        let first_outcome =
            open_random_reward_box(&catalog, &mut first, BagItemSelection::Slot(0), 900, 42)
                .unwrap();
        let second_outcome =
            open_random_reward_box(&catalog, &mut second, BagItemSelection::Slot(0), 900, 42)
                .unwrap();

        assert_eq!(first_outcome, second_outcome);
        assert_eq!(first, second);
    }

    #[test]
    fn accessory_box_can_reach_all_java_reward_entries() {
        let catalog = real_catalog();
        let mut seen = HashSet::new();
        for seed in 0_u64..512 {
            let mut player = player();
            player.inventory.push(item(0, 1626, 1, 0, 0));
            let outcome =
                open_random_reward_box(&catalog, &mut player, BagItemSelection::Slot(0), 900, seed)
                    .unwrap();
            seen.insert(outcome.rewarded_template_id.0);
            let reward = player
                .inventory
                .iter()
                .find(|item| item.template_id == outcome.rewarded_template_id)
                .unwrap();
            match outcome.rewarded_template_id.0 {
                856 | 943 => assert!(reward.options.contains(&option(50, 10))),
                942 => {
                    assert!(reward.options.contains(&option(77, 10)));
                    assert!(reward.options.contains(&option(103, 10)));
                }
                other => panic!("unexpected accessory reward {other}"),
            }
            if seen.len() == 3 {
                break;
            }
        }
        assert!(seen.contains(&856));
        assert!(seen.contains(&943));
        assert!(seen.contains(&942));
    }

    #[test]
    fn random_reward_boxes_require_java_empty_slots_and_roll_back() {
        let catalog = real_catalog();
        for box_id in [1757, 1758, 1759, 1576] {
            let mut player = player();
            player.inventory = (0..player.inventory_capacity - 1)
                .map(|slot| {
                    item(
                        u16::try_from(slot).unwrap(),
                        if slot == 0 { box_id } else { 13 },
                        1,
                        0,
                        0,
                    )
                })
                .collect();
            let before = player.clone();
            assert_eq!(
                open_random_reward_box(&catalog, &mut player, BagItemSelection::Slot(0), 900, 1,),
                Err(ItemUseError::InventorySpaceRequired(2))
            );
            assert_eq!(player, before);
        }

        let mut accessory_player = player();
        accessory_player.inventory = (0..accessory_player.inventory_capacity)
            .map(|slot| {
                item(
                    u16::try_from(slot).unwrap(),
                    if slot == 0 { 1626 } else { 13 },
                    1,
                    0,
                    0,
                )
            })
            .collect();
        let before = accessory_player.clone();
        assert_eq!(
            open_random_reward_box(
                &catalog,
                &mut accessory_player,
                BagItemSelection::Slot(0),
                900,
                1,
            ),
            Err(ItemUseError::InventorySpaceRequired(1))
        );
        assert_eq!(accessory_player, before);

        for box_id in [1560, 628, 1440, 1453] {
            let mut full_player = player();
            full_player.inventory = (0..full_player.inventory_capacity)
                .map(|slot| {
                    item(
                        u16::try_from(slot).unwrap(),
                        if slot == 0 { box_id } else { 13 },
                        1,
                        0,
                        0,
                    )
                })
                .collect();
            let before = full_player.clone();
            assert_eq!(
                open_random_reward_box(
                    &catalog,
                    &mut full_player,
                    BagItemSelection::Slot(0),
                    900,
                    1,
                ),
                Err(ItemUseError::InventoryFull)
            );
            assert_eq!(full_player, before);
        }
    }

    #[test]
    fn timed_items_activate_legacy_state_and_consume_exactly_one_item() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let now_ms = 1_000;

        for (template_id, assert_active) in [
            (379, ItemTimeAssertion::CapsuleDetector),
            (579, ItemTimeAssertion::DemonTail),
            (764, ItemTimeAssertion::Mask),
            (1628, ItemTimeAssertion::DiscipleDouble),
            (1635, ItemTimeAssertion::Clover),
        ] {
            let mut player = player();
            player.power = 15_000;
            player.inventory.push(item(4, template_id, 2, 73, 0));
            player.inventory_slot_created_at_ms[4] = 40;

            let outcome =
                use_timed_bag_item(&catalog, &mut player, BagItemSelection::Slot(4), now_ms)
                    .unwrap();

            assert_eq!(outcome.consumed_template_id, ItemTemplateId(template_id));
            assert_eq!(outcome.remaining_ms, LEGACY_TIMED_ITEM_DURATION_MS);
            assert_eq!(player.inventory[0].quantity, 1);
            match assert_active {
                ItemTimeAssertion::CapsuleDetector => {
                    assert_eq!(outcome.icon_id, 2_758);
                    assert!(player.item_time.capsule_detector_active(now_ms));
                }
                ItemTimeAssertion::DemonTail => assert!(player.item_time.demon_tail_active(now_ms)),
                ItemTimeAssertion::Mask => assert!(player.item_time.mask_active(now_ms)),
                ItemTimeAssertion::DiscipleDouble => {
                    assert!(player.item_time.disciple_double_active(now_ms));
                }
                ItemTimeAssertion::Clover => {
                    assert_eq!(outcome.icon_id, 13_618);
                    assert!(player.item_time.clover_active(now_ms));
                }
            }
        }
    }

    #[test]
    fn holy_water_rejects_a_different_active_multiplier_without_consuming_it() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player
            .inventory
            .extend([item(4, 1727, 1, 73, 0), item(5, 1728, 1, 73, 0)]);
        player.inventory_slot_created_at_ms[4] = 40;
        player.inventory_slot_created_at_ms[5] = 50;

        let outcome =
            use_timed_bag_item(&catalog, &mut player, BagItemSelection::Slot(4), 1_000).unwrap();
        assert_eq!(outcome.holy_water_multiplier, Some(5));
        assert_eq!(outcome.icon_id, 21_878);
        assert_eq!(player.item_time.holy_water_multiplier(1_000), 5);
        let before = player.clone();

        assert_eq!(
            use_timed_bag_item(
                &catalog,
                &mut player,
                BagItemSelection::Template(ItemTemplateId(1728)),
                1_001,
            ),
            Err(ItemUseError::TimedEffectConflict {
                active_multiplier: 5,
                requested_multiplier: 7,
            })
        );
        assert_eq!(player, before);
    }

    #[test]
    fn normal_pet_change_cycles_gender_and_preserves_only_power_limit() {
        let catalog = real_catalog();
        let mut player = player();
        player.fusion_points = nro_domain::FusionPointBonuses {
            hp: 7,
            mp: 11,
            damage: 13,
        };
        let mut old_pet = pet_with_skills();
        old_pet.gender = 2;
        old_pet.type_pet = 4;
        old_pet.limit_power = 7;
        old_pet.fusion_type = 3;
        old_pet.equipment_capacity = 2;
        old_pet.equipment_slot_created_at_ms = vec![0; 2];
        player.pet = Some(old_pet);
        player.inventory.push(item(4, 401, 1, 73, 0));
        player.inventory_slot_created_at_ms[4] = 40;

        let outcome =
            change_normal_pet(&catalog, &mut player, BagItemSelection::Slot(4), 900, 7).unwrap();
        let pet = player.pet.as_ref().unwrap();

        assert_eq!(outcome.pet_gender, 0);
        assert_eq!(
            player.fusion_points,
            nro_domain::FusionPointBonuses {
                hp: 7,
                mp: 11,
                damage: 13
            }
        );
        assert_eq!(pet.gender, 0);
        assert_eq!(pet.type_pet, 0);
        assert_eq!(pet.limit_power, 7);
        assert_eq!((pet.power, pet.potential), (2_000, 0));
        assert_eq!((pet.fusion_type, pet.status), (0, 0));
        assert_eq!(pet.equipment_capacity, 6);
        assert_eq!(pet.skills.len(), 4);
        assert!(matches!(pet.skills[0].template_id.0, 0 | 2));
        assert!(pet.skills[1..].iter().all(|skill| skill.point == 0));
        assert!(player.inventory.is_empty());
    }

    #[test]
    fn auto_training_moves_remaining_minutes_between_item_and_timer() {
        let catalog = real_catalog();
        let mut player = player();
        player.inventory.push(item(4, 521, 1, 1, 1_000));
        player.inventory_slot_created_at_ms[4] = 40;

        let enabled =
            toggle_auto_training(&catalog, &mut player, BagItemSelection::Slot(4), 1_000).unwrap();
        assert!(enabled.enabled);
        assert_eq!(enabled.remaining_ms, 32_767_000);
        assert_eq!(player.inventory[0].options[0].param, 453);
        assert_eq!(player.item_time.auto_training_remaining_minutes(1_000), 546);

        let disabled =
            toggle_auto_training(&catalog, &mut player, BagItemSelection::Slot(4), 1_000).unwrap();
        assert!(!disabled.enabled);
        assert_eq!(player.inventory[0].options[0].param, 999);
        assert!(!player.item_time.auto_training_active(1_000));
    }

    #[test]
    fn super_divine_water_is_atomic_for_death_and_progression_rolls() {
        let catalog = real_catalog();
        let mut killed = player();
        killed.limit_power = 0;
        killed.power = 100_000_000;
        killed.potential = 0;
        killed.inventory.push(item(4, 727, 1, 73, 0));
        killed.inventory_slot_created_at_ms[4] = 40;
        let outcome =
            use_super_divine_water(&catalog, &mut killed, BagItemSelection::Slot(4), 900, 0)
                .unwrap();
        assert!(outcome.killed_player);
        assert_eq!(killed.hp, 0);
        assert!(killed.inventory.is_empty());

        let mut progressed = player();
        progressed.limit_power = 0;
        progressed.power = 1_000_000_000;
        progressed.potential = 0;
        progressed.inventory.push(item(4, 728, 1, 73, 0));
        progressed.inventory_slot_created_at_ms[4] = 40;
        let outcome = use_super_divine_water(
            &catalog,
            &mut progressed,
            BagItemSelection::Slot(4),
            900,
            50,
        )
        .unwrap();
        assert!(!outcome.killed_player);
        assert_eq!(
            (outcome.power_added, outcome.potential_added),
            (50_000_000, 50_000_000)
        );
        assert_eq!(
            (progressed.power, progressed.potential),
            (1_050_000_000, 50_000_000)
        );
    }

    #[test]
    fn divine_and_activation_boxes_deliver_the_selected_set_atomically() {
        let catalog = real_catalog();
        let mut divine = player();
        divine.inventory.push(item(4, 1228, 1, 73, 0));
        divine.inventory_slot_created_at_ms[4] = 40;
        let outcome =
            open_divine_set_box(&catalog, &mut divine, BagItemSelection::Slot(4), 1, 900, 7)
                .unwrap();
        assert_eq!(
            outcome.rewarded_template_ids,
            [557, 558, 564, 565, 561].map(ItemTemplateId)
        );
        assert_eq!(divine.inventory.len(), 5);
        assert!(divine.inventory.iter().all(|reward| {
            reward
                .options
                .iter()
                .any(|option| option.option_id == 21 && option.param == 18)
                && reward
                    .options
                    .iter()
                    .any(|option| option.option_id == 30 && option.param == 1)
        }));

        let mut activation = player();
        activation.inventory.push(item(4, 1703, 1, 73, 0));
        activation.inventory_slot_created_at_ms[4] = 40;
        let outcome = open_activation_set_box(
            &catalog,
            &mut activation,
            BagItemSelection::Slot(4),
            1,
            3,
            900,
            9,
        )
        .unwrap();
        assert!(matches!(
            outcome.rewarded_template_id.0,
            557 | 558 | 564 | 565 | 561
        ));
        let reward = &activation.inventory[0];
        for option_id in [21, 251, 254, 30] {
            assert!(
                reward
                    .options
                    .iter()
                    .any(|option| option.option_id == option_id)
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn java_timed_consumables_activate_their_exact_persisted_slots() {
        let catalog = real_catalog();
        let now_ms = 1_000;
        for (template_id, effect, duration_ms, icon_id) in [
            (
                381,
                LegacyItemTimeEffect::Rage,
                JAVA_BUFF_DURATION_MS,
                2_754,
            ),
            (
                382,
                LegacyItemTimeEffect::Blood,
                JAVA_BUFF_DURATION_MS,
                2_755,
            ),
            (
                383,
                LegacyItemTimeEffect::Energy,
                JAVA_BUFF_DURATION_MS,
                2_756,
            ),
            (
                384,
                LegacyItemTimeEffect::CellArmor,
                JAVA_BUFF_DURATION_MS,
                2_757,
            ),
            (
                385,
                LegacyItemTimeEffect::Anonymous,
                JAVA_BUFF_DURATION_MS,
                2_760,
            ),
            (
                638,
                LegacyItemTimeEffect::Commeson,
                JAVA_EVENT_BUFF_DURATION_MS,
                5_829,
            ),
            (
                752,
                LegacyItemTimeEffect::BanhTet,
                JAVA_EVENT_BUFF_DURATION_MS,
                7_079,
            ),
            (
                753,
                LegacyItemTimeEffect::BanhChung,
                JAVA_EVENT_BUFF_DURATION_MS,
                7_080,
            ),
            (
                1150,
                LegacyItemTimeEffect::SuperRage,
                JAVA_BUFF_DURATION_MS,
                10_716,
            ),
            (
                1151,
                LegacyItemTimeEffect::SuperEnergy,
                JAVA_BUFF_DURATION_MS,
                10_715,
            ),
            (
                1152,
                LegacyItemTimeEffect::SuperBlood,
                JAVA_BUFF_DURATION_MS,
                10_714,
            ),
            (
                1153,
                LegacyItemTimeEffect::SuperCellArmor,
                JAVA_BUFF_DURATION_MS,
                10_712,
            ),
            (
                1154,
                LegacyItemTimeEffect::SuperAnonymous,
                JAVA_BUFF_DURATION_MS,
                10_717,
            ),
            (
                1195,
                LegacyItemTimeEffect::PeachPreserve,
                JAVA_BUFF_DURATION_MS,
                10_905,
            ),
            (
                1196,
                LegacyItemTimeEffect::ApricotPreserve,
                JAVA_BUFF_DURATION_MS,
                10_904,
            ),
            (
                1233,
                LegacyItemTimeEffect::RiceCooker,
                LEGACY_TIMED_ITEM_DURATION_MS,
                11_173,
            ),
        ] {
            let mut player = player();
            player.power = 15_000;
            player.inventory.push(item(4, template_id, 1, 73, 0));
            player.inventory_slot_created_at_ms[4] = 40;

            let outcome =
                use_timed_bag_item(&catalog, &mut player, BagItemSelection::Slot(4), now_ms)
                    .unwrap();

            assert_eq!(outcome.state_key, TimedItemStateKey::Legacy(effect));
            assert_eq!(outcome.remaining_ms, duration_ms);
            assert_eq!(outcome.icon_id, icon_id);
            assert!(player.item_time.legacy_effect_active(effect, now_ms));
            assert!(player.inventory.is_empty());
        }
    }

    #[test]
    fn timed_food_replaces_or_rejects_icons_like_java() {
        let catalog = real_catalog();
        let now_ms = 1_000;
        let mut player = player();
        player.inventory.extend([
            item(4, 663, 1, 73, 0),
            item(5, 664, 1, 73, 0),
            item(6, 880, 1, 73, 0),
            item(7, 881, 1, 73, 0),
            item(8, 899, 1, 73, 0),
        ]);
        for slot in 4..=8 {
            player.inventory_slot_created_at_ms[slot] = u64::try_from(slot).unwrap() * 10;
        }

        let first = use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(663)),
            now_ms,
        )
        .unwrap();
        assert_eq!(first.replaced_icon_id, None);
        assert_eq!(
            player
                .item_time
                .legacy_effect_icon(LegacyItemTimeEffect::Meal),
            Some(6_324)
        );

        let second = use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(664)),
            now_ms + 1,
        )
        .unwrap();
        assert_eq!(second.replaced_icon_id, Some(6_324));
        assert_eq!(second.icon_id, 6_325);

        use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(880)),
            now_ms + 2,
        )
        .unwrap();
        let before = player.clone();
        assert_eq!(
            use_timed_bag_item(
                &catalog,
                &mut player,
                BagItemSelection::Template(ItemTemplateId(881)),
                now_ms + 3,
            ),
            Err(ItemUseError::TimedMealAlreadyActive)
        );
        assert_eq!(player, before);

        let halloween = use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(899)),
            now_ms + 4,
        )
        .unwrap();
        assert_eq!(halloween.remaining_ms, JAVA_MEAL3_DURATION_MS);
        assert_eq!(halloween.icon_id, 8_243);
    }

    #[test]
    fn timed_stat_buffs_follow_the_java_percentages() {
        let catalog = real_catalog();
        let now_ms = 1_000;

        let mut blood = player();
        let base_hp = blood.derived_stats_at(now_ms).max_hp;
        blood.inventory.push(item(4, 382, 1, 73, 0));
        blood.inventory_slot_created_at_ms[4] = 40;
        use_timed_bag_item(&catalog, &mut blood, BagItemSelection::Slot(4), now_ms).unwrap();
        assert_eq!(blood.derived_stats_at(now_ms).max_hp, base_hp * 2);

        let mut super_rage = player();
        let base_attack = super_rage.derived_stats_at(now_ms).attack;
        super_rage.inventory.push(item(4, 1150, 1, 73, 0));
        super_rage.inventory_slot_created_at_ms[4] = 40;
        use_timed_bag_item(&catalog, &mut super_rage, BagItemSelection::Slot(4), now_ms).unwrap();
        assert_eq!(
            super_rage.derived_stats_at(now_ms).attack,
            base_attack * 220 / 100
        );
    }

    #[test]
    fn christmas_and_five_star_boxes_only_deliver_catalog_items() {
        let catalog = real_catalog();
        for (box_id, seed) in [(648, 1), (736, 95)] {
            let mut player = player();
            player.inventory.push(item(4, box_id, 1, 73, 0));
            player.inventory_slot_created_at_ms[4] = 40;
            let event_before = player.event_currency;
            let outcome =
                open_random_reward_box(&catalog, &mut player, BagItemSelection::Slot(4), 900, seed)
                    .unwrap();
            assert!(catalog.items.contains_key(&outcome.rewarded_template_id));
            assert_eq!(player.event_currency, event_before + 1);
            assert!(
                player
                    .inventory
                    .iter()
                    .all(|item| item.template_id != ItemTemplateId(box_id))
            );
        }
    }

    #[test]
    fn equipment_and_porata_item_types_are_selected_correctly() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory.extend([
            item(0, 0, 1, 73, 0),   // Ao (shirt) - type 0
            item(1, 454, 1, 73, 0), // Porata - template 454
            item(2, 921, 1, 73, 0), // Porata 2 - template 921
        ]);
        assert_eq!(
            selected_bag_item_type(&catalog, &player, BagItemSelection::Slot(0)),
            Ok(0)
        );
        assert_eq!(
            selected_bag_item_template_id(&player, BagItemSelection::Slot(1)),
            Ok(ItemTemplateId(454))
        );
        assert_eq!(
            selected_bag_item_template_id(&player, BagItemSelection::Slot(2)),
            Ok(ItemTemplateId(921))
        );
    }

    #[test]
    fn roast_chicken_recovers_full_hp_mp_and_consumes_one() {
        let catalog = real_catalog();
        let mut player = player();
        player.hp = 10;
        player.mp = 5;
        player
            .inventory
            .push(item(0, ROAST_CHICKEN_TEMPLATE_ID, 2, 73, 0));
        let outcome = use_bag_item(&catalog, &mut player, BagItemSelection::Slot(0), 1000).unwrap();
        assert_eq!(outcome.consumed_template_id.0, ROAST_CHICKEN_TEMPLATE_ID);
        assert_eq!(player.hp, player.max_hp);
        assert_eq!(player.mp, player.max_mp);
        assert_eq!(player.inventory[0].quantity, 1);
    }

    #[test]
    fn bean_pack_delivers_30_beans_and_rolls_back_on_full_inventory() {
        let catalog = real_catalog();
        let mut player = player();
        player.inventory.push(item(0, 293, 1, 73, 0));
        let outcome =
            open_bean_pack(&catalog, &mut player, BagItemSelection::Slot(0), 1000).unwrap();
        assert_eq!(outcome.consumed_template_id.0, 293);
        assert_eq!(outcome.bean_template_id.0, 13);
        assert_eq!(outcome.bean_quantity, 30);
        assert_eq!(player.inventory.len(), 1);
        assert_eq!(player.inventory[0].template_id.0, 13);
        assert_eq!(player.inventory[0].quantity, 30);

        let mut full_player = player.clone();
        full_player.inventory_capacity = 2;
        full_player.inventory_slot_created_at_ms.resize(2, 0);
        full_player.inventory.push(item(1, 294, 2, 73, 0));
        let before = full_player.clone();
        let err = open_bean_pack(&catalog, &mut full_player, BagItemSelection::Slot(1), 2000);
        assert_eq!(err, Err(ItemUseError::InventoryFull));
        assert_eq!(
            full_player, before,
            "Must rollback atomically without losing pack"
        );
    }

    #[derive(Clone, Copy)]
    enum ItemTimeAssertion {
        CapsuleDetector,
        DemonTail,
        Mask,
        DiscipleDouble,
        Clover,
    }
}
