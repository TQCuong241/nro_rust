use crate::{
    network::NetworkSession,
    protocol::{build_change_map_waypoint, build_get_map_offline},
    state::{GameState, MapState, ScreenMode, Waypoint},
};
use crate::clock::Instant;
use std::time::Duration;

pub const MAP_LOAD_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct MapTransition {
    pub started_at: Option<Instant>,
    pub receiving: bool,
    pub destination: Option<Waypoint>,
    pub suppressed: Option<Waypoint>,
    pub suppressed_drop: bool,
}

pub fn contains(waypoint: &Waypoint, x: i16, y: i16) -> bool {
    x >= waypoint.min_x && x <= waypoint.max_x && y >= waypoint.min_y && y <= waypoint.max_y
}

pub fn is_air_map(map_id: i32) -> bool {
    matches!(map_id, 45 | 46 | 48)
}

/// Right-edge portals on Thần điện (Map 45) into Phòng tập thời gian (Map 49)
/// live at `x = 696..720`, `y = 216..240` and `y = 264..288` (`is_enter = false`).
/// Unlike the bottom air-drop edge (`y = 552..576`, `is_enter = true`), these
/// side gates must remain visible and use exact bounding-box entry checks.
fn is_kami_time_chamber_side_portal(map_id: i32, waypoint: &Waypoint) -> bool {
    map_id == 45 && !waypoint.is_enter && waypoint.min_x >= 600 && waypoint.max_y < 460
}

pub fn reached(map: &MapState, waypoint: &Waypoint, x: i16, y: i16) -> bool {
    if is_kami_time_chamber_side_portal(map.map_id, waypoint) {
        contains(waypoint, x, y)
    } else if map.map_id == 47 || is_air_map(map.map_id) {
        x > waypoint.min_x
            && x < waypoint.max_x
            && i32::from(y) <= i32::from(waypoint.min_y) + i32::from(waypoint.max_y)
    } else {
        contains(waypoint, x, y)
    }
}

pub fn visible(map_id: i32, gender: i8, waypoint: &Waypoint) -> bool {
    if matches!(map_id, 21..=23) && (0..=24).contains(&waypoint.min_x) {
        return false;
    }
    if waypoint.is_offline
        && ![(0, 0), (7, 1), (14, 2)].contains(&(map_id, gender))
        && matches!(map_id, 0 | 7 | 14)
    {
        return false;
    }
    !is_air_map(map_id) || waypoint.min_y <= 150 || is_kami_time_chamber_side_portal(map_id, waypoint)
}

pub fn request(state: &mut GameState, net: &mut NetworkSession, waypoint: Option<&Waypoint>) {
    if state.transport.blocks_actor(state.player.id, true) {
        return;
    }
    if state.map.is_loading || state.player.dead {
        return;
    }
    crate::gameplay::maybe_send_position(state, net, true);
    let offline =
        matches!(state.map.map_id, 39..=41) || waypoint.is_some_and(|waypoint| waypoint.is_offline);
    if !net.send(if offline {
        build_get_map_offline()
    } else {
        build_change_map_waypoint()
    }) {
        rejected(state);
        state.modal_notice =
            Some("Không thể chuyển bản đồ vì mất kết nối. Vui lòng kết nối lại.".to_owned());
        return;
    }
    state.transition.started_at = Some(Instant::now());
    state.transition.receiving = false;
    state.transition.destination = None;
    state.map.is_loading = true;
    state.player.motion.move_point = None;
    state.player.motion.clear_pending_inputs();
    state.active_panel = crate::state::ActivePanel::None;
    state.push_log("Đang chuyển bản đồ...");
}

pub fn refresh_waypoints(state: &mut GameState) {
    let waypoints: Vec<_> = state
        .map
        .received_waypoints
        .iter()
        .filter(|waypoint| visible(state.map.map_id, state.player.gender, waypoint))
        .cloned()
        .collect();
    if state.map.waypoints != waypoints {
        state.map.waypoints = waypoints;
        state.target.waypoint_index = None;
    }
}

pub fn check_exit(state: &mut GameState, net: &mut NetworkSession) {
    if state.transport.blocks_actor(state.player.id, true) {
        return;
    }
    if state.screen != ScreenMode::Game
        || state.map.is_loading
        || state.player.dead
        || state.player.motion.fly_up
    {
        return;
    }
    let (x, y) = (state.player.x, state.player.y);
    if state.transition.suppressed_drop {
        if is_air_map(state.map.map_id) && i32::from(y) >= state.map.pixel_height() - 48 {
            return;
        }
        state.transition.suppressed_drop = false;
    }
    if let Some(suppressed) = &state.transition.suppressed {
        if reached(&state.map, suppressed, x, y) {
            return;
        }
        state.transition.suppressed = None;
    }
    if is_air_map(state.map.map_id) && i32::from(y) >= state.map.pixel_height() - 48 {
        request(state, net, None);
        return;
    }
    if let Some(waypoint) = state.transition.destination.clone() {
        if reached(&state.map, &waypoint, x, y) {
            request(state, net, Some(&waypoint));
            return;
        }
    }
    let waypoint = state
        .map
        .waypoints
        .iter()
        .find(|waypoint| {
            (!waypoint.is_enter || state.map.map_id == 47 || is_air_map(state.map.map_id))
                && (!is_air_map(state.map.map_id) || state.player.pk_type == 0)
                && reached(&state.map, waypoint, x, y)
        })
        .cloned();
    if let Some(waypoint) = waypoint {
        request(state, net, Some(&waypoint));
    }
}

pub fn begin_receiving(state: &mut GameState) {
    state.map.is_loading = true;
    state.transition.started_at = Some(Instant::now());
    state.transition.receiving = true;
    state.transition.destination = None;
    state.pending_map_info = None;
    state.remote_players.clear();
    state.clear_combat_entities();
    state.clear_map_scoped_state();
    state.map.waypoints.clear();
    state.map.received_waypoints.clear();
    state.map.mobs.clear();
    state.map.npcs.clear();
    state.magic_tree = None;
    state.map.items.clear();
    state.map.bg_items.clear();
    state.map.is_map_double = false;
    state.target = Default::default();
    state.active_panel = crate::state::ActivePanel::None;
    state.player.motion.clear_pending_inputs();
}

pub fn finish(state: &mut GameState) {
    state.map.is_loading = false;
    state.transition = MapTransition::default();
}

pub fn rejected(state: &mut GameState) {
    state.transition.suppressed_drop =
        is_air_map(state.map.map_id) && i32::from(state.player.y) >= state.map.pixel_height() - 48;
    state.transition.suppressed = state
        .map
        .waypoints
        .iter()
        .find(|waypoint| reached(&state.map, waypoint, state.player.x, state.player.y))
        .cloned();
    state.transition.started_at = None;
    state.transition.receiving = false;
    state.transition.destination = None;
    state.map.is_loading = false;
    state
        .player
        .motion
        .reset(state.player.x, state.player.y, false);
}

pub fn update(state: &mut GameState, net: &mut NetworkSession) {
    if !state
        .transition
        .started_at
        .is_some_and(|started| started.elapsed() >= MAP_LOAD_TIMEOUT)
    {
        return;
    }
    if state.transition.receiving {
        net.close();
        crate::login::connection_failed(state, "Không tải được bản đồ. Vui lòng kết nối lại.");
        state.pending_map_info = None;
        finish(state);
    } else {
        rejected(state);
        state.modal_notice = Some("Chuyển bản đồ quá lâu. Hãy rời cổng rồi thử lại.".to_owned());
    }
}

#[cfg(test)]
#[path = "map_transition_tests.rs"]
mod tests;
