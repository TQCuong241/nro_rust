use super::{
    CLAN_PEA_REQUEST_COOLDOWN, OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler,
    SOCIAL_MENU_NPC_ID, SessionState, clan_search_is_valid, unix_time_millis,
};
use crate::logging::{self, Level};
use nro_domain::{ClanId, NpcTemplateId, PlayerId};
use nro_network::SessionContext;
use nro_persistence::{ClanMemberRecord, ClanRecord};
use nro_persistence::{ClanRepository, PlayerRepository};
use nro_protocol::Message;
use nro_services::{
    ClanMessagePacket, TargetedMessage, TaskProgressUpdate, advance_join_clan_task,
    donate_clan_pea, encode_clan_invite, encode_clan_message, encode_currency,
    encode_empty_clan_list, encode_item_bag_update, encode_item_box_update, encode_npc_menu,
};

impl RuntimeHandler {
    pub(super) fn clan_info_message(
        &self,
        clan: Option<&ClanRecord>,
        player_id: PlayerId,
        messages: &[ClanMessagePacket],
    ) -> Message {
        let next_level_experience = clan.and_then(|clan| {
            self.clan_config
                .point_thresholds
                .get(usize::from(clan.level))
                .copied()
        });
        nro_services::encode_my_clan_with_progress(clan, player_id, messages, next_level_experience)
    }

    pub(crate) fn handle_icon_flag_choose(&self, flag_id: u8) -> Vec<Message> {
        self.handle_icon_effect_flag(flag_id)
    }

    pub(crate) fn handle_icon_effect_flag(&self, flag_id: u8) -> Vec<Message> {
        if let Some(template) = self.catalog().flag_bags.get(&i32::from(flag_id)) {
            vec![nro_services::encode_icon_effect_flag(template)]
        } else {
            Vec::new()
        }
    }

    pub(crate) fn handle_clan_list(&self, session: SessionContext, search: &str) -> Vec<Message> {
        if !self.has_active_player(session.id) {
            return Self::notice("Bạn cần đăng nhập để xem danh sách bang hội");
        }
        if !clan_search_is_valid(search) {
            return Self::notice("Nội dung tìm kiếm bang hội không hợp lệ");
        }
        let clans = self.clans.lock().expect("clans lock poisoned");
        let list: Vec<_> = clans.values().cloned().collect();
        vec![nro_services::encode_clan_list(&list, search)]
    }

    pub(crate) fn handle_clan_member_list(
        &self,
        session: SessionContext,
        clan_id: i32,
    ) -> Vec<Message> {
        if !self.has_active_player(session.id) {
            return Self::notice("Bạn cần đăng nhập để xem thành viên bang hội");
        }
        let clans = self.clans.lock().expect("clans lock poisoned");
        if let Some(clan) = clans.get(&nro_domain::ClanId(i64::from(clan_id))) {
            vec![nro_services::encode_clan_member_list(clan)]
        } else {
            vec![encode_empty_clan_list()]
        }
    }

    pub(crate) fn handle_my_clan(&self, session: SessionContext) -> Vec<Message> {
        let Some((player_id, clan_id)) = self.with_active_player(session.id, |p| (p.id, p.clan_id))
        else {
            return vec![
                nro_services::encode_clan_id(nro_domain::PlayerId(0), None),
                self.clan_info_message(None, nro_domain::PlayerId(0), &[]),
            ];
        };
        let clan = {
            let clans = self.clans.lock().expect("clans lock poisoned");
            clan_id.and_then(|cid| clans.get(&cid).cloned())
        };
        let messages = clan_id.map_or_else(Vec::new, |clan_id| {
            self.interactions
                .lock()
                .expect("interaction registry poisoned")
                .clan_messages
                .messages_for(clan_id)
        });
        let mut responses = vec![
            nro_services::encode_clan_id(player_id, clan_id),
            self.clan_info_message(clan.as_ref(), player_id, &messages),
        ];
        if let Some(clan) = clan.as_ref() {
            responses.extend(Self::notice(&self.clan_progress_summary(clan)));
        }
        responses
    }

    pub(crate) fn handle_clan_ask_for_pea(&self, session: SessionContext) -> Vec<Message> {
        let Some((player_id, clan_id)) = self.with_active_player(session.id, |p| (p.id, p.clan_id))
        else {
            return Self::notice("Bạn cần đăng nhập trước khi xin đậu trong bang hội");
        };
        let Some(clan_id) = clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };
        let now_ms = unix_time_millis();
        let now_ms_i64 = i64::try_from(now_ms).unwrap_or(i64::MAX);
        let cooldown_ms = i64::try_from(CLAN_PEA_REQUEST_COOLDOWN.as_millis()).unwrap_or(i64::MAX);
        let (message, mut recipients) = {
            let mut clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans.get(&clan_id) else {
                return Self::notice("Bang hội không tồn tại");
            };
            let Some(member_index) = clan
                .members
                .iter()
                .position(|member| member.id == player_id)
            else {
                return Self::notice("Dữ liệu thành viên bang hội không hợp lệ");
            };
            let next_allowed = clan.members[member_index]
                .ask_pea_time
                .saturating_add(cooldown_ms);
            if clan.members[member_index].ask_pea_time > 0 && now_ms_i64 < next_allowed {
                let remaining_ms =
                    u64::try_from(next_allowed.saturating_sub(now_ms_i64)).unwrap_or(u64::MAX);
                let seconds = remaining_ms.saturating_add(999) / 1_000;
                return Self::notice(&format!("Vui lòng chờ {seconds} giây nữa để xin tiếp."));
            }

            let mut updated_clan = clan.clone();
            updated_clan.members[member_index].ask_pea_time = now_ms_i64;
            if let Some(repository) = &self.repository
                && let Err(error) = repository.save_clan(&updated_clan)
            {
                return Self::notice(&format!("Lỗi lưu yêu cầu xin đậu: {error}"));
            }
            let member = updated_clan.members[member_index].clone();
            let recipients = updated_clan
                .members
                .iter()
                .map(|member| member.id)
                .collect::<Vec<_>>();
            clans.insert(clan_id, updated_clan);
            let message = self
                .interactions
                .lock()
                .expect("interaction registry poisoned")
                .clan_messages
                .add_pea_request(clan_id, member.id, member.name, member.role, now_ms);
            (message, recipients)
        };
        let packet = match encode_clan_message(&message) {
            Ok(packet) => packet,
            Err(error) => return Self::protocol_failure(session, "clan_pea_request", &error),
        };
        recipients.retain(|recipient| *recipient != player_id);
        if !recipients.is_empty() {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients,
                message: packet.clone(),
            }]);
        }
        vec![packet]
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn handle_clan_donate(
        &self,
        session: SessionContext,
        message_id: i32,
    ) -> Vec<Message> {
        let Some((player_id, player_name, clan_id)) = self.active_player_identity(session.id)
        else {
            return Self::notice("Bạn cần đăng nhập trước khi cho đậu trong bang hội");
        };
        let Some(clan_id) = clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };

        let (
            giver_box,
            receiver_session_id,
            receiver_player_id,
            receiver_messages,
            clan_packet,
            mut other_recipients,
        ) = {
            // Clan membership, transient messages, then player snapshots is the lock order.
            let clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans.get(&clan_id) else {
                return Self::notice("Bang hội không tồn tại");
            };
            if !clan.members.iter().any(|member| member.id == player_id) {
                return Self::notice("Dữ liệu thành viên bang hội không hợp lệ");
            }
            let clan_recipients = clan
                .members
                .iter()
                .map(|member| member.id)
                .collect::<Vec<_>>();

            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            let Some(message) = interactions
                .clan_messages
                .messages
                .get(&clan_id)
                .and_then(|messages| messages.iter().find(|message| message.id == message_id))
                .cloned()
            else {
                return Self::notice("Yêu cầu xin đậu không còn tồn tại");
            };
            if message.message_type != 1 || message.player_id == player_id {
                return Self::notice("Yêu cầu cho đậu không hợp lệ");
            }
            if message.receive_donate >= message.max_donate {
                return Self::notice("Yêu cầu này đã nhận đủ đậu");
            }
            if !clan
                .members
                .iter()
                .any(|member| member.id == message.player_id)
            {
                interactions
                    .clan_messages
                    .remove_player(clan_id, message.player_id);
                return Self::notice("Người nhận không còn trong bang hội");
            }

            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let receiver_session_id = sessions.session_for_player(message.player_id);
            let Some(SessionState::Active(giver)) = sessions.get(&session.id) else {
                return Self::notice("Dữ liệu người cho không hợp lệ");
            };
            let receiver = if let Some(receiver_session) = receiver_session_id {
                let Some(SessionState::Active(receiver)) = sessions.get(&receiver_session) else {
                    return Self::notice("Người chơi chưa sẵn sàng nhận đậu");
                };
                receiver.as_ref().clone()
            } else {
                if self
                    .pending_saves
                    .lock()
                    .expect("pending saves poisoned")
                    .contains_key(&message.player_id)
                {
                    return Self::notice("Dữ liệu người nhận đang được lưu, vui lòng thử lại");
                }
                let Some(repository) = &self.repository else {
                    return Self::notice("Người chơi hiện không trực tuyến");
                };
                match repository.load_by_id(message.player_id) {
                    Ok(Some(receiver)) => receiver,
                    _ => return Self::notice("Không thể đọc dữ liệu người nhận đậu"),
                }
            };
            if giver.clan_id != Some(clan_id) || receiver.clan_id != Some(clan_id) {
                return Self::notice("Hai người chơi không còn cùng bang hội");
            }
            if interactions.trades.by_player.contains_key(&giver.id)
                || interactions.trades.by_player.contains_key(&receiver.id)
            {
                return Self::notice("Người chơi đang trong giao dịch");
            }
            let mut next_giver = giver.as_ref().clone();
            let mut next_receiver = receiver;
            let outcome =
                match donate_clan_pea(&self.catalog(), &mut next_giver, &mut next_receiver) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            let giver_box = match encode_item_box_update(&self.catalog(), &next_giver) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "clan_donor_box", &error),
            };
            let receiver_bag = match encode_item_bag_update(&self.catalog(), &next_receiver) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "clan_receiver_bag", &error);
                }
            };
            let mut updated_message = message;
            updated_message.receive_donate = updated_message.receive_donate.saturating_add(1);
            let clan_packet = match encode_clan_message(&updated_message) {
                Ok(packet) => packet,
                Err(error) => {
                    return Self::protocol_failure(session, "clan_donation_message", &error);
                }
            };

            if let Some(repository) = &self.repository {
                match repository.save_batch_atomic(&[
                    (&next_giver, next_giver.version),
                    (&next_receiver, next_receiver.version),
                ]) {
                    Ok(versions) if versions.len() == 2 => {
                        next_giver.version = versions[0];
                        next_receiver.version = versions[1];
                    }
                    Ok(_) => return Self::notice("Không thể xác nhận giao dịch cho đậu"),
                    Err(error) => {
                        return Self::notice(&format!("Không thể lưu giao dịch cho đậu: {error}"));
                    }
                }
            }
            if let Some(SessionState::Active(giver)) = sessions.get_mut(&session.id) {
                if self.repository.is_some() {
                    giver.replace_persisted(next_giver);
                } else {
                    giver.replace_dirty(next_giver);
                }
            }
            if let Some(receiver_session) = receiver_session_id
                && let Some(SessionState::Active(receiver)) = sessions.get_mut(&receiver_session)
            {
                if self.repository.is_some() {
                    receiver.replace_persisted(next_receiver);
                } else {
                    receiver.replace_dirty(next_receiver);
                }
            }
            let receiver_player_id = updated_message.player_id;
            *interactions
                .clan_messages
                .message_mut(clan_id, message_id)
                .expect("clan donation message remained indexed") = updated_message;

            let catalog = self.catalog();
            let item_name = catalog
                .items
                .get(&outcome.item_template_id)
                .map_or("đậu thần", |template| template.name.as_str());
            let mut receiver_messages = vec![receiver_bag];
            receiver_messages.extend(Self::notice(&format!(
                "{player_name} đã cho bạn {item_name}",
            )));
            receiver_messages.push(clan_packet.clone());
            (
                giver_box,
                receiver_session_id,
                receiver_player_id,
                receiver_messages,
                clan_packet,
                clan_recipients,
            )
        };

        if let Some(receiver_session) = receiver_session_id {
            self.send_session_messages(
                receiver_session,
                receiver_messages,
                "clan_donation_receiver_send_rejected",
            );
        }
        other_recipients
            .retain(|recipient| *recipient != player_id && *recipient != receiver_player_id);
        if !other_recipients.is_empty() {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients: other_recipients,
                message: clan_packet.clone(),
            }]);
        }
        vec![giver_box, clan_packet]
    }

    pub(crate) fn handle_create_clan(
        &self,
        session: SessionContext,
        img_id: u8,
        name: &str,
    ) -> Vec<Message> {
        let Some(mut player) = self.active_player(session.id) else {
            return Vec::new();
        };

        if player.clan_id.is_some() {
            return Self::notice("Bạn đã ở trong bang hội rồi!");
        }

        let name_len = name.chars().count();
        if name_len == 0 || name_len > 30 {
            return Self::notice("Tên bang hội phải từ 1 đến 30 ký tự");
        }

        let catalog = self.catalog();
        let flag_bag = catalog.flag_bags.get(&i32::from(img_id));
        let gold_cost = flag_bag.map_or(10_000, |f| f.gold);
        let gem_cost = flag_bag.map_or(0, |f| f.gem);

        if player.gold < gold_cost {
            return Self::notice("Bạn không đủ vàng để tạo bang hội");
        }
        if player.gems < gem_cost {
            return Self::notice("Bạn không đủ ngọc để tạo bang hội");
        }

        player.gold -= gold_cost;
        player.gems -= gem_cost;

        let now_sec = i32::try_from(unix_time_millis() / 1000).unwrap_or(i32::MAX);
        let leader_member = ClanMemberRecord {
            id: player.id,
            name: player.name.clone(),
            head: player.head,
            body: player
                .equipment
                .iter()
                .find(|i| i.slot == 0)
                .map_or(-1, |i| i.template_id.0),
            leg: player
                .equipment
                .iter()
                .find(|i| i.slot == 1)
                .map_or(-1, |i| i.template_id.0),
            role: 0,
            power: player.power,
            donate: 0,
            receive_donate: 0,
            clan_point: 0,
            member_point: 0,
            join_time: now_sec,
            ask_pea_time: 0,
        };

        let mut new_clan = ClanRecord {
            // Negative ids are creation sentinels. Clan id 0 is valid legacy data.
            id: nro_domain::ClanId(-1),
            name: name.to_owned(),
            name2: String::new(),
            slogan: String::new(),
            img_id,
            power_point: player.power,
            max_member: self.clan_config.base_member_slots,
            clan_point: 0,
            level: 0,
            members: vec![leader_member],
            create_time: now_sec,
        };

        let mut next_player = player.clone();
        let task_update = advance_join_clan_task(&self.catalog(), &mut next_player, unix_time_millis())
            .unwrap_or(TaskProgressUpdate::NoChange);

        let (new_version, allocated_clan_id) = if let Some(repo) = &self.repository {
            match repo.save_player_and_clan(&next_player, next_player.version, &new_clan) {
                Ok((new_v, cid)) => (new_v, cid),
                Err(error) => {
                    logging::event(
                        Level::Error,
                        "clan",
                        "clan_create_atomic_failed",
                        &[
                            ("error", error.to_string()),
                            ("player_id", player.id.to_string()),
                        ],
                    );
                    return Self::notice(&format!("Lỗi lưu trữ dữ liệu bang hội: {error}"));
                }
            }
        } else {
            let clans = self.clans.lock().expect("clans lock poisoned");
            let max_id = clans.keys().map(|key| key.0).max().unwrap_or(-1);
            let cid = nro_domain::ClanId(max_id + 1);
            (next_player.version.saturating_add(1), cid)
        };

        new_clan.id = allocated_clan_id;
        next_player.clan_id = Some(allocated_clan_id);
        next_player.version = new_version;
        player = next_player;

        {
            let mut clans = self.clans.lock().expect("clans lock poisoned");
            clans.insert(new_clan.id, new_clan.clone());
        }

        let client_version = self.client_version(session.id);
        {
            let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
            if let Some(SessionState::Active(act)) = sessions.get_mut(&session.id)
                && act.id == player.id
            {
                if self.repository.is_some() {
                    act.replace_persisted((*player).clone());
                } else {
                    act.replace_dirty((*player).clone());
                }
            }
        }
        self.pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .remove(&player.id);

        let mut out = vec![
            encode_currency(&player, client_version),
            nro_services::encode_clan_id(player.id, player.clan_id),
            nro_services::encode_flag_bag(&self.catalog(), &player, client_version),
            self.clan_info_message(Some(&new_clan), player.id, &[]),
        ];
        out.extend(self.task_progress_messages(
            session,
            &player,
            task_update,
            "clan_create_task_progress",
        ));
        out.extend(Self::notice("Chúc mừng bạn đã tạo bang thành công."));
        out
    }

    pub(super) fn broadcast_clan_info_to_members(
        &self,
        clan: &ClanRecord,
        messages: &[ClanMessagePacket],
        exclude_players: &[PlayerId],
    ) {
        let targets: Vec<(u64, PlayerId)> = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            clan.members
                .iter()
                .filter(|member| !exclude_players.contains(&member.id))
                .filter_map(|member| {
                    sessions
                        .session_for_player(member.id)
                        .map(|session_id| (session_id, member.id))
                })
                .collect()
        };
        for (session_id, member_id) in targets {
            let info = self.clan_info_message(Some(clan), member_id, messages);
            self.send_session_messages(session_id, vec![info], "clan_info_broadcast");
        }
    }

    pub(crate) fn handle_clan_chat(&self, session: SessionContext, text: &str) -> Vec<Message> {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 256 || trimmed.contains('\0') {
            return Self::notice("Tin nhắn bang hội phải có từ 1 đến 256 ký tự");
        }
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi trò chuyện bang hội");
        };
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };
        let (role, member_ids) = {
            let clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans.get(&clan_id) else {
                return Self::notice("Bang hội không tồn tại");
            };
            let Some(member) = clan.members.iter().find(|m| m.id == player.id) else {
                return Self::notice("Bạn không phải thành viên của bang hội này");
            };
            (member.role, clan.members.iter().map(|m| m.id).collect::<Vec<_>>())
        };
        let now_ms = unix_time_millis();
        let message = {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            interactions.clan_messages.add_chat_message(
                clan_id,
                player.id,
                player.name.clone(),
                role,
                trimmed.to_owned(),
                now_ms,
            )
        };
        if let Ok(packet) = encode_clan_message(&message) {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients: member_ids,
                message: packet,
            }]);
        }
        Vec::new()
    }

    pub(crate) fn handle_clan_ask_for_join(
        &self,
        session: SessionContext,
        clan_id: i32,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi xin vào bang hội");
        };
        if player.clan_id.is_some() {
            return Self::notice("Bạn đã có bang hội rồi!");
        }
        let target_clan_id = ClanId(i64::from(clan_id));
        let (clan_name, clan_members_count, clan_max_members, clan_member_ids, officer_ids) = {
            let clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans.get(&target_clan_id) else {
                return Self::notice("Bang hội không tồn tại");
            };
            let member_ids: Vec<PlayerId> = clan.members.iter().map(|m| m.id).collect();
            let officer_ids: Vec<PlayerId> = clan
                .members
                .iter()
                .filter(|m| matches!(m.role, 0 | 1))
                .map(|m| m.id)
                .collect();
            (
                clan.name.clone(),
                clan.members.len(),
                clan.max_member,
                member_ids,
                officer_ids,
            )
        };
        if clan_members_count >= clan_max_members as usize {
            return Self::notice("Bang hội đã đủ người");
        }
        let now_ms = unix_time_millis();
        let message = {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            interactions.clan_messages.add_join_request(
                target_clan_id,
                player.id,
                player.name.clone(),
                player.power,
                now_ms,
            )
        };
        let Some(message) = message else {
            return Self::notice("Bạn đã gửi yêu cầu xin vào bang này rồi");
        };
        if let Ok(packet) = encode_clan_message(&message) {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients: clan_member_ids,
                message: packet,
            }]);
        }
        if !officer_ids.is_empty()
            && let Ok(alert) = nro_services::encode_notice(&format!(
                "{} vừa gửi yêu cầu xin vào bang! Mở Bang Hội → Duyệt Đơn để duyệt.",
                message.player_name
            ))
        {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients: officer_ids,
                message: alert,
            }]);
        }
        Self::notice(&format!("Đã gửi yêu cầu xin vào bang {}", clan_name))
    }

    pub(crate) fn handle_clan_join_decision(
        &self,
        session: SessionContext,
        message_id: i32,
        action: i8,
    ) -> Vec<Message> {
        let Some(leader) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập để duyệt yêu cầu vào bang hội");
        };
        let Some(clan_id) = leader.clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };
        if !matches!(action, 0 | 1) {
            return Self::notice("Thao tác duyệt vào bang hội không hợp lệ");
        }

        let clan_snapshot = {
            let clans = self.clans.lock().expect("clans lock poisoned");
            let Some(clan) = clans.get(&clan_id) else {
                return Self::notice("Bang hội không tồn tại");
            };
            if !clan
                .members
                .iter()
                .any(|member| member.id == leader.id && matches!(member.role, 0 | 1))
            {
                return Self::notice("Chỉ bang chủ hoặc phó bang mới có quyền duyệt thành viên");
            }
            clan.clone()
        };

        let (message, remaining_messages) = {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            let join_request = interactions
                .clan_messages
                .message_mut(clan_id, message_id)
                .filter(|message| message.message_type == 2)
                .cloned();
            let removed = if action == 1 && join_request.is_some() {
                interactions
                    .clan_messages
                    .remove_message(clan_id, message_id)
            } else {
                join_request
            };
            let remaining = interactions.clan_messages.messages_for(clan_id);
            (removed, remaining)
        };
        let Some(message) = message else {
            return Self::notice("Yêu cầu xin vào bang không còn tồn tại");
        };
        if action == 1 {
            self.broadcast_clan_info_to_members(
                &clan_snapshot,
                &remaining_messages,
                &[leader.id],
            );
            if let Ok(applicant_notice) = nro_services::encode_notice(&format!(
                "Yêu cầu xin vào bang {} đã bị từ chối",
                clan_snapshot.name
            )) {
                self.dispatch_targeted(vec![TargetedMessage {
                    recipients: vec![message.player_id],
                    message: applicant_notice,
                }]);
            }
            let mut responses = Self::notice("Đã từ chối yêu cầu vào bang");
            responses.push(self.clan_info_message(
                Some(&clan_snapshot),
                leader.id,
                &remaining_messages,
            ));
            return responses;
        }
        self.accept_clan_member(
            session,
            clan_id,
            message.player_id,
            Some((leader.id, message_id)),
        )
    }

    pub(crate) fn handle_clan_invite_player(
        &self,
        session: SessionContext,
        target_player_id: i32,
    ) -> Vec<Message> {
        let Some(inviter) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi mời vào bang hội");
        };
        let Some(clan_id) = inviter.clan_id else {
            return Self::notice("Bạn chưa có bang hội!");
        };
        let target_id = PlayerId(i64::from(target_player_id));
        if inviter.id == target_id {
            return Self::notice("Không thể tự mời bản thân");
        }

        let clans = self.clans.lock().expect("clans lock poisoned");
        let Some(clan) = clans.get(&clan_id) else {
            return Self::notice("Bang hội không tồn tại");
        };
        let is_leader_or_deputy = clan
            .members
            .iter()
            .any(|m| m.id == inviter.id && (m.role == 0 || m.role == 1));
        if !is_leader_or_deputy {
            return Self::notice("Chỉ bang chủ hoặc phó bang mới có quyền mời thành viên");
        }
        if clan.members.len() >= clan.max_member as usize {
            return Self::notice("Bang đã đủ thành viên, không thể mời thêm.");
        }
        let clan_name = clan.name.clone();
        drop(clans);

        let sessions = self.sessions.lock().expect("sessions lock poisoned");
        let Some(target_session) = sessions.session_for_player(target_id) else {
            return Self::notice("Người chơi không trực tuyến");
        };
        let Some(SessionState::Active(target)) = sessions.get(&target_session) else {
            return Self::notice("Người chơi không trực tuyến");
        };
        if target.clan_id.is_some() {
            return Self::notice(&format!(
                "{} đang ở trong bang nào đó, không thể mời",
                target.name
            ));
        }
        let target_name = target.name.clone();
        drop(sessions);

        let invite_msg = match encode_clan_invite(
            &inviter.name,
            &clan_name,
            i32::try_from(clan_id.0).unwrap_or(0),
        ) {
            Ok(msg) => msg,
            Err(_) => return Self::notice("Lỗi tạo lời mời vào bang"),
        };
        let mut interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        interactions
            .clan_invites
            .retain(|_, created| created.elapsed() <= std::time::Duration::from_secs(300));
        interactions
            .clan_invites
            .insert((clan_id, target_id), std::time::Instant::now());
        drop(interactions);
        self.send_session_messages(target_session, vec![invite_msg], "clan_invite_send");
        Self::notice(&format!("Đã gửi lời mời đến {}", target_name))
    }

    pub(crate) fn handle_clan_accept_invite(
        &self,
        session: SessionContext,
        clan_id: i32,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi nhận lời mời vào bang hội");
        };
        if player.clan_id.is_some() {
            return Self::notice("Bạn đã ở trong bang hội rồi!");
        }
        self.accept_clan_member(session, ClanId(i64::from(clan_id)), player.id, None)
    }

    pub(crate) fn handle_open_leave_clan_confirmation(
        &self,
        session: SessionContext,
    ) -> Vec<Message> {
        let Some((player_id, clan_id, map_id)) =
            self.with_active_player(session.id, |p| (p.id, p.clan_id, p.map_id))
        else {
            return Self::notice("Bạn cần đăng nhập trước khi rời bang hội");
        };
        let Some(clan_id) = clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };
        let clans = self.clans.lock().expect("clans lock poisoned");
        let Some(clan) = clans.get(&clan_id) else {
            return Self::notice("Bang hội không tồn tại");
        };
        if clan
            .members
            .iter()
            .any(|member| member.id == player_id && member.role == 0)
        {
            return Self::notice("Phải nhường chức bang chủ trước khi rời");
        }
        drop(clans);

        let npc = NpcTemplateId(SOCIAL_MENU_NPC_ID);
        let message = match encode_npc_menu(
            npc,
            "Bạn có chắc chắn rời bang hội không?",
            ["Đồng ý", "Từ chối"],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "leave_clan_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: map_id,
                    npc,
                    context: OpenNpcMenuContext::LeaveClanConfirmation,
                },
            );
        vec![message]
    }

    pub(crate) fn handle_leave_clan(&self, session: SessionContext) -> Vec<Message> {
        let Some(mut player) = self.active_player(session.id) else {
            return Vec::new();
        };

        let Some(cid) = player.clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };

        let mut clans = self.clans.lock().expect("clans lock poisoned");
        let (updated_clan, clan_removed) = {
            let Some(clan) = clans.get(&cid) else {
                return Self::notice("Bang hội không tồn tại");
            };
            if clan
                .members
                .iter()
                .any(|member| member.id == player.id && member.role == 0)
            {
                return Self::notice("Phải nhường chức bang chủ trước khi rời");
            }
            let mut updated = clan.clone();
            updated.members.retain(|member| member.id != player.id);
            updated.power_point = updated
                .members
                .iter()
                .fold(0_i64, |acc, member| acc.saturating_add(member.power));
            let removed = updated.members.is_empty();
            (updated, removed)
        };

        let mut next_player = player.clone();
        next_player.clan_id = None;
        next_player.set_clan_bonuses(nro_domain::ClanBonuses::default());
        next_player.refresh_derived_vitals_at(unix_time_millis());

        let new_version = if let Some(repo) = &self.repository {
            if clan_removed {
                match repo.save_player_and_delete_clan(&next_player, next_player.version, cid) {
                    Ok(new_v) => new_v,
                    Err(err) => {
                        logging::event(
                            Level::Error,
                            "clan",
                            "clan_leave_atomic_delete_failed",
                            &[
                                ("error", err.to_string()),
                                ("player_id", player.id.to_string()),
                            ],
                        );
                        return Self::notice(
                            "Lỗi lưu trữ dữ liệu, hành động rời bang bị hủy an toàn.",
                        );
                    }
                }
            } else {
                match repo.save_player_and_clan(&next_player, next_player.version, &updated_clan) {
                    Ok((new_v, _)) => new_v,
                    Err(err) => {
                        logging::event(
                            Level::Error,
                            "clan",
                            "clan_leave_atomic_save_failed",
                            &[
                                ("error", err.to_string()),
                                ("player_id", player.id.to_string()),
                            ],
                        );
                        return Self::notice(
                            "Lỗi lưu trữ dữ liệu, hành động rời bang bị hủy an toàn.",
                        );
                    }
                }
            }
        } else {
            next_player.version.saturating_add(1)
        };

        next_player.version = new_version;
        player = next_player;

        if clan_removed {
            clans.remove(&cid);
        } else {
            clans.insert(cid, updated_clan);
        }
        drop(clans);

        {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            if clan_removed {
                interactions.clan_messages.remove_clan(cid);
            } else {
                interactions.clan_messages.remove_player(cid, player.id);
            }
        }

        {
            let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
            if let Some(SessionState::Active(act)) = sessions.get_mut(&session.id)
                && act.id == player.id
            {
                if self.repository.is_some() {
                    act.replace_persisted((*player).clone());
                } else {
                    act.replace_dirty((*player).clone());
                }
            }
        }
        self.pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .remove(&player.id);

        let client_version = self.client_version(session.id);
        let mut out = vec![
            nro_services::encode_clan_id(player.id, None),
            nro_services::encode_flag_bag(&self.catalog(), &player, client_version),
            nro_services::encode_my_clan(None, player.id),
        ];
        out.extend(Self::notice("Bạn đã rời bang hội thành công."));
        self.sync_technique_player(&player);
        out.push(nro_services::encode_player_stats(&player));
        out
    }
    pub(crate) fn handle_dissolve_clan(&self, session: SessionContext) -> Vec<Message> {
        let Some(mut player) = self.active_player(session.id) else {
            return Vec::new();
        };

        let Some(cid) = player.clan_id else {
            return Self::notice("Bạn chưa tham gia bang hội nào");
        };

        let mut clans = self.clans.lock().expect("clans lock poisoned");
        let is_leader = {
            let Some(clan) = clans.get(&cid) else {
                return Self::notice("Bang hội không tồn tại");
            };
            clan.members
                .iter()
                .any(|member| member.id == player.id && member.role == 0)
        };

        if !is_leader {
            return Self::notice("Chỉ có bang chủ mới có quyền giải tán bang hội");
        }

        let mut next_player = player.clone();
        next_player.clan_id = None;
        next_player.set_clan_bonuses(nro_domain::ClanBonuses::default());
        next_player.refresh_derived_vitals_at(unix_time_millis());

        let new_version = if let Some(repo) = &self.repository {
            match repo.save_player_and_delete_clan(&next_player, next_player.version, cid) {
                Ok(new_v) => new_v,
                Err(err) => {
                    logging::event(
                        Level::Error,
                        "clan",
                        "clan_dissolve_atomic_delete_failed",
                        &[
                            ("error", err.to_string()),
                            ("player_id", player.id.to_string()),
                        ],
                    );
                    return Self::notice(
                        "Lỗi lưu trữ dữ liệu, hành động giải tán bang bị hủy an toàn.",
                    );
                }
            }
        } else {
            player.version + 1
        };

        next_player.version = new_version;
        player = next_player;

        clans.remove(&cid);
        drop(clans);

        {
            let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
            if let Some(SessionState::Active(act)) = sessions.get_mut(&session.id)
                && act.id == player.id
            {
                if self.repository.is_some() {
                    act.replace_persisted((*player).clone());
                } else {
                    act.replace_dirty((*player).clone());
                }
            }
        }
        self.pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .remove(&player.id);

        let client_version = self.client_version(session.id);
        let mut out = vec![
            nro_services::encode_clan_id(player.id, None),
            nro_services::encode_flag_bag(&self.catalog(), &player, client_version),
            nro_services::encode_my_clan(None, player.id),
        ];
        out.extend(Self::notice("Đã giải tán bang hội."));
        self.clear_disbanded_clan_bonuses(cid);
        self.sync_technique_player(&player);
        out.push(nro_services::encode_player_stats(&player));
        out
    }
}
