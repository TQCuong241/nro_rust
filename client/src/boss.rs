use crate::{
    mob::MobAnimation,
    state::{GameState, MobEntity},
};
use nro_protocol::{Message, ProtocolError};

#[derive(Clone, Debug)]
pub struct BossControl {
    pub target_x: i16,
    pub target_y: i16,
    pub attack: u8,
    pub targets: Vec<(i32, i64)>,
    pub hit: bool,
}

impl BossControl {
    pub fn new(x: i16, y: i16) -> Self {
        Self {
            target_x: x,
            target_y: y,
            attack: 1,
            targets: Vec::new(),
            hit: false,
        }
    }
}

pub fn handle_packet(state: &mut GameState, packet: &Message) -> Result<(), ProtocolError> {
    let mut reader = packet.reader();
    let action = reader.read_u8()?;
    if !(10..30).contains(&action) {
        return crate::legacy_boss::handle_packet(state, packet);
    }
    let index = reader.read_u8()?;
    let mut destination = None;
    let mut targets = Vec::new();
    let mut dir = 1;
    match action {
        10 | 21 => destination = Some((reader.read_i16()?, reader.read_i16()?)),
        11..=20 => {
            let count = reader.read_u8()?;
            if count > 127 {
                return Err(ProtocolError::InvalidFrame("invalid boss target count"));
            }
            for _ in 0..count {
                targets.push((reader.read_i32()?, i64::from(reader.read_i32()?)));
            }
            dir = reader.read_i8()?;
            if !matches!(dir, -1 | 1) {
                return Err(ProtocolError::InvalidFrame("invalid boss direction"));
            }
        }
        _ => {}
    }
    let Some(mob) = state
        .map
        .mobs
        .iter_mut()
        .find(|mob| mob.index == index && mob.is_boss)
    else {
        return Ok(());
    };
    let control = mob
        .boss
        .get_or_insert_with(|| BossControl::new(mob.x, mob.y));
    match action {
        10 => {
            let (x, y) = destination.unwrap();
            if y != -1 {
                let dx = i64::from(mob.x) - i64::from(x);
                let dy = i64::from(mob.y) - i64::from(y);
                control.target_x = x;
                control.target_y = y;
                if dx * dx + dy * dy > 10000 {
                    mob.x = x;
                    mob.y = y;
                    mob.status = 2;
                } else {
                    mob.status = 5;
                }
            } else {
                control.target_x = x;
                mob.status = 5;
            }
        }
        11..=20 => {
            control.attack = action - 10;
            control.targets = targets;
            control.hit = false;
            mob.dir = dir;
            mob.status = 3;
            mob.tick = 0;
            mob.x += ((i32::from(control.target_x) - i32::from(mob.x)) / 4) as i16;
            mob.y += ((i32::from(control.target_y) - i32::from(mob.y)) / 4) as i16;
        }
        21 => {
            let (x, y) = destination.unwrap();
            control.target_x = x;
            control.target_y = y;
            mob.status = 4;
            mob.tick = 0;
        }
        23 => mob.status = 0,
        _ => {}
    }
    Ok(())
}

fn next_frame(mob: &mut MobEntity, sequence: &[usize], clamp: bool) {
    if sequence.is_empty() {
        return;
    }
    mob.tick += 1;
    if mob.tick >= sequence.len() {
        mob.tick = if clamp { sequence.len() - 1 } else { 0 };
    }
    mob.frame = sequence[mob.tick];
}

pub fn tick(
    mob: &mut MobEntity,
    visual: &MobAnimation,
    speed: u8,
    hits: &mut Vec<(i32, i64, i16)>,
) {
    if mob.status == 0 || visual.boss_sequences.len() < 17 {
        return;
    }
    let mut control = mob
        .boss
        .take()
        .unwrap_or_else(|| BossControl::new(mob.x, mob.y));
    let frames = &visual.boss_sequences;
    match mob.status {
        2 => {
            next_frame(mob, &frames[0], false);
            mob.x += ((i32::from(control.target_x) - i32::from(mob.x)) / 4) as i16;
            mob.y += ((i32::from(control.target_y) - i32::from(mob.y)) / 4) as i16;
        }
        3 => {
            let sequence = &frames[usize::from(control.attack) + 1];
            if !sequence.is_empty() {
                if mob.tick == sequence.len() - 1 {
                    mob.status = 2;
                }
                next_frame(mob, sequence, false);
                let attack = usize::from(control.attack.saturating_sub(1));
                if !control.hit && frames[15].get(attack).is_some_and(|tick| *tick == mob.tick) {
                    control.hit = true;
                    let effect = frames[16].get(attack).copied().unwrap_or(0) as i16;
                    hits.extend(
                        control
                            .targets
                            .iter()
                            .map(|&(id, damage)| (id, damage, effect)),
                    );
                }
            } else {
                mob.status = 2;
            }
        }
        4 => {
            next_frame(mob, &frames[1], false);
            mob.x += ((i32::from(control.target_x) - i32::from(mob.x)) / 4) as i16;
            mob.y += ((i32::from(control.target_y) - i32::from(mob.y)) / 4) as i16;
            if (i32::from(mob.x) - i32::from(control.target_x)).abs() <= 4
                && (i32::from(mob.y) - i32::from(control.target_y)).abs() <= 4
            {
                mob.x = control.target_x;
                mob.y = control.target_y;
                mob.status = 2;
            }
        }
        5 => {
            next_frame(mob, &frames[1], false);
            let delta = i32::from(control.target_x) - i32::from(mob.x);
            let step = delta.abs().min(i32::from(speed.max(1))) * delta.signum();
            mob.x += step as i16;
            mob.y = control.target_y;
            if mob.x < control.target_x {
                mob.dir = 1;
            } else if mob.x > control.target_x {
                mob.dir = -1;
            }
            if (i32::from(mob.x) - i32::from(control.target_x)).abs() <= 1 {
                mob.x = control.target_x;
                mob.status = 2;
            }
        }
        6 => {
            mob.p1 += 1;
            mob.y += mob.p1;
            if mob.y >= mob.y_first {
                mob.y = mob.y_first;
                mob.p1 = 0;
                mob.status = 5;
            }
        }
        1 => {
            next_frame(mob, &frames[13], true);
            mob.x += ((i32::from(control.target_x) - i32::from(mob.x)) / 4) as i16;
            mob.y += ((i32::from(control.target_y) - i32::from(mob.y)) / 4) as i16;
        }
        _ => {}
    }
    mob.boss = Some(control);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_protocol::MessageWriter;

    fn fixture() -> (GameState, MobAnimation) {
        let mut state = GameState::new("boss-test".into(), 14445);
        state.player.id = 1;
        state.player.hp = 1000;
        state.player.max_hp = 1000;
        state.map.mobs.push(MobEntity {
            index: 3,
            is_boss: true,
            x: 240,
            y: 240,
            x_first: 240,
            y_first: 240,
            status: 2,
            boss: Some(BossControl::new(240, 240)),
            ..Default::default()
        });
        let mut visual = MobAnimation::original(90);
        visual.boss_sequences = vec![vec![0, 0, 1, 1]; 17];
        visual.boss_sequences[2] = vec![2, 3, 4, 5, 6];
        visual.boss_sequences[15] = vec![2; 10];
        visual.boss_sequences[16] = vec![81; 10];
        (state, visual)
    }

    #[test]
    fn scripted_boss_hits_on_the_native_damage_index_once() {
        let (mut state, visual) = fixture();
        let mut writer = MessageWriter::new();
        writer.write_u8(11);
        writer.write_u8(3);
        writer.write_u8(1);
        writer.write_i32(1);
        writer.write_i32(125);
        writer.write_i8(-1);
        handle_packet(&mut state, &writer.into_message(102)).unwrap();
        let mob = &mut state.map.mobs[0];
        let mut hits = Vec::new();
        tick(mob, &visual, 3, &mut hits);
        assert!(hits.is_empty());
        assert_eq!(mob.frame, 3);
        tick(mob, &visual, 3, &mut hits);
        assert_eq!(hits, [(1, 125, 81)]);
        for _ in 0..12 {
            tick(mob, &visual, 3, &mut hits);
        }
        assert_eq!(hits.len(), 1);
        assert_eq!(mob.status, 2);
    }

    #[test]
    fn boss_moves_at_native_speed_then_waits_and_clamps_death_pose() {
        let (mut state, visual) = fixture();
        let mut writer = MessageWriter::new();
        writer.write_u8(10);
        writer.write_u8(3);
        writer.write_i16(250);
        writer.write_i16(-1);
        handle_packet(&mut state, &writer.into_message(102)).unwrap();
        let mob = &mut state.map.mobs[0];
        let mut hits = Vec::new();
        tick(mob, &visual, 3, &mut hits);
        assert_eq!(mob.x, 243);
        for _ in 0..3 {
            tick(mob, &visual, 3, &mut hits);
        }
        assert_eq!((mob.x, mob.status), (250, 2));
        mob.status = 1;
        for _ in 0..30 {
            tick(mob, &visual, 3, &mut hits);
        }
        assert_eq!(mob.tick, visual.boss_sequences[13].len() - 1);
        assert_eq!(mob.frame, 1);
    }

    #[test]
    fn truncated_boss_attack_does_not_change_state() {
        let (mut state, _) = fixture();
        let mut writer = MessageWriter::new();
        writer.write_u8(11);
        writer.write_u8(3);
        writer.write_u8(1);
        writer.write_i32(1);
        assert!(handle_packet(&mut state, &writer.into_message(102)).is_err());
        assert_eq!(state.map.mobs[0].status, 2);
    }

    #[test]
    fn real_newboss_tables_drive_attack_pose_and_damage_effect_without_truncation() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data/mob");
        for zoom in 1..=4 {
            let mut payload = vec![83];
            payload.extend(std::fs::read(root.join(format!("x{zoom}/83"))).unwrap());
            let sprite = crate::mob::MobSprite::from_packet(&payload, zoom).unwrap();
            let visual = MobAnimation::from_data(83, &sprite.data);
            assert_eq!(visual.boss_sequences.len(), 17);
            let (mut state, _) = fixture();
            let mob = &mut state.map.mobs[0];
            mob.status = 3;
            mob.boss.as_mut().unwrap().targets = vec![(1, 125)];
            let mut hits = Vec::new();
            for _ in 0..visual.boss_sequences[2].len() + 5 {
                tick(mob, &visual, 2, &mut hits);
            }
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0], (1, 125, visual.boss_sequences[16][0] as i16));
        }
    }
}
