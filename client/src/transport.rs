use crate::{
    assets::AssetStore,
    movement::MotionPhase,
    network::NetworkSession,
    state::{GameState, T_TOP},
    world_effects::WorldEffect,
};
use macroquad::prelude::*;
use nro_protocol::{Message, ProtocolError};
use std::collections::{HashSet, VecDeque};

const SIM_TICK_SECS: f32 = 0.01;
const TIME_TRANSPORT_MANUAL_MAX_SECS: f32 = 2.6;
const TIME_TRANSPORT_XMAP_SECS: f32 = 0.9;
const TIME_TRANSPORT_POST_SEND_TIMEOUT_SECS: f32 = 8.0;

#[derive(Clone, Debug)]
pub struct TimeTransportState {
    pub transport_type: i8,
    pub max_time_secs: f32,
    pub duration_secs: f32,
    pub elapsed_secs: f32,
    pub ship_progress: f32,
    pub sent_complete: bool,
    pub wait_after_complete_secs: f32,
    pub ticks: u32,
}

#[derive(Clone, Debug, Default)]
pub struct TransportRuntime {
    pub ships: Vec<TransportShip>,
    pub hidden: HashSet<i32>,
    pub lock_ticks: u16,
    pub wait_map_ticks: u16,
    pub pending: VecDeque<Message>,
    pub time_transport: Option<TimeTransportState>,
}

impl TransportRuntime {
    pub fn clear_map(&mut self) {
        self.ships.clear();
        self.hidden.clear();
        self.lock_ticks = 0;
        self.wait_map_ticks = 0;
        self.time_transport = None;
    }

    pub fn cancel_time_transport(&mut self, player_id: i32) {
        self.time_transport = None;
        self.wait_map_ticks = 0;
        self.lock_ticks = 0;
        self.hidden.remove(&player_id);
    }

    pub fn blocks_actor(&self, id: i32, local: bool) -> bool {
        self.hidden.contains(&id)
            || (local
                && (self.lock_ticks > 0
                    || self.wait_map_ticks > 0
                    || self.time_transport.is_some()))
    }
}

#[derive(Clone, Debug)]
pub struct TransportShip {
    pub actor: i32,
    pub x: i16,
    pub y: i16,
    pub ground_y: i16,
    pub head: i16,
    pub direction: i8,
    pub planet: u8,
    pub arriving: bool,
    pub ascending: bool,
    pub prepare: u16,
    pub hole: bool,
    pub head_visible: bool,
    velocity: i16,
    delay_hole: u16,
    ticks: u16,
}

fn actor(state: &GameState, id: i32) -> Option<(i16, i16, i16, i8, i8)> {
    if id == state.player.id {
        Some((
            state.player.x,
            state.player.y,
            state.effective_player_head(),
            state.player.dir,
            state.player.gender,
        ))
    } else {
        state
            .remote_players
            .get(&id)
            .map(|player| (player.x, player.y, player.head, player.dir, player.gender))
    }
}

pub fn handle_packet(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let id = reader.read_i32()?;
    let kind = reader.read_u8()?;
    if kind == 0 || actor(state, id).is_none() {
        return Ok(());
    }
    if !matches!(kind, 1..=3) {
        return Ok(());
    }
    if id == state.player.id && state.transport.time_transport.is_some() {
        // Server sends `-65` right before `-22`/`-24` when completing a `-105` time transport.
        // Do not lock the queue or replay a second departure ship on the old map.
        return Ok(());
    }
    if id == state.player.id {
        state.transport.lock_ticks = if kind == 2 { 50 } else { 500 };
        state.transport.wait_map_ticks = 500;
        state.player.motion.move_point = None;
        state.player.motion.interact_on_arrival = false;
        state.player.motion.clear_pending_inputs();
        state.player.attack_state = None;
        state.transition.destination = None;
    }
    if kind == 2 {
        state.transport.hidden.insert(id);
        let (x, y, ..) = actor(state, id).unwrap();
        state
            .world_effects
            .push(WorldEffect::new(107, x, y.saturating_add(25), 15));
    } else {
        start_ship(state, id, kind, false);
    }
    Ok(())
}

pub fn handle_time_transport(
    state: &mut GameState,
    message: &Message,
) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let max_time = reader.read_i16()?;
    let transport_type = if reader.remaining() > 0 {
        reader.read_i8()?
    } else {
        0
    };
    let max_time_secs = f32::from(max_time.max(1));
    let duration_secs = if state.mod_config.xmap_target.is_some() {
        max_time_secs.min(TIME_TRANSPORT_XMAP_SECS)
    } else {
        max_time_secs.min(TIME_TRANSPORT_MANUAL_MAX_SECS)
    };
    state.dismiss_npc_dialog();
    state.active_panel = crate::state::ActivePanel::None;
    state.player.motion.move_point = None;
    state.player.motion.interact_on_arrival = false;
    state.player.motion.clear_pending_inputs();
    state.player.attack_state = None;
    state.transition.destination = None;
    state.transport.lock_ticks = 0;
    state.transport.wait_map_ticks = 500;
    state.transport.hidden.insert(state.player.id);
    state.transport.time_transport = Some(TimeTransportState {
        transport_type,
        max_time_secs,
        duration_secs,
        elapsed_secs: 0.0,
        ship_progress: 0.0,
        sent_complete: false,
        wait_after_complete_secs: 0.0,
        ticks: 0,
    });
    Ok(())
}

pub fn speed_up_time_transport(state: &mut GameState, net: &mut NetworkSession) {
    let Some(tt) = state.transport.time_transport.as_mut() else {
        return;
    };
    tt.ship_progress = 1.0;
    if !tt.sent_complete {
        tt.sent_complete = true;
        tt.wait_after_complete_secs = 0.0;
        net.send(crate::protocol::build_complete_transport());
    }
}

pub fn arrive(state: &mut GameState, id: i32, kind: u8) {
    let Some((x, y, ..)) = actor(state, id) else {
        return;
    };
    state.transport.hidden.remove(&id);
    if kind == 2 {
        state
            .world_effects
            .push(WorldEffect::new(107, x, y.saturating_add(25), 10));
    } else if y <= 10 && matches!(kind, 1..=3) {
        start_ship(state, id, kind, true);
        state.transport.hidden.insert(id);
    }
}

fn start_ship(state: &mut GameState, id: i32, kind: u8, arriving: bool) {
    let Some((x, y, head, direction, gender)) = actor(state, id) else {
        return;
    };
    let planet = if kind == 1 {
        gender.clamp(0, 2) as u8
    } else {
        kind
    };
    let mut ground_y = i32::from(y);
    for _ in 0..100 {
        ground_y += 12;
        if state.map.tile_type_at_pixel(i32::from(x), ground_y) & T_TOP != 0 {
            ground_y -= ground_y % 24;
            break;
        }
    }
    if planet > 2 {
        ground_y += 4;
    }
    state.transport.ships.retain(|ship| ship.actor != id);
    state.transport.ships.push(TransportShip {
        actor: id,
        x,
        y: 5,
        ground_y: ground_y.clamp(0, i32::from(i16::MAX) - 32) as i16,
        head,
        direction,
        planet,
        arriving,
        ascending: false,
        prepare: 0,
        hole: false,
        head_visible: arriving,
        velocity: 1,
        delay_hole: 0,
        ticks: 0,
    });
}

pub fn tick(state: &mut GameState, net: &mut NetworkSession) {
    let mut should_send_complete = false;
    let mut timed_out_transport = false;
    if let Some(tt) = state.transport.time_transport.as_mut() {
        tt.ticks = tt.ticks.wrapping_add(1);
        state.transport.wait_map_ticks = state.transport.wait_map_ticks.max(120);
        if !tt.sent_complete {
            tt.elapsed_secs += SIM_TICK_SECS;
            tt.ship_progress = (tt.elapsed_secs / tt.duration_secs.max(0.1)).clamp(0.0, 1.0);
            if tt.elapsed_secs >= tt.duration_secs {
                tt.sent_complete = true;
                tt.ship_progress = 1.0;
                tt.wait_after_complete_secs = 0.0;
                should_send_complete = true;
            }
        } else {
            tt.wait_after_complete_secs += SIM_TICK_SECS;
            if tt.wait_after_complete_secs >= TIME_TRANSPORT_POST_SEND_TIMEOUT_SECS {
                timed_out_transport = true;
            }
        }
    }
    if should_send_complete {
        net.send(crate::protocol::build_complete_transport());
    }
    if timed_out_transport {
        state.transport.cancel_time_transport(state.player.id);
    }

    if state.transport.wait_map_ticks > 0 {
        state.transport.wait_map_ticks -= 1;
        if state.transport.wait_map_ticks == 0 {
            state.transport.hidden.remove(&state.player.id);
        }
    }
    state.transport.lock_ticks = state.transport.lock_ticks.saturating_sub(1);
    for mut ship in std::mem::take(&mut state.transport.ships) {
        ship.ticks = ship.ticks.saturating_add(1);
        if ship.ticks > 620 {
            state.transport.hidden.remove(&ship.actor);
            continue;
        }
        if !ship.ascending {
            ship.y = ship.ground_y;
            if ship.planet < 3 {
                ship.y = ship.y.saturating_add(1);
            } else {
                if state.simulation_tick % 2 == 0 {
                    ship.velocity += 1;
                }
                ship.y = ship.ground_y;
            }
            if ship.arriving && state.transport.hidden.contains(&ship.actor) {
                if ship.actor == state.player.id {
                    state.player.x = ship.x;
                    state.player.y = ship.y.saturating_sub(30);
                    state.player.motion.previous_x = state.player.x;
                    state.player.motion.previous_y = state.player.y;
                    state.player.motion.phase = MotionPhase::Falling;
                    state.player.motion.vx = 0;
                    state.player.motion.vy = 0;
                } else if let Some(player) = state.remote_players.get_mut(&ship.actor) {
                    player.x = ship.x;
                    player.y = ship.y.saturating_sub(30);
                    player.target_x = player.x;
                    player.target_y = player.y;
                    player.status_me = 4;
                }
            }
            if state
                .map
                .tile_type_at_pixel(i32::from(ship.x), i32::from(ship.y))
                & T_TOP
                != 0
                || ship.ticks > 120
            {
                if !ship.hole && ship.planet > 2 {
                    state
                        .server_effects
                        .push(crate::combat::ActiveServerEffect::new_at_pos(
                            92,
                            ship.x.saturating_add(4),
                            ship.y.saturating_add(14),
                            1,
                            0,
                        ));
                    state.screen_shock = 10;
                }
                ship.hole = true;
                if ship.planet < 3 {
                    ship.y -= ship.y % 24;
                }
                ship.prepare += 1;
                if ship.arriving {
                    state.transport.hidden.remove(&ship.actor);
                    ship.head_visible = false;
                }
                if ship.prepare > if ship.planet < 3 { 10 } else { 30 } {
                    ship.prepare = 0;
                    ship.ascending = true;
                }
            }
        } else {
            ship.y = -80;
            ship.prepare += 1;
            if !ship.arriving {
                if ship.actor == state.player.id {
                    state.transport.lock_ticks = 0;
                    state.transport.hidden.insert(ship.actor);
                } else {
                    state.remote_players.remove(&ship.actor);
                    state.transport.hidden.remove(&ship.actor);
                }
            }
            if ship.planet < 3 {
                continue;
            }
            ship.delay_hole += 1;
            if ship.delay_hole > 80 {
                continue;
            }
        }
        state.transport.ships.push(ship);
    }
}

pub fn draw(state: &GameState, assets: &mut AssetStore, net: &mut NetworkSession, holes: bool) {
    let camera = if holes {
        vec2(state.camera_x, state.camera_y)
    } else {
        crate::render::actor_layer_camera(state)
    };
    for ship in &state.transport.ships {
        let x = f32::from(ship.x) - camera.x;
        if holes {
            if ship.planet > 2 && ship.hole {
                draw_image(
                    assets,
                    "mainimage/hole",
                    x,
                    f32::from(ship.ground_y) + 20.0 - camera.y,
                    false,
                );
            }
            continue;
        }
        let y = f32::from(ship.y) - camera.y;
        if ship.head_visible && ship.planet < 3 {
            let (dx, dy) = [(15.0, 40.0), (7.0, 55.0), (18.0, 52.0)][usize::from(ship.planet)];
            if let Some(icon) = assets
                .parts
                .get(ship.head as usize)
                .and_then(|part| part.images.first())
                .map(|part| part.id)
            {
                crate::render::draw_small_image_anchored(
                    assets,
                    net,
                    icon,
                    x + dx * f32::from(ship.direction),
                    y - dy,
                    ship.direction != 1,
                    vec2(0.5, 0.0),
                );
            }
        }
        let opened = if ship.ascending {
            ship.prepare < 20
        } else {
            ship.prepare > 10
        };
        let name = match ship.planet {
            0 => "mainimage/myTexture2dmaybay1",
            1 => "mainimage/myTexture2dmaybay2",
            2 => "mainimage/myTexture2dmaybay3",
            _ if opened => "mainimage/myTexture2dmaybay4b",
            _ => "mainimage/myTexture2dmaybay4a",
        };
        let (dx, dy) = if ship.planet > 2 && opened {
            (-11.0 * f32::from(ship.direction), 2.0)
        } else {
            (0.0, 0.0)
        };
        draw_image(assets, name, x + dx, y + dy, ship.direction == 1);
    }
}

fn draw_image(assets: &mut AssetStore, name: &str, x: f32, y: f32, flipped: bool) {
    if let Some(image) = assets.game_texture(name) {
        let size = vec2(image.width(), image.height());
        draw_texture_ex(
            &image.texture,
            x - size.x * 0.5,
            y - size.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                flip_x: flipped,
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
