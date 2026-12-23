use crate::{
    ActorIdentity, World, WorldError, WorldEvent, WorldPet, WorldResponse, WorldUpdate, ZoneKey,
    pet_state_observed_update,
};
use nro_domain::{PlayerId, PointRecoveryRates};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PetPointRecovery {
    rates: PointRecoveryRates,
    last_update_at_ms: u64,
}

impl WorldPet {
    #[must_use]
    pub fn point_recovery_last_update_at_ms(&self) -> Option<u64> {
        self.point_recovery
            .map(|recovery| recovery.last_update_at_ms)
    }

    fn recover_points(&mut self, now_ms: u64) -> bool {
        let Some(recovery) = &mut self.point_recovery else {
            return false;
        };
        if now_ms.saturating_sub(recovery.last_update_at_ms) <= 30_000 {
            return false;
        }
        recovery.last_update_at_ms = now_ms;
        if !self.combat.alive() {
            return false;
        }
        let (hp, mp) = recovery.rates.recover_vitals(
            self.combat.hp,
            self.combat.mp,
            self.combat.max_hp,
            self.combat.max_mp,
        );
        self.combat.hp = hp;
        self.combat.mp = mp;
        self.combat_version = self.combat_version.wrapping_add(1);
        true
    }
}

impl World {
    pub(super) fn set_pet_point_recovery_rates(
        &mut self,
        master_id: PlayerId,
        identity: ActorIdentity,
        session_id: u64,
        rates: PointRecoveryRates,
    ) -> Result<WorldResponse, WorldError> {
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let master = self
            .zones
            .get(&master_zone)
            .and_then(|zone| zone.players.get(&master_id))
            .ok_or(WorldError::PlayerNotFound)?;
        if master.session_id != session_id {
            return Err(WorldError::PetUnavailable);
        }
        let pet = if let Some(pet_zone) = self.pet_zone_of(master_id) {
            self.zones
                .get_mut(&pet_zone)
                .and_then(|zone| zone.pets.get_mut(&master_id))
        } else {
            self.detached_pets.get_mut(&master_id)
        }
        .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.identity != identity || pet.owner_session_id != session_id {
            return Err(WorldError::PetUnavailable);
        }
        if let Some(recovery) = &mut pet.point_recovery {
            recovery.rates = rates;
        } else {
            pet.point_recovery = Some(PetPointRecovery {
                rates,
                last_update_at_ms: 0,
            });
        }
        Ok(WorldResponse {
            location: Some(master_zone),
            ..WorldResponse::default()
        })
    }

    pub(super) fn update_pet_point_recovery(&mut self) -> Vec<WorldUpdate> {
        if !self
            .zones
            .values()
            .flat_map(|zone| zone.pets.values())
            .chain(self.detached_pets.values())
            .any(|pet| pet.point_recovery.is_some())
        {
            return Vec::new();
        }
        let owners = self
            .zones
            .values()
            .filter(|zone| !(21..=23).contains(&zone.key.map_id.0))
            .flat_map(|zone| {
                zone.players
                    .values()
                    .filter(|owner| !owner.owner_pet_updates_active)
                    .map(move |owner| (owner.id, (owner.session_id, zone.key)))
            })
            .collect::<std::collections::HashMap<_, _>>();
        let mut updates = Vec::new();
        for zone in self.zones.values_mut() {
            if (21..=23).contains(&zone.key.map_id.0) {
                continue;
            }
            let recipients = zone.recipients();
            for pet in zone.pets.values_mut() {
                if owners
                    .get(&pet.master_id)
                    .is_none_or(|(session_id, _)| *session_id != pet.owner_session_id)
                    || !pet.recover_points(self.now_ms)
                {
                    continue;
                }
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PetPointsRecovered {
                        master_id: pet.master_id,
                        pet_id: pet.id,
                        zone: zone.key,
                        actor: pet.actor_context(zone.key),
                        session_id: pet.owner_session_id,
                        hp: pet.combat.hp,
                        mp: pet.combat.mp,
                        max_hp: pet.combat.max_hp,
                        status: pet.status,
                        combat_version: pet.combat_version,
                    },
                });
            }
        }
        for pet in self.detached_pets.values_mut() {
            let Some((session_id, zone)) = owners.get(&pet.master_id) else {
                continue;
            };
            if pet.owner_session_id == *session_id && pet.recover_points(self.now_ms) {
                updates.push(pet_state_observed_update(pet, *zone));
            }
        }
        updates
    }

    pub(super) fn update_owner_pet_point_recovery(
        &mut self,
        master_id: PlayerId,
        owner_zone: ZoneKey,
    ) -> Vec<WorldUpdate> {
        if let Some(pet_zone) = self.pet_zone_of(master_id) {
            if (21..=23).contains(&pet_zone.map_id.0) {
                return Vec::new();
            }
            let zone = self.zones.get_mut(&pet_zone).expect("pet zone exists");
            let recipients = zone.recipients();
            let pet = zone.pets.get_mut(&master_id).expect("owner pet exists");
            if !pet.recover_points(self.now_ms) {
                return Vec::new();
            }
            return vec![WorldUpdate {
                recipients,
                event: WorldEvent::PetPointsRecovered {
                    master_id,
                    pet_id: pet.id,
                    zone: pet_zone,
                    actor: pet.actor_context(pet_zone),
                    session_id: pet.owner_session_id,
                    hp: pet.combat.hp,
                    mp: pet.combat.mp,
                    max_hp: pet.combat.max_hp,
                    status: pet.status,
                    combat_version: pet.combat_version,
                },
            }];
        }
        let Some(pet) = self.detached_pets.get_mut(&master_id) else {
            return Vec::new();
        };
        if pet.recover_points(self.now_ms) {
            vec![pet_state_observed_update(pet, owner_zone)]
        } else {
            Vec::new()
        }
    }
}
