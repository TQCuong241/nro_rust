use crate::{World, WorldEvent, WorldPet, WorldUpdate, ZoneKey};
use nro_domain::PlayerId;

const PET_REVIVAL_DELAY_MS: u64 = 30_000;

impl WorldPet {
    pub(crate) fn revive_if_due(
        &mut self,
        now_ms: u64,
        zone: ZoneKey,
        recipients: Vec<PlayerId>,
    ) -> Option<WorldUpdate> {
        if self.combat.alive() || now_ms.saturating_sub(self.last_die_at_ms) < PET_REVIVAL_DELAY_MS
        {
            return None;
        }
        self.combat.revive_full();
        self.last_revived_at_ms = Some(now_ms);
        self.just_revived = true;
        self.combat_version = self.combat_version.wrapping_add(1);
        Some(WorldUpdate {
            recipients,
            event: WorldEvent::PetRevived {
                master_id: self.master_id,
                pet_id: self.id,
                zone,
                actor: self.actor_context(zone),
                session_id: self.owner_session_id,
                hp: self.combat.hp,
                mp: self.combat.mp,
                max_hp: self.combat.max_hp,
                status: self.status,
                position: self.position,
                combat_version: self.combat_version,
            },
        })
    }

    pub(crate) fn take_revival_chat(&mut self, zone: ZoneKey) -> Option<WorldUpdate> {
        if !self.just_revived {
            return None;
        }
        self.just_revived = false;
        Some(WorldUpdate {
            recipients: vec![self.master_id],
            event: WorldEvent::PetRevivalChat {
                master_id: self.master_id,
                pet_id: self.id,
                zone,
                actor: self.actor_context(zone),
                session_id: self.owner_session_id,
            },
        })
    }
}

impl World {
    pub(super) fn update_owner_pet_revival(
        &mut self,
        master_id: PlayerId,
        owner_zone: ZoneKey,
    ) -> Vec<WorldUpdate> {
        let visible_zone = self.pet_zone_of(master_id);
        let zone_key = visible_zone.unwrap_or(owner_zone);
        let recipients = visible_zone
            .and_then(|key| self.zones.get(&key))
            .map_or_else(Vec::new, crate::Zone::recipients);
        let pet = if let Some(key) = visible_zone {
            self.zones
                .get_mut(&key)
                .and_then(|zone| zone.pets.get_mut(&master_id))
        } else {
            self.detached_pets.get_mut(&master_id)
        };
        let Some(pet) = pet else {
            return Vec::new();
        };
        let mut updates = pet
            .revive_if_due(self.now_ms, zone_key, recipients)
            .into_iter()
            .collect::<Vec<_>>();
        if visible_zone == Some(owner_zone) {
            updates.extend(pet.take_revival_chat(zone_key));
        }
        updates
    }
}
