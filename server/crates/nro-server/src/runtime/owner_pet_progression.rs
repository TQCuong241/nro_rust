use super::{
    RuntimeHandler, SessionPlayerOwner, SessionRegistry, SessionState,
    player_publication::publish_player_batch, unix_time_millis,
};
use crate::logging::{self, Level};
use nro_data::GameCatalog;
use nro_domain::{PetSnapshot, PetStatus};
use nro_network::SessionSender;
use nro_services::{
    PreparedPetProgression, encode_pet_base_stats, encode_pet_detail, prepare_pet_progression,
};
use nro_world::{ActorIdentity, World, WorldCommand, WorldResponse, WorldTask, ZoneKey};
use std::{
    collections::HashMap,
    sync::{Mutex, RwLock},
};

struct OwnerPetProgression {
    owner: SessionPlayerOwner,
    pet_identity: Option<ActorIdentity>,
    source_pet: PetSnapshot,
    prepared: PreparedPetProgression,
    now_ms: u64,
    seed: u64,
    client_version: u16,
}

impl RuntimeHandler {
    pub(super) fn update_owner_pet_progression(&self, session_id: u64, now_ms: u64) {
        let (owner, pet_identity, source_pet) = {
            let Ok(sessions) = self.sessions.try_lock() else {
                return;
            };
            let Some(owner) = sessions.current_owner_for_session(session_id) else {
                return;
            };
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            let Some(pet) = active.pet.as_ref() else {
                return;
            };
            let Ok(status) = PetStatus::try_from(pet.status) else {
                return;
            };
            let pet_identity = active
                .pet_actor
                .as_ref()
                .map(|actor| actor.identity.clone());
            if pet_identity.is_none() && status.is_world_present() {
                return;
            }
            (owner, pet_identity, pet.clone())
        };
        let catalog = self.catalog();
        let seed = self.next_drop_entropy();
        let prepared = match prepare_pet_progression(&catalog, &source_pet, seed) {
            Ok(Some(prepared)) => prepared,
            Ok(None) => return,
            Err(error) => {
                Self::log_pet_progression_error(owner.player_id, "pet_progression_failed", error);
                return;
            }
        };
        let request = OwnerPetProgression {
            owner,
            pet_identity,
            source_pet,
            prepared,
            now_ms,
            seed,
            client_version: self.client_version(session_id),
        };
        let sessions = self.sessions.clone();
        let outbound = self.outbound.clone();
        let player_id = request.owner.player_id;
        if let Err(error) = self
            .world
            .execute(WorldCommand::MaintenanceTask(WorldTask::new(
                move |world| {
                    Self::advance_pet_progression_on_world(
                        world, &sessions, &outbound, &catalog, request,
                    );
                    Ok(WorldResponse::default())
                },
            )))
        {
            Self::log_pet_progression_error(player_id, "pet_progression_sync_failed", error);
        }
    }

    fn advance_pet_progression_on_world(
        world: &mut World,
        sessions: &Mutex<SessionRegistry>,
        outbound: &RwLock<HashMap<u64, SessionSender>>,
        catalog: &GameCatalog,
        request: OwnerPetProgression,
    ) {
        let session_id = request.owner.session_id;
        let Ok(mut sessions) = sessions.try_lock() else {
            return;
        };
        if sessions.current_owner_for_session(session_id).as_ref() != Some(&request.owner) {
            return;
        }
        let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
            return;
        };
        if active.pet_actor.as_ref().map(|actor| &actor.identity) != request.pet_identity.as_ref() {
            return;
        }
        let Some(owner_actor) = active.player_publication.actor.as_ref() else {
            return;
        };
        let Some(authorization) = owner_actor.publication.clone() else {
            return;
        };
        let zone = ZoneKey {
            map_id: active.map_id,
            zone_id: active.zone_id,
        };
        if !authorization.authorizes(active.id, zone, owner_actor) {
            return;
        }
        let Some(current) = active.pet.as_ref() else {
            return;
        };
        let Ok(status) = PetStatus::try_from(current.status) else {
            return;
        };
        if request.pet_identity.is_none() && status.is_world_present() {
            return;
        }
        let prepared = if *current == request.source_pet {
            request.prepared
        } else {
            match prepare_pet_progression(catalog, current, request.seed) {
                Ok(Some(prepared)) => prepared,
                Ok(None) => return,
                Err(error) => {
                    Self::log_pet_progression_error(active.id, "pet_progression_failed", error);
                    return;
                }
            }
        };
        let Ok(outbound) = outbound.try_read() else {
            return;
        };
        let mut next = active.player.as_ref().clone();
        next.pet = Some(prepared.pet);
        next.refresh_derived_vitals_at(request.now_ms);
        if let Some(identity) = request.pet_identity {
            let Some(pet) =
                Self::build_world_pet_with_catalog(catalog, &next, PetStatus::Follow, true)
            else {
                return;
            };
            let response = match world.execute(WorldCommand::SyncPetProgression {
                master_id: next.id,
                session_id,
                identity,
                sync: pet.sync_state(),
            }) {
                Ok(response) => response,
                Err(error) => {
                    Self::log_pet_progression_error(
                        active.id,
                        "pet_progression_sync_failed",
                        error,
                    );
                    return;
                }
            };
            active.capture_pet_world_response(&response, &mut next);
        }
        **active = next;
        active.refresh_magic_tree_at(unix_time_millis());
        let Some(pet) = active.pet.as_ref() else {
            return;
        };
        let Ok(detail) = encode_pet_detail(catalog, pet, request.client_version) else {
            return;
        };
        if let Some(sender) = outbound.get(&session_id) {
            let _ = publish_player_batch(std::slice::from_ref(&authorization), || {
                if prepared.outcome.stat_upgrades > 0 {
                    let _ = sender.send(encode_pet_base_stats(pet));
                }
                let _ = sender.send(detail);
            });
        }
    }

    fn log_pet_progression_error(
        player_id: nro_domain::PlayerId,
        event: &'static str,
        error: impl std::fmt::Display,
    ) {
        logging::event(
            Level::Warn,
            "pet",
            event,
            &[
                ("player_id", player_id.to_string()),
                ("error", error.to_string()),
            ],
        );
    }
}
