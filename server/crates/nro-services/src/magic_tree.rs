use nro_data::GameCatalog;
use nro_domain::{
    Gender, InventoryItem, ItemOption, ItemStack, ItemTemplateId, MagicTreeState, NpcTemplateId,
    PlayerSnapshot, SENZU_BEAN_11_TEMPLATE_ID, SENZU_BEAN_11_TREE_ICON_ID,
};
use nro_protocol::{Message, MessageWriter, ProtocolError};
use std::{fmt, fmt::Write as _};

pub const MAGIC_TREE_NPC_ID: NpcTemplateId = NpcTemplateId(4);

const MAGIC_TREE_STACK_LIMIT: i64 = nro_domain::DEFAULT_ITEM_STACK_LIMIT;
const PEA_TEMPLATES: [i16; 11] = [
    13,
    60,
    61,
    62,
    63,
    64,
    65,
    352,
    523,
    595,
    SENZU_BEAN_11_TEMPLATE_ID.0,
];
const PEA_PARAMS: [i32; 11] = [100, 500, 2, 4, 8, 16, 32, 64, 128, 256, 1_000];
const UPGRADE_SCHEDULE: [(u16, u16, u16, i64); 11] = [
    (0, 0, 10, 5),
    (0, 1, 40, 10),
    (0, 16, 40, 100),
    (6, 22, 0, 1),
    (13, 21, 0, 10),
    (27, 18, 0, 20),
    (55, 13, 0, 50),
    (69, 10, 0, 100),
    (104, 4, 0, 300),
    (104, 4, 0, 300),
    (0, 0, 0, 0),
];
const TREE_ICONS: [[i16; 11]; 3] = [
    [
        84,
        85,
        86,
        87,
        88,
        89,
        90,
        90,
        90,
        90,
        SENZU_BEAN_11_TREE_ICON_ID,
    ],
    [
        371,
        372,
        373,
        374,
        375,
        376,
        377,
        377,
        377,
        377,
        SENZU_BEAN_11_TREE_ICON_ID,
    ],
    [
        378,
        379,
        380,
        381,
        382,
        383,
        384,
        384,
        384,
        384,
        SENZU_BEAN_11_TREE_ICON_ID,
    ],
];
const TREE_POSITIONS: [(i16, i16); 3] = [(348, 336), (372, 336), (348, 336)];
const PEA_POSITIONS: [&[(i8, i8)]; 11] = [
    &[(19, 22), (-1, 16), (3, 10), (19, 8), (9, 0)],
    &[
        (-1, 27),
        (22, 35),
        (15, 24),
        (0, 17),
        (-1, 7),
        (26, 5),
        (5, 0),
    ],
    &[
        (25, 41),
        (-1, 40),
        (25, 34),
        (3, 32),
        (25, 23),
        (10, 19),
        (2, 12),
        (17, 10),
        (4, 5),
    ],
    &[
        (3, 44),
        (21, 49),
        (25, 39),
        (4, 30),
        (29, 25),
        (0, 18),
        (21, 15),
        (14, 39),
        (18, 25),
        (4, 7),
        (15, 0),
    ],
    &[
        (21, 58),
        (0, 56),
        (18, 48),
        (10, 0),
        (25, 38),
        (0, 26),
        (14, 28),
        (25, 16),
        (1, 14),
        (22, 7),
        (10, 14),
        (28, 23),
        (15, 16),
    ],
    &[
        (25, 63),
        (0, 66),
        (21, 52),
        (3, 55),
        (14, 60),
        (3, 45),
        (22, 43),
        (10, 35),
        (22, 28),
        (3, 28),
        (18, 17),
        (3, 14),
        (17, 6),
        (11, 22),
        (6, 1),
    ],
    &[
        (32, 86),
        (5, 77),
        (25, 77),
        (8, 89),
        (29, 68),
        (4, 63),
        (18, 61),
        (33, 53),
        (8, 48),
        (26, 39),
        (11, 36),
        (33, 23),
        (18, 25),
        (4, 20),
        (26, 12),
        (12, 7),
        (19, 0),
    ],
    &[
        (32, 86),
        (5, 77),
        (25, 77),
        (8, 89),
        (29, 68),
        (4, 63),
        (18, 61),
        (33, 53),
        (8, 48),
        (26, 39),
        (11, 36),
        (33, 23),
        (18, 25),
        (4, 20),
        (26, 12),
        (12, 7),
        (19, 0),
        (19, 0),
        (19, 0),
    ],
    &[
        (32, 86),
        (5, 77),
        (25, 77),
        (8, 89),
        (29, 68),
        (4, 63),
        (18, 61),
        (33, 53),
        (8, 48),
        (26, 39),
        (11, 36),
        (33, 23),
        (18, 25),
        (4, 20),
        (26, 12),
        (12, 7),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
    ],
    &[
        (32, 86),
        (5, 77),
        (25, 77),
        (8, 89),
        (29, 68),
        (4, 63),
        (18, 61),
        (33, 53),
        (8, 48),
        (26, 39),
        (11, 36),
        (33, 23),
        (18, 25),
        (4, 20),
        (26, 12),
        (12, 7),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
        (19, 0),
    ],
    &[
        (16, 3),
        (8, 10),
        (25, 10),
        (3, 19),
        (16, 19),
        (30, 20),
        (7, 29),
        (21, 29),
        (32, 35),
        (2, 39),
        (15, 39),
        (27, 45),
        (5, 49),
        (18, 51),
        (31, 55),
        (8, 60),
        (22, 63),
        (2, 69),
        (15, 72),
        (29, 73),
        (6, 81),
        (20, 82),
        (32, 85),
        (12, 90),
        (25, 91),
    ],
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MagicTreeMenu {
    NonUpgradeLeftPea,
    NonUpgradeFullPea,
    Upgrade,
    ConfirmUpgrade,
    ConfirmCancelUpgrade,
}

impl MagicTreeMenu {
    #[must_use]
    pub const fn java_context(self) -> i32 {
        match self {
            Self::NonUpgradeLeftPea => 501,
            Self::NonUpgradeFullPea => 502,
            Self::ConfirmUpgrade => 503,
            Self::Upgrade => 504,
            Self::ConfirmCancelUpgrade => 505,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MagicTreeHarvestOutcome {
    pub delivered: i32,
    pub remaining: i32,
    pub bag_changed: bool,
    pub box_changed: bool,
    pub template_id: ItemTemplateId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MagicTreeError {
    InvalidLevel,
    AlreadyUpgrading,
    NotUpgrading,
    MaximumLevel,
    MissingPeaTemplate(ItemTemplateId),
    InsufficientGold { missing: i64 },
    ArithmeticOverflow,
    InvalidInventory,
}

impl fmt::Display for MagicTreeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLevel => formatter.write_str("Cấp cây đậu không hợp lệ"),
            Self::AlreadyUpgrading => formatter.write_str("Cây đậu đang được nâng cấp"),
            Self::NotUpgrading => formatter.write_str("Cây đậu hiện không nâng cấp"),
            Self::MaximumLevel => formatter.write_str("Cây đậu đã đạt cấp tối đa"),
            Self::MissingPeaTemplate(template_id) => {
                write!(formatter, "Thiếu template đậu thần {template_id}")
            }
            Self::InsufficientGold { missing } => write!(
                formatter,
                "Bạn không đủ vàng để nâng cấp, còn thiếu {missing} vàng nữa"
            ),
            Self::ArithmeticOverflow => formatter.write_str("Giá trị cây đậu vượt giới hạn"),
            Self::InvalidInventory => formatter.write_str("Dữ liệu hành trang không hợp lệ"),
        }
    }
}

impl std::error::Error for MagicTreeError {}

pub fn refresh_magic_tree(tree: &mut MagicTreeState, now_ms: u64) {
    let Some(max_peas) = max_peas(tree.level) else {
        return;
    };
    tree.current_peas = tree.current_peas.clamp(0, max_peas);
    if tree.is_upgrading {
        let Some(duration) = upgrade_duration_ms(tree.level) else {
            return;
        };
        if now_ms.saturating_sub(tree.last_upgrade_at_ms) >= duration {
            if tree.level < MagicTreeState::MAX_LEVEL {
                tree.level += 1;
            }
            tree.is_upgrading = false;
            tree.current_peas = tree.current_peas.min(max_peas_for_valid_level(tree.level));
        }
        return;
    }
    if tree.current_peas >= max_peas {
        return;
    }
    let seconds_per_pea = u64::from(tree.level) * 60;
    let released = now_ms
        .saturating_sub(tree.last_harvest_at_ms)
        .checked_div(seconds_per_pea.saturating_mul(1_000))
        .unwrap_or_default();
    if released == 0 {
        return;
    }
    let released = i32::try_from(released).unwrap_or(i32::MAX);
    tree.current_peas = tree.current_peas.saturating_add(released);
    if tree.current_peas >= max_peas {
        tree.current_peas = max_peas;
        tree.last_harvest_at_ms = now_ms;
    } else {
        let elapsed = u64::try_from(released)
            .unwrap_or(u64::MAX)
            .saturating_mul(seconds_per_pea)
            .saturating_mul(1_000);
        tree.last_harvest_at_ms = tree.last_harvest_at_ms.saturating_add(elapsed);
    }
}

#[must_use]
pub fn magic_tree_menu(tree: MagicTreeState) -> MagicTreeMenu {
    if tree.is_upgrading {
        MagicTreeMenu::Upgrade
    } else if tree.current_peas < max_peas_for_valid_level(tree.level) {
        MagicTreeMenu::NonUpgradeLeftPea
    } else {
        MagicTreeMenu::NonUpgradeFullPea
    }
}

pub fn harvest_magic_tree(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<MagicTreeHarvestOutcome, MagicTreeError> {
    refresh_magic_tree(&mut player.magic_tree, now_ms);
    let index = level_index(player.magic_tree.level)?;
    let template_id = ItemTemplateId(PEA_TEMPLATES[index]);
    let template = catalog
        .items
        .get(&template_id)
        .ok_or(MagicTreeError::MissingPeaTemplate(template_id))?;
    let quantity = player.magic_tree.current_peas;
    if quantity <= 0 {
        return Ok(MagicTreeHarvestOutcome {
            delivered: 0,
            remaining: 0,
            bag_changed: false,
            box_changed: false,
            template_id,
        });
    }
    let item = InventoryItem {
        template_id,
        quantity: i64::from(quantity),
        options: vec![ItemOption {
            option_id: if player.magic_tree.level > 2 { 2 } else { 48 },
            param: PEA_PARAMS[index],
        }],
        created_at_ms: now_ms,
    };
    let mut next = player.clone();
    let after_bag = add_to_slots(
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        &item,
        template.is_up_to_up,
        quantity,
        now_ms,
    )?;
    let after_box = add_to_slots(
        &mut next.box_items,
        next.box_capacity,
        &mut next.box_slot_created_at_ms,
        &item,
        template.is_up_to_up,
        after_bag,
        now_ms,
    )?;
    let delivered = quantity.saturating_sub(after_box);
    if delivered == 0 {
        return Ok(MagicTreeHarvestOutcome {
            delivered,
            remaining: quantity,
            bag_changed: false,
            box_changed: false,
            template_id,
        });
    }
    next.magic_tree.current_peas = after_box;
    next.magic_tree.last_harvest_at_ms = now_ms;
    *player = next;
    Ok(MagicTreeHarvestOutcome {
        delivered,
        remaining: after_box,
        bag_changed: after_bag != quantity,
        box_changed: after_box != after_bag,
        template_id,
    })
}

pub fn start_magic_tree_upgrade(
    tree: &mut MagicTreeState,
    gold: &mut i64,
    now_ms: u64,
) -> Result<(), MagicTreeError> {
    refresh_magic_tree(tree, now_ms);
    if tree.is_upgrading {
        return Err(MagicTreeError::AlreadyUpgrading);
    }
    if tree.level >= MagicTreeState::MAX_LEVEL {
        return Err(MagicTreeError::MaximumLevel);
    }
    let required = upgrade_gold(tree.level)?;
    if *gold < required {
        return Err(MagicTreeError::InsufficientGold {
            missing: required.saturating_sub(*gold),
        });
    }
    *gold = gold
        .checked_sub(required)
        .ok_or(MagicTreeError::ArithmeticOverflow)?;
    tree.is_upgrading = true;
    tree.last_upgrade_at_ms = now_ms;
    Ok(())
}

pub fn cancel_magic_tree_upgrade(
    tree: &mut MagicTreeState,
    gold: &mut i64,
    now_ms: u64,
) -> Result<(), MagicTreeError> {
    refresh_magic_tree(tree, now_ms);
    if !tree.is_upgrading {
        return Err(MagicTreeError::NotUpgrading);
    }
    let refund = upgrade_gold(tree.level)? / 2;
    *gold = gold
        .checked_add(refund)
        .ok_or(MagicTreeError::ArithmeticOverflow)?;
    tree.is_upgrading = false;
    Ok(())
}

pub fn fast_respawn_magic_tree(
    tree: &mut MagicTreeState,
    gems: &mut i64,
    now_ms: u64,
) -> Result<(), MagicTreeError> {
    refresh_magic_tree(tree, now_ms);
    if *gems < 4 {
        return Err(MagicTreeError::InsufficientGold { missing: 4 });
    }
    *gems -= 4;
    tree.current_peas = max_peas_for_valid_level(tree.level);
    Ok(())
}

pub fn fast_upgrade_magic_tree(
    tree: &mut MagicTreeState,
    gems: &mut i64,
    now_ms: u64,
) -> Result<(), MagicTreeError> {
    refresh_magic_tree(tree, now_ms);
    if !tree.is_upgrading {
        return Err(MagicTreeError::NotUpgrading);
    }
    if *gems < 9 {
        return Err(MagicTreeError::InsufficientGold { missing: 9 });
    }
    *gems -= 9;
    if tree.level < MagicTreeState::MAX_LEVEL {
        tree.level += 1;
    }
    tree.is_upgrading = false;
    tree.current_peas = tree.current_peas.min(max_peas_for_valid_level(tree.level));
    Ok(())
}

pub fn encode_magic_tree_state(
    player: &PlayerSnapshot,
    now_ms: u64,
) -> Result<Message, ProtocolError> {
    let index = level_index(player.magic_tree.level)
        .map_err(|_| ProtocolError::InvalidFrame("Cấp cây đậu thần không hợp lệ"))?;
    let gender = gender_index(player.gender);
    let positions = PEA_POSITIONS[index];
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(TREE_ICONS[gender][index]);
    writer.write_utf(&format!("Đậu thần cấp {}", player.magic_tree.level))?;
    writer.write_i16(TREE_POSITIONS[gender].0);
    writer.write_i16(TREE_POSITIONS[gender].1);
    writer.write_i8(i8::try_from(player.magic_tree.level).unwrap_or(i8::MAX));
    writer.write_i16(i16::try_from(player.magic_tree.current_peas).unwrap_or(i16::MAX));
    writer.write_i16(i16::try_from(max_peas_for_valid_level(player.magic_tree.level)).unwrap());
    writer.write_utf("Đang kết hạt\nCây lớn sinh nhiều hạt hơn")?;
    writer.write_i32(if player.magic_tree.is_upgrading {
        remaining_upgrade_seconds(player.magic_tree, now_ms)
    } else {
        remaining_pea_seconds(player.magic_tree, now_ms)
    });
    writer.write_i8(i8::try_from(positions.len()).unwrap_or(i8::MAX));
    for (x, y) in positions {
        writer.write_i8(*x);
        writer.write_i8(*y);
    }
    writer.write_bool(player.magic_tree.is_upgrading);
    Ok(writer.into_message(-34))
}

pub fn encode_magic_tree_menu(tree: MagicTreeState) -> Result<Message, ProtocolError> {
    level_index(tree.level)
        .map_err(|_| ProtocolError::InvalidFrame("Cấp cây đậu thần không hợp lệ"))?;
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    if tree.is_upgrading {
        writer.write_utf("Nâng cấp\nnhanh\n9\nngọc")?;
        let refund = upgrade_gold(tree.level).unwrap_or_default() / 2;
        let suffix = if tree.level <= 3 { " k" } else { " Tr" };
        writer.write_utf(&format!(
            "Hủy\nnâng cấp\nhồi {}{}\nvàng",
            refund / if tree.level <= 3 { 1_000 } else { 1_000_000 },
            suffix
        ))?;
    } else {
        writer.write_utf("Thu\nhoạch")?;
        if tree.level < MagicTreeState::MAX_LEVEL {
            writer.write_utf(&upgrade_menu_text(tree.level))?;
        }
        if tree.current_peas < max_peas_for_valid_level(tree.level) {
            writer.write_utf("Kết hạt\nnhanh\n4 ngọc")?;
        }
    }
    Ok(writer.into_message(-34))
}

#[must_use]
pub fn encode_magic_tree_harvest(tree: MagicTreeState, now_ms: u64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_i16(i16::try_from(tree.current_peas).unwrap_or(i16::MAX));
    writer.write_i32(remaining_pea_seconds(tree, now_ms));
    writer.into_message(-34)
}

fn level_index(level: u8) -> Result<usize, MagicTreeError> {
    let index = usize::from(level.saturating_sub(1));
    (level >= 1 && index < PEA_TEMPLATES.len())
        .then_some(index)
        .ok_or(MagicTreeError::InvalidLevel)
}

fn max_peas(level: u8) -> Option<i32> {
    (1..=MagicTreeState::MAX_LEVEL)
        .contains(&level)
        .then(|| i32::from(level.saturating_sub(1)) * 2 + 5)
}

fn max_peas_for_valid_level(level: u8) -> i32 {
    max_peas(level).unwrap_or(5)
}

fn upgrade_duration_ms(level: u8) -> Option<u64> {
    let (days, hours, minutes, _) = *UPGRADE_SCHEDULE.get(usize::from(level.checked_sub(1)?))?;
    Some(
        u64::from(days)
            .saturating_mul(24 * 60 * 60 * 1_000)
            .saturating_add(u64::from(hours).saturating_mul(60 * 60 * 1_000))
            .saturating_add(u64::from(minutes).saturating_mul(60 * 1_000)),
    )
}

fn upgrade_gold(level: u8) -> Result<i64, MagicTreeError> {
    let index = level_index(level)?;
    let raw = UPGRADE_SCHEDULE[index].3;
    raw.checked_mul(if level <= 3 { 1_000 } else { 1_000_000 })
        .ok_or(MagicTreeError::ArithmeticOverflow)
}

fn upgrade_menu_text(level: u8) -> String {
    let Some((days, hours, minutes, raw_gold)) = UPGRADE_SCHEDULE
        .get(usize::from(level.saturating_sub(1)))
        .copied()
    else {
        return "Nâng cấp".to_owned();
    };
    let mut text = "Nâng cấp\n".to_owned();
    if days != 0 {
        let _ = write!(text, "{days}d");
    }
    if hours != 0 {
        let _ = write!(text, "{hours}h");
    }
    if minutes != 0 {
        let _ = write!(text, "{minutes}'");
    }
    let _ = write!(
        text,
        "\n{raw_gold}{}\nvàng",
        if level <= 3 { " k" } else { " Tr" }
    );
    text
}

fn remaining_pea_seconds(tree: MagicTreeState, now_ms: u64) -> i32 {
    let seconds = u64::from(tree.level) * 60;
    let release_at = tree
        .last_harvest_at_ms
        .saturating_add(seconds.saturating_mul(1_000));
    i32::try_from(release_at.saturating_sub(now_ms) / 1_000).unwrap_or(i32::MAX)
}

fn remaining_upgrade_seconds(tree: MagicTreeState, now_ms: u64) -> i32 {
    let finish_at = tree
        .last_upgrade_at_ms
        .saturating_add(upgrade_duration_ms(tree.level).unwrap_or_default());
    i32::try_from(finish_at.saturating_sub(now_ms) / 1_000).unwrap_or(i32::MAX)
}

const fn gender_index(gender: Gender) -> usize {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn add_to_slots(
    items: &mut Vec<ItemStack>,
    capacity: usize,
    slot_created_at_ms: &mut [u64],
    item: &InventoryItem,
    stackable: bool,
    quantity: i32,
    now_ms: u64,
) -> Result<i32, MagicTreeError> {
    if slot_created_at_ms.len() != capacity {
        return Err(MagicTreeError::InvalidInventory);
    }
    let mut remaining = i64::from(quantity);
    if stackable {
        let mut indices = (0..items.len()).collect::<Vec<_>>();
        indices.sort_unstable_by_key(|index| items[*index].slot);
        for index in indices {
            let existing = &mut items[index];
            if existing.template_id != item.template_id
                || existing.options != item.options
                || existing.quantity >= MAGIC_TREE_STACK_LIMIT
            {
                continue;
            }
            let added = remaining.min(MAGIC_TREE_STACK_LIMIT - existing.quantity);
            existing.quantity = existing
                .quantity
                .checked_add(added)
                .ok_or(MagicTreeError::ArithmeticOverflow)?;
            remaining -= added;
            if remaining == 0 {
                return Ok(0);
            }
        }
    }
    while remaining > 0 {
        let Some(slot) =
            (0..capacity).find(|slot| items.iter().all(|stored| usize::from(stored.slot) != *slot))
        else {
            break;
        };
        let added = remaining.min(MAGIC_TREE_STACK_LIMIT);
        items.push(ItemStack {
            slot: u16::try_from(slot).map_err(|_| MagicTreeError::InvalidInventory)?,
            template_id: item.template_id,
            quantity: added,
            options: item.options.clone(),
            created_at_ms: item.created_at_ms,
        });
        slot_created_at_ms[slot] = now_ms;
        remaining -= added;
    }
    i32::try_from(remaining).map_err(|_| MagicTreeError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, PlayerSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::path::PathBuf;

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(900),
                name: "magictree".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(900)).unwrap().unwrap()
    }

    #[test]
    fn time_refresh_releases_peas_and_finishes_upgrade_like_java() {
        let mut tree = MagicTreeState {
            level: 3,
            current_peas: 1,
            is_upgrading: false,
            last_harvest_at_ms: 1_000,
            last_upgrade_at_ms: 0,
        };
        refresh_magic_tree(&mut tree, 361_000);
        assert_eq!(tree.current_peas, 3);
        assert_eq!(tree.last_harvest_at_ms, 361_000);

        tree.is_upgrading = true;
        tree.last_upgrade_at_ms = 10_000;
        refresh_magic_tree(&mut tree, 10_000 + upgrade_duration_ms(3).unwrap());
        assert_eq!(tree.level, 4);
        assert!(!tree.is_upgrading);
    }

    #[test]
    fn senzu_bean_11_tree_upgrades_from_ten_and_enforces_the_new_maximum() {
        let mut tree = MagicTreeState {
            level: 10,
            ..MagicTreeState::default()
        };
        let mut gold = 300_000_000;
        start_magic_tree_upgrade(&mut tree, &mut gold, 1_000).unwrap();
        assert_eq!(gold, 0);
        refresh_magic_tree(&mut tree, 1_000);
        assert_eq!(tree.level, 10);
        refresh_magic_tree(&mut tree, 1_000 + upgrade_duration_ms(10).unwrap());
        assert_eq!(tree.level, 11);
        assert!(!tree.is_upgrading);
        assert!(tree.validate().is_ok());
        assert_eq!(
            start_magic_tree_upgrade(&mut tree, &mut gold, 2_000),
            Err(MagicTreeError::MaximumLevel)
        );
        tree.level = 12;
        assert!(tree.validate().is_err());
    }

    #[test]
    fn senzu_bean_11_tree_harvest_and_packets_use_the_new_artwork_and_recovery() {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            SENZU_BEAN_11_TEMPLATE_ID,
            nro_data::ItemTemplate {
                id: SENZU_BEAN_11_TEMPLATE_ID,
                name: "Level 11 bean".to_owned(),
                item_type: 6,
                gender: 3,
                description: String::new(),
                level: 11,
                power_required: 0,
                icon_id: nro_domain::SENZU_BEAN_11_ICON_ID,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
        let mut player = player();
        player.magic_tree = MagicTreeState {
            level: 11,
            current_peas: 25,
            last_harvest_at_ms: 1_000,
            ..MagicTreeState::default()
        };
        for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
            player.gender = gender;
            let packet = encode_magic_tree_state(&player, 1_000).unwrap();
            let mut reader = packet.reader();
            assert_eq!(reader.read_i8().unwrap(), 0);
            assert_eq!(reader.read_i16().unwrap(), SENZU_BEAN_11_TREE_ICON_ID);
            reader.read_utf().unwrap();
            reader.read_i16().unwrap();
            reader.read_i16().unwrap();
            assert_eq!(reader.read_i8().unwrap(), 11);
            assert_eq!(reader.read_i16().unwrap(), 25);
            assert_eq!(reader.read_i16().unwrap(), 25);
            reader.read_utf().unwrap();
            reader.read_i32().unwrap();
            assert_eq!(reader.read_i8().unwrap(), 25);
            for _ in 0..25 {
                assert!((0..42).contains(&reader.read_i8().unwrap()));
                assert!((0..102).contains(&reader.read_i8().unwrap()));
            }
            assert!(!reader.read_bool().unwrap());
            assert_eq!(reader.remaining(), 0);
        }
        let outcome = harvest_magic_tree(&catalog, &mut player, 1_000).unwrap();
        assert_eq!(
            (outcome.template_id, outcome.delivered),
            (SENZU_BEAN_11_TEMPLATE_ID, 25)
        );
        let harvested = player
            .inventory
            .iter()
            .find(|bean| bean.template_id == SENZU_BEAN_11_TEMPLATE_ID)
            .unwrap();
        assert_eq!(
            harvested.options,
            vec![ItemOption {
                option_id: 2,
                param: 1_000
            }]
        );
        refresh_magic_tree(&mut player.magic_tree, 661_000);
        assert_eq!(player.magic_tree.current_peas, 1);
    }

    #[test]
    fn packets_match_java_magic_tree_shapes() {
        let mut player = player();
        player.magic_tree = MagicTreeState {
            level: 2,
            current_peas: 3,
            is_upgrading: false,
            last_harvest_at_ms: 1_000,
            last_upgrade_at_ms: 0,
        };
        let state = encode_magic_tree_state(&player, 31_000).unwrap();
        assert_eq!(state.command, -34);
        let mut reader = state.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 85);
        assert_eq!(reader.read_utf().unwrap(), "Đậu thần cấp 2");
        assert_eq!(reader.read_i16().unwrap(), 348);
        assert_eq!(reader.read_i16().unwrap(), 336);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 3);
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(
            reader.read_utf().unwrap(),
            "Đang kết hạt\nCây lớn sinh nhiều hạt hơn"
        );
        assert_eq!(reader.read_i32().unwrap(), 90);
        assert_eq!(reader.read_i8().unwrap(), 7);
        assert_eq!(reader.read_i8().unwrap(), -1);
        assert_eq!(reader.read_i8().unwrap(), 27);

        let menu = encode_magic_tree_menu(player.magic_tree).unwrap();
        let mut reader = menu.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Thu\nhoạch");
        assert_eq!(reader.read_utf().unwrap(), "Nâng cấp\n1h40'\n10 k\nvàng");
        assert_eq!(reader.read_utf().unwrap(), "Kết hạt\nnhanh\n4 ngọc");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn harvest_fills_bag_then_box_and_preserves_the_remainder() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let mut player = player();
        player.magic_tree = MagicTreeState {
            level: 1,
            current_peas: 5,
            is_upgrading: false,
            last_harvest_at_ms: 50_000,
            last_upgrade_at_ms: 0,
        };
        player.inventory_capacity = 1;
        player.inventory_slot_created_at_ms = vec![1];
        player.inventory = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(13),
            quantity: 9_998,
            options: vec![ItemOption {
                option_id: 48,
                param: 100,
            }],
            created_at_ms: 1,
        }];
        player.box_capacity = 1;
        player.box_slot_created_at_ms = vec![0];
        player.box_items.clear();

        let outcome = harvest_magic_tree(&catalog, &mut player, 50_000).unwrap();
        assert_eq!(outcome.delivered, 5);
        assert!(outcome.bag_changed);
        assert!(outcome.box_changed);
        assert_eq!(player.inventory[0].quantity, 9_999);
        assert_eq!(player.box_items[0].quantity, 4);
        assert_eq!(player.magic_tree.current_peas, 0);

        player.magic_tree.current_peas = 5;
        player.inventory[0].quantity = 9_999;
        player.box_items[0].quantity = 9_999;
        let outcome = harvest_magic_tree(&catalog, &mut player, 60_000).unwrap();
        assert_eq!(outcome.delivered, 0);
        assert_eq!(player.magic_tree.current_peas, 5);
    }

    #[test]
    fn upgrade_cost_refund_and_fast_finish_keep_java_rules() {
        let mut tree = MagicTreeState {
            level: 4,
            current_peas: 2,
            is_upgrading: false,
            last_harvest_at_ms: 0,
            last_upgrade_at_ms: 0,
        };
        let mut gold = 2_000_000;
        start_magic_tree_upgrade(&mut tree, &mut gold, 100).unwrap();
        assert!(tree.is_upgrading);
        assert_eq!(gold, 1_000_000);
        cancel_magic_tree_upgrade(&mut tree, &mut gold, 101).unwrap();
        assert!(!tree.is_upgrading);
        assert_eq!(gold, 1_500_000);

        start_magic_tree_upgrade(&mut tree, &mut gold, 102).unwrap();
        let mut gems = 100;
        fast_upgrade_magic_tree(&mut tree, &mut gems, 103).unwrap();
        assert_eq!(tree.level, 5);
        assert!(!tree.is_upgrading);
    }
}
