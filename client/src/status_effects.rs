use crate::{
    combat::ActiveServerEffect,
    state::{GameState, T_TOP},
    world_effects::WorldEffect,
};
use nro_protocol::{Message, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeldTarget {
    Character(i32),
    Mob(u8),
}

#[derive(Clone, Debug, Default)]
pub struct StatusEffects {
    pub hold: bool,
    pub holding: Option<HeldTarget>,
    pub protection: bool,
    pub blind: bool,
    pub asleep: bool,
    pub stone: bool,
    pub whistle: bool,
    pub frozen_until: Option<Instant>,
}

impl StatusEffects {
    pub fn frozen(&self) -> bool {
        self.frozen_until
            .is_some_and(|until| Instant::now() < until)
    }
    pub fn freeze(&mut self, seconds: u8) {
        self.frozen_until = Some(Instant::now() + Duration::from_secs(u64::from(seconds) + 1));
    }
    pub fn blocks_motion(&self) -> bool {
        self.hold
            || self.holding.is_some()
            || self.blind
            || self.asleep
            || self.stone
            || self.frozen()
    }
    pub fn blocks_attack(&self) -> bool {
        self.blind || self.asleep || self.stone || self.frozen()
    }
    pub fn apply(&mut self, effect: u8, enabled: bool) {
        match effect {
            32 => self.hold = enabled,
            33 => self.protection = enabled,
            39 => self.whistle = enabled,
            40 => self.blind = enabled,
            41 => self.asleep = enabled,
            42 => self.stone = enabled,
            _ => {}
        }
    }
}

fn character_status(state: &mut GameState, id: i32) -> Option<&mut StatusEffects> {
    if id == state.player.id {
        Some(&mut state.player.status_effects)
    } else {
        state
            .remote_players
            .get_mut(&id)
            .map(|player| &mut player.status_effects)
    }
}

pub fn handle_packet(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let action = reader.read_u8()?;
    let kind = reader.read_u8()?;
    if kind == 0 && action == 2 {
        let id = reader.read_i32()?;
        if let Some(status) = character_status(state, id) {
            *status = StatusEffects::default();
        }
        if reader.remaining() == 0 {
            return Ok(());
        }
    }
    let effect = reader.read_u8()?;
    let target = match kind {
        0 => HeldTarget::Character(reader.read_i32()?),
        1 => HeldTarget::Mob(reader.read_u8()?),
        _ => return Err(ProtocolError::InvalidFrame("invalid status target")),
    };
    let enabled = action == 1;
    let caster = if effect == 32 && enabled {
        Some(reader.read_i32()?)
    } else {
        None
    };
    match target {
        HeldTarget::Character(id) => {
            if let Some(status) = character_status(state, id) {
                status.apply(effect, enabled);
            }
        }
        HeldTarget::Mob(index) => {
            if let Some(mob) = state.map.mobs.iter_mut().find(|mob| mob.index == index) {
                mob.status_effects.apply(effect, enabled);
            }
        }
    }
    if effect == 32 {
        if enabled {
            if let Some(caster) = caster {
                if let Some(status) = character_status(state, caster) {
                    status.holding = Some(target);
                }
            }
        } else {
            if state.player.status_effects.holding == Some(target) {
                state.player.status_effects.holding = None;
            }
            for player in state.remote_players.values_mut() {
                if player.status_effects.holding == Some(target) {
                    player.status_effects.holding = None;
                }
            }
        }
    }
    Ok(())
}

fn emit(
    state: &mut GameState,
    status: &StatusEffects,
    x: i16,
    y: i16,
    character: Option<i32>,
    protection_y: i16,
) {
    let ticks = state.simulation_tick;
    if status.asleep && ticks % 10 == 0 {
        state.world_effects.push(WorldEffect::new(41, x, y, 1));
    }
    if status.whistle {
        state.world_effects.push(WorldEffect::new(39, x, y, 3));
    }
    if ticks % 5 == 0 {
        if status.blind || status.frozen() {
            let effect = if let Some(id) = character {
                ActiveServerEffect::new_on_char(113, id, x, y, 1)
            } else {
                ActiveServerEffect::new_at_pos(113, x, y, 1, 0)
            };
            state.server_effects.push(effect);
        }
        if status.hold {
            state.world_effects.push(WorldEffect::new(32, x, y + 24, 5));
        }
        if status.protection {
            if let Some(id) = character {
                state
                    .world_effects
                    .retain(|effect| !(effect.id == 33 && effect.character == Some(id)));
                let mut effect = WorldEffect::new(33, x, y + protection_y, 3);
                effect.character = Some(id);
                effect.offset_y = protection_y;
                effect.actor_space = true;
                state.world_effects.push(effect);
            }
        }
    }
}

pub fn tick(state: &mut GameState) {
    let held_alive = |target| match target {
        HeldTarget::Character(id) if id == state.player.id => !state.player.dead,
        HeldTarget::Character(id) => state
            .remote_players
            .get(&id)
            .is_some_and(|player| !player.dead),
        HeldTarget::Mob(index) => state
            .map
            .mobs
            .iter()
            .any(|mob| mob.index == index && !matches!(mob.status, 0 | 1)),
    };
    let released: Vec<_> = std::iter::once((state.player.id, &state.player.status_effects))
        .chain(
            state
                .remote_players
                .values()
                .map(|player| (player.id, &player.status_effects)),
        )
        .filter_map(|(id, status)| {
            status
                .holding
                .filter(|target| !held_alive(*target))
                .map(|_| id)
        })
        .collect();
    for id in released {
        if let Some(status) = character_status(state, id) {
            status.holding = None;
        }
    }
    let mut characters = vec![(
        state.player.id,
        state.player.x,
        state.player.y,
        state.player.motion.frame,
        state.player.dead,
        state.player.status_effects.clone(),
    )];
    characters.extend(state.remote_players.values().map(|player| {
        (
            player.id,
            player.x,
            player.y,
            player.cf,
            player.dead,
            player.status_effects.clone(),
        )
    }));
    characters.sort_unstable_by_key(|(id, ..)| *id);
    for (id, x, y, frame, dead, status) in characters {
        if dead {
            continue;
        }
        let height = crate::assets::CHAR_INFO[frame.min(32)][0][2];
        emit(state, &status, x, y, Some(id), 73 - height);
        if let Some(status) = character_status(state, id) {
            status.whistle = false;
        }
    }
    let mobs: Vec<_> = state
        .map
        .mobs
        .iter()
        .filter(|mob| !matches!(mob.status, 0 | 1))
        .map(|mob| (mob.x, mob.y, mob.status_effects.clone()))
        .collect();
    for (x, y, status) in mobs {
        emit(state, &status, x, y, None, 0);
    }
    state.world_effects.retain(|effect| {
        if effect.id != 33 {
            return true;
        }
        match effect.character {
            Some(id) if id == state.player.id => {
                state.player.status_effects.protection && !state.player.dead
            }
            Some(id) => state
                .remote_players
                .get(&id)
                .is_some_and(|player| player.status_effects.protection && !player.dead),
            None => true,
        }
    });
}

pub fn projectiles_paused(state: &GameState, id: i32) -> bool {
    let status = if id == state.player.id {
        Some(&state.player.status_effects)
    } else {
        state
            .remote_players
            .get(&id)
            .map(|player| &player.status_effects)
    };
    status.is_some_and(|status| status.frozen() || status.stone)
}

pub fn handle_freeze_skill(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    let action = reader.read_u8()?;
    let actor = reader.read_i32()?;
    let skill_id = reader.read_i16()?;
    if action != 0 {
        return Ok(());
    }
    if actor != state.player.id {
        crate::combat_runtime::begin_visual_skill(state, actor, skill_id);
    }
    let mob_count = reader.read_u8()?;
    for _ in 0..mob_count {
        let index = reader.read_u8()?;
        let seconds = reader.read_u8()?;
        if (42..=48).contains(&skill_id) {
            if let Some(mob) = state.map.mobs.iter_mut().find(|mob| mob.index == index) {
                mob.status_effects.freeze(seconds);
            }
        }
    }
    let character_count = reader.read_u8()?;
    for _ in 0..character_count {
        let id = reader.read_i32()?;
        let seconds = reader.read_u8()?;
        if (42..=48).contains(&skill_id) {
            if let Some(status) = character_status(state, id) {
                status.freeze(seconds);
            }
        }
    }
    Ok(())
}

pub fn holding_frame(state: &GameState, x: i16, y: i16) -> usize {
    if state.map.tile_type_at_pixel(i32::from(x), i32::from(y)) & T_TOP != 0 {
        16
    } else {
        31
    }
}
