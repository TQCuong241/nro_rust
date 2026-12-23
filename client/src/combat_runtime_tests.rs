use super::*;
use crate::{
    assets::{ArrowPaint, DartInfo, EffectCharPaint, EffectInfoPaint, SkillInfoPaint, SkillPaint},
    controller::dispatch_server_message,
    gameplay::attack_mob_by_index,
    input::MovementInput,
    mob::{MobAnimation, tick_mobs},
    movement::advance_movement,
    state::{LearnedSkill, MobEntity, MobTemplate, RemotePlayer, ScreenMode, T_TOP},
};
use nro_protocol::{Message, MessageWriter};

fn fixture() -> GameState {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.screen = ScreenMode::Game;
    state.mod_config.cross_terrain = false;
    state.map.tmw = 100;
    state.map.tmh = 30;
    state.map.types = vec![0; 3000];
    state.map.types[1000..1100].fill(T_TOP);
    state.player.id = 1;
    state.player.x = 200;
    state.player.y = 240;
    state.player.dir = 1;
    state.player.hp = 1000;
    state.player.max_hp = 1000;
    state.player.mp = 500;
    state.player.max_mp = 500;
    state.player.stamina = 100;
    state.player.speed = 4;
    state.player.motion.reset(200, 240, true);
    state.map.mobs.push(MobEntity {
        index: 0,
        template_id: 0,
        hp: 1000,
        max_hp: 1000,
        x: 240,
        y: 240,
        x_first: 240,
        y_first: 240,
        status: 5,
        ..Default::default()
    });
    state.mob_templates.push(MobTemplate {
        id: 0,
        mob_type: 1,
        speed: 2,
        range_move: 40,
        dart_type: 0,
        ..Default::default()
    });
    state.mob_visuals.insert(0, MobAnimation::original(0));
    state.remote_players.insert(
        2,
        RemotePlayer {
            id: 2,
            x: 240,
            y: 240,
            target_x: 240,
            target_y: 240,
            hp: 1000,
            max_hp: 1000,
            dir: -1,
            speed: 4,
            status_me: 1,
            ..Default::default()
        },
    );
    state.skills = vec![SkillPaint::default(); 8];
    state.skills[7] = SkillPaint {
        id: 7,
        effect_happen_on_mob: 1,
        skill_stand: [9, 10, 11, 11]
            .map(|status| SkillInfoPaint {
                status,
                ..Default::default()
            })
            .to_vec(),
        skill_fly: [7, 8]
            .map(|status| SkillInfoPaint {
                status,
                ..Default::default()
            })
            .to_vec(),
        ..Default::default()
    };
    state.effects_info = (1..=120)
        .map(|id_ef| EffectCharPaint {
            id_ef,
            arr_ef_info: vec![EffectInfoPaint::default(); 4],
        })
        .collect();
    state.darts_info.push(DartInfo {
        n_update: 2,
        va: 1024,
        tail: vec![0; 5],
        ..Default::default()
    });
    state.arrows_info.push(ArrowPaint::default());
    state
}

fn attack_messages(messages: &std::sync::mpsc::Receiver<Message>) -> Vec<Message> {
    messages
        .try_iter()
        .filter(|message| {
            message.command == build_attack_mob(0).command
                || message.command == build_attack_player(2).command
        })
        .collect()
}

#[test]
fn attack_uses_learned_skill_id_and_waits_for_the_actual_last_pose() {
    let mut state = fixture();
    state.player.skills.push(LearnedSkill {
        skill_id: 7,
        template_id: 1,
        dx: 60,
        dy: 40,
        ..Default::default()
    });
    let (mut net, messages) = NetworkSession::recording();
    attack_mob_by_index(&mut state, &mut net, 0);
    assert_eq!(
        state
            .player
            .attack_state
            .as_ref()
            .unwrap()
            .animation_paint_id,
        7
    );
    for frame in 0..3 {
        tick(&mut state, &mut net);
        assert_eq!(
            state.player.attack_state.as_ref().unwrap().display_index,
            frame
        );
        assert!(attack_messages(&messages).is_empty());
    }
    tick(&mut state, &mut net);
    assert_eq!(attack_messages(&messages).len(), 1);
    for _ in 0..5 {
        tick(&mut state, &mut net);
    }
    assert!(attack_messages(&messages).is_empty());
}

#[test]
fn airborne_attack_uses_flying_frames_instead_of_ground_duration() {
    let mut state = fixture();
    state.player.y = 220;
    let (mut net, messages) = NetworkSession::recording();
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    assert_eq!(state.player.attack_state.as_ref().unwrap().s_type, 1);
    tick(&mut state, &mut net);
    assert!(attack_messages(&messages).is_empty());
    tick(&mut state, &mut net);
    assert_eq!(attack_messages(&messages).len(), 1);
}

#[test]
fn airborne_skill_holds_altitude_then_uses_the_original_fall_delay() {
    let mut state = fixture();
    state.player.y = 180;
    state.player.motion.reset(200, 180, false);
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    let mut net = NetworkSession::new();
    for _ in 0..3 {
        advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
        assert_eq!(state.player.y, 180);
    }
    assert!(state.player.attack_state.is_none());
    assert_eq!(state.player.motion.fall_delay, 5);
    advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    assert_eq!(state.player.y, 179);
}

#[test]
fn early_arrow_impact_sends_once_without_skipping_later_attack_poses() {
    let mut state = fixture();
    state.skills[7].skill_stand[0].arrow_id = 1;
    state.skills[7].skill_stand[0].adx = 40;
    state.skills[7].skill_stand[0].ady = -8;
    let (mut net, messages) = NetworkSession::recording();
    begin_attack(&mut state, 1, 7, Vec::new(), vec![2]);
    tick(&mut state, &mut net);
    assert!(state.arrows.is_empty());
    assert_eq!(attack_messages(&messages).len(), 1);
    assert!(state.player.attack_state.as_ref().unwrap().attack_sent);
    for _ in 0..6 {
        tick(&mut state, &mut net);
    }
    assert!(attack_messages(&messages).is_empty());
}

#[test]
fn player_dart_uses_real_update_count_tail_and_moving_target() {
    let mut state = fixture();
    state.map.mobs[0].x = 700;
    state.skills[7].skill_stand[0].arrow_id = 100;
    state.skills[7].skill_stand[0].ady = -16;
    let (mut net, messages) = NetworkSession::recording();
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    tick(&mut state, &mut net);
    assert_eq!(state.darts.len(), 1);
    assert_eq!(state.darts[0].life, 2);
    assert_eq!(state.darts[0].trails.len(), 2);
    assert!(attack_messages(&messages).is_empty());
    state.map.mobs[0].x = 650;
    for _ in 0..8 {
        tick_projectiles(&mut state, &mut net);
    }
    assert_eq!(state.darts[0].target_x, 650);
    assert!(state.darts[0].trails.len() <= 10);
    for _ in 0..80 {
        tick(&mut state, &mut net);
    }
    assert!(state.darts.is_empty());
    assert_eq!(attack_messages(&messages).len(), 1);
}

#[test]
fn mob_melee_damage_and_mp_are_applied_once_at_the_last_attack_frame() {
    let mut state = fixture();
    state.map.mobs[0].set_attack(1, 200, 240, 24, 24, 100, 25);
    for frame in [4, 5] {
        tick_mobs(&mut state);
        assert_eq!(state.map.mobs[0].frame, frame);
        assert_eq!(state.player.hp, 1000);
    }
    tick_mobs(&mut state);
    assert_eq!((state.player.hp, state.player.mp), (900, 475));
    for _ in 0..40 {
        tick_mobs(&mut state);
    }
    assert_eq!((state.player.hp, state.player.mp), (900, 475));
    assert_ne!(state.map.mobs[0].status, 3);
    assert!(!state.map.mobs[0].is_busy_attack);
}

#[test]
fn ranged_mob_damage_waits_for_its_dart_to_arrive() {
    let mut state = fixture();
    state.map.mobs[0].x = 600;
    state.map.mobs[0].x_first = 600;
    state.map.mobs[0].set_attack(1, 200, 240, 24, 24, 70, 15);
    for _ in 0..3 {
        tick_mobs(&mut state);
    }
    assert_eq!(state.player.hp, 1000);
    assert_eq!(state.darts.len(), 1);
    let mut net = NetworkSession::new();
    for _ in 0..100 {
        tick_projectiles(&mut state, &mut net);
    }
    assert_eq!((state.player.hp, state.player.mp), (930, 485));
    assert!(state.darts.is_empty());
}

#[test]
fn remote_player_projectile_keeps_damage_pending_past_the_last_pose() {
    let mut state = fixture();
    state.remote_players.get_mut(&2).unwrap().x = 800;
    state.skills[7].skill_stand[0].arrow_id = 100;
    state.skills[7].skill_stand[0].ady = -16;
    state.player.pending_hit = Some(PendingHit {
        damage: 125,
        critical: false,
        fatal: false,
    });
    let mut net = NetworkSession::new();
    begin_attack(&mut state, 2, 7, Vec::new(), vec![1]);
    for _ in 0..5 {
        tick(&mut state, &mut net);
    }
    assert_eq!(state.player.hp, 1000);
    assert!(state.player.pending_hit.is_some());
    assert_eq!(state.darts.len(), 1);
    for _ in 0..100 {
        tick(&mut state, &mut net);
    }
    assert_eq!(state.player.hp, 875);
    assert!(state.player.pending_hit.is_none());
    assert!(state.darts.is_empty());
}

#[test]
fn interrupted_mob_attack_cannot_deal_damage_after_death_or_respawn() {
    let mut state = fixture();
    state.map.mobs[0].set_attack(1, 200, 240, 24, 24, 100, 25);
    state.map.mobs[0].start_die(1);
    for _ in 0..30 {
        tick_mobs(&mut state);
    }
    assert_eq!((state.player.hp, state.player.mp), (1000, 500));
}

#[test]
fn ground_mob_speeds_keep_csharp_odd_even_tick_rules() {
    for (speed, index, expected) in [(1, 0, 1), (2, 0, 3), (3, 0, 6), (3, 1, 8)] {
        let mut state = fixture();
        state.player.x = 100;
        state.mob_templates[0].speed = speed;
        state.map.mobs[0].index = index;
        for tick in 1..=2 {
            state.simulation_tick = tick;
            tick_mobs(&mut state);
        }
        assert_eq!(state.map.mobs[0].x, 240 + expected);
    }
}

#[test]
fn mob_motion_honors_ice_immobility_and_wind() {
    for condition in 0..3 {
        let mut state = fixture();
        let mob = &mut state.map.mobs[0];
        mob.conditions.ice = condition == 0;
        mob.conditions.immobile = condition == 1;
        mob.conditions.wind = condition == 2;
        for _ in 0..10 {
            tick_mobs(&mut state);
        }
        assert_eq!(state.map.mobs[0].x, 240);
        assert_eq!(state.map.mobs[0].tick, if condition == 0 { 0 } else { 10 });
    }
}

#[test]
fn skill_overlays_persist_expire_reset_and_latch_zero_offsets() {
    let mut state = fixture();
    state.skills[7].skill_stand[0].eff_s0_id = 1;
    state.skills[7].skill_stand[1].e0dx = 8;
    state.skills[7].skill_stand[1].e0dy = -12;
    state.skills[7].skill_stand[2].e0dx = 30;
    let skill = &state.skills[7];
    let mut attack = AttackState::new(7, 0, Some(0), None);
    attack.update_overlays(skill, &state.effects_info);
    assert_eq!(attack.overlays[0].unwrap().frame, 0);
    attack.advance(skill);
    attack.update_overlays(skill, &state.effects_info);
    assert_eq!(attack.overlays[0].unwrap().dx, 8);
    attack.advance(skill);
    attack.update_overlays(skill, &state.effects_info);
    assert_eq!(attack.overlays[0].unwrap().dx, 8);
    assert_eq!(attack.overlays[0].unwrap().dy, -12);
    assert_eq!(attack.overlays[0].unwrap().frame, 2);
    attack.index_skill = 0;
    attack.update_overlays(skill, &state.effects_info);
    assert_eq!(attack.overlays[0].unwrap().frame, 0);
    attack.index_skill = 1;
    for _ in 0..4 {
        attack.update_overlays(skill, &state.effects_info);
    }
    assert!(attack.overlays[0].is_none());
}

#[test]
fn effect_lifetime_uses_its_decoded_frame_count() {
    let mut state = fixture();
    state.effects_info[0].arr_ef_info = vec![EffectInfoPaint::default(); 11];
    state
        .server_effects
        .push(ActiveServerEffect::new_at_pos(1, 200, 240, 2, 0));
    for _ in 0..21 {
        tick_effects(&mut state);
    }
    assert_eq!(state.server_effects.len(), 1);
    tick_effects(&mut state);
    assert!(state.server_effects.is_empty());
}

#[test]
fn combat_simulation_is_independent_of_render_rate_even_while_dead() {
    for fps in [30, 60, 144, 240] {
        let mut state = fixture();
        state.player.dead = true;
        state.player.x = 100;
        state.mob_templates[0].range_move = 200;
        let mut net = NetworkSession::new();
        for _ in 0..fps {
            advance_movement(
                &mut state,
                &mut net,
                MovementInput::default(),
                1.0 / fps as f32,
            );
        }
        assert_eq!(state.simulation_tick, 100);
        assert_eq!(state.map.mobs[0].x, 390);
    }
}

#[test]
fn local_attack_echo_does_not_restart_the_animation() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    tick(&mut state, &mut net);
    let mut writer = MessageWriter::new();
    writer.write_i32(1);
    writer.write_u8(7);
    writer.write_u8(0);
    let mut assets = crate::assets::AssetStore::discover(2);
    dispatch_server_message(&mut state, &mut assets, &mut net, &writer.into_message(54));
    assert_eq!(state.player.attack_state.as_ref().unwrap().index_skill, 1);
}

#[test]
fn pending_fatal_hit_waits_for_impact_and_runs_the_source_death_flight() {
    let mut state = fixture();
    state.player.pending_hit = Some(PendingHit {
        damage: 1000,
        critical: true,
        fatal: true,
    });
    let mut net = NetworkSession::new();
    begin_attack(&mut state, 2, 7, Vec::new(), vec![1]);
    for _ in 0..3 {
        tick(&mut state, &mut net);
        assert!(!state.player.dead);
    }
    tick(&mut state, &mut net);
    assert!(state.player.dead);
    assert!(state.player.pending_hit.is_none());
    assert!(state.player.death_flight.is_some());
    advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    assert_eq!(state.player.y, 240);
    assert_eq!(state.player.motion.frame, 23);
    for _ in 0..80 {
        advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    }
    assert_eq!(state.player.y, 240);
    assert!(state.player.death_flight.is_none());
}

#[test]
fn death_flight_keeps_the_seven_tick_launch_then_returns_to_the_server_position() {
    let mut state = fixture();
    start_death(&mut state, 1, 260, 240);
    let mut net = NetworkSession::new();
    advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    assert_eq!((state.player.x, state.player.y), (215, 231));
    assert_eq!(state.player.motion.frame, 23);
    for _ in 0..80 {
        advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    }
    assert_eq!((state.player.x, state.player.y), (260, 240));
    assert!(state.player.death_flight.is_none());
}

#[test]
fn map_transition_removes_projectiles_attacks_particles_and_pending_hits() {
    let mut state = fixture();
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    state.player.pending_hit = Some(PendingHit {
        damage: 1,
        critical: false,
        fatal: false,
    });
    start_dust(&mut state, 1, 200, 240);
    state
        .world_effects
        .push(crate::world_effects::WorldEffect::new(18, 200, 240, 1));
    crate::map_transition::begin_receiving(&mut state);
    assert!(state.player.attack_state.is_none());
    assert!(state.player.pending_hit.is_none());
    assert!(state.dust.iter().all(Option::is_none));
    assert!(state.world_effects.is_empty());
    assert!(state.darts.is_empty());
    assert!(state.arrows.is_empty());
}

#[test]
fn repeated_death_updates_the_server_landing_point_without_restarting_the_launch() {
    let mut state = fixture();
    start_death(&mut state, 1, 260, 240);
    let mut net = NetworkSession::new();
    advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    start_death(&mut state, 1, 280, 240);
    assert_eq!(state.player.death_flight.unwrap().tick, 1);
    for _ in 0..80 {
        advance_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    }
    assert_eq!((state.player.x, state.player.y), (280, 240));
}

#[test]
fn authoritative_damage_packet_does_not_subtract_hp_twice_and_uses_native_effects() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_i32(1);
    writer.write_i64(850);
    writer.write_i64(150);
    writer.write_bool(true);
    writer.write_i8(18);
    dispatch_server_message(
        &mut state,
        &mut crate::assets::AssetStore::discover(2),
        &mut NetworkSession::new(),
        &writer.into_message(56),
    );
    assert_eq!(state.player.hp, 850);
    assert_eq!(state.player.is_injure, 6);
    assert_eq!(state.world_effects[0].id, 18);
    assert_eq!(state.server_effects[0].eff_id, 8);
    assert_eq!(state.fly_texts.len(), 1);
}

#[test]
fn local_pvp_echo_applies_damage_but_does_not_restart_the_attacker() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    begin_attack(&mut state, 1, 7, Vec::new(), vec![2]);
    tick(&mut state, &mut net);
    let mut writer = MessageWriter::new();
    writer.write_i32(1);
    writer.write_u8(7);
    writer.write_u8(1);
    writer.write_i32(2);
    writer.write_u8(1);
    writer.write_u8(0);
    writer.write_i64(150);
    writer.write_bool(false);
    writer.write_bool(false);
    dispatch_server_message(
        &mut state,
        &mut crate::assets::AssetStore::discover(2),
        &mut net,
        &writer.into_message(-60),
    );
    assert_eq!(state.remote_players[&2].hp, 850);
    assert_eq!(state.player.attack_state.as_ref().unwrap().index_skill, 1);
}

#[test]
fn asset_revision_discards_stale_mob_and_native_effect_frame_tables() {
    let mut state = fixture();
    state.world_effect_orders.insert(18, vec![999]);
    state.mob_visuals.get_mut(&0).unwrap().width = 999;
    state.map.mobs.clear();
    let mut assets = crate::assets::AssetStore::standalone(2, std::env::temp_dir());
    crate::mob::sync_visuals(&mut state, &mut assets);
    assert!(state.world_effect_orders.is_empty());
    assert!(state.mob_visuals.is_empty());
    assert!(state.skills.is_empty());
}

#[test]
fn held_mob_pauses_its_attack_until_the_original_status_packet_releases_it() {
    let mut state = fixture();
    state.map.mobs[0].set_attack(1, 200, 240, 24, 24, 100, 0);
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_u8(1);
    writer.write_u8(32);
    writer.write_u8(0);
    writer.write_i32(2);
    crate::status_effects::handle_packet(&mut state, &writer.into_message(-124)).unwrap();
    for _ in 0..20 {
        tick_mobs(&mut state);
    }
    assert_eq!(state.player.hp, 1000);
    assert_eq!(
        state.remote_players[&2].status_effects.holding,
        Some(crate::status_effects::HeldTarget::Mob(0))
    );
    crate::status_effects::handle_packet(&mut state, &Message::new(-124, vec![0, 1, 32, 0]))
        .unwrap();
    assert!(state.remote_players[&2].status_effects.holding.is_none());
    for _ in 0..3 {
        tick_mobs(&mut state);
    }
    assert_eq!(state.player.hp, 900);
}

#[test]
fn sleep_and_blind_use_the_source_effect_ids_and_tick_cadence() {
    let mut state = fixture();
    state.player.status_effects.asleep = true;
    state.map.mobs[0].status_effects.blind = true;
    state.simulation_tick = 9;
    crate::status_effects::tick(&mut state);
    assert!(state.world_effects.is_empty());
    assert!(state.server_effects.is_empty());
    state.simulation_tick = 10;
    crate::status_effects::tick(&mut state);
    assert_eq!(state.world_effects[0].id, 41);
    assert_eq!(state.server_effects[0].eff_id, 113);
    let (x, y) = (state.player.x, state.player.y);
    advance_movement(
        &mut state,
        &mut NetworkSession::new(),
        MovementInput::from_buttons(false, true, true, false, true),
        0.1,
    );
    assert_eq!((state.player.x, state.player.y), (x, y));
}

#[test]
fn protection_refreshes_one_attached_effect_and_removes_it_on_release() {
    let mut state = fixture();
    state.player.status_effects.protection = true;
    for tick in [5, 10, 15] {
        state.simulation_tick = tick;
        crate::status_effects::tick(&mut state);
    }
    assert_eq!(state.world_effects.len(), 1);
    assert_eq!(state.world_effects[0].id, 33);
    assert_eq!(state.world_effects[0].character, Some(1));
    assert_eq!(state.world_effects[0].offset_y, 39);
    state.player.status_effects.protection = false;
    crate::status_effects::tick(&mut state);
    assert!(state.world_effects.is_empty());
}

#[test]
fn freeze_pauses_only_the_affected_actor_and_its_projectile() {
    let mut state = fixture();
    state.map.mobs[0].x = 700;
    state.skills[7].skill_stand[0].arrow_id = 100;
    let mut net = NetworkSession::new();
    begin_attack(&mut state, 1, 7, vec![0], Vec::new());
    tick(&mut state, &mut net);
    state.player.status_effects.freeze(2);
    let life = state.darts[0].life;
    for _ in 0..5 {
        tick(&mut state, &mut net);
    }
    assert_eq!(state.darts[0].life, life);
    assert_eq!(state.player.attack_state.as_ref().unwrap().index_skill, 1);
    state.player.status_effects.frozen_until =
        Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    tick(&mut state, &mut net);
    assert_eq!(state.darts[0].life, life + 2);
    assert_eq!(state.player.attack_state.as_ref().unwrap().index_skill, 2);
}

#[test]
fn freeze_skill_packet_animates_the_caster_without_sending_an_attack() {
    let mut state = fixture();
    let mut skill = state.skills[7].clone();
    skill.id = 42;
    state.skills.resize(49, SkillPaint::default());
    state.skills[42] = skill;
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i32(2);
    writer.write_i16(42);
    writer.write_u8(1);
    writer.write_u8(0);
    writer.write_u8(2);
    writer.write_u8(1);
    writer.write_i32(1);
    writer.write_u8(2);
    crate::status_effects::handle_freeze_skill(&mut state, &writer.into_message(-45)).unwrap();
    assert!(state.player.status_effects.frozen());
    assert!(state.map.mobs[0].status_effects.frozen());
    let (mut net, messages) = NetworkSession::recording();
    for _ in 0..6 {
        tick(&mut state, &mut net);
    }
    assert!(state.remote_players[&2].attack_state.is_none());
    assert!(attack_messages(&messages).is_empty());
}

#[test]
fn clearing_status_and_reviving_remove_old_combat_locks() {
    let mut state = fixture();
    state.player.status_effects.asleep = true;
    state.player.status_effects.protection = true;
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_u8(0);
    writer.write_i32(1);
    crate::status_effects::handle_packet(&mut state, &writer.into_message(-124)).unwrap();
    assert!(!state.player.status_effects.blocks_motion());
    assert!(!state.player.status_effects.protection);
    start_death(&mut state, 1, 200, 240);
    dispatch_server_message(
        &mut state,
        &mut crate::assets::AssetStore::discover(2),
        &mut NetworkSession::new(),
        &Message::new(-16, Vec::new()),
    );
    assert!(!state.player.dead);
    assert_eq!(state.player.hp, 1000);
    assert_eq!(state.player.mp, 500);
    assert!(state.player.death_flight.is_none());
    assert!(!state.player.status_effects.blocks_motion());
}

#[test]
fn all_original_skill_sequences_run_with_the_real_projectile_and_effect_tables() {
    let data =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data/update_data");
    let skills = crate::assets::parse_skills(&std::fs::read(data.join("skill")).unwrap()).unwrap();
    let darts = crate::assets::parse_darts(&std::fs::read(data.join("dart")).unwrap()).unwrap();
    let arrows = crate::assets::parse_arrows(&std::fs::read(data.join("arrow")).unwrap()).unwrap();
    let effects =
        crate::assets::parse_effects(&std::fs::read(data.join("effect")).unwrap()).unwrap();
    for skill in 0..skills.len() {
        for airborne in [false, true] {
            let mut state = fixture();
            state.skills = skills.clone();
            state.darts_info = darts.clone();
            state.arrows_info = arrows.clone();
            state.effects_info = effects.clone();
            if airborne {
                state.player.y -= 60;
            }
            let (mut net, messages) = NetworkSession::recording();
            begin_attack(&mut state, 1, skill as i16, vec![0], Vec::new());
            for _ in 0..1000 {
                tick(&mut state, &mut net);
            }
            assert!(
                attack_messages(&messages).len() <= 1,
                "skill {skill}, airborne={airborne}"
            );
            assert!(state.darts.is_empty(), "skill {skill}, airborne={airborne}");
            assert!(
                state.arrows.is_empty(),
                "skill {skill}, airborne={airborne}"
            );
            assert!(
                state.player.attack_state.is_none(),
                "skill {skill}, airborne={airborne}"
            );
        }
    }
}
