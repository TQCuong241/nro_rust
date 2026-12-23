#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
use cuongbro_client_rust::{
    assets::AssetStore,
    controller::dispatch_server_message,
    display::DisplayOptions,
    input::handle_game_input,
    login,
    network::{NetworkEvent, NetworkSession},
    render::{UiController, render_and_handle_ui},
    rms::load_saved_config,
    state::GameState,
    view::viewport_pixels,
};
#[cfg(not(target_arch = "wasm32"))]
use macroquad::prelude::*;
#[cfg(target_arch = "wasm32")]
use cuongbro_client_rust::web_entry::window_conf;

#[cfg(not(target_arch = "wasm32"))]
fn window_conf() -> Conf {
    let args: Vec<String> = std::env::args().collect();
    let is_local_test = cuongbro_client_rust::client_config::is_local_test_flag(&args);
    let title = std::env::var("NRO_QLTK_WINDOW_TITLE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let build = cuongbro_client_rust::protocol::CLIENT_BUILD_VERSION;
            if is_local_test {
                format!("Ngọc Rồng Chill {build} [TEST LOCAL]")
            } else {
                format!("Ngọc Rồng Chill {build}")
            }
        });
    let mut conf = DisplayOptions::from_args(&args).window_conf(&title);
    let logo = image::load_from_memory_with_format(
        include_bytes!("../assets/icon.png"),
        image::ImageFormat::Png,
    )
    .expect("the embedded Ngọc Rồng Chill logo is a valid PNG");
    let pixels = |size| {
        logo.resize_exact(size, size, image::imageops::FilterType::Lanczos3)
            .into_rgba8()
            .into_raw()
    };
    conf.icon = Some(macroquad::miniquad::conf::Icon {
        small: pixels(16).try_into().unwrap(),
        medium: pixels(32).try_into().unwrap(),
        big: pixels(64).try_into().unwrap(),
    });
    conf
}

#[cfg(not(target_arch = "wasm32"))]
#[macroquad::main(window_conf)]
async fn main() {
    let cli_args: Vec<String> = std::env::args().collect();
    let is_local_test = cuongbro_client_rust::client_config::is_local_test_flag(&cli_args);
    let cache_root = cli_args
        .windows(2)
        .find(|args| args[0] == "--cache-dir")
        .map_or(
            if is_local_test {
                "rms_cache_local"
            } else {
                "rms_cache"
            },
            |args| args[1].as_str(),
        );
    cuongbro_client_rust::rms::configure_rms_dir(cache_root);
    let mut saved = load_saved_config();
    let auto_connect = !cli_args.iter().any(|a| a == "--no-autoconnect");
    let has_cli_override = cuongbro_client_rust::client_config::has_cli_server_override(&cli_args);
    let mut startup_remote_list: Option<cuongbro_client_rust::client_config::RemoteServerList> =
        None;
    let mut startup_remote_log: Option<String> = None;
    if auto_connect && !has_cli_override {
        let remote_url = cuongbro_client_rust::client_config::pinned_remote_server_list_url();
        match cuongbro_client_rust::client_config::fetch_remote_server_list(&remote_url) {
            Ok(remote) => {
                let changed = cuongbro_client_rust::client_config::apply_remote_server_list(
                    &mut saved.host,
                    &mut saved.port,
                    &remote,
                );
                if changed {
                    cuongbro_client_rust::rms::save_client_config(&saved);
                }
                startup_remote_log = Some("Đã đồng bộ danh sách máy chủ.".to_owned());
                startup_remote_list = Some(remote);
            }
            Err(_) => {
                startup_remote_log =
                    Some("Không thể đồng bộ máy chủ trực tuyến, dùng cấu hình hiện tại.".to_owned());
            }
        }
    }
    let online_fallback = (!is_local_test
        && !login::is_local_endpoint(&saved.host))
    .then(|| (saved.host.clone(), saved.port));
    let _ = cuongbro_client_rust::client_config::apply_cli_endpoint(
        &cli_args,
        &mut saved.host,
        &mut saved.port,
    );
    let mut display = DisplayOptions::from_args(&cli_args);
    let auto_login = cli_args.iter().any(|a| a == "--autologin");
    let smoke_frames: Option<u64> = cli_args
        .windows(2)
        .find(|w| w[0] == "--smoke-frames")
        .and_then(|w| w[1].parse::<u64>().ok());

    let viewport = viewport_pixels();
    let resource_zoom = display.resource_zoom(viewport.x, viewport.y);
    let mut assets = if cli_args.iter().any(|arg| arg == "--dev-assets") {
        AssetStore::discover(resource_zoom)
    } else {
        AssetStore::standalone(resource_zoom, cache_root)
    };
    assets.configure_server(&saved.host, saved.port);
    assets.low_graphics = cuongbro_client_rust::rms::load_low_graphics();
    assets.set_hd_icons(assets.zoom_level >= 2 && !assets.low_graphics);
    assets.enable_async_decode();
    let font = assets.load_font();
    let mut ui = UiController::new(font);
    let mut audio = cuongbro_client_rust::sound::AudioBackend::new();

    let mut state = GameState::new(saved.host.clone(), saved.port);
    state.local_test_mode = is_local_test || login::is_local_endpoint(&saved.host);
    state.online_server_fallback = online_fallback;
    if let Some(remote) = startup_remote_list {
        state.server_list_line = remote.server_list_line;
    }
    if is_local_test {
        state.push_log(format!(
            "Chế độ Test Local: {}:{}",
            state.server_host, state.server_port
        ));
    }
    if let Some(log_line) = startup_remote_log {
        state.push_log(log_line);
    }
    state.mod_config.mobile_mode = cuongbro_client_rust::rms::load_mobile_mode();
    cuongbro_client_rust::rms::load_mod_prefs(&mut state.mod_config);
    state
        .sound
        .set_volumes(state.mod_config.bgm_volume, state.mod_config.sfx_volume);
    if display.show_fps || cli_args.iter().any(|arg| arg == "--hide-fps") {
        state.mod_config.show_fps = display.show_fps;
    }
    state.skills = assets.skills.clone();
    state.darts_info = assets.darts.clone();
    state.arrows_info = assets.arrows.clone();
    state.effects_info = assets.effects.clone();
    let qltk_user = std::env::var("NRO_QLTK_USER").ok().filter(|s| !s.is_empty());
    let qltk_pass = std::env::var("NRO_QLTK_PASS").ok();
    state.username = qltk_user.unwrap_or(saved.username);
    state.password = qltk_pass.unwrap_or(saved.password);
    state.login.remembered_username = state.username.clone();
    state.login.remembered_password = state.password.clone();
    let mut qltk_bridge = cuongbro_client_rust::qltk_bridge::QltkBridge::from_env();
    state.login.accounts = cuongbro_client_rust::rms::load_accounts();
    state.login.guest_username =
        cuongbro_client_rust::rms::load_guest_username(&state.server_host, state.server_port);
    if let Some(bytes) = assets.load_local_tile_set_info() {
        if let Ok(sets) = cuongbro_client_rust::state::parse_tile_set_info(&bytes) {
            state.tile_sets = sets;
        }
    }

    let mut net = NetworkSession::new();
    if auto_connect {
        state.resources.begin_connection();
        net.connect(
            &state.server_host,
            state.server_port,
            viewport.x as i32,
            viewport.y as i32,
            assets.zoom_level,
        );
    }
    let mut auto_login_sent = false;

    loop {
        if let Some(toast) = display.handle_shortcuts(&mut state.mod_config.show_fps) {
            state.push_info_toast(toast);
        }
        ui.set_ui_scale(display.ui_scale);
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
                    cuongbro_client_rust::resources::connected(&mut state, &mut assets, &mut net);
                    if auto_login && !auto_login_sent {
                        auto_login_sent = true;
                        let viewport = viewport_pixels();
                        login::begin_account_login(
                            &mut state,
                            &mut net,
                            viewport.x as i32,
                            viewport.y as i32,
                            assets.zoom_level,
                        );
                    }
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

        cuongbro_client_rust::controller::dispatch_queued(&mut state, &mut assets, &mut net);
        login::update(&mut state, &mut net);
        let vp = viewport_pixels();
        login::tick_auto_reconnect(
            &mut state,
            &mut net,
            vp.x as i32,
            vp.y as i32,
            assets.zoom_level,
        );
        assets.pump_decoded_textures(std::time::Duration::from_micros(2_500));
        if state.tick.is_multiple_of(120) {
            assets.evict_lru_textures();
        }
        cuongbro_client_rust::mob::sync_visuals(&mut state, &mut assets);
        cuongbro_client_rust::world_effects::sync(&mut state, &mut assets, &mut net);
        handle_game_input(&mut state, &mut net, dt);
        if let Some(bridge) = qltk_bridge.as_mut() {
            if bridge.tick(&mut state, &mut net) {
                break;
            }
        }
        if state.mod_config.quit_requested {
            break;
        }
        audio.sync(&mut state, &assets);

        clear_background(Color::from_rgba(15, 17, 24, 255));
        render_and_handle_ui(&mut ui, &mut state, &mut assets, &mut net);

        if let Some(limit) = smoke_frames {
            if state.tick >= limit {
                break;
            }
        }

        next_frame().await;
    }
}

#[cfg(target_arch = "wasm32")]
#[macroquad::main(window_conf)]
async fn main() {
    cuongbro_client_rust::web_entry::run().await;
}
