use crate::{combat::ActiveServerEffect, state::GameState};
use nro_protocol::{Message, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct PetFollower {
    pub icon: i16,
    pub frames: Vec<u8>,
    pub frame: u8,
    pub width: i16,
    pub height: i16,
    pub custom: bool,
    pub x: i32,
    pub y: i32,
    pub dir: i8,
    target_x: i32,
    target_y: i32,
    residual_x: i32,
    residual_y: i32,
    index: usize,
}

impl PetFollower {
    pub fn new(icon: i16) -> Self {
        Self {
            icon,
            frames: vec![0, 1, 2, 1],
            frame: 0,
            width: 32,
            height: 32,
            custom: false,
            x: 0,
            y: 0,
            dir: 1,
            target_x: 0,
            target_y: 0,
            residual_x: 0,
            residual_y: 0,
            index: 0,
        }
    }

    pub fn update(&mut self, tick: u64, owner_x: i16, owner_y: i16, local_dir: i8, map_width: i32) {
        if tick.is_multiple_of(3) {
            self.target_x = (i32::from(owner_x) - i32::from(local_dir) * 20)
                .max(100)
                .min(map_width - 100);
            self.target_y = i32::from(owner_y) - 40;
            self.dir = if self.x > i32::from(owner_x) { -1 } else { 1 };
        }
        if self.x != self.target_x {
            self.residual_x += (self.target_x - self.x) << 2;
            self.x += self.residual_x >> 4;
            self.residual_x &= 15;
        }
        if self.y != self.target_y {
            self.residual_y += (self.target_y - self.y) << 2;
            self.y += self.residual_y >> 4;
            self.residual_y &= 15;
        }
        if tick.is_multiple_of(3) && !self.frames.is_empty() {
            self.frame = self.frames[self.index];
            self.index = (self.index + 1) % self.frames.len();
        }
    }

    pub fn paint_y(&self, tick: u64) -> i32 {
        self.y + 3 + i32::from(!self.custom && tick % 10 > 5)
    }
}

#[derive(Clone, Debug)]
pub struct CharacterVisuals {
    pub masked: bool,
    pub is_fused: bool,
    pub monkey: i8,
    pub aura: i16,
    pub set_effect: i8,
    pub snowman_at: Option<Instant>,
    pub hat: i16,
    pub follower: Option<PetFollower>,
    pub mount: crate::mounts::Mount,
    pub aura_ready: Option<Instant>,
    pub aura_stationary: bool,
    pub recovering: Option<Instant>,
    pub charge: Option<crate::special_skills::Charge>,
    pub new_skill: Option<crate::special_skills::NewSkill>,
    pub pending_skill: Option<Instant>,
    pub pending_egg_cast: Option<Instant>,
    aura_dust: u8,
}

impl Default for CharacterVisuals {
    fn default() -> Self {
        Self {
            masked: false,
            is_fused: false,
            monkey: 0,
            aura: -1,
            set_effect: -1,
            snowman_at: None,
            hat: -1,
            follower: None,
            mount: Default::default(),
            aura_ready: None,
            aura_stationary: true,
            recovering: None,
            charge: None,
            new_skill: None,
            pending_skill: None,
            pending_egg_cast: None,
            aura_dust: 0,
        }
    }
}

impl CharacterVisuals {
    pub fn snowman(&self) -> bool {
        self.snowman_at.is_some_and(|t| t.elapsed().as_millis() < 5000)
    }

    pub fn blocks_motion(&self) -> bool {
        self.charge.is_some() || self.new_skill.is_some()
    }

    pub fn clear_actions(&mut self) {
        self.mount.reset();
        self.recovering = None;
        self.charge = None;
        self.new_skill = None;
        self.pending_skill = None;
        self.pending_egg_cast = None;
    }

    pub fn appearance(aura: i16, monkey: i8, set_effect: i8) -> Self {
        Self {
            aura,
            monkey,
            set_effect,
            ..Default::default()
        }
    }

    pub fn aura_visible(&self) -> bool {
        self.aura >= 0
            && self.aura_stationary
            && self.aura_ready.is_none_or(|until| Instant::now() >= until)
    }
}

pub fn character_mut(state: &mut GameState, id: i32) -> Option<&mut CharacterVisuals> {
    if id == state.player.id {
        Some(&mut state.player.visuals)
    } else {
        state
            .remote_players
            .get_mut(&id)
            .map(|player| &mut player.visuals)
    }
}

pub fn handle_body(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let action = reader.read_i8()?;
    let id = reader.read_i32()?;
    if action == 9 {
        if let Some(visuals) = character_mut(state, id) {
            visuals.snowman_at = Some(Instant::now());
        }
        return Ok(());
    }
    let body = if action != -1 {
        Some((
            reader.read_i16()?,
            reader.read_i16()?,
            reader.read_i16()?,
            reader.read_i8()?,
        ))
    } else {
        None
    };
    if let Some(visuals) = character_mut(state, id) {
        visuals.masked = body.is_some();
        visuals.monkey = body.map_or(0, |(_, _, _, monkey)| monkey);
        if visuals
            .charge
            .as_ref()
            .is_some_and(|charge| charge.mode == crate::special_skills::ChargeMode::Monkey)
        {
            visuals.charge = None;
        }
    }
    if let Some((head, body, leg, _)) = body {
        if state.own_pet_actor_id() == Some(id)
            && state.remote_players.get(&id).is_none_or(|actor| actor.is_pet_actor())
            && head >= 0
            && body >= 0
            && leg >= 0
        {
            state.pet.appearance = Some((head, body, leg));
        }
        let parts = if id == state.player.id {
            Some((
                &mut state.player.head,
                &mut state.player.body,
                &mut state.player.leg,
            ))
        } else {
            state
                .remote_players
                .get_mut(&id)
                .map(|player| (&mut player.head, &mut player.body, &mut player.leg))
        };
        if let Some((current_head, current_body, current_leg)) = parts {
            if head != -1 {
                *current_head = head;
            }
            if body != -1 {
                *current_body = body;
            }
            if leg != -1 {
                *current_leg = leg;
            }
        }
        if id == state.player.id {
            if head != -1 {
                state.shop_preview.head = None;
            }
            if body != -1 {
                state.shop_preview.body = None;
            }
            if leg != -1 {
                state.shop_preview.leg = None;
            }
        }
    }
    Ok(())
}

pub fn handle_follower(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let id = reader.read_i32()?;
    let enabled = reader.read_u8()? == 1;
    let follower = if enabled {
        let mut follower = PetFollower::new(reader.read_i16()?);
        if reader.remaining() > 0 && reader.read_i8()? > 0 {
            let count = reader.read_u8()?;
            if count == 0 {
                return Err(ProtocolError::InvalidFrame("empty follower frames"));
            }
            follower.frames = (0..count)
                .map(|_| reader.read_u8())
                .collect::<Result<_, _>>()?;
            follower.width = reader.read_i16()?;
            follower.height = reader.read_i16()?;
            if follower.width <= 0 || follower.height <= 0 {
                return Err(ProtocolError::InvalidFrame("invalid follower size"));
            }
            follower.custom = true;
        }
        Some(follower)
    } else {
        None
    };
    let removed = character_mut(state, id)
        .and_then(|visuals| std::mem::replace(&mut visuals.follower, follower));
    if !enabled {
        if let Some(removed) = removed {
            state.server_effects.push(ActiveServerEffect::new_at_pos(
                60,
                removed.x as i16,
                removed.paint_y(state.simulation_tick) as i16,
                1,
                0,
            ));
        }
    }
    Ok(())
}

pub fn handle_aura(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    if reader.read_u8()? != 4 {
        return Ok(());
    }
    let id = reader.read_i32()?;
    let aura = reader.read_i16()?;
    let set_effect = reader.read_i8()?;
    if let Some(visuals) = character_mut(state, id) {
        visuals.aura = aura;
        visuals.set_effect = set_effect;
    }
    Ok(())
}

pub fn handle_options(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    if reader.read_u8()? == 0 {
        state.player.visuals.hat = reader.read_i16()?;
    }
    Ok(())
}

/// Port of C# `Controller2.cs:509-522` + `Char.setFusion` (`Char.cs:7538-7567`).
/// Handles cmd `125`: updates `is_fused` (`isNhapThe`), spawns the fusion burst
/// (`Effect 34` for Lưỡng Long Nhất Thể, `Effect 38` for Porata), and triggers
/// the periodic twinkling sparkle (`ServerEffect 114`).
pub fn handle_fusion(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let fusion = reader.read_i8()?;
    let id = reader.read_i32()?;
    let pos = if id == state.player.id {
        Some((state.player.x, state.player.y))
    } else {
        state.remote_players.get(&id).map(|p| (p.x, p.y))
    };
    let is_fused = fusion != 0 && fusion != 1;
    if let Some(visuals) = character_mut(state, id) {
        visuals.is_fused = is_fused;
    }
    if let Some((x, y)) = pos {
        let burst_eff_id = match fusion {
            4 | 5 => Some(34),
            6 | 8 => Some(38),
            _ => None,
        };
        if let Some(eff_id) = burst_eff_id {
            let mut burst = crate::world_effects::WorldEffect::new(eff_id, x, y.saturating_add(12), 1);
            burst.actor_space = true;
            burst.layer = Some(2);
            state.world_effects.push(burst);
        }
        if is_fused {
            state
                .server_effects
                .push(ActiveServerEffect::new_on_char(114, id, x, y, 1));
        }
    }
    Ok(())
}

pub fn handle_bag(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let id = reader.read_i32()?;
    let bag = reader.read_u8()?;
    if id == state.player.id {
        state.player.bag = bag;
        state.shop_preview.bag = None;
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.bag = bag;
    }
    Ok(())
}

pub(crate) fn request_bag_images(state: &mut GameState, net: &mut crate::network::NetworkSession) {
    for bag in std::iter::once(state.effective_player_bag())
        .chain(state.remote_players.values().map(|player| player.bag))
    {
        if bag < 201
            && !state.clan.clan_images.contains_key(&bag)
            && !state.clan.requested_clan_images.contains(&bag)
            && net.send(crate::protocol::build_request_bag_image(bag))
        {
            state.clan.requested_clan_images.insert(bag);
        }
    }
}

fn sync_bag_effects(state: &mut GameState) {
    let mut actors = vec![(
        state.player.id,
        state.effective_player_bag(),
        state.player.x,
        state.player.y,
    )];
    actors.extend(
        state
            .remote_players
            .values()
            .map(|player| (player.id, player.bag, player.x, player.y)),
    );
    for (id, bag, x, y) in actors {
        state.world_effects.retain(|effect| {
            !(effect.bag_accessory && effect.character == Some(id) && effect.id != i16::from(bag))
        });
        if (201..255).contains(&bag)
            && !state
                .world_effects
                .iter()
                .any(|effect| effect.bag_accessory && effect.character == Some(id))
        {
            let mut effect = crate::world_effects::WorldEffect::new(i16::from(bag), x, y, 1);
            effect.character = Some(id);
            effect.attached = true;
            effect.status_driven = true;
            effect.bag_accessory = true;
            effect.infinite = true;
            effect.layer = Some(2);
            state.world_effects.push(effect);
        }
    }
}

pub fn tick(state: &mut GameState) {
    if state.active_panel != crate::state::ActivePanel::Shop && state.shop_preview.is_active() {
        state.clear_shop_preview();
    }
    sync_bag_effects(state);
    let tick = state.simulation_tick;
    let width = state.map.pixel_width();
    let local_dir = state.player.dir;
    let now = Instant::now();
    let mut dust = Vec::new();
    let mut fusion_sparkles = Vec::new();
    let mut actors = vec![(
        state.player.id,
        state.player.x,
        state.player.y,
        !state.player.dead,
        !state.player.dead
            && state.player.attack_state.is_none()
            && !state.player.visuals.blocks_motion()
            && state.player.visuals.recovering.is_none()
            && matches!(
                state.player.motion.phase,
                crate::movement::MotionPhase::Standing | crate::movement::MotionPhase::Flying
            ),
    )];
    actors.extend(state.remote_players.values().map(|player| {
        (
            player.id,
            player.x,
            player.y,
            !player.dead,
            !player.dead
                && player.attack_state.is_none()
                && !player.visuals.blocks_motion()
                && player.visuals.recovering.is_none()
                && matches!(player.status_me, 1 | 6),
        )
    }));
    for (id, x, y, alive, stationary) in actors {
        let visuals = character_mut(state, id).unwrap();
        if let Some(follower) = &mut visuals.follower {
            follower.update(tick, x, y, local_dir, width);
        }
        // Port of C# `Char.cs:1942-1950`: classic fusion blinking sparkle every 25 ticks.
        if alive && visuals.is_fused && tick.is_multiple_of(25) {
            fusion_sparkles.push((id, x, y));
        }
        visuals.aura_stationary = stationary;
        if !stationary {
            visuals.aura_ready = Some(now + Duration::from_millis(1500));
            visuals.aura_dust = 0;
        } else if visuals.aura >= 0 {
            if let Some(until) = visuals.aura_ready {
                for (mask, threshold) in [(1, 1000), (2, 500)] {
                    if visuals.aura_dust & mask == 0
                        && until.saturating_duration_since(now) <= Duration::from_millis(threshold)
                    {
                        visuals.aura_dust |= mask;
                        dust.push((x, y));
                    }
                }
            }
        }
    }
    for (id, x, y) in fusion_sparkles {
        state
            .server_effects
            .push(ActiveServerEffect::new_on_char(114, id, x, y, 1));
    }
    if !state.player.dead {
        for (x, y) in dust {
            crate::combat_runtime::start_dust(state, -1, x + 8, y);
            crate::combat_runtime::start_dust(state, 1, x - 8, y);
        }
    }
}

#[cfg(test)]
#[path = "character_visuals_tests.rs"]
mod tests;
