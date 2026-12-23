use super::*;

#[test]
fn radar_aura_back_layers_render_for_owners_without_changing_other_costumes() {
    for aura in [0, 1, 95, 96] {
        assert!(world_back_aura(true, aura));
        assert!(world_back_aura(false, aura));
    }
    assert!(!world_back_aura(true, 84));
    assert!(world_back_aura(false, 84));
}

#[test]
fn safe_ui_insets_offset_controls_and_touches_without_shrinking_the_world() {
    let framebuffer = vec2(2408.0, 1080.0);
    let mut ui = UiController::new(None);
    for (insets, expected) in [
        ([76, 24, 0, 70], Rect::new(76.0, 24.0, 2332.0, 986.0)),
        ([0, 24, 76, 70], Rect::new(0.0, 24.0, 2332.0, 986.0)),
        ([0; 4], Rect::new(0.0, 0.0, 2408.0, 1080.0)),
    ] {
        ui.ui_frame = crate::view::safe_ui_rect(framebuffer, insets);
        assert_eq!(ui.ui_frame, expected);
        ui.view = UiView::with_scale(ui.ui_frame.w, ui.ui_frame.h, 2.0);
        let close = vec2(ui.view.width - 20.0, 20.0);
        let touch = ui.ui_frame.point() + close * ui.view.scale;
        assert_eq!(ui.screen_to_ui(touch), close);
    }
    assert_eq!(
        crate::view::safe_ui_rect(framebuffer, [0, 1300, 0, 0]).size(),
        framebuffer,
    );
}

#[test]
fn mabu_egg_can_be_focused_near_the_top_of_its_sprite_and_opened() {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.map.map_id = 21;
    state.player.x = 690;
    state.player.y = 339;
    state.map.npcs.push(crate::state::NpcEntity {
        index: 7,
        template_id: 50,
        x: 700,
        y: 339,
        ..Default::default()
    });
    state.mabu_egg = Some(crate::state::MabuEggInfo {
        npc_id: 50,
        image_id: 4664,
        remaining_seconds: 20,
        updated_at: std::time::Instant::now(),
    });
    assert!(focus_world_target(&mut state, 723, 269));
    let (mut net, sent) = NetworkSession::recording();
    interact_primary_target(&mut state, &mut net);
    assert_eq!(sent.try_recv().unwrap(), crate::protocol::build_open_npc(50));
    state.mabu_egg = None;
    assert!(!focus_world_target(&mut state, 723, 269));
}
use crate::{assets::SmallAtlasRegion, controller::dispatch_server_message};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn clean_assets() -> AssetStore {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("target/sprite-tests-{stamp}"));
    let mut assets = AssetStore::standalone(2, root);
    assets.big_atlases = vec![None; 5];
    assets
}

#[test]
fn changing_panels_resets_outside_clicks_and_preserves_explicit_scroll_positions() {
    let mut ui = UiController::new(None);
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.active_panel = ActivePanel::Skills;
    ui.scroll_panel_to(&state, 256.0);
    assert!(!ui.panel_ui.enter(ActivePanel::Skills));
    ui.panel_ui.dismiss_outside(
        false,
        panel_layout::ScrollInput {
            pointer: vec2(700.0, 200.0),
            pressed: true,
            down: true,
            ..Default::default()
        },
    );
    assert!(ui.panel_ui.enter(ActivePanel::MainMenu));
    assert!(!ui.panel_ui.dismiss_outside(
        false,
        panel_layout::ScrollInput {
            pointer: vec2(700.0, 200.0),
            released: true,
            ..Default::default()
        }
    ));
    ui.panel_ui.dismiss_outside(
        false,
        panel_layout::ScrollInput {
            pointer: vec2(700.0, 200.0),
            pressed: true,
            down: true,
            ..Default::default()
        },
    );
    assert!(ui.panel_ui.dismiss_outside(
        false,
        panel_layout::ScrollInput {
            pointer: vec2(700.0, 200.0),
            released: true,
            ..Default::default()
        }
    ));
}

#[test]
fn actor_layer_matches_original_background_translations() {
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.camera_x = 120.0;
    state.camera_y = 180.0;
    for (background, variant, offset) in [
        (0, 0, 12),
        (0, 1, 12),
        (0, 2, 8),
        (1, 0, 7),
        (1, 2, 7),
        (8, 0, 8),
        (11, 0, 7),
        (2, 2, 12),
        (3, 0, 12),
        (16, 100, 12),
        (40, 0, 12),
    ] {
        state.map.bg_id = background;
        state.map.bg_type = variant;
        assert_eq!(state.map.actor_y_offset(), offset);
        assert_eq!(
            actor_layer_camera(&state),
            vec2(120.0, 180.0 - f32::from(offset))
        );
        assert_eq!((state.camera_x, state.camera_y), (120.0, 180.0));
    }
}

#[test]
fn standing_feet_and_shadow_use_the_platform_plane_without_moving_physics() {
    use crate::state::T_TOP;

    let mut state = GameState::new("offline".to_owned(), 14445);
    state.map.tmw = 12;
    state.map.tmh = 16;
    state.map.types = vec![0; 12 * 16];
    state.map.types[10 * 12..11 * 12].fill(T_TOP);
    state.player.x = 144;
    state.player.y = 240;
    state.camera_x = 24.0;
    state.camera_y = 128.0;
    let ground = state.map.find_ground_y(144, 240).unwrap() as f32;
    let tile_top = ground - state.camera_y;

    for zoom in 1..=4 {
        let view = WorldView::new(1024.0, 600.0, zoom);
        let camera = actor_layer_camera(&state);
        let feet = snap_to_pixel(
            vec2(
                f32::from(state.player.x) - camera.x,
                f32::from(state.player.y) - camera.y,
            ),
            view.scale,
        );
        let shadow = ground - camera.y;
        assert_eq!(feet.y, shadow);
        assert_eq!(feet.y - tile_top, TILE_SIZE as f32 / 2.0);
        assert_eq!((feet.y - tile_top) * view.scale, 12.0 * view.scale);
        assert_eq!((state.player.x, state.player.y), (144, 240));
        assert_eq!((state.camera_x, state.camera_y), (24.0, 128.0));
    }

    state.player.y -= 20;
    let camera = actor_layer_camera(&state);
    let jumping_feet = f32::from(state.player.y) - camera.y;
    let shadow = state.map.find_ground_y(144, 220).unwrap() as f32 - camera.y;
    assert_eq!(shadow - jumping_feet, 20.0);
    assert_eq!(shadow - tile_top, 12.0);
}

#[test]
fn pointer_hitboxes_follow_actor_layer_but_not_npcs_or_waypoints() {
    use crate::state::{MapItemEntity, MobEntity, NpcEntity, RemotePlayer, Waypoint};

    let mut state = GameState::new("offline".to_owned(), 14445);
    state.camera_x = 24.0;
    state.camera_y = 80.0;
    state.map.waypoints.push(Waypoint {
        min_x: 80,
        max_x: 120,
        min_y: 100,
        max_y: 110,
        ..Default::default()
    });
    state.map.npcs.push(NpcEntity {
        index: 7,
        x: 200,
        y: 200,
        ..Default::default()
    });
    state.map.mobs.push(MobEntity {
        index: 1,
        x: 350,
        y: 200,
        status: 5,
        hp: 100,
        ..Default::default()
    });
    state.map.items.push(MapItemEntity {
        item_map_id: 12,
        x: 500,
        y: 200,
        ..Default::default()
    });
    state.remote_players.insert(
        22,
        RemotePlayer {
            id: 22,
            x: 650,
            y: 200,
            ..Default::default()
        },
    );

    for (background, variant, offset) in [(3, 0, 12), (1, 0, 7), (8, 0, 8), (0, 2, 8)] {
        state.map.bg_id = background;
        state.map.bg_type = variant;
        assert!(focus_world_target(&mut state, 100, 100));
        assert_eq!(state.target.waypoint_index, Some(0));
        assert!(focus_world_target(&mut state, 200, 138));
        assert_eq!(state.target.npc_index, Some(7));
        assert!(focus_world_target(&mut state, 500, 238 + offset));
        assert_eq!(state.target.item_map_id, Some(12));
        assert!(focus_world_target(&mut state, 650, 230 + offset));
        assert_eq!(state.target.player_id, Some(22));
        for zoom in 1..=4 {
            let view = WorldView::new(1024.0, 600.0, zoom);
            let camera = vec2(state.camera_x, state.camera_y);
            let pointer = (vec2(350.0, f32::from(230 + offset)) - camera) * view.scale;
            let world = view.screen_to_world(pointer, camera);
            assert!(focus_world_target(
                &mut state,
                world.x as i16,
                world.y as i16
            ));
            assert_eq!(state.target.mob_index, Some(1));
        }
        assert!(!focus_world_target(&mut state, 350, 137 + offset));
    }
}

#[test]
fn missing_dynamic_icon_is_requested_once_and_can_retry_on_reconnect() {
    let mut assets = clean_assets();
    assets
        .small_regions
        .resize(546, SmallAtlasRegion::default());
    assets.small_regions[545] = SmallAtlasRegion {
        atlas_index: 3,
        x: 318,
        y: 129,
        w: 28,
        h: 38,
    };
    let (mut network, packets) = NetworkSession::recording();
    for _ in 0..10 {
        assert!(!draw_small_image(
            &mut assets,
            &mut network,
            545,
            0.0,
            0.0,
            false
        ));
    }
    let sent: Vec<_> = packets.try_iter().collect();
    assert_eq!(sent, [build_request_icon(545)]);
    assets.reset_pending_requests();
    assert!(!draw_small_image(
        &mut assets,
        &mut network,
        545,
        0.0,
        0.0,
        false
    ));
    assert_eq!(packets.try_recv().unwrap(), build_request_icon(545));
}

#[test]
fn missing_mob_requests_command_11_not_a_guessed_small_image() {
    let mut assets = clean_assets();
    let (mut network, packets) = NetworkSession::recording();
    for _ in 0..10 {
        assert!(
            draw_mob_sprite(&mut assets, &mut network, 1, 1, 5, 0, 0, 0.0, 0.0, false).is_none()
        );
    }
    assert_eq!(
        packets.try_iter().collect::<Vec<_>>(),
        [build_request_mob_template(1)]
    );
    assert!(assets.requested_icons.is_empty());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../server/data");
    let packet = nro_services::encode_mob_template(&root, 2, 1).unwrap();
    let mut state = GameState::new("offline".to_owned(), 14445);
    dispatch_server_message(&mut state, &mut assets, &mut network, &packet);
    assert!(assets.mob_sprites.contains_key(&1));
    assert!(!assets.requested_mobs.contains(&1));
    assert!(!assets.missing_mobs.contains(&1));
    let previous = assets.mob_sprites[&1].data.frames.len();
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut network,
        &nro_protocol::Message::new(11, vec![1, 0]),
    );
    assert_eq!(assets.mob_sprites[&1].data.frames.len(), previous);
    assert!(state.logs.back().unwrap().contains("11"));
}

#[test]
fn special_npcs_use_original_icons_instead_of_empty_character_parts() {
    let npc = |id| crate::state::NpcTemplate {
        id,
        ..Default::default()
    };
    assert_eq!(
        npc(6).sprite_kind(),
        NpcSpriteKind::FixedIcon {
            id: 545,
            bottom_offset: 5
        }
    );
    assert_eq!(
        npc(3).sprite_kind(),
        NpcSpriteKind::FixedIcon {
            id: 265,
            bottom_offset: 0
        }
    );
    assert_eq!(npc(4).sprite_kind(), NpcSpriteKind::Hidden);
    assert_eq!(npc(0).sprite_kind(), NpcSpriteKind::Character);
}

#[test]
fn map_npc_visibility_matches_original_controller_task_filters() {
    use crate::state::{NpcEntity, TaskInfo};
    assert!(!NpcEntity::visible_after_map_load(6, None));
    assert!(!NpcEntity::visible_after_map_load(7, None));
    assert!(!NpcEntity::visible_after_map_load(16, None));
    assert!(NpcEntity::visible_after_map_load(0, None));
    let task = |task_id, index| TaskInfo {
        task_id,
        index,
        ..Default::default()
    };
    for template in [7, 8, 9] {
        assert!(!NpcEntity::visible_after_map_load(
            template,
            Some(&task(7, 1))
        ));
        assert!(NpcEntity::visible_after_map_load(
            template,
            Some(&task(7, 2))
        ));
        assert!(NpcEntity::visible_after_map_load(
            template,
            Some(&task(8, 0))
        ));
    }
    assert!(NpcEntity::visible_after_map_load(16, Some(&task(6, 0))));
    assert!(!NpcEntity::visible_after_map_load(6, Some(&task(40, 0))));
}

#[test]
fn dynamic_icon_response_updates_clean_cache_and_clears_pending_request() {
    let mut assets = clean_assets();
    let (mut network, packets) = NetworkSession::recording();
    assert!(!draw_small_image(
        &mut assets,
        &mut network,
        545,
        0.0,
        0.0,
        false
    ));
    assert_eq!(packets.try_recv().unwrap(), build_request_icon(545));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../server/data");
    let mut state = GameState::new("offline".to_owned(), 14445);
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut network,
        &nro_protocol::Message::new(-67, vec![0; 8]),
    );
    assert!(assets.requested_icons.contains(&545));
    assert!(!assets.cache_dir.join("x2_icon_545.png").exists());
    let packet = nro_services::encode_icon_template(&root, 2, 545).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut network, &packet);
    assert!(!assets.requested_icons.contains(&545));
    assert!(!assets.missing_icons.contains(&545));
    let bytes = std::fs::read(assets.cache_dir.join("x2_icon_545.png")).unwrap();
    let png = image::load_from_memory(&bytes).unwrap();
    assert_eq!((png.width(), png.height()), (56, 76));
}

#[test]
fn kami_and_karin_maps_enable_double_map_mirroring() {
    let mut map = MapState::default();
    for map_id in [45, 46, 48, 51, 52, 103, 112, 129, 130] {
        map.map_id = map_id;
        assert!(map.is_double_map(), "map {map_id} must be double-map");
    }
    map.map_id = 0;
    map.is_map_double = false;
    assert!(!map.is_double_map());
    map.is_map_double = true;
    assert!(map.is_double_map());

    assert!(!super::bg_item_should_mirror(137));
    assert!(super::bg_item_should_mirror(138));
    assert!(!super::bg_item_should_mirror(156));
    assert!(!super::bg_item_should_mirror(168));
    assert!(!super::bg_item_should_mirror(238));
    assert!(!super::bg_item_should_mirror(250));
    assert!(super::bg_item_should_mirror(266));
}

#[test]
fn tnsm_and_gold_fly_texts_are_more_compact_than_damage() {
    let (_, dmg_size) = super::fly_text_style(crate::combat::FlyTextColor::Orange);
    let (_, crit_size) = super::fly_text_style(crate::combat::FlyTextColor::Fatal);
    let (_, tnsm_size) = super::fly_text_style(crate::combat::FlyTextColor::Green);
    let (_, gold_size) = super::fly_text_style(crate::combat::FlyTextColor::Yellow);

    assert!(tnsm_size < dmg_size);
    assert!(gold_size < dmg_size);
    assert!(dmg_size < crit_size);
    assert!(tnsm_size > gold_size);
}
