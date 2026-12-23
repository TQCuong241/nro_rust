use super::*;
use crate::state::{RemotePlayer, ScreenMode};
use nro_protocol::MessageWriter;

fn fixture() -> GameState {
    let mut state = GameState::new("transport-test".into(), 14445);
    state.screen = ScreenMode::Game;
    state.map.tmw = 40;
    state.map.tmh = 20;
    state.map.types = vec![0; 800];
    state.map.types[400..440].fill(T_TOP);
    state.player.id = 90001;
    state.player.x = 240;
    state.player.y = 240;
    state.player.gender = 2;
    state.player.motion.reset(240, 240, true);
    state
}

fn packet(id: i32, kind: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(id);
    writer.write_u8(kind);
    writer.into_message(-65)
}

#[test]
fn ship_uses_race_and_original_eleven_tick_landing_before_departure() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    handle_packet(&mut state, &packet(90001, 1)).unwrap();
    assert_eq!(state.transport.ships[0].planet, 2);
    for _ in 0..11 {
        tick(&mut state, &mut net);
    }
    assert!(state.transport.ships[0].ascending);
    assert_eq!(state.transport.ships[0].y, 240);
    assert!(state.transport.lock_ticks > 0);
    tick(&mut state, &mut net);
    assert_eq!(state.transport.lock_ticks, 0);
    assert!(state.transport.ships.is_empty());
    assert!(state.transport.hidden.contains(&90001));
}

#[test]
fn arrival_finds_original_tile_surface_and_releases_actor_after_landing() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    state.player.y = 5;
    arrive(&mut state, 90001, 1);
    assert_eq!(state.transport.ships[0].ground_y, 240);
    assert!(state.transport.hidden.contains(&90001));
    tick(&mut state, &mut net);
    assert_eq!((state.player.x, state.player.y), (240, 211));
    assert_eq!(state.player.motion.phase, MotionPhase::Falling);
    assert!(!state.transport.hidden.contains(&90001));
    assert!(!state.transport.ships[0].head_visible);
}

#[test]
fn special_ship_preserves_hole_eighty_tick_tail_and_landing_shock_once() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    handle_packet(&mut state, &packet(90001, 3)).unwrap();
    assert_eq!(state.transport.ships[0].ground_y, 244);
    for _ in 0..31 {
        tick(&mut state, &mut net);
    }
    assert!(state.transport.ships[0].ascending);
    assert_eq!(
        state
            .server_effects
            .iter()
            .filter(|effect| effect.eff_id == 92)
            .count(),
        1
    );
    assert_eq!(state.screen_shock, 10);
    for _ in 0..80 {
        tick(&mut state, &mut net);
    }
    assert_eq!(state.transport.ships[0].y, -80);
    assert!(state.transport.ships[0].hole);
    tick(&mut state, &mut net);
    assert!(state.transport.ships.is_empty());
}

#[test]
fn full_remote_ids_and_flash_hide_show_do_not_touch_local_actor() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    state.remote_players.insert(
        90002,
        RemotePlayer {
            id: 90002,
            x: 360,
            y: 240,
            ..Default::default()
        },
    );
    handle_packet(&mut state, &packet(90002, 2)).unwrap();
    assert!(state.transport.hidden.contains(&90002));
    assert!(!state.transport.blocks_actor(90001, true));
    assert_eq!(
        (state.world_effects[0].id, state.world_effects[0].loops),
        (107, 15)
    );
    arrive(&mut state, 90002, 2);
    assert!(!state.transport.hidden.contains(&90002));
    assert_eq!(state.world_effects[1].loops, 10);
    handle_packet(&mut state, &packet(90002, 1)).unwrap();
    for _ in 0..12 {
        tick(&mut state, &mut net);
    }
    assert!(!state.remote_players.contains_key(&90002));
    assert_eq!(state.player.id, 90001);
}

#[test]
fn deferred_messages_resume_in_order_and_disconnect_drops_the_queue() {
    let mut state = fixture();
    let mut assets =
        AssetStore::standalone(2, std::env::temp_dir().join("cuongbro-transport-test"));
    let mut net = NetworkSession::new();
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &packet(90001, 1),
    );
    for text in ["first", "second"] {
        let mut writer = MessageWriter::new();
        writer.write_utf(text).unwrap();
        crate::controller::dispatch_server_message(
            &mut state,
            &mut assets,
            &mut net,
            &writer.into_message(-26),
        );
    }
    assert_eq!(state.transport.pending.len(), 2);
    assert!(state.modal_notice.is_none());
    for _ in 0..12 {
        tick(&mut state, &mut net);
    }
    crate::controller::dispatch_queued(&mut state, &mut assets, &mut net);
    assert_eq!(state.modal_notice.as_deref(), Some("second"));
    assert!(state.transport.pending.is_empty());
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &packet(90001, 2),
    );
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &packet(90001, 1),
    );
    assert_eq!(state.transport.pending.len(), 1);
    crate::login::connection_failed(&mut state, "test disconnect");
    assert!(state.transport.pending.is_empty());
    assert!(!state.transport.blocks_actor(90001, true));
}

#[test]
fn controls_and_gates_remain_blocked_but_timeout_never_traps_the_player() {
    let mut state = fixture();
    let mut net = NetworkSession::new();
    handle_packet(&mut state, &packet(90001, 2)).unwrap();
    crate::input::step_movement(
        &mut state,
        &mut net,
        crate::input::MovementInput {
            horizontal: 1.0,
            jump: true,
            ..Default::default()
        },
        0.01,
    );
    assert_eq!((state.player.x, state.player.y), (240, 240));
    crate::map_transition::request(&mut state, &mut net, None);
    assert!(!state.map.is_loading);
    for _ in 0..500 {
        tick(&mut state, &mut net);
    }
    assert!(!state.transport.blocks_actor(90001, true));
    state.clear_combat_entities();
    assert!(state.transport.ships.is_empty());
    assert!(state.transport.hidden.is_empty());
}

#[test]
fn truncated_and_zero_transport_messages_do_not_mutate_runtime() {
    let mut state = fixture();
    let mut writer = MessageWriter::new();
    writer.write_i32(90001);
    assert!(handle_packet(&mut state, &writer.into_message(-65)).is_err());
    handle_packet(&mut state, &packet(90001, 0)).unwrap();
    assert_eq!(state.transport.lock_ticks, 0);
    assert!(state.transport.ships.is_empty());
}

fn time_transport_packet(max_time: i16, kind: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(max_time);
    writer.write_i8(kind);
    writer.into_message(-105)
}

#[test]
fn calick_time_transport_flow_completes_and_skips_redundant_departure_lock() {
    let mut state = fixture();
    let mut assets =
        AssetStore::standalone(2, std::env::temp_dir().join("cuongbro-calick-time-test"));
    let mut net = NetworkSession::new();

    // Server sends [-65, -105] when selecting "Đi đến Tương lai"
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &packet(90001, 1),
    );
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &time_transport_packet(60, 0),
    );
    assert!(state.transport.time_transport.is_none());
    assert_eq!(state.transport.pending.len(), 1);

    // Finish departure ship animation -> queued -105 dispatches and opens time transport
    for _ in 0..12 {
        tick(&mut state, &mut net);
    }
    crate::controller::dispatch_queued(&mut state, &mut assets, &mut net);
    let tt = state
        .transport
        .time_transport
        .as_ref()
        .expect("time transport should be active");
    assert_eq!(tt.transport_type, 0);
    assert!(!tt.sent_complete);
    assert_eq!(state.transport.lock_ticks, 0);

    // Fast-forward or wait out duration -> sends -105 CompleteTransport once
    for _ in 0..270 {
        tick(&mut state, &mut net);
    }
    assert!(
        state
            .transport
            .time_transport
            .as_ref()
            .expect("waiting for map arrival")
            .sent_complete
    );

    // Server completion reply sends -65 right before -22/-24: must NOT re-lock queue
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &packet(90001, 1),
    );
    assert_eq!(state.transport.lock_ticks, 0);
    assert!(state.transport.pending.is_empty());

    // Map arrival clears time transport cleanly
    state.clear_combat_entities();
    assert!(state.transport.time_transport.is_none());
    assert!(!state.transport.blocks_actor(90001, true));
}

#[test]
fn time_transport_safety_timeout_and_rejection_notice_clear_overlay() {
    let mut state = fixture();
    let mut assets =
        AssetStore::standalone(2, std::env::temp_dir().join("cuongbro-calick-timeout-test"));
    let mut net = NetworkSession::new();
    handle_time_transport(&mut state, &time_transport_packet(60, 0)).unwrap();
    speed_up_time_transport(&mut state, &mut net);
    assert!(state.transport.time_transport.as_ref().unwrap().sent_complete);

    // Server notice while waiting clears overlay immediately
    let mut writer = MessageWriter::new();
    writer.write_utf("Bản đồ đến hiện không khả dụng").unwrap();
    crate::controller::dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &writer.into_message(-25),
    );
    assert!(state.transport.time_transport.is_none());
    assert!(!state.transport.blocks_actor(90001, true));

    // Safety timeout if server never replies
    handle_time_transport(&mut state, &time_transport_packet(5, 2)).unwrap();
    speed_up_time_transport(&mut state, &mut net);
    for _ in 0..850 {
        tick(&mut state, &mut net);
    }
    assert!(state.transport.time_transport.is_none());
    assert!(!state.transport.blocks_actor(90001, true));
}
