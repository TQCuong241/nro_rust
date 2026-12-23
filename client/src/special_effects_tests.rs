use super::*;
use crate::{
    special_skills,
    state::{LearnedSkill, MobEntity, RemotePlayer},
};
use nro_protocol::{Message, MessageWriter};

fn fixture() -> GameState {
    let mut state = GameState::new("special-test".into(), 14445);
    state.player.id = 1;
    state.player.x = 240;
    state.player.y = 240;
    state.player.dir = 1;
    state.player.hp = 1000;
    state.player.mp = 1000;
    state.player.stamina = 100;
    state.map.tmw = 40;
    state.map.tmh = 20;
    state.map.types = vec![0; 800];
    state.player.skills.push(LearnedSkill {
        skill_id: 200,
        template_id: 24,
        mana_use: 100,
        ..Default::default()
    });
    state.remote_players.insert(
        2,
        RemotePlayer {
            id: 2,
            x: 400,
            y: 240,
            ..Default::default()
        },
    );
    state.map.mobs.push(MobEntity {
        index: 0,
        x: 450,
        y: 240,
        hp: 1000,
        status: 5,
        ..Default::default()
    });
    state
}

fn prepare_packet(skill: i16, flying: bool, pose_type: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(20);
    writer.write_i32(1);
    writer.write_i16(skill);
    writer.write_u8(pose_type);
    writer.write_i8(1);
    writer.write_i16(2000);
    writer.write_u8(u8::from(flying));
    writer.write_i8(1);
    writer.into_message(-45)
}

fn fire_packet(skill: i16, extended: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(21);
    writer.write_i32(1);
    writer.write_i16(skill);
    writer.write_i16(450);
    writer.write_i16(240);
    writer.write_i16(1000);
    writer.write_i16(30);
    if extended {
        writer.write_i8(1);
        writer.write_u8(2);
        writer.write_u8(0);
        writer.write_u8(0);
        writer.write_u8(1);
        writer.write_i32(2);
        writer.write_i8(0);
    }
    writer.into_message(-45)
}

#[test]
fn new_skill_request_is_not_a_normal_attack_and_costs_only_on_server_start() {
    let mut state = fixture();
    let (mut net, packets) = NetworkSession::recording();
    assert!(special_skills::try_activate(
        &mut state,
        &mut net,
        Some(0),
        None
    ));
    let packets: Vec<_> = packets.try_iter().collect();
    assert_eq!(packets.len(), 2);
    assert_eq!(packets[1].command, -45);
    assert_eq!(packets[1].payload[0..2], [20, 24]);
    assert_eq!(state.player.mp, 1000);
    assert!(state.player.visuals.pending_skill.is_some());
    special_skills::handle_packet(&mut state, &prepare_packet(24, false, 1)).unwrap();
    assert_eq!(state.player.mp, 900);
    assert_eq!(state.player.stamina, 100);
    special_skills::handle_packet(&mut state, &prepare_packet(24, false, 1)).unwrap();
    assert_eq!(state.player.mp, 900);
    assert!(state.player.visuals.pending_skill.is_none());
    assert!(state.player.attack_state.is_none());
    assert_eq!(state.special_effects.len(), 2);
}

#[test]
fn makankosappo_releases_the_original_target_after_server_charge() {
    use nro_domain::{MapId, PlayerId, SkillTemplateId, ZoneId};
    use nro_world::{WorldEvent, WorldUpdate, ZoneKey};

    for (mob, player, attack) in [
        (Some(0), None, crate::protocol::build_attack_mob(0)),
        (None, Some(2), crate::protocol::build_attack_player(2)),
    ] {
        let mut state = fixture();
        state.player.gender = 1;
        state.player.skills[0].template_id = 11;
        state.player.skills[0].skill_id = 77;
        let (mut net, packets) = NetworkSession::recording();
        assert!(special_skills::try_activate(&mut state, &mut net, mob, player));
        assert_eq!(
            packets.try_iter().collect::<Vec<_>>(),
            [crate::protocol::build_select_skill(11), attack.clone()]
        );
        assert_eq!(state.player.mp, 1000);
        assert!(state.player.skills[0].last_used.is_none());

        state.player.visuals.charge.as_mut().unwrap().started =
            Instant::now() - Duration::from_millis(3100);
        special_skills::tick(&mut state, &mut net);
        assert!(packets.try_recv().is_err());

        let acknowledgement = nro_services::encode_targeted_world_update(&WorldUpdate {
            recipients: vec![PlayerId(1), PlayerId(2)],
            event: WorldEvent::SkillCharging {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(11),
                skill_id: 77,
                zone: ZoneKey {
                    map_id: MapId(0),
                    zone_id: ZoneId(0),
                },
                duration_ms: 3000,
            },
        }).unwrap().remove(0);
        assert_eq!(acknowledgement.recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(acknowledgement.message.command, -45);
        special_skills::handle_packet(&mut state, &acknowledgement.message).unwrap();
        special_skills::tick(&mut state, &mut net);
        assert!(packets.try_recv().is_err());
        assert_eq!(state.player.mp, 1000);

        state.player.visuals.charge.as_mut().unwrap().laser_ready = Some(Instant::now());
        special_skills::tick(&mut state, &mut net);
        assert_eq!(packets.try_iter().collect::<Vec<_>>(), [attack]);
        assert_eq!(state.player.mp, 900);
        assert!(state.player.skills[0].last_used.is_some());
        assert!(state.player.visuals.charge.is_none());
        assert!(state.player.attack_state.as_ref().unwrap().attack_sent);
    }
}

#[test]
fn all_new_skill_pose_arrays_match_csharp_and_ascent_is_exactly_twenty_ticks() {
    for pose_type in 1..=4 {
        for flying in [false, true] {
            let mut state = fixture();
            let (mut net, _) = NetworkSession::recording();
            special_skills::handle_packet(&mut state, &prepare_packet(24, flying, pose_type))
                .unwrap();
            let skill = state.player.visuals.new_skill.as_ref().unwrap().clone();
            let (start, attack, end) = skill.poses();
            for index in 0..24 {
                special_skills::tick(&mut state, &mut net);
                assert_eq!(
                    state.player.motion.frame,
                    usize::from(start[index.min(start.len() - 1)])
                );
            }
            assert_eq!(state.player.y, if flying { 180 } else { 240 });
            special_skills::handle_packet(&mut state, &fire_packet(24, true)).unwrap();
            for index in 0..12 {
                special_skills::tick(&mut state, &mut net);
                assert_eq!(
                    state.player.motion.frame,
                    usize::from(attack[index % attack.len()])
                );
            }
            state.player.visuals.new_skill.as_mut().unwrap().until =
                Instant::now() - Duration::from_secs(1);
            special_skills::tick(&mut state, &mut net);
            assert_eq!(state.player.motion.frame, usize::from(attack[0]));
            special_skills::tick(&mut state, &mut net);
            assert_eq!(state.player.motion.frame, usize::from(end[0]));
            assert!(state.player.visuals.new_skill.is_none());
        }
    }
}

#[test]
fn malformed_new_skill_packets_do_not_mutate_or_spend_mana() {
    for packet in [prepare_packet(24, true, 1), fire_packet(26, true)] {
        for size in 0..packet.payload.len() {
            let mut state = fixture();
            let truncated = Message::new(packet.command, packet.payload[..size].to_vec());
            let result = special_skills::handle_packet(&mut state, &truncated);
            if result.is_err() {
                assert_eq!(state.player.mp, 1000);
                assert!(state.special_effects.is_empty());
                assert!(state.player.visuals.new_skill.is_none());
            }
        }
    }
    let mut state = fixture();
    assert!(special_skills::handle_packet(&mut state, &prepare_packet(24, false, 0)).is_err());
}

#[test]
fn beam_expands_twenty_pixels_per_tick_and_ends_after_six_tail_frames() {
    let mut state = fixture();
    fire(&mut state, 1, 24, 1, 0, (450, 240), 1000, 0, vec![]);
    tick(&mut state);
    let beam = state.special_effects.last().unwrap();
    assert!(matches!(beam.kind, EffectKind::Beam { width: 100, .. }));
    assert_eq!((beam.x, beam.y), (240, 237));
    state.special_effects.last_mut().unwrap().until = Instant::now() - Duration::from_secs(1);
    tick(&mut state);
    for _ in 0..5 {
        tick(&mut state);
    }
    assert!(
        state
            .special_effects
            .iter()
            .any(|effect| matches!(effect.kind, EffectKind::Beam { .. }))
    );
    tick(&mut state);
    assert!(
        !state
            .special_effects
            .iter()
            .any(|effect| matches!(effect.kind, EffectKind::Beam { .. }))
    );
}

#[test]
fn barrage_has_fifteen_integer_projectiles_with_exact_final_target() {
    let mut state = fixture();
    fire(&mut state, 1, 25, 1, 0, (450, 240), 1500, 30, vec![]);
    let effect = state.special_effects.last_mut().unwrap();
    effect.started -= Duration::from_secs(2);
    let EffectKind::Barrage { bolts, .. } = &effect.kind else {
        panic!("missing barrage")
    };
    assert_eq!(bolts.len(), 15);
    assert!(
        bolts[..14]
            .iter()
            .all(|bolt| (bolt.target_x - 450).abs() <= 30 && (bolt.target_y - 240).abs() <= 30)
    );
    assert_eq!(
        (
            bolts[14].target_x,
            bolts[14].target_y,
            bolts[14].vx,
            bolts[14].vy
        ),
        (450, 240, 9, 0)
    );
    for _ in 0..100 {
        tick(&mut state);
    }
    assert!(
        !state
            .special_effects
            .iter()
            .any(|effect| matches!(effect.kind, EffectKind::Barrage { .. }))
    );
    assert_eq!(state.player.x, 231);
}

#[test]
fn mafuba_orbits_and_hides_targets_without_overwriting_network_positions() {
    let mut state = fixture();
    fire(
        &mut state,
        1,
        26,
        1,
        0,
        (450, 240),
        5000,
        0,
        vec![CapturedTarget::Mob(0), CapturedTarget::Character(2)],
    );
    for index in 0..20 {
        state.simulation_tick = index;
        tick(&mut state);
    }
    assert!(
        capture_position(&state, CapturedTarget::Mob(0))
            .flatten()
            .is_some()
    );
    assert!(
        capture_position(&state, CapturedTarget::Character(2))
            .flatten()
            .is_some()
    );
    assert_eq!(
        (state.remote_players[&2].x, state.remote_players[&2].y),
        (400, 240)
    );
    assert_eq!((state.map.mobs[0].x, state.map.mobs[0].y), (450, 240));
    for index in 20..190 {
        state.simulation_tick = index;
        tick(&mut state);
    }
    assert_eq!(capture_position(&state, CapturedTarget::Mob(0)), Some(None));
    state.clear_combat_entities();
    assert_eq!(capture_position(&state, CapturedTarget::Mob(0)), None);
    assert_eq!(capture_position(&state, CapturedTarget::Character(2)), None);
}

#[test]
fn special_effects_release_targets_on_owner_death_or_disappearance() {
    for death in [false, true] {
        let mut state = fixture();
        fire(
            &mut state,
            2,
            26,
            1,
            0,
            (240, 240),
            5000,
            0,
            vec![CapturedTarget::Character(1)],
        );
        for _ in 0..30 {
            tick(&mut state);
        }
        assert!(capture_position(&state, CapturedTarget::Character(1)).is_some());
        if death {
            state.remote_players.get_mut(&2).unwrap().dead = true;
        } else {
            state.remote_players.remove(&2);
        }
        tick(&mut state);
        assert!(capture_position(&state, CapturedTarget::Character(1)).is_none());
    }
}

#[test]
fn mafuba_expiry_restores_targets_and_plays_native_release_puff_once() {
    let mut state = fixture();
    fire(
        &mut state,
        1,
        26,
        1,
        0,
        (450, 240),
        5000,
        0,
        vec![CapturedTarget::Mob(0)],
    );
    for index in 0..220 {
        state.simulation_tick = index;
        tick(&mut state);
    }
    assert_eq!(capture_position(&state, CapturedTarget::Mob(0)), Some(None));
    for effect in &mut state.special_effects {
        effect.until = Instant::now() - Duration::from_secs(1);
    }
    tick(&mut state);
    assert_eq!(capture_position(&state, CapturedTarget::Mob(0)), None);
    assert_eq!(
        state
            .special_effects
            .iter()
            .filter(|effect| matches!(effect.kind, EffectKind::MafubaRelease))
            .count(),
        1
    );
    for _ in 0..24 {
        tick(&mut state);
    }
    assert!(state.special_effects.is_empty());
}

#[test]
fn legacy_new_skill_fire_without_optional_target_list_is_accepted() {
    let mut state = fixture();
    special_skills::handle_packet(&mut state, &prepare_packet(24, false, 1)).unwrap();
    special_skills::handle_packet(&mut state, &fire_packet(24, false)).unwrap();
    assert_eq!(state.player.visuals.new_skill.as_ref().unwrap().phase, 1);
    assert!(
        state
            .special_effects
            .iter()
            .any(|effect| matches!(effect.kind, EffectKind::Beam { .. }))
    );
}

#[test]
fn captured_actors_freeze_simulation_while_network_coordinates_remain_intact() {
    let mut state = fixture();
    state.map.mobs[0].conditions.immobile = false;
    crate::remote_movement::enqueue(state.remote_players.get_mut(&2).unwrap(), 430, 240, false);
    fire(
        &mut state,
        1,
        26,
        1,
        0,
        (450, 240),
        5000,
        0,
        vec![CapturedTarget::Mob(0), CapturedTarget::Character(2)],
    );
    for _ in 0..20 {
        tick(&mut state);
    }
    let mob = (state.map.mobs[0].x, state.map.mobs[0].y);
    let character = (state.remote_players[&2].x, state.remote_players[&2].y);
    for _ in 0..12 {
        crate::mob::tick_mobs(&mut state);
        crate::remote_movement::tick(&mut state);
    }
    assert_eq!((state.map.mobs[0].x, state.map.mobs[0].y), mob);
    assert_eq!(
        (state.remote_players[&2].x, state.remote_players[&2].y),
        character
    );
    crate::login::connection_failed(&mut state, "test disconnect");
    assert!(state.special_effects.is_empty());
    assert!(capture_position(&state, CapturedTarget::Character(2)).is_none());
}
