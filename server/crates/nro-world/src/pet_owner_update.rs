use crate::{
    ActorIdentity, World, WorldError, WorldEvent, WorldPetSync, WorldResponse, ZoneKey,
    pet_state_observed_update,
};
use nro_domain::{CombatError, PlayerId};
use std::collections::HashSet;

impl World {
    pub(super) fn feed_owner_pet(
        &mut self,
        master_id: PlayerId,
        session_id: u64,
        pet_identity: ActorIdentity,
        key: ZoneKey,
        recovery: i64,
        restore_stamina: bool,
    ) -> Result<WorldResponse, WorldError> {
        if !self.combat_enabled || self.location_of(master_id) != Some(key) {
            return Err(WorldError::PetUnavailable);
        }
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let owner = zone
            .players
            .get(&master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if owner.session_id != session_id || !owner.combat.alive() {
            return Err(WorldError::PetUnavailable);
        }
        let pet = zone
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.identity != pet_identity
            || pet.owner_session_id != session_id
            || !pet.combat.alive()
            || !pet.status.is_world_present()
        {
            return Err(WorldError::PetUnavailable);
        }
        let active_skill = pet.skill_at(pet.selected_skill.map_or(0, |selection| selection.slot));
        let lacks_ki = pet.combat.mp == 0 || active_skill.is_some_and(|skill| {
            matches!(
                skill.ensure_ready(&pet.combat, self.now_ms),
                Err(CombatError::InsufficientMana { required, .. }) if required <= pet.combat.max_mp
            )
        });
        if !restore_stamina && !(lacks_ki && recovery > 0 && pet.combat.mp < pet.combat.max_mp) {
            return Ok(WorldResponse::default());
        }
        let recovery = recovery.max(0);
        pet.combat.hp = pet
            .combat
            .hp
            .saturating_add(recovery)
            .min(pet.combat.max_hp);
        pet.combat.mp = pet
            .combat
            .mp
            .saturating_add(recovery)
            .min(pet.combat.max_mp);
        pet.combat_version = pet.combat_version.wrapping_add(1);
        Ok(WorldResponse {
            location: Some(key),
            updates: vec![pet_state_observed_update(pet, key)],
            ..WorldResponse::default()
        })
    }

    pub(super) fn sync_pet_progression(
        &mut self,
        master_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        mut sync: WorldPetSync,
    ) -> Result<WorldResponse, WorldError> {
        let owner_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.zones[&owner_zone].players[&master_id].session_id != session_id {
            return Err(WorldError::PetUnavailable);
        }
        let zone_key = self.pet_zone_of(master_id);
        let pet = if let Some(zone_key) = zone_key {
            self.zones
                .get_mut(&zone_key)
                .and_then(|zone| zone.pets.get_mut(&master_id))
        } else {
            self.detached_pets.get_mut(&master_id)
        }
        .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.owner_session_id != session_id || pet.identity != identity {
            return Err(WorldError::PetUnavailable);
        }
        sync.combat.hp = pet.combat.hp.min(sync.combat.max_hp);
        sync.combat.mp = pet.combat.mp.min(sync.combat.max_mp);
        sync.combat.validate().map_err(WorldError::Combat)?;
        if pet.monkey_until_ms.is_some() {
            pet.monkey_base_max_hp = Some(sync.combat.max_hp);
            pet.monkey_base_attack = Some(sync.combat.attack);
        }
        pet.sync_from(sync, self.now_ms)?;
        pet.combat_version = pet.combat_version.wrapping_add(1);
        let location = zone_key.unwrap_or(owner_zone);
        Ok(WorldResponse {
            location: Some(location),
            updates: vec![pet_state_observed_update(pet, location)],
            ..WorldResponse::default()
        })
    }

    pub(super) fn enable_owner_pet_updates(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let master = self
            .zones
            .get_mut(&key)
            .and_then(|zone| zone.players.get_mut(&player_id))
            .ok_or(WorldError::PlayerNotFound)?;
        if master.session_id != session_id || master.identity != identity {
            return Err(WorldError::PetUnavailable);
        }
        master.owner_pet_updates_active = true;
        Ok(WorldResponse {
            location: Some(key),
            ..WorldResponse::default()
        })
    }

    pub(super) fn update_owner_pet(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        pet_identity: ActorIdentity,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let master = self
            .zones
            .get(&key)
            .and_then(|zone| zone.players.get(&player_id))
            .ok_or(WorldError::PlayerNotFound)?;
        if master.session_id != session_id
            || master.identity != identity
            || !master.owner_pet_updates_active
        {
            return Err(WorldError::PetUnavailable);
        }
        let pet_key = self.pet_zone_of(player_id);
        let pet = pet_key
            .and_then(|key| self.zones.get(&key))
            .and_then(|zone| zone.pets.get(&player_id))
            .or_else(|| self.detached_pets.get(&player_id))
            .ok_or(WorldError::PetNotFound(player_id))?;
        if pet.identity != pet_identity || pet.owner_session_id != session_id {
            return Err(WorldError::PetUnavailable);
        }
        if (21..=23).contains(&key.map_id.0) {
            return Ok(WorldResponse {
                updates: self.update_owner_pet_revival(player_id, key),
                location: Some(key),
                ..WorldResponse::default()
            });
        }
        let master = master.clone();
        let mut updates = self.update_owner_pet_point_recovery(player_id, key);
        updates.extend(self.update_owner_pet_revival(player_id, key));
        let mut killed_bosses = Vec::new();
        if let Some(pet_key) = pet_key {
            let zone = self
                .zones
                .get_mut(&pet_key)
                .ok_or(WorldError::ZoneNotFound)?;
            updates.extend(zone.update_pet_for_owner(
                &master,
                self.now_ms,
                &mut killed_bosses,
                self.combat_enabled,
                &mut self.random,
            ));
            if updates.iter().any(|update| {
                matches!(
                    update.event,
                    WorldEvent::PlayerDamaged { died: true, .. }
                        | WorldEvent::BossPlayerDamaged { died: true, .. }
                        | WorldEvent::BossPetDamaged { died: true, .. }
                        | WorldEvent::PetPlayerDamaged { died: true, .. }
                        | WorldEvent::PlayerPetDamaged { died: true, .. }
                        | WorldEvent::PetDamaged { died: true, .. }
                        | WorldEvent::BossDamaged { died: true, .. }
                        | WorldEvent::PetBossDamaged { died: true, .. }
                        | WorldEvent::EggMinionKilledBoss { .. }
                        | WorldEvent::PlayerVitalsChanged { hp: Some(0), .. }
                        | WorldEvent::PetVitalsChanged { hp: 0, .. }
                        | WorldEvent::EggMinionAttackedPlayer { target_hp: 0, .. }
                )
            }) {
                updates.extend(zone.update_skill_effects(self.now_ms));
            }
        }
        let mut visited = HashSet::new();
        for (boss_id, companion_ids) in killed_bosses {
            if visited.insert(boss_id) {
                self.despawn_boss_companion_ids(&companion_ids, &mut visited, &mut updates);
            }
        }
        Ok(WorldResponse {
            location: Some(key),
            updates,
            ..WorldResponse::default()
        })
    }
}

#[cfg(test)]
#[path = "pet_owner_update_tests.rs"]
mod tests;
