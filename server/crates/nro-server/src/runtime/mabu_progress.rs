use super::{
    MABU_LAST_MAP, MABU_POINTS_REQUIRED, MabuBossRegistration, MabuMenu, MabuPlayerRuntime,
    MabuRuntimeState, OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, ScheduledRuntimeState,
    SessionPlayerOwner, SessionRegistry, SessionState, is_mabu_map, unix_time_nanos,
};
use nro_domain::{ItemOption, MapId, NpcTemplateId, PlayerSnapshot, Position};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_mabu_battle_percent, encode_mabu_battle_points};
use nro_world::{PlayerCombatObservation, WorldCommand, WorldError, WorldEvent, WorldResponse};
use std::collections::HashMap;

pub(super) struct MabuProgressReply {
    owner: SessionPlayerOwner,
    observation: PlayerCombatObservation,
    messages: Vec<Message>,
    descend_menu: bool,
}

#[derive(Clone, Debug)]
pub(super) struct MabuDescendMenu {
    pub(super) owner: SessionPlayerOwner,
    pub(super) identity: nro_world::ActorIdentity,
    observation: PlayerCombatObservation,
}

#[derive(Default)]
pub(super) struct MabuFightStep {
    pub(super) messages: Vec<Message>,
    pub(super) descend_menu: bool,
}

pub(super) fn mabu_death_drops(
    percent: i32,
    boss_position: Position,
    mut next_int: impl FnMut(i32, i32) -> i32,
    mut terrain: impl FnMut(i16, i16) -> i16,
) -> Vec<(Position, ItemOption)> {
    let mut drops = Vec::new();
    let mut index = 0_i32;
    while index < next_int(2, 3) {
        let offset = next_int(-50, 50).wrapping_mul(index);
        drops.push((
            Position {
                x: boss_position.x.wrapping_add(offset as i16),
                y: terrain(boss_position.x, boss_position.y.wrapping_sub(24)),
            },
            ItemOption {
                option_id: 1,
                param: percent.wrapping_add(30),
            },
        ));
        index += 1;
    }
    drops
}

impl MabuPlayerRuntime {
    pub(super) fn new(owner: SessionPlayerOwner, flag: i8) -> Self {
        Self {
            owner,
            identity: nro_world::ActorIdentity::default(),
            flag,
            points: 0,
            percent: 0,
            home: super::MabuHomeCountdown::default(),
        }
    }

    pub(super) fn change_point(&mut self, map_id: MapId, delta: i8) -> MabuFightStep {
        if !is_mabu_map(map_id) {
            return MabuFightStep::default();
        }
        self.points = self.points.wrapping_add(i32::from(delta));
        self.percent = 0;
        let mut step = MabuFightStep {
            messages: vec![encode_mabu_battle_points(
                self.points as i16,
                MABU_POINTS_REQUIRED,
            )],
            descend_menu: self.points >= i32::from(MABU_POINTS_REQUIRED)
                && map_id.0 != MABU_LAST_MAP,
        };
        if step.descend_menu {
            let menu = nro_services::encode_npc_menu(
                NpcTemplateId(5),
                "Mau đi với ta xuống tầng tiếp theo",
                ["OK"],
            )
            .expect("static Mabu descend menu is encodable");
            let mut payload = menu.payload.to_vec();
            payload.extend_from_slice(
                &(if self.flag == 9 { 4_390_i16 } else { 4_388_i16 }).to_be_bytes(),
            );
            step.messages.push(Message::new(menu.command, payload));
        }
        step
    }

    pub(super) fn change_percent_point(
        &mut self,
        map_id: MapId,
        delta: i8,
        next_divisor: impl FnOnce() -> i32,
    ) -> MabuFightStep {
        if !is_mabu_map(map_id) {
            return MabuFightStep::default();
        }
        self.percent = self.percent.wrapping_add(i32::from(delta));
        if self.percent > 100 {
            self.percent /= next_divisor();
        }
        MabuFightStep {
            messages: vec![encode_mabu_battle_percent(
                self.percent as i16,
                MABU_POINTS_REQUIRED * 2,
            )],
            descend_menu: false,
        }
    }

    pub(super) fn clear_points(&mut self) {
        self.points = 0;
    }
}

fn observation_state<'state>(
    scheduled: &'state mut ScheduledRuntimeState,
    sessions: &SessionRegistry,
    observation: &PlayerCombatObservation,
) -> Option<(SessionPlayerOwner, &'state mut MabuPlayerRuntime)> {
    let owner = SessionPlayerOwner::from_authorization(observation.source_authorization());
    if sessions
        .current_owner_for_session(owner.session_id)
        .as_ref()
        != Some(&owner)
    {
        return None;
    }
    let SessionState::Active(player) = sessions.get(&owner.session_id)? else {
        return None;
    };
    let zone = observation.zone();
    if player.map_id != zone.map_id || player.zone_id != zone.zone_id || !is_mabu_map(zone.map_id) {
        return None;
    }
    let state = scheduled.mabu.players.get_mut(&owner.player_id)?;
    (state.owner == owner && observation.scope() == Some(&state.identity)).then_some((owner, state))
}

fn registered_boss(
    registrations: &HashMap<i32, MabuBossRegistration>,
    observation: &PlayerCombatObservation,
) -> Option<i32> {
    let boss_id = match observation.event() {
        WorldEvent::BossDamaged { boss_id, .. }
        | WorldEvent::PetBossDamaged { boss_id, .. }
        | WorldEvent::EggMinionKilledBoss { boss_id, .. } => *boss_id,
        _ => return None,
    };
    let registration = registrations.get(&boss_id)?;
    (registration.zone_id == observation.zone().zone_id
        && Some(registration.canonical_id) == observation.boss_canonical_id())
    .then_some(registration.canonical_id)
}

fn kill_gain(
    registrations: &HashMap<i32, MabuBossRegistration>,
    observation: &PlayerCombatObservation,
) -> Option<(i8, bool)> {
    match observation.event() {
        WorldEvent::BossDamaged { died: true, .. }
        | WorldEvent::PetBossDamaged { died: true, .. }
        | WorldEvent::EggMinionKilledBoss { .. } => {
            let canonical_id = registered_boss(registrations, observation)?;
            Some((
                match canonical_id {
                    -343 => 20,
                    -236 => 25,
                    _ => 10,
                },
                canonical_id == -236,
            ))
        }
        WorldEvent::PlayerDamaged {
            attacker_id: Some(_),
            died: true,
            ..
        }
        | WorldEvent::PetPlayerDamaged { died: true, .. } => Some((5, false)),
        WorldEvent::EggMinionAttackedPlayer {
            target_hp: 0,
            combat_version,
            ..
        } if *combat_version != 0 => Some((5, false)),
        _ => None,
    }
}

impl RuntimeHandler {
    pub(super) fn begin_mabu_player_run(
        &self,
        session_id: u64,
        player_id: nro_domain::PlayerId,
        flag: i8,
    ) -> Result<SessionPlayerOwner, WorldError> {
        let progress = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let sessions = self.sessions.lock().expect("session state poisoned");
            let owner = sessions
                .current_owner_for_session(session_id)
                .filter(|owner| owner.player_id == player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            let progress = MabuPlayerRuntime::new(owner, flag);
            scheduled
                .mabu
                .descend_menus
                .retain(|existing_session, menu| {
                    *existing_session != session_id && menu.owner.player_id != player_id
                });
            scheduled.mabu.players.insert(player_id, progress.clone());
            progress
        };
        if let Err(error) = self.execute_player_action(
            &progress.owner,
            WorldCommand::SetPlayerCombatScope {
                player_id,
                scope: progress.identity.clone(),
            },
        ) {
            self.remove_mabu_run(&progress);
            return Err(error);
        }
        Ok(progress.owner)
    }

    pub(super) fn apply_mabu_boss_hit_progress(
        &self,
        response: &WorldResponse,
    ) -> Vec<MabuProgressReply> {
        self.apply_mabu_boss_hit_progress_at(response, unix_time_nanos())
    }

    pub(super) fn apply_mabu_boss_hit_progress_at(
        &self,
        response: &WorldResponse,
        now_nanos: u64,
    ) -> Vec<MabuProgressReply> {
        let mut replies = Vec::new();
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let sessions = self.sessions.lock().expect("session state poisoned");
        for update in &response.updates {
            let WorldEvent::PlayerCombatObserved { observation } = &update.event else {
                continue;
            };
            if !observation.is_present(response)
                || !matches!(observation.event(), WorldEvent::BossDamaged { damage, .. } | WorldEvent::PetBossDamaged { damage, .. } if *damage > 0)
            {
                continue;
            }
            let Some(canonical_id) = registered_boss(&scheduled.mabu.bosses, observation) else {
                continue;
            };
            let consumer = scheduled.mabu.hit_consumer.clone();
            let Some((owner, state)) = observation_state(&mut scheduled, &sessions, observation)
            else {
                continue;
            };
            let seed = now_nanos
                ^ u64::try_from(observation.event_index())
                    .unwrap_or(u64::MAX)
                    .rotate_left(11)
                ^ owner.player_id.0.unsigned_abs().rotate_left(29)
                ^ u64::from(match observation.event() {
                    WorldEvent::BossDamaged { boss_id, .. }
                    | WorldEvent::PetBossDamaged { boss_id, .. } => boss_id.unsigned_abs(),
                    _ => unreachable!(),
                })
                .rotate_left(47);
            if let Some(step) = observation.consume_if_current(&consumer, || {
                Some(if !seed.is_multiple_of(5) {
                    MabuFightStep::default()
                } else if matches!(canonical_id, -341 | -342) {
                    state.change_point(observation.zone().map_id, 1)
                } else {
                    state.change_percent_point(observation.zone().map_id, 1, || {
                        i32::try_from(2 + seed % 4).unwrap_or(5)
                    })
                })
            }) {
                if !step.messages.is_empty() {
                    replies.push(MabuProgressReply {
                        owner,
                        observation: observation.clone(),
                        messages: step.messages,
                        descend_menu: step.descend_menu,
                    });
                }
            }
        }
        replies
    }

    pub(super) fn apply_mabu_kill_progress(
        &self,
        response: &WorldResponse,
    ) -> Vec<MabuProgressReply> {
        let mut replies = Vec::new();
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let sessions = self.sessions.lock().expect("session state poisoned");
        for update in &response.updates {
            let WorldEvent::PlayerCombatObserved { observation } = &update.event else {
                continue;
            };
            if !observation.is_present(response) {
                continue;
            }
            let Some((points, defeated_mabu)) = kill_gain(&scheduled.mabu.bosses, observation)
            else {
                continue;
            };
            let consumer = scheduled.mabu.kill_consumer.clone();
            let Some((owner, state)) = observation_state(&mut scheduled, &sessions, observation)
            else {
                continue;
            };
            if let Some(step) = observation.consume_if_current(&consumer, || {
                let step = state.change_point(observation.zone().map_id, points);
                if defeated_mabu {
                    state.home.begin();
                }
                Some(step)
            }) {
                replies.push(MabuProgressReply {
                    owner,
                    observation: observation.clone(),
                    messages: step.messages,
                    descend_menu: step.descend_menu,
                });
            }
        }
        replies
    }

    pub(super) fn send_mabu_progress_reply(&self, reply: MabuProgressReply) {
        let MabuProgressReply {
            owner,
            observation,
            messages,
            descend_menu,
        } = reply;
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if !scheduled
            .mabu
            .players
            .get(&owner.player_id)
            .is_some_and(|state| {
                state.owner == owner && observation.scope() == Some(&state.identity)
            })
        {
            return;
        }
        self.send_current_owner_messages_with_observation(
            &owner,
            messages,
            "mabu_progress_send_rejected",
            &observation,
            || {
                if descend_menu {
                    self.install_mabu_descend_menu(&mut scheduled.mabu, &owner, &observation);
                }
            },
        );
    }

    pub(super) fn mabu_progress_reply_for_session(
        &self,
        reply: MabuProgressReply,
        session_id: u64,
    ) -> Vec<Message> {
        if reply.owner.session_id == session_id {
            let MabuProgressReply {
                owner,
                observation,
                messages,
                descend_menu,
            } = reply;
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            if !scheduled
                .mabu
                .players
                .get(&owner.player_id)
                .is_some_and(|state| {
                    state.owner == owner && observation.scope() == Some(&state.identity)
                })
            {
                return Vec::new();
            }
            self.current_owner_reply_with_observation(&owner, messages, &observation, || {
                if descend_menu {
                    self.install_mabu_descend_menu(&mut scheduled.mabu, &owner, &observation);
                }
            })
        } else {
            self.send_mabu_progress_reply(reply);
            Vec::new()
        }
    }

    fn install_mabu_descend_menu(
        &self,
        mabu: &mut MabuRuntimeState,
        owner: &SessionPlayerOwner,
        observation: &PlayerCombatObservation,
    ) {
        mabu.descend_menus.insert(
            owner.session_id,
            MabuDescendMenu {
                owner: owner.clone(),
                identity: observation
                    .scope()
                    .expect("Mabu progression has a bound run")
                    .clone(),
                observation: observation.clone(),
            },
        );
        self.open_npc_menus
            .lock()
            .expect("NPC menu state poisoned")
            .insert(
                owner.session_id,
                OpenNpcMenu {
                    map: observation.zone().map_id,
                    npc: NpcTemplateId(5),
                    context: OpenNpcMenuContext::Mabu(MabuMenu::Descend),
                },
            );
    }

    pub(super) fn handle_mabu_descend_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        if selection != 0 {
            return Vec::new();
        }
        let progress = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let Some(menu) = scheduled.mabu.descend_menus.remove(&session.id) else {
                return Vec::new();
            };
            let Some(progress) = scheduled.mabu.players.get(&player.id) else {
                return Vec::new();
            };
            if progress.owner != menu.owner || progress.identity != menu.identity {
                return Vec::new();
            }
            let sessions = self.sessions.lock().expect("session state poisoned");
            if sessions.current_owner_for_session(session.id).as_ref() != Some(&menu.owner) {
                return Vec::new();
            }
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            let Some(authorization) = active
                .player_publication
                .actor
                .as_ref()
                .and_then(|actor| actor.publication.as_ref())
            else {
                return Vec::new();
            };
            menu.observation
                .publish_if_current(std::slice::from_ref(authorization), || progress.clone())
        };
        let Some(progress) = progress else {
            return Vec::new();
        };
        self.descend_mabu_floor_for_run(session, player, NpcTemplateId(5), progress)
    }
}
