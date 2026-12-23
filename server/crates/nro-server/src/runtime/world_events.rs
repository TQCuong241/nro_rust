use super::{RuntimeHandler, SessionState};
use crate::logging::{self, Level};
use nro_domain::PlayerId;
use nro_network::{SessionContext, SessionSender};
use nro_protocol::Message;
use nro_services::{
    TargetedMessage, encode_player_death, encode_player_death_observer, encode_server_notification,
};
use nro_world::{WorldCommand, WorldError, WorldEvent, WorldResponse, WorldUpdate, ZoneKey};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const SERVER_NOTIFICATION_INTERVAL: Duration = Duration::from_millis(1_500);

impl RuntimeHandler {
    pub(crate) fn send_session_messages(
        &self,
        session_id: u64,
        messages: Vec<Message>,
        action: &'static str,
    ) {
        if messages.is_empty() {
            return;
        }
        let sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .cloned();
        if let Some(sender) = sender {
            if let Err(error) = sender.send_all_reliable(messages) {
                logging::event(
                    Level::Warn,
                    "network",
                    action,
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    pub(crate) fn dispatch_targeted(&self, messages: Vec<TargetedMessage>) {
        struct CachedBroadcastSenders {
            recipients: Vec<PlayerId>,
            senders: Vec<(u64, SessionSender)>,
        }

        struct PendingSessionBatch {
            sender: SessionSender,
            messages: Vec<Message>,
        }

        let mut cached: Option<CachedBroadcastSenders> = None;
        let mut batches: HashMap<u64, PendingSessionBatch> = HashMap::new();
        for targeted in messages {
            let senders = if let Some(prev) = &cached
                && prev.recipients.as_slice() == targeted.recipients.as_slice()
            {
                &prev.senders
            } else {
                let resolved = self.senders_for_players(&targeted.recipients);
                cached = Some(CachedBroadcastSenders {
                    recipients: targeted.recipients.clone(),
                    senders: resolved,
                });
                &cached.as_ref().expect("cached senders present").senders
            };
            for (session_id, sender) in senders {
                batches
                    .entry(*session_id)
                    .or_insert_with(|| PendingSessionBatch {
                        sender: sender.clone(),
                        messages: Vec::new(),
                    })
                    .messages
                    .push(targeted.message.clone());
            }
        }
        for (session_id, batch) in batches {
            let message_count = batch.messages.len();
            let first_command = batch
                .messages
                .first()
                .map_or_else(|| "none".to_owned(), |message| message.command.to_string());
            if let Err(error) = batch.sender.send_all_reliable(batch.messages) {
                logging::event(
                    Level::Warn,
                    "network",
                    "broadcast_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("messages", message_count.to_string()),
                        ("first_command", first_command),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    pub(crate) fn player_death_messages(&self, response: &WorldResponse) -> Vec<TargetedMessage> {
        let mut deaths: HashMap<PlayerId, (HashSet<PlayerId>, ZoneKey, bool)> = HashMap::new();
        for update in &response.updates {
            let (target_id, zone) = match &update.event {
                WorldEvent::PlayerDied {
                    player_id: target_id,
                    zone,
                    ..
                }
                | WorldEvent::PlayerDamaged {
                    target_id,
                    zone,
                    died: true,
                    ..
                }
                | WorldEvent::PetPlayerDamaged {
                    target_id,
                    zone,
                    died: true,
                    ..
                }
                | WorldEvent::BossPlayerDamaged {
                    target_id,
                    zone,
                    died: true,
                    ..
                } => (*target_id, *zone),
                WorldEvent::PlayerRevived { player_id, .. }
                    if update.recipients.contains(player_id) =>
                {
                    deaths.remove(player_id);
                    continue;
                }
                _ => continue,
            };
            let entry = deaths
                .entry(target_id)
                .or_insert_with(|| (HashSet::new(), zone, false));
            entry.0.extend(update.recipients.iter().copied());
            entry.2 |= update.recipients.contains(&target_id);
        }
        if deaths.is_empty() {
            return Vec::new();
        }

        let locations: HashMap<_, _> = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            deaths
                .keys()
                .filter_map(|&target_id| {
                    let sid = sessions.session_for_player(target_id)?;
                    match sessions.get(&sid) {
                        Some(SessionState::Active(player)) => Some((
                            player.id,
                            (
                                player.position,
                                ZoneKey {
                                    map_id: player.map_id,
                                    zone_id: player.zone_id,
                                },
                            ),
                        )),
                        _ => None,
                    }
                })
                .collect()
        };
        let mut target_ids: Vec<_> = deaths.keys().copied().collect();
        target_ids.sort_unstable();
        let mut messages = Vec::new();
        for target_id in target_ids {
            let Some((recipients, zone, target_present)) = deaths.remove(&target_id) else {
                continue;
            };
            let Some((position, current_zone)) = locations.get(&target_id).copied() else {
                continue;
            };
            if !target_present || current_zone != zone {
                continue;
            }
            messages.push(TargetedMessage {
                recipients: vec![target_id],
                message: encode_player_death(target_id, position),
            });
            let mut observers: Vec<_> = recipients
                .into_iter()
                .filter(|recipient| *recipient != target_id)
                .filter(|recipient| {
                    locations
                        .get(recipient)
                        .is_some_and(|(_, recipient_zone)| *recipient_zone == zone)
                })
                .collect();
            observers.sort_unstable();
            if !observers.is_empty() {
                messages.push(TargetedMessage {
                    recipients: observers,
                    message: encode_player_death_observer(target_id, position),
                });
            }
        }
        messages
    }

    pub(crate) fn dispatch_player_deaths(&self, response: &WorldResponse) {
        let dead_players = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::PlayerDied {
                    player_id: target_id,
                    ..
                }
                | WorldEvent::PlayerDamaged {
                    target_id,
                    died: true,
                    ..
                }
                | WorldEvent::BossPlayerDamaged {
                    target_id,
                    died: true,
                    ..
                }
                | WorldEvent::PetPlayerDamaged {
                    target_id,
                    died: true,
                    ..
                } if update.recipients.contains(target_id) => Some(*target_id),
                _ => None,
            })
            .collect::<HashSet<_>>();
        for player_id in dead_players {
            self.drop_black_ball_for_player(
                player_id,
                Some("Bạn đã bị hạ nên Ngọc Rồng Sao Đen đã rơi xuống đất"),
            );
        }
        let messages = self.player_death_messages(response);
        let death_count = messages
            .iter()
            .filter(|targeted| targeted.message.command == -17)
            .count();
        if death_count == 0 {
            return;
        }
        logging::event(
            Level::Info,
            "combat",
            "player_death_packets_dispatched",
            &[("players", death_count.to_string())],
        );
        self.dispatch_targeted(messages);
    }

    pub fn dispatch_world_updates(&self, updates: Vec<WorldUpdate>) {
        let response = WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        };
        self.dispatch_owned_world_response(response, None);
    }

    /// Relocation events are useful to observers, but the moving client gets a
    /// complete map-arrival sequence separately. Sending its own joined/left
    /// packets before -22/-24 can leave older clients with a stale map state.
    pub(crate) fn dispatch_world_updates_except_player(
        &self,
        updates: Vec<WorldUpdate>,
        excluded_player_id: PlayerId,
    ) {
        let response = WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        };
        self.dispatch_owned_world_response(response, Some(excluded_player_id));
    }

    pub(crate) fn dispatch_world_response(&self, response: &WorldResponse) {
        self.dispatch_world_response_excluding_player(response, None);
    }

    pub(crate) fn dispatch_world_response_excluding_player(
        &self,
        response: &WorldResponse,
        excluded_player_id: Option<PlayerId>,
    ) {
        self.dispatch_owned_world_response(response.clone(), excluded_player_id);
    }

    pub(crate) fn dispatch_owned_world_response(
        &self,
        mut enriched: WorldResponse,
        excluded_player_id: Option<PlayerId>,
    ) {
        self.filter_stale_player_publication_updates(&mut enriched);
        for update in &enriched.updates {
            if let WorldEvent::MobRespawned { zone, mob_index, template_id, .. } = update.event
                && zone.map_id.0 == 59 && template_id.0 == 22
            {
                self.record_red_ribbon_bulon_respawn(zone, mob_index);
            }
        }
        let departed = enriched
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::PlayerLeft { player_id, .. } => Some(*player_id),
                _ => None,
            })
            .collect::<HashSet<_>>();
        for player_id in departed {
            self.drop_black_ball_for_player(
                player_id,
                Some("Bạn đã rời khu nên Ngọc Rồng Sao Đen đã rơi xuống đất"),
            );
        }
        let mabu_hit_messages = self.apply_mabu_boss_hit_progress(&enriched);
        let drop_messages = self.attach_mob_drops(&mut enriched);
        let boss_drop_messages = self.attach_boss_drops(&mut enriched);
        self.filter_stale_combat_updates(&mut enriched);
        let response = &enriched;
        if self.noel.active(super::unix_time_millis()) {
            for update in &response.updates {
                let WorldEvent::PlayerDamaged{source_mob_index:Some(index),target_id,zone,damage,died:false,..} = update.event else { continue };
                if damage<=0 || zone.zone_id.0<2 || !nro_data::noel::SNOW_MAPS.contains(&zone.map_id.0)
                    || !self.catalog().maps.get(&zone.map_id).is_some_and(|m|m.mob_spawns.len()==index as usize && nro_data::noel::snow_spawn(m).is_some())
                    || self.next_drop_entropy()%5!=0 {continue;}
                // Cosmetic only. The client restores the exact equipped outfit after 5 seconds.
                let Ok(id)=i32::try_from(target_id.0) else{continue;};
                let mut body=vec![9];
                body.extend_from_slice(&id.to_be_bytes());
                body.extend_from_slice(&[255,255,255,255,255,255,0]);
                let mut recipients=update.recipients.clone();
                if !recipients.contains(&target_id){recipients.push(target_id);}
                self.dispatch_targeted(vec![TargetedMessage{recipients,message:Message::new(-90,body)}]);
            }
        }
        self.queue_boss_appearance_notices(response);
        self.apply_world_response(response);
        for (session_id, messages) in self.apply_van_hon_phien_progress(response) {
            self.send_session_messages(session_id, messages, "van_hon_phien_progress_send_rejected");
        }
        let special_casters: HashSet<PlayerId> = response
            .updates
            .iter()
            .filter_map(|update| match update.event {
                WorldEvent::SpecialSkillFired { player_id, .. } => Some(player_id),
                _ => None,
            })
            .collect();
        for actor_id in special_casters {
            let session_id = self
                .sessions
                .lock()
                .expect("session state poisoned")
                .session_for_player(actor_id);
            let Some(session_id) = session_id else {
                continue;
            };
            let session = SessionContext {
                id: session_id,
                peer_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            let mut messages = self.apply_technique_leech(session, actor_id, response);
            messages.extend(self.apply_kill_mob_task(session, actor_id, response));
            messages.extend(self.apply_kill_player_task(session, actor_id, response));
            messages.extend(self.apply_mob_progression_gain(session, actor_id, response));
            messages.extend(self.auto_pick_attracted_drops(session, actor_id, response));
            self.send_session_messages(session_id, messages, "special_skill_rewards_send_rejected");
        }
        let mabu_kill_messages = self.apply_mabu_kill_progress(response);
        for reply in mabu_hit_messages.into_iter().chain(mabu_kill_messages) {
            self.send_mabu_progress_reply(reply);
        }
        for (session_id, messages) in drop_messages {
            self.send_session_messages(session_id, messages, "mob_drop_notice_send_rejected");
        }
        for (session_id, messages) in boss_drop_messages {
            self.send_session_messages(session_id, messages, "boss_drop_notice_send_rejected");
        }
        for (session_id, messages) in self.apply_boss_kill_reward(response) {
            self.send_session_messages(session_id, messages, "boss_reward_send_rejected");
        }
        for (session_id, messages) in self.apply_tau_pay_pay_encounter_progress(response) {
            self.send_session_messages(
                session_id,
                messages,
                "tau_pay_pay_encounter_send_rejected",
            );
        }
        for (session_id, messages) in self.apply_pet_mob_progression_gain(response) {
            let sender = self
                .outbound
                .read()
                .expect("outbound registry poisoned")
                .get(&session_id)
                .cloned();
            if let Some(sender) = sender
                && let Err(error) = sender.send_all_reliable(messages)
            {
                logging::event(
                    Level::Warn,
                    "network",
                    "pet_progression_send_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
        match self.dispatch_encoded_world_response(response, excluded_player_id) {
            Ok(()) => {
                self.dispatch_player_deaths(response);
                self.dispatch_pet_attracted_drops(response);
            }
            Err(error) => logging::event(
                Level::Warn,
                "protocol",
                "world_tick_response_failed",
                &[("error", error.to_string())],
            ),
        }
        self.spawn_broly_successor(response);
    }

    pub(crate) fn spawn_broly_successor(&self, response: &WorldResponse) {
        let mut successors = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::BossDamaged {
                    boss_id,
                    zone,
                    boss_position,
                    boss_max_hp,
                    died: true,
                    ..
                }
                | WorldEvent::PetBossDamaged {
                    boss_id,
                    zone,
                    boss_position,
                    boss_max_hp,
                    died: true,
                    ..
                } if (*boss_id == -1
                    || (nro_world::is_legacy_boss_instance_id(*boss_id) && *boss_id % 100_000 == -1))
                    && *boss_max_hp > nro_world::BROLY_SUPER_THRESHOLD_HP =>
                {
                    Some((*boss_id, *zone, *boss_position))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        successors.sort_unstable_by_key(|(boss_id, _, _)| *boss_id);
        successors.dedup_by_key(|(boss_id, _, _)| *boss_id);
        for (broly_id, zone, position) in successors {
            let boss_id = broly_id.saturating_sub(1);
            let mut definition = match crate::world_bosses::duplicate_legacy_boss_definition(
                &self.catalog(),
                -2,
                boss_id,
            ) {
                Ok(definition) => definition,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "boss",
                        "super_broly_definition_failed",
                        &[("error", error)],
                    );
                    continue;
                }
            };
            for phase in &mut definition.phases {
                phase.map_id = zone.map_id;
                phase.candidate_map_ids = vec![zone.map_id];
            }
            match self
                .world
                .execute(WorldCommand::RegisterBoss { definition })
            {
                Ok(_) | Err(WorldError::BossAlreadyRegistered(_)) => {}
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "boss",
                        "super_broly_registration_failed",
                        &[("error", error.to_string())],
                    );
                    continue;
                }
            }
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .world_boss_instances
                .insert(boss_id, -2);
            let mut updates = match self.world.execute(WorldCommand::DespawnBoss { boss_id }) {
                Ok(response) => response.updates,
                Err(WorldError::BossNotFound(_)) => Vec::new(),
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "boss",
                        "super_broly_despawn_failed",
                        &[("error", error.to_string())],
                    );
                    Vec::new()
                }
            };
            match self.world.execute(WorldCommand::SpawnBoss {
                boss_id,
                map_id: zone.map_id,
                preferred_zone: Some(zone.zone_id),
                position: Some(position),
            }) {
                Ok(spawned) => {
                    updates.extend(spawned.updates);
                    self.dispatch_world_updates(updates);
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "boss",
                    "super_broly_spawn_failed",
                    &[
                        ("map_id", zone.map_id.to_string()),
                        ("zone_id", zone.zone_id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
    }

    pub(crate) fn queue_boss_appearance_notices(&self, response: &WorldResponse) {
        if !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
        {
            return;
        }
        let catalog = self.catalog();
        let mut seen = HashSet::new();
        let mut messages = Vec::new();
        for update in &response.updates {
            let WorldEvent::BossAppeared {
                boss_id,
                zone,
                name,
            } = &update.event
            else {
                continue;
            };
            if *boss_id == -1
                || (nro_world::is_legacy_boss_instance_id(*boss_id) && *boss_id % 100_000 == -1)
                || !seen.insert((*boss_id, *zone))
                || matches!(
                    zone.map_id.0,
                    53..=62 | 85..=91 | 111 | 114..=120 | 135..=138 | 140..=144
                        | 147..=149 | 151..=152
                )
                || catalog
                    .maps
                    .get(&zone.map_id)
                    .is_some_and(|map| map.map_type == 1)
            {
                continue;
            }
            let map_name = catalog.maps.get(&zone.map_id).map_or_else(
                || format!("Bản đồ {}", zone.map_id.0),
                |map| map.name.clone(),
            );
            let notice = format!("BOSS {name} vừa xuất hiện tại {map_name}");
            match encode_server_notification(&notice) {
                Ok(message) => messages.push(message),
                Err(error) => logging::event(
                    Level::Warn,
                    "boss",
                    "boss_notice_encode_failed",
                    &[("error", error.to_string())],
                ),
            }
        }
        if !messages.is_empty() {
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .server_notifications
                .extend(messages);
        }
    }

    pub(crate) fn take_due_server_notification(&self, now: Instant) -> Option<Message> {
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if scheduled
            .last_server_notification_at
            .is_some_and(|last| now.saturating_duration_since(last) < SERVER_NOTIFICATION_INTERVAL)
        {
            return None;
        }
        let message = scheduled.server_notifications.pop_front()?;
        scheduled.last_server_notification_at = Some(now);
        Some(message)
    }

    pub(crate) fn dispatch_server_notifications(&self, now: Instant) {
        let Some(message) = self.take_due_server_notification(now) else {
            return;
        };
        for (session_id, sender) in self.active_session_senders() {
            if let Err(error) = sender.send_all_reliable(vec![message.clone()]) {
                logging::event(
                    Level::Warn,
                    "network",
                    "boss_appearance_notice_failed",
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    pub(crate) fn active_session_senders(&self) -> Vec<(u64, SessionSender)> {
        let session_ids = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .iter()
            .filter_map(|(session_id, state)| {
                matches!(state, SessionState::Active(_)).then_some(*session_id)
            })
            .collect::<Vec<_>>();
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        session_ids
            .into_iter()
            .filter_map(|session_id| {
                outbound
                    .get(&session_id)
                    .cloned()
                    .map(|sender| (session_id, sender))
            })
            .collect()
    }

    pub(crate) fn senders_for_players(&self, recipients: &[PlayerId]) -> Vec<(u64, SessionSender)> {
        if recipients.is_empty() {
            return Vec::new();
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        let mut session_ids = Vec::with_capacity(recipients.len());
        for player_id in recipients {
            if let Some(session_id) = sessions.session_for_player(*player_id) {
                session_ids.push(session_id);
            }
        }
        drop(sessions);
        if session_ids.is_empty() {
            return Vec::new();
        }
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        let mut senders = Vec::with_capacity(session_ids.len());
        for session_id in session_ids {
            if let Some(sender) = outbound.get(&session_id) {
                senders.push((session_id, sender.clone()));
            }
        }
        senders
    }
}
