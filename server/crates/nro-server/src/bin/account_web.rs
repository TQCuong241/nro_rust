#[path = "account_web/farm_info.rs"]
mod farm_info;

use farm_info::FarmInfo;
use nro_data::GameCatalog;
use nro_persistence::{
    AccountRegistrationOutcome, AccountRepository, MongoDbConfig, MongoDbRepository,
    PlayerRepository,
};
use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::hash::Hash;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_BIND_ADDR: &str = "0.0.0.0:80";
const MAX_CONCURRENT_DOWNLOADS: usize = 6;
const DEFAULT_GAME_HOST: &str = "127.0.0.1";
const DEFAULT_GAME_PORT: u16 = 14_445;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(6);
const LOGIN_MINIMUM_DURATION: Duration = Duration::from_millis(350);
const SESSION_LIFETIME: Duration = Duration::from_hours(12);
const MAX_REQUEST_BODY: usize = 4 * 1024;
const MAX_REQUEST_LINE_BYTES: usize = 2 * 1024;
const MAX_REQUEST_HEADER_LINE_BYTES: usize = 4 * 1024;
const MAX_REQUEST_HEADER_BYTES: usize = 16 * 1024;
const MAX_REQUEST_HEADERS: usize = 32;
const MAX_CONNECTIONS: usize = 512;
const MAX_CONNECTIONS_PER_IP: usize = 24;
const MAX_WS_CLIENTS: usize = 128;
const MAX_WS_FRAME_BYTES: usize = 1024 * 1024;
const WS_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_RATE_LIMIT_ENTRIES: usize = 20_000;
const MAX_SESSIONS: usize = 4_096;
const PC_DOWNLOAD_FILE: &str = "NroChill-PC.zip";
const ANDROID_DOWNLOAD_FILE: &str = "NroChill.apk";
const RES_DOWNLOAD_FILE: &str = "res.zip";
const WEB_CLIENT_WASM_FILE: &str = "cuongbro-client.wasm";

const CLOUDFLARE_IPV4_RANGES: [(Ipv4Addr, u8); 15] = [
    (Ipv4Addr::new(173, 245, 48, 0), 20),
    (Ipv4Addr::new(103, 21, 244, 0), 22),
    (Ipv4Addr::new(103, 22, 200, 0), 22),
    (Ipv4Addr::new(103, 31, 4, 0), 22),
    (Ipv4Addr::new(141, 101, 64, 0), 18),
    (Ipv4Addr::new(108, 162, 192, 0), 18),
    (Ipv4Addr::new(190, 93, 240, 0), 20),
    (Ipv4Addr::new(188, 114, 96, 0), 20),
    (Ipv4Addr::new(197, 234, 240, 0), 22),
    (Ipv4Addr::new(198, 41, 128, 0), 17),
    (Ipv4Addr::new(162, 158, 0, 0), 15),
    (Ipv4Addr::new(104, 16, 0, 0), 13),
    (Ipv4Addr::new(104, 24, 0, 0), 14),
    (Ipv4Addr::new(172, 64, 0, 0), 13),
    (Ipv4Addr::new(131, 0, 72, 0), 22),
];
const CLOUDFLARE_IPV6_RANGES: [(Ipv6Addr, u8); 7] = [
    (Ipv6Addr::new(0x2400, 0xcb00, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2606, 0x4700, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2803, 0xf800, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2405, 0xb500, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2405, 0x8100, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2a06, 0x98c0, 0, 0, 0, 0, 0, 0), 29),
    (Ipv6Addr::new(0x2c0f, 0xf248, 0, 0, 0, 0, 0, 0), 32),
];

const INDEX_HTML: &str = include_str!("account_web/index.html");
const ACCOUNT_CSS: &str = include_str!("account_web/account.css");
const ACCOUNT_JS: &str = include_str!("account_web/account.js");
const FARM_JS: &str = include_str!("account_web/farm.js");
const USER_BACKGROUND_JPG: &[u8] = include_bytes!("../../../../bgr.jpg");

fn load_asset_str(filename: &str, embedded: &'static str) -> String {
    let candidates = [
        format!("crates/nro-server/src/bin/account_web/{filename}"),
        format!("src/bin/account_web/{filename}"),
        format!("account_web/{filename}"),
    ];
    for path in candidates {
        if let Ok(content) = fs::read_to_string(&path) {
            return content;
        }
    }
    embedded.to_string()
}

fn load_asset_bytes(filename: &str, embedded: &'static str) -> Vec<u8> {
    let candidates = [
        format!("crates/nro-server/src/bin/account_web/{filename}"),
        format!("src/bin/account_web/{filename}"),
        format!("account_web/{filename}"),
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(&path) {
            return bytes;
        }
    }
    embedded.as_bytes().to_vec()
}

const FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><radialGradient id="g" cx="35%" cy="25%"><stop stop-color="#ffd665"/><stop offset="1" stop-color="#ef6b22"/></radialGradient></defs><circle cx="32" cy="32" r="29" fill="url(#g)" stroke="#173f39" stroke-width="4"/><path d="m32 14 4.3 8.8 9.7 1.4-7 6.8 1.7 9.7-8.7-4.6-8.7 4.6L25 31l-7-6.8 9.7-1.4z" fill="#a51f1f"/></svg>"##;

#[derive(Clone)]
struct CachedDownloadMeta {
    size_bytes: u64,
    updated_at_ms: u64,
    sha256: String,
}

struct AppState {
    catalog: Arc<GameCatalog>,
    data_dir: PathBuf,
    repository: MongoDbRepository,
    farm_info: RwLock<FarmInfo>,
    download_dir: PathBuf,
    web_client_dir: PathBuf,
    download_meta_cache: Mutex<HashMap<String, CachedDownloadMeta>>,
    concurrent_downloads: AtomicUsize,
    active_ws_clients: AtomicUsize,
    rate_limits: Mutex<RateLimitState>,
    sessions: Mutex<HashMap<String, Session>>,
    game_host: String,
    game_port: u16,
    secure_cookies: bool,
    trust_cloudflare: bool,
    started_at: Instant,
}

struct Session {
    username: String,
    expires_at: Instant,
}

#[derive(Default)]
struct ConnectionCounts {
    total: usize,
    per_ip: HashMap<IpAddr, usize>,
}

struct ConnectionGuard {
    counts: Arc<Mutex<ConnectionCounts>>,
    ip: IpAddr,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        let Ok(mut counts) = self.counts.lock() else {
            return;
        };
        counts.total = counts.total.saturating_sub(1);
        if let Some(per_ip) = counts.per_ip.get_mut(&self.ip) {
            *per_ip = per_ip.saturating_sub(1);
            if *per_ip == 0 {
                counts.per_ip.remove(&self.ip);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct RateBucket {
    started_at: Instant,
    last_seen: Instant,
    count: u32,
}

#[derive(Default)]
struct RateLimitState {
    requests: HashMap<IpAddr, RateBucket>,
    login_ips: HashMap<IpAddr, RateBucket>,
    login_users: HashMap<String, RateBucket>,
    registrations: HashMap<IpAddr, RateBucket>,
}

struct RequestHead {
    method: String,
    target: String,
    content_length: usize,
    content_type: Option<String>,
    host: Option<String>,
    origin: Option<String>,
    cookie: Option<String>,
    csrf_token: Option<String>,
    fetch_site: Option<String>,
    cf_connecting_ip: Option<String>,
    if_none_match: Option<String>,
    upgrade: Option<String>,
    sec_websocket_key: Option<String>,
    sec_websocket_version: Option<String>,
}

struct RequestReadError {
    status: u16,
    message: String,
}

#[derive(Clone, Copy)]
struct DownloadSpec {
    file_name: &'static str,
    content_type: &'static str,
    content_disposition: &'static str,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file_props = nro_server::config::load_file_properties()?;
    let get_val = |env_key: &str, prop_keys: &[&str]| -> Option<String> {
        env::var(env_key)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| prop_keys.iter().find_map(|&k| file_props.get(k).cloned()))
    };

    let config = nro_server::AppConfig::from_env()?;
    if !config.persistence.use_mongodb {
        return Err("Account web requires MongoDB".into());
    }
    nro_database::storage::configure(&config.mongo_config())?;
    let data_dir = get_data_dir(&file_props)?;
    let catalog = Arc::new(config.load_catalog()?);
    let farm_info = RwLock::new(FarmInfo::build(&catalog, &data_dir));
    let repository = MongoDbRepository::connect(MongoDbConfig {
        connection_uri: config.mongodb_uri.clone(),
        database_name: config.mongodb_database.clone(),
        use_change_journal: false,
    })?;
    let download_dir = get_download_dir(&file_props);
    let web_client_dir = get_web_client_dir(&file_props);
    let bind_addr = get_val(
        "NRO_ACCOUNT_WEB_BIND_ADDR",
        &["server.account_web_bind", "account_web.bind"],
    )
    .unwrap_or_else(|| DEFAULT_BIND_ADDR.to_owned());
    let configured_game_host = get_val("NRO_ADVERTISED_HOST", &["server.advertised_host"])
        .unwrap_or_else(|| DEFAULT_GAME_HOST.to_owned());
    let game_host = public_game_host(&configured_game_host);
    let game_port = get_val("NRO_BIND_PORT", &["server.port"])
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_GAME_PORT);
    let listener = TcpListener::bind(&bind_addr)?;
    let local_addr = listener.local_addr()?;
    let secure_cookies = env_flag_with_prop(
        "NRO_ACCOUNT_WEB_SECURE_COOKIES",
        "server.account_web_secure_cookies",
        &file_props,
        false,
    );
    let trust_cloudflare = env_flag_with_prop(
        "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE",
        "server.account_web_trust_cloudflare",
        &file_props,
        false,
    );
    let display_addr = if local_addr.ip().is_unspecified() {
        format!("127.0.0.1:{}", local_addr.port())
    } else {
        local_addr.to_string()
    };

    println!("==========================================================");
    println!("   Ngoc Rong Chill - Account Web");
    println!("   Website: http://{display_addr}");
    println!("   Game: {game_host}:{game_port}");
    println!("   Data: {}", data_dir.display());
    println!("   Downloads: {}", download_dir.display());
    println!("   Web Client (/play/): {}", web_client_dir.display());
    println!("   Passwords: Argon2id (legacy plaintext remains readable)");
    println!("   Secure cookies: {secure_cookies}");
    println!("   Trusted Cloudflare proxy: {trust_cloudflare}");
    println!("   HTTP warning: use a TLS reverse proxy for production");
    println!("==========================================================");

    let state = Arc::new(AppState {
        catalog: Arc::clone(&catalog),
        data_dir: data_dir.clone(),
        repository,
        farm_info,
        download_dir,
        web_client_dir,
        download_meta_cache: Mutex::new(HashMap::new()),
        concurrent_downloads: AtomicUsize::new(0),
        active_ws_clients: AtomicUsize::new(0),
        rate_limits: Mutex::new(RateLimitState::default()),
        sessions: Mutex::new(HashMap::new()),
        game_host,
        game_port,
        secure_cookies,
        trust_cloudflare,
        started_at: Instant::now(),
    });
    let connections = Arc::new(Mutex::new(ConnectionCounts::default()));

    for incoming in listener.incoming() {
        let Ok(mut stream) = incoming else {
            continue;
        };
        let Ok(peer) = stream.peer_addr() else {
            continue;
        };
        if stream
            .set_nodelay(true)
            .and_then(|()| stream.set_write_timeout(Some(REQUEST_TIMEOUT)))
            .is_err()
        {
            continue;
        }
        let Some(connection_guard) =
            acquire_connection(&connections, peer.ip(), state.trust_cloudflare)
        else {
            let _ = send_json_error(
                &mut stream,
                503,
                "Máy chủ đang bận, vui lòng thử lại sau.",
                &[("Retry-After", "5")],
            );
            continue;
        };
        let state = Arc::clone(&state);
        if std::thread::Builder::new()
            .name("nro-account-request".to_owned())
            .spawn(move || {
                let _connection_guard = connection_guard;
                if let Err(error) = handle_client(&mut stream, peer.ip(), &state) {
                    eprintln!("account web request from {} failed: {error}", peer.ip());
                }
            })
            .is_err()
        {
            eprintln!("account web could not create a request worker");
        }
    }
    Ok(())
}

fn acquire_connection(
    counts: &Arc<Mutex<ConnectionCounts>>,
    ip: IpAddr,
    trust_cloudflare: bool,
) -> Option<ConnectionGuard> {
    let mut current = counts.lock().ok()?;
    let per_ip = current.per_ip.get(&ip).copied().unwrap_or(0);
    let per_ip_limit = if trust_cloudflare && is_trusted_cloudflare_proxy(ip) {
        MAX_CONNECTIONS
    } else {
        MAX_CONNECTIONS_PER_IP
    };
    if current.total >= MAX_CONNECTIONS || per_ip >= per_ip_limit {
        return None;
    }
    current.total += 1;
    current.per_ip.insert(ip, per_ip + 1);
    drop(current);
    Some(ConnectionGuard {
        counts: Arc::clone(counts),
        ip,
    })
}

fn get_data_dir(props: &HashMap<String, String>) -> io::Result<PathBuf> {
    if let Ok(configured) = env::var("NRO_ACCOUNT_WEB_DATA_DIR")
        && !configured.trim().is_empty()
    {
        return require_data_dir(resolve_relative_path(PathBuf::from(configured)));
    }
    if let Some(configured) = props
        .get("server.data_directory")
        .or_else(|| props.get("server.account_web_data_dir"))
    {
        if !configured.trim().is_empty() {
            if let Ok(path) = require_data_dir(resolve_relative_path(PathBuf::from(configured))) {
                return Ok(path);
            }
        }
    }
    [PathBuf::from("data"), PathBuf::from("../data")]
        .into_iter()
        .find(|candidate| candidate.is_dir())
        .map(resolve_relative_path)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Không tìm thấy data/mongodb/accounts.json; hãy đặt NRO_ACCOUNT_WEB_DATA_DIR.",
            )
        })
}

fn get_download_dir(props: &HashMap<String, String>) -> PathBuf {
    if let Ok(configured) = env::var("NRO_ACCOUNT_WEB_DOWNLOAD_DIR")
        && !configured.trim().is_empty()
    {
        return resolve_relative_path(PathBuf::from(configured));
    }
    if let Some(configured) = props
        .get("server.account_web_download_dir")
        .or_else(|| props.get("account_web.download_dir"))
    {
        if !configured.trim().is_empty() {
            return resolve_relative_path(PathBuf::from(configured));
        }
    }
    [PathBuf::from("downloads"), PathBuf::from("../downloads")]
        .into_iter()
        .find(|candidate| candidate.is_dir())
        .map_or_else(
            || resolve_relative_path(PathBuf::from("downloads")),
            resolve_relative_path,
        )
}

fn get_web_client_dir(props: &HashMap<String, String>) -> PathBuf {
    if let Ok(configured) = env::var("NRO_ACCOUNT_WEB_CLIENT_DIR")
        && !configured.trim().is_empty()
    {
        return resolve_relative_path(PathBuf::from(configured));
    }
    if let Some(configured) = props
        .get("server.account_web_client_dir")
        .or_else(|| props.get("account_web.web_client_dir"))
    {
        if !configured.trim().is_empty() {
            return resolve_relative_path(PathBuf::from(configured));
        }
    }
    [
        PathBuf::from("web_client"),
        PathBuf::from("../web_client"),
        PathBuf::from("../client/target/web-preview"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_dir())
    .map_or_else(
        || resolve_relative_path(PathBuf::from("web_client")),
        resolve_relative_path,
    )
}

fn resolve_relative_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        env::current_dir()
            .map(|current| current.join(&path))
            .unwrap_or(path)
    }
}

fn require_data_dir(path: PathBuf) -> io::Result<PathBuf> {
    let has_accounts =
        path.join("accounts.json").is_file() || path.join("mongodb/accounts.json").is_file();
    if has_accounts || (nro_database::storage::enabled() && path.is_dir()) {
        Ok(path)
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Không tìm thấy accounts.json trong {}", path.display()),
        ))
    }
}

fn env_flag_with_prop(
    name: &str,
    prop_key: &str,
    props: &HashMap<String, String>,
    default: bool,
) -> bool {
    if let Ok(value) = env::var(name) {
        return matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        );
    }
    if let Some(value) = props.get(prop_key) {
        return matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        );
    }
    default
}

fn request_client_ip(
    peer_ip: IpAddr,
    cf_connecting_ip: Option<&str>,
    trust_cloudflare: bool,
) -> IpAddr {
    if !trust_cloudflare || !is_trusted_cloudflare_proxy(peer_ip) {
        return peer_ip;
    }
    cf_connecting_ip
        .and_then(|value| value.parse::<IpAddr>().ok())
        .unwrap_or(peer_ip)
}

fn is_trusted_cloudflare_proxy(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    match ip {
        IpAddr::V4(ip) => CLOUDFLARE_IPV4_RANGES
            .iter()
            .any(|(network, prefix)| ipv4_in_prefix(ip, *network, *prefix)),
        IpAddr::V6(ip) => CLOUDFLARE_IPV6_RANGES
            .iter()
            .any(|(network, prefix)| ipv6_in_prefix(ip, *network, *prefix)),
    }
}

fn ipv4_in_prefix(ip: Ipv4Addr, network: Ipv4Addr, prefix: u8) -> bool {
    let mask = u32::MAX << (32 - u32::from(prefix));
    u32::from(ip) & mask == u32::from(network) & mask
}

fn ipv6_in_prefix(ip: Ipv6Addr, network: Ipv6Addr, prefix: u8) -> bool {
    let mask = u128::MAX << (128 - u32::from(prefix));
    u128::from(ip) & mask == u128::from(network) & mask
}

#[allow(clippy::too_many_lines)]
fn handle_client(stream: &mut TcpStream, peer_ip: IpAddr, state: &AppState) -> io::Result<()> {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    let request = match read_request_head(stream, deadline) {
        Ok(request) => request,
        Err(error) => {
            return send_json_error(stream, error.status, &error.message, &[]);
        }
    };
    let ip = request_client_ip(
        peer_ip,
        request.cf_connecting_ip.as_deref(),
        state.trust_cloudflare,
    );
    if let Err(retry_after) = state
        .rate_limits
        .lock()
        .expect("rate limiter poisoned")
        .consume_request(ip, Instant::now())
    {
        let retry = retry_after.as_secs().max(1).to_string();
        return send_json_error(
            stream,
            429,
            "Bạn gửi yêu cầu quá nhanh. Vui lòng chờ một chút.",
            &[("Retry-After", retry.as_str())],
        );
    }

    let path = request
        .target
        .split_once('?')
        .map_or(request.target.as_str(), |(path, _)| path);
    if request.content_length > MAX_REQUEST_BODY {
        return send_json_error(stream, 413, "Dữ liệu gửi lên quá lớn.", &[]);
    }

    match (request.method.as_str(), path) {
        ("GET", "/" | "/index.html" | "/login" | "/register" | "/farm" | "/download" | "/events" | "/su-kien") => {
            send_account_page(stream, state)
        }
        ("GET", "/account.css" | "/assets/account.css") => {
            let bytes = load_asset_bytes("account.css", ACCOUNT_CSS);
            send_response(
                stream,
                200,
                "text/css; charset=utf-8",
                &bytes,
                &[("Cache-Control", "no-cache")],
            )
        }
        ("GET", "/account.js" | "/assets/account.js") => {
            let bytes = load_asset_bytes("account.js", ACCOUNT_JS);
            send_response(
                stream,
                200,
                "text/javascript; charset=utf-8",
                &bytes,
                &[("Cache-Control", "no-cache")],
            )
        }
        ("GET", "/farm.js" | "/assets/farm.js") => {
            let bytes = load_asset_bytes("farm.js", FARM_JS);
            send_response(
                stream,
                200,
                "text/javascript; charset=utf-8",
                &bytes,
                &[("Cache-Control", "no-cache")],
            )
        }
        ("GET", "/assets/bgr.jpg") => send_response(
            stream,
            200,
            "image/jpeg",
            USER_BACKGROUND_JPG,
            &[("Cache-Control", "public, max-age=604800, immutable")],
        ),
        ("GET", download_path) if download_spec(download_path).is_some() => {
            send_download(stream, state, download_path)
        }
        ("GET" | "HEAD", "/play") => send_response(
            stream,
            302,
            "text/plain; charset=utf-8",
            b"",
            &[("Location", "/play/"), ("Cache-Control", "no-cache")],
        ),
        ("GET" | "HEAD", play_path) if play_path.starts_with("/play/") => {
            send_web_client_file(stream, state, play_path, request.method == "HEAD")
        }
        ("GET", "/game") => handle_game_websocket(stream, &request, state),
        ("GET", "/favicon.svg") => send_response(
            stream,
            200,
            "image/svg+xml",
            FAVICON_SVG.as_bytes(),
            &[("Cache-Control", "public, max-age=86400")],
        ),
        ("GET", "/robots.txt") => send_response(
            stream,
            200,
            "text/plain; charset=utf-8",
            b"User-agent: *\nDisallow: /api/\n",
            &[],
        ),
        ("GET", "/healthz") => {
            let healthy = state
                .repository
                .find_by_username("__health_probe__")
                .is_ok()
                && state.data_dir.is_dir();
            if healthy {
                send_json(
                    stream,
                    200,
                    r#"{"success":true,"status":"ok","storage":"ready"}"#,
                    &[],
                )
            } else {
                send_json(
                    stream,
                    503,
                    r#"{"success":false,"status":"unhealthy","storage":"error"}"#,
                    &[],
                )
            }
        }
        ("GET", "/api/events") => match nro_server::event_news::read(&state.data_dir.join("runtime"), false) {
            Ok(json) => send_json(stream, 200, &json, &[("Cache-Control", "no-store")]),
            Err(message) => send_json_error(stream, 503, message, &[]),
        },
        ("GET", "/api/status") => send_status(stream, state),
        ("GET", "/api/downloads") => send_downloads_meta(stream, state),
        ("GET", "/api/farm-info") => {
            {
                let mut guard = state.farm_info.write().unwrap();
                guard.reload_if_needed(&state.catalog, &state.data_dir);
            }
            let guard = state.farm_info.read().unwrap();
            let etag = format!("\"rev-{}\"", guard.revision);
            if let Some(inm) = &request.if_none_match {
                if inm == &etag {
                    return send_response(
                        stream,
                        304,
                        "application/json; charset=utf-8",
                        &[],
                        &[("ETag", &etag)],
                    );
                }
            }
            send_response(
                stream,
                200,
                "application/json; charset=utf-8",
                guard.json.as_bytes(),
                &[
                    ("Cache-Control", "no-cache, must-revalidate"),
                    ("ETag", &etag),
                ],
            )
        }
        ("GET", "/api/me") => send_current_session(stream, state, request.cookie.as_deref()),
        ("GET", icon_path) if icon_path.starts_with("/assets/item-icon/") => {
            send_item_icon(stream, state, icon_path)
        }
        ("GET", icon_path) if icon_path.starts_with("/assets/boss-icon/") => {
            send_boss_icon(stream, state, icon_path)
        }
        ("POST", "/api/register" | "/api/login" | "/api/logout" | "/api/change-password") => {
            if !same_origin_request(&request) {
                return send_json_error(stream, 403, "Nguồn gửi yêu cầu không hợp lệ.", &[]);
            }
            if !valid_csrf(&request) {
                return send_json_error(
                    stream,
                    403,
                    "Phiên biểu mẫu đã hết hạn. Hãy tải lại trang.",
                    &[],
                );
            }
            if request.content_length > 0
                && !request.content_type.as_deref().is_some_and(|content_type| {
                    content_type.split(';').next().is_some_and(|value| {
                        value
                            .trim()
                            .eq_ignore_ascii_case("application/x-www-form-urlencoded")
                    })
                })
            {
                return send_json_error(stream, 415, "Kiểu dữ liệu không được hỗ trợ.", &[]);
            }
            let body = match read_request_body(stream, request.content_length, deadline) {
                Ok(body) => body,
                Err(error) => {
                    return send_json_error(stream, error.status, &error.message, &[]);
                }
            };
            match path {
                "/api/register" => register_account(stream, ip, state, &body),
                "/api/login" => login_account(stream, ip, state, &body),
                "/api/logout" => logout_account(stream, state, request.cookie.as_deref()),
                "/api/change-password" => {
                    change_account_password(stream, state, request.cookie.as_deref(), &body)
                }
                _ => unreachable!(),
            }
        }
        ("POST", _) => send_json_error(stream, 404, "API không tồn tại.", &[]),
        (method, _) if !matches!(method, "GET" | "POST") => send_response(
            stream,
            405,
            "application/json; charset=utf-8",
            r#"{"success":false,"error":"Phương thức không được hỗ trợ."}"#.as_bytes(),
            &[("Allow", "GET, POST")],
        ),
        _ => send_response(
            stream,
            404,
            "text/html; charset=utf-8",
            b"<!doctype html><title>404</title><h1>404 - Khong tim thay trang</h1>",
            &[],
        ),
    }
}

fn send_account_page(stream: &mut TcpStream, state: &AppState) -> io::Result<()> {
    let csrf = match random_token() {
        Ok(token) => token,
        Err(error) => {
            eprintln!("cannot generate CSRF token: {error}");
            return send_json_error(stream, 500, "Không thể tạo phiên bảo mật.", &[]);
        }
    };
    let game_address = public_game_entry(&state.game_host, state.game_port);
    let index_tpl = load_asset_str("index.html", INDEX_HTML);
    let body = index_tpl
        .replace("__NRO_CSRF_TOKEN__", &csrf)
        .replace("__NRO_GAME_ADDRESS__", &html_escape(&game_address));
    let secure = if state.secure_cookies { "; Secure" } else { "" };
    let cookie =
        format!("nro_csrf={csrf}; Path=/; HttpOnly; SameSite=Strict; Max-Age=1800{secure}");
    send_response(
        stream,
        200,
        "text/html; charset=utf-8",
        body.as_bytes(),
        &[
            ("Set-Cookie", cookie.as_str()),
            ("Cache-Control", "no-store"),
        ],
    )
}

fn send_status(stream: &mut TcpStream, state: &AppState) -> io::Result<()> {
    let uptime = state.started_at.elapsed().as_secs();
    let runtime_status = read_live_runtime_summary(&state.data_dir);
    let game_online = runtime_status.as_ref().is_some_and(|s| s.online);
    let online_players = runtime_status.as_ref().map_or(0, |s| s.online_players);
    let exp_rate = runtime_status.as_ref().map_or(1, |s| s.exp_rate);
    let disciple_exp_rate = runtime_status.as_ref().map_or(1, |s| s.disciple_exp_rate);
    let gold_rate_percent = runtime_status.as_ref().map_or(100, |s| s.gold_rate_percent);
    let item_drop_rate_percent = runtime_status
        .as_ref()
        .map_or(100, |s| s.item_drop_rate_percent);
    let maintenance = runtime_status.as_ref().is_some_and(|s| s.maintenance);
    send_json(
        stream,
        200,
        &format!(
            r#"{{"success":true,"status":"ok","online":{},"game_online":{},"online_players":{},"exp_rate":{},"disciple_exp_rate":{},"gold_rate_percent":{},"item_drop_rate_percent":{},"maintenance":{},"game_address":"{}","uptime_seconds":{},"password_storage":"argon2id","secure_cookies":{},"cloudflare_proxy":{}}}"#,
            !maintenance,
            game_online,
            online_players,
            exp_rate,
            disciple_exp_rate,
            gold_rate_percent,
            item_drop_rate_percent,
            maintenance,
            json_escape(&public_game_entry(&state.game_host, state.game_port)),
            uptime,
            state.secure_cookies,
            state.trust_cloudflare
        ),
        &[],
    )
}

struct LiveRuntimeSummary {
    online: bool,
    online_players: u64,
    exp_rate: u64,
    disciple_exp_rate: u64,
    gold_rate_percent: u64,
    item_drop_rate_percent: u64,
    maintenance: bool,
}

fn read_live_runtime_summary(data_dir: &PathBuf) -> Option<LiveRuntimeSummary> {
    let raw = fs::read_to_string(data_dir.join("runtime/status.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let updated_at_ms = val.get("updated_at_ms").and_then(|v| v.as_u64())?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let fresh = now_ms.saturating_sub(updated_at_ms) <= 30_000;
    let online = fresh && val.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
    Some(LiveRuntimeSummary {
        online,
        online_players: if online {
            val.get("online_players").and_then(|v| v.as_u64()).unwrap_or(0)
        } else {
            0
        },
        exp_rate: val.get("exp_rate").and_then(|v| v.as_u64()).unwrap_or(1),
        disciple_exp_rate: val
            .get("disciple_exp_rate")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| val.get("exp_rate").and_then(|v| v.as_u64()).unwrap_or(1)),
        gold_rate_percent: val
            .get("gold_rate_percent")
            .and_then(|v| v.as_u64())
            .unwrap_or(100),
        item_drop_rate_percent: val
            .get("item_drop_rate_percent")
            .and_then(|v| v.as_u64())
            .unwrap_or(100),
        maintenance: online
            && val
                .get("maintenance")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
    })
}

fn send_downloads_meta(stream: &mut TcpStream, state: &AppState) -> io::Result<()> {
    let pc = inspect_download_file(state, PC_DOWNLOAD_FILE, "/download/pc");
    let android = inspect_download_file(state, ANDROID_DOWNLOAD_FILE, "/download/android");
    let ios = inspect_web_client_meta(state);
    let body = format!(
        r#"{{"success":true,"pc":{pc},"android":{android},"ios":{ios},"github_ip_url":"https://raw.githubusercontent.com/TQCuong241/raw-ip-nro/main/ip.txt"}}"#
    );
    send_json(stream, 200, &body, &[("Cache-Control", "no-cache")])
}

fn inspect_web_client_meta(state: &AppState) -> String {
    let index_path = state.web_client_dir.join("index.html");
    let wasm_path = state.web_client_dir.join(WEB_CLIENT_WASM_FILE);
    if !index_path.is_file() {
        return r#"{"available":false,"url":"/play/","size_bytes":0,"updated_at_ms":0}"#.to_owned();
    }
    let Ok(meta) = fs::metadata(&wasm_path) else {
        return r#"{"available":false,"url":"/play/","size_bytes":0,"updated_at_ms":0}"#.to_owned();
    };
    let size_bytes = meta.len();
    let updated_at_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    format!(
        r#"{{"available":true,"url":"/play/","size_bytes":{size_bytes},"updated_at_ms":{updated_at_ms}}}"#
    )
}

fn inspect_download_file(state: &AppState, file_name: &str, url: &str) -> String {
    let path = state.download_dir.join(file_name);
    let Ok(meta) = fs::metadata(&path) else {
        return format!(
            r#"{{"available":false,"file_name":"{}","url":"{}","size_bytes":0,"updated_at_ms":0,"sha256":""}}"#,
            json_escape(file_name),
            json_escape(url)
        );
    };
    let size_bytes = meta.len();
    let updated_at_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);

    if let Ok(cache) = state.download_meta_cache.lock()
        && let Some(cached) = cache.get(file_name)
        && cached.size_bytes == size_bytes
        && cached.updated_at_ms == updated_at_ms
    {
        return format!(
            r#"{{"available":true,"file_name":"{}","url":"{}","size_bytes":{},"updated_at_ms":{},"sha256":"{}"}}"#,
            json_escape(file_name),
            json_escape(url),
            size_bytes,
            updated_at_ms,
            cached.sha256
        );
    }

    let sha256 = sha256_file_hex(&path).unwrap_or_default();
    if let Ok(mut cache) = state.download_meta_cache.lock() {
        cache.insert(
            file_name.to_owned(),
            CachedDownloadMeta {
                size_bytes,
                updated_at_ms,
                sha256: sha256.clone(),
            },
        );
    }
    format!(
        r#"{{"available":true,"file_name":"{}","url":"{}","size_bytes":{},"updated_at_ms":{},"sha256":"{}"}}"#,
        json_escape(file_name),
        json_escape(url),
        size_bytes,
        updated_at_ms,
        sha256
    )
}

fn sha256_file_hex(path: &PathBuf) -> io::Result<String> {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let compress = |h: &mut [u32; 8], block: &[u8; 64]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    };

    let mut file = fs::File::open(path)?;
    let mut read_buf = [0u8; 64 * 1024];
    let mut pending = [0u8; 64];
    let mut pending_len = 0usize;
    let mut total_len: u64 = 0;

    loop {
        let n = file.read(&mut read_buf)?;
        if n == 0 {
            break;
        }
        total_len = total_len.saturating_add(n as u64);
        let mut slice = &read_buf[..n];
        if pending_len > 0 {
            let need = 64 - pending_len;
            let take = need.min(slice.len());
            pending[pending_len..pending_len + take].copy_from_slice(&slice[..take]);
            pending_len += take;
            slice = &slice[take..];
            if pending_len == 64 {
                compress(&mut h, &pending);
                pending_len = 0;
            }
        }
        while slice.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&slice[..64]);
            compress(&mut h, &block);
            slice = &slice[64..];
        }
        if !slice.is_empty() {
            pending[..slice.len()].copy_from_slice(slice);
            pending_len = slice.len();
        }
    }

    pending[pending_len] = 0x80;
    pending_len += 1;
    if pending_len > 56 {
        for b in &mut pending[pending_len..] {
            *b = 0;
        }
        compress(&mut h, &pending);
        pending = [0u8; 64];
        pending_len = 0;
    }
    for b in &mut pending[pending_len..56] {
        *b = 0;
    }
    pending[56..64].copy_from_slice(&(total_len.saturating_mul(8)).to_be_bytes());
    compress(&mut h, &pending);

    let mut hex = String::with_capacity(64);
    for word in h {
        let _ = write!(hex, "{word:08x}");
    }
    Ok(hex)
}

fn public_game_host(configured: &str) -> String {
    let host = configured.trim();
    if host.is_empty() {
        DEFAULT_GAME_HOST.to_owned()
    } else {
        host.to_owned()
    }
}

fn public_game_entry(host: &str, port: u16) -> String {
    format!("Ngọc Rồng Chill:{host}:{port}:0,0,0")
}

fn download_spec(path: &str) -> Option<DownloadSpec> {
    match path {
        "/download/pc" => Some(DownloadSpec {
            file_name: PC_DOWNLOAD_FILE,
            content_type: "application/zip",
            content_disposition: "attachment; filename=\"NroChill-PC.zip\"",
        }),
        "/download/android" => Some(DownloadSpec {
            file_name: ANDROID_DOWNLOAD_FILE,
            content_type: "application/vnd.android.package-archive",
            content_disposition: "attachment; filename=\"NroChill.apk\"",
        }),
        "/download/res" => Some(DownloadSpec {
            file_name: RES_DOWNLOAD_FILE,
            content_type: "application/zip",
            content_disposition: "attachment; filename=\"res.zip\"",
        }),
        _ => None,
    }
}

fn send_download(stream: &mut TcpStream, state: &AppState, path: &str) -> io::Result<()> {
    let current_active = state.concurrent_downloads.fetch_add(1, Ordering::SeqCst);
    struct DownloadGuard<'a>(&'a AtomicUsize);
    impl Drop for DownloadGuard<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let _guard = DownloadGuard(&state.concurrent_downloads);
    if current_active >= MAX_CONCURRENT_DOWNLOADS {
        return send_response(
            stream,
            429,
            "text/plain; charset=utf-8",
            b"Server download queue is currently full. Please retry in a few seconds.",
            &[("Retry-After", "5"), ("Cache-Control", "no-store")],
        );
    }
    let Some(spec) = download_spec(path) else {
        return send_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Download not found",
            &[],
        );
    };
    let file_path = state.download_dir.join(spec.file_name);
    let mut file = match fs::File::open(&file_path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return send_response(
                stream,
                404,
                "text/plain; charset=utf-8",
                b"File tai game chua san sang",
                &[("Cache-Control", "no-store")],
            );
        }
        Err(error) => return Err(error),
    };
    let length = file.metadata()?.len();
    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {length}\r\nContent-Disposition: {}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), payment=()\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\nCache-Control: public, max-age=3600\r\nConnection: close\r\n\r\n",
        spec.content_type, spec.content_disposition
    );
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    stream.write_all(headers.as_bytes())?;
    io::copy(&mut file, stream)?;
    stream.flush()
}

fn web_client_asset_spec(path: &str) -> Option<(&str, &'static str)> {
    let rel = path.strip_prefix("/play/")?;
    let file_name = if rel.is_empty() { "index.html" } else { rel };
    if file_name.is_empty()
        || file_name.starts_with('.')
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
        || !file_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return None;
    }
    let ext = file_name.rsplit_once('.')?.1.to_ascii_lowercase();
    let content_type = match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    Some((file_name, content_type))
}

fn send_web_client_file(
    stream: &mut TcpStream,
    state: &AppState,
    path: &str,
    head_only: bool,
) -> io::Result<()> {
    let Some((file_name, content_type)) = web_client_asset_spec(path) else {
        return send_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Web client file not found",
            &[("Cache-Control", "no-store")],
        );
    };
    let file_path = state.web_client_dir.join(file_name);
    let mut file = match fs::File::open(&file_path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return send_response(
                stream,
                404,
                "text/html; charset=utf-8",
                b"<!doctype html><meta charset=\"utf-8\"><title>Chua san sang</title><h1>Ban choi Web/iPhone chua duoc dong goi tren may chu</h1>",
                &[("Cache-Control", "no-store")],
            );
        }
        Err(error) => return Err(error),
    };
    let length = file.metadata()?.len();
    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), payment=()\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self' ws: wss:; manifest-src 'self'; base-uri 'self'; frame-ancestors 'none'\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"
    );
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
    stream.write_all(headers.as_bytes())?;
    if !head_only {
        io::copy(&mut file, stream)?;
    }
    stream.flush()
}

fn is_valid_ws_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() == 24
        && bytes[22] == b'='
        && bytes[23] == b'='
        && bytes[..22]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
}

fn sha1_digest(input: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(input.len() + 72);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999_u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1_u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC_u32),
                _ => (b ^ c ^ d, 0xCA62_C1D6_u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn websocket_accept_key(key: &str) -> String {
    let mut combined = Vec::with_capacity(key.len() + WS_GUID.len());
    combined.extend_from_slice(key.as_bytes());
    combined.extend_from_slice(WS_GUID.as_bytes());
    base64_encode(&sha1_digest(&combined))
}

fn ws_encode_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x80 | (opcode & 0x0F));
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= 65_535 {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

fn ws_read_client_frame<R: Read>(reader: &mut R) -> io::Result<Option<(bool, u8, Vec<u8>)>> {
    let mut header = [0u8; 2];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let fin = (header[0] & 0x80) != 0;
    let rsv = header[0] & 0x70;
    let opcode = header[0] & 0x0F;
    let masked = (header[1] & 0x80) != 0;
    let marker = header[1] & 0x7F;
    let is_control = opcode >= 8;
    if rsv != 0
        || !masked
        || !matches!(opcode, 0 | 2 | 8 | 9 | 10)
        || (is_control && (!fin || marker > 125))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid WebSocket frame header",
        ));
    }
    let length = match marker {
        0..=125 => usize::from(marker),
        126 => {
            let mut ext = [0u8; 2];
            reader.read_exact(&mut ext)?;
            let len = usize::from(u16::from_be_bytes(ext));
            if len < 126 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Non-canonical WebSocket length",
                ));
            }
            len
        }
        127 => {
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext)?;
            let len_u64 = u64::from_be_bytes(ext);
            if len_u64 <= 65_535 || len_u64 > MAX_WS_FRAME_BYTES as u64 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "WebSocket frame too large",
                ));
            }
            len_u64 as usize
        }
        _ => unreachable!(),
    };
    if length > MAX_WS_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WebSocket frame too large",
        ));
    }
    let mut mask = [0u8; 4];
    reader.read_exact(&mut mask)?;
    let mut payload = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut payload)?;
        for (idx, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[idx & 3];
        }
    }
    Ok(Some((fin, opcode, payload)))
}

fn handle_game_websocket(
    stream: &mut TcpStream,
    request: &RequestHead,
    state: &AppState,
) -> io::Result<()> {
    if !same_origin_request(request) {
        return send_response(
            stream,
            403,
            "text/plain; charset=utf-8",
            b"Forbidden origin",
            &[],
        );
    }
    let upgrade_ok = request
        .upgrade
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let version_ok = request.sec_websocket_version.as_deref() == Some("13");
    let Some(key) = request
        .sec_websocket_key
        .as_deref()
        .filter(|k| is_valid_ws_key(k))
    else {
        return send_response(
            stream,
            400,
            "text/plain; charset=utf-8",
            b"Bad WebSocket request",
            &[],
        );
    };
    if !upgrade_ok || !version_ok {
        return send_response(
            stream,
            400,
            "text/plain; charset=utf-8",
            b"Bad WebSocket request",
            &[],
        );
    }

    struct WsClientGuard<'a>(&'a AtomicUsize);
    impl Drop for WsClientGuard<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let previous = state.active_ws_clients.fetch_add(1, Ordering::SeqCst);
    let _ws_guard = WsClientGuard(&state.active_ws_clients);
    if previous >= MAX_WS_CLIENTS {
        return send_response(
            stream,
            503,
            "text/plain; charset=utf-8",
            b"Game web gateway busy",
            &[("Retry-After", "5")],
        );
    }

    let game_addr = std::net::SocketAddr::from(([127, 0, 0, 1], state.game_port));
    let Ok(mut game_stream) = TcpStream::connect_timeout(&game_addr, Duration::from_secs(5)) else {
        return send_response(
            stream,
            503,
            "text/plain; charset=utf-8",
            b"Game server unavailable",
            &[("Retry-After", "3")],
        );
    };
    let _ = game_stream.set_nodelay(true);
    let _ = game_stream.set_read_timeout(Some(WS_IDLE_TIMEOUT));
    let _ = game_stream.set_write_timeout(Some(Duration::from_secs(30)));

    let accept = websocket_accept_key(key);
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.set_read_timeout(Some(WS_IDLE_TIMEOUT))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    stream.write_all(handshake.as_bytes())?;
    stream.flush()?;

    let ws_writer = Arc::new(Mutex::new(stream.try_clone()?));
    let ws_writer_for_game = Arc::clone(&ws_writer);
    let mut game_reader = game_stream.try_clone()?;

    let pump_game_to_browser = std::thread::Builder::new()
        .name("nro-ws-game-to-browser".to_owned())
        .spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match game_reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let frame = ws_encode_frame(0x02, &buf[..n]);
                        let Ok(mut writer) = ws_writer_for_game.lock() else {
                            break;
                        };
                        if writer.write_all(&frame).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            if let Ok(mut writer) = ws_writer_for_game.lock() {
                let _ = writer.write_all(&ws_encode_frame(0x08, &1000u16.to_be_bytes()));
                let _ = writer.shutdown(std::net::Shutdown::Both);
            }
        });

    let mut fragment_bytes: Option<usize> = None;
    loop {
        let frame = match ws_read_client_frame(stream) {
            Ok(Some(frame)) => frame,
            Ok(None) | Err(_) => break,
        };
        let (fin, opcode, payload) = frame;
        match opcode {
            0x08 => {
                if let Ok(mut writer) = ws_writer.lock() {
                    let _ = writer.write_all(&ws_encode_frame(0x08, &1000u16.to_be_bytes()));
                }
                break;
            }
            0x09 => {
                let pong = ws_encode_frame(0x0A, &payload);
                let Ok(mut writer) = ws_writer.lock() else {
                    break;
                };
                if writer.write_all(&pong).is_err() {
                    break;
                }
            }
            0x0A => {}
            0x02 | 0x00 => {
                if (opcode == 0x02 && fragment_bytes.is_some())
                    || (opcode == 0x00 && fragment_bytes.is_none())
                {
                    break;
                }
                let total = fragment_bytes.unwrap_or(0).saturating_add(payload.len());
                if total > MAX_WS_FRAME_BYTES {
                    break;
                }
                fragment_bytes = if fin { None } else { Some(total) };
                if !payload.is_empty() && game_stream.write_all(&payload).is_err() {
                    break;
                }
            }
            _ => break,
        }
    }

    let _ = game_stream.shutdown(std::net::Shutdown::Both);
    let _ = stream.shutdown(std::net::Shutdown::Both);
    if let Ok(handle) = pump_game_to_browser {
        let _ = handle.join();
    }
    Ok(())
}

fn send_item_icon(stream: &mut TcpStream, state: &AppState, path: &str) -> io::Result<()> {
    let item_id = path
        .strip_prefix("/assets/item-icon/")
        .and_then(|value| value.strip_suffix(".png"))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<i16>().ok());
    let farm_info = state.farm_info.read().unwrap();
    let Some(icon_path) = item_id.and_then(|id| farm_info.icon_path(id)) else {
        return send_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Item icon not found",
            &[("Cache-Control", "public, max-age=60")],
        );
    };
    let icon = match fs::read(icon_path) {
        Ok(icon) => icon,
        Err(error) => {
            eprintln!("cannot read item icon {}: {error}", icon_path.display());
            return send_response(
                stream,
                404,
                "text/plain; charset=utf-8",
                b"Item icon not found",
                &[("Cache-Control", "public, max-age=60")],
            );
        }
    };
    send_response(
        stream,
        200,
        "image/png",
        &icon,
        &[("Cache-Control", "public, max-age=604800, immutable")],
    )
}

fn send_boss_icon(stream: &mut TcpStream, state: &AppState, path: &str) -> io::Result<()> {
    let icon_id = path
        .strip_prefix("/assets/boss-icon/")
        .and_then(|value| value.strip_suffix(".png"))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<i32>().ok());
    let farm_info = state.farm_info.read().unwrap();
    let Some(icon_path) = icon_id.and_then(|id| farm_info.boss_icon_path(id)) else {
        return send_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Boss icon not found",
            &[("Cache-Control", "public, max-age=60")],
        );
    };
    let icon = match fs::read(icon_path) {
        Ok(icon) => icon,
        Err(error) => {
            eprintln!("cannot read boss icon {}: {error}", icon_path.display());
            return send_response(
                stream,
                404,
                "text/plain; charset=utf-8",
                b"Boss icon not found",
                &[("Cache-Control", "public, max-age=60")],
            );
        }
    };
    send_response(
        stream,
        200,
        "image/png",
        &icon,
        &[("Cache-Control", "public, max-age=604800, immutable")],
    )
}

fn register_account(
    stream: &mut TcpStream,
    ip: IpAddr,
    state: &AppState,
    body: &str,
) -> io::Result<()> {
    let now = Instant::now();
    if let Err(retry_after) = state
        .rate_limits
        .lock()
        .expect("rate limiter poisoned")
        .consume_registration(ip, now)
    {
        let retry = retry_after.as_secs().max(1).to_string();
        return send_json_error(
            stream,
            429,
            "IP này đã đăng ký quá nhiều tài khoản. Vui lòng thử lại sau.",
            &[("Retry-After", retry.as_str())],
        );
    }
    let fields = match parse_form(body) {
        Ok(fields) => fields,
        Err(message) => return send_json_error(stream, 400, &message, &[]),
    };
    if fields.get("company").is_some_and(|value| !value.is_empty()) {
        return send_json(
            stream,
            201,
            r#"{"success":true,"message":"Tài khoản đã được tiếp nhận."}"#,
            &[],
        );
    }
    let username = fields
        .get("username")
        .map_or("", String::as_str)
        .trim()
        .to_ascii_lowercase();
    let password = fields.get("password").map_or("", String::as_str);
    let confirmation = fields
        .get("confirm_password")
        .or_else(|| fields.get("password_confirmation"))
        .map_or("", String::as_str);
    if !valid_username(&username) {
        return send_json_error(
            stream,
            422,
            "Tài khoản phải có 5-20 ký tự chữ hoặc số.",
            &[],
        );
    }
    if !valid_password(password) {
        return send_json_error(
            stream,
            422,
            "Mật khẩu phải có 8-64 ký tự, không chứa khoảng trắng.",
            &[],
        );
    }
    if password != confirmation {
        return send_json_error(stream, 422, "Mật khẩu nhập lại chưa khớp.", &[]);
    }
    if let Some(terms) = fields.get("terms") {
        if terms != "on" && terms != "true" {
            return send_json_error(stream, 422, "Bạn cần đồng ý quy định máy chủ.", &[]);
        }
    }

    match state.repository.register_account(&username, password) {
        Ok(AccountRegistrationOutcome::Created(_)) => send_json(
            stream,
            201,
            &format!(
                r#"{{"success":true,"username":"{}","message":"Đăng ký thành công. Bạn có thể vào game ngay."}}"#,
                json_escape(&username)
            ),
            &[],
        ),
        Ok(AccountRegistrationOutcome::UsernameTaken) => {
            send_json_error(stream, 409, "Tên tài khoản này đã được sử dụng.", &[])
        }
        Err(error) => {
            eprintln!("account registration persistence failed: {error}");
            send_json_error(
                stream,
                503,
                "Dữ liệu tài khoản đang bận. Vui lòng thử lại.",
                &[],
            )
        }
    }
}

fn login_account(
    stream: &mut TcpStream,
    ip: IpAddr,
    state: &AppState,
    body: &str,
) -> io::Result<()> {
    let started_at = Instant::now();
    let fields = match parse_form(body) {
        Ok(fields) => fields,
        Err(message) => return send_json_error(stream, 400, &message, &[]),
    };
    let username = fields
        .get("username")
        .map_or("", String::as_str)
        .trim()
        .to_ascii_lowercase();
    let password = fields.get("password").map_or("", String::as_str);
    if !valid_username(&username) || !valid_password(password) {
        sleep_until_login_floor(started_at);
        return send_json_error(stream, 401, "Sai tài khoản hoặc mật khẩu.", &[]);
    }

    let limit_result = state
        .rate_limits
        .lock()
        .expect("rate limiter poisoned")
        .consume_login(ip, &username, Instant::now());
    if let Err(retry_after) = limit_result {
        sleep_until_login_floor(started_at);
        let retry = retry_after.as_secs().max(1).to_string();
        return send_json_error(
            stream,
            429,
            "Đăng nhập sai quá nhiều lần. Vui lòng chờ rồi thử lại.",
            &[("Retry-After", retry.as_str())],
        );
    }

    let authentication = state.repository.authenticate(&username, password);
    sleep_until_login_floor(started_at);
    match authentication {
        Ok(Some(account)) if !account.banned => {
            state
                .rate_limits
                .lock()
                .expect("rate limiter poisoned")
                .reset_login_user(&username);
            let token = match create_session(state, account.username.clone()) {
                Ok(token) => token,
                Err(error) => {
                    eprintln!("cannot create account session: {error}");
                    return send_json_error(stream, 500, "Không thể tạo phiên đăng nhập.", &[]);
                }
            };
            let secure = if state.secure_cookies { "; Secure" } else { "" };
            let cookie = format!(
                "nro_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
                SESSION_LIFETIME.as_secs()
            );
            send_json(
                stream,
                200,
                &format!(
                    r#"{{"success":true,"username":"{}","message":"Đăng nhập thành công."}}"#,
                    json_escape(&account.username)
                ),
                &[("Set-Cookie", cookie.as_str())],
            )
        }
        Ok(_) => send_json_error(stream, 401, "Sai tài khoản hoặc mật khẩu.", &[]),
        Err(error) => {
            eprintln!("account authentication persistence failed: {error}");
            send_json_error(
                stream,
                503,
                "Dịch vụ đăng nhập đang bận. Vui lòng thử lại.",
                &[],
            )
        }
    }
}

fn logout_account(
    stream: &mut TcpStream,
    state: &AppState,
    cookie_header: Option<&str>,
) -> io::Result<()> {
    if let Some(token) = cookie_value(cookie_header, "nro_session") {
        state
            .sessions
            .lock()
            .expect("sessions lock poisoned")
            .remove(token);
    }
    let secure = if state.secure_cookies { "; Secure" } else { "" };
    let cookie = format!("nro_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}");
    send_json(
        stream,
        200,
        r#"{"success":true,"message":"Đã đăng xuất."}"#,
        &[("Set-Cookie", cookie.as_str())],
    )
}

fn change_account_password(
    stream: &mut TcpStream,
    state: &AppState,
    cookie_header: Option<&str>,
    body: &str,
) -> io::Result<()> {
    let Some(username) = authenticated_username(state, cookie_header) else {
        return send_json_error(stream, 401, "Vui lòng đăng nhập lại để đổi mật khẩu.", &[]);
    };
    let fields = match parse_form(body) {
        Ok(fields) => fields,
        Err(message) => return send_json_error(stream, 400, &message, &[]),
    };
    let current_password = fields
        .get("current_password")
        .map_or("", String::as_str);
    let new_password = fields.get("new_password").map_or("", String::as_str);
    let confirm_password = fields
        .get("confirm_password")
        .or_else(|| fields.get("password_confirmation"))
        .map_or("", String::as_str);

    if current_password.is_empty() {
        return send_json_error(stream, 422, "Vui lòng nhập mật khẩu hiện tại.", &[]);
    }
    if !valid_password(new_password) {
        return send_json_error(
            stream,
            422,
            "Mật khẩu mới phải có 8-64 ký tự, không chứa khoảng trắng.",
            &[],
        );
    }
    if new_password != confirm_password {
        return send_json_error(stream, 422, "Xác nhận mật khẩu mới chưa khớp.", &[]);
    }
    if new_password == current_password {
        return send_json_error(
            stream,
            422,
            "Mật khẩu mới phải khác mật khẩu hiện tại.",
            &[],
        );
    }
    let account = match state.repository.authenticate(&username, current_password) {
        Ok(Some(account)) if !account.banned => account,
        Ok(_) => return send_json_error(stream, 401, "Mật khẩu hiện tại không chính xác.", &[]),
        Err(error) => {
            eprintln!("change_password authenticate failed: {error}");
            return send_json_error(stream, 503, "Hệ thống đang bận. Vui lòng thử lại.", &[]);
        }
    };
    match state
        .repository
        .upgrade_password_hash(account.id, &username.to_ascii_lowercase(), new_password)
    {
        Ok(()) => send_json(
            stream,
            200,
            r#"{"success":true,"message":"Đổi mật khẩu thành công! Mật khẩu đã được mã hóa Argon2id."}"#,
            &[],
        ),
        Err(error) => {
            eprintln!("change_password persist failed: {error}");
            send_json_error(
                stream,
                503,
                "Không thể cập nhật mật khẩu lúc này. Vui lòng thử lại.",
                &[],
            )
        }
    }
}

fn authenticated_username(state: &AppState, cookie_header: Option<&str>) -> Option<String> {
    let token = cookie_value(cookie_header, "nro_session")?;
    let now = Instant::now();
    let mut sessions = state.sessions.lock().expect("sessions lock poisoned");
    sessions.retain(|_, session| session.expires_at > now);
    sessions.get(token).map(|session| session.username.clone())
}

fn send_current_session(
    stream: &mut TcpStream,
    state: &AppState,
    cookie_header: Option<&str>,
) -> io::Result<()> {
    let Some(username) = authenticated_username(state, cookie_header) else {
        return send_json(
            stream,
            200,
            r#"{"success":true,"authenticated":false}"#,
            &[],
        );
    };
    let game_address = public_game_entry(&state.game_host, state.game_port);
    let account = state
        .repository
        .find_by_username(&username)
        .ok()
        .flatten();
    let (active, vip_level, is_admin, character_json) = if let Some(acc) = account {
        let player = state.repository.load_by_account(acc.id).ok().flatten();
        let char_json = if let Some(p) = player {
            let gender = match p.gender {
                nro_domain::Gender::Earth => "Trái Đất",
                nro_domain::Gender::Namek => "Namek",
                nro_domain::Gender::Saiyan => "Xayda",
            };
            format!(
                r#"{{"name":"{}","gender":"{}","power":{},"potential":{},"gold":{},"gems":{},"ruby":{}}}"#,
                json_escape(&p.name),
                gender,
                p.power,
                p.potential,
                p.gold,
                p.gems,
                p.ruby
            )
        } else {
            "null".to_owned()
        };
        (acc.active, acc.vip_level, acc.is_admin, char_json)
    } else {
        (false, 0, false, "null".to_owned())
    };
    send_json(
        stream,
        200,
        &format!(
            r#"{{"success":true,"authenticated":true,"username":"{}","game_address":"{}","active":{},"vip_level":{},"is_admin":{},"character":{}}}"#,
            json_escape(&username),
            json_escape(&game_address),
            active,
            vip_level,
            is_admin,
            character_json
        ),
        &[],
    )
}

fn create_session(state: &AppState, username: String) -> io::Result<String> {
    let token = random_token()?;
    let now = Instant::now();
    let mut sessions = state.sessions.lock().expect("sessions lock poisoned");
    sessions.retain(|_, session| session.expires_at > now);
    if sessions.len() >= MAX_SESSIONS
        && let Some(oldest) = sessions
            .iter()
            .min_by_key(|(_, session)| session.expires_at)
            .map(|(token, _)| token.clone())
    {
        sessions.remove(&oldest);
    }
    sessions.insert(
        token.clone(),
        Session {
            username,
            expires_at: now + SESSION_LIFETIME,
        },
    );
    Ok(token)
}

fn sleep_until_login_floor(started_at: Instant) {
    if let Some(remaining) = LOGIN_MINIMUM_DURATION.checked_sub(started_at.elapsed()) {
        std::thread::sleep(remaining);
    }
}

impl RateLimitState {
    fn consume_request(&mut self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
        consume_bucket(&mut self.requests, ip, now, 120, Duration::from_mins(1))
    }

    fn consume_registration(&mut self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
        consume_bucket(&mut self.registrations, ip, now, 3, Duration::from_hours(1))
    }

    fn consume_login(&mut self, ip: IpAddr, username: &str, now: Instant) -> Result<(), Duration> {
        let ip_result = consume_bucket(&mut self.login_ips, ip, now, 12, Duration::from_mins(15));
        let username_result = consume_bucket(
            &mut self.login_users,
            username.to_owned(),
            now,
            8,
            Duration::from_mins(15),
        );
        match (ip_result, username_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(left), Err(right)) => Err(left.max(right)),
            (Err(retry), Ok(())) | (Ok(()), Err(retry)) => Err(retry),
        }
    }

    fn reset_login_user(&mut self, username: &str) {
        self.login_users.remove(username);
    }
}

fn consume_bucket<K>(
    buckets: &mut HashMap<K, RateBucket>,
    key: K,
    now: Instant,
    limit: u32,
    window: Duration,
) -> Result<(), Duration>
where
    K: Clone + Eq + Hash,
{
    if buckets.len() >= MAX_RATE_LIMIT_ENTRIES && !buckets.contains_key(&key) {
        buckets.retain(|_, bucket| now.duration_since(bucket.last_seen) < window);
        if buckets.len() >= MAX_RATE_LIMIT_ENTRIES {
            return Err(window);
        }
    }
    let bucket = buckets.entry(key).or_insert(RateBucket {
        started_at: now,
        last_seen: now,
        count: 0,
    });
    if now.duration_since(bucket.started_at) >= window {
        bucket.started_at = now;
        bucket.count = 0;
    }
    bucket.last_seen = now;
    if bucket.count >= limit {
        return Err(window.saturating_sub(now.duration_since(bucket.started_at)));
    }
    bucket.count += 1;
    Ok(())
}

fn valid_username(username: &str) -> bool {
    (5..=20).contains(&username.len()) && username.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn valid_password(password: &str) -> bool {
    (8..=64).contains(&password.len()) && password.bytes().all(|byte| byte.is_ascii_graphic())
}

fn same_origin_request(request: &RequestHead) -> bool {
    if request
        .fetch_site
        .as_deref()
        .is_some_and(|site| site.eq_ignore_ascii_case("cross-site"))
    {
        return false;
    }
    let Some(origin) = request.origin.as_deref() else {
        return true;
    };
    let Some(host) = request.host.as_deref() else {
        return false;
    };
    origin.eq_ignore_ascii_case(&format!("http://{host}"))
        || origin.eq_ignore_ascii_case(&format!("https://{host}"))
}

fn valid_csrf(request: &RequestHead) -> bool {
    let Some(header) = request.csrf_token.as_deref() else {
        return false;
    };
    let Some(cookie) = cookie_value(request.cookie.as_deref(), "nro_csrf") else {
        return false;
    };
    header.len() == 64
        && header.bytes().all(|byte| byte.is_ascii_hexdigit())
        && constant_time_eq(header.as_bytes(), cookie.as_bytes())
}

fn cookie_value<'a>(cookie_header: Option<&'a str>, name: &str) -> Option<&'a str> {
    cookie_header?.split(';').find_map(|part| {
        let (key, value) = part.trim().split_once('=')?;
        (key == name).then_some(value)
    })
}

fn random_token() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    let mut token = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(token, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(token)
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let maximum = left.len().max(right.len());
    let mut difference = left.len() ^ right.len();
    for index in 0..maximum {
        difference |= usize::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }
    difference == 0
}

fn parse_form(body: &str) -> Result<HashMap<String, String>, String> {
    if body.is_empty() {
        return Ok(HashMap::new());
    }
    let mut fields = HashMap::new();
    for pair in body.split('&') {
        if fields.len() >= 12 {
            return Err("Biểu mẫu có quá nhiều trường.".to_owned());
        }
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| "Biểu mẫu không hợp lệ.".to_owned())?;
        let key = url_decode(key)?;
        let value = url_decode(value)?;
        if key.len() > 64 || value.len() > 512 || fields.insert(key, value).is_some() {
            return Err("Biểu mẫu không hợp lệ.".to_owned());
        }
    }
    Ok(fields)
}

fn url_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err("Mã hóa biểu mẫu không hợp lệ.".to_owned());
                }
                let high = hex_value(bytes[index + 1])
                    .ok_or_else(|| "Mã hóa biểu mẫu không hợp lệ.".to_owned())?;
                let low = hex_value(bytes[index + 2])
                    .ok_or_else(|| "Mã hóa biểu mẫu không hợp lệ.".to_owned())?;
                decoded.push(high * 16 + low);
                index += 3;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| "Biểu mẫu phải là UTF-8.".to_owned())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn read_request_head(
    stream: &mut TcpStream,
    deadline: Instant,
) -> Result<RequestHead, RequestReadError> {
    let request_line = read_bounded_line(
        stream,
        MAX_REQUEST_LINE_BYTES,
        deadline,
        414,
        "Địa chỉ yêu cầu quá dài.",
    )?;
    let request_line = line_without_ending(&request_line);
    let request_line = std::str::from_utf8(request_line)
        .map_err(|_| request_error(400, "Request line không hợp lệ."))?;
    let mut parts = request_line.split_ascii_whitespace();
    let method = parts
        .next()
        .filter(|value| !value.is_empty() && value.bytes().all(is_http_token_byte))
        .ok_or_else(|| request_error(400, "HTTP method không hợp lệ."))?;
    let target = parts
        .next()
        .filter(|value| value.starts_with('/') && !value.contains('#'))
        .ok_or_else(|| request_error(400, "Request target không hợp lệ."))?;
    let version = parts
        .next()
        .ok_or_else(|| request_error(400, "Thiếu HTTP version."))?;
    if parts.next().is_some() || !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        return Err(request_error(400, "Request line không hợp lệ."));
    }

    let mut request = RequestHead {
        method: method.to_ascii_uppercase(),
        target: target.to_owned(),
        content_length: 0,
        content_type: None,
        host: None,
        origin: None,
        cookie: None,
        csrf_token: None,
        fetch_site: None,
        cf_connecting_ip: None,
        if_none_match: None,
        upgrade: None,
        sec_websocket_key: None,
        sec_websocket_version: None,
    };
    let mut content_length = None;
    let mut header_count = 0_usize;
    let mut header_bytes = 0_usize;
    loop {
        let line = read_bounded_line(
            stream,
            MAX_REQUEST_HEADER_LINE_BYTES,
            deadline,
            431,
            "Header quá dài.",
        )?;
        header_bytes = header_bytes
            .checked_add(line.len())
            .filter(|bytes| *bytes <= MAX_REQUEST_HEADER_BYTES)
            .ok_or_else(|| request_error(431, "Tổng kích thước header quá lớn."))?;
        let line = line_without_ending(&line);
        if line.is_empty() {
            break;
        }
        header_count += 1;
        if header_count > MAX_REQUEST_HEADERS {
            return Err(request_error(431, "Có quá nhiều header."));
        }
        if line.first().is_some_and(u8::is_ascii_whitespace) {
            return Err(request_error(400, "Folded header không được hỗ trợ."));
        }
        let line =
            std::str::from_utf8(line).map_err(|_| request_error(400, "Header không hợp lệ."))?;
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| request_error(400, "Header không hợp lệ."))?;
        if name.is_empty() || !name.bytes().all(is_http_token_byte) {
            return Err(request_error(400, "Tên header không hợp lệ."));
        }
        let value = value.trim();
        if value
            .bytes()
            .any(|byte| byte.is_ascii_control() && byte != b'\t')
        {
            return Err(request_error(400, "Giá trị header không hợp lệ."));
        }
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some()
                || value.is_empty()
                || !value.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(request_error(400, "Content-Length không hợp lệ."));
            }
            content_length = Some(
                value
                    .parse()
                    .map_err(|_| request_error(400, "Content-Length không hợp lệ."))?,
            );
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(request_error(400, "Transfer-Encoding không được hỗ trợ."));
        } else if name.eq_ignore_ascii_case("expect") {
            return Err(request_error(417, "Expect không được hỗ trợ."));
        } else if name.eq_ignore_ascii_case("content-type") {
            set_once(&mut request.content_type, value, "Content-Type")?;
        } else if name.eq_ignore_ascii_case("host") {
            if value.is_empty()
                || value.len() > 255
                || value
                    .bytes()
                    .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
            {
                return Err(request_error(400, "Host không hợp lệ."));
            }
            set_once(&mut request.host, value, "Host")?;
        } else if name.eq_ignore_ascii_case("origin") {
            set_once(&mut request.origin, value, "Origin")?;
        } else if name.eq_ignore_ascii_case("cookie") {
            set_once(&mut request.cookie, value, "Cookie")?;
        } else if name.eq_ignore_ascii_case("x-csrf-token") {
            set_once(&mut request.csrf_token, value, "X-CSRF-Token")?;
        } else if name.eq_ignore_ascii_case("sec-fetch-site") {
            set_once(&mut request.fetch_site, value, "Sec-Fetch-Site")?;
        } else if name.eq_ignore_ascii_case("cf-connecting-ip") {
            set_once(&mut request.cf_connecting_ip, value, "CF-Connecting-IP")?;
        } else if name.eq_ignore_ascii_case("if-none-match") {
            set_once(&mut request.if_none_match, value, "If-None-Match")?;
        } else if name.eq_ignore_ascii_case("upgrade") {
            set_once(&mut request.upgrade, value, "Upgrade")?;
        } else if name.eq_ignore_ascii_case("sec-websocket-key") {
            set_once(&mut request.sec_websocket_key, value, "Sec-WebSocket-Key")?;
        } else if name.eq_ignore_ascii_case("sec-websocket-version") {
            set_once(
                &mut request.sec_websocket_version,
                value,
                "Sec-WebSocket-Version",
            )?;
        }
    }
    if version == "HTTP/1.1" && request.host.is_none() {
        return Err(request_error(400, "HTTP/1.1 yêu cầu Host header."));
    }
    request.content_length = content_length.unwrap_or(0);
    Ok(request)
}

fn set_once(
    destination: &mut Option<String>,
    value: &str,
    name: &str,
) -> Result<(), RequestReadError> {
    if destination.replace(value.to_owned()).is_some() {
        return Err(request_error(400, &format!("Header {name} bị lặp.")));
    }
    Ok(())
}

fn read_request_body(
    stream: &mut TcpStream,
    content_length: usize,
    deadline: Instant,
) -> Result<String, RequestReadError> {
    if content_length > MAX_REQUEST_BODY {
        return Err(request_error(413, "Dữ liệu gửi lên quá lớn."));
    }
    let mut body = vec![0_u8; content_length];
    let mut bytes_read = 0_usize;
    while bytes_read < body.len() {
        match read_socket(stream, &mut body[bytes_read..], deadline)? {
            0 => return Err(request_error(400, "Request body bị thiếu dữ liệu.")),
            read => bytes_read += read,
        }
    }
    String::from_utf8(body).map_err(|_| request_error(400, "Request body phải là UTF-8."))
}

fn read_bounded_line(
    stream: &mut TcpStream,
    maximum: usize,
    deadline: Instant,
    too_large_status: u16,
    too_large_message: &str,
) -> Result<Vec<u8>, RequestReadError> {
    let mut line = Vec::with_capacity(maximum.min(256));
    let mut peek_buffer = [0_u8; 512];
    loop {
        if line.len() >= maximum {
            return Err(request_error(too_large_status, too_large_message));
        }
        let remaining = maximum - line.len();
        let peeked = peek_socket(stream, &mut peek_buffer[..remaining.min(512)], deadline)?;
        if peeked == 0 {
            return Err(request_error(400, "Dòng HTTP bị kết thúc đột ngột."));
        }
        let length = peek_buffer[..peeked]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(peeked, |position| position + 1);
        let complete = peek_buffer[length - 1] == b'\n';
        let start = line.len();
        line.resize(start + length, 0);
        let mut consumed = 0_usize;
        while consumed < length {
            match read_socket(stream, &mut line[start + consumed..], deadline)? {
                0 => return Err(request_error(400, "Dòng HTTP bị kết thúc đột ngột.")),
                read => consumed += read,
            }
        }
        if complete {
            return Ok(line);
        }
    }
}

fn peek_socket(
    stream: &mut TcpStream,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<usize, RequestReadError> {
    loop {
        let remaining = request_deadline_remaining(deadline)?;
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|error| map_request_io_error(&error))?;
        match stream.peek(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(map_request_io_error(&error)),
            Ok(read) => return Ok(read),
        }
    }
}

fn read_socket(
    stream: &mut TcpStream,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<usize, RequestReadError> {
    loop {
        let remaining = request_deadline_remaining(deadline)?;
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|error| map_request_io_error(&error))?;
        match stream.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(map_request_io_error(&error)),
            Ok(read) => return Ok(read),
        }
    }
}

fn request_deadline_remaining(deadline: Instant) -> Result<Duration, RequestReadError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or_else(|| request_error(408, "Đã quá thời hạn đọc request."))
}

fn map_request_io_error(error: &io::Error) -> RequestReadError {
    if matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) {
        request_error(408, "Đã quá thời hạn đọc request.")
    } else {
        request_error(400, "Không thể đọc request.")
    }
}

fn line_without_ending(mut line: &[u8]) -> &[u8] {
    if line.ends_with(b"\n") {
        line = &line[..line.len() - 1];
    }
    if line.ends_with(b"\r") {
        line = &line[..line.len() - 1];
    }
    line
}

fn is_http_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn request_error(status: u16, message: &str) -> RequestReadError {
    RequestReadError {
        status,
        message: message.to_owned(),
    }
}

fn send_json(
    stream: &mut TcpStream,
    status: u16,
    body: &str,
    extra_headers: &[(&str, &str)],
) -> io::Result<()> {
    send_response(
        stream,
        status,
        "application/json; charset=utf-8",
        body.as_bytes(),
        extra_headers,
    )
}

fn send_json_error(
    stream: &mut TcpStream,
    status: u16,
    message: &str,
    extra_headers: &[(&str, &str)],
) -> io::Result<()> {
    send_json(
        stream,
        status,
        &format!(
            r#"{{"success":false,"status":{},"error":"{}"}}"#,
            status,
            json_escape(message)
        ),
        extra_headers,
    )
}

fn send_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    extra_headers: &[(&str, &str)],
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        417 => "Expectation Failed",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let mut headers = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), payment=()\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'\r\n",
        body.len()
    );
    if !extra_headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("Cache-Control"))
    {
        headers.push_str("Cache-Control: no-store\r\n");
    }
    for (name, value) in extra_headers {
        headers.push_str(name);
        headers.push_str(": ");
        headers.push_str(value);
        headers.push_str("\r\n");
    }
    headers.push_str("Connection: close\r\n\r\n");
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body)
}

fn json_escape(input: &str) -> String {
    let mut output = String::with_capacity(input.len() + 8);
    for character in input.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character < '\u{0020}' => {
                write!(output, "\\u{:04x}", character as u32)
                    .expect("writing to String cannot fail");
            }
            character => output.push(character),
        }
    }
    output
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_parser_decodes_values_and_rejects_duplicates() {
        let fields = parse_form("username=tester&password=a%2Bb%21").unwrap();
        assert_eq!(fields.get("username").map(String::as_str), Some("tester"));
        assert_eq!(fields.get("password").map(String::as_str), Some("a+b!"));
        assert!(parse_form("username=a&username=b").is_err());
        assert!(parse_form("username=%ZZ").is_err());
    }

    #[test]
    fn credential_rules_match_game_safe_input() {
        assert!(valid_username("player01"));
        assert!(!valid_username("bad name"));
        assert!(valid_password("Secret!9"));
        assert!(!valid_password("has space"));
    }

    #[test]
    fn limiter_returns_retry_after_limit() {
        let now = Instant::now();
        let mut buckets = HashMap::new();
        assert!(consume_bucket(&mut buckets, "ip", now, 1, Duration::from_mins(1)).is_ok());
        assert!(consume_bucket(&mut buckets, "ip", now, 1, Duration::from_mins(1)).is_err());
    }

    #[test]
    fn csrf_requires_matching_hex_cookie_and_header() {
        let token = "a".repeat(64);
        let request = RequestHead {
            method: "POST".to_owned(),
            target: "/api/login".to_owned(),
            content_length: 0,
            content_type: None,
            host: Some("localhost".to_owned()),
            origin: Some("http://localhost".to_owned()),
            cookie: Some(format!("nro_csrf={token}")),
            csrf_token: Some(token),
            fetch_site: Some("same-origin".to_owned()),
            cf_connecting_ip: None,
            if_none_match: None,
            upgrade: None,
            sec_websocket_key: None,
            sec_websocket_version: None,
        };
        assert!(valid_csrf(&request));
        assert!(same_origin_request(&request));
    }

    #[test]
    fn cloudflare_client_ip_is_only_trusted_from_known_proxies() {
        let cloudflare: IpAddr = "104.16.12.34".parse().unwrap();
        let origin: IpAddr = "160.250.246.87".parse().unwrap();
        let visitor: IpAddr = "203.0.113.25".parse().unwrap();

        assert!(is_trusted_cloudflare_proxy(cloudflare));
        assert!(!is_trusted_cloudflare_proxy(origin));
        assert_eq!(
            request_client_ip(cloudflare, Some("203.0.113.25"), true),
            visitor
        );
        assert_eq!(
            request_client_ip(origin, Some("203.0.113.25"), true),
            origin
        );
        assert_eq!(
            request_client_ip(cloudflare, Some("not-an-ip"), true),
            cloudflare
        );
        assert_eq!(
            request_client_ip(cloudflare, Some("203.0.113.25"), false),
            cloudflare
        );
    }

    #[test]
    fn public_web_accepts_configured_ip_or_host() {
        assert_eq!(public_game_host("160.250.246.87"), "160.250.246.87");
        assert_eq!(public_game_host("game.shademe.io.vn"), "game.shademe.io.vn");
        assert_eq!(public_game_host(""), "127.0.0.1");
    }

    #[test]
    fn copied_game_entry_matches_client_server_list_format() {
        assert_eq!(
            public_game_entry("160.250.246.87", 14_445),
            "Ngọc Rồng Chill:160.250.246.87:14445:0,0,0"
        );
    }

    #[test]
    fn download_routes_only_expose_configured_game_files() {
        let pc = download_spec("/download/pc").unwrap();
        let android = download_spec("/download/android").unwrap();
        assert_eq!(pc.file_name, PC_DOWNLOAD_FILE);
        assert_eq!(android.file_name, ANDROID_DOWNLOAD_FILE);
        let res = download_spec("/download/res").unwrap();
        assert_eq!(res.file_name, "res.zip");
        assert_eq!(res.content_type, "application/zip");
        assert!(download_spec("/download/res/other.zip").is_none());
        assert!(download_spec("/download/../../data/mongodb/accounts.json").is_none());
    }

    #[test]
    fn user_background_is_embedded_as_a_jpeg() {
        assert!(USER_BACKGROUND_JPG.starts_with(&[0xff, 0xd8, 0xff]));
    }

    #[test]
    fn websocket_accept_key_matches_rfc6455_vector() {
        assert_eq!(
            websocket_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert!(is_valid_ws_key("dGhlIHNhbXBsZSBub25jZQ=="));
        assert!(!is_valid_ws_key("short"));
    }

    #[test]
    fn web_client_asset_spec_validates_filenames_and_mimes() {
        assert_eq!(
            web_client_asset_spec("/play/"),
            Some(("index.html", "text/html; charset=utf-8"))
        );
        assert_eq!(
            web_client_asset_spec("/play/cuongbro-client.wasm"),
            Some(("cuongbro-client.wasm", "application/wasm"))
        );
        assert_eq!(
            web_client_asset_spec("/play/game.webmanifest"),
            Some(("game.webmanifest", "application/manifest+json; charset=utf-8"))
        );
        assert_eq!(
            web_client_asset_spec("/play/apple-touch-icon.png"),
            Some(("apple-touch-icon.png", "image/png"))
        );
        assert!(web_client_asset_spec("/play/../server.properties").is_none());
        assert!(web_client_asset_spec("/play/.env").is_none());
        assert!(web_client_asset_spec("/play/sub/index.html").is_none());
    }

    #[test]
    fn ws_frame_codec_handles_masked_client_payloads() {
        let mask = [0x37u8, 0xfa, 0x21, 0x3d];
        let plain = b"hello-nro";
        let mut wire = vec![0x82u8, 0x80 | (plain.len() as u8)];
        wire.extend_from_slice(&mask);
        for (i, &b) in plain.iter().enumerate() {
            wire.push(b ^ mask[i & 3]);
        }
        let mut cursor = io::Cursor::new(wire);
        let (fin, opcode, decoded) = ws_read_client_frame(&mut cursor).unwrap().unwrap();
        assert!(fin);
        assert_eq!(opcode, 0x02);
        assert_eq!(decoded, plain);

        let encoded = ws_encode_frame(0x02, plain);
        assert_eq!(encoded[0], 0x82);
        assert_eq!(encoded[1], plain.len() as u8);
        assert_eq!(&encoded[2..], plain);
    }
}
