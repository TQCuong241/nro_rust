use std::collections::BTreeMap;
use std::sync::OnceLock;
use crate::web_fs as fs;
use std::path::{Path, PathBuf};

static RMS_BASE_DIR: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct SavedClientConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub zoom_level: u8,
}

impl Default for SavedClientConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 14_445,
            username: String::new(),
            password: String::new(),
            zoom_level: 2,
        }
    }
}

/// Configures the RMS cache root directory (e.g. from `--cache-dir`) before first use.
pub fn configure_rms_dir(dir: impl Into<PathBuf>) {
    let path = dir.into();
    let _ = fs::create_dir_all(&path);
    let _ = RMS_BASE_DIR.set(path);
}

pub fn rms_base_dir() -> PathBuf {
    RMS_BASE_DIR
        .get_or_init(|| {
            #[cfg(target_os = "android")]
            {
                if let Ok(home) = std::env::var("HOME") {
                    let dir = PathBuf::from(home).join("rms_cache");
                    if fs::create_dir_all(&dir).is_ok() {
                        return dir;
                    }
                }
                let app_dir = PathBuf::from("/data/data/com.cuongbro.nrochill/files/rms_cache");
                if fs::create_dir_all(&app_dir).is_ok() {
                    return app_dir;
                }
                let tmp = std::env::temp_dir().join("cuongbro_rms_cache");
                let _ = fs::create_dir_all(&tmp);
                tmp
            }
            #[cfg(not(target_os = "android"))]
            {
                let dir = PathBuf::from("rms_cache");
                let _ = fs::create_dir_all(&dir);
                dir
            }
        })
        .clone()
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // On Windows, `rename` can fail if destination exists and is locked briefly;
            // fall back to direct write and clean up `.tmp`.
            let res = fs::write(path, bytes);
            let _ = fs::remove_file(&tmp);
            res
        }
    }
}

fn config_file_path() -> PathBuf {
    rms_base_dir().join("client_config.txt")
}

pub fn load_mobile_mode() -> bool {
    let default_mobile = cfg!(any(target_os = "android", target_os = "ios"));
    let path = rms_base_dir().join("mobile_mode.txt");
    match fs::read_to_string(path) {
        Ok(raw) => matches!(raw.trim(), "1" | "true" | "on"),
        Err(_) => default_mobile,
    }
}

pub fn save_mobile_mode(enabled: bool) {
    let path = rms_base_dir().join("mobile_mode.txt");
    let _ = atomic_write(&path, if enabled { b"1\n" } else { b"0\n" });
}

const ENDPOINT_OBF_KEY: &[u8] = b"NroChill#EpKey91";

fn encode_endpoint_token(host: &str, port: u16) -> String {
    let plain = format!("{host}:{port}");
    let mut out = String::with_capacity(plain.len() * 2);
    for (i, b) in plain.as_bytes().iter().enumerate() {
        let masked = b ^ ENDPOINT_OBF_KEY[i % ENDPOINT_OBF_KEY.len()] ^ ((i as u8).wrapping_mul(17));
        use std::fmt::Write;
        let _ = write!(&mut out, "{masked:02x}");
    }
    out
}

fn decode_endpoint_token(hex: &str) -> Option<(String, u16)> {
    let trimmed = hex.trim();
    if trimmed.is_empty() || trimmed.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(trimmed.len() / 2);
    for (i, pair) in trimmed.as_bytes().chunks_exact(2).enumerate() {
        let s = std::str::from_utf8(pair).ok()?;
        let masked = u8::from_str_radix(s, 16).ok()?;
        let plain =
            masked ^ ENDPOINT_OBF_KEY[i % ENDPOINT_OBF_KEY.len()] ^ ((i as u8).wrapping_mul(17));
        bytes.push(plain);
    }
    let text = String::from_utf8(bytes).ok()?;
    let (host, port_str) = text.rsplit_once(':')?;
    let host = host.trim();
    let port = port_str.trim().parse::<u16>().ok().filter(|p| *p > 0)?;
    (!host.is_empty()).then(|| (host.to_owned(), port))
}

fn format_client_config(cfg: &SavedClientConfig) -> String {
    let sanitize = |s: &str| s.replace(['\r', '\n'], "");
    let ep = encode_endpoint_token(&sanitize(&cfg.host), cfg.port);
    format!(
        "endpoint={ep}\nusername={}\npassword={}\nzoom={}\n",
        sanitize(&cfg.username),
        sanitize(&cfg.password),
        cfg.zoom_level
    )
}

fn parse_client_config(raw: &str) -> SavedClientConfig {
    let mut cfg = SavedClientConfig::default();
    for line in raw.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v_no_cr = v.strip_suffix('\r').unwrap_or(v);
        match k.trim() {
            "endpoint" => {
                if let Some((host, port)) = decode_endpoint_token(v_no_cr) {
                    cfg.host = host;
                    cfg.port = port;
                }
            }
            "host" if !v_no_cr.trim().is_empty() => cfg.host = v_no_cr.trim().to_owned(),
            "port" => {
                if let Ok(p) = v_no_cr.trim().parse::<u16>() {
                    cfg.port = p;
                }
            }
            "username" => cfg.username = v_no_cr.to_owned(),
            "password" => cfg.password = v_no_cr.to_owned(),
            "zoom" => {
                if let Ok(z) = v_no_cr.trim().parse::<u8>() {
                    cfg.zoom_level = z.clamp(1, 4);
                }
            }
            _ => {}
        }
    }
    cfg
}

#[must_use]
pub fn load_saved_config() -> SavedClientConfig {
    let Ok(raw) = fs::read_to_string(config_file_path()) else {
        return SavedClientConfig::default();
    };
    parse_client_config(&raw)
}

pub fn save_client_config(cfg: &SavedClientConfig) {
    let content = format_client_config(cfg);
    let _ = atomic_write(&config_file_path(), content.as_bytes());
}

fn guest_accounts_path() -> PathBuf {
    config_file_path().with_file_name("guest_accounts.txt")
}

fn parse_guest_accounts(raw: &str) -> BTreeMap<String, String> {
    raw.lines()
        .filter_map(|line| {
            let (endpoint, username) = line.split_once('=')?;
            (!endpoint.is_empty() && !username.is_empty())
                .then(|| (endpoint.to_owned(), username.to_owned()))
        })
        .collect()
}

fn guest_endpoint_key(host: &str, port: u16) -> String {
    format!("ep_{}", encode_endpoint_token(host, port))
}

pub fn load_guest_username(host: &str, port: u16) -> String {
    let raw = fs::read_to_string(guest_accounts_path()).unwrap_or_default();
    let mut accounts = parse_guest_accounts(&raw);
    accounts
        .remove(&guest_endpoint_key(host, port))
        .or_else(|| accounts.remove(&format!("{host}:{port}")))
        .unwrap_or_default()
}

pub fn save_guest_username(host: &str, port: u16, username: &str) {
    let legacy_key = format!("{host}:{port}");
    if username.is_empty()
        || username.contains(['\r', '\n'])
        || legacy_key.contains(['\r', '\n', '='])
    {
        return;
    }
    let path = guest_accounts_path();
    let mut accounts = parse_guest_accounts(&fs::read_to_string(&path).unwrap_or_default());
    accounts.remove(&legacy_key);
    accounts.insert(guest_endpoint_key(host, port), username.to_owned());
    let content = accounts
        .into_iter()
        .map(|(endpoint, username)| format!("{endpoint}={username}\n"))
        .collect::<String>();
    let _ = atomic_write(&path, content.as_bytes());
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SavedAccount {
    pub username: String,
    pub password: String,
    pub server_name: String,
    pub host: String,
    pub port: u16,
}

fn encode_accounts(accounts: &[SavedAccount]) -> Result<Vec<u8>, nro_protocol::ProtocolError> {
    let mut writer = nro_protocol::MessageWriter::with_capacity(accounts.len().min(1000) * 48 + 4);
    writer.write_u8(1);
    writer.write_u16(accounts.len().min(1000) as u16);
    for account in accounts.iter().take(1000) {
        writer.write_utf(&account.username)?;
        writer.write_utf(&account.password)?;
        writer.write_utf(&account.server_name)?;
        writer.write_utf(&account.host)?;
        writer.write_u16(account.port);
    }
    Ok(writer.into_message(0).payload.to_vec())
}

fn decode_accounts(bytes: &[u8]) -> Result<Vec<SavedAccount>, nro_protocol::ProtocolError> {
    let mut reader = nro_protocol::MessageReader::new(bytes);
    if reader.read_u8()? != 1 {
        return Ok(Vec::new());
    }
    let count = usize::from(reader.read_u16()?.min(1000));
    let mut accounts = Vec::with_capacity(count.min(reader.remaining() / 10));
    for _ in 0..count {
        accounts.push(SavedAccount {
            username: reader.read_utf()?,
            password: reader.read_utf()?,
            server_name: reader.read_utf()?,
            host: reader.read_utf()?,
            port: reader.read_u16()?,
        });
    }
    Ok(accounts)
}

pub fn load_accounts() -> Vec<SavedAccount> {
    fs::read(config_file_path().with_file_name("accounts.bin"))
        .ok()
        .and_then(|bytes| decode_accounts(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_accounts(accounts: &[SavedAccount]) {
    if let Ok(bytes) = encode_accounts(accounts) {
        let _ = atomic_write(&config_file_path().with_file_name("accounts.bin"), &bytes);
    }
}

pub fn load_low_graphics() -> bool {
    fs::read_to_string(config_file_path().with_file_name("low_graphics.txt"))
        .is_ok_and(|value| value.trim() == "1")
}

pub fn save_low_graphics(enabled: bool) {
    let _ = atomic_write(
        &config_file_path().with_file_name("low_graphics.txt"),
        if enabled { b"1" } else { b"0" },
    );
}

pub fn load_sound_enabled() -> bool {
    let path = config_file_path().with_file_name("is_play_sound.txt");
    match fs::read_to_string(path) {
        Ok(value) => value.trim() == "1",
        Err(_) => true,
    }
}

pub fn save_sound_enabled(enabled: bool) {
    let _ = atomic_write(
        &config_file_path().with_file_name("is_play_sound.txt"),
        if enabled { b"1" } else { b"0" },
    );
}

pub fn parse_mod_prefs(raw: &str, cfg: &mut crate::state::ModConfig) {
    for line in raw.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let b = v.trim() == "1";
        match k.trim() {
            "dich_chuyen_pem" => cfg.dich_chuyen_pem = b,
            "pick_only_mine" => cfg.pick_only_mine = b,
            "avoid_super_mob" => cfg.avoid_super_mob = b,
            "cross_terrain" => cfg.cross_terrain = b,
            "grid_inventory" => cfg.grid_inventory = b,
            "classic_menu" => cfg.classic_menu = b,
            "show_boss_notify" => cfg.show_boss_notify = b,
            "show_world_chat" => cfg.show_world_chat = b,
            "show_zone_chars" => cfg.show_zone_chars = b,
            "show_boss_line" => cfg.show_boss_line = b,
            "hide_background" => cfg.hide_background = b,
            "hide_other_players" => cfg.hide_other_players = b,
            "reduce_effects" => cfg.reduce_effects = b,
            "enhanced_combat_fx" => cfg.enhanced_combat_fx = b,
            "show_fps" => cfg.show_fps = b,
            "auto_reconnect" => cfg.auto_reconnect = b,
            "auto_skill_rotation" => cfg.auto_skill_rotation = b,
            "auto_dodge_boss" => cfg.auto_dodge_boss = b,
            "show_farm_hud" => cfg.show_farm_hud = b,
            "auto_revive_mode" => {
                if let Ok(mode) = v.trim().parse::<u8>() {
                    cfg.auto_revive_mode = mode.min(2);
                    cfg.auto_revive = cfg.auto_revive_mode > 0;
                }
            }
            "bgm_volume" => {
                if let Ok(vol) = v.trim().parse::<u8>() {
                    cfg.bgm_volume = vol.min(100);
                }
            }
            "sfx_volume" => {
                if let Ok(vol) = v.trim().parse::<u8>() {
                    cfg.sfx_volume = vol.min(100);
                }
            }
            "auto_bean_hp" => {
                if let Ok(pct) = v.trim().parse::<u8>() {
                    cfg.auto_bean_hp_percent = pct.min(95);
                }
            }
            "auto_bean_mp" => {
                if let Ok(pct) = v.trim().parse::<u8>() {
                    cfg.auto_bean_mp_percent = pct.min(95);
                }
            }
            "auto_discard_god_items" => cfg.auto_discard_god_items = b,
            "auto_discard_sets" => {
                cfg.auto_discard_sets = v
                    .split(',')
                    .filter_map(|id| id.trim().parse::<u16>().ok())
                    .filter(|id| {
                        crate::auto_items::DISCARD_ACTIVATION_SETS
                            .iter()
                            .any(|(ids, _)| ids[0] == *id)
                    })
                    .collect();
            }
            "auto_discard_existing_bag" => cfg.auto_discard_existing_bag = b,
            "auto_empty_zone" => cfg.auto_empty_zone = b,
            "auto_harvest_beans" => cfg.auto_harvest_beans = b,
            "auto_donate_beans" => cfg.auto_donate_beans = b,
            "auto_attack_on_pet_call" => cfg.auto_attack_on_pet_call = b,
            "auto_store_vip_to_box" => cfg.auto_store_vip_to_box = b,
            "auto_sell_trash_under_4star" => cfg.auto_sell_trash_under_4star = b,
            "pick_mob_vuot_dia_hinh" => cfg.pick_mob.vuot_dia_hinh = b,
            "pick_mob_limit_times" => cfg.pick_mob.is_limit_times_pick_item = b,
            "pick_mob_max_pick_times" => {
                if let Ok(limit) = v.trim().parse::<u8>() {
                    cfg.pick_mob.times_auto_pick_item_max = limit;
                }
            }
            _ => {}
        }
    }
}

pub fn format_mod_prefs(cfg: &crate::state::ModConfig) -> String {
    let flag = |v: bool| if v { "1" } else { "0" };
    let mut prefs = format!(
        "dich_chuyen_pem={}\npick_only_mine={}\navoid_super_mob={}\ncross_terrain={}\ngrid_inventory={}\nclassic_menu={}\nshow_boss_notify={}\nshow_world_chat={}\nshow_zone_chars={}\nshow_boss_line={}\nhide_background={}\nhide_other_players={}\nreduce_effects={}\nenhanced_combat_fx={}\nshow_fps={}\nauto_reconnect={}\nauto_skill_rotation={}\nauto_dodge_boss={}\nshow_farm_hud={}\nauto_revive_mode={}\nbgm_volume={}\nsfx_volume={}\nauto_bean_hp={}\nauto_bean_mp={}\nauto_discard_god_items={}\nauto_discard_existing_bag={}\nauto_empty_zone={}\nauto_harvest_beans={}\nauto_donate_beans={}\nauto_attack_on_pet_call={}\nauto_store_vip_to_box={}\nauto_sell_trash_under_4star={}\npick_mob_vuot_dia_hinh={}\npick_mob_limit_times={}\npick_mob_max_pick_times={}\n",
        flag(cfg.dich_chuyen_pem),
        flag(cfg.pick_only_mine),
        flag(cfg.avoid_super_mob),
        flag(cfg.cross_terrain),
        flag(cfg.grid_inventory),
        flag(cfg.classic_menu),
        flag(cfg.show_boss_notify),
        flag(cfg.show_world_chat),
        flag(cfg.show_zone_chars),
        flag(cfg.show_boss_line),
        flag(cfg.hide_background),
        flag(cfg.hide_other_players),
        flag(cfg.reduce_effects),
        flag(cfg.enhanced_combat_fx),
        flag(cfg.show_fps),
        flag(cfg.auto_reconnect),
        flag(cfg.auto_skill_rotation),
        flag(cfg.auto_dodge_boss),
        flag(cfg.show_farm_hud),
        cfg.auto_revive_mode,
        cfg.bgm_volume,
        cfg.sfx_volume,
        cfg.auto_bean_hp_percent,
        cfg.auto_bean_mp_percent,
        flag(cfg.auto_discard_god_items),
        flag(cfg.auto_discard_existing_bag),
        flag(cfg.auto_empty_zone),
        flag(cfg.auto_harvest_beans),
        flag(cfg.auto_donate_beans),
        flag(cfg.auto_attack_on_pet_call),
        flag(cfg.auto_store_vip_to_box),
        flag(cfg.auto_sell_trash_under_4star),
        flag(cfg.pick_mob.vuot_dia_hinh),
        flag(cfg.pick_mob.is_limit_times_pick_item),
        cfg.pick_mob.times_auto_pick_item_max,
    );
    use std::fmt::Write as _;
    let sets = cfg
        .auto_discard_sets
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let _ = writeln!(prefs, "auto_discard_sets={sets}");
    prefs
}

pub fn load_mod_prefs(cfg: &mut crate::state::ModConfig) {
    let Ok(raw) = fs::read_to_string(config_file_path().with_file_name("mod_prefs.txt")) else {
        return;
    };
    parse_mod_prefs(&raw, cfg);
}

pub fn save_mod_prefs(cfg: &crate::state::ModConfig) {
    #[cfg(test)]
    {
        let _ = cfg;
        return;
    }
    #[cfg(not(test))]
    {
        let content = format_mod_prefs(cfg);
        let _ = atomic_write(
            &config_file_path().with_file_name("mod_prefs.txt"),
            content.as_bytes(),
        );
    }
}

pub fn clear_all_in(dir: &std::path::Path) {
    if fs::is_dir(dir) {
        let _ = fs::remove_dir_all(dir);
    }
    let _ = fs::create_dir_all(dir);
}

pub fn clear_all() {
    clear_all_in(&rms_base_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_all_in_removes_cached_files_and_subdirectories() {
        let root =
            std::env::temp_dir().join(format!("cuongbro_rms_clear_test_{}", std::process::id()));
        let nested = root.join("server_a").join("res");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("client_config.txt"), "host=127.0.0.1\n").unwrap();
        fs::write(nested.join("x2_icon_1.png"), b"png").unwrap();

        clear_all_in(&root);

        assert!(root.is_dir());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn guest_accounts_are_separate_for_each_endpoint() {
        let accounts = parse_guest_accounts(
            "a.test:14445=guest-a\nb.test:14445=guest-b\na.test:14446=guest-c\ninvalid\nempty=\n",
        );
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts["a.test:14445"], "guest-a");
        assert_eq!(accounts["a.test:14446"], "guest-c");
    }

    #[test]
    fn account_manager_storage_roundtrips_unicode_and_delimiters_without_config_writes() {
        let accounts = vec![SavedAccount {
            username: "test=user".to_owned(),
            password: "test\npass=123".to_owned(),
            server_name: "Ngọc Rồng Chill".to_owned(),
            host: "localhost".to_owned(),
            port: 14445,
        }];
        assert_eq!(
            decode_accounts(&encode_accounts(&accounts).unwrap()).unwrap(),
            accounts
        );
        assert!(decode_accounts(&[1, 0, 1]).is_err());
        assert!(decode_accounts(&[2]).unwrap().is_empty());
    }

    #[test]
    fn mod_prefs_format_and_parse_roundtrips_all_flags_and_clamps_percentages() {
        let mut src = crate::state::ModConfig::default();
        src.show_boss_line = true;
        src.classic_menu = true;
        src.hide_background = true;
        src.hide_other_players = true;
        src.reduce_effects = true;
        src.enhanced_combat_fx = false;
        src.show_fps = true;
        src.auto_reconnect = false;
        src.auto_skill_rotation = true;
        src.auto_dodge_boss = true;
        src.show_farm_hud = true;
        src.auto_revive_mode = 1;
        src.bgm_volume = 40;
        src.sfx_volume = 60;
        src.auto_bean_hp_percent = 35;
        src.auto_bean_mp_percent = 40;
        src.pick_mob.vuot_dia_hinh = false;
        src.pick_mob.is_limit_times_pick_item = false;
        src.pick_mob.times_auto_pick_item_max = 5;

        let encoded = format_mod_prefs(&src);
        let mut dst = crate::state::ModConfig::default();
        parse_mod_prefs(&encoded, &mut dst);

        assert!(dst.show_boss_line);
        assert!(dst.classic_menu);
        assert!(dst.hide_background);
        assert!(dst.hide_other_players);
        assert!(dst.reduce_effects);
        assert!(!dst.enhanced_combat_fx);
        assert!(dst.show_fps);
        assert!(!dst.auto_reconnect);
        assert!(dst.auto_skill_rotation);
        assert!(dst.auto_dodge_boss);
        assert!(dst.show_farm_hud);
        assert_eq!(dst.auto_revive_mode, 1);
        assert!(dst.auto_revive);
        assert_eq!(dst.bgm_volume, 40);
        assert_eq!(dst.sfx_volume, 60);
        assert_eq!(dst.auto_bean_hp_percent, 35);
        assert_eq!(dst.auto_bean_mp_percent, 40);
        assert!(!dst.pick_mob.vuot_dia_hinh);
        assert!(!dst.pick_mob.is_limit_times_pick_item);
        assert_eq!(dst.pick_mob.times_auto_pick_item_max, 5);

        parse_mod_prefs("auto_bean_hp=250\nauto_bean_mp=120\n", &mut dst);
        assert_eq!(dst.auto_bean_hp_percent, 95);
        assert_eq!(dst.auto_bean_mp_percent, 95);
    }

    #[test]
    fn saved_client_config_obfuscates_endpoint_and_keeps_legacy_read_compat() {
        let src = SavedClientConfig {
            host: "secret.vps.example".to_owned(),
            port: 15148,
            username: "brocuong".to_owned(),
            password: "pw".to_owned(),
            zoom_level: 2,
        };
        let encoded = format_client_config(&src);
        assert!(!encoded.contains("secret.vps.example"));
        assert!(!encoded.contains("15148"));
        assert!(!encoded.contains("host="));
        assert!(!encoded.contains("port="));

        let parsed = parse_client_config(&encoded);
        assert_eq!(parsed.host, "secret.vps.example");
        assert_eq!(parsed.port, 15148);
        assert_eq!(parsed.username, "brocuong");
        assert_eq!(parsed.password, "pw");
        assert_eq!(parsed.zoom_level, 2);

        let legacy = parse_client_config("host=127.0.0.1\nport=14445\nusername=old\n");
        assert_eq!(legacy.host, "127.0.0.1");
        assert_eq!(legacy.port, 14445);
        assert_eq!(legacy.username, "old");
    }
}
