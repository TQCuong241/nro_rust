pub mod advanced_utils;
pub mod assets;
pub mod auto_items;
pub mod bo_mong;
pub mod bootstrap_assets;
pub mod boss;
pub mod boss_hunt;
pub mod character_visuals;
pub mod client_config;
pub mod clock;
pub mod combat;
pub mod combat_runtime;
pub mod controller;
pub mod crystal_forge;
pub mod display;
pub mod fleet_automation;
pub mod gameplay;
pub mod input;
pub mod legacy_boss;
pub mod login;
pub mod magic_tree;
pub mod map_transition;
pub mod mob;
#[cfg(target_os = "android")]
pub mod mobile_entry;
pub mod mobile_touch;
pub mod mounts;
pub mod movement;
pub mod named_images;
#[cfg_attr(target_arch = "wasm32", path = "network_web.rs")]
pub mod network;
pub mod performance;
pub mod protocol;
#[cfg(not(target_arch = "wasm32"))]
pub mod qltk_bridge;
#[cfg(target_arch = "wasm32")]
pub mod qltk_bridge {
    pub fn is_qltk_managed() -> bool {
        false
    }
}
pub mod remote_movement;
pub mod render;
pub mod resource_cache;
pub mod resources;
pub mod rms;
pub mod sound;
pub mod special_effects;
pub mod special_skills;
mod stat_upgrade;
pub mod state;
pub mod status_effects;
pub mod summoned_mobs;
mod text_edit;
mod trade;
pub mod transport;
pub mod ui_text;
pub mod view;
#[cfg(target_arch = "wasm32")]
pub mod web_entry;
pub(crate) mod web_fs;
pub mod world_effects;
pub mod xmap;
