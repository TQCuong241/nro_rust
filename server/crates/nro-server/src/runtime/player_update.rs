use super::{RuntimeHandler, ScheduledDispatchMetrics, SessionState, unix_time_millis};
use nro_domain::{ItemTemplateId, PetStatus, PlayerId};
use nro_services::{encode_pet_detail, encode_zone_chat};
use nro_world::{WorldCommand, WorldError};

impl RuntimeHandler {
    pub(crate) fn start_owner_updates(&self, session_id: u64) {
        let (player_id, identity) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            if active.owner_next_update_at_ms != u64::MAX {
                return;
            }
            (
                active.id,
                active
                    .player_publication
                    .actor
                    .as_ref()
                    .map(|actor| actor.identity.clone()),
            )
        };
        if let Some(identity) = &identity
            && self
                .world
                .execute(WorldCommand::EnableOwnerPetUpdates {
                    player_id,
                    session_id,
                    identity: identity.clone(),
                })
                .is_err()
        {
            return;
        }
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session_id)
            && active.owner_next_update_at_ms == u64::MAX
            && active.id == player_id
            && active
                .player_publication
                .actor
                .as_ref()
                .map(|actor| &actor.identity)
                == identity.as_ref()
        {
            active.owner_next_update_at_ms = unix_time_millis().saturating_add(500);
        }
    }

    pub(super) fn next_owner_update_delay(&self, now_ms: u64) -> Option<std::time::Duration> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        sessions
            .values()
            .filter_map(|state| {
                let SessionState::Active(active) = state else {
                    return None;
                };
                (active.owner_next_update_at_ms != u64::MAX)
                    .then_some(active.owner_next_update_at_ms)
            })
            .min()
            .map(|deadline_ms| std::time::Duration::from_millis(deadline_ms.saturating_sub(now_ms)))
    }

    pub(super) fn tick_owner_updates(&self, now_ms: u64) -> ScheduledDispatchMetrics {
        let due_sessions = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter_mut()
                .filter_map(|(&session_id, state)| {
                    let SessionState::Active(active) = state else {
                        return None;
                    };
                    if now_ms < active.owner_next_update_at_ms {
                        return None;
                    }
                    active.owner_next_update_at_ms = now_ms.saturating_add(1_000);
                    Some(session_id)
                })
                .collect::<Vec<_>>()
        };

        let mut owner_metrics = ScheduledDispatchMetrics::default();
        for session_id in due_sessions {
            let batches =
                self.complete_due_owner_item_actions(session_id, std::time::Instant::now());
            let metrics = self.dispatch_scheduled_batches(batches);
            owner_metrics.timed_item_expiries = owner_metrics
                .timed_item_expiries
                .saturating_add(metrics.timed_item_expiries);
            let Some(map_id) = self.with_active_player(session_id, |player| player.map_id) else {
                continue;
            };
            if (21..=23).contains(&map_id.0) {
                self.update_owner_pet_progression(session_id, now_ms);
                self.update_owner_pet(session_id);
                continue;
            }
            self.advance_energy_recharge_tick(session_id, now_ms);
            self.update_owner_point_recovery(session_id);
            let batches =
                self.complete_due_owner_fusion_actions(session_id, std::time::Instant::now());
            let metrics = self.dispatch_scheduled_batches(batches);
            owner_metrics.pet_fusions = owner_metrics
                .pet_fusions
                .saturating_add(metrics.pet_fusions);
            self.update_owner_training_armor(session_id);
            self.update_owner_pet_progression(session_id, now_ms);
            self.update_owner_pet(session_id);
            let Some(message) = self.owner_task_count_message(session_id) else {
                continue;
            };
            let sender = self
                .outbound
                .read()
                .expect("outbound registry poisoned")
                .get(&session_id)
                .cloned();
            if let Some(sender) = sender {
                let _ = sender.send(message);
            }
        }
        owner_metrics
    }

    fn update_owner_pet(&self, session_id: u64) {
        let (command, may_feed, needs_dead_pet_revive) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            let Some(pet_snapshot) = active.player.pet.as_ref() else {
                return;
            };
            let Some(owner) = active.player_publication.actor.as_ref() else {
                return;
            };
            let dead_world_present = pet_snapshot.hp <= 0
                && pet_snapshot.fusion_type == 0
                && PetStatus::try_from(pet_snapshot.status)
                    .is_ok_and(PetStatus::is_world_present);
            let command = active.pet_actor.as_ref().map(|pet| {
                WorldCommand::UpdateOwnerPet {
                    player_id: active.id,
                    session_id,
                    identity: owner.identity.clone(),
                    pet_identity: pet.identity.clone(),
                }
            });
            (
                command,
                active
                    .charms
                    .active_at(ItemTemplateId(522), unix_time_millis()),
                dead_world_present,
            )
        };
        if may_feed {
            self.try_feed_charmed_pet(session_id);
        }
        let Some(command) = command else {
            if needs_dead_pet_revive {
                self.revive_unregistered_dead_pet(session_id);
            }
            return;
        };
        match self.world.execute(command) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(WorldError::PetNotFound(_)) if needs_dead_pet_revive => {
                self.revive_unregistered_dead_pet(session_id);
            }
            Err(_) => {}
        }
    }

    fn revive_unregistered_dead_pet(&self, session_id: u64) {
        let prepared = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            let Some(pet) = active.player.pet.as_ref() else {
                return;
            };
            if pet.hp > 0 || pet.fusion_type != 0 {
                return;
            }
            let Ok(status) = PetStatus::try_from(pet.status) else {
                return;
            };
            if !status.is_world_present() {
                return;
            }
            let Some(derived) = active.pet_derived_stats_at(unix_time_millis()) else {
                return;
            };
            let revived_hp = derived.max_hp.max(1);
            let revived_mp = derived.max_mp.max(1);
            let mut candidate = active.as_ref().clone();
            if let Some(candidate_pet) = candidate.pet.as_mut() {
                candidate_pet.hp = revived_hp;
                candidate_pet.mp = revived_mp;
            }
            let Some(world_pet) = self.world_pet_with_status(&candidate, status) else {
                return;
            };
            let world_pet = active.preserve_pet_actor(world_pet);
            let actor_identity = world_pet.actor_identity();
            (active.id, revived_hp, revived_mp, actor_identity, world_pet)
        };
        let (player_id, revived_hp, revived_mp, actor_identity, world_pet) = prepared;
        let Ok(response) = self
            .world
            .execute(WorldCommand::RegisterPet { pet: world_pet })
        else {
            return;
        };
        let revived_pet = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                return;
            };
            if active.id != player_id {
                return;
            }
            active.bind_pet_actor(actor_identity, &response);
            let Some(pet) = active.player.pet.as_mut() else {
                return;
            };
            pet.hp = revived_hp;
            pet.mp = revived_mp;
            active.dirty_generation = active.dirty_generation.wrapping_add(1);
            pet.clone()
        };
        self.dispatch_world_response(&response);
        let sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .cloned();
        if let Some(sender) = sender {
            if let Ok(detail) =
                encode_pet_detail(&self.catalog(), &revived_pet, self.client_version(session_id))
            {
                let _ = sender.send(detail);
            }
            let pet_id = PlayerId(player_id.0.saturating_neg());
            if let Ok(chat) = encode_zone_chat(pet_id, "Sư phụ ơi, con đã hồi sinh rồi!") {
                let _ = sender.send(chat);
            }
        }
    }
}
