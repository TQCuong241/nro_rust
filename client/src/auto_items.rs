use std::collections::BTreeMap;
use crate::clock::Instant;
use std::time::Duration;

use crate::network::NetworkSession;
use crate::protocol::{build_drop_bag_item, build_use_bag_item};
use crate::state::{AutoOpenEntry, AutoTimedUseEntry, GameState, ItemEntry, ItemTemplate};

/// Server-matched specification for a timed buff consumable item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimedItemSpec {
    pub duration_secs: u64,
    pub fixed_icon_id: Option<i16>,
}

const TEN_MINUTES_SECS: u64 = 10 * 60;
const TWENTY_MINUTES_SECS: u64 = 20 * 60;
const THIRTY_MINUTES_SECS: u64 = 30 * 60;
const SIXTY_MINUTES_SECS: u64 = 60 * 60;

/// Template IDs synced with `server/crates/nro-services/src/item_use.rs::timed_item_effect`.
#[must_use]
pub const fn timed_item_spec(template_id: i16) -> Option<TimedItemSpec> {
    match template_id {
        // 10-minute combat & food buffs (Cuồng nộ, Bổ huyết, Bổ khí, Giáp xên, Ẩn danh & Siêu cấp)
        381 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(2_754),
        }),
        382 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(2_755),
        }),
        383 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(2_756),
        }),
        384 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(2_757),
        }),
        385 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(2_760),
        }),
        1150 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_716),
        }),
        1151 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_715),
        }),
        1152 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_714),
        }),
        1153 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_712),
        }),
        1154 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_717),
        }),
        663..=667 | 880..=882 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: None,
        }),
        1195 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_905),
        }),
        1196 => Some(TimedItemSpec {
            duration_secs: TEN_MINUTES_SECS,
            fixed_icon_id: Some(10_904),
        }),
        // 20-minute Meal3 items & Noel 2026 food buffs (Cá tuyết, Bánh quy, Kẹo đường, Kẹo người tuyết)
        889 | 899 | 900 | 902 | 903 => Some(TimedItemSpec {
            duration_secs: TWENTY_MINUTES_SECS,
            fixed_icon_id: None,
        }),
        1166 => Some(TimedItemSpec {
            duration_secs: TWENTY_MINUTES_SECS,
            fixed_icon_id: Some(10_848),
        }),
        1167 => Some(TimedItemSpec {
            duration_secs: TWENTY_MINUTES_SECS,
            fixed_icon_id: Some(10_849),
        }),
        1168 => Some(TimedItemSpec {
            duration_secs: TWENTY_MINUTES_SECS,
            fixed_icon_id: Some(10_850),
        }),
        1169 => Some(TimedItemSpec {
            duration_secs: TWENTY_MINUTES_SECS,
            fixed_icon_id: Some(10_851),
        }),
        // 30-minute detectors, utility buffs, Vé săn trang bị & Holy Water
        1820 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(22_813),
        }),
        379 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(2_758),
        }),
        1805 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(31_726),
        }),
        579 | 1045 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(5_072),
        }),
        764 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(7_149),
        }),
        1233 | 2160 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(11_173),
        }),
        1628 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(13_540),
        }),
        1635 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(13_618),
        }),
        1727 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(21_878),
        }),
        1728 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(21_879),
        }),
        1729 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(21_880),
        }),
        1730 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(21_876),
        }),
        1731 => Some(TimedItemSpec {
            duration_secs: THIRTY_MINUTES_SECS,
            fixed_icon_id: Some(21_881),
        }),
        // 60-minute event food buffs & Noel Event Dragon Ball Detector
        1115 => Some(TimedItemSpec {
            duration_secs: SIXTY_MINUTES_SECS,
            fixed_icon_id: Some(434),
        }),
        638 => Some(TimedItemSpec {
            duration_secs: SIXTY_MINUTES_SECS,
            fixed_icon_id: Some(5_829),
        }),
        752 => Some(TimedItemSpec {
            duration_secs: SIXTY_MINUTES_SECS,
            fixed_icon_id: Some(7_079),
        }),
        753 => Some(TimedItemSpec {
            duration_secs: SIXTY_MINUTES_SECS,
            fixed_icon_id: Some(7_080),
        }),
        _ => None,
    }
}

#[must_use]
pub fn resolved_timed_icon(template_id: i16, state: &GameState) -> Option<i16> {
    let spec = timed_item_spec(template_id)?;
    spec.fixed_icon_id.or_else(|| {
        state
            .item_templates
            .get(&template_id)
            .map(|tpl| tpl.icon_id)
            .filter(|&icon| icon > 0)
    })
}

/// Items that directly open into rewards on `build_use_bag_item(slot)` (e.g., CSKB `380`,
/// Capsule 2 `1804`, Krai Capsule `1732`, reward boxes, bean packs, test costume boxes).
#[must_use]
pub fn is_auto_openable_item(template_id: i16, template: Option<&ItemTemplate>) -> bool {
    if timed_item_spec(template_id).is_some() {
        return false;
    }
    // Explicitly exclude teleport capsules, Porata, Gold Bars, TĐLT, inventory expanders,
    // and interactive planet/set selection boxes that open an NPC choice menu.
    if matches!(
        template_id,
        193 | 194 | 454 | 457 | 517 | 518 | 521 | 921 | 1228 | 1523 | 1524 | 1627 | 1703 | 1704
    ) {
        return false;
    }
    if matches!(
        template_id,
        // CSKB & Capsule 2 & Krai Capsule
        380 | 1804 | 1732
        // RANDOM_REWARD_BOXES & Noel/Santa direct-open boxes
        | 628 | 648 | 736 | 1440 | 1453 | 1560 | 1576 | 1626 | 1757 | 1758 | 1759
        | 1818 | 1819 | 1829 | 1830
        // Bean packs (open into 30 beans)
        | 293..=299 | 596 | 597
        // Pet skill replacement box
        | 1753
        // Test costume boxes
        | 1591 | 1592 | 1594 | 1696
    ) {
        return true;
    }
    if let Some(tpl) = template {
        if tpl.item_type == 27 {
            let lower = tpl.name.to_lowercase();
            if lower.contains("capsule kì bí") || lower.contains("capsule kỳ bí") {
                return true;
            }
        }
    }
    false
}

/// Whether the item carries any Set Kích Hoạt (SKH) option marker or bonus.
#[must_use]
pub fn is_skh_equipment(item: &ItemEntry, state: &GameState) -> bool {
    item_skh_set_name(item, state).is_some()
}

pub(crate) const ACTIVATION_SET_DISCARD_ENABLED: bool = false;

pub(crate) const DISCARD_ACTIVATION_SETS: &[(&[u16], &str)] = &[
    (&[127, 139], "Thiên Xin Hăng"),
    (&[128, 140], "Kirin"),
    (&[129, 141], "Songoku"),
    (&[130, 142], "Picolo"),
    (&[131, 143], "Ốc Tiêu"),
    (&[132, 144], "Pikkoro Daimao"),
    (&[133, 136], "Kakarot"),
    (&[134, 137], "Ca Đíc"),
    (&[135, 138], "Nappa"),
    (&[233, 234], "Gohan"),
    (&[237, 238, 239, 240], "Nail"),
    (&[241, 242, 243, 244], "Ca Đíc M"),
    (&[245, 246, 247, 248], "Thần Vũ Trụ Kaio"),
    (&[250, 253], "Kaioken"),
    (&[251, 254], "Liên Hoàn"),
    (&[252, 255], "Giảm Sát Thương"),
    (&[263, 264], "Goten"),
    (&[265, 266], "Frieza"),
    (&[267, 268], "Cumber"),
    (&[269, 270, 271, 272], "Champa"),
    (&[273, 274, 275, 276], "Beerus"),
];

fn activation_set_id(item: &ItemEntry) -> Option<u16> {
    // Prefer the marker when an item has both a set name and bonus options.
    DISCARD_ACTIVATION_SETS
        .iter()
        .find(|(ids, _)| item.options.iter().any(|option| option.option_id == ids[0]))
        .or_else(|| {
            DISCARD_ACTIVATION_SETS.iter().find(|(ids, _)| {
                item.options
                    .iter()
                    .any(|option| ids.contains(&option.option_id))
            })
        })
        .map(|(ids, _)| ids[0])
}

pub(crate) fn is_selected_discard_set(item: &ItemEntry, state: &GameState) -> bool {
    ACTIVATION_SET_DISCARD_ENABLED
        && !state.mod_config.auto_discard_sets.is_empty()
        && is_discardable_equipment(item, state)
        && activation_set_id(item)
            .is_some_and(|id| state.mod_config.auto_discard_sets.contains(&id))
}

/// Returns the human-readable Set Kích Hoạt (SKH) name if the item belongs to an activation set.
#[must_use]
pub fn item_skh_set_name(item: &ItemEntry, state: &GameState) -> Option<String> {
    for opt in &item.options {
        if let Some(name) = match opt.option_id {
            127 | 139 => Some("Thiên Xin Hăng"),
            128 | 140 => Some("Kirin"),
            129 | 141 => Some("Songoku"),
            130 | 142 => Some("Picolo"),
            131 | 143 => Some("Ốc Tiêu"),
            132 | 144 => Some("Pikkoro Daimao"),
            133 | 136 => Some("Kakarot"),
            134 | 137 => Some("Ca Đíc"),
            135 | 138 => Some("Nappa"),
            250 | 253 => Some("Liên Hoàn"),
            251 | 254 => Some("Thần Namek"),
            252 | 255 => Some("Sát Thương"),
            _ => None,
        } {
            return Some(name.to_owned());
        }
        let tpl = state
            .item_option_templates
            .get(usize::from(opt.option_id))
            .filter(|t| t.id == opt.option_id)
            .or_else(|| {
                state
                    .item_option_templates
                    .iter()
                    .find(|t| t.id == opt.option_id)
            });
        if matches!(
            opt.option_id,
            127..=144 | 233 | 234 | 237..=248 | 250..=255 | 263..=276
        ) {
            if let Some(tpl) = tpl {
                let cleaned = tpl
                    .name
                    .replace("$[", "")
                    .replace("$(", "")
                    .replace("Set ", "")
                    .replace("set ", "")
                    .trim()
                    .to_owned();
                if !cleaned.is_empty() {
                    return Some(cleaned);
                }
            }
            return Some(format!("SKH #{}", opt.option_id));
        }
        if let Some(tpl) = tpl {
            let lower = tpl.name.to_lowercase();
            if lower.contains("set ")
                || lower.contains("kích hoạt")
                || lower.contains("$(5 món")
                || lower.contains("$[2]")
                || lower.contains("$[4]")
                || lower.contains("$[5]")
            {
                let cleaned = tpl
                    .name
                    .replace("Set ", "")
                    .replace("set ", "")
                    .trim()
                    .to_owned();
                return Some(if cleaned.is_empty() {
                    "Kích Hoạt".to_owned()
                } else {
                    cleaned
                });
            }
        }
    }
    None
}

/// Number of crystal star slots (`option 107`) on an equipment item.
#[must_use]
pub fn item_star_slots(item: &ItemEntry) -> u8 {
    item.options
        .iter()
        .find(|o| o.option_id == 107)
        .map_or(0, |o| u8::try_from(o.param).unwrap_or(u8::MAX))
}

/// Number of embedded Sao Pha Lê (SPL) stars (`option 102`) on an equipment item.
#[must_use]
pub fn item_spl_stars(item: &ItemEntry) -> u8 {
    item.options
        .iter()
        .find(|o| o.option_id == 102)
        .map_or(0, |o| u8::try_from(o.param).unwrap_or(u8::MAX))
}

/// Enhancement level (`option 72`, e.g., `+7`).
#[must_use]
pub fn item_upgrade_level(item: &ItemEntry) -> u8 {
    item.options
        .iter()
        .find(|o| o.option_id == 72)
        .map_or(0, |o| u8::try_from(o.param).unwrap_or(u8::MAX))
}

/// Short Vietnamese equipment slot kind label for SKH breakdown `[Áo, Quần, Găng, Giày, Rađa]`.
#[must_use]
pub const fn item_slot_kind_label(item_type: i8) -> &'static str {
    match item_type {
        0 => "Áo",
        1 => "Quần",
        2 => "Găng",
        3 => "Giày",
        4 => "Rađa",
        5 => "Cải trang",
        11 => "Đeo lưng",
        21 | 72 => "Pet",
        23 | 24 => "Ván bay",
        32 => "Giáp LT",
        _ => "",
    }
}

/// Total Bí kíp Yardrat (`#590`) points stored in `option_id = 31` across bag & box.
#[must_use]
pub fn count_yadrat_points(state: &GameState) -> i64 {
    state
        .player
        .inventory
        .iter()
        .chain(state.player.box_items.iter())
        .flatten()
        .filter(|item| item.template_id == 590 && item.quantity > 0)
        .map(|item| {
            let pts = item
                .options
                .iter()
                .find(|o| o.option_id == 31)
                .map_or(0, |o| i64::from(o.param));
            if pts > 0 { pts } else { item.quantity.max(0) }
        })
        .sum()
}

/// Total Cải trang Yardrat (`#592..=#594`) across bag, equipment & box.
#[must_use]
pub fn count_yadrat_costumes(state: &GameState) -> i64 {
    state
        .player
        .inventory
        .iter()
        .chain(state.player.equipment.iter())
        .chain(state.player.box_items.iter())
        .flatten()
        .filter(|item| matches!(item.template_id, 592..=594) && item.quantity > 0)
        .map(|item| item.quantity.max(0))
        .sum()
}

/// Whether the item is Đồ Thần Linh (`555..=567` or name containing "thần linh").
#[must_use]
pub fn is_god_equipment(item: &ItemEntry, state: &GameState) -> bool {
    if (555..=567).contains(&item.template_id) {
        return true;
    }
    state
        .item_templates
        .get(&item.template_id)
        .is_some_and(|tpl| tpl.name.to_lowercase().contains("thần linh"))
}

/// Endgame craftable gear (Hủy Diệt `650..=662` & Thiên Sứ `1048..=1062`) is always kept safe.
#[must_use]
pub fn is_endgame_protected_equipment(item: &ItemEntry, state: &GameState) -> bool {
    if (650..=662).contains(&item.template_id) || (1048..=1062).contains(&item.template_id) {
        return true;
    }
    state.item_templates.get(&item.template_id).is_some_and(|tpl| {
        let lower = tpl.name.to_lowercase();
        lower.contains("hủy diệt") || lower.contains("thiên sứ")
    })
}

/// True if the bag item is standard equipment (`0..=4`: Áo/Quần/Găng/Giày/Rađa),
/// has no activation set or embedded crystal, and respects the `allow_god` flag.
#[must_use]
pub fn is_non_skh_discard_candidate(item: &ItemEntry, state: &GameState, allow_god: bool) -> bool {
    is_discardable_equipment(item, state)
        && !is_skh_equipment(item, state)
        && (allow_god || !is_god_equipment(item, state))
}

fn is_discardable_equipment(item: &ItemEntry, state: &GameState) -> bool {
    item.quantity > 0
        && state
            .item_templates
            .get(&item.template_id)
            .is_some_and(|tpl| matches!(tpl.item_type, 0..=4))
        && item_spl_stars(item) == 0
        && !is_endgame_protected_equipment(item, state)
}

/// Stable multiset key `(template_id, fnv1a_options_hash)` for distinguishing existing vs newly looted gear.
#[must_use]
pub fn item_discard_fingerprint(item: &ItemEntry) -> (i16, u64) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(&mut hash, &item.template_id.to_le_bytes());
    for opt in &item.options {
        mix(&mut hash, &opt.option_id.to_le_bytes());
        mix(&mut hash, &opt.param.to_le_bytes());
    }
    mix(&mut hash, item.info.as_bytes());
    (item.template_id, hash)
}

fn count_bag_equipment(
    state: &GameState,
    predicate: impl Fn(&ItemEntry) -> bool,
) -> BTreeMap<(i16, u64), usize> {
    let mut counts = BTreeMap::new();
    for item in state.player.inventory.iter().flatten() {
        if predicate(item) {
            *counts.entry(item_discard_fingerprint(item)).or_insert(0) += 1;
        }
    }
    counts
}

fn snapshot_discard_candidates(state: &GameState) -> BTreeMap<(i16, u64), usize> {
    count_bag_equipment(state, |item| is_non_skh_discard_candidate(item, state, true))
}

pub(crate) fn is_confirmed_discard_pickup(state: &GameState, slot: usize, item: &ItemEntry) -> bool {
    state.mod_config.auto_discard_non_skh
        && state
            .mod_config
            .discard_picked_sets
            .get(&slot)
            .is_some_and(|fingerprint| *fingerprint == item_discard_fingerprint(item))
        && is_selected_discard_set(item, state)
}

pub fn item_display_name(state: &GameState, template_id: i16) -> String {
    state
        .item_templates
        .get(&template_id)
        .map_or_else(|| format!("Vật phẩm #{template_id}"), |tpl| tpl.name.clone())
}

pub fn bag_item_total_qty(state: &GameState, template_id: i16) -> i64 {
    state
        .player
        .inventory
        .iter()
        .flatten()
        .filter(|item| item.template_id == template_id && item.quantity > 0)
        .fold(0_i64, |acc, item| acc.saturating_add(item.quantity))
}

pub fn first_bag_slot_for_template(state: &GameState, template_id: i16) -> Option<usize> {
    state
        .player
        .inventory
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|it| it.template_id == template_id && it.quantity > 0))
}

#[must_use]
pub fn is_auto_timed_active(state: &GameState, template_id: i16) -> bool {
    state
        .mod_config
        .auto_timed_uses
        .iter()
        .any(|entry| entry.template_id == template_id)
}

#[must_use]
pub fn is_auto_open_active(state: &GameState, template_id: i16) -> bool {
    state
        .mod_config
        .auto_open_items
        .iter()
        .any(|entry| entry.template_id == template_id)
}

fn active_buff_remaining_secs(state: &GameState, icon_id: Option<i16>) -> u64 {
    let Some(icon_id) = icon_id else {
        return 0;
    };
    state
        .item_times
        .iter()
        .filter(|entry| entry.icon_id == icon_id)
        .map(|entry| entry.remaining_secs().max(0) as u64)
        .max()
        .unwrap_or(0)
}

pub fn format_duration_short(secs: u64) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    if mins > 0 {
        format!("{mins}p{rem:02}s")
    } else {
        format!("{rem}s")
    }
}

/// Enables or disables timed auto-use for `template_id` (e.g. Cuồng nộ `381`).
pub fn toggle_auto_timed_use(
    state: &mut GameState,
    net: &mut NetworkSession,
    template_id: i16,
    preferred_slot: Option<usize>,
) -> bool {
    let name = item_display_name(state, template_id);
    if let Some(pos) = state
        .mod_config
        .auto_timed_uses
        .iter()
        .position(|entry| entry.template_id == template_id)
    {
        state.mod_config.auto_timed_uses.remove(pos);
        state.push_info_toast(format!("Đã tắt Auto sử dụng: {name}"));
        return false;
    }

    let Some(spec) = timed_item_spec(template_id) else {
        state.push_info_toast("Auto sử dụng chỉ áp dụng cho vật phẩm thời gian.".to_owned());
        return false;
    };

    let now = Instant::now();
    let icon_id = resolved_timed_icon(template_id, state);
    let active_rem = active_buff_remaining_secs(state, icon_id);

    if active_rem > 2 {
        state.mod_config.auto_timed_uses.push(AutoTimedUseEntry {
            template_id,
            interval_secs: spec.duration_secs,
            icon_id,
            next_use_at: now + Duration::from_secs(active_rem),
            last_attempt_at: None,
            saw_active_buff: true,
        });
        state.push_info_toast(format!(
            "Bật Auto SD: {name} (dùng tiếp sau {})",
            format_duration_short(active_rem)
        ));
        return true;
    }

    let slot = preferred_slot
        .filter(|&s| {
            state
                .player
                .inventory
                .get(s)
                .and_then(Option::as_ref)
                .is_some_and(|it| it.template_id == template_id && it.quantity > 0)
        })
        .or_else(|| first_bag_slot_for_template(state, template_id));

    let mut used_now = false;
    if let Some(s) = slot.and_then(|s| i8::try_from(s).ok()) {
        used_now = net.send(build_use_bag_item(s));
    }

    state.mod_config.auto_timed_uses.push(AutoTimedUseEntry {
        template_id,
        interval_secs: spec.duration_secs,
        icon_id,
        next_use_at: now + Duration::from_secs(spec.duration_secs),
        last_attempt_at: used_now.then_some(now),
        saw_active_buff: false,
    });
    let mins = spec.duration_secs / 60;
    state.push_info_toast(format!("Bật Auto SD: {name} (tự dùng lại mỗi {mins} phút)"));
    true
}

/// Enables or disables continuous auto-open for `template_id` (e.g. CSKB `380`).
pub fn toggle_auto_open(state: &mut GameState, template_id: i16) -> bool {
    let name = item_display_name(state, template_id);
    if let Some(pos) = state
        .mod_config
        .auto_open_items
        .iter()
        .position(|entry| entry.template_id == template_id)
    {
        state.mod_config.auto_open_items.remove(pos);
        state.push_info_toast(format!("Đã tắt Auto mở: {name}"));
        return false;
    }

    let tpl = state.item_templates.get(&template_id);
    if !is_auto_openable_item(template_id, tpl) {
        state.push_info_toast("Vật phẩm này không hỗ trợ Auto mở liên tục.".to_owned());
        return false;
    }

    state.mod_config.auto_open_items.push(AutoOpenEntry {
        template_id,
        last_total_qty: bag_item_total_qty(state, template_id),
        stalled_attempts: 0,
    });
    state.push_info_toast(format!("Bật Auto mở liên tục: {name}"));
    true
}

pub fn set_auto_discard_enabled(state: &mut GameState, enabled: bool) {
    if state.mod_config.auto_discard_non_skh != enabled {
        state.mod_config.pending_discard_pickup = None;
        state.mod_config.discard_picked_sets.clear();
    }
    state.mod_config.auto_discard_non_skh = enabled;
    state.mod_config.last_discard_attempt = None;
    if enabled {
        if state.mod_config.auto_discard_existing_bag {
            state.mod_config.discard_protected_bag.clear();
            state.push_info_toast("Bật bộ lọc vứt đồ trong hành trang".to_owned());
        } else {
            state.mod_config.discard_protected_bag = snapshot_discard_candidates(state);
            let kept = state
                .mod_config
                .discard_protected_bag
                .values()
                .sum::<usize>();
            state.push_info_toast(format!(
                "Bật bộ lọc vứt đồ mới nhặt (giữ {kept} món có sẵn)"
            ));
        }
    } else {
        state.mod_config.discard_protected_bag.clear();
        state.push_info_toast("Đã tắt tự vứt trang bị".to_owned());
    }
}

pub fn set_auto_discard_existing_bag(state: &mut GameState, immediate: bool) {
    state.mod_config.auto_discard_existing_bag = immediate;
    state.mod_config.last_discard_attempt = None;
    if state.mod_config.auto_discard_non_skh {
        if immediate {
            state.mod_config.discard_protected_bag.clear();
            state.push_info_toast("Chế độ vứt đồ: Vứt ngay trong hành trang".to_owned());
        } else {
            state.mod_config.discard_protected_bag = snapshot_discard_candidates(state);
            let kept = state
                .mod_config
                .discard_protected_bag
                .values()
                .sum::<usize>();
            state.push_info_toast(format!(
                "Chế độ vứt đồ: Chỉ từ lúc nhặt (giữ {kept} món sẵn)"
            ));
        }
    }
}

pub fn set_auto_discard_god_items(state: &mut GameState, allow_god: bool) {
    state.mod_config.auto_discard_god_items = allow_god;
    state.mod_config.last_discard_attempt = None;
    if allow_god && state.mod_config.auto_discard_non_skh && !state.mod_config.auto_discard_existing_bag
    {
        // Ensure any existing Đồ Thần Linh already in bag stays protected in pickup-only mode.
        let mut current_dtl: BTreeMap<(i16, u64), usize> = BTreeMap::new();
        for item in state.player.inventory.iter().flatten() {
            if is_god_equipment(item, state) && is_non_skh_discard_candidate(item, state, true) {
                *current_dtl.entry(item_discard_fingerprint(item)).or_insert(0) += 1;
            }
        }
        for (fp, cnt) in current_dtl {
            let entry = state.mod_config.discard_protected_bag.entry(fp).or_insert(0);
            if *entry < cnt {
                *entry = cnt;
            }
        }
    }
    state.push_info_toast(if allow_god {
        "Vứt đồ Thần Linh (không KH): [BẬT]".to_owned()
    } else {
        "Vứt đồ Thần Linh: [TẮT] (Giữ an toàn)".to_owned()
    });
}

pub(crate) fn toggle_auto_discard_set(state: &mut GameState, set_id: u16) {
    if !state.mod_config.auto_discard_sets.remove(&set_id) {
        state.mod_config.auto_discard_sets.insert(set_id);
    } else {
        state.mod_config.discard_picked_sets.retain(|slot, _| {
            state
                .player
                .inventory
                .get(*slot)
                .and_then(Option::as_ref)
                .is_some_and(|item| activation_set_id(item) != Some(set_id))
        });
    }
    state.mod_config.pending_discard_pickup = None;
    state.mod_config.last_discard_attempt = None;
}

pub fn clear_all_auto_items(state: &mut GameState) {
    state.mod_config.auto_timed_uses.clear();
    state.mod_config.auto_open_items.clear();
    state.mod_config.auto_discard_non_skh = false;
    state.mod_config.discard_protected_bag.clear();
    state.mod_config.pending_discard_pickup = None;
    state.mod_config.discard_picked_sets.clear();
    state.mod_config.last_discard_attempt = None;
}

/// Computes the next bag slot to discard according to current `auto_discard_*` rules,
/// updating `discard_protected_bag` counts as old items leave the bag.
pub fn pick_next_discard_slot(state: &mut GameState) -> Option<(usize, i16, u64)> {
    if !state.mod_config.auto_discard_non_skh {
        return None;
    }
    let allow_god = state.mod_config.auto_discard_god_items;
    let immediate = state.mod_config.auto_discard_existing_bag;

    // Only a confirmed local pickup may override SKH protection, in either scope.
    for (&slot, &(tid, hash)) in state.mod_config.discard_picked_sets.iter().rev() {
        if state
            .player
            .inventory
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|item| is_confirmed_discard_pickup(state, slot, item))
        {
            return Some((slot, tid, hash));
        }
    }

    if immediate {
        // Drop from highest slot down to minimize slot shifting side effects.
        for slot in (0..state.player.inventory.len()).rev() {
            let Some(item) = state.player.inventory[slot].as_ref() else {
                continue;
            };
            if is_non_skh_discard_candidate(item, state, allow_god) {
                let (tid, hash) = item_discard_fingerprint(item);
                return Some((slot, tid, hash));
            }
        }
        return None;
    }

    // Reconcile protected counts when the player removes an existing item.
    let current_counts = snapshot_discard_candidates(state);
    state
        .mod_config
        .discard_protected_bag
        .retain(|fp, protected| {
            let cur = current_counts.get(fp).copied().unwrap_or(0);
            *protected = (*protected).min(cur);
            *protected > 0
        });

    // Prefer the highest slot index for any candidate whose current count exceeds its protected count.
    for slot in (0..state.player.inventory.len()).rev() {
        let Some(item) = state.player.inventory[slot].as_ref() else {
            continue;
        };
        if !is_non_skh_discard_candidate(item, state, allow_god) {
            continue;
        }
        let fp = item_discard_fingerprint(item);
        let cur = current_counts.get(&fp).copied().unwrap_or(0);
        let protected = state
            .mod_config
            .discard_protected_bag
            .get(&fp)
            .copied()
            .unwrap_or(0);
        if cur > protected {
            return Some((slot, fp.0, fp.1));
        }
    }
    None
}

/// Starts a quantity-bounded Shop Auto Buy task.
pub fn start_auto_buy(
    state: &mut GameState,
    purchase_type: i8,
    item_id: i16,
    item_name: String,
    target: u32,
) {
    let target = target.clamp(1, 9999);
    state.mod_config.auto_buy = Some(crate::state::AutoBuyTask {
        purchase_type,
        item_id,
        item_name: item_name.clone(),
        target,
        bought: 0,
        next_step_at: Instant::now(),
    });
    state.push_info_toast(format!("Bắt đầu Auto mua: {item_name} (x{target})"));
}

/// Stops any active Shop Auto Buy task.
pub fn stop_auto_buy(state: &mut GameState, reason: Option<&str>) {
    if let Some(task) = state.mod_config.auto_buy.take() {
        if let Some(msg) = reason {
            state.push_info_toast(format!("{msg} ({}/{} {})", task.bought, task.target, task.item_name));
        }
    }
}

/// Inspects server notices (`cmd -25`) to halt Shop Auto Buy on insufficient funds or full bag.
pub fn on_server_notice(state: &mut GameState, text: &str) {
    if state.mod_config.auto_buy.is_none() {
        return;
    }
    let lower = text.to_lowercase();
    let should_stop = lower.contains("không đủ")
        || lower.contains("hành trang đầy")
        || lower.contains("rương đầy")
        || lower.contains("đầy hành trang")
        || lower.contains("hết chỗ")
        || lower.contains("giới hạn")
        || lower.contains("không thể mua")
        || lower.contains("không bán");
    if should_stop {
        stop_auto_buy(state, Some("Đã dừng Auto mua"));
    }
}

/// Runs timed auto-use, continuous auto-open, auto-discard, and shop auto-buy ticks from `run_auto_mod_tick`.
pub fn tick_auto_items(state: &mut GameState, net: &mut NetworkSession) {
    if state.player.dead {
        state.mod_config.auto_buy = None;
        return;
    }
    if state.map.is_loading {
        return;
    }
    let now = Instant::now();

    // 0. Shop Auto Buy (quantity-bounded)
    tick_auto_buy(state, net, now);

    // 1. Timed buff items (Cuồng nộ, Bổ huyết, Bổ khí, Giáp xên, Ẩn danh, Máy dò, Thức ăn, etc.)
    tick_auto_timed_uses(state, net, now);

    // 2. Continuous auto-open items (CSKB 380, Capsule 2, reward boxes...)
    if state.mod_config.xmap_target.is_none()
        && state.pending_item_confirmation.is_none()
        && state.npc_dialog.is_none()
    {
        tick_auto_open_items(state, net, now);
    }

    // 3. Auto-discard non-SKH equipment (pause in home maps 21..=23 where server forbids discard)
    if state.mod_config.auto_discard_non_skh
        && !matches!(state.map.map_id, 21..=23)
        && state.pending_item_confirmation.is_none()
        && state.trade.partner_id.is_none()
    {
        tick_auto_discard(state, net, now);
    }
}

fn tick_auto_buy(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.auto_buy.as_mut() else {
        return;
    };
    if now < task.next_step_at {
        return;
    }
    if task.bought >= task.target {
        let done = state.mod_config.auto_buy.take().unwrap();
        state.push_info_toast(format!(
            "Đã Auto mua xong {}/{} {}",
            done.bought, done.target, done.item_name
        ));
        return;
    }
    let packet = crate::protocol::build_buy_shop_item(task.purchase_type, task.item_id);
    if !net.send(packet) {
        stop_auto_buy(state, Some("Mất kết nối, dừng Auto mua"));
        return;
    }
    task.bought += 1;
    task.next_step_at = now + Duration::from_millis(220);
    if task.bought >= task.target {
        let done = state.mod_config.auto_buy.take().unwrap();
        state.push_info_toast(format!(
            "Đã Auto mua xong {}/{} {}",
            done.bought, done.target, done.item_name
        ));
    }
}

fn tick_auto_timed_uses(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if state.mod_config.auto_timed_uses.is_empty() {
        return;
    }

    let mut finished_notices: Vec<String> = Vec::new();
    let mut to_remove: Vec<i16> = Vec::new();
    let mut use_request: Option<(usize, i16)> = None;

    for idx in 0..state.mod_config.auto_timed_uses.len() {
        let entry = &state.mod_config.auto_timed_uses[idx];
        let tid = entry.template_id;
        let icon_id = entry
            .icon_id
            .or_else(|| resolved_timed_icon(tid, state));
        let active_rem = active_buff_remaining_secs(state, icon_id);

        if active_rem > 2 {
            let entry_mut = &mut state.mod_config.auto_timed_uses[idx];
            entry_mut.icon_id = icon_id;
            entry_mut.saw_active_buff = true;
            entry_mut.next_use_at = now + Duration::from_secs(active_rem);
            continue;
        }

        let entry = &state.mod_config.auto_timed_uses[idx];
        let expired_from_buff = entry.saw_active_buff && active_rem == 0;
        let timer_due = now >= entry.next_use_at;
        let cooldown_ok = entry
            .last_attempt_at
            .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(4));

        if !(expired_from_buff || timer_due) || !cooldown_ok {
            continue;
        }

        if let Some(slot) = first_bag_slot_for_template(state, tid) {
            if use_request.is_none() {
                use_request = Some((slot, tid));
                let entry_mut = &mut state.mod_config.auto_timed_uses[idx];
                entry_mut.last_attempt_at = Some(now);
                entry_mut.saw_active_buff = false;
                entry_mut.next_use_at = now + Duration::from_secs(entry_mut.interval_secs);
            }
        } else {
            to_remove.push(tid);
            finished_notices.push(format!(
                "Hết {} — đã tắt Auto sử dụng",
                item_display_name(state, tid)
            ));
        }
    }

    if !to_remove.is_empty() {
        state
            .mod_config
            .auto_timed_uses
            .retain(|entry| !to_remove.contains(&entry.template_id));
    }
    for notice in finished_notices {
        state.push_info_toast(notice);
    }

    if let Some((slot, _tid)) = use_request {
        if let Ok(slot_i8) = i8::try_from(slot) {
            net.send(build_use_bag_item(slot_i8));
        }
    }
}

fn tick_auto_open_items(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if state.mod_config.auto_open_items.is_empty()
        || now.saturating_duration_since(state.mod_config.last_auto_open_step)
            < Duration::from_millis(350)
    {
        return;
    }
    state.mod_config.last_auto_open_step = now;

    let mut stop_tid: Option<(i16, String)> = None;
    let mut use_slot: Option<usize> = None;

    for idx in 0..state.mod_config.auto_open_items.len() {
        let tid = state.mod_config.auto_open_items[idx].template_id;
        let qty = bag_item_total_qty(state, tid);
        if qty <= 0 {
            stop_tid = Some((
                tid,
                format!("Đã mở hết {} — tắt Auto mở", item_display_name(state, tid)),
            ));
            break;
        }
        let entry = &mut state.mod_config.auto_open_items[idx];
        if qty < entry.last_total_qty {
            entry.last_total_qty = qty;
            entry.stalled_attempts = 0;
        } else if entry.stalled_attempts >= 5 {
            stop_tid = Some((
                tid,
                format!(
                    "Dừng Auto mở {} (hành trang đầy hoặc không thể mở)",
                    item_display_name(state, tid)
                ),
            ));
            break;
        } else {
            entry.last_total_qty = qty;
            entry.stalled_attempts = entry.stalled_attempts.saturating_add(1);
        }

        if let Some(slot) = first_bag_slot_for_template(state, tid) {
            use_slot = Some(slot);
            break;
        }
    }

    if let Some((tid, notice)) = stop_tid {
        state
            .mod_config
            .auto_open_items
            .retain(|entry| entry.template_id != tid);
        state.push_info_toast(notice);
        return;
    }

    if let Some(slot) = use_slot.and_then(|s| i8::try_from(s).ok()) {
        net.send(build_use_bag_item(slot));
    }
}

fn tick_auto_discard(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let min_interval = match state.mod_config.last_discard_attempt {
        Some((_, _, _, attempts)) if attempts >= 3 => Duration::from_secs(3),
        _ => Duration::from_millis(280),
    };
    if now.saturating_duration_since(state.mod_config.last_discard_step) < min_interval {
        return;
    }

    let Some((slot, tid, hash)) = pick_next_discard_slot(state) else {
        state.mod_config.last_discard_attempt = None;
        return;
    };

    let Ok(slot_i8) = i8::try_from(slot) else {
        return;
    };
    state.mod_config.last_discard_step = now;
    let attempts = match state.mod_config.last_discard_attempt {
        Some((prev_slot, prev_tid, prev_hash, prev_count))
            if prev_slot == slot && prev_tid == tid && prev_hash == hash =>
        {
            prev_count.saturating_add(1)
        }
        _ => 1,
    };
    state.mod_config.last_discard_attempt = Some((slot, tid, hash, attempts));
    net.send(build_drop_bag_item(slot_i8));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ItemOptionTemplate, ItemOptionValue, ItemTimeEntry};

    fn state_with_templates() -> GameState {
        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        // Equipment templates (types 0..=4)
        state.item_templates.insert(
            0,
            ItemTemplate {
                id: 0,
                item_type: 0,
                name: "Áo vải 3 lỗ".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            6,
            ItemTemplate {
                id: 6,
                item_type: 1,
                name: "Quần vải đen".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            555,
            ItemTemplate {
                id: 555,
                item_type: 0,
                name: "Áo Thần Linh".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            650,
            ItemTemplate {
                id: 650,
                item_type: 0,
                name: "Áo Hủy Diệt".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            1048,
            ItemTemplate {
                id: 1048,
                item_type: 0,
                name: "Áo Thiên Sứ".to_owned(),
                ..Default::default()
            },
        );
        // Non-equipment templates
        state.item_templates.insert(
            380,
            ItemTemplate {
                id: 380,
                item_type: 27,
                name: "Viên Capsule kì bí".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            381,
            ItemTemplate {
                id: 381,
                item_type: 29,
                name: "Cuồng nộ".to_owned(),
                icon_id: 2754,
                ..Default::default()
            },
        );
        state.item_templates.insert(
            1817,
            ItemTemplate {
                id: 1817,
                item_type: 5,
                name: "Cải trang Luffy Gear 4".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            193,
            ItemTemplate {
                id: 193,
                item_type: 27,
                name: "Viên Capsule".to_owned(),
                ..Default::default()
            },
        );
        state.item_option_templates.push(ItemOptionTemplate {
            id: 127,
            name: "Set Thên Xin Hăng".to_owned(),
            option_type: 0,
        });
        state
    }

    fn make_item(slot: usize, template_id: i16, options: Vec<(u16, u16)>) -> ItemEntry {
        ItemEntry {
            slot,
            template_id,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: options
                .into_iter()
                .map(|(option_id, param)| ItemOptionValue { option_id, param })
                .collect(),
        }
    }

    #[test]
    fn timed_item_classification_only_matches_server_timed_items() {
        let state = state_with_templates();
        // Cuồng nộ = 10 min, icon 2754
        let rage = timed_item_spec(381).expect("Cuồng nộ is timed");
        assert_eq!(rage.duration_secs, 600);
        assert_eq!(rage.fixed_icon_id, Some(2_754));
        // Bổ huyết / Bổ khí / Giáp xên / Ẩn danh / Siêu cấp
        for id in [382, 383, 384, 385, 1150, 1151, 1152, 1153, 1154] {
            assert_eq!(timed_item_spec(id).unwrap().duration_secs, 600);
        }
        // Máy dò Capsule & Capsule 2 = 30 min
        assert_eq!(timed_item_spec(379).unwrap().duration_secs, 1_800);
        assert_eq!(timed_item_spec(1805).unwrap().duration_secs, 1_800);
        // Non-timed items MUST return None
        for id in [0, 6, 13, 193, 194, 380, 454, 457, 555, 1804, 1817] {
            assert!(timed_item_spec(id).is_none(), "item {id} must not be timed");
        }
        // CSKB & Capsule 2 are continuous auto-openable, NOT timed
        assert!(is_auto_openable_item(380, state.item_templates.get(&380)));
        assert!(is_auto_openable_item(1804, None));
        assert!(is_auto_openable_item(1732, None));
        assert!(!is_auto_openable_item(381, state.item_templates.get(&381)));
        assert!(!is_auto_openable_item(193, state.item_templates.get(&193)));
        assert!(!is_auto_openable_item(0, state.item_templates.get(&0)));
    }

    #[test]
    fn discard_filter_protects_skh_costumes_endgame_and_respects_god_toggle() {
        let state = state_with_templates();
        let normal_shirt = make_item(0, 0, vec![(47, 5)]);
        let skh_shirt = make_item(1, 0, vec![(47, 5), (127, 0), (139, 0)]);
        let god_shirt = make_item(2, 555, vec![(47, 900)]);
        let skh_god_shirt = make_item(3, 555, vec![(47, 900), (133, 0), (136, 0)]);
        let huy_diet = make_item(4, 650, vec![(47, 1500)]);
        let thien_su = make_item(5, 1048, vec![(47, 2500)]);
        let costume = make_item(6, 1817, vec![(50, 35)]);
        let cskb = make_item(7, 380, vec![]);

        // With allow_god = false
        assert!(is_non_skh_discard_candidate(&normal_shirt, &state, false));
        assert!(!is_non_skh_discard_candidate(&skh_shirt, &state, false));
        assert!(!is_non_skh_discard_candidate(&god_shirt, &state, false));
        assert!(!is_non_skh_discard_candidate(&skh_god_shirt, &state, false));
        assert!(!is_non_skh_discard_candidate(&huy_diet, &state, false));
        assert!(!is_non_skh_discard_candidate(&thien_su, &state, false));
        assert!(!is_non_skh_discard_candidate(&costume, &state, false));
        assert!(!is_non_skh_discard_candidate(&cskb, &state, false));

        // With allow_god = true: non-SKH Đồ Thần Linh IS discarded, SKH Đồ Thần Linh & Hủy Diệt/Thiên Sứ still protected!
        assert!(is_non_skh_discard_candidate(&god_shirt, &state, true));
        assert!(!is_non_skh_discard_candidate(&skh_god_shirt, &state, true));
        assert!(!is_non_skh_discard_candidate(&huy_diet, &state, true));
        assert!(!is_non_skh_discard_candidate(&thien_su, &state, true));
    }

    #[test]
    fn pickup_only_mode_protects_existing_bag_and_discards_only_new_loot() {
        let mut state = state_with_templates();
        state.player.inventory = vec![
            Some(make_item(0, 0, vec![(47, 5)])),
            Some(make_item(1, 555, vec![(47, 880)])),
            None,
            None,
        ];

        // Turn ON in default pickup-only mode
        state.mod_config.auto_discard_existing_bag = false;
        set_auto_discard_enabled(&mut state, true);
        assert!(pick_next_discard_slot(&mut state).is_none());

        // Turning on "Vứt đồ Thần Linh" in pickup-only mode still protects pre-existing DTL in slot 1!
        set_auto_discard_god_items(&mut state, true);
        assert!(pick_next_discard_slot(&mut state).is_none());

        // Now player loots a brand-new identical shirt into slot 2 -> MUST pick slot 2 (leaving slot 0 intact!)
        state.player.inventory[2] = Some(make_item(2, 0, vec![(47, 5)]));
        let picked = pick_next_discard_slot(&mut state).expect("new duplicate loot should discard");
        assert_eq!(picked.0, 2);

        // Once slot 2 is dropped, slot 0 remains protected
        state.player.inventory[2] = None;
        assert!(pick_next_discard_slot(&mut state).is_none());

        // Switching to "Vứt ngay trong hành trang" immediately targets remaining non-SKH gear (slot 1 then slot 0)
        set_auto_discard_existing_bag(&mut state, true);
        let first_sweep = pick_next_discard_slot(&mut state).expect("immediate sweep targets slot 1");
        assert_eq!(first_sweep.0, 1);
        state.player.inventory[1] = None;
        let second_sweep = pick_next_discard_slot(&mut state).expect("immediate sweep targets slot 0");
        assert_eq!(second_sweep.0, 0);
    }

    #[test]
    fn hidden_activation_set_filter_never_discards_sets_even_with_saved_selection() {
        use nro_protocol::MessageWriter;

        let bag = |slots: &[Option<ItemEntry>]| {
            let mut writer = MessageWriter::new();
            writer.write_u8(0);
            writer.write_u8(slots.len().try_into().unwrap());
            for item in slots {
                let Some(item) = item else {
                    writer.write_i16(-1);
                    continue;
                };
                writer.write_i16(item.template_id);
                writer.write_i64(item.quantity);
                writer.write_utf(&item.info).unwrap();
                writer.write_utf(&item.content).unwrap();
                writer.write_u8(item.options.len().try_into().unwrap());
                for option in &item.options {
                    writer.write_u8(255);
                    writer.write_u16(option.option_id);
                    writer.write_u16(option.param);
                }
            }
            writer.into_message(-36)
        };
        let pickup = |id| {
            let mut writer = MessageWriter::new();
            writer.write_i16(id);
            writer.write_utf("").unwrap();
            writer.write_i16(1);
            writer.into_message(-20)
        };
        let mut assets = crate::assets::AssetStore::discover(2);
        let mut net = NetworkSession::default();
        let mut dispatch = |state: &mut GameState, packet: &nro_protocol::Message| {
            crate::controller::dispatch_server_message(state, &mut assets, &mut net, packet);
        };
        let mut state = state_with_templates();
        state.player.inventory = vec![
            None,
            Some(make_item(1, 0, vec![(129, 0), (141, 0)])),
            None,
            None,
            Some(make_item(4, 0, vec![(273, 0), (274, 0)])),
        ];
        set_auto_discard_enabled(&mut state, true);
        toggle_auto_discard_set(&mut state, 273);
        assert!(pick_next_discard_slot(&mut state).is_none());
        set_auto_discard_existing_bag(&mut state, true);
        assert!(pick_next_discard_slot(&mut state).is_none());
        for id in 7..=10 {
            state.map.items.push(crate::state::MapItemEntity {
                item_map_id: id,
                template_id: 0,
                ..Default::default()
            });
        }
        let mut slots = state.player.inventory.clone();
        slots[0] = Some(make_item(0, 0, vec![(273, 0), (274, 0)]));
        dispatch(&mut state, &bag(&slots));
        assert!(pick_next_discard_slot(&mut state).is_none());
        // A pickup confirmation cannot claim a stale addition across another packet.
        dispatch(&mut state, &nro_protocol::Message::new(100, Vec::new()));
        dispatch(&mut state, &pickup(7));
        assert!(pick_next_discard_slot(&mut state).is_none());

        slots[2] = Some(make_item(2, 0, vec![(273, 0), (102, 1)]));
        dispatch(&mut state, &bag(&slots));
        dispatch(&mut state, &pickup(8));
        assert!(pick_next_discard_slot(&mut state).is_none());

        slots[3] = Some(make_item(3, 0, vec![(273, 0), (274, 0)]));
        dispatch(&mut state, &bag(&slots));
        dispatch(&mut state, &pickup(9));
        slots[2] = None;
        dispatch(&mut state, &bag(&slots));
        slots[2] = Some(make_item(2, 0, vec![(276, 0)]));
        dispatch(&mut state, &bag(&slots));
        dispatch(&mut state, &pickup(10));
        assert!(pick_next_discard_slot(&mut state).is_none());
        slots[3] = None;
        dispatch(&mut state, &bag(&slots));
        assert!(pick_next_discard_slot(&mut state).is_none());
        set_auto_discard_existing_bag(&mut state, false);
        assert!(pick_next_discard_slot(&mut state).is_none());
        toggle_auto_discard_set(&mut state, 273);
        assert!(pick_next_discard_slot(&mut state).is_none());
        toggle_auto_discard_set(&mut state, 273);
        assert!(pick_next_discard_slot(&mut state).is_none());

        slots[3] = Some(make_item(3, 0, vec![(273, 0), (274, 0)]));
        state.map.items.push(crate::state::MapItemEntity {
            item_map_id: 11,
            template_id: 0,
            ..Default::default()
        });
        dispatch(&mut state, &bag(&slots));
        dispatch(&mut state, &pickup(11));
        assert!(pick_next_discard_slot(&mut state).is_none());
        slots[3] = Some(make_item(3, 0, vec![(47, 5)]));
        dispatch(&mut state, &bag(&slots));
        assert_eq!(pick_next_discard_slot(&mut state).map(|entry| entry.0), Some(3));
        slots[3] = None;
        dispatch(&mut state, &bag(&slots));
        state.reset_session_state();
        assert!(pick_next_discard_slot(&mut state).is_none());
    }

    #[test]
    fn toggle_auto_timed_waits_when_buff_already_active_and_reuses_after_expiry() {
        let mut state = state_with_templates();
        let mut net = NetworkSession::default();
        state.player.inventory = vec![Some(ItemEntry {
            slot: 0,
            template_id: 381,
            quantity: 5,
            ..Default::default()
        })];
        // Buff already active with 300s left
        state.item_times.push(ItemTimeEntry {
            icon_id: 2_754,
            duration_secs: 300,
            updated_at: Instant::now(),
        });

        assert!(toggle_auto_timed_use(&mut state, &mut net, 381, Some(0)));
        assert_eq!(state.mod_config.auto_timed_uses.len(), 1);
        assert!(state.mod_config.auto_timed_uses[0].saw_active_buff);
        assert!(state.mod_config.auto_timed_uses[0].last_attempt_at.is_none());

        // Toggling again turns it off
        assert!(!toggle_auto_timed_use(&mut state, &mut net, 381, Some(0)));
        assert!(state.mod_config.auto_timed_uses.is_empty());
    }

    #[test]
    fn toggle_auto_open_works_for_cskb_and_stops_when_empty_or_stalled() {
        let mut state = state_with_templates();
        let mut net = NetworkSession::default();
        state.player.inventory = vec![Some(ItemEntry {
            slot: 0,
            template_id: 380,
            quantity: 3,
            ..Default::default()
        })];

        // Non-openable item rejected
        assert!(!toggle_auto_open(&mut state, 0));
        assert!(state.mod_config.auto_open_items.is_empty());

        // CSKB accepted
        assert!(toggle_auto_open(&mut state, 380));
        assert_eq!(state.mod_config.auto_open_items.len(), 1);
        assert!(state.mod_config.any_auto_active());

        // Empty bag stops auto-open automatically on next tick
        state.player.inventory[0] = None;
        state.mod_config.last_auto_open_step = Instant::now() - Duration::from_secs(1);
        tick_auto_open_items(&mut state, &mut net, Instant::now());
        assert!(state.mod_config.auto_open_items.is_empty());
    }

    #[test]
    fn mod_prefs_round_trips_discard_preferences_without_auto_enabling_discard() {
        let mut cfg = crate::state::ModConfig::default();
        cfg.auto_discard_non_skh = true;
        cfg.auto_discard_god_items = true;
        cfg.auto_discard_existing_bag = true;
        cfg.auto_discard_sets.extend([127, 273]);
        let saved = crate::rms::format_mod_prefs(&cfg);

        let mut restored = crate::state::ModConfig::default();
        crate::rms::parse_mod_prefs(&saved, &mut restored);
        assert!(!restored.auto_discard_non_skh);
        assert!(restored.auto_discard_god_items);
        assert!(restored.auto_discard_existing_bag);
        assert_eq!(restored.auto_discard_sets, cfg.auto_discard_sets);
    }

    #[test]
    fn shop_auto_buy_sends_exact_quantity_and_stops_on_server_rejection() {
        let mut state = state_with_templates();
        let (mut net, sent) = NetworkSession::recording();
        start_auto_buy(&mut state, 0, 381, "Cuồng nộ".to_owned(), 3);
        assert!(state.mod_config.any_auto_active());

        for step in 0..3 {
            if let Some(task) = state.mod_config.auto_buy.as_mut() {
                task.next_step_at = Instant::now() - Duration::from_secs(1);
            }
            tick_auto_items(&mut state, &mut net);
            if step < 2 {
                assert!(state.mod_config.auto_buy.is_some());
            }
        }
        assert!(state.mod_config.auto_buy.is_none());
        let packets: Vec<_> = sent.try_iter().collect();
        assert_eq!(packets.len(), 3);
        assert!(packets
            .iter()
            .all(|pkt| *pkt == crate::protocol::build_buy_shop_item(0, 381)));

        start_auto_buy(&mut state, 1, 380, "CSKB".to_owned(), 50);
        on_server_notice(&mut state, "Hành trang đầy, không thể mua thêm");
        assert!(state.mod_config.auto_buy.is_none());
    }
}
