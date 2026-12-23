use crate::{
    character_visuals::character_mut,
    combat::ActiveServerEffect,
    movement::MotionPhase,
    network::NetworkSession,
    protocol::{
        build_attack_mob, build_attack_player, build_new_skill, build_select_skill,
        build_skill_not_focus, build_skill_not_focus_with_template,
    },
    state::{GameState, T_LEFT, T_RIGHT, T_TOP},
};
use nro_protocol::{Message, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

const LASER_ACK_TIMEOUT: Duration = Duration::from_secs(4);
const LASER_CHARGE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeMode {
    Flying,
    Standing,
    Monkey,
}

#[derive(Clone, Debug)]
pub struct Charge {
    pub mode: ChargeMode,
    pub skill: i16,
    pub template: i16,
    pub ticks: u16,
    pub started: Instant,
    pub duration: Duration,
    pub spent: bool,
    pub mob: Option<u8>,
    pub character: Option<i32>,
    pub(crate) laser_ready: Option<Instant>,
}

impl Charge {
    fn new(mode: ChargeMode, skill: i16, template: i16) -> Self {
        Self {
            mode,
            skill,
            template,
            ticks: 0,
            started: Instant::now(),
            duration: Duration::from_secs(50),
            spent: false,
            mob: None,
            character: None,
            laser_ready: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NewSkill {
    pub skill: i16,
    pub flying: bool,
    pub pose_type: u8,
    pub paint: i8,
    pub item: i8,
    pub phase: u8,
    pub tick: usize,
    pub until: Instant,
    pub reset_at: Instant,
}

impl NewSkill {
    pub fn poses(&self) -> (&'static [u8], &'static [u8], &'static [u8]) {
        match (self.pose_type, self.flying) {
            (1, false) => (&[20, 20, 20, 20, 20, 20, 19], &[20], &[0]),
            (1, true) => (&[31, 31, 31, 31, 31, 31, 30], &[31], &[12]),
            (2, false) => (&[20], &[13, 13, 13, 14, 14, 14], &[0]),
            (2, true) => (&[31], &[26, 26, 26, 27, 27, 27], &[12]),
            (3, false) => (&[24, 24, 24, 17, 17, 17, 18, 18, 18], &[20], &[0]),
            (3, true) => (&[23, 23, 23, 7, 7, 7, 12, 12, 12, 12], &[31], &[12]),
            (4, false) => (&[17, 17, 17, 18, 18, 18], &[18], &[0]),
            _ => (&[7, 7, 7, 12, 12, 12, 12], &[12], &[12]),
        }
    }

    pub fn frame(&self) -> usize {
        let (start, attack, end) = self.poses();
        let frame = match self.phase {
            0 => start[self.tick.min(start.len() - 1)],
            1 => attack[self.tick % attack.len()],
            _ => end[self.tick.min(end.len() - 1)],
        };
        usize::from(frame)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Actor {
    pub x: i16,
    pub y: i16,
    pub dir: i8,
    pub gender: i8,
    pub dead: bool,
}

pub(crate) fn actor(state: &GameState, id: i32) -> Option<Actor> {
    if id == state.player.id {
        Some(Actor {
            x: state.player.x,
            y: state.player.y,
            dir: state.player.dir,
            gender: state.player.gender,
            dead: state.player.dead,
        })
    } else {
        state.remote_players.get(&id).map(|player| Actor {
            x: player.x,
            y: player.y,
            dir: player.dir,
            gender: player.gender,
            dead: player.dead,
        })
    }
}

pub(crate) fn recoil(state: &mut GameState, id: i32) {
    let Some(owner) = actor(state, id) else {
        return;
    };
    let flag = if owner.dir == 1 { T_RIGHT } else { T_LEFT };
    if state.map.tile_type_at_pixel(
        i32::from(owner.x) - 12 * i32::from(owner.dir),
        i32::from(owner.y),
    ) & flag
        == 0
    {
        if id == state.player.id {
            state.player.x -= i16::from(owner.dir);
        } else if let Some(player) = state.remote_players.get_mut(&id) {
            player.x -= i16::from(owner.dir);
        }
    }
}

fn stop_motion(state: &mut GameState, id: i32) {
    if id == state.player.id {
        state.player.attack_state = None;
        state.player.motion.move_point = None;
        state.player.motion.interact_on_arrival = false;
        state.player.motion.vx = 0;
        state.player.motion.vy = 0;
        state.player.motion.clear_pending_inputs();
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.attack_state = None;
        player.movement = Default::default();
    }
}

fn resume_motion(state: &mut GameState, id: i32) {
    let Some(owner) = actor(state, id) else {
        return;
    };
    let grounded = state
        .map
        .tile_type_at_pixel(i32::from(owner.x), i32::from(owner.y))
        & T_TOP
        != 0;
    if id == state.player.id {
        state.player.motion.phase = if grounded {
            MotionPhase::Standing
        } else {
            MotionPhase::Falling
        };
        state.player.motion.vy = 0;
        state.player.motion.frame = if grounded { 0 } else { 12 };
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.status_me = if grounded { 1 } else { 4 };
        player.movement.vy = 0;
        player.cf = if grounded { 0 } else { 12 };
    }
}

fn pose(state: &mut GameState, id: i32, frame: usize, ascent: bool) {
    if id == state.player.id {
        state.player.motion.frame = frame;
        if ascent {
            state.player.y -= 3;
            state.player.motion.phase = MotionPhase::Jumping;
        }
    } else if let Some(player) = state.remote_players.get_mut(&id) {
        player.cf = frame;
        if ascent {
            player.y -= 3;
            player.status_me = 3;
        }
    }
}

pub fn cancel_recovery(state: &mut GameState, net: &mut NetworkSession) {
    if state.player.visuals.recovering.take().is_some() {
        net.send(build_skill_not_focus(3));
    }
}

fn laser_target_packet(
    state: &GameState,
    mob: Option<u8>,
    character: Option<i32>,
) -> Option<Message> {
    if let Some(index) = mob {
        return state
            .map
            .mobs
            .iter()
            .any(|mob| mob.index == index && mob.hp > 0 && !matches!(mob.status, 0 | 1))
            .then(|| build_attack_mob(index as i8));
    }
    let target = character?;
    state
        .remote_players
        .get(&target)
        .is_some_and(|player| !player.dead)
        .then(|| build_attack_player(target))
}

pub fn try_activate(
    state: &mut GameState,
    net: &mut NetworkSession,
    mob: Option<u8>,
    character: Option<i32>,
) -> bool {
    let slot = state.player.selected_skill;
    let Some(skill) = state.player.skills.get(slot).cloned() else {
        return false;
    };
    if skill.template_id == 11 && mob.is_none() && character.is_none() {
        return false;
    }
    if !matches!(skill.template_id, 6 | 8 | 10..=14 | 19 | 21 | 24..=26) {
        return false;
    }
    if skill.template_id == 8 && state.player.visuals.recovering.is_some() {
        cancel_recovery(state, net);
        return true;
    }
    if skill.template_id == 12 {
        if let Some(last_used) = skill.last_used {
            let remaining =
                Duration::from_millis(skill.cooldown_ms).saturating_sub(last_used.elapsed());
            if !remaining.is_zero() {
                show_egg_cooldown(state, remaining);
                return true;
            }
        }
        if state
            .player
            .visuals
            .pending_egg_cast
            .is_some_and(|sent| sent.elapsed() < Duration::from_secs(2))
        {
            return true;
        }
    }
    if !crate::gameplay::can_start_attack(state) {
        crate::gameplay::notify_if_insufficient_ki(state);
        return true;
    }
    let id = state.player.id;
    cancel_recovery(state, net);
    if !net.send(build_select_skill(skill.template_id)) {
        return true;
    }
    if skill.template_id == 11 {
        if let Some(packet) = laser_target_packet(state, mob, character)
            && net.send(packet)
        {
            if let Some(target) = crate::combat_runtime::target(state, mob, character) {
                state.player.dir = if target.x < state.player.x { -1 } else { 1 };
            }
            let mut charge = Charge::new(ChargeMode::Standing, skill.skill_id, skill.template_id);
            charge.mob = mob;
            charge.character = character;
            stop_motion(state, id);
            state.player.visuals.charge = Some(charge);
        }
        return true;
    }
    if (24..=26).contains(&skill.template_id) {
        let target = crate::combat_runtime::target(state, mob, character);
        let dir = target.map_or(state.player.dir, |target| {
            if target.x < state.player.x { -1 } else { 1 }
        });
        let (x, y) = target.map_or((-1, -1), |target| (target.x, target.y));
        if net.send(build_new_skill(
            skill.template_id as u8,
            state.player.x,
            state.player.y,
            dir,
            x,
            y,
        )) {
            state.player.visuals.pending_skill = Some(Instant::now());
        }
        return true;
    }
    if matches!(skill.template_id, 10 | 14) {
        let mode = if skill.template_id == 10 {
            ChargeMode::Flying
        } else {
            ChargeMode::Standing
        };
        let mut charge = Charge::new(mode, skill.skill_id, skill.template_id);
        charge.mob = mob;
        charge.character = character;
        charge.spent = skill.template_id == 14;
        let request = if skill.template_id == 14 { 7 } else { 4 };
        if net.send(build_skill_not_focus(request)) {
            if charge.spent {
                crate::gameplay::spend_skill(state, slot);
            }
            stop_motion(state, id);
            state.player.visuals.charge = Some(charge);
        }
        return true;
    }
    if skill.template_id == 13 && state.player.visuals.monkey != 0 {
        return true;
    }
    let action = match skill.template_id {
        6 => 0,
        8 => 1,
        12 => 8,
        13 => 6,
        19 => 9,
        21 => 10,
        _ => return false,
    };
    let cast = if matches!(skill.template_id, 12 | 13) {
        build_skill_not_focus_with_template(action, skill.template_id)
    } else {
        build_skill_not_focus(action)
    };
    if !net.send(cast) {
        return true;
    }
    if skill.template_id == 12 {
        state.player.visuals.pending_egg_cast = Some(Instant::now());
        return true;
    }
    if skill.template_id == 13 {
        stop_motion(state, id);
        let mut charge = Charge::new(ChargeMode::Monkey, skill.skill_id, 13);
        charge.duration = Duration::from_secs(5);
        state.player.visuals.charge = Some(charge);
        return true;
    }
    crate::gameplay::spend_skill(state, slot);
    match skill.template_id {
        8 => state.player.visuals.recovering = Some(Instant::now()),
        6 => crate::combat_runtime::begin_visual_skill(state, id, skill.skill_id),
        _ => {}
    }
    true
}

pub(crate) fn confirm_egg_cast(state: &mut GameState) {
    if state.player.visuals.pending_egg_cast.take().is_none() {
        return;
    }
    if let Some(skill) = state
        .player
        .skills
        .iter_mut()
        .find(|skill| skill.template_id == 12)
    {
        skill.last_used = Some(Instant::now());
        let skill_id = skill.skill_id;
        crate::combat_runtime::begin_visual_skill(state, state.player.id, skill_id);
    }
}

fn show_egg_cooldown(state: &mut GameState, remaining: Duration) {
    let seconds = remaining.as_millis().div_ceil(1_000);
    let notice = format!("Đẻ trứng hồi sau {}:{:02}", seconds / 60, seconds % 60);
    if !state.info_toasts.back().is_some_and(|(text, at)| {
        text == &notice && at.elapsed() < Duration::from_secs(1)
    }) {
        state.push_info_toast(notice);
    }
}

pub fn handle_cooldown(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let now = Instant::now();
    while reader.remaining() > 0 {
        let id = reader.read_i16()?;
        let cooldown = reader.read_i32()?;
        if let Ok(cooldown) = u64::try_from(cooldown)
            && let Some(skill) = state.player.skills.iter_mut().find(|skill| skill.skill_id == id)
            && cooldown <= skill.cooldown_ms
        {
            skill.last_used = if cooldown == 0 {
                None
            } else {
                now.checked_sub(Duration::from_millis(skill.cooldown_ms - cooldown))
            };
            if skill.template_id == 12
                && state.player.visuals.pending_egg_cast.take().is_some()
                && cooldown > 0
            {
                show_egg_cooldown(state, Duration::from_millis(cooldown));
            }
        }
    }
    Ok(())
}

pub fn handle_packet(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let action = reader.read_u8()?;
    let id = reader.read_i32()?;
    let skill = reader.read_i16()?;
    match action {
        0 => return crate::status_effects::handle_freeze_skill(state, packet),
        1 | 3 => {
            if let Some(visuals) = character_mut(state, id) {
                visuals.recovering = (action == 1).then(Instant::now);
            }
        }
        4 | 7 => {
            let millis = reader.read_i16()?;
            if action == 4 && id == state.player.id {
                if let Some(charge) = state.player.visuals.charge.as_mut().filter(|charge| {
                    charge.template == 11 && charge.skill == skill
                }) {
                    charge.laser_ready = Some(
                        Instant::now() + Duration::from_millis(millis.max(0) as u64),
                    );
                    return Ok(());
                }
                if state.player.skills.iter().any(|known| {
                    known.template_id == 11 && known.skill_id == skill
                }) {
                    return Ok(());
                }
            }
            let Some(owner) = actor(state, id) else {
                return Ok(());
            };
            let mode = if action == 4 && owner.gender == 0 {
                ChargeMode::Flying
            } else {
                ChargeMode::Standing
            };
            let mut charge = character_mut(state, id)
                .and_then(|visuals| visuals.charge.take())
                .unwrap_or_else(|| {
                    Charge::new(
                        mode,
                        skill,
                        if action == 7 {
                            14
                        } else if owner.gender == 0 {
                            10
                        } else {
                            11
                        },
                    )
                });
            charge.duration = Duration::from_millis(
                (i32::from(millis)
                    - if id == state.player.id && action == 4 {
                        1000
                    } else {
                        0
                    })
                .max(0) as u64,
            );
            charge.started = Instant::now();
            stop_motion(state, id);
            character_mut(state, id).unwrap().charge = Some(charge);
        }
        5 => {
            if let Some(visuals) = character_mut(state, id) {
                visuals.charge = None;
            }
            resume_motion(state, id);
        }
        6 | 8 => {
            if action == 6
                && id == state.player.id
                && let Some(charge) = state.player.visuals.charge.as_mut().filter(|charge| {
                    charge.mode == ChargeMode::Monkey && charge.skill == skill
                })
            {
                if !charge.spent {
                    charge.started = Instant::now();
                    charge.spent = true;
                    if let Some(learned) = state.player.skills.iter_mut().find(|learned| learned.skill_id == skill) {
                        learned.last_used = Some(charge.started);
                    }
                }
                return Ok(());
            }
            if actor(state, id).is_some() {
                crate::combat_runtime::begin_visual_skill(state, id, skill);
            }
        }
        20 => {
            let pose_type = reader.read_u8()?;
            let dir = reader.read_i8()?;
            let duration = reader.read_i16()?;
            let flying = reader.read_u8()? != 0;
            let paint = reader.read_i8()?;
            let item = if reader.remaining() > 0 {
                reader.read_i8()?
            } else {
                -1
            };
            if !(24..=26).contains(&skill)
                || !(1..=4).contains(&pose_type)
                || !matches!(dir, -1 | 1)
                || duration < 0
            {
                return Err(ProtocolError::InvalidFrame("invalid new skill preparation"));
            }
            if actor(state, id).is_none_or(|owner| owner.dead) {
                return Ok(());
            }
            let duplicate = character_mut(state, id).is_some_and(|visuals| {
                visuals.new_skill.as_ref().is_some_and(|active| {
                    active.skill == skill
                        && active.phase == 0
                        && active.paint == paint
                        && active.item == item
                })
            });
            if duplicate {
                return Ok(());
            }
            let now = Instant::now();
            stop_motion(state, id);
            let visuals = character_mut(state, id).unwrap();
            visuals.clear_actions();
            visuals.new_skill = Some(NewSkill {
                skill,
                flying,
                pose_type,
                paint,
                item,
                phase: 0,
                tick: 0,
                until: now + Duration::from_millis(duration as u64),
                reset_at: now + Duration::from_secs(10),
            });
            if id == state.player.id {
                state.player.dir = dir;
                if let Some(slot) = state
                    .player
                    .skills
                    .iter()
                    .position(|known| known.template_id == skill)
                {
                    crate::gameplay::spend_skill(state, slot);
                }
            } else {
                state.remote_players.get_mut(&id).unwrap().dir = dir;
            }
            crate::special_effects::prepare(state, id, skill, paint, duration as u64);
        }
        21 => {
            let x = reader.read_i16()?;
            let y = reader.read_i16()?;
            let duration = reader.read_i16()?;
            let range = reader.read_i16()?;
            let mut paint = 0;
            let mut targets = Vec::new();
            if reader.remaining() > 0 {
                paint = reader.read_i8()?;
                let count = reader.read_u8()?;
                if count > 127 {
                    return Err(ProtocolError::InvalidFrame("invalid special skill targets"));
                }
                for _ in 0..count {
                    targets.push(if reader.read_u8()? == 0 {
                        crate::special_effects::CapturedTarget::Mob(reader.read_u8()?)
                    } else {
                        crate::special_effects::CapturedTarget::Character(reader.read_i32()?)
                    });
                }
            }
            let item = if reader.remaining() > 0 {
                reader.read_i8()?
            } else {
                -1
            };
            if !(24..=26).contains(&skill) || duration < 0 || range < 0 {
                return Err(ProtocolError::InvalidFrame("invalid new skill attack"));
            }
            let Some(visuals) = character_mut(state, id) else {
                return Ok(());
            };
            let Some(active) = visuals.new_skill.as_mut() else {
                return Ok(());
            };
            if active.skill != skill || active.phase != 0 {
                return Ok(());
            }
            active.phase = 1;
            active.tick = 0;
            active.until = Instant::now() + Duration::from_millis(duration as u64);
            active.paint = paint;
            active.item = item;
            crate::special_effects::fire(
                state,
                id,
                skill,
                paint,
                item,
                (x, y),
                duration as u64,
                range,
                targets,
            );
        }
        _ => {}
    }
    Ok(())
}

pub fn tick(state: &mut GameState, net: &mut NetworkSession) {
    let mut ids: Vec<_> = state.remote_players.keys().copied().collect();
    ids.push(state.player.id);
    ids.sort_unstable();
    let now = Instant::now();
    for id in ids {
        if crate::special_effects::capture_position(
            state,
            crate::special_effects::CapturedTarget::Character(id),
        )
        .is_some()
        {
            pose(state, id, 23, false);
            continue;
        }
        let owner = actor(state, id).unwrap();
        if owner.dead {
            character_mut(state, id).unwrap().clear_actions();
            continue;
        }
        let visuals = character_mut(state, id).unwrap();
        if visuals
            .pending_skill
            .is_some_and(|since| now.duration_since(since) >= Duration::from_secs(10))
        {
            visuals.pending_skill = None;
        }
        let recovering = visuals.recovering;
        let charge = visuals.charge.take();
        let new_skill = visuals.new_skill.take();
        if let Some(mut active) = new_skill {
            if now >= active.reset_at || active.phase == 2 {
                resume_motion(state, id);
                if active.phase == 2 {
                    pose(state, id, active.frame(), false);
                }
            } else {
                let frame = active.frame();
                if active.phase == 1 && now >= active.until {
                    active.phase = 2;
                    active.tick = 0;
                }
                pose(
                    state,
                    id,
                    frame,
                    active.phase == 0 && active.flying && active.tick < 20,
                );
                if active.phase == 1 && active.pose_type == 1 && active.tick < 10 {
                    recoil(state, id);
                }
                active.tick += 1;
                character_mut(state, id).unwrap().new_skill = Some(active);
            }
        } else if let Some(mut charge) = charge {
            charge.ticks += 1;
            let ascending = charge.mode == ChargeMode::Flying && charge.ticks <= 20;
            if charge.mode == ChargeMode::Flying && charge.ticks == 20 {
                charge.started = now;
            }
            let elapsed = now.duration_since(charge.started);
            let local_laser = id == state.player.id && charge.template == 11;
            let timeout = if local_laser {
                elapsed >= if charge.laser_ready.is_some() {
                    LASER_CHARGE_TIMEOUT
                } else {
                    LASER_ACK_TIMEOUT
                }
            } else {
                match charge.mode {
                    ChargeMode::Monkey => elapsed >= charge.duration,
                    ChargeMode::Standing => charge.ticks >= 250,
                    ChargeMode::Flying => charge.ticks >= 500,
                }
            };
            let ceiling = charge.mode == ChargeMode::Flying
                && (owner.y <= 32
                    || state
                        .map
                        .tile_type_at_pixel(i32::from(owner.x), i32::from(owner.y) - 32)
                        & 8192
                        != 0);
            let fire = if local_laser {
                !timeout && charge.laser_ready.is_some_and(|ready| now >= ready)
            } else {
                charge.mode != ChargeMode::Monkey
                    && !ascending
                    && (elapsed > charge.duration || elapsed > Duration::from_secs(10))
            };
            if timeout || ceiling || fire {
                resume_motion(state, id);
                if fire {
                    if local_laser {
                        release_laser(state, net, id, &charge);
                    } else if id == state.player.id {
                        if !charge.spent {
                            if let Some(slot) = state
                                .player
                                .skills
                                .iter()
                                .position(|skill| skill.skill_id == charge.skill)
                            {
                                crate::gameplay::spend_skill(state, slot);
                            }
                        }
                        if charge.template == 14 {
                            net.send(build_skill_not_focus(8));
                            crate::combat_runtime::begin_visual_skill(state, id, charge.skill);
                        } else {
                            crate::combat_runtime::begin_attack(
                                state,
                                id,
                                charge.skill,
                                charge.mob.into_iter().collect(),
                                charge.character.into_iter().collect(),
                            );
                        }
                    } else {
                        crate::combat_runtime::begin_visual_skill(state, id, charge.skill);
                    }
                }
            } else {
                let grounded = state
                    .map
                    .tile_type_at_pixel(i32::from(state.player.x), i32::from(state.player.y))
                    & T_TOP
                    != 0;
                let frame = match charge.mode {
                    ChargeMode::Monkey => 17,
                    ChargeMode::Flying => {
                        if ascending {
                            7
                        } else {
                            32
                        }
                    }
                    ChargeMode::Standing => {
                        if !grounded && owner.gender != 2 {
                            12
                        } else {
                            17
                        }
                    }
                };
                pose(state, id, frame, ascending);
                charge_effects(state, owner, charge.mode);
                character_mut(state, id).unwrap().charge = Some(charge);
            }
        } else if let Some(since) = recovering {
            pose(state, id, 17, false);
            if state.simulation_tick.is_multiple_of(4) {
                state.server_effects.push(ActiveServerEffect::new_at_pos(
                    1,
                    owner.x,
                    owner.y + state.map.actor_y_offset(),
                    1,
                    0,
                ));
            }
            if now.duration_since(since) >= Duration::from_secs(1) {
                if id == state.player.id {
                    net.send(build_skill_not_focus(2));
                }
                character_mut(state, id).unwrap().recovering = Some(now);
            }
        }
    }
    crate::special_effects::tick(state);
}

fn release_laser(state: &mut GameState, net: &mut NetworkSession, id: i32, charge: &Charge) {
    if state.map.is_loading || state.player.status_effects.blocks_attack() {
        return;
    }
    let slot = state.player.selected_skill;
    if !state
        .player
        .skills
        .get(slot)
        .is_some_and(|skill| skill.skill_id == charge.skill)
    {
        return;
    }
    let Some(packet) = laser_target_packet(state, charge.mob, charge.character) else {
        return;
    };
    if !net.send(packet) {
        return;
    }
    crate::gameplay::spend_skill(state, slot);
    crate::combat_runtime::begin_attack(
        state,
        id,
        charge.skill,
        charge.mob.into_iter().collect(),
        charge.character.into_iter().collect(),
    );
    if let Some(attack) = &mut state.player.attack_state {
        attack.attack_sent = true;
    }
}

fn charge_effects(state: &mut GameState, owner: Actor, mode: ChargeMode) {
    let tick = state.simulation_tick;
    let mut add = |effect, x, y, loops| {
        state
            .server_effects
            .push(ActiveServerEffect::new_at_pos(effect, x, y, loops, 0))
    };
    match mode {
        ChargeMode::Monkey if tick.is_multiple_of(5) => {
            add(154, owner.x, owner.y - 10, 2);
            add(1, owner.x, owner.y + 10, 1);
        }
        ChargeMode::Flying if owner.gender == 0 && tick.is_multiple_of(3) => {
            add(153, owner.x, owner.y - 32, 2)
        }
        ChargeMode::Standing if owner.gender == 1 && tick.is_multiple_of(2) => {
            add(70, owner.x - 18 * i16::from(owner.dir), owner.y - 8, 1);
            add(70, owner.x + 23 * i16::from(owner.dir), owner.y - 1, 1);
        }
        ChargeMode::Standing if owner.gender == 2 => {
            if tick.is_multiple_of(3) {
                add(154, owner.x, owner.y - 6, 1);
            }
            if tick.is_multiple_of(5) {
                state.combat_seed = state
                    .combat_seed
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                let dx = (state.combat_seed % 40) as i16 - 20;
                let dy = ((state.combat_seed >> 8) % 40) as i16 - 20;
                add(114, owner.x + dx, owner.y + dy, 1);
            }
        }
        _ => {}
    }
}
