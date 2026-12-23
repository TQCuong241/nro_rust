use crate::clock::Instant;
use std::time::Duration;

use crate::{
    gameplay::{attack_remote_player, select_skill_slot},
    network::NetworkSession,
    protocol::build_change_zone,
    state::{GameState, RemotePlayer, ScreenMode},
    xmap,
};

#[derive(Clone, Debug, Default)]
pub struct DetectedBossInfo {
    pub player_id: i32,
    pub name: String,
    pub hp: i64,
    pub max_hp: i64,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug)]
pub struct BossScanTask {
    pub map_id: i32,
    pub zones: Vec<i8>,
    pub next_index: usize,
    pub boss_filter: String,
    pub last_hop: Instant,
    pub settled_since: Option<Instant>,
}

#[derive(Clone, Debug)]
pub struct BossHuntState {
    pub auto_focus_boss: bool,
    pub auto_stick_boss: bool,
    /// `0` = Off, `1` = Auto Xoay Skill Boss, `2` = Combo Sốc Dame (Buff/Stun -> Ultimate), `3` = Spam Skill Chính.
    pub auto_combo_mode: u8,
    pub boss_filter: String,
    pub scan_task: Option<BossScanTask>,
    pub last_stick_step: Instant,
    pub last_combo_step: Instant,
    pub combo_burst_until: Option<Instant>,
    pub combo_burst_mode: u8,
}

impl Default for BossHuntState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            auto_focus_boss: false,
            auto_stick_boss: false,
            auto_combo_mode: 0,
            boss_filter: String::new(),
            scan_task: None,
            last_stick_step: now,
            last_combo_step: now,
            combo_burst_until: None,
            combo_burst_mode: 1,
        }
    }
}

/// Partitions `0..total_zones` across `account_count` accounts with zero missed zones.
#[must_use]
pub fn partition_zones_for_fleet(total_zones: u8, account_count: usize) -> Vec<Vec<i8>> {
    if account_count == 0 {
        return Vec::new();
    }
    let capped = total_zones.clamp(1, 50);
    let mut buckets: Vec<Vec<i8>> = (0..account_count).map(|_| Vec::new()).collect();
    for z in 0..capped {
        buckets[usize::from(z) % account_count].push(z as i8);
    }
    buckets
}

/// Finds the highest-priority live boss in the current zone matching optional `filter`.
#[must_use]
pub fn find_live_boss<'a>(state: &'a GameState, filter: &str) -> Option<&'a RemotePlayer> {
    let needle = filter.trim().to_lowercase();
    state
        .remote_players
        .values()
        .filter(|p| {
            p.is_boss_actor()
                && p.hp > 0
                && !p.dead
                && (needle.is_empty() || p.name.to_lowercase().contains(&needle))
        })
        .max_by_key(|p| p.max_hp)
}

#[must_use]
pub fn current_detected_boss(state: &GameState) -> Option<DetectedBossInfo> {
    let boss = find_live_boss(state, &state.mod_config.boss_hunt.boss_filter)?;
    let map_name = if !state.map.map_name.trim().is_empty() {
        state.map.map_name.clone()
    } else {
        xmap::map_name_for_id(state, state.map.map_id)
    };
    Some(DetectedBossInfo {
        player_id: boss.id,
        name: boss.name.clone(),
        hp: boss.hp,
        max_hp: boss.max_hp,
        map_id: state.map.map_id,
        map_name,
        zone_id: state.map.zone_id,
        x: boss.x,
        y: boss.y,
    })
}

pub fn start_boss_scan(state: &mut GameState, map_id: i32, zones: Vec<i8>, boss_filter: String) {
    state.mod_config.auto_attack = false;
    state.mod_config.auto_goback = false;
    state.mod_config.boss_hunt.boss_filter = boss_filter.clone();
    state.mod_config.boss_hunt.scan_task = Some(BossScanTask {
        map_id,
        zones,
        next_index: 0,
        boss_filter,
        last_hop: Instant::now() - Duration::from_secs(3),
        settled_since: None,
    });
    state.push_info_toast(format!("Bắt đầu Dò Boss tại Map {map_id}..."));
}

pub fn stop_boss_scan(state: &mut GameState) {
    state.mod_config.boss_hunt.scan_task = None;
}

/// Immediately selects skill `slot` and fires at the live Boss (or current target).
pub fn cast_skill_on_boss_or_target(
    state: &mut GameState,
    net: &mut NetworkSession,
    slot: usize,
    focus_boss: bool,
) {
    if state.screen != ScreenMode::Game || state.player.dead || state.map.is_loading {
        return;
    }
    if slot < state.player.skills.len() && state.player.selected_skill != slot {
        select_skill_slot(state, net, slot);
    }
    if focus_boss {
        if let Some(boss) = find_live_boss(state, &state.mod_config.boss_hunt.boss_filter).cloned() {
            state.target = Default::default();
            state.target.player_id = Some(boss.id);
            attack_remote_player(state, net, boss.id);
            return;
        }
    }
    if let Some(pid) = state.target.player_id {
        attack_remote_player(state, net, pid);
    } else if let Some(mid) = state.target.mob_index {
        crate::gameplay::attack_mob_by_index(state, net, mid);
    } else {
        // Trigger utility/self-buff skill (TTNL, Khiên, Tái tạo, Biến khỉ, TDHS...) directly
        let _ = crate::special_skills::try_activate(state, net, None, None);
    }
}

/// Triggers a 1-button burst combo window (`3.5s`) on the focused Boss.
pub fn trigger_combo_burst(state: &mut GameState, mode: u8) {
    state.mod_config.boss_hunt.auto_focus_boss = true;
    state.mod_config.boss_hunt.combo_burst_mode = mode.clamp(1, 3);
    state.mod_config.boss_hunt.combo_burst_until = Some(Instant::now() + Duration::from_millis(3_500));
}

fn pick_boss_combo_skill(state: &GameState, mode: u8) -> Option<usize> {
    let ready_skills: Vec<(usize, i16, u64)> = state
        .player
        .skills
        .iter()
        .enumerate()
        .filter_map(|(slot, skill)| {
            let ready = skill
                .last_used
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(skill.cooldown_ms + 30));
            if !ready {
                return None;
            }
            Some((slot, skill.template_id, skill.cooldown_ms))
        })
        .collect();
    if ready_skills.is_empty() {
        return None;
    }

    match mode {
        // Mode 2: Sốc dame — prioritize Buff/Stun/Shield (TDHS 6, Khiên 19, Biến khỉ 13) -> Ultimate (QCKK 10, Makankosappo 11, Kame/Antomic/Masenko 1/3/5, Liên hoàn 17)
        2 => {
            const PRIORITY: &[i16] = &[19, 6, 13, 24, 25, 26, 10, 11, 17, 1, 5, 3, 9, 0, 2, 4];
            for &tid in PRIORITY {
                if let Some((slot, _, _)) = ready_skills.iter().find(|&&(_, id, _)| id == tid) {
                    return Some(*slot);
                }
            }
            Some(ready_skills[0].0)
        }
        // Mode 3: Spam main fast skills (slots 0..=2)
        3 => ready_skills
            .iter()
            .filter(|&&(slot, _, _)| slot <= 2)
            .min_by_key(|&&(_, _, cd)| cd)
            .or_else(|| ready_skills.first())
            .map(|&(slot, _, _)| slot),
        // Mode 1: Auto rotate highest-impact attack skills on Boss
        _ => {
            const EXCLUDE: &[i16] = &[7, 8, 12, 14, 21, 22, 23];
            ready_skills
                .iter()
                .filter(|&&(_, id, _)| !EXCLUDE.contains(&id))
                .max_by_key(|&&(_, id, cd)| (i32::from(matches!(id, 10 | 11 | 17 | 24..=26)), cd))
                .or_else(|| ready_skills.first())
                .map(|&(slot, _, _)| slot)
        }
    }
}

/// Runs Wave 4 Boss Scan, Focus Boss, Stick Boss, and Auto Combo Boss ticks.
pub fn tick_boss_hunt(state: &mut GameState, net: &mut NetworkSession) {
    if state.screen != ScreenMode::Game || state.player.dead || state.map.is_loading {
        return;
    }
    let now = Instant::now();

    // 1. Multi-tab zone-partitioned Boss Scan
    if let Some(scan) = state.mod_config.boss_hunt.scan_task.clone() {
        if state.map.map_id != scan.map_id {
            if state.mod_config.xmap_target != Some(scan.map_id) {
                xmap::start_xmap(state, net, scan.map_id);
            }
            return;
        }
        xmap::finish_xmap(state, None);

        // Check if a live boss is spotted right here!
        if let Some(boss) = find_live_boss(state, &scan.boss_filter).cloned() {
            state.mod_config.boss_hunt.scan_task = None;
            state.target = Default::default();
            state.target.player_id = Some(boss.id);
            state.push_info_toast(format!(
                "PHÁT HIỆN BOSS: {} tại {} Khu {}!",
                boss.name, state.map.map_name, state.map.zone_id
            ));
            return;
        }

        // Brief settle wait (900ms) after landing in a zone so server spawns all remote actors
        if let Some(task_mut) = state.mod_config.boss_hunt.scan_task.as_mut() {
            let settled = *task_mut.settled_since.get_or_insert(now);
            if now.saturating_duration_since(settled) < Duration::from_millis(900) {
                return;
            }
            if now.saturating_duration_since(task_mut.last_hop) < Duration::from_millis(1_800) {
                return;
            }
            if task_mut.zones.is_empty() {
                state.mod_config.boss_hunt.scan_task = None;
                return;
            }
            let next_zone = task_mut.zones[task_mut.next_index % task_mut.zones.len()];
            task_mut.next_index = (task_mut.next_index + 1) % task_mut.zones.len();
            task_mut.last_hop = now;
            task_mut.settled_since = None;
            if next_zone != state.map.zone_id {
                net.send(build_change_zone(next_zone));
            }
        }
        return;
    }

    // 2. Focus Boss + Stick Boss + Auto Combo / 1-Button Burst Combo
    let burst_active = state
        .mod_config
        .boss_hunt
        .combo_burst_until
        .is_some_and(|until| now < until);
    if !burst_active {
        state.mod_config.boss_hunt.combo_burst_until = None;
    }
    let active_combo_mode = if burst_active {
        state.mod_config.boss_hunt.combo_burst_mode
    } else {
        state.mod_config.boss_hunt.auto_combo_mode
    };
    let need_boss = state.mod_config.boss_hunt.auto_focus_boss
        || state.mod_config.boss_hunt.auto_stick_boss
        || active_combo_mode > 0;
    if !need_boss {
        return;
    }

    let Some(boss) = find_live_boss(state, &state.mod_config.boss_hunt.boss_filter).cloned() else {
        return;
    };

    if state.mod_config.boss_hunt.auto_focus_boss || active_combo_mode > 0 {
        state.target.mob_index = None;
        state.target.npc_index = None;
        state.target.item_map_id = None;
        state.target.player_id = Some(boss.id);
    }

    if state.mod_config.boss_hunt.auto_stick_boss
        && now.saturating_duration_since(state.mod_config.boss_hunt.last_stick_step)
            >= Duration::from_millis(320)
    {
        let dx = (i32::from(state.player.x) - i32::from(boss.x)).abs();
        let dy = (i32::from(state.player.y) - i32::from(boss.y)).abs();
        if dx > 56 || dy > 44 {
            state.mod_config.boss_hunt.last_stick_step = now;
            let stand_x = if state.player.x <= boss.x {
                boss.x.saturating_sub(28)
            } else {
                boss.x.saturating_add(28)
            };
            xmap::fast_move_char(state, net, stand_x, boss.y);
        }
    }

    if active_combo_mode > 0
        && now.saturating_duration_since(state.mod_config.boss_hunt.last_combo_step)
            >= Duration::from_millis(260)
    {
        state.mod_config.boss_hunt.last_combo_step = now;
        if let Some(slot) = pick_boss_combo_skill(state, active_combo_mode) {
            if state.player.selected_skill != slot {
                select_skill_slot(state, net, slot);
            }
        }
        attack_remote_player(state, net, boss.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_partition_covers_every_zone_without_gaps_or_duplicates() {
        let buckets = partition_zones_for_fleet(20, 4);
        assert_eq!(buckets.len(), 4);
        let mut all: Vec<i8> = buckets.into_iter().flatten().collect();
        all.sort_unstable();
        let expected: Vec<i8> = (0..20).collect();
        assert_eq!(all, expected);
    }
}
