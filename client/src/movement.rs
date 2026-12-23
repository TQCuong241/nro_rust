use crate::{
    input::MovementInput,
    network::NetworkSession,
    protocol::build_move,
    state::{
        GameState, MapState, PlayerSelf, ScreenMode, T_BOTTOM, T_LEFT, T_RIGHT, T_TOP, T_WATERFLOW,
        TILE_SIZE,
    },
};
use nro_protocol::Message;

#[cfg(test)]
#[path = "movement_tests.rs"]
mod tests;

pub const FIXED_TIMESTEP: f64 = 0.02;
pub const PC_TIME_SCALE: f64 = 2.0;
pub const MAX_FRAME_TIME: f32 = 0.33333334;

fn input_direction(value: f32) -> i8 {
    i8::from(value > 0.0) - i8::from(value < 0.0)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MotionPhase {
    #[default]
    Standing,
    Running,
    Jumping,
    Falling,
    Flying,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MovePoint {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug)]
pub struct CharacterMotion {
    pub phase: MotionPhase,
    pub vx: i16,
    pub vy: i16,
    pub cycle: u8,
    pub frame: usize,
    pub fall_delay: u8,
    pub fall_start_y: i16,
    pub fly_bob_y: i16,
    pub fly_hover_ticks: u16,
    fly_bob_timer: u8,
    fly_bob_up: bool,
    pub can_fly: bool,
    pub fly_up: bool,
    pub move_point: Option<MovePoint>,
    pub interact_on_arrival: bool,
    pub ticks: u64,
    pub accumulator: f64,
    pub previous_x: i16,
    pub previous_y: i16,
    initialized: bool,
    queued_jump: bool,
    queued_down: bool,
    down_held: bool,
    blocked_horizontal: i8,
    blocked_vertical: i8,
}

impl Default for CharacterMotion {
    fn default() -> Self {
        Self {
            phase: MotionPhase::Standing,
            vx: 0,
            vy: 0,
            cycle: 0,
            frame: 0,
            fall_delay: 0,
            fall_start_y: 0,
            fly_bob_y: 0,
            fly_hover_ticks: 0,
            fly_bob_timer: 0,
            fly_bob_up: false,
            can_fly: true,
            fly_up: false,
            move_point: None,
            interact_on_arrival: false,
            ticks: 0,
            accumulator: 0.0,
            previous_x: 0,
            previous_y: 0,
            initialized: false,
            queued_jump: false,
            queued_down: false,
            down_held: false,
            blocked_horizontal: 0,
            blocked_vertical: 0,
        }
    }
}

impl CharacterMotion {
    pub fn clear_pending_inputs(&mut self) {
        self.queued_jump = false;
        self.queued_down = false;
        self.down_held = false;
    }

    pub fn reset(&mut self, x: i16, y: i16, grounded: bool) {
        *self = Self {
            phase: if grounded {
                MotionPhase::Standing
            } else {
                MotionPhase::Falling
            },
            previous_x: x,
            previous_y: y,
            initialized: true,
            ..Self::default()
        };
    }

    pub fn start_air_map_fly_up(&mut self) {
        self.fly_up = true;
        self.phase = MotionPhase::Jumping;
        self.vx = 0;
        self.vy = -8;
        self.cycle = 0;
        self.frame = 7;
        self.move_point = None;
        self.interact_on_arrival = false;
        self.clear_pending_inputs();
    }

    pub fn render_position(&self, x: i16, y: i16) -> (f32, f32) {
        if !self.initialized {
            return (f32::from(x), f32::from(y));
        }
        let alpha = (self.accumulator / FIXED_TIMESTEP).clamp(0.0, 1.0) as f32;
        (
            f32::from(self.previous_x) + (i32::from(x) - i32::from(self.previous_x)) as f32 * alpha,
            f32::from(self.previous_y) + (i32::from(y) - i32::from(self.previous_y)) as f32 * alpha,
        )
    }
}

pub fn advance_movement(
    state: &mut GameState,
    net: &mut NetworkSession,
    input: MovementInput,
    dt: f32,
) {
    if state.screen != ScreenMode::Game || state.map.is_loading {
        state
            .player
            .motion
            .reset(state.player.x, state.player.y, false);
        return;
    }
    if !state.player.motion.initialized {
        let grounded = on_floor(&state.map, state.player.x, state.player.y);
        state
            .player
            .motion
            .reset(state.player.x, state.player.y, grounded);
    }
    if let Some(task) = &state.task {
        state.player.motion.can_fly = task.task_id > 2;
    }
    let motion = &mut state.player.motion;
    if input_direction(input.horizontal) != motion.blocked_horizontal {
        motion.blocked_horizontal = 0;
    }
    if input_direction(input.vertical) != motion.blocked_vertical {
        motion.blocked_vertical = 0;
    }
    if !motion.fly_up {
        motion.queued_jump |= input.jump && motion.blocked_vertical >= 0;
        motion.queued_down |= input.vertical > 0.0 && !motion.down_held;
        motion.down_held = input.vertical > 0.0;
        if input.horizontal != 0.0 || input.vertical < 0.0 || input.jump {
            motion.move_point = None;
            motion.interact_on_arrival = false;
            state.transition.destination = None;
        }
    } else {
        motion.clear_pending_inputs();
    }
    let elapsed = if dt.is_finite() {
        dt.clamp(0.0, MAX_FRAME_TIME)
    } else {
        0.0
    };
    let speed = if state.mod_config.game_speed.is_finite() {
        state.mod_config.game_speed.clamp(0.1, 4.0)
    } else {
        1.0
    };
    let max_step_budget = f64::from(MAX_FRAME_TIME) * PC_TIME_SCALE;
    let delta_sim = (f64::from(elapsed) * PC_TIME_SCALE * f64::from(speed)).min(max_step_budget);
    motion.accumulator = (motion.accumulator + delta_sim).min(max_step_budget + FIXED_TIMESTEP);
    while state.player.motion.accumulator + 0.0000001 >= FIXED_TIMESTEP {
        state.player.motion.accumulator =
            (state.player.motion.accumulator - FIXED_TIMESTEP).max(0.0);
        state.player.motion.previous_x = state.player.x;
        state.player.motion.previous_y = state.player.y;
        state.camera.advance(state.player.x, state.player.y);
        let mut tick_input = input;
        tick_input.jump = std::mem::take(&mut state.player.motion.queued_jump);
        let down = std::mem::take(&mut state.player.motion.queued_down);
        let previous_phase = state.player.motion.phase;
        state.player.visuals.mount.airborne_tick =
            matches!(previous_phase, MotionPhase::Jumping | MotionPhase::Flying);
        if tick_input.horizontal != 0.0
            || tick_input.vertical != 0.0
            || tick_input.jump
            || down
            || state.player.motion.move_point.is_some()
        {
            crate::special_skills::cancel_recovery(state, net);
        }
        if !state.player.dead
            && !state.transport.blocks_actor(state.player.id, true)
            && !state.player.status_effects.blocks_motion()
            && !state.player.visuals.blocks_motion()
            && crate::special_effects::capture_position(
                state,
                crate::special_effects::CapturedTarget::Character(state.player.id),
            )
            .is_none()
        {
            tick_character(
                &mut state.player,
                &state.map,
                net,
                tick_input,
                down,
                state.mod_config.cross_terrain,
            );
        } else if !state.player.dead {
            if state.player.status_effects.frozen() {
                state.player.motion.frame = 23;
            } else if state.player.status_effects.holding.is_some() {
                state.player.motion.frame =
                    crate::status_effects::holding_frame(state, state.player.x, state.player.y);
            }
        } else if let Some(flight) = &mut state.player.death_flight {
            if flight.update(&mut state.player.x, &mut state.player.y) {
                state.player.death_flight = None;
                state.player.motion.cycle = 0;
                send_position(&mut state.player, &state.map, net, true);
            }
            state.player.motion.frame = 23;
        } else {
            state.player.motion.cycle = (state.player.motion.cycle + 1) % 31;
            state.player.motion.frame = usize::from(state.player.motion.cycle % 15 >= 5);
        }
        state.player.motion.ticks = state.player.motion.ticks.wrapping_add(1);
        state.simulation_tick = state.simulation_tick.wrapping_add(1);
        crate::remote_movement::tick(state);
        crate::mob::tick_mobs(state);
        crate::combat_runtime::tick(state, net);
        crate::transport::tick(state, net);
        let (x, y, dir) = (state.player.x, state.player.y, state.player.dir);
        if !state.player.dead && state.player.motion.phase == MotionPhase::Running {
            crate::combat_runtime::start_dust(state, dir, x - i16::from(dir) * 8, y);
            if state.simulation_tick % 8 == 0 {
                state.sound.char_run(state.player.visuals.monkey == 1, 0.2);
            }
        } else if !state.player.dead
            && ((state.player.motion.phase == MotionPhase::Jumping
                && previous_phase != MotionPhase::Jumping)
                || (state.player.motion.phase == MotionPhase::Standing
                    && matches!(previous_phase, MotionPhase::Falling | MotionPhase::Flying)))
        {
            if state.player.motion.phase == MotionPhase::Jumping {
                state.sound.char_jump();
            } else {
                state.sound.char_fall();
            }
            crate::combat_runtime::start_dust(state, -1, x + 8, y);
            crate::combat_runtime::start_dust(state, 1, x - 8, y);
        } else if !state.player.dead && state.player.motion.phase == MotionPhase::Flying {
            if state.player.visuals.mount.phase != crate::mounts::MountPhase::Riding
                && state.player.motion.fly_hover_ticks > 20
            {
                if state.simulation_tick % 3 == 0 {
                    let eff_x = x + if dir != 1 { 27 } else { -17 };
                    let eff_y = y + state.player.motion.fly_bob_y + 13;
                    let trans = if dir != 1 { 2 } else { 0 };
                    state
                        .server_effects
                        .push(crate::combat::ActiveServerEffect::new_at_pos(
                            111, eff_x, eff_y, 1, trans,
                        ));
                }
                if state.player.motion.frame == 8 && state.simulation_tick % 20 == 0 {
                    state.sound.char_fly();
                }
            }
        }

        crate::map_transition::check_exit(state, net);
        if state.map.is_loading {
            break;
        }
    }
}

fn on_floor(map: &MapState, x: i16, y: i16) -> bool {
    y % TILE_SIZE as i16 == 0 && has_tile(map, x, y, T_TOP)
}

fn has_tile(map: &MapState, x: i16, y: i16, flag: i32) -> bool {
    map.tile_type_at_pixel(i32::from(x), i32::from(y)) & flag == flag
}

fn tile_origin(coordinate: i16) -> i16 {
    coordinate / TILE_SIZE as i16 * TILE_SIZE as i16
}

pub fn position_update(player: &mut PlayerSelf, map: &MapState, force: bool) -> Option<Message> {
    let dx = i32::from(player.x) - i32::from(player.last_sent_x);
    let dy = i32::from(player.y) - i32::from(player.last_sent_y);
    if map.is_loading || player.y <= 0 || (dx == 0 && dy == 0) {
        return None;
    }
    if !force && (player.motion.phase == MotionPhase::Falling || dy > 0 || dx.abs() + dy.abs() < 70)
    {
        return None;
    }
    let in_air = map.tile_type_at_pixel(i32::from(player.x), i32::from(player.y)) == 0;
    player.last_sent_x = player.x;
    player.last_sent_y = player.y;
    Some(build_move(player.x, player.y, in_air, dy != 0))
}

pub fn send_position(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    force: bool,
) {
    if let Some(packet) = position_update(player, map, force) {
        net.send(packet);
    }
}

fn send_air_transition(player: &mut PlayerSelf, map: &MapState, net: &mut NetworkSession) {
    if (i32::from(player.x) - i32::from(player.last_sent_x)).abs() > 96
        || (i32::from(player.y) - i32::from(player.last_sent_y)).abs() > 24
    {
        send_position(player, map, net, true);
    }
}

fn reset_fly_hover(player: &mut PlayerSelf) {
    player.motion.fly_hover_ticks = 0;
    player.motion.fly_bob_timer = 0;
    player.motion.fly_bob_up = false;
    player.motion.fly_bob_y = 0;
}

fn stand(player: &mut PlayerSelf) {
    player.motion.phase = MotionPhase::Standing;
    player.motion.vx = 0;
    player.motion.vy = 0;
    player.motion.cycle = 0;
    player.motion.frame = 0;
    player.motion.fall_delay = 0;
    reset_fly_hover(player);
}

fn jump(player: &mut PlayerSelf) {
    player.motion.phase = MotionPhase::Jumping;
    player.motion.vy = -10;
    player.motion.cycle = 0;
    reset_fly_hover(player);
}

fn fall_from_jump(player: &mut PlayerSelf, map: &MapState, net: &mut NetworkSession) {
    player.motion.fall_start_y = player.y;
    player.motion.phase = MotionPhase::Flying;
    player.motion.cycle = 0;
    player.motion.vx = i16::from(player.dir) << 2;
    player.motion.vy = 0;
    player.y = tile_origin(player.y) + 12;
    send_air_transition(player, map, net);
}

fn collide_sides(player: &mut PlayerSelf, map: &MapState, running: bool, cross_terrain: bool) {
    if cross_terrain {
        return;
    }
    let sample_y = player.y - if running { 16 } else { 1 };
    if player.dir == 1 {
        let edge = player.x + 11;
        if has_tile(map, edge, sample_y, T_LEFT) && (running || player.x <= tile_origin(edge) + 12)
        {
            player.x = tile_origin(edge) - 11;
            player.motion.vx = 0;
        }
    } else {
        let edge = player.x - if running { 12 } else { 11 };
        if has_tile(map, edge, sample_y, T_RIGHT) && (running || player.x >= tile_origin(edge) + 12)
        {
            player.x = if running {
                tile_origin(edge) + 24 + 11
            } else {
                tile_origin(player.x + 24 - 11) + 11
            };
            player.motion.vx = 0;
        }
    }
}

fn update_move_point(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    cross_terrain: bool,
) {
    let Some(point) = player.motion.move_point else {
        return;
    };
    let dx = (i32::from(point.x) - i32::from(player.x)).abs();
    let dy = (i32::from(point.y) - i32::from(player.y)).abs();
    if dx <= 16 && dy <= 16 {
        player.x = ((i32::from(point.x) + i32::from(player.x)) / 2) as i16;
        player.y = point.y;
        player.motion.move_point = None;
        if has_tile(map, player.x, player.y, T_TOP) {
            stand(player);
        } else {
            fall_from_jump(player, map, net);
        }
        send_position(player, map, net, true);
        return;
    }
    player.dir = if point.x > player.x { 1 } else { -1 };
    if has_tile(map, player.x, player.y, T_TOP) {
        player.motion.phase = MotionPhase::Running;
        player.motion.vx = i16::from(player.speed.max(1)) * i16::from(player.dir);
        player.motion.vy = 0;
        if dx <= 10 {
            let ledge = (0..2).any(|row| {
                has_tile(
                    map,
                    point.x + 11 * i16::from(player.dir),
                    player.y + 16 * row,
                    T_TOP,
                )
            });
            if point.y > player.y && ledge {
                player.motion.move_point = None;
                player.motion.interact_on_arrival = false;
                stand(player);
                return;
            }
            player.x = point.x;
            player.motion.phase = MotionPhase::Flying;
            player.motion.vy = -5;
            player.motion.vx = 0;
        }
        let blocked = if player.dir == 1 {
            has_tile(map, player.x + 11, player.y - 16, T_LEFT)
        } else {
            has_tile(map, player.x - 12, player.y - 16, T_RIGHT)
        };
        if blocked && !cross_terrain {
            player.motion.phase = MotionPhase::Flying;
            player.motion.vy = -5;
        }
    } else if point.y < player.y + 10 {
        player.motion.phase = MotionPhase::Flying;
        player.motion.vy = -5;
        if dy <= 10 {
            player.y = point.y;
            player.motion.vy = 0;
        }
        player.motion.vx = if dx <= 10 {
            0
        } else {
            i16::from(player.speed.max(1)) * i16::from(player.dir)
        };
    } else {
        if matches!(
            player.motion.phase,
            MotionPhase::Flying | MotionPhase::Running
        ) {
            player.motion.vy = 0;
        }
        player.motion.phase = MotionPhase::Falling;
        let blocked = if player.dir == 1 {
            has_tile(map, player.x + 11, player.y - 16, T_LEFT)
        } else {
            has_tile(map, player.x - 11, player.y - 16, T_RIGHT)
        };
        if blocked && !cross_terrain {
            player.motion.vx = 0;
            player.motion.vy = 0;
            player.motion.move_point = None;
            player.motion.interact_on_arrival = false;
        }
    }
}

fn tick_character(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    input: MovementInput,
    down: bool,
    cross_terrain: bool,
) {
    let max_x = (map.pixel_width() - 10).max(10) as i16;
    if player.x < 10 || player.x > max_x {
        player.x = player.x.clamp(10, max_x);
        player.motion.vx = 0;
    }
    if player.motion.fly_up {
        player.motion.move_point = None;
        player.motion.interact_on_arrival = false;
        player.motion.phase = MotionPhase::Jumping;
        player.motion.vx = 0;
        player.motion.vy = -8;
        player.y = player.y.saturating_sub(8);
        player.motion.frame = 7;
        let stop_y = (map.pixel_height() - 240).max(24);
        if i32::from(player.y) <= stop_y {
            player.motion.fly_up = false;
            player.motion.vy = 0;
            player.motion.phase = MotionPhase::Falling;
            player.motion.fall_start_y = player.y;
            player.motion.fall_delay = 0;
            send_position(player, map, net, true);
        } else {
            send_position(player, map, net, false);
        }
        return;
    }
    send_position(player, map, net, false);
    update_move_point(player, map, net, cross_terrain);
    match player.motion.phase {
        MotionPhase::Standing => {
            if !cross_terrain
                && !on_floor(map, player.x, player.y)
                && i32::from(player.y) + 4 < map.pixel_height()
            {
                player.motion.phase = MotionPhase::Falling;
                player.motion.fall_start_y = 0;
                player.motion.fall_delay = 0;
                update_fall(player, map, net, cross_terrain);
                return;
            }
            player.motion.vx = 0;
            player.motion.vy = 0;
            player.motion.cycle += 1;
            if player.motion.cycle > 30 {
                player.motion.cycle = 0;
            }
            player.motion.frame = usize::from(player.motion.cycle % 15 >= 5);
        }
        MotionPhase::Running => {
            player.motion.cycle = (player.motion.cycle + 1) % 10;
            player.motion.frame = usize::from(player.motion.cycle >> 1) + 2;
            player.x += if has_tile(map, player.x, player.y - 1, T_WATERFLOW) {
                player.motion.vx >> 1
            } else {
                player.motion.vx
            };
            collide_sides(player, map, true, cross_terrain);
            if player.motion.vx == 0 {
                send_position(player, map, net, true);
                stand(player);
            } else {
                player.motion.vx -= player.motion.vx.signum();
            }
            if !has_tile(map, player.x, player.y, T_TOP) {
                send_position(player, map, net, true);
                player.motion.phase = MotionPhase::Falling;
                player.motion.frame = 7;
                player.motion.fall_delay = 0;
                player.motion.vx = 3 * i16::from(player.dir);
                player.motion.cycle = 0;
            }
        }
        MotionPhase::Jumping => {
            player.x += player.motion.vx;
            player.y += player.motion.vy;
            if player.y < 0 {
                player.y = 0;
                player.motion.vy = -1;
            }
            player.motion.vy = (player.motion.vy + 1).min(0);
            collide_sides(player, map, false, cross_terrain);
            if player.motion.vy == 0 {
                fall_from_jump(player, map, net);
            }
            if !cross_terrain && has_tile(map, player.x, player.y - 8, T_BOTTOM) {
                player.motion.phase = MotionPhase::Falling;
                player.motion.cycle = 0;
                player.motion.vy = 1;
                player.motion.fall_delay = 0;
                player.y = tile_origin(player.y + 25);
                player.motion.blocked_horizontal = input_direction(input.horizontal);
                player.motion.blocked_vertical = input_direction(input.vertical);
                player.motion.clear_pending_inputs();
            }
            player.motion.frame = 7;
        }
        MotionPhase::Falling => update_fall(player, map, net, cross_terrain),
        MotionPhase::Flying => update_fly(player, map, net, cross_terrain),
    }
    let mut controls = input;
    if player.motion.blocked_horizontal != 0 {
        controls.horizontal = 0.0;
    }
    if player.motion.blocked_vertical != 0 {
        controls.vertical = 0.0;
        controls.jump = false;
    }
    update_controls(player, map, net, controls);
    if down {
        player.motion.fall_delay = 0;
    }
}

fn update_fall(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    cross_terrain: bool,
) {
    reset_fly_hover(player);
    if i32::from(player.y) + 4 >= map.pixel_height() {
        stand(player);
        return;
    }
    if on_floor(map, player.x, player.y) {
        send_position(player, map, net, true);
        stand(player);
        return;
    }
    if player.motion.fall_delay > 0 {
        player.motion.fall_delay -= 1;
        player.y += if player.motion.fall_delay % 10 > 5 {
            1
        } else {
            -1
        };
        return;
    }
    player.x += player.motion.vx;
    player.motion.vy = (player.motion.vy + 1).min(8);
    if player.attack_state.is_none() {
        player.y += player.motion.vy;
    }
    collide_sides(player, map, false, cross_terrain);
    if player.motion.vy > 3
        && (player.motion.fall_start_y == 0
            || player.motion.fall_start_y <= tile_origin(player.y + 3))
        && has_tile(map, player.x, player.y + 3, T_TOP)
    {
        player.motion.fall_start_y = 0;
        player.y = tile_origin(player.y + 3);
        send_position(player, map, net, true);
        stand(player);
    } else {
        player.motion.frame = 12;
    }
}

fn update_fly(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    cross_terrain: bool,
) {
    if !cross_terrain && (has_tile(map, player.x, player.y - 8, T_BOTTOM) || player.y < 0) {
        if player.y < 32 {
            player.y = 32;
        }
        player.motion.frame = 7;
        player.motion.phase = MotionPhase::Falling;
        player.motion.vx = 0;
        player.motion.move_point = None;
        player.motion.interact_on_arrival = false;
        return;
    }
    player.motion.cycle = (player.motion.cycle + 1) % 9;
    player.motion.frame = 8;
    if player.motion.vx.abs() <= 4 {
        if let Some(point) = player.motion.move_point {
            let dx = (i32::from(player.x) - i32::from(point.x)).abs();
            let dy = (i32::from(player.y) - i32::from(point.y)).abs();
            if !(dx > dy * 10 || (dx > dy && dx > 48 && dy > 32)) {
                player.motion.frame = 7;
            }
        } else {
            player.motion.vy = player.motion.vy.clamp(0, 16);
            player.motion.frame = 7;
        }
    }
    if !cross_terrain {
        if player.dir == 1 && has_tile(map, player.x + 11, player.y - 1, T_LEFT) {
            player.x = tile_origin(player.x + 11) - 11;
            player.motion.vx = 0;
        } else if player.dir != 1 && has_tile(map, player.x - 12, player.y - 1, T_RIGHT) {
            player.x = tile_origin(player.x - 12) + 24 + 11;
            player.motion.vx = 0;
        }
    }
    let prev_y = player.y;
    player.x += player.motion.vx;
    player.y += player.motion.vy;
    if player.visuals.mount.phase != crate::mounts::MountPhase::Riding && prev_y == player.y {
        player.motion.fly_hover_ticks = player.motion.fly_hover_ticks.saturating_add(1);
        player.motion.fly_bob_timer += 1;
        player.motion.fly_bob_y += if !player.motion.fly_bob_up { 1 } else { -1 };
        if player.motion.fly_bob_timer == 10 {
            player.motion.fly_bob_timer = 0;
            player.motion.fly_bob_up = !player.motion.fly_bob_up;
        }
        if player.motion.fly_hover_ticks > 20 {
            player.motion.fall_delay = 10;
        }
    } else if player.visuals.mount.phase == crate::mounts::MountPhase::Riding {
        reset_fly_hover(player);
    }
    if player.motion.vx != 0 {
        player.motion.vx -= player.motion.vx.signum();
    } else if player.motion.vy == 0 {
        player.motion.phase = MotionPhase::Falling;
        if (0..150).step_by(24).all(|offset| {
            !has_tile(map, player.x, player.y + offset, T_TOP)
                && i32::from(player.y + offset) <= map.pixel_height() - 24
        }) {
            player.motion.fall_delay = 40;
        }
        send_position(player, map, net, true);
    }
    if player.motion.vy >= 0
        && player.motion.move_point.is_none()
        && (has_tile(map, player.x, player.y + 20, T_TOP)
            || has_tile(map, player.x, player.y + 40, T_TOP))
    {
        if player.motion.vy == 0 {
            player.motion.fall_delay = 0;
        }
        player.motion.fall_start_y = 0;
        player.motion.vx = 0;
        player.motion.vy = 0;
        player.motion.cycle = 0;
        player.motion.phase = MotionPhase::Falling;
    }
}

fn update_controls(
    player: &mut PlayerSelf,
    map: &MapState,
    net: &mut NetworkSession,
    input: MovementInput,
) {
    let up = input.vertical < 0.0 || input.jump;
    let direction = if input.horizontal < 0.0 {
        -1
    } else if input.horizontal > 0.0 {
        1
    } else {
        0
    };
    let speed = i16::from(player.speed.max(1));
    let can_fly = player.motion.can_fly && player.mp > 0;
    match player.motion.phase {
        MotionPhase::Standing => {
            if up {
                send_position(player, map, net, true);
                player.motion.vx = 0;
                jump(player);
            } else if direction != 0 {
                if player.dir != direction {
                    player.dir = direction;
                } else {
                    send_position(player, map, net, true);
                    player.motion.phase = MotionPhase::Running;
                    player.motion.vx = speed * i16::from(direction);
                }
            }
        }
        MotionPhase::Running => {
            if up {
                send_position(player, map, net, true);
                jump(player);
            } else if direction != 0 {
                if player.dir != direction {
                    player.dir = direction;
                } else {
                    player.motion.vx = speed * i16::from(direction);
                }
            }
        }
        MotionPhase::Jumping => {
            if direction != 0 {
                if player.dir != direction {
                    player.dir = direction;
                } else {
                    player.motion.vx = speed * i16::from(direction);
                }
            }
            if up && can_fly && player.motion.cycle < 8 && player.motion.vy > -4 {
                player.motion.cycle += 1;
                player.motion.vy = -7;
            }
        }
        MotionPhase::Falling => {
            if up && can_fly {
                send_air_transition(player, map, net);
                jump(player);
            }
            if direction != 0 {
                if player.dir != direction {
                    player.dir = direction;
                } else {
                    player.motion.cycle = player.motion.cycle.saturating_add(1);
                    player.motion.vx = speed * i16::from(direction);
                    if can_fly && player.motion.cycle > 5 && player.motion.vy > 6 {
                        player.motion.phase = MotionPhase::Flying;
                        player.motion.cycle = 0;
                        player.motion.vy = 0;
                    }
                }
            }
        }
        MotionPhase::Flying => {
            if can_fly {
                if up {
                    send_air_transition(player, map, net);
                    jump(player);
                }
                if direction != 0 {
                    if player.dir != direction {
                        player.dir = direction;
                    } else {
                        player.motion.vx = (speed + 1) * i16::from(direction);
                    }
                }
            }
        }
    }
}
