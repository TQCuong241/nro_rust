use crate::logging::{self, Level};
use crate::runtime::{RuntimeHandler, SessionState};
use nro_domain::SKILL_TAI_TAO_NANG_LUONG;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    EnergyRechargeSession, RechargeStepResult, encode_player_hp, encode_player_hp_mp_money,
    encode_player_hp_observer, encode_player_mp, encode_start_charge, encode_stop_charge,
    encode_zone_chat,
};
use nro_world::{WorldCommand, WorldError, WorldEvent, ZoneKey};

impl RuntimeHandler {
    pub(crate) fn energy_recharge_count(&self, session_id: u64) -> u32 {
        if let Some(recharge) = self
            .scheduled
            .lock()
            .expect("scheduled state poisoned")
            .energy_recharges
            .get(&session_id)
        {
            return recharge.ticks_completed;
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get(&session_id) {
            Some(SessionState::Active(player)) => player.energy_recharge_count,
            _ => 0,
        }
    }

    pub(crate) fn handle_skill_not_focus(
        &self,
        session: SessionContext,
        status: i8,
        skill_id: i16,
        dx: Option<i16>,
        dy: Option<i16>,
        dir: Option<i8>,
        x: Option<i16>,
        y: Option<i16>,
    ) -> Vec<Message> {
        let Some(mut context) = self.capture_combat_context(session.id) else {
            return Vec::new();
        };
        if status == 20 && skill_id >= 0 {
            if context.selected_skill != Some(nro_domain::SkillTemplateId(skill_id))
                && self.select_skill_for_context(
                    session,
                    &context,
                    nro_domain::SkillTemplateId(skill_id),
                )
            {
                context.selected_skill = Some(nro_domain::SkillTemplateId(skill_id));
            }
        }
        let is_ttnl = skill_id == SKILL_TAI_TAO_NANG_LUONG.0
            || (skill_id <= 0 && context.selected_skill == Some(SKILL_TAI_TAO_NANG_LUONG));

        if is_ttnl {
            self.start_energy_recharge(session, SKILL_TAI_TAO_NANG_LUONG.0)
        } else {
            if !self.enable_combat {
                return Self::notice("Chức năng chiến đấu đang tạm tắt trên máy chủ này");
            }
            // Interrupt active recharge if another non-focus skill is used
            self.interrupt_energy_recharge(session.id, "skill_used");
            let player_id = context.player_id();
            let target_template_id = if (status == 20 && skill_id >= 0) || skill_id > 0 {
                nro_domain::SkillTemplateId(skill_id)
            } else {
                context
                    .selected_skill
                    .unwrap_or(nro_domain::SkillTemplateId(0))
            };
            let aim = if status == 20 || status == 21 {
                Some(nro_world::commands::SpecialSkillAim {
                    dir: dir.unwrap_or(1),
                    dx: dx.unwrap_or(0),
                    dy: dy.unwrap_or(0),
                    x: x.unwrap_or(0),
                    y: y.unwrap_or(0),
                })
            } else {
                None
            };
            let command = nro_world::WorldCommand::ExecuteSkillNotFocus {
                player_id,
                template_id: target_template_id,
                status,
                target_id: None,
                aim,
                combat_state: context.combat_state,
            };
            context
                .authorization
                .authorize(command)
                .map_or_else(Vec::new, |action| self.execute_combat(session, action))
        }
    }

    pub(crate) fn start_energy_recharge(
        &self,
        session: SessionContext,
        _skill_id: i16,
    ) -> Vec<Message> {
        let now_ms = crate::runtime::unix_time_millis();
        let (player_id, identity, zone) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            if !player
                .skills
                .iter()
                .any(|skill| skill.template_id == SKILL_TAI_TAO_NANG_LUONG && skill.point > 0)
            {
                return Self::notice("Ch\u{1b0}a h\u{1ecd}c k\u{1ef9} n\u{103}ng n\u{e0}y");
            }
            let Some(actor) = player.player_publication.actor.as_ref() else {
                return Vec::new();
            };
            (
                player.id,
                actor.identity.clone(),
                ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                },
            )
        };
        let Ok(response) = self.world.execute(WorldCommand::BeginChargingSkill {
            player_id,
            session_id: session.id,
            identity,
            zone,
            now_ms,
        }) else {
            return Vec::new();
        };
        let Some((skill_point, anim_id, learned_clock_updated, used_at_ms)) = response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::ChargingSkillUsed {
                    player_id: source,
                    learned_point,
                    skill_id,
                    learned_clock_updated,
                    used_at_ms,
                } if source == player_id => Some((
                    i32::from(learned_point),
                    skill_id,
                    learned_clock_updated,
                    used_at_ms,
                )),
                _ => None,
            })
        else {
            return Vec::new();
        };
        if learned_clock_updated {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) {
                if let Some(skill) = player
                    .skills
                    .iter_mut()
                    .find(|skill| skill.template_id == SKILL_TAI_TAO_NANG_LUONG && skill.point > 0)
                {
                    skill.last_used_at_ms = used_at_ms;
                }
            }
        }

        let mut messages = self.stop_energy_recharge(session.id, "retriggered");
        let mut recharge =
            EnergyRechargeSession::new(session.id, player_id, skill_point, anim_id, now_ms);
        recharge.ticks_completed = self.energy_recharge_count(session.id);

        self.scheduled
            .lock()
            .expect("scheduled state poisoned")
            .energy_recharges
            .insert(session.id, recharge);

        let start_msg = encode_start_charge(player_id, anim_id);

        let player_opt = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions.get(&session.id).and_then(|s| match s {
                SessionState::Active(p) => Some(p.clone()),
                _ => None,
            })
        };

        if let Some(player) = player_opt {
            self.broadcast_energy_recharge_message(&player, &start_msg);
            messages.push(start_msg);
            messages.push(encode_player_hp_mp_money(
                &player,
                self.client_version(session.id),
            ));
        }

        messages
    }

    pub(crate) fn stop_energy_recharge(&self, session_id: u64, reason: &str) -> Vec<Message> {
        let removed = self
            .scheduled
            .lock()
            .expect("scheduled state poisoned")
            .energy_recharges
            .remove(&session_id);

        let Some(recharge) = removed else {
            return Vec::new();
        };
        self.set_energy_recharge_count(session_id, 0);

        logging::event(
            Level::Debug,
            "combat",
            "energy_recharge_stopped",
            &[
                ("session_id", session_id.to_string()),
                ("player_id", recharge.player_id.to_string()),
                ("reason", reason.to_string()),
                ("ticks_completed", recharge.ticks_completed.to_string()),
            ],
        );

        let stop_msg = encode_stop_charge(recharge.player_id);

        let player_opt = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions.get(&session_id).and_then(|s| match s {
                SessionState::Active(p) => Some(p.clone()),
                _ => None,
            })
        };

        if let Some(player) = player_opt {
            self.broadcast_energy_recharge_message(&player, &stop_msg);
        }

        vec![stop_msg]
    }

    pub(crate) fn interrupt_energy_recharge(&self, session_id: u64, reason: &'static str) {
        let msgs = self.stop_energy_recharge(session_id, reason);
        if !msgs.is_empty() {
            if let Some(sender) = self
                .outbound
                .read()
                .expect("outbound registry poisoned")
                .get(&session_id)
                .cloned()
            {
                for msg in msgs {
                    let _ = sender.send(msg);
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn tick_energy_recharges(&self, now_ms: u64) {
        let due_sessions: Vec<u64> = {
            let scheduled = self.scheduled.lock().expect("scheduled state poisoned");
            scheduled
                .energy_recharges
                .iter()
                .filter(|(_, session)| session.is_due(now_ms))
                .map(|(&session_id, _)| session_id)
                .collect()
        };

        for session_id in due_sessions {
            self.advance_energy_recharge_tick(session_id, now_ms);
        }
    }

    fn set_energy_recharge_count(&self, session_id: u64, count: u32) {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if let Some(SessionState::Active(player)) = sessions.get_mut(&session_id) {
            player.energy_recharge_count = count;
        }
    }

    pub(super) fn advance_energy_recharge_tick(&self, session_id: u64, now_ms: u64) {
        let player_id = {
            let scheduled = self.scheduled.lock().expect("scheduled state poisoned");
            scheduled
                .energy_recharges
                .get(&session_id)
                .filter(|recharge| recharge.ticks_completed < nro_services::MAX_RECHARGE_TICKS)
                .map(|recharge| recharge.player_id)
        };
        let Some(player_id) = player_id else {
            return;
        };
        if let Err(error) = self
            .world
            .execute(WorldCommand::ValidateSkillChannel { player_id })
        {
            self.interrupt_energy_recharge(session_id, "world_control");
            if matches!(error, WorldError::PlayerDead(_) | WorldError::PlayerStunned) {
                self.set_energy_recharge_count(session_id, 1);
            }
            return;
        }

        let mut scheduled = self.scheduled.lock().expect("scheduled state poisoned");
        let Some(recharge) = scheduled.energy_recharges.get_mut(&session_id) else {
            return;
        };
        if recharge.ticks_completed >= nro_services::MAX_RECHARGE_TICKS {
            return;
        }

        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session_id) else {
            scheduled.energy_recharges.remove(&session_id);
            return;
        };

        let Some(owner) = player.player_publication.actor.as_ref() else {
            return;
        };
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        let identity = owner.identity.clone();
        let response = match self.world.execute(WorldCommand::RecoverChargingPoints {
            player_id,
            session_id,
            identity: identity.clone(),
            zone,
        }) {
            Ok(response) => response,
            Err(error) => {
                if matches!(error, WorldError::PlayerDead(_) | WorldError::PlayerStunned) {
                    drop(sessions);
                    drop(scheduled);
                    self.interrupt_energy_recharge(session_id, "world_control");
                    self.set_energy_recharge_count(session_id, 1);
                } else {
                    scheduled.energy_recharges.remove(&session_id);
                    player.energy_recharge_count = 0;
                }
                return;
            }
        };
        let Some(update) = response.updates.first() else {
            return;
        };
        let WorldEvent::ChargingPointsRecovered {
            player_id: recovered_id,
            zone: recovered_zone,
            actor,
            before,
            combat,
            combat_version,
            charge_percent,
        } = &update.event
        else {
            return;
        };
        let Some(authorization) = actor.publication.as_ref() else {
            return;
        };
        if *recovered_id != player_id
            || *recovered_zone != zone
            || actor.session_id != session_id
            || actor.identity != identity
            || !authorization.authorizes(player_id, zone, actor)
        {
            return;
        }
        if (player.hp, player.mp) != (combat.hp, combat.mp) {
            let mut next = player.player.as_ref().clone();
            next.hp = combat.hp;
            next.mp = combat.mp;
            **player = next;
        }
        player.hp_combat_version = *combat_version;
        player.mp_combat_version = *combat_version;
        let step_result = recharge.step_with_percent(
            before.hp,
            before.max_hp,
            before.mp,
            before.max_mp,
            now_ms,
            *charge_percent,
        );

        match step_result {
            RechargeStepResult::Healed {
                chat,
                is_final_tick,
                ..
            } => {
                player.energy_recharge_count = recharge.ticks_completed;

                let hp_msg = encode_player_hp(player);
                let mp_msg = encode_player_mp(player);
                let player_clone = player.clone();
                let player_id = player.id;

                drop(sessions);
                drop(scheduled);

                let hp_observer = encode_player_hp_observer(&player_clone);
                self.broadcast_energy_recharge_message(&player_clone, &hp_observer);

                if let Some(sender) = self
                    .outbound
                    .read()
                    .expect("outbound registry poisoned")
                    .get(&session_id)
                    .cloned()
                {
                    let _ = sender.send(hp_msg.clone());
                    let _ = sender.send(mp_msg);
                }

                if let Some(chat_text) = chat {
                    if let Ok(chat_msg) = encode_zone_chat(player_id, &chat_text) {
                        self.broadcast_energy_recharge_message(&player_clone, &chat_msg);
                        if let Some(sender) = self
                            .outbound
                            .read()
                            .expect("outbound registry poisoned")
                            .get(&session_id)
                            .cloned()
                        {
                            let _ = sender.send(chat_msg);
                        }
                    }
                }

                if is_final_tick {
                    let stop_msgs = self.stop_energy_recharge(session_id, "completed_or_full");
                    if let Some(sender) = self
                        .outbound
                        .read()
                        .expect("outbound registry poisoned")
                        .get(&session_id)
                    {
                        for msg in stop_msgs {
                            let _ = sender.send(msg);
                        }
                    }
                }
            }
            RechargeStepResult::VitalsAlreadyFull | RechargeStepResult::MaxTicksReached => {
                let stopped_before_increment =
                    matches!(step_result, RechargeStepResult::VitalsAlreadyFull);
                drop(sessions);
                drop(scheduled);
                let stop_msgs = self.stop_energy_recharge(session_id, "completed_or_full");
                if stopped_before_increment {
                    self.set_energy_recharge_count(session_id, 1);
                }
                if let Some(sender) = self
                    .outbound
                    .read()
                    .expect("outbound registry poisoned")
                    .get(&session_id)
                {
                    for msg in stop_msgs {
                        let _ = sender.send(msg);
                    }
                }
            }
        }
    }

    fn broadcast_energy_recharge_message(
        &self,
        player: &nro_domain::PlayerSnapshot,
        msg: &Message,
    ) {
        if self
            .catalog()
            .maps
            .get(&player.map_id)
            .is_some_and(|map| map.map_type == 1)
        {
            return;
        }
        let senders = self.visible_player_senders(player);
        for (_sess, sender) in senders {
            let _ = sender.send(msg.clone());
        }
    }
}
