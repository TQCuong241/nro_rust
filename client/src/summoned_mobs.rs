use crate::{
    combat::{FlyText, FlyTextColor},
    special_skills::actor,
    state::{GameState, MobEntity},
    world_effects::WorldEffect,
};
use nro_protocol::{Message, MessageReader, ProtocolError};

#[derive(Clone, Debug)]
pub struct SummonedMob {
    pub mob: MobEntity,
    pub birth_ticks: u8,
    pub pending_hp: Option<(i32, i64)>,
}

fn read_stats<const N: usize>(reader: &mut MessageReader<'_>) -> Result<[i64; N], ProtocolError> {
    let bytes = reader.remaining();
    let mut stats = [0; N];
    for stat in &mut stats {
        *stat = if bytes == N * 8 {
            reader.read_i64()?
        } else if bytes == N * 4 {
            i64::from(reader.read_i32()?)
        } else {
            return Err(ProtocolError::InvalidFrame("invalid summon stat length"));
        };
    }
    Ok(stats)
}

pub fn follow(state: &GameState, id: i32, summon: &mut SummonedMob) {
    summon.birth_ticks = summon.birth_ticks.saturating_sub(1);
    if summon.birth_ticks > 0 || summon.mob.status == 1 {
        return;
    }
    if let Some(owner) = actor(state, id) {
        summon.mob.x_first = owner.x - 30 * i16::from(owner.dir);
        summon.mob.y_first = owner.y - 60;
        summon.mob.x += ((i32::from(summon.mob.x_first) - i32::from(summon.mob.x)) / 4) as i16;
        summon.mob.y += ((i32::from(summon.mob.y_first) - i32::from(summon.mob.y)) / 4) as i16;
        summon.mob.dir = owner.dir;
    }
}

fn attack_mob(state: &mut GameState, owner: i32, id: i32) {
    let target = state
        .map
        .mobs
        .iter()
        .find(|mob| i32::from(mob.index) == id)
        .map(|mob| (mob.x, mob.y, Some(mob.index), None))
        .or_else(|| {
            state
                .summoned_mobs
                .get(&id)
                .map(|summon| (summon.mob.x, summon.mob.y, None, Some(id)))
        });
    let Some((x, y, index, summoned)) = target else {
        return;
    };
    let Some(summon) = state.summoned_mobs.get_mut(&owner) else {
        return;
    };
    let visual = state.mob_visuals.get(&summon.mob.template_id);
    summon.mob.set_attack(
        -100,
        x,
        y,
        visual.map_or(24, |data| data.width),
        visual.map_or(24, |data| data.height),
        0,
        0,
    );
    summon.mob.target_char_id = None;
    summon.mob.target_mob_index = index;
    summon.mob.target_summon_id = summoned;
}

pub(crate) fn set_hp(state: &mut GameState, id: i32, hp: i64) {
    let position = if id == state.player.id {
        state.player.hp = hp.max(0);
        Some((state.player.x, state.player.y))
    } else {
        state.remote_players.get_mut(&id).map(|player| {
            player.hp = hp.max(0);
            (player.x, player.y)
        })
    };
    if hp <= 0 {
        if let Some((x, y)) = position {
            crate::combat_runtime::start_death(state, id, x, y);
        }
    }
}

pub fn finish_hit(state: &mut GameState, owner: Option<i32>, target: i32) {
    if let Some((id, hp)) = owner
        .and_then(|owner| state.summoned_mobs.get_mut(&owner))
        .and_then(|summon| {
            if summon.pending_hp.is_some_and(|(id, _)| id == target) {
                summon.pending_hp.take()
            } else {
                None
            }
        })
    {
        set_hp(state, id, hp);
    }
}

pub fn injure_mob(state: &mut GameState, index: u8) {
    if let Some(mob) = state.map.mobs.iter_mut().find(|mob| mob.index == index) {
        let range = state
            .mob_templates
            .iter()
            .find(|template| template.id == mob.template_id)
            .map_or(40, |template| i16::from(template.range_move));
        mob.set_injure(0, range);
    }
}

pub fn injure_summon(state: &mut GameState, id: i32) {
    if let Some(summon) = state.summoned_mobs.get_mut(&id) {
        let range = state
            .mob_templates
            .iter()
            .find(|template| template.id == summon.mob.template_id)
            .map_or(40, |template| i16::from(template.range_move));
        summon.mob.set_injure(0, range);
    }
}

fn damage_mob(state: &mut GameState, id: i32, hp: i64, damage: i64) {
    let mob = state
        .map
        .mobs
        .iter_mut()
        .find(|mob| i32::from(mob.index) == id)
        .or_else(|| {
            state
                .summoned_mobs
                .get_mut(&id)
                .map(|summon| &mut summon.mob)
        });
    let Some(mob) = mob else {
        return;
    };
    mob.hp = hp.max(0);
    if damage == 0 {
        mob.x = mob.x_first;
        mob.y = mob.y_first;
    }
    let height = state
        .mob_visuals
        .get(&mob.template_id)
        .map_or(24, |data| data.height);
    let mut text = FlyText::new(
        if damage == 0 {
            "Hụt".into()
        } else {
            format!("-{}", crate::state::format_number_vi(damage))
        },
        mob.x,
        mob.y - height,
        if damage == 0 {
            FlyTextColor::Miss
        } else {
            FlyTextColor::Orange
        },
    );
    text.dy = -2;
    state.add_fly_text(text);
}

pub fn handle_packet(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let action = reader.read_u8()?;
    if action == 4 {
        return Ok(());
    }
    let owner = reader.read_i32()?;
    match action {
        0 => {
            let template = u8::try_from(reader.read_i16()?)
                .map_err(|_| ProtocolError::InvalidFrame("summoned template out of range"))?;
            let [hp] = read_stats(&mut reader)?;
            let position = actor(state, owner);
            let (x, y) = position.map_or((-100, -100), |actor| {
                (
                    actor.x
                        + if owner == state.player.id {
                            40 * i16::from(actor.dir)
                        } else {
                            0
                        },
                    actor.y,
                )
            });
            state.summoned_mobs.insert(
                owner,
                SummonedMob {
                    mob: MobEntity {
                        template_id: template,
                        hp,
                        max_hp: hp,
                        x,
                        y,
                        x_first: x,
                        y_first: y,
                        status: 4,
                        level: 1,
                        ..Default::default()
                    },
                    birth_ticks: if owner == state.player.id { 30 } else { 0 },
                    pending_hp: None,
                },
            );
            if owner == state.player.id {
                crate::special_skills::confirm_egg_cast(state);
                state.world_effects.push(WorldEffect::new(18, x, y, 1));
            }
        }
        1 => {
            let index = reader.read_u8()?;
            attack_mob(state, owner, i32::from(index));
        }
        2 => {
            let target = reader.read_i32()?;
            let [damage, hp] = read_stats(&mut reader)?;
            let Some(position) = actor(state, target) else {
                return Ok(());
            };
            let Some(summon) = state.summoned_mobs.get_mut(&owner) else {
                return Ok(());
            };
            if summon.mob.is_busy_attack {
                crate::combat_runtime::injure_character(state, target, damage, 0, false);
                set_hp(state, target, hp);
            } else {
                let visual = state.mob_visuals.get(&summon.mob.template_id);
                summon.mob.set_attack(
                    target,
                    position.x,
                    position.y,
                    visual.map_or(24, |data| data.width),
                    visual.map_or(24, |data| data.height),
                    damage,
                    0,
                );
                summon.pending_hp = Some((target, hp));
            }
        }
        3 => {
            let target = reader.read_i32()?;
            let [hp, damage] = read_stats(&mut reader)?;
            attack_mob(state, owner, target);
            damage_mob(state, target, hp, damage);
        }
        5 => {
            let skill = i16::from(reader.read_u8()?);
            let target = reader.read_i32()?;
            let [damage, hp] = read_stats(&mut reader)?;
            if actor(state, owner).is_some() {
                if state
                    .map
                    .mobs
                    .iter()
                    .any(|mob| i32::from(mob.index) == target)
                {
                    let index = target as u8;
                    crate::combat_runtime::begin_attack(state, owner, skill, vec![index], vec![]);
                } else if state.summoned_mobs.contains_key(&target) {
                    crate::combat_runtime::begin_attack_summon(state, owner, skill, target);
                }
                damage_mob(state, target, hp, damage);
            }
        }
        6 => {
            if let Some(summon) = state.summoned_mobs.get_mut(&owner) {
                summon.mob.start_die(0);
            }
        }
        7 => {
            state.summoned_mobs.remove(&owner);
        }
        4 => {}
        _ => return Err(ProtocolError::InvalidFrame("invalid summon action")),
    }
    Ok(())
}

#[cfg(test)]
#[path = "summoned_mobs_tests.rs"]
mod tests;
