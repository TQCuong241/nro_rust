use nro_network::ServerConfig;
use nro_services::GameVersions;
use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::PathBuf,
    time::Duration,
};

pub const DEFAULT_SERVER_NAME: &str = "Ngọc Rồng Chill";
pub const GAME_AUTHOR: &str = "Cường Bro";

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub server_name: String,
    pub bind_addr: SocketAddr,
    pub advertised_addr: AdvertisedAddress,
    pub data_directory: PathBuf,
    pub max_connections: usize,
    pub max_connections_per_ip: usize,
    pub max_payload: usize,
    pub outbound_queue_capacity: usize,
    pub max_outbound_bytes: usize,
    pub network_timeout: Duration,
    pub network_io_workers: usize,
    pub network_handler_workers: usize,
    pub network_handler_queue_capacity: usize,
    pub world_tick: Duration,
    pub world_queue_capacity: usize,
    pub content_tick: Duration,
    pub autosave_interval: Duration,
    pub exp_rate: u16,
    pub runtime_rates: Option<crate::system_config::RuntimeRates>,
    pub clan: crate::clan_progression::ClanConfig,
    pub features: FeatureConfig,
    pub test_game: nro_services::test_game::TestGameConfig,
    pub chill_coin_drop_percent: u8,
    pub mob_farm_mongodb: bool,
    pub boss_spawn_ids: Vec<i32>,
    pub boss_spawn_all: bool,
    pub boss_events_enabled: bool,
    pub mabu_battle_enabled: bool,
    pub game_versions: GameVersions,
    pub persistence: PersistenceConfig,
    pub mongodb_uri: String,
    pub mongodb_database: String,
    pub max_connect_rate_per_ip: Option<usize>,
    pub max_packets_per_sec: Option<usize>,
    pub packet_flood_burst: Option<usize>,
    pub trusted_proxies: HashSet<IpAddr>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdvertisedAddress {
    host: String,
    port: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdvertisedAddressParseError;

impl fmt::Display for AdvertisedAddressParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("expected a DNS hostname or IPv4 address followed by a non-zero port")
    }
}

impl std::error::Error for AdvertisedAddressParseError {}

impl AdvertisedAddress {
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }
}

impl fmt::Display for AdvertisedAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.host, self.port)
    }
}

impl std::str::FromStr for AdvertisedAddress {
    type Err = AdvertisedAddressParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (host, port) = value.rsplit_once(':').ok_or(AdvertisedAddressParseError)?;
        let port = port
            .parse::<u16>()
            .map_err(|_| AdvertisedAddressParseError)?;
        if port == 0 || !valid_advertised_host(host) {
            return Err(AdvertisedAddressParseError);
        }
        Ok(Self {
            host: host.to_owned(),
            port,
        })
    }
}

fn valid_advertised_host(host: &str) -> bool {
    if host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    if host.is_empty() || host.len() > 253 || !host.is_ascii() {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            && label
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_alphanumeric)
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

#[derive(Clone, Copy, Debug)]
pub struct FeatureConfig {
    pub combat: bool,
    pub content: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PersistenceConfig {
    pub apply_migrations: bool,
    pub use_mongodb: bool,
    pub allow_ephemeral: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let (file_props, mut runtime_rates, clan) = load_configuration_files()?;

        let get_val = |env_key: &str, prop_key: &str| -> Option<String> {
            value(env_key).or_else(|| file_props.get(prop_key).cloned())
        };

        let server_name = get_val("NRO_SERVER_NAME", "server.name")
            .unwrap_or_else(|| DEFAULT_SERVER_NAME.to_owned());

        let host = get_val("NRO_BIND_HOST", "server.ip").unwrap_or_else(|| "0.0.0.0".to_owned());
        let port = get_val("NRO_BIND_PORT", "server.port").unwrap_or_else(|| "14445".to_owned());
        let bind_str = format!("{host}:{port}");
        let bind_addr: SocketAddr = parse("server.ip/port", &bind_str)?;

        let adv_host = get_val("NRO_ADVERTISED_HOST", "server.advertised_host")
            .unwrap_or_else(|| "127.0.0.1".to_owned());
        let adv_str = format!("{adv_host}:{port}");
        let advertised_addr: AdvertisedAddress = parse("server.advertised_host/port", &adv_str)?;

        let data_dir_str =
            get_val("NRO_DATA_DIR", "server.data_directory").unwrap_or_else(|| "data".to_owned());
        let data_directory = resolve_data_directory(&data_dir_str);

        let exp_rate_str =
            get_val("NRO_EXP_RATE", "server.exp_rate").unwrap_or_else(|| "1".to_owned());
        let exp_rate: u16 = parse("server.exp_rate", &exp_rate_str)?;
        if let Some(rates) = &mut runtime_rates {
            rates.tnsm = exp_rate;
        }

        let max_conn_str = get_val("NRO_MAX_CONNECTIONS", "server.max_connections")
            .unwrap_or_else(|| "2048".to_owned());
        let max_connections: usize = parse("server.max_connections", &max_conn_str)?;

        let max_conn_ip_str = get_val(
            "NRO_MAX_CONNECTIONS_PER_IP",
            "server.max_connections_per_ip",
        )
        .unwrap_or_else(|| "64".to_owned());
        let max_connections_per_ip: usize =
            parse("server.max_connections_per_ip", &max_conn_ip_str)?;
        let available_parallelism =
            std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
        let default_io_workers = (available_parallelism / 2).clamp(2, 4);
        let default_handler_workers = available_parallelism.clamp(4, 16);
        let network_io_workers = parse(
            "server.network_io_workers",
            &get_val("NRO_NETWORK_IO_WORKERS", "server.network_io_workers")
                .unwrap_or_else(|| default_io_workers.to_string()),
        )?;
        let network_handler_workers = parse(
            "server.network_handler_workers",
            &get_val(
                "NRO_NETWORK_HANDLER_WORKERS",
                "server.network_handler_workers",
            )
            .unwrap_or_else(|| default_handler_workers.to_string()),
        )?;
        let network_handler_queue_capacity = parse(
            "server.network_handler_queue_capacity",
            &get_val(
                "NRO_NETWORK_HANDLER_QUEUE_CAPACITY",
                "server.network_handler_queue_capacity",
            )
            .unwrap_or_else(|| "1024".to_owned()),
        )?;
        let world_tick_ms = parse(
            "server.world_tick_ms",
            &get_val("NRO_WORLD_TICK_MS", "server.world_tick_ms")
                .unwrap_or_else(|| "100".to_owned()),
        )?;

        let use_mongodb =
            configured_bool(&file_props, "NRO_USE_MONGODB", "database.use_mongodb", true)?;

        let mongodb_uri = get_val("NRO_MONGODB_URI", "database.mongodb_uri")
            .unwrap_or_else(|| "mongodb://127.0.0.1:27017".to_owned());
        let mongodb_database = get_val("NRO_MONGODB_DATABASE", "database.mongodb_name")
            .unwrap_or_else(|| "nrochill".to_owned());
        let env_boss_spawn_ids = value("NRO_BOSS_SPAWN_IDS");
        let boss_spawn_ids = parse_configured_boss_ids(
            env_boss_spawn_ids.as_deref(),
            file_props.get("server.boss_spawn_ids").map(String::as_str),
        )?;
        let boss_spawn_all =
            configured_bool(&file_props, "NRO_BOSS_SPAWN_ALL", "server.boss_spawn_all", false)?;
        let boss_events_enabled = configured_bool(
            &file_props,
            "NRO_BOSS_EVENTS_ENABLED",
            "server.boss_events_enabled",
            true,
        )?;
        let mabu_battle_enabled = configured_bool(
            &file_props,
            "NRO_MABU_BATTLE_ENABLED",
            "server.mabu_battle_enabled",
            boss_events_enabled,
        )?;
        let max_connect_rate_per_ip = parse_optional_rate(
            get_val(
                "NRO_MAX_CONNECT_RATE_PER_IP",
                "server.max_connect_rate_per_ip",
            )
            .as_deref(),
            30,
        );
        let max_packets_per_sec = parse_optional_rate(
            get_val("NRO_MAX_PACKETS_PER_SEC", "server.max_packets_per_sec").as_deref(),
            80,
        );
        let packet_flood_burst = parse_optional_rate(
            get_val("NRO_PACKET_FLOOD_BURST", "server.packet_flood_burst").as_deref(),
            240,
        );
        let trusted_proxies = parse_trusted_proxies(
            get_val("NRO_TRUSTED_PROXIES", "server.trusted_proxies").as_deref(),
        );

        let test_game = configured_test_game(&file_props)?;
        let mut game_versions = GameVersions {
            data_version: configured_value(
                &file_props,
                "NRO_DATA_VERSION",
                "server.version.data",
                GameVersions::default().data_version,
            )?,
            map_version: configured_value(
                &file_props,
                "NRO_MAP_VERSION",
                "server.version.map",
                GameVersions::default().map_version,
            )?,
            skill_version: configured_value(
                &file_props,
                "NRO_SKILL_VERSION",
                "server.version.skill",
                GameVersions::default().skill_version,
            )?,
            item_version: configured_value(
                &file_props,
                "NRO_ITEM_VERSION",
                "server.version.item",
                GameVersions::default().item_version,
            )?,
            resource_version: configured_value(
                &file_props,
                "NRO_RESOURCE_VERSION",
                "server.version.resource",
                GameVersions::default().resource_version,
            )?,
        };

        if test_game.enabled {
            game_versions.item_version = game_versions.item_version.wrapping_add(1);
        }
        let config = Self {
            server_name,
            bind_addr,
            advertised_addr,
            data_directory,
            max_connections,
            max_connections_per_ip,
            max_payload: configured_value(
                &file_props,
                "NRO_MAX_PAYLOAD",
                "server.max_payload_bytes",
                4 * 1024 * 1024,
            )?,
            outbound_queue_capacity: configured_value(
                &file_props,
                "NRO_OUTBOUND_QUEUE_CAPACITY",
                "server.outbound_queue_capacity",
                2048,
            )?,
            max_outbound_bytes: configured_value(
                &file_props,
                "NRO_MAX_OUTBOUND_BYTES",
                "server.max_outbound_bytes",
                16 * 1024 * 1024,
            )?,
            network_timeout: Duration::from_secs(configured_value(
                &file_props,
                "NRO_NETWORK_TIMEOUT_SECS",
                "server.network_timeout_seconds",
                30,
            )?),
            network_io_workers,
            network_handler_workers,
            network_handler_queue_capacity,
            world_tick: Duration::from_millis(world_tick_ms),
            world_queue_capacity: configured_value(
                &file_props,
                "NRO_WORLD_QUEUE_CAPACITY",
                "server.world_queue_capacity",
                4_096,
            )?,
            content_tick: Duration::from_millis(configured_value(
                &file_props,
                "NRO_CONTENT_TICK_MS",
                "server.content_tick_ms",
                1_000,
            )?),
            autosave_interval: Duration::from_secs(configured_value(
                &file_props,
                "NRO_AUTOSAVE_SECS",
                "server.autosave_interval_seconds",
                90,
            )?),
            exp_rate,
            runtime_rates,
            clan,
            test_game,
            chill_coin_drop_percent: configured_chill_coin_drop_percent(&file_props)?,
            mob_farm_mongodb: configured_bool(
                &file_props,
                "NRO_MOB_FARM_MONGODB",
                "database.mob_farm_mongodb",
                true,
            )?,
            features: FeatureConfig {
                combat: configured_bool(
                    &file_props,
                    "NRO_ENABLE_COMBAT",
                    "server.enable_combat",
                    true,
                )?,
                content: configured_bool(
                    &file_props,
                    "NRO_ENABLE_CONTENT",
                    "server.enable_content",
                    true,
                )?,
            },
            boss_spawn_ids,
            boss_spawn_all,
            boss_events_enabled,
            mabu_battle_enabled,
            persistence: PersistenceConfig {
                apply_migrations: configured_bool(
                    &file_props,
                    "NRO_APPLY_MIGRATIONS",
                    "database.apply_migrations",
                    false,
                )?,
                use_mongodb,
                allow_ephemeral: configured_bool(
                    &file_props,
                    "NRO_ALLOW_EPHEMERAL",
                    "server.persistence.allow_ephemeral",
                    false,
                )?,
            },
            mongodb_uri,
            game_versions,
            mongodb_database,
            max_connect_rate_per_ip,
            max_packets_per_sec,
            packet_flood_burst,
            trusted_proxies,
        };
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        self.clan
            .validate()
            .map_err(|error| ConfigError::InvalidValue {
                name: "clan",
                value: error,
            })?;
        if self.server_name.trim().is_empty() {
            return Err(ConfigError::InvalidValue {
                name: "NRO_SERVER_NAME",
                value: self.server_name.clone(),
            });
        }
        if self.max_connections == 0
            || self.max_connections_per_ip == 0
            || self.max_connections_per_ip > self.max_connections
            || self.max_payload == 0
            || self.outbound_queue_capacity == 0
            || self.max_outbound_bytes == 0
            || self.network_io_workers == 0
            || self.network_handler_workers == 0
            || self.network_handler_queue_capacity == 0
            || self.world_queue_capacity == 0
            || self.world_tick.is_zero()
            || self.content_tick.is_zero()
            || self.autosave_interval.is_zero()
            || self.exp_rate == 0
            || self.test_game.validate().is_err()
            || self.chill_coin_drop_percent > 100
        {
            return Err(ConfigError::InvalidCombination);
        }
        Ok(())
    }

    #[must_use]
    pub fn mongo_config(&self) -> nro_database::MongoConfig {
        nro_database::MongoConfig {
            uri: self.mongodb_uri.clone(),
            database: self.mongodb_database.clone(),
            ..nro_database::MongoConfig::default()
        }
    }

    pub fn load_catalog(&self) -> Result<nro_data::GameCatalog, nro_data::DataError> {
        if self.persistence.use_mongodb {
            let database = nro_database::MongoDatabase::connect(&self.mongo_config())
                .map_err(nro_data::DataError::Database)?;
            database
                .require_transactions()
                .map_err(nro_data::DataError::Database)?;
            nro_data::GameCatalog::from_mongodb(&database)
        } else {
            nro_data::GameCatalog::from_nosql_dir(&self.data_directory)
        }
    }

    #[must_use]
    pub fn network_config(&self) -> ServerConfig {
        ServerConfig {
            bind_addr: self.bind_addr,
            max_connections: self.max_connections,
            max_connections_per_ip: self.max_connections_per_ip,
            max_payload: self.max_payload,
            read_timeout: self.network_timeout,
            write_timeout: self.network_timeout,
            frame_timeout: None,
            accept_poll_interval: Duration::from_millis(10),
            outbound_queue_capacity: self.outbound_queue_capacity,
            max_outbound_bytes_per_session: self.max_outbound_bytes,
            io_worker_threads: self.network_io_workers,
            handler_worker_threads: self.network_handler_workers,
            handler_queue_capacity: self.network_handler_queue_capacity,
            max_connect_rate_per_ip: self.max_connect_rate_per_ip,
            connect_rate_window: Duration::from_secs(10),
            max_packets_per_second: self.max_packets_per_sec,
            packet_flood_burst: self.packet_flood_burst,
            trusted_proxies: self.trusted_proxies.clone(),
        }
    }
}

fn parse_optional_rate(val: Option<&str>, default: usize) -> Option<usize> {
    match val {
        Some("0") | Some("none") | Some("off") | Some("false") => None,
        Some(s) => s.trim().parse::<usize>().ok().or(Some(default)),
        None => Some(default),
    }
}

fn parse_trusted_proxies(val: Option<&str>) -> HashSet<IpAddr> {
    let mut set = HashSet::from([
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ]);
    if let Some(s) = val {
        for part in s.split(',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                if let Ok(ip) = trimmed.parse::<IpAddr>() {
                    set.insert(ip);
                }
            }
        }
    }
    set
}

pub fn load_file_properties() -> Result<HashMap<String, String>, ConfigError> {
    load_configuration_files().map(|(properties, _, _)| properties)
}

fn load_configuration_files() -> Result<
    (
        HashMap<String, String>,
        Option<crate::system_config::RuntimeRates>,
        crate::clan_progression::ClanConfig,
    ),
    ConfigError,
> {
    let system = crate::system_config::SystemConfig::load()?;
    let mut properties = load_properties_file();
    system.apply_properties(&mut properties)?;
    Ok((properties, system.effective_rates()?, system.clan))
}

fn load_properties_file() -> HashMap<String, String> {
    let mut props = HashMap::new();
    let mut candidates = vec![
        PathBuf::from("server.properties"),
        PathBuf::from("config.properties"),
        PathBuf::from("../server.properties"),
    ];
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for ancestor in directory.ancestors().take(4) {
            candidates.push(ancestor.join("server.properties"));
            candidates.push(ancestor.join("config.properties"));
        }
    }

    for path in &candidates {
        if let Ok(content) = fs::read_to_string(path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                    continue;
                }
                if let Some((key, val)) = trimmed.split_once('=') {
                    props.insert(key.trim().to_owned(), val.trim().to_owned());
                }
            }
            break;
        }
    }
    props
}

fn resolve_data_directory(configured: &str) -> PathBuf {
    let configured_path = PathBuf::from(configured);
    if configured_path.is_absolute() && configured_path.exists() {
        return configured_path;
    }

    let mut candidates = vec![
        configured_path.clone(),
        PathBuf::from("data"),
        PathBuf::from("../data"),
        PathBuf::from("../../data"),
    ];
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for ancestor in directory.ancestors().take(4) {
            candidates.push(ancestor.join("data"));
        }
    }

    candidates
        .iter()
        .find(|candidate| has_runtime_data_layout(candidate))
        .cloned()
        .or_else(|| candidates.into_iter().find(|candidate| candidate.is_dir()))
        .unwrap_or(configured_path)
}

fn has_runtime_data_layout(path: &std::path::Path) -> bool {
    path.join("map").join("tile_set_info").is_file()
        && path.join("update_data").join("dart").is_file()
        && path.join("update_data").join("skill").is_file()
}

fn parse_bool_value(
    name: &'static str,
    configured: Option<&str>,
    default: bool,
) -> Result<bool, ConfigError> {
    let Some(configured) = configured else {
        return Ok(default);
    };
    match configured.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Ok(true),
        "0" | "false" | "no" => Ok(false),
        _ => Err(ConfigError::InvalidValue {
            name,
            value: configured.to_owned(),
        }),
    }
}

fn configured_bool(
    properties: &HashMap<String, String>,
    environment_name: &'static str,
    property_name: &'static str,
    default: bool,
) -> Result<bool, ConfigError> {
    if let Some(configured) = value(environment_name) {
        return parse_bool_value(environment_name, Some(&configured), default);
    }
    parse_bool_value(
        property_name,
        properties.get(property_name).map(String::as_str),
        default,
    )
}

fn configured_value<T>(
    properties: &HashMap<String, String>,
    environment_name: &'static str,
    property_name: &'static str,
    default: T,
) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
{
    if let Some(configured) = value(environment_name) {
        return parse(environment_name, &configured);
    }
    properties
        .get(property_name)
        .map_or(Ok(default), |configured| parse(property_name, configured))
}

pub const DEFAULT_BOSS_SPAWN_IDS: &[i32] = &[
    -28,
    -31,
    -37,
    -20,
    -21,
    -22,
    -27,
    -33,
    -29,
    -100,
    -101,
    -102,
    -103,
    -104,
    -105,
    -106,
    -107,
    -108,
    -1,
    -2,
    -203,
    -502,
    -320,
    -321,
    -366,
    crate::roaming_mabu::BOSS_ID,
    crate::custom_world_bosses::VUONG_LAM_BOSS_ID,
    crate::custom_world_bosses::LUFFY_BOSS_ID,
    crate::custom_world_bosses::WORLD_BOSS_100B_ID,
    -241003,
];

fn parse_configured_boss_ids(
    env_raw: Option<&str>,
    property_raw: Option<&str>,
) -> Result<Vec<i32>, ConfigError> {
    if let Some(raw) = env_raw {
        parse_boss_ids_value("NRO_BOSS_SPAWN_IDS", raw)
    } else if let Some(raw) = property_raw {
        parse_boss_ids_value("server.boss_spawn_ids", raw)
    } else {
        Ok(DEFAULT_BOSS_SPAWN_IDS.to_vec())
    }
}

fn parse_boss_ids_value(name: &'static str, raw: &str) -> Result<Vec<i32>, ConfigError> {
    let mut ids = raw
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| parse::<i32>(name, value))
        .collect::<Result<Vec<_>, _>>()?;
    if ids.iter().any(|id| *id >= 0) {
        return Err(ConfigError::InvalidValue {
            name,
            value: raw.to_owned(),
        });
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn configured_chill_coin_drop_percent(
    properties: &HashMap<String, String>,
) -> Result<u8, ConfigError> {
    let chance = configured_value(
        properties,
        "NRO_CHILL_COIN_DROP_PERCENT",
        "server.chill_coin_drop_percent",
        nro_services::mob_farm::DEFAULT_CHILL_COIN_DROP_PERCENT,
    )?;
    if chance > 100 {
        return Err(ConfigError::InvalidCombination);
    }
    Ok(chance)
}

fn configured_test_game(
    properties: &HashMap<String, String>,
) -> Result<nro_services::test_game::TestGameConfig, ConfigError> {
    let defaults = nro_services::test_game::TestGameConfig::default();
    let config = nro_services::test_game::TestGameConfig {
        enabled: configured_bool(
            properties,
            "NRO_TEST_MODE",
            "server.test_mode",
            defaults.enabled,
        )?,
        gems_min: configured_value(
            properties,
            "NRO_TEST_GEMS_MIN",
            "server.test_gems_min",
            defaults.gems_min,
        )?,
        gems_max: configured_value(
            properties,
            "NRO_TEST_GEMS_MAX",
            "server.test_gems_max",
            defaults.gems_max,
        )?,
        bar_chance_percent: configured_value(
            properties,
            "NRO_TEST_BAR_CHANCE_PERCENT",
            "server.test_bar_chance_percent",
            defaults.bar_chance_percent,
        )?,
        bars_per_drop: configured_value(
            properties,
            "NRO_TEST_BARS_PER_DROP",
            "server.test_bars_per_drop",
            defaults.bars_per_drop,
        )?,
        bars_per_box: configured_value(
            properties,
            "NRO_TEST_BARS_PER_BOX",
            "server.test_bars_per_box",
            defaults.bars_per_box,
        )?,
        stat_min_percent: configured_value(
            properties,
            "NRO_TEST_STAT_MIN_PERCENT",
            "server.test_stat_min_percent",
            defaults.stat_min_percent,
        )?,
        stat_max_percent: configured_value(
            properties,
            "NRO_TEST_STAT_MAX_PERCENT",
            "server.test_stat_max_percent",
            defaults.stat_max_percent,
        )?,
    };
    config
        .validate()
        .map_err(|_| ConfigError::InvalidCombination)?;
    Ok(config)
}

fn value(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn parse<T>(name: &'static str, value: &str) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
{
    value.parse().map_err(|_| ConfigError::InvalidValue {
        name,
        value: value.to_owned(),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfigError {
    InvalidValue { name: &'static str, value: String },
    InvalidCombination,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue { name, value } => write!(formatter, "invalid {name}: {value}"),
            Self::InvalidCombination => {
                formatter.write_str("invalid server limit/timing combination")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_farm_coin_drop_configuration_accepts_endpoints_and_rejects_bad_rates() {
        assert_eq!(
            configured_chill_coin_drop_percent(&HashMap::new()).unwrap(),
            10
        );
        for chance in [0_u8, 10, 100] {
            let properties = HashMap::from([(
                "server.chill_coin_drop_percent".to_owned(),
                chance.to_string(),
            )]);
            assert_eq!(
                configured_chill_coin_drop_percent(&properties).unwrap(),
                chance
            );
        }
        for invalid in ["-1", "101", "256", "invalid"] {
            let properties = HashMap::from([(
                "server.chill_coin_drop_percent".to_owned(),
                invalid.to_owned(),
            )]);
            assert!(configured_chill_coin_drop_percent(&properties).is_err());
        }
    }

    #[test]
    fn test_game_properties_configure_rewards_and_price() {
        let properties = HashMap::from([
            ("server.test_mode".to_owned(), "true".to_owned()),
            ("server.test_bars_per_box".to_owned(), "5".to_owned()),
            ("server.test_stat_min_percent".to_owned(), "12".to_owned()),
            ("server.test_stat_max_percent".to_owned(), "25".to_owned()),
        ]);
        let config = configured_test_game(&properties).unwrap();
        assert!(config.enabled);
        assert_eq!(config.bars_per_box, 5);
        assert_eq!((config.stat_min_percent, config.stat_max_percent), (12, 25));
    }

    #[test]
    fn test_game_properties_reject_invalid_values() {
        for (name, value) in [
            ("server.test_mode", "maybe"),
            ("server.test_bars_per_box", "0"),
            ("server.test_gems_max", "50"),
            ("server.test_bar_chance_percent", "101"),
            ("server.test_stat_max_percent", "101"),
        ] {
            let properties = HashMap::from([(name.to_owned(), value.to_owned())]);
            assert!(configured_test_game(&properties).is_err());
        }
        assert_eq!(
            configured_test_game(&HashMap::new()).unwrap(),
            nro_services::test_game::TestGameConfig::default()
        );
    }

    #[test]
    fn rejects_per_ip_limit_above_total() {
        let config = AppConfig {
            server_name: "test".to_owned(),
            test_game: nro_services::test_game::TestGameConfig::default(),
            chill_coin_drop_percent: nro_services::mob_farm::DEFAULT_CHILL_COIN_DROP_PERCENT,
            mob_farm_mongodb: false,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            advertised_addr: "127.0.0.1:14445".parse().unwrap(),
            data_directory: PathBuf::from("data"),
            max_connections: 1,
            max_connections_per_ip: 2,
            max_payload: 1,
            outbound_queue_capacity: 8,
            max_outbound_bytes: 2 * 1024 * 1024,
            network_timeout: Duration::from_secs(1),
            network_io_workers: 1,
            network_handler_workers: 1,
            network_handler_queue_capacity: 8,
            world_tick: Duration::from_millis(1),
            world_queue_capacity: 8,
            content_tick: Duration::from_millis(10),
            autosave_interval: Duration::from_secs(1),
            exp_rate: 1,
            runtime_rates: None,
            clan: crate::clan_progression::ClanConfig::default(),
            features: FeatureConfig {
                combat: true,
                content: true,
            },
            boss_spawn_ids: Vec::new(),
            boss_spawn_all: false,
            boss_events_enabled: true,
            mabu_battle_enabled: true,
            game_versions: GameVersions::default(),
            persistence: PersistenceConfig {
                apply_migrations: false,
                use_mongodb: true,
                allow_ephemeral: false,
            },
            mongodb_uri: "mongodb://127.0.0.1:27017".to_string(),
            mongodb_database: "nrochill".to_string(),
            max_connect_rate_per_ip: None,
            max_packets_per_sec: None,
            packet_flood_burst: None,
            trusted_proxies: HashSet::from([
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ]),
        };
        assert_eq!(config.validate(), Err(ConfigError::InvalidCombination));
    }

    #[test]
    fn boss_spawn_list_is_negative_deduplicated_and_sorted() {
        assert_eq!(
            parse_boss_ids_value("NRO_BOSS_SPAWN_IDS", "-28, -31,-28").unwrap(),
            [-31, -28]
        );
        assert!(parse_boss_ids_value("NRO_BOSS_SPAWN_IDS", "28").is_err());
    }

    #[test]
    fn boss_spawn_property_is_used_and_environment_keeps_priority() {
        assert_eq!(
            parse_configured_boss_ids(None, Some("-28,-31")).unwrap(),
            [-31, -28]
        );
        assert_eq!(
            parse_configured_boss_ids(Some("-37"), Some("-28,-31")).unwrap(),
            [-37]
        );
    }

    #[test]
    fn super_admin_is_enabled_in_default_and_bundled_boss_rosters() {
        let boss_id = -241003;
        assert!(
            parse_configured_boss_ids(None, None)
                .unwrap()
                .contains(&boss_id)
        );

        let bundled_roster = include_str!("../../../server.properties")
            .lines()
            .find_map(|line| line.strip_prefix("server.boss_spawn_ids="))
            .unwrap();
        assert!(
            parse_configured_boss_ids(None, Some(bundled_roster))
                .unwrap()
                .contains(&boss_id)
        );
    }

    #[test]
    fn configured_boole_accept_common_values_and_reject_typos() {
        assert_eq!(parse_bool_value("test", Some("yes"), false), Ok(true));
        assert_eq!(parse_bool_value("test", Some(" True "), false), Ok(true));
        assert_eq!(parse_bool_value("test", Some("0"), true), Ok(false));
        assert_eq!(parse_bool_value("test", None, true), Ok(true));
        assert!(parse_bool_value("test", Some("enabled"), false).is_err());
    }

    #[test]
    fn advertised_address_accepts_ipv4_and_dns_names() {
        let ip: AdvertisedAddress = "160.250.246.87:14445".parse().unwrap();
        assert_eq!(ip.host(), "160.250.246.87");
        assert_eq!(ip.port(), 14445);

        let domain: AdvertisedAddress = "game.shademe.io.vn:14445".parse().unwrap();
        assert_eq!(domain.host(), "game.shademe.io.vn");
        assert_eq!(domain.to_string(), "game.shademe.io.vn:14445");
    }

    #[test]
    fn advertised_address_rejects_invalid_or_ambiguous_hosts() {
        assert!(
            "https://game.shademe.io.vn:14445"
                .parse::<AdvertisedAddress>()
                .is_err()
        );
        assert!(
            "game_shademe.io.vn:14445"
                .parse::<AdvertisedAddress>()
                .is_err()
        );
        assert!("game.shademe.io.vn:0".parse::<AdvertisedAddress>().is_err());
    }
    #[test]
    fn game_versions_loaded_from_properties_and_env() {
        let mut props = HashMap::new();
        props.insert("server.version.resource".to_string(), "9999".to_string());
        props.insert("server.version.data".to_string(), "30".to_string());
        props.insert("server.version.map".to_string(), "70".to_string());
        props.insert("server.version.skill".to_string(), "8".to_string());
        props.insert("server.version.item".to_string(), "25".to_string());

        let res: i32 = configured_value(
            &props,
            "NRO_RESOURCE_VERSION",
            "server.version.resource",
            8022158,
        )
        .unwrap();
        assert_eq!(res, 9999);
        let data: u8 =
            configured_value(&props, "NRO_DATA_VERSION", "server.version.data", 28).unwrap();
        assert_eq!(data, 30);
    }
}
