#![allow(dead_code)]

pub mod definitions;
pub mod ids;
pub mod manifest;
pub mod menus;
pub mod registry;
pub mod static_menus;

pub use definitions::{MenuAction, MenuOption, NpcMenu};
pub use registry::NpcMenuRegistry;
