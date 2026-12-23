use crate::clock::Instant;
use std::time::Duration;

use crate::{
    network::NetworkSession,
    protocol::{build_confirm_npc, build_open_npc},
    state::{GameState, ScreenMode},
    xmap,
};

pub const BO_MONG_MAP_ID: i32 = 47; // Rừng Karin
pub const BO_MONG_NPC_ID: i16 = 17; // Bò mộng (`server/crates/nro-content/src/npc/registry.rs:251`)

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoMongPhase {
    GoToBoMong,
    InteractMenu,
    FarmQuest {
        quest_name: String,
        target_map: i32,
        start_kills: u64,
        needed_kills: u32,
    },
    DoneAllToday,
}

#[derive(Clone, Debug)]
pub struct BoMongState {
    pub enabled: bool,
    /// `0` = Dễ, `1` = Bình thường, `2` = Khó, `3` = Siêu khó, `4` = Địa ngục.
    pub difficulty: u8,
    /// Auto-cancel any quest whose target mob count exceeds `max_mob_count`.
    pub max_mob_count: u32,
    /// Auto-cancel any quest whose target map is unreachable via XMap (e.g. Future before NV 24).
    pub cancel_unreachable_map: bool,
    /// Auto-cancel single-mob / mini-boss quests (Drum, Akkuman / Akakuman, Tambourine...).
    pub cancel_single_mob: bool,
    /// Automatically exit the client once all daily quests are finished.
    pub auto_quit_when_done: bool,
    pub phase: BoMongPhase,
    pub last_step: Instant,
    pub status_text: String,
    pub completed_today: u32,
    pub canceled_today: u32,
    pub last_notice_done: bool,
}

impl Default for BoMongState {
    fn default() -> Self {
        Self {
            enabled: false,
            difficulty: 0,
            max_mob_count: 150,
            cancel_unreachable_map: true,
            cancel_single_mob: true,
            auto_quit_when_done: true,
            phase: BoMongPhase::GoToBoMong,
            last_step: Instant::now() - Duration::from_secs(5),
            status_text: String::new(),
            completed_today: 0,
            canceled_today: 0,
            last_notice_done: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedBoMongDialog {
    pub quest_name: String,
    pub count: u32,
    pub max_count: u32,
    pub left_today: Option<u32>,
}

/// Parses `Nro Chill` Bò Mộng dialog text:
/// `"Nhiệm vụ hiện tại: Tiêu diệt 50 Quái bay (Dễ)\nHiện tại đã hoàn thành: 12/50 (24%)\nSố nhiệm vụ còn lại trong ngày: 5/5"`
#[must_use]
pub fn parse_bo_mong_dialog(text: &str) -> Option<ParsedBoMongDialog> {
    let mut quest_name = String::new();
    let mut count = 0u32;
    let mut max_count = 0u32;
    let mut left_today = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        let lower = line.to_lowercase();
        if let Some(idx) = lower.find("nhiệm vụ hiện tại:") {
            let rest = line[idx + "nhiệm vụ hiện tại:".len()..].trim();
            // Strip trailing "(Dễ)" / "(Bình thường)" difficulty suffix if present
            quest_name = rest
                .rsplit_once(" (")
                .map_or(rest, |(head, _)| head)
                .trim()
                .to_owned();
        } else if lower.contains("hoàn thành:") || lower.contains("tiến độ:") {
            if let Some((a, b)) = extract_slash_pair(line) {
                count = a;
                max_count = b;
            }
        } else if lower.contains("còn lại trong ngày:") || lower.contains("còn lại:") {
            if let Some((a, _)) = extract_slash_pair(line) {
                left_today = Some(a);
            }
        }
    }

    if quest_name.is_empty() {
        return None;
    }
    if max_count == 0 {
        // Fallback: extract number inside quest name e.g. "Tiêu diệt 50 Quái bay"
        max_count = quest_name
            .split_whitespace()
            .find_map(|tok| tok.parse::<u32>().ok())
            .unwrap_or(1);
    }
    Some(ParsedBoMongDialog {
        quest_name,
        count,
        max_count,
        left_today,
    })
}

fn extract_slash_pair(line: &str) -> Option<(u32, u32)> {
    for token in line.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
        if let Some((lhs, rhs)) = cleaned.split_once('/') {
            if let (Ok(a), Ok(b)) = (lhs.parse::<u32>(), rhs.parse::<u32>()) {
                return Some((a, b));
            }
        }
    }
    None
}

/// True if a quest targets a single-mob / mini-boss (Drum, Akkuman / Akakuman, Tambourine...).
#[must_use]
pub fn is_single_mob_quest(quest_name: &str, max_count: u32) -> bool {
    if max_count <= 1 {
        return true;
    }
    let lower = quest_name.to_lowercase();
    [
        "drum",
        "akkuman",
        "akakuman",
        "tambourine",
        "tambo",
        "độc nhãn",
        "doc nhan",
        "siêu quái",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

/// Returns candidate map IDs ordered by highest mob density first for a given Bò Mộng quest name.
#[must_use]
pub fn candidate_maps_for_quest(quest_name: &str) -> &'static [i32] {
    let lower = quest_name.to_lowercase();
    if lower.contains("quái bay") || lower.contains("thằn lằn bay") || lower.contains("phi long") {
        // Rừng Xương (4), Thung lũng Maima (11), Rừng thông Xayda (18), Rừng nấm (3)
        &[4, 11, 18, 3, 10, 17]
    } else if lower.contains("khủng long") {
        // Đồi hoa cúc (1), Thung lũng tre (2), Đồi nấm tím (8), Đồi hoang (15)
        &[1, 2, 8, 15, 6]
    } else if lower.contains("cơ khí") || lower.contains("bulon") || lower.contains("ukulele") || lower.contains("quỷ mập") {
        // Nam Kamê (29), Đảo Bulông (30), Rừng nấm (3), Thung lũng Namếc (10), Rừng nguyên sinh (17)
        &[29, 30, 3, 10, 17]
    } else if lower.contains("namek") || lower.contains("namếc") || lower.contains("ốc mượn hồn") || lower.contains("ốc sên") || lower.contains("heo da xanh") {
        // Thung lũng Maima (11), Vực Maima (12), Thị trấn Moori (9), Thung lũng Namếc (10)
        &[11, 12, 9, 10, 8]
    } else if lower.contains("xayda") || lower.contains("heo xayda") || lower.contains("lợn lòi") {
        // Rừng thông Xayda (18), Thành phố Vegeta (19), Làng Plant (16), Rừng nguyên sinh (17)
        &[18, 19, 16, 17, 15]
    } else if lower.contains("heo rừng") {
        &[2, 27, 28]
    } else if lower.contains("nappa") || lower.contains("khỉ") || lower.contains("kuku") {
        &[68, 69, 70, 71, 72, 63, 64, 65]
    } else if lower.contains("tương lai") || lower.contains("xên") || lower.contains("xen") || lower.contains("bọ hung") {
        &[92, 93, 94, 96, 97, 98]
    } else if lower.contains("cold") || lower.contains("băng") || lower.contains("tuyết") {
        &[105, 106, 107, 108, 109, 110]
    } else {
        // Safe high-density fallback maps
        &[4, 1, 2, 11, 18]
    }
}

/// Resolves the highest-mob-density reachable map for `quest_name` given player gender & task_id.
#[must_use]
pub fn resolve_best_reachable_quest_map(
    quest_name: &str,
    from_map: i32,
    gender: i8,
    task_id: i16,
) -> Option<i32> {
    for &map_id in candidate_maps_for_quest(quest_name) {
        if xmap::is_map_reachable(from_map, map_id, gender, task_id) {
            return Some(map_id);
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelDecision {
    Keep { target_map: i32 },
    CancelSingleMob,
    CancelTooManyMobs,
    CancelUnreachableMap,
}

#[must_use]
pub fn evaluate_quest_policy(
    cfg: &BoMongState,
    quest_name: &str,
    max_count: u32,
    from_map: i32,
    gender: i8,
    task_id: i16,
) -> CancelDecision {
    if cfg.cancel_single_mob && is_single_mob_quest(quest_name, max_count) {
        return CancelDecision::CancelSingleMob;
    }
    if cfg.max_mob_count > 0 && max_count > cfg.max_mob_count {
        return CancelDecision::CancelTooManyMobs;
    }
    match resolve_best_reachable_quest_map(quest_name, from_map, gender, task_id) {
        Some(target_map) => CancelDecision::Keep { target_map },
        None if cfg.cancel_unreachable_map => CancelDecision::CancelUnreachableMap,
        None => CancelDecision::Keep { target_map: 4 },
    }
}

/// Hook called from `controller.rs` whenever a server notice (`cmd -25`) arrives.
pub fn on_server_notice(state: &mut GameState, text: &str) {
    if !state.mod_config.bo_mong.enabled {
        return;
    }
    let lower = text.to_lowercase();
    if lower.contains("hoàn thành hết nhiệm vụ") || lower.contains("hết lượt nhiệm vụ") {
        state.mod_config.bo_mong.phase = BoMongPhase::DoneAllToday;
        state.mod_config.bo_mong.status_text = "Đã làm xong full NV Bò Mộng hôm nay!".to_owned();
        state.mod_config.auto_attack = false;
        if state.mod_config.bo_mong.auto_quit_when_done {
            state.push_info_toast("Đã hoàn thành full NV Bò Mộng — tự động thoát game!".to_owned());
            state.mod_config.quit_requested = true;
        }
    } else if lower.contains("hoàn thành nhiệm vụ thành công") {
        state.mod_config.bo_mong.completed_today =
            state.mod_config.bo_mong.completed_today.saturating_add(1);
        state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
        state.mod_config.bo_mong.last_notice_done = false;
    } else if lower.contains("nhận nhiệm vụ thành công:") {
        // Re-open Bò Mộng once to read exact dialog & verify cancel policy
        state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
        state.mod_config.bo_mong.last_notice_done = false;
    } else if lower.contains("đã hoàn thành nhiệm vụ") || lower.contains("trả nhiệm vụ") {
        state.mod_config.bo_mong.last_notice_done = true;
    }
}

pub fn set_bo_mong_enabled(state: &mut GameState, enabled: bool) {
    state.mod_config.bo_mong.enabled = enabled;
    if enabled {
        state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
        state.mod_config.bo_mong.last_notice_done = false;
        state.mod_config.bo_mong.status_text = "Đang di chuyển tới Bò Mộng...".to_owned();
        state.mod_config.auto_goback = false;
        state.push_info_toast("Đã bật Auto Nhiệm vụ Bò Mộng 24/24!".to_owned());
    } else {
        state.mod_config.bo_mong.status_text.clear();
        state.mod_config.auto_attack = false;
        state.push_info_toast("Đã tắt Auto Nhiệm vụ Bò Mộng.".to_owned());
    }
}

/// Runs the Auto Bò Mộng 24/24 state machine (called inside `run_auto_mod_tick`).
pub fn tick_bo_mong(state: &mut GameState, net: &mut NetworkSession) {
    if !state.mod_config.bo_mong.enabled
        || state.screen != ScreenMode::Game
        || state.player.dead
        || state.map.is_loading
    {
        return;
    }
    let now = Instant::now();
    if now.saturating_duration_since(state.mod_config.bo_mong.last_step)
        < Duration::from_millis(650)
    {
        return;
    }
    state.mod_config.bo_mong.last_step = now;

    let phase = state.mod_config.bo_mong.phase.clone();
    match phase {
        BoMongPhase::DoneAllToday => {
            state.mod_config.auto_attack = false;
            if state.mod_config.bo_mong.auto_quit_when_done {
                state.mod_config.quit_requested = true;
            }
        }
        BoMongPhase::GoToBoMong => {
            state.mod_config.auto_attack = false;
            if state.map.map_id != BO_MONG_MAP_ID {
                state.mod_config.bo_mong.status_text = "Đang XMap tới Rừng Karin (Bò Mộng)...".to_owned();
                if state.mod_config.xmap_target != Some(BO_MONG_MAP_ID) {
                    xmap::start_xmap(state, net, BO_MONG_MAP_ID);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            if state
                .npc_dialog
                .as_ref()
                .is_some_and(|d| d.npc_id == BO_MONG_NPC_ID)
            {
                state.mod_config.bo_mong.phase = BoMongPhase::InteractMenu;
                return;
            }
            if let Some(npc) = state
                .map
                .npcs
                .iter()
                .find(|n| i16::from(n.template_id) == BO_MONG_NPC_ID)
                .cloned()
            {
                xmap::fast_move_char(state, net, npc.x, npc.y);
                net.send(build_open_npc(BO_MONG_NPC_ID));
                state.mod_config.bo_mong.phase = BoMongPhase::InteractMenu;
            }
        }
        BoMongPhase::InteractMenu => {
            let Some(dialog) = state.npc_dialog.clone() else {
                state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                return;
            };
            if dialog.npc_id != BO_MONG_NPC_ID {
                state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                return;
            }
            let opts_lower: Vec<String> = dialog.options.iter().map(|s| s.to_lowercase()).collect();

            // 1. Root Bò Mộng menu -> option 0 ("Nhiệm vụ hàng ngày")
            if let Some(idx) = opts_lower
                .iter()
                .position(|o| o.contains("nhiệm vụ") && (o.contains("hàng ngày") || o.contains("hằng ngày")))
            {
                net.send(build_confirm_npc(BO_MONG_NPC_ID, idx as i8));
                state.dismiss_npc_dialog();
                return;
            }

            // 2. Difficulty menu -> select configured difficulty (0..=4)
            if opts_lower.iter().any(|o| o.contains("dễ"))
                && opts_lower.iter().any(|o| o.contains("bình thường") || o.contains("khó"))
            {
                let pick = state.mod_config.bo_mong.difficulty.min(4) as i8;
                net.send(build_confirm_npc(BO_MONG_NPC_ID, pick));
                state.dismiss_npc_dialog();
                state.mod_config.bo_mong.status_text = "Đã chọn độ khó NV Bò Mộng...".to_owned();
                state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                return;
            }

            // 3. Active quest menu -> parse status, turn in / cancel / go farm!
            if let Some(parsed) = parse_bo_mong_dialog(&dialog.say) {
                if parsed.left_today == Some(0) && parsed.count >= parsed.max_count {
                    net.send(build_confirm_npc(BO_MONG_NPC_ID, 0));
                    state.dismiss_npc_dialog();
                    state.mod_config.bo_mong.phase = BoMongPhase::DoneAllToday;
                    return;
                }
                if parsed.count >= parsed.max_count {
                    net.send(build_confirm_npc(BO_MONG_NPC_ID, 0));
                    state.dismiss_npc_dialog();
                    state.mod_config.bo_mong.status_text = format!("Đang trả NV: {}", parsed.quest_name);
                    state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                    return;
                }
                let task_id = state.task.as_ref().map_or(0, |t| t.task_id);
                let decision = evaluate_quest_policy(
                    &state.mod_config.bo_mong,
                    &parsed.quest_name,
                    parsed.max_count,
                    state.map.map_id,
                    state.player.gender,
                    task_id,
                );
                match decision {
                    CancelDecision::CancelSingleMob
                    | CancelDecision::CancelTooManyMobs
                    | CancelDecision::CancelUnreachableMap => {
                        let reason = match decision {
                            CancelDecision::CancelSingleMob => "NV 1 con (Drum/Akkuman...)",
                            CancelDecision::CancelTooManyMobs => "vượt quá số quái cài đặt",
                            _ => "chưa qua được map",
                        };
                        net.send(build_confirm_npc(BO_MONG_NPC_ID, 1));
                        state.dismiss_npc_dialog();
                        state.mod_config.bo_mong.canceled_today =
                            state.mod_config.bo_mong.canceled_today.saturating_add(1);
                        state.mod_config.bo_mong.status_text = format!("Đã hủy NV ({reason})");
                        state.push_info_toast(format!("Bò Mộng: Hủy \"{}\" ({reason})", parsed.quest_name));
                        state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                    }
                    CancelDecision::Keep { target_map } => {
                        state.dismiss_npc_dialog();
                        let needed = parsed.max_count.saturating_sub(parsed.count).max(1);
                        state.mod_config.bo_mong.status_text = format!(
                            "Làm NV: {} (Map {target_map}, còn {needed})",
                            parsed.quest_name
                        );
                        state.mod_config.bo_mong.phase = BoMongPhase::FarmQuest {
                            quest_name: parsed.quest_name,
                            target_map,
                            start_kills: state.farm_stats.mobs_killed,
                            needed_kills: needed,
                        };
                    }
                }
                return;
            }

            state.dismiss_npc_dialog();
            state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
        }
        BoMongPhase::FarmQuest {
            quest_name,
            target_map,
            start_kills,
            needed_kills,
        } => {
            if state.map.map_id != target_map {
                state.mod_config.auto_attack = false;
                if state.mod_config.xmap_target != Some(target_map) {
                    xmap::start_xmap(state, net, target_map);
                }
                return;
            }
            xmap::finish_xmap(state, None);
            let done_kills = state.farm_stats.mobs_killed.saturating_sub(start_kills);
            state.mod_config.bo_mong.status_text = format!(
                "{quest_name} [{}/{}]",
                done_kills.min(u64::from(needed_kills)),
                needed_kills
            );
            if state.mod_config.bo_mong.last_notice_done || done_kills >= u64::from(needed_kills) {
                state.mod_config.auto_attack = false;
                state.mod_config.bo_mong.last_notice_done = false;
                state.mod_config.bo_mong.phase = BoMongPhase::GoToBoMong;
                state.push_info_toast(format!("Hoàn thành {quest_name} — quay về trả NV Bò Mộng!"));
                return;
            }
            state.mod_config.auto_attack = true;
            state.mod_config.auto_skill_rotation = true;
            state.mod_config.dich_chuyen_pem = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nro_chill_bo_mong_dialog_and_applies_cancel_policies() {
        let dialog = "Nhiệm vụ hiện tại: Tiêu diệt 200 Quái Namek (Siêu khó)\nHiện tại đã hoàn thành: 15/200 (7%)\nSố nhiệm vụ còn lại trong ngày: 4/5";
        let parsed = parse_bo_mong_dialog(dialog).expect("parse dialog");
        assert_eq!(parsed.quest_name, "Tiêu diệt 200 Quái Namek");
        assert_eq!(parsed.count, 15);
        assert_eq!(parsed.max_count, 200);
        assert_eq!(parsed.left_today, Some(4));

        let cfg = BoMongState {
            max_mob_count: 150,
            cancel_single_mob: true,
            cancel_unreachable_map: true,
            ..Default::default()
        };
        // Exceeds max_mob_count (200 > 150) -> cancel!
        assert_eq!(
            evaluate_quest_policy(&cfg, &parsed.quest_name, parsed.max_count, 47, 0, 25),
            CancelDecision::CancelTooManyMobs
        );
        // Single mob Drum / Akkuman -> cancel!
        assert_eq!(
            evaluate_quest_policy(&cfg, "Tiêu diệt 1 Drum", 1, 47, 0, 25),
            CancelDecision::CancelSingleMob
        );
        assert_eq!(
            evaluate_quest_policy(&cfg, "Tiêu diệt 3 Akakuman", 3, 47, 0, 25),
            CancelDecision::CancelSingleMob
        );
        // Future map with task_id < 24 -> unreachable -> cancel!
        assert_eq!(
            evaluate_quest_policy(&cfg, "Tiêu diệt 50 Xên Tương lai", 50, 47, 0, 10),
            CancelDecision::CancelUnreachableMap
        );
        // Valid 50 Quái bay -> picks dense map (4: Rừng Xương)
        assert_eq!(
            evaluate_quest_policy(&cfg, "Tiêu diệt 50 Quái bay", 50, 47, 0, 25),
            CancelDecision::Keep { target_map: 4 }
        );
    }
}
