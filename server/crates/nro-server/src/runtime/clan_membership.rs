use super::{RuntimeHandler, SessionState, unix_time_millis};
use nro_domain::{ClanId, PlayerId};
use nro_network::SessionContext;
use nro_persistence::{ClanMemberRecord, ClanRepository, PlayerRepository};
use nro_protocol::Message;
use nro_services::{
    TaskProgressUpdate, advance_join_clan_task, encode_clan_id, encode_flag_bag, encode_main_task,
    encode_next_sub_task, player_appearance_parts,
};
use std::time::Duration;

impl RuntimeHandler {
    pub(super) fn accept_clan_member(
        &self,
        session: SessionContext,
        clan_id: ClanId,
        applicant_id: PlayerId,
        approval: Option<(PlayerId, i32)>,
    ) -> Vec<Message> {
        let mut clans = self.clans.lock().expect("clans lock poisoned");
        if clans
            .values()
            .any(|clan| clan.members.iter().any(|member| member.id == applicant_id))
        {
            return Self::notice("Người chơi đã ở trong bang hội");
        }
        let Some(clan) = clans.get_mut(&clan_id) else {
            return Self::notice("Bang hội không tồn tại");
        };
        if clan.members.len() >= usize::from(clan.max_member) {
            return Self::notice("Bang hội đã đủ người");
        }
        let mut interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        if let Some((officer_id, message_id)) = approval {
            if !clan
                .members
                .iter()
                .any(|member| member.id == officer_id && matches!(member.role, 0 | 1))
            {
                return Self::notice("Chỉ bang chủ hoặc phó bang mới có quyền duyệt thành viên");
            }
            if !interactions
                .clan_messages
                .message_mut(clan_id, message_id)
                .is_some_and(|message| {
                    message.message_type == 2 && message.player_id == applicant_id
                })
            {
                return Self::notice("Yêu cầu xin vào bang không còn tồn tại");
            }
        } else if !interactions
            .clan_invites
            .get(&(clan_id, applicant_id))
            .is_some_and(|created| created.elapsed() <= Duration::from_secs(300))
        {
            return Self::notice("Lời mời vào bang không tồn tại hoặc đã hết hạn");
        }
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let applicant_session_id = sessions.session_for_player(applicant_id);
        if approval.is_none() && applicant_session_id != Some(session.id) {
            return Self::notice("Phiên nhận lời mời không hợp lệ");
        }
        let mut applicant = if let Some(applicant_session) = applicant_session_id {
            let Some(SessionState::Active(player)) = sessions.get(&applicant_session) else {
                return Self::notice("Người chơi chưa sẵn sàng");
            };
            player.as_ref().clone()
        } else {
            if self
                .pending_saves
                .lock()
                .expect("pending saves poisoned")
                .contains_key(&applicant_id)
            {
                return Self::notice("Dữ liệu người chơi đang được lưu, vui lòng thử lại");
            }
            let Some(repository) = &self.repository else {
                return Self::notice("Không tìm thấy thông tin người chơi");
            };
            match repository.load_by_id(applicant_id) {
                Ok(Some(player)) => player,
                Ok(None) => return Self::notice("Không tìm thấy người chơi"),
                Err(error) => return Self::notice(&format!("Không thể đọc người chơi: {error}")),
            }
        };
        if applicant.clan_id.is_some() {
            return Self::notice("Người chơi đã vào bang hội khác");
        }
        let now_ms = unix_time_millis();
        let (head, body, leg) = player_appearance_parts(&self.catalog(), &applicant);
        let mut updated_clan = clan.clone();
        updated_clan.members.push(ClanMemberRecord {
            id: applicant.id,
            name: applicant.name.clone(),
            head,
            body,
            leg,
            role: 2,
            power: applicant.power,
            donate: 0,
            receive_donate: 0,
            clan_point: 0,
            member_point: 0,
            join_time: i32::try_from(now_ms / 1_000).unwrap_or(i32::MAX),
            ask_pea_time: 0,
        });
        updated_clan.power_point = updated_clan.power_point.saturating_add(applicant.power);
        applicant.clan_id = Some(clan_id);
        applicant.set_clan_bonuses(self.clan_config.bonuses(clan.level));
        applicant.refresh_derived_vitals_at(now_ms);
        let task_update = advance_join_clan_task(&self.catalog(), &mut applicant, now_ms)
            .unwrap_or(TaskProgressUpdate::NoChange);
        if let Some(repository) = &self.repository {
            match repository.save_player_and_clan(&applicant, applicant.version, &updated_clan) {
                Ok((version, _)) => applicant.version = version,
                Err(error) => {
                    return Self::notice(&format!("Không thể lưu yêu cầu vào bang: {error}"));
                }
            }
        }
        *clan = updated_clan.clone();
        if let Some(applicant_session) = applicant_session_id
            && let Some(SessionState::Active(player)) = sessions.get_mut(&applicant_session)
        {
            if self.repository.is_some() {
                player.replace_persisted(applicant.clone());
            } else {
                player.replace_dirty(applicant.clone());
            }
        }
        drop(sessions);
        let all_clan_ids = clans.keys().copied().collect::<Vec<_>>();
        for id in all_clan_ids {
            interactions.clan_messages.remove_player(id, applicant_id);
        }
        interactions
            .clan_invites
            .retain(|(_, player_id), _| *player_id != applicant_id);
        let remaining_messages = interactions.clan_messages.messages_for(clan_id);
        drop(interactions);
        drop(clans);
        self.refresh_online_clan_bonuses(&updated_clan);
        let mut messages = vec![
            encode_clan_id(applicant.id, Some(clan_id)),
            encode_flag_bag(
                &self.catalog(),
                &applicant,
                applicant_session_id.map_or(0, |id| self.client_version(id)),
            ),
            self.clan_info_message(Some(&updated_clan), applicant.id, &remaining_messages),
        ];
        match task_update {
            TaskProgressUpdate::NoChange => {}
            TaskProgressUpdate::CountUpdated => messages.push(self.task_count_message(&applicant)),
            TaskProgressUpdate::NextSubTask => messages.push(encode_next_sub_task()),
            TaskProgressUpdate::NextMainTask => {
                if let Ok(message) = encode_main_task(&self.catalog(), &applicant) {
                    messages.push(message);
                }
            }
        }
        messages.extend(Self::notice(&format!(
            "Bạn đã gia nhập bang: {}",
            updated_clan.name
        )));
        self.broadcast_player_flag_bag(
            &applicant,
            applicant_session_id.map_or(0, |id| self.client_version(id)),
        );
        if let Some((officer_id, _)) = approval {
            if let Some(applicant_session) = applicant_session_id {
                self.send_session_messages(applicant_session, messages, "clan_join_applicant");
            }
            self.broadcast_clan_info_to_members(
                &updated_clan,
                &remaining_messages,
                &[applicant.id, officer_id],
            );
            let mut officer_responses =
                Self::notice(&format!("Đã chấp nhận {} vào bang", applicant.name));
            officer_responses.push(self.clan_info_message(
                Some(&updated_clan),
                officer_id,
                &remaining_messages,
            ));
            officer_responses
        } else {
            self.broadcast_clan_info_to_members(
                &updated_clan,
                &remaining_messages,
                &[applicant.id],
            );
            messages
        }
    }
}
