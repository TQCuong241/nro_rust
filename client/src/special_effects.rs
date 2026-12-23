use crate::{
    assets::AssetStore,
    combat::{angle, cos, fixangle, sin},
    network::NetworkSession,
    special_skills::{actor, recoil},
    state::GameState,
};
use macroquad::prelude::*;
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturedTarget {
    Mob(u8),
    Character(i32),
}

#[derive(Clone, Debug)]
pub struct Bolt {
    pub x: i32,
    pub y: i32,
    pub target_x: i32,
    pub target_y: i32,
    pub vx: i32,
    pub vy: i32,
    pub tick: usize,
    pub active: bool,
    pub impact: bool,
    pub done: bool,
    pub big: bool,
    pub heading: i32,
}

impl Bolt {
    fn new(x: i32, y: i32, target_x: i32, target_y: i32, speed: i32, big: bool) -> Self {
        let dx = target_x - x;
        let dy = target_y - y;
        let distance =
            ((i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)) as f64).sqrt() as i32;
        let count = (distance / speed).max(1);
        let velocity = |delta: i32| {
            let value = delta / count;
            let value = if value == 0 && delta < count {
                if delta < 0 { -1 } else { 1 }
            } else {
                value
            };
            if value.abs() > delta.abs() {
                delta
            } else {
                value
            }
        };
        Self {
            x,
            y,
            target_x,
            target_y,
            vx: velocity(dx),
            vy: velocity(dy),
            tick: 0,
            active: false,
            impact: false,
            done: false,
            big,
            heading: angle(dx, dy),
        }
    }

    fn update(&mut self, impact_frames: usize) {
        self.tick += 1;
        if !self.impact {
            if (self.target_x - self.x).abs() > 1 || (self.target_y - self.y).abs() > 1 {
                self.heading = angle(self.target_x - self.x, self.target_y - self.y);
            }
            let step = |current: &mut i32, target: i32, velocity: &mut i32| {
                if *velocity == 0 || (*current - target).abs() < velocity.abs() {
                    *current = target;
                    *velocity = 0;
                } else {
                    *current += *velocity;
                }
            };
            step(&mut self.x, self.target_x, &mut self.vx);
            step(&mut self.y, self.target_y, &mut self.vy);
            if self.x == self.target_x && self.y == self.target_y {
                self.impact = true;
                self.tick = 0;
            }
        }
        self.done = self.impact && self.tick >= impact_frames.max(1) * 4;
    }

    pub fn arrow_frame(&self, frames: usize) -> (usize, u8) {
        const IMAGES: [usize; 24] = [
            0, 0, 2, 1, 1, 2, 0, 0, 2, 1, 1, 2, 0, 0, 2, 1, 1, 2, 0, 0, 2, 1, 1, 2,
        ];
        const TRANSFORMS: [u8; 24] = [
            2, 2, 3, 3, 3, 4, 5, 5, 5, 5, 5, 1, 0, 0, 0, 0, 0, 7, 6, 6, 6, 6, 6, 2,
        ];
        let degrees = self.heading;
        let direction = if degrees <= 15 || degrees > 345 {
            12
        } else {
            (12 + 24 - ((degrees - 15) / 15 + 1) as usize) % 24
        };
        let frames = frames.max(1);
        let group = (frames / 3).max(1);
        let offset = if frames <= 3 {
            self.tick % group
        } else if (self.tick / 3).is_multiple_of(2) {
            0
        } else {
            1.min(group - 1)
        };
        let frame = if frames < 3 {
            self.tick / 3 % frames
        } else {
            (group * IMAGES[direction] + offset).min(frames - 1)
        };
        (frame, TRANSFORMS[direction])
    }
}

#[derive(Clone, Debug)]
pub struct Mafuba {
    pub targets: Vec<CapturedTarget>,
    pub phase: u8,
    pub tick: usize,
    pub radius: i32,
    pub angle: i32,
    pub speed: i32,
    pub height: i32,
    pub fall: i32,
    pub velocity: i32,
    pub item: usize,
    pub captured: bool,
}

impl Mafuba {
    fn new(targets: Vec<CapturedTarget>, item: i8) -> Self {
        Self {
            targets,
            phase: 0,
            tick: 0,
            radius: 90,
            angle: 25,
            speed: 1,
            height: 131,
            fall: 1,
            velocity: 1,
            item: match item {
                1 => 5,
                2 => 6,
                _ => 4,
            },
            captured: false,
        }
    }

    pub fn pot_frame(&self) -> usize {
        const CLOSE: [usize; 17] = [2, 2, 1, 1, 0, 0, 3, 3, 3, 0, 0, 0, 4, 4, 4, 0, 0];
        const IDLE: [usize; 51] = [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 4, 4, 4, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 4,
        ];
        match self.phase {
            0 => (self.tick / 3).min(2),
            1 | 2 => 2,
            3 => CLOSE[self.tick.min(CLOSE.len() - 1)],
            _ => IDLE[self.tick % IDLE.len()],
        }
    }

    pub fn vortex_frame(&self) -> Option<usize> {
        const FALL: [usize; 22] = [
            1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 2,
        ];
        const ABSORB: [usize; 11] = [3, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5];
        match self.phase {
            1 => Some(FALL[self.tick.min(FALL.len() - 1)]),
            2 => Some(ABSORB[self.tick.min(ABSORB.len() - 1)]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum EffectKind {
    Power {
        attack: bool,
    },
    Charge,
    MafubaRelease,
    Beam {
        distance: i32,
        width: i32,
        tail: Option<usize>,
    },
    Barrage {
        bolts: Vec<Bolt>,
        interval: Duration,
        muzzles: Vec<(i16, i16, usize)>,
    },
    Mafuba(Mafuba),
}

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub width: i32,
    pub height: i32,
    pub frames: usize,
}

fn fallback(skill: i16, index: usize) -> Option<(usize, Geometry)> {
    let (id, width, height, frames) = match (skill, index) {
        (24, 0) => (9, 92, 75, 7),
        (24, 1) => (10, 62, 62, 6),
        (24, 2..=4) => (11 + index - 2, 80, 88, 4),
        (25, 0) => (14, 72, 80, 3),
        (25, 1) => (15, 20, 14, 3),
        (25, 2) => (16, 65, 40, 4),
        (25, 3) => (17, 50, 50, 6),
        (25, 4) => (18, 84, 84, 2),
        (25, 5) => (19, 90, 90, 6),
        (25, 6) => (20, 180, 150, 6),
        (26, 0) => (21, 62, 62, 3),
        (26, 1) => (22, 34, 20, 4),
        (26, 2) => (23, 140, 140, 4),
        (26, 3) => (24, 64, 100, 6),
        (26, 4) => (25, 36, 40, 5),
        (26, 5) => (26, 35, 40, 5),
        (26, 6) => (27, 50, 50, 5),
        (26, 7) => (28, 50, 40, 6),
        _ => return None,
    };
    Some((
        id,
        Geometry {
            width,
            height,
            frames,
        },
    ))
}

#[derive(Clone, Debug)]
pub struct SpecialEffect {
    pub owner: i32,
    pub skill: i16,
    pub paint: i8,
    pub dir: i8,
    pub x: i16,
    pub y: i16,
    pub tick: usize,
    pub started: Instant,
    pub until: Instant,
    pub kind: EffectKind,
    pub geometry: [Geometry; 8],
    pub done: bool,
}

impl SpecialEffect {
    fn new(
        state: &GameState,
        owner: i32,
        skill: i16,
        paint: i8,
        millis: u64,
        kind: EffectKind,
    ) -> Self {
        let actor = actor(state, owner).unwrap();
        let now = Instant::now();
        Self {
            owner,
            skill,
            paint,
            dir: actor.dir,
            x: actor.x,
            y: actor.y,
            tick: 0,
            started: now,
            until: now + Duration::from_millis(millis),
            kind,
            geometry: std::array::from_fn(|index| {
                fallback(skill, index).map_or(
                    Geometry {
                        width: 1,
                        height: 1,
                        frames: 1,
                    },
                    |(_, geometry)| geometry,
                )
            }),
            done: false,
        }
    }

    pub fn indices(&self) -> Vec<usize> {
        match &self.kind {
            EffectKind::Power { .. } => vec![0],
            EffectKind::Charge => vec![1],
            EffectKind::MafubaRelease => vec![7],
            EffectKind::Beam { .. } => vec![2, 3, 4],
            EffectKind::Barrage { .. } => vec![2, 3, 4, 5, 6],
            EffectKind::Mafuba(capture) => vec![2, 3, capture.item, 7],
        }
    }
}

pub fn prepare(state: &mut GameState, owner: i32, skill: i16, paint: i8, millis: u64) {
    state.special_effects.retain(|effect| effect.owner != owner);
    let power = SpecialEffect::new(
        state,
        owner,
        skill,
        paint,
        millis,
        EffectKind::Power { attack: false },
    );
    let mut charge = SpecialEffect::new(state, owner, skill, paint, millis, EffectKind::Charge);
    match skill {
        24 => charge.x -= 3 * i16::from(charge.dir),
        25 => {
            charge.x += 20 * i16::from(charge.dir);
            charge.y -= 4;
        }
        26 => charge.y -= 50,
        _ => {}
    }
    state.special_effects.extend([power, charge]);
}

pub fn fire(
    state: &mut GameState,
    owner: i32,
    skill: i16,
    paint: i8,
    item: i8,
    target: (i16, i16),
    millis: u64,
    range: i16,
    targets: Vec<CapturedTarget>,
) {
    state.special_effects.retain(|effect| {
        effect.owner != owner
            || !matches!(effect.kind, EffectKind::Power { .. } | EffectKind::Charge)
    });
    let power = SpecialEffect::new(
        state,
        owner,
        skill,
        paint,
        millis,
        EffectKind::Power { attack: true },
    );
    state.special_effects.push(power);
    let actor = actor(state, owner).unwrap();
    let kind = match skill {
        24 => EffectKind::Beam {
            distance: (i32::from(actor.x) - i32::from(target.0)).abs(),
            width: 80,
            tail: None,
        },
        25 => {
            let mut random = || {
                state.combat_seed = state
                    .combat_seed
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                state.combat_seed
            };
            let bolts = (0..15)
                .map(|index| {
                    let big = index == 14;
                    let spread = i32::from(range);
                    let dx = if big {
                        0
                    } else {
                        (random() % (spread * 2 + 1) as u32) as i32 - spread
                    };
                    let dy = if big {
                        0
                    } else {
                        (random() % (spread * 2 + 1) as u32) as i32 - spread
                    };
                    let speed = if big { 9 } else { 9 + (random() % 3) as i32 };
                    Bolt::new(
                        i32::from(actor.x) + 20 * i32::from(actor.dir),
                        i32::from(actor.y),
                        i32::from(target.0) + dx,
                        i32::from(target.1) + dy,
                        speed,
                        big,
                    )
                })
                .collect();
            EffectKind::Barrage {
                bolts,
                interval: Duration::from_millis(millis / 15),
                muzzles: Vec::new(),
            }
        }
        _ => EffectKind::Mafuba(Mafuba::new(targets, item)),
    };
    let mut effect = SpecialEffect::new(state, owner, skill, paint, millis, kind);
    if skill == 26 {
        effect.x = target.0;
        effect.y = target.1 + 12;
    }
    state.special_effects.push(effect);
}

pub fn sync(state: &mut GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    for effect in &mut state.special_effects {
        for index in effect.indices() {
            let name = format!("Skills_{}_{}_{}", effect.skill, effect.paint, index);
            if let Some(image) = assets.frame_image(&name) {
                if image.declared_frames > 0 {
                    effect.geometry[index] = Geometry {
                        width: (image.width / u32::from(image.zoom)) as i32,
                        height: (image.frame_height / u32::from(image.zoom)) as i32,
                        frames: image.frames,
                    };
                }
            } else {
                assets.request_frame_image(&name, net);
            }
        }
    }
}

pub fn tick(state: &mut GameState) {
    let now = Instant::now();
    let mut released = Vec::new();
    let mut effects = std::mem::take(&mut state.special_effects);
    for effect in &mut effects {
        let Some(owner) = actor(state, effect.owner).filter(|owner| !owner.dead) else {
            effect.done = true;
            continue;
        };
        effect.tick += 1;
        match &mut effect.kind {
            EffectKind::Power { .. } => {
                effect.x = owner.x;
                effect.y = owner.y + 13;
                effect.done = now >= effect.until;
            }
            EffectKind::Charge => effect.done = now >= effect.until,
            EffectKind::MafubaRelease => effect.done = effect.tick >= effect.geometry[7].frames * 4,
            EffectKind::Beam {
                distance,
                width,
                tail,
            } => {
                *width = (*width + 20).min(*distance);
                effect.x = owner.x;
                effect.y = owner.y - 3;
                if let Some(tail) = tail {
                    *tail += 1;
                    effect.done = *tail > 5;
                } else if now >= effect.until {
                    *tail = Some(0);
                }
            }
            EffectKind::Barrage {
                bolts,
                interval,
                muzzles,
            } => {
                for muzzle in muzzles.iter_mut() {
                    muzzle.2 += 1;
                }
                muzzles.retain(|muzzle| muzzle.2 < effect.geometry[2].frames * 4);
                for (index, bolt) in bolts.iter_mut().enumerate() {
                    if !bolt.active
                        && now.duration_since(effect.started) >= *interval * index as u32
                    {
                        bolt.active = true;
                        muzzles.push((owner.x, owner.y - 3, 0));
                    }
                    if bolt.active && !bolt.done {
                        if bolt.big && !bolt.impact && bolt.tick < 9 {
                            recoil(state, effect.owner);
                        }
                        bolt.update(effect.geometry[if bolt.big { 6 } else { 5 }].frames);
                    }
                }
                effect.done = bolts.iter().all(|bolt| bolt.done);
            }
            EffectKind::Mafuba(capture) => {
                let throw = match capture.item {
                    5 => 21,
                    6 => 31,
                    _ => 19,
                };
                capture.height = effect.geometry[3].height + 50 - throw;
                capture.tick += 1;
                match capture.phase {
                    0 if capture.tick > 14 => {
                        capture.radius -= 1;
                        capture.captured = true;
                        if capture.radius < 0 {
                            capture.radius = 0;
                            capture.phase = 1;
                            capture.tick = 0;
                        } else {
                            if capture.speed < 40 {
                                capture.speed += 2;
                            }
                            capture.angle = fixangle(capture.angle - capture.speed);
                        }
                    }
                    1 if capture.tick > 21 => {
                        if state.simulation_tick.is_multiple_of(2) {
                            capture.velocity += 1;
                        }
                        capture.fall += capture.velocity;
                        let end =
                            capture.height - effect.geometry[capture.item].height - 25 + throw;
                        if capture.fall >= end {
                            capture.fall = end;
                            capture.phase = 2;
                            capture.tick = 0;
                        }
                    }
                    2 if capture.tick > 10 => {
                        capture.phase = 3;
                        capture.tick = 0;
                    }
                    3 if capture.tick > 16 => {
                        capture.phase = 4;
                        capture.tick = 0;
                    }
                    4 => {
                        if now >= effect.until {
                            effect.done = true;
                            let mut puff = SpecialEffect::new(
                                state,
                                effect.owner,
                                26,
                                effect.paint,
                                0,
                                EffectKind::MafubaRelease,
                            );
                            puff.x = effect.x;
                            puff.y = effect.y;
                            puff.geometry[7] = effect.geometry[7];
                            released.push(puff);
                        }
                    }
                    _ => {}
                }
            }
        }
        if now.duration_since(effect.started) > Duration::from_secs(45) {
            effect.done = true;
        }
    }
    effects.retain(|effect| !effect.done);
    effects.extend(released);
    state.special_effects = effects;
}

pub fn capture_position(state: &GameState, target: CapturedTarget) -> Option<Option<(i32, i32)>> {
    for effect in state.special_effects.iter().rev() {
        if let EffectKind::Mafuba(capture) = &effect.kind {
            if !capture.captured || effect.done {
                continue;
            }
            if let Some(index) = capture
                .targets
                .iter()
                .position(|candidate| *candidate == target)
            {
                if capture.phase > 0 {
                    return Some(None);
                }
                let angle = fixangle(
                    capture.angle - 360 / capture.targets.len().max(1) as i32 * index as i32,
                );
                return Some(Some((
                    i32::from(effect.x) + capture.radius * cos(angle) / 1024,
                    i32::from(effect.y) - capture.height - capture.radius * sin(angle) / 1024,
                )));
            }
        }
    }
    None
}

fn image(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    skill: i16,
    paint: i8,
    index: usize,
) -> Option<(Texture2D, u8, Geometry)> {
    let name = format!("Skills_{skill}_{paint}_{index}");
    if let Some(image) = assets
        .frame_image(&name)
        .filter(|image| image.declared_frames > 0)
    {
        let zoom = u32::from(image.zoom.max(1));
        let geometry = Geometry {
            width: (image.width / zoom) as i32,
            height: (image.frame_height / zoom) as i32,
            frames: image.frames.max(1),
        };
        return Some((image.texture()?.texture, image.zoom.max(1), geometry));
    }
    assets.request_frame_image(&name, net);
    let (id, geometry) = fallback(skill, index)?;
    let texture = assets.game_texture(&format!("e/e_{id}"))?;
    Some((texture.texture, texture.zoom, geometry))
}

fn sprite(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    effect: &SpecialEffect,
    index: usize,
    frame: usize,
    x: f32,
    y: f32,
    transform: u8,
    bottom: bool,
) {
    let Some((texture, zoom, geometry)) = image(assets, net, effect.skill, effect.paint, index)
    else {
        return;
    };
    let width = geometry.width as f32;
    let height = geometry.height as f32;
    let (rotation, flip_x, flip_y) = crate::combat::transform_to_rotation_and_flips(transform);
    draw_texture_ex(
        &texture,
        x - width / 2.0,
        y - if bottom { height } else { height / 2.0 },
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(
                0.0,
                frame.min(geometry.frames.saturating_sub(1)) as f32 * height * f32::from(zoom),
                width * f32::from(zoom),
                height * f32::from(zoom),
            )),
            dest_size: Some(vec2(width, height)),
            rotation,
            flip_x,
            flip_y,
            pivot: Some(vec2(x, y)),
            ..Default::default()
        },
    );
}

fn beam_piece(
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    effect: &SpecialEffect,
    index: usize,
    frame: usize,
    x: f32,
    y: f32,
    width: f32,
    clip: (f32, f32),
) {
    let Some((texture, zoom, geometry)) = image(assets, net, effect.skill, effect.paint, index)
    else {
        return;
    };
    let left = x.max(clip.0);
    let right = (x + width).min(clip.1);
    if left >= right {
        return;
    }
    let offset = if effect.dir < 0 {
        width - (right - x)
    } else {
        left - x
    };
    draw_texture_ex(
        &texture,
        left,
        y - geometry.height as f32 / 2.0,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(
                offset * f32::from(zoom),
                (frame.min(geometry.frames.saturating_sub(1)) as i32 * geometry.height) as f32
                    * f32::from(zoom),
                (right - left) * f32::from(zoom),
                geometry.height as f32 * f32::from(zoom),
            )),
            dest_size: Some(vec2(right - left, geometry.height as f32)),
            flip_x: effect.dir < 0,
            ..Default::default()
        },
    );
}

pub fn draw(state: &GameState, assets: &mut AssetStore, net: &mut NetworkSession, behind: bool) {
    let camera = crate::render::actor_layer_camera(state);
    for effect in &state.special_effects {
        if matches!(effect.kind, EffectKind::Power { .. }) != behind {
            continue;
        }
        let x = f32::from(effect.x) - camera.x;
        let y = f32::from(effect.y) - camera.y;
        let transform = if effect.dir < 0 { 2 } else { 0 };
        match &effect.kind {
            EffectKind::Power { attack } => {
                let frame = if effect.skill == 24 {
                    (if *attack { 3 } else { 0 }) + effect.tick / 3 % if *attack { 4 } else { 3 }
                } else {
                    effect.tick / 3 % effect.geometry[0].frames.max(1)
                };
                sprite(assets, net, effect, 0, frame, x, y, transform, true);
            }
            EffectKind::Charge => sprite(
                assets,
                net,
                effect,
                1,
                effect.tick / 4 % effect.geometry[1].frames.max(1),
                x,
                y,
                transform,
                false,
            ),
            EffectKind::MafubaRelease => {
                sprite(assets, net, effect, 7, effect.tick / 4, x, y, 0, false)
            }
            EffectKind::Beam { width, tail, .. } => {
                let frame = tail.map_or(effect.tick / 3 % 2, |tick| 2 + tick / 3);
                let left = if effect.dir < 0 {
                    x - *width as f32 - 10.0
                } else {
                    x + 10.0
                };
                let right = left + *width as f32;
                let head = effect.geometry[2].width as f32;
                let body = effect.geometry[3].width.max(1) as f32;
                let tip = effect.geometry[4].width as f32;
                let mut offset = head;
                while offset < *width as f32 {
                    let bx = if effect.dir < 0 {
                        right - offset - body
                    } else {
                        left + offset
                    };
                    beam_piece(assets, net, effect, 3, frame, bx, y, body, (left, right));
                    offset += body;
                }
                beam_piece(
                    assets,
                    net,
                    effect,
                    4,
                    frame,
                    if effect.dir < 0 { left } else { right - tip },
                    y,
                    tip,
                    (left, right),
                );
                beam_piece(
                    assets,
                    net,
                    effect,
                    2,
                    frame,
                    if effect.dir < 0 {
                        x - head - 10.0
                    } else {
                        left
                    },
                    y,
                    head,
                    (f32::NEG_INFINITY, f32::INFINITY),
                );
            }
            EffectKind::Barrage { bolts, muzzles, .. } => {
                for &(mx, my, tick) in muzzles {
                    sprite(
                        assets,
                        net,
                        effect,
                        2,
                        tick / 4,
                        f32::from(mx) - camera.x,
                        f32::from(my) - camera.y,
                        transform,
                        false,
                    );
                }
                for bolt in bolts.iter().filter(|bolt| bolt.active && !bolt.done) {
                    let index = match (bolt.big, bolt.impact) {
                        (false, false) => 3,
                        (true, false) => 4,
                        (false, true) => 5,
                        (true, true) => 6,
                    };
                    let (frame, transform) = if bolt.impact {
                        (bolt.tick / 4, transform)
                    } else {
                        bolt.arrow_frame(effect.geometry[index].frames)
                    };
                    sprite(
                        assets,
                        net,
                        effect,
                        index,
                        frame,
                        bolt.x as f32 - camera.x,
                        bolt.y as f32 - camera.y,
                        transform,
                        false,
                    );
                }
            }
            EffectKind::Mafuba(capture) => {
                sprite(
                    assets,
                    net,
                    effect,
                    capture.item,
                    capture.pot_frame(),
                    x,
                    y,
                    0,
                    true,
                );
                if effect.tick < effect.geometry[7].frames * 4 {
                    sprite(assets, net, effect, 7, effect.tick / 4, x, y, 0, false);
                }
                if effect.tick >= 3 && effect.started.elapsed() < Duration::from_millis(2945) {
                    sprite(
                        assets,
                        net,
                        effect,
                        2,
                        (effect.tick - 3) / 4 % effect.geometry[2].frames,
                        x,
                        y - capture.height as f32,
                        0,
                        false,
                    );
                }
                if let Some(frame) = capture.vortex_frame() {
                    sprite(
                        assets,
                        net,
                        effect,
                        3,
                        frame,
                        x,
                        y - capture.height as f32
                            + capture.fall as f32
                            + if frame < 2 { 0.0 } else { 25.0 },
                        0,
                        frame >= 2,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "special_effects_tests.rs"]
mod tests;
