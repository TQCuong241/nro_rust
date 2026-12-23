use crate::{
    combat::{
        ActiveArrow, ActiveDart, ActiveServerEffect, AttackEvent, AttackState, FlyText,
        FlyTextColor, resolve_skill_combo,
    },
    network::NetworkSession,
    protocol::{build_attack_mob, build_attack_player},
    state::GameState,
};

#[derive(Clone, Copy, Debug)]
pub struct PendingHit {
    pub damage: i64,
    pub critical: bool,
    pub fatal: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct DeathFlight {
    pub x: i16,
    pub y: i16,
    pub tick: u16,
}

impl DeathFlight {
    pub fn retarget(flight: &mut Option<Self>, current: (i16, i16), x: i16, y: i16) {
        if let Some(flight) = flight {
            flight.x = x;
            flight.y = y;
        } else if current != (x, y) {
            *flight = Some(Self { x, y, tick: 7 });
        }
    }

    pub fn update(&mut self, x: &mut i16, y: &mut i16) -> bool {
        self.tick = self.tick.saturating_add(1);
        *x += ((i32::from(self.x) - i32::from(*x)) / 4) as i16;
        *y += if self.tick > 7 {
            ((i32::from(self.y) - i32::from(*y)) / 4) as i16
        } else {
            self.tick as i16 - 10
        };
        if (i32::from(self.x) - i32::from(*x)).abs() < 4
            && (i32::from(self.y) - i32::from(*y)).abs() < 10
        {
            *x = self.x;
            *y = self.y;
            true
        } else {
            false
        }
    }
}

pub fn start_death(state: &mut GameState, id: i32, x: i16, y: i16) {
    let flight = DeathFlight { x, y, tick: 0 };
    if id == state.player.id {
        if state.player.dead {
            DeathFlight::retarget(
                &mut state.player.death_flight,
                (state.player.x, state.player.y),
                x,
                y,
            );
            return;
        }
        state.player.hp = 0;
        state.player.dead = true;
        state.player.death_flight = Some(flight);
        state.player.attack_state = None;
        state.player.pending_hit = None;
        state.player.status_effects = Default::default();
        state.player.visuals.clear_actions();
        state.player.is_injure = 0;
        state.player.pk_type = 0;
        state.player.motion.clear_pending_inputs();
        state.player.motion.move_point = None;
        state.player.motion.frame = 23;
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        if player.dead {
            DeathFlight::retarget(&mut player.death_flight, (player.x, player.y), x, y);
            return;
        }
        player.hp = 0;
        player.dead = true;
        player.death_flight = Some(flight);
        player.attack_state = None;
        player.pending_hit = None;
        player.status_effects = Default::default();
        player.visuals.clear_actions();
        player.is_injure = 0;
        player.pk_type = 0;
        player.movement = Default::default();
        player.status_me = 5;
        player.cf = 23;
    }
    state.darts.retain(|dart| dart.owner_id != Some(id));
    state.arrows.retain(|arrow| arrow.owner_id != Some(id));
}

pub fn apply_pending_hit(state: &mut GameState, id: i32, hit: PendingHit) {
    injure_character(state, id, hit.damage, 0, hit.critical);
    if hit.fatal {
        let position = if id == state.player.id {
            Some((state.player.x, state.player.y))
        } else {
            state
                .remote_players
                .get(&id)
                .map(|player| (player.x, player.y))
        };
        if let Some((x, y)) = position {
            start_death(state, id, x, y);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GroundParticle {
    pub x: i16,
    pub y: i16,
    pub dir: i8,
    pub frame: u8,
}

#[derive(Clone, Copy)]
pub struct CombatTarget {
    pub x: i16,
    pub y: i16,
    pub width: i16,
    pub height: i16,
}

pub fn target(state: &GameState, mob: Option<u8>, character: Option<i32>) -> Option<CombatTarget> {
    if let Some(index) = mob {
        let mob = state
            .map
            .mobs
            .iter()
            .find(|mob| mob.index == index && mob.status != 0)?;
        let visual = state.mob_visuals.get(&mob.template_id);
        Some(CombatTarget {
            x: mob.x,
            y: mob.y,
            width: visual.map_or(24, |data| data.width),
            height: visual.map_or(24, |data| data.height),
        })
    } else {
        let id = character?;
        let (x, y, dead) = if id == state.player.id {
            (state.player.x, state.player.y, state.player.dead)
        } else {
            let player = state.remote_players.get(&id)?;
            (player.x, player.y, player.dead)
        };
        (!dead).then_some(CombatTarget {
            x,
            y,
            width: 22,
            height: 32,
        })
    }
}

fn resolve_target(
    state: &GameState,
    mob: Option<u8>,
    character: Option<i32>,
    summon: Option<i32>,
) -> Option<CombatTarget> {
    if let Some(id) = summon {
        let mob = &state.summoned_mobs.get(&id)?.mob;
        let visual = state.mob_visuals.get(&mob.template_id);
        return (mob.status != 0).then_some(CombatTarget {
            x: mob.x,
            y: mob.y,
            width: visual.map_or(24, |data| data.width),
            height: visual.map_or(24, |data| data.height),
        });
    }
    target(state, mob, character)
}

pub fn begin_attack(
    state: &mut GameState,
    actor: i32,
    skill_id: i16,
    mobs: Vec<u8>,
    chars: Vec<i32>,
) {
    begin_attack_with_summon(state, actor, skill_id, mobs, chars, None);
}

pub fn begin_attack_summon(state: &mut GameState, actor: i32, skill: i16, summon: i32) {
    begin_attack_with_summon(state, actor, skill, vec![], vec![], Some(summon));
}

fn begin_attack_with_summon(
    state: &mut GameState,
    actor: i32,
    skill_id: i16,
    mobs: Vec<u8>,
    chars: Vec<i32>,
    summon: Option<i32>,
) {
    for &mob_idx in &mobs {
        state.mob_last_attackers.insert(mob_idx, actor);
    }
    let mob = mobs.first().copied();
    let character = chars.first().copied();
    let target = resolve_target(state, mob, character, summon);
    let (mut x, mut y) = if actor == state.player.id {
        (state.player.x, state.player.y)
    } else if let Some(player) = state.remote_players.get(&actor) {
        (player.x, player.y)
    } else {
        return;
    };
    let monkey = if actor == state.player.id {
        state.player.visuals.monkey
    } else {
        state.remote_players[&actor].visuals.monkey
    };
    let paint_id = match skill_id {
        35..=41 if monkey == 1 => 106,
        28..=34 if monkey == 1 => 105,
        128..=134 => skill_id - 65,
        107..=113 => skill_id - 44,
        _ => skill_id,
    };
    if (128..=134).contains(&skill_id) {
        if let Some(target) = target {
            x = target.x;
            y = target.y;
            state
                .server_effects
                .push(ActiveServerEffect::new_at_pos(60, x, y, 1, 0));
        }
    }
    if (107..=113).contains(&skill_id) {
        state
            .world_effects
            .push(crate::world_effects::WorldEffect::new(23, x, y + 16, 2));
        if actor == state.player.id
            && GameState::equipment_has_lien_hoan_set(&state.player.equipment)
        {
            let dir = if let Some(target) = target {
                if target.x >= x { 1 } else { -1 }
            } else {
                state.player.dir
            };
            let (tx, ty) = target.map_or_else(
                || (x.saturating_add(i16::from(dir) * 115), y),
                |t| (t.x, t.y),
            );
            state.spawn_hoa_long_lien_hoan(actor, x, y, tx, ty, dir);
        }
    }
    state.combat_seed = state
        .combat_seed
        .wrapping_mul(1664525)
        .wrapping_add(1013904223);
    let mut attack = AttackState::new(
        paint_id,
        u8::from(state.map.tile_type_at_pixel(i32::from(x), i32::from(y)) & 2 == 0),
        mob,
        character,
    );
    attack.animation_paint_id = resolve_skill_combo(paint_id, state.combat_seed);
    attack.target_summon_id = summon;
    attack.other_mobs = mobs.into_iter().skip(1).collect();
    attack.other_chars = chars.into_iter().skip(1).collect();
    if actor == state.player.id {
        state.player.x = x;
        state.player.y = y;
        state.player.motion.move_point = None;
        state.player.motion.vy = 0;
        if let Some(target) = target {
            state.player.dir = if target.x > x { 1 } else { -1 };
        }
        state.player.attack_state = Some(attack);
    } else if let Some(player) = state.remote_players.get_mut(&actor) {
        player.x = x;
        player.y = y;
        player.movement.vy = 0;
        if let Some(target) = target {
            player.dir = if target.x > x { 1 } else { -1 };
        }
        player.attack_state = Some(attack);
    }
}

pub fn begin_visual_skill(state: &mut GameState, actor: i32, skill_id: i16) {
    let (x, y) = if actor == state.player.id {
        (state.player.x, state.player.y)
    } else if let Some(player) = state.remote_players.get(&actor) {
        (player.x, player.y)
    } else {
        return;
    };
    let mut attack = AttackState::new(
        skill_id,
        u8::from(state.map.tile_type_at_pixel(i32::from(x), i32::from(y)) & 2 == 0),
        None,
        None,
    );
    attack.visual_only = true;
    if actor == state.player.id {
        state.player.attack_state = Some(attack);
    } else if let Some(player) = state.remote_players.get_mut(&actor) {
        player.attack_state = Some(attack);
    }
}

pub fn injure_character(
    state: &mut GameState,
    id: i32,
    damage: i64,
    damage_mp: i64,
    critical: bool,
) {
    let (x, y) = if id == state.player.id {
        state.player.hp = state
            .player
            .hp
            .saturating_sub(damage)
            .clamp(0, state.player.max_hp.max(0));
        state.player.mp = state
            .player
            .mp
            .saturating_sub(damage_mp)
            .clamp(0, state.player.max_mp.max(0));
        if damage > 0 {
            state.player.is_injure = 6;
        }
        (state.player.x, state.player.y)
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.hp = player
            .hp
            .saturating_sub(damage)
            .clamp(0, player.max_hp.max(0));
        if damage > 0 {
            player.is_injure = 6;
            player.hit_flash_ticks = 4;
        }
        (player.x, player.y)
    } else {
        return;
    };
    let (text, color, lift) = if damage <= 0 {
        ("Hụt".to_owned(), FlyTextColor::Miss, 32)
    } else if critical {
        (
            format!("-{}", crate::state::format_number_vi(damage)),
            FlyTextColor::Fatal,
            52,
        )
    } else {
        (
            format!("-{}", crate::state::format_number_vi(damage)),
            FlyTextColor::Red,
            42,
        )
    };
    state.add_fly_text(FlyText::new(text, x, y - lift, color));
    if damage > 0 {
        state.spawn_attack_impact(x, y - 24, critical);
    }
    state
        .server_effects
        .push(ActiveServerEffect::new_on_char(80, id, x, y, 1));
}

fn strike(
    state: &mut GameState,
    net: &mut NetworkSession,
    actor: i32,
    mob: Option<u8>,
    character: Option<i32>,
    summon: Option<i32>,
    effect_id: i16,
    send: bool,
    apply_damage: bool,
) {
    if let Some(id) = summon {
        let Some(target) = resolve_target(state, None, None, Some(id)) else {
            return;
        };
        crate::summoned_mobs::injure_summon(state, id);
        let mut effect = ActiveServerEffect::new_at_pos(effect_id, target.x, target.y, 1, 0);
        effect.bottom_centered = true;
        state.server_effects.push(effect);
        return;
    }
    if actor == state.player.id && send {
        if let Some(index) = mob {
            net.send(build_attack_mob(index as i8));
        } else if let Some(id) = character {
            net.send(build_attack_player(id));
        }
    }
    let Some(target) = target(state, mob, character) else {
        return;
    };
    let dir = if actor == state.player.id {
        state.player.dir
    } else {
        state
            .remote_players
            .get(&actor)
            .map_or(1, |player| player.dir)
    };
    let mut effect = if let Some(index) = mob {
        if let Some(entity) = state
            .map
            .mobs
            .iter_mut()
            .find(|entity| entity.index == index)
        {
            let mob_type = state
                .mob_templates
                .iter()
                .find(|template| template.id == entity.template_id)
                .map_or(1, |template| template.mob_type);
            entity.set_injure(dir, if mob_type == 0 { 0 } else { 30 });
        }
        ActiveServerEffect::new_on_mob(effect_id, index, target.x, target.y, 1)
    } else {
        let id = character.unwrap();
        let pending = if !apply_damage {
            None
        } else if id == state.player.id {
            state.player.pending_hit.take()
        } else {
            state
                .remote_players
                .get_mut(&id)
                .and_then(|player| player.pending_hit.take())
        };
        if let Some(hit) = pending {
            apply_pending_hit(state, id, hit);
        } else if id == state.player.id {
            state.player.is_injure = 6;
        } else if let Some(player) = state.remote_players.get_mut(&id) {
            player.is_injure = 6;
        }
        ActiveServerEffect::new_on_char(effect_id, id, target.x, target.y, 1)
    };
    effect.bottom_centered = true;
    state.server_effects.push(effect);
    if let Some(slot) = state.splashes.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(GroundParticle {
            x: target.x,
            y: target.y - target.height / 2,
            dir,
            frame: 0,
        });
    }
}

fn tick_attack(
    state: &mut GameState,
    net: &mut NetworkSession,
    actor: i32,
    mut attack: AttackState,
) -> Option<AttackState> {
    if attack.finished {
        return None;
    }
    let target = resolve_target(
        state,
        attack.target_mob_idx,
        attack.target_char_id,
        attack.target_summon_id,
    )
    .or_else(|| {
        attack.visual_only.then_some(CombatTarget {
            x: 0,
            y: 0,
            width: 22,
            height: 32,
        })
    })?;
    let Some(skill) = state.get_skill(attack.animation_paint_id).cloned() else {
        if actor == state.player.id && !attack.visual_only && !attack.attack_sent {
            if let Some(index) = attack.target_mob_idx {
                net.send(build_attack_mob(index as i8));
            } else if let Some(id) = attack.target_char_id {
                net.send(build_attack_player(id));
            }
        }
        return None;
    };
    let (x, y, dir) = if actor == state.player.id {
        (state.player.x, state.player.y, state.player.dir)
    } else {
        let player = state.remote_players.get(&actor)?;
        (player.x, player.y, player.dir)
    };
    attack.update_overlays(&skill, &state.effects_info);
    let event = attack.advance(&skill);
    match event.filter(|_| !attack.visual_only) {
        Some(AttackEvent::SpawnDart {
            dart_type,
            adx,
            ady,
        }) => {
            if let Some(info) = state.get_dart_info(dart_type) {
                let dx = (i32::from(target.x) - i32::from(x)).abs();
                let dy = (i32::from(target.y) - i32::from(y)).abs();
                let y_offset = if dx > 4 * dy {
                    0
                } else if target.y >= y {
                    3
                } else {
                    -3
                };
                let mut dart = ActiveDart::new_player_dart(
                    x + (adx - 10) * i16::from(dir),
                    y + ady + y_offset,
                    dir,
                    dart_type,
                    target.x,
                    target.y,
                    attack.target_char_id,
                    attack.target_mob_idx,
                    i32::from(info.va),
                );
                dart.owner_id = Some(actor);
                dart.target_summon_id = attack.target_summon_id;
                dart.impact_effect_id = skill.effect_happen_on_mob;
                dart.target_height = target.height;
                state
                    .darts
                    .retain(|dart| dart.is_monster || dart.owner_id != Some(actor));
                state.darts.push(dart);
            }
        }
        Some(AttackEvent::SpawnArrow {
            arrow_type,
            adx,
            ady,
        }) => {
            if state.get_arrow_paint(arrow_type).is_some() {
                let mut arrow = ActiveArrow::new(
                    arrow_type,
                    x + adx,
                    y + ady,
                    target.x,
                    target.y - target.height / 4,
                    attack.target_char_id,
                    attack.target_mob_idx,
                );
                arrow.owner_id = Some(actor);
                arrow.target_summon_id = attack.target_summon_id;
                arrow.impact_effect_id = skill.effect_happen_on_mob;
                arrow.target_width = target.width;
                arrow.target_height = target.height;
                state.arrows.retain(|arrow| arrow.owner_id != Some(actor));
                state.arrows.push(arrow);
            }
        }
        _ => {}
    }
    if attack.finished && !attack.visual_only {
        let has_projectile = state
            .darts
            .iter()
            .any(|dart| !dart.is_monster && dart.owner_id == Some(actor))
            || state
                .arrows
                .iter()
                .any(|arrow| arrow.owner_id == Some(actor));
        if !attack.attack_sent
            && (!has_projectile || attack.target_mob_idx.is_some() || actor != state.player.id)
        {
            strike(
                state,
                net,
                actor,
                attack.target_mob_idx,
                attack.target_char_id,
                attack.target_summon_id,
                skill.effect_happen_on_mob,
                true,
                !has_projectile,
            );
            attack.attack_sent = true;
            for index in &attack.other_mobs {
                strike(
                    state,
                    net,
                    actor,
                    Some(*index),
                    None,
                    None,
                    skill.effect_happen_on_mob,
                    false,
                    true,
                );
            }
            for id in &attack.other_chars {
                strike(
                    state,
                    net,
                    actor,
                    None,
                    Some(*id),
                    None,
                    skill.effect_happen_on_mob,
                    false,
                    true,
                );
            }
            for dart in &mut state.darts {
                if !dart.is_monster && dart.owner_id == Some(actor) {
                    dart.attack_sent = true;
                }
            }
            for arrow in &mut state.arrows {
                if arrow.owner_id == Some(actor) {
                    arrow.attack_sent = true;
                }
            }
        }
    }
    if actor != state.player.id && !attack.visual_only {
        if let Some(player) = state.remote_players.get_mut(&actor) {
            if (i32::from(target.x) - i32::from(player.x)).abs() < 10 {
                player.x += if target.x > player.x { -10 } else { 10 };
            }
            player.dir = if target.x > player.x { 1 } else { -1 };
        }
    }
    Some(attack)
}

fn finish_attack(state: &mut GameState, actor: i32) {
    if actor == state.player.id {
        state.player.attack_state = None;
        if state
            .map
            .tile_type_at_pixel(i32::from(state.player.x), i32::from(state.player.y))
            & 2
            == 0
        {
            state.player.motion.fall_delay = 5;
        }
    } else if let Some(player) = state.remote_players.get_mut(&actor) {
        let grounded = state
            .map
            .tile_type_at_pixel(i32::from(player.x), i32::from(player.y))
            & 2
            != 0;
        player.attack_state = None;
        player.status_me = if grounded { 1 } else { 6 };
        player.movement.idle_ticks = 0;
        if !grounded {
            player.movement.fall_delay = 5;
        }
    }
}

pub fn tick(state: &mut GameState, net: &mut NetworkSession) {
    tick_effects(state);
    crate::special_skills::tick(state, net);
    crate::character_visuals::tick(state);
    crate::mounts::tick(state);
    crate::status_effects::tick(state);
    if !state.player.status_effects.frozen() && !state.player.status_effects.stone {
        if let Some(attack) = state.player.attack_state.take() {
            if !state.player.dead {
                state.player.attack_state = tick_attack(state, net, state.player.id, attack);
                if state.player.attack_state.is_none() {
                    finish_attack(state, state.player.id);
                }
            }
        }
    }
    if state
        .remote_players
        .values()
        .any(|player| player.attack_state.is_some())
    {
        let mut actors: Vec<_> = state
            .remote_players
            .iter()
            .filter_map(|(&id, player)| player.attack_state.is_some().then_some(id))
            .collect();
        actors.sort_unstable();
        for actor in actors {
            if state
                .remote_players
                .get(&actor)
                .is_some_and(|player| player.status_effects.frozen() || player.status_effects.stone)
            {
                continue;
            }
            let attack = state
                .remote_players
                .get_mut(&actor)
                .and_then(|player| player.attack_state.take());
            if let Some(attack) = attack {
                let attack = tick_attack(state, net, actor, attack);
                if let Some(player) = state.remote_players.get_mut(&actor) {
                    player.attack_state = attack;
                }
                if state
                    .remote_players
                    .get(&actor)
                    .is_some_and(|player| player.attack_state.is_none())
                {
                    finish_attack(state, actor);
                }
            }
        }
    }
    tick_projectiles(state, net);
    state.player.is_injure = state.player.is_injure.saturating_sub(1);
    for player in state.remote_players.values_mut() {
        player.is_injure = player.is_injure.saturating_sub(1);
    }
}

pub fn tick_projectiles(state: &mut GameState, net: &mut NetworkSession) {
    for mut dart in std::mem::take(&mut state.darts) {
        if !dart.is_monster
            && dart
                .owner_id
                .is_some_and(|id| target(state, None, Some(id)).is_none())
        {
            continue;
        }
        if !dart.is_monster
            && dart
                .owner_id
                .is_some_and(|id| crate::status_effects::projectiles_paused(state, id))
        {
            state.darts.push(dart);
            continue;
        }
        let Some(target) = resolve_target(
            state,
            dart.target_mob_idx,
            dart.target_char_id,
            dart.target_summon_id,
        ) else {
            continue;
        };
        dart.target_x = target.x;
        dart.target_y = target.y;
        dart.target_height = target.height;
        if !dart.is_monster {
            let owner_x = dart
                .owner_id
                .and_then(|id| {
                    if id == state.player.id {
                        Some(state.player.x)
                    } else {
                        state.remote_players.get(&id).map(|player| player.x)
                    }
                })
                .unwrap_or(dart.x);
            dart.horizontal_offset = if owner_x <= target.x { -10 } else { 10 };
        } else if state.map.map_id == 0 {
            dart.max_life = 600;
        }
        let Some(info) = state.get_dart_info(dart.dart_type) else {
            continue;
        };
        if dart.update(usize::try_from(info.n_update).unwrap_or(0), info.tail.len()) {
            if dart.is_monster {
                if let Some(id) = dart.target_char_id {
                    if dart.damage_mp != -1 && dart.damage_mp != -100 {
                        injure_character(state, id, dart.damage, dart.damage_mp, false);
                        if let Some((target, hp)) = dart.authoritative_hp {
                            if target == id {
                                crate::summoned_mobs::set_hp(state, id, hp);
                            }
                        } else {
                            crate::summoned_mobs::finish_hit(state, dart.owner_id, id);
                        }
                    }
                    state.server_effects.push(ActiveServerEffect::new_on_char(
                        if dart.damage_mp == -100 { 80 } else { 81 },
                        id,
                        target.x,
                        target.y,
                        1,
                    ));
                }
                if let Some(index) = dart.target_mob_idx {
                    crate::summoned_mobs::injure_mob(state, index);
                }
                if let Some(id) = dart.target_summon_id {
                    crate::summoned_mobs::injure_summon(state, id);
                }
            } else if let Some(owner) = dart.owner_id {
                strike(
                    state,
                    net,
                    owner,
                    dart.target_mob_idx,
                    dart.target_char_id,
                    dart.target_summon_id,
                    dart.impact_effect_id,
                    !dart.attack_sent,
                    true,
                );
                finish_attack(state, owner);
            }
        } else {
            state.darts.push(dart);
        }
    }
    for mut arrow in std::mem::take(&mut state.arrows) {
        if arrow
            .owner_id
            .is_some_and(|id| target(state, None, Some(id)).is_none())
        {
            continue;
        }
        if arrow
            .owner_id
            .is_some_and(|id| crate::status_effects::projectiles_paused(state, id))
        {
            state.arrows.push(arrow);
            continue;
        }
        let Some(target) = resolve_target(
            state,
            arrow.target_mob_idx,
            arrow.target_char_id,
            arrow.target_summon_id,
        ) else {
            continue;
        };
        arrow.ax_to = target.x;
        arrow.ay_to = target.y - target.height / 4;
        arrow.target_width = target.width;
        arrow.target_height = target.height;
        if arrow.update() {
            if let Some(owner) = arrow.owner_id {
                strike(
                    state,
                    net,
                    owner,
                    arrow.target_mob_idx,
                    arrow.target_char_id,
                    arrow.target_summon_id,
                    arrow.impact_effect_id,
                    !arrow.attack_sent,
                    true,
                );
                let attack = if owner == state.player.id {
                    state.player.attack_state.as_mut()
                } else {
                    state
                        .remote_players
                        .get_mut(&owner)
                        .and_then(|player| player.attack_state.as_mut())
                };
                if let Some(attack) = attack {
                    attack.attack_sent = true;
                }
            }
        } else {
            state.arrows.push(arrow);
        }
    }
}

pub(crate) fn tick_effects(state: &mut GameState) {
    state.world_effects.retain(|effect| {
        !effect.attached
            || effect
                .character
                .is_some_and(|id| id == state.player.id || state.remote_players.contains_key(&id))
    });
    for effect in &mut state.world_effects {
        if effect.status_driven {
            if !state.world_effect_orders.contains_key(&effect.id) {
                continue;
            }
            let status = if effect.character == Some(state.player.id) {
                if state.player.dead {
                    14
                } else {
                    match state.player.motion.phase {
                        crate::movement::MotionPhase::Standing => 1,
                        crate::movement::MotionPhase::Running => 2,
                        crate::movement::MotionPhase::Jumping => 3,
                        crate::movement::MotionPhase::Falling => 4,
                        crate::movement::MotionPhase::Flying => 10,
                    }
                }
            } else {
                effect
                    .character
                    .and_then(|id| state.remote_players.get(&id))
                    .map_or(1, |player| player.status_me.max(0) as usize)
            };
            let order = state
                .world_effect_status_orders
                .get(&effect.id)
                .and_then(|rows| rows.get(status).or_else(|| rows.first()))
                .filter(|row| !row.is_empty())
                .map_or(&[0][..], Vec::as_slice);
            effect.update(order);
            continue;
        }
        if let Some(order) = state.world_effect_orders.get(&effect.id) {
            effect.update(order);
        } else {
            effect.expire_if_missing_asset();
        }
    }
    state.world_effects.retain(|effect| !effect.done);
    if state.world_effects.len() > 256 {
        let excess = state.world_effects.len() - 256;
        state.world_effects.drain(0..excess);
    }
    let effects = &state.effects_info;
    for effect in &mut state.server_effects {
        let length = usize::try_from(effect.eff_id - 1)
            .ok()
            .and_then(|index| effects.get(index))
            .map_or(0, |paint| paint.arr_ef_info.len());
        effect.update(length);
    }
    state.server_effects.retain(|effect| !effect.done);
    if state.server_effects.len() > 256 {
        let excess = state.server_effects.len() - 256;
        state.server_effects.drain(0..excess);
    }
    for text in &mut state.fly_texts {
        text.update();
    }
    state.fly_texts.retain(|text| !text.done);
    for impact in &mut state.attack_impacts {
        impact.update();
    }
    state.attack_impacts.retain(|impact| !impact.done());
    for fx in &mut state.hoa_long_effects {
        fx.update();
    }
    state.hoa_long_effects.retain(|fx| !fx.done());
    let local_id = state.player.id;
    let local_can_gain_soul = state
        .local_van_hon_phien_souls()
        .is_none_or(|souls| souls < crate::state::VAN_HON_PHIEN_MAX_SOULS);
    let mut arrived_primary: Vec<(i32, f32, f32, u32)> = Vec::new();
    for i in 0..state.soul_wisps.len() {
        let target_id = state.soul_wisps[i].target_player_id;
        if let Some((tx, ty)) = state.van_hon_phien_flag_anchor(target_id) {
            state.soul_wisps[i].fallback_x = tx;
            state.soul_wisps[i].fallback_y = ty;
        }
        if state.soul_wisps[i].update() && state.soul_wisps[i].is_primary {
            let wisp = state.soul_wisps[i];
            arrived_primary.push((wisp.target_player_id, wisp.fallback_x, wisp.fallback_y, wisp.seed));
        }
    }
    state.soul_wisps.retain(|wisp| !wisp.done());
    for (target_id, fx, fy, seed) in arrived_primary {
        if state.soul_bursts.len() >= 24 {
            state.soul_bursts.remove(0);
        }
        state
            .soul_bursts
            .push(crate::combat::SoulAbsorbBurst::new(target_id, fx, fy, seed));
        if target_id == local_id && local_can_gain_soul {
            state.add_fly_text(crate::combat::FlyText::new(
                "+1 Hồn".to_owned(),
                fx.round() as i16,
                (fy - 14.0).round() as i16,
                crate::combat::FlyTextColor::Soul,
            ));
        }
    }
    for i in 0..state.soul_bursts.len() {
        let target_id = state.soul_bursts[i].target_player_id;
        if let Some((tx, ty)) = state.van_hon_phien_flag_anchor(target_id) {
            state.soul_bursts[i].fallback_x = tx;
            state.soul_bursts[i].fallback_y = ty;
        }
        state.soul_bursts[i].update();
    }
    state.soul_bursts.retain(|burst| !burst.done());
    for mob in &mut state.map.mobs {
        mob.hit_flash_ticks = mob.hit_flash_ticks.saturating_sub(1);
    }
    for player in state.remote_players.values_mut() {
        player.hit_flash_ticks = player.hit_flash_ticks.saturating_sub(1);
    }
    for (index, particle) in state.dust.iter_mut().enumerate() {
        if let Some(dust) = particle {
            dust.frame += 1;
            dust.x += if index == 0 { -1 } else { 1 };
            dust.y -= 1;
            if dust.frame >= 5 {
                *particle = None;
            }
        }
    }
    for particle in &mut state.splashes {
        if let Some(splash) = particle {
            splash.frame += 1;
            splash.x += i16::from(splash.dir) * 4;
            splash.y -= 1;
            if splash.frame >= 6 {
                *particle = None;
            }
        }
    }
}

pub fn start_dust(state: &mut GameState, dir: i8, x: i16, y: i16) {
    let index = usize::from(dir != 1);
    if state.dust[index].is_none() {
        state.dust[index] = Some(GroundParticle {
            x,
            y,
            dir,
            frame: 0,
        });
    }
}

#[cfg(test)]
#[path = "combat_runtime_tests.rs"]
mod tests;
