use super::player_publication::{
    PlayerDeliveryState, PlayerPacketStamp, authorizes_player_publication, next_player_delivery,
    player_packet_stamp, publish_player_batch,
};
use super::{
    ActivePlayerSession, PetActorState, RuntimeHandler, SessionRegistry, SessionState,
    combat_event_zone, filter_targeted_messages_for_player,
};
use crate::logging::{self, Level};
use nro_domain::PlayerId;
use nro_network::SessionSender;
use nro_protocol::Message;
use nro_services::{
    ServiceError, TargetedMessage, encode_pet_detail, encode_targeted_world_update,
};
use nro_world::{
    ActorIdentity, PetActorContext, PetPresenceContext, WorldEvent, WorldResponse, WorldUpdate,
    ZoneKey,
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PetDeliveryState {
    identity: ActorIdentity,
    session_id: u64,
    source_presence: PetPresenceContext,
    presence_event_sequence: u64,
    hp_sequence: u64,
    chat_sequence: u64,
}

pub(crate) struct OwnerDeparturePackets {
    pub(crate) session_id: u64,
    pub(crate) player_id: PlayerId,
    pub(crate) zone: ZoneKey,
    pub(crate) prefix: Vec<Message>,
    pub(crate) suffix: Vec<Message>,
}

struct PreparedOwnerDeparture {
    packets: OwnerDeparturePackets,
    authorization: nro_world::PetDepartureAuthorization,
    delivery: PetDeliveryState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PetRetirementReceipt {
    master_id: PlayerId,
    pet_id: PlayerId,
    zone: ZoneKey,
    actor: PetActorContext,
    successor: PetActorContext,
}

impl PetRetirementReceipt {
    pub(crate) fn from_replacement(
        active: &ActivePlayerSession,
        identity: &ActorIdentity,
        response: &WorldResponse,
    ) -> Option<Self> {
        let owned = active.pet_actor.as_ref()?;
        for (index, update) in response.updates.iter().enumerate() {
            let WorldEvent::PetLeft {
                master_id,
                pet_id,
                zone,
                actor,
            } = &update.event
            else {
                continue;
            };
            if !active.owns_pet_event(*master_id, *pet_id, *zone, actor)
                || actor.presence.sequence != actor.sequence
                || actor.presence.zone.is_some()
                || actor.sequence <= owned.presence_event_sequence
                || actor.sequence < owned.presence_sequence
            {
                continue;
            }
            for next in &response.updates[index + 1..] {
                let WorldEvent::PetJoined {
                    master_id: next_master,
                    pet_id: next_pet,
                    zone: next_zone,
                    actor: successor,
                    ..
                } = &next.event
                else {
                    continue;
                };
                if next_master == master_id
                    && next_pet == pet_id
                    && successor.identity == *identity
                    && successor.session_id == active.session_id
                    && successor.zone == *next_zone
                    && successor.sequence > actor.sequence
                    && successor.presence.sequence == successor.sequence
                    && successor.presence.zone == Some(*next_zone)
                {
                    return Some(Self {
                        master_id: *master_id,
                        pet_id: *pet_id,
                        zone: *zone,
                        actor: actor.clone(),
                        successor: successor.clone(),
                    });
                }
            }
        }
        None
    }

    pub(crate) fn authorizes(
        &self,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: &PetActorContext,
    ) -> bool {
        self.master_id == master_id
            && self.pet_id == pet_id
            && self.zone == zone
            && self.actor == *actor
    }

    pub(crate) fn matches_successor(&self, actor: &PetActorContext) -> bool {
        self.successor == *actor
    }

    pub(crate) fn is_bound_to(&self, identity: &ActorIdentity, session_id: u64) -> bool {
        self.successor.identity == *identity && self.successor.session_id == session_id
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum PetPacketKind {
    Joined,
    Left,
    Damage,
    Chat,
}

struct PetPacketStamp {
    master_id: PlayerId,
    pet_id: PlayerId,
    zone: ZoneKey,
    actor: PetActorContext,
    kind: PetPacketKind,
    event_session_id: Option<u64>,
}

struct PetPublicationCohort {
    source_presence: PetPresenceContext,
    wire_hp_sequence: u64,
    retirement_successor: bool,
}

struct PreparedWorldUpdate<'update> {
    update: Cow<'update, WorldUpdate>,
    stamp: Option<PetPacketStamp>,
    player_stamp: Option<PlayerPacketStamp>,
}

struct PendingWorldBatch {
    sender: SessionSender,
    messages: Vec<Message>,
    pet_deliveries: HashMap<PlayerId, PetDeliveryState>,
    departures: Vec<nro_world::PetDepartureAuthorization>,
    player_deliveries: HashMap<PlayerId, PlayerDeliveryState>,
    player_publications: Vec<nro_world::PlayerPublicationAuthorization>,
    player_guards: Vec<nro_world::PlayerPublicationAuthorization>,
}

struct WorldPacketBatchBuilder<'registry> {
    sessions: &'registry SessionRegistry,
    outbound: &'registry HashMap<u64, SessionSender>,
    batches: HashMap<u64, PendingWorldBatch>,
}

fn pet_packet_stamp(event: &WorldEvent) -> Option<PetPacketStamp> {
    let (master_id, pet_id, zone, actor, kind, event_session_id) = match event {
        WorldEvent::PetJoined {
            master_id,
            pet_id,
            zone,
            actor,
            ..
        } => (
            *master_id,
            *pet_id,
            *zone,
            actor,
            PetPacketKind::Joined,
            None,
        ),
        WorldEvent::PetLeft {
            master_id,
            pet_id,
            zone,
            actor,
        } => (*master_id, *pet_id, *zone, actor, PetPacketKind::Left, None),
        WorldEvent::BossPetDamaged {
            master_id,
            pet_id,
            zone,
            actor,
            session_id,
            ..
        } => (
            *master_id,
            *pet_id,
            *zone,
            actor,
            PetPacketKind::Damage,
            Some(*session_id),
        ),
        WorldEvent::PetPointsRecovered {
            master_id,
            pet_id,
            zone,
            actor,
            session_id,
            ..
        } => (
            *master_id,
            *pet_id,
            *zone,
            actor,
            PetPacketKind::Damage,
            Some(*session_id),
        ),
        WorldEvent::PetRevived {
            master_id,
            pet_id,
            zone,
            actor,
            session_id,
            ..
        } => (
            *master_id,
            *pet_id,
            *zone,
            actor,
            PetPacketKind::Damage,
            Some(*session_id),
        ),
        WorldEvent::PetRevivalChat {
            master_id,
            pet_id,
            zone,
            actor,
            session_id,
        } => (
            *master_id,
            *pet_id,
            *zone,
            actor,
            PetPacketKind::Chat,
            Some(*session_id),
        ),
        _ => return None,
    };
    Some(PetPacketStamp {
        master_id,
        pet_id,
        zone,
        actor: actor.clone(),
        kind,
        event_session_id,
    })
}

fn owned_pet_context(
    sessions: &SessionRegistry,
    stamp: &PetPacketStamp,
) -> Option<(PetActorState, i64)> {
    let session_id = sessions.session_for_player(stamp.master_id)?;
    let SessionState::Active(active) = sessions.get(&session_id)? else {
        return None;
    };
    if !active.owns_pet_event(stamp.master_id, stamp.pet_id, stamp.zone, &stamp.actor) {
        return None;
    }
    let source_valid = match stamp.kind {
        PetPacketKind::Joined => {
            stamp.actor.presence.sequence == stamp.actor.sequence
                && stamp.actor.presence.zone == Some(stamp.zone)
        }
        PetPacketKind::Left => {
            stamp.actor.presence.sequence == stamp.actor.sequence
                && stamp.actor.presence.zone.is_none()
        }
        PetPacketKind::Damage | PetPacketKind::Chat => {
            stamp.event_session_id == Some(stamp.actor.session_id)
                && stamp.actor.presence.sequence != 0
                && stamp.actor.presence.zone == Some(stamp.zone)
        }
    };
    if !source_valid {
        return None;
    }
    Some((
        active.pet_actor.as_ref()?.clone(),
        active.player.pet.as_ref()?.hp,
    ))
}

fn publication_cohorts(
    sessions: &SessionRegistry,
    response: &WorldResponse,
) -> HashMap<PlayerId, PetPublicationCohort> {
    let mut cohorts = HashMap::new();
    for update in &response.updates {
        let Some(stamp) = pet_packet_stamp(&update.event) else {
            continue;
        };
        if owned_pet_context(sessions, &stamp).is_none() {
            continue;
        }
        let cohort = cohorts
            .entry(stamp.master_id)
            .or_insert(PetPublicationCohort {
                source_presence: stamp.actor.presence,
                wire_hp_sequence: 0,
                retirement_successor: false,
            });
        if stamp.kind == PetPacketKind::Joined
            && let Some(session_id) = sessions.session_for_player(stamp.master_id)
            && let Some(SessionState::Active(active)) = sessions.get(&session_id)
            && let Some(receipt) = active
                .pet_actor
                .as_ref()
                .and_then(|owned| owned.retirement.as_ref())
            && receipt.matches_successor(&stamp.actor)
        {
            cohort.retirement_successor = true;
        }
        if stamp.actor.presence.sequence > cohort.source_presence.sequence {
            cohort.source_presence = stamp.actor.presence;
        }
        if matches!(stamp.kind, PetPacketKind::Joined | PetPacketKind::Damage) {
            cohort.wire_hp_sequence = cohort.wire_hp_sequence.max(stamp.actor.sequence);
        }
    }
    cohorts
}

fn prepare_world_update<'update>(
    sessions: &SessionRegistry,
    cohorts: &HashMap<PlayerId, PetPublicationCohort>,
    update: &'update WorldUpdate,
) -> Option<PreparedWorldUpdate<'update>> {
    let mut prepared = PreparedWorldUpdate {
        update: Cow::Borrowed(update),
        stamp: pet_packet_stamp(&update.event),
        player_stamp: player_packet_stamp(&update.event),
    };
    if prepared
        .player_stamp
        .as_ref()
        .is_some_and(|stamp| !authorizes_player_publication(sessions, stamp))
    {
        return None;
    }
    let Some(stamp) = &prepared.stamp else {
        return Some(prepared);
    };
    if stamp.kind == PetPacketKind::Left
        && sessions.authorizes_terminal_pet_departure(
            stamp.master_id,
            stamp.pet_id,
            stamp.zone,
            &stamp.actor,
        )
    {
        return Some(prepared);
    }
    if stamp.kind == PetPacketKind::Left
        && sessions.authorizes_pet_retirement(
            stamp.master_id,
            stamp.pet_id,
            stamp.zone,
            &stamp.actor,
        )
    {
        let session_id = sessions.session_for_player(stamp.master_id)?;
        let SessionState::Active(active) = sessions.get(&session_id)? else {
            return None;
        };
        let owned = active.pet_actor.as_ref()?;
        let cohort = cohorts.get(&stamp.master_id)?;
        if !cohort.retirement_successor
            || owned.presence_sequence != cohort.source_presence.sequence
            || owned.zone != cohort.source_presence.zone
        {
            return None;
        }
        return Some(prepared);
    }
    let (owned, current_hp) = owned_pet_context(sessions, stamp)?;
    if stamp.kind == PetPacketKind::Chat
        && (current_hp <= 0 || stamp.actor.sequence < owned.hp_sequence)
    {
        return None;
    }
    let cohort = cohorts.get(&stamp.master_id)?;
    if owned.presence_sequence != cohort.source_presence.sequence
        || owned.zone != cohort.source_presence.zone
    {
        return None;
    }
    if stamp.actor.presence.sequence == cohort.source_presence.sequence
        && stamp.actor.presence.zone != cohort.source_presence.zone
    {
        return None;
    }
    if stamp.kind == PetPacketKind::Damage && owned.hp_sequence != cohort.wire_hp_sequence {
        return None;
    }
    if stamp.kind == PetPacketKind::Joined
        && owned.hp_sequence > cohort.wire_hp_sequence
        && let WorldEvent::PetJoined { hp, .. } = &mut prepared.update.to_mut().event
    {
        *hp = current_hp;
    }
    Some(prepared)
}

fn next_pet_delivery(
    previous: Option<&PetDeliveryState>,
    stamp: &PetPacketStamp,
) -> Option<PetDeliveryState> {
    if previous.is_some_and(|previous| {
        (previous.identity != stamp.actor.identity || previous.session_id != stamp.actor.session_id)
            && stamp.actor.sequence
                <= previous
                    .presence_event_sequence
                    .max(previous.hp_sequence)
                    .max(previous.chat_sequence)
    }) {
        return None;
    }
    let mut next = previous
        .filter(|previous| {
            previous.identity == stamp.actor.identity
                && previous.session_id == stamp.actor.session_id
        })
        .cloned()
        .unwrap_or_else(|| PetDeliveryState {
            identity: stamp.actor.identity.clone(),
            session_id: stamp.actor.session_id,
            source_presence: PetPresenceContext::default(),
            presence_event_sequence: 0,
            hp_sequence: 0,
            chat_sequence: 0,
        });
    if stamp.actor.presence.sequence < next.source_presence.sequence
        || (stamp.actor.presence.sequence == next.source_presence.sequence
            && stamp.actor.presence.zone != next.source_presence.zone)
    {
        return None;
    }
    match stamp.kind {
        PetPacketKind::Joined | PetPacketKind::Left => {
            if stamp.actor.sequence <= next.presence_event_sequence {
                return None;
            }
            next.presence_event_sequence = stamp.actor.sequence;
            if stamp.kind == PetPacketKind::Joined {
                next.hp_sequence = next.hp_sequence.max(stamp.actor.sequence);
            }
        }
        PetPacketKind::Damage => {
            if stamp.actor.sequence <= next.hp_sequence {
                return None;
            }
            next.hp_sequence = stamp.actor.sequence;
        }
        PetPacketKind::Chat => {
            if stamp.actor.sequence <= next.chat_sequence {
                return None;
            }
            next.chat_sequence = stamp.actor.sequence;
        }
    }
    next.source_presence = stamp.actor.presence;
    Some(next)
}

fn prepare_owner_departure(
    sessions: &SessionRegistry,
    response: &WorldResponse,
    packets: OwnerDeparturePackets,
) -> Option<PreparedOwnerDeparture> {
    if sessions.session_for_player(packets.player_id) != Some(packets.session_id) {
        return None;
    }
    let SessionState::Active(active) = sessions.get(&packets.session_id)? else {
        return None;
    };
    if active.map_id != packets.zone.map_id || active.zone_id != packets.zone.zone_id {
        return None;
    }
    let (authorization, delivery) = response
        .updates
        .iter()
        .filter_map(|update| {
            let stamp = pet_packet_stamp(&update.event)?;
            if stamp.kind != PetPacketKind::Left
                || stamp.master_id != packets.player_id
                || stamp.actor.session_id != packets.session_id
                || stamp.zone != packets.zone
                || !sessions.authorizes_terminal_pet_departure(
                    stamp.master_id,
                    stamp.pet_id,
                    stamp.zone,
                    &stamp.actor,
                )
            {
                return None;
            }
            let authorization = stamp.actor.departure.as_ref()?;
            if authorization.was_published(packets.session_id) {
                return None;
            }
            let delivery = next_pet_delivery(
                active
                    .player_publication
                    .pet_deliveries
                    .get(&stamp.master_id),
                &stamp,
            )?;
            Some((authorization.clone(), delivery))
        })
        .max_by_key(|(_, delivery)| delivery.presence_event_sequence)?;
    Some(PreparedOwnerDeparture {
        packets,
        authorization,
        delivery,
    })
}

impl WorldPacketBatchBuilder<'_> {
    fn append(
        &mut self,
        messages: Vec<TargetedMessage>,
        stamp: Option<&PetPacketStamp>,
        player_stamp: Option<&PlayerPacketStamp>,
        zone: Option<ZoneKey>,
    ) {
        let recipients = messages
            .iter()
            .flat_map(|message| message.recipients.iter().copied())
            .collect::<HashSet<_>>();
        let mut allowed = HashSet::new();
        for recipient in recipients {
            let Some(session_id) = self.sessions.session_for_player(recipient) else {
                continue;
            };
            let Some(SessionState::Active(active)) = self.sessions.get(&session_id) else {
                continue;
            };
            if zone
                .is_some_and(|zone| zone.map_id != active.map_id || zone.zone_id != active.zone_id)
            {
                continue;
            }
            let Some(sender) = self.outbound.get(&session_id) else {
                continue;
            };
            let batch = self
                .batches
                .entry(session_id)
                .or_insert_with(|| PendingWorldBatch {
                    sender: sender.clone(),
                    messages: Vec::new(),
                    pet_deliveries: HashMap::new(),
                    departures: Vec::new(),
                    player_deliveries: HashMap::new(),
                    player_publications: Vec::new(),
                    player_guards: Vec::new(),
                });
            if let Some(stamp) = player_stamp {
                let authorization = stamp
                    .actor
                    .publication
                    .as_ref()
                    .expect("authorized player publication exists");
                let Some(recipient_actor) = active.player_publication.actor.as_ref() else {
                    continue;
                };
                let Some(recipient_authorization) = recipient_actor.publication.as_ref() else {
                    continue;
                };
                if !authorization.authorizes_recipient(recipient, session_id, recipient_actor)
                    || !recipient_authorization.authorizes(
                        recipient,
                        recipient_actor.zone,
                        recipient_actor,
                    )
                    || authorization.was_published(session_id)
                {
                    continue;
                }
                let previous = batch
                    .player_deliveries
                    .get(&stamp.player_id)
                    .or(active.player_publication.deliveries.get(&stamp.player_id));
                let Some(next) = next_player_delivery(previous, &stamp.actor, false) else {
                    continue;
                };
                batch.player_deliveries.insert(stamp.player_id, next);
                if !batch.player_publications.contains(authorization) {
                    batch.player_publications.push(authorization.clone());
                }
                for guard in [authorization, recipient_authorization] {
                    if !batch.player_guards.contains(guard) {
                        batch.player_guards.push(guard.clone());
                    }
                }
            }
            if let Some(stamp) = stamp {
                let departure = (stamp.kind == PetPacketKind::Left)
                    .then_some(stamp.actor.departure.as_ref())
                    .flatten();
                if departure.is_some_and(|authorization| authorization.was_published(session_id)) {
                    continue;
                }
                let previous = batch.pet_deliveries.get(&stamp.master_id).or(active
                    .player_publication
                    .pet_deliveries
                    .get(&stamp.master_id));
                let Some(next) = next_pet_delivery(previous, stamp) else {
                    continue;
                };
                batch.pet_deliveries.insert(stamp.master_id, next);
                if let Some(authorization) = departure
                    && !batch.departures.contains(authorization)
                {
                    batch.departures.push(authorization.clone());
                }
            }
            allowed.insert(session_id);
        }
        for targeted in messages {
            let mut sent = HashSet::new();
            for recipient in targeted.recipients {
                let Some(session_id) = self.sessions.session_for_player(recipient) else {
                    continue;
                };
                if allowed.contains(&session_id) && sent.insert(session_id) {
                    self.batches
                        .get_mut(&session_id)
                        .expect("accepted batch exists")
                        .messages
                        .push(targeted.message.clone());
                }
            }
        }
    }

    fn finish(self) -> HashMap<u64, PendingWorldBatch> {
        self.batches
    }
}

impl RuntimeHandler {
    pub(crate) fn dispatch_encoded_world_response(
        &self,
        response: &WorldResponse,
        excluded_player_id: Option<PlayerId>,
    ) -> Result<(), ServiceError> {
        self.dispatch_world_packet_batches(response, excluded_player_id, None)
    }

    pub(crate) fn dispatch_owner_departure_packets(
        &self,
        response: &WorldResponse,
        owner: OwnerDeparturePackets,
    ) -> Result<(), ServiceError> {
        let mut owned_response = response.clone();
        for update in &mut owned_response.updates {
            update
                .recipients
                .retain(|recipient| *recipient == owner.player_id);
        }
        self.dispatch_world_packet_batches(&owned_response, None, Some(owner))
    }

    fn dispatch_world_packet_batches(
        &self,
        response: &WorldResponse,
        excluded_player_id: Option<PlayerId>,
        owner_packets: Option<OwnerDeparturePackets>,
    ) -> Result<(), ServiceError> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        let owner_departure =
            owner_packets.and_then(|packets| prepare_owner_departure(&sessions, response, packets));
        let cohorts = publication_cohorts(&sessions, response);
        let mut builder = WorldPacketBatchBuilder {
            sessions: &sessions,
            outbound: &outbound,
            batches: HashMap::new(),
        };
        if let Some(departure) = &owner_departure {
            let owner = &departure.packets;
            let prefix = owner
                .prefix
                .iter()
                .map(|message| TargetedMessage {
                    recipients: vec![owner.player_id],
                    message: message.clone(),
                })
                .collect();
            builder.append(prefix, None, None, Some(owner.zone));
        }
        for update in &response.updates {
            let Some(prepared) = prepare_world_update(&sessions, &cohorts, update) else {
                continue;
            };
            let zone = prepared
                .stamp
                .as_ref()
                .map(|stamp| stamp.zone)
                .or_else(|| prepared.player_stamp.as_ref().map(|stamp| stamp.zone))
                .or_else(|| combat_event_zone(&prepared.update.event));
            let mut messages = encode_targeted_world_update(&prepared.update)?;
            if let WorldEvent::PetRevived { master_id, .. }
            | WorldEvent::PetPointsRecovered { master_id, .. } = &prepared.update.event
                && let Some(session_id) = sessions.session_for_player(*master_id)
                && let Some(SessionState::Active(active)) = sessions.get(&session_id)
                && let Some(pet) = active.pet.as_ref()
            {
                messages.push(TargetedMessage {
                    recipients: vec![*master_id],
                    message: encode_pet_detail(
                        &self.catalog(),
                        pet,
                        self.client_version(session_id),
                    )?,
                });
            }
            let messages = filter_targeted_messages_for_player(messages, excluded_player_id);
            builder.append(
                messages,
                prepared.stamp.as_ref(),
                prepared.player_stamp.as_ref(),
                zone,
            );
        }
        if let Some(departure) = &owner_departure {
            let owner = &departure.packets;
            let suffix = owner
                .suffix
                .iter()
                .map(|message| TargetedMessage {
                    recipients: vec![owner.player_id],
                    message: message.clone(),
                })
                .collect();
            builder.append(suffix, None, None, Some(owner.zone));
            if let Some(batch) = builder.batches.get_mut(&owner.session_id) {
                if !batch.departures.contains(&departure.authorization) {
                    batch.departures.push(departure.authorization.clone());
                }
                batch
                    .pet_deliveries
                    .insert(owner.player_id, departure.delivery.clone());
            }
        }
        for (session_id, batch) in builder.finish() {
            if batch.messages.is_empty() {
                continue;
            }
            let message_count = batch.messages.len();
            let first_command = batch
                .messages
                .first()
                .map_or_else(|| "none".to_owned(), |message| message.command.to_string());
            let Some(result) = publish_player_batch(&batch.player_guards, || {
                batch.sender.send_all_reliable(batch.messages)
            }) else {
                continue;
            };
            match result {
                Ok(()) => {
                    for publication in batch.player_publications {
                        publication.record_published(session_id);
                    }
                    for departure in batch.departures {
                        departure.record_published(session_id);
                    }
                    sessions.commit_player_deliveries(session_id, batch.player_deliveries);
                    sessions.commit_pet_deliveries(session_id, batch.pet_deliveries);
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "network",
                    "broadcast_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("messages", message_count.to_string()),
                        ("first_command", first_command),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        Ok(())
    }
}
