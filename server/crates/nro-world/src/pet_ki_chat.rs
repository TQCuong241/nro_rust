use crate::{WorldEvent, WorldPet, WorldUpdate, ZoneKey};
use nro_domain::{PetStatus, PlayerId};

const PET_KI_CHAT_COOLDOWN_MS: u64 = 10_000;

impl WorldPet {
    pub(crate) fn ki_chat_if_due(
        &mut self,
        now_ms: u64,
        zone: ZoneKey,
        recipients: &[PlayerId],
    ) -> Option<WorldUpdate> {
        if self.combat.mp > 0
            || !self.combat.alive()
            || !matches!(
                self.status,
                PetStatus::Follow | PetStatus::Protect | PetStatus::Attack
            )
            || self.blind_until_ms().is_some_and(|until| now_ms <= until)
            || self.sleep_until_ms.is_some_and(|until| now_ms <= until)
            || self.held_until_ms.is_some_and(|until| now_ms <= until)
            || self.monkey_prepare_until_ms.is_some()
            || self.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
            || self
                .last_ki_chat_at_ms
                .is_some_and(|last| now_ms.saturating_sub(last) < PET_KI_CHAT_COOLDOWN_MS)
        {
            return None;
        }
        self.last_ki_chat_at_ms = Some(now_ms);
        Some(WorldUpdate {
            recipients: recipients.to_vec(),
            event: WorldEvent::PetChat {
                pet_id: self.id,
                zone,
                text: "S\u{01b0} ph\u{1ee5} \u{01a1}i cho con \u{0111}\u{1ead}u th\u{1ea7}n nh\u{00e9}".to_owned(),
            },
        })
    }
}

#[cfg(test)]
#[path = "pet_ki_chat_tests.rs"]
mod tests;
