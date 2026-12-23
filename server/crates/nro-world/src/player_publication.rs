use crate::combat_observation::CombatObservationScopeSource;
use crate::{ActorIdentity, ZoneKey};
use nro_domain::PlayerId;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerPresenceContext {
    pub sequence: u64,
    pub zone: Option<ZoneKey>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PlayerPublicationSource(Arc<Mutex<PlayerPresenceContext>>);

impl PartialEq for PlayerPublicationSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerPublicationSource {}

#[derive(Clone, Debug)]
pub struct PlayerPublicationWitness(Weak<Mutex<PlayerPresenceContext>>);

impl PartialEq for PlayerPublicationWitness {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerPublicationWitness {}

impl PlayerPublicationWitness {
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.0.strong_count() != 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerActorContext {
    pub identity: ActorIdentity,
    pub session_id: u64,
    pub zone: ZoneKey,
    pub sequence: u64,
    pub presence: PlayerPresenceContext,
    pub publication: Option<PlayerPublicationAuthorization>,
    pub(crate) source: PlayerPublicationSource,
    pub(crate) scope_source: CombatObservationScopeSource,
}

impl PlayerActorContext {
    #[must_use]
    pub fn for_encoding(zone: ZoneKey) -> Self {
        Self {
            identity: ActorIdentity::default(),
            session_id: 0,
            zone,
            sequence: 0,
            presence: PlayerPresenceContext::default(),
            publication: None,
            source: PlayerPublicationSource::default(),
            scope_source: CombatObservationScopeSource::default(),
        }
    }

    pub(crate) fn issue(&mut self, sequence: u64, zone: Option<ZoneKey>) {
        self.sequence = sequence;
        self.presence = PlayerPresenceContext { sequence, zone };
        *self
            .source
            .0
            .lock()
            .expect("player publication source poisoned") = self.presence;
    }

    pub(crate) fn seal_current(&mut self, player_id: PlayerId) -> bool {
        let current = self
            .source
            .0
            .lock()
            .expect("player publication source poisoned");
        if current.sequence == 0 || current.zone != Some(self.zone) {
            return false;
        }
        self.sequence = current.sequence;
        self.presence = *current;
        self.publication = Some(PlayerPublicationAuthorization(Arc::new(
            PublicationRecord {
                player_id,
                identity: self.identity.clone(),
                session_id: self.session_id,
                zone: self.zone,
                sequence: self.sequence,
                presence: self.presence,
                latest: *current,
                source: self.source.clone(),
                scope_source: self.scope_source.clone(),
                recipients: HashMap::new(),
                published_sessions: Mutex::new(HashSet::new()),
            },
        )));
        true
    }

    pub(crate) fn seal(
        &mut self,
        player_id: PlayerId,
        recipients: HashMap<PlayerId, PlayerActorContext>,
    ) {
        let latest = *self
            .source
            .0
            .lock()
            .expect("player publication source poisoned");
        let recipients = recipients
            .into_iter()
            .map(|(recipient_id, actor)| {
                let presence = *actor
                    .source
                    .0
                    .lock()
                    .expect("player publication source poisoned");
                (
                    recipient_id,
                    RecipientPublicationRecord {
                        identity: actor.identity,
                        session_id: actor.session_id,
                        source: actor.source,
                        presence,
                    },
                )
            })
            .collect();
        self.publication = Some(PlayerPublicationAuthorization(Arc::new(
            PublicationRecord {
                player_id,
                identity: self.identity.clone(),
                session_id: self.session_id,
                zone: self.zone,
                sequence: self.sequence,
                presence: self.presence,
                latest,
                source: self.source.clone(),
                scope_source: self.scope_source.clone(),
                recipients,
                published_sessions: Mutex::new(HashSet::new()),
            },
        )));
    }
}

#[derive(Debug)]
struct RecipientPublicationRecord {
    identity: ActorIdentity,
    session_id: u64,
    source: PlayerPublicationSource,
    presence: PlayerPresenceContext,
}

#[derive(Debug)]
struct PublicationRecord {
    player_id: PlayerId,
    identity: ActorIdentity,
    session_id: u64,
    zone: ZoneKey,
    sequence: u64,
    presence: PlayerPresenceContext,
    latest: PlayerPresenceContext,
    source: PlayerPublicationSource,
    scope_source: CombatObservationScopeSource,
    recipients: HashMap<PlayerId, RecipientPublicationRecord>,
    published_sessions: Mutex<HashSet<u64>>,
}

#[derive(Clone, Debug)]
pub struct PlayerPublicationAuthorization(Arc<PublicationRecord>);

impl PartialEq for PlayerPublicationAuthorization {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerPublicationAuthorization {}

impl PlayerPublicationAuthorization {
    pub(crate) fn shares_actor_source(&self, other: &Self) -> bool {
        self.source_owner() == other.source_owner()
            && self.0.source == other.0.source
            && self.0.scope_source == other.0.scope_source
    }

    #[must_use]
    pub fn capture_combat_authorization(&self) -> Option<crate::PlayerCombatAuthorization> {
        crate::PlayerCombatAuthorization::issue(self.clone(), self.0.scope_source.clone())
    }

    #[must_use]
    pub fn source_owner(&self) -> (PlayerId, u64, ActorIdentity) {
        (self.0.player_id, self.0.session_id, self.0.identity.clone())
    }

    #[must_use]
    pub fn authorizes(
        &self,
        player_id: PlayerId,
        zone: ZoneKey,
        actor: &PlayerActorContext,
    ) -> bool {
        self.0.player_id == player_id
            && self.0.zone == zone
            && actor.zone == zone
            && self.0.identity == actor.identity
            && self.0.session_id == actor.session_id
            && self.0.sequence == actor.sequence
            && self.0.presence == actor.presence
            && self.0.source == actor.source
            && self.0.scope_source == actor.scope_source
            && actor.sequence != 0
            && actor.presence.sequence == actor.sequence
            && self.is_current()
    }

    #[must_use]
    pub fn is_current(&self) -> bool {
        *self
            .0
            .source
            .0
            .lock()
            .expect("player publication source poisoned")
            == self.0.latest
    }

    #[must_use]
    pub fn latest_presence(&self) -> PlayerPresenceContext {
        self.0.latest
    }

    #[must_use]
    pub fn witness(&self) -> PlayerPublicationWitness {
        PlayerPublicationWitness(Arc::downgrade(&self.0.source.0))
    }

    #[must_use]
    pub fn authorizes_recipient(
        &self,
        player_id: PlayerId,
        session_id: u64,
        actor: &PlayerActorContext,
    ) -> bool {
        self.0.recipients.get(&player_id).is_some_and(|recipient| {
            recipient.session_id == session_id
                && actor.session_id == session_id
                && recipient.identity == actor.identity
                && recipient.source == actor.source
                && recipient.presence == actor.presence
                && actor.presence.zone == Some(self.0.zone)
        })
    }

    #[must_use]
    pub fn was_published(&self, session_id: u64) -> bool {
        self.0
            .published_sessions
            .lock()
            .expect("player delivery record poisoned")
            .contains(&session_id)
    }

    pub fn record_published(&self, session_id: u64) {
        self.0
            .published_sessions
            .lock()
            .expect("player delivery record poisoned")
            .insert(session_id);
    }

    pub fn publish_if_current<ResultValue>(
        authorizations: &[Self],
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        let mut sources = authorizations
            .iter()
            .map(|authorization| authorization.0.source.clone())
            .collect::<Vec<_>>();
        sources.sort_by_key(|source| Arc::as_ptr(&source.0) as usize);
        sources.dedup();
        let guards = sources
            .iter()
            .map(|source| source.0.lock().expect("player publication source poisoned"))
            .collect::<Vec<_>>();
        if authorizations.iter().any(|authorization| {
            let index = sources
                .iter()
                .position(|source| *source == authorization.0.source)
                .expect("publication source exists");
            *guards[index] != authorization.0.latest
        }) {
            return None;
        }
        Some(publish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{MapId, ZoneId};
    use std::{sync::mpsc, thread, time::Duration};

    #[test]
    fn final_enqueue_holds_the_source_lease_until_publication_finishes() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut actor = PlayerActorContext::for_encoding(zone);
        actor.issue(1, Some(zone));
        actor.seal(PlayerId(1), HashMap::new());
        let authorization = actor.publication.as_ref().unwrap().clone();
        let publication = authorization.clone();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let publisher = thread::spawn(move || {
            PlayerPublicationAuthorization::publish_if_current(&[publication], || {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                42
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let (retired_tx, retired_rx) = mpsc::channel();
        let retirement = thread::spawn(move || {
            attempt_tx.send(()).unwrap();
            actor.issue(2, None);
            retired_tx.send(()).unwrap();
        });
        attempt_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(matches!(
            retired_rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        release_tx.send(()).unwrap();
        assert_eq!(publisher.join().unwrap(), Some(42));
        retired_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        retirement.join().unwrap();
        assert!(!authorization.is_current());
        assert_eq!(
            PlayerPublicationAuthorization::publish_if_current(&[authorization], || panic!(
                "stale enqueue ran"
            )),
            None::<()>
        );
    }
}
