use super::{ActivePlayerSession, RuntimeHandler, SessionRegistry, SessionState};
use nro_domain::{PlayerId, PlayerSnapshot};
use nro_world::{
    PlayerActorContext, PlayerPublicationAuthorization, PlayerPublicationWitness, WorldEvent,
    WorldResponse, ZoneKey,
};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PlayerPublicationState {
    pub(crate) actor: Option<PlayerActorContext>,
    pub(crate) deliveries: HashMap<PlayerId, PlayerDeliveryState>,
    pub(crate) pet_deliveries: HashMap<PlayerId, super::pet_publication::PetDeliveryState>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PlayerDeliveryState {
    sequence: u64,
    witnesses: Vec<PlayerPublicationWitness>,
}

impl PlayerDeliveryState {
    pub(crate) fn is_live(&self) -> bool {
        self.witnesses.iter().any(PlayerPublicationWitness::is_live)
    }
}

pub(crate) struct PlayerPacketStamp {
    pub(crate) player_id: PlayerId,
    pub(crate) zone: ZoneKey,
    pub(crate) actor: PlayerActorContext,
}

pub(crate) fn player_packet_stamp(event: &WorldEvent) -> Option<PlayerPacketStamp> {
    let (player_id, zone, actor) = match event {
        WorldEvent::PlayerJoined {
            player_id,
            zone,
            actor,
            ..
        }
        | WorldEvent::PlayerLeft {
            player_id,
            zone,
            actor,
        } => (*player_id, *zone, actor),
        _ => return None,
    };
    Some(PlayerPacketStamp {
        player_id,
        zone,
        actor: actor.clone(),
    })
}

pub(crate) fn authorizes_player_publication(
    sessions: &SessionRegistry,
    stamp: &PlayerPacketStamp,
) -> bool {
    let Some(authorization) = stamp.actor.publication.as_ref() else {
        return false;
    };
    if !authorization.authorizes(stamp.player_id, stamp.zone, &stamp.actor) {
        return false;
    }
    match sessions
        .session_for_player(stamp.player_id)
        .and_then(|session_id| sessions.get(&session_id))
    {
        Some(SessionState::Active(active)) => {
            active.session_id == stamp.actor.session_id
                && active
                    .player_publication
                    .actor
                    .as_ref()
                    .is_some_and(|owned| {
                        owned.identity == stamp.actor.identity
                            && owned.session_id == stamp.actor.session_id
                    })
        }
        None => authorization.latest_presence().zone.is_none(),
        Some(SessionState::NeedsCharacter(_)) => false,
    }
}

pub(crate) fn next_player_delivery(
    previous: Option<&PlayerDeliveryState>,
    actor: &PlayerActorContext,
    initializer: bool,
) -> Option<PlayerDeliveryState> {
    if previous.is_some_and(|previous| {
        actor.sequence < previous.sequence || (!initializer && actor.sequence == previous.sequence)
    }) {
        return None;
    }
    let authorization = actor.publication.as_ref()?;
    let mut witnesses = previous.map_or_else(Vec::new, |previous| previous.witnesses.clone());
    witnesses.retain(PlayerPublicationWitness::is_live);
    let witness = authorization.witness();
    if !witnesses.contains(&witness) {
        witnesses.push(witness);
    }
    Some(PlayerDeliveryState {
        sequence: actor.sequence,
        witnesses,
    })
}

pub(crate) fn player_initializer_context(
    sessions: &SessionRegistry,
    session_id: u64,
    player: &PlayerSnapshot,
) -> Option<PlayerActorContext> {
    if sessions.session_for_player(player.id) != Some(session_id) {
        return None;
    }
    let SessionState::Active(active) = sessions.get(&session_id)? else {
        return None;
    };
    let actor = active.player_publication.actor.as_ref()?;
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    if active.session_id != session_id
        || active.map_id != zone.map_id
        || active.zone_id != zone.zone_id
        || actor.zone != zone
        || actor.presence.zone != Some(zone)
        || !actor
            .publication
            .as_ref()?
            .authorizes(player.id, zone, actor)
    {
        return None;
    }
    Some(actor.clone())
}

impl ActivePlayerSession {
    pub(super) fn bind_player_actor(&mut self, response: &WorldResponse) {
        for update in &response.updates {
            if let WorldEvent::PlayerJoined {
                player_id,
                zone,
                actor,
                ..
            } = &update.event
                && *player_id == self.id
                && actor.session_id == self.session_id
                && actor
                    .publication
                    .as_ref()
                    .is_some_and(|authorization| authorization.authorizes(*player_id, *zone, actor))
            {
                self.player_publication.actor = Some(actor.clone());
            }
        }
    }

    pub(super) fn observe_player_presence(&mut self, event: &WorldEvent) {
        let Some(stamp) = player_packet_stamp(event) else {
            return;
        };
        let Some(owned) = self.player_publication.actor.as_ref() else {
            return;
        };
        if self.id == stamp.player_id
            && self.session_id == stamp.actor.session_id
            && owned.identity == stamp.actor.identity
            && stamp.actor.sequence > owned.sequence
            && stamp
                .actor
                .publication
                .as_ref()
                .is_some_and(|authorization| {
                    authorization.authorizes(stamp.player_id, stamp.zone, &stamp.actor)
                })
        {
            self.player_publication.actor = Some(stamp.actor);
        }
    }
}

impl RuntimeHandler {
    pub(crate) fn filter_stale_player_publication_updates(&self, response: &mut WorldResponse) {
        let sessions = self.sessions.lock().expect("session state poisoned");
        response.updates.retain(|update| {
            player_packet_stamp(&update.event)
                .is_none_or(|stamp| authorizes_player_publication(&sessions, &stamp))
        });
    }
}

pub(crate) fn publish_player_batch<ResultValue>(
    authorizations: &[PlayerPublicationAuthorization],
    publish: impl FnOnce() -> ResultValue,
) -> Option<ResultValue> {
    PlayerPublicationAuthorization::publish_if_current(authorizations, publish)
}
