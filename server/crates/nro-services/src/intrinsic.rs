use nro_data::{GameCatalog, IntrinsicTemplate};
use nro_domain::{
    FragmentAffix, FragmentQuality, FragmentStat, Gender, IntrinsicState, ItemOption, ItemStack,
    ItemTemplateId, NpcTemplateId, PlayerSnapshot, TechniqueBonuses, TechniqueCore,
    TechniqueFragment,
};
use std::fmt;

pub const INTRINSIC_MENU_NPC_ID: NpcTemplateId = NpcTemplateId(16);
pub const INTRINSIC_MIN_POWER: i64 = 10_000_000_000;
pub const INTRINSIC_VIP_GEM_COST: i64 = 100;

const GOLD_COST_MILLIONS: [i64; 8] = [10, 20, 40, 80, 160, 320, 640, 1_280];

pub const TECHNIQUE_CORE_GOLD_COST: i64 = 50_000_000;
pub const FRAGMENT_REROLL_GOLD_COST: i64 = 10_000_000;
pub const FRAGMENT_REROLL_GEM_COST: i64 = 20;
pub const FRAGMENT_LOCK_GEM_COST: i64 = 25;
pub const FRAGMENT_GOLD_PRICE: i64 = 25_000_000;
pub const FRAGMENT_GEM_PRICE: i64 = 25;
pub const FRAGMENT_ITEM_TEMPLATE_IDS: [ItemTemplateId; 4] = [
    ItemTemplateId(1_763),
    ItemTemplateId(1_764),
    ItemTemplateId(1_765),
    ItemTemplateId(1_766),
];
const FRAGMENT_OPTION_BASE_ID: i16 = 254;
pub const TECHNIQUE_CORES: [TechniqueCore; 8] = [
    TechniqueCore::Destruction,
    TechniqueCore::Light,
    TechniqueCore::Truth,
    TechniqueCore::Rage,
    TechniqueCore::Rebirth,
    TechniqueCore::Enlightenment,
    TechniqueCore::GoldenMoney,
    TechniqueCore::Combo,
];
const ALL_FRAGMENT_STATS: [FragmentStat; 10] = [
    FragmentStat::BaseHpPercent,
    FragmentStat::BaseMpPercent,
    FragmentStat::AttackPercent,
    FragmentStat::CriticalDamagePercent,
    FragmentStat::CriticalChance,
    FragmentStat::HpLeechPercent,
    FragmentStat::MpLeechPercent,
    FragmentStat::DamageReductionPercent,
    FragmentStat::DodgeChance,
    FragmentStat::ReflectDamagePercent,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum FragmentSlot {
    Strength = 0,
    Vitality = 1,
    Guard = 2,
    Insight = 3,
}

impl TryFrom<usize> for FragmentSlot {
    type Error = TechniqueError;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Strength),
            1 => Ok(Self::Vitality),
            2 => Ok(Self::Guard),
            3 => Ok(Self::Insight),
            _ => Err(TechniqueError::InvalidFragment),
        }
    }
}

impl From<FragmentSlot> for usize {
    fn from(value: FragmentSlot) -> Self {
        value as Self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TechniqueError {
    InsufficientPower { required: i64, available: i64 },
    InsufficientGold { required: i64, available: i64 },
    InsufficientGems { required: i64, available: i64 },
    InvalidCore,
    InvalidFragment,
    EmptyAffix,
    EmptyFragment,
    InvalidFragmentItem,
    InventoryFull,
    TooManyLocks,
}

impl fmt::Display for TechniqueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientPower {
                required,
                available,
            } => write!(
                formatter,
                "Ma trận tuyệt kỹ cần {required} sức mạnh, bạn hiện có {available}"
            ),
            Self::InsufficientGold {
                required,
                available,
            } => write!(
                formatter,
                "Ma trận tuyệt kỹ cần {required} vàng, bạn hiện có {available}"
            ),
            Self::InsufficientGems {
                required,
                available,
            } => write!(
                formatter,
                "Ma trận tuyệt kỹ cần {required} ngọc, bạn hiện có {available}"
            ),
            Self::InvalidCore => formatter.write_str("Lõi chiêu thức không hợp lệ"),
            Self::InvalidFragment | Self::InvalidFragmentItem => {
                formatter.write_str("Mảnh ghép không hợp lệ")
            }
            Self::EmptyAffix => formatter.write_str("Không thể khóa dòng chỉ số rỗng"),
            Self::EmptyFragment => formatter.write_str("Vị trí này chưa gắn Mảnh Ghép"),
            Self::InventoryFull => formatter.write_str("Hành trang đã đầy"),
            Self::TooManyLocks => formatter.write_str("Chỉ có thể khóa tối đa 2 dòng chỉ số"),
        }
    }
}

impl std::error::Error for TechniqueError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FragmentRerollOutcome {
    pub slot: FragmentSlot,
    pub mode: FragmentRerollMode,
    pub gold_spent: i64,
    pub gems_spent: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FragmentRerollMode {
    Normal,
    Vip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FragmentEquipOutcome {
    pub slot: FragmentSlot,
    pub replaced_existing: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntrinsicPayment {
    Gold,
    Vip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntrinsicRollOutcome {
    pub intrinsic: IntrinsicState,
    pub gold_spent: i64,
    pub gems_spent: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntrinsicError {
    InsufficientPower { required: i64, available: i64 },
    InsufficientGold { required: i64, available: i64 },
    InsufficientGems { required: i64, available: i64 },
    NoTemplates,
    InvalidTemplate,
}

impl fmt::Display for IntrinsicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientPower {
                required,
                available,
            } => write!(
                formatter,
                "Nội tại cần {required} sức mạnh, bạn hiện có {available}"
            ),
            Self::InsufficientGold {
                required,
                available,
            } => write!(
                formatter,
                "Nội tại cần {required} vàng, bạn hiện có {available}"
            ),
            Self::InsufficientGems {
                required,
                available,
            } => write!(
                formatter,
                "Nội tại cần {required} ngọc, bạn hiện có {available}"
            ),
            Self::NoTemplates => formatter.write_str("Không tìm thấy nội tại phù hợp với nhân vật"),
            Self::InvalidTemplate => formatter.write_str("Phạm vi chỉ số nội tại không hợp lệ"),
        }
    }
}

impl std::error::Error for IntrinsicError {}

#[must_use]
pub fn intrinsic_gold_cost(count_open: u8) -> i64 {
    let index = usize::from(count_open).min(GOLD_COST_MILLIONS.len() - 1);
    GOLD_COST_MILLIONS[index] * 1_000_000
}

#[must_use]
pub fn intrinsic_description(template: &IntrinsicTemplate) -> String {
    template
        .name
        .replace("p0", &template.param_from_1.to_string())
        .replace("p1", &template.param_to_1.to_string())
        .replace("p2", &template.param_from_2.to_string())
        .replace("p3", &template.param_to_2.to_string())
}

#[must_use]
pub fn intrinsic_name(template: &IntrinsicTemplate, intrinsic: IntrinsicState) -> String {
    let mut name = template
        .name
        .replace("p0% đến p1", "p0")
        .replace("p2% đến p3", "p1")
        .replace("p0", &intrinsic.param1.to_string())
        .replace("p1", &intrinsic.param2.to_string());
    if template.id != 0 {
        name.push_str(&format!(
            " [{} đến {}]",
            template.param_from_1, template.param_to_1
        ));
    }
    name
}

#[must_use]
pub fn intrinsic_templates_for_gender(
    catalog: &GameCatalog,
    gender: Gender,
) -> Vec<&IntrinsicTemplate> {
    let gender = match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    };
    let mut templates: Vec<_> = catalog
        .intrinsics
        .values()
        .filter(|template| {
            template.id != 0 && (template.gender == gender || !matches!(template.gender, 0..=2))
        })
        .collect();
    templates.sort_unstable_by_key(|template| template.id);
    templates
}

pub fn reroll_intrinsic(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    payment: IntrinsicPayment,
    seed: u64,
) -> Result<IntrinsicRollOutcome, IntrinsicError> {
    if player.power < INTRINSIC_MIN_POWER {
        return Err(IntrinsicError::InsufficientPower {
            required: INTRINSIC_MIN_POWER,
            available: player.power,
        });
    }

    let templates = intrinsic_templates_for_gender(catalog, player.gender);
    let template = templates
        .get(sample_index(seed, templates.len()).ok_or(IntrinsicError::NoTemplates)?)
        .copied()
        .ok_or(IntrinsicError::NoTemplates)?;
    let template_id = i16::try_from(template.id).map_err(|_| IntrinsicError::InvalidTemplate)?;
    let param1 = sample_i16(
        template.param_from_1,
        template.param_to_1,
        mix_seed(seed, 1),
    )?;
    let param2 = sample_i16(
        template.param_from_2,
        template.param_to_2,
        mix_seed(seed, 2),
    )?;

    let (gold_spent, gems_spent, count_open) = match payment {
        IntrinsicPayment::Gold => {
            let cost = intrinsic_gold_cost(player.intrinsic.count_open);
            if player.gold < cost {
                return Err(IntrinsicError::InsufficientGold {
                    required: cost,
                    available: player.gold,
                });
            }
            player.gold -= cost;
            (
                cost,
                0,
                player.intrinsic.count_open.saturating_add(1).min(7),
            )
        }
        IntrinsicPayment::Vip => {
            if player.gems < INTRINSIC_VIP_GEM_COST {
                return Err(IntrinsicError::InsufficientGems {
                    required: INTRINSIC_VIP_GEM_COST,
                    available: player.gems,
                });
            }
            player.gems -= INTRINSIC_VIP_GEM_COST;
            (0, INTRINSIC_VIP_GEM_COST, 0)
        }
    };

    let technique = player.intrinsic.technique;
    player.intrinsic = IntrinsicState {
        id: template_id,
        param1,
        param2,
        count_open,
        technique,
        ..IntrinsicState::default()
    };
    Ok(IntrinsicRollOutcome {
        intrinsic: player.intrinsic,
        gold_spent,
        gems_spent,
    })
}

#[must_use]
pub const fn technique_core_name(core: TechniqueCore) -> &'static str {
    match core {
        TechniqueCore::None => "Chưa chọn Lõi",
        TechniqueCore::Destruction => "Bản Ngã Chân Cực",
        TechniqueCore::Light => "Ngọc Hồn Mệnh",
        TechniqueCore::Truth => "Lõi Nguyên Thần",
        TechniqueCore::Rage => "Bản Ngã Cuồng Nộ",
        TechniqueCore::Rebirth => "Lõi Sinh Tồn",
        TechniqueCore::Enlightenment => "Lõi Khai Sáng",
        TechniqueCore::GoldenMoney => "Ngọc Kim Tiền",
        TechniqueCore::Combo => "Lõi Liên Hoàn",
    }
}

#[must_use]
pub const fn technique_core_description(core: TechniqueCore) -> &'static str {
    match core {
        TechniqueCore::None => "Chưa kích hoạt Lõi Chiêu Thức",
        TechniqueCore::Destruction => "+150% sát thương Tự Phát Nổ",
        TechniqueCore::Light => "+150% sát thương Masenko và Makankosappo",
        TechniqueCore::Truth => "+150% sát thương Kamejoko",
        TechniqueCore::Rage => "Chắc chắn chí mạng khi HP còn từ 30% trở xuống",
        TechniqueCore::Rebirth => "+50% hồi phục, -50% hồi chiêu kỹ năng hồi phục",
        TechniqueCore::Enlightenment => "+50% sức mạnh và tiềm năng nhận từ quái",
        TechniqueCore::GoldenMoney => "+50% vàng nhặt từ vật phẩm rơi",
        TechniqueCore::Combo => "+150% sát thương Liên Hoàn",
    }
}

#[must_use]
pub const fn technique_core_icon(core: TechniqueCore) -> i16 {
    match core {
        TechniqueCore::None | TechniqueCore::Enlightenment => 5_223,
        TechniqueCore::Destruction | TechniqueCore::GoldenMoney => 5_222,
        TechniqueCore::Light
        | TechniqueCore::Truth
        | TechniqueCore::Rage
        | TechniqueCore::Combo => 569,
        TechniqueCore::Rebirth => 716,
    }
}

#[must_use]
pub const fn fragment_slot_name(slot: FragmentSlot) -> &'static str {
    match slot {
        FragmentSlot::Strength => "Mảnh Thần Khí",
        FragmentSlot::Vitality => "Mảnh Vô Cực",
        FragmentSlot::Guard => "Mảnh Hủy Diệt",
        FragmentSlot::Insight => "Mảnh Sáng Tạo",
    }
}

#[must_use]
pub const fn fragment_slot_icon(slot: FragmentSlot) -> i16 {
    match slot {
        FragmentSlot::Strength => 569,
        FragmentSlot::Vitality => 5_223,
        FragmentSlot::Guard => 5_222,
        FragmentSlot::Insight => 716,
    }
}

#[must_use]
pub const fn fragment_quality_name(quality: FragmentQuality) -> &'static str {
    match quality {
        FragmentQuality::White => "Trắng",
        FragmentQuality::Green => "Xanh lá",
        FragmentQuality::Blue => "Xanh dương",
        FragmentQuality::Purple => "Tím",
        FragmentQuality::Orange => "Cam",
        FragmentQuality::Red => "Đỏ",
    }
}

#[must_use]
pub const fn fragment_stat_name(stat: FragmentStat) -> &'static str {
    match stat {
        FragmentStat::Empty => "Chưa có dòng",
        FragmentStat::BaseHpPercent => "HP gốc",
        FragmentStat::BaseMpPercent => "KI gốc",
        FragmentStat::AttackPercent => "Sức đánh",
        FragmentStat::CriticalDamagePercent => "Sát thương chí mạng",
        FragmentStat::CriticalChance => "Tỉ lệ chí mạng",
        FragmentStat::HpLeechPercent => "Hút HP khi đánh",
        FragmentStat::MpLeechPercent => "Hút KI khi đánh",
        FragmentStat::DamageReductionPercent => "Giảm sát thương nhận",
        FragmentStat::DodgeChance => "Né đòn",
        FragmentStat::ReflectDamagePercent => "Phản sát thương PvP",
    }
}

#[must_use]
pub fn technique_bonuses_description(bonuses: TechniqueBonuses) -> String {
    let lines = [
        (FragmentStat::BaseHpPercent, bonuses.base_hp_percent),
        (FragmentStat::BaseMpPercent, bonuses.base_mp_percent),
        (FragmentStat::AttackPercent, bonuses.attack_percent),
        (
            FragmentStat::CriticalDamagePercent,
            bonuses.critical_damage_percent,
        ),
        (FragmentStat::CriticalChance, bonuses.critical_chance),
        (FragmentStat::HpLeechPercent, bonuses.hp_leech_percent),
        (FragmentStat::MpLeechPercent, bonuses.mp_leech_percent),
        (
            FragmentStat::DamageReductionPercent,
            bonuses.damage_reduction_percent,
        ),
        (FragmentStat::DodgeChance, bonuses.dodge_chance),
        (
            FragmentStat::ReflectDamagePercent,
            bonuses.reflect_damage_percent,
        ),
    ]
    .into_iter()
    .filter(|(_, value)| *value > 0)
    .map(|(stat, value)| {
        format!(
            "+{}% {}",
            format_fragment_percent(value),
            fragment_stat_name(stat)
        )
    })
    .collect::<Vec<_>>();

    if lines.is_empty() {
        "Tổng chỉ số 4 mảnh:\nChưa có chỉ số".to_owned()
    } else {
        format!("Tổng chỉ số 4 mảnh:\n{}", lines.join("\n"))
    }
}

#[must_use]
pub fn fragment_slot_for_template(template_id: ItemTemplateId) -> Option<FragmentSlot> {
    FRAGMENT_ITEM_TEMPLATE_IDS
        .iter()
        .position(|candidate| *candidate == template_id)
        .and_then(|index| FragmentSlot::try_from(index).ok())
}

#[must_use]
pub const fn fragment_template_id(slot: FragmentSlot) -> ItemTemplateId {
    FRAGMENT_ITEM_TEMPLATE_IDS[slot as usize]
}

pub fn roll_fragment_item_options(
    template_id: ItemTemplateId,
    seed: u64,
) -> Result<Vec<ItemOption>, TechniqueError> {
    let slot =
        fragment_slot_for_template(template_id).ok_or(TechniqueError::InvalidFragmentItem)?;
    Ok(fragment_item_options(roll_fragment(slot, seed)))
}

pub fn equip_fragment_item(
    player: &mut PlayerSnapshot,
    inventory_slot: usize,
    now_ms: u64,
) -> Result<FragmentEquipOutcome, TechniqueError> {
    ensure_technique_power(player)?;
    let mut next = player.clone();
    let item_index = next
        .inventory
        .iter()
        .position(|item| usize::from(item.slot) == inventory_slot)
        .ok_or(TechniqueError::InvalidFragmentItem)?;
    let selected = next.inventory[item_index].clone();
    let slot = fragment_slot_for_template(selected.template_id)
        .ok_or(TechniqueError::InvalidFragmentItem)?;
    let fragment = fragment_from_item_options(&selected.options)?;
    let old = next.intrinsic.technique.fragments[usize::from(slot)];
    let replaced_existing = fragment_is_rolled(old);
    if replaced_existing {
        next.inventory[item_index] = ItemStack {
            slot: selected.slot,
            template_id: fragment_template_id(slot),
            quantity: 1,
            options: fragment_item_options(old),
            created_at_ms: now_ms,
        };
        if let Some(created_at) = next.inventory_slot_created_at_ms.get_mut(inventory_slot) {
            *created_at = now_ms;
        }
    } else {
        next.inventory.remove(item_index);
        compact_fragment_inventory(&mut next)?;
    }
    next.intrinsic.technique.fragments[usize::from(slot)] = fragment;
    next.refresh_derived_vitals();
    next.validate()
        .map_err(|_| TechniqueError::InvalidFragmentItem)?;
    *player = next;
    Ok(FragmentEquipOutcome {
        slot,
        replaced_existing,
    })
}

pub fn unequip_fragment_item(
    player: &mut PlayerSnapshot,
    slot: FragmentSlot,
    now_ms: u64,
) -> Result<ItemTemplateId, TechniqueError> {
    ensure_technique_power(player)?;
    let fragment = player.intrinsic.technique.fragments[usize::from(slot)];
    if !fragment_is_rolled(fragment) {
        return Err(TechniqueError::EmptyFragment);
    }
    if player.inventory_slot_created_at_ms.len() != player.inventory_capacity {
        return Err(TechniqueError::InvalidFragmentItem);
    }
    let target = (0..player.inventory_capacity)
        .find(|candidate| {
            !player
                .inventory
                .iter()
                .any(|item| usize::from(item.slot) == *candidate)
        })
        .ok_or(TechniqueError::InventoryFull)?;
    let template_id = fragment_template_id(slot);
    let mut next = player.clone();
    next.inventory.push(ItemStack {
        slot: u16::try_from(target).map_err(|_| TechniqueError::InventoryFull)?,
        template_id,
        quantity: 1,
        options: fragment_item_options(fragment),
        created_at_ms: now_ms,
    });
    next.inventory.sort_unstable_by_key(|item| item.slot);
    next.inventory_slot_created_at_ms[target] = now_ms;
    next.intrinsic.technique.fragments[usize::from(slot)] = TechniqueFragment::default();
    next.refresh_derived_vitals();
    next.validate()
        .map_err(|_| TechniqueError::InvalidFragmentItem)?;
    *player = next;
    Ok(template_id)
}

fn fragment_item_options(fragment: TechniqueFragment) -> Vec<ItemOption> {
    let mut options = fragment
        .affixes
        .iter()
        .filter(|affix| !matches!(affix.stat, FragmentStat::Empty))
        .map(|affix| ItemOption {
            option_id: FRAGMENT_OPTION_BASE_ID + affix.stat as i16,
            param: i32::from(affix.value),
        })
        .collect::<Vec<_>>();
    let lock_mask = fragment
        .affixes
        .iter()
        .enumerate()
        .fold(0_i32, |mask, (index, affix)| {
            if affix.locked {
                mask | (1_i32 << index)
            } else {
                mask
            }
        });
    options.push(ItemOption {
        option_id: 73,
        param: i32::from(fragment.reroll_count) | (lock_mask << 16),
    });
    options
}

fn fragment_from_item_options(options: &[ItemOption]) -> Result<TechniqueFragment, TechniqueError> {
    let metadata = options
        .iter()
        .find(|option| option.option_id == 73)
        .map_or(0, |option| option.param.max(0));
    let reroll_count = u16::try_from(metadata & 0xFFFF).unwrap_or(u16::MAX);
    let lock_mask = (metadata >> 16) & 0b111;
    let mut affixes = [FragmentAffix::default(); 3];
    let mut count = 0;
    for option in options.iter().filter(|option| {
        (FRAGMENT_OPTION_BASE_ID + 1..=FRAGMENT_OPTION_BASE_ID + 10).contains(&option.option_id)
    }) {
        if count >= affixes.len() {
            return Err(TechniqueError::InvalidFragmentItem);
        }
        let stat = FragmentStat::try_from(
            u8::try_from(option.option_id - FRAGMENT_OPTION_BASE_ID)
                .map_err(|_| TechniqueError::InvalidFragmentItem)?,
        )
        .map_err(|_| TechniqueError::InvalidFragmentItem)?;
        let value = i16::try_from(option.param)
            .ok()
            .filter(|value| (1..=30).contains(value))
            .ok_or(TechniqueError::InvalidFragmentItem)?;
        if affixes[..count].iter().any(|affix| affix.stat == stat) {
            return Err(TechniqueError::InvalidFragmentItem);
        }
        affixes[count] = FragmentAffix {
            stat,
            value,
            quality: fragment_quality_for_value(value),
            locked: lock_mask & (1 << count) != 0,
        };
        count += 1;
    }
    if count != affixes.len() {
        return Err(TechniqueError::InvalidFragmentItem);
    }
    Ok(TechniqueFragment {
        reroll_count,
        affixes,
    })
}

fn fragment_is_rolled(fragment: TechniqueFragment) -> bool {
    fragment
        .affixes
        .iter()
        .all(|affix| !matches!(affix.stat, FragmentStat::Empty))
}

fn compact_fragment_inventory(player: &mut PlayerSnapshot) -> Result<(), TechniqueError> {
    if player.inventory_slot_created_at_ms.len() != player.inventory_capacity {
        return Err(TechniqueError::InvalidFragmentItem);
    }
    player.inventory.sort_unstable_by_key(|item| item.slot);
    player.inventory_slot_created_at_ms.fill(0);
    for (index, item) in player.inventory.iter_mut().enumerate() {
        item.slot = u16::try_from(index).map_err(|_| TechniqueError::InvalidFragmentItem)?;
        player.inventory_slot_created_at_ms[index] = item.created_at_ms;
    }
    Ok(())
}

#[must_use]
pub fn format_fragment_percent(value_tenths: i16) -> String {
    let value = value_tenths.max(0);
    if value % 10 == 0 {
        (value / 10).to_string()
    } else {
        format!("{}.{}", value / 10, value % 10)
    }
}

#[must_use]
pub fn fragment_affix_description(affix: FragmentAffix) -> String {
    if matches!(affix.stat, FragmentStat::Empty) {
        return "Chưa tẩy luyện".to_owned();
    }
    let lock = if affix.locked { " [Đã khóa]" } else { "" };
    format!(
        "[{}] +{}% {}{}",
        fragment_quality_name(affix.quality),
        format_fragment_percent(affix.value),
        fragment_stat_name(affix.stat),
        lock
    )
}

pub fn migrate_legacy_intrinsic(player: &mut PlayerSnapshot) -> bool {
    if !matches!(player.intrinsic.technique.core, TechniqueCore::None) {
        return false;
    }
    let core = match player.intrinsic.id {
        19 => TechniqueCore::Destruction,
        9 => TechniqueCore::Light,
        2 => TechniqueCore::Truth,
        8 | 16 => TechniqueCore::Rage,
        3 | 10 => TechniqueCore::Rebirth,
        13 => TechniqueCore::Combo,
        _ => TechniqueCore::None,
    };
    if matches!(core, TechniqueCore::None) {
        return false;
    }
    player.intrinsic.technique.core = core;
    true
}

pub fn select_technique_core(
    player: &mut PlayerSnapshot,
    core: TechniqueCore,
) -> Result<i64, TechniqueError> {
    ensure_technique_power(player)?;
    if matches!(core, TechniqueCore::None) {
        return Err(TechniqueError::InvalidCore);
    }
    if player.intrinsic.technique.core == core {
        return Ok(0);
    }
    if player.gold < TECHNIQUE_CORE_GOLD_COST {
        return Err(TechniqueError::InsufficientGold {
            required: TECHNIQUE_CORE_GOLD_COST,
            available: player.gold,
        });
    }
    player.gold -= TECHNIQUE_CORE_GOLD_COST;
    player.intrinsic.technique.core = core;
    Ok(TECHNIQUE_CORE_GOLD_COST)
}

pub fn toggle_fragment_lock(
    player: &mut PlayerSnapshot,
    slot: FragmentSlot,
    affix_index: usize,
) -> Result<bool, TechniqueError> {
    ensure_technique_power(player)?;
    let fragment = &mut player.intrinsic.technique.fragments[usize::from(slot)];
    let current = fragment
        .affixes
        .get(affix_index)
        .copied()
        .ok_or(TechniqueError::InvalidFragment)?;
    if matches!(current.stat, FragmentStat::Empty) {
        return Err(TechniqueError::EmptyAffix);
    }
    if !current.locked && fragment.affixes.iter().filter(|affix| affix.locked).count() >= 2 {
        return Err(TechniqueError::TooManyLocks);
    }
    fragment.affixes[affix_index].locked = !current.locked;
    Ok(fragment.affixes[affix_index].locked)
}

pub fn reroll_technique_fragment(
    player: &mut PlayerSnapshot,
    slot: FragmentSlot,
    mode: FragmentRerollMode,
    seed: u64,
) -> Result<FragmentRerollOutcome, TechniqueError> {
    ensure_technique_power(player)?;
    let fragment = player.intrinsic.technique.fragments[usize::from(slot)];
    if fragment
        .affixes
        .iter()
        .all(|affix| matches!(affix.stat, FragmentStat::Empty))
    {
        return Err(TechniqueError::EmptyFragment);
    }
    let locked_count = fragment.affixes.iter().filter(|affix| affix.locked).count();
    if locked_count > 2 {
        return Err(TechniqueError::TooManyLocks);
    }
    let (gold, gems) = match mode {
        FragmentRerollMode::Normal => (0, FRAGMENT_REROLL_GEM_COST),
        FragmentRerollMode::Vip => (
            FRAGMENT_REROLL_GOLD_COST,
            FRAGMENT_REROLL_GEM_COST.saturating_add(
                i64::try_from(locked_count)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(FRAGMENT_LOCK_GEM_COST),
            ),
        ),
    };
    if player.gold < gold {
        return Err(TechniqueError::InsufficientGold {
            required: gold,
            available: player.gold,
        });
    }
    if player.gems < gems {
        return Err(TechniqueError::InsufficientGems {
            required: gems,
            available: player.gems,
        });
    }

    let mut next = fragment;
    let keep_locks = matches!(mode, FragmentRerollMode::Vip);
    let mut used_stats = if keep_locks {
        next.affixes
            .iter()
            .filter(|affix| affix.locked)
            .map(|affix| affix.stat)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    for index in 0..next.affixes.len() {
        if keep_locks && next.affixes[index].locked {
            continue;
        }
        let pool = fragment_stat_pool(slot);
        let available = pool
            .iter()
            .copied()
            .filter(|stat| !used_stats.contains(stat))
            .collect::<Vec<_>>();
        let stat = roll_fragment_stat(&available, mix_seed(seed, index as u64 + 1))
            .ok_or(TechniqueError::InvalidFragment)?;
        let affix = roll_fragment_affix(stat, mix_seed(seed, index as u64 + 10));
        used_stats.push(stat);
        next.affixes[index] = affix;
    }
    next.reroll_count = next.reroll_count.saturating_add(1);

    player.gold -= gold;
    player.gems -= gems;
    player.intrinsic.technique.fragments[usize::from(slot)] = next;
    Ok(FragmentRerollOutcome {
        slot,
        mode,
        gold_spent: gold,
        gems_spent: gems,
    })
}

fn ensure_technique_power(player: &PlayerSnapshot) -> Result<(), TechniqueError> {
    if player.power < INTRINSIC_MIN_POWER {
        Err(TechniqueError::InsufficientPower {
            required: INTRINSIC_MIN_POWER,
            available: player.power,
        })
    } else {
        Ok(())
    }
}

fn fragment_stat_pool(_slot: FragmentSlot) -> &'static [FragmentStat] {
    &ALL_FRAGMENT_STATS
}

fn roll_fragment(slot: FragmentSlot, seed: u64) -> TechniqueFragment {
    let mut fragment = TechniqueFragment::default();
    let mut used_stats = Vec::with_capacity(fragment.affixes.len());
    for index in 0..fragment.affixes.len() {
        let available = fragment_stat_pool(slot)
            .iter()
            .copied()
            .filter(|stat| !used_stats.contains(stat))
            .collect::<Vec<_>>();
        let stat = roll_fragment_stat(&available, mix_seed(seed, index as u64 + 1))
            .unwrap_or(FragmentStat::BaseHpPercent);
        used_stats.push(stat);
        fragment.affixes[index] = roll_fragment_affix(stat, mix_seed(seed, index as u64 + 10));
    }
    fragment
}

fn roll_fragment_affix(stat: FragmentStat, seed: u64) -> FragmentAffix {
    let value = roll_fragment_value(seed);
    FragmentAffix {
        stat,
        value,
        quality: fragment_quality_for_value(value),
        locked: false,
    }
}

fn roll_fragment_stat(available: &[FragmentStat], seed: u64) -> Option<FragmentStat> {
    let total_weight = available
        .iter()
        .map(|stat| fragment_stat_weight(*stat))
        .sum::<u64>();
    if total_weight == 0 {
        return None;
    }
    let mut roll = splitmix64(seed) % total_weight;
    available.iter().copied().find(|stat| {
        let weight = fragment_stat_weight(*stat);
        if roll < weight {
            true
        } else {
            roll -= weight;
            false
        }
    })
}

const fn fragment_stat_weight(stat: FragmentStat) -> u64 {
    if matches!(
        stat,
        FragmentStat::BaseHpPercent | FragmentStat::BaseMpPercent | FragmentStat::AttackPercent
    ) {
        1
    } else {
        4
    }
}

fn roll_fragment_value(seed: u64) -> i16 {
    if splitmix64(seed).is_multiple_of(10_000) {
        30
    } else {
        1 + i16::try_from(splitmix64(mix_seed(seed, 90)) % 29).unwrap_or_default()
    }
}

const fn fragment_quality_for_value(value: i16) -> FragmentQuality {
    match value {
        ..=6 => FragmentQuality::White,
        7..=12 => FragmentQuality::Green,
        13..=18 => FragmentQuality::Blue,
        19..=23 => FragmentQuality::Purple,
        24..=28 => FragmentQuality::Orange,
        _ => FragmentQuality::Red,
    }
}

fn sample_index(seed: u64, length: usize) -> Option<usize> {
    let length = u64::try_from(length).ok()?;
    (length != 0).then(|| usize::try_from(splitmix64(seed) % length).unwrap_or_default())
}

fn sample_i16(from: i32, to: i32, seed: u64) -> Result<i16, IntrinsicError> {
    let width = to
        .checked_sub(from)
        .and_then(|value| value.checked_add(1))
        .filter(|value| *value > 0)
        .ok_or(IntrinsicError::InvalidTemplate)?;
    let offset = i32::try_from(splitmix64(seed) % u64::try_from(width).unwrap_or(1))
        .map_err(|_| IntrinsicError::InvalidTemplate)?;
    i16::try_from(from + offset).map_err(|_| IntrinsicError::InvalidTemplate)
}

const fn mix_seed(seed: u64, stream: u64) -> u64 {
    seed ^ stream.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

const fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::AccountId;
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::path::PathBuf;

    fn catalog() -> GameCatalog {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&data).unwrap()
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(700),
                name: "intrinsic".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(700)).unwrap().unwrap()
    }

    #[test]
    fn available_intrinsics_include_class_and_shared_templates() {
        let catalog = catalog();
        let ids = intrinsic_templates_for_gender(&catalog, Gender::Earth)
            .into_iter()
            .map(|template| template.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, vec![1, 2, 3, 4, 5, 6, 7, 23, 24, 25]);
    }

    #[test]
    fn gold_and_vip_rolls_match_java_cost_progression() {
        let catalog = catalog();
        let mut player = player();
        player.power = INTRINSIC_MIN_POWER;
        player.gold = 30_000_000;
        player.gems = 100;

        let first = reroll_intrinsic(&catalog, &mut player, IntrinsicPayment::Gold, 1).unwrap();
        assert_eq!(first.gold_spent, 10_000_000);
        assert_eq!(player.gold, 20_000_000);
        assert_eq!(player.intrinsic.count_open, 1);
        assert!(matches!(player.intrinsic.id, 1..=7 | 23..=25));

        let second = reroll_intrinsic(&catalog, &mut player, IntrinsicPayment::Vip, 2).unwrap();
        assert_eq!(second.gems_spent, 100);
        assert_eq!(player.gems, 0);
        assert_eq!(player.intrinsic.count_open, 0);
    }

    #[test]
    fn failed_roll_does_not_debit_currency() {
        let catalog = catalog();
        let mut player = player();
        player.power = INTRINSIC_MIN_POWER;
        player.gold = 9_999_999;
        let before = player.intrinsic;

        assert!(matches!(
            reroll_intrinsic(&catalog, &mut player, IntrinsicPayment::Gold, 3),
            Err(IntrinsicError::InsufficientGold { .. })
        ));
        assert_eq!(player.gold, 9_999_999);
        assert_eq!(player.intrinsic, before);
    }

    #[test]
    fn legacy_roll_preserves_the_replacement_technique_state() {
        let catalog = catalog();
        let mut player = player();
        player.power = INTRINSIC_MIN_POWER;
        player.gold = 10_000_000;
        player.intrinsic.technique.core = TechniqueCore::Truth;
        player.intrinsic.technique.fragments[0].affixes[0] = FragmentAffix {
            stat: FragmentStat::AttackPercent,
            value: 9,
            quality: FragmentQuality::Purple,
            locked: true,
        };
        let technique = player.intrinsic.technique;

        reroll_intrinsic(&catalog, &mut player, IntrinsicPayment::Gold, 4).unwrap();

        assert_eq!(player.intrinsic.technique, technique);
    }

    #[test]
    fn combo_technique_core_metadata_and_legacy_migration() {
        assert_eq!(technique_core_name(TechniqueCore::Combo), "Lõi Liên Hoàn");
        assert_eq!(
            technique_core_description(TechniqueCore::Combo),
            "+150% sát thương Liên Hoàn"
        );
        assert_eq!(technique_core_icon(TechniqueCore::Combo), 569);
        assert!(TECHNIQUE_CORES.contains(&TechniqueCore::Combo));

        let mut player = player();
        player.intrinsic.id = 13;
        player.intrinsic.technique.core = TechniqueCore::None;
        assert!(migrate_legacy_intrinsic(&mut player));
        assert_eq!(player.intrinsic.technique.core, TechniqueCore::Combo);
    }

    #[test]
    fn core_selection_charges_once_and_keeps_fragments() {
        let mut player = player();
        player.power = INTRINSIC_MIN_POWER;
        player.gold = TECHNIQUE_CORE_GOLD_COST * 2;
        player.intrinsic.id = 24;
        player.intrinsic.param1 = 15;
        player.intrinsic.technique.fragments[1].affixes[0] = FragmentAffix {
            stat: FragmentStat::BaseHpPercent,
            value: 6,
            quality: FragmentQuality::Blue,
            locked: false,
        };
        let fragments = player.intrinsic.technique.fragments;

        assert_eq!(
            select_technique_core(&mut player, TechniqueCore::Rage).unwrap(),
            TECHNIQUE_CORE_GOLD_COST
        );
        assert_eq!(player.gold, TECHNIQUE_CORE_GOLD_COST);
        assert_eq!(player.intrinsic.technique.core, TechniqueCore::Rage);
        assert_eq!(player.intrinsic.technique.fragments, fragments);
        assert_eq!((player.intrinsic.id, player.intrinsic.param1), (24, 15));

        assert_eq!(
            select_technique_core(&mut player, TechniqueCore::Rage).unwrap(),
            0
        );
        assert_eq!(player.gold, TECHNIQUE_CORE_GOLD_COST);
    }

    #[test]
    fn all_four_fragments_share_every_stat_and_roll_from_point_one_to_three_percent() {
        for (slot, expected_name) in [
            (FragmentSlot::Strength, "Mảnh Thần Khí"),
            (FragmentSlot::Vitality, "Mảnh Vô Cực"),
            (FragmentSlot::Guard, "Mảnh Hủy Diệt"),
            (FragmentSlot::Insight, "Mảnh Sáng Tạo"),
        ] {
            assert_eq!(fragment_slot_name(slot), expected_name);
            assert_eq!(fragment_stat_pool(slot), ALL_FRAGMENT_STATS.as_slice());
        }

        for seed in 0..10_000 {
            let affix = roll_fragment_affix(FragmentStat::BaseHpPercent, seed);
            assert!((1..=30).contains(&affix.value));
            assert_eq!(affix.quality, fragment_quality_for_value(affix.value));
        }
    }

    #[test]
    fn total_description_sums_stats_from_all_four_cores() {
        let mut intrinsic = IntrinsicState::default();
        intrinsic.technique.fragments[0].affixes = [
            FragmentAffix {
                stat: FragmentStat::BaseHpPercent,
                value: 2,
                ..FragmentAffix::default()
            },
            FragmentAffix {
                stat: FragmentStat::BaseMpPercent,
                value: 2,
                ..FragmentAffix::default()
            },
            FragmentAffix {
                stat: FragmentStat::HpLeechPercent,
                value: 3,
                ..FragmentAffix::default()
            },
        ];
        intrinsic.technique.fragments[1].affixes[0] = FragmentAffix {
            stat: FragmentStat::BaseHpPercent,
            value: 2,
            ..FragmentAffix::default()
        };
        intrinsic.technique.fragments[2].affixes[0] = FragmentAffix {
            stat: FragmentStat::BaseMpPercent,
            value: 3,
            ..FragmentAffix::default()
        };

        assert_eq!(
            technique_bonuses_description(intrinsic.technique_bonuses()),
            "Tổng chỉ số 4 mảnh:\n+0.4% HP gốc\n+0.5% KI gốc\n+0.3% Hút HP khi đánh"
        );
    }

    #[test]
    fn locked_fragment_affixes_survive_rerolls_and_failed_payment_is_atomic() {
        let mut player = player();
        player.power = INTRINSIC_MIN_POWER;
        player.gold = FRAGMENT_REROLL_GOLD_COST * 3;
        player.potential = 0;
        player.gems = 500;
        player.intrinsic.technique.fragments[0] = roll_fragment(FragmentSlot::Strength, 1);

        toggle_fragment_lock(&mut player, FragmentSlot::Strength, 0).unwrap();
        let locked = player.intrinsic.technique.fragments[0].affixes[0];
        let before_gold = player.gold;
        let before_potential = player.potential;
        let before_gems = player.gems;

        let outcome = reroll_technique_fragment(
            &mut player,
            FragmentSlot::Strength,
            FragmentRerollMode::Vip,
            20,
        )
        .unwrap();
        let fragment = player.intrinsic.technique.fragments[0];
        assert_eq!(fragment.affixes[0], locked);
        assert_eq!(fragment.reroll_count, 1);
        assert_eq!(
            outcome.gems_spent,
            FRAGMENT_REROLL_GEM_COST + FRAGMENT_LOCK_GEM_COST
        );
        assert_eq!(player.gold, before_gold - FRAGMENT_REROLL_GOLD_COST);
        assert_eq!(player.potential, before_potential);
        assert_eq!(
            player.gems,
            before_gems - FRAGMENT_REROLL_GEM_COST - FRAGMENT_LOCK_GEM_COST
        );
        assert!(fragment.affixes.iter().all(|affix| affix.value >= 1));
        assert_ne!(fragment.affixes[0].stat, fragment.affixes[1].stat);
        assert_ne!(fragment.affixes[0].stat, fragment.affixes[2].stat);
        assert_ne!(fragment.affixes[1].stat, fragment.affixes[2].stat);

        toggle_fragment_lock(&mut player, FragmentSlot::Strength, 1).unwrap();
        player.gems = FRAGMENT_REROLL_GEM_COST + FRAGMENT_LOCK_GEM_COST * 2 - 1;
        let before = player.clone();
        assert!(matches!(
            reroll_technique_fragment(
                &mut player,
                FragmentSlot::Strength,
                FragmentRerollMode::Vip,
                30
            ),
            Err(TechniqueError::InsufficientGems { .. })
        ));
        assert_eq!(player, before);
    }
}
