use crate::assets::{SpriteTexture, decode_png_texture};
use crate::state::GameState;
use macroquad::prelude::Texture2D;
use nro_protocol::{MessageReader, ProtocolError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobImageRegion {
    pub id: u8,
    pub x: i16,
    pub y: i16,
    pub width: u8,
    pub height: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobFramePiece {
    pub dx: i16,
    pub dy: i16,
    pub image_id: u8,
}

impl MobFramePiece {
    pub fn offset(&self, region: &MobImageRegion, flipped: bool) -> (f32, f32) {
        let x = if flipped {
            -f32::from(self.dx) - f32::from(region.width)
        } else {
            f32::from(self.dx)
        };
        (x, f32::from(self.dy))
    }
}

#[derive(Debug)]
pub struct MobSpriteData {
    pub regions: Vec<MobImageRegion>,
    pub frames: Vec<Vec<MobFramePiece>>,
    pub frame_order: Vec<i16>,
    pub animations: Vec<Vec<u8>>,
    pub type_data: u8,
    pub width: i32,
    pub height: i32,
}

impl MobSpriteData {
    pub fn region(&self, id: u8) -> Option<&MobImageRegion> {
        self.regions.iter().find(|region| region.id == id)
    }

    pub fn animation_frame(&self, template: u8, mob_type: i8, status: u8, ticks: u64) -> usize {
        if matches!(status, 4 | 5) && mob_type == 0 && template != 76 {
            return 0;
        }
        let action = match status {
            3 => 3,
            7 => 5,
            4 | 5 if mob_type != 0 => {
                if self.width <= 30 {
                    2
                } else {
                    1
                }
            }
            _ => 0,
        };
        let sequence = self.sequence(template, action);
        let frame = usize::from(sequence[(ticks % sequence.len() as u64) as usize]);
        if frame < self.frames.len() { frame } else { 0 }
    }

    pub fn sequence(&self, template: u8, action: usize) -> &[u8] {
        if let Some(sequence) = self
            .animations
            .get(action)
            .filter(|sequence| !sequence.is_empty())
        {
            sequence
        } else if template == 76 {
            match action {
                3 | 4 => &[3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5],
                _ => &[0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2],
            }
        } else if template >= 73 {
            match action {
                1 => &[1, 1, 1, 1, 2, 2, 2, 2, 1, 1, 1, 1, 3, 3, 3, 3],
                2 => &[1, 1, 2, 2, 1, 1, 3, 3],
                3 => &[4, 4, 4, 5, 5, 5, 6, 6, 6, 6, 6],
                4 => &[7, 7, 7, 8, 8, 8, 9, 9, 9, 9, 9],
                5 => &[10, 11],
                _ => &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
            }
        } else if matches!(template, 58..=65 | 67 | 68) {
            match action {
                1 => &[2, 2, 3, 3, 2, 2, 4, 4, 2, 2, 3, 3, 2, 2, 4, 4],
                2 => &[2, 2, 3, 3, 2, 2, 4, 4],
                3 => &[5, 6, 7, 8, 9, 10, 11, 12],
                4 => &[5, 12, 13, 14],
                5 => &[1, 15],
                _ => &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
            }
        } else {
            match action {
                1 => &[1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 2, 2, 2],
                2 => &[1, 1, 2, 2, 3, 3, 2],
                3 => &[4, 5, 6],
                4 => &[7, 8, 9],
                5 => &[10, 11],
                _ => &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct MobAnimation {
    pub native: bool,
    pub width: i16,
    pub height: i16,
    pub type_data: u8,
    pub sequences: [Vec<usize>; 6],
    pub boss_sequences: Vec<Vec<usize>>,
}

impl MobAnimation {
    pub fn from_data(template: u8, data: &MobSpriteData) -> Self {
        Self {
            native: !data.frames.is_empty(),
            width: data.width as i16,
            height: data.height as i16,
            type_data: data.type_data,
            boss_sequences: data
                .animations
                .iter()
                .map(|sequence| sequence.iter().copied().map(usize::from).collect())
                .collect(),
            sequences: std::array::from_fn(|action| {
                data.sequence(template, action)
                    .iter()
                    .copied()
                    .map(usize::from)
                    .collect()
            }),
        }
    }

    pub fn original(template: u8) -> Self {
        Self::from_data(
            template,
            &MobSpriteData {
                regions: Vec::new(),
                frames: Vec::new(),
                frame_order: Vec::new(),
                animations: Vec::new(),
                type_data: 0,
                width: 24,
                height: 24,
            },
        )
    }
}

pub fn sync_visuals(state: &mut GameState, assets: &mut crate::assets::AssetStore) {
    if state.combat_asset_revision != assets.revision {
        state.mob_visuals.clear();
        state.world_effect_orders.clear();
        state.world_effect_status_orders.clear();
        state.skills = assets.skills.clone();
        state.darts_info = assets.darts.clone();
        state.arrows_info = assets.arrows.clone();
        state.effects_info = assets.effects.clone();
        state.combat_asset_revision = assets.revision;
    }
    for mob in state
        .map
        .mobs
        .iter()
        .chain(state.summoned_mobs.values().map(|summon| &summon.mob))
    {
        if state
            .mob_visuals
            .get(&mob.template_id)
            .is_none_or(|visual| !visual.native)
        {
            if let Some(sprite) = assets.get_or_load_mob(mob.template_id) {
                state.mob_visuals.insert(
                    mob.template_id,
                    MobAnimation::from_data(mob.template_id, &sprite.data),
                );
            }
        }
    }
}

pub struct MobSprite {
    pub template_id: u8,
    pub data: MobSpriteData,
    pub zoom: u8,
    png: Vec<u8>,
    texture: Option<Texture2D>,
}

impl MobSprite {
    pub(crate) fn from_resource(
        data: &[u8],
        png: Vec<u8>,
        zoom: u8,
    ) -> Result<Self, ProtocolError> {
        image::load_from_memory(&png)
            .map_err(|_| ProtocolError::InvalidFrame("invalid built-in effect PNG"))?;
        Ok(Self {
            template_id: 0,
            data: parse_frame_data(data, 0)?,
            zoom: zoom.clamp(1, 4),
            png,
            texture: None,
        })
    }

    pub fn from_packet(payload: &[u8], zoom: u8) -> Result<Self, ProtocolError> {
        let mut reader = MessageReader::new(payload);
        let template_id = reader.read_u8()?;
        let type_read = reader.read_u8()?;
        let mut data = parse_frame_data(read_blob(&mut reader)?, type_read)?;
        let png = read_blob(&mut reader)?.to_vec();
        let decoded = image::load_from_memory(&png)
            .map_err(|_| ProtocolError::InvalidFrame("invalid mob PNG"))?;
        let zoom = zoom.clamp(1, 4);
        for region in &data.regions {
            if region.x < 0
                || region.y < 0
                || u32::from(region.x as u16) * u32::from(zoom) >= decoded.width()
                || u32::from(region.y as u16) * u32::from(zoom) >= decoded.height()
            {
                return Err(ProtocolError::InvalidFrame("mob region exceeds PNG"));
            }
        }
        data.type_data = if reader.remaining() > 0 {
            reader.read_u8()?
        } else {
            0
        };
        if matches!(data.type_data, 1 | 2) {
            let count = usize::from(reader.read_u8()?);
            for _ in 0..count {
                let length = usize::from(reader.read_u8()?);
                let mut sequence = Vec::with_capacity(length);
                for _ in 0..length {
                    sequence.push(reader.read_u8()?);
                }
                data.animations.push(sequence);
            }
        }
        Ok(Self {
            template_id,
            data,
            zoom,
            png,
            texture: None,
        })
    }

    pub fn texture(&mut self) -> Option<SpriteTexture> {
        if self.texture.is_none() {
            self.texture = decode_png_texture(&self.png);
            if self.texture.is_some() {
                self.png.clear();
                self.png.shrink_to_fit();
            }
        }
        Some(SpriteTexture {
            texture: self.texture.as_ref()?.clone(),
            zoom: self.zoom,
        })
    }
}

fn read_blob<'a>(reader: &mut MessageReader<'a>) -> Result<&'a [u8], ProtocolError> {
    let length = usize::try_from(reader.read_i32()?)
        .map_err(|_| ProtocolError::InvalidFrame("negative mob blob length"))?;
    let remaining = reader.read_remaining();
    let Some((blob, tail)) = remaining.split_at_checked(length) else {
        return Err(ProtocolError::UnexpectedEof {
            needed: length,
            remaining: remaining.len(),
        });
    };
    *reader = MessageReader::new(tail);
    Ok(blob)
}

fn parse_frame_data(bytes: &[u8], type_read: u8) -> Result<MobSpriteData, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let count = usize::from(reader.read_u8()?);
    let mut regions = Vec::with_capacity(count);
    for _ in 0..count {
        regions.push(MobImageRegion {
            id: reader.read_u8()?,
            x: if type_read <= 1 {
                i16::from(reader.read_u8()?)
            } else {
                reader.read_i16()?
            },
            y: if type_read <= 1 {
                i16::from(reader.read_u8()?)
            } else {
                reader.read_i16()?
            },
            width: reader.read_u8()?,
            height: reader.read_u8()?,
        });
    }
    let count = usize::from(reader.read_u16()?);
    if count == 0 || count > reader.remaining() {
        return Err(ProtocolError::InvalidFrame("invalid mob frame count"));
    }
    let mut frames = Vec::with_capacity(count);
    for _ in 0..count {
        let count = usize::from(reader.read_u8()?);
        let mut pieces = Vec::with_capacity(count);
        for _ in 0..count {
            let piece = MobFramePiece {
                dx: reader.read_i16()?,
                dy: reader.read_i16()?,
                image_id: reader.read_u8()?,
            };
            if !regions.iter().any(|region| region.id == piece.image_id) {
                return Err(ProtocolError::InvalidFrame("unknown mob image ID"));
            }
            pieces.push(piece);
        }
        frames.push(pieces);
    }
    let count = usize::from(reader.read_u16()?);
    let mut frame_order = Vec::with_capacity(count);
    for _ in 0..count {
        frame_order.push(reader.read_i16()?);
    }
    let (mut left, mut top, mut right, mut bottom) = (0, 0, 0, 0);
    for piece in &frames[0] {
        let region = regions
            .iter()
            .find(|region| region.id == piece.image_id)
            .unwrap();
        left = left.min(i32::from(piece.dx));
        top = top.min(i32::from(piece.dy));
        right = right.max(i32::from(piece.dx) + i32::from(region.width));
        bottom = bottom.max(i32::from(piece.dy) + i32::from(region.height));
    }
    Ok(MobSpriteData {
        regions,
        frames,
        frame_order,
        animations: Vec::new(),
        type_data: 0,
        width: right - left,
        height: bottom - top,
    })
}

pub const MOB_STAND_SEQ: &[usize] = &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1];
pub const MOB_MOVE_SEQ: &[usize] = &[1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 2, 2, 2];
pub const MOB_MOVE_FAST_SEQ: &[usize] = &[1, 1, 2, 2, 3, 3, 2];
pub const MOB_ATTACK1_SEQ: &[usize] = &[4, 5, 6];
pub const MOB_ATTACK2_SEQ: &[usize] = &[7, 8, 9];
pub const MOB_HURT_SEQ: &[usize] = &[10, 11];

pub fn check_frame_tick(tick: &mut usize, seq: &[usize]) -> usize {
    if seq.is_empty() {
        return 0;
    }
    if *tick >= seq.len() {
        *tick = 0;
    }
    let f = seq[*tick];
    *tick += 1;
    f
}

pub fn tick_mobs(state: &mut GameState) {
    if state.map.mobs.is_empty() && state.summoned_mobs.is_empty() {
        return;
    }
    let mut darts = Vec::new();
    let mut hits = Vec::new();
    let mut mob_hits = Vec::new();
    let mut summon_hits = Vec::new();
    let mut boss_hits = Vec::new();
    let mut legacy_events = crate::legacy_boss::BossEvents::default();
    let has_legacy_boss = state.map.mobs.iter().any(|mob| mob.legacy_boss.is_some());
    let actor_positions: std::collections::HashMap<_, _> = if has_legacy_boss {
        let mut map: std::collections::HashMap<_, _> = state
            .remote_players
            .iter()
            .map(|(id, player)| (*id, (player.x, player.y)))
            .collect();
        map.insert(state.player.id, (state.player.x, state.player.y));
        map
    } else {
        std::collections::HashMap::new()
    };
    let boss_dart_speed = if has_legacy_boss {
        state.get_dart_info(24).map_or(256, |dart| dart.va)
    } else {
        256
    };
    let captured: Vec<_> = if state.special_effects.is_empty() {
        Vec::new()
    } else {
        state
            .map
            .mobs
            .iter()
            .filter(|mob| {
                crate::special_effects::capture_position(
                    state,
                    crate::special_effects::CapturedTarget::Mob(mob.index),
                )
                .is_some()
            })
            .map(|mob| mob.index)
            .collect()
    };
    let needs_mob_targets = state
        .map
        .mobs
        .iter()
        .any(|mob| mob.target_mob_index.is_some())
        || state
            .summoned_mobs
            .values()
            .any(|summon| summon.mob.target_mob_index.is_some());
    let targets: std::collections::HashMap<_, _> = if needs_mob_targets {
        state
            .map
            .mobs
            .iter()
            .map(|mob| (mob.index, (mob.x, mob.y)))
            .collect()
    } else {
        std::collections::HashMap::new()
    };
    let (px, py) = (state.player.x, state.player.y);
    let ticks = state.simulation_tick;
    let mut mobs = std::mem::take(&mut state.map.mobs);
    let summon_positions: std::collections::HashMap<_, _> = if state.summoned_mobs.is_empty() {
        std::collections::HashMap::new()
    } else {
        state
            .summoned_mobs
            .iter()
            .map(|(id, summon)| (*id, (summon.mob.x, summon.mob.y)))
            .collect()
    };
    let map_count = mobs.len();
    let mut summons: Vec<_> = if state.summoned_mobs.is_empty() {
        Vec::new()
    } else {
        let mut s: Vec<_> = std::mem::take(&mut state.summoned_mobs)
            .into_iter()
            .collect();
        s.sort_by_key(|(id, _)| *id);
        s
    };
    for (id, summon) in &mut summons {
        crate::summoned_mobs::follow(state, *id, summon);
        mobs.push(summon.mob.clone());
    }
    for (slot, mob) in mobs.iter_mut().enumerate() {
        let owner = slot
            .checked_sub(map_count)
            .and_then(|index| summons.get(index))
            .map(|(id, _)| *id);
        if owner.is_none() && !captured.is_empty() && captured.contains(&mob.index) {
            continue;
        }
        if owner.is_none() && mob.legacy_boss.is_some() {
            crate::legacy_boss::tick(
                mob,
                &actor_positions,
                ticks,
                boss_dart_speed,
                &mut legacy_events,
            );
            continue;
        }
        let template = state
            .mob_templates
            .get(usize::from(mob.template_id))
            .filter(|template| template.id == mob.template_id)
            .or_else(|| {
                state
                    .mob_templates
                    .iter()
                    .find(|template| template.id == mob.template_id)
            });
        let mob_type = template.map_or(1, |template| template.mob_type);
        let base_speed = template.map_or(2, |template| i16::from(template.speed));
        let range = template.map_or(40, |template| i16::from(template.range_move));
        let visual = state
            .mob_visuals
            .entry(mob.template_id)
            .or_insert_with(|| MobAnimation::original(mob.template_id));
        if mob.is_boss && owner.is_none() {
            crate::boss::tick(
                mob,
                visual,
                template.map_or(2, |template| template.speed.max(1)),
                &mut boss_hits,
            );
            continue;
        }
        let target = mob
            .target_mob_index
            .and_then(|index| targets.get(&index).copied())
            .or_else(|| {
                mob.target_summon_id
                    .and_then(|id| summon_positions.get(&id).copied())
            })
            .or_else(|| {
                mob.target_char_id.and_then(|id| {
                    if id == state.player.id {
                        (!state.player.dead).then_some((px, py))
                    } else {
                        state
                            .remote_players
                            .get(&id)
                            .filter(|player| !player.dead)
                            .map(|player| (player.x, player.y))
                    }
                })
            });
        let special = matches!(mob.template_id, 58..=65 | 67 | 68);
        let hurt_frame = if visual.type_data == 2 {
            visual.sequences[5][(ticks as usize) % visual.sequences[5].len()]
        } else if mob.template_id == 76 {
            visual.sequences[3][(ticks as usize) % visual.sequences[3].len()]
        } else if special {
            15
        } else {
            11
        };
        if !matches!(mob.status, 0 | 1 | 7) && mob.status_effects.blocks_motion() {
            if mob.status_effects.frozen() {
                mob.frame = hurt_frame;
            }
            continue;
        }
        if mob.status != 3 && mob.is_busy_attack {
            if let Some(id) = mob.target_char_id {
                hits.push((owner, id, mob.attack_dame, mob.attack_dame_mp));
            }
            if let Some(index) = mob.target_mob_index {
                mob_hits.push(index);
            }
            if let Some(id) = mob.target_summon_id {
                summon_hits.push(id);
            }
            mob.is_busy_attack = false;
        }
        match mob.status {
            0 => {}
            1 => {
                mob.y = mob.y.saturating_add(mob.p1);
                if ticks % 2 == 0 {
                    if mob.p2 > 1 {
                        mob.p2 -= 1;
                    } else if mob.p2 < -1 {
                        mob.p2 += 1;
                    }
                }
                mob.x = mob.x.saturating_add(mob.p2);
                mob.frame = hurt_frame;
                if state
                    .map
                    .tile_type_at_pixel(i32::from(mob.x), i32::from(mob.y))
                    & 2
                    != 0
                {
                    mob.p1 = if mob.p1 <= 4 { -mob.p1 } else { -4 };
                    if mob.p3 == 0 {
                        mob.p3 = 16;
                    }
                } else {
                    mob.p1 = mob.p1.saturating_add(1).min(24);
                }
                if i32::from(mob.y) > state.map.pixel_height() + 96 {
                    mob.status = 0;
                    mob.x = 0;
                    mob.y = 0;
                } else if mob.p3 > 0 {
                    mob.p3 -= 1;
                    if mob.p3 == 0 {
                        mob.status = 0;
                        mob.x = 0;
                        mob.y = 0;
                    }
                }
            }
            2 => {
                mob.frame = check_frame_tick(&mut mob.tick, &visual.sequences[0]);
                mob.p1 = mob.p1.saturating_add(1);
                let limit = if matches!(mob_type, 4 | 5) {
                    i16::from(mob.index % 3)
                } else {
                    10 + i16::from(mob.index % 10)
                };
                if mob.p1 > limit
                    && target.is_none_or(|(x, _)| (i32::from(x) - i32::from(mob.x)).abs() > 80)
                {
                    mob.status = 5;
                }
                if ticks % (10 + mob.p1 as u64 % 20) == 0 {
                    if let Some((x, _)) = target {
                        mob.dir = if x > mob.x { 1 } else { -1 };
                    }
                }
                if mob.force_wait > 0 {
                    mob.force_wait -= 1;
                    mob.status = 2;
                }
            }
            3 => {
                let sequence = &visual.sequences[if mob.p3 == 0 { 3 } else { 4 }];
                if mob.tick < sequence.len() {
                    mob.frame = check_frame_tick(&mut mob.tick, sequence);
                }
                if mob.p1 == 0 {
                    let Some((tx, ty)) = target else {
                        mob.status = 2;
                        mob.is_busy_attack = false;
                        continue;
                    };
                    if mob.template_id < 73
                        && (i32::from(mob.x) - i32::from(mob.x_first)).abs() > i32::from(range)
                    {
                        mob.p1 = 1;
                    }
                    if matches!(mob_type, 4 | 5) && !mob.conditions.immobile {
                        mob.y += ((i32::from(ty) - i32::from(mob.y)) / 20) as i16;
                    }
                    mob.p2 += 1;
                    if mob.p2 > sequence.len() as i16 - 1 || mob.p1 == 1 {
                        mob.p1 = 1;
                        if mob.p3 == 0 {
                            if let Some(id) = mob.target_char_id {
                                hits.push((owner, id, mob.attack_dame, mob.attack_dame_mp));
                            }
                            if let Some(index) = mob.target_mob_index {
                                mob_hits.push(index);
                            }
                            if let Some(id) = mob.target_summon_id {
                                summon_hits.push(id);
                            }
                        } else {
                            let dart_type =
                                template.map_or(0, |template| template.dart_type.max(0) as usize);
                            if let Some(info) = state.darts_info.get(dart_type) {
                                let mut dart = crate::combat::ActiveDart::new_monster_dart(
                                    mob.x + i16::from(mob.dir) * visual.width,
                                    mob.y,
                                    dart_type,
                                    tx,
                                    ty,
                                    mob.target_char_id,
                                    mob.attack_dame,
                                    mob.attack_dame_mp,
                                    i32::from(info.va),
                                );
                                dart.target_mob_idx = mob.target_mob_index;
                                dart.target_summon_id = mob.target_summon_id;
                                dart.owner_id = owner;
                                if let Some(index) = slot.checked_sub(map_count) {
                                    dart.authoritative_hp = summons[index].1.pending_hp.take();
                                }
                                if state.map.map_id == 0 {
                                    dart.max_life = 600;
                                }
                                darts.push(dart);
                            }
                        }
                        mob.is_busy_attack = false;
                    }
                    mob.dir = if mob.x < tx { 1 } else { -1 };
                } else {
                    let cannot_return = mob_type == 0
                        || mob.conditions.immobile
                        || mob.conditions.ice
                        || mob.conditions.wind;
                    if !cannot_return {
                        mob.x += ((i32::from(mob.x_first) - i32::from(mob.x)) / 4) as i16;
                        mob.y += ((i32::from(mob.y_first) - i32::from(mob.y)) / 4) as i16;
                    }
                    mob.p2 = mob.p2.saturating_add(1);
                    let returned = (i32::from(mob.x_first) - i32::from(mob.x)).abs() < 5
                        && (i32::from(mob.y_first) - i32::from(mob.y)).abs() < 5;
                    if mob.tick >= sequence.len() && (returned || cannot_return || mob.p2 > 40) {
                        mob.status = 2;
                        mob.p1 = 0;
                        mob.p2 = 0;
                        mob.tick = 0;
                    }
                }
            }
            4 => {
                mob.p1 += 1;
                if mob.p1 > 40 + i16::from(mob.index % 5) {
                    mob.y -= 2;
                    mob.status = 5;
                    mob.p1 = 0;
                }
            }
            5 if mob.conditions.ice => {}
            5 if mob.conditions.immobile || mob.conditions.wind => {
                mob.frame = check_frame_tick(&mut mob.tick, &visual.sequences[0]);
            }
            5 => match mob_type {
                0 => {
                    mob.frame = if mob.template_id == 76 {
                        visual.sequences[0][ticks as usize % visual.sequences[0].len()]
                    } else {
                        0
                    };
                }
                1..=3 => {
                    let mut speed = base_speed;
                    if speed == 1 {
                        if ticks % 2 == 1 {
                            continue;
                        }
                    } else if speed > 2 {
                        speed += i16::from(mob.index % 2);
                    } else if ticks % 2 == 1 {
                        speed -= 1;
                    }
                    mob.x += speed * i16::from(mob.dir);
                    if mob.x > mob.x_first + range {
                        mob.dir = -1;
                    } else if mob.x < mob.x_first - range {
                        mob.dir = 1;
                    }
                    let distance = (i32::from(mob.x) - i32::from(px)).abs();
                    if distance < 40
                        && (i32::from(mob.x) - i32::from(mob.x_first)).abs() < i32::from(range)
                    {
                        mob.dir = if mob.x <= px { 1 } else { -1 };
                        if distance < 20 {
                            mob.x -= i16::from(mob.dir) * 10;
                        }
                        mob.status = 2;
                        mob.force_wait = 20;
                    }
                    mob.frame = check_frame_tick(
                        &mut mob.tick,
                        &visual.sequences[if visual.width <= 30 { 2 } else { 1 }],
                    );
                }
                4 | 5 => {
                    let speed = base_speed + i16::from(mob.index % 2);
                    mob.x += speed * i16::from(mob.dir);
                    if ticks % 10 > 2 {
                        let vertical_speed = speed
                            + if mob_type == 5 {
                                ((ticks + u64::from(mob.index)) % 2) as i16
                            } else {
                                0
                            };
                        mob.y += vertical_speed * i16::from(mob.dir_v);
                    }
                    if mob.x > mob.x_first + range || mob.x < mob.x_first - range {
                        mob.dir = if mob.x > mob.x_first { -1 } else { 1 };
                        mob.status = 2;
                        mob.force_wait = (ticks % 20) as i16 + 20;
                        mob.p1 = 0;
                    }
                    if mob.y > mob.y_first + 24 {
                        mob.dir_v = -1;
                    } else if mob.y < mob.y_first - (20 + (ticks % 10) as i16) {
                        mob.dir_v = 1;
                    }
                    if mob_type == 5
                        && state
                            .map
                            .tile_type_at_pixel(i32::from(mob.x), i32::from(mob.y))
                            & 2
                            != 0
                    {
                        mob.dir_v = -1;
                        if ticks % 10 > 5 {
                            mob.y = mob.y / 24 * 24;
                            mob.status = 4;
                            mob.p1 = 0;
                        }
                    }
                    mob.frame = check_frame_tick(&mut mob.tick, &visual.sequences[1]);
                }
                _ => {}
            },
            6 => {
                mob.p1 += 1;
                mob.y += mob.p1;
                if mob.y >= mob.y_first {
                    mob.y = mob.y_first;
                    mob.p1 = 0;
                    mob.status = 5;
                }
            }
            7 => {
                if !mob.is_busy_attack && ticks % 4 == 0 {
                    mob.frame = if visual.type_data == 2 || mob.template_id == 76 {
                        hurt_frame
                    } else if special {
                        if mob.frame == 1 { 15 } else { 1 }
                    } else if mob.frame == 10 {
                        11
                    } else {
                        10
                    };
                }
                mob.time_status = mob.time_status.saturating_sub(1);
                if mob.time_status <= 0
                    && (visual.type_data == 2
                        || mob.template_id == 76
                        || mob.frame == hurt_frame
                        || mob.is_busy_attack)
                {
                    if mob.hp == 0 {
                        mob.start_die(0);
                    } else {
                        mob.status = 5;
                        mob.p1 = 0;
                        mob.p2 = 0;
                        mob.p3 = 0;
                        mob.time_status = 0;
                    }
                }
            }
            _ => {}
        }
    }
    for ((id, mut summon), mob) in summons.into_iter().zip(mobs.drain(map_count..)) {
        summon.mob = mob;
        if summon.mob.status != 0 {
            state.summoned_mobs.insert(id, summon);
        }
    }
    state.map.mobs = mobs;
    state.darts.extend(darts);
    state.darts.extend(legacy_events.darts);
    state.server_effects.extend(legacy_events.effects);
    state.world_effects.extend(legacy_events.world);
    if legacy_events.shake {
        state.screen_shock = 10;
    }
    boss_hits.extend(legacy_events.hits);
    for (owner, id, damage, damage_mp) in hits {
        crate::combat_runtime::injure_character(state, id, damage, damage_mp, false);
        crate::summoned_mobs::finish_hit(state, owner, id);
    }
    for index in mob_hits {
        crate::summoned_mobs::injure_mob(state, index);
    }
    for id in summon_hits {
        crate::summoned_mobs::injure_summon(state, id);
    }
    for (id, damage, effect) in boss_hits {
        crate::combat_runtime::injure_character(state, id, damage, 0, false);
        if let Some(actor) = crate::special_skills::actor(state, id) {
            if effect > 0 {
                state
                    .server_effects
                    .push(crate::combat::ActiveServerEffect::new_at_pos(
                        effect, actor.x, actor.y, 1, 0,
                    ));
            }
        }
    }
}

#[cfg(test)]
#[path = "mob_tests.rs"]
mod tests;
