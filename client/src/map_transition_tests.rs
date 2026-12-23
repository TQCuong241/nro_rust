use super::*;
use crate::{
    assets::AssetStore,
    controller::dispatch_server_message,
    gameplay::enter_waypoint,
    input::{MovementInput, step_movement},
    movement::MotionPhase,
    state::{T_BRIDGE, T_SOLIDGROUND, T_TOP},
};
use nro_protocol::MessageWriter;
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn waypoint(enter: bool, offline: bool) -> Waypoint {
    Waypoint {
        min_x: 0,
        max_x: 24,
        min_y: 456,
        max_y: 480,
        is_enter: enter,
        is_offline: offline,
        name: "test gate".to_owned(),
    }
}

fn world() -> GameState {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.screen = ScreenMode::Game;
    state.map.map_id = 0;
    state.map.tmw = 80;
    state.map.tmh = 30;
    state.map.tiles = vec![0; 80 * 30];
    state.map.types = vec![0; 80 * 30];
    for column in 0..80 {
        state.map.types[20 * 80 + column] = T_TOP;
    }
    state.player.x = 100;
    state.player.y = 480;
    state.player.dir = -1;
    state.player.last_sent_x = 100;
    state.player.last_sent_y = 480;
    state.player.motion.reset(100, 480, true);
    state
}

#[test]
fn unsent_map_requests_do_not_lock_controls_or_repeat_until_leaving_the_gate() {
    for (map_id, offline) in [(0, false), (39, false), (0, true)] {
        let mut state = world();
        state.map.map_id = map_id;
        state.player.x = 12;
        let gate = waypoint(false, offline);
        state.map.waypoints.push(gate.clone());
        let mut network = NetworkSession::new();
        check_exit(&mut state, &mut network);
        assert!(!state.map.is_loading);
        assert!(state.transition.started_at.is_none());
        assert_eq!(state.transition.suppressed, Some(gate));
        assert!(state.modal_notice.take().is_some());
        check_exit(&mut state, &mut network);
        assert!(state.modal_notice.is_none());
        state.player.x = 100;
        check_exit(&mut state, &mut network);
        assert!(state.transition.suppressed.is_none());
        state.player.x = 12;
        check_exit(&mut state, &mut network);
        assert!(state.modal_notice.is_some());
    }
}

#[test]
fn unsent_air_drop_is_suppressed_without_arming_a_loading_timeout() {
    let mut state = world();
    state.map.map_id = 48;
    state.player.y = state.map.pixel_height() as i16 - 48;
    let mut network = NetworkSession::new();
    check_exit(&mut state, &mut network);
    assert!(!state.map.is_loading);
    assert!(state.transition.started_at.is_none());
    assert!(state.transition.suppressed_drop);
    state.modal_notice = None;
    check_exit(&mut state, &mut network);
    assert!(state.modal_notice.is_none());
}

#[test]
fn automatic_exit_is_checked_each_logic_tick_and_flushes_position_before_map_request() {
    for fps in [15, 60, 144, 240, 2000] {
        let mut state = world();
        state.map.waypoints.push(waypoint(false, false));
        let (mut net, sent) = NetworkSession::recording();
        for _ in 0..fps {
            step_movement(
                &mut state,
                &mut net,
                MovementInput {
                    horizontal: -1.0,
                    ..Default::default()
                },
                1.0 / fps as f32,
            );
        }
        assert!(state.map.is_loading, "fps={fps}");
        assert!(state.player.x <= 24);
        let packets: Vec<_> = sent.try_iter().collect();
        assert_eq!(
            packets
                .iter()
                .filter(|packet| packet.command == -23)
                .count(),
            1
        );
        let request_index = packets
            .iter()
            .position(|packet| packet.command == -23)
            .unwrap();
        let mut position = packets[request_index - 1].reader();
        let _air = position.read_u8().unwrap();
        assert_eq!(position.read_i16().unwrap(), state.player.x);
    }
}

#[test]
fn enter_gate_requires_confirmation_and_deferred_click_completes_after_walking() {
    let mut state = world();
    let gate = waypoint(true, false);
    state.map.waypoints.push(gate.clone());
    state.player.x = 12;
    let (mut net, sent) = NetworkSession::recording();
    check_exit(&mut state, &mut net);
    assert!(!state.map.is_loading);
    assert!(sent.try_recv().is_err());
    state.player.x = 100;
    state.player.motion.reset(100, 480, true);
    enter_waypoint(&mut state, &mut net, &gate);
    assert!(!state.map.is_loading);
    for _ in 0..100 {
        step_movement(&mut state, &mut net, MovementInput::default(), 0.01);
    }
    assert!(state.map.is_loading);
    assert_eq!(
        sent.try_iter()
            .filter(|packet| packet.command == -23)
            .count(),
        1
    );
}

#[test]
fn primary_action_enters_the_gate_underfoot_before_a_stale_npc_target() {
    for offline in [false, true] {
        let mut state = world();
        state.map.waypoints.push(waypoint(true, offline));
        state.player.x = 12;
        state.target.npc_index = Some(0);
        let (mut net, sent) = NetworkSession::recording();
        crate::gameplay::interact_primary_target(&mut state, &mut net);
        assert!(state.map.is_loading);
        assert_eq!(
            sent.try_iter().last().unwrap().command,
            if offline { -33 } else { -23 }
        );
    }
}

#[test]
fn primary_action_does_not_enter_tutorial_gates_or_steal_real_mob_attacks() {
    for mode in 0..3 {
        let mut state = world();
        state.map.waypoints.push(waypoint(true, false));
        state.player.x = 12;
        match mode {
            0 => {
                state.task = Some(crate::state::TaskInfo {
                    task_id: 0,
                    index: 1,
                    ..Default::default()
                })
            }
            1 => {
                state.target.mob_index = Some(7);
                state.map.mobs.push(crate::state::MobEntity {
                    index: 7,
                    template_id: 1,
                    hp: 100,
                    status: 5,
                    ..Default::default()
                });
            }
            _ => state.player.dead = true,
        }
        let (mut net, sent) = NetworkSession::recording();
        crate::gameplay::interact_primary_target(&mut state, &mut net);
        assert!(!state.map.is_loading);
        assert!(
            sent.try_iter()
                .all(|packet| !matches!(packet.command, -23 | -33))
        );
    }
}

#[test]
fn training_and_offline_gates_send_original_minus_33() {
    for (map_id, offline) in [(39, false), (40, false), (41, false), (0, true)] {
        let mut state = world();
        state.map.map_id = map_id;
        state.player.x = 12;
        let (mut net, sent) = NetworkSession::recording();
        enter_waypoint(&mut state, &mut net, &waypoint(true, offline));
        let packets: Vec<_> = sent.try_iter().collect();
        assert_eq!(packets.last().unwrap().command, -33);
        assert!(packets.iter().all(|packet| packet.command != -23));
    }
}

#[test]
fn air_map_drop_and_upper_vertical_gate_follow_original_special_cases() {
    for map_id in [45, 46, 48] {
        let mut state = world();
        state.map.map_id = map_id;
        state.player.y = state.map.pixel_height() as i16 - 48;
        let (mut net, sent) = NetworkSession::recording();
        check_exit(&mut state, &mut net);
        assert!(state.map.is_loading);
        assert_eq!(sent.try_iter().last().unwrap().command, -23);
    }
    let mut state = world();
    state.map.map_id = 47;
    let gate = Waypoint {
        min_x: 100,
        max_x: 160,
        min_y: 0,
        max_y: 24,
        ..Default::default()
    };
    assert!(reached(&state.map, &gate, 120, 10));
    assert!(!reached(&state.map, &gate, 100, 10));
    assert!(!reached(&state.map, &gate, 120, 25));
}

#[test]
fn air_map_45_keeps_right_side_time_chamber_portals_visible_and_reachable() {
    let mut state = world();
    state.map.map_id = 45;
    let upper = Waypoint {
        min_x: 696,
        min_y: 216,
        max_x: 720,
        max_y: 240,
        is_enter: false,
        is_offline: false,
        name: "Phòng tập thời gian".to_owned(),
    };
    let lower = Waypoint {
        min_x: 696,
        min_y: 264,
        max_x: 720,
        max_y: 288,
        is_enter: false,
        is_offline: false,
        name: "Phòng tập thời gian".to_owned(),
    };
    let bottom_drop = Waypoint {
        min_x: 24,
        min_y: 552,
        max_x: 696,
        max_y: 576,
        is_enter: true,
        is_offline: false,
        name: "Tháp Karin".to_owned(),
    };
    assert!(visible(45, 0, &upper));
    assert!(visible(45, 0, &lower));
    assert!(!visible(45, 0, &bottom_drop));
    assert!(reached(&state.map, &upper, 708, 228));
    assert!(!reached(&state.map, &upper, 708, 200));
    assert!(reached(&state.map, &lower, 708, 276));
}

#[test]
fn rejected_gate_unlocks_controls_and_does_not_spam_retry_until_player_leaves() {
    let mut state = world();
    state.map.waypoints.push(waypoint(false, false));
    state.player.x = 12;
    let (mut net, sent) = NetworkSession::recording();
    check_exit(&mut state, &mut net);
    assert!(state.map.is_loading);
    rejected(&mut state);
    assert!(!state.map.is_loading);
    for _ in 0..20 {
        check_exit(&mut state, &mut net);
    }
    assert_eq!(
        sent.try_iter()
            .filter(|packet| packet.command == -23)
            .count(),
        1
    );
    state.player.x = 100;
    check_exit(&mut state, &mut net);
    state.player.x = 12;
    check_exit(&mut state, &mut net);
    assert!(state.map.is_loading);
    assert_eq!(
        sent.try_iter()
            .filter(|packet| packet.command == -23)
            .count(),
        1
    );
}

#[test]
fn cold_map_waits_for_template_then_unlocks_and_acknowledges_after_valid_decode() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("cuongbro-map-test-{stamp}"));
    let mut assets = AssetStore::standalone(2, &root);
    let mut state = world();
    let (mut net, sent) = NetworkSession::recording();
    let mut info = MessageWriter::new();
    info.write_u8(7);
    info.write_i8(1);
    info.write_i8(5);
    info.write_i8(4);
    info.write_i8(0);
    info.write_utf("New map").unwrap();
    info.write_i8(1);
    info.write_i16(100);
    info.write_i16(96);
    for _ in 0..5 {
        info.write_u8(0);
    }
    info.write_u16(0);
    info.write_u16(0);
    info.write_i8(0);
    dispatch_server_message(&mut state, &mut assets, &mut net, &info.into_message(-24));
    assert!(state.map.is_loading);
    assert!(state.pending_map_info.is_some());
    assert_eq!(sent.try_recv().unwrap().payload, vec![10, 7]);
    let mut template = MessageWriter::new();
    template.write_u8(10);
    template.write_bytes(&[2, 2, 0, 0, 1, 1]);
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &template.into_message(-28),
    );
    assert!(!state.map.is_loading);
    assert!(state.pending_map_info.is_none());
    assert_eq!((state.player.x, state.player.y), (100, 96));
    assert_eq!(state.player.motion.phase, MotionPhase::Falling);
    assert_eq!(state.player.motion.render_position(100, 96), (100.0, 96.0));
    assert_eq!(sent.try_recv().unwrap().command, -39);
    assert_eq!(
        assets.load_local_tile_map_data(7).unwrap(),
        vec![2, 2, 0, 0, 1, 1]
    );
    assets.map_version = 1;
    assert!(assets.load_local_tile_map_data(7).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn floor_queries_do_not_treat_background_or_bridge_flags_as_character_support() {
    let mut state = world();
    state.map.types[10 * 80 + 4] = T_BRIDGE;
    state.map.types[12 * 80 + 4] = T_SOLIDGROUND;
    assert_eq!(state.map.find_ground_y(100, 200), Some(480));
    assert_eq!(state.map.landing_between(100, 200.0, 500.0), Some(480));
    assert!(!state.map.is_standable_pixel(100, 240));
    let before = (state.map.tmw, state.map.tmh, state.map.tiles.clone());
    assert!(state.map.apply_tile_grid(&[80, 30, 1], &[]).is_err());
    assert_eq!((state.map.tmw, state.map.tmh, state.map.tiles), before);
}

#[test]
fn timed_out_map_body_disconnects_instead_of_leaving_a_partial_map_locked() {
    let mut state = world();
    let (mut network, _requests) = NetworkSession::local();
    begin_receiving(&mut state);
    state.pending_map_info = Some(vec![1, 2, 3]);
    state.transition.started_at = Some(Instant::now() - MAP_LOAD_TIMEOUT);
    update(&mut state, &mut network);
    assert_eq!(state.screen, ScreenMode::Login);
    assert!(!state.map.is_loading);
    assert!(state.transition.started_at.is_none());
    assert!(state.pending_map_info.is_none());
    assert!(state.modal_notice.is_some());
    assert!(!network.is_connected());
}

#[test]
fn timed_out_map_request_releases_input_without_repeating_the_gate() {
    let mut state = world();
    state.player.x = 12;
    state.map.waypoints.push(waypoint(false, false));
    let (mut network, sent) = NetworkSession::recording();
    check_exit(&mut state, &mut network);
    state.transition.started_at = Some(Instant::now() - MAP_LOAD_TIMEOUT);
    update(&mut state, &mut network);
    assert!(!state.map.is_loading);
    assert!(state.modal_notice.is_some());
    check_exit(&mut state, &mut network);
    assert_eq!(
        sent.try_iter()
            .filter(|packet| packet.command == -23)
            .count(),
        1
    );
}

#[test]
fn rejected_air_map_drop_does_not_reenter_forever_without_a_rectangular_waypoint() {
    let mut state = world();
    state.map.map_id = 48;
    state.player.y = state.map.pixel_height() as i16 - 48;
    let (mut network, sent) = NetworkSession::recording();
    check_exit(&mut state, &mut network);
    rejected(&mut state);
    for _ in 0..100 {
        check_exit(&mut state, &mut network);
    }
    assert_eq!(
        sent.try_iter()
            .filter(|packet| packet.command == -23)
            .count(),
        1
    );
    assert!(!state.map.is_loading);
}

#[test]
fn clicking_npc_near_enter_gate_talks_to_npc_without_warping() {
    let mut state = world();
    state.map.waypoints.push(waypoint(true, false));
    state.map.npcs.push(crate::state::NpcEntity {
        index: 0,
        status: 1,
        x: 36,
        y: 480,
        template_id: 21,
        avatar: 0,
    });
    state.player.x = 12;
    state.player.y = 480;
    state.target.npc_index = Some(0);
    let (mut network, sent) = NetworkSession::recording();
    crate::gameplay::interact_primary_target_skip_waypoint(&mut state, &mut network);
    assert!(!state.map.is_loading);
    let commands: Vec<i8> = sent.try_iter().map(|packet| packet.command).collect();
    assert!(!commands.contains(&-23));
    assert!(commands.contains(&crate::protocol::build_open_npc(21).command));
}

#[test]
fn flying_up_into_karin_tower_and_kami_lookout_ascends_and_lands_on_platform() {
    for map_id in [45_i32, 46_i32] {
        let mut state = world();
        state.map.map_id = map_id;
        state.map.tmw = 30;
        state.map.tmh = 25;
        state.map.types = vec![0; 30 * 25];
        for col in 9..=20 {
            state.map.types[17 * 30 + col] = T_TOP;
        }
        state.player.x = 396;
        state.player.y = 550;
        state.player.motion.reset(396, 550, false);
        state.player.motion.start_air_map_fly_up();
        let (mut network, sent) = NetworkSession::recording();
        for _ in 0..80 {
            step_movement(&mut state, &mut network, MovementInput::default(), 0.01);
        }
        assert!(
            !state.map.is_loading,
            "air map {map_id} should not immediately drop player back down"
        );
        assert!(!state.player.motion.fly_up);
        assert_eq!(state.player.y, 408);
        assert_eq!(
            sent.try_iter()
                .filter(|packet| packet.command == -23)
                .count(),
            0
        );
    }
}
