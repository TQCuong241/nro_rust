use crate::{Gender, PlayerSnapshot};
use std::fmt;

pub const REBIRTH_REQUIRED_POWER: i64 = 120_000_000_000;
pub const MAX_REBIRTHS: u8 = 10;
pub const REBIRTH_BONUS_PERCENT: u8 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RebirthError {
    InsufficientPower,
    MaximumReached,
    PlayerDead,
}

impl fmt::Display for RebirthError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InsufficientPower => "rebirth requires 120 billion power",
            Self::MaximumReached => "maximum of 10 rebirths reached",
            Self::PlayerDead => "cannot rebirth while dead",
        })
    }
}

impl std::error::Error for RebirthError {}

impl PlayerSnapshot {
    #[must_use]
    pub fn rebirth_bonus_percent(&self) -> u8 {
        self.rebirth_count.min(MAX_REBIRTHS) * REBIRTH_BONUS_PERCENT
    }

    pub fn check_rebirth(&self) -> Result<(), RebirthError> {
        if self.rebirth_count >= MAX_REBIRTHS {
            return Err(RebirthError::MaximumReached);
        }
        if self.power < REBIRTH_REQUIRED_POWER {
            return Err(RebirthError::InsufficientPower);
        }
        if self.hp <= 0 {
            return Err(RebirthError::PlayerDead);
        }
        Ok(())
    }

    pub fn rebirth(&mut self, now_ms: u64) -> Result<(), RebirthError> {
        self.check_rebirth()?;
        self.rebirth_count += 1;
        self.power = 0;
        self.base_hp = if self.gender == Gender::Earth {
            200
        } else {
            100
        };
        self.base_mp = if self.gender == Gender::Namek {
            200
        } else {
            100
        };
        self.base_damage = if self.gender == Gender::Saiyan {
            15
        } else {
            10
        };
        self.base_defense = 0;
        self.base_critical = 0;
        self.refresh_derived_vitals_at(now_ms);
        self.hp = self.max_hp;
        self.mp = self.max_mp;
        Ok(())
    }
}
