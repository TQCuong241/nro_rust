use crate::clock::Instant;
use std::time::Duration;

use crate::{
    auto_items::{item_spl_stars, item_star_slots},
    network::NetworkSession,
    protocol::{build_combine, build_confirm_npc, build_open_intrinsic_menu, build_open_npc},
    state::{GameState, ScreenMode},
    xmap,
};

pub const BA_HAT_MIT_MAP_ID: i32 = 5; // Đảo Kamê
pub const BA_HAT_MIT_NPC_ID: i16 = 21;
pub const THUONG_DE_MAP_ID: i32 = 45; // Thần điện
pub const THUONG_DE_NPC_ID: i16 = 19;
pub const INTRINSIC_NPC_ID: i16 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoUpgradeKind {
    /// Pha lê hóa trang bị tới số sao mục tiêu (`option 107 >= target_stars`).
    Crystalize,
    /// Ép Sao Pha Lê / Ngọc Rồng vào lỗ sao (`option 102 >= target_stars`).
    InsertSpl,
}

#[derive(Clone, Debug)]
pub struct AutoUpgradeTask {
    pub kind: AutoUpgradeKind,
    pub target_slot: usize,
    pub target_template_id: i16,
    pub spl_template_id: i16,
    pub target_stars: u8,
    /// For Crystalize on `Nro Chill`: `0` = x100, `1` = x10, `2` = x1.
    pub batch_option: i8,
    pub combine_opened: bool,
    pub last_step: Instant,
    pub attempts: u32,
}

#[derive(Clone, Debug)]
pub struct AutoIntrinsicTask {
    pub use_vip: bool,
    pub keyword: String,
    pub min_value: u32,
    pub last_step: Instant,
    pub rolls: u32,
}

#[derive(Clone, Debug)]
pub struct AutoLuckyWheelTask {
    pub remaining_spins: u32,
    pub spin_batch: u8,
    pub last_step: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct AdvancedUtilsState {
    pub upgrade: Option<AutoUpgradeTask>,
    pub intrinsic: Option<AutoIntrinsicTask>,
    pub lucky_wheel: Option<AutoLuckyWheelTask>,
}

/// Checks whether an intrinsic description matches `keyword` (case-insensitive)
/// and has at least one numeric stat `>= min_value`.
#[must_use]
pub fn matches_intrinsic_goal(description: &str, keyword: &str, min_value: u32) -> bool {
    let clean_desc = description.trim().to_lowercase();
    if clean_desc.is_empty() || clean_desc.contains("chưa kích hoạt") {
        return false;
    }
    let kw = keyword.trim().to_lowercase();
    if !kw.is_empty() && !clean_desc.contains(&kw) {
        return false;
    }
    if min_value == 0 {
        return true;
    }
    // Extract every integer number in description and verify at least one >= min_value
    let mut cur = 0u32;
    let mut in_num = false;
    let mut best = 0u32;
    for ch in clean_desc.chars() {
        if let Some(d) = ch.to_digit(10) {
            cur = cur.saturating_mul(10).saturating_add(d);
            in_num = true;
            best = best.max(cur);
        } else if in_num {
            cur = 0;
            in_num = false;
        }
    }
    best >= min_value
}

pub fn start_auto_upgrade(
    state: &mut GameState,
    kind: AutoUpgradeKind,
    target_slot: usize,
    spl_template_id: i16,
    target_stars: u8,
    batch_option: i8,
) -> bool {
    let Some(item) = state
        .player
        .inventory
        .get(target_slot)
        .and_then(Option::as_ref)
    else {
        state.push_info_toast("Ô trang bị cần đập đang trống!".to_owned());
        return false;
    };
    let tid = item.template_id;
    state.mod_config.auto_attack = false;
    state.mod_config.auto_goback = false;
    state.mod_config.advanced.upgrade = Some(AutoUpgradeTask {
        kind,
        target_slot,
        target_template_id: tid,
        spl_template_id,
        target_stars: target_stars.clamp(1, 12),
        batch_option: batch_option.clamp(0, 2),
        combine_opened: false,
        last_step: Instant::now() - Duration::from_secs(2),
        attempts: 0,
    });
    let mode_txt = match kind {
        AutoUpgradeKind::Crystalize => format!("Pha lê hóa tới {target_stars}★"),
        AutoUpgradeKind::InsertSpl => format!("Ép SPL (#{spl_template_id}) tới {target_stars}★"),
    };
    state.push_info_toast(format!("Bật Auto Đập Đồ: {mode_txt}"));
    true
}

pub fn start_auto_upgrade_in_combine(
    state: &mut GameState,
    kind: AutoUpgradeKind,
    target_slot: usize,
    spl_template_id: i16,
    target_stars: u8,
    batch_option: i8,
) -> bool {
    if !start_auto_upgrade(state, kind, target_slot, spl_template_id, target_stars, batch_option) {
        return false;
    }
    if let Some(task) = state.mod_config.advanced.upgrade.as_mut() {
        task.combine_opened = true;
    }
    true
}

pub fn start_auto_intrinsic(
    state: &mut GameState,
    use_vip: bool,
    keyword: String,
    min_value: u32,
) {
    state.mod_config.advanced.intrinsic = Some(AutoIntrinsicTask {
        use_vip,
        keyword: keyword.clone(),
        min_value,
        last_step: Instant::now() - Duration::from_secs(2),
        rolls: 0,
    });
    let mode = if use_vip { "Mở VIP (Ngọc)" } else { "Mở Thường (Vàng)" };
    state.push_info_toast(format!(
        "Bật Auto Nội Tại ({mode}): \"{keyword}\" >= {min_value}"
    ));
}

pub fn start_auto_lucky_wheel(state: &mut GameState, spins: u32, batch: u8) {
    state.mod_config.auto_attack = false;
    state.mod_config.advanced.lucky_wheel = Some(AutoLuckyWheelTask {
        remaining_spins: spins.clamp(1, 500),
        spin_batch: batch.clamp(1, 10),
        last_step: Instant::now() - Duration::from_secs(2),
    });
    state.push_info_toast(format!(
        "Bật Auto Vòng Quay Thượng Đế ({spins} lượt)..."
    ));
}

pub fn stop_all_advanced_utils(state: &mut GameState) {
    state.mod_config.advanced.upgrade = None;
    state.mod_config.advanced.intrinsic = None;
    state.mod_config.advanced.lucky_wheel = None;
}

/// Stops Wave 5 utility loops cleanly when server reports shortage or unsupported feature.
pub fn on_server_notice(state: &mut GameState, text: &str) {
    let lower = text.to_lowercase();
    let shortage = lower.contains("không đủ vàng")
        || lower.contains("không đủ ngọc")
        || lower.contains("chưa đủ sức mạnh")
        || lower.contains("hành trang đầy")
        || lower.contains("hành trang đã đầy")
        || lower.contains("đạt tối đa")
        || lower.contains("chưa được hỗ trợ")
        || lower.contains("không thuộc npc");
    if !shortage {
        return;
    }
    if state.mod_config.advanced.upgrade.is_some()
        && (lower.contains("vàng") || lower.contains("ngọc") || lower.contains("tối đa") || lower.contains("sao"))
    {
        state.mod_config.advanced.upgrade = None;
        state.push_info_toast(format!("Dừng Auto Đập Đồ: {text}"));
    }
    if state.mod_config.advanced.intrinsic.is_some()
        && (lower.contains("vàng") || lower.contains("ngọc") || lower.contains("sức mạnh"))
    {
        state.mod_config.advanced.intrinsic = None;
        state.push_info_toast(format!("Dừng Auto Nội Tại: {text}"));
    }
    if state.mod_config.advanced.lucky_wheel.is_some()
        && (lower.contains("vòng quay") || lower.contains("hỗ trợ") || lower.contains("không thuộc npc") || lower.contains("vàng") || lower.contains("ngọc") || lower.contains("đầy"))
    {
        state.mod_config.advanced.lucky_wheel = None;
        state.push_info_toast(format!("Dừng Vòng Quay Thượng Đế: {text}"));
    }
}

pub fn tick_advanced_utils(state: &mut GameState, net: &mut NetworkSession) {
    if state.screen != ScreenMode::Game || state.player.dead || state.map.is_loading {
        return;
    }
    let now = Instant::now();
    if state.mod_config.advanced.upgrade.is_some() {
        tick_auto_upgrade(state, net, now);
    }
    if state.mod_config.advanced.intrinsic.is_some() {
        tick_auto_intrinsic(state, net, now);
    }
    if state.mod_config.advanced.lucky_wheel.is_some() {
        tick_auto_lucky_wheel(state, net, now);
    }
}

fn tick_auto_upgrade(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.advanced.upgrade.clone() else {
        return;
    };
    if now.saturating_duration_since(task.last_step) < Duration::from_millis(480) {
        return;
    }
    if let Some(t) = state.mod_config.advanced.upgrade.as_mut() {
        t.last_step = now;
    }

    // Verify target item still exists & check if goal reached!
    let Some(item) = state
        .player
        .inventory
        .get(task.target_slot)
        .and_then(Option::as_ref)
        .filter(|it| it.template_id == task.target_template_id)
    else {
        state.mod_config.advanced.upgrade = None;
        state.push_info_toast("Dừng Auto Đập Đồ: vật phẩm không còn ở ô đã chọn.".to_owned());
        return;
    };

    let current_stars = match task.kind {
        AutoUpgradeKind::Crystalize => item_star_slots(item),
        AutoUpgradeKind::InsertSpl => item_spl_stars(item),
    };
    if current_stars >= task.target_stars {
        state.mod_config.advanced.upgrade = None;
        state.push_info_toast(format!(
            "🎉 Auto Đập Đồ thành công! Đã đạt {current_stars}★!"
        ));
        return;
    }

    // Step 1: Travel to Đảo Kamê (Map 5) for Bà Hạt Mít (NPC 21)
    if state.map.map_id != BA_HAT_MIT_MAP_ID {
        if state.mod_config.xmap_target != Some(BA_HAT_MIT_MAP_ID) {
            xmap::start_xmap(state, net, BA_HAT_MIT_MAP_ID);
        }
        return;
    }
    xmap::finish_xmap(state, None);

    // Step 2: Handle Bà Hạt Mít confirmation / submenu dialogs automatically
    if let Some(dialog) = state.npc_dialog.clone() {
        if dialog.npc_id == BA_HAT_MIT_NPC_ID {
            let opts: Vec<String> = dialog.options.iter().map(|s| s.to_lowercase()).collect();
            if opts.iter().any(|o| o.contains("chức năng") && o.contains("pha lê")) {
                net.send(build_confirm_npc(BA_HAT_MIT_NPC_ID, 0));
                state.dismiss_npc_dialog();
                return;
            }
            if opts.iter().any(|o| o.contains("ép sao")) && opts.iter().any(|o| o.contains("pha lê")) {
                let sel = if task.kind == AutoUpgradeKind::InsertSpl { 0 } else { 1 };
                net.send(build_confirm_npc(BA_HAT_MIT_NPC_ID, sel));
                state.dismiss_npc_dialog();
                return;
            }
            if opts.iter().any(|o| o.contains("bằng ngọc")) {
                net.send(build_confirm_npc(BA_HAT_MIT_NPC_ID, 0));
                state.dismiss_npc_dialog();
                if let Some(t) = state.mod_config.advanced.upgrade.as_mut() {
                    t.combine_opened = true;
                }
                return;
            }
            // Crystalize confirm (0=x100, 1=x10, 2=x1) or InsertSpl confirm (0=Nạm sao)
            let confirm_sel = match task.kind {
                AutoUpgradeKind::Crystalize => task.batch_option.min((opts.len().saturating_sub(2)) as i8).max(0),
                AutoUpgradeKind::InsertSpl => 0,
            };
            net.send(build_confirm_npc(BA_HAT_MIT_NPC_ID, confirm_sel));
            state.dismiss_npc_dialog();
            if let Some(t) = state.mod_config.advanced.upgrade.as_mut() {
                t.attempts = t.attempts.saturating_add(1);
            }
            return;
        }
    }

    // Step 3: Open Bà Hạt Mít combine menu first if not opened yet
    if !task.combine_opened {
        if let Some(npc) = state
            .map
            .npcs
            .iter()
            .find(|n| i16::from(n.template_id) == BA_HAT_MIT_NPC_ID)
            .cloned()
        {
            xmap::fast_move_char(state, net, npc.x, npc.y);
            net.send(build_open_npc(BA_HAT_MIT_NPC_ID));
            if let Some(t) = state.mod_config.advanced.upgrade.as_mut() {
                t.combine_opened = true;
            }
        }
        return;
    }

    // Step 4: Submit combine packet (`cmd -81`)
    let Ok(equip_slot_i8) = i8::try_from(task.target_slot) else {
        state.mod_config.advanced.upgrade = None;
        return;
    };
    match task.kind {
        AutoUpgradeKind::Crystalize => {
            net.send(build_combine(1, &[equip_slot_i8]));
        }
        AutoUpgradeKind::InsertSpl => {
            let spl_slot = state.player.inventory.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|it| it.template_id == task.spl_template_id && it.quantity > 0)
            });
            if let Some(s) = spl_slot.and_then(|s| i8::try_from(s).ok()) {
                net.send(build_combine(1, &[equip_slot_i8, s]));
            } else {
                state.mod_config.advanced.upgrade = None;
                state.push_info_toast(format!(
                    "Dừng Auto Ép SPL: đã hết Sao Pha Lê #{} trong túi.",
                    task.spl_template_id
                ));
            }
        }
    }
}

fn tick_auto_intrinsic(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.advanced.intrinsic.clone() else {
        return;
    };
    if matches_intrinsic_goal(
        &state.player.intrinsic_description,
        &task.keyword,
        task.min_value,
    ) {
        let desc = state.player.intrinsic_description.clone();
        state.mod_config.advanced.intrinsic = None;
        state.push_info_toast(format!("🎉 Đạt Nội Tại mục tiêu: {desc}"));
        return;
    }
    if now.saturating_duration_since(task.last_step) < Duration::from_millis(650) {
        return;
    }
    if let Some(t) = state.mod_config.advanced.intrinsic.as_mut() {
        t.last_step = now;
    }

    if let Some(dialog) = state.npc_dialog.clone() {
        if dialog.npc_id == INTRINSIC_NPC_ID {
            let opts: Vec<String> = dialog.options.iter().map(|s| s.to_lowercase()).collect();
            // Root intrinsic menu: 1 = Mở thường (Vàng), 2 = Mở VIP (100 Ngọc)
            if opts.iter().any(|o| o.contains("mở vip")) {
                let sel = if task.use_vip { 2 } else { 1 };
                net.send(build_confirm_npc(INTRINSIC_NPC_ID, sel));
                state.dismiss_npc_dialog();
                return;
            }
            // Confirmation menu: 0 = confirm roll
            net.send(build_confirm_npc(INTRINSIC_NPC_ID, 0));
            state.dismiss_npc_dialog();
            if let Some(t) = state.mod_config.advanced.intrinsic.as_mut() {
                t.rolls = t.rolls.saturating_add(1);
            }
            return;
        }
    }

    net.send(build_open_intrinsic_menu());
}

fn tick_auto_lucky_wheel(state: &mut GameState, net: &mut NetworkSession, now: Instant) {
    let Some(task) = state.mod_config.advanced.lucky_wheel.clone() else {
        return;
    };
    if task.remaining_spins == 0 {
        state.mod_config.advanced.lucky_wheel = None;
        state.push_info_toast("Đã hoàn tất Auto Vòng Quay Thượng Đế!".to_owned());
        return;
    }
    if now.saturating_duration_since(task.last_step) < Duration::from_millis(850) {
        return;
    }
    if let Some(t) = state.mod_config.advanced.lucky_wheel.as_mut() {
        t.last_step = now;
    }

    if state.map.map_id != THUONG_DE_MAP_ID {
        if state.mod_config.xmap_target != Some(THUONG_DE_MAP_ID) {
            xmap::start_xmap(state, net, THUONG_DE_MAP_ID);
        }
        return;
    }
    xmap::finish_xmap(state, None);

    // Send standard NRO Lucky Spin packet (`cmd -127`, sub 1, batch count); on servers where
    // `-127` is disabled (like current Nro Chill), `on_server_notice` stops cleanly on first reply.
    let batch = task.spin_batch.min(task.remaining_spins.min(10) as u8).max(1);
    net.send(nro_protocol::Message::new(-127, vec![1, batch]));
    if let Some(t) = state.mod_config.advanced.lucky_wheel.as_mut() {
        t.remaining_spins = t.remaining_spins.saturating_sub(u32::from(batch));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intrinsic_goal_matcher_parses_keyword_and_numeric_threshold() {
        assert!(matches_intrinsic_goal("Kamejoko tăng 145% sát thương", "kamejoko", 140));
        assert!(!matches_intrinsic_goal("Kamejoko tăng 120% sát thương", "kamejoko", 140));
        assert!(!matches_intrinsic_goal("Masenko tăng 150% sát thương", "kamejoko", 140));
        assert!(!matches_intrinsic_goal("Nội tại chưa kích hoạt", "", 0));
    }
}
