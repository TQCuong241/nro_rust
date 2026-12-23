use crate::{
    network::NetworkSession,
    protocol::{
        build_open_npc, build_pick_item, build_select_skill, build_use_bag_item, build_zone_chat,
    },
    state::{ActivePanel, GameState, ScreenMode, T_BOTTOM, T_TOP, TILE_SIZE, Waypoint},
};
use crate::clock::Instant;
use std::time::Duration;

pub fn update_gameplay(
    state: &mut GameState,
    net: &mut NetworkSession,
    move_x_input: f32,
    move_y_input: f32,
    jump_pressed: bool,
    dt: f32,
) {
    crate::movement::advance_movement(
        state,
        net,
        crate::input::MovementInput {
            horizontal: move_x_input,
            vertical: move_y_input,
            jump: jump_pressed,
        },
        dt,
    );
    if state.screen == ScreenMode::Game {
        if state.map.is_loading {
            let since = *state
                .mod_config
                .map_loading_since
                .get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(12) {
                state.map.is_loading = false;
                state.mod_config.map_loading_since = None;
                state.mod_config.xmap_path.clear();
                state.mod_config.xmap_step = 0;
                state.push_log("[Anti-Stuck] Hết thời gian chờ chuyển map — tự động khôi phục.".to_owned());
            }
        } else {
            state.mod_config.map_loading_since = None;
        }
    }
    if state.screen != ScreenMode::Game
        || state.map.is_loading
        || state.transport.blocks_actor(state.player.id, true)
    {
        return;
    }
    if state.player.dead {
        // C# `GameScr.AutoHoiSinh` (`GameScr.cs:1068-1075`) & `XmapController.Update` dead return
        if state.mod_config.xmap_target.is_some() {
            crate::xmap::tick_xmap(state, net);
        } else if (state.mod_config.auto_revive
            || state.mod_config.auto_revive_mode > 0
            || state.mod_config.auto_goback)
            && state.mod_config.last_revive_step.elapsed() >= Duration::from_millis(900)
        {
            state.mod_config.last_revive_step = Instant::now();
            if state.mod_config.auto_revive_mode == 2
                || (state.mod_config.auto_revive && state.mod_config.auto_revive_mode == 0)
            {
                net.send(crate::protocol::build_revive());
            } else {
                net.send(crate::protocol::build_return_home());
            }
        }
        return;
    }
    if state.player.motion.interact_on_arrival && state.player.motion.move_point.is_none() {
        state.player.motion.interact_on_arrival = false;
        interact_primary_target_skip_waypoint(state, net);
    }
    crate::map_transition::check_exit(state, net);
    if state.map.is_loading {
        return;
    }
    run_auto_mod_tick(state, net);
    crate::stat_upgrade::tick(state, net);
    crate::magic_tree::update(state, net);
}

pub fn maybe_send_position(state: &mut GameState, net: &mut NetworkSession, force: bool) {
    crate::movement::send_position(&mut state.player, &state.map, net, force);
}

pub fn move_to(state: &mut GameState, x: i16, y: i16, interact: bool) {
    if state.player.dead
        || state.map.is_loading
        || state.transport.blocks_actor(state.player.id, true)
    {
        return;
    }
    state.player.motion.move_point = Some(crate::movement::MovePoint {
        x: x.clamp(10, (state.map.pixel_width() - 10).max(10) as i16),
        y: y.clamp(0, (state.map.pixel_height() - 4).max(0) as i16),
    });
    state.player.motion.interact_on_arrival = interact;
    state.player.motion.fall_delay = 0;
}

pub fn move_to_click(state: &mut GameState, x: i16, y: i16) {
    let width = state.map.pixel_width() as i16;
    if x > width - 48 && x < width {
        move_to(state, width - 10, y, false);
        return;
    }
    if x > 0 && x < 48 {
        move_to(state, 10, y, false);
        return;
    }
    if y > state.player.y && (i32::from(x) - i32::from(state.player.x)).abs() < 12 {
        return;
    }
    let search = if !state.player.motion.can_fly || state.player.mp <= 0 {
        1000
    } else {
        0
    };
    let mut target_y = i32::from(y);
    let mut click_on_tile_top = false;
    for offset in (0..60 + search).step_by(24) {
        if target_y + offset >= state.map.pixel_height() - 24 {
            break;
        }
        if state
            .map
            .tile_type_at_pixel(i32::from(x), target_y + offset)
            & T_TOP
            != 0
        {
            target_y = (target_y + offset) / TILE_SIZE * TILE_SIZE;
            click_on_tile_top = true;
            break;
        }
    }
    for offset in (0..40 + search).step_by(24) {
        if state
            .map
            .tile_type_at_pixel(i32::from(x), target_y - offset)
            & T_TOP
            != 0
        {
            target_y = (target_y - offset) / TILE_SIZE * TILE_SIZE;
            click_on_tile_top = true;
            break;
        }
    }
    move_to(state, x, target_y as i16, false);
    if !click_on_tile_top && target_y < i32::from(state.player.y) - 50 {
        state.player.motion.fall_delay = 20;
    }
    if let Some(mp) = state.player.motion.move_point {
        state
            .server_effects
            .push(crate::combat::ActiveServerEffect::new_at_pos(
                134, mp.x, mp.y, 3, 0,
            ));
    }
}

/// Port of `GameScr.checkEffToObj` (`Game1/GameScr.cs:5975-5994`).
/// Spawns `ServerEffect` `135` (red) for attackable targets or `136` (green/gold) for NPC/item/friendly targets.
pub fn spawn_target_click_effect(state: &mut GameState) {
    let target = if let Some(mob_idx) = state.target.mob_index {
        state
            .map
            .mobs
            .iter()
            .find(|m| m.index == mob_idx)
            .map(|m| (135_i16, m.x, m.y))
    } else if let Some(npc_idx) = state.target.npc_index {
        state
            .map
            .npcs
            .iter()
            .find(|n| n.index == npc_idx)
            .map(|n| (136_i16, n.x, n.y))
    } else if let Some(item_id) = state.target.item_map_id {
        state
            .map
            .items
            .iter()
            .find(|i| i.item_map_id == item_id)
            .map(|i| (136_i16, i.x, i.y))
    } else if let Some(player_id) = state.target.player_id {
        state.remote_players.get(&player_id).map(|p| {
            let can_attack = state.player.pk_type != 0
                || p.pk_type != 0
                || (state.player.flag != 0 && p.flag != 0 && state.player.flag != p.flag);
            (if can_attack { 135_i16 } else { 136_i16 }, p.x, p.y)
        })
    } else {
        None
    };
    let Some((eff_id, tx, ty)) = target else {
        return;
    };
    let dx = (i32::from(state.player.x) - i32::from(tx)).abs();
    let loops = if dx <= 80 {
        1
    } else if dx <= 200 {
        2
    } else if dx <= 400 {
        3
    } else {
        4
    };
    state
        .server_effects
        .push(crate::combat::ActiveServerEffect::new_at_pos(
            eff_id, tx, ty, loops, 0,
        ));
}

pub fn teleport_to(state: &mut GameState, net: &mut NetworkSession, x: i16, y: i16) {
    state.player.x = x;
    state.player.y = y;
    let grounded = y % TILE_SIZE as i16 == 0
        && state.map.tile_type_at_pixel(i32::from(x), i32::from(y)) & T_TOP != 0;
    state.player.motion.reset(x, y, grounded);
    maybe_send_position(state, net, true);
}

pub fn interact_primary_target(state: &mut GameState, net: &mut NetworkSession) {
    interact_primary_target_inner(state, net, false, false);
}

pub fn interact_primary_target_skip_waypoint(state: &mut GameState, net: &mut NetworkSession) {
    interact_primary_target_inner(state, net, false, true);
}

fn interact_primary_target_inner(
    state: &mut GameState,
    net: &mut NetworkSession,
    retargeted: bool,
    skip_waypoint: bool,
) {
    if state.player.dead {
        return;
    }
    let can_enter = !skip_waypoint
        && state
            .target
            .mob_index
            .and_then(|index| state.map.mob(index))
            .is_none_or(|mob| mob.template_id == 0)
        && !state
            .task
            .as_ref()
            .is_some_and(|task| task.task_id == 0 && task.index < 6);
    if can_enter {
        if let Some(waypoint) = state
            .map
            .waypoints
            .iter()
            .find(|waypoint| {
                waypoint.is_enter
                    && crate::map_transition::reached(
                        &state.map,
                        waypoint,
                        state.player.x,
                        state.player.y,
                    )
            })
            .cloned()
        {
            enter_waypoint(state, net, &waypoint);
            return;
        }
    }
    if let Some(wp_idx) = state.target.waypoint_index {
        if let Some(wp) = state.map.waypoints.get(wp_idx).cloned() {
            enter_waypoint(state, net, &wp);
            return;
        }
        state.target.waypoint_index = None;
    }
    if let Some(item_id) = state.target.item_map_id {
        if let Some(item) = state
            .map
            .items
            .iter()
            .find(|i| i.item_map_id == item_id)
            .cloned()
        {
            if distance_i16(state.player.x, state.player.y, item.x, item.y) > 48 {
                move_to(state, item.x, item.y, true);
                return;
            }
            net.send(build_pick_item(item.item_map_id));
            return;
        }
        state.target.item_map_id = None;
    }
    if let Some(npc_idx) = state.target.npc_index {
        if let Some(npc) = state
            .map
            .npcs
            .iter()
            .find(|npc| {
                npc.index == npc_idx && state.npc_interactable(npc)
            })
            .cloned()
        {
            let dx = (i32::from(state.player.x) - i32::from(npc.x)).abs();
            let dy = (i32::from(state.player.y) - i32::from(npc.y)).abs();
            if matches!(npc.template_id, 4 | 50) {
                if dx > 72 || dy > 72 {
                    move_to(state, npc.x, npc.y, true);
                    return;
                }
                net.send(if npc.template_id == 4 {
                    crate::protocol::build_magic_tree(1)
                } else {
                    build_open_npc(i16::from(npc.template_id))
                });
                return;
            }
            let mut y_above_player = i32::from(state.player.y);
            while y_above_player > i32::from(npc.y) {
                y_above_player -= 5;
                if state.map.tile_type_at_pixel(i32::from(state.player.x), y_above_player)
                    & T_BOTTOM != 0
                {
                    state.player.motion.move_point = None;
                    state.player.motion.interact_on_arrival = false;
                    return;
                }
            }
            state.player.dir = if state.player.x < npc.x { 1 } else { -1 };
            if dy > 40 {
                state.player.y = npc.y.saturating_sub(40);
            }
            if dx >= 60 {
                let approach_x = npc.x.saturating_sub(24 * i16::from(state.player.dir));
                move_to(state, approach_x, state.player.y, true);
                return;
            }
            state.player.motion.move_point = None;
            state.player.motion.interact_on_arrival = false;
            if state.simulation_tick < state.npc_menu_ready_tick
                || state.task.as_ref().is_some_and(|task| {
                    task.task_id == 0 && task.index < 3 && npc.template_id == 3
                })
            {
                return;
            }
            maybe_send_position(state, net, true);
            if net.send(build_open_npc(i16::from(npc.template_id))) {
                state.npc_menu_ready_tick = state.simulation_tick.saturating_add(50);
            }
            return;
        }
        state.target.npc_index = None;
    }
    if crate::special_skills::try_activate(
        state,
        net,
        state.target.mob_index,
        state.target.player_id,
    ) {
        return;
    }
    if (state.target.mob_index.is_some() || state.target.player_id.is_some())
        && notify_if_insufficient_ki(state)
    {
        return;
    }
    if let Some(mob_idx) = state.target.mob_index {
        attack_mob_by_index(state, net, mob_idx);
        return;
    }
    if let Some(player_id) = state.target.player_id {
        attack_remote_player(state, net, player_id);
        return;
    }
    if !retargeted {
        select_nearest_target(state);
        if state.target.mob_index.is_some()
            || state.target.npc_index.is_some()
            || state.target.item_map_id.is_some()
            || state.target.waypoint_index.is_some()
        {
            interact_primary_target_inner(state, net, true, skip_waypoint);
        }
    }
}

pub fn select_nearest_target(state: &mut GameState) {
    let px = state.player.x;
    let py = state.player.y;
    state.target = Default::default();

    if let Some(item) = state
        .map
        .items
        .iter()
        .min_by_key(|i| distance_i16(px, py, i.x, i.y))
        .filter(|i| distance_i16(px, py, i.x, i.y) <= 120)
    {
        state.target.item_map_id = Some(item.item_map_id);
        return;
    }

    if let Some(mob) = state
        .map
        .mobs
        .iter()
        .filter(|m| m.hp > 0 && m.status != 0 && m.status != 1)
        .min_by_key(|m| distance_i16(px, py, m.x, m.y))
    {
        state.target.mob_index = Some(mob.index);
        return;
    }

    if let Some(npc) = state
        .map
        .npcs
        .iter()
        .filter(|npc| state.npc_interactable(npc))
        .min_by_key(|n| distance_i16(px, py, n.x, n.y))
    {
        state.target.npc_index = Some(npc.index);
    }
}

pub fn select_skill_shortcut(state: &mut GameState, net: &mut NetworkSession, slot: usize) {
    let Some(index) = state.player.skill_shortcut(slot) else {
        return;
    };
    let changed = index != state.player.selected_skill;
    if changed {
        select_skill_slot(state, net, index);
    }
    if crate::special_skills::try_activate(
        state,
        net,
        state.target.mob_index,
        state.target.player_id,
    ) || notify_if_insufficient_ki(state) {
        return;
    }
    if let Some(index) = state.target.mob_index {
        attack_mob_by_index(state, net, index);
    } else if let Some(id) = state.target.player_id {
        attack_remote_player(state, net, id);
    } else if !changed {
        select_skill_slot(state, net, index);
    }
}

pub fn select_skill_slot(state: &mut GameState, net: &mut NetworkSession, slot: usize) {
    if slot >= state.player.skills.len() {
        return;
    }
    state.player.selected_skill = slot;
    let template_id = state.player.skills[slot].template_id;
    let skill_name = state.player.skills[slot].name.clone();
    net.send(build_select_skill(template_id));
    state.push_log(format!("Chọn kỹ năng: {skill_name}"));
}

pub(crate) fn skill_mana_type_and_cost(
    state: &GameState,
    skill: &crate::state::LearnedSkill,
) -> (i8, i64) {
    let class_key = u8::try_from(state.player.class_id).unwrap_or(0);
    let mana_type = state
        .skill_templates
        .get(&(class_key, skill.template_id))
        .map_or(0, |template| template.mana_use_type);
    let cost = match mana_type {
        2 => 1,
        1 => ((i128::from(skill.mana_use) * i128::from(state.player.max_mp.max(0))) / 100) as i64,
        _ => i64::from(skill.mana_use),
    };
    (mana_type, cost.max(0))
}

pub(crate) fn notify_if_insufficient_ki(state: &mut GameState) -> bool {
    let Some(skill) = state.player.skills.get(state.player.selected_skill) else {
        return false;
    };
    let (_, cost) = skill_mana_type_and_cost(state, skill);
    if state.player.mp >= cost {
        return false;
    }
    let notice = format!("Không đủ KI để dùng {} ({}/{} KI)", skill.name, state.player.mp.max(0), cost);
    if !state.info_toasts.back().is_some_and(|(text, at)| {
        text == &notice && at.elapsed() < Duration::from_secs(2)
    }) {
        state.push_info_toast(notice);
    }
    true
}

fn has_auto_training(state: &GameState) -> bool {
    state.item_times.iter().any(|entry| entry.icon_id == 4387 && entry.remaining_secs() > 0)
}

fn has_attack_stamina(state: &GameState) -> bool {
    state.player.stamina > 0 || has_auto_training(state)
}

pub(crate) fn can_start_attack(state: &GameState) -> bool {
    !state.player.dead
        && !state.transport.blocks_actor(state.player.id, true)
        && !state.map.is_loading
        && !state.player.status_effects.blocks_attack()
        && !state.player.visuals.blocks_motion()
        && state.player.visuals.pending_skill.is_none()
        && state
            .player
            .attack_state
            .as_ref()
            .is_none_or(|attack| attack.finished)
        && !state
            .darts
            .iter()
            .any(|dart| !dart.is_monster && dart.owner_id == Some(state.player.id))
        && !state
            .arrows
            .iter()
            .any(|arrow| arrow.owner_id == Some(state.player.id))
        && state
            .player
            .skills
            .get(state.player.selected_skill)
            .is_none_or(|skill| {
                let (_, cost) = skill_mana_type_and_cost(state, skill);
                state.player.mp >= cost
                    && has_attack_stamina(state)
                    && skill.last_used.is_none_or(|last| {
                        last.elapsed() >= Duration::from_millis(skill.cooldown_ms)
                    })
            })
}

fn start_local_attack(
    state: &mut GameState,
    net: &mut NetworkSession,
    mob: Option<u8>,
    character: Option<i32>,
) {
    crate::special_skills::cancel_recovery(state, net);
    let skill = state
        .player
        .skills
        .get(state.player.selected_skill)
        .cloned();
    let skill_id = skill.as_ref().map_or(
        match state.player.gender {
            1 => 14,
            2 => 28,
            _ => 0,
        },
        |skill| skill.skill_id,
    );
    if let Some(skill) = &skill {
        if !net.send(build_select_skill(skill.template_id)) {
            return;
        }
    }
    // The original client sends the Liên Hoàn mob hit directly, independent of its combo paint.
    let direct_mob_hit =
        mob.filter(|_| skill.as_ref().is_some_and(|skill| skill.template_id == 17));
    if let Some(index) = direct_mob_hit {
        if !net.send(crate::protocol::build_attack_mob(index as i8)) {
            return;
        }
    }
    crate::combat_runtime::begin_attack(
        state,
        state.player.id,
        skill_id,
        mob.into_iter().collect(),
        character.into_iter().collect(),
    );
    if direct_mob_hit.is_some() {
        if let Some(attack) = &mut state.player.attack_state {
            attack.attack_sent = true;
        }
    }
    spend_skill(state, state.player.selected_skill);
}

pub(crate) fn spend_skill(state: &mut GameState, slot: usize) {
    let Some((mana_type, cost)) = state
        .player
        .skills
        .get(slot)
        .map(|skill| skill_mana_type_and_cost(state, skill))
    else {
        return;
    };
    if let Some(skill) = state.player.skills.get_mut(slot) {
        skill.last_used = Some(Instant::now());
        // Stamina is synchronized by the server at its own attack-count interval.
        state.player.mp = match mana_type {
            2 => state.player.mp.min(1),
            _ => state.player.mp.saturating_sub(cost).max(0),
        };
    }
}

pub fn attack_mob_by_index(state: &mut GameState, net: &mut NetworkSession, mob_idx: u8) {
    if crate::special_skills::try_activate(state, net, Some(mob_idx), None) {
        return;
    }
    if !can_start_attack(state) {
        return;
    }
    let Some(mob) = state
        .map
        .mobs
        .iter()
        .find(|mob| mob.index == mob_idx && mob.hp > 0 && !matches!(mob.status, 0 | 1))
        .cloned()
    else {
        state.target.mob_index = None;
        return;
    };
    let (range_x, range_y) = state
        .player
        .skills
        .get(state.player.selected_skill)
        .map_or((56, 40), |skill| (skill.dx.max(48), skill.dy.max(24)));
    if (i32::from(state.player.x) - i32::from(mob.x)).abs() > i32::from(range_x)
        || (i32::from(state.player.y) - i32::from(mob.y)).abs() > i32::from(range_y)
    {
        let stand_x = if state.player.x <= mob.x {
            (mob.x - 24).max(16)
        } else {
            mob.x + 24
        };
        state.target = Default::default();
        state.target.mob_index = Some(mob_idx);
        move_to(state, stand_x, mob.y, true);
        return;
    }
    start_local_attack(state, net, Some(mob_idx), None);
}

pub fn attack_remote_player(state: &mut GameState, net: &mut NetworkSession, player_id: i32) {
    if crate::special_skills::try_activate(state, net, None, Some(player_id)) {
        return;
    }
    if !can_start_attack(state) {
        return;
    }
    let Some(target) = state.remote_players.get(&player_id).cloned() else {
        state.target.player_id = None;
        return;
    };
    if target.dead {
        return;
    }
    let (range_x, range_y) = state
        .player
        .skills
        .get(state.player.selected_skill)
        .map_or((56, 40), |skill| (skill.dx.max(48), skill.dy.max(24)));
    if (i32::from(state.player.x) - i32::from(target.x)).abs() > i32::from(range_x)
        || (i32::from(state.player.y) - i32::from(target.y)).abs() > i32::from(range_y)
    {
        state.target = Default::default();
        state.target.player_id = Some(player_id);
        move_to(state, target.x, target.y, true);
        return;
    }
    start_local_attack(state, net, None, Some(player_id));
}

pub fn enter_waypoint(state: &mut GameState, net: &mut NetworkSession, wp: &Waypoint) {
    if state.map.is_loading || state.player.dead {
        return;
    }
    if wp.is_enter
        && state
            .task
            .as_ref()
            .is_some_and(|task| task.task_id == 0 && task.index < 6)
    {
        return;
    }
    state.transition.suppressed = None;
    if !crate::map_transition::reached(&state.map, wp, state.player.x, state.player.y) {
        let target_x = (i32::from(wp.min_x) + i32::from(wp.max_x)) / 2;
        let target_y = if !wp.is_enter && i32::from(wp.max_y) > i32::from(wp.min_y) + 24 {
            ((i32::from(wp.min_y) + i32::from(wp.max_y)) / 2) as i16
        } else {
            wp.max_y
        };
        state.transition.destination = Some(wp.clone());
        move_to(state, target_x as i16, target_y, false);
        return;
    }
    crate::map_transition::request(state, net, Some(wp));
    if state.map.is_loading {
        state.push_log(format!("Đang chuyển map qua cổng: {}", wp.name));
    }
}

pub fn senzu_bean_count(state: &GameState) -> i64 {
    state
        .player
        .inventory
        .iter()
        .flatten()
        .filter(|item| {
            state
                .item_templates
                .get(&item.template_id)
                .is_some_and(|template| template.item_type == 6)
        })
        .fold(0_i64, |count, item| {
            count.saturating_add(item.quantity.max(0))
        })
}

pub fn use_senzu_bean(state: &mut GameState, net: &mut NetworkSession) -> bool {
    let bean_slot = state.player.inventory.iter().position(|slot| {
        let Some(item) = slot else { return false };
        if item.quantity <= 0 {
            return false;
        }
        state
            .item_templates
            .get(&item.template_id)
            .is_some_and(|tpl| tpl.item_type == 6)
    });
    if let Some(slot) = bean_slot.and_then(|slot| i8::try_from(slot).ok()) {
        if net.send(build_use_bag_item(slot)) {
            state.mod_config.last_bean_step = Some(Instant::now());
        }
        return true;
    }
    false
}

pub fn submit_chat_or_command(state: &mut GameState, net: &mut NetworkSession, raw: &str) {
    let text = raw.trim();
    if text.is_empty() {
        return;
    }
    if handle_mod_chat_command(state, net, text) {
        return;
    }
    if let Some(global_text) = text.strip_prefix("/tg ").map(str::trim) {
        if !global_text.is_empty() {
            if let Ok(packet) = crate::protocol::build_global_chat(global_text) {
                net.send(packet);
            }
        }
        return;
    }
    match state.chat_channel {
        crate::state::ChatChannel::Zone => {
            if let Ok(packet) = build_zone_chat(text) {
                net.send(packet);
            }
        }
        crate::state::ChatChannel::Global => {
            if let Ok(packet) = crate::protocol::build_global_chat(text) {
                net.send(packet);
            }
        }
        crate::state::ChatChannel::Private(player_id) => {
            if let Ok(packet) = crate::protocol::build_private_chat(player_id, text) {
                net.send(packet);
            }
        }
    }
}

pub fn handle_mod_chat_command(
    state: &mut GameState,
    net: &mut NetworkSession,
    text: &str,
) -> bool {
    match text {
        "ts" | "ts1" => {
            state.mod_config.auto_attack = !state.mod_config.auto_attack;
            let msg = format!(
                "Tàn sát quái: {}",
                if state.mod_config.auto_attack {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "ak" => {
            state.mod_config.auto_ak = !state.mod_config.auto_ak;
            let msg = format!(
                "Tự động đánh: {}",
                if state.mod_config.auto_ak {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "dc" => {
            state.mod_config.dich_chuyen_pem = !state.mod_config.dich_chuyen_pem;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Dịch chuyển quái: {}",
                if state.mod_config.dich_chuyen_pem {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "ahs" => {
            state.mod_config.auto_revive = !state.mod_config.auto_revive;
            let msg = format!(
                "Auto Hồi Sinh: {}",
                if state.mod_config.auto_revive {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "anhat" | "nhat" => {
            state.mod_config.auto_pick = !state.mod_config.auto_pick;
            let msg = format!(
                "Auto Nhặt: {}",
                if state.mod_config.auto_pick {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "itm" => {
            state.mod_config.pick_only_mine = !state.mod_config.pick_only_mine;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Lọc không nhặt vật phẩm của người khác: {}",
                if state.mod_config.pick_only_mine {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "sln" => {
            state.mod_config.pick_mob.is_limit_times_pick_item =
                !state.mod_config.pick_mob.is_limit_times_pick_item;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Giới hạn số lần nhặt là {}: {}",
                state.mod_config.pick_mob.times_auto_pick_item_max,
                if state.mod_config.pick_mob.is_limit_times_pick_item {
                    "Bật"
                } else {
                    "Tắt"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "add" => {
            if let Some(mob_idx) = state.target.mob_index {
                let list = &mut state.mod_config.pick_mob.id_mobs_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == mob_idx) {
                    list.remove(pos);
                    format!("Đã xoá mob: {mob_idx}")
                } else {
                    list.push(mob_idx);
                    format!("Đã thêm mob: {mob_idx}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else if let Some(item_tpl_id) = state.target.item_map_id.and_then(|id| {
                state
                    .map
                    .items
                    .iter()
                    .find(|i| i.item_map_id == id)
                    .map(|i| i.template_id)
            }) {
                let item_name = state
                    .item_templates
                    .get(&item_tpl_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Item")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.id_item_picks;
                let msg = if let Some(pos) = list.iter().position(|&id| id == item_tpl_id) {
                    list.remove(pos);
                    format!(
                        "Đã xoá khỏi danh sách chỉ tự động nhặt item: {item_name}[{item_tpl_id}]"
                    )
                } else {
                    list.push(item_tpl_id);
                    format!(
                        "Đã thêm vào danh sách chỉ tự động nhặt item: {item_name}[{item_tpl_id}]"
                    )
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else {
                state.push_info_toast(
                    "Cần trỏ vào quái hay vật phẩm cần thêm vào danh sách".to_owned(),
                );
            }
            true
        }
        "addd" => {
            if let Some(mob_tpl_id) = state
                .target
                .mob_index
                .and_then(|idx| state.map.mob(idx))
                .map(|m| m.template_id)
            {
                let mob_name = mob_template_by_id(state, mob_tpl_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Quái")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.type_mobs_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == mob_tpl_id) {
                    list.remove(pos);
                    format!("Đã xoá loại mob: {mob_name}[{mob_tpl_id}]")
                } else {
                    list.push(mob_tpl_id);
                    format!("Đã thêm loại mob: {mob_name}[{mob_tpl_id}]")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else if let Some(item_type) = state
                .target
                .item_map_id
                .and_then(|id| state.map.items.iter().find(|i| i.item_map_id == id))
                .and_then(|item| state.item_templates.get(&item.template_id))
                .map(|tpl| tpl.item_type)
            {
                let list = &mut state.mod_config.pick_mob.type_item_picks;
                let msg = if let Some(pos) = list.iter().position(|&t| t == item_type) {
                    list.remove(pos);
                    format!("Đã xoá khỏi danh sách chỉ tự động nhặt loại item: {item_type}")
                } else {
                    list.push(item_type);
                    format!("Đã thêm vào danh sách chỉ tự động nhặt loại item: {item_type}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else {
                state.push_info_toast(
                    "Cần trỏ vào quái hay vật phẩm cần thêm vào danh sách".to_owned(),
                );
            }
            true
        }
        "blocki" => {
            if let Some(item_tpl_id) = state.target.item_map_id.and_then(|id| {
                state
                    .map
                    .items
                    .iter()
                    .find(|i| i.item_map_id == id)
                    .map(|i| i.template_id)
            }) {
                let item_name = state
                    .item_templates
                    .get(&item_tpl_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Item")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.id_item_blocks;
                let msg = if let Some(pos) = list.iter().position(|&id| id == item_tpl_id) {
                    list.remove(pos);
                    format!(
                        "Đã xoá khỏi danh sách không tự động nhặt item: {item_name}[{item_tpl_id}]"
                    )
                } else {
                    list.push(item_tpl_id);
                    format!(
                        "Đã thêm vào danh sách không tự động nhặt item: {item_name}[{item_tpl_id}]"
                    )
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else {
                state.push_info_toast("Cần trỏ vào vật phẩm cần chặn khi auto nhặt".to_owned());
            }
            true
        }
        "clri" => {
            let pm = &mut state.mod_config.pick_mob;
            pm.id_item_picks.clear();
            pm.type_item_picks.clear();
            pm.type_item_blocks.clear();
            pm.id_item_blocks = crate::state::PICK_MOB_ID_ITEM_BLOCK_BASE.to_vec();
            let msg = "Danh sách lọc item đã được đặt lại mặc định".to_owned();
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "cnn" => {
            let pm = &mut state.mod_config.pick_mob;
            pm.id_item_picks.clear();
            pm.type_item_picks.clear();
            pm.type_item_blocks.clear();
            pm.id_item_blocks = crate::state::PICK_MOB_ID_ITEM_BLOCK_BASE.to_vec();
            pm.id_item_picks.push(77);
            pm.id_item_picks.push(861);
            let msg = "Đã cài đặt chỉ nhặt ngọc (của tàn sát)".to_owned();
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "clrm" => {
            state.mod_config.pick_mob.id_mobs_tan_sat.clear();
            state.mod_config.pick_mob.type_mobs_tan_sat.clear();
            let msg = "Đã xoá danh sách đánh quái".to_owned();
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "skill" => {
            if let Some(skill) = state.player.skills.get(state.player.selected_skill).cloned() {
                let list = &mut state.mod_config.pick_mob.id_skills_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == skill.template_id) {
                    list.remove(pos);
                    format!(
                        "Đã xoá khỏi danh sách skill sử dụng tự động đánh quái skill: {}[{}]",
                        skill.name, skill.template_id
                    )
                } else {
                    list.push(skill.template_id);
                    format!(
                        "Đã thêm vào danh sách skill sử dụng tự động đánh quái skill: {}[{}]",
                        skill.name, skill.template_id
                    )
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            }
            true
        }
        "clrs" => {
            state.mod_config.pick_mob.id_skills_tan_sat =
                crate::state::PICK_MOB_ID_SKILLS_BASE.to_vec();
            let msg = "Đã đặt danh sách skill sử dụng tự động đánh quái về mặc định".to_owned();
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "abf" => {
            if state.mod_config.auto_bean_hp_percent == 0
                && state.mod_config.auto_bean_mp_percent == 0
            {
                state.mod_config.auto_bean_hp_percent = 20;
                state.mod_config.auto_bean_mp_percent = 20;
                let msg = "Tự động sử dụng đậu thần khi HP dưới 20%, MP dưới 20%".to_owned();
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            } else {
                state.mod_config.auto_bean_hp_percent = 0;
                state.mod_config.auto_bean_mp_percent = 0;
                let msg = "Tự động sử dụng đậu thần: Tắt".to_owned();
                state.push_info_toast(msg.clone());
                state.push_log(msg);
            }
            crate::rms::save_mod_prefs(&state.mod_config);
            true
        }
        "nsq" => {
            state.mod_config.avoid_super_mob = !state.mod_config.avoid_super_mob;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Tàn sát né siêu quái: {}",
                if state.mod_config.avoid_super_mob {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "vdh" => {
            state.mod_config.pick_mob.vuot_dia_hinh = !state.mod_config.pick_mob.vuot_dia_hinh;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Tự động đánh quái vượt địa hình: {}",
                if state.mod_config.pick_mob.vuot_dia_hinh {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "xt" => {
            state.mod_config.cross_terrain = !state.mod_config.cross_terrain;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Vượt địa hình xuyên tường: {}",
                if state.mod_config.cross_terrain {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "tbb" => {
            state.mod_config.show_boss_notify = !state.mod_config.show_boss_notify;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Thông báo Boss: {}",
                if state.mod_config.show_boss_notify {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "mod" => {
            state.active_panel = if state.active_panel == ActivePanel::ModSettings {
                ActivePanel::None
            } else {
                ActivePanel::ModSettings
            };
            true
        }
        "lineboss" | "kb" => {
            state.mod_config.show_boss_line = !state.mod_config.show_boss_line;
            crate::rms::save_mod_prefs(&state.mod_config);
            let msg = format!(
                "Kẻ đường dẫn Boss: {}",
                if state.mod_config.show_boss_line {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            );
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "kv" => {
            state.mod_config.lock_position = !state.mod_config.lock_position;
            if state.mod_config.lock_position {
                state.mod_config.lock_x = state.player.x;
                state.mod_config.lock_y = state.player.y;
                state.push_info_toast(format!(
                    "Khóa vị trí: [Bật] ({}, {})",
                    state.player.x, state.player.y
                ));
            } else {
                state.push_info_toast("Khóa vị trí: [Tắt]".to_owned());
            }
            true
        }
        "xoanen" => {
            state.mod_config.hide_background = !state.mod_config.hide_background;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Xóa nền tối ưu FPS: {}",
                if state.mod_config.hide_background {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "anng" => {
            state.mod_config.hide_other_players = !state.mod_config.hide_other_players;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Ẩn người chơi khác: {}",
                if state.mod_config.hide_other_players {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "giamfx" => {
            state.mod_config.reduce_effects = !state.mod_config.reduce_effects;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Giảm hiệu ứng nặng: {}",
                if state.mod_config.reduce_effects {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "fps" => {
            state.mod_config.show_fps = !state.mod_config.show_fps;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Hiện FPS & Ping: {}",
                if state.mod_config.show_fps {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "menucu" => {
            state.mod_config.classic_menu = true;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast("Đã chuyển sang Menu Đời Cũ (Cổ điển)".to_owned());
            true
        }
        "menumoi" => {
            state.mod_config.classic_menu = false;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast("Đã chuyển sang menu đời mới".to_owned());
            true
        }
        "doimenu" => {
            state.mod_config.classic_menu = !state.mod_config.classic_menu;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(if state.mod_config.classic_menu {
                "Đã chuyển sang Menu Đời Cũ (Cổ điển)".to_owned()
            } else {
                "Đã chuyển sang menu đời mới".to_owned()
            });
            true
        }
        "ar" | "autoreconnect" => {
            state.mod_config.auto_reconnect = !state.mod_config.auto_reconnect;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Tự kết nối lại: {}",
                if state.mod_config.auto_reconnect {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "neboss" => {
            state.mod_config.auto_dodge_boss = !state.mod_config.auto_dodge_boss;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto đổi khu né Boss: {}",
                if state.mod_config.auto_dodge_boss {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "xoaychieu" => {
            state.mod_config.auto_skill_rotation = !state.mod_config.auto_skill_rotation;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto xoay vòng chiêu: {}",
                if state.mod_config.auto_skill_rotation {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "farm" => {
            state.mod_config.show_farm_hud = !state.mod_config.show_farm_hud;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Thống kê Farm HUD: {}",
                if state.mod_config.show_farm_hud {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "rsfarm" => {
            state.farm_stats.reset();
            state.push_info_toast("Đã reset thống kê phiên Farm".to_owned());
            true
        }
        "pfarm" => {
            state.mod_config.apply_profile_farm();
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast("Đã áp dụng Profile: Treo Đệ / Farm".to_owned());
            true
        }
        "pboss" => {
            state.mod_config.apply_profile_boss();
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast("Đã áp dụng Profile: Săn Boss".to_owned());
            true
        }
        "pfps" => {
            state.mod_config.apply_profile_max_fps();
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast("Đã áp dụng Profile: Siêu Nhẹ / Max FPS".to_owned());
            true
        }
        "mb" | "mobile" => {
            state.mod_config.mobile_mode = !state.mod_config.mobile_mode;
            crate::rms::save_mobile_mode(state.mod_config.mobile_mode);
            state.mobile_touch.reset_controls();
            let msg = if state.mod_config.mobile_mode {
                "Chế độ Mobile (Cảm ứng): [Bật]".to_owned()
            } else {
                "Chế độ Mobile (Cảm ứng): [Tắt] (PC)".to_owned()
            };
            state.push_info_toast(msg.clone());
            state.push_log(msg);
            true
        }
        "xmp" => {
            if state.mod_config.xmap_target.is_some() {
                crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
            } else {
                state.active_panel = ActivePanel::Xmap;
            }
            true
        }
        "bean" => {
            if !use_senzu_bean(state, net) {
                state.push_info_toast("Không còn Đậu thần trong hành trang".to_owned());
            }
            true
        }
        "vutdo" | "vutrac" => {
            let next = !state.mod_config.auto_discard_non_skh;
            crate::auto_items::set_auto_discard_enabled(state, next);
            true
        }
        "vutdtl" => {
            let next = !state.mod_config.auto_discard_god_items;
            crate::auto_items::set_auto_discard_god_items(state, next);
            crate::rms::save_mod_prefs(&state.mod_config);
            true
        }
        "tatmo" | "tatsd" => {
            crate::auto_items::clear_all_auto_items(state);
            state.push_info_toast("Đã tắt toàn bộ Auto sử dụng / Auto mở / Vứt đồ".to_owned());
            true
        }
        "goback" => {
            if state.mod_config.auto_goback {
                state.mod_config.auto_goback = false;
                state.push_info_toast("Auto Goback 24/24: [Tắt]".to_owned());
            } else {
                state.mod_config.auto_goback = true;
                if state.mod_config.goback_map_id.is_none() {
                    state.mod_config.goback_map_id = Some(state.map.map_id);
                    state.mod_config.goback_zone_id = Some(state.map.zone_id);
                    state.mod_config.goback_x = Some(state.player.x);
                    state.mod_config.goback_y = Some(state.player.y);
                    state.mod_config.goback_auto_farm = state.mod_config.auto_attack;
                    state.mod_config.goback_auto_pick = state.mod_config.auto_pick;
                }
                state.push_info_toast(format!(
                    "Auto Goback 24/24: [Bật] (Map {} Khu {})",
                    state.mod_config.goback_map_id.unwrap_or(state.map.map_id),
                    state.mod_config.goback_zone_id.unwrap_or(state.map.zone_id)
                ));
            }
            true
        }
        "khuvang" => {
            request_empty_zone_switch(state, net);
            state.push_info_toast("Đang tìm khu vắng người nhất...".to_owned());
            true
        }
        "akhuvang" => {
            state.mod_config.auto_empty_zone = !state.mod_config.auto_empty_zone;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto đổi khu vắng: {}",
                if state.mod_config.auto_empty_zone {
                    "[Bật]"
                } else {
                    "[Tắt]"
                }
            ));
            true
        }
        "thudau" => {
            state.mod_config.auto_harvest_beans = !state.mod_config.auto_harvest_beans;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto thu đậu tại nhà: {}",
                if state.mod_config.auto_harvest_beans { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "chodau" => {
            state.mod_config.auto_donate_beans = !state.mod_config.auto_donate_beans;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto cho đậu bang hội: {}",
                if state.mod_config.auto_donate_beans { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "xindau" => {
            state.mod_config.auto_ask_beans = !state.mod_config.auto_ask_beans;
            state.push_info_toast(format!(
                "Auto xin đậu bang hội: {}",
                if state.mod_config.auto_ask_beans { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "dehoi" => {
            state.mod_config.auto_attack_on_pet_call = !state.mod_config.auto_attack_on_pet_call;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Tự đánh khi đệ hỏi: {}",
                if state.mod_config.auto_attack_on_pet_call { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "catvip" => {
            state.mod_config.auto_store_vip_to_box = !state.mod_config.auto_store_vip_to_box;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Tự cất đồ 4★+/SPL/ĐTL/SKH vào rương: {}",
                if state.mod_config.auto_store_vip_to_box { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "banrac" => {
            state.mod_config.auto_sell_trash_under_4star = !state.mod_config.auto_sell_trash_under_4star;
            crate::rms::save_mod_prefs(&state.mod_config);
            state.push_info_toast(format!(
                "Auto bán rác dưới 4★: {}",
                if state.mod_config.auto_sell_trash_under_4star { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "banracngay" => {
            if !crate::fleet_automation::start_sell_trash_trip(state) {
                state.push_info_toast("Không có trang bị rác dưới 4★ trong hành trang.".to_owned());
            }
            true
        }
        "bomong" => {
            let next = !state.mod_config.bo_mong.enabled;
            crate::bo_mong::set_bo_mong_enabled(state, next);
            true
        }
        "bamboss" => {
            state.mod_config.boss_hunt.auto_stick_boss = !state.mod_config.boss_hunt.auto_stick_boss;
            state.mod_config.boss_hunt.auto_focus_boss = state.mod_config.boss_hunt.auto_stick_boss;
            state.push_info_toast(format!(
                "Auto Bám & Focus Boss: {}",
                if state.mod_config.boss_hunt.auto_stick_boss { "[Bật]" } else { "[Tắt]" }
            ));
            true
        }
        "comboboss" => {
            state.mod_config.boss_hunt.auto_combo_mode =
                (state.mod_config.boss_hunt.auto_combo_mode + 1) % 4;
            let label = match state.mod_config.boss_hunt.auto_combo_mode {
                1 => "Xoay Skill Boss",
                2 => "Sốc Dame Boss",
                3 => "Spam Skill Chính",
                _ => "Tắt",
            };
            state.push_info_toast(format!("Auto Combo Boss: [{label}]"));
            true
        }
        "tatall" => {
            crate::advanced_utils::stop_all_advanced_utils(state);
            crate::fleet_automation::stop_auto_trade_and_sell(state);
            crate::auto_items::clear_all_auto_items(state);
            state.mod_config.bo_mong.enabled = false;
            state.mod_config.boss_hunt.scan_task = None;
            state.mod_config.boss_hunt.auto_combo_mode = 0;
            state.mod_config.auto_attack = false;
            state.mod_config.auto_goback = false;
            state.push_info_toast("Đã tắt toàn bộ Auto!".to_owned());
            true
        }
        _ if text.starts_with("dapdo") => {
            // Usage: `dapdo <slot> <target_stars>` (e.g. `dapdo 0 8`)
            let mut parts = text.split_whitespace();
            let _ = parts.next();
            let slot = parts.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let stars = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(8);
            crate::advanced_utils::start_auto_upgrade(
                state,
                crate::advanced_utils::AutoUpgradeKind::Crystalize,
                slot,
                0,
                stars,
                0,
            );
            true
        }
        _ if text.starts_with("noitai") => {
            // Usage: `noitai <keyword> <min_val>` or `noitai vip <keyword> <min_val>`
            let tokens: Vec<&str> = text.split_whitespace().collect();
            let (use_vip, rest) = if tokens.get(1).is_some_and(|s| s.eq_ignore_ascii_case("vip")) {
                (true, &tokens[2..])
            } else {
                (false, &tokens[1..])
            };
            let min_val = rest.last().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let kw_end = if rest.last().and_then(|s| s.parse::<u32>().ok()).is_some() {
                rest.len().saturating_sub(1)
            } else {
                rest.len()
            };
            let kw = rest[..kw_end].join(" ");
            crate::advanced_utils::start_auto_intrinsic(state, use_vip, kw, min_val);
            true
        }
        _ if text.starts_with("quaytd") => {
            let spins = text
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(10);
            crate::advanced_utils::start_auto_lucky_wheel(state, spins, 1);
            true
        }
        _ if text.starts_with("xmp") => {
            if let Ok(target_map) = text.trim_start_matches("xmp").trim().parse::<i32>() {
                crate::xmap::start_xmap(state, net, target_map);
                return true;
            }
            false
        }
        _ if text.starts_with("spd") => {
            if let Ok(speed) = text.trim_start_matches("spd").trim().parse::<f32>() {
                let clamped = speed.clamp(0.5, 4.0);
                state.mod_config.game_speed = clamped;
                state.push_info_toast(format!("Tốc độ game: {clamped:.1}x"));
                return true;
            }
            false
        }
        _ if text.starts_with("sln") => {
            if let Ok(limit) = text.trim_start_matches("sln").trim().parse::<u8>() {
                state.mod_config.pick_mob.times_auto_pick_item_max = limit;
                crate::rms::save_mod_prefs(&state.mod_config);
                let msg = format!("Số lần nhặt giới hạn là: {limit}");
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("addtm") => {
            if let Ok(tpl_id) = text.trim_start_matches("addtm").trim().parse::<u8>() {
                let mob_name = mob_template_by_id(state, tpl_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Quái")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.type_mobs_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == tpl_id) {
                    list.remove(pos);
                    format!("Đã xoá loại mob: {mob_name}[{tpl_id}]")
                } else {
                    list.push(tpl_id);
                    format!("Đã thêm loại mob: {mob_name}[{tpl_id}]")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("addm") => {
            if let Ok(mob_id) = text.trim_start_matches("addm").trim().parse::<u8>() {
                let list = &mut state.mod_config.pick_mob.id_mobs_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == mob_id) {
                    list.remove(pos);
                    format!("Đã xoá mob: {mob_id}")
                } else {
                    list.push(mob_id);
                    format!("Đã thêm mob: {mob_id}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("addti") => {
            if let Ok(item_type) = text.trim_start_matches("addti").trim().parse::<i8>() {
                let list = &mut state.mod_config.pick_mob.type_item_picks;
                let msg = if let Some(pos) = list.iter().position(|&t| t == item_type) {
                    list.remove(pos);
                    format!("Đã xoá khỏi danh sách chỉ tự động nhặt loại item: {item_type}")
                } else {
                    list.push(item_type);
                    format!("Đã thêm vào danh sách chỉ tự động nhặt loại item: {item_type}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("addi") => {
            if let Ok(item_id) = text.trim_start_matches("addi").trim().parse::<i16>() {
                let item_name = state
                    .item_templates
                    .get(&item_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Item")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.id_item_picks;
                let msg = if let Some(pos) = list.iter().position(|&id| id == item_id) {
                    list.remove(pos);
                    format!("Đã xoá khỏi danh sách chỉ tự động nhặt item: {item_name}[{item_id}]")
                } else {
                    list.push(item_id);
                    format!("Đã thêm vào danh sách chỉ tự động nhặt item: {item_name}[{item_id}]")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("blockti") => {
            if let Ok(item_type) = text.trim_start_matches("blockti").trim().parse::<i8>() {
                let list = &mut state.mod_config.pick_mob.type_item_blocks;
                let msg = if let Some(pos) = list.iter().position(|&t| t == item_type) {
                    list.remove(pos);
                    format!("Đã xoá khỏi danh sách không tự động nhặt loại item: {item_type}")
                } else {
                    list.push(item_type);
                    format!("Đã thêm vào danh sách không tự động nhặt loại item: {item_type}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("blocki") => {
            if let Ok(item_id) = text.trim_start_matches("blocki").trim().parse::<i16>() {
                let item_name = state
                    .item_templates
                    .get(&item_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Item")
                    .to_owned();
                let list = &mut state.mod_config.pick_mob.id_item_blocks;
                let msg = if let Some(pos) = list.iter().position(|&id| id == item_id) {
                    list.remove(pos);
                    format!(
                        "Đã xoá khỏi danh sách không tự động nhặt item: {item_name}[{item_id}]"
                    )
                } else {
                    list.push(item_id);
                    format!(
                        "Đã thêm vào danh sách không tự động nhặt item: {item_name}[{item_id}]"
                    )
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("skillid") => {
            if let Ok(skill_id) = text.trim_start_matches("skillid").trim().parse::<i16>() {
                let list = &mut state.mod_config.pick_mob.id_skills_tan_sat;
                let msg = if let Some(pos) = list.iter().position(|&id| id == skill_id) {
                    list.remove(pos);
                    format!("Đã xoá khỏi danh sách skill sử dụng tự động đánh quái skill: {skill_id}")
                } else {
                    list.push(skill_id);
                    format!("Đã thêm vào danh sách skill sử dụng tự động đánh quái skill: {skill_id}")
                };
                state.push_info_toast(msg.clone());
                state.push_log(msg);
                return true;
            }
            false
        }
        _ if text.starts_with("abf") => {
            let rest = text.trim_start_matches("abf").trim();
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() == 2 {
                if let (Ok(hp), Ok(mp)) = (parts[0].parse::<u8>(), parts[1].parse::<u8>()) {
                    state.mod_config.auto_bean_hp_percent = hp.min(95);
                    state.mod_config.auto_bean_mp_percent = mp.min(95);
                    crate::rms::save_mod_prefs(&state.mod_config);
                    let msg = format!(
                        "Tự động sử dụng đậu thần khi HP dưới {}%, MP dưới {}%",
                        state.mod_config.auto_bean_hp_percent,
                        state.mod_config.auto_bean_mp_percent
                    );
                    state.push_info_toast(msg.clone());
                    state.push_log(msg);
                    return true;
                }
            } else if parts.len() == 1 {
                if let Ok(hp) = parts[0].parse::<u8>() {
                    state.mod_config.auto_bean_hp_percent = hp.min(95);
                    state.mod_config.auto_bean_mp_percent = 0;
                    crate::rms::save_mod_prefs(&state.mod_config);
                    let msg = format!(
                        "Tự động sử dụng đậu thần khi HP dưới {}%",
                        state.mod_config.auto_bean_hp_percent
                    );
                    state.push_info_toast(msg.clone());
                    state.push_log(msg);
                    return true;
                }
            }
            false
        }
        _ if text.starts_with("hp") => {
            if let Ok(v) = text.trim_start_matches("hp").trim().parse::<u8>() {
                state.mod_config.auto_bean_hp_percent = v.min(95);
                state.push_log(format!(
                    "Tự động dùng Đậu thần khi HP < {}%",
                    state.mod_config.auto_bean_hp_percent
                ));
                return true;
            }
            false
        }
        _ if text.starts_with("mp") => {
            if let Ok(v) = text.trim_start_matches("mp").trim().parse::<u8>() {
                state.mod_config.auto_bean_mp_percent = v.min(95);
                state.push_log(format!(
                    "Tự động dùng Đậu thần khi KI < {}%",
                    state.mod_config.auto_bean_mp_percent
                ));
                return true;
            }
            false
        }
        _ => false,
    }
}

/// Non-attack buff, recovery, and special skills excluded from Auto Xoay Chiêu selection.
const NON_ATTACK_SKILL_IDS: &[i16] = &[6, 7, 8, 10, 11, 12, 13, 14, 19, 21, 23, 24, 25, 26];

/// Game-tick pacing for `PickMobController.Wait(1)` (equivalent to C# ~30 FPS game loop, safe under server anti-cheat).
const PICK_MOB_TICK_MS: u64 = 33;
/// C# `PickMobController.TIME_REPICKITEM = 500`.
const PICK_MOB_REPICK_MS: u64 = 500;
/// `nro-server` pickup radius (`<= 250px` without Bùa Thu Hút); teleport only beyond `240px`.
const PICK_MOB_TELEPORT_ITEM_DIST_SQ: i32 = 240 * 240;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PickItemType {
    CanNotPickItem,
    PickItemNormal,
    PickItemTdlt,
    PickItemTanSat,
}

fn pick_mob_wait(state: &mut GameState, millis: u64) {
    state.mod_config.pick_mob.wait_until = Some(Instant::now() + Duration::from_millis(millis));
}

fn mob_template_by_id(state: &GameState, template_id: u8) -> Option<&crate::state::MobTemplate> {
    state
        .mob_templates
        .get(usize::from(template_id))
        .filter(|t| t.id == template_id)
        .or_else(|| state.mob_templates.iter().find(|t| t.id == template_id))
}

fn pick_mob_coords(mob: &crate::state::MobEntity) -> (i16, i16) {
    if mob.x_first == 0 && mob.y_first == 0 {
        (mob.x, mob.y)
    } else {
        (mob.x_first, mob.y_first)
    }
}

fn pick_mob_filter_item(state: &GameState, item: &crate::state::MapItemEntity) -> bool {
    let pm = &state.mod_config.pick_mob;
    if !pm.id_item_picks.is_empty() && !pm.id_item_picks.contains(&item.template_id) {
        return false;
    }
    if !pm.id_item_blocks.is_empty() && pm.id_item_blocks.contains(&item.template_id) {
        return false;
    }
    let item_type = state
        .item_templates
        .get(&item.template_id)
        .map(|t| t.item_type);
    if !pm.type_item_picks.is_empty()
        && !item_type.is_some_and(|t| pm.type_item_picks.contains(&t))
    {
        return false;
    }
    if !pm.type_item_blocks.is_empty()
        && item_type.is_some_and(|t| pm.type_item_blocks.contains(&t))
    {
        return false;
    }
    true
}

fn pick_mob_get_type_pick_item(
    state: &GameState,
    item: &crate::state::MapItemEntity,
    has_tdlt: bool,
) -> PickItemType {
    let is_mine = item.owner_id == state.player.id || item.owner_id == -1;
    if state.mod_config.pick_only_mine && !is_mine {
        return PickItemType::CanNotPickItem;
    }
    let pm = &state.mod_config.pick_mob;
    if pm.is_limit_times_pick_item && item.pick_attempts > pm.times_auto_pick_item_max {
        return PickItemType::CanNotPickItem;
    }
    if !pick_mob_filter_item(state, item) {
        return PickItemType::CanNotPickItem;
    }
    if (i32::from(state.player.x) - i32::from(item.x)).abs() < 60
        && (i32::from(state.player.y) - i32::from(item.y)).abs() < 60
    {
        return PickItemType::PickItemNormal;
    }
    if has_tdlt {
        return PickItemType::PickItemTdlt;
    }
    if state.mod_config.auto_attack {
        return PickItemType::PickItemTanSat;
    }
    PickItemType::CanNotPickItem
}

fn pick_mob_filter_mob(state: &GameState, mob: &crate::state::MobEntity) -> bool {
    let pm = &state.mod_config.pick_mob;
    (pm.id_mobs_tan_sat.is_empty() || pm.id_mobs_tan_sat.contains(&mob.index))
        && (pm.type_mobs_tan_sat.is_empty() || pm.type_mobs_tan_sat.contains(&mob.template_id))
}

fn pick_mob_is_mob_tan_sat(
    state: &GameState,
    mob: &crate::state::MobEntity,
    has_tdlt: bool,
) -> bool {
    if mob.status == 0 || mob.status == 1 || mob.hp <= 0 {
        return false;
    }
    let avoid_super = state.mod_config.avoid_super_mob && !has_tdlt;
    let is_normal = mob.level_boss == 0 && !mob.is_boss && mob.legacy_boss.is_none();
    (is_normal || !avoid_super) && pick_mob_filter_mob(state, mob)
}

fn pick_mob_get_mob_tan_sat(state: &GameState, has_tdlt: bool) -> Option<u8> {
    let px = i32::from(state.player.x);
    let py = i32::from(state.player.y);
    state
        .map
        .mobs
        .iter()
        .filter(|mob| pick_mob_is_mob_tan_sat(state, mob, has_tdlt))
        .min_by_key(|mob| {
            let (mx, my) = pick_mob_coords(mob);
            let dx = i32::from(mx) - px;
            let dy = i32::from(my) - py;
            dx * dx + dy * dy
        })
        .map(|mob| mob.index)
}

/// Exact port of `PickMobController.GetMobNext` + `IsMobNext` (`PickMobController.cs:282-345`).
fn pick_mob_get_mob_next(state: &mut GameState, has_tdlt: bool) -> Option<u8> {
    let avoid_super = state.mod_config.avoid_super_mob && !has_tdlt;
    let dying_tenth_time: Option<Option<Instant>> = state
        .map
        .mobs
        .iter()
        .find(|m| m.count_die == 10 && matches!(m.status, 0 | 1))
        .map(|m| m.time_last_die);

    let px = i32::from(state.player.x);
    let py = i32::from(state.player.y);
    let mut best: Option<(u8, Option<Instant>, i32)> = None;
    let mob_count = state.map.mobs.len();

    for i in 0..mob_count {
        let mob = &state.map.mobs[i];
        if !pick_mob_filter_mob(state, mob) {
            continue;
        }
        let mut effective_time = mob.time_last_die;
        if avoid_super {
            if mob.is_boss || mob.legacy_boss.is_some() {
                continue;
            }
            let template_hp =
                mob_template_by_id(state, mob.template_id).map_or(mob.max_hp, |t| t.max_hp);
            if template_hp >= 3000 {
                if mob.level_boss != 0 {
                    let Some(transfer_time) = dying_tenth_time else {
                        continue;
                    };
                    effective_time = transfer_time;
                    state.map.mobs[i].time_last_die = transfer_time;
                } else if mob.count_die == 10 && matches!(mob.status, 0 | 1) {
                    continue;
                }
            }
        }
        let mob = &state.map.mobs[i];
        let (mx, my) = pick_mob_coords(mob);
        let dx = i32::from(mx) - px;
        let dy = i32::from(my) - py;
        let dist_sq = dx * dx + dy * dy;
        let candidate = (mob.index, effective_time, dist_sq);
        if best.is_none_or(|(_, best_time, best_dist)| {
            (effective_time, dist_sq) < (best_time, best_dist)
        }) {
            best = Some(candidate);
        }
    }
    best.map(|(idx, _, _)| idx)
}

fn pick_mob_is_skill_cooldown_ready(skill: &crate::state::LearnedSkill) -> bool {
    skill
        .last_used
        .is_none_or(|last| last.elapsed() >= Duration::from_millis(skill.cooldown_ms + 25))
}

/// Exact port of `PickMobController.CanUseSkill` (`PickMobController.cs:382-389`).
fn pick_mob_can_use_skill(state: &GameState, skill: &crate::state::LearnedSkill) -> bool {
    if crate::state::PICK_MOB_ID_SKILLS_CANNOT_ATTACK.contains(&skill.template_id) {
        return false;
    }
    // Avoid selecting Biến Khỉ (13) endlessly while already transformed.
    if skill.template_id == 13 && state.player.visuals.monkey != 0 {
        return false;
    }
    let ready = pick_mob_is_skill_cooldown_ready(skill);
    let is_melee = crate::state::PICK_MOB_ID_SKILLS_MELEE.contains(&skill.template_id);
    let (_, cost) = skill_mana_type_and_cost(state, skill);
    (ready || is_melee) && state.player.mp >= cost
}

/// Exact port of `PickMobController.IsSkillBetter` (`PickMobController.cs:368-380`).
fn pick_mob_is_skill_better(
    state: &GameState,
    candidate: &crate::state::LearnedSkill,
    current: Option<&crate::state::LearnedSkill>,
) -> bool {
    if !pick_mob_can_use_skill(state, candidate) {
        return false;
    }
    let Some(cur) = current else {
        return true;
    };
    let prefer_lien_hoan = candidate.template_id == 17 && cur.template_id == 2;
    cur.cooldown_ms < candidate.cooldown_ms || prefer_lien_hoan
}

/// Exact port of `PickMobController.GetSkillAttack` (`PickMobController.cs:352-366`).
fn pick_mob_get_skill_attack(state: &GameState) -> Option<usize> {
    let mut best: Option<usize> = None;
    for &template_id in &state.mod_config.pick_mob.id_skills_tan_sat {
        let Some(slot) = state
            .player
            .skills
            .iter()
            .position(|skill| skill.template_id == template_id)
        else {
            continue;
        };
        let candidate = &state.player.skills[slot];
        let current = best.map(|idx| &state.player.skills[idx]);
        if pick_mob_is_skill_better(state, candidate, current) {
            best = Some(slot);
        }
    }
    best
}

fn pick_mob_is_lien_hoan(skill: &crate::state::LearnedSkill) -> bool {
    skill.template_id == 17
        || skill.icon_id == 539
        || skill.icon_id == 540
        || skill.name.to_lowercase().contains("liên hoàn")
}

/// Exact port of `VuDang.getTimeSkill` (`VuDang.cs:1038-1050`).
fn vudang_get_time_skill_ms(skill: &crate::state::LearnedSkill) -> u64 {
    if matches!(skill.template_id, 29 | 22 | 7 | 18 | 23) {
        skill.cooldown_ms.saturating_add(500)
    } else {
        (((skill.cooldown_ms as f64) * 1.2) as u64).max(406)
    }
}

/// Exact port of `VuDang.Ak()` -> `AkMob()` for Liên Hoàn fast attack (`VuDang.cs:945-1024`).
fn vudang_ak_mob(state: &mut GameState, net: &mut NetworkSession, mob_idx: u8) -> bool {
    if state.player.dead
        || state.map.is_loading
        || state.player.status_effects.blocks_attack()
        || state.player.visuals.blocks_motion()
        || !has_attack_stamina(state)
    {
        return false;
    }
    let Some(skill) = state
        .player
        .skills
        .get(state.player.selected_skill)
        .cloned()
    else {
        return false;
    };
    let class_key = u8::try_from(state.player.class_id).unwrap_or(0);
    let skill_type = state
        .skill_templates
        .get(&(class_key, skill.template_id))
        .map_or(0, |tpl| tpl.skill_type);
    if skill_type == 3
        || matches!(skill.template_id, 10 | 11)
        || !pick_mob_is_skill_cooldown_ready(&skill)
    {
        return false;
    }
    let (_, cost) = skill_mana_type_and_cost(state, &skill);
    if state.player.mp < cost {
        return false;
    }
    let min_interval = Duration::from_millis(vudang_get_time_skill_ms(&skill));
    if state
        .mod_config
        .pick_mob
        .last_ak_times
        .get(&skill.template_id)
        .is_some_and(|last| last.elapsed() < min_interval)
    {
        return false;
    }
    let Some(mob) = state
        .map
        .mob(mob_idx)
        .filter(|m| m.hp > 0 && !matches!(m.status, 0 | 1))
    else {
        return false;
    };
    let (mx, _) = pick_mob_coords(mob);
    let max_dx = (i32::from(skill.dx.max(48)) * 3) / 2;
    if (i32::from(mx) - i32::from(state.player.x)).abs() >= max_dx {
        return false;
    }
    if !net.send(crate::protocol::build_attack_mob(mob_idx as i8)) {
        return false;
    }
    spend_skill(state, state.player.selected_skill);
    state
        .mod_config
        .pick_mob
        .last_ak_times
        .insert(skill.template_id, Instant::now());
    true
}

/// Exact port of `PickMobController.GetYsd` (`PickMobController.cs:404-422`).
fn pick_mob_get_ysd(state: &GameState, xsd: i32) -> i32 {
    let pxh = state.map.pixel_height();
    let cy = i32::from(state.player.y);
    let mut best_dist = pxh;
    let mut result = -1;
    let mut y = TILE_SIZE;
    while y < pxh {
        if state.map.tile_type_at_pixel(xsd, y) & T_TOP != 0 {
            let dist = (y - cy).abs();
            if dist < best_dist {
                best_dist = dist;
                result = y;
            }
        }
        y += TILE_SIZE;
    }
    result
}

/// Exact port of `PickMobController.GetPointYsdMax` (`PickMobController.cs:424-453`).
fn pick_mob_get_point_ysd_max(state: &GameState, x_start: i32, x_end: i32) -> (i32, i32) {
    let mut min_y = state.map.pixel_height();
    let mut best_x = -1;
    if x_start > x_end {
        let mut x = x_end;
        while x < x_start {
            let ysd = pick_mob_get_ysd(state, x);
            if ysd >= 0 && ysd < min_y {
                min_y = ysd;
                best_x = x;
            }
            x += TILE_SIZE;
        }
    } else {
        let mut x = x_end;
        while x > x_start {
            let ysd = pick_mob_get_ysd(state, x);
            if ysd >= 0 && ysd < min_y {
                min_y = ysd;
                best_x = x;
            }
            x -= TILE_SIZE;
        }
    }
    (best_x, min_y)
}

/// Exact port of `PickMobController.Move` (`PickMobController.cs:211-226`).
fn pick_mob_move(state: &mut GameState, x: i16, y: i16) {
    if !state.mod_config.pick_mob.vuot_dia_hinh {
        move_to(state, x, y, false);
        return;
    }
    let (mut px, mut py) =
        pick_mob_get_point_ysd_max(state, i32::from(state.player.x), i32::from(x));
    let grounded_or_running = matches!(
        state.player.motion.phase,
        crate::movement::MotionPhase::Standing | crate::movement::MotionPhase::Running
    );
    if px < 0 || py >= i32::from(y) || (py >= i32::from(state.player.y) && grounded_or_running) {
        px = i32::from(x);
        py = i32::from(y);
    }
    move_to(state, px as i16, py as i16, false);
}

/// Exact 1:1 port of C# `PickMobController.Update()` (`PickMobController.cs:41-209`).
fn pick_mob_update(state: &mut GameState, net: &mut NetworkSession, has_tdlt: bool) {
    if state
        .mod_config
        .pick_mob
        .wait_until
        .is_some_and(|until| Instant::now() < until)
    {
        return;
    }
    if state.player.dead || state.player.hp <= 0 {
        return;
    }

    // 1. Auto Pick (`PickMobController.cs:56-112`)
    let tdlt_tan_sat = state.mod_config.auto_attack && has_tdlt;
    if state.mod_config.auto_pick && !tdlt_tan_sat {
        if state.mod_config.pick_mob.is_picking_items {
            let idx = state.mod_config.pick_mob.index_item_pick;
            if idx >= state.mod_config.pick_mob.item_picks_queue.len() {
                state.mod_config.pick_mob.is_picking_items = false;
                return;
            }
            let item_map_id = state.mod_config.pick_mob.item_picks_queue[idx];
            let Some(item) = state
                .map
                .items
                .iter()
                .find(|i| i.item_map_id == item_map_id)
                .cloned()
            else {
                state.mod_config.pick_mob.index_item_pick += 1;
                return;
            };
            let pick_type = pick_mob_get_type_pick_item(state, &item, has_tdlt);
            let repick_wait = if state.mod_config.pick_mob.times_auto_pick_item_max <= 1 {
                PICK_MOB_TICK_MS
            } else {
                PICK_MOB_REPICK_MS
            };
            match pick_type {
                PickItemType::CanNotPickItem => {
                    state.mod_config.pick_mob.index_item_pick += 1;
                    return;
                }
                PickItemType::PickItemNormal | PickItemType::PickItemTdlt => {
                    net.send(build_pick_item(item.item_map_id));
                    if let Some(it) = state
                        .map
                        .items
                        .iter_mut()
                        .find(|i| i.item_map_id == item.item_map_id)
                    {
                        it.pick_attempts = it.pick_attempts.saturating_add(1);
                    }
                    state.mod_config.pick_mob.index_item_pick += 1;
                    pick_mob_wait(state, repick_wait);
                    return;
                }
                PickItemType::PickItemTanSat => {
                    // On Nro Chill without Bùa Thu Hút, server requires `<= 250px`; only teleport if outside 240px.
                    let dx = i32::from(item.x) - i32::from(state.player.x);
                    let dy = i32::from(item.y) - i32::from(state.player.y);
                    if state.mod_config.dich_chuyen_pem
                        && dx * dx + dy * dy > PICK_MOB_TELEPORT_ITEM_DIST_SQ
                    {
                        teleport_to(state, net, item.x, item.y);
                    }
                    net.send(build_pick_item(item.item_map_id));
                    if let Some(it) = state
                        .map
                        .items
                        .iter_mut()
                        .find(|i| i.item_map_id == item.item_map_id)
                    {
                        it.pick_attempts = it.pick_attempts.saturating_add(1);
                    }
                    state.mod_config.pick_mob.index_item_pick += 1;
                    pick_mob_wait(state, repick_wait);
                    return;
                }
            }
        }
        let mut candidates: Vec<(i32, i16)> = state
            .map
            .items
            .iter()
            .filter(|item| {
                pick_mob_get_type_pick_item(state, item, has_tdlt) != PickItemType::CanNotPickItem
            })
            .map(|item| {
                let dx = i32::from(item.x) - i32::from(state.player.x);
                let dy = i32::from(item.y) - i32::from(state.player.y);
                (dx * dx + dy * dy, item.item_map_id)
            })
            .collect();
        if !candidates.is_empty() {
            candidates.sort_by_key(|&(dist_sq, _)| dist_sq);
            state.mod_config.pick_mob.item_picks_queue =
                candidates.into_iter().map(|(_, id)| id).collect();
            state.mod_config.pick_mob.index_item_pick = 0;
            state.mod_config.pick_mob.is_picking_items = true;
            return;
        }
    }

    if !state.mod_config.auto_attack {
        return;
    }

    // 2. Charge / recovery / crowd-control guard (`PickMobController.cs:121-125`)
    if state.player.visuals.charge.is_some()
        || state.player.visuals.recovering.is_some()
        || state.player.status_effects.blocks_motion()
        || state.player.status_effects.blocks_attack()
    {
        pick_mob_wait(state, PICK_MOB_TICK_MS);
        return;
    }

    // 3. `clearFocus(0)` — keep mob focus, clear NPC / player / item / waypoint (`PickMobController.cs:126`)
    state.target.npc_index = None;
    state.target.player_id = None;
    state.target.item_map_id = None;
    state.target.waypoint_index = None;

    if let Some(mob_idx) = state.target.mob_index {
        let valid = state
            .map
            .mob(mob_idx)
            .is_some_and(|mob| pick_mob_is_mob_tan_sat(state, mob, has_tdlt));
        if !valid {
            state.target.mob_index = None;
        }
    }

    if state.target.mob_index.is_none() {
        state.target.mob_index = pick_mob_get_mob_tan_sat(state, has_tdlt);
        if has_tdlt {
            if let Some(mob_idx) = state.target.mob_index {
                if let Some(mob) = state.map.mob(mob_idx) {
                    let (mx, my) = pick_mob_coords(mob);
                    if state.mod_config.dich_chuyen_pem {
                        if (i32::from(mx) - i32::from(state.player.x)).abs() >= 20
                            || (i32::from(my) - i32::from(state.player.y)).abs() >= 20
                        {
                            teleport_to(state, net, mx, my);
                        }
                        pick_mob_wait(state, PICK_MOB_TICK_MS);
                        return;
                    }
                    teleport_to(state, net, mx, my);
                }
            }
        }
    }

    // 4. Attack focused live mob (`PickMobController.cs:149-190`)
    if let Some(mob_idx) = state.target.mob_index {
        let attack_anim_idle = state
            .player
            .attack_state
            .as_ref()
            .is_none_or(|attack| attack.finished)
            && state.player.visuals.pending_skill.is_none();
        if attack_anim_idle {
            if let Some(skill_slot) = pick_mob_get_skill_attack(state) {
                let skill_ready =
                    pick_mob_is_skill_cooldown_ready(&state.player.skills[skill_slot]);
                if skill_ready {
                    let (mx, my, mob_tpl_id) = {
                        let Some(mob) = state.map.mob_mut(mob_idx) else {
                            state.target.mob_index = None;
                            pick_mob_wait(state, PICK_MOB_TICK_MS);
                            return;
                        };
                        let (mx, my) = pick_mob_coords(mob);
                        // Exact C# `PickMobController.cs:157-158`: pin mob visual pos to spawn anchor.
                        mob.x = mx;
                        mob.y = my;
                        (mx, my, mob.template_id)
                    };
                    if state.player.selected_skill != skill_slot {
                        select_skill_slot(state, net, skill_slot);
                    }
                    if distance_i16(mx, my, state.player.x, state.player.y) <= 48 {
                        // Flying mob (`mob_type == 4`) anchor every 50 simulation ticks (`PickMobController.cs:165-168`).
                        if state.simulation_tick % 50 == 0
                            && state.mod_config.pick_mob.last_fly_snap_tick
                                != Some(state.simulation_tick)
                            && mob_template_by_id(state, mob_tpl_id)
                                .is_some_and(|tpl| tpl.mob_type == 4)
                        {
                            state.mod_config.pick_mob.last_fly_snap_tick =
                                Some(state.simulation_tick);
                            teleport_to(state, net, mx, my.saturating_add(1));
                        }
                        if pick_mob_is_lien_hoan(&state.player.skills[skill_slot]) {
                            let _ = vudang_ak_mob(state, net, mob_idx);
                            pick_mob_wait(state, PICK_MOB_TICK_MS);
                            return;
                        }
                        if mx > state.player.x {
                            state.player.dir = 1;
                        } else if mx < state.player.x {
                            state.player.dir = -1;
                        }
                        if !crate::special_skills::try_activate(state, net, Some(mob_idx), None)
                            && can_start_attack(state)
                        {
                            start_local_attack(state, net, Some(mob_idx), None);
                        }
                    } else if state.mod_config.dich_chuyen_pem {
                        if (i32::from(mx) - i32::from(state.player.x)).abs() >= 20
                            || (i32::from(my) - i32::from(state.player.y)).abs() >= 20
                        {
                            if mx > state.player.x {
                                state.player.dir = 1;
                            } else if mx < state.player.x {
                                state.player.dir = -1;
                            }
                            teleport_to(state, net, mx, my);
                        }
                        pick_mob_wait(state, PICK_MOB_TICK_MS);
                        return;
                    } else {
                        pick_mob_move(state, mx, my);
                    }
                }
            }
        }
    } else if !has_tdlt {
        // 5. All eligible mobs dead: move to earliest-dying mob (`PickMobController.cs:191-207`)
        if let Some(next_idx) = pick_mob_get_mob_next(state, has_tdlt) {
            state.target = Default::default();
            state.target.mob_index = Some(next_idx);
            if let Some(mob) = state.map.mob(next_idx) {
                let (mx, my) = pick_mob_coords(mob);
                if state.mod_config.dich_chuyen_pem {
                    if (i32::from(mx) - i32::from(state.player.x)).abs() >= 20
                        || (i32::from(my) - i32::from(state.player.y)).abs() >= 20
                    {
                        teleport_to(state, net, mx, my);
                    }
                    pick_mob_wait(state, PICK_MOB_TICK_MS);
                    return;
                }
                pick_mob_move(state, mx, my);
            }
        }
    }

    pick_mob_wait(
        state,
        if state.mod_config.auto_attack {
            PICK_MOB_TICK_MS
        } else {
            PICK_MOB_REPICK_MS
        },
    );
}

fn select_best_tan_sat_skill(state: &mut GameState, net: &mut NetworkSession) -> bool {
    if !has_attack_stamina(state) {
        return false;
    }
    let best_slot = state
        .player
        .skills
        .iter()
        .enumerate()
        .filter(|(_, skill)| {
            if NON_ATTACK_SKILL_IDS.contains(&skill.template_id) {
                return false;
            }
            let (_, cost) = skill_mana_type_and_cost(state, skill);
            let ready = skill
                .last_used
                .is_none_or(|last| last.elapsed() >= Duration::from_millis(skill.cooldown_ms + 25));
            ready && state.player.mp >= cost
        })
        .max_by_key(|(_, skill)| {
            // Prefer melee/high-cooldown attack skills when ready, exact C# `IsSkillBetter`
            let priority = if skill.template_id == 17 { 1 } else { 0 };
            (priority, skill.cooldown_ms)
        })
        .map(|(slot, _)| slot);

    if let Some(slot) = best_slot {
        if state.player.selected_skill != slot {
            select_skill_slot(state, net, slot);
        }
        true
    } else {
        false
    }
}

/// Requests a silent zone list refresh (`cmd 29`) and switches to the emptiest zone upon arrival.
pub fn request_empty_zone_switch(state: &mut GameState, net: &mut NetworkSession) {
    if state.screen != ScreenMode::Game || state.map.is_loading {
        return;
    }
    state.mod_config.silent_zone_query = true;
    state.mod_config.pending_empty_zone_switch = true;
    state.mod_config.last_empty_zone_step = Instant::now();
    net.send(crate::protocol::build_open_zone_list());
}

/// Picks the emptiest available zone (`current_players < max_players`) from `state.zones`.
#[must_use]
pub fn pick_emptiest_zone(state: &GameState) -> Option<i8> {
    let cur_zone = state.map.zone_id;
    let cur_players = state
        .zones
        .iter()
        .find(|z| i8::try_from(z.zone_id).ok() == Some(cur_zone))
        .map_or(i8::MAX, |z| z.current_players);
    state
        .zones
        .iter()
        .filter_map(|z| {
            let zid = i8::try_from(z.zone_id).ok()?;
            if zid == cur_zone || z.current_players >= z.max_players {
                return None;
            }
            Some((zid, z.current_players))
        })
        .min_by_key(|&(zid, players)| (players, zid))
        .filter(|&(_, players)| players < cur_players || players == 0)
        .map(|(zid, _)| zid)
}

fn tick_anti_stuck_xmap(state: &mut GameState, net: &mut NetworkSession) {
    if state.mod_config.xmap_target.is_none() {
        state.mod_config.xmap_last_map_id = state.map.map_id;
        state.mod_config.xmap_last_progress = Instant::now();
        return;
    }
    if state.map.map_id != state.mod_config.xmap_last_map_id {
        state.mod_config.xmap_last_map_id = state.map.map_id;
        state.mod_config.xmap_last_progress = Instant::now();
        return;
    }
    if state.mod_config.xmap_last_progress.elapsed() >= Duration::from_secs(18) {
        state.mod_config.xmap_last_progress = Instant::now();
        state.mod_config.xmap_path.clear();
        state.mod_config.xmap_step = 0;
        state.mod_config.xmap_wait_until = None;
        state.push_log(format!(
            "[Anti-Stuck] Kẹt tại Map {} quá 18s khi XMap — đang tính lại đường đi...",
            state.map.map_id
        ));
        if let Some(target) = state.mod_config.xmap_target {
            crate::xmap::tick_xmap(state, net);
            if state.mod_config.xmap_target == Some(target) && state.mod_config.xmap_path.is_empty()
            {
                let _ = net.send(crate::protocol::build_return_home());
            }
        }
    }
}

fn tick_auto_empty_zone(state: &mut GameState, net: &mut NetworkSession) {
    if state.mod_config.pending_empty_zone_switch && !state.mod_config.silent_zone_query {
        state.mod_config.pending_empty_zone_switch = false;
        if let Some(best_zone) = pick_emptiest_zone(state) {
            net.send(crate::protocol::build_change_zone(best_zone));
            state.push_info_toast(format!("Đã chuyển sang khu vắng nhất: Khu {best_zone}"));
        } else {
            state.push_info_toast("Khu hiện tại đã vắng nhất rồi.".to_owned());
        }
        return;
    }
    if !state.mod_config.auto_empty_zone
        || state.mod_config.xmap_target.is_some()
        || matches!(state.map.map_id, 21..=23)
        || state.mod_config.last_empty_zone_step.elapsed() < Duration::from_secs(9)
    {
        return;
    }
    let others = state
        .remote_players
        .values()
        .filter(|p| !p.is_pet_actor() && !p.is_boss_actor())
        .count();
    if others >= usize::from(state.mod_config.auto_empty_zone_threshold.max(1)) {
        request_empty_zone_switch(state, net);
    }
}

fn tick_auto_goback(state: &mut GameState, net: &mut NetworkSession) {
    if !state.mod_config.auto_goback || state.mod_config.xmap_target.is_some() {
        return;
    }
    let Some(target_map) = state.mod_config.goback_map_id else {
        return;
    };
    if state.mod_config.goback_last_check.elapsed() < Duration::from_secs(2) {
        return;
    }
    state.mod_config.goback_last_check = Instant::now();

    if state.map.map_id != target_map {
        crate::xmap::start_xmap(state, net, target_map);
        return;
    }
    if let Some(target_zone) = state.mod_config.goback_zone_id {
        if state.map.zone_id != target_zone {
            net.send(crate::protocol::build_change_zone(target_zone));
            return;
        }
    }
    if let (Some(tx), Some(ty)) = (state.mod_config.goback_x, state.mod_config.goback_y) {
        if state.mod_config.goback_lock_pos && distance_i16(state.player.x, state.player.y, tx, ty) > 48
        {
            crate::xmap::fast_move_char(state, net, tx, ty);
            state.mod_config.lock_position = true;
            state.mod_config.lock_x = tx;
            state.mod_config.lock_y = ty;
        }
    }
    if state.mod_config.goback_auto_farm && !state.mod_config.auto_attack {
        state.mod_config.auto_attack = true;
    }
    if state.mod_config.goback_auto_pick && !state.mod_config.auto_pick {
        state.mod_config.auto_pick = true;
    }
}

fn run_auto_mod_tick(state: &mut GameState, net: &mut NetworkSession) {
    // 0. Expire buffs/timers in simulation even while HUD is hidden or a panel is open.
    state.item_times.retain(|entry| entry.remaining_secs() > 0);
    state
        .text_times
        .retain(|entry| entry.duration_secs < 0 || entry.remaining_secs() > 0);

    // 0.5. Anti-stuck XMap watchdog + Wave 2/3/4/5 automation
    tick_anti_stuck_xmap(state, net);
    crate::advanced_utils::tick_advanced_utils(state, net);
    crate::boss_hunt::tick_boss_hunt(state, net);
    crate::fleet_automation::tick_wave2_automation(state, net);
    if !crate::fleet_automation::is_logistics_busy(state)
        && state.mod_config.boss_hunt.scan_task.is_none()
    {
        if state.mod_config.bo_mong.enabled {
            crate::bo_mong::tick_bo_mong(state, net);
        } else {
            tick_auto_goback(state, net);
        }
        tick_auto_empty_zone(state, net);
    }

    // 1. Xmap takes priority over PickMob (`VuDang.cs:475-478`)
    if state.mod_config.xmap_target.is_some() {
        crate::xmap::tick_xmap(state, net);
        return;
    }

    // 1.5. Auto Dodge Boss: switch zone if a live Boss is present in the current zone.
    if state.mod_config.auto_dodge_boss
        && state.mod_config.last_dodge_step.elapsed() >= Duration::from_secs(4)
        && state
            .remote_players
            .values()
            .any(|p| p.is_boss_actor() && p.hp > 0 && !p.dead)
    {
        state.mod_config.last_dodge_step = Instant::now();
        let next_zone = state
            .zones
            .iter()
            .filter_map(|z| {
                let zid = i8::try_from(z.zone_id).ok()?;
                (zid != state.map.zone_id && z.current_players < z.max_players).then_some(zid)
            })
            .next()
            .unwrap_or_else(|| (state.map.zone_id.wrapping_add(1)) % 15);
        net.send(crate::protocol::build_change_zone(next_zone));
        state.push_info_toast(format!("Phát hiện Boss — tự chuyển sang khu {next_zone}!"));
        return;
    }

    // Lock position mod (`VuDang.isKhoaViTri`): snap back to pinned coords if displaced.
    if state.mod_config.lock_position
        && !state.mod_config.auto_attack
        && distance_i16(
            state.player.x,
            state.player.y,
            state.mod_config.lock_x,
            state.mod_config.lock_y,
        ) > 24
        && state.mod_config.last_auto_step.elapsed() >= Duration::from_millis(250)
    {
        state.mod_config.last_auto_step = Instant::now();
        teleport_to(state, net, state.mod_config.lock_x, state.mod_config.lock_y);
    }

    // 2. Auto Senzu bean uses the server's ten-second interval.
    let hp_threshold = if state.mod_config.auto_attack {
        state.mod_config.auto_bean_hp_percent.max(10)
    } else {
        state.mod_config.auto_bean_hp_percent
    };
    let mp_threshold = if state.mod_config.auto_attack {
        state.mod_config.auto_bean_mp_percent.max(10)
    } else {
        state.mod_config.auto_bean_mp_percent
    };
    if state
        .mod_config
        .last_bean_step
        .is_none_or(|last| last.elapsed() >= Duration::from_secs(10))
    {
        let low_hp = state.player.max_hp > 0
            && hp_threshold > 0
            && ((i128::from(state.player.hp.max(0)) * 100) / i128::from(state.player.max_hp))
                <= i128::from(hp_threshold);
        let low_mp = state.player.max_mp > 0
            && mp_threshold > 0
            && ((i128::from(state.player.mp.max(0)) * 100) / i128::from(state.player.max_mp))
                <= i128::from(mp_threshold);
        if low_hp || low_mp {
            use_senzu_bean(state, net);
        }
    }

    // 2.5. Auto timed items (Cuồng nộ, Bổ huyết...), continuous auto-open (CSKB...), & auto-discard non-SKH
    crate::auto_items::tick_auto_items(state, net);

    let has_tdlt = has_auto_training(state);

    // 3. Unified C# `PickMobController.Update()` (Auto Pick + Tàn Sát Quái)
    if state.mod_config.auto_pick || state.mod_config.auto_attack {
        pick_mob_update(state, net, has_tdlt);
    }

    // 4. Tự Động Đánh tại chỗ (`VuDang.isAK` / `VuDang.Ak()`, phím A / U)
    if state.mod_config.auto_ak && !state.mod_config.auto_attack {
        if state.mod_config.last_auto_step.elapsed() < Duration::from_millis(90) {
            return;
        }
        state.mod_config.last_auto_step = Instant::now();
        if state.mod_config.auto_skill_rotation {
            let _ = select_best_tan_sat_skill(state, net);
        }
        if can_start_attack(state) {
            let (max_dx, max_dy) =
                state
                    .player
                    .skills
                    .get(state.player.selected_skill)
                    .map_or((90, 72), |skill| {
                        (
                            (i32::from(skill.dx.max(48)) * 3) / 2,
                            (i32::from(skill.dy.max(48)) * 3) / 2,
                        )
                    });
            if let Some(mob_idx) = state.target.mob_index {
                if let Some(mob) = state
                    .map
                    .mob(mob_idx)
                    .filter(|m| m.hp > 0 && !matches!(m.status, 0 | 1))
                {
                    if (i32::from(mob.x) - i32::from(state.player.x)).abs() <= max_dx
                        && (i32::from(mob.y) - i32::from(state.player.y)).abs() <= max_dy
                    {
                        start_local_attack(state, net, Some(mob_idx), None);
                        return;
                    }
                }
            } else if let Some(player_id) = state.target.player_id {
                if let Some(target) = state.remote_players.get(&player_id) {
                    if !target.dead
                        && (i32::from(target.x) - i32::from(state.player.x)).abs() <= max_dx
                        && (i32::from(target.y) - i32::from(state.player.y)).abs() <= max_dy
                    {
                        start_local_attack(state, net, None, Some(player_id));
                        return;
                    }
                }
            }
        }
    }
}

#[must_use]
pub fn distance_i16(x1: i16, y1: i16, x2: i16, y2: i16) -> i32 {
    let dx = i32::from(x1) - i32::from(x2);
    let dy = i32::from(y1) - i32::from(y2);
    ((dx * dx + dy * dy) as f32).sqrt() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::MovementInput,
        movement::{MotionPhase, advance_movement},
    };

    #[test]
    fn ninth_and_tenth_slots_select_the_assigned_server_skill() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.skills.push(crate::state::LearnedSkill {
            template_id: 9,
            ..Default::default()
        });
        let (mut network, packets) = NetworkSession::recording();
        for slot in [8, 9] {
            assert!(state.player.assign_skill_shortcut(slot, 9));
            select_skill_shortcut(&mut state, &mut network, slot);
            assert_eq!(packets.try_recv().unwrap(), build_select_skill(9));
        }
        assert!(
            !state
                .player
                .assign_skill_shortcut(crate::state::SKILL_SHORTCUT_COUNT, 9)
        );
    }

    #[test]
    fn bean_counter_uses_live_inventory_quantities_and_ignores_non_beans() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.item_templates.insert(
            13,
            crate::state::ItemTemplate {
                id: 13,
                item_type: 6,
                ..Default::default()
            },
        );
        state.item_templates.insert(
            12,
            crate::state::ItemTemplate {
                id: 12,
                item_type: 1,
                ..Default::default()
            },
        );
        state.player.inventory = vec![
            Some(crate::state::ItemEntry {
                template_id: 13,
                quantity: 2,
                ..Default::default()
            }),
            Some(crate::state::ItemEntry {
                template_id: 12,
                quantity: 99,
                ..Default::default()
            }),
            None,
        ];
        assert_eq!(senzu_bean_count(&state), 2);
        state.player.inventory[0].as_mut().unwrap().quantity = 1;
        assert_eq!(senzu_bean_count(&state), 1);
        state.player.inventory[0].as_mut().unwrap().quantity = -1;
        assert_eq!(senzu_bean_count(&state), 0);
    }

    #[test]
    fn shortcut_assignment_targets_the_template_without_reordering_learned_skills() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.skills = [2, 9]
            .map(|template_id| crate::state::LearnedSkill {
                template_id,
                ..Default::default()
            })
            .to_vec();
        assert_eq!(state.player.skill_shortcut(0), Some(0));
        assert_eq!(state.player.skill_shortcut(7), None);
        assert!(!state.player.assign_skill_shortcut(10, 9));
        assert!(!state.player.assign_skill_shortcut(1, 99));
        assert!(state.player.assign_skill_shortcut(7, 9));
        assert_eq!(state.player.skill_shortcut(7), Some(1));
        assert_eq!(state.player.skills[0].template_id, 2);
        let (mut network, packets) = NetworkSession::recording();
        select_skill_shortcut(&mut state, &mut network, 7);
        assert_eq!(state.player.selected_skill, 1);
        let packet = packets.try_recv().unwrap();
        assert_eq!(packet, build_select_skill(9));
        state.player.skills.remove(0);
        assert_eq!(state.player.skill_shortcut(7), Some(0));
        state.player.skills.clear();
        assert_eq!(state.player.skill_shortcut(7), None);
    }

    #[test]
    fn clicking_a_destination_walks_instead_of_teleporting() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 40;
        state.map.tmh = 20;
        state.map.types = vec![0; 800];
        for column in 0..40 {
            state.map.types[10 * 40 + column] = T_TOP;
        }
        state.player.x = 200;
        state.player.y = 240;
        state.player.motion.reset(200, 240, true);
        move_to_click(&mut state, 400, 230);
        assert_eq!((state.player.x, state.player.y), (200, 240));
        assert_eq!(state.player.motion.move_point.unwrap().y, 240);
        let mut network = NetworkSession::new();
        for _ in 0..60 {
            advance_movement(&mut state, &mut network, MovementInput::default(), 0.01);
        }
        assert!(state.player.motion.move_point.is_none());
        assert!((state.player.x - 400).abs() <= 16);
        assert_eq!(state.player.motion.phase, MotionPhase::Standing);
    }

    #[test]
    fn explicit_mod_teleport_resets_interpolation_and_velocity() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.motion.vy = 8;
        state.player.motion.accumulator = 0.01;
        teleport_to(&mut state, &mut NetworkSession::new(), 400, 240);
        assert_eq!(
            state.player.motion.render_position(400, 240),
            (400.0, 240.0)
        );
        assert_eq!(state.player.motion.vy, 0);
    }

    #[test]
    fn interacting_with_npc_looks_up_by_npc_index_not_vec_position() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.x = 200;
        state.player.y = 240;
        state.map.npcs.push(crate::state::NpcEntity {
            index: 7,
            template_id: 13,
            x: 240,
            y: 240,
            ..Default::default()
        });
        state.target.npc_index = Some(7);
        let (mut network, packets) = NetworkSession::recording();
        interact_primary_target(&mut state, &mut network);
        assert_eq!(packets.try_recv().unwrap().command, -7);
        assert_eq!(packets.try_recv().unwrap(), build_open_npc(13));
        assert_eq!(state.player.dir, 1);
        interact_primary_target(&mut state, &mut network);
        assert!(packets.try_recv().is_err());
        state.simulation_tick += 50;
        interact_primary_target(&mut state, &mut network);
        assert_eq!(packets.try_recv().unwrap(), build_open_npc(13));
    }

    #[test]
    fn npc_interaction_walks_into_range_before_sending_the_menu_request() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 40;
        state.map.tmh = 20;
        state.map.types = vec![0; 800];
        state.map.types[400..440].fill(T_TOP);
        state.player.x = 200;
        state.player.y = 240;
        state.player.motion.reset(200, 240, true);
        state.map.npcs.push(crate::state::NpcEntity {
            index: 7,
            template_id: 13,
            x: 270,
            y: 240,
            ..Default::default()
        });
        state.target.npc_index = Some(7);
        let (mut network, packets) = NetworkSession::recording();

        interact_primary_target(&mut state, &mut network);
        assert_eq!(state.player.motion.move_point.unwrap().x, 246);
        assert!(packets.try_recv().is_err());

        for _ in 0..60 {
            update_gameplay(&mut state, &mut network, 0.0, 0.0, false, 0.01);
        }
        assert!(state.player.motion.move_point.is_none());
        let sent: Vec<_> = packets.try_iter().collect();
        assert!(sent.iter().any(|packet| packet.command == -7));
        assert_eq!(sent.last(), Some(&build_open_npc(13)));
    }

    #[test]
    fn click_effects_match_csharp_server_effect_ids_134_135_136() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 40;
        state.map.tmh = 20;
        state.map.types = vec![0; 800];
        for column in 0..40 {
            state.map.types[10 * 40 + column] = T_TOP;
        }
        state.player.x = 100;
        state.player.y = 240;
        move_to_click(&mut state, 300, 230);
        let eff = state.server_effects.last().unwrap();
        assert_eq!(eff.eff_id, 134);
        assert_eq!(eff.loop_count, 3);

        state.map.mobs.push(crate::state::MobEntity {
            index: 2,
            x: 350,
            y: 240,
            hp: 100,
            status: 5,
            ..Default::default()
        });
        state.target = Default::default();
        state.target.mob_index = Some(2);
        spawn_target_click_effect(&mut state);
        let mob_eff = state.server_effects.last().unwrap();
        assert_eq!(mob_eff.eff_id, 135);
        assert_eq!(mob_eff.loop_count, 3);

        state.map.npcs.push(crate::state::NpcEntity {
            index: 5,
            template_id: 13,
            x: 150,
            y: 240,
            ..Default::default()
        });
        state.target = Default::default();
        state.target.npc_index = Some(5);
        spawn_target_click_effect(&mut state);
        let npc_eff = state.server_effects.last().unwrap();
        assert_eq!(npc_eff.eff_id, 136);
        assert_eq!(npc_eff.loop_count, 1);
    }

    #[test]
    fn lien_hoan_shortcut_sends_hit_without_waiting_for_paint_or_spending_local_stamina() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.stamina = 1;
        state.player.id = 1;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 107,
            template_id: 17,
            dx: 48,
            dy: 48,
            ..Default::default()
        });
        state.map.mobs.push(crate::state::MobEntity {
            index: 3,
            hp: 1,
            max_hp: 30,
            status: 5,
            ..Default::default()
        });
        let (mut net, sent) = NetworkSession::recording();
        state.target.mob_index = Some(3);
        select_skill_shortcut(&mut state, &mut net, 0);
        assert_eq!(sent.try_recv().unwrap(), build_select_skill(17));
        assert_eq!(
            sent.try_recv().unwrap(),
            crate::protocol::build_attack_mob(3)
        );
        assert_eq!(state.player.stamina, 1);
        crate::combat_runtime::tick(&mut state, &mut net);
        assert!(sent.try_recv().is_err());
        assert!(can_start_attack(&state));
    }

    #[test]
    fn manual_attack_explains_liên_hoàn_mana_shortage() {
        let mut state = GameState::new("offline".into(), 14445);
        state.player.mp = 392;
        state.player.max_mp = 392;
        state.player.stamina = 1000;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 113,
            template_id: 17,
            name: "Liên Hoàn".into(),
            mana_use: 700,
            ..Default::default()
        });
        state.target.mob_index = Some(3);
        let (mut net, sent) = NetworkSession::recording();
        interact_primary_target(&mut state, &mut net);
        interact_primary_target(&mut state, &mut net);
        assert!(sent.try_recv().is_err());
        assert_eq!(state.info_toasts.len(), 1);
        assert!(state.info_toasts[0].0.contains("Liên Hoàn (392/700 KI)"));
    }

    #[test]
    fn tan_sat_teleports_to_distant_mob_then_attacks_on_next_tick() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 50;
        state.map.tmh = 20;
        state.map.types = vec![0; 1000];
        for column in 0..50 {
            state.map.types[10 * 50 + column] = T_TOP;
        }
        state.player.x = 120;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 0,
            template_id: 0,
            mana_use: 0,
            dx: 48,
            dy: 48,
            ..Default::default()
        });
        state.map.mobs.push(crate::state::MobEntity {
            index: 3,
            x: 640,
            y: 240,
            x_first: 640,
            y_first: 240,
            hp: 200,
            max_hp: 200,
            status: 5,
            ..Default::default()
        });
        assert!(state.mod_config.dich_chuyen_pem);
        assert!(!state.mod_config.avoid_super_mob);
        assert!(state.mod_config.pick_only_mine);
        assert!(state.mod_config.pick_mob.vuot_dia_hinh);
        state.mod_config.auto_attack = true;

        let (mut network, packets) = NetworkSession::recording();
        // Tick 1: C# `PickMobController` teleports (`VuDang.GotoXY`) and returns before attacking.
        run_auto_mod_tick(&mut state, &mut network);

        assert_eq!((state.player.x, state.player.y), (640, 240));
        assert_eq!(state.target.mob_index, Some(3));
        assert!(state.player.attack_state.is_none());
        assert!(packets.try_recv().is_ok());

        // Tick 2: already within <= 48px -> attacks mob.
        state.mod_config.pick_mob.wait_until = None;
        run_auto_mod_tick(&mut state, &mut network);
        assert!(state.player.attack_state.is_some());
        assert!(packets.try_recv().is_ok());
    }

    #[test]
    fn chat_open_close_and_history_deduplicates_and_resets_cursor() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.tick = 42;
        state.chat_input = "stale".to_owned();
        state.open_chat(crate::state::ChatChannel::Zone);
        assert!(state.chat_input_open);
        assert!(state.chat_input.is_empty());
        assert_eq!(state.chat_opened_tick, 42);
        assert_eq!(state.chat_channel, crate::state::ChatChannel::Zone);

        state.record_chat_history("xin chao");
        state.record_chat_history("xin chao");
        state.record_chat_history("ts");
        assert_eq!(state.chat_history.len(), 2);
        assert_eq!(state.chat_history.front().map(String::as_str), Some("ts"));

        state.chat_input = "draft".to_owned();
        state.close_chat();
        assert!(!state.chat_input_open);
        assert!(state.chat_input.is_empty());
    }

    #[test]
    fn interact_primary_target_with_stale_target_does_not_recurse_infinitely() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.target.mob_index = Some(99); // non-existent mob
        let (mut network, _packets) = NetworkSession::recording();
        // Previously recursed infinitely when stale target wasn't cleared and no replacement existed.
        interact_primary_target(&mut state, &mut network);
        assert_eq!(state.target.mob_index, None);
    }

    #[test]
    fn auto_senzu_bean_throttles_and_sends_single_packet() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.hp = 10;
        state.player.max_hp = 1000;
        state.player.mp = 10;
        state.player.max_mp = 1000;
        state.item_templates.insert(
            13,
            crate::state::ItemTemplate {
                id: 13,
                item_type: 6,
                ..Default::default()
            },
        );
        state.player.inventory.push(Some(crate::state::ItemEntry {
            template_id: 13,
            quantity: 5,
            ..Default::default()
        }));
        state.mod_config.auto_bean_hp_percent = 50;
        state.mod_config.auto_bean_mp_percent = 50;
        let (mut network, packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);
        // Should send exactly ONE packet even though both HP and MP are below threshold.
        assert!(packets.try_recv().is_ok());
        assert!(packets.try_recv().is_err());

        state.mod_config.last_bean_step = Some(Instant::now() - Duration::from_secs(9));
        run_auto_mod_tick(&mut state, &mut network);
        assert!(packets.try_recv().is_err());

        state.mod_config.last_bean_step = Some(Instant::now() - Duration::from_secs(10));
        run_auto_mod_tick(&mut state, &mut network);
        assert_eq!(packets.try_recv().unwrap(), build_use_bag_item(0));
    }

    #[test]
    fn tan_sat_selects_whitelisted_skill_and_avoids_super_mobs() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.x = 120;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        // Skill 0 is Thái Dương Hạ San (template 6 - not in IdSkillsBase); Skill 1 is Dragon (template 0)
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 60,
            template_id: 6,
            mana_use: 0,
            dx: 100,
            dy: 100,
            ..Default::default()
        });
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 1,
            template_id: 0,
            mana_use: 0,
            dx: 100,
            dy: 100,
            ..Default::default()
        });
        state.player.selected_skill = 0;

        // Mob 1 is a super mob (`level_boss = 1`), Mob 2 is a normal mob within 48px
        state.map.mobs.push(crate::state::MobEntity {
            index: 1,
            x: 110,
            y: 240,
            x_first: 110,
            y_first: 240,
            hp: 1000,
            max_hp: 1000,
            status: 5,
            level_boss: 1,
            ..Default::default()
        });
        state.map.mobs.push(crate::state::MobEntity {
            index: 2,
            x: 150,
            y: 240,
            x_first: 150,
            y_first: 240,
            hp: 200,
            max_hp: 200,
            status: 5,
            level_boss: 0,
            ..Default::default()
        });

        state.mod_config.auto_attack = true;
        state.mod_config.avoid_super_mob = true;

        let (mut network, packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);

        // Must skip super mob 1, target normal mob 2, switch to whitelisted Dragon (slot 1), and attack!
        assert_eq!(state.target.mob_index, Some(2));
        assert_eq!(state.player.selected_skill, 1);
        assert!(state.player.attack_state.is_some());
        let sent_packets: Vec<_> = std::iter::from_fn(|| packets.try_recv().ok()).collect();
        assert!(sent_packets.contains(&build_select_skill(0)));
    }

    #[test]
    fn tan_sat_prefers_lien_hoan_over_demon_and_uses_vudang_ak() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.x = 140;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        // Skill 0 = Demon (id 2, cd 800ms), Skill 1 = Liên Hoàn (id 17, cd 600ms — STILL beats Demon 2!),
        // Skill 2 = Masenko (id 3, cd 1200ms — NOT in default IdSkillsBase [0, 2, 17, 4, 13]).
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 20,
            template_id: 2,
            cooldown_ms: 800,
            mana_use: 0,
            dx: 60,
            dy: 60,
            ..Default::default()
        });
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 170,
            template_id: 17,
            name: "Liên hoàn".to_owned(),
            icon_id: 540,
            cooldown_ms: 600,
            mana_use: 10,
            dx: 120,
            dy: 120,
            ..Default::default()
        });
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 30,
            template_id: 3,
            cooldown_ms: 1200,
            mana_use: 0,
            dx: 200,
            dy: 120,
            ..Default::default()
        });
        state.player.selected_skill = 0;
        state.map.mobs.push(crate::state::MobEntity {
            index: 5,
            x: 150,
            y: 240,
            x_first: 150,
            y_first: 240,
            hp: 500,
            max_hp: 500,
            status: 5,
            ..Default::default()
        });
        state.mod_config.auto_attack = true;

        let (mut network, packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);

        // Must pick Liên Hoàn (slot 1, id 17) over Demon (id 2) and ignore Masenko (id 3).
        assert_eq!(state.player.selected_skill, 1);
        // `VuDang.Ak()` sends direct mob attack packet without locking `attack_state`.
        assert!(state.player.attack_state.is_none());
        let sent_packets: Vec<_> = std::iter::from_fn(|| packets.try_recv().ok()).collect();
        assert!(sent_packets.contains(&build_select_skill(17)));
        assert!(sent_packets.contains(&crate::protocol::build_attack_mob(5)));
        assert!(!sent_packets.contains(&build_select_skill(3)));

        // While Liên Hoàn (melee id 17) is on cooldown, `GetSkillAttack` STILL selects 17 and waits
        // for its cooldown instead of downgrading to Demon (id 2).
        state.mod_config.pick_mob.wait_until = None;
        run_auto_mod_tick(&mut state, &mut network);
        assert_eq!(state.player.selected_skill, 1);
        assert!(packets.try_recv().is_err());
    }

    #[test]
    fn tan_sat_flying_mob_snaps_y_first_plus_one_every_50_ticks() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.simulation_tick = 50;
        state.player.x = 200;
        state.player.y = 180;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 0,
            template_id: 0,
            mana_use: 0,
            dx: 48,
            dy: 48,
            ..Default::default()
        });
        state.mob_templates.push(crate::state::MobTemplate {
            id: 9,
            mob_type: 4, // Flying mob
            name: "Thằn lằn bay".to_owned(),
            max_hp: 500,
            range_move: 24,
            speed: 2,
            dart_type: 0,
        });
        state.map.mobs.push(crate::state::MobEntity {
            index: 1,
            template_id: 9,
            x: 210,
            y: 180,
            x_first: 210,
            y_first: 180,
            hp: 300,
            max_hp: 300,
            status: 5,
            ..Default::default()
        });
        state.mod_config.auto_attack = true;

        let (mut network, _packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);

        // Must snap to `(x_first, y_first + 1)` on `simulation_tick % 50 == 0` for `mob_type == 4`.
        assert_eq!((state.player.x, state.player.y), (210, 181));
        assert_eq!(state.mod_config.pick_mob.last_fly_snap_tick, Some(50));
    }

    #[test]
    fn tan_sat_get_mob_next_picks_earliest_dying_and_skips_tenth_die_super_mob() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.x = 100;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 0,
            template_id: 0,
            ..Default::default()
        });
        state.mob_templates.push(crate::state::MobTemplate {
            id: 20,
            mob_type: 1,
            name: "Ốc mượn hồn".to_owned(),
            max_hp: 5000,
            range_move: 24,
            speed: 2,
            dart_type: 0,
        });
        let now = Instant::now();
        // Mob 1 died earliest (5s ago), BUT `count_die == 10` -> about to respawn as super mob -> SKIP!
        state.map.mobs.push(crate::state::MobEntity {
            index: 1,
            template_id: 20,
            x: 120,
            y: 240,
            x_first: 120,
            y_first: 240,
            hp: 0,
            max_hp: 5000,
            status: 0,
            time_last_die: Some(now - Duration::from_secs(5)),
            count_die: 10,
            ..Default::default()
        });
        // Mob 2 died 3s ago (earliest safe respawn) -> MUST PICK THIS ONE even though further than Mob 3!
        state.map.mobs.push(crate::state::MobEntity {
            index: 2,
            template_id: 20,
            x: 500,
            y: 240,
            x_first: 500,
            y_first: 240,
            hp: 0,
            max_hp: 5000,
            status: 0,
            time_last_die: Some(now - Duration::from_secs(3)),
            count_die: 2,
            ..Default::default()
        });
        // Mob 3 died 1s ago (closer, but respawns later)
        state.map.mobs.push(crate::state::MobEntity {
            index: 3,
            template_id: 20,
            x: 150,
            y: 240,
            x_first: 150,
            y_first: 240,
            hp: 0,
            max_hp: 5000,
            status: 0,
            time_last_die: Some(now - Duration::from_secs(1)),
            count_die: 1,
            ..Default::default()
        });
        state.mod_config.auto_attack = true;
        state.mod_config.avoid_super_mob = true;

        let (mut network, _packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);

        assert_eq!(state.target.mob_index, Some(2));
        assert_eq!((state.player.x, state.player.y), (500, 240));
    }

    #[test]
    fn tan_sat_walk_mode_uses_vuot_dia_hinh_ridge_hopping() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.tmw = 30;
        state.map.tmh = 15;
        state.map.types = vec![0; 450];
        // Flat ground at row 10 (y = 240), EXCEPT a high hill at columns 8..=12 at row 5 (y = 120)!
        for col in 0..30 {
            let row = if (8..=12).contains(&col) { 5 } else { 10 };
            state.map.types[row * 30 + col] = T_TOP;
        }
        state.player.x = 48;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.stamina = 100;
        state.player.motion.reset(48, 240, true);
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 0,
            template_id: 0,
            ..Default::default()
        });
        state.map.mobs.push(crate::state::MobEntity {
            index: 1,
            x: 480,
            y: 240,
            x_first: 480,
            y_first: 240,
            hp: 300,
            max_hp: 300,
            status: 5,
            ..Default::default()
        });
        state.mod_config.auto_attack = true;
        state.mod_config.dich_chuyen_pem = false;
        assert!(state.mod_config.pick_mob.vuot_dia_hinh);

        let (mut network, _packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);

        // With `vuot_dia_hinh = true`, `Move` climbs the highest ridge along the path (`y = 120`) first!
        let mp = state.player.motion.move_point.expect("move_point set");
        assert_eq!(mp.y, 120);
        assert!((8 * 24..=12 * 24).contains(&i32::from(mp.x)));

        // Disabling `vuot_dia_hinh` via `vdh` sets move_point straight to mob `(480, 240)`.
        assert!(handle_mod_chat_command(&mut state, &mut network, "vdh"));
        assert!(!state.mod_config.pick_mob.vuot_dia_hinh);
        state.mod_config.pick_mob.wait_until = None;
        run_auto_mod_tick(&mut state, &mut network);
        let mp_direct = state.player.motion.move_point.expect("direct move_point");
        assert_eq!((mp_direct.x, mp_direct.y), (480, 240));
    }

    #[test]
    fn pick_mob_chat_commands_and_item_mob_filters_work_like_csharp() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.id = 42;
        state.player.x = 200;
        state.player.y = 240;
        state.player.hp = 500;
        state.player.max_hp = 500;
        state.player.mp = 500;
        state.player.max_mp = 500;
        state.player.skills.push(crate::state::LearnedSkill {
            skill_id: 10,
            template_id: 1,
            name: "Kamejoko".to_owned(),
            ..Default::default()
        });
        state.player.selected_skill = 0;

        let (mut network, packets) = NetworkSession::recording();

        // Skill commands: `skill`, `skillid`, `clrs`
        assert!(handle_mod_chat_command(&mut state, &mut network, "skill"));
        assert!(state.mod_config.pick_mob.id_skills_tan_sat.contains(&1));
        assert!(handle_mod_chat_command(&mut state, &mut network, "skillid9"));
        assert!(state.mod_config.pick_mob.id_skills_tan_sat.contains(&9));
        assert!(handle_mod_chat_command(&mut state, &mut network, "clrs"));
        assert_eq!(
            state.mod_config.pick_mob.id_skills_tan_sat,
            crate::state::PICK_MOB_ID_SKILLS_BASE
        );

        // Mob filter commands: `add`, `addm`, `addtm`, `clrm`
        state.map.mobs.push(crate::state::MobEntity {
            index: 7,
            template_id: 12,
            ..Default::default()
        });
        state.target.mob_index = Some(7);
        assert!(handle_mod_chat_command(&mut state, &mut network, "add"));
        assert_eq!(state.mod_config.pick_mob.id_mobs_tan_sat, vec![7]);
        assert!(handle_mod_chat_command(&mut state, &mut network, "addd"));
        assert_eq!(state.mod_config.pick_mob.type_mobs_tan_sat, vec![12]);
        assert!(handle_mod_chat_command(&mut state, &mut network, "addm3"));
        assert_eq!(state.mod_config.pick_mob.id_mobs_tan_sat, vec![7, 3]);
        assert!(handle_mod_chat_command(&mut state, &mut network, "clrm"));
        assert!(state.mod_config.pick_mob.id_mobs_tan_sat.is_empty());
        assert!(state.mod_config.pick_mob.type_mobs_tan_sat.is_empty());

        // Auto-pick filter commands: `nhat`, `cnn`, `sln5`, `clri`, `abf`
        assert!(handle_mod_chat_command(&mut state, &mut network, "nhat"));
        assert!(state.mod_config.auto_pick);
        assert!(handle_mod_chat_command(&mut state, &mut network, "cnn"));
        assert_eq!(state.mod_config.pick_mob.id_item_picks, vec![77, 861]);
        assert!(handle_mod_chat_command(&mut state, &mut network, "sln5"));
        assert_eq!(state.mod_config.pick_mob.times_auto_pick_item_max, 5);
        assert!(handle_mod_chat_command(&mut state, &mut network, "abf30 15"));
        assert_eq!(state.mod_config.auto_bean_hp_percent, 30);
        assert_eq!(state.mod_config.auto_bean_mp_percent, 15);
        assert!(handle_mod_chat_command(&mut state, &mut network, "abf"));
        assert_eq!(
            (
                state.mod_config.auto_bean_hp_percent,
                state.mod_config.auto_bean_mp_percent
            ),
            (0, 0)
        );

        // Item 1: blocked gem piece (225) -> ignored; Item 2: other player's gem (77) -> ignored (`pick_only_mine = true`);
        // Item 3: own gem (77) within 60px -> queued on tick 1, picked on tick 2!
        state.map.items.push(crate::state::MapItemEntity {
            item_map_id: 1,
            template_id: 225,
            x: 205,
            y: 240,
            owner_id: 42,
            pick_attempts: 0,
        });
        state.map.items.push(crate::state::MapItemEntity {
            item_map_id: 2,
            template_id: 77,
            x: 205,
            y: 240,
            owner_id: 999,
            pick_attempts: 0,
        });
        state.map.items.push(crate::state::MapItemEntity {
            item_map_id: 3,
            template_id: 77,
            x: 210,
            y: 240,
            owner_id: 42,
            pick_attempts: 0,
        });

        run_auto_mod_tick(&mut state, &mut network);
        assert!(state.mod_config.pick_mob.is_picking_items);
        assert_eq!(state.mod_config.pick_mob.item_picks_queue, vec![3]);
        assert!(packets.try_recv().is_err());

        run_auto_mod_tick(&mut state, &mut network);
        assert_eq!(packets.try_recv().unwrap(), build_pick_item(3));

        assert!(handle_mod_chat_command(&mut state, &mut network, "clri"));
        assert!(state.mod_config.pick_mob.id_item_picks.is_empty());
        assert_eq!(
            state.mod_config.pick_mob.id_item_blocks,
            crate::state::PICK_MOB_ID_ITEM_BLOCK_BASE
        );
    }

    #[test]
    fn dart_zero_n_update_completes_and_summon_dart_does_not_block_player_attack() {
        let mut dart =
            crate::combat::ActiveDart::new_player_dart(100, 100, 1, 0, 200, 100, None, None, 256);
        // With n_update == 0, clamp(1, 64) guarantees forward progress and completion.
        let mut hit = false;
        for _ in 0..30 {
            if dart.update(0, 0) {
                hit = true;
                break;
            }
        }
        assert!(hit);

        // A summoned mob dart (`is_monster = true`, `owner_id = Some(player.id)`) must not block player attack.
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.id = 777;
        let mut summon_dart =
            crate::combat::ActiveDart::new_monster_dart(100, 100, 0, 200, 100, None, 0, 0, 10);
        summon_dart.owner_id = Some(777);
        state.darts.push(summon_dart);
        assert!(can_start_attack(&state));
    }

    #[test]
    fn mod_chat_commands_toggle_panel_perf_and_lock_position() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.x = 320;
        state.player.y = 240;
        let (mut network, _packets) = NetworkSession::recording();

        assert!(handle_mod_chat_command(&mut state, &mut network, "mod"));
        assert_eq!(state.active_panel, ActivePanel::ModSettings);

        assert!(handle_mod_chat_command(
            &mut state,
            &mut network,
            "lineboss"
        ));
        assert!(state.mod_config.show_boss_line);

        assert!(handle_mod_chat_command(&mut state, &mut network, "xoanen"));
        assert!(state.mod_config.hide_background);

        assert!(handle_mod_chat_command(&mut state, &mut network, "anng"));
        assert!(state.mod_config.hide_other_players);

        assert!(handle_mod_chat_command(&mut state, &mut network, "giamfx"));
        assert!(state.mod_config.reduce_effects);

        assert!(handle_mod_chat_command(&mut state, &mut network, "fps"));
        assert!(state.mod_config.show_fps);

        assert!(handle_mod_chat_command(&mut state, &mut network, "menucu"));
        assert!(state.mod_config.classic_menu);
        assert!(handle_mod_chat_command(&mut state, &mut network, "menumoi"));
        assert!(!state.mod_config.classic_menu);
        assert!(handle_mod_chat_command(&mut state, &mut network, "doimenu"));
        assert!(state.mod_config.classic_menu);

        assert!(handle_mod_chat_command(&mut state, &mut network, "kv"));
        assert!(state.mod_config.lock_position);
        assert_eq!(
            (state.mod_config.lock_x, state.mod_config.lock_y),
            (320, 240)
        );
        assert!(state.mod_config.any_auto_active());

        // Map transition clears lock_position so player never snaps to old map coords
        state.clear_map_scoped_state();
        assert!(!state.mod_config.lock_position);
    }

    #[test]
    fn auto_dodge_boss_switches_zone_and_profiles_apply_presets() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.map.zone_id = 0;
        state.zones.push(crate::state::ZoneEntry {
            zone_id: 2,
            current_players: 1,
            max_players: 15,
            ..Default::default()
        });
        state.remote_players.insert(
            -55,
            crate::state::RemotePlayer {
                id: -55,
                name: "Broly".to_owned(),
                hp: 500_000,
                max_hp: 500_000,
                dead: false,
                ..Default::default()
            },
        );
        state.mod_config.auto_dodge_boss = true;
        state.mod_config.last_dodge_step = Instant::now() - Duration::from_secs(10);

        let (mut network, packets) = NetworkSession::recording();
        run_auto_mod_tick(&mut state, &mut network);
        assert_eq!(
            packets.try_recv().unwrap(),
            crate::protocol::build_change_zone(2)
        );

        assert!(handle_mod_chat_command(&mut state, &mut network, "pfarm"));
        assert!(state.mod_config.auto_attack);
        assert!(state.mod_config.auto_skill_rotation);
        assert_eq!(state.mod_config.auto_revive_mode, 1);

        assert!(handle_mod_chat_command(&mut state, &mut network, "pfps"));
        assert!(state.mod_config.hide_background);
        assert!(state.mod_config.hide_other_players);
        assert!(state.mod_config.reduce_effects);
        assert!(state.mod_config.show_fps);

        assert!(handle_mod_chat_command(&mut state, &mut network, "pboss"));
        assert!(state.mod_config.show_boss_line);
        assert!(!state.mod_config.hide_background);
    }
}
