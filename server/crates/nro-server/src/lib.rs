//! Server bootstrap and lifecycle.

pub mod admin_runtime;
mod boss_rewards;
pub mod clan_progression;
pub mod combine_config;
pub mod config;
mod custom_world_bosses;
pub mod drop_rules;
pub mod farm_info;
pub mod gift_codes;
pub mod live_ops;
pub mod logging;
mod mob_farm_store;
pub mod npc;
mod roaming_mabu;
pub mod runtime;
pub mod soak;
pub mod system_config;
mod world_bosses;

pub use combine_config::CombineConfig;
pub use config::{
    AdvertisedAddress, AppConfig, ConfigError, DEFAULT_SERVER_NAME, FeatureConfig, GAME_AUTHOR,
    PersistenceConfig,
};
pub use runtime::{
    AutosaveMetrics, CheckReport, RuntimeError, RuntimeHandler, ServerLiveMetrics, run_check,
    run_compact, run_server,
};
pub use soak::{SoakError, SoakReport, run_soak};

pub mod event_news;
