use crate::{
    ActorIdentity, PlayerActorContext, PlayerPublicationAuthorization, WorldEvent, WorldResponse,
    ZoneKey,
};
use nro_domain::PlayerId;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default)]
pub(crate) struct CombatObservationScopeSource(Arc<Mutex<Option<ActorIdentity>>>);

impl PartialEq for CombatObservationScopeSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CombatObservationScopeSource {}

impl CombatObservationScopeSource {
    pub(crate) fn bind(&self, scope: ActorIdentity) {
        *self.0.lock().expect("combat observation scope poisoned") = Some(scope);
    }
    pub(crate) fn snapshot(&self) -> Option<ActorIdentity> {
        self.0
            .lock()
            .expect("combat observation scope poisoned")
            .clone()
    }

    pub(crate) fn with_current<ResultValue>(
        &self,
        scope: Option<&ActorIdentity>,
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        let current = self.0.lock().expect("combat observation scope poisoned");
        (current.as_ref() == scope).then(publish)
    }
}

#[derive(Clone, Debug)]
pub struct PlayerCombatObservation(Arc<CombatObservationRecord>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerCombatConsumer {
    BossReward,
    MobProgression,
    VanHonPhien,
}

#[derive(Debug)]
struct CombatObservationRecord {
    actor: PlayerActorContext,
    event: WorldEvent,
    event_index: usize,
    boss_canonical_id: Option<i32>,
    consumed: Mutex<Vec<ActorIdentity>>,
    actor_consumed: Mutex<Vec<PlayerCombatConsumer>>,
    scope_source: CombatObservationScopeSource,
    scope: Option<ActorIdentity>,
}

impl PartialEq for PlayerCombatObservation {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerCombatObservation {}

impl PlayerCombatObservation {
    pub(crate) fn issue(
        actor: PlayerActorContext,
        event: WorldEvent,
        event_index: usize,
        boss_canonical_id: Option<i32>,
        scope_source: CombatObservationScopeSource,
    ) -> Self {
        let scope = scope_source.snapshot();
        Self(Arc::new(CombatObservationRecord {
            actor,
            event,
            event_index,
            boss_canonical_id,
            consumed: Mutex::new(Vec::new()),
            actor_consumed: Mutex::new(Vec::new()),
            scope_source,
            scope,
        }))
    }

    #[must_use]
    pub fn source_authorization(&self) -> &PlayerPublicationAuthorization {
        self.0
            .actor
            .publication
            .as_ref()
            .expect("World combat observation has a sealed source")
    }

    #[must_use]
    pub fn zone(&self) -> ZoneKey {
        self.0.actor.zone
    }

    #[must_use]
    pub fn event(&self) -> &WorldEvent {
        &self.0.event
    }

    #[must_use]
    pub fn event_index(&self) -> usize {
        self.0.event_index
    }

    #[must_use]
    pub fn scope(&self) -> Option<&ActorIdentity> {
        self.0.scope.as_ref()
    }

    #[must_use]
    pub fn boss_canonical_id(&self) -> Option<i32> {
        self.0.boss_canonical_id
    }

    #[must_use]
    pub fn is_present(&self, response: &WorldResponse) -> bool {
        response
            .updates
            .iter()
            .any(|update| update.event == self.0.event)
    }

    pub fn consume_for_actor<ResultValue>(
        &self,
        consumer: PlayerCombatConsumer,
        response: &WorldResponse,
        actor: &PlayerActorContext,
        consume: impl FnOnce() -> Option<ResultValue>,
    ) -> Option<ResultValue> {
        let supported = match consumer {
            PlayerCombatConsumer::BossReward => matches!(
                self.0.event,
                WorldEvent::BossDamaged { died: true, .. }
                    | WorldEvent::PetBossDamaged { died: true, .. }
                    | WorldEvent::EggMinionKilledBoss { .. }
            ),
            PlayerCombatConsumer::MobProgression => {
                matches!(self.0.event, WorldEvent::MobDamaged { damage, .. } if damage > 0)
            }
            PlayerCombatConsumer::VanHonPhien => matches!(
                self.0.event,
                WorldEvent::MobDamaged { died: true, .. }
                    | WorldEvent::PetMobDamaged { died: true, .. }
            ),
        };
        if !supported || !self.actor_event_is_present(response) {
            return None;
        }
        let current = actor.publication.as_ref()?;
        let source = self.source_authorization();
        let (player_id, _, _) = source.source_owner();
        if !source.shares_actor_source(current) || !current.authorizes(player_id, actor.zone, actor)
        {
            return None;
        }
        let mut consumed = self
            .0
            .actor_consumed
            .lock()
            .expect("actor combat receipts poisoned");
        if consumed.contains(&consumer) {
            return None;
        }
        PlayerPublicationAuthorization::publish_if_current(std::slice::from_ref(current), || {
            let result = consume()?;
            consumed.push(consumer);
            Some(result)
        })
        .flatten()
    }

    fn actor_event_is_present(&self, response: &WorldResponse) -> bool {
        let without_drops = |mut event| {
            match &mut event {
                WorldEvent::MobDamaged { drops, .. } | WorldEvent::PetMobDamaged { drops, .. } => {
                    drops.clear();
                }
                _ => return None,
            }
            Some(event)
        };
        let Some(expected) = without_drops(self.0.event.clone()) else {
            return self.is_present(response);
        };
        response.updates.iter().any(|update| {
            without_drops(update.event.clone()).is_some_and(|candidate| candidate == expected)
        })
    }

    pub fn consume_if_current<ResultValue>(
        &self,
        consumer: &ActorIdentity,
        consume: impl FnOnce() -> Option<ResultValue>,
    ) -> Option<ResultValue> {
        let mut consumed = self
            .0
            .consumed
            .lock()
            .expect("combat observation receipts poisoned");
        if consumed.contains(consumer) {
            return None;
        }
        let authorization = self.source_authorization();
        let (player_id, _, _) = authorization.source_owner();
        if !authorization.authorizes(player_id, self.zone(), &self.0.actor) {
            return None;
        }
        self.publish_if_current(&[], || {
            let result = consume()?;
            consumed.push(consumer.clone());
            Some(result)
        })
        .flatten()
    }

    pub fn publish_if_current<ResultValue>(
        &self,
        additional: &[PlayerPublicationAuthorization],
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        let scope = self
            .0
            .scope_source
            .0
            .lock()
            .expect("combat observation scope poisoned");
        if *scope != self.0.scope {
            return None;
        }
        let mut authorizations = vec![self.source_authorization().clone()];
        authorizations.extend_from_slice(additional);
        PlayerPublicationAuthorization::publish_if_current(&authorizations, publish)
    }
}

pub(crate) fn combat_event_source(event: &WorldEvent) -> Option<(PlayerId, ZoneKey)> {
    match event {
        WorldEvent::BossDamaged {
            player_id, zone, ..
        }
        | WorldEvent::MobDamaged {
            player_id, zone, ..
        } => Some((*player_id, *zone)),
        WorldEvent::PetBossDamaged {
            master_id, zone, ..
        }
        | WorldEvent::PetPlayerDamaged {
            master_id, zone, ..
        }
        | WorldEvent::PetMobDamaged {
            master_id,
            zone,
            died: true,
            ..
        } => Some((*master_id, *zone)),
        WorldEvent::PlayerDamaged {
            attacker_id: Some(attacker_id),
            zone,
            ..
        } => Some((*attacker_id, *zone)),
        WorldEvent::EggMinionKilledBoss { owner_id, zone, .. }
        | WorldEvent::EggMinionAttackedPlayer { owner_id, zone, .. } => Some((*owner_id, *zone)),
        _ => None,
    }
}

pub(crate) fn combat_event_boss(event: &WorldEvent) -> Option<i32> {
    match event {
        WorldEvent::BossDamaged { boss_id, .. }
        | WorldEvent::PetBossDamaged { boss_id, .. }
        | WorldEvent::EggMinionKilledBoss { boss_id, .. } => Some(*boss_id),
        _ => None,
    }
}
