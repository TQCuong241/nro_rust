fn prune_stale_backups(
    data_dir: &Path,
    max_retention: Duration,
    max_files: usize,
) -> io::Result<usize> {
    if let Some(database) = nro_database::storage::database() {
        use nro_database::bson::{DateTime, doc};
        let cutoff = DateTime::from_millis(
            DateTime::now()
                .timestamp_millis()
                .saturating_sub(max_retention.as_millis().min(i64::MAX as u128) as i64),
        );
        let rows = database
            .collection("_nro_backups")
            .find(doc! {"collection":{"$exists":true}})
            .sort(doc! {"created_at":-1})
            .run()
            .map_err(io::Error::other)?;
        let mut pruned = 0;
        for (index, row) in rows.enumerate() {
            let row = row.map_err(io::Error::other)?;
            if index >= max_files
                || row
                    .get_datetime("created_at")
                    .is_ok_and(|date| *date < cutoff)
            {
                database
                    .collection("_nro_backups")
                    .delete_one(doc! {"_id":row.get("_id").cloned().unwrap()})
                    .run()
                    .map_err(io::Error::other)?;
                pruned += 1;
            }
        }
        return Ok(pruned);
    }
    let backup_dir = data_dir.join(".admin-backups");
    if !backup_dir.is_dir() {
        return Ok(0);
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(&backup_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            if let Ok(metadata) = entry.metadata() {
                if let Ok(mtime) = metadata.modified() {
                    files.push((path, mtime));
                }
            }
        }
    }
    files.sort_by_key(|(_, mtime)| *mtime);
    let mut pruned = 0;
    let now = SystemTime::now();
    for (path, mtime) in &files {
        let age = now.duration_since(*mtime).unwrap_or_default();
        if age > max_retention || files.len().saturating_sub(pruned) > max_files {
            if fs::remove_file(path).is_ok() {
                pruned += 1;
            }
        }
    }
    Ok(pruned)
}

use nro_server::admin_runtime::submit_admin_runtime_command_with_id;
use nro_server::gift_codes::{validate_gift_code_collection, validate_gift_code_document};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, AtomicUsize, Ordering as AtomicOrdering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_BIND_ADDR: &str = "127.0.0.1:8080";
const MAX_REQUEST_BODY: usize = 4 * 1024 * 1024;
const MAX_REQUEST_LINE_BYTES: usize = 8 * 1024;
const MAX_REQUEST_HEADER_LINE_BYTES: usize = 8 * 1024;
const MAX_REQUEST_HEADER_BYTES: usize = 32 * 1024;
const MAX_REQUEST_HEADERS: usize = 64;
const MAX_PAGE_SIZE: usize = 200;
const MIN_ADMIN_TOKEN_LENGTH: usize = 16;
const ADMIN_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const ADMIN_RUNTIME_COMMAND_TIMEOUT: Duration = Duration::from_secs(8);
const RUNTIME_HEARTBEAT_MAX_AGE: Duration = Duration::from_secs(5);
const MAX_BOSS_HEARTBEAT_BYTES: usize = 4 * 1024 * 1024;
const MAX_RUNTIME_STATUS_BYTES: usize = 256 * 1024;
const MAX_SERVER_MARKER_BYTES: usize = 4 * 1024;
const MAX_ADMIN_CONNECTIONS: usize = 32;
const REPLACEMENT_PREPARED_MARKER: &str = ".nro-admin-replacement.prepared";
const REPLACEMENT_COMMITTED_MARKER: &str = ".nro-admin-replacement.committed";
const REPLACEMENT_STAGING_MARKER: &str = ".nro-admin-replacement.staging";
const ADMIN_PROCESS_LOCK: &str = ".nro-admin.lock";
const ADMIN_MUTATION_LOCK: &str = ".nro-admin-mutation.lock";
const SERVER_PROCESS_LOCK: &str = ".nro-server.lock";
const MAX_REPLACEMENT_MARKER_BYTES: usize = 4 * 1024;
static NEXT_REPLACEMENT_ID: AtomicU64 = AtomicU64::new(0);
const INDEX_HTML: &str = include_str!("admin_web/index.html");
const ADMIN_CSS: &str = include_str!("admin_web/admin.css");
const ADMIN_JS: &str = include_str!("admin_web/admin.js");
const FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="15" fill="#10251f"/><path d="M18 17h28v8H18zm0 11h28v8H18zm0 11h18v8H18z" fill="#f5f0e6"/><circle cx="46" cy="43" r="8" fill="#ff6b35"/></svg>"##;

fn load_asset_bytes(filename: &str, embedded: &'static str) -> Vec<u8> {
    let candidates = [
        format!("crates/nro-server/src/bin/admin_web/{filename}"),
        format!("src/bin/admin_web/{filename}"),
        format!("admin_web/{filename}"),
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(&path) {
            return bytes;
        }
    }
    embedded.as_bytes().to_vec()
}

struct AppState {
    data_dir: PathBuf,
    runtime_dir: PathBuf,
    engine_drops_json: Arc<String>,
    started_at: Instant,
    admin_token: String,
    write_lock: Mutex<()>,
    _process_lock: File,
}

struct RequestHead {
    method: String,
    target: String,
    authorization: Option<String>,
    content_length: usize,
}

struct RequestReadError {
    status: u16,
    message: String,
}

#[derive(Debug)]
struct CollectionInfo {
    name: String,
    count: usize,
    invalid: usize,
    bytes: u64,
    modified_ms: u128,
}

#[derive(Debug)]
struct DocumentRecord {
    line: usize,
    raw: String,
    valid: bool,
}

struct CollectionPage {
    records: Vec<DocumentRecord>,
    headers: BTreeSet<String>,
    total: usize,
    invalid: usize,
}

struct AdminConnectionGuard(Arc<AtomicUsize>);

impl Drop for AdminConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, AtomicOrdering::AcqRel);
    }
}

fn load_engine_drops_json() -> Result<String, Box<dyn std::error::Error>> {
    let catalog = nro_server::AppConfig::from_env()?.load_catalog()?;
    Ok(nro_server::farm_info::engine_map_drops_json(&catalog))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = nro_server::AppConfig::from_env()?;
    if !config.persistence.use_mongodb {
        return Err("Admin web requires MongoDB".into());
    }
    nro_database::storage::configure(&config.mongo_config())?;
    let data_dir = get_mongodb_data_dir()?;
    let runtime_dir = runtime_status_directory(&data_dir);
    fs::create_dir_all(&runtime_dir)?;
    let token_file = runtime_dir.join("admin_token.txt");
    let admin_token = match env::var("NRO_ADMIN_TOKEN")
        .ok()
        .map(|token| token.trim().to_owned())
        .filter(|token| token.chars().count() >= MIN_ADMIN_TOKEN_LENGTH)
        .or_else(|| {
            fs::read_to_string(&token_file)
                .ok()
                .map(|token| token.trim().to_owned())
                .filter(|token| token.chars().count() >= MIN_ADMIN_TOKEN_LENGTH)
        }) {
        Some(token) => {
            write_restricted_token_file(&token_file, &token)?;
            token
        }
        None => {
            let token = generate_random_admin_token();
            write_restricted_token_file(&token_file, &token)?;
            token
        }
    };

    let bind_addr =
        env::var("NRO_ADMIN_BIND_ADDR").unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_string());
    let allow_remote = env_flag("NRO_ADMIN_ALLOW_REMOTE", false);
    let listener = TcpListener::bind(&bind_addr)?;
    let local_addr = listener.local_addr()?;
    validate_admin_listener(local_addr, allow_remote)?;
    let process_lock = acquire_admin_process_lock(&data_dir)?;
    recover_admin_replacement_on_startup(&data_dir, &runtime_dir)?;
    let _ = prune_stale_backups(&data_dir, Duration::from_secs(1_209_600), 20);
    let browser_url = format!("http://{local_addr}");

    println!("==========================================================");
    println!("   NRO Data Studio - Native Rust NoSQL Admin");
    println!("   Dashboard: {browser_url}");
    if env_flag("NRO_ADMIN_PRINT_TOKEN", false) {
        println!("   Admin Token: {admin_token}");
    } else {
        println!(
            "   Admin Token: [CONFIGURED - set via NRO_ADMIN_TOKEN or stored in {}]",
            token_file.display()
        );
    }
    println!("   Data: {}", data_dir.display());
    println!("   Runtime status: {}", runtime_dir.display());
    println!(
        "   Remote access: {}",
        if allow_remote {
            "enabled"
        } else {
            "disabled (loopback only)"
        }
    );
    println!("   Authentication: bearer token required");
    println!("==========================================================");

    if env_flag("NRO_ADMIN_OPEN_BROWSER", true) {
        open_browser(&browser_url);
    }

    let engine_drops_json = Arc::new(load_engine_drops_json()?);
    let state = Arc::new(AppState {
        data_dir,
        runtime_dir,
        engine_drops_json,
        started_at: Instant::now(),
        admin_token,
        write_lock: Mutex::new(()),
        _process_lock: process_lock,
    });
    let active_connections = Arc::new(AtomicUsize::new(0));

    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                if let Err(error) = stream
                    .set_read_timeout(Some(ADMIN_REQUEST_TIMEOUT))
                    .and_then(|()| stream.set_write_timeout(Some(ADMIN_REQUEST_TIMEOUT)))
                {
                    eprintln!("admin socket timeout setup failed: {error}");
                    continue;
                }
                if !allow_remote && !stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
                    let _ = send_json_error(&mut stream, 403, "Truy cập từ xa đang bị khóa");
                    continue;
                }
                if active_connections
                    .try_update(AtomicOrdering::AcqRel, AtomicOrdering::Acquire, |active| {
                        (active < MAX_ADMIN_CONNECTIONS).then_some(active + 1)
                    })
                    .is_err()
                {
                    let _ = send_json_error(&mut stream, 503, "Quá nhiều kết nối admin");
                    continue;
                }

                let state = Arc::clone(&state);
                let connection_guard = AdminConnectionGuard(Arc::clone(&active_connections));
                if let Err(error) = std::thread::Builder::new()
                    .name("nro-admin-request".to_owned())
                    .spawn(move || {
                        let _connection_guard = connection_guard;
                        if let Err(error) = handle_client(&mut stream, &state) {
                            eprintln!("admin request failed: {error}");
                        }
                    })
                {
                    eprintln!("admin request thread failed: {error}");
                }
            }
            Err(error) => eprintln!("admin connection failed: {error}"),
        }
    }

    Ok(())
}

fn get_mongodb_data_dir() -> io::Result<PathBuf> {
    if let Ok(configured) = env::var("NRO_ADMIN_DATA_DIR")
        && !configured.trim().is_empty()
    {
        let path = resolve_relative_path(PathBuf::from(configured));
        return require_data_dir(path);
    }

    let mut candidates = Vec::new();
    if let Ok(current) = env::current_dir() {
        candidates.push(current.join("data/mongodb"));
        candidates.push(current.join("../data/mongodb"));
        candidates.push(current.join("../../data/mongodb"));
    }
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for ancestor in directory.ancestors().take(6) {
            candidates.push(ancestor.join("data/mongodb"));
        }
    }

    candidates
        .into_iter()
        .map(resolve_relative_path)
        .find(|candidate| candidate.is_dir())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "NoSQL data directory not found; set NRO_ADMIN_DATA_DIR to data\\mongodb",
            )
        })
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
    if !path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("NoSQL data directory not found: {}", path.display()),
        ));
    }
    let nested = path.join("mongodb");
    if nested.is_dir() {
        return Ok(nested);
    }
    Ok(path)
}

fn runtime_status_directory(data_dir: &Path) -> PathBuf {
    if data_dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("mongodb"))
    {
        data_dir.parent().unwrap_or(data_dir).join("runtime")
    } else {
        data_dir.join("runtime")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReplacementRecord {
    collection: String,
    nonce: String,
    backup_name: String,
}

struct ReplacementPaths {
    destination: PathBuf,
    temporary: PathBuf,
    previous: PathBuf,
    next_copy: PathBuf,
    recovery: PathBuf,
    backup: PathBuf,
}

fn write_restricted_token_file(path: &Path, token: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(token.as_bytes())?;
        file.flush()?;
    }
    #[cfg(windows)]
    {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)?;
        file.write_all(token.as_bytes())?;
        file.flush()?;
        if let Some(path_str) = path.to_str() {
            let user = env::var("USERNAME").unwrap_or_default();
            if !user.is_empty() {
                let _ = std::process::Command::new("icacls")
                    .arg(path_str)
                    .arg("/inheritance:r")
                    .arg("/grant:r")
                    .arg(format!("{user}:(F)"))
                    .output();
            }
        }
    }
    #[cfg(all(not(unix), not(windows)))]
    {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)?;
        file.write_all(token.as_bytes())?;
        file.flush()?;
    }
    Ok(())
}

fn generate_random_admin_token() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("OS CSPRNG is required to generate secure admin token");
    let mut hex = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn validate_admin_listener(local_addr: SocketAddr, allow_remote: bool) -> io::Result<()> {
    if !allow_remote && !local_addr.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "admin server must bind to a loopback address unless allow_remote is enabled, not {}",
                local_addr.ip()
            ),
        ));
    }
    Ok(())
}

fn acquire_admin_process_lock(data_dir: &Path) -> io::Result<File> {
    acquire_file_lock(
        &data_dir.join(ADMIN_PROCESS_LOCK),
        "another admin process already owns this data directory",
    )
}

fn acquire_file_lock(path: &Path, busy_message: &str) -> io::Result<File> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            busy_message.to_owned(),
        )),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn env_flag(name: &str, default: bool) -> bool {
    env::var(name).map_or(default, |value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

#[cfg(target_os = "windows")]
fn open_browser(url: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn();
}

#[cfg(not(target_os = "windows"))]
fn open_browser(_url: &str) {}

fn handle_client(stream: &mut TcpStream, state: &AppState) -> io::Result<()> {
    let deadline = Instant::now() + ADMIN_REQUEST_TIMEOUT;
    let request = match read_request_head(stream, deadline) {
        Ok(request) => request,
        Err(error) => {
            return send_json_error(
                stream,
                error.status,
                &format!("Yêu cầu không hợp lệ: {}", error.message),
            );
        }
    };

    let (path, query_string) = request
        .target
        .split_once('?')
        .unwrap_or((&request.target, ""));
    let query = parse_query(query_string);

    if (path.starts_with("/api/") || path == "/metrics")
        && request.method != "OPTIONS"
        && !authorized(request.authorization.as_deref(), &state.admin_token)
    {
        let client_ip = stream
            .peer_addr()
            .map(|addr| addr.ip().to_string())
            .unwrap_or_else(|_| "unknown".to_owned());
        nro_server::logging::event(
            nro_server::logging::Level::Warn,
            "admin",
            "admin_unauthorized",
            &[
                ("ip", client_ip.clone()),
                ("peer", client_ip),
                ("path", path.to_owned()),
                ("method", request.method.clone()),
            ],
        );
        let _ = nro_server::logging::flush();
        return send_response(
            stream,
            401,
            "application/json; charset=utf-8",
            br#"{"success":false,"status":401,"error":"Admin token is required"}"#,
            &[("WWW-Authenticate", "Bearer realm=\"NRO Data Studio\"")],
        );
    }

    let is_collection_mutation = matches!(
        (request.method.as_str(), path),
        ("POST", "/api/collection") | ("PUT" | "DELETE", "/api/document")
    );
    let live_giftcode_mutation = is_live_giftcode_mutation(&request.method, path, &query);
    if is_collection_mutation
        && !live_giftcode_mutation
        && mutation_blocked_by_runtime(stream, &state.runtime_dir)?
    {
        return Ok(());
    }

    if request.content_length > MAX_REQUEST_BODY {
        return send_json_error(stream, 413, "Dữ liệu vượt quá 4 MB");
    }

    let reads_body = (request.method == "PUT" && path == "/api/document")
        || (request.method == "POST"
            && matches!(
                path,
                "/api/runtime/command" | "/api/accounts/action" | "/api/lucky-spin" | "/api/event-news"
            ));
    let body = if reads_body {
        match read_request_body(stream, request.content_length, deadline) {
            Ok(body) => body,
            Err(error) => {
                return send_json_error(
                    stream,
                    error.status,
                    &format!("Yêu cầu không hợp lệ: {}", error.message),
                );
            }
        }
    } else {
        String::new()
    };
    dispatch_request(stream, state, &request.method, path, &query, &body)
}

fn is_live_giftcode_mutation(method: &str, path: &str, query: &HashMap<String, String>) -> bool {
    matches!(method, "PUT" | "DELETE")
        && path == "/api/document"
        && query
            .get("collection")
            .is_some_and(|name| name == "giftcode")
}

fn dispatch_request(
    stream: &mut TcpStream,
    state: &AppState,
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    body: &str,
) -> io::Result<()> {
    if method == "GET" && path.starts_with("/assets/item-icon/") {
        return send_icon_asset(stream, &state.data_dir, path, "/assets/item-icon/");
    }
    if method == "GET" && path.starts_with("/assets/boss-icon/") {
        return send_icon_asset(stream, &state.data_dir, path, "/assets/boss-icon/");
    }
    match (method, path) {
        ("GET", "/" | "/index.html") => {
            let bytes = load_asset_bytes("index.html", INDEX_HTML);
            send_response(stream, 200, "text/html; charset=utf-8", &bytes, &[])
        }
        ("GET", "/assets/admin.css") => {
            let bytes = load_asset_bytes("admin.css", ADMIN_CSS);
            send_response(stream, 200, "text/css; charset=utf-8", &bytes, &[])
        }
        ("GET", "/assets/admin.js") => {
            let bytes = load_asset_bytes("admin.js", ADMIN_JS);
            send_response(stream, 200, "text/javascript; charset=utf-8", &bytes, &[])
        }
        ("GET", "/favicon.svg") => {
            send_response(stream, 200, "image/svg+xml", FAVICON_SVG.as_bytes(), &[])
        }
        ("GET", "/healthz") => {
            let healthy = state.data_dir.is_dir() && state.runtime_dir.is_dir();
            if healthy {
                send_json(
                    stream,
                    200,
                    r#"{"success":true,"status":"ok","admin":"ready"}"#,
                )
            } else {
                send_json(
                    stream,
                    503,
                    r#"{"success":false,"status":"unhealthy","admin":"error"}"#,
                )
            }
        }
        ("GET", "/api/status") => send_status(stream, state),
        ("GET", "/api/runtime/status") | ("GET", "/api/telemetry") => {
            send_runtime_status(stream, &state.runtime_dir)
        }
        ("GET", "/metrics") => send_prometheus_metrics(stream, &state.runtime_dir),
        ("GET", "/api/engine-drops") => send_response(
            stream,
            200,
            "application/json; charset=utf-8",
            state.engine_drops_json.as_bytes(),
            &[("Cache-Control", "public, max-age=300")],
        ),
        ("GET", "/api/bosses") => send_bosses(stream, &state.runtime_dir),
        ("GET", "/api/activation-sets") => send_activation_sets(stream),
        ("GET", "/api/event-news") => match nro_server::event_news::read(&state.runtime_dir, true) {
            Ok(json) => send_json(stream, 200, &json),
            Err(message) => send_json_error(stream, 503, message),
        },
        ("POST", "/api/event-news") => match nro_server::event_news::save(&state.runtime_dir, body) {
            Ok(json) => send_json(stream, 200, &json),
            Err(message) => send_json_error(stream, 400, message),
        },
        ("GET", "/api/events") => {
            send_runtime_direct(stream, state, "events.inspect", &BTreeMap::new())
        }
        ("GET", "/api/combine-config") => {
            send_runtime_direct(stream, state, "combine.inspect", &BTreeMap::new())
        }
        ("GET", "/api/trades") => send_runtime_direct(
            stream,
            state,
            "trades.inspect",
            &query.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        ),
        ("POST", "/api/runtime/command") => send_runtime_command(stream, state, body),
        ("GET", "/api/accounts") => send_accounts(stream, state, query),
        ("POST", "/api/accounts/action") => send_account_action(stream, state, body),
        ("GET", "/api/lucky-spin") => send_lucky_spin_config(stream, &state.data_dir),
        ("POST", "/api/lucky-spin") => save_lucky_spin_config(stream, state, body),
        ("GET", "/api/collections") => send_collections(stream, &state.data_dir),
        ("GET", "/api/data") => send_collection_data(stream, &state.data_dir, query),
        ("GET", "/api/export") => export_collection(stream, &state.data_dir, query),
        ("POST", "/api/collection") => perform_mutation(stream, state, false, |stream| {
            create_collection(stream, &state.data_dir, query)
        }),
        ("PUT", "/api/document") => {
            let allow_while_online = is_live_giftcode_mutation(method, path, query);
            perform_mutation(stream, state, allow_while_online, |stream| {
                save_document(stream, &state.data_dir, query, body)
            })
        }
        ("DELETE", "/api/document") => {
            let allow_while_online = is_live_giftcode_mutation(method, path, query);
            perform_mutation(stream, state, allow_while_online, |stream| {
                delete_document(stream, &state.data_dir, query)
            })
        }
        ("OPTIONS", _) => send_response(stream, 204, "text/plain", &[], &[]),
        _ if path.starts_with("/api/") => send_json_error(stream, 404, "API không tồn tại"),
        _ => send_response(
            stream,
            404,
            "text/html; charset=utf-8",
            b"<h1>404 - Not Found</h1>",
            &[],
        ),
    }
}

fn send_runtime_direct(
    stream: &mut TcpStream,
    state: &AppState,
    action: &str,
    fields: &BTreeMap<String, String>,
) -> io::Result<()> {
    if !runtime_is_online(&state.runtime_dir)? {
        return send_json_error(stream, 503, "Game server chưa chạy hoặc đã mất heartbeat");
    }
    match submit_admin_runtime_command_with_id(
        &state.runtime_dir,
        action,
        fields,
        None,
        ADMIN_RUNTIME_COMMAND_TIMEOUT,
    ) {
        Ok(response) => send_json(stream, 200, &response),
        Err(error) => send_json_error(stream, 500, &format!("Lỗi truy vấn runtime: {error}")),
    }
}

fn send_activation_sets(stream: &mut TcpStream) -> io::Result<()> {
    let json = r#"[
        {"id":"songoku","name":"Songoku","options":[129,141],"bonus":"Tăng 100% sát thương Kamejoko","consumer":"implemented"},
        {"id":"tien_shinhan","name":"Thiên Xin Hăng","options":[127,139],"bonus":"Tăng 100% thời gian Thái Dương Hạ San","consumer":"implemented"},
        {"id":"kirin","name":"Kirin (Krillin)","options":[128,140],"bonus":"Tăng 100% sát thương Quả Cầu Kênh Khi","consumer":"implemented"},
        {"id":"picolo","name":"Picolo","options":[130,143],"bonus":"Nhân đôi KI tối đa (mpMax * 2), tăng sát thương Makankosappo","consumer":"implemented"},
        {"id":"oc_tieu","name":"Ốc Tiêu","options":[131,254],"bonus":"Tăng 100% sát thương Liên Hoàn","consumer":"implemented"},
        {"id":"pikkoro_daimao","name":"Pikkoro Daimao","options":[132,144],"bonus":"Đệ trứng bất tử, tăng 100% sát thương đệ trứng","consumer":"implemented"},
        {"id":"kakarot","name":"Kakarot","options":[133,136],"bonus":"Tăng 100% sát thương Galick","consumer":"implemented"},
        {"id":"cadic","name":"Cadic (Vegeta)","options":[134,137],"bonus":"Tăng 400% thời gian Biến Khỉ","consumer":"implemented"},
        {"id":"nappa","name":"Nappa","options":[135,138],"bonus":"Tăng 100% HP tối đa","consumer":"implemented"},
        {"id":"yamcha","name":"Yamcha (Kaioken)","options":[250,253],"bonus":"Tăng 100% sát thương Kaioken","consumer":"implemented"},
        {"id":"slug","name":"Slug","options":[251,142],"bonus":"Tăng 50% sát thương chưởng xích","consumer":"implemented"},
        {"id":"broly","name":"Broly","options":[252,255],"bonus":"Giảm 80% sát thương nhận vào","consumer":"implemented"},
        {"id":"nail","name":"Nail","options":[237,238,239,240],"bonus":"2 món: +20% sát thương chí mạng; 4 món: -20% hồi chiêu Masenko; 5 món: -50% hồi chiêu, +50% sát thương Masenko","consumer":"implemented"},
        {"id":"cadic_m","name":"Cadic M (Majin)","options":[241,242,243,244],"bonus":"2 món: +20% HP, +200 phạm vi tự sát; 4 món: +20% sát thương tự sát; 5 món: +40% sát thương tự sát","consumer":"implemented"},
        {"id":"universe_kaio","name":"Thần Vũ Trụ Kaio","options":[245,246,247,248],"bonus":"2 món: +20% chí mạng; 4 món: giảm tiêu hao HP Kaioken còn 5%; 5 món: giảm tiêu hao HP Kaioken còn 3%, tăng 30% sát thương Kaioken","consumer":"implemented"},
        {"id":"gohan","name":"Gôhan","options":[233,234],"bonus":"May mắn +500%, Tỉ lệ rơi vàng +250%","consumer":"implemented"},
        {"id":"goten","name":"Goten","options":[263,264],"bonus":"Cộng 5 lần tiềm năng gốc (+500% tiềm năng)","consumer":"implemented"},
        {"id":"frieza","name":"Frieza","options":[265,266],"bonus":"Giảm 80% hồi chiêu Kamejoko, Masenko, Antomic","consumer":"implemented"},
        {"id":"cumber","name":"Cumber","options":[267,268],"bonus":"Sức đánh +20%, Chí mạng +100, Sát thương chí mạng +100%","consumer":"implemented"},
        {"id":"champa","name":"Thần Hủy Diệt Champa","options":[269,270,271,272],"bonus":"[CẢNH BÁO] Không có consumer hiệu ứng trong Java gốc và AWN - Hiệu ứng chưa kích hoạt (No-op)","consumer":"inactive_no_op"},
        {"id":"beerus","name":"Thần hủy diệt Beerus","options":[273,274,275,276],"bonus":"2 món: +20% sức đánh và sát thương chí mạng; 4 món: +35%; 5 món: +60%. Chỉ áp dụng mốc cao nhất, không cộng chồng.","consumer":"implemented"}
    ]"#;
    send_json(stream, 200, json)
}

fn send_runtime_command(stream: &mut TcpStream, state: &AppState, body: &str) -> io::Result<()> {
    if !runtime_is_online(&state.runtime_dir)? {
        return send_json_error(stream, 503, "Game server chưa chạy hoặc đã mất heartbeat");
    }
    let mut fields = parse_query(body);
    let Some(action) = fields.remove("action") else {
        return send_json_error(stream, 400, "Thiếu action của lệnh runtime");
    };
    let request_id = fields.remove("request_id");
    if matches!(
        action.as_str(),
        "player.item" | "broadcast.reward" | "account.mutate"
    ) && request_id.is_none()
    {
        return send_json_error(
            stream,
            400,
            "Lệnh có thay đổi dữ liệu phải có request_id để chống thực thi trùng",
        );
    }
    if action.is_empty() || fields.len() > 64 {
        return send_json_error(stream, 400, "Lệnh runtime không hợp lệ");
    }
    let fields = fields.into_iter().collect::<BTreeMap<_, _>>();
    match submit_admin_runtime_command_with_id(
        &state.runtime_dir,
        &action,
        &fields,
        request_id.as_deref(),
        ADMIN_RUNTIME_COMMAND_TIMEOUT,
    ) {
        Ok(response) => send_json(stream, 200, &response),
        Err(error) if error.kind() == io::ErrorKind::TimedOut => send_json_error(
            stream,
            504,
            "Game server không phản hồi lệnh admin kịp thời",
        ),
        Err(error) => send_json_error(
            stream,
            500,
            &format!("Không thể gửi lệnh tới game server: {error}"),
        ),
    }
}

#[derive(Clone, Debug)]
struct AdminAccountRow {
    id: i64,
    username: String,
    player_id: Option<i64>,
    player_name: Option<String>,
    cash: i64,
    danap: i64,
    banned: bool,
    active: bool,
    online: bool,
    is_admin: bool,
    is_founder: bool,
    ip_address: String,
    last_login: String,
}

fn send_accounts(
    stream: &mut TcpStream,
    state: &AppState,
    query: &HashMap<String, String>,
) -> io::Result<()> {
    let accounts_path = state.data_dir.join("accounts.json");
    let account_lines = match read_physical_lines(&accounts_path) {
        Ok(lines) => lines,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể đọc tài khoản: {error}"));
        }
    };
    let players = read_account_players(&state.data_dir);
    let mut accounts = account_lines
        .iter()
        .filter_map(|line| parse_admin_account_row(line, &players))
        .collect::<Vec<_>>();
    let total = accounts.len();
    let all_active = accounts.iter().filter(|account| account.active).count();
    let all_banned = accounts.iter().filter(|account| account.banned).count();
    let all_online = accounts.iter().filter(|account| account.online).count();
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let all_dau = accounts
        .iter()
        .filter(|a| {
            a.online
                || a.last_login
                    .parse::<u64>()
                    .is_ok_and(|ts| (ts / 1000).abs_diff(now_secs) <= 86_400)
        })
        .count();
    let all_wau = accounts
        .iter()
        .filter(|a| {
            a.online
                || a.last_login
                    .parse::<u64>()
                    .is_ok_and(|ts| (ts / 1000).abs_diff(now_secs) <= 7 * 86_400)
        })
        .count();
    let all_admins = accounts
        .iter()
        .filter(|account| account.is_admin || account.is_founder)
        .count();
    let all_cash = accounts
        .iter()
        .fold(0_i64, |total, account| total.saturating_add(account.cash));
    let all_danap = accounts
        .iter()
        .fold(0_i64, |total, account| total.saturating_add(account.danap));
    let search = query
        .get("search")
        .map_or_else(String::new, |value| value.trim().to_ascii_lowercase());
    let status = query.get("status").map_or("all", String::as_str);
    accounts.retain(|account| {
        let haystack = format!(
            "{} {} {} {}",
            account.username,
            account.player_name.as_deref().unwrap_or_default(),
            account.ip_address,
            account.id
        )
        .to_ascii_lowercase();
        let matches_search = search.is_empty() || haystack.contains(&search);
        let matches_status = match status {
            "active" => account.active,
            "inactive" => !account.active,
            "banned" => account.banned,
            "online" => account.online,
            "admin" => account.is_admin || account.is_founder,
            _ => true,
        };
        matches_search && matches_status
    });
    accounts.sort_by(|left, right| {
        left.username
            .to_ascii_lowercase()
            .cmp(&right.username.to_ascii_lowercase())
    });
    let filtered = accounts.len();
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(25)
        .clamp(1, 100);
    let pages = filtered.div_ceil(limit).max(1);
    let page = query
        .get("page")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, pages);
    let start = (page - 1).saturating_mul(limit);
    let end = (start + limit).min(filtered);
    let mut items = String::new();
    for (index, account) in accounts
        .get(start..end)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        if index > 0 {
            items.push(',');
        }
        let _ = write!(
            items,
            r#"{{"id":{},"username":"{}","player_id":{},"player_name":{},"cash":{},"danap":{},"banned":{},"active":{},"online":{},"is_admin":{},"is_founder":{},"ip_address":"{}","last_login":"{}"}}"#,
            account.id,
            json_escape(&account.username),
            account
                .player_id
                .map_or_else(|| "null".to_owned(), |value| value.to_string()),
            account.player_name.as_deref().map_or_else(
                || "null".to_owned(),
                |value| format!(r#""{}""#, json_escape(value))
            ),
            account.cash,
            account.danap,
            account.banned,
            account.active,
            account.online,
            account.is_admin,
            account.is_founder,
            json_escape(&account.ip_address),
            json_escape(&account.last_login),
        );
    }
    let revenue = read_revenue_totals(&state.data_dir);
    let body = format!(
        r#"{{"success":true,"accounts":[{}],"total":{},"filtered":{},"page":{},"pages":{},"limit":{},"stats":{{"total":{},"active":{},"banned":{},"online":{},"admins":{},"cash":{},"danap":{},"revenue":{},"revenue_today":{},"dau":{},"wau":{}}}}}"#,
        items,
        total,
        filtered,
        page,
        pages,
        limit,
        total,
        all_active,
        all_banned,
        all_online,
        all_admins,
        all_cash,
        all_danap,
        revenue.0,
        revenue.1,
        all_dau,
        all_wau
    );
    send_json(stream, 200, &body)
}

fn read_account_players(data_dir: &Path) -> HashMap<i64, (i64, String)> {
    let mut map = HashMap::new();
    if let Ok(lines) = read_physical_lines(&data_dir.join("players.json")) {
        for line in lines {
            if let Some(account_id) =
                top_level_value(&line, "account_id").and_then(|v| v.trim().parse::<i64>().ok())
                && let Some(player_id) =
                    top_level_id(&line).and_then(|v| v.trim().parse::<i64>().ok())
                && let Some(name_raw) = top_level_value(&line, "name")
            {
                map.insert(account_id, (player_id, json_string_value(&name_raw)));
            }
        }
    }
    if let Ok(lines) = read_physical_lines(&data_dir.join("players.journal")) {
        for line in lines {
            let trimmed = line.trim();
            if trimmed.contains("__tx") {
                continue;
            }
            if let Some(account_id) =
                top_level_value(trimmed, "account_id").and_then(|v| v.trim().parse::<i64>().ok())
                && let Some(player_id) =
                    top_level_id(trimmed).and_then(|v| v.trim().parse::<i64>().ok())
                && let Some(name_raw) = top_level_value(trimmed, "name")
            {
                map.insert(account_id, (player_id, json_string_value(&name_raw)));
            }
        }
    }
    map
}

fn parse_admin_account_row(
    line: &str,
    players: &HashMap<i64, (i64, String)>,
) -> Option<AdminAccountRow> {
    let id = top_level_id(line)?.trim().parse().ok()?;
    let username = json_string_value(&top_level_value(line, "username")?);
    let account_id = id;
    let (player_id, player_name) = players
        .get(&account_id)
        .map_or((None, None), |(player_id, name)| {
            (Some(*player_id), Some(name.clone()))
        });
    let is_admin =
        json_number_value(line, "is_admin") != 0 || json_number_value(line, "admin") != 0;
    let is_founder = json_flag_value(line, "isFounder") || json_flag_value(line, "is_founder");
    Some(AdminAccountRow {
        id,
        username,
        player_id,
        player_name,
        cash: json_number_value(line, "cash"),
        danap: json_number_value(line, "danap"),
        banned: json_number_value(line, "ban") != 0,
        active: json_number_value(line, "active") != 0,
        online: json_number_value(line, "server_login") >= 0,
        is_admin,
        is_founder,
        ip_address: json_string_value(&top_level_value(line, "ip_address").unwrap_or_default()),
        last_login: json_string_value(
            &top_level_value(line, "last_time_login").unwrap_or_default(),
        ),
    })
}

fn json_number_value(line: &str, field: &str) -> i64 {
    top_level_value(line, field)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

fn json_flag_value(line: &str, field: &str) -> bool {
    json_number_value(line, field) != 0
        || top_level_value(line, field).is_some_and(|value| value.trim() == "true")
}

fn json_string_value(raw: &str) -> String {
    let raw = raw.trim();
    let Some(raw) = raw
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    else {
        return raw.to_owned();
    };
    let mut output = String::with_capacity(raw.len());
    let mut escaped = false;
    for character in raw.chars() {
        if escaped {
            output.push(match character {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                other => other,
            });
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else {
            output.push(character);
        }
    }
    output
}

fn read_revenue_totals(data_dir: &Path) -> (i64, i64) {
    let mut total = 0_i64;
    let mut today = 0_i64;
    let today_prefix = current_date_prefix();
    if let Ok(lines) = read_physical_lines(&data_dir.join("naptien.json")) {
        for line in lines {
            if json_number_value(&line, "tinhtrang") == 1 {
                let amount = json_number_value(&line, "sotien").max(0);
                total = total.saturating_add(amount);
                if top_level_value(&line, "time")
                    .is_some_and(|value| json_string_value(&value).starts_with(&today_prefix))
                {
                    today = today.saturating_add(amount);
                }
            }
        }
    }
    if let Ok(lines) = read_physical_lines(&data_dir.join("mbbank.json")) {
        for line in lines {
            let amount = json_number_value(&line, "amount").max(0);
            total = total.saturating_add(amount);
            if top_level_value(&line, "time")
                .is_some_and(|value| json_string_value(&value).starts_with(&today_prefix))
            {
                today = today.saturating_add(amount);
            }
        }
    }
    (total, today)
}

fn current_date_prefix() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month_index = (5 * doy + 2) / 153;
    let day = doy - (153 * month_index + 2) / 5 + 1;
    let month = month_index + if month_index < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}

fn send_account_action(stream: &mut TcpStream, state: &AppState, body: &str) -> io::Result<()> {
    let fields = parse_query(body);
    let Some(operation) = fields.get("operation").map(String::as_str) else {
        return send_json_error(stream, 400, "Thiếu operation");
    };
    if matches!(operation, "create_account" | "reset_password") {
        return apply_account_credential_action(stream, operation, &fields);
    }
    if runtime_is_online(&state.runtime_dir)? {
        let mut runtime_fields = fields.clone();
        runtime_fields.remove("operation");
        runtime_fields.insert("operation".to_owned(), operation.to_owned());
        let request_id = runtime_fields.remove("request_id");
        let Some(request_id) = request_id.filter(|value| !value.trim().is_empty()) else {
            return send_json_error(stream, 400, "Thao tác tài khoản phải có request_id");
        };
        let runtime_fields = runtime_fields.into_iter().collect::<BTreeMap<_, _>>();
        return match submit_admin_runtime_command_with_id(
            &state.runtime_dir,
            "account.mutate",
            &runtime_fields,
            Some(&request_id),
            ADMIN_RUNTIME_COMMAND_TIMEOUT,
        ) {
            Ok(response) => send_json(stream, 200, &response),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                send_json_error(stream, 504, "Game server không phản hồi kịp thời")
            }
            Err(error) => send_json_error(
                stream,
                500,
                &format!("Không thể cập nhật tài khoản: {error}"),
            ),
        };
    }
    perform_mutation(stream, state, false, |stream| {
        apply_offline_account_action(stream, state, &fields)
    })
}

fn apply_account_credential_action(
    stream: &mut TcpStream,
    operation: &str,
    fields: &HashMap<String, String>,
) -> io::Result<()> {
    use nro_persistence::{
        AccountRegistrationOutcome, AccountRepository, MongoDbConfig, MongoDbRepository,
    };

    let username = fields
        .get("username")
        .map(String::as_str)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let password = fields
        .get("password")
        .map(String::as_str)
        .unwrap_or_default();

    let valid_user = (5..=20).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let valid_pass = (8..=64).contains(&password.len())
        && password.chars().all(|c| !c.is_whitespace() && !c.is_control());
    if !valid_user {
        return send_json_error(
            stream,
            400,
            "Tên tài khoản phải dài 5-20 ký tự chữ thường hoặc số (a-z, 0-9)",
        );
    }
    if !valid_pass {
        return send_json_error(
            stream,
            400,
            "Mật khẩu phải dài 8-64 ký tự và không chứa khoảng trắng",
        );
    }

    let config = match nro_server::AppConfig::from_env() {
        Ok(cfg) => cfg,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Lỗi đọc cấu hình DB: {error}"));
        }
    };
    let repository = match MongoDbRepository::connect(MongoDbConfig {
        connection_uri: config.mongodb_uri,
        database_name: config.mongodb_database,
        use_change_journal: false,
    }) {
        Ok(repo) => repo,
        Err(error) => {
            return send_json_error(stream, 503, &format!("Không thể kết nối MongoDB: {error}"));
        }
    };

    match operation {
        "create_account" => match repository.register_account(&username, password) {
            Ok(AccountRegistrationOutcome::Created(account)) => {
                let activate = fields
                    .get("activate")
                    .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"));
                if activate {
                    let _ = repository.admin_mutate_account(
                        Some(&username),
                        &nro_persistence::AdminAccountMutation::SetActive(true),
                    );
                }
                send_json(
                    stream,
                    201,
                    &format!(
                        r#"{{"success":true,"id":{},"username":"{}","message":"Đã tạo tài khoản {} (mã hóa Argon2id)"}}"#,
                        account.id.0,
                        json_escape(&account.username),
                        json_escape(&account.username)
                    ),
                )
            }
            Ok(AccountRegistrationOutcome::UsernameTaken) => {
                send_json_error(stream, 409, "Tên tài khoản này đã tồn tại")
            }
            Err(error) => {
                send_json_error(stream, 500, &format!("Không thể tạo tài khoản: {error}"))
            }
        },
        "reset_password" => {
            let account = match repository.find_by_username(&username) {
                Ok(Some(acc)) => acc,
                Ok(None) => return send_json_error(stream, 404, "Không tìm thấy tài khoản"),
                Err(error) => {
                    return send_json_error(
                        stream,
                        500,
                        &format!("Không thể tra cứu tài khoản: {error}"),
                    );
                }
            };
            match repository.upgrade_password_hash(account.id, &username, password) {
                Ok(()) => send_json(
                    stream,
                    200,
                    &format!(
                        r#"{{"success":true,"username":"{}","message":"Đã đặt lại mật khẩu Argon2id cho tài khoản {}"}}"#,
                        json_escape(&username),
                        json_escape(&username)
                    ),
                ),
                Err(error) => send_json_error(
                    stream,
                    500,
                    &format!("Không thể cập nhật mật khẩu: {error}"),
                ),
            }
        }
        _ => send_json_error(stream, 400, "Unknown credential operation"),
    }
}

fn apply_offline_account_action(
    stream: &mut TcpStream,
    state: &AppState,
    fields: &HashMap<String, String>,
) -> io::Result<()> {
    let operation = fields
        .get("operation")
        .map(String::as_str)
        .unwrap_or_default();
    let username = fields
        .get("username")
        .map(String::as_str)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let accounts_path = state.data_dir.join("accounts.json");
    let mut lines = read_physical_lines(&accounts_path)?;
    let clone_ips = if operation == "ban_clone_ips" {
        let mut counts = HashMap::<String, usize>::new();
        for line in &lines {
            if json_number_value(line, "is_admin") == 0
                && json_number_value(line, "admin") == 0
                && !json_flag_value(line, "isFounder")
                && !json_flag_value(line, "is_founder")
            {
                let ip =
                    json_string_value(&top_level_value(line, "ip_address").unwrap_or_default());
                if !ip.is_empty() && ip != "127.0.0.1" && ip != "::1" {
                    *counts.entry(ip).or_default() += 1;
                }
            }
        }
        Some(counts)
    } else {
        None
    };
    let amount = fields
        .get("amount")
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0);
    if operation == "balance" && (amount == 0 || amount.unsigned_abs() > 2_000_000_000) {
        return send_json_error(stream, 400, "Số tiền phải nằm trong khoảng 1 đến 2 tỷ");
    }
    let ip_target = fields.get("ip").map(String::as_str).unwrap_or_default();
    if operation == "ban_ip"
        && (ip_target.is_empty()
            || ip_target.parse::<std::net::IpAddr>().is_err()
            || ip_target
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback()))
    {
        return send_json_error(stream, 400, "Địa chỉ IP không hợp lệ hoặc là loopback");
    }
    let threshold = fields
        .get("threshold")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5);
    if nro_database::storage::enabled() {
        use nro_persistence::{AdminAccountMutation, MongoDbConfig, MongoDbRepository};
        let mutation = match operation {
            "ban" => AdminAccountMutation::SetBan(true),
            "unban" => AdminAccountMutation::SetBan(false),
            "activate" => AdminAccountMutation::SetActive(true),
            "deactivate" => AdminAccountMutation::SetActive(false),
            "balance" => AdminAccountMutation::AdjustBalance { amount },
            "ban_ip" => AdminAccountMutation::BanIp {
                ip: ip_target.to_owned(),
            },
            "ban_clone_ips" => AdminAccountMutation::BanCloneIps { threshold },
            _ => return send_json_error(stream, 400, "Unknown account operation"),
        };
        let config = nro_server::AppConfig::from_env().map_err(io::Error::other)?;
        let repository = MongoDbRepository::connect(MongoDbConfig {
            connection_uri: config.mongodb_uri,
            database_name: config.mongodb_database,
            use_change_journal: false,
        })
        .map_err(io::Error::other)?;
        let result = repository
            .admin_mutate_account(
                (!username.is_empty()).then_some(username.as_str()),
                &mutation,
            )
            .map_err(io::Error::other)?;
        return send_json(
            stream,
            200,
            &format!(r#"{{"success":true,"affected":{}}}"#, result.affected),
        );
    }
    let mut affected = 0usize;
    for line in &mut lines {
        let current_username =
            json_string_value(&top_level_value(line, "username").unwrap_or_default());
        let matches_username =
            !username.is_empty() && current_username.to_ascii_lowercase() == username;
        let founder = json_flag_value(line, "isFounder") || json_flag_value(line, "is_founder");
        let mut changed = false;
        match operation {
            "ban" if matches_username && !founder => {
                changed = replace_account_field(line, "ban", "1");
            }
            "unban" if matches_username => changed = replace_account_field(line, "ban", "0"),
            "activate" if matches_username => changed = replace_account_field(line, "active", "1"),
            "deactivate" if matches_username => {
                changed = replace_account_field(line, "active", "0");
            }
            "balance" if matches_username && amount != 0 => {
                let cash = json_number_value(line, "cash")
                    .max(0)
                    .saturating_add(amount)
                    .max(0);
                changed = replace_account_field(line, "cash", &cash.to_string());
                if amount > 0 {
                    let danap = json_number_value(line, "danap")
                        .max(0)
                        .saturating_add(amount)
                        .max(0);
                    changed |= replace_account_field(line, "danap", &danap.to_string());
                }
            }
            "ban_ip"
                if !founder
                    && json_string_value(
                        &top_level_value(line, "ip_address").unwrap_or_default(),
                    ) == ip_target =>
            {
                changed = replace_account_field(line, "ban", "1");
            }
            "ban_clone_ips" if !founder => {
                let ip =
                    json_string_value(&top_level_value(line, "ip_address").unwrap_or_default());
                changed = clone_ips
                    .as_ref()
                    .and_then(|counts| counts.get(&ip))
                    .is_some_and(|count| *count > threshold)
                    && replace_account_field(line, "ban", "1");
            }
            _ => {}
        }
        if changed {
            affected += 1;
        }
    }
    if affected == 0 {
        return send_json_error(
            stream,
            404,
            "Không có tài khoản phù hợp hoặc dữ liệu đã ở trạng thái đó",
        );
    }
    let backup = write_collection_file(&accounts_path, &lines, "account-action")?;
    let body = format!(
        r#"{{"success":true,"affected":{},"backup":"{}"}}"#,
        affected,
        json_escape(&backup)
    );
    send_json(stream, 200, &body)
}

fn replace_account_field(line: &mut String, field: &str, replacement: &str) -> bool {
    let Ok(entries) = top_level_entries(line) else {
        return false;
    };
    let Some((_, range)) = entries.into_iter().find(|(key, _)| key == field) else {
        return false;
    };
    if line.get(range.clone()) == Some(replacement) {
        return false;
    }
    line.replace_range(range, replacement);
    true
}

fn send_runtime_status(stream: &mut TcpStream, runtime_dir: &Path) -> io::Result<()> {
    let path = runtime_dir.join("status.json");
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return send_json_error(stream, 503, "Game server chưa có trạng thái runtime");
        }
        Err(error) => return Err(error),
    };
    if metadata.len() > u64::try_from(MAX_RUNTIME_STATUS_BYTES).unwrap_or(u64::MAX) {
        return send_json_error(stream, 500, "File trạng thái runtime vượt giới hạn");
    }
    match fs::read_to_string(path) {
        Ok(body) => send_json(stream, 200, &body),
        Err(error) => send_json_error(
            stream,
            500,
            &format!("Không thể đọc trạng thái runtime: {error}"),
        ),
    }
}

fn send_prometheus_metrics(stream: &mut TcpStream, runtime_dir: &Path) -> io::Result<()> {
    let path = runtime_dir.join("status.json");
    let raw = match fs::read_to_string(&path) {
        Ok(body) if body.len() <= MAX_RUNTIME_STATUS_BYTES => body,
        Ok(_) => {
            return send_response(
                stream,
                500,
                "text/plain; charset=utf-8",
                b"# runtime status exceeds limit\n",
                &[],
            );
        }
        Err(_) => {
            return send_response(
                stream,
                503,
                "text/plain; version=0.0.4; charset=utf-8",
                b"# HELP nro_server_online Whether game server runtime status is online\n# TYPE nro_server_online gauge\nnro_server_online 0\n",
                &[],
            );
        }
    };
    let online = i64::from(json_flag_value(&raw, "online"));
    let maintenance = i64::from(json_flag_value(&raw, "maintenance"));
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "# HELP nro_server_online Game server runtime online state (1=online, 0=offline)");
    let _ = writeln!(out, "# TYPE nro_server_online gauge");
    let _ = writeln!(out, "nro_server_online {online}");
    let _ = writeln!(out, "# TYPE nro_maintenance_active gauge");
    let _ = writeln!(out, "nro_maintenance_active {maintenance}");
    for (prom_name, kind, field) in [
        ("nro_uptime_seconds", "counter", "uptime_seconds"),
        ("nro_online_players", "gauge", "online_players"),
        ("nro_connected_sessions", "gauge", "connected_sessions"),
        ("nro_world_ticks_total", "counter", "world_ticks"),
        ("nro_world_overruns_total", "counter", "world_overruns"),
        ("nro_world_commands_total", "counter", "world_commands"),
        ("nro_world_queue_depth", "gauge", "world_queue_depth"),
        ("nro_world_max_tick_microseconds", "gauge", "world_max_tick_us"),
        ("nro_world_tick_p95_microseconds", "gauge", "world_tick_p95_us"),
        ("nro_world_tick_p99_microseconds", "gauge", "world_tick_p99_us"),
        ("nro_world_queue_p99_microseconds", "gauge", "world_queue_p99_us"),
        ("nro_world_command_p99_microseconds", "gauge", "world_command_p99_us"),
        ("nro_autosave_runs_total", "counter", "autosave_runs"),
        ("nro_autosave_saved_total", "counter", "autosave_saved"),
        ("nro_autosave_failed_total", "counter", "autosave_failed"),
        ("nro_autosave_max_run_milliseconds", "gauge", "autosave_max_run_ms"),
        ("nro_pending_dirty_players", "gauge", "pending_dirty_players"),
        ("nro_net_flood_disconnects_total", "counter", "net_flood_disconnects"),
        ("nro_net_rate_limit_rejects_total", "counter", "net_rate_limit_rejects"),
        ("nro_net_banned_rejects_total", "counter", "net_banned_rejects"),
        ("nro_net_slow_clients_closed_total", "counter", "net_slow_clients_closed"),
        ("nro_net_coalesced_batches_total", "counter", "net_coalesced_batches"),
        ("nro_net_outbound_queue_full_total", "counter", "net_outbound_queue_full"),
        ("nro_anticheat_alerts_total", "counter", "anticheat_alerts"),
        ("nro_anticheat_kicks_total", "counter", "anticheat_kicks"),
        ("nro_anticheat_dropped_moves_total", "counter", "anticheat_dropped_moves"),
        ("nro_anticheat_dropped_attacks_total", "counter", "anticheat_dropped_attacks"),
    ] {
        let val = json_number_value(&raw, field);
        let _ = writeln!(out, "# TYPE {prom_name} {kind}");
        let _ = writeln!(out, "{prom_name} {val}");
    }
    send_response(
        stream,
        200,
        "text/plain; version=0.0.4; charset=utf-8",
        out.as_bytes(),
        &[("Cache-Control", "no-store")],
    )
}

fn send_icon_asset(
    stream: &mut TcpStream,
    data_dir: &Path,
    request_path: &str,
    prefix: &str,
) -> io::Result<()> {
    let Some(file_name) = request_path
        .strip_prefix(prefix)
        .and_then(|value| value.strip_suffix(".png"))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
    else {
        return send_response(stream, 404, "text/plain; charset=utf-8", b"Not found", &[]);
    };
    let Ok(icon_id) = file_name.parse::<u32>() else {
        return send_response(stream, 404, "text/plain; charset=utf-8", b"Not found", &[]);
    };
    let data_root = if data_dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("mongodb"))
    {
        data_dir.parent().unwrap_or(data_dir)
    } else {
        data_dir
    };
    let file_name = format!("{icon_id}.png");
    let hd_icon_path = data_root.join("icon").join("x4").join(&file_name);
    let icon_path = if hd_icon_path.is_file() {
        hd_icon_path
    } else {
        data_root.join("icon").join("x1").join(&file_name)
    };
    match fs::read(icon_path) {
        Ok(bytes) => send_response(
            stream,
            200,
            "image/png",
            &bytes,
            &[("Cache-Control", "public, max-age=604800, immutable")],
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => send_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Not found",
            &[("Cache-Control", "public, max-age=60")],
        ),
        Err(error) => send_json_error(stream, 500, &format!("Không thể đọc icon: {error}")),
    }
}

fn perform_mutation(
    stream: &mut TcpStream,
    state: &AppState,
    allow_while_runtime_online: bool,
    mutation: impl FnOnce(&mut TcpStream) -> io::Result<()>,
) -> io::Result<()> {
    let Ok(_guard) = state.write_lock.lock() else {
        return send_json_error(stream, 503, "Khóa ghi admin không khả dụng");
    };
    let _server_lock = if allow_while_runtime_online {
        None
    } else {
        match acquire_file_lock(
            &state.runtime_dir.join(SERVER_PROCESS_LOCK),
            "game server đang chạy",
        ) {
            Ok(lock) => Some(lock),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                return send_json_error(
                    stream,
                    409,
                    "Game server đang chạy; hãy tắt server trước khi sửa dữ liệu",
                );
            }
            Err(error) => {
                return send_json_error(
                    stream,
                    503,
                    &format!("Không thể khóa trạng thái game server: {error}"),
                );
            }
        }
    };
    let _mutation_lock = match acquire_file_lock(
        &state.data_dir.join(ADMIN_MUTATION_LOCK),
        "game server đang bắt đầu hoặc một mutation khác đang chạy",
    ) {
        Ok(lock) => lock,
        Err(error) => {
            if !allow_while_runtime_online
                && mutation_blocked_by_runtime(stream, &state.runtime_dir)?
            {
                return Ok(());
            }
            return send_json_error(
                stream,
                503,
                &format!("Không thể khóa dữ liệu để sửa: {error}"),
            );
        }
    };
    if !allow_while_runtime_online && mutation_blocked_by_runtime(stream, &state.runtime_dir)? {
        return Ok(());
    }
    mutation(stream)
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
        "request line quá dài",
    )?;
    if request_line.is_empty() {
        return Err(request_error(400, "thiếu request line"));
    }
    let request_line = line_without_ending(&request_line);
    let request_line = std::str::from_utf8(request_line)
        .map_err(|_| request_error(400, "request line phải là UTF-8"))?;
    let mut parts = request_line.split_ascii_whitespace();
    let method = parts
        .next()
        .filter(|method| !method.is_empty() && method.bytes().all(is_http_token_byte))
        .ok_or_else(|| request_error(400, "HTTP method không hợp lệ"))?;
    let target = parts
        .next()
        .filter(|target| target.starts_with('/'))
        .ok_or_else(|| request_error(400, "request target không hợp lệ"))?;
    let version = parts
        .next()
        .ok_or_else(|| request_error(400, "thiếu HTTP version"))?;
    if parts.next().is_some() || !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        return Err(request_error(400, "request line không hợp lệ"));
    }

    let mut content_length = None;
    let mut authorization = None;
    let mut header_count = 0usize;
    let mut header_bytes = 0usize;
    loop {
        let line = read_bounded_line(
            stream,
            MAX_REQUEST_HEADER_LINE_BYTES,
            deadline,
            431,
            "header line quá dài",
        )?;
        if line.is_empty() {
            return Err(request_error(400, "headers bị kết thúc đột ngột"));
        }
        header_bytes = header_bytes
            .checked_add(line.len())
            .filter(|bytes| *bytes <= MAX_REQUEST_HEADER_BYTES)
            .ok_or_else(|| request_error(431, "tổng kích thước headers quá lớn"))?;
        let line = line_without_ending(&line);
        if line.is_empty() {
            break;
        }
        header_count += 1;
        if header_count > MAX_REQUEST_HEADERS {
            return Err(request_error(431, "quá nhiều headers"));
        }
        if line.first().is_some_and(u8::is_ascii_whitespace) {
            return Err(request_error(400, "folded header không được hỗ trợ"));
        }
        let line =
            std::str::from_utf8(line).map_err(|_| request_error(400, "header phải là UTF-8"))?;
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| request_error(400, "header thiếu dấu ':'"))?;
        if name.is_empty() || !name.bytes().all(is_http_token_byte) {
            return Err(request_error(400, "tên header không hợp lệ"));
        }
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some()
                || value.is_empty()
                || !value.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(request_error(400, "Content-Length không hợp lệ"));
            }
            content_length = Some(
                value
                    .parse()
                    .map_err(|_| request_error(400, "Content-Length không hợp lệ"))?,
            );
        } else if name.eq_ignore_ascii_case("authorization") {
            if authorization.replace(value.to_owned()).is_some() {
                return Err(request_error(400, "Authorization bị lặp"));
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(request_error(400, "Transfer-Encoding không được hỗ trợ"));
        }
    }

    Ok(RequestHead {
        method: method.to_ascii_uppercase(),
        target: target.to_owned(),
        authorization,
        content_length: content_length.unwrap_or(0),
    })
}

fn read_request_body(
    stream: &mut TcpStream,
    content_length: usize,
    deadline: Instant,
) -> Result<String, RequestReadError> {
    if content_length > MAX_REQUEST_BODY {
        return Err(request_error(413, "dữ liệu vượt quá 4 MB"));
    }
    let mut body = Vec::new();
    body.try_reserve_exact(content_length)
        .map_err(|_| request_error(413, "không thể cấp phát request body"))?;
    body.resize(content_length, 0);
    let mut bytes_read = 0usize;
    while bytes_read < body.len() {
        match read_socket(stream, &mut body[bytes_read..], deadline) {
            Ok(0) => return Err(request_error(400, "request body bị thiếu dữ liệu")),
            Ok(read) => bytes_read += read,
            Err(error) => return Err(error),
        }
    }
    String::from_utf8(body).map_err(|_| request_error(400, "body phải là UTF-8"))
}

fn read_bounded_line(
    stream: &mut TcpStream,
    maximum: usize,
    deadline: Instant,
    too_large_status: u16,
    too_large_message: &str,
) -> Result<Vec<u8>, RequestReadError> {
    let mut line = Vec::with_capacity(maximum.min(256));
    let mut peek_buffer = [0u8; 1024];
    loop {
        if line.len() >= maximum {
            return Err(request_error(too_large_status, too_large_message));
        }
        let remaining = maximum - line.len();
        let peek_capacity = remaining.min(peek_buffer.len());
        let peeked = peek_socket(stream, &mut peek_buffer[..peek_capacity], deadline)?;
        if peeked == 0 {
            return Err(request_error(400, "dòng HTTP bị thiếu ký tự xuống dòng"));
        }
        let length = peek_buffer[..peeked]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(peeked, |position| position + 1);
        let complete = peek_buffer[length - 1] == b'\n';
        let start = line.len();
        line.resize(start + length, 0);
        let mut consumed = 0usize;
        while consumed < length {
            match read_socket(stream, &mut line[start + consumed..], deadline)? {
                0 => {
                    return Err(request_error(400, "dòng HTTP bị thiếu ký tự xuống dòng"));
                }
                read => consumed += read,
            }
        }
        if complete {
            return Ok(line);
        }
    }
}

fn recover_admin_replacement_on_startup(data_dir: &Path, runtime_dir: &Path) -> io::Result<()> {
    let transaction_exists = data_dir.join(REPLACEMENT_PREPARED_MARKER).try_exists()?
        || data_dir.join(REPLACEMENT_COMMITTED_MARKER).try_exists()?;
    if !transaction_exists {
        return recover_admin_replacement(data_dir);
    }
    let _server_lock = acquire_file_lock(
        &runtime_dir.join(SERVER_PROCESS_LOCK),
        "game server is online; admin replacement recovery is unsafe",
    )?;
    let _mutation_lock = acquire_file_lock(
        &data_dir.join(ADMIN_MUTATION_LOCK),
        "game server đang bắt đầu hoặc một mutation khác đang chạy",
    )?;
    if runtime_is_online(runtime_dir)? {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "cannot recover an admin replacement while the game server is online",
        ));
    }
    recover_admin_replacement(data_dir)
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
        .ok_or_else(|| request_error(408, "đã quá thời hạn đọc request 10 giây"))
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

fn map_request_io_error(error: &io::Error) -> RequestReadError {
    if matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) {
        request_error(408, "đã quá thời hạn đọc request 10 giây")
    } else {
        request_error(400, &format!("không thể đọc request: {error}"))
    }
}

fn request_error(status: u16, message: &str) -> RequestReadError {
    RequestReadError {
        status,
        message: message.to_owned(),
    }
}

fn authorized(header: Option<&str>, expected_token: &str) -> bool {
    let Some(token) = header.and_then(|header| header.strip_prefix("Bearer ")) else {
        return false;
    };
    constant_time_eq(token.as_bytes(), expected_token.as_bytes())
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut difference = left.len() ^ right.len();
    let maximum = left.len().max(right.len());
    for index in 0..maximum {
        let left_byte = left.get(index).copied().unwrap_or_default();
        let right_byte = right.get(index).copied().unwrap_or_default();
        difference |= usize::from(left_byte ^ right_byte);
    }
    difference == 0
}

fn send_status(stream: &mut TcpStream, state: &AppState) -> io::Result<()> {
    let body = format!(
        r#"{{"success":true,"service":"NRO Data Studio","version":"0.1.0","uptime_seconds":{},"data_dir":"{}","local_only":{},"automatic_backups":true,"max_document_bytes":{}}}"#,
        state.started_at.elapsed().as_secs(),
        json_escape(&state.data_dir.to_string_lossy()),
        true,
        MAX_REQUEST_BODY
    );
    send_json(stream, 200, &body)
}

fn send_bosses(stream: &mut TcpStream, runtime_dir: &Path) -> io::Result<()> {
    let path = runtime_dir.join("bosses.json");
    let body = match fs::read_to_string(&path) {
        Ok(body) => body,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            r#"{"success":true,"online":false,"updated_at_ms":0,"registered_bosses":0,"bosses":[]}"#
                .to_owned()
        }
        Err(error) => {
            return send_json_error(
                stream,
                500,
                &format!("Không thể đọc trạng thái boss: {error}"),
            );
        }
    };
    if let Err(error) = validate_json_object(&body) {
        return send_json_error(
            stream,
            503,
            &format!("Snapshot boss chưa sẵn sàng: {error}"),
        );
    }
    send_json(stream, 200, &body)
}

fn mutation_blocked_by_runtime(stream: &mut TcpStream, runtime_dir: &Path) -> io::Result<bool> {
    match runtime_is_online(runtime_dir) {
        Ok(true) => {
            send_json_error(
                stream,
                409,
                "Game server đang chạy; hãy tắt server trước khi sửa dữ liệu",
            )?;
            Ok(true)
        }
        Ok(false) => Ok(false),
        Err(error) => {
            send_json_error(
                stream,
                503,
                &format!("Không thể xác minh trạng thái game server: {error}"),
            )?;
            Ok(true)
        }
    }
}

fn runtime_is_online(runtime_dir: &Path) -> io::Result<bool> {
    let now = SystemTime::now();
    let now_ms = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    if server_online_marker_is_fresh(&runtime_dir.join("server.online"), now, now_ms)? {
        return Ok(true);
    }
    bosses_heartbeat_is_fresh(&runtime_dir.join("bosses.json"), now, now_ms)
}

fn server_online_marker_is_fresh(path: &Path, now: SystemTime, now_ms: u128) -> io::Result<bool> {
    let Some(body) = read_fresh_runtime_file(path, now, MAX_SERVER_MARKER_BYTES)? else {
        return Ok(false);
    };
    let entries = top_level_entries(&body).map_err(invalid_heartbeat)?;
    if entries.len() != 3 {
        return Err(invalid_heartbeat(
            "server.online phải có đúng online, pid và updated_at_ms".to_owned(),
        ));
    }
    let online = unique_heartbeat_field(&body, &entries, "online")?;
    let pid = unique_heartbeat_field(&body, &entries, "pid")?;
    let updated_at_ms = unique_heartbeat_field(&body, &entries, "updated_at_ms")?;
    if online != "true" || pid.parse::<u32>().is_err() {
        return Err(invalid_heartbeat(
            "server.online có online hoặc pid không hợp lệ".to_owned(),
        ));
    }
    let updated_at_ms = updated_at_ms
        .parse::<u128>()
        .map_err(|_| invalid_heartbeat("server.online có updated_at_ms không hợp lệ".to_owned()))?;
    Ok(timestamp_is_fresh(updated_at_ms, now_ms))
}

fn bosses_heartbeat_is_fresh(path: &Path, now: SystemTime, now_ms: u128) -> io::Result<bool> {
    let Some(body) = read_fresh_runtime_file(path, now, MAX_BOSS_HEARTBEAT_BYTES)? else {
        return Ok(false);
    };
    let entries = top_level_entries(&body).map_err(invalid_heartbeat)?;
    let online = unique_heartbeat_field(&body, &entries, "online")?;
    let updated_at_ms = unique_heartbeat_field(&body, &entries, "updated_at_ms")?;
    let online = match online {
        "true" => true,
        "false" => false,
        _ => {
            return Err(invalid_heartbeat(
                "bosses.json có online không hợp lệ".to_owned(),
            ));
        }
    };
    let updated_at_ms = updated_at_ms
        .parse::<u128>()
        .map_err(|_| invalid_heartbeat("bosses.json có updated_at_ms không hợp lệ".to_owned()))?;
    Ok(online && timestamp_is_fresh(updated_at_ms, now_ms))
}

fn read_fresh_runtime_file(
    path: &Path,
    now: SystemTime,
    maximum_bytes: usize,
) -> io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    let modified = metadata.modified()?;
    if now.duration_since(modified).unwrap_or(Duration::ZERO) > RUNTIME_HEARTBEAT_MAX_AGE {
        return Ok(None);
    }
    if metadata.len() > maximum_bytes as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("heartbeat {} quá lớn", path.display()),
        ));
    }
    let mut body = String::new();
    file.take(maximum_bytes as u64 + 1)
        .read_to_string(&mut body)?;
    if body.len() > maximum_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("heartbeat {} quá lớn", path.display()),
        ));
    }
    Ok(Some(body))
}

fn unique_heartbeat_field<'a>(
    body: &'a str,
    entries: &[(String, std::ops::Range<usize>)],
    field: &str,
) -> io::Result<&'a str> {
    let mut values = entries
        .iter()
        .filter(|(name, _)| name == field)
        .map(|(_, range)| body[range.clone()].trim());
    let value = values
        .next()
        .ok_or_else(|| invalid_heartbeat(format!("heartbeat thiếu field bắt buộc {field}")))?;
    if values.next().is_some() {
        return Err(invalid_heartbeat(format!("heartbeat lặp field {field}")));
    }
    Ok(value)
}

fn timestamp_is_fresh(updated_at_ms: u128, now_ms: u128) -> bool {
    now_ms.saturating_sub(updated_at_ms) <= RUNTIME_HEARTBEAT_MAX_AGE.as_millis()
}

fn invalid_heartbeat(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn send_collections(stream: &mut TcpStream, base_dir: &Path) -> io::Result<()> {
    let collections = match scan_collections(base_dir) {
        Ok(collections) => collections,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể đọc dữ liệu: {error}"));
        }
    };

    let total_documents: usize = collections.iter().map(|item| item.count).sum();
    let total_invalid: usize = collections.iter().map(|item| item.invalid).sum();
    let total_bytes: u64 = collections.iter().map(|item| item.bytes).sum();
    let items = collections
        .iter()
        .map(|item| {
            format!(
                r#"{{"name":"{}","count":{},"invalid":{},"bytes":{},"modified_ms":{}}}"#,
                json_escape(&item.name),
                item.count,
                item.invalid,
                item.bytes,
                item.modified_ms
            )
        })
        .collect::<Vec<_>>()
        .join(",");

    let body = format!(
        r#"{{"success":true,"summary":{{"collections":{},"documents":{},"invalid":{},"bytes":{}}},"collections":[{}]}}"#,
        collections.len(),
        total_documents,
        total_invalid,
        total_bytes,
        items
    );
    send_json(stream, 200, &body)
}

fn scan_collections(base_dir: &Path) -> io::Result<Vec<CollectionInfo>> {
    if let Some(database) = nro_database::storage::database() {
        let mut result = Vec::new();
        for name in database.collection_names().map_err(io::Error::other)? {
            if name.starts_with('_') || !valid_collection_name(&name) {
                continue;
            }
            let lines = nro_database::storage::collection_lines(&name)?;
            result.push(CollectionInfo {
                name,
                count: lines.len(),
                invalid: lines
                    .iter()
                    .filter(|line| validate_json_object(line).is_err())
                    .count(),
                bytes: lines.iter().map(|line| line.len() as u64 + 1).sum(),
                modified_ms: 0,
            });
        }
        result.sort_by(|left, right| left.name.cmp(&right.name));
        return Ok(result);
    }
    let mut collections = Vec::new();
    for entry in fs::read_dir(base_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }

        let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if name == "nrochill_full_dump" || !valid_collection_name(name) {
            continue;
        }

        let (count, invalid) = inspect_collection_file(&path)?;
        let metadata = fs::metadata(&path)?;
        let modified_ms = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |duration| duration.as_millis());

        collections.push(CollectionInfo {
            name: name.to_string(),
            count,
            invalid,
            bytes: metadata.len(),
            modified_ms,
        });
    }

    collections.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(collections)
}

fn inspect_collection_file(path: &Path) -> io::Result<(usize, usize)> {
    let file = File::open(path)?;
    let mut count = 0usize;
    let mut invalid = 0usize;
    for line in BufReader::new(file).lines() {
        let line = line?;
        let raw = line.trim();
        if raw.is_empty() {
            continue;
        }
        count += 1;
        if validate_json_object(raw).is_err() {
            invalid += 1;
        }
    }
    Ok((count, invalid))
}

fn send_collection_data(
    stream: &mut TcpStream,
    base_dir: &Path,
    query: &HashMap<String, String>,
) -> io::Result<()> {
    let collection = query.get("collection").map_or("players", String::as_str);
    let path = match collection_path(base_dir, collection) {
        Ok(path) => path,
        Err(message) => return send_json_error(stream, 400, message),
    };
    if !collection_exists(&path)? {
        return send_json_error(stream, 404, "Collection không tồn tại");
    }

    let search = query
        .get("search")
        .map_or_else(String::new, |value| value.trim().to_lowercase());
    let page = query
        .get("page")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(25)
        .clamp(10, MAX_PAGE_SIZE);
    let health = query.get("health").map_or("all", String::as_str);
    let sort_field = query.get("sort").filter(|value| value.len() <= 128);
    let descending = query.get("order").is_some_and(|value| value == "desc");

    let CollectionPage {
        mut records,
        headers,
        total: collection_total,
        invalid: collection_invalid,
    } = match load_collection_page(&path, &search, health) {
        Ok(page) => page,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể đọc collection: {error}"));
        }
    };

    if let Some(field) = sort_field {
        records.sort_by(|left, right| compare_document_field(&left.raw, &right.raw, field));
        if descending {
            records.reverse();
        }
    }

    let total = records.len();
    let pages = total.div_ceil(limit).max(1);
    let safe_page = page.min(pages);
    let start = (safe_page - 1) * limit;
    let end = (start + limit).min(total);
    let page_records = if start < total {
        &records[start..end]
    } else {
        &[]
    };

    let mut ordered_headers = headers.into_iter().collect::<Vec<_>>();
    if let Some(position) = ordered_headers
        .iter()
        .position(|header| header == "_id" || header == "id")
    {
        let id = ordered_headers.remove(position);
        ordered_headers.insert(0, id);
    }
    let headers_json = ordered_headers
        .iter()
        .map(|header| format!("\"{}\"", json_escape(header)))
        .collect::<Vec<_>>()
        .join(",");
    let records_json = page_records
        .iter()
        .map(|record| {
            format!(
                r#"{{"line":{},"etag":"{:016x}","valid":{},"raw":"{}"}}"#,
                record.line,
                fnv1a(record.raw.as_bytes()),
                record.valid,
                json_escape(&record.raw)
            )
        })
        .collect::<Vec<_>>()
        .join(",");

    let body = format!(
        r#"{{"success":true,"collection":"{}","headers":[{}],"records":[{}],"page":{},"limit":{},"pages":{},"total":{},"collection_total":{},"collection_invalid":{}}}"#,
        json_escape(collection),
        headers_json,
        records_json,
        safe_page,
        limit,
        pages,
        total,
        collection_total,
        collection_invalid
    );
    send_json(stream, 200, &body)
}

fn load_collection_page(path: &Path, search: &str, health: &str) -> io::Result<CollectionPage> {
    let lines = read_physical_lines(path)?;
    let mut page = CollectionPage {
        records: Vec::new(),
        headers: BTreeSet::new(),
        total: 0,
        invalid: 0,
    };
    for (index, line) in lines.into_iter().enumerate() {
        let raw = line.trim();
        if raw.is_empty() {
            continue;
        }
        page.total += 1;
        let valid = validate_json_object(raw).is_ok();
        page.invalid += usize::from(!valid);
        if (health == "valid" && !valid)
            || (health == "invalid" && valid)
            || (!search.is_empty() && !raw.to_lowercase().contains(search))
        {
            continue;
        }
        if valid && let Ok(entries) = top_level_entries(raw) {
            page.headers.extend(entries.into_iter().map(|(key, _)| key));
        }
        page.records.push(DocumentRecord {
            line: index + 1,
            raw: raw.to_string(),
            valid,
        });
    }
    Ok(page)
}

fn compare_document_field(left: &str, right: &str, field: &str) -> Ordering {
    let left = top_level_value(left, field).unwrap_or_default();
    let right = top_level_value(right, field).unwrap_or_default();
    match (left.parse::<f64>(), right.parse::<f64>()) {
        (Ok(left_number), Ok(right_number)) => left_number
            .partial_cmp(&right_number)
            .unwrap_or(Ordering::Equal),
        _ => normalize_sort_value(&left).cmp(&normalize_sort_value(&right)),
    }
}

fn normalize_sort_value(value: &str) -> String {
    value.trim().trim_matches('"').to_lowercase()
}

fn create_collection(
    stream: &mut TcpStream,
    base_dir: &Path,
    query: &HashMap<String, String>,
) -> io::Result<()> {
    let Some(name) = query.get("name") else {
        return send_json_error(stream, 400, "Thiếu tên collection");
    };
    let path = match collection_path(base_dir, name) {
        Ok(path) => path,
        Err(message) => return send_json_error(stream, 400, message),
    };

    let creation = if let Some(database) = nro_database::storage::database() {
        if collection_exists(&path)? {
            Err(io::Error::from(io::ErrorKind::AlreadyExists))
        } else {
            database
                .database()
                .create_collection(name)
                .run()
                .map_err(io::Error::other)
        }
    } else {
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map(|_| ())
    };
    match creation {
        Ok(_) => send_json(
            stream,
            201,
            &format!(
                r#"{{"success":true,"message":"Đã tạo collection {}","name":"{}"}}"#,
                json_escape(name),
                json_escape(name)
            ),
        ),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            send_json_error(stream, 409, "Collection đã tồn tại")
        }
        Err(error) => send_json_error(stream, 500, &format!("Không thể tạo collection: {error}")),
    }
}

fn save_document(
    stream: &mut TcpStream,
    base_dir: &Path,
    query: &HashMap<String, String>,
    body: &str,
) -> io::Result<()> {
    let Some(collection) = query.get("collection") else {
        return send_json_error(stream, 400, "Thiếu collection");
    };
    let path = match collection_path(base_dir, collection) {
        Ok(path) => path,
        Err(message) => return send_json_error(stream, 400, message),
    };
    if !collection_exists(&path)? {
        return send_json_error(stream, 404, "Collection không tồn tại");
    }

    let document = body.trim();
    if document.is_empty() {
        return send_json_error(stream, 400, "Document đang trống");
    }
    if let Err(error) = validate_json_object(document) {
        return send_json_error(stream, 422, &error);
    }
    if collection == "giftcode"
        && let Err(error) = validate_gift_code_document(document)
    {
        return send_json_error(stream, 422, &format!("Giftcode không hợp lệ: {error}"));
    }
    let compact_document = compact_json(document);

    let mut lines = match read_physical_lines(&path) {
        Ok(lines) => lines,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể đọc collection: {error}"));
        }
    };
    let original_lines = lines.clone();
    let requested_line = query
        .get("line")
        .and_then(|value| value.parse::<usize>().ok());
    let requested_etag = query.get("etag");
    let editing = requested_line.is_some();

    if let Some(line_number) = requested_line {
        if line_number == 0 || line_number > lines.len() {
            return send_json_error(stream, 409, "Document đã thay đổi, hãy tải lại dữ liệu");
        }
        let current = lines[line_number - 1].trim();
        let current_etag = format!("{:016x}", fnv1a(current.as_bytes()));
        if requested_etag.is_none_or(|etag| etag != &current_etag) {
            return send_json_error(stream, 409, "Document đã được cập nhật ở nơi khác");
        }
        if let Some(new_id) = top_level_id(&compact_document)
            && has_duplicate_id(&lines, &new_id, Some(line_number))
        {
            return send_json_error(
                stream,
                409,
                "Giá trị _id hoặc id đã tồn tại trong collection",
            );
        }
        lines[line_number - 1] = compact_document;
    } else {
        if let Some(new_id) = top_level_id(&compact_document)
            && has_duplicate_id(&lines, &new_id, None)
        {
            return send_json_error(
                stream,
                409,
                "Giá trị _id hoặc id đã tồn tại trong collection",
            );
        }
        lines.push(compact_document);
    }

    if collection == "giftcode"
        && let Err(error) = validate_gift_code_lines(&lines)
    {
        return send_json_error(
            stream,
            422,
            &format!("Collection Giftcode không hợp lệ: {error}"),
        );
    }

    let backup = match write_collection_file_checked(
        &path,
        &lines,
        if editing { "edit" } else { "create" },
        &original_lines,
    ) {
        Ok(backup) => backup,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể lưu document: {error}"));
        }
    };

    let body = format!(
        r#"{{"success":true,"message":"{}","backup":"{}"}}"#,
        if editing {
            "Đã lưu thay đổi"
        } else {
            "Đã thêm document"
        },
        json_escape(&backup)
    );
    send_json(stream, if editing { 200 } else { 201 }, &body)
}

fn delete_document(
    stream: &mut TcpStream,
    base_dir: &Path,
    query: &HashMap<String, String>,
) -> io::Result<()> {
    let Some(collection) = query.get("collection") else {
        return send_json_error(stream, 400, "Thiếu collection");
    };
    let Some(line_number) = query
        .get("line")
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return send_json_error(stream, 400, "Thiếu vị trí document");
    };
    let Some(requested_etag) = query.get("etag") else {
        return send_json_error(stream, 400, "Thiếu phiên bản document");
    };
    let path = match collection_path(base_dir, collection) {
        Ok(path) => path,
        Err(message) => return send_json_error(stream, 400, message),
    };

    let mut lines = match read_physical_lines(&path) {
        Ok(lines) => lines,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return send_json_error(stream, 404, "Collection không tồn tại");
        }
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể đọc collection: {error}"));
        }
    };
    if line_number == 0 || line_number > lines.len() {
        return send_json_error(stream, 409, "Document đã thay đổi, hãy tải lại dữ liệu");
    }
    let current = lines[line_number - 1].trim();
    let current_etag = format!("{:016x}", fnv1a(current.as_bytes()));
    if requested_etag != &current_etag {
        return send_json_error(stream, 409, "Document đã được cập nhật ở nơi khác");
    }

    let original_lines = lines.clone();
    lines.remove(line_number - 1);
    if collection == "giftcode"
        && let Err(error) = validate_gift_code_lines(&lines)
    {
        return send_json_error(
            stream,
            422,
            &format!("Collection Giftcode không hợp lệ: {error}"),
        );
    }
    let backup = match write_collection_file_checked(&path, &lines, "delete", &original_lines) {
        Ok(backup) => backup,
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể xóa document: {error}"));
        }
    };
    send_json(
        stream,
        200,
        &format!(
            r#"{{"success":true,"message":"Đã xóa document","backup":"{}"}}"#,
            json_escape(&backup)
        ),
    )
}

fn export_collection(
    stream: &mut TcpStream,
    base_dir: &Path,
    query: &HashMap<String, String>,
) -> io::Result<()> {
    let Some(collection) = query.get("collection") else {
        return send_json_error(stream, 400, "Thiếu collection");
    };
    let path = match collection_path(base_dir, collection) {
        Ok(path) => path,
        Err(message) => return send_json_error(stream, 400, message),
    };
    let bytes = match read_physical_lines(&path).map(|lines| (lines.join("\n") + "\n").into_bytes())
    {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return send_json_error(stream, 404, "Collection không tồn tại");
        }
        Err(error) => {
            return send_json_error(stream, 500, &format!("Không thể xuất dữ liệu: {error}"));
        }
    };
    let disposition = format!("attachment; filename=\"{collection}.ndjson\"");
    send_response(
        stream,
        200,
        "application/x-ndjson; charset=utf-8",
        &bytes,
        &[("Content-Disposition", disposition.as_str())],
    )
}

fn collection_path<'a>(base_dir: &Path, name: &'a str) -> Result<PathBuf, &'a str> {
    if !valid_collection_name(name) {
        return Err("Tên collection chỉ được dùng chữ, số, dấu gạch ngang và gạch dưới");
    }
    Ok(base_dir.join(format!("{name}.json")))
}

fn valid_collection_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('_')
        && !name.starts_with("system.")
        && name.len() <= 80
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn collection_exists(path: &Path) -> io::Result<bool> {
    if nro_database::storage::enabled() {
        nro_database::storage::exists(path)
    } else {
        path.try_exists()
    }
}
fn read_physical_lines(path: &Path) -> io::Result<Vec<String>> {
    if nro_database::storage::enabled() {
        if path
            .file_name()
            .is_some_and(|name| name == "players.journal")
        {
            return Ok(Vec::new());
        }
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::other("Invalid collection path"))?;
        if !collection_exists(path)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        return nro_database::storage::collection_lines(name);
    }
    BufReader::new(File::open(path)?).lines().collect()
}

fn validate_gift_code_lines(lines: &[String]) -> Result<(), String> {
    let mut content = String::new();
    for line in lines {
        let line = line.trim();
        if !line.is_empty() {
            content.push_str(line);
            content.push('\n');
        }
    }
    validate_gift_code_collection(&content).map_err(|error| error.to_string())
}

fn has_duplicate_id(lines: &[String], target_id: &str, excluded_line: Option<usize>) -> bool {
    let target_id = compact_json(target_id);
    lines.iter().enumerate().any(|(index, line)| {
        if excluded_line == Some(index + 1) {
            return false;
        }
        top_level_id(line.trim()).is_some_and(|value| compact_json(&value) == target_id)
    })
}

fn write_collection_file_checked(
    path: &Path,
    lines: &[String],
    action: &str,
    expected: &[String],
) -> io::Result<String> {
    if nro_database::storage::enabled() {
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::other("Invalid collection path"))?;
        return nro_database::storage::replace_collection_checked(
            name,
            lines,
            Some(expected),
            Some(action),
        )
        .map(|id| id.unwrap());
    }
    write_collection_file(path, lines, action)
}
fn write_collection_file(path: &Path, lines: &[String], action: &str) -> io::Result<String> {
    if nro_database::storage::enabled() {
        let expected = read_physical_lines(path)?;
        return write_collection_file_checked(path, lines, action, &expected);
    }
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "collection path không hợp lệ")
    })?;
    recover_admin_replacement(parent)?;

    let collection = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| valid_collection_name(name))
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "collection path không hợp lệ")
        })?;
    let nonce = format!(
        "{}-{}-{}",
        std::process::id(),
        unix_nanos(),
        NEXT_REPLACEMENT_ID.fetch_add(1, AtomicOrdering::Relaxed)
    );
    let backup_dir = parent.join(".admin-backups");
    fs::create_dir_all(&backup_dir)?;
    sync_directory(parent)?;

    let timestamp = unix_millis();
    let action = action
        .bytes()
        .filter(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        .map(char::from)
        .collect::<String>();
    let action = if action.is_empty() { "update" } else { &action };
    let backup_name = format!("{collection}-{timestamp}-{nonce}-{action}.json");
    let backup_path = backup_dir.join(&backup_name);
    durable_copy_new(path, &backup_path)?;
    sync_directory(&backup_dir)?;

    let mut output = String::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        output.push_str(line.trim());
        output.push('\n');
    }

    let record = ReplacementRecord {
        collection: collection.to_owned(),
        nonce,
        backup_name: backup_name.clone(),
    };
    let paths = replacement_paths(parent, &record);
    write_new_file_durable(&paths.temporary, output.as_bytes())?;

    if let Err(error) = install_prepared_marker(parent, &record) {
        let error = error_with_rollback(parent, error);
        return Err(error);
    }

    let installation = (|| -> io::Result<()> {
        create_durable_next_copy(&paths.temporary, &paths.next_copy)?;
        sync_directory(parent)?;
        durable_replace(&paths.temporary, path)?;
        sync_directory(parent)
    })();
    if let Err(error) = installation {
        return Err(error_with_rollback(parent, error));
    }

    let prepared_marker = parent.join(REPLACEMENT_PREPARED_MARKER);
    let committed_marker = parent.join(REPLACEMENT_COMMITTED_MARKER);
    if let Err(error) = durable_rename(&prepared_marker, &committed_marker) {
        return Err(error_with_rollback(parent, error));
    }

    if let Err(error) = sync_directory(parent) {
        return Err(io::Error::new(
            error.kind(),
            format!(
                "admin replacement is committed but its durability check failed; do not retry blindly: {error}"
            ),
        ));
    }
    if let Err(error) = recover_admin_replacement(parent) {
        eprintln!(
            "admin replacement committed but cleanup failed; startup recovery will retry: {error}"
        );
    }
    Ok(backup_name)
}

fn recover_admin_replacement(parent: &Path) -> io::Result<()> {
    if nro_database::storage::enabled() {
        return Ok(());
    }
    let prepared_marker = parent.join(REPLACEMENT_PREPARED_MARKER);
    let committed_marker = parent.join(REPLACEMENT_COMMITTED_MARKER);
    let staging_marker = parent.join(REPLACEMENT_STAGING_MARKER);
    let prepared_exists = prepared_marker.try_exists()?;
    let committed_exists = committed_marker.try_exists()?;
    if prepared_exists && committed_exists {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "both prepared and committed admin replacement markers exist",
        ));
    }
    let (marker, committed) = if prepared_exists {
        (&prepared_marker, false)
    } else if committed_exists {
        (&committed_marker, true)
    } else {
        remove_file_if_exists(&staging_marker)?;
        return Ok(());
    };

    let record = read_replacement_marker(marker)?;
    let paths = replacement_paths(parent, &record);
    if committed {
        recover_committed_replacement(parent, marker, &paths)
    } else {
        recover_prepared_replacement(parent, marker, &paths)
    }
}

fn recover_prepared_replacement(
    parent: &Path,
    marker: &Path,
    paths: &ReplacementPaths,
) -> io::Result<()> {
    if paths.previous.try_exists()? {
        durable_replace(&paths.previous, &paths.destination)?;
        sync_directory(parent)?;
    } else {
        if !paths.backup.try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "cannot rollback admin replacement: backup {} is missing",
                    paths.backup.display()
                ),
            ));
        }
        remove_file_if_exists(&paths.recovery)?;
        durable_copy_new(&paths.backup, &paths.recovery)?;
        durable_replace(&paths.recovery, &paths.destination)?;
        sync_directory(parent)?;
    }

    remove_file_if_exists(&paths.temporary)?;
    remove_file_if_exists(&paths.next_copy)?;
    remove_file_if_exists(&paths.recovery)?;
    remove_file_if_exists(&parent.join(REPLACEMENT_STAGING_MARKER))?;
    sync_directory(parent)?;
    remove_file_if_exists(marker)?;
    sync_directory(parent)
}

fn recover_committed_replacement(
    parent: &Path,
    marker: &Path,
    paths: &ReplacementPaths,
) -> io::Result<()> {
    if !paths.destination.try_exists()? {
        if paths.next_copy.try_exists()? {
            durable_rename(&paths.next_copy, &paths.destination)?;
            sync_directory(parent)?;
        } else if paths.temporary.try_exists()? {
            durable_rename(&paths.temporary, &paths.destination)?;
            sync_directory(parent)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "committed admin replacement is missing both destination and durable new copy",
            ));
        }
    }

    remove_file_if_exists(&paths.previous)?;
    remove_file_if_exists(&paths.temporary)?;
    remove_file_if_exists(&paths.next_copy)?;
    remove_file_if_exists(&paths.recovery)?;
    remove_file_if_exists(&parent.join(REPLACEMENT_STAGING_MARKER))?;
    sync_directory(parent)?;
    remove_file_if_exists(marker)?;
    sync_directory(parent)
}

fn install_prepared_marker(parent: &Path, record: &ReplacementRecord) -> io::Result<()> {
    let staging = parent.join(REPLACEMENT_STAGING_MARKER);
    let prepared = parent.join(REPLACEMENT_PREPARED_MARKER);
    let committed = parent.join(REPLACEMENT_COMMITTED_MARKER);
    if prepared.try_exists()? || committed.try_exists()? || staging.try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "an admin replacement transaction is already active",
        ));
    }
    write_new_file_durable(&staging, replacement_marker_text(record).as_bytes())?;
    durable_rename(&staging, &prepared)?;
    sync_directory(parent)
}

fn replacement_marker_text(record: &ReplacementRecord) -> String {
    format!(
        "version=1\ncollection={}\nnonce={}\nbackup={}\n",
        record.collection, record.nonce, record.backup_name
    )
}

fn read_replacement_marker(path: &Path) -> io::Result<ReplacementRecord> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() > MAX_REPLACEMENT_MARKER_BYTES as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin replacement marker is too large",
        ));
    }
    let mut marker = String::new();
    file.take(MAX_REPLACEMENT_MARKER_BYTES as u64 + 1)
        .read_to_string(&mut marker)?;
    if marker.len() > MAX_REPLACEMENT_MARKER_BYTES || !marker.ends_with('\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin replacement marker is malformed",
        ));
    }
    let lines = marker[..marker.len() - 1].split('\n').collect::<Vec<_>>();
    if lines.len() != 4 || lines[0] != "version=1" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin replacement marker has an unsupported format",
        ));
    }
    let collection = lines[1]
        .strip_prefix("collection=")
        .filter(|value| valid_collection_name(value))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin replacement marker has an invalid collection",
            )
        })?;
    let nonce = lines[2]
        .strip_prefix("nonce=")
        .filter(|value| valid_replacement_nonce(value))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin replacement marker has an invalid nonce",
            )
        })?;
    let backup_name = lines[3]
        .strip_prefix("backup=")
        .filter(|value| valid_backup_name(value, collection))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin replacement marker has an invalid backup name",
            )
        })?;
    Ok(ReplacementRecord {
        collection: collection.to_owned(),
        nonce: nonce.to_owned(),
        backup_name: backup_name.to_owned(),
    })
}

fn valid_replacement_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 128
        && nonce
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-')
}

fn valid_backup_name(name: &str, collection: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.starts_with(&format!("{collection}-"))
        && Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn replacement_paths(parent: &Path, record: &ReplacementRecord) -> ReplacementPaths {
    let prefix = format!(".{}-{}", record.collection, record.nonce);
    ReplacementPaths {
        destination: parent.join(format!("{}.json", record.collection)),
        temporary: parent.join(format!("{prefix}.tmp")),
        previous: parent.join(format!("{prefix}.previous")),
        next_copy: parent.join(format!("{prefix}.next")),
        recovery: parent.join(format!("{prefix}.recovery")),
        backup: parent.join(".admin-backups").join(&record.backup_name),
    }
}

fn create_durable_next_copy(source: &Path, destination: &Path) -> io::Result<()> {
    match fs::hard_link(source, destination) {
        Ok(()) => {
            sync_file(source)?;
            Ok(())
        }
        Err(_) => durable_copy_new(source, destination),
    }
}

fn durable_copy_new(source: &Path, destination: &Path) -> io::Result<()> {
    let mut source = File::open(source)?;
    let mut destination_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let result =
        io::copy(&mut source, &mut destination_file).and_then(|_| destination_file.sync_all());
    drop(destination_file);
    if let Err(error) = result {
        return match fs::remove_file(destination) {
            Ok(()) => Err(error),
            Err(cleanup) if cleanup.kind() == io::ErrorKind::NotFound => Err(error),
            Err(cleanup) => Err(combine_transaction_errors(&error, &cleanup)),
        };
    }
    Ok(())
}

fn write_new_file_durable(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let result = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = result {
        return match fs::remove_file(path) {
            Ok(()) => Err(error),
            Err(cleanup) if cleanup.kind() == io::ErrorKind::NotFound => Err(error),
            Err(cleanup) => Err(combine_transaction_errors(&error, &cleanup)),
        };
    }
    Ok(())
}

fn error_with_rollback(parent: &Path, error: io::Error) -> io::Error {
    match recover_admin_replacement(parent) {
        Ok(()) => error,
        Err(rollback) => combine_transaction_errors(&error, &rollback),
    }
}

fn combine_transaction_errors(primary: &io::Error, rollback: &io::Error) -> io::Error {
    io::Error::new(
        primary.kind(),
        format!("{primary}; rollback failed: {rollback}"),
    )
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn durable_rename(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)?;
    sync_file(destination)
}

fn durable_replace(source: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        durable_replace_windows(source, destination)
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(source, destination)?;
        sync_file(destination)
    }
}

#[cfg(target_os = "windows")]
fn durable_replace_windows(source: &Path, destination: &Path) -> io::Result<()> {
    clear_readonly_file(destination)?;
    let mut last_error = None;
    for attempt in 0..8 {
        match remove_file_if_exists(destination) {
            Ok(()) => match fs::rename(source, destination) {
                Ok(()) => return sync_file(destination),
                Err(error) => last_error = Some(error),
            },
            Err(delete_error) if delete_error.kind() == io::ErrorKind::PermissionDenied => {
                match overwrite_file(source, destination) {
                    Ok(()) => return Ok(()),
                    Err(overwrite_error) => {
                        last_error = Some(io::Error::new(
                            overwrite_error.kind(),
                            format!(
                                "cannot delete destination ({delete_error}); in-place overwrite also failed ({overwrite_error})"
                            ),
                        ));
                    }
                }
            }
            Err(error) => return Err(error),
        }
        if attempt < 7 {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("Windows file replacement failed")))
}

#[cfg(target_os = "windows")]
fn clear_readonly_file(path: &Path) -> io::Result<()> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut permissions = metadata.permissions();
    if permissions.readonly() {
        // On Windows this only clears FILE_ATTRIBUTE_READONLY; Unix mode bits are unaffected.
        let readonly = false;
        permissions.set_readonly(readonly);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn overwrite_file(source: &Path, destination: &Path) -> io::Result<()> {
    clear_readonly_file(destination)?;
    let mut source_file = File::open(source)?;
    let mut destination_file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(destination)?;
    io::copy(&mut source_file, &mut destination_file)?;
    destination_file.sync_all()?;
    drop(destination_file);
    remove_file_if_exists(source)?;
    sync_file(destination)
}

fn sync_file(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    #[cfg(not(target_os = "windows"))]
    let file = File::open(path)?;
    file.sync_all()
}

#[cfg(not(target_os = "windows"))]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(target_os = "windows")]
fn sync_directory(path: &Path) -> io::Result<()> {
    fs::metadata(path).map(|_| ())
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos())
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn compact_json(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut in_string = false;
    let mut escaped = false;
    for character in input.chars() {
        if in_string {
            output.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
        } else if character == '"' {
            in_string = true;
            output.push(character);
        } else if !character.is_whitespace() {
            output.push(character);
        }
    }
    output
}

fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (url_decode(key), url_decode(value)))
        .collect()
}

fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                if let (Some(high), Some(low)) =
                    (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
                {
                    decoded.push(high * 16 + low);
                    index += 3;
                } else {
                    decoded.push(bytes[index]);
                    index += 1;
                }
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
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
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
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            character if character < '\u{0020}' => {
                let _ = write!(output, "\\u{:04x}", character as u32);
            }
            character => output.push(character),
        }
    }
    output
}

fn send_json(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    send_response(
        stream,
        status,
        "application/json; charset=utf-8",
        body.as_bytes(),
        &[],
    )
}

fn send_json_error(stream: &mut TcpStream, status: u16, message: &str) -> io::Result<()> {
    send_json(
        stream,
        status,
        &format!(
            r#"{{"success":false,"status":{},"error":"{}"}}"#,
            status,
            json_escape(message)
        ),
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
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        422 => "Unprocessable Entity",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let mut headers = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com data:; script-src 'self'; connect-src 'self'\r\n",
        body.len()
    );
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

fn validate_json_object(input: &str) -> Result<(), String> {
    let mut cursor = JsonCursor::new(input);
    cursor.skip_whitespace();
    if cursor.peek() != Some(b'{') {
        return Err("Document phải là một JSON object".to_string());
    }
    cursor.parse_value(0)?;
    cursor.skip_whitespace();
    if cursor.pos != cursor.bytes.len() {
        return Err(cursor.error("có dữ liệu thừa sau JSON object"));
    }
    Ok(())
}

fn top_level_entries(input: &str) -> Result<Vec<(String, std::ops::Range<usize>)>, String> {
    let mut cursor = JsonCursor::new(input);
    cursor.skip_whitespace();
    cursor.expect(b'{', "JSON object phải bắt đầu bằng '{'")?;
    cursor.skip_whitespace();
    let mut entries = Vec::new();
    if cursor.consume(b'}') {
        return Ok(entries);
    }

    loop {
        cursor.skip_whitespace();
        let key = cursor.parse_string()?;
        cursor.skip_whitespace();
        cursor.expect(b':', "thiếu dấu ':' sau tên field")?;
        cursor.skip_whitespace();
        let start = cursor.pos;
        cursor.parse_value(1)?;
        let end = cursor.pos;
        entries.push((key, start..end));
        cursor.skip_whitespace();
        if cursor.consume(b'}') {
            break;
        }
        cursor.expect(b',', "thiếu dấu ',' giữa các field")?;
    }
    cursor.skip_whitespace();
    if cursor.pos != cursor.bytes.len() {
        return Err(cursor.error("có dữ liệu thừa sau JSON object"));
    }
    Ok(entries)
}

fn top_level_value(input: &str, field: &str) -> Option<String> {
    top_level_entries(input)
        .ok()?
        .into_iter()
        .find_map(|(key, range)| (key == field).then(|| input[range].trim().to_string()))
}

#[inline]
fn top_level_id(input: &str) -> Option<String> {
    top_level_value(input, "_id").or_else(|| top_level_value(input, "id"))
}

struct JsonCursor<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<(), String> {
        if depth > 128 {
            return Err(self.error("JSON lồng quá sâu"));
        }
        self.skip_whitespace();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(|_| ()),
            Some(b't') => self.parse_literal(b"true"),
            Some(b'f') => self.parse_literal(b"false"),
            Some(b'n') => self.parse_literal(b"null"),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.error("giá trị JSON không hợp lệ")),
            None => Err(self.error("JSON bị thiếu dữ liệu")),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<(), String> {
        self.expect(b'{', "thiếu '{'")?;
        self.skip_whitespace();
        if self.consume(b'}') {
            return Ok(());
        }
        loop {
            self.skip_whitespace();
            self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':', "thiếu dấu ':' sau tên field")?;
            self.parse_value(depth)?;
            self.skip_whitespace();
            if self.consume(b'}') {
                return Ok(());
            }
            self.expect(b',', "thiếu dấu ',' giữa các field")?;
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<(), String> {
        self.expect(b'[', "thiếu '['")?;
        self.skip_whitespace();
        if self.consume(b']') {
            return Ok(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_whitespace();
            if self.consume(b']') {
                return Ok(());
            }
            self.expect(b',', "thiếu dấu ',' giữa các phần tử")?;
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"', "chuỗi JSON phải bắt đầu bằng dấu nháy kép")?;
        let mut output = String::new();
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.pos += 1;
                    return Ok(output);
                }
                b'\\' => {
                    self.pos += 1;
                    let escape = self
                        .peek()
                        .ok_or_else(|| self.error("escape sequence bị thiếu"))?;
                    self.pos += 1;
                    match escape {
                        b'"' => output.push('"'),
                        b'\\' => output.push('\\'),
                        b'/' => output.push('/'),
                        b'b' => output.push('\u{0008}'),
                        b'f' => output.push('\u{000c}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'u' => output.push(self.parse_unicode_escape()?),
                        _ => return Err(self.error("escape sequence không hợp lệ")),
                    }
                }
                0x00..=0x1f => return Err(self.error("chuỗi JSON chứa ký tự điều khiển")),
                _ => {
                    let character = self.source[self.pos..]
                        .chars()
                        .next()
                        .ok_or_else(|| self.error("UTF-8 không hợp lệ"))?;
                    output.push(character);
                    self.pos += character.len_utf8();
                }
            }
        }
        Err(self.error("chuỗi JSON chưa đóng dấu nháy"))
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.read_hex_quad()?;
        if (0xd800..=0xdbff).contains(&first) {
            if self.peek() != Some(b'\\') || self.bytes.get(self.pos + 1) != Some(&b'u') {
                return Err(self.error("Unicode surrogate pair không hoàn chỉnh"));
            }
            self.pos += 2;
            let second = self.read_hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err(self.error("Unicode surrogate pair không hợp lệ"));
            }
            let codepoint =
                0x1_0000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00);
            char::from_u32(codepoint).ok_or_else(|| self.error("Unicode không hợp lệ"))
        } else if (0xdc00..=0xdfff).contains(&first) {
            Err(self.error("Unicode surrogate pair không hợp lệ"))
        } else {
            char::from_u32(u32::from(first)).ok_or_else(|| self.error("Unicode không hợp lệ"))
        }
    }

    fn read_hex_quad(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.error("Unicode escape bị thiếu"));
        }
        let mut value = 0u16;
        for _ in 0..4 {
            let digit = hex_value(self.bytes[self.pos])
                .ok_or_else(|| self.error("Unicode escape không hợp lệ"))?;
            value = value * 16 + u16::from(digit);
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_literal(&mut self, literal: &[u8]) -> Result<(), String> {
        if self.bytes.get(self.pos..self.pos + literal.len()) == Some(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(self.error("literal JSON không hợp lệ"))
        }
    }

    fn parse_number(&mut self) -> Result<(), String> {
        self.consume(b'-');
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    return Err(self.error("số JSON không được có số 0 ở đầu"));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.error("số JSON không hợp lệ")),
        }

        if self.consume(b'.') {
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(self.error("phần thập phân không hợp lệ"));
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }

        if self.peek().is_some_and(|byte| matches!(byte, b'e' | b'E')) {
            self.pos += 1;
            if self.peek().is_some_and(|byte| matches!(byte, b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(self.error("số mũ không hợp lệ"));
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn skip_whitespace(&mut self) {
        while self
            .peek()
            .is_some_and(|byte| matches!(byte, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: u8, message: &str) -> Result<(), String> {
        if self.consume(expected) {
            Ok(())
        } else {
            Err(self.error(message))
        }
    }

    fn consume(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn error(&self, message: &str) -> String {
        format!("JSON lỗi tại ký tự {}: {message}", self.pos + 1)
    }
}

fn lucky_spin_config_path(base_dir: &Path) -> PathBuf {
    base_dir.join("runtime").join("lucky_spin.json")
}

const DEFAULT_LUCKY_SPIN_JSON: &str = r#"{
  "enabled": true,
  "spin_cost_gold": 5000000,
  "spin_cost_gems": 5,
  "daily_free_spins": 1,
  "announcement_threshold_percent": 5,
  "rewards": [
    { "id": 1, "name": "Thỏi vàng", "item_id": 457, "quantity": 1, "weight": 200, "broadcast": false, "icon_id": 4028 },
    { "id": 2, "name": "Ngọc rồng 3 sao", "item_id": 16, "quantity": 1, "weight": 100, "broadcast": false, "icon_id": 4016 },
    { "id": 3, "name": "Ngọc rồng 2 sao", "item_id": 15, "quantity": 1, "weight": 50, "broadcast": true, "icon_id": 4015 },
    { "id": 4, "name": "Ngọc rồng 1 sao", "item_id": 14, "quantity": 1, "weight": 20, "broadcast": true, "icon_id": 4014 },
    { "id": 5, "name": "Gà quay nướng", "item_id": 74, "quantity": 10, "weight": 350, "broadcast": false, "icon_id": 74 },
    { "id": 6, "name": "Đậu thần cấp 10", "item_id": 595, "quantity": 20, "weight": 250, "broadcast": false, "icon_id": 595 },
    { "id": 7, "name": "Cải trang Siêu VIP", "item_id": 1228, "quantity": 1, "weight": 10, "broadcast": true, "icon_id": 1228 },
    { "id": 8, "name": "Đá nâng cấp ngũ sắc", "item_id": 987, "quantity": 5, "weight": 20, "broadcast": true, "icon_id": 987 }
  ]
}"#;

fn send_lucky_spin_config(stream: &mut TcpStream, base_dir: &Path) -> io::Result<()> {
    let path = lucky_spin_config_path(base_dir);
    let payload = if nro_database::storage::enabled() {
        match nro_database::storage::read(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                DEFAULT_LUCKY_SPIN_JSON.to_owned()
            }
            Err(error) => return Err(error),
        }
    } else if path.exists() {
        match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(_) => DEFAULT_LUCKY_SPIN_JSON.to_owned(),
        }
    } else {
        DEFAULT_LUCKY_SPIN_JSON.to_owned()
    };
    send_response(
        stream,
        200,
        "application/json; charset=utf-8",
        payload.as_bytes(),
        &[],
    )
}

fn save_lucky_spin_config(stream: &mut TcpStream, state: &AppState, body: &str) -> io::Result<()> {
    let _lock = state.write_lock.lock().unwrap();
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return send_json_error(stream, 400, "Cấu hình vòng quay không được để trống");
    }
    if validate_json_object(trimmed).is_err() {
        return send_json_error(
            stream,
            400,
            "Định dạng JSON cấu hình vòng quay không hợp lệ",
        );
    }
    let path = lucky_spin_config_path(&state.data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if nro_database::storage::enabled() {
        nro_database::storage::write(&path, trimmed)?;
    } else {
        fs::write(&path, trimmed)?;
    }
    send_response(
        stream,
        200,
        "application/json; charset=utf-8",
        r#"{"success":true,"message":"Đã lưu cấu hình vòng quay may mắn thành công"}"#.as_bytes(),
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("post_fix_admin_audit.rs");
    use std::net::Shutdown;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "nro-admin-{label}-{}-{}",
                std::process::id(),
                unix_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tcp_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    fn request_head_error(request: &[u8]) -> RequestReadError {
        let (mut client, mut server) = tcp_pair();
        let request = request.to_vec();
        let writer = std::thread::spawn(move || {
            let _ = client.write_all(&request);
            let _ = client.shutdown(Shutdown::Write);
        });
        let error = read_request_head(&mut server, Instant::now() + Duration::from_secs(1))
            .err()
            .expect("request should be rejected");
        drop(server);
        writer.join().unwrap();
        error
    }

    fn test_state(directory: &Path) -> AppState {
        let runtime_dir = directory.join("runtime");
        fs::create_dir_all(&runtime_dir).unwrap();
        AppState {
            data_dir: directory.to_owned(),
            runtime_dir,
            engine_drops_json: Arc::new(
                nro_data::GameCatalog::from_nosql_dir(directory).map_or_else(
                    |_| "{}".to_owned(),
                    |catalog| nro_server::farm_info::engine_map_drops_json(&catalog),
                ),
            ),
            started_at: Instant::now(),
            admin_token: "correct-secret-token".to_owned(),
            write_lock: Mutex::new(()),
            _process_lock: acquire_admin_process_lock(directory).unwrap(),
        }
    }

    fn run_header_only_request(request: &str, state: AppState) -> String {
        let (mut client, mut server) = tcp_pair();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let state = Arc::new(state);
        let handler = std::thread::spawn(move || handle_client(&mut server, &state));
        client.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        handler.join().unwrap().unwrap();
        response
    }

    fn replacement_record() -> ReplacementRecord {
        ReplacementRecord {
            collection: "players".to_owned(),
            nonce: "123-456-0".to_owned(),
            backup_name: "players-123-123-456-0-test.json".to_owned(),
        }
    }

    fn prepare_replacement_files(directory: &Path) -> (ReplacementRecord, ReplacementPaths) {
        let record = replacement_record();
        let paths = replacement_paths(directory, &record);
        fs::create_dir_all(directory.join(".admin-backups")).unwrap();
        fs::write(&paths.backup, "old\n").unwrap();
        (record, paths)
    }

    #[test]
    fn validates_nested_json_and_extracts_top_level_fields() {
        let json = r#"{"_id":45,"name":"Goku \"SSJ\"","location":{"map":21},"tags":[1,true,null]}"#;
        assert!(validate_json_object(json).is_ok());
        assert_eq!(top_level_value(json, "_id").as_deref(), Some("45"));
        let keys = top_level_entries(json)
            .unwrap()
            .into_iter()
            .map(|(key, _)| key)
            .collect::<Vec<_>>();
        assert_eq!(keys, vec!["_id", "name", "location", "tags"]);
    }

    #[test]
    fn rejects_invalid_json_documents() {
        assert!(validate_json_object(r#"{"name":"broken" quote"}"#).is_err());
        assert!(validate_json_object("[1,2,3]").is_err());
        assert!(validate_json_object(r#"{"value":01}"#).is_err());
    }

    #[test]
    fn compacts_only_whitespace_outside_strings() {
        let input = "{ \"name\": \"A B\", \"items\": [1, 2] }";
        assert_eq!(compact_json(input), r#"{"name":"A B","items":[1,2]}"#);
    }

    #[test]
    fn decodes_utf8_query_values() {
        assert_eq!(url_decode("Tr%E1%BA%A7n+Quang"), "Trần Quang");
    }

    #[test]
    fn restricts_collection_names_to_safe_file_stems() {
        assert!(valid_collection_name("players_v2"));
        assert!(valid_collection_name("shop-archive"));
        assert!(!valid_collection_name("../players"));
        assert!(!valid_collection_name("player data"));
    }

    #[test]
    fn runtime_status_sits_next_to_the_mongodb_directory() {
        assert_eq!(
            runtime_status_directory(Path::new("data/mongodb")),
            PathBuf::from("data/runtime")
        );
        assert_eq!(
            runtime_status_directory(Path::new("custom-data")),
            PathBuf::from("custom-data/runtime")
        );
        assert_eq!(
            runtime_status_directory(Path::new("data/MongoDB")),
            PathBuf::from("data/runtime")
        );
    }

    #[test]
    fn require_data_dir_resolves_nested_mongodb_folder() {
        let directory = TestDirectory::new("resolve-mongo-dir");
        let mongo = directory.path().join("mongodb");
        fs::create_dir_all(&mongo).unwrap();
        fs::write(mongo.join("accounts.json"), "").unwrap();
        assert_eq!(
            require_data_dir(directory.path().to_path_buf()).unwrap(),
            mongo
        );
        assert_eq!(require_data_dir(mongo.clone()).unwrap(), mongo);
    }

    #[test]
    fn item_and_boss_icon_routes_serve_the_real_png_asset() {
        let directory = TestDirectory::new("icon-assets");
        let data_dir = directory.path().join("mongodb");
        let icon_dir = directory.path().join("icon").join("x1");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(&icon_dir).unwrap();
        fs::write(icon_dir.join("3372.png"), b"real-boss-icon").unwrap();

        for prefix in ["/assets/item-icon/", "/assets/boss-icon/"] {
            let (mut client, mut server) = tcp_pair();
            send_icon_asset(&mut server, &data_dir, &format!("{prefix}3372.png"), prefix).unwrap();
            server.shutdown(Shutdown::Write).unwrap();

            let mut response = Vec::new();
            client.read_to_end(&mut response).unwrap();
            let header_end = response
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .unwrap()
                + 4;
            let headers = String::from_utf8_lossy(&response[..header_end]);
            assert!(headers.starts_with("HTTP/1.1 200"));
            assert!(headers.contains("Content-Type: image/png"));
            assert_eq!(&response[header_end..], b"real-boss-icon");
        }
    }

    #[test]
    fn bearer_authentication_requires_the_exact_token() {
        assert!(authorized(Some("Bearer correct-secret"), "correct-secret"));
        assert!(!authorized(Some("Bearer wrong-secret"), "correct-secret"));
        assert!(!authorized(Some("Basic correct-secret"), "correct-secret"));
        assert!(!authorized(None, "correct-secret"));
    }

    #[test]
    fn validates_admin_listener_configuration() {
        assert!(validate_admin_listener("127.0.0.1:8080".parse().unwrap(), false).is_ok());
        assert!(validate_admin_listener("127.0.0.1:8080".parse().unwrap(), true).is_ok());
        assert!(validate_admin_listener("0.0.0.0:8080".parse().unwrap(), false).is_err());
        assert!(validate_admin_listener("0.0.0.0:8080".parse().unwrap(), true).is_ok());
    }

    #[test]
    fn read_account_players_includes_uncompacted_journal_characters() {
        let directory = TestDirectory::new("journal-account-players");
        fs::write(directory.path().join("players.json"), "").unwrap();
        let journal_line = r#"{"_id":10005,"account_id":42,"name":"hero_in_journal","version":1}"#;
        fs::write(
            directory.path().join("players.journal"),
            format!(
                "{journal_line}
"
            ),
        )
        .unwrap();
        let players = read_account_players(directory.path());
        assert_eq!(
            players.get(&42),
            Some(&(10005, "hero_in_journal".to_string()))
        );
    }

    #[test]
    fn parse_admin_account_row_supports_both_id_and_underscore_id() {
        let players = HashMap::from([(42, (10005, "hero".to_string()))]);
        let line_with_underscore = r#"{"_id":42,"username":"user1","server_login":1,"ban":0,"active":1,"cash":100,"danap":0}"#;
        let row1 = parse_admin_account_row(line_with_underscore, &players).unwrap();
        assert_eq!(row1.id, 42);
        assert_eq!(row1.username, "user1");
        assert!(row1.online);
        assert_eq!(row1.player_id, Some(10005));

        let line_with_id = r#"{"id":43,"username":"user2","server_login":-1,"ban":0,"active":1,"cash":200,"danap":0}"#;
        let row2 = parse_admin_account_row(line_with_id, &players).unwrap();
        assert_eq!(row2.id, 43);
        assert_eq!(row2.username, "user2");
        assert!(!row2.online);
    }

    #[test]
    fn process_lock_excludes_a_second_admin_for_the_same_data() {
        let directory = TestDirectory::new("process-lock");
        let first = acquire_admin_process_lock(directory.path()).unwrap();
        assert!(acquire_admin_process_lock(directory.path()).is_err());
        drop(first);
        assert!(acquire_admin_process_lock(directory.path()).is_ok());
    }

    #[test]
    fn rejects_oversized_request_line_header_count_and_header_bytes() {
        let request = format!(
            "GET /{} HTTP/1.1\r\n\r\n",
            "a".repeat(MAX_REQUEST_LINE_BYTES)
        );
        assert_eq!(request_head_error(request.as_bytes()).status, 414);

        let mut request = String::from("GET / HTTP/1.1\r\n");
        for index in 0..=MAX_REQUEST_HEADERS {
            let _ = write!(request, "X-{index}: value\r\n");
        }
        request.push_str("\r\n");
        assert_eq!(request_head_error(request.as_bytes()).status, 431);

        let mut request = String::from("GET / HTTP/1.1\r\n");
        for index in 0..60 {
            let _ = write!(request, "X-{index}: {}\r\n", "a".repeat(600));
        }
        request.push_str("\r\n");
        assert_eq!(request_head_error(request.as_bytes()).status, 431);
    }

    #[test]
    fn absolute_request_deadline_is_not_extended_by_progress() {
        let (mut client, mut server) = tcp_pair();
        let writer = std::thread::spawn(move || {
            for byte in b"GET / HTTP/1.1\r\nX-Slow: value\r\n\r\n" {
                if client.write_all(&[*byte]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        });
        let started = Instant::now();
        let error = read_request_head(&mut server, Instant::now() + Duration::from_millis(150))
            .err()
            .expect("slow request should time out");
        assert_eq!(error.status, 408);
        assert!(started.elapsed() < Duration::from_secs(1));
        drop(server);
        writer.join().unwrap();
    }

    #[test]
    fn api_authentication_happens_before_body_read_or_size_rejection() {
        let directory = TestDirectory::new("auth-before-body");
        let started = Instant::now();
        let response = run_header_only_request(
            "PUT /api/document HTTP/1.1\r\nAuthorization: Bearer wrong\r\nContent-Length: 16\r\n\r\n",
            test_state(directory.path()),
        );
        assert!(response.starts_with("HTTP/1.1 401 Unauthorized"));
        assert!(started.elapsed() < Duration::from_secs(1));

        let oversized = MAX_REQUEST_BODY + 1;
        let response = run_header_only_request(
            &format!(
                "PUT /api/document HTTP/1.1\r\nAuthorization: Bearer wrong\r\nContent-Length: {oversized}\r\n\r\n"
            ),
            test_state(directory.path()),
        );
        assert!(response.starts_with("HTTP/1.1 401 Unauthorized"));

        let response = run_header_only_request(
            &format!(
                "PUT /api/document HTTP/1.1\r\nAuthorization: Bearer correct-secret-token\r\nContent-Length: {oversized}\r\n\r\n"
            ),
            test_state(directory.path()),
        );
        assert!(response.starts_with("HTTP/1.1 413 Payload Too Large"));
    }

    #[test]
    fn fresh_runtime_heartbeats_block_mutations_but_stale_ones_do_not() {
        let directory = TestDirectory::new("heartbeat");
        let runtime = directory.path().join("runtime");
        fs::create_dir_all(&runtime).unwrap();
        let now_ms = unix_millis();
        fs::write(
            runtime.join("bosses.json"),
            format!(r#"{{"online":true,"updated_at_ms":{now_ms}}}"#),
        )
        .unwrap();
        assert!(runtime_is_online(&runtime).unwrap());

        fs::write(
            runtime.join("bosses.json"),
            format!(
                r#"{{"online":true,"updated_at_ms":{}}}"#,
                now_ms.saturating_sub(RUNTIME_HEARTBEAT_MAX_AGE.as_millis() + 1)
            ),
        )
        .unwrap();
        assert!(!runtime_is_online(&runtime).unwrap());

        fs::write(
            runtime.join("server.online"),
            format!(r#"{{"online":true,"pid":42,"updated_at_ms":{now_ms}}}"#),
        )
        .unwrap();
        assert!(runtime_is_online(&runtime).unwrap());
    }

    #[test]
    fn fresh_runtime_heartbeat_returns_conflict_before_reading_mutation_body() {
        let directory = TestDirectory::new("heartbeat-conflict");
        let runtime = directory.path().join("runtime");
        fs::create_dir_all(&runtime).unwrap();
        fs::write(
            runtime.join("server.online"),
            format!(
                r#"{{"online":true,"pid":42,"updated_at_ms":{}}}"#,
                unix_millis()
            ),
        )
        .unwrap();
        let response = run_header_only_request(
            "PUT /api/document HTTP/1.1\r\nAuthorization: Bearer correct-secret-token\r\nContent-Length: 128\r\n\r\n",
            test_state(directory.path()),
        );
        assert!(response.starts_with("HTTP/1.1 409 Conflict"));
    }

    #[test]
    fn live_server_allows_only_valid_giftcode_document_mutations() {
        let directory = TestDirectory::new("live-giftcode");
        let runtime = directory.path().join("runtime");
        fs::create_dir_all(&runtime).unwrap();
        fs::write(
            runtime.join("server.online"),
            format!(
                r#"{{"online":true,"pid":42,"updated_at_ms":{}}}"#,
                unix_millis()
            ),
        )
        .unwrap();
        fs::write(directory.path().join("giftcode.json"), "").unwrap();

        let valid = r#"{"_id":1,"code":"LIVE2026","count_left":100,"detail":[{"temp_id":457,"quantity":5,"options":[]}],"datecreate":"2026-08-23 00:00:00","expired":"2099-12-31 23:59:59","type":0}"#;
        let response = run_header_only_request(
            &format!(
                "PUT /api/document?collection=giftcode HTTP/1.1\r\nAuthorization: Bearer correct-secret-token\r\nContent-Length: {}\r\n\r\n{valid}",
                valid.len()
            ),
            test_state(directory.path()),
        );
        assert!(response.starts_with("HTTP/1.1 201 Created"), "{response}");
        assert!(
            fs::read_to_string(directory.path().join("giftcode.json"))
                .unwrap()
                .contains(r#""code":"LIVE2026""#)
        );

        let duplicate = valid.replace(r#""_id":1"#, r#""_id":2"#);
        let response = run_header_only_request(
            &format!(
                "PUT /api/document?collection=giftcode HTTP/1.1\r\nAuthorization: Bearer correct-secret-token\r\nContent-Length: {}\r\n\r\n{duplicate}",
                duplicate.len()
            ),
            test_state(directory.path()),
        );
        assert!(
            response.starts_with("HTTP/1.1 422 Unprocessable Entity"),
            "{response}"
        );
        assert_eq!(
            fs::read_to_string(directory.path().join("giftcode.json"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn malformed_fresh_runtime_heartbeat_fails_closed() {
        let directory = TestDirectory::new("malformed-heartbeat");
        let runtime = directory.path().join("runtime");
        fs::create_dir_all(&runtime).unwrap();
        fs::write(runtime.join("bosses.json"), "{broken").unwrap();
        assert!(runtime_is_online(&runtime).is_err());

        fs::remove_file(runtime.join("bosses.json")).unwrap();
        fs::write(
            runtime.join("server.online"),
            format!(
                r#"{{"online":true,"pid":42,"updated_at_ms":{},"extra":1}}"#,
                unix_millis()
            ),
        )
        .unwrap();
        assert!(runtime_is_online(&runtime).is_err());
    }

    #[test]
    fn collection_replacement_keeps_a_backup_and_never_truncates_in_place() {
        let directory = TestDirectory::new("write");
        let path = directory.path().join("players.json");
        fs::write(&path, "{\"_id\":1}\n").unwrap();

        let backup = write_collection_file(
            &path,
            &["{\"_id\":2}".to_owned(), "{\"_id\":3}".to_owned()],
            "test",
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\"_id\":2}\n{\"_id\":3}\n"
        );
        assert_eq!(
            fs::read_to_string(directory.path().join(".admin-backups").join(backup)).unwrap(),
            "{\"_id\":1}\n"
        );
        assert!(!directory.path().join(REPLACEMENT_PREPARED_MARKER).exists());
        assert!(!directory.path().join(REPLACEMENT_COMMITTED_MARKER).exists());
    }

    #[test]
    fn prepared_replacement_rolls_back_old_data_at_each_install_state() {
        for previous_exists in [false, true] {
            let directory = TestDirectory::new("prepared-recovery");
            let (record, paths) = prepare_replacement_files(directory.path());
            fs::write(&paths.destination, "new\n").unwrap();
            fs::write(&paths.temporary, "new\n").unwrap();
            fs::write(&paths.next_copy, "new\n").unwrap();
            if previous_exists {
                fs::write(&paths.previous, "old\n").unwrap();
            }
            fs::write(
                directory.path().join(REPLACEMENT_PREPARED_MARKER),
                replacement_marker_text(&record),
            )
            .unwrap();

            recover_admin_replacement(directory.path()).unwrap();
            assert_eq!(fs::read_to_string(&paths.destination).unwrap(), "old\n");
            assert!(!paths.previous.exists());
            assert!(!paths.temporary.exists());
            assert!(!paths.next_copy.exists());
            assert!(!directory.path().join(REPLACEMENT_PREPARED_MARKER).exists());
        }
    }

    #[test]
    fn committed_replacement_rolls_forward_and_cleans_transaction() {
        for destination_exists in [false, true] {
            let directory = TestDirectory::new("committed-recovery");
            let (record, paths) = prepare_replacement_files(directory.path());
            fs::write(&paths.previous, "old\n").unwrap();
            fs::write(&paths.next_copy, "new\n").unwrap();
            if destination_exists {
                fs::write(&paths.destination, "new\n").unwrap();
            }
            fs::write(
                directory.path().join(REPLACEMENT_COMMITTED_MARKER),
                replacement_marker_text(&record),
            )
            .unwrap();

            recover_admin_replacement(directory.path()).unwrap();
            assert_eq!(fs::read_to_string(&paths.destination).unwrap(), "new\n");
            assert!(!paths.previous.exists());
            assert!(!paths.next_copy.exists());
            assert!(!directory.path().join(REPLACEMENT_COMMITTED_MARKER).exists());
        }
    }

    #[test]
    fn startup_recovery_refuses_to_touch_data_while_runtime_is_online() {
        let directory = TestDirectory::new("online-recovery");
        let runtime = directory.path().join("runtime");
        fs::create_dir_all(&runtime).unwrap();
        let (record, paths) = prepare_replacement_files(directory.path());
        fs::write(&paths.destination, "new\n").unwrap();
        fs::write(&paths.previous, "old\n").unwrap();
        fs::write(
            directory.path().join(REPLACEMENT_PREPARED_MARKER),
            replacement_marker_text(&record),
        )
        .unwrap();
        fs::write(
            runtime.join("server.online"),
            format!(
                r#"{{"online":true,"pid":42,"updated_at_ms":{}}}"#,
                unix_millis()
            ),
        )
        .unwrap();

        assert!(recover_admin_replacement_on_startup(directory.path(), &runtime).is_err());
        assert_eq!(fs::read_to_string(&paths.destination).unwrap(), "new\n");
        assert!(directory.path().join(REPLACEMENT_PREPARED_MARKER).exists());

        fs::remove_file(runtime.join("server.online")).unwrap();
        recover_admin_replacement_on_startup(directory.path(), &runtime).unwrap();
        assert_eq!(fs::read_to_string(&paths.destination).unwrap(), "old\n");
    }

    #[test]
    fn malformed_replacement_marker_is_rejected_without_touching_data() {
        let directory = TestDirectory::new("bad-marker");
        let destination = directory.path().join("players.json");
        fs::write(&destination, "keep\n").unwrap();
        let marker = directory.path().join(REPLACEMENT_PREPARED_MARKER);
        fs::write(
            &marker,
            "version=1\ncollection=players\nnonce=123\nbackup=../../players.json\n",
        )
        .unwrap();
        assert!(recover_admin_replacement(directory.path()).is_err());
        assert_eq!(fs::read_to_string(destination).unwrap(), "keep\n");
        assert!(marker.exists());
    }

    #[test]
    fn rollback_errors_preserve_both_failure_causes() {
        let primary = io::Error::new(io::ErrorKind::PermissionDenied, "primary failure");
        let rollback = io::Error::other("restore failure");
        let combined = combine_transaction_errors(&primary, &rollback);
        assert_eq!(combined.kind(), io::ErrorKind::PermissionDenied);
        assert!(combined.to_string().contains("primary failure"));
        assert!(combined.to_string().contains("restore failure"));
    }

    #[test]
    fn engine_drops_endpoint_serves_json() {
        let directory = TestDirectory::new("engine_drops");
        let state = test_state(directory.path());
        let request = concat!(
            "GET /api/engine-drops HTTP/1.1\r\n",
            "Host: localhost\r\n",
            "Authorization: Bearer correct-secret-token\r\n",
            "\r\n"
        );
        let response = run_header_only_request(request, state);
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("application/json"));
    }

    #[test]
    fn prometheus_metrics_endpoint_enforces_auth_and_exports_runtime_telemetry() {
        let directory = TestDirectory::new("prom_metrics");
        let runtime_dir = directory.path().join("runtime");
        fs::create_dir_all(&runtime_dir).unwrap();
        fs::write(
            runtime_dir.join("status.json"),
            r#"{"success":true,"online":true,"maintenance":false,"uptime_seconds":120,"online_players":42,"connected_sessions":45,"world_ticks":1200,"world_overruns":0,"world_commands":5000,"world_queue_depth":2,"world_max_tick_us":850,"world_tick_p95_us":420,"world_tick_p99_us":640,"world_queue_p99_us":110,"world_command_p99_us":95,"autosave_runs":5,"autosave_saved":100,"autosave_failed":0,"autosave_max_run_ms":12,"pending_dirty_players":3,"net_flood_disconnects":1,"net_rate_limit_rejects":4,"net_banned_rejects":2,"net_slow_clients_closed":0,"net_coalesced_batches":300,"net_outbound_queue_full":0,"anticheat_alerts":7,"anticheat_kicks":1,"anticheat_dropped_moves":5,"anticheat_dropped_attacks":2}"#,
        )
        .unwrap();

        // Unauthenticated request to /metrics must be rejected with 401
        let unauth_req = "GET /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let unauth_res = run_header_only_request(unauth_req, test_state(directory.path()));
        assert!(unauth_res.starts_with("HTTP/1.1 401"));

        // Authenticated request returns Prometheus exposition metrics
        let auth_req = concat!(
            "GET /metrics HTTP/1.1\r\n",
            "Host: localhost\r\n",
            "Authorization: Bearer correct-secret-token\r\n",
            "\r\n"
        );
        let auth_res = run_header_only_request(auth_req, test_state(directory.path()));
        assert!(auth_res.starts_with("HTTP/1.1 200 OK"));
        assert!(auth_res.contains("text/plain; version=0.0.4"));
        assert!(auth_res.contains("nro_server_online 1"));
        assert!(auth_res.contains("nro_online_players 42"));
        assert!(auth_res.contains("nro_world_tick_p99_microseconds 640"));
        assert!(auth_res.contains("nro_net_banned_rejects_total 2"));
        assert!(auth_res.contains("nro_anticheat_alerts_total 7"));

        // /api/telemetry alias returns JSON
        let tele_req = concat!(
            "GET /api/telemetry HTTP/1.1\r\n",
            "Host: localhost\r\n",
            "Authorization: Bearer correct-secret-token\r\n",
            "\r\n"
        );
        let tele_res = run_header_only_request(tele_req, test_state(directory.path()));
        assert!(tele_res.starts_with("HTTP/1.1 200 OK"));
        assert!(tele_res.contains("\"online_players\":42"));
    }
}
