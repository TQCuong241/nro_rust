use super::{
    BLACK_BALL_FIRST_ITEM, BLACK_BALL_FIRST_MAP, BLACK_BALL_HOLD_MS, BlackBallHolder,
    BlackBallPhase, ClanInstanceKind, MABU_CLOSE_COUNTDOWN_MS, MABU_FIRST_MAP, MABU_LAST_MAP,
    RED_RIBBON_FIRST_MAP, RED_RIBBON_LAST_MAP, RuntimeHandler, SessionState, TREASURE_COLLAPSE_MS,
    TREASURE_FIRST_MAP, TREASURE_LAST_MAP, black_ball_clock, gender_code, is_black_ball_map,
    is_mabu_map, mabu_event_open,
};
use crate::logging::{self, Level};
use nro_domain::{ItemTemplateId, MapId, PlayerId, PlayerSnapshot, Position, ZoneId};
use nro_network::SessionContext;
use nro_persistence::PlayerRepository;
use nro_services::{encode_player_hp, encode_player_mp, encode_player_stats};
use nro_world::{WorldCommand, ZoneKey};
use std::{collections::HashSet, net::SocketAddr};

impl RuntimeHandler {
    pub(crate) fn expire_shenron_timeout(&self, now_ms: u64) {
        let expired = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .shenron
            .expire(now_ms);
        for summon in expired {
            let session_id = summon.session_id;
            let mut menus = self
                .open_npc_menus
                .lock()
                .expect("NPC menu registry poisoned");
            if menus.get(&session_id).is_some_and(|menu| {
                matches!(
                    menu.context,
                    super::OpenNpcMenuContext::ShenronWishes { .. }
                        | super::OpenNpcMenuContext::ShenronConfirm { .. }
                )
            }) {
                menus.remove(&session_id);
            }
            drop(menus);
            self.notify_shenron_departure(summon);
            let mut messages = vec![nro_services::encode_call_dragon_depart()];
            messages.extend(Self::notice("Đã hết 5 phút, Rồng Thần buồn ngủ và rời đi"));
            self.send_session_messages(session_id, messages, "shenron_timeout_notice_rejected");
        }
    }

    pub(crate) fn expire_black_ball_dragon_blessings(&self, now_ms: u64) {
        let expired = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter_mut()
                .filter_map(|(session_id, state)| {
                    let SessionState::Active(player) = state else {
                        return None;
                    };
                    let deadline = player.item_time.black_ball_blessing_until_ms();
                    if deadline == 0 || (deadline > now_ms && is_black_ball_map(player.map_id)) {
                        return None;
                    }
                    let timed_out = deadline <= now_ms;
                    player.item_time.clear_black_ball_blessing();
                    player.refresh_derived_vitals_at(now_ms);
                    Some((*session_id, player.as_ref().clone(), timed_out))
                })
                .collect::<Vec<_>>()
        };
        for (session_id, player, timed_out) in expired {
            if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
                player_id: player.id,
                combat: Self::combat_stats(&player),
            }) {
                logging::event(
                    Level::Warn,
                    "black_ball",
                    "dragon_blessing_expiry_sync_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
            let mut messages = vec![
                encode_player_stats(&player),
                encode_player_hp(&player),
                encode_player_mp(&player),
            ];
            if timed_out {
                messages.extend(Self::notice("Phù hộ của Rồng Sao Đen đã hết 30 phút"));
            }
            self.send_session_messages(
                session_id,
                messages,
                "black_ball_dragon_blessing_expiry_rejected",
            );
        }
    }

    pub(crate) fn tick_mabu_event(&self, now_ms: u64) {
        let event_open = mabu_event_open(now_ms);
        let (actions, cleanup) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let sessions = self.sessions.lock().expect("session state poisoned");
            scheduled.mabu.players.retain(|_, state| {
                sessions.current_owner_for_session(state.owner.session_id).as_ref() == Some(&state.owner)
                    && matches!(sessions.get(&state.owner.session_id), Some(SessionState::Active(active)) if is_mabu_map(active.map_id))
            });
            if event_open {
                scheduled.mabu.closes_at_ms = None;
            } else if !scheduled.mabu.zones.is_empty() && scheduled.mabu.closes_at_ms.is_none() {
                scheduled.mabu.closes_at_ms = Some(now_ms.saturating_add(MABU_CLOSE_COUNTDOWN_MS));
            }
            let cleanup_all = scheduled
                .mabu
                .closes_at_ms
                .is_some_and(|deadline| now_ms >= deadline);
            let mut actions = Vec::new();
            for state in scheduled.mabu.players.values_mut() {
                let step = state.home.advance(now_ms);
                if !event_open && !state.home.pending {
                    state.home.begin();
                }
                if step.go_home || !step.messages.is_empty() {
                    actions.push((state.clone(), step));
                }
            }
            let cleanup = cleanup_all.then(|| {
                let boss_ids = scheduled
                    .mabu
                    .zones
                    .values()
                    .flat_map(|zone| zone.boss_ids.iter().copied())
                    .collect::<Vec<_>>();
                let zone_ids = scheduled.mabu.zones.keys().copied().collect::<Vec<_>>();
                scheduled.mabu.zones.clear();
                scheduled.mabu.bosses.clear();
                scheduled.mabu.closes_at_ms = None;
                (boss_ids, zone_ids)
            });
            (actions, cleanup)
        };
        for (progress, step) in actions {
            let gate = self.session_request_gate(progress.owner.session_id);
            let _guard = gate.lock().expect("session request gate poisoned");
            if self.mabu_player_for_run(&progress).is_none() {
                continue;
            }
            if step.menu_opened {
                self.open_npc_menus
                    .lock()
                    .expect("NPC menu state poisoned")
                    .remove(&progress.owner.session_id);
            }
            self.send_current_owner_messages(
                &progress.owner,
                step.messages,
                "mabu_return_home_rejected",
            );
            if step.go_home {
                let messages = self.return_mabu_run_home(&progress, None);
                self.send_current_owner_messages(
                    &progress.owner,
                    messages,
                    "mabu_return_home_rejected",
                );
            }
        }
        if let Some((boss_ids, zone_ids)) = cleanup {
            for boss_id in boss_ids {
                if let Ok(response) = self.world.execute(WorldCommand::RemoveBoss { boss_id }) {
                    self.dispatch_world_response(&response);
                }
            }
            for zone_id in zone_ids {
                for map_id in MABU_FIRST_MAP..=MABU_LAST_MAP {
                    if let Ok(response) = self.world.execute(WorldCommand::ClearMapItems {
                        zone: ZoneKey {
                            map_id: MapId(map_id),
                            zone_id,
                        },
                    }) {
                        self.dispatch_world_response(&response);
                    }
                }
            }
        }
    }

    pub(crate) fn tick_clan_instances(&self, now_ms: u64) {
        let (notices, finished) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut notices = Vec::new();
            let red_finished = scheduled
                .clan_instances
                .red_ribbon
                .iter()
                .filter_map(|(clan_id, instance)| {
                    let deadline = instance
                        .pickup_expires_at_ms
                        .unwrap_or(instance.expires_at_ms);
                    (now_ms >= deadline).then_some(*clan_id)
                })
                .collect::<Vec<_>>();

            let treasure_ids = scheduled
                .clan_instances
                .treasure
                .keys()
                .copied()
                .collect::<Vec<_>>();
            let mut treasure_finished = Vec::new();
            for clan_id in treasure_ids {
                let Some(instance) = scheduled.clan_instances.treasure.get_mut(&clan_id) else {
                    continue;
                };
                if instance.collapse_started_at_ms.is_none()
                    && now_ms >= instance.expires_at_ms.saturating_sub(TREASURE_COLLAPSE_MS)
                {
                    instance.collapse_started_at_ms = Some(now_ms);
                    instance.last_notice_at_ms = now_ms;
                    notices.push((
                        ClanInstanceKind::Treasure,
                        instance.zone_id,
                        "Hang kho báu sắp sập, còn 60 giây!".to_owned(),
                    ));
                }
                let Some(collapse_started_at_ms) = instance.collapse_started_at_ms else {
                    continue;
                };
                if now_ms.saturating_sub(instance.last_notice_at_ms) >= 10_000 {
                    instance.last_notice_at_ms = now_ms;
                    let seconds = collapse_started_at_ms
                        .saturating_add(TREASURE_COLLAPSE_MS)
                        .saturating_sub(now_ms)
                        .div_ceil(1_000);
                    notices.push((
                        ClanInstanceKind::Treasure,
                        instance.zone_id,
                        format!("Hang kho báu sắp sập, còn {seconds} giây!"),
                    ));
                }
                if now_ms >= collapse_started_at_ms.saturating_add(TREASURE_COLLAPSE_MS) {
                    treasure_finished.push(clan_id);
                }
            }

            let mut finished = Vec::new();
            for clan_id in red_finished {
                if let Some(instance) = scheduled.clan_instances.red_ribbon.remove(&clan_id) {
                    scheduled
                        .clan_instances
                        .closing_red_ribbon_zones
                        .insert(instance.zone_id);
                    for boss_id in &instance.boss_ids {
                        scheduled.clan_instances.bosses.remove(boss_id);
                    }
                    finished.push((
                        ClanInstanceKind::RedRibbon,
                        instance.zone_id,
                        instance.boss_ids,
                    ));
                }
            }
            for clan_id in treasure_finished {
                if let Some(instance) = scheduled.clan_instances.treasure.remove(&clan_id) {
                    for boss_id in &instance.boss_ids {
                        scheduled.clan_instances.bosses.remove(boss_id);
                    }
                    finished.push((
                        ClanInstanceKind::Treasure,
                        instance.zone_id,
                        instance.boss_ids,
                    ));
                }
            }
            (notices, finished)
        };

        for (kind, zone_id, notice) in notices {
            let (first_map, last_map) = match kind {
                ClanInstanceKind::RedRibbon => (RED_RIBBON_FIRST_MAP, RED_RIBBON_LAST_MAP),
                ClanInstanceKind::Treasure => (TREASURE_FIRST_MAP, TREASURE_LAST_MAP),
            };
            self.send_clan_instance_notice(zone_id, first_map, last_map, &notice);
        }
        for (kind, zone_id, boss_ids) in finished {
            self.finish_clan_instance(kind, zone_id, &boss_ids);
            if kind == ClanInstanceKind::RedRibbon {
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .clan_instances
                    .closing_red_ribbon_zones
                    .remove(&zone_id);
            }
        }
    }

    pub(crate) fn finish_clan_instance(
        &self,
        kind: ClanInstanceKind,
        zone_id: ZoneId,
        boss_ids: &[i32],
    ) {
        for boss_id in boss_ids {
            if let Ok(response) = self
                .world
                .execute(WorldCommand::RemoveBoss { boss_id: *boss_id })
            {
                self.dispatch_world_response(&response);
            }
        }
        let (first_map, last_map) = match kind {
            ClanInstanceKind::RedRibbon => (RED_RIBBON_FIRST_MAP, RED_RIBBON_LAST_MAP),
            ClanInstanceKind::Treasure => (TREASURE_FIRST_MAP, TREASURE_LAST_MAP),
        };
        for map_id in first_map..=last_map {
            if let Ok(response) = self.world.execute(WorldCommand::ClearMapItems {
                zone: ZoneKey {
                    map_id: MapId(map_id),
                    zone_id,
                },
            }) {
                self.dispatch_world_response(&response);
            }
        }
        let players = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .iter()
            .filter_map(|(session_id, state)| match state {
                SessionState::Active(player)
                    if player.zone_id == zone_id
                        && (first_map..=last_map).contains(&player.map_id.0) =>
                {
                    Some((*session_id, player.as_ref().clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        for (session_id, player) in players {
            let session = SessionContext {
                id: session_id,
                peer_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            let mut messages = match kind {
                ClanInstanceKind::RedRibbon => {
                    let mut messages = Self::notice("Doanh trại đã kết thúc, bạn được đưa về nhà");
                    messages.push(nro_services::encode_item_time(101, 0));
                    messages.extend(self.handle_spaceship_map_change(
                        session,
                        &player,
                        MapId(21 + i16::from(gender_code(player.gender))),
                        Some(ZoneId(0)),
                    ));
                    messages
                }
                ClanInstanceKind::Treasure => {
                    let mut messages =
                        Self::notice("Hang kho báu đã sập, bạn được đưa về Đảo Kamê");
                    messages.extend(self.handle_non_spaceship_map_change(
                        session,
                        &player,
                        MapId(5),
                        Position { x: 1_038, y: 504 },
                    ));
                    messages
                }
            };
            self.send_session_messages(
                session_id,
                std::mem::take(&mut messages),
                "clan_instance_finish_rejected",
            );
        }
    }

    pub(crate) fn tick_black_ball_event(&self, now_ms: u64) {
        let clock = black_ball_clock(now_ms);
        let respawn_zones = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled
                .black_ball
                .zones
                .iter_mut()
                .filter_map(|(zone, state)| {
                    state
                        .finished_day
                        .is_some_and(|finished_day| finished_day != clock.day)
                        .then(|| {
                            state.finished_day = None;
                            state.last_drop_at_ms = 0;
                            *zone
                        })
                })
                .collect::<Vec<_>>()
        };
        for zone in respawn_zones {
            let template_id = ItemTemplateId(
                BLACK_BALL_FIRST_ITEM + zone.map_id.0.saturating_sub(BLACK_BALL_FIRST_MAP),
            );
            match self.world.execute(WorldCommand::DropMapItem {
                zone,
                template_id,
                quantity: 1,
                position: Position { x: 0, y: 0 },
                owner: None,
                options: Vec::new(),
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => logging::event(
                    Level::Warn,
                    "black_ball",
                    "daily_ball_respawn_failed",
                    &[
                        ("map_id", zone.map_id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }

        if clock.phase == BlackBallPhase::Closed {
            let players = self.black_ball_players(None);
            for (session, player) in players {
                self.drop_black_ball_for_player(player.id, None);
                self.return_black_ball_player(
                    session,
                    &player,
                    "Đại chiến Sao Đen hôm nay đã kết thúc, hẹn gặp lại lúc 20:00",
                );
            }
            return;
        }

        let (notices, winners, finished_zones) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut notices = Vec::new();
            let mut winners = Vec::new();
            let mut finished_zones = Vec::new();
            for (zone, state) in &mut scheduled.black_ball.zones {
                if state.finished_day == Some(clock.day) {
                    finished_zones.push(*zone);
                    continue;
                }
                if clock.phase != BlackBallPhase::Active {
                    continue;
                }
                let Some(holder) = state.holder.as_mut() else {
                    continue;
                };
                let held_ms = now_ms.saturating_sub(holder.held_since_ms);
                if held_ms >= BLACK_BALL_HOLD_MS {
                    let winner = *holder;
                    state.holder = None;
                    state.finished_day = Some(clock.day);
                    winners.push((*zone, winner));
                } else if now_ms.saturating_sub(holder.last_notice_ms) >= 10_000 {
                    holder.last_notice_ms = now_ms;
                    notices.push((
                        holder.session_id,
                        BLACK_BALL_HOLD_MS.saturating_sub(held_ms).div_ceil(1_000),
                    ));
                }
            }
            (notices, winners, finished_zones)
        };
        for (session_id, seconds) in notices {
            self.send_session_messages(
                session_id,
                Self::notice(&format!(
                    "Cố giữ ngọc thêm {seconds} giây nữa để giành chiến thắng"
                )),
                "black_ball_countdown_notice_rejected",
            );
        }
        for (zone, holder) in winners {
            self.complete_black_ball_win(zone, holder, now_ms);
        }
        for zone in finished_zones {
            for (session, player) in self.black_ball_players(Some(zone)) {
                self.return_black_ball_player(
                    session,
                    &player,
                    "Khu này đã có người giành được Ngọc Rồng Sao Đen hôm nay",
                );
            }
        }
    }

    pub(crate) fn complete_black_ball_win(
        &self,
        zone: ZoneKey,
        holder: BlackBallHolder,
        now_ms: u64,
    ) {
        let holder_player = self.online_player_snapshot(holder.player_id);
        let holder_is_still_in_zone = holder_player.as_ref().is_some_and(|player| {
            player.map_id == zone.map_id
                && player.zone_id == zone.zone_id
                && self
                    .sessions
                    .lock()
                    .expect("session state poisoned")
                    .session_for_player(player.id)
                    == Some(holder.session_id)
        });
        let Some(holder_player) = holder_player.filter(|_| holder_is_still_in_zone) else {
            {
                let mut scheduled = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned");
                let state = scheduled.black_ball.zones.entry(zone).or_default();
                state.finished_day = None;
                state.last_drop_at_ms = now_ms;
            }
            match self.world.execute(WorldCommand::DropMapItem {
                zone,
                template_id: holder.template_id,
                quantity: 1,
                position: holder.position,
                owner: None,
                options: Vec::new(),
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => logging::event(
                    Level::Error,
                    "black_ball",
                    "winner_disconnect_recovery_failed",
                    &[
                        ("player_id", holder.player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
            self.set_black_ball_zone_flags(zone, holder.player_id, holder.clan_id, false);
            return;
        };
        let star = u8::try_from(holder.template_id.0 - BLACK_BALL_FIRST_ITEM + 1).unwrap_or(1);
        self.set_black_ball_zone_flags(zone, holder.player_id, holder.clan_id, false);
        self.broadcast_black_ball_bag(&holder_player, false);

        let mut recipients = HashSet::from([holder.player_id]);
        if let Some(clan_id) = holder_player.clan_id
            && let Some(clan) = self
                .clans
                .lock()
                .expect("clans poisoned")
                .get(&clan_id)
                .cloned()
        {
            recipients.extend(clan.members.into_iter().map(|member| member.id));
        }
        let online = self.award_black_ball_recipients(&recipients, star, now_ms);
        if let Some(repository) = &self.repository {
            for player_id in recipients.difference(&online).copied() {
                match repository.load_by_id(player_id) {
                    Ok(Some(mut player)) => {
                        if player.black_ball_rewards.award(star, now_ms).is_ok()
                            && let Err(error) = repository.save(&player, player.version)
                        {
                            logging::event(
                                Level::Warn,
                                "black_ball",
                                "offline_reward_save_failed",
                                &[
                                    ("player_id", player_id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                        }
                    }
                    Ok(None) => {}
                    Err(error) => logging::event(
                        Level::Warn,
                        "black_ball",
                        "offline_reward_load_failed",
                        &[
                            ("player_id", player_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
        }
        let _ = self.autosave_active_players();
        self.broadcast_global_notice(
            &format!(
                "{} đã giữ thành công Ngọc Rồng Sao Đen {star} sao và mang hiệu ứng tăng chỉ số về cho bang hội!",
                holder_player.name
            ),
            None,
        );
        for (session, player) in self.black_ball_players(Some(zone)) {
            self.return_black_ball_player(
                session,
                &player,
                &format!(
                    "{} đã chiến thắng Ngọc Rồng Sao Đen {star} sao. Hiệu ứng có hiệu lực 22 giờ!",
                    holder_player.name
                ),
            );
        }
    }

    pub(crate) fn award_black_ball_recipients(
        &self,
        recipients: &HashSet<PlayerId>,
        star: u8,
        now_ms: u64,
    ) -> HashSet<PlayerId> {
        let rewarded = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter_mut()
                .filter_map(|(session_id, state)| match state {
                    SessionState::Active(player) if recipients.contains(&player.id) => {
                        player.black_ball_rewards.award(star, now_ms).ok()?;
                        player.refresh_derived_vitals_at(now_ms);
                        Some((*session_id, player.as_ref().clone()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut online = HashSet::new();
        for (session_id, player) in rewarded {
            online.insert(player.id);
            let _ = self.world.execute(WorldCommand::UpdateCombat {
                player_id: player.id,
                combat: Self::combat_stats(&player),
            });
            let _ = self.world.execute(WorldCommand::UpdatePlayerTechnique {
                player_id: player.id,
                technique: player.combat_technique_bonuses_at(now_ms),
                core: player.intrinsic.technique.core,
                activation_sets: player.activation_set_bonuses(),
            });
            self.send_session_messages(
                session_id,
                vec![
                    encode_player_stats(&player),
                    encode_player_hp(&player),
                    encode_player_mp(&player),
                ],
                "black_ball_reward_stats_rejected",
            );
            self.send_session_messages(
                session_id,
                Self::notice(&format!(
                    "Bạn nhận hiệu ứng Ngọc Rồng Sao Đen {star} sao trong 22 giờ"
                )),
                "black_ball_reward_notice_rejected",
            );
        }
        online
    }

    pub(crate) fn black_ball_players(
        &self,
        zone_filter: Option<ZoneKey>,
    ) -> Vec<(SessionContext, PlayerSnapshot)> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        sessions
            .iter()
            .filter_map(|(session_id, state)| match state {
                SessionState::Active(player)
                    if is_black_ball_map(player.map_id)
                        && zone_filter.is_none_or(|zone| {
                            player.map_id == zone.map_id && player.zone_id == zone.zone_id
                        }) =>
                {
                    Some((
                        SessionContext {
                            id: *session_id,
                            peer_addr: "127.0.0.1:0".parse().expect("loopback address is valid"),
                        },
                        player.as_ref().clone(),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn return_black_ball_player(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        notice: &str,
    ) {
        let destination = MapId(24 + i16::from(gender_code(player.gender)));
        let mut messages = Self::notice(notice);
        messages.extend(self.handle_spaceship_map_change(session, player, destination, None));
        self.send_session_messages(session.id, messages, "black_ball_return_rejected");
    }
}
