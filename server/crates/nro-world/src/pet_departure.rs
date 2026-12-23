use crate::{ActorIdentity, PetActorContext, PetPresenceContext, ZoneKey};
use nro_domain::PlayerId;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

#[derive(Debug)]
struct DepartureRecord {
    master_id: PlayerId,
    pet_id: PlayerId,
    identity: ActorIdentity,
    session_id: u64,
    zone: ZoneKey,
    sequence: u64,
    presence: PetPresenceContext,
    published_sessions: Mutex<HashSet<u64>>,
}

#[derive(Clone, Debug)]
pub struct PetDepartureAuthorization(Arc<DepartureRecord>);

impl PartialEq for PetDepartureAuthorization {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PetDepartureAuthorization {}

impl PetDepartureAuthorization {
    pub(crate) fn new(master_id: PlayerId, pet_id: PlayerId, actor: &PetActorContext) -> Self {
        Self(Arc::new(DepartureRecord {
            master_id,
            pet_id,
            identity: actor.identity.clone(),
            session_id: actor.session_id,
            zone: actor.zone,
            sequence: actor.sequence,
            presence: actor.presence,
            published_sessions: Mutex::new(HashSet::new()),
        }))
    }

    #[must_use]
    pub fn authorizes(
        &self,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: &PetActorContext,
    ) -> bool {
        self.0.master_id == master_id
            && self.0.pet_id == pet_id
            && self.0.zone == zone
            && self.0.identity == actor.identity
            && self.0.session_id == actor.session_id
            && self.0.zone == actor.zone
            && self.0.sequence == actor.sequence
            && self.0.presence == actor.presence
            && actor.sequence != 0
            && actor.presence.sequence == actor.sequence
            && actor.presence.zone.is_none()
    }

    #[must_use]
    pub fn was_published(&self, session_id: u64) -> bool {
        self.0
            .published_sessions
            .lock()
            .expect("departure delivery record poisoned")
            .contains(&session_id)
    }

    pub fn record_published(&self, session_id: u64) {
        self.0
            .published_sessions
            .lock()
            .expect("departure delivery record poisoned")
            .insert(session_id);
    }
}
