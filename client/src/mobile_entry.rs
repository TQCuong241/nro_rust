//! Android (`cdylib`) entry point used by `cargo-quad-apk` to launch the mobile client.
#![cfg(target_os = "android")]

use crate::{
    assets::AssetStore,
    controller::dispatch_server_message,
    input::handle_game_input,
    login,
    network::{NetworkEvent, NetworkSession},
    render::{UiController, render_and_handle_ui},
    rms::{load_accounts, load_guest_username, load_low_graphics, load_saved_config},
    state::GameState,
    view::viewport_pixels,
};
use macroquad::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

static SAFE_INSETS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn safe_insets() -> [u16; 4] {
    let packed = SAFE_INSETS.load(Ordering::Relaxed);
    std::array::from_fn(|i| (packed >> (i * 16)) as u16)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_cuongbro_nrochill_MainActivity_nativeSetSafeInsets(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    let packed = [left, top, right, bottom]
        .into_iter()
        .enumerate()
        .fold(0, |packed, (i, inset)| {
            packed | (u64::from(inset.clamp(0, i32::from(u16::MAX)) as u16) << (i * 16))
        });
    SAFE_INSETS.store(packed, Ordering::Relaxed);
}

fn android_conf() -> Conf {
    Conf {
        window_title: "Ngoc Rong Chill".to_owned(),
        fullscreen: true,
        high_dpi: true,
        ..Default::default()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    main();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_cuongbro_nrochill_QuadSurface_nativeImeMode(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) -> i32 {
    crate::mobile_touch::android_ime_mode()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_cuongbro_nrochill_MainActivity_nativeImeDismissed(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) {
    crate::mobile_touch::note_android_ime_dismissed();
}

#[macroquad::main(android_conf)]
pub async fn main() {
    let mut saved = load_saved_config();
    let mut startup_remote_list = None;
    let startup_remote_log;
    let remote_url = crate::client_config::pinned_remote_server_list_url();
    match crate::client_config::fetch_remote_server_list(&remote_url) {
        Ok(remote) => {
            if crate::client_config::apply_remote_server_list(
                &mut saved.host,
                &mut saved.port,
                &remote,
            ) {
                crate::rms::save_client_config(&saved);
            }
            startup_remote_log = Some("Đã đồng bộ danh sách máy chủ.".to_owned());
            startup_remote_list = Some(remote);
        }
        Err(_) => {
            startup_remote_log =
                Some("Không thể đồng bộ máy chủ trực tuyến, dùng cấu hình hiện tại.".to_owned());
        }
    }
    let viewport = viewport_pixels();
    let resource_zoom = crate::view::WorldView::android_resource_zoom(viewport.x, viewport.y);
    let cache_dir = crate::rms::rms_base_dir();
    let cache_root = cache_dir.to_string_lossy().into_owned();
    let mut assets = AssetStore::standalone(resource_zoom, &cache_root);
    assets.configure_server(&saved.host, saved.port);
    assets.low_graphics = load_low_graphics();
    assets.set_hd_icons(assets.zoom_level >= 2 && !assets.low_graphics);
    assets.enable_async_decode();

    let font = assets.load_font();
    let mut ui = UiController::new(font);
    let mut audio = crate::sound::AudioBackend::new();

    let mut state = GameState::new(saved.host.clone(), saved.port);
    state.local_test_mode = login::is_local_endpoint(&saved.host);
    if !state.local_test_mode {
        state.online_server_fallback = Some((saved.host.clone(), saved.port));
    }
    if let Some(remote) = startup_remote_list {
        state.server_list_line = remote.server_list_line;
    }
    if let Some(log_line) = startup_remote_log {
        state.push_log(log_line);
    }
    state.mod_config.mobile_mode = true;
    crate::rms::load_mod_prefs(&mut state.mod_config);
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
    state.login.accounts = load_accounts();
    state.login.guest_username = load_guest_username(&state.server_host, state.server_port);
    if let Some(bytes) = assets.load_local_tile_set_info() {
        if let Ok(sets) = crate::state::parse_tile_set_info(&bytes) {
            state.tile_sets = sets;
        }
    }

    let mut net = NetworkSession::new();
    state.resources.begin_connection();
    net.connect(
        &state.server_host,
        state.server_port,
        viewport.x as i32,
        viewport.y as i32,
        assets.zoom_level,
    );

    loop {
        state.tick = state.tick.wrapping_add(1);
        let dt = get_frame_time();

        for evt in net.poll_events() {
            match evt {
                NetworkEvent::Connecting(_) => {
                    state.push_log("Đang kết nối máy chủ...");
                }
                NetworkEvent::Connected(_) => {
                    state.push_log("Đã kết nối máy chủ, đang xác thực phiên...");
                }
                NetworkEvent::HandshakeComplete(info) => {
                    state.push_log(format!("Bắt tay thành công ({} byte key)", info.key.len()));
                    crate::resources::connected(&mut state, &mut assets, &mut net);
                }
                NetworkEvent::Message(msg) => {
                    dispatch_server_message(&mut state, &mut assets, &mut net, &msg);
                }
                NetworkEvent::Disconnected(reason) => {
                    login::connection_failed(&mut state, &reason);
                    state.push_log(reason);
                }
                NetworkEvent::Error(_) => {
                    login::connection_failed(&mut state, "Không thể kết nối, xin thử lại.");
                    state.push_log("Lỗi kết nối mạng.");
                }
            }
        }

        crate::controller::dispatch_queued(&mut state, &mut assets, &mut net);
        login::update(&mut state, &mut net);
        let vp = viewport_pixels();
        let safe = crate::view::safe_ui_rect(vp, safe_insets());
        ui.set_ui_scale(crate::view::UiView::android_auto_ui_scale(safe.w, safe.h));
        login::tick_auto_reconnect(&mut state, &mut net, vp.x as i32, vp.y as i32, assets.zoom_level);
        assets.pump_decoded_textures(std::time::Duration::from_micros(2_500));
        if state.tick.is_multiple_of(120) {
            assets.evict_lru_textures();
        }
        crate::mob::sync_visuals(&mut state, &mut assets);
        crate::world_effects::sync(&mut state, &mut assets, &mut net);
        handle_game_input(&mut state, &mut net, dt);
        audio.sync(&mut state, &assets);

        clear_background(Color::from_rgba(15, 17, 24, 255));
        render_and_handle_ui(&mut ui, &mut state, &mut assets, &mut net);
        next_frame().await;
    }
}
