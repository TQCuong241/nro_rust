use super::{RuntimeHandler, SessionState, unix_time_millis};
use crate::clan_progression::{settle_weeks, week_id};
use crate::logging::{self, Level};
use nro_content::LegacyBossManifest;
use nro_domain::{ClanBonuses, PlayerId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_persistence::{ClanRecord, ClanRepository};
use nro_protocol::Message;
use nro_services::{
    TopEntry, encode_my_clan, encode_player_hp, encode_player_mp, encode_player_stats,
    encode_top_list,
};
use std::sync::atomic::Ordering;

impl RuntimeHandler {
    pub(super) fn flush_clan_mob_progress(&self) -> bool {
        if let Err(error) = self.live_ops.flush_clan_mob_kills() {
            logging::event(
                Level::Error,
                "clan",
                "mob_progress_save_failed",
                &[("error", error)],
            );
            return false;
        }
        true
    }

    pub(super) fn record_clan_mob_kill(&self, player_id: PlayerId) {
        if !self.clan_config.enabled {
            return;
        }
        let (updated, previous_level) = {
            let mut clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans
                .values_mut()
                .find(|clan| clan.members.iter().any(|member| member.id == player_id))
            else {
                return;
            };
            let previous_level = clan.level;
            let updated =
                match self
                    .live_ops
                    .record_clan_mob_kill(&self.clan_config, clan, player_id.0)
                {
                    Ok(Some(updated)) => updated,
                    Ok(None) => return,
                    Err(error) => {
                        logging::event(
                            Level::Error,
                            "clan",
                            "mob_xp_save_failed",
                            &[("clan_id", clan.id.to_string()), ("error", error)],
                        );
                        return;
                    }
                };
            if let Some(repository) = &self.repository
                && let Err(error) = repository.save_clan(&updated)
            {
                logging::event(
                    Level::Error,
                    "clan",
                    "mob_xp_mirror_failed",
                    &[
                        ("clan_id", clan.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
            *clan = updated.clone();
            (updated, previous_level)
        };
        self.publish_clan_experience(&updated, previous_level);
    }

    pub(super) fn clear_disbanded_clan_bonuses(&self, clan_id: nro_domain::ClanId) {
        let updates = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter_mut()
                .filter_map(|(session_id, state)| {
                    let SessionState::Active(player) = state else {
                        return None;
                    };
                    if player.clan_id != Some(clan_id) {
                        return None;
                    }
                    player.clan_id = None;
                    player.set_clan_bonuses(ClanBonuses::default());
                    player.refresh_derived_vitals_at(unix_time_millis());
                    Some((*session_id, player.as_ref().clone()))
                })
                .collect::<Vec<_>>()
        };
        self.interactions
            .lock()
            .expect("interaction registry poisoned")
            .clan_messages
            .remove_clan(clan_id);
        for (session_id, player) in updates {
            self.sync_technique_player(&player);
            self.broadcast_player_flag_bag(&player, self.client_version(session_id));
            self.send_session_messages(
                session_id,
                vec![
                    nro_services::encode_clan_id(player.id, None),
                    nro_services::encode_flag_bag(
                        &self.catalog(),
                        &player,
                        self.client_version(session_id),
                    ),
                    encode_my_clan(None, player.id),
                    encode_player_stats(&player),
                ],
                "clan_disband_update",
            );
        }
    }

    pub(super) fn apply_player_clan_bonuses(&self, player: &mut PlayerSnapshot) {
        let bonuses = player
            .clan_id
            .and_then(|clan_id| {
                self.clans
                    .lock()
                    .expect("clans lock poisoned")
                    .get(&clan_id)
                    .filter(|clan| clan.members.iter().any(|member| member.id == player.id))
                    .map(|clan| self.clan_config.bonuses(clan.level))
            })
            .unwrap_or_default();
        player.set_clan_bonuses(bonuses);
    }

    pub(super) fn refresh_online_clan_bonuses(&self, clan: &ClanRecord) {
        let updates = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter_mut()
                .filter_map(|(session_id, state)| {
                    let SessionState::Active(player) = state else {
                        return None;
                    };
                    if player.clan_id != Some(clan.id) {
                        return None;
                    }
                    let bonuses = if clan.members.iter().any(|member| member.id == player.id) {
                        self.clan_config.bonuses(clan.level)
                    } else {
                        ClanBonuses::default()
                    };
                    if player.clan_bonuses() != bonuses {
                        player.set_clan_bonuses(bonuses);
                        player.refresh_derived_vitals_at(unix_time_millis());
                    }
                    Some((*session_id, player.as_ref().clone()))
                })
                .collect::<Vec<_>>()
        };
        for (session_id, player) in updates {
            self.sync_technique_player(&player);
            self.send_session_messages(
                session_id,
                vec![
                    encode_player_stats(&player),
                    encode_player_hp(&player),
                    encode_player_mp(&player),
                    self.clan_info_message(Some(clan), player.id, &[]),
                ],
                "clan_level_update",
            );
        }
    }

    pub(super) fn record_clan_boss_kill(
        &self,
        player_id: PlayerId,
        manifest: &LegacyBossManifest,
        phase_index: usize,
        now_ms: u64,
    ) {
        if !self.clan_config.enabled
            || !self
                .clan_config
                .eligible_boss_ids
                .contains(&manifest.legacy_id)
            || phase_index.checked_add(1) != Some(manifest.phases.len())
        {
            return;
        }
        self.tick_clan_weekly_rewards(now_ms);
        let updated_clan = {
            let mut clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans
                .values_mut()
                .find(|clan| clan.members.iter().any(|member| member.id == player_id))
            else {
                return;
            };
            let previous_level = clan.level;
            let result = self.live_ops.mutate(|state| {
                state
                    .clan_progression
                    .record_kill(clan, player_id.0, now_ms);
                let mut updated = clan.clone();
                state
                    .clan_progression
                    .restore_clan(&self.clan_config, &mut updated);
                Ok(updated)
            });
            let updated = match result {
                Ok(updated) => updated,
                Err(error) => {
                    logging::event(
                        Level::Error,
                        "clan",
                        "boss_point_save_failed",
                        &[("clan_id", clan.id.to_string()), ("error", error)],
                    );
                    return;
                }
            };
            if let Some(repository) = &self.repository
                && let Err(error) = repository.save_clan(&updated)
            {
                logging::event(
                    Level::Error,
                    "clan",
                    "boss_point_mirror_failed",
                    &[
                        ("clan_id", clan.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
            *clan = updated.clone();
            (updated, previous_level)
        };
        self.publish_clan_experience(&updated_clan.0, updated_clan.1);
    }

    fn publish_clan_experience(&self, clan: &ClanRecord, previous_level: u8) {
        self.refresh_online_clan_bonuses(clan);
        if clan.level > previous_level {
            let recipients = clan.members.iter().map(|member| member.id).collect();
            self.dispatch_targeted(vec![nro_services::TargetedMessage {
                recipients,
                message: Self::notice(&format!(
                    "Bang {} đã đạt cấp {}! Tối đa {} thành viên.",
                    clan.name, clan.level, clan.max_member
                ))[0]
                    .clone(),
            }]);
        }
    }

    pub(super) fn tick_clan_weekly_rewards(&self, now_ms: u64) {
        if !self.clan_config.enabled {
            return;
        }
        let next = self.next_clan_week_check_ms.load(Ordering::Acquire);
        if now_ms < next
            || self
                .next_clan_week_check_ms
                .compare_exchange(
                    next,
                    now_ms.saturating_add(60_000),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
        {
            return;
        }
        if !self
            .live_ops
            .read()
            .clan_progression
            .needs_settlement(now_ms, &self.clan_config)
        {
            return;
        }
        let clans = self.clans.lock().expect("clans lock poisoned");
        let snapshots = clans.values().cloned().collect::<Vec<_>>();
        if let Err(error) = self.live_ops.mutate(|state| {
            settle_weeks(state, &self.clan_config, &snapshots, now_ms);
            Ok(())
        }) {
            logging::event(
                Level::Error,
                "clan",
                "weekly_settlement_failed",
                &[("error", error)],
            );
        }
    }

    pub(super) fn handle_clan_weekly_top(&self, session: SessionContext) -> Vec<Message> {
        let clans = self.clans.lock().expect("clans lock poisoned");
        let snapshots = clans.values().cloned().collect::<Vec<_>>();
        let scores = self
            .live_ops
            .read()
            .clan_progression
            .ranking(week_id(unix_time_millis()), &snapshots);
        let entries = scores
            .iter()
            .enumerate()
            .map(|(index, score)| {
                let leader = clans
                    .get(&nro_domain::ClanId(score.clan_id))
                    .and_then(|clan| clan.members.iter().find(|member| member.role == 0));
                TopEntry {
                    rank: (index + 1) as i32,
                    player_id: leader
                        .and_then(|member| i32::try_from(member.id.0).ok())
                        .unwrap_or(0),
                    head: leader.map_or(0, |member| member.head),
                    body: leader.map_or(0, |member| member.body),
                    leg: leader.map_or(0, |member| member.leg),
                    name: score.name.clone(),
                    info1: format!("{} boss trong tuần", score.kills),
                    info2: "Chốt xếp hạng 00:00 thứ Hai (giờ Việt Nam)".to_owned(),
                }
            })
            .collect::<Vec<_>>();
        match encode_top_list(
            "Xếp hạng bang săn boss tuần",
            &entries,
            self.client_version(session.id),
        ) {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(session, "clan_weekly_top", &error),
        }
    }

    pub(super) fn clan_progress_summary(&self, clan: &ClanRecord) -> String {
        let experience = self
            .clan_config
            .point_thresholds
            .get(usize::from(clan.level))
            .map_or_else(
                || format!("Kinh nghiệm: {} EXP | Đã đạt cấp tối đa", clan.clan_point),
                |points| {
                    format!(
                        "Kinh nghiệm: {}/{points} EXP | Còn {} EXP để lên cấp {}",
                        clan.clan_point,
                        points.saturating_sub(clan.clan_point).max(0),
                        clan.level.saturating_add(1),
                    )
                },
            );
        format!(
            "Bang {} | Cấp {}/{} | {experience}",
            clan.name,
            clan.level,
            self.clan_config.point_thresholds.len(),
        )
    }

    pub(super) fn handle_clan_level_info(&self, session: SessionContext) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Vec::new();
        };
        let clans = self.clans.lock().expect("clans lock poisoned");
        let Some(clan) = player.clan_id.and_then(|id| clans.get(&id)) else {
            return Self::notice("Bạn chưa có bang hội");
        };
        let bonuses = self.clan_config.bonuses(clan.level);
        let max_level = self.clan_config.point_thresholds.len() as u8;
        let next_section = if clan.level < max_level {
            let next_level = clan.level.saturating_add(1);
            let next_b = self.clan_config.bonuses(next_level);
            let next_members = self.clan_config.base_member_slots.saturating_add(next_level);
            let next_threshold = self.clan_config.point_thresholds[usize::from(clan.level)];
            let remaining = next_threshold.saturating_sub(clan.clan_point).max(0);
            format!(
                "\n--- Cấp tiếp theo: Cấp {next_level} (cần thêm {remaining} điểm) ---\nThành viên tối đa: {next_members}\nSĐ +{}%, HP +{}%, KI +{}%\nChí mạng +{}%, SĐ chí mạng +{}%\nHút HP +{}%, hút KI +{}%\nVàng quái x{}, may mắn +{}%",
                next_b.attack_percent,
                next_b.hp_percent,
                next_b.mp_percent,
                next_b.critical_chance,
                next_b.critical_damage_percent,
                next_b.hp_leech_percent,
                next_b.mp_leech_percent,
                1 + next_b.mob_gold_percent / 100,
                next_b.luck_percent,
            )
        } else {
            "\n--- Bang hội đã đạt cấp tối đa! ---".to_owned()
        };
        Self::notice(&format!(
            "{}\n--- Đang buff (Cấp {}) ---\nThành viên: {}/{}\nSĐ +{}%, HP +{}%, KI +{}%\nChí mạng +{}%, SĐ chí mạng +{}%\nHút HP +{}%, hút KI +{}%\nVàng quái x{}, may mắn +{}%{}",
            self.clan_progress_summary(clan),
            clan.level,
            clan.members.len(),
            clan.max_member,
            bonuses.attack_percent,
            bonuses.hp_percent,
            bonuses.mp_percent,
            bonuses.critical_chance,
            bonuses.critical_damage_percent,
            bonuses.hp_leech_percent,
            bonuses.mp_leech_percent,
            1 + bonuses.mob_gold_percent / 100,
            bonuses.luck_percent,
            next_section,
        ))
    }
}
