use crate::{WorldPet, WorldPlayer};

const REVIVE_PROTECTION_MS: u64 = 3_000;

fn protection_until_ms(last_revived_at_ms: Option<u64>) -> u64 {
    last_revived_at_ms.map_or(0, |revived_at_ms| {
        revived_at_ms.saturating_add(REVIVE_PROTECTION_MS)
    })
}

fn protection_active(last_revived_at_ms: Option<u64>, now_ms: u64) -> bool {
    last_revived_at_ms
        .is_some_and(|revived_at_ms| now_ms.saturating_sub(revived_at_ms) < REVIVE_PROTECTION_MS)
}

impl WorldPlayer {
    pub(crate) fn revive_protection_until_ms(&self) -> u64 {
        protection_until_ms(self.last_revived_at_ms)
    }

    pub(crate) fn revive_protected_at(&self, now_ms: u64) -> bool {
        self.combat.alive() && protection_active(self.last_revived_at_ms, now_ms)
    }
}

impl WorldPet {
    pub(crate) fn revive_protection_until_ms(&self) -> u64 {
        protection_until_ms(self.last_revived_at_ms)
    }

    pub(crate) fn revive_protected_at(&self, now_ms: u64) -> bool {
        self.combat.alive() && protection_active(self.last_revived_at_ms, now_ms)
    }
}
