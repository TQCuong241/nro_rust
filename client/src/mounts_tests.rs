use super::*;
use crate::state::{ItemEntry, ItemTemplate, RemotePlayer, T_TOP};

#[test]
fn mount_waits_for_seventy_pixels_of_travel_and_thirty_pixels_of_clearance() {
    let mut mount = Mount {
        id: 349,
        ..Default::default()
    };
    mount.update(240, 240, 1, Some(240), false, false, 0, 400);
    mount.update(309, 180, 1, Some(240), true, false, 0, 400);
    assert_eq!(mount.phase, MountPhase::Idle);
    mount.update(310, 210, 1, Some(240), true, false, 0, 400);
    assert_eq!(mount.phase, MountPhase::Idle);
    mount.update(310, 180, 1, Some(240), true, false, 0, 400);
    assert_eq!(mount.phase, MountPhase::Approaching);
    assert_eq!((mount.x, mount.y), (-70, 180));
    for _ in 0..13 {
        mount.update(310, 180, 1, Some(240), true, false, 0, 400);
    }
    assert_eq!(mount.phase, MountPhase::Riding);
    assert_eq!(mount.x, 310);
}

#[test]
fn equipped_phi_long_vip_boards_during_vertical_flight() {
    let mut state = fixture();
    let mut template = state.item_templates.remove(&349).unwrap();
    template.id = 350;
    template.gender = 1;
    state.item_templates.insert(350, template);
    state.player.equipment[0].as_mut().unwrap().template_id = 350;
    state.player.gender = 1;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.id, 350);

    state.player.motion.phase = MotionPhase::Jumping;
    state.player.y = 171;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Idle);

    state.player.y = 170;
    for _ in 0..20 {
        tick(&mut state);
    }
    let mount = &state.player.visuals.mount;
    assert_eq!(mount.phase, MountPhase::Riding);
    assert_eq!((mount.x, mount.y), (240, 170));
    assert!(mount.texture(true).is_some());
    assert!(mount.texture(false).is_some());
}

#[test]
fn mount_changes_direction_and_leaves_at_source_twenty_four_pixel_threshold() {
    let mut mount = Mount {
        id: 396,
        phase: MountPhase::Riding,
        ..Default::default()
    };
    mount.update(240, 180, 1, Some(240), true, false, 0, 400);
    assert_eq!(mount.dx, -38);
    mount.update(240, 216, -1, Some(240), true, true, 0, 400);
    assert_eq!(
        (mount.phase, mount.dx, mount.dy),
        (MountPhase::Riding, -19, -15)
    );
    mount.update(240, 217, -1, Some(240), true, false, 0, 400);
    assert_eq!(mount.phase, MountPhase::Leaving);
    mount.update(240, 240, -1, Some(240), false, false, 0, 400);
    assert_eq!(mount.x, 220);
    for _ in 0..20 {
        mount.update(240, 240, -1, Some(240), false, false, 0, 400);
    }
    assert_eq!(mount.phase, MountPhase::Idle);
}

fn fixture() -> GameState {
    let mut state = GameState::new("mount-test".into(), 14445);
    state.map.tmw = 40;
    state.map.tmh = 20;
    state.map.types = vec![0; 800];
    state.map.types[400..440].fill(T_TOP);
    state.player.id = 1;
    state.player.x = 240;
    state.player.y = 240;
    state.player.dir = 1;
    state.item_templates.insert(
        349,
        ItemTemplate {
            id: 349,
            item_type: 24,
            part: -1,
            ..Default::default()
        },
    );
    state.player.equipment = vec![Some(ItemEntry {
        template_id: 349,
        ..Default::default()
    })];
    state
}

#[test]
fn equipment_drives_mount_and_arena_death_and_map_cleanup_reset_it() {
    let mut state = fixture();
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.id, 349);
    state.player.x = 350;
    state.player.y = 160;
    state.player.motion.phase = MotionPhase::Flying;
    for _ in 0..20 {
        tick(&mut state);
    }
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Riding);
    assert!(state.player.motion.frame <= 1);
    state.clear_combat_entities();
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Idle);
    state.player.visuals.mount.phase = MountPhase::Riding;
    state.player.dead = true;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Idle);
    state.player.dead = false;
    state.map.map_id = 113;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.id, -1);
    state.map.map_id = 0;
    let template = state.item_templates.get_mut(&349).unwrap();
    template.id = 500;
    template.item_type = 23;
    template.part = 3;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.id, 30003);
}

#[test]
fn remote_mount_uses_remote_gender_and_position_without_touching_player_coordinates() {
    let mut state = fixture();
    let mut player = RemotePlayer {
        id: 2,
        x: 240,
        y: 240,
        dir: -1,
        gender: 2,
        status_me: 1,
        ..Default::default()
    };
    player.visuals.mount.set_id(351);
    state.remote_players.insert(2, player);
    tick(&mut state);
    let player = state.remote_players.get_mut(&2).unwrap();
    player.x = 140;
    player.y = 160;
    player.status_me = 10;
    for _ in 0..20 {
        tick(&mut state);
    }
    assert_eq!(
        state.remote_players[&2].visuals.mount.phase,
        MountPhase::Riding
    );
    assert_eq!(state.remote_players[&2].visuals.mount.gender, 2);
    assert_eq!((state.player.x, state.player.y), (240, 240));
}

#[test]
fn original_mount_layers_have_all_three_frames_at_every_resource_zoom() {
    for zoom in 1..=4 {
        for id in [346, 349, 396] {
            for gender in 0..=2 {
                let mount = Mount {
                    id,
                    gender,
                    ..Default::default()
                };
                for behind in [false, true] {
                    if let Some((name, width, height)) = mount.texture(behind) {
                        let bytes =
                            crate::bootstrap_assets::get(&format!("res/x{zoom}/{name}.png"))
                                .unwrap();
                        let image = image::load_from_memory(bytes).unwrap();
                        assert!(image.width() >= (width * zoom) as u32);
                        assert!(image.height() >= (height * zoom * 3) as u32);
                    }
                }
            }
        }
    }
}

#[test]
fn local_and_remote_mounts_board_and_stay_visible_above_map_gaps() {
    let mut state = fixture();
    let mut remote = RemotePlayer {
        id: 2,
        x: 700,
        y: 240,
        gender: 2,
        dir: -1,
        status_me: 1,
        ..Default::default()
    };
    remote.visuals.mount.set_id(351);
    state.remote_players.insert(2, remote);
    tick(&mut state);
    state.map.types.fill(0);
    state.player.x = 350;
    state.player.y = 160;
    state.player.motion.phase = MotionPhase::Flying;
    let remote = state.remote_players.get_mut(&2).unwrap();
    remote.x = 600;
    remote.y = 160;
    remote.status_me = 10;
    for _ in 0..40 {
        tick(&mut state);
    }
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Riding);
    assert_eq!(
        state.remote_players[&2].visuals.mount.phase,
        MountPhase::Riding
    );
    state.map.types[400..440].fill(T_TOP);
    state.player.y = 217;
    state.remote_players.get_mut(&2).unwrap().y = 217;
    tick(&mut state);
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Leaving);
    assert_eq!(
        state.remote_players[&2].visuals.mount.phase,
        MountPhase::Leaving
    );
}

#[test]
fn newly_equipped_mount_keeps_the_current_ticks_airborne_transition() {
    let mut state = fixture();
    state.screen = crate::state::ScreenMode::Game;
    state.player.x = 350;
    state.player.y = 160;
    state.player.motion.reset(350, 160, false);
    state.player.motion.phase = MotionPhase::Flying;
    let (mut net, _) = NetworkSession::recording();
    crate::input::step_movement(&mut state, &mut net, Default::default(), 0.01);
    assert_eq!(state.player.motion.phase, MotionPhase::Falling);
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Approaching);
}

#[test]
fn flight_can_board_before_zero_velocity_transitions_to_fall_in_the_same_tick() {
    let mut state = fixture();
    state.screen = crate::state::ScreenMode::Game;
    state.player.motion.reset(240, 240, true);
    tick(&mut state);
    state.player.x = 350;
    state.player.y = 160;
    state.player.motion.phase = MotionPhase::Flying;
    state.player.motion.vx = 0;
    state.player.motion.vy = 0;
    let (mut net, _) = NetworkSession::recording();
    crate::input::step_movement(&mut state, &mut net, Default::default(), 0.01);
    assert_eq!(state.player.motion.phase, MotionPhase::Falling);
    assert_eq!(state.player.visuals.mount.phase, MountPhase::Approaching);
}
