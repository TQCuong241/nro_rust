use crate::{
    assets::AssetStore,
    combat::{ActiveDart, ActiveServerEffect},
    mob::MobSprite,
    state::{GameState, MobEntity},
    world_effects::WorldEffect,
};
use nro_protocol::{Message, ProtocolError};
use crate::web_fs as fs;
use std::collections::HashMap;

const BIG_STAND: &[usize] = &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1];
const STAND: &[usize] = &[0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1];
const HALF_STAND: &[usize] = &[
    37, 37, 37, 38, 38, 38, 39, 39, 40, 40, 40, 39, 39, 39, 38, 38, 38,
];
const BIG_SHOT: &[usize] = &[0, 0, 34, 34, 35, 35, 36, 36, 2, 2, 1, 1];
const BIG_RUSH: &[usize] = &[
    0, 0, 0, 4, 4, 6, 6, 9, 9, 10, 10, 13, 13, 15, 15, 17, 17, 19, 19, 21, 21, 23, 23,
];
const HALF_RUSH: &[usize] = &[
    37, 37, 5, 5, 7, 7, 11, 11, 14, 14, 16, 16, 18, 18, 20, 20, 22, 22, 24, 24,
];
const BIG_STOMP: &[usize] = &[
    0, 0, 1, 1, 4, 4, 6, 6, 8, 8, 25, 25, 26, 26, 28, 28, 30, 30, 32, 32, 2, 2, 1, 1,
];
const HALF_STOMP: &[usize] = &[
    37, 37, 37, 38, 38, 5, 5, 7, 7, 11, 11, 27, 27, 29, 29, 31, 31, 33, 33, 38, 38,
];
const BIG_FLY: &[usize] = &[8, 8, 9, 9, 10, 10, 12, 12];
const SECOND_RUSH: &[usize] = &[0, 0, 0, 7, 7, 7, 8, 8, 8, 9, 9, 9];
const SECOND_SHOT: &[usize] = &[0, 0, 0, 10, 10, 10, 11, 11, 11, 12, 12, 12];
const SECOND_FLY: &[usize] = &[
    4, 4, 4, 5, 5, 5, 6, 6, 6, 6, 6, 6, 3, 3, 3, 2, 2, 2, 1, 1, 1,
];
const SECOND_LAND: &[usize] = &[6, 6, 6, 3, 3, 3, 2, 2, 2, 1, 1, 1];
const OCTOPUS_WALK: &[usize] = &[0, 0, 0, 2, 2, 2, 3, 3, 3, 4, 4, 4];
const OCTOPUS_RUSH: &[usize] = &[0, 0, 0, 4, 4, 4, 5, 5, 5, 6, 6, 6];
const OCTOPUS_HIT: &[usize] = &[0, 0, 0, 7, 7, 7, 8, 8, 8, 9, 9, 9, 10, 10, 10, 11, 11];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyKind {
    BigBoss,
    Octopus,
    BigBoss2,
}

#[derive(Clone, Debug)]
pub struct LegacyBoss {
    pub kind: LegacyKind,
    pub target_x: i16,
    pub target_y: i16,
    pub half_body: bool,
    pub second_form: bool,
    pub attack: u8,
    pub targets: Vec<(i32, i64)>,
    pub fly_phase: u8,
    pub velocity: i16,
    pub shock_ticks: u8,
}

impl LegacyBoss {
    pub fn new(template: u8, sys: u8, x: i16, y: i16) -> Option<Self> {
        let kind = match template {
            70 => LegacyKind::BigBoss,
            71 => LegacyKind::Octopus,
            72 => LegacyKind::BigBoss2,
            _ => return None,
        };
        Some(Self {
            kind,
            target_x: x,
            target_y: y,
            half_body: kind == LegacyKind::BigBoss && sys == 2,
            second_form: kind == LegacyKind::BigBoss && sys != 0,
            attack: 0,
            targets: Vec::new(),
            fly_phase: 0,
            velocity: 0,
            shock_ticks: 0,
        })
    }

    pub fn resource(&self) -> i16 {
        match self.kind {
            LegacyKind::BigBoss if self.second_form => 100,
            LegacyKind::BigBoss => 101,
            LegacyKind::Octopus => 108,
            LegacyKind::BigBoss2 => 109,
        }
    }

    fn stand(&self) -> &'static [usize] {
        match self.kind {
            LegacyKind::BigBoss if self.half_body => HALF_STAND,
            LegacyKind::BigBoss => BIG_STAND,
            _ => STAND,
        }
    }
}

fn read_targets(
    reader: &mut nro_protocol::MessageReader<'_>,
) -> Result<Vec<(i32, i64)>, ProtocolError> {
    let count = reader.read_u8()?;
    if count > 127 {
        return Err(ProtocolError::InvalidFrame(
            "invalid legacy boss target count",
        ));
    }
    (0..count)
        .map(|_| Ok((reader.read_i32()?, i64::from(reader.read_i32()?))))
        .collect()
}

pub fn handle_packet(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let action = reader.read_u8()?;
    let kind = match (packet.command, action) {
        (101, 0..=9) => LegacyKind::BigBoss,
        (102, 0..=2 | 6) => LegacyKind::BigBoss2,
        (102, 3..=5 | 7) => LegacyKind::Octopus,
        _ => return Err(ProtocolError::InvalidFrame("invalid legacy boss action")),
    };
    let mut targets = Vec::new();
    let mut position = None;
    if (packet.command == 101 && matches!(action, 0..=2 | 4))
        || (packet.command == 102 && action <= 4)
    {
        targets = read_targets(&mut reader)?;
    } else if packet.command == 101 && matches!(action, 3 | 6 | 8) {
        position = Some((reader.read_i16()?, reader.read_i16()?));
    } else if packet.command == 102 && action == 5 {
        position = Some((reader.read_i16()?, 0));
    }
    let Some(mob) = state.map.mobs.iter_mut().find(|mob| {
        mob.legacy_boss
            .as_ref()
            .is_some_and(|boss| boss.kind == kind)
    }) else {
        return Ok(());
    };
    let control = mob.legacy_boss.as_mut().unwrap();
    if packet.command == 101 {
        match action {
            0..=2 | 7 => {
                control.targets = targets;
                control.attack = action;
                mob.status = 3;
                mob.tick = 0;
            }
            3 => {
                let (x, y) = position.unwrap();
                control.target_x = x;
                control.target_y = y;
                mob.x_first = x;
                mob.y_first = y;
                control.fly_phase = 1;
                mob.status = 4;
            }
            4 => {
                for (id, damage) in targets {
                    crate::combat_runtime::injure_character(state, id, damage, 0, false);
                }
            }
            5 => {
                control.half_body = true;
                mob.status = 2;
            }
            6 => {
                control.second_form = true;
                (mob.x, mob.y) = position.unwrap();
                mob.status = 2;
            }
            8 => {
                let (x, y) = position.unwrap();
                control.target_x = x;
                control.target_y = y;
                mob.x_first = x;
                mob.y_first = y;
                mob.status = 2;
            }
            9 => mob.status = 0,
            _ => {}
        }
    } else {
        match action {
            0..=4 => {
                control.targets = targets;
                control.attack = action;
                mob.status = 3;
                if kind == LegacyKind::BigBoss2 {
                    mob.tick = 0;
                }
            }
            5 => {
                control.target_x = position.unwrap().0;
                mob.status = 5;
            }
            6 | 7 => mob.status = 0,
            _ => {}
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct BossEvents {
    pub hits: Vec<(i32, i64, i16)>,
    pub darts: Vec<ActiveDart>,
    pub effects: Vec<ActiveServerEffect>,
    pub world: Vec<WorldEffect>,
    pub shake: bool,
}

fn frame(mob: &mut MobEntity, sequence: &[usize]) {
    mob.tick = (mob.tick + 1) % sequence.len();
    mob.frame = sequence[mob.tick];
}

fn quarter(value: &mut i16, destination: i16) {
    *value += ((i32::from(destination) - i32::from(*value)) / 4) as i16;
}

pub fn tick(
    mob: &mut MobEntity,
    positions: &HashMap<i32, (i16, i16)>,
    ticks: u64,
    dart_speed: i32,
    events: &mut BossEvents,
) {
    if mob.status == 0 {
        return;
    }
    let Some(mut control) = mob.legacy_boss.take() else {
        return;
    };
    let focus = control
        .targets
        .first()
        .and_then(|(id, _)| positions.get(id))
        .copied();
    match mob.status {
        1 | 2 => {
            frame(mob, control.stand());
            let (x, y) = if control.kind == LegacyKind::BigBoss {
                (mob.x_first, mob.y_first)
            } else {
                (control.target_x, control.target_y)
            };
            quarter(&mut mob.x, x);
            quarter(&mut mob.y, y);
            if mob.status == 1 && ticks % 5 == 0 {
                let offset = (ticks % 40) as i16 - 20;
                events.effects.push(ActiveServerEffect::new_at_pos(
                    167,
                    mob.x + offset,
                    mob.y - 20 + offset.abs(),
                    1,
                    0,
                ));
            }
        }
        3 => {
            let channel = control.kind == LegacyKind::BigBoss && control.attack == 7;
            if let Some((x, _)) = focus {
                mob.dir = if mob.x < x { 1 } else { -1 };
            }
            let (sequence, hit_at, ranged, rush, effect, shock) =
                match (control.kind, control.attack) {
                    (LegacyKind::BigBoss, 0) => (BIG_SHOT, 8, true, false, 0, false),
                    (LegacyKind::BigBoss, 1) => (
                        if control.half_body {
                            HALF_RUSH
                        } else {
                            BIG_RUSH
                        },
                        18,
                        false,
                        true,
                        102,
                        false,
                    ),
                    (LegacyKind::BigBoss, 2) => (
                        if control.half_body {
                            HALF_STOMP
                        } else {
                            BIG_STOMP
                        },
                        13,
                        false,
                        false,
                        0,
                        true,
                    ),
                    (LegacyKind::BigBoss, 7) => (BIG_SHOT, usize::MAX, false, false, 0, false),
                    (LegacyKind::BigBoss2, 0) => (SECOND_RUSH, 8, false, true, 102, false),
                    (LegacyKind::BigBoss2, 1) => (SECOND_SHOT, 8, true, false, 0, false),
                    (LegacyKind::BigBoss2, 2) => (SECOND_FLY, 12, false, true, 102, false),
                    (LegacyKind::Octopus, 3) => (OCTOPUS_RUSH, 8, false, true, 102, false),
                    (LegacyKind::Octopus, 4) => (OCTOPUS_HIT, 8, false, false, 102, false),
                    _ => (control.stand(), usize::MAX, false, false, 0, false),
                };
            if channel {
                mob.tick = mob.tick.min(8);
                if ticks % 4 == 0 {
                    events.effects.push(ActiveServerEffect::new_at_pos(
                        70,
                        mob.x + 15 * i16::from(mob.dir),
                        mob.y - 40,
                        1,
                        0,
                    ));
                }
            } else if focus.is_none() || mob.tick == sequence.len() - 1 {
                mob.status = 2;
            }
            frame(mob, sequence);
            if rush {
                if let Some((x, y)) = focus {
                    quarter(&mut mob.x, x);
                    if control.kind != LegacyKind::BigBoss2 || control.attack != 2 {
                        quarter(&mut mob.y, y);
                    }
                    if control.kind != LegacyKind::BigBoss {
                        control.target_x = mob.x;
                    }
                    if control.kind == LegacyKind::BigBoss2 && control.attack == 2 {
                        control.target_y = mob.y;
                    }
                }
            }
            if mob.tick == hit_at {
                for &(id, damage) in &control.targets {
                    if let Some(&(x, y)) = positions.get(&id) {
                        if ranged {
                            events.darts.push(ActiveDart::new_monster_dart(
                                mob.x + 45 * i16::from(mob.dir),
                                mob.y
                                    - if control.kind == LegacyKind::BigBoss {
                                        30
                                    } else {
                                        25
                                    },
                                24,
                                x,
                                y,
                                Some(id),
                                damage,
                                0,
                                dart_speed,
                            ));
                        } else {
                            events.hits.push((id, damage, effect));
                        }
                    }
                }
                if shock {
                    control.shock_ticks = 1;
                    events.shake = true;
                }
            }
        }
        4 => {
            if control.fly_phase == 1 {
                control.velocity += 1;
                mob.y = mob.y.saturating_sub(control.velocity);
                frame(
                    mob,
                    if control.kind == LegacyKind::BigBoss {
                        BIG_FLY
                    } else {
                        SECOND_FLY
                    },
                );
                if mob.y <= -500 {
                    control.fly_phase = 2;
                    control.velocity = 0;
                }
            }
            if control.fly_phase == 2 {
                mob.x = control.target_x;
                control.velocity += 2;
                mob.y = mob.y.saturating_add(control.velocity);
                frame(
                    mob,
                    if control.kind == LegacyKind::BigBoss {
                        BIG_STOMP
                    } else {
                        SECOND_LAND
                    },
                );
                if mob.y > mob.y_first {
                    mob.y = mob.y_first;
                    control.fly_phase = 0;
                    control.velocity = 0;
                    mob.status = 2;
                    control.shock_ticks = 1;
                    events.shake = true;
                }
            }
        }
        5 if control.kind == LegacyKind::Octopus => {
            frame(mob, OCTOPUS_WALK);
            mob.x += if mob.x < control.target_x { 2 } else { -2 };
            mob.y = control.target_y;
            mob.dir = if mob.x < control.target_x { 1 } else { -1 };
            if (i32::from(mob.x) - i32::from(control.target_x)).abs() <= 1 {
                mob.x = control.target_x;
                mob.status = 2;
            }
        }
        6 => {
            mob.p1 += 1;
            mob.y = mob.y.saturating_add(mob.p1);
            if mob.y >= mob.y_first {
                mob.y = mob.y_first;
                mob.p1 = 0;
                mob.status = 5;
            }
        }
        _ => {}
    }
    if control.shock_ticks > 0 {
        for direction in [-1, 1] {
            let mut effect = WorldEffect::new(
                if control.attack == 2 { 19 } else { 22 },
                mob.x
                    .saturating_add(i16::from(control.shock_ticks) * 50 * direction),
                mob.y + 25,
                1,
            );
            effect.layer = Some(2);
            effect.actor_space = false;
            events.world.push(effect);
        }
        control.shock_ticks += 1;
        if control.shock_ticks > 50 {
            control.shock_ticks = 0;
        }
    }
    mob.legacy_boss = Some(control);
}

impl AssetStore {
    pub fn legacy_boss_sprite(&mut self, resource: i16) -> Option<&mut MobSprite> {
        if self.missing_legacy_bosses.contains(&resource) {
            return None;
        }
        if !self.legacy_boss_sprites.contains_key(&resource) {
            let relative = format!("effectdata/{resource}");
            let files = self
                .resource_dir
                .clone()
                .or_else(|| {
                    self.unity_resources_dir
                        .as_ref()
                        .map(|root| root.join(format!("res/x{}", self.zoom_level)))
                })
                .and_then(|root| {
                    Some((
                        fs::read(root.join(format!("{relative}/data.bytes")))
                            .or_else(|_| fs::read(root.join(format!("{relative}/data"))))
                            .ok()?,
                        fs::read(root.join(format!("{relative}/img.png"))).ok()?,
                    ))
                })
                .or_else(|| {
                    let name = format!("res/x{}/{relative}", self.zoom_level);
                    Some((
                        crate::bootstrap_assets::get(&format!("{name}/data.bytes"))?.to_vec(),
                        crate::bootstrap_assets::get(&format!("{name}/img.png"))?.to_vec(),
                    ))
                });
            let Some((data, image)) = files else {
                self.missing_legacy_bosses.insert(resource);
                return None;
            };
            let Ok(sprite) = MobSprite::from_resource(&data, image, self.zoom_level) else {
                self.missing_legacy_bosses.insert(resource);
                return None;
            };
            self.legacy_boss_sprites.insert(resource, sprite);
        }
        self.legacy_boss_sprites.get_mut(&resource)
    }
}

#[cfg(test)]
#[path = "legacy_boss_tests.rs"]
mod tests;
