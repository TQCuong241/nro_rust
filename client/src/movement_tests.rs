use super::*;

fn flat_world() -> GameState {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.screen = ScreenMode::Game;
    state.mod_config.cross_terrain = false;
    state.map.tmw = 200;
    state.map.tmh = 40;
    state.map.types = vec![0; 8000];
    for column in 0..200 {
        state.map.types[20 * 200 + column] = T_TOP;
    }
    state.player.x = 1000;
    state.player.y = 480;
    state.player.last_sent_x = 1000;
    state.player.last_sent_y = 480;
    state.player.speed = 4;
    state.player.dir = 1;
    state.player.mp = 80;
    state.player.motion.reset(1000, 480, true);
    state
}

fn tick(state: &mut GameState, input: MovementInput) {
    advance_movement(state, &mut NetworkSession::new(), input, 0.01);
}

fn arrows(left: bool, right: bool, up: bool) -> MovementInput {
    MovementInput::from_buttons(left, right, up, false, false)
}

#[test]
fn pc_fixed_update_matches_at_60_through_2000_render_fps() {
    for fps in [60, 100, 144, 240, 1000, 2000] {
        for (input, expected_x) in [
            (arrows(false, true, false), 1396),
            (arrows(true, false, false), 608),
        ] {
            let mut state = flat_world();
            let mut net = NetworkSession::new();
            for _ in 0..fps {
                advance_movement(&mut state, &mut net, input, 1.0 / fps as f32);
            }
            assert_eq!(state.player.motion.ticks, 100, "fps={fps}");
            assert_eq!(state.player.x, expected_x, "fps={fps}");
            assert_eq!(state.player.y, 480);
        }
    }
}

#[test]
fn running_decelerates_by_one_per_fixed_tick_after_release() {
    let mut state = flat_world();
    tick(&mut state, arrows(false, true, false));
    let start = state.player.x;
    for (displacement, velocity) in [(4, 3), (7, 2), (9, 1), (10, 0)] {
        tick(&mut state, MovementInput::default());
        assert_eq!(state.player.x, start + displacement);
        assert_eq!(state.player.motion.vx, velocity);
    }
    tick(&mut state, MovementInput::default());
    assert_eq!(state.player.motion.phase, MotionPhase::Standing);
    assert_eq!(state.player.x, start + 10);
}

#[test]
fn tap_jump_uses_integer_gravity_and_original_apex_snap() {
    let mut state = flat_world();
    tick(
        &mut state,
        MovementInput {
            jump: true,
            ..Default::default()
        },
    );
    assert_eq!(state.player.y, 480);
    assert_eq!(state.player.motion.vy, -10);
    for offset in 0..9 {
        tick(&mut state, MovementInput::default());
        assert_eq!(state.player.motion.vy, -9 + offset);
    }
    assert_eq!(state.player.y, 426);
    tick(&mut state, MovementInput::default());
    assert_eq!(state.player.y, 420);
    assert_eq!(state.player.motion.phase, MotionPhase::Flying);
}

#[test]
fn held_jump_boost_requires_mp_and_preserves_csharp_velocity_trace() {
    for (mp, last_velocity) in [(80, -7), (0, -3)] {
        let mut state = flat_world();
        state.player.mp = mp;
        for expected in [-10, -9, -8, -7, -6, -5, -4, last_velocity] {
            tick(&mut state, arrows(false, false, true));
            assert_eq!(state.player.motion.vy, expected);
        }
    }
}

#[test]
fn walls_use_side_flags_and_character_half_width() {
    let mut right = flat_world();
    right.player.x = 110;
    right.player.motion.phase = MotionPhase::Running;
    right.player.motion.vx = 4;
    right.map.types[19 * 200 + 5] = T_LEFT;
    tick(&mut right, MovementInput::default());
    assert_eq!(right.player.x, 109);
    assert_eq!(right.player.motion.phase, MotionPhase::Standing);
    let mut left = flat_world();
    left.player.x = 131;
    left.player.dir = -1;
    left.player.motion.phase = MotionPhase::Running;
    left.player.motion.vx = -4;
    left.map.types[19 * 200 + 4] = T_RIGHT;
    tick(&mut left, MovementInput::default());
    assert_eq!(left.player.x, 131);
    assert_eq!(left.player.motion.vx, 0);
}

#[test]
fn water_halves_running_speed_with_signed_integer_shift() {
    for (velocity, displacement) in [(4, 2), (-3, -2)] {
        let mut state = flat_world();
        state.map.types[19 * 200 + 41] = T_WATERFLOW;
        state.player.motion.phase = MotionPhase::Running;
        state.player.motion.vx = velocity;
        tick(&mut state, MovementInput::default());
        assert_eq!(state.player.x, 1000 + displacement);
    }
}

#[test]
fn hitting_a_ceiling_clears_held_jump_until_release() {
    let mut state = flat_world();
    state.map.types[19 * 200 + 41] = T_BOTTOM;
    tick(&mut state, arrows(false, false, true));
    tick(&mut state, arrows(false, false, true));
    assert_eq!(state.player.motion.phase, MotionPhase::Falling);
    assert_eq!(state.player.motion.vy, 1);
    tick(&mut state, arrows(false, false, true));
    assert_eq!(state.player.motion.phase, MotionPhase::Standing);
    tick(&mut state, MovementInput::default());
    tick(&mut state, arrows(false, false, true));
    assert_eq!(state.player.motion.phase, MotionPhase::Jumping);
}

#[test]
fn falling_caps_at_eight_and_lands_on_the_tile_surface() {
    let mut state = flat_world();
    state.player.y = 100;
    state.player.motion.reset(1000, 100, false);
    for _ in 0..10 {
        tick(&mut state, MovementInput::default());
    }
    assert_eq!(state.player.motion.vy, 8);
    for _ in 0..60 {
        tick(&mut state, MovementInput::default());
    }
    assert_eq!(state.player.y, 480);
    assert_eq!(state.player.motion.phase, MotionPhase::Standing);
}

#[test]
fn unsupported_idle_character_falls_to_real_surface_instead_of_standing_in_air() {
    let mut state = flat_world();
    state.player.y = 408;
    state.player.motion.reset(1000, 408, true);
    for _ in 0..80 {
        tick(&mut state, MovementInput::default());
    }
    assert_eq!(state.player.y, 480);
    assert_eq!(state.player.motion.phase, MotionPhase::Standing);
    assert_eq!(
        state.player.motion.render_position(1000, 480),
        (1000.0, 480.0)
    );
    for _ in 0..100 {
        tick(&mut state, MovementInput::default());
    }
    assert_eq!(state.player.y, 480);
}

#[test]
fn jump_press_between_fixed_ticks_is_not_lost() {
    let mut state = flat_world();
    let mut net = NetworkSession::new();
    advance_movement(
        &mut state,
        &mut net,
        MovementInput {
            jump: true,
            ..Default::default()
        },
        0.001,
    );
    assert_eq!(state.player.motion.ticks, 0);
    advance_movement(&mut state, &mut net, MovementInput::default(), 0.009);
    assert_eq!(state.player.motion.ticks, 1);
    assert_eq!(state.player.motion.phase, MotionPhase::Jumping);
}

#[test]
fn frame_hitches_execute_the_same_fixed_steps_and_are_bounded() {
    let input = arrows(false, true, false);
    let mut hitch = flat_world();
    advance_movement(&mut hitch, &mut NetworkSession::new(), input, 0.3);
    let mut regular = flat_world();
    for _ in 0..30 {
        tick(&mut regular, input);
    }
    assert_eq!(hitch.player.motion.ticks, 30);
    assert_eq!(hitch.player.x, regular.player.x);
    advance_movement(&mut hitch, &mut NetworkSession::new(), input, 50.0);
    assert_eq!(hitch.player.motion.ticks, 63);
}

#[test]
fn move_packets_follow_threshold_and_optional_y_rules() {
    let mut state = flat_world();
    state.player.x += 69;
    assert!(position_update(&mut state.player, &state.map, false).is_none());
    state.player.x += 1;
    let packet = position_update(&mut state.player, &state.map, false).unwrap();
    assert_eq!(packet.command, -7);
    assert_eq!(packet.payload.len(), 3);
    assert_eq!(packet.payload[0], 0);
    assert!(position_update(&mut state.player, &state.map, true).is_none());
    state.player.y -= 1;
    let packet = position_update(&mut state.player, &state.map, true).unwrap();
    assert_eq!(packet.payload.len(), 5);
    assert_eq!(packet.payload[0], 1);
    state.player.y += 80;
    assert!(position_update(&mut state.player, &state.map, false).is_none());
    state.player.motion.phase = MotionPhase::Falling;
    state.player.x += 100;
    assert!(position_update(&mut state.player, &state.map, false).is_none());
    state.map.is_loading = true;
    assert!(position_update(&mut state.player, &state.map, true).is_none());
}

#[test]
fn click_to_fly_from_ground_ascends_instead_of_dropping_back_to_floor() {
    let mut state = flat_world();
    crate::gameplay::move_to(&mut state, 1000, 300, false);
    for _ in 0..45 {
        tick(&mut state, MovementInput::default());
    }
    assert!(
        state.player.y <= 316,
        "expected player to fly up near y=300, got y={}",
        state.player.y
    );
}

#[test]
fn diagonal_flight_allows_horizontal_steering_while_ascending() {
    let mut state = flat_world();
    state.player.y = 300;
    state.player.motion.reset(1000, 300, false);
    state.player.motion.phase = MotionPhase::Flying;
    tick(&mut state, arrows(false, true, true));
    assert_eq!(state.player.motion.phase, MotionPhase::Jumping);
    assert!(state.player.motion.vy < 0);
    assert!(state.player.motion.vx > 0);
}
