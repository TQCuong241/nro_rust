use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

/// Compile-time XOR-obfuscated pinned remote server list endpoint so the URL is
/// never shipped in an external JSON file or exposed as a plaintext string in the binary.
const REMOTE_LIST_KEY: &[u8] = b"NroChill#2026!Pin";
const PINNED_REMOTE_URL_ENC: [u8; 67] = [
    0x26, 0x19, 0x25, 0x6E, 0x67, 0xC8, 0xF9, 0x9A, 0xA9, 0x44, 0x71, 0x49, 0x25, 0xDB, 0x96,
    0xD0, 0xEB, 0x23, 0x29, 0x51, 0x4A, 0x91, 0xA0, 0xCA, 0xEA, 0x50, 0x71, 0x1B, 0x22, 0x9B,
    0xE0, 0xFE, 0xE4, 0xBE, 0x04, 0x1E, 0x70, 0x4D, 0x9D, 0xBE, 0xD3, 0xA9, 0x01, 0x36, 0x4B,
    0x33, 0xC5, 0xE7, 0xAD, 0xEF, 0x10, 0x4E, 0x50, 0x76, 0xA6, 0xEE, 0xCC, 0xEA, 0x03, 0x68,
    0x59, 0x3A, 0xC0, 0xB9, 0x95, 0xF7, 0xE3,
];

/// Decodes the built-in remote server list URL pinned directly in client code.
#[must_use]
pub fn pinned_remote_server_list_url() -> String {
    let bytes: Vec<u8> = PINNED_REMOTE_URL_ENC
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ REMOTE_LIST_KEY[i % REMOTE_LIST_KEY.len()] ^ ((i as u8).wrapping_mul(31)))
        .collect();
    String::from_utf8(bytes).expect("pinned remote server list URL is valid UTF-8")
}

#[cfg(not(target_arch = "wasm32"))]
const REMOTE_FETCH_TIMEOUT: Duration = Duration::from_secs(4);
#[cfg(not(target_arch = "wasm32"))]
const MAX_REMOTE_BODY_BYTES: usize = 64 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_HTTP_REDIRECTS: usize = 3;

pub const LOCAL_TEST_HOST: &str = "127.0.0.1";
pub const LOCAL_TEST_PORT: u16 = 14_445;
pub const LOCAL_TEST_SERVER_NAME: &str = "Test Local";

/// Port of `Assets/Scripts/ClientReleaseConfig.cs` and `Assets/Scripts/ClientServerEndpoint.cs`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EndpointConfig {
    pub server_name: String,
    pub server_host: String,
    pub server_port: u16,
    pub website_url: String,
    /// Optional override for remote `ip.txt` URL (`Some("")` disables remote fetch).
    pub server_list_url: Option<String>,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            server_name: "Nro Chill".to_owned(),
            server_host: "127.0.0.1".to_owned(),
            server_port: 14445,
            website_url: String::new(),
            server_list_url: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteServerEntry {
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteServerList {
    pub server_list_line: String,
    pub entries: Vec<RemoteServerEntry>,
}

pub fn validate_host(host: &str) -> Result<(), String> {
    let trimmed = host.trim();
    if trimmed.is_empty()
        || trimmed.contains([':', ',', '/', ' ', '\t', '\r', '\n'])
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-'))
    {
        return Err("IP hoặc tên miền không hợp lệ".to_owned());
    }
    Ok(())
}

/// Returns true when the client was launched in local test mode (`--local` or `--test`).
#[must_use]
pub fn is_local_test_flag(arguments: &[String]) -> bool {
    arguments
        .iter()
        .any(|arg| arg == "--local" || arg == "--test")
}

/// Port of `ClientServerEndpoint.Apply(string[] arguments, ref string host, ref int port)`.
pub fn apply_cli_endpoint(
    arguments: &[String],
    host: &mut String,
    port: &mut u16,
) -> Result<(), String> {
    let mut next_host = host.clone();
    let mut next_port = *port;
    if is_local_test_flag(arguments) {
        next_host = LOCAL_TEST_HOST.to_owned();
        next_port = LOCAL_TEST_PORT;
    }
    if let Some(host_opt) = cli_option(arguments, "--server-host")? {
        validate_host(host_opt).map_err(|_| "Invalid --server-host".to_owned())?;
        next_host = host_opt.to_owned();
    }
    if let Some(port_opt) = cli_option(arguments, "--server-port")? {
        let parsed: u16 = port_opt
            .parse()
            .ok()
            .filter(|value| *value >= 1)
            .ok_or_else(|| "Invalid --server-port".to_owned())?;
        next_port = parsed;
    }
    *host = next_host;
    *port = next_port;
    Ok(())
}

pub fn has_cli_server_override(arguments: &[String]) -> bool {
    is_local_test_flag(arguments)
        || arguments
            .iter()
            .any(|arg| arg == "--server-host" || arg == "--server-port")
}

fn cli_option<'a>(arguments: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    let Some(index) = arguments.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    let Some(value) = arguments.get(index + 1) else {
        return Err(format!("Missing value for {name}"));
    };
    if value.starts_with("--") {
        return Err(format!("Missing value for {name}"));
    }
    Ok(Some(value.as_str()))
}

/// Loads optional `client-config.json` (same flat JSON schema as `ClientReleaseConfig.cs`).
pub fn load_release_config_file(path: &Path) -> Option<EndpointConfig> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_release_config_json(&raw).ok()
}

pub fn parse_release_config_json(json: &str) -> Result<EndpointConfig, String> {
    let mut cfg = EndpointConfig::default();
    if let Some(name) = extract_json_string(json, "serverName") {
        if name.trim().is_empty() || name.contains([':', ',']) {
            return Err("Tên máy chủ không hợp lệ".to_owned());
        }
        cfg.server_name = name;
    }
    if let Some(host) = extract_json_string(json, "serverHost") {
        validate_host(&host)?;
        cfg.server_host = host.trim().to_owned();
    }
    if let Some(port) = extract_json_u32(json, "serverPort") {
        if port < 1 || port > u32::from(i16::MAX as u16) {
            return Err("Cổng phải nằm trong khoảng 1-32767".to_owned());
        }
        cfg.server_port = port as u16;
    }
    if let Some(url) = extract_json_string(json, "websiteUrl") {
        cfg.website_url = url;
    }
    if let Some(list_url) = extract_json_string(json, "serverListUrl") {
        cfg.server_list_url = Some(list_url.trim().to_owned());
    }
    Ok(cfg)
}

/// Converts a GitHub web `blob` URL into a direct `raw.githubusercontent.com` URL.
pub fn normalize_remote_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 5 && parts[2] == "blob" {
            let tail = parts[3..].join("/");
            return format!("https://raw.githubusercontent.com/{}/{}/{}", parts[0], parts[1], tail);
        }
    }
    trimmed.to_owned()
}

/// Parses remote `ip.txt` content supporting:
/// - Classic NRO format: `Ngọc rồng Chill:103.1.2.3:14445:0,0,0` (single or comma-separated multi-server)
/// - Simple `host:port` (e.g. `103.1.2.3:14445`)
/// - Plain `host` (e.g. `103.1.2.3` -> default port `14445`)
pub fn parse_remote_server_list(raw: &str) -> Option<RemoteServerList> {
    let cleaned = raw.trim_start_matches('\u{feff}');
    let mut entries = Vec::new();

    for line in cleaned.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        for token in line.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            let parts: Vec<&str> = token.split(':').map(str::trim).collect();
            match parts.as_slice() {
                // Classic NRO format: Name:Host:Port[:Lang]
                [name, host, port_str, ..] if !name.is_empty() => {
                    if validate_host(host).is_ok() {
                        if let Ok(port) = port_str.parse::<u16>() {
                            if port >= 1 {
                                entries.push(RemoteServerEntry {
                                    name: (*name).to_owned(),
                                    host: (*host).to_owned(),
                                    port,
                                });
                            }
                        }
                    }
                }
                // Simple Host:Port
                [host, port_str] => {
                    if validate_host(host).is_ok() {
                        if let Ok(port) = port_str.parse::<u16>() {
                            if port >= 1 {
                                entries.push(RemoteServerEntry {
                                    name: "Ngọc Rồng Chill".to_owned(),
                                    host: (*host).to_owned(),
                                    port,
                                });
                            }
                        }
                    }
                }
                // Bare IP or hostname (ignore trailing numeric NRO markers like "0")
                [host] if host.contains('.') && validate_host(host).is_ok() => {
                    entries.push(RemoteServerEntry {
                        name: "Ngọc Rồng Chill".to_owned(),
                        host: (*host).to_owned(),
                        port: 14_445,
                    });
                }
                _ => {}
            }
        }
    }

    if entries.is_empty() {
        return None;
    }

    let mut line_parts: Vec<String> = entries
        .iter()
        .map(|e| format!("{}:{}:{}:0", e.name, e.host, e.port))
        .collect();
    line_parts.push("0".to_owned());
    line_parts.push("0".to_owned());

    Some(RemoteServerList {
        server_list_line: line_parts.join(","),
        entries,
    })
}

/// Fetches and parses the remote server list from the pinned endpoint.
/// Never panics; returns `Err` cleanly on timeout/offline so callers can fall back seamlessly.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_remote_server_list(url: &str) -> Result<RemoteServerList, String> {
    let normalized = normalize_remote_url(url);
    if normalized.is_empty() {
        return Err("URL danh sách máy chủ trống".to_owned());
    }
    let body = http_get_text(&normalized, REMOTE_FETCH_TIMEOUT)?;
    parse_remote_server_list(&body)
        .ok_or_else(|| "Danh sách máy chủ trực tuyến không hợp lệ".to_owned())
}

#[cfg(target_arch = "wasm32")]
pub fn fetch_remote_server_list(_url: &str) -> Result<RemoteServerList, String> {
    Err("Trình duyệt dùng danh sách máy chủ của bản web.".to_owned())
}

/// Resolves the remote server list URL, defaulting to the URL pinned directly inside client code.
pub fn resolve_remote_server_list_url(release_cfg: Option<&EndpointConfig>) -> Option<String> {
    match release_cfg.and_then(|c| c.server_list_url.as_deref()) {
        Some("") => None,
        Some(custom) => Some(normalize_remote_url(custom)),
        None => Some(pinned_remote_server_list_url()),
    }
}

/// Picks the best active endpoint from a fetched remote server list:
/// preserves the player's current selection if it still exists in the remote list,
/// otherwise switches automatically to the first entry from GitHub `ip.txt`.
pub fn apply_remote_server_list(
    host: &mut String,
    port: &mut u16,
    remote: &RemoteServerList,
) -> bool {
    if remote
        .entries
        .iter()
        .any(|entry| entry.host == *host && entry.port == *port)
    {
        return false;
    }
    if let Some(first) = remote.entries.first() {
        *host = first.host.clone();
        *port = first.port;
        return true;
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn http_get_text(start_url: &str, timeout: Duration) -> Result<String, String> {
    let mut current_url = start_url.to_owned();
    for _ in 0..=MAX_HTTP_REDIRECTS {
        let (is_https, host, port, path) = parse_http_url(&current_url)?;
        let raw_response = send_http_request(is_https, &host, port, &path, timeout)?;
        let (status, headers, body) = parse_http_response(&raw_response)?;

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = find_header(&headers, "location") {
                current_url = if location.starts_with("http://") || location.starts_with("https://")
                {
                    location.to_owned()
                } else {
                    let scheme = if is_https { "https" } else { "http" };
                    format!("{scheme}://{host}:{port}{location}")
                };
                continue;
            }
        }

        if status != 200 {
            return Err(format!("HTTP {status} khi tải danh sách máy chủ"));
        }

        let decoded_body = if find_header(&headers, "transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
        {
            decode_chunked(body)?
        } else {
            body.to_vec()
        };

        return String::from_utf8(decoded_body)
            .map_err(|err| format!("UTF-8 không hợp lệ từ {current_url}: {err}"));
    }
    Err(format!("Quá nhiều redirect khi tải {start_url}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_http_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let (is_https, default_port, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, 443u16, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, 80u16, r)
    } else {
        return Err(format!("URL không hỗ trợ (chỉ http/https): {url}"));
    };

    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("Thiếu host trong URL: {url}"));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => {
            let port = p
                .parse::<u16>()
                .map_err(|_| format!("Cổng URL không hợp lệ: {url}"))?;
            (h.to_owned(), port)
        }
        _ => (authority.to_owned(), default_port),
    };

    Ok((is_https, host, port, path.to_owned()))
}

#[cfg(not(target_arch = "wasm32"))]
fn send_http_request(
    is_https: bool,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|_| "Không phân giải được máy chủ cập nhật danh sách.".to_owned())?
        .collect();
    if addrs.is_empty() {
        return Err("Không tìm thấy máy chủ cập nhật danh sách.".to_owned());
    }

    let mut tcp_opt = None;
    for addr in addrs {
        if let Ok(stream) = TcpStream::connect_timeout(&addr, timeout) {
            tcp_opt = Some(stream);
            break;
        }
    }
    let tcp = tcp_opt
        .ok_or_else(|| "Không thể kết nối tới máy chủ cập nhật danh sách.".to_owned())?;
    let _ = tcp.set_read_timeout(Some(timeout));
    let _ = tcp.set_write_timeout(Some(timeout));

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: NroChill-Client/1.0\r\nAccept: text/plain, */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"
    );

    if is_https {
        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|err| format!("Lỗi cấu hình TLS: {err}"))?
            .with_root_certificates(root_store)
            .with_no_client_auth();

        let server_name = rustls::pki_types::ServerName::try_from(host.to_owned())
            .map_err(|_| format!("Tên miền TLS không hợp lệ: {host}"))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|err| format!("Lỗi khởi tạo kết nối TLS: {err}"))?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        tls.write_all(request.as_bytes())
            .map_err(|err| format!("Lỗi gửi HTTPS request: {err}"))?;
        let _ = tls.flush();
        read_bounded(&mut tls, MAX_REMOTE_BODY_BYTES)
    } else {
        let mut stream = tcp;
        stream
            .write_all(request.as_bytes())
            .map_err(|err| format!("Lỗi gửi HTTP request: {err}"))?;
        let _ = stream.flush();
        read_bounded(&mut stream, MAX_REMOTE_BODY_BYTES)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_bounded<R: Read>(reader: &mut R, limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let remaining = limit.saturating_sub(out.len());
                if remaining == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n.min(remaining)]);
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                ) && !out.is_empty() =>
            {
                // Some TLS servers close TCP without TLS close_notify after full HTTP response.
                break;
            }
            Err(err) => return Err(format!("Lỗi đọc phản hồi HTTP: {err}")),
        }
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<(String, String)>, &[u8]), String> {
    let (header_bytes, body) = if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        (&raw[..pos], &raw[pos + 4..])
    } else if let Some(pos) = raw.windows(2).position(|w| w == b"\n\n") {
        (&raw[..pos], &raw[pos + 2..])
    } else {
        return Err("Phản hồi HTTP không hợp lệ (thiếu header)".to_owned());
    };

    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|_| "Header HTTP không phải UTF-8".to_owned())?;
    let mut lines = header_str.lines();
    let status_line = lines.next().ok_or_else(|| "Thiếu status line HTTP".to_owned())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Status line HTTP không hợp lệ: {status_line}"))?;

    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
    }
    Ok((status, headers, body))
}

#[cfg(not(target_arch = "wasm32"))]
fn find_header<'a>(headers: &'a [(String, String)], key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while !input.is_empty() {
        let Some(crlf) = input.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&input[..crlf])
            .map_err(|_| "Chunk size HTTP không hợp lệ".to_owned())?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("Chunk size hex không hợp lệ: {size_hex}"))?;
        input = &input[crlf + 2..];
        if chunk_len == 0 {
            break;
        }
        if input.len() < chunk_len {
            out.extend_from_slice(input);
            break;
        }
        out.extend_from_slice(&input[..chunk_len]);
        input = &input[chunk_len..];
        if input.starts_with(b"\r\n") {
            input = &input[2..];
        }
    }
    Ok(out)
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let idx = json.find(&pattern)?;
    let rest = &json[idx + pattern.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in after_colon[1..].chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let pattern = format!("\"{key}\"");
    let idx = json.find(&pattern)?;
    let rest = &json[idx + pattern.len()..];
    let colon = rest.find(':')?;
    let digits: String = rest[colon + 1..]
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_endpoint_matches_csharp_wide_stats_smoke() {
        let mut host = "cached.invalid".to_owned();
        let mut port = 14445;
        let args = [
            "client",
            "--server-host",
            "127.0.0.1",
            "--server-port",
            "14446",
        ]
        .map(str::to_owned);
        apply_cli_endpoint(&args, &mut host, &mut port).unwrap();
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, 14446);
    }

    #[test]
    fn cli_endpoint_rejects_missing_or_invalid_values() {
        let mut host = "127.0.0.1".to_owned();
        let mut port = 14445;
        let missing = ["client", "--server-host", "--server-port", "14446"].map(str::to_owned);
        assert!(apply_cli_endpoint(&missing, &mut host, &mut port).is_err());
        let bad_port = ["client", "--server-port", "0"].map(str::to_owned);
        assert!(apply_cli_endpoint(&bad_port, &mut host, &mut port).is_err());
    }

    #[test]
    fn release_config_json_parses_and_validates_like_csharp() {
        let json = r#"{
            "serverName": "Nro Chill",
            "serverHost": "192.168.1.10",
            "serverPort": 14445,
            "websiteUrl": "https://example.com",
            "serverListUrl": "https://github.com/TQCuong241/raw-ip-nro/blob/main/ip.txt"
        }"#;
        let cfg = parse_release_config_json(json).unwrap();
        assert_eq!(cfg.server_name, "Nro Chill");
        assert_eq!(cfg.server_host, "192.168.1.10");
        assert_eq!(cfg.server_port, 14445);
        assert_eq!(cfg.website_url, "https://example.com");
        assert_eq!(
            resolve_remote_server_list_url(Some(&cfg)).as_deref(),
            Some("https://raw.githubusercontent.com/TQCuong241/raw-ip-nro/main/ip.txt")
        );

        let bad_port = r#"{"serverPort": 40000}"#;
        assert!(parse_release_config_json(bad_port).is_err());
    }

    #[test]
    fn remote_server_list_parses_nro_and_simple_formats() {
        let parsed = parse_remote_server_list("\u{feff}Ngọc rồng Chill:103.50.10.20:14445:0,0,0\r\n")
            .unwrap();
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].name, "Ngọc rồng Chill");
        assert_eq!(parsed.entries[0].host, "103.50.10.20");
        assert_eq!(parsed.entries[0].port, 14445);
        assert_eq!(
            parsed.server_list_line,
            "Ngọc rồng Chill:103.50.10.20:14445:0,0,0"
        );

        let multi = parse_remote_server_list(
            "SV1:103.1.1.1:14445:0,SV2:play.chill.vn:14446:0,0,0",
        )
        .unwrap();
        assert_eq!(multi.entries.len(), 2);
        assert_eq!(multi.entries[1].host, "play.chill.vn");
        assert_eq!(multi.entries[1].port, 14446);

        let simple = parse_remote_server_list("103.9.8.7:14449").unwrap();
        assert_eq!(simple.entries[0].host, "103.9.8.7");
        assert_eq!(simple.entries[0].port, 14449);

        let bare = parse_remote_server_list("play.nrochill.vn").unwrap();
        assert_eq!(bare.entries[0].host, "play.nrochill.vn");
        assert_eq!(bare.entries[0].port, 14445);
    }

    #[test]
    fn apply_remote_switches_when_old_ip_not_in_list_and_keeps_valid_choice() {
        let remote = parse_remote_server_list(
            "SV1:103.1.1.1:14445:0,SV2:103.2.2.2:14446:0,0,0",
        )
        .unwrap();
        let mut host = "127.0.0.1".to_owned();
        let mut port = 14445;
        assert!(apply_remote_server_list(&mut host, &mut port, &remote));
        assert_eq!(host, "103.1.1.1");
        assert_eq!(port, 14445);

        host = "103.2.2.2".to_owned();
        port = 14446;
        assert!(!apply_remote_server_list(&mut host, &mut port, &remote));
        assert_eq!(host, "103.2.2.2");
    }

    #[test]
    fn decode_chunked_handles_standard_chunks() {
        let body = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(body).unwrap(), b"hello world");
    }

    #[test]
    fn pinned_remote_url_decodes_to_expected_raw_github_endpoint() {
        let decoded = pinned_remote_server_list_url();
        assert_eq!(
            decoded,
            "https://raw.githubusercontent.com/TQCuong241/raw-ip-nro/main/ip.txt"
        );
        assert_eq!(
            resolve_remote_server_list_url(None).as_deref(),
            Some(decoded.as_str())
        );
    }

    #[test]
    fn local_and_test_cli_flags_override_endpoint_to_localhost() {
        for flag in ["--local", "--test"] {
            let mut host = "103.50.10.20".to_owned();
            let mut port = 15555;
            let args = ["client", flag].map(str::to_owned);
            assert!(is_local_test_flag(&args));
            assert!(has_cli_server_override(&args));
            apply_cli_endpoint(&args, &mut host, &mut port).unwrap();
            assert_eq!(host, LOCAL_TEST_HOST);
            assert_eq!(port, LOCAL_TEST_PORT);
        }

        // Explicit --server-port still overrides the default local port
        let mut host = "103.50.10.20".to_owned();
        let mut port = 15555;
        let args = ["client", "--local", "--server-port", "14446"].map(str::to_owned);
        apply_cli_endpoint(&args, &mut host, &mut port).unwrap();
        assert_eq!(host, LOCAL_TEST_HOST);
        assert_eq!(port, 14446);
    }
}
