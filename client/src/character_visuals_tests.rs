use super::*;
use crate::{
    network::NetworkSession,
    special_skills,
    state::{LearnedSkill, RemotePlayer, ScreenMode, T_TOP},
};
use nro_protocol::MessageWriter;

fn fixture() -> GameState {
    let mut state = GameState::new("visual-test".into(), 14445);
    state.screen = ScreenMode::Game;
    state.player.id = 1;
    state.player.x = 240;
    state.player.y = 240;
    state.player.dir = 1;
    state.player.gender = 0;
    state.player.mp = 500;
    state.player.max_mp = 500;
    state.player.stamina = 100;
    state.player.speed = 4;
    state.map.tmw = 40;
    state.map.tmh = 20;
    state.map.types = vec![0; 800];
    state.map.types[400..440].fill(T_TOP);
    state.player.motion.reset(240, 240, true);
    state.remote_players.insert(
        2,
        RemotePlayer {
            id: 2,
            x: 400,
            y: 240,
            gender: 1,
            ..Default::default()
        },
    );
    state
}

#[test]
fn short_accessory_ids_request_native_sprite_frames_once() {
    let mut state = fixture();
    state.player.bag = 31;
    state.remote_players.get_mut(&2).unwrap().bag = 31;
    let (mut net, sent) = NetworkSession::recording();
    request_bag_images(&mut state, &mut net);
    request_bag_images(&mut state, &mut net);
    assert_eq!(sent.try_recv().unwrap(), Message::new(-63, vec![31]));
    assert!(sent.try_recv().is_err());
}

#[test]
fn bag_update_keeps_unsigned_id_and_selects_native_status_frames_then_removes_accessory() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_i32(1);
    writer.write_u8(201);
    handle_bag(&mut state, &writer.into_message(-64)).unwrap();
    tick(&mut state);
    assert_eq!(state.player.bag, 201);
    let effect = state
        .world_effects
        .iter()
        .find(|effect| effect.bag_accessory)
        .unwrap();
    assert!(effect.status_driven && effect.infinite && effect.attached);
    assert_eq!(effect.layer, Some(2));
    state.world_effect_orders.insert(201, vec![0, 1, 2, 3]);
    let mut rows = vec![vec![0, 1]; 16];
    rows[2] = vec![2, 3];
    state.world_effect_status_orders.insert(201, rows);
    let (mut net, _) = NetworkSession::recording();
    crate::combat_runtime::tick(&mut state, &mut net);
    assert_eq!(
        state
            .world_effects
            .iter()
            .find(|effect| effect.bag_accessory)
            .unwrap()
            .frame,
        0
    );
    state.player.motion.phase = crate::movement::MotionPhase::Running;
    crate::combat_runtime::tick(&mut state, &mut net);
    assert_eq!(
        state
            .world_effects
            .iter()
            .find(|effect| effect.bag_accessory)
            .unwrap()
            .frame,
        3
    );
    state.player.bag = 255;
    tick(&mut state);
    assert!(
        !state
            .world_effects
            .iter()
            .any(|effect| effect.bag_accessory)
    );
}

#[test]
fn shop_preview_bag_requests_images_and_syncs_world_effect_until_shop_closes() {
    let mut state = fixture();
    state.active_panel = crate::state::ActivePanel::Shop;
    state.player.bag = 255;

    // Preview a short flag_bag (< 201) such as #1814 Vạn Hồn Phiên (part 144).
    state.shop_preview.bag = Some(144);
    let (mut net, sent) = NetworkSession::recording();
    request_bag_images(&mut state, &mut net);
    assert_eq!(sent.try_recv().unwrap(), Message::new(-63, vec![144]));

    // Switch preview to a world-effect wing (>= 201) -> spawns attached bag effect.
    state.shop_preview.bag = Some(205);
    tick(&mut state);
    assert!(state
        .world_effects
        .iter()
        .any(|effect| effect.bag_accessory && effect.id == 205));

    // Closing Shop clears the preview and removes the temporary wing effect.
    state.active_panel = crate::state::ActivePanel::None;
    tick(&mut state);
    assert!(!state.shop_preview.is_active());
    assert!(!state
        .world_effects
        .iter()
        .any(|effect| effect.bag_accessory));
}

fn action(action: u8, id: i32, duration: Option<i16>) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.write_i32(id);
    writer.write_i16(50);
    if let Some(duration) = duration {
        writer.write_i16(duration);
    }
    writer.into_message(-45)
}

#[test]
fn pet_follower_preserves_integer_camera_residuals_and_three_tick_animation() {
    let mut pet = PetFollower::new(100);
    let mut positions = Vec::new();
    for tick in 0..6 {
        pet.update(tick, 240, 240, 1, 1000);
        positions.push((pet.x, pet.y, pet.frame));
    }
    assert_eq!(
        positions,
        [
            (55, 50, 0),
            (96, 87, 0),
            (127, 115, 0),
            (150, 137, 1),
            (168, 152, 1),
            (181, 164, 1)
        ]
    );
    pet.update(6, 240, 240, -1, 1000);
    assert_eq!((pet.x, pet.y, pet.frame), (200, 173, 2));
    assert_eq!(pet.paint_y(6), 177);
}

#[test]
fn follower_packets_accept_legacy_and_custom_layouts_and_removal_effect() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_i32(1);
    writer.write_u8(1);
    writer.write_i16(100);
    handle_follower(&mut state, &writer.into_message(31)).unwrap();
    assert_eq!(
        state.player.visuals.follower.as_ref().unwrap().frames,
        [0, 1, 2, 1]
    );
    let mut writer = MessageWriter::new();
    writer.write_i32(2);
    writer.write_u8(1);
    writer.write_i16(101);
    writer.write_i8(1);
    writer.write_u8(3);
    writer.write_bytes(&[2, 1, 0]);
    writer.write_i16(24);
    writer.write_i16(32);
    handle_follower(&mut state, &writer.into_message(31)).unwrap();
    let pet = state.remote_players[&2].visuals.follower.as_ref().unwrap();
    assert!(pet.custom);
    assert_eq!((pet.width, pet.height), (24, 32));
    tick(&mut state);
    let mut writer = MessageWriter::new();
    writer.write_i32(2);
    writer.write_u8(0);
    handle_follower(&mut state, &writer.into_message(31)).unwrap();
    assert!(state.remote_players[&2].visuals.follower.is_none());
    assert_eq!(state.server_effects.last().unwrap().eff_id, 60);
}

#[test]
fn body_packets_apply_only_supplied_parts_and_unlock_monkey_charge() {
    let mut state = fixture();
    state.player.skills.push(LearnedSkill {
        template_id: 13,
        skill_id: 90,
        mana_use: 100,
        cooldown_ms: 120_000,
        ..Default::default()
    });
    let (mut net, packets) = NetworkSession::recording();
    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert_eq!(packets.try_recv().unwrap(), crate::protocol::build_select_skill(13));
    assert!(matches!(
        nro_services::decode_request(packets.try_recv().unwrap()).unwrap(),
        nro_services::ClientRequest::SkillNotFocus { status: 6, skill_id: 13, .. }
    ));
    assert_eq!(state.player.mp, 500);
    assert!(state.player.skills[0].last_used.is_none());
    let charge = state.player.visuals.charge.as_mut().unwrap();
    charge.started -= charge.duration;
    special_skills::tick(&mut state, &mut net);
    assert!(state.player.visuals.charge.is_none());
    assert!(state.player.skills[0].last_used.is_none());

    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert!(state.player.visuals.charge.is_some());
    let mut writer = MessageWriter::new();
    writer.write_u8(6);
    writer.write_i32(1);
    writer.write_i16(90);
    special_skills::handle_packet(&mut state, &writer.into_message(-45)).unwrap();
    assert!(state.player.skills[0].last_used.is_some());
    let old_body = state.player.body;
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i32(1);
    writer.write_i16(10);
    writer.write_i16(-1);
    writer.write_i16(12);
    writer.write_i8(1);
    handle_body(&mut state, &writer.into_message(-90)).unwrap();
    assert_eq!(
        (state.player.head, state.player.body, state.player.leg),
        (10, old_body, 12)
    );
    assert!(state.player.visuals.masked);
    assert_eq!(state.player.visuals.monkey, 1);
    assert!(state.player.visuals.charge.is_none());
    let mut writer = MessageWriter::new();
    writer.write_i8(-1);
    writer.write_i32(1);
    handle_body(&mut state, &writer.into_message(-90)).unwrap();
    assert!(!state.player.visuals.masked);
    assert_eq!(state.player.visuals.monkey, 0);
}

#[test]
fn aura_waits_fifteen_hundred_milliseconds_after_movement() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_u8(4);
    writer.write_i32(1);
    writer.write_i16(0);
    writer.write_i8(1);
    handle_aura(&mut state, &writer.into_message(127)).unwrap();
    assert!(state.player.visuals.aura_visible());
    state.player.motion.phase = crate::movement::MotionPhase::Running;
    tick(&mut state);
    assert!(!state.player.visuals.aura_visible());
    state.player.motion.phase = crate::movement::MotionPhase::Standing;
    tick(&mut state);
    assert!(!state.player.visuals.aura_visible());
    state.player.visuals.aura_ready = Some(Instant::now() - Duration::from_secs(1));
    tick(&mut state);
    assert!(state.player.visuals.aura_visible());
    assert!(state.dust.iter().all(Option::is_some));
}

#[test]
fn recovery_sends_one_server_tick_and_movement_cancels_exactly_once() {
    let mut state = fixture();
    state.player.skills.push(LearnedSkill {
        template_id: 8,
        skill_id: 60,
        ..Default::default()
    });
    let (mut net, packets) = NetworkSession::recording();
    special_skills::try_activate(&mut state, &mut net, None, None);
    state.player.visuals.recovering = Some(Instant::now() - Duration::from_secs(2));
    special_skills::tick(&mut state, &mut net);
    assert_eq!(state.player.motion.frame, 17);
    assert_eq!(state.player.mp, 500);
    for _ in 0..3 {
        crate::movement::advance_movement(
            &mut state,
            &mut net,
            crate::input::MovementInput {
                horizontal: 1.0,
                ..Default::default()
            },
            0.01,
        );
    }
    let actions: Vec<_> = packets
        .try_iter()
        .filter(|packet| packet.command == -45)
        .map(|packet| packet.payload[0])
        .collect();
    assert_eq!(actions, [1, 2, 3]);
    assert!(state.player.visuals.recovering.is_none());
    assert!(state.player.x > 240);
}

#[test]
fn charge_packets_lock_motion_use_source_frames_and_cancel_cleanly() {
    let mut state = fixture();
    special_skills::handle_packet(&mut state, &action(4, 1, Some(5000))).unwrap();
    special_skills::handle_packet(&mut state, &action(4, 2, Some(5000))).unwrap();
    let (mut net, _) = NetworkSession::recording();
    for _ in 0..20 {
        crate::movement::advance_movement(
            &mut state,
            &mut net,
            crate::input::MovementInput {
                horizontal: 1.0,
                ..Default::default()
            },
            0.01,
        );
    }
    assert_eq!(
        (state.player.x, state.player.y, state.player.motion.frame),
        (240, 180, 7)
    );
    assert_eq!(state.remote_players[&2].cf, 12);
    special_skills::tick(&mut state, &mut net);
    assert_eq!(state.player.motion.frame, 32);
    special_skills::handle_packet(&mut state, &action(5, 1, None)).unwrap();
    assert!(!state.player.visuals.blocks_motion());
    assert_eq!(
        state.player.motion.phase,
        crate::movement::MotionPhase::Falling
    );
}

#[test]
fn transformed_attacks_select_the_original_monkey_paint_ids() {
    let mut state = fixture();
    state.player.visuals.monkey = 1;
    crate::combat_runtime::begin_attack(&mut state, 1, 35, vec![], vec![]);
    assert_eq!(
        state
            .player
            .attack_state
            .as_ref()
            .unwrap()
            .animation_paint_id,
        106
    );
    crate::combat_runtime::begin_attack(&mut state, 1, 28, vec![], vec![]);
    assert_eq!(
        state
            .player
            .attack_state
            .as_ref()
            .unwrap()
            .animation_paint_id,
        105
    );
}

#[test]
fn truncated_follower_and_charge_packets_leave_existing_state_untouched() {
    let mut state = fixture();
    for size in 0..6 {
        let mut writer = MessageWriter::new();
        writer.write_i32(1);
        writer.write_u8(1);
        writer.write_i16(100);
        let packet = writer.into_message(31);
        assert!(
            handle_follower(
                &mut state,
                &Message::new(31, packet.payload[..size].to_vec())
            )
            .is_err()
        );
        assert!(state.player.visuals.follower.is_none());
    }
    let packet = action(4, 1, Some(1000));
    let packet = Message::new(-45, packet.payload[..packet.payload.len() - 1].to_vec());
    assert!(special_skills::handle_packet(&mut state, &packet).is_err());
    assert!(state.player.visuals.charge.is_none());
}

#[test]
fn fusion_packet_toggles_blinking_sparkle_and_burst_effects() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_i8(6); // Porata fusion
    writer.write_i32(1);
    handle_fusion(&mut state, &writer.into_message(125)).unwrap();
    assert!(state.player.visuals.is_fused);
    assert!(state.world_effects.iter().any(|e| e.id == 38));
    assert!(state.server_effects.iter().any(|e| e.eff_id == 114 && e.char_id == Some(1)));

    state.server_effects.clear();
    state.simulation_tick = 25;
    tick(&mut state);
    assert_eq!(state.server_effects.len(), 1);
    assert_eq!(state.server_effects[0].eff_id, 114);

    // Unfuse (fusion = 0) stops periodic sparkle
    let mut unfuse = MessageWriter::new();
    unfuse.write_i8(0);
    unfuse.write_i32(1);
    handle_fusion(&mut state, &unfuse.into_message(125)).unwrap();
    assert!(!state.player.visuals.is_fused);
    state.server_effects.clear();
    state.simulation_tick = 50;
    tick(&mut state);
    assert!(state.server_effects.is_empty());
}
