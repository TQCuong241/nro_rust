use crate::clock::Instant;
use std::time::Duration;

use crate::{
    auto_items::{
        is_endgame_protected_equipment, is_god_equipment, is_skh_equipment, item_spl_stars,
        item_star_slots,
    },
    network::NetworkSession,
    protocol::{
        build_change_zone, build_clan_ask_pea, build_clan_donate, build_confirm_npc,
        build_magic_tree, build_open_npc, build_sale_item, build_trade, build_transfer_item,
    },
    state::{ActivePanel, GameState, ItemEntry, ScreenMode},
    xmap,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoTradeFilter {
    pub include_gold: bool,
    pub keep_gold: i64,
    pub include_gold_bars: bool,
    pub include_skh: bool,
    pub include_god: bool,
    pub include_star4: bool,
    pub include_dragon_balls: bool,
    pub custom_template_ids: Vec<i16>,
}

impl Default for AutoTradeFilter {
    fn default() -> Self {
        Self {
            include_gold: false,
            keep_gold: 10_000_000,
            include_gold_bars: true,
            include_skh: true,
            include_god: true,
            include_star4: true,
            include_dragon_balls: true,
            custom_template_ids: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum AutoTradePhase {
    TravelToTrade,
    WaitPartner,
    AddingItems { added_count: usize, gold_sent: bool },
    WaitConfirm,
    Returning,
}

#[derive(Clone, Debug)]
pub struct AutoTradeTask {
    pub is_receiver: bool,
    pub receiver_name: String,
    pub receiver_player_id: Option<i32>,
    pub trade_map_id: i32,
    pub trade_zone_id: i8,
    pub filter: AutoTradeFilter,
    pub return_after: bool,
    pub return_map_id: i32,
    pub return_zone_id: i8,
    pub prev_auto_attack: bool,
    pub prev_auto_goback: bool,
    pub phase: AutoTradePhase,
    pub last_step: Instant,
    pub last_invite_at: Option<Instant>,
    pub added_slots: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoSellPhase {
    TravelToShop,
    OpenShop,
    Selling,
    Returning,
}

#[derive(Clone, Debug)]
pub struct AutoSellTask {
    pub shop_map_id: i32,
    pub shop_npc_id: i16,
    pub return_map_id: i32,
    pub return_zone_id: i8,
    pub prev_auto_attack: bool,
    pub prev_auto_goback: bool,
    pub phase: AutoSellPhase,
    pub last_step: Instant,
    pub stall_count: u8,
}

/// True if an equipment item should be protected & auto-stored into Box:
/// 4★+, embedded SPL, Đồ Thần Linh, Set Kích Hoạt, or Hủy Diệt/Thiên Sứ.
#[must_use]
pub fn is_vip_store_candidate(item: &ItemEntry, state: &GameState) -> bool {
    if item.quantity <= 0 || matches!(item.template_id, 457 | 1705) {
        return false;
    }
    let Some(tpl) = state.item_templates.get(&item.template_id) else {
        return false;
    };
    if !matches!(tpl.item_type, 0..=4) {
        return false;
    }
    item_star_slots(item) >= 4
        || item_spl_stars(item) > 0
        || is_god_equipment(item, state)
        || is_skh_equipment(item, state)
        || is_endgame_protected_equipment(item, state)
}

/// True if a bag item is trash equipment under 4★ (safe to sell at NPC shop).
#[must_use]
pub fn is_trash_under_4star_sell_candidate(item: &ItemEntry, state: &GameState) -> bool {
    if item.quantity <= 0 || item.template_id == 570 {
        return false;
    }
    if item.options.iter().any(|o| o.option_id == 93 && o.param > 0) {
        return false;
    }
    let Some(tpl) = state.item_templates.get(&item.template_id) else {
        return false;
    };
    if !matches!(tpl.item_type, 0..=4) {
        return false;
    }
    if item_star_slots(item) >= 4
        || item_spl_stars(item) > 0
        || is_god_equipment(item, state)
        || is_skh_equipment(item, state)
        || is_endgame_protected_equipment(item, state)
    {
        return false;
    }
    true
}

/// Server-matched tradeability check (`server/crates/nro-services/src/trade.rs:278-293`).
#[must_use]
pub fn is_item_server_tradeable(item: &ItemEntry, state: &GameState) -> bool {
    if item.quantity <= 0 || matches!(item.template_id, 454 | 570 | 590 | 921) {
        return false;
    }
    if item.options.iter().any(|o| o.option_id == 30) {
        return false;
    }
    let Some(tpl) = state.item_templates.get(&item.template_id) else {
        return false;
    };
    !matches!(tpl.item_type, 5 | 6 | 7 | 8 | 11 | 13 | 22 | 23 | 24 | 28 | 31 | 32)
}

/// Whether `item` matches the user's Auto Trade collection filter AND is server-tradeable.
#[must_use]
pub fn matches_trade_filter(
    item: &ItemEntry,
    state: &GameState,
    filter: &AutoTradeFilter,
) -> bool {
    if !is_item_server_tradeable(item, state) {
        return false;
    }
    if filter.include_gold_bars && item.template_id == 457 {
        return true;
    }
    if filter.include_dragon_balls && matches!(item.template_id, 14..=20) {
        return true;
    }
    if filter.include_skh && is_skh_equipment(item, state) {
        return true;
    }
    if filter.include_god && is_god_equipment(item, state) {
        return true;
    }
    if filter.include_star4
        && state
            .item_templates
            .get(&item.template_id)
            .is_some_and(|t| matches!(t.item_type, 0..=4))
        && (item_star_slots(item) >= 4 || item_spl_stars(item) > 0)
    {
        return true;
    }
    if filter.custom_template_ids.contains(&item.template_id) {
        return true;
    }
    false
}

/// Returns `(shop_map_id, shop_npc_id)` matching the player's planet on `Nro Chill`.
#[must_use]
pub const fn gender_shop_map_and_npc(gender: i8) -> (i32, i16) {
    match gender {
        1 => (7, 8),  // Làng Mori -> Dende
        2 => (14, 9), // Làng Kakarot -> Appule
        _ => (0, 7),  // Làng Aru -> Bulma
    }
}

/// Starts a one-shot sell trip for `<4★` trash items (and returns to previous map afterward).
pub fn start_sell_trash_trip(state: &mut GameState) -> bool {
    if state.mod_config.auto_sell_task.is_some() || state.mod_config.auto_trade_task.is_some() {
        return false;
    }
    let has_trash = state
        .player
        .inventory
        .iter()
        .flatten()
        .any(|it| is_trash_under_4star_sell_candidate(it, state));
    if !has_trash {
        return false;
    }
    let (shop_map_id, shop_npc_id) = gender_shop_map_and_npc(state.player.gender);
    let prev_auto_attack = state.mod_config.auto_attack;
    let prev_auto_goback = state.mod_config.auto_goback;
    state.mod_config.auto_attack = false;
    state.mod_config.auto_goback = false;
    state.mod_config.auto_sell_task = Some(AutoSellTask {
        shop_map_id,
        shop_npc_id,
        return_map_id: state.map.map_id,
        return_zone_id: state.map.zone_id,
        prev_auto_attack,
        prev_auto_goback,
        phase: if state.shop.is_some() {
            AutoSellPhase::Selling
        } else if state.map.map_id == shop_map_id {
            AutoSellPhase::OpenShop
        } else {
            AutoSellPhase::TravelToShop
        },
        last_step: Instant::now() - Duration::from_secs(2),
        stall_count: 0,
    });
    state.push_info_toast("Đang đi bán trang bị rác dưới 4 sao...".to_owned());
    true
}

/// Starts Auto Trade Receiver mode on the chosen non-home map/zone.
pub fn start_auto_trade_receive(state: &mut GameState, map_id: i32, zone_id: i8) {
    let safe_map = if matches!(map_id, 21..=23) { 5 } else { map_id };
    let prev_auto_attack = state.mod_config.auto_attack;
    let prev_auto_goback = state.mod_config.auto_goback;
    state.mod_config.auto_attack = false;
    state.mod_config.auto_goback = false;
    state.mod_config.auto_trade_task = Some(AutoTradeTask {
        is_receiver: true,
        receiver_name: String::new(),
        receiver_player_id: None,
        trade_map_id: safe_map,
        trade_zone_id: zone_id,
        filter: AutoTradeFilter::default(),
        return_after: false,
        return_map_id: state.map.map_id,
        return_zone_id: state.map.zone_id,
        prev_auto_attack,
        prev_auto_goback,
        phase: AutoTradePhase::TravelToTrade,
        last_step: Instant::now() - Duration::from_secs(2),
        last_invite_at: None,
        added_slots: Vec::new(),
    });
    state.push_info_toast(format!(
        "Bật Acc Nhận Giao Dịch tại Map {safe_map} Khu {zone_id}"
    ));
}

/// Starts Auto Trade Sender mode: goes to `(map_id, zone_id)`, delivers matching items/gold
/// to the receiver account, then returns to previous map & resumes farming.
#[allow(clippy::too_many_arguments)]
pub fn start_auto_trade_send(
    state: &mut GameState,
    receiver_name: String,
    receiver_player_id: Option<i32>,
    map_id: i32,
    zone_id: i8,
    filter: AutoTradeFilter,
    return_after: bool,
) {
    let safe_map = if matches!(map_id, 21..=23) { 5 } else { map_id };
    let prev_auto_attack = state.mod_config.auto_attack;
    let prev_auto_goback = state.mod_config.auto_goback;
    let return_map_id = state.mod_config.goback_map_id.unwrap_or(state.map.map_id);
    let return_zone_id = state.mod_config.goback_zone_id.unwrap_or(state.map.zone_id);
    state.mod_config.auto_attack = false;
    state.mod_config.auto_goback = false;
    state.mod_config.auto_trade_task = Some(AutoTradeTask {
        is_receiver: false,
        receiver_name: receiver_name.clone(),
        receiver_player_id,
        trade_map_id: safe_map,
        trade_zone_id: zone_id,
        filter,
        return_after,
        return_map_id,
        return_zone_id,
        prev_auto_attack,
        prev_auto_goback,
        phase: AutoTradePhase::TravelToTrade,
        last_step: Instant::now() - Duration::from_secs(2),
        last_invite_at: None,
        added_slots: Vec::new(),
    });
    state.push_info_toast(format!(
        "Đang đi gom đồ giao dịch cho {receiver_name} tại Map {safe_map} Khu {zone_id}"
    ));
}

pub fn stop_auto_trade_and_sell(state: &mut GameState) {
    if let Some(task) = state.mod_config.auto_trade_task.take() {
        state.mod_config.auto_attack = task.prev_auto_attack;
        state.mod_config.auto_goback = task.prev_auto_goback;
    }
    if let Some(task) = state.mod_config.auto_sell_task.take() {
        state.mod_config.auto_attack = task.prev_auto_attack;
        state.mod_config.auto_goback = task.prev_auto_goback;
    }
}

/// True when an exclusive logistics task (Auto Trade or Auto Sell trip) currently owns movement.
#[must_use]
pub fn is_logistics_busy(state: &GameState) -> bool {
    state.mod_config.auto_trade_task.is_some() || state.mod_config.auto_sell_task.is_some()
}

/// Master tick for all Wave 2 automation systems (called from `run_auto_mod_tick`).
pub fn tick_wave2_automation(state: &mut GameState, net: &mut NetworkSession) {
    if state.screen != ScreenMode::Game || state.player.dead || state.map.is_loading {
        return;
    }
    let now = Instant::now();

    // 1. Auto Trade task takes highest priority while active
    if state.mod_config.auto_trade_task.is_some() {
        tick_auto_trade(state, net, now);
        return;
    }

    // 2. Auto Sell <4★ trip
    if state.mod_config.auto_sell_task.is_some() {
        tick_auto_sell_task(state, net, now);
        return;
    }

    // 3. Auto Harvest Magic Tree beans (Thu đậu)
    if state.mod_config.auto_harvest_beans {
        tick_auto_harvest_beans(state, net, now);
    }

    // 4. Auto Clan Bean Donate (Cho đậu) & Ask (Xin đậu)
    if state.mod_config.auto_donate_beans {
        tick_auto_donate_beans(state, net, now);
    }
    if state.mod_config.auto_ask_beans {
        tick_auto_ask_beans(state, net, now);
    }

    // 5. Auto Attack / Feed Bean when Pet calls ("Đệ hỏi")
    if state.mod_config.auto_attack_on_pet_call {
        tick_pet_call_farm(state, net, now);
    }

    // 6. Auto Protect & Store VIP items (4★+, SPL, Đồ Thần Linh, SKH) into Box
    if state.mod_config.auto_store_vip_to_box && state.trade.partner_id.is_none() {
        tick_auto_store_vip(state, net, now);
    }

    // 7. Auto Sell trash <4★ trigger when bag fills up (or already in an open shop)
    if state.mod_config.auto_sell_trash_under_4star && state.trade.partner_id.is_none() {
        tick_auto_sell_trigger(state, net, now);
    }
}

fn tick_auto_harvest_beans(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if now.saturating_duration_since(state.mod_config.last_harvest_bean_step)
        < Duration::from_secs(12)
    {
        return;
    }
    let should_harvest = match state.magic_tree.as_ref() {
        Some(tree) => !tree.upgrading && tree.current_peas > 0,
        None => matches!(state.map.map_id, 21..=23),
    };
    if should_harvest {
        state.mod_config.last_harvest_bean_step = now;
        state.mod_config.silent_magic_tree_harvest = true;
        // On Nro Chill, `cmd -34 [1]` opens magic tree context and `cmd 32 (4, 0)` harvests beans.
        net.send(build_magic_tree(1));
        net.send(build_confirm_npc(4, 0));
    } else if state.magic_tree.is_some()
        && now.saturating_duration_since(state.mod_config.last_harvest_bean_step)
            >= Duration::from_secs(45)
    {
        state.mod_config.last_harvest_bean_step = now;
        net.send(build_magic_tree(2));
    }
}

fn tick_auto_donate_beans(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if state.trade.partner_id.is_some()
        || now.saturating_duration_since(state.mod_config.last_donate_bean_step)
            < Duration::from_millis(1_400)
    {
        return;
    }
    let my_id = state.player.id;
    let target_msg_id = state.clan.my_clan.as_ref().and_then(|clan| {
        clan.messages
            .iter()
            .find(|m| m.msg_type == 1 && m.player_id != my_id && m.receive < m.max_cap)
            .map(|m| m.id)
    });
    let Some(msg_id) = target_msg_id else {
        return;
    };

    // Server `donate_clan_pea` takes beans from BOX (`box_items`)!
    let has_box_bean = state.player.box_items.iter().flatten().any(|item| {
        item.quantity > 0
            && state
                .item_templates
                .get(&item.template_id)
                .is_some_and(|t| t.item_type == 6)
    });
    state.mod_config.last_donate_bean_step = now;
    if !has_box_bean {
        // Move a bean stack from bag into box automatically so donation succeeds!
        let bag_bean_slot = state.player.inventory.iter().position(|slot| {
            slot.as_ref().is_some_and(|item| {
                item.quantity > 0
                    && state
                        .item_templates
                        .get(&item.template_id)
                        .is_some_and(|t| t.item_type == 6)
            })
        });
        if let Some(slot) = bag_bean_slot.and_then(|s| i8::try_from(s).ok()) {
            net.send(build_transfer_item(1, slot));
        }
        return;
    }
    net.send(build_clan_donate(msg_id));
}

fn tick_auto_ask_beans(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if state.clan.my_clan.is_none()
        || now.saturating_duration_since(state.mod_config.last_ask_bean_step)
            < Duration::from_secs(305)
    {
        return;
    }
    state.mod_config.last_ask_bean_step = now;
    net.send(build_clan_ask_pea());
}

fn tick_pet_call_farm(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some((msg, at)) = state.mod_config.pet_last_call.clone() else {
        return;
    };
    let elapsed = now.saturating_duration_since(at);
    if elapsed > Duration::from_secs(8) {
        state.mod_config.pet_last_call = None;
        return;
    }
    let lower = msg.to_lowercase();
    if (lower.contains("đậu") || lower.contains("dau"))
        && state
            .mod_config
            .last_bean_step
            .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(10))
    {
        let _ = crate::gameplay::use_senzu_bean(state, net);
    }
    let trigger_attack = lower.contains("đánh")
        || lower.contains("danh")
        || lower.contains("sư phụ")
        || lower.contains("su phu")
        || lower.contains("quái")
        || lower.contains("đậu");
    if trigger_attack
        && !state.mod_config.auto_attack
        && now.saturating_duration_since(state.mod_config.last_pet_attack_pulse)
            >= Duration::from_millis(650)
    {
        state.mod_config.last_pet_attack_pulse = now;
        if let Some(mob) = state
            .map
            .mobs
            .iter()
            .filter(|m| m.hp > 0 && !matches!(m.status, 0 | 1) && !(state.mod_config.avoid_super_mob && m.level_boss > 0))
            .min_by_key(|m| {
                (i32::from(state.player.x) - i32::from(m.x)).abs()
                    + (i32::from(state.player.y) - i32::from(m.y)).abs()
            })
            .cloned()
        {
            crate::gameplay::attack_mob_by_index(state, net, mob.index);
        }
    }
}

fn tick_auto_store_vip(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let wait = if state.mod_config.store_vip_stall_count >= 3 {
        Duration::from_secs(10)
    } else {
        Duration::from_millis(420)
    };
    if now.saturating_duration_since(state.mod_config.last_store_vip_step) < wait {
        return;
    }
    // Check highest slot first to minimize shifting
    let next_slot = (0..state.player.inventory.len()).rev().find(|&slot| {
        state.player.inventory[slot].as_ref().is_some_and(|item| {
            is_vip_store_candidate(item, state)
                && !crate::auto_items::is_confirmed_discard_pickup(state, slot, item)
        })
    });
    let Some(slot) = next_slot else {
        state.mod_config.store_vip_stall_count = 0;
        state.mod_config.last_store_vip_slot = None;
        return;
    };
    let Some(slot_i8) = i8::try_from(slot).ok() else {
        return;
    };
    let tid = state.player.inventory[slot]
        .as_ref()
        .map_or(-1, |it| it.template_id);
    if state.mod_config.last_store_vip_slot == Some((slot, tid)) {
        state.mod_config.store_vip_stall_count =
            state.mod_config.store_vip_stall_count.saturating_add(1);
    } else {
        state.mod_config.last_store_vip_slot = Some((slot, tid));
        state.mod_config.store_vip_stall_count = 1;
    }
    state.mod_config.last_store_vip_step = now;
    net.send(build_transfer_item(1, slot_i8));
}

fn tick_auto_sell_trigger(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    if now.saturating_duration_since(state.mod_config.last_sell_check) < Duration::from_millis(450) {
        return;
    }
    state.mod_config.last_sell_check = now;

    // If a shop is already open right now, sell matching <4★ trash directly without walking!
    if state.shop.is_some() {
        let slot = (0..state.player.inventory.len()).rev().find(|&s| {
            state.player.inventory[s]
                .as_ref()
                .is_some_and(|it| is_trash_under_4star_sell_candidate(it, state))
        });
        if let Some(slot_i16) = slot.and_then(|s| i16::try_from(s).ok()) {
            net.send(build_sale_item(1, 1, slot_i16));
        }
        return;
    }

    let trash_count = state
        .player
        .inventory
        .iter()
        .flatten()
        .filter(|it| is_trash_under_4star_sell_candidate(it, state))
        .count();
    let empty_slots = state
        .player
        .inventory
        .iter()
        .filter(|slot| slot.is_none())
        .count();
    if trash_count >= 6 || (empty_slots <= 2 && trash_count >= 1) {
        let _ = start_sell_trash_trip(state);
    }
}

fn tick_auto_sell_task(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.auto_sell_task.clone() else {
        return;
    };
    if now.saturating_duration_since(task.last_step) < Duration::from_millis(450) {
        return;
    }
    if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
        t.last_step = now;
    }

    match task.phase {
        AutoSellPhase::TravelToShop => {
            if state.map.map_id != task.shop_map_id {
                if state.mod_config.xmap_target != Some(task.shop_map_id) {
                    xmap::start_xmap(state, net, task.shop_map_id);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
                t.phase = AutoSellPhase::OpenShop;
            }
        }
        AutoSellPhase::OpenShop => {
            if state.shop.is_some() {
                if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
                    t.phase = AutoSellPhase::Selling;
                }
                return;
            }
            // If NPC menu opened (e.g., Bulma/Dende/Appule menu), confirm option 0 to open shop!
            if state
                .npc_dialog
                .as_ref()
                .is_some_and(|d| d.npc_id == task.shop_npc_id)
            {
                net.send(build_confirm_npc(task.shop_npc_id, 0));
                state.dismiss_npc_dialog();
                return;
            }
            if let Some(npc) = state
                .map
                .npcs
                .iter()
                .find(|n| i16::from(n.template_id) == task.shop_npc_id)
                .cloned()
            {
                xmap::fast_move_char(state, net, npc.x, npc.y);
                net.send(build_open_npc(task.shop_npc_id));
            } else if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
                t.stall_count = t.stall_count.saturating_add(1);
                if t.stall_count >= 6 {
                    t.phase = AutoSellPhase::Returning;
                }
            }
        }
        AutoSellPhase::Selling => {
            let next_slot = (0..state.player.inventory.len()).rev().find(|&s| {
                state.player.inventory[s]
                    .as_ref()
                    .is_some_and(|it| is_trash_under_4star_sell_candidate(it, state))
            });
            if let Some(slot_i16) = next_slot.and_then(|s| i16::try_from(s).ok()) {
                net.send(build_sale_item(1, 1, slot_i16));
                if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
                    t.stall_count = t.stall_count.saturating_add(1);
                    if t.stall_count >= 40 {
                        t.phase = AutoSellPhase::Returning;
                    }
                }
            } else {
                state.shop = None;
                if state.active_panel == ActivePanel::Shop {
                    state.active_panel = ActivePanel::None;
                }
                if let Some(t) = state.mod_config.auto_sell_task.as_mut() {
                    t.phase = AutoSellPhase::Returning;
                }
            }
        }
        AutoSellPhase::Returning => {
            if state.map.map_id != task.return_map_id {
                if state.mod_config.xmap_target != Some(task.return_map_id) {
                    xmap::start_xmap(state, net, task.return_map_id);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            if state.map.zone_id != task.return_zone_id {
                net.send(build_change_zone(task.return_zone_id));
                return;
            }
            let finished = state.mod_config.auto_sell_task.take().unwrap();
            state.mod_config.auto_attack = finished.prev_auto_attack;
            state.mod_config.auto_goback = finished.prev_auto_goback;
            state.push_info_toast("Đã bán xong rác dưới 4★ và quay lại map cũ!".to_owned());
        }
    }
}

fn find_receiver_in_zone(state: &GameState, task: &AutoTradeTask) -> Option<(i32, i16, i16)> {
    if let Some(pid) = task.receiver_player_id {
        if let Some(p) = state.remote_players.get(&pid) {
            return Some((p.id, p.x, p.y));
        }
    }
    let target = task.receiver_name.trim().to_lowercase();
    if target.is_empty() {
        return None;
    }
    state
        .remote_players
        .values()
        .find(|p| !p.is_pet_actor() && p.name.trim().to_lowercase() == target)
        .map(|p| (p.id, p.x, p.y))
}

fn has_items_or_gold_to_trade(state: &GameState, filter: &AutoTradeFilter) -> bool {
    if filter.include_gold && state.player.gold > filter.keep_gold {
        return true;
    }
    state
        .player
        .inventory
        .iter()
        .flatten()
        .any(|it| matches_trade_filter(it, state, filter))
}

fn tick_auto_trade(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.auto_trade_task.clone() else {
        return;
    };
    if now.saturating_duration_since(task.last_step) < Duration::from_millis(450) {
        return;
    }
    if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
        t.last_step = now;
    }

    // RECEIVER LOOP: travel to map/zone, auto-accept invites, lock & confirm once sender locks.
    if task.is_receiver {
        if state.map.map_id != task.trade_map_id {
            if state.mod_config.xmap_target != Some(task.trade_map_id) {
                xmap::start_xmap(state, net, task.trade_map_id);
            }
            return;
        }
        xmap::finish_xmap(state, None);
        if state.map.zone_id != task.trade_zone_id {
            net.send(build_change_zone(task.trade_zone_id));
            return;
        }
        if state.trade.pending_invite_from.is_some() {
            crate::trade::accept_invite(state, net);
            return;
        }
        if state.trade.partner_id.is_some() {
            if state.trade.my_gold > 0 || !state.trade.my_items.is_empty() {
                stop_auto_trade_and_sell(state);
                state.push_info_toast("Tự nhận đã dừng vì bạn đang đưa vàng hoặc vật phẩm".to_owned());
                return;
            }
            if state.trade.partner_locked && !state.trade.my_locked {
                crate::trade::lock(state, net);
            } else if state.trade.partner_locked && state.trade.my_locked {
                crate::trade::confirm(state, net);
            }
        }
        return;
    }

    // A manual trade may be open when automation starts. Only send to the
    // player we actually invited, even if a second player has a similar name.
    if let Some(partner) = state.trade.partner_id
        && (task.last_invite_at.is_none() || task.receiver_player_id != Some(partner))
    {
        stop_auto_trade_and_sell(state);
        state.push_info_toast("Đã dừng tự giao dịch vì sai người nhận".to_owned());
        return;
    }
    // SENDER STATE MACHINE
    match task.phase {
        AutoTradePhase::TravelToTrade => {
            if !has_items_or_gold_to_trade(state, &task.filter) {
                if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                    t.phase = AutoTradePhase::Returning;
                }
                return;
            }
            if state.map.map_id != task.trade_map_id {
                if state.mod_config.xmap_target != Some(task.trade_map_id) {
                    xmap::start_xmap(state, net, task.trade_map_id);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            if state.map.zone_id != task.trade_zone_id {
                net.send(build_change_zone(task.trade_zone_id));
                return;
            }
            if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                t.phase = AutoTradePhase::WaitPartner;
            }
        }
        AutoTradePhase::WaitPartner => {
            if state.trade.partner_id.is_some() {
                if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                    t.added_slots.clear();
                    t.phase = AutoTradePhase::AddingItems {
                        added_count: 0,
                        gold_sent: false,
                    };
                }
                return;
            }
            if !has_items_or_gold_to_trade(state, &task.filter) {
                if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                    t.phase = AutoTradePhase::Returning;
                }
                return;
            }
            let ready = task
                .last_invite_at
                .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(5));
            if !ready {
                return;
            }
            if let Some((pid, px, py)) = find_receiver_in_zone(state, &task) {
                xmap::fast_move_char(state, net, px, py);
                if net.send(build_trade(0, pid, 0, 0))
                    && let Some(t) = state.mod_config.auto_trade_task.as_mut()
                {
                    t.receiver_player_id = Some(pid);
                    t.last_invite_at = Some(now);
                }
            }
        }
        AutoTradePhase::AddingItems {
            added_count,
            gold_sent,
        } => {
            if state.trade.partner_id.is_none() {
                if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                    t.phase = AutoTradePhase::WaitPartner;
                }
                return;
            }
            if task.filter.include_gold && !gold_sent && state.player.gold > task.filter.keep_gold {
                let send_gold = state.player.gold.saturating_sub(task.filter.keep_gold);
                if send_gold > 0 {
                    if !crate::trade::offer_gold(state, net, send_gold) {
                        return;
                    }
                    if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                        t.phase = AutoTradePhase::AddingItems {
                            added_count,
                            gold_sent: true,
                        };
                    }
                    return;
                }
            }
            if added_count < 8 {
                let next_slot = state.player.inventory.iter().enumerate().find_map(|(slot, it)| {
                    let it = it.as_ref()?;
                    if task.added_slots.contains(&slot) {
                        return None;
                    }
                    matches_trade_filter(it, state, &task.filter).then_some((slot, it.quantity))
                });
                if let Some((slot, qty)) = next_slot {
                    if i8::try_from(slot).is_ok() {
                        if !crate::trade::offer_item(state, net, slot, qty.max(1)) {
                            return;
                        }
                        if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                            t.added_slots.push(slot);
                            t.phase = AutoTradePhase::AddingItems {
                                added_count: added_count + 1,
                                gold_sent,
                            };
                        }
                        return;
                    }
                }
            }
            // Done adding items -> lock trade!
            if !crate::trade::lock(state, net) {
                return;
            }
            if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                t.phase = AutoTradePhase::WaitConfirm;
            }
        }
        AutoTradePhase::WaitConfirm => {
            if state.trade.partner_id.is_none() {
                // Trade completed! Check if more items remain, else return to farm map.
                let more = has_items_or_gold_to_trade(state, &task.filter);
                if let Some(t) = state.mod_config.auto_trade_task.as_mut() {
                    t.added_slots.clear();
                    t.last_invite_at = None;
                    t.phase = if more {
                        AutoTradePhase::WaitPartner
                    } else {
                        AutoTradePhase::Returning
                    };
                }
                return;
            }
            if state.trade.partner_locked {
                crate::trade::confirm(state, net);
            }
        }
        AutoTradePhase::Returning => {
            if !task.return_after {
                let done = state.mod_config.auto_trade_task.take().unwrap();
                state.mod_config.auto_attack = done.prev_auto_attack;
                state.mod_config.auto_goback = done.prev_auto_goback;
                state.push_info_toast("Đã hoàn tất gom đồ giao dịch!".to_owned());
                return;
            }
            if state.map.map_id != task.return_map_id {
                if state.mod_config.xmap_target != Some(task.return_map_id) {
                    xmap::start_xmap(state, net, task.return_map_id);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            if state.map.zone_id != task.return_zone_id {
                net.send(build_change_zone(task.return_zone_id));
                return;
            }
            let done = state.mod_config.auto_trade_task.take().unwrap();
            state.mod_config.auto_attack = done.prev_auto_attack;
            state.mod_config.auto_goback = done.prev_auto_goback;
            state.push_info_toast("Gom đồ xong — đã quay về map cũ tiếp tục up!".to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ItemOptionValue, ItemTemplate};

    fn test_state() -> GameState {
        let mut s = GameState::new("127.0.0.1".to_owned(), 14445);
        s.item_templates.insert(
            0,
            ItemTemplate {
                id: 0,
                item_type: 0,
                name: "Áo vải 3 lỗ".to_owned(),
                ..Default::default()
            },
        );
        s.item_templates.insert(
            555,
            ItemTemplate {
                id: 555,
                item_type: 0,
                name: "Áo Thần Linh".to_owned(),
                ..Default::default()
            },
        );
        s.item_templates.insert(
            457,
            ItemTemplate {
                id: 457,
                item_type: 27,
                name: "Thỏi vàng".to_owned(),
                ..Default::default()
            },
        );
        s.item_templates.insert(
            590,
            ItemTemplate {
                id: 590,
                item_type: 27,
                name: "Bí kiếp".to_owned(),
                ..Default::default()
            },
        );
        s
    }

    fn item(template_id: i16, opts: Vec<(u16, u16)>) -> ItemEntry {
        ItemEntry {
            slot: 0,
            template_id,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: opts
                .into_iter()
                .map(|(option_id, param)| ItemOptionValue { option_id, param })
                .collect(),
        }
    }

    #[test]
    fn vip_storage_and_under_4star_sell_rules_are_mutually_exclusive_and_safe() {
        let state = test_state();
        let trash_3star = item(0, vec![(47, 5), (107, 3)]);
        let vip_4star = item(0, vec![(47, 5), (107, 4)]);
        let vip_spl = item(0, vec![(47, 5), (102, 1), (107, 2)]);
        let vip_god = item(555, vec![(47, 900)]);
        let vip_skh = item(0, vec![(47, 5), (129, 0), (141, 0)]);
        let gold_bar = item(457, vec![]);

        // Under 4★ non-SPL non-SKH non-God -> sellable trash, NOT stored
        assert!(is_trash_under_4star_sell_candidate(&trash_3star, &state));
        assert!(!is_vip_store_candidate(&trash_3star, &state));

        // 4★+, SPL, Đồ Thần Linh, SKH -> protected & stored, NEVER sold!
        for vip in [&vip_4star, &vip_spl, &vip_god, &vip_skh] {
            assert!(is_vip_store_candidate(vip, &state));
            assert!(!is_trash_under_4star_sell_candidate(vip, &state));
        }
        // Gold bar (#457) is StorageForbidden on server -> never auto-stored!
        assert!(!is_vip_store_candidate(&gold_bar, &state));
    }

    #[test]
    fn auto_trade_receiver_accepts_once_and_does_not_repeat_confirmation() {
        let mut state = test_state();
        let (mut net, rx) = NetworkSession::local();
        state.map.map_id = 5;
        state.map.zone_id = 1;
        start_auto_trade_receive(&mut state, 5, 1);
        state.trade.pending_invite_from = Some(45);
        crate::trade::poll_invite(&mut state);
        assert_eq!(state.active_panel, ActivePanel::None);
        let now = Instant::now();
        tick_auto_trade(&mut state, &mut net, now);
        assert_eq!(rx.try_recv().unwrap(), build_trade(1, 45, -1, 0));
        assert_eq!(state.trade.pending_invite_from, None);
        state.trade.partner_id = Some(45);
        state.trade.partner_locked = true;
        for second in 1..=3 {
            tick_auto_trade(&mut state, &mut net, now + Duration::from_secs(second));
        }
        assert_eq!(rx.try_recv().unwrap(), build_trade(5, -1, -1, 0));
        assert_eq!(rx.try_recv().unwrap(), build_trade(7, -1, -1, 0));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn auto_trade_sender_never_offers_to_an_unexpected_partner() {
        let mut state = test_state();
        let (mut net, rx) = NetworkSession::local();
        start_auto_trade_send(
            &mut state,
            "Receiver".into(),
            Some(42),
            5,
            1,
            Default::default(),
            false,
        );
        state.trade.partner_id = Some(43);
        state.mod_config.auto_trade_task.as_mut().unwrap().last_invite_at = Some(Instant::now());
        tick_auto_trade(&mut state, &mut net, Instant::now());
        assert!(state.mod_config.auto_trade_task.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn trade_filter_respects_server_non_tradeable_rules() {
        let state = test_state();
        let filter = AutoTradeFilter::default();
        let locked_god = item(555, vec![(47, 900), (30, 0)]);
        let tradeable_god = item(555, vec![(47, 900)]);
        let yadrat_book = item(590, vec![(31, 500)]);
        let gold_bar = item(457, vec![]);

        assert!(!matches_trade_filter(&locked_god, &state, &filter));
        assert!(matches_trade_filter(&tradeable_god, &state, &filter));
        assert!(!matches_trade_filter(&yadrat_book, &state, &filter));
        assert!(matches_trade_filter(&gold_bar, &state, &filter));
    }
}
