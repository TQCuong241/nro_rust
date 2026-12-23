use crate::state::{
    GameState, MapState, RemotePlayer, T_BOTTOM, T_LEFT, T_RIGHT, T_TOP, T_WATERFLOW,
};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub struct RemoteMovePoint {
    pub x: i16,
    pub y: i16,
    pub status: u8,
}

#[derive(Clone, Debug, Default)]
pub struct RemoteMotion {
    pub queue: VecDeque<RemoteMovePoint>,
    pub current: Option<RemoteMovePoint>,
    pub vx: i16,
    pub vy: i16,
    pub status_before: u8,
    pub idle_ticks: u8,
    pub fly_ticks: u8,
    pub fly_bob_y: i16,
    pub fly_hover_ticks: u16,
    fly_bob_timer: u8,
    fly_bob_up: bool,
    pub fall_delay: u8,
    pub shadow: Option<(i16, i16, u8)>,
}

fn has_tile(map: &MapState, x: i16, y: i16, flag: i32) -> bool {
    map.tile_type_at_pixel(i32::from(x), i32::from(y)) & flag != 0
}

fn distance(first: i16, second: i16) -> i32 {
    (i32::from(first) - i32::from(second)).abs()
}
fn halfway(first: i16, second: i16) -> i16 {
    ((i32::from(first) + i32::from(second)) / 2) as i16
}
fn stop(player: &mut RemotePlayer) {
    player.status_me = 6;
    player.movement.idle_ticks = 0;
    player.movement.vx = 0;
    player.movement.vy = 0;
    player.cycle = 0;
    player.movement.fly_ticks = 0;
    player.movement.fly_hover_ticks = 0;
    player.movement.fly_bob_timer = 0;
    player.movement.fly_bob_up = false;
    player.movement.fly_bob_y = 0;
}

fn limit_target_velocity(player: &mut RemotePlayer) {
    let Some(point) = player.movement.current else {
        return;
    };
    let remaining = point.x - player.x;
    if remaining == 0
        || remaining.signum() != player.movement.vx.signum()
        || player.movement.vx.abs() > remaining.abs()
    {
        player.movement.vx = remaining;
    }
}

fn collide_air_sides(player: &mut RemotePlayer, map: &MapState) {
    if player.dir == 1 {
        let edge = player.x + 11;
        let origin = edge / 24 * 24;
        if has_tile(map, edge, player.y - 1, T_LEFT) && player.x <= origin + 12 {
            player.x = origin - 11;
            player.movement.vx = 0;
        }
    } else {
        let edge = player.x - 11;
        let origin = edge / 24 * 24;
        if has_tile(map, edge, player.y - 1, T_RIGHT) && player.x >= origin + 12 {
            player.x = (player.x + 13) / 24 * 24 + 11;
            player.movement.vx = 0;
        }
    }
}

pub fn enqueue(player: &mut RemotePlayer, x: i16, y: i16, teleport: bool) {
    player.target_x = x;
    player.target_y = y;
    if teleport || distance(x, player.x) > 100 || distance(y, player.y) > 300 {
        player.movement.shadow = Some((player.x, player.y, 10));
        player.x = x;
        player.y = y;
        player.movement.queue.clear();
        player.movement.current = None;
        stop(player);
        player.cf = 25;
        return;
    }
    let status = if y < player.y {
        3
    } else if y > player.y {
        4
    } else if x != player.x {
        2
    } else {
        1
    };
    player
        .movement
        .queue
        .push_back(RemoteMovePoint { x, y, status });
    if player.status_me != 6 {
        player.movement.status_before = player.status_me;
    }
    player.status_me = 6;
    player.movement.idle_ticks = 0;
}

fn next_point(player: &mut RemotePlayer, map: &MapState) {
    if !matches!(player.status_me, 0 | 1 | 6) {
        return;
    }
    let mut ready = player.movement.current.is_none();
    if let Some(point) = player.movement.current {
        if distance(point.x, player.x) < 17 && distance(point.y, player.y) < 25 {
            player.x = point.x;
            player.y = point.y;
            player.movement.current = None;
            player.status_me = if has_tile(map, player.x, player.y, T_TOP) {
                1
            } else {
                4
            };
            player.movement.vy = 0;
            player.cycle = 0;
            ready = true;
        } else if (player.movement.status_before == 10 || player.cf == 8)
            && !player.movement.queue.is_empty()
        {
            ready = true;
        } else if point.y == player.y {
            if point.x != player.x {
                player.x = halfway(player.x, point.x);
                player.cf = 2 + player.cycle % 5;
            }
        } else if player.y < point.y {
            player.cf = 12;
            player.x = halfway(player.x, point.x);
            player.movement.vy = player.movement.vy.max(0);
            player.y += player.movement.vy;
            player.movement.vy += 1;
            if player.movement.vy > 16 {
                player.y = halfway(player.y, point.y);
            }
        } else {
            player.cf = 7;
            player.x = halfway(player.x, point.x);
            player.y = halfway(player.y, point.y);
        }
    }
    if !ready {
        return;
    }
    let Some(point) = player.movement.queue.pop_front() else {
        return;
    };
    player.movement.current = Some(point);
    if point.x != player.x {
        player.dir = if point.x > player.x { 1 } else { -1 };
    }
    let dx = i32::from(point.x) - i32::from(player.x);
    let dy = i32::from(point.y) - i32::from(player.y);
    match point.status {
        2 | 3
            if !has_tile(
                map,
                player.x,
                player.y + if point.status == 2 { 12 } else { 23 },
                T_TOP,
            ) =>
        {
            player.status_me = 10;
            player.cycle = 0;
            player.movement.fly_ticks = 0;
            player.movement.vx = (dx / 10) as i16;
            player.movement.vy = (dy / 10) as i16;
        }
        2 => {
            player.status_me = 2;
            player.movement.vx = i16::from(player.speed) * i16::from(player.dir);
            player.movement.vy = 0;
        }
        3 => {
            player.status_me = 3;
            player.movement.vx = (dx.abs() / 10) as i16 * i16::from(player.dir);
            player.movement.vy = -10;
        }
        4 => {
            player.status_me = 4;
            player.movement.vx = (dx.abs() / 9) as i16 * i16::from(player.dir);
            player.movement.vy = 0;
        }
        _ => {
            player.x = point.x;
            player.y = point.y;
            player.movement.current = None;
        }
    }
}

fn tick_player(player: &mut RemotePlayer, map: &MapState) {
    if let Some((_, _, life)) = &mut player.movement.shadow {
        *life = life.saturating_sub(1);
        if *life == 0 {
            player.movement.shadow = None;
        }
    }
    if player.dead {
        if let Some(flight) = &mut player.death_flight {
            if flight.update(&mut player.x, &mut player.y) {
                player.death_flight = None;
                player.status_me = 14;
                player.cycle = 0;
            }
            player.cf = 23;
        } else {
            player.cycle = (player.cycle + 1) % 31;
            player.cf = usize::from(player.cycle % 15 >= 5);
        }
        return;
    }
    if player.visuals.blocks_motion() {
        return;
    }
    if player.movement.current.is_some() || !player.movement.queue.is_empty() {
        player.visuals.recovering = None;
    }
    if player.status_effects.blocks_motion() {
        if player.status_effects.frozen() {
            player.cf = 23;
        } else if player.status_effects.holding.is_some() {
            player.cf = if has_tile(map, player.x, player.y, T_TOP) {
                16
            } else {
                31
            };
        }
        return;
    }
    next_point(player, map);
    player.visuals.mount.airborne_tick = matches!(player.status_me, 3 | 10);
    match player.status_me {
        0 | 1 => {
            player.movement.vx = 0;
            player.movement.vy = 0;
            player.cycle += 1;
            if player.cycle > 30 {
                player.cycle = 0;
            }
            player.cf = usize::from(player.cycle % 15 >= 5);
        }
        2 => {
            let before = player
                .movement
                .current
                .map(|point| distance(player.x, point.x));
            player.cycle = (player.cycle + 1) % 10;
            player.cf = (player.cycle >> 1) + 2;
            player.x += if has_tile(map, player.x, player.y - 1, T_WATERFLOW) {
                player.movement.vx >> 1
            } else {
                player.movement.vx
            };
            let blocked = if player.dir == 1 {
                has_tile(map, player.x + 11, player.y - 16, T_LEFT)
            } else {
                has_tile(map, player.x - 12, player.y - 16, T_RIGHT)
            };
            if blocked
                || !has_tile(map, player.x, player.y, T_TOP)
                || player
                    .movement
                    .current
                    .zip(before)
                    .is_some_and(|(point, before)| distance(player.x, point.x) > before)
            {
                stop(player);
            }
        }
        3 => {
            player.x += player.movement.vx;
            player.y += player.movement.vy;
            if player.y < 0 {
                player.y = 0;
                player.movement.vy = -1;
            }
            player.movement.vy = (player.movement.vy + 1).min(0);
            limit_target_velocity(player);
            collide_air_sides(player, map);
            player.cf = 7;
            if player.movement.vy == 0 {
                stop(player);
            }
            if has_tile(map, player.x, player.y - 8, T_BOTTOM) {
                player.status_me = 4;
                player.movement.vy = 1;
                player.y = (player.y + 25) / 24 * 24;
            }
            if player
                .movement
                .current
                .is_some_and(|point| player.y < point.y)
            {
                stop(player);
            }
        }
        4 => {
            if i32::from(player.y) + 4 >= map.pixel_height() {
                player.status_me = 1;
                player.movement.vx = 0;
                player.movement.vy = 0;
                return;
            }
            if player.y % 24 == 0 && has_tile(map, player.x, player.y, T_TOP) {
                stop(player);
                player.cf = 0;
                return;
            }
            if player.movement.fall_delay > 0 {
                player.movement.fall_delay -= 1;
                player.y += if player.movement.fall_delay % 10 > 5 {
                    1
                } else {
                    -1
                };
                return;
            }
            player.x += player.movement.vx;
            limit_target_velocity(player);
            player.movement.vy = (player.movement.vy + 1).min(8);
            if player.attack_state.is_none() {
                player.y += player.movement.vy;
            }
            collide_air_sides(player, map);
            player.cf = 12;
            if player.movement.vy > 3 && has_tile(map, player.x, player.y + 3, T_TOP) {
                stop(player);
                player.y = (player.y + 3) / 24 * 24;
                player.cf = 0;
            } else if player
                .movement
                .current
                .is_some_and(|point| player.y > point.y)
            {
                stop(player);
            }
            if has_tile(map, player.x, player.y + 1, T_TOP) {
                player.cf = 0;
            }
        }
        10 => {
            if has_tile(map, player.x, player.y - 8, T_BOTTOM) || player.y < 0 {
                player.y = player.y.max(32);
                player.cf = 7;
                player.status_me = 4;
                player.movement.vx = 0;
                player.movement.current = None;
                return;
            }
            player.cycle += 1;
            if player.cycle >= 9 {
                player.cycle = 0;
                player.movement.vx = 0;
                player.movement.vy = 0;
            }
            if player.movement.vx.abs() < 2 {
                player.movement.vx = i16::from(player.dir) * 2;
            }
            player.cf = if player.movement.vy == 0 { 8 } else { 7 };
            if player.movement.vx.abs() <= 2 {
                player.movement.fly_ticks += 1;
                if player.movement.fly_ticks > 32 {
                    player.status_me = 4;
                    player.movement.vx = 0;
                    player.movement.vy = 0;
                }
            }
            if player.dir == 1 && has_tile(map, player.x + 11, player.y - 1, T_LEFT) {
                player.movement.vx = 0;
                player.x = (player.x + 11) / 24 * 24 - 11;
                if player.movement.vy == 0 {
                    player.movement.current = None;
                }
            } else if player.dir != 1 && has_tile(map, player.x - 12, player.y - 1, T_RIGHT) {
                player.movement.vx = 0;
                player.x = (player.x - 12) / 24 * 24 + 35;
                if player.movement.vy == 0 {
                    player.movement.current = None;
                }
            }
            let prev_y = player.y;
            player.x += player.movement.vx;
            player.y += player.movement.vy;
            if player.visuals.mount.phase != crate::mounts::MountPhase::Riding && prev_y == player.y
            {
                player.movement.fly_hover_ticks = player.movement.fly_hover_ticks.saturating_add(1);
                player.movement.fly_bob_timer += 1;
                player.movement.fly_bob_y += if !player.movement.fly_bob_up { 1 } else { -1 };
                if player.movement.fly_bob_timer == 10 {
                    player.movement.fly_bob_timer = 0;
                    player.movement.fly_bob_up = !player.movement.fly_bob_up;
                }
                if player.movement.fly_hover_ticks > 20 {
                    player.movement.fall_delay = 10;
                }
            } else {
                player.movement.fly_hover_ticks = 0;
                player.movement.fly_bob_timer = 0;
                player.movement.fly_bob_up = false;
                player.movement.fly_bob_y = 0;
            }
        }
        6 => {
            if player.movement.current.is_none() {
                player.cf = 0;
            }
            if !matches!(player.cf, 7 | 12) && !has_tile(map, player.x, player.y + 1, T_TOP) {
                player.movement.vx = 0;
                player.movement.vy = 0;
                player.status_me = 4;
                player.cf = 7;
            }
            player.movement.idle_ticks += 1;
            if player.movement.idle_ticks > 10 {
                if !has_tile(map, player.x, player.y + 1, T_TOP) {
                    player.y += 5;
                } else {
                    player.cf = 0;
                }
            }
            if player.movement.idle_ticks > 50 {
                player.movement.idle_ticks = 0;
                player.movement.current = None;
            }
        }
        _ => {}
    }
}

pub fn tick(state: &mut GameState) {
    let mut particles = Vec::new();
    let mut fly_effects = Vec::new();
    let sim_tick = state.simulation_tick;
    let mut actors: Vec<_> = state.remote_players.keys().copied().collect();
    actors.sort_unstable();
    for id in actors {
        if state.transport.blocks_actor(id, false) {
            continue;
        }
        if crate::special_effects::capture_position(
            state,
            crate::special_effects::CapturedTarget::Character(id),
        )
        .is_some()
        {
            continue;
        }
        let player = state.remote_players.get_mut(&id).unwrap();
        let previous_status = player.status_me;
        tick_player(player, &state.map);
        if player.dead {
            continue;
        }
        if player.status_me != 10 {
            player.movement.fly_hover_ticks = 0;
            player.movement.fly_bob_timer = 0;
            player.movement.fly_bob_up = false;
            player.movement.fly_bob_y = 0;
        } else if player.visuals.mount.phase != crate::mounts::MountPhase::Riding
            && player.movement.fly_hover_ticks > 20
            && sim_tick % 3 == 0
        {
            let eff_x = player.x + if player.dir != 1 { 27 } else { -17 };
            let eff_y = player.y + player.movement.fly_bob_y + 13;
            let trans = if player.dir != 1 { 2 } else { 0 };
            fly_effects.push((eff_x, eff_y, trans));
        }
        if player.status_me == 2 {
            particles.push((player.dir, player.x - i16::from(player.dir) * 8, player.y));
        } else if previous_status == 4 && player.status_me == 6 && player.cf == 0 {
            particles.push((-1, player.x + 8, player.y));
            particles.push((1, player.x - 8, player.y));
        }
    }
    for (dir, x, y) in particles {
        crate::combat_runtime::start_dust(state, dir, x, y);
    }
    for (eff_x, eff_y, trans) in fly_effects {
        state
            .server_effects
            .push(crate::combat::ActiveServerEffect::new_at_pos(
                111, eff_x, eff_y, 1, trans,
            ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (RemotePlayer, MapState) {
        let mut map = MapState {
            tmw: 40,
            tmh: 20,
            types: vec![0; 800],
            ..Default::default()
        };
        map.types[400..440].fill(T_TOP);
        (
            RemotePlayer {
                id: 2,
                x: 240,
                y: 240,
                target_x: 240,
                target_y: 240,
                speed: 3,
                dir: 1,
                status_me: 1,
                ..Default::default()
            },
            map,
        )
    }

    #[test]
    fn stationary_remote_does_not_walk_to_the_origin() {
        let (mut player, map) = fixture();
        for _ in 0..100 {
            tick_player(&mut player, &map);
        }
        assert_eq!((player.x, player.y), (240, 240));
        assert!(player.movement.queue.is_empty());
    }

    #[test]
    fn running_packets_follow_a_queue_at_the_original_speed() {
        let (mut player, map) = fixture();
        enqueue(&mut player, 300, 240, false);
        enqueue(&mut player, 320, 240, false);
        tick_player(&mut player, &map);
        assert_eq!(player.x, 243);
        assert_eq!(player.movement.queue.len(), 1);
        for _ in 0..100 {
            tick_player(&mut player, &map);
        }
        assert_eq!((player.x, player.y), (320, 240));
        assert!(player.movement.queue.is_empty());
    }

    #[test]
    fn distant_packets_teleport_and_keep_only_a_short_lived_afterimage() {
        let (mut player, map) = fixture();
        enqueue(&mut player, 300, 240, false);
        enqueue(&mut player, 500, 240, false);
        assert_eq!(player.movement.shadow, Some((240, 240, 10)));
        assert_eq!(player.x, 500);
        assert!(player.movement.queue.is_empty());
        for _ in 0..10 {
            tick_player(&mut player, &map);
        }
        assert!(player.movement.shadow.is_none());
        assert_eq!(player.x, 500);
    }

    #[test]
    fn jump_and_fall_limit_horizontal_speed_to_the_remaining_distance() {
        for status_me in [3, 4] {
            let (mut player, map) = fixture();
            player.y = 180;
            player.status_me = status_me;
            player.movement.vx = 9;
            player.movement.vy = -4;
            player.movement.current = Some(RemoteMovePoint {
                x: 250,
                y: if status_me == 3 { 100 } else { 240 },
                status: status_me,
            });
            tick_player(&mut player, &map);
            assert_eq!(player.x, 249);
            assert_eq!(player.movement.vx, 1);
        }
    }

    #[test]
    fn flying_remote_cannot_cross_a_side_wall() {
        let (mut player, mut map) = fixture();
        player.y = 180;
        player.status_me = 10;
        player.movement.vx = 8;
        map.types[7 * 40 + 10] = T_LEFT;
        tick_player(&mut player, &map);
        assert_eq!(player.x, 229);
        assert_eq!(player.movement.vx, 0);
    }

    #[test]
    fn remote_death_uses_hurt_pose_until_the_launch_lands() {
        let (mut player, map) = fixture();
        player.dead = true;
        player.death_flight = Some(crate::combat_runtime::DeathFlight {
            x: 300,
            y: 240,
            tick: 0,
        });
        tick_player(&mut player, &map);
        assert_eq!((player.x, player.y, player.cf), (255, 231, 23));
        for _ in 0..80 {
            tick_player(&mut player, &map);
        }
        assert_eq!((player.x, player.y, player.status_me), (300, 240, 14));
        assert!(player.death_flight.is_none());
    }
}
