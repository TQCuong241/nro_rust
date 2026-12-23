use crate::{
    assets::AssetStore,
    controller::{dispatch_queued, dispatch_server_message},
    input::handle_game_input,
    login,
    network::{NetworkEvent, NetworkSession},
    render::{UiController, render_and_handle_ui},
    rms,
    state::GameState,
    view::{UiView, WorldView, viewport_pixels},
};
use macroquad::prelude::*;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn nro_web_ready();
}

#[unsafe(no_mangle)]
pub extern "C" fn nro_web_crate_version() -> i32 {
    1
}

pub fn window_conf() -> Conf {
    Conf {
        window_title: "Ngọc Rồng Chill".to_owned(),
        high_dpi: true,
        ..Default::default()
    }
}

pub async fn run() {
    crate::web_fs::hydrate_from_browser();
    rms::configure_rms_dir("rms_cache");
    let saved = rms::load_saved_config();
    let viewport = viewport_pixels();
    let mut assets = AssetStore::standalone(
        WorldView::android_resource_zoom(viewport.x, viewport.y),
        "rms_cache",
    );
    assets.configure_server(&saved.host, saved.port);
    assets.low_graphics = rms::load_low_graphics();
    assets.set_hd_icons(assets.zoom_level >= 2 && !assets.low_graphics);
    let mut ui = UiController::new(assets.load_font());
    let mut state = GameState::new(saved.host, saved.port);
    state.mod_config.mobile_mode = true;
    rms::load_mod_prefs(&mut state.mod_config);
    state
        .sound
        .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
    state.skills = assets.skills.clone();
    state.darts_info = assets.darts.clone();
    state.arrows_info = assets.arrows.clone();
    state.effects_info = assets.effects.clone();
    state.username = saved.username;
    state.password = saved.password;
    state.login.remembered_username = state.username.clone();
    state.login.remembered_password = state.password.clone();
    state.login.accounts = rms::load_accounts();
    state.login.guest_username =
        rms::load_guest_username(&state.server_host, state.server_port);
    if let Some(bytes) = assets.load_local_tile_set_info() {
        if let Ok(sets) = crate::state::parse_tile_set_info(&bytes) {
            state.tile_sets = sets;
        }
    }

    let mut net = NetworkSession::new();
    let mut audio = crate::sound::AudioBackend::new();
    state.resources.begin_connection();
    net.connect(
        &state.server_host,
        state.server_port,
        viewport.x as i32,
        viewport.y as i32,
        assets.zoom_level,
    );
    let mut first_frame = true;

    loop {
        state.tick = state.tick.wrapping_add(1);
        for event in net.poll_events() {
            match event {
                NetworkEvent::Connecting(_) => state.push_log("Đang kết nối máy chủ..."),
                NetworkEvent::Connected(_) => {
                    state.push_log("Đã kết nối máy chủ, đang xác thực phiên...")
                }
                NetworkEvent::HandshakeComplete(_) => {
                    crate::resources::connected(&mut state, &mut assets, &mut net);
                }
                NetworkEvent::Message(message) => {
                    dispatch_server_message(&mut state, &mut assets, &mut net, &message);
                }
                NetworkEvent::Disconnected(reason) | NetworkEvent::Error(reason) => {
                    login::connection_failed(&mut state, &reason);
                    state.push_log(reason);
                }
            }
        }

        dispatch_queued(&mut state, &mut assets, &mut net);
        login::update(&mut state, &mut net);
        let size = viewport_pixels();
        if state.mod_config.mobile_mode {
            ui.set_ui_scale(UiView::android_auto_ui_scale(size.x, size.y));
        }
        login::tick_auto_reconnect(
            &mut state,
            &mut net,
            size.x as i32,
            size.y as i32,
            assets.zoom_level,
        );
        if state.tick.is_multiple_of(120) {
            assets.evict_lru_textures();
        }
        crate::mob::sync_visuals(&mut state, &mut assets);
        crate::world_effects::sync(&mut state, &mut assets, &mut net);
        handle_game_input(&mut state, &mut net, get_frame_time());
        audio.sync(&mut state, &assets);
        clear_background(Color::from_rgba(15, 17, 24, 255));
        render_and_handle_ui(&mut ui, &mut state, &mut assets, &mut net);
        if first_frame {
            unsafe { nro_web_ready() };
            first_frame = false;
        }
        next_frame().await;
    }
}
