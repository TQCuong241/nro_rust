use super::*;
use nro_protocol::MessageWriter;

fn fixture(template: u8, sys: u8) -> GameState {
    let mut state = GameState::new("legacy-boss-test".into(), 14445);
    state.player.id = 90001;
    state.player.hp = 1000;
    state.player.max_hp = 1000;
    state.player.x = 360;
    state.player.y = 240;
    state.map.mobs.push(MobEntity {
        index: 4,
        template_id: template,
        x: 240,
        y: 240,
        x_first: 240,
        y_first: 240,
        status: 2,
        sys,
        hp: 10000,
        max_hp: 10000,
        legacy_boss: LegacyBoss::new(template, sys, 240, 240),
        ..Default::default()
    });
    state
}

fn attack(state: &mut GameState, command: i8, action: u8) {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.write_u8(1);
    writer.write_i32(90001);
    writer.write_i32(125);
    handle_packet(state, &writer.into_message(command)).unwrap();
}

#[test]
fn all_legacy_boss_sequences_fit_original_embedded_art_at_every_zoom() {
    let sequences: &[(i16, &[&[usize]])] = &[
        (
            100,
            &[
                BIG_STAND, HALF_STAND, BIG_SHOT, BIG_RUSH, HALF_RUSH, BIG_STOMP, HALF_STOMP,
                BIG_FLY,
            ],
        ),
        (101, &[BIG_STAND, BIG_SHOT, BIG_RUSH, BIG_STOMP, BIG_FLY]),
        (108, &[STAND, OCTOPUS_WALK, OCTOPUS_RUSH, OCTOPUS_HIT]),
        (
            109,
            &[STAND, SECOND_RUSH, SECOND_SHOT, SECOND_FLY, SECOND_LAND],
        ),
    ];
    for zoom in 1..=4 {
        let root =
            std::env::temp_dir().join(format!("cuongbro-legacy-art-{}-{zoom}", std::process::id()));
        let mut assets = AssetStore::standalone(zoom, &root);
        for &(resource, sequences) in sequences {
            let sprite = assets.legacy_boss_sprite(resource).unwrap();
            assert!(sprite.data.width > 0 && sprite.data.height > 0);
            for sequence in sequences {
                assert!(
                    sequence
                        .iter()
                        .all(|frame| *frame < sprite.data.frames.len()),
                    "resource {resource} zoom {zoom}"
                );
            }
        }
        let _ = fs::remove_dir(&root);
    }
}

#[test]
fn bigboss_ranged_damage_waits_for_frame_eight_and_projectile_impact() {
    let mut state = fixture(70, 0);
    attack(&mut state, 101, 0);
    for _ in 0..7 {
        crate::mob::tick_mobs(&mut state);
    }
    assert_eq!(state.player.hp, 1000);
    assert!(state.darts.is_empty());
    crate::mob::tick_mobs(&mut state);
    assert_eq!(state.darts.len(), 1);
    assert_eq!(state.darts[0].dart_type, 24);
    assert_eq!(state.darts[0].damage, 125);
    for _ in 0..20 {
        crate::mob::tick_mobs(&mut state);
    }
    assert_eq!(state.darts.len(), 1);
    assert_eq!(state.map.mobs[0].status, 2);
}

#[test]
fn legacy_melee_hits_follow_source_tick_for_each_kind_and_half_body() {
    for (template, sys, command, action, hit_tick, effect) in [
        (70, 0, 101, 1, 18, 102),
        (70, 2, 101, 1, 18, 102),
        (70, 2, 101, 2, 13, 0),
        (71, 0, 102, 3, 8, 102),
        (71, 0, 102, 4, 8, 102),
        (72, 0, 102, 0, 8, 102),
        (72, 0, 102, 2, 12, 102),
    ] {
        let mut state = fixture(template, sys);
        attack(&mut state, command, action);
        for _ in 1..hit_tick {
            crate::mob::tick_mobs(&mut state);
        }
        assert_eq!(state.player.hp, 1000, "template {template} action {action}");
        crate::mob::tick_mobs(&mut state);
        assert_eq!(state.player.hp, 875);
        assert_eq!(
            state
                .server_effects
                .iter()
                .filter(|entry| entry.eff_id == effect)
                .count(),
            usize::from(effect != 0)
        );
        for _ in 0..40 {
            crate::mob::tick_mobs(&mut state);
        }
        assert_eq!(state.player.hp, 875);
    }
}

#[test]
fn octopus_walk_preserves_source_tick_and_lands_on_received_destination() {
    let mut state = fixture(71, 0);
    state.map.mobs[0].tick = 4;
    attack(&mut state, 102, 4);
    assert_eq!(state.map.mobs[0].tick, 4);
    let mut writer = MessageWriter::new();
    writer.write_u8(5);
    writer.write_i16(251);
    handle_packet(&mut state, &writer.into_message(102)).unwrap();
    for _ in 0..6 {
        crate::mob::tick_mobs(&mut state);
    }
    assert_eq!((state.map.mobs[0].x, state.map.mobs[0].status), (251, 2));
}

#[test]
fn bigboss_flight_returns_to_new_ground_and_emits_both_shockwaves() {
    let mut state = fixture(70, 0);
    let mut writer = MessageWriter::new();
    writer.write_u8(3);
    writer.write_i16(400);
    writer.write_i16(264);
    handle_packet(&mut state, &writer.into_message(101)).unwrap();
    let mut was_above = false;
    for _ in 0..100 {
        crate::mob::tick_mobs(&mut state);
        was_above |= state.map.mobs[0].legacy_boss.as_ref().unwrap().fly_phase == 2;
    }
    assert!(was_above);
    assert_eq!(
        (
            state.map.mobs[0].x,
            state.map.mobs[0].y,
            state.map.mobs[0].status
        ),
        (400, 264, 2)
    );
    assert!(
        state
            .world_effects
            .iter()
            .any(|effect| effect.x == 450 && effect.id == 22)
    );
    assert!(
        state
            .world_effects
            .iter()
            .any(|effect| effect.x == 350 && effect.id == 22)
    );
    handle_packet(&mut state, &Message::new(101, vec![9])).unwrap();
    assert_eq!(state.map.mobs[0].status, 0);
}

#[test]
fn truncated_legacy_attacks_and_positions_do_not_mutate_boss() {
    let mut state = fixture(70, 0);
    for payload in [
        vec![],
        vec![1],
        vec![1, 1, 0, 0],
        vec![3, 0, 20],
        vec![6, 0, 20, 0],
    ] {
        assert!(handle_packet(&mut state, &Message::new(101, payload)).is_err());
        assert_eq!(state.map.mobs[0].status, 2);
        assert!(
            state.map.mobs[0]
                .legacy_boss
                .as_ref()
                .unwrap()
                .targets
                .is_empty()
        );
    }
}
