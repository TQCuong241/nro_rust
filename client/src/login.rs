use crate::{
    clock::{Instant, unix_time},
    network::NetworkSession,
    protocol::{build_create_character, build_guest_login, build_login, build_registration},
    rms::{SavedClientConfig, load_saved_config, save_client_config},
    state::{GameState, MapState, PlacedBgItem, ScreenMode, TILE_SIZE},
};
use macroquad::prelude::Rect;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc::{self, Receiver},
};

#[path = "login_layout.rs"]
mod layout;
pub use layout::{
    AccountEditorLayout, CreationLayout, EndpointLayout, FIELD_HEIGHT, GridDirection,
    LoginBackdrop, MenuStrip, MessageLayout, ServerGrid, TitleLayout, wrap_native_text,
};

pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(30);
pub const SERVER_PROBE_INTERVAL: Duration = Duration::from_secs(8);
pub const SERVER_PROBE_TIMEOUT: Duration = Duration::from_millis(1200);
pub const HAIR_IDS: [[i8; 3]; 3] = [[64, 30, 31], [9, 29, 32], [6, 27, 28]];
pub const DEFAULT_BODIES: [i16; 3] = [1, 12, 7];
pub const DEFAULT_LEGS: [i16; 3] = [2, 13, 8];

pub fn load_creation_scene(
    assets: &crate::assets::AssetStore,
    state: &GameState,
    gender: usize,
) -> MapState {
    let gender = gender.min(2);
    let mut scene = MapState {
        map_id: 39 + gender as i32,
        tile_id: [1, 5, 9][gender],
        bg_id: [0, 4, 8][gender],
        ..Default::default()
    };
    let resource = |name: &str| {
        assets
            .unity_resources_dir
            .as_ref()
            .and_then(|root| crate::web_fs::read(root.join("res/mymap").join(name)).ok())
            .or_else(|| crate::bootstrap_assets::get(&format!("mymap/{name}")).map(<[u8]>::to_vec))
    };
    if let Some(grid) = resource(&format!("{}.bytes", scene.map_id))
        .or_else(|| assets.load_local_tile_map_data(scene.map_id))
    {
        let _ = scene.apply_tile_grid(&grid, &state.tile_sets);
    }
    if let Some(table) = resource(&format!("mapTable{}.bytes", scene.map_id)) {
        let mut reader = nro_protocol::MessageReader::new(&table);
        let count = reader.read_u16().unwrap_or(0);
        for _ in 0..count {
            let (Ok(def_id), Ok(tile_x), Ok(tile_y)) =
                (reader.read_i16(), reader.read_i16(), reader.read_i16())
            else {
                break;
            };
            if let Some(definition) = usize::try_from(def_id)
                .ok()
                .and_then(|index| state.bg_item_defs.get(index))
            {
                scene.bg_items.push(PlacedBgItem {
                    def_id,
                    image_id: definition.image_id,
                    layer: definition.layer,
                    x: i32::from(tile_x) * TILE_SIZE,
                    y: i32::from(tile_y) * TILE_SIZE,
                    dx: definition.dx,
                    dy: definition.dy,
                    trans: 0,
                });
            }
        }
    }
    scene
}

pub fn creation_camera(scene: &MapState, width: f32, height: f32) -> macroquad::prelude::Vec2 {
    let width = width as i32;
    let height = height as i32;
    let anchor_y = if width <= 200 { 365 } else { 350 };
    macroquad::prelude::vec2(
        (168 - (height - 120) + width / 6)
            .max(24)
            .min(scene.pixel_width() - 24 - width) as f32,
        (anchor_y - height * 2 / 3)
            .max(0)
            .min(scene.pixel_height() - 24 - height) as f32,
    )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ServerStatus {
    #[default]
    Unknown,
    Checking,
    Online,
    Offline,
}

#[derive(Default)]
struct ServerReachabilityProbe {
    host: String,
    port: u16,
    status: ServerStatus,
    #[cfg(not(target_arch = "wasm32"))]
    in_flight: bool,
    #[cfg(not(target_arch = "wasm32"))]
    last_checked: Option<Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    rx: Option<Receiver<(String, u16, bool)>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LoginStage {
    #[default]
    ServerList,
    Credentials,
    Servers,
    Options,
    Endpoint,
    Registration,
    Accounts,
    AccountEditor,
    AccountServers,
}

pub struct LoginFlow {
    pub stage: LoginStage,
    pub selected: usize,
    pub waiting_since: Option<Instant>,
    pub creating_character: bool,
    pub endpoint_input: String,
    pub registration: [String; 9],
    pub registration_focus: usize,
    pub background_id: i8,
    pub offline_preview: bool,
    pub guest_username: String,
    pub is_guest: bool,
    pub remembered_username: String,
    pub remembered_password: String,
    pub accounts: Vec<crate::rms::SavedAccount>,
    pub account_draft: crate::rms::SavedAccount,
    pub editing_account: Option<usize>,
    pub account_scroll: usize,
    pub reconnect_at: Option<Instant>,
    pub reconnect_attempts: u8,
    pub reconnect_was_guest: bool,
    pub server_disconnect_reason: Option<(String, Instant)>,
    server_probe: ServerReachabilityProbe,
}

impl Default for LoginFlow {
    fn default() -> Self {
        let milliseconds = unix_time().as_millis();
        let background_id = match (milliseconds % 9) as i8 {
            5 | 6 => 4,
            background => background,
        };
        Self {
            stage: LoginStage::default(),
            selected: 0,
            waiting_since: None,
            creating_character: false,
            endpoint_input: String::new(),
            registration: Default::default(),
            registration_focus: 7,
            background_id,
            offline_preview: false,
            guest_username: String::new(),
            is_guest: false,
            remembered_username: String::new(),
            remembered_password: String::new(),
            accounts: Vec::new(),
            account_draft: Default::default(),
            editing_account: None,
            account_scroll: 0,
            reconnect_at: None,
            reconnect_attempts: 0,
            reconnect_was_guest: false,
            server_disconnect_reason: None,
            server_probe: ServerReachabilityProbe::default(),
        }
    }
}

impl LoginFlow {
    pub fn reset_server_probe(&mut self) {
        self.server_probe = ServerReachabilityProbe::default();
    }

    #[must_use]
    pub fn server_status(&self, host: &str, port: u16, connected: bool) -> ServerStatus {
        if connected {
            return ServerStatus::Online;
        }
        if self.server_probe.host == host && self.server_probe.port == port {
            self.server_probe.status
        } else {
            ServerStatus::Unknown
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn tick_server_probe(&mut self, host: &str, port: u16, connected: bool) {
        let endpoint_changed = self.server_probe.host != host || self.server_probe.port != port;
        if endpoint_changed {
            self.server_probe.host = host.to_owned();
            self.server_probe.port = port;
            self.server_probe.status = if connected {
                ServerStatus::Online
            } else {
                ServerStatus::Unknown
            };
            self.server_probe.in_flight = false;
            self.server_probe.last_checked = None;
            self.server_probe.rx = None;
        }

        if let Some(rx) = &self.server_probe.rx {
            while let Ok((res_host, res_port, online)) = rx.try_recv() {
                if res_host == self.server_probe.host && res_port == self.server_probe.port {
                    self.server_probe.status = if online {
                        ServerStatus::Online
                    } else {
                        ServerStatus::Offline
                    };
                    self.server_probe.in_flight = false;
                    self.server_probe.last_checked = Some(Instant::now());
                }
            }
        }

        if connected {
            self.server_probe.status = ServerStatus::Online;
            self.server_probe.in_flight = false;
            self.server_probe.last_checked = Some(Instant::now());
            return;
        }

        if host.trim().is_empty() || port == 0 || self.server_probe.in_flight {
            return;
        }

        let due = self
            .server_probe
            .last_checked
            .is_none_or(|since| since.elapsed() >= SERVER_PROBE_INTERVAL);
        if !due {
            return;
        }

        if self.server_probe.status == ServerStatus::Unknown {
            self.server_probe.status = ServerStatus::Checking;
        }
        self.server_probe.in_flight = true;
        let (tx, rx) = mpsc::channel();
        self.server_probe.rx = Some(rx);
        let probe_host = host.to_owned();
        let _ = std::thread::Builder::new()
            .name("server-probe".to_owned())
            .spawn(move || {
                let online = probe_tcp_reachable(&probe_host, port, SERVER_PROBE_TIMEOUT);
                let _ = tx.send((probe_host, port, online));
            });
    }

    #[cfg(target_arch = "wasm32")]
    pub fn tick_server_probe(&mut self, host: &str, port: u16, connected: bool) {
        if self.server_probe.host != host || self.server_probe.port != port {
            self.server_probe.host = host.to_owned();
            self.server_probe.port = port;
        }
        self.server_probe.status = if connected {
            ServerStatus::Online
        } else {
            ServerStatus::Unknown
        };
    }
    pub fn waiting(&self) -> bool {
        self.waiting_since.is_some()
    }

    pub fn finish(&mut self) {
        self.waiting_since = None;
    }

    pub fn open(&mut self, stage: LoginStage) {
        self.stage = stage;
        self.selected = 0;
    }

    pub fn open_registration(&mut self, have_name: bool) {
        self.finish();
        self.creating_character = false;
        self.open(LoginStage::Registration);
        self.registration = Default::default();
        self.registration_focus = 7;
        if have_name {
            for (field, value) in self.registration.iter_mut().zip([
                "01",
                "01",
                "1990",
                "TP.HCM",
                "123456789",
                "01/01/2005",
                "TP.HCM",
            ]) {
                *field = value.to_owned();
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServerEntry {
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[must_use]
pub fn is_local_endpoint(host: &str) -> bool {
    matches!(host.trim(), "127.0.0.1" | "localhost" | "::1")
}

pub fn servers(state: &GameState) -> Vec<ServerEntry> {
    #[cfg(target_arch = "wasm32")]
    {
        vec![ServerEntry {
            name: "Ngọc Rồng Chill".to_owned(),
            host: state.server_host.clone(),
            port: state.server_port,
        }]
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        native_servers(state)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_servers(state: &GameState) -> Vec<ServerEntry> {
    let mut entries = state
        .server_list_line
        .split(',')
        .filter_map(|entry| {
            let mut fields = entry.split(':');
            let name = fields.next()?.trim();
            let host = fields.next()?.trim();
            let port = fields
                .next()?
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)?;
            if name.is_empty() || host.is_empty() {
                return None;
            }
            Some(ServerEntry {
                name: name.to_owned(),
                host: host.to_owned(),
                port,
            })
        })
        .collect::<Vec<_>>();
    if !entries
        .iter()
        .any(|entry| entry.host == state.server_host && entry.port == state.server_port)
    {
        let fallback_name = if state.local_test_mode || is_local_endpoint(&state.server_host) {
            crate::client_config::LOCAL_TEST_SERVER_NAME.to_owned()
        } else {
            "Ngọc Rồng Chill".to_owned()
        };
        entries.insert(
            0,
            ServerEntry {
                name: fallback_name,
                host: state.server_host.clone(),
                port: state.server_port,
            },
        );
    }
    entries
}

pub fn server_name(state: &GameState) -> String {
    if state.local_test_mode && is_local_endpoint(&state.server_host) {
        return format!(
            "{} ({})",
            crate::client_config::LOCAL_TEST_SERVER_NAME,
            state.server_port
        );
    }
    servers(state)
        .into_iter()
        .find(|entry| entry.host == state.server_host && entry.port == state.server_port)
        .map_or_else(|| "Ngọc Rồng Chill".to_owned(), |entry| entry.name)
}

pub fn switch_to_local_test(
    state: &mut GameState,
    assets: &mut crate::assets::AssetStore,
    net: &mut NetworkSession,
) {
    if !is_local_endpoint(&state.server_host) {
        state.online_server_fallback = Some((state.server_host.clone(), state.server_port));
    }
    state.local_test_mode = true;
    select_server(
        state,
        net,
        crate::client_config::LOCAL_TEST_HOST.to_owned(),
        crate::client_config::LOCAL_TEST_PORT,
        assets.zoom_level,
    );
    assets.configure_server(&state.server_host, state.server_port);
    state.push_log(format!(
        "Đã chuyển sang máy chủ Test Local ({}:{}).",
        state.server_host, state.server_port
    ));
}

pub fn switch_to_online(
    state: &mut GameState,
    assets: &mut crate::assets::AssetStore,
    net: &mut NetworkSession,
) {
    let target = state
        .online_server_fallback
        .clone()
        .or_else(|| {
            servers(state)
                .into_iter()
                .find(|entry| !is_local_endpoint(&entry.host))
                .map(|entry| (entry.host, entry.port))
        })
        .or_else(|| {
            let url = crate::client_config::pinned_remote_server_list_url();
            let remote = crate::client_config::fetch_remote_server_list(&url).ok()?;
            state.server_list_line = remote.server_list_line;
            remote
                .entries
                .first()
                .map(|entry| (entry.host.clone(), entry.port))
        });

    let Some((host, port)) = target else {
        state.modal_notice =
            Some("Không thể tải danh sách máy chủ Online. Kiểm tra kết nối mạng.".to_owned());
        return;
    };
    state.local_test_mode = false;
    state.online_server_fallback = Some((host.clone(), port));
    select_server(state, net, host, port, assets.zoom_level);
    assets.configure_server(&state.server_host, state.server_port);
    state.push_log(format!(
        "Đã quay về máy chủ Online ({}:{}).",
        state.server_host, state.server_port
    ));
}

pub fn parse_endpoint(text: &str) -> Option<(String, u16)> {
    let (host, port) = text.trim().rsplit_once(':')?;
    if host.is_empty()
        || host.contains(char::is_whitespace)
        || host.contains('/')
        || host.contains('=')
    {
        return None;
    }
    Some((
        host.to_owned(),
        port.parse::<u16>().ok().filter(|port| *port > 0)?,
    ))
}

pub fn select_server(
    state: &mut GameState,
    net: &mut NetworkSession,
    host: String,
    port: u16,
    zoom: u8,
) {
    net.close();
    crate::resources::disconnected(state);
    state.reset_server_catalog();
    state.player.have_pet = false;
    state.capsule_maps.clear();
    state.achievements.clear();
    state.consignment_pages = [0; 5];
    state.server_host = host;
    state.server_port = port;
    state.local_test_mode = is_local_endpoint(&state.server_host);
    state.login.guest_username = if state.login.offline_preview {
        String::new()
    } else {
        crate::rms::load_guest_username(&state.server_host, state.server_port)
    };
    state.login.is_guest = false;
    cancel_auto_reconnect(state);
    state.login.reset_server_probe();
    persist(state, zoom);
    state.login.open(LoginStage::ServerList);
}

#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn probe_tcp_reachable(host: &str, port: u16, timeout: Duration) -> bool {
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug)]
pub struct LoginLayout {
    pub popup: Rect,
    pub account: Rect,
    pub password: Rect,
    pub confirm: Rect,
    pub forgot_password: Rect,
    pub logo_x: f32,
    pub logo_y: f32,
}

impl LoginLayout {
    pub fn new(width: f32, height: f32) -> Self {
        let center_x = (width as i32 / 2) as f32;
        let center_y = (height as i32 / 2) as f32;
        let columns = if width <= 184.0 { 3.0 } else { 4.0 };
        let x = center_x - (columns * 32.0 + 56.0) * 0.5;
        let y = (center_y - 30.0).min(height - 136.0);
        Self {
            popup: Rect::new(
                x,
                y - 10.0,
                if width < 200.0 { 160.0 } else { 180.0 },
                105.0,
            ),
            account: Rect::new(
                x + 10.0,
                y + 20.0,
                if width < 200.0 { 140.0 } else { 160.0 },
                FIELD_HEIGHT,
            ),
            password: Rect::new(
                x + 10.0,
                y + 55.0,
                if width < 200.0 { 140.0 } else { 160.0 },
                FIELD_HEIGHT,
            ),
            confirm: Rect::new(center_x - 84.0, y + 110.0, 76.0, 24.0),
            forgot_password: Rect::new(center_x + 3.0, y + 110.0, 76.0, 24.0),
            logo_x: center_x,
            logo_y: y - 30.0 + if height <= 220.0 { 5.0 } else { 0.0 },
        }
    }
}

pub fn normalized_credentials(
    username: &str,
    password: &str,
    saved: &SavedClientConfig,
) -> Option<(String, String)> {
    let username = if username.trim().is_empty() {
        saved.username.trim()
    } else {
        username.trim()
    };
    let password = if password.trim().is_empty() {
        saved.password.trim()
    } else {
        password.trim()
    };
    if username.is_empty() || password.is_empty() {
        return None;
    }
    Some((username.to_owned(), password.to_owned()))
}

pub fn persist(state: &GameState, zoom: u8) {
    if state.login.offline_preview || crate::qltk_bridge::is_qltk_managed() {
        return;
    }
    save_client_config(&SavedClientConfig {
        host: state.server_host.clone(),
        port: state.server_port,
        username: state.login.remembered_username.clone(),
        password: state.login.remembered_password.clone(),
        zoom_level: zoom,
    });
}

fn send_request(
    state: &mut GameState,
    net: &mut NetworkSession,
    packet: nro_protocol::Message,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if !allow_request(state) {
        return;
    }
    if state.login.waiting() {
        return;
    }
    if !net.is_handshake_complete() {
        state.resources.begin_connection();
        net.connect(&state.server_host, state.server_port, width, height, zoom);
    }
    state.modal_notice = None;
    if state.resources.phase != crate::resources::ResourcePhase::Ready {
        state.resources.pending_login = Some(packet);
        state.login.waiting_since = None;
        return;
    }
    state.login.waiting_since = Some(Instant::now());
    if !net.send(packet) {
        connection_failed(state, "Không thể kết nối, xin thử lại.");
    }
}

pub fn begin_account_login(
    state: &mut GameState,
    net: &mut NetworkSession,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if !allow_request(state) {
        return;
    }
    if state.login.waiting() {
        return;
    }
    let saved = load_saved_config();
    let Some((username, password)) =
        normalized_credentials(&state.username, &state.password, &saved)
    else {
        state.login.open(LoginStage::Credentials);
        return;
    };
    state.username = username;
    state.password = password;
    state.login.remembered_username = state.username.clone();
    state.login.remembered_password = state.password.clone();
    state.login.is_guest = false;
    persist(state, zoom);
    match build_login(&state.username, &state.password, 0) {
        Ok(packet) => send_request(state, net, packet, width, height, zoom),
        Err(_) => connection_failed(state, "Tài khoản hoặc mật khẩu không hợp lệ."),
    }
}

pub fn begin_guest_login(
    state: &mut GameState,
    net: &mut NetworkSession,
    width: i32,
    height: i32,
    zoom: u8,
) {
    state.login.is_guest = true;
    if let Ok(packet) = build_guest_login("") {
        send_request(state, net, packet, width, height, zoom);
    }
}

pub fn resume_guest_login(
    state: &mut GameState,
    net: &mut NetworkSession,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if state.login.guest_username.is_empty() {
        begin_guest_login(state, net, width, height, zoom);
        return;
    }
    state.login.is_guest = true;
    if let Ok(packet) = build_login(&state.login.guest_username, "", 1) {
        send_request(state, net, packet, width, height, zoom);
    }
}

pub fn submit_registration(
    state: &mut GameState,
    net: &mut NetworkSession,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if !allow_request(state) {
        return;
    }
    if state.login.waiting() {
        return;
    }
    if state
        .login
        .registration
        .iter()
        .any(|value| value.trim().is_empty())
    {
        state.modal_notice = Some("Vui lòng điền đầy đủ thông tin".to_owned());
        return;
    }
    state.username = state.login.registration[7].trim().to_owned();
    state.password = state.login.registration[8].trim().to_owned();
    state.login.remembered_username = state.username.clone();
    state.login.remembered_password = state.password.clone();
    if let Ok(packet) = build_registration(&state.login.registration) {
        persist(state, zoom);
        send_request(state, net, packet, width, height, zoom);
    }
}

fn allow_request(state: &mut GameState) -> bool {
    if state.login.offline_preview {
        state.modal_notice =
            Some("Bản xem thử ngoại tuyến không gửi đăng nhập hoặc lưu tài khoản.".to_owned());
        false
    } else {
        true
    }
}

pub fn edit_account(state: &mut GameState, index: Option<usize>) {
    state.login.account_draft = index
        .and_then(|index| state.login.accounts.get(index).cloned())
        .unwrap_or_else(|| crate::rms::SavedAccount {
            server_name: server_name(state),
            host: state.server_host.clone(),
            port: state.server_port,
            ..Default::default()
        });
    state.login.editing_account = index;
    state.login.open(LoginStage::AccountEditor);
}

pub fn save_account_draft(state: &mut GameState) {
    let account = &state.login.account_draft;
    if account.username.trim().is_empty()
        || account.password.is_empty()
        || account.host.is_empty()
        || account.port == 0
    {
        state.modal_notice = Some("Vui lòng nhập tài khoản, mật khẩu và chọn máy chủ.".to_owned());
        return;
    }
    let account = account.clone();
    if let Some(index) = state
        .login
        .editing_account
        .filter(|index| *index < state.login.accounts.len())
    {
        state.login.accounts[index] = account;
        state.login.selected = index;
    } else {
        state.login.accounts.push(account);
        state.login.selected = state.login.accounts.len() - 1;
    }
    if !state.login.offline_preview {
        crate::rms::save_accounts(&state.login.accounts);
    }
    state.login.editing_account = None;
    state.login.stage = LoginStage::Accounts;
}

pub fn remove_account(state: &mut GameState, index: usize) {
    if index < state.login.accounts.len() {
        state.login.accounts.remove(index);
        state.login.selected = index.min(state.login.accounts.len().saturating_sub(1));
        if !state.login.offline_preview {
            crate::rms::save_accounts(&state.login.accounts);
        }
    }
}

pub fn login_selected_account(
    state: &mut GameState,
    net: &mut NetworkSession,
    index: usize,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if !allow_request(state) {
        return;
    }
    if let Some(account) = state.login.accounts.get(index).cloned() {
        select_server(state, net, account.host, account.port, zoom);
        state.username = account.username;
        state.password = account.password;
        begin_account_login(state, net, width, height, zoom);
    }
}

pub fn begin_character_creation(state: &mut GameState, net: &mut NetworkSession) {
    if !allow_request(state) || state.login.waiting() {
        return;
    }
    let name = state.new_char_name.trim();
    if !(5..=15).contains(&name.chars().count()) {
        state.modal_notice = Some("Tên nhân vật phải từ 5 đến 15 ký tự".to_owned());
        return;
    }
    let gender = state.new_char_gender.clamp(0, 2) as usize;
    let hair = state.new_char_hair.clamp(0, 2) as usize;
    if let Ok(packet) = build_create_character(name, gender as i8, HAIR_IDS[gender][hair]) {
        if net.send(packet) {
            state.login.creating_character = true;
            state.login.waiting_since = Some(Instant::now());
        } else {
            state.modal_notice = Some("Mất kết nối với máy chủ. Vui lòng thử lại.".to_owned());
        }
    }
}

pub fn cancel_auto_reconnect(state: &mut GameState) {
    state.login.reconnect_at = None;
    state.login.reconnect_attempts = 0;
}

pub fn record_server_disconnect_notice(state: &mut GameState, text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    state.login.server_disconnect_reason = Some((trimmed.to_owned(), Instant::now()));
}

#[must_use]
pub fn is_non_retryable_disconnect_reason(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    [
        "đăng nhập ở nơi khác",
        "dang nhap o noi khac",
        "bị đăng xuất",
        "bi dang xuat",
        "bị khóa",
        "bi khoa",
        "tài khoản khóa",
        "tai khoan khoa",
        "bị cấm",
        "bi cam",
        "quản trị viên",
        "quan tri vien",
        "bất thường",
        "bat thuong",
        "thao tác quá nhanh",
        "thao tac qua nhanh",
        "spam",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[must_use]
pub fn looks_like_disconnect_notice(text: &str) -> bool {
    let lower = text.to_lowercase();
    is_non_retryable_disconnect_reason(&lower)
        || lower.contains("bảo trì")
        || lower.contains("bao tri")
        || lower.contains("ngắt kết nối")
        || lower.contains("ngat ket noi")
}

pub fn connection_failed(state: &mut GameState, reason: &str) {
    let was_waiting = state.login.waiting() || state.resources.busy();
    let was_in_game = matches!(state.screen, ScreenMode::Game | ScreenMode::Loading);
    let was_reconnecting = state.login.reconnect_attempts > 0;

    // Preserve any specific kick/eviction/maintenance notice sent by the server just before closing.
    let recent_server_reason = state
        .login
        .server_disconnect_reason
        .take()
        .filter(|(_, received_at)| received_at.elapsed() <= Duration::from_secs(6))
        .map(|(text, _)| text);
    let effective_reason = recent_server_reason
        .as_deref()
        .unwrap_or(reason)
        .to_owned();
    let suppress_reconnect = recent_server_reason
        .as_deref()
        .is_some_and(is_non_retryable_disconnect_reason);

    let can_reconnect = !suppress_reconnect
        && (was_in_game || was_reconnecting)
        && state.mod_config.auto_reconnect
        && !state.login.offline_preview
        && (!state.username.is_empty() || state.login.is_guest);
    crate::resources::disconnected(state);
    state.reset_session_state();
    state.player.have_pet = false;
    state.capsule_maps.clear();
    state.achievements.clear();
    state.consignment_pages = [0; 5];
    state.login.finish();
    if suppress_reconnect {
        cancel_auto_reconnect(state);
        state.screen = ScreenMode::Login;
        state.modal_notice = Some(effective_reason);
        state.map.is_loading = false;
        state.active_panel = crate::state::ActivePanel::None;
    } else if can_reconnect {
        const BACKOFF_SECS: [u64; 6] = [3, 5, 8, 12, 18, 25];
        let delay = BACKOFF_SECS[usize::from(state.login.reconnect_attempts).min(BACKOFF_SECS.len() - 1)];
        state.login.reconnect_attempts = state.login.reconnect_attempts.saturating_add(1);
        state.login.reconnect_was_guest = state.login.is_guest;
        state.login.reconnect_at = Some(Instant::now() + Duration::from_secs(delay));
        state.screen = ScreenMode::Login;
        state.modal_notice = Some(format!(
            "{effective_reason}\nTự kết nối lại sau {delay}s (lần {})...",
            state.login.reconnect_attempts
        ));
        state.map.is_loading = false;
        state.active_panel = crate::state::ActivePanel::None;
    } else if was_waiting || was_in_game || recent_server_reason.is_some() {
        state.screen = ScreenMode::Login;
        state.modal_notice = Some(effective_reason);
        state.map.is_loading = false;
        state.active_panel = crate::state::ActivePanel::None;
    }
}

pub fn tick_auto_reconnect(
    state: &mut GameState,
    net: &mut NetworkSession,
    width: i32,
    height: i32,
    zoom: u8,
) {
    if state.screen == ScreenMode::Game {
        cancel_auto_reconnect(state);
        return;
    }
    if !state.mod_config.auto_reconnect || state.login.offline_preview {
        cancel_auto_reconnect(state);
        return;
    }
    if state.screen != ScreenMode::Login || state.login.waiting() || state.resources.busy() {
        return;
    }
    let Some(target_at) = state.login.reconnect_at else {
        return;
    };
    let now = Instant::now();
    if now < target_at {
        let secs = target_at.saturating_duration_since(now).as_secs() + 1;
        state.status_banner = format!(
            "Tự kết nối lại sau {secs}s (lần {})...",
            state.login.reconnect_attempts
        );
        return;
    }
    state.login.reconnect_at = None;
    state.modal_notice = None;
    state.push_log(format!(
        "Đang tự động kết nối lại (lần {})...",
        state.login.reconnect_attempts
    ));
    if state.login.reconnect_was_guest {
        begin_guest_login(state, net, width, height, zoom);
    } else {
        begin_account_login(state, net, width, height, zoom);
    }
}

pub fn update(state: &mut GameState, net: &mut NetworkSession) {
    crate::resources::update(state, net);
    crate::map_transition::update(state, net);
    if state.screen == ScreenMode::Login && !state.login.offline_preview {
        state.login.tick_server_probe(
            &state.server_host,
            state.server_port,
            net.is_connected(),
        );
    }
    if state.screen == ScreenMode::Game
        || (state.screen == ScreenMode::CreateChar && !state.login.creating_character)
    {
        state.login.finish();
    }
    if state
        .login
        .waiting_since
        .is_some_and(|since| since.elapsed() >= LOGIN_TIMEOUT)
    {
        net.close();
        connection_failed(state, "Mất kết nối với máy chủ. Vui lòng thử lại.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_submission_waits_for_resources_without_starting_login_timeout() {
        let mut state = GameState::new("mock".to_owned(), 14445);
        state.resources.begin_connection();
        let (mut network, sent) = NetworkSession::recording();
        let packet = build_login("synthetic", "synthetic", 0).unwrap();
        send_request(&mut state, &mut network, packet.clone(), 1024, 600, 2);
        assert_eq!(state.resources.pending_login, Some(packet));
        assert!(!state.login.waiting());
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn reconnect_does_not_leave_an_old_map_timeout_armed() {
        let mut state = GameState::new("mock".to_owned(), 14445);
        state.screen = ScreenMode::Loading;
        state.transition.started_at = Some(Instant::now());
        state.transition.receiving = true;
        state.pending_map_info = Some(vec![1]);
        connection_failed(&mut state, "test disconnect");
        assert!(state.transition.started_at.is_none());
        assert!(state.pending_map_info.is_none());
        assert_eq!(state.screen, ScreenMode::Login);
    }

    #[test]
    fn login_layout_matches_csharp_pc_logical_coordinates() {
        let layout = LoginLayout::new(512.0, 300.0);
        assert_eq!(layout.popup, Rect::new(164.0, 110.0, 180.0, 105.0));
        assert_eq!(layout.account, Rect::new(174.0, 140.0, 160.0, FIELD_HEIGHT));
        assert_eq!(layout.password.y, 175.0);
        assert_eq!(layout.confirm, Rect::new(172.0, 230.0, 76.0, 24.0));
        assert_eq!((layout.logo_x, layout.logo_y), (256.0, 90.0));
    }

    #[test]
    fn login_commands_remain_reachable_on_short_windows_without_moving_the_pc_layout() {
        for height in [160.0, 180.0, 200.0, 220.0, 300.0] {
            let layout = LoginLayout::new(320.0, height);
            assert!(layout.popup.y >= 0.0);
            assert!(layout.password.bottom() < layout.popup.bottom());
            assert!(layout.popup.bottom() < layout.confirm.y);
            assert!(layout.confirm.bottom() <= height - 2.0);
            assert!(layout.forgot_password.bottom() <= height - 2.0);
        }
    }

    #[test]
    fn credentials_trim_and_fall_back_to_saved_account_like_login_scr() {
        let saved = SavedClientConfig {
            username: "testuser".to_owned(),
            password: "testpass".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            normalized_credentials(" newuser ", " pass ", &saved),
            Some(("newuser".to_owned(), "pass".to_owned()))
        );
        assert_eq!(
            normalized_credentials("", "", &saved),
            Some(("testuser".to_owned(), "testpass".to_owned()))
        );
        assert!(normalized_credentials("", "", &SavedClientConfig::default()).is_none());
    }

    #[test]
    fn server_list_keeps_configured_endpoint_until_user_selects_another() {
        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        state.server_list_line = "Remote:example.test:14446:0,0,0".to_owned();
        assert_eq!(servers(&state).len(), 2);
        assert_eq!(servers(&state)[0].host, "127.0.0.1");
        assert_eq!(
            parse_endpoint(" localhost:14445 "),
            Some(("localhost".to_owned(), 14445))
        );
        for invalid in [
            "localhost:0",
            "localhost:99999",
            "http://example.test:80",
            "bad host:14445",
        ] {
            assert!(parse_endpoint(invalid).is_none());
        }
    }

    #[test]
    fn timeout_clears_wait_and_shows_retry_without_sending_credentials_again() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.login.waiting_since = Some(Instant::now() - LOGIN_TIMEOUT);
        update(&mut state, &mut NetworkSession::new());
        assert!(!state.login.waiting());
        assert!(state.modal_notice.is_some());
    }

    #[test]
    fn registration_prefill_follows_the_server_have_name_flag() {
        let mut flow = LoginFlow::default();
        flow.waiting_since = Some(Instant::now());
        flow.open_registration(true);
        assert_eq!(flow.stage, LoginStage::Registration);
        assert!(!flow.waiting());
        assert_eq!(
            flow.registration,
            [
                "01",
                "01",
                "1990",
                "TP.HCM",
                "123456789",
                "01/01/2005",
                "TP.HCM",
                "",
                ""
            ]
            .map(str::to_owned)
        );
        flow.open_registration(false);
        assert!(flow.registration.iter().all(String::is_empty));
        assert_eq!(flow.registration_focus, 7);
    }

    #[test]
    fn offline_preview_never_uses_saved_credentials_or_starts_a_connection() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.login.offline_preview = true;
        let mut net = NetworkSession::new();
        begin_account_login(&mut state, &mut net, 1024, 600, 2);
        assert!(state.username.is_empty());
        assert!(state.password.is_empty());
        assert!(net.endpoint().is_empty());
        assert!(!state.login.waiting());
        assert!(state.modal_notice.is_some());
        begin_guest_login(&mut state, &mut net, 1024, 600, 2);
        submit_registration(&mut state, &mut net, 1024, 600, 2);
        begin_character_creation(&mut state, &mut net);
        assert!(net.endpoint().is_empty());
        assert!(!state.login.waiting());
    }

    #[test]
    fn creation_scenes_use_original_maps_and_explicit_camera_coordinates() {
        let assets = crate::assets::AssetStore::discover(2);
        if assets.unity_resources_dir.is_none() {
            return;
        }
        let state = GameState::new("offline".to_owned(), 14445);
        for gender in 0..3 {
            let scene = load_creation_scene(&assets, &state, gender);
            assert_eq!(scene.map_id, 39 + gender as i32);
            assert_eq!(scene.tile_id, [1, 5, 9][gender]);
            assert_eq!((scene.tmw, scene.tmh), (32, 22));
            assert_eq!(scene.tiles.len(), 704);
            assert_eq!(
                creation_camera(&scene, 512.0, 300.0),
                macroquad::prelude::vec2(73.0, 150.0)
            );
            assert_eq!(
                creation_camera(&scene, 176.0, 240.0),
                macroquad::prelude::vec2(77.0, 205.0)
            );
        }
    }

    #[test]
    fn account_manager_add_edit_delete_does_not_replace_remembered_login() {
        let mut state = GameState::new("localhost".to_owned(), 14445);
        state.login.offline_preview = true;
        state.login.remembered_username = "remembered-test-user".to_owned();
        edit_account(&mut state, None);
        assert_eq!(state.login.stage, LoginStage::AccountEditor);
        state.login.account_draft.username = "new-test-user".to_owned();
        state.login.account_draft.password = "new-test-pass".to_owned();
        save_account_draft(&mut state);
        assert_eq!(state.login.accounts.len(), 1);
        assert_eq!(state.login.stage, LoginStage::Accounts);
        edit_account(&mut state, Some(0));
        state.login.account_draft.username = "edited-test-user".to_owned();
        save_account_draft(&mut state);
        assert_eq!(state.login.accounts.len(), 1);
        assert_eq!(state.login.accounts[0].username, "edited-test-user");
        assert_eq!(state.login.remembered_username, "remembered-test-user");
        remove_account(&mut state, 0);
        assert!(state.login.accounts.is_empty());
    }

    #[test]
    fn duplicate_login_and_kick_notices_preserve_reason_and_stop_auto_reconnect() {
        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.username = "cuong24102003".to_owned();
        state.mod_config.auto_reconnect = true;

        let evict_msg = "Tài khoản của bạn đã bị đăng xuất do có người đăng nhập ở nơi khác.";
        record_server_disconnect_notice(&mut state, evict_msg);
        connection_failed(&mut state, "Máy chủ đã đóng kết nối");

        assert_eq!(state.screen, ScreenMode::Login);
        assert_eq!(state.modal_notice.as_deref(), Some(evict_msg));
        assert!(state.login.reconnect_at.is_none());
        assert_eq!(state.login.reconnect_attempts, 0);

        // Maintenance notice preserves server text and allows backoff reconnect
        state.screen = ScreenMode::Game;
        let maint_msg = "Máy chủ ngắt kết nối toàn bộ người chơi để bảo trì.";
        record_server_disconnect_notice(&mut state, maint_msg);
        connection_failed(&mut state, "Máy chủ đã đóng kết nối");
        assert!(state.modal_notice.as_deref().unwrap().starts_with(maint_msg));
        assert!(state.login.reconnect_at.is_some());

        // Plain network drop with no kick notice still auto-reconnects
        cancel_auto_reconnect(&mut state);
        state.screen = ScreenMode::Game;
        connection_failed(&mut state, "Máy chủ đã đóng kết nối");
        assert!(state
            .modal_notice
            .as_deref()
            .unwrap()
            .contains("Tự kết nối lại sau"));
        assert!(state.login.reconnect_at.is_some());
    }

    #[test]
    fn server_reachability_probe_reports_online_then_offline() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accept_thread = std::thread::spawn(move || {
            let _ = listener.accept();
        });

        let mut flow = LoginFlow::default();
        assert_eq!(flow.server_status("127.0.0.1", port, false), ServerStatus::Unknown);
        flow.tick_server_probe("127.0.0.1", port, false);
        assert_eq!(flow.server_status("127.0.0.1", port, false), ServerStatus::Checking);

        let deadline = Instant::now() + Duration::from_secs(3);
        while flow.server_status("127.0.0.1", port, false) != ServerStatus::Online {
            assert!(Instant::now() < deadline, "server probe did not report Online in time");
            std::thread::sleep(Duration::from_millis(15));
            flow.tick_server_probe("127.0.0.1", port, false);
        }
        let _ = accept_thread.join();

        flow.reset_server_probe();
        assert!(!probe_tcp_reachable("127.0.0.1", port, Duration::from_millis(250)));
    }

    #[test]
    fn local_test_switch_preserves_and_restores_online_endpoint() {
        let mut state = GameState::new("103.50.10.20".to_owned(), 14445);
        state.login.offline_preview = true;
        let cache = std::env::temp_dir().join("cuongbro-local-switch-test");
        let mut assets = crate::assets::AssetStore::standalone(2, &cache);
        let mut net = NetworkSession::new();

        switch_to_local_test(&mut state, &mut assets, &mut net);
        assert!(state.local_test_mode);
        assert_eq!(state.server_host, crate::client_config::LOCAL_TEST_HOST);
        assert_eq!(state.server_port, crate::client_config::LOCAL_TEST_PORT);
        assert_eq!(
            state.online_server_fallback,
            Some(("103.50.10.20".to_owned(), 14445))
        );
        assert!(server_name(&state).contains(crate::client_config::LOCAL_TEST_SERVER_NAME));

        switch_to_online(&mut state, &mut assets, &mut net);
        assert!(!state.local_test_mode);
        assert_eq!(state.server_host, "103.50.10.20");
        assert_eq!(state.server_port, 14445);
        let _ = std::fs::remove_dir_all(cache);
    }
}
