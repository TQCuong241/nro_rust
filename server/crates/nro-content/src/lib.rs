//! Configurable NPC, boss, event, reward, and minigame foundations.

mod boss;
mod event;
mod legacy_boss;
mod minigame;
mod npc;
mod reward;
mod runtime;

pub use boss::{BossDefinition, BossEvent, BossManager, BossPhase, BossRuntime};
pub use event::{DailySchedule, EventSchedule, EventScheduler, GameEventDefinition, ScheduleEvent};
pub use legacy_boss::{
    LegacyAppearType, LegacyBossCatalog, LegacyBossManifest, LegacyBossPhase, LegacyBossSkill,
    LegacyBossType,
};
pub use minigame::{MiniGameRound, RoundOutcome};
pub use npc::{MenuAction, MenuOption, NpcMenu, NpcMenuRegistry};
pub use reward::{RewardBundle, apply_reward};
pub use runtime::{ContentRuntime, ContentSummary, ContentTick};

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContentError {
    DuplicateDefinition,
    MissingDefinition,
    InvalidConfiguration(&'static str),
    InvalidState(&'static str),
    InvalidSelection,
    AlreadyJoined,
    NotJoined,
    RoundFull,
    ArithmeticOverflow,
    Economy(nro_domain::EconomyError),
}

impl fmt::Display for ContentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateDefinition => formatter.write_str("Trùng lặp định nghĩa"),
            Self::MissingDefinition => formatter.write_str("Không tìm thấy định nghĩa"),
            Self::InvalidConfiguration(reason) => {
                write!(formatter, "Cấu hình không hợp lệ: {reason}")
            }
            Self::InvalidState(reason) => write!(formatter, "Trạng thái không hợp lệ: {reason}"),
            Self::InvalidSelection => formatter.write_str("Lựa chọn không hợp lệ"),
            Self::AlreadyJoined => formatter.write_str("Đã tham gia"),
            Self::NotJoined => formatter.write_str("Chưa tham gia"),
            Self::RoundFull => formatter.write_str("Vòng đấu đầy"),
            Self::ArithmeticOverflow => formatter.write_str("Số liệu bị tràn"),
            Self::Economy(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ContentError {}

impl From<nro_domain::EconomyError> for ContentError {
    fn from(error: nro_domain::EconomyError) -> Self {
        Self::Economy(error)
    }
}
