use super::{
    GLOBAL_CHAT_COST, GLOBAL_CHAT_MIN_POWER, GlobalChatAvailability, OpenNpcMenu,
    OpenNpcMenuContext, PendingTradeInvite, QueuedGlobalChat, RuntimeHandler, SOCIAL_MENU_NPC_ID,
    SessionState, global_chat_is_valid, is_trade_blocked_request, private_chat_is_valid,
    reserve_private_chat, zone_chat_is_valid,
};
use crate::logging::{self, Level};
use nro_domain::{NpcTemplateId, PlayerId, PlayerSnapshot, SocialContact};
use nro_network::SessionContext;
use nro_persistence::PlayerRepository;
use nro_protocol::Message;
use nro_services::{
    ClientRequest, EnemyRequest, FriendRequest, SocialMutationError, TargetedMessage, TradeRequest,
    accept_friend, encode_currency, encode_enemy_list, encode_enemy_wait_closed,
    encode_friend_list, encode_friend_removed, encode_global_chat, encode_item_bag_update,
    encode_npc_menu, encode_player_menu, encode_player_submenu, encode_private_chat,
    encode_trade_close, encode_trade_invite, encode_trade_locked, encode_trade_open,
    encode_trade_remove, encode_zone_chat, execute_player_trade, normalize_global_chat_text,
    prepare_trade_item, private_chat_is_spam, remove_enemy, remove_friend,
    social_contact_from_player, validate_make_friend, validate_revenge, validate_trade_offer,
};
use std::time::Instant;

impl RuntimeHandler {
    pub(crate) fn handle_zone_chat(&self, session: SessionContext, text: &str) -> Vec<Message> {
        let Some((player_id, zone_key)) = self.with_active_player(session.id, |player| {
            (
                player.id,
                nro_world::ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                },
            )
        }) else {
            return Self::notice("Bạn cần đăng nhập trước khi trò chuyện");
        };
        if !zone_chat_is_valid(text) {
            return Self::notice("Nội dung trò chuyện phải có từ 1 đến 256 ký tự");
        }
        let trimmed_lower = text.trim().to_lowercase();
        match trimmed_lower.as_str() {
            "topbang" | "/topbang" => return self.handle_clan_weekly_top(session),
            "banghoi" | "/banghoi" => return self.handle_clan_level_info(session),
            "bienhinh" | "/bienhinh" => return self.handle_pet_transform(session),
            _ => {}
        }
        if let Some(name_part) = trimmed_lower.strip_prefix("ten con la ") {
            let mut responses = self.handle_pet_rename_chat(session, name_part);
            let message = match encode_zone_chat(player_id, text) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "zone_chat", &error),
            };
            let recipients = self.visible_player_ids_in_zone(player_id, zone_key);
            if !recipients.is_empty() {
                self.dispatch_targeted(vec![TargetedMessage {
                    recipients,
                    message: message.clone(),
                }]);
            }
            responses.push(message);
            return responses;
        }

        let mut pet_responses = Vec::new();
        match trimmed_lower.as_str() {
            "di theo" | "follow" => {
                pet_responses.extend(self.handle_pet_status(session, 0));
            }
            "bao ve" | "protect" => {
                pet_responses.extend(self.handle_pet_status(session, 1));
            }
            "tan cong" | "attack" => {
                pet_responses.extend(self.handle_pet_status(session, 2));
            }
            "ve nha" | "go home" => {
                pet_responses.extend(self.handle_pet_status(session, 3));
            }
            _ => {}
        }

        let message = match encode_zone_chat(player_id, text) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "zone_chat", &error),
        };
        let recipients = self.visible_player_ids_in_zone(player_id, zone_key);
        if !recipients.is_empty() {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients,
                message: message.clone(),
            }]);
        }
        let mut responses = vec![message];
        responses.extend(pet_responses);
        responses
    }

    pub(crate) fn handle_global_chat(&self, session: SessionContext, text: &str) -> Vec<Message> {
        if !global_chat_is_valid(text) {
            return Self::notice("Nội dung chat thế giới phải có từ 1 đến 512 ký tự");
        }
        let now = Instant::now();
        let client_version = self.client_version(session.id);
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi chat thế giới");
        };
        let mut global_chat = self.global_chat.lock().expect("global chat state poisoned");
        match global_chat.availability(text, now) {
            GlobalChatAvailability::Full => {
                return Self::notice("Kênh chat thế giới đang quá tải");
            }
            GlobalChatAvailability::Duplicate => return Vec::new(),
            GlobalChatAvailability::Available => {}
        }
        if player.gems.saturating_add(player.ruby) < GLOBAL_CHAT_COST {
            return Self::notice("Bạn cần ít nhất 5 ngọc để chat thế giới");
        }
        if global_chat.cooldown_active(session.id, now) {
            return Self::notice("Vui lòng chờ trước khi chat thế giới tiếp");
        }
        if player.power <= GLOBAL_CHAT_MIN_POWER {
            return Self::notice("Bạn cần ít nhất 2.000.000.001 sức mạnh để chat thế giới");
        }
        let message = match encode_global_chat(&self.catalog(), player, text) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "global_chat", &error),
        };
        let ruby_spent = player.ruby.clamp(0, GLOBAL_CHAT_COST);
        player.ruby -= ruby_spent;
        player.gems -= GLOBAL_CHAT_COST - ruby_spent;
        global_chat.enqueue(
            session.id,
            QueuedGlobalChat {
                text: normalize_global_chat_text(text),
                message,
            },
            now,
        );
        vec![encode_currency(player, client_version)]
    }

    pub(crate) fn dispatch_next_global_chat(&self, now: Instant) -> bool {
        let chat = self
            .global_chat
            .lock()
            .expect("global chat state poisoned")
            .pop_next(now);
        let Some(chat) = chat else {
            return false;
        };
        for (session_id, sender) in self.active_session_senders() {
            if let Err(error) = sender.send(chat.message.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "global_chat_send_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
        true
    }

    pub(crate) fn reconcile_player_clan_membership(&self, player: &mut PlayerSnapshot) -> bool {
        let persisted_membership = self
            .clans
            .lock()
            .expect("clans lock poisoned")
            .values()
            .find(|clan| clan.members.iter().any(|member| member.id == player.id))
            .map(|clan| clan.id);
        if player.clan_id == persisted_membership {
            return false;
        }
        player.clan_id = persisted_membership;
        true
    }

    pub(crate) fn handle_private_chat(
        &self,
        session: SessionContext,
        target_id: i32,
        text: &str,
    ) -> Vec<Message> {
        if !private_chat_is_valid(text) {
            return Self::notice("Tin nhắn riêng phải có từ 1 đến 256 ký tự");
        }
        let now = Instant::now();
        let mut cooldowns = self
            .last_private_chats
            .lock()
            .expect("private chat cooldown registry poisoned");
        if !reserve_private_chat(&mut cooldowns, session.id, now) {
            return Vec::new();
        }
        drop(cooldowns);

        let target_id = PlayerId(i64::from(target_id));
        let target_info = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .session_for_player(target_id)
                .and_then(|target_session| match sessions.get(&target_session) {
                    Some(SessionState::Active(player)) => Some((target_session, player.id)),
                    _ => None,
                })
        };
        let Some((target_session, target_player_id)) = target_info else {
            return Vec::new();
        };

        let client_ver = self.client_version(session.id);
        let target_ver = self.client_version(target_session);
        let messages = self.with_active_player(session.id, |sender| {
            if private_chat_is_spam(&sender.name, text) {
                return None;
            }
            let sender_msg = match encode_private_chat(&self.catalog(), sender, text, client_ver) {
                Ok(msg) => msg,
                Err(error) => {
                    return Some(Err(Self::protocol_failure(
                        session,
                        "private_chat_sender",
                        &error,
                    )));
                }
            };
            let target_msg = match encode_private_chat(&self.catalog(), sender, text, target_ver) {
                Ok(msg) => msg,
                Err(error) => {
                    return Some(Err(Self::protocol_failure(
                        session,
                        "private_chat_target",
                        &error,
                    )));
                }
            };
            Some(Ok((sender_msg, target_msg)))
        });

        match messages {
            Some(Some(Ok((sender_message, target_message)))) => {
                self.dispatch_targeted(vec![TargetedMessage {
                    recipients: vec![target_player_id],
                    message: target_message,
                }]);
                vec![sender_message]
            }
            Some(Some(Err(failure))) => failure,
            _ => Vec::new(),
        }
    }
}

impl RuntimeHandler {
    pub(crate) fn handle_trade_request(
        &self,
        session: SessionContext,
        request: TradeRequest,
    ) -> Vec<Message> {
        if !self.session_account_active(session.id) {
            return Self::notice("Vui lòng kích hoạt thành viên");
        }
        match request {
            TradeRequest::Invite { player_id } => {
                self.handle_trade_invite(session, PlayerId(i64::from(player_id)))
            }
            TradeRequest::AcceptInvite { player_id } => {
                self.handle_trade_accept_invite(session, PlayerId(i64::from(player_id)))
            }
            TradeRequest::AddOffer { slot, quantity } => {
                self.handle_trade_add_offer(session, slot, quantity)
            }
            TradeRequest::Cancel => self.handle_trade_cancel(session),
            TradeRequest::Lock => self.handle_trade_lock(session),
            TradeRequest::Accept => self.handle_trade_accept(session),
        }
    }

    pub(crate) fn handle_trade_invite(
        &self,
        session: SessionContext,
        target_id: PlayerId,
    ) -> Vec<Message> {
        let owners = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(inviter)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi giao dịch");
            };
            if inviter.id == target_id {
                return Self::notice("Không thể tự giao dịch với chính mình");
            }
            let Some(target_session_id) = sessions.session_for_player(target_id) else {
                return Self::notice("Người chơi không còn ở trong khu vực này");
            };
            let Some(SessionState::Active(target)) = sessions.get(&target_session_id) else {
                return Self::notice("Người chơi không còn ở trong khu vực này");
            };
            if nro_domain::is_home_map(inviter.map_id)
                || inviter.map_id != target.map_id
                || inviter.zone_id != target.zone_id
            {
                return Self::notice("Người chơi không còn ở trong khu vực này");
            }
            let Some(inviter_owner) = sessions.current_owner_for_session(session.id) else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            let Some(target_owner) = sessions.current_owner_for_session(target_session_id) else {
                return Self::notice("Người chơi đã ngoại tuyến");
            };
            [inviter_owner, target_owner]
        };
        let inviter_id = owners[0].player_id;

        let now = Instant::now();
        {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            let trades = &mut interactions.trades;
            let sessions = self.sessions.lock().expect("session state poisoned");
            if owners.iter().any(|owner| {
                sessions
                    .current_owner_for_session(owner.session_id)
                    .as_ref()
                    != Some(owner)
            }) {
                return Self::notice("Phiên giao dịch đã thay đổi");
            }
            trades.prune_pending(now);
            if trades.trade_for_owner(&owners[0]).is_some()
                || trades.trade_for_owner(&owners[1]).is_some()
            {
                return Self::notice("Không thể thực hiện giao dịch lúc này");
            }
            let remaining = trades
                .cooldown_remaining(&owners[0], now)
                .max(trades.cooldown_remaining(&owners[1], now));
            if !remaining.is_zero() {
                let seconds = remaining
                    .as_secs()
                    .saturating_add(u64::from(remaining.subsec_nanos() > 0));
                return Self::notice(&format!("Thử lại sau {seconds} giây"));
            }
            trades.pending_by_inviter.insert(
                inviter_id,
                PendingTradeInvite {
                    recipient: target_id,
                    owners: owners.clone(),
                    sent_at: now,
                },
            );
            trades.record_cooldown(&owners[0], now);
        }

        self.send_owner_messages(
            &owners[1],
            vec![encode_trade_invite(inviter_id)],
            "trade_invite_send_rejected",
        );
        Vec::new()
    }

    pub(crate) fn handle_trade_accept_invite(
        &self,
        session: SessionContext,
        inviter_id: PlayerId,
    ) -> Vec<Message> {
        let now = Instant::now();
        let (recipient_id, inviter_owner) = {
            // Trade state always precedes session state when both are needed.
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            interactions.trades.prune_pending(now);
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(recipient)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi giao dịch");
            };
            let recipient_id = recipient.id;
            let Some(invite) = interactions
                .trades
                .pending_by_inviter
                .get(&inviter_id)
                .cloned()
            else {
                return Self::notice("Lời mời giao dịch đã hết hạn");
            };
            if invite.recipient != recipient_id {
                return Self::notice("Lời mời giao dịch không hợp lệ");
            }
            let Some(inviter_session_id) = sessions.session_for_player(inviter_id) else {
                interactions.trades.pending_by_inviter.remove(&inviter_id);
                return Self::notice("Người mời giao dịch đã ngoại tuyến");
            };
            let Some(SessionState::Active(inviter)) = sessions.get(&inviter_session_id) else {
                interactions.trades.pending_by_inviter.remove(&inviter_id);
                return Self::notice("Người mời giao dịch đã ngoại tuyến");
            };
            let Some(recipient_owner) = sessions.current_owner_for_session(session.id) else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            if sessions
                .current_owner_for_session(inviter_session_id)
                .as_ref()
                != Some(&invite.owners[0])
            {
                interactions.trades.pending_by_inviter.remove(&inviter_id);
                return Self::notice("Lời mời giao dịch đã hết hạn");
            }
            if interactions
                .trades
                .trade_for_owner(&invite.owners[0])
                .is_some()
                || interactions
                    .trades
                    .trade_for_owner(&recipient_owner)
                    .is_some()
            {
                return Self::notice("Không thể thực hiện giao dịch lúc này");
            }
            if nro_domain::is_home_map(recipient.map_id)
                || inviter.map_id != recipient.map_id
                || inviter.zone_id != recipient.zone_id
            {
                interactions.trades.pending_by_inviter.remove(&inviter_id);
                return Self::notice("Người mời giao dịch không còn trong khu vực này");
            }
            interactions
                .trades
                .create_trade([invite.owners[0].clone(), recipient_owner], now);
            (recipient_id, invite.owners[0].clone())
        };

        self.send_current_owner_messages(
            &inviter_owner,
            vec![encode_trade_open(recipient_id)],
            "trade_open_send_rejected",
        );
        vec![encode_trade_open(inviter_id)]
    }

    pub(crate) fn handle_trade_add_offer(
        &self,
        session: SessionContext,
        slot: i8,
        quantity: i64,
    ) -> Vec<Message> {
        let mut interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        let sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi giao dịch");
        };
        let Some(owner) = sessions.current_owner_for_session(session.id) else {
            return Self::notice("Phiên giao dịch không hợp lệ");
        };
        let Some(trade_id) = interactions.trades.trade_for_owner(&owner) else {
            return Self::notice("Bạn chưa mở giao dịch");
        };
        let Some(participant_index) = interactions
            .trades
            .active
            .get(&trade_id)
            .and_then(|trade| trade.participant_index(player.id))
        else {
            return Self::notice("Phiên giao dịch không hợp lệ");
        };
        let participant = &interactions.trades.active[&trade_id].participants[participant_index];
        if participant.locked {
            return Self::notice("Không thể thay đổi sau khi đã khóa giao dịch");
        }

        let mut candidate = participant.offer.clone();
        let result = if slot == -1 {
            candidate.gold = i64::from(quantity);
            validate_trade_offer(&self.catalog(), player, &candidate)
        } else {
            let requested_quantity = if quantity == 0 { 1 } else { quantity };
            usize::try_from(slot)
                .map_err(|_| nro_services::TradeError::InvalidSlot)
                .and_then(|slot| {
                    prepare_trade_item(&self.catalog(), player, slot, requested_quantity)
                })
                .and_then(|item| candidate.add_item(item))
                .and_then(|()| validate_trade_offer(&self.catalog(), player, &candidate))
        };
        if let Err(error) = result {
            let mut messages = if slot >= 0 {
                vec![encode_trade_remove(slot)]
            } else {
                Vec::new()
            };
            messages.extend(Self::notice(&error.to_string()));
            return messages;
        }

        let other_session_id =
            interactions.trades.active[&trade_id].owners[1 - participant_index].session_id;
        if (candidate.gold > i64::from(i32::MAX)
            || candidate
                .items
                .iter()
                .any(|item| item.quantity > i64::from(i32::MAX)))
            && (!self.client_wide_economy(session.id)
                || !self.client_wide_economy(other_session_id))
        {
            return Self::notice(
                "Ca hai nguoi can client economy64 de giao dich so luong tren 2.147.483.647",
            );
        }
        let participant = &mut interactions
            .trades
            .active
            .get_mut(&trade_id)
            .expect("active trade indexed by player")
            .participants[participant_index];
        participant.offer = candidate;
        participant.accepted = false;
        Vec::new()
    }

    pub(crate) fn handle_trade_lock(&self, session: SessionContext) -> Vec<Message> {
        let (other_owner, offer) = {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi giao dịch");
            };
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            let Some(trade_id) = interactions.trades.trade_for_owner(&owner) else {
                return Self::notice("Bạn chưa mở giao dịch");
            };
            let Some(participant_index) = interactions
                .trades
                .active
                .get(&trade_id)
                .and_then(|trade| trade.participant_index(player.id))
            else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            let offer = interactions.trades.active[&trade_id].participants[participant_index]
                .offer
                .clone();
            if let Err(error) = validate_trade_offer(&self.catalog(), player, &offer) {
                return Self::notice(&error.to_string());
            }
            let other_owner =
                interactions.trades.active[&trade_id].owners[1 - participant_index].clone();
            let other_session_id = other_owner.session_id;
            if sessions
                .current_owner_for_session(other_session_id)
                .as_ref()
                != Some(&other_owner)
            {
                interactions.trades.remove_trade(trade_id);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice("Đối phương đã ngoại tuyến, giao dịch bị hủy"));
                return messages;
            }
            let participant = &mut interactions
                .trades
                .active
                .get_mut(&trade_id)
                .expect("active trade indexed by player")
                .participants[participant_index];
            participant.locked = true;
            (other_owner, offer)
        };

        self.send_current_owner_messages(
            &other_owner,
            vec![encode_trade_locked(&offer)],
            "trade_lock_send_rejected",
        );
        Vec::new()
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn handle_trade_accept(&self, session: SessionContext) -> Vec<Message> {
        let now = Instant::now();

        // Phase 1: Verify preconditions, set committing, and capture snapshot
        // Locks acquired in strict hierarchy: interactions -> sessions
        let staged = {
            let mut interactions = self
                .interactions
                .lock()
                .expect("interaction registry poisoned");
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(current)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi giao dịch");
            };
            let current_id = current.id;
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            let Some(trade_id) = interactions.trades.trade_for_owner(&owner) else {
                return Self::notice("Bạn chưa mở giao dịch");
            };
            let Some(current_index) = interactions
                .trades
                .active
                .get(&trade_id)
                .and_then(|trade| trade.participant_index(current_id))
            else {
                return Self::notice("Phiên giao dịch không hợp lệ");
            };
            if !interactions.trades.active[&trade_id]
                .participants
                .iter()
                .all(|participant| participant.locked)
            {
                return Self::notice("Cả hai người chơi phải khóa giao dịch trước");
            }
            if interactions.trades.active[&trade_id].participants[current_index].accepted {
                return Self::notice("Bạn đã đồng ý, vui lòng chờ đối phương");
            }
            interactions
                .trades
                .active
                .get_mut(&trade_id)
                .expect("active trade indexed by player")
                .participants[current_index]
                .accepted = true;
            if !interactions.trades.active[&trade_id]
                .participants
                .iter()
                .all(|participant| participant.accepted)
            {
                return Self::notice("Xin chờ đối phương đồng ý");
            }

            // Both players have accepted. Transition to committing state.
            interactions
                .trades
                .active
                .get_mut(&trade_id)
                .expect("active trade indexed by player")
                .committing = true;
            let trade = interactions.trades.active[&trade_id].clone();
            let other_owner = &trade.owners[1 - current_index];
            let other_session_id = other_owner.session_id;
            if sessions
                .current_owner_for_session(other_session_id)
                .as_ref()
                != Some(other_owner)
            {
                interactions.trades.remove_trade(trade_id);
                interactions.trades.record_cooldown(&trade.owners[0], now);
                interactions.trades.record_cooldown(&trade.owners[1], now);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice("Đối phương đã ngoại tuyến, giao dịch bị hủy"));
                return messages;
            }

            let left_session_id = trade.owners[0].session_id;
            if sessions.current_owner_for_session(left_session_id).as_ref()
                != Some(&trade.owners[0])
            {
                interactions.trades.remove_trade(trade_id);
                interactions.trades.record_cooldown(&trade.owners[0], now);
                interactions.trades.record_cooldown(&trade.owners[1], now);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice("Đối phương đã ngoại tuyến, giao dịch bị hủy"));
                return messages;
            }
            let right_session_id = trade.owners[1].session_id;
            if sessions
                .current_owner_for_session(right_session_id)
                .as_ref()
                != Some(&trade.owners[1])
            {
                interactions.trades.remove_trade(trade_id);
                interactions.trades.record_cooldown(&trade.owners[0], now);
                interactions.trades.record_cooldown(&trade.owners[1], now);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice("Đối phương đã ngoại tuyến, giao dịch bị hủy"));
                return messages;
            }

            let (Some(SessionState::Active(left)), Some(SessionState::Active(right))) = (
                sessions.get(&left_session_id),
                sessions.get(&right_session_id),
            ) else {
                interactions.trades.remove_trade(trade_id);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice("Dữ liệu người chơi giao dịch không hợp lệ"));
                return messages;
            };

            if nro_domain::is_home_map(left.map_id)
                || left.map_id != right.map_id
                || left.zone_id != right.zone_id
            {
                interactions.trades.remove_trade(trade_id);
                interactions.trades.record_cooldown(&trade.owners[0], now);
                interactions.trades.record_cooldown(&trade.owners[1], now);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice(
                    "Người chơi không còn ở cùng khu vực, giao dịch bị hủy",
                ));
                let mut other_messages = vec![encode_trade_close()];
                other_messages.extend(Self::notice(
                    "Người chơi không còn ở cùng khu vực, giao dịch bị hủy",
                ));
                self.send_session_messages(other_session_id, other_messages, "trade_zone_mismatch");
                return messages;
            }

            let mut next_left = left.as_ref().clone();
            let mut next_right = right.as_ref().clone();
            let left_dirty_gen = left.dirty_generation;
            let right_dirty_gen = right.dirty_generation;

            if let Err(error) = execute_player_trade(
                &self.catalog(),
                &mut next_left,
                &trade.participants[0].offer,
                &mut next_right,
                &trade.participants[1].offer,
            ) {
                interactions.trades.remove_trade(trade_id);
                interactions.trades.record_cooldown(&trade.owners[0], now);
                interactions.trades.record_cooldown(&trade.owners[1], now);
                let mut messages = vec![encode_trade_close()];
                messages.extend(Self::notice(&format!("Giao dịch thất bại: {error}")));
                self.send_session_messages(
                    other_session_id,
                    messages.clone(),
                    "trade_commit_send_rejected",
                );
                return messages;
            }

            let bag_packets =
                encode_item_bag_update(&self.catalog(), &next_left).and_then(|left_bag| {
                    encode_item_bag_update(&self.catalog(), &next_right)
                        .map(|right_bag| (left_bag, right_bag))
                });
            let (left_bag, right_bag) = match bag_packets {
                Ok(messages) => messages,
                Err(error) => {
                    interactions.trades.remove_trade(trade_id);
                    interactions.trades.record_cooldown(&trade.owners[0], now);
                    interactions.trades.record_cooldown(&trade.owners[1], now);
                    let mut messages = vec![encode_trade_close()];
                    messages.extend(Self::notice(&format!("Giao dịch thất bại: {error}")));
                    self.send_session_messages(
                        other_session_id,
                        messages.clone(),
                        "trade_commit_send_rejected",
                    );
                    return messages;
                }
            };

            (
                trade_id,
                trade,
                current_index,
                left_session_id,
                right_session_id,
                next_left,
                next_right,
                left_dirty_gen,
                right_dirty_gen,
                left_bag,
                right_bag,
            )
        };

        let (
            trade_id,
            trade,
            current_index,
            left_session_id,
            right_session_id,
            mut next_left,
            mut next_right,
            left_dirty_gen,
            right_dirty_gen,
            left_bag,
            right_bag,
        ) = staged;

        // Phase 2: Atomic Persistence outside sessions and interactions locks
        // Only persistence_lock is held; no session data locks held during slow I/O
        let persistence_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");

        // Revalidate version and refresh concurrent vital mutations under persistence_lock
        let owners_valid = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            if trade.owners.iter().any(|owner| {
                sessions
                    .current_owner_for_session(owner.session_id)
                    .as_ref()
                    != Some(owner)
            }) {
                false
            } else if let (
                Some(SessionState::Active(live_left)),
                Some(SessionState::Active(live_right)),
            ) = (
                sessions.get(&left_session_id),
                sessions.get(&right_session_id),
            ) {
                next_left.version = live_left.player.version;
                next_left.hp = live_left.player.hp;
                next_left.mp = live_left.player.mp;
                next_left.stamina = live_left.player.stamina;
                next_right.version = live_right.player.version;
                next_right.hp = live_right.player.hp;
                next_right.mp = live_right.player.mp;
                next_right.stamina = live_right.player.stamina;
                true
            } else {
                false
            }
        };
        if !owners_valid {
            self.interactions
                .lock()
                .expect("interactions lock poisoned")
                .trades
                .remove_trade(trade_id);
            drop(persistence_guard);
            let mut messages = Self::notice("Giao dịch bị hủy bỏ");
            messages.push(encode_trade_close());
            self.send_current_owner_messages(
                &trade.owners[1 - current_index],
                messages.clone(),
                "trade_owner_changed",
            );
            return self.current_owner_reply(&trade.owners[current_index], messages);
        }

        let persist_result = if let Some(repo) = &self.repository {
            repo.save_batch_atomic(&[
                (&next_left, next_left.version),
                (&next_right, next_right.version),
            ])
        } else {
            Ok(vec![
                next_left.version.saturating_add(1),
                next_right.version.saturating_add(1),
            ])
        };

        // Phase 3: Apply live state under global hierarchy: persistence_lock -> interactions -> sessions
        let mut interactions = self
            .interactions
            .lock()
            .expect("interactions lock poisoned");
        let mut sessions = self.sessions.lock().expect("session state poisoned");

        interactions.trades.remove_trade(trade_id);
        interactions.trades.record_cooldown(&trade.owners[0], now);
        interactions.trades.record_cooldown(&trade.owners[1], now);

        let persist_success = match persist_result {
            Ok(new_versions) => {
                if new_versions.len() == 2 {
                    next_left.version = new_versions[0];
                    next_right.version = new_versions[1];
                }
                true
            }
            Err(error) => {
                logging::event(
                    Level::Error,
                    "trade",
                    "trade_atomic_save_failed_rolled_back",
                    &[
                        ("player_left", next_left.id.to_string()),
                        ("player_right", next_right.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        };

        if persist_success {
            // Apply traded inventory and gold only, preserving any concurrent HP, MP, pet vitals, or combat state changes
            if let Some(SessionState::Active(live_left)) = sessions.get_mut(&left_session_id)
                && trade.owners[0].matches(live_left)
            {
                live_left.player.inventory = next_left.inventory.clone();
                live_left.player.inventory_slot_created_at_ms
                    .clone_from(&next_left.inventory_slot_created_at_ms);
                live_left.player.gold = next_left.gold;
                live_left.player.version = next_left.version;
                live_left.dirty_generation = live_left.dirty_generation.wrapping_add(1);
                // Only mark as clean if no other changes occurred while the trade was in flight
                if live_left.dirty_generation == left_dirty_gen.wrapping_add(1) {
                    live_left.saved_generation = live_left.dirty_generation;
                }
            }
            if let Some(SessionState::Active(live_right)) = sessions.get_mut(&right_session_id)
                && trade.owners[1].matches(live_right)
            {
                live_right.player.inventory = next_right.inventory.clone();
                live_right.player.inventory_slot_created_at_ms
                    .clone_from(&next_right.inventory_slot_created_at_ms);
                live_right.player.gold = next_right.gold;
                live_right.player.version = next_right.version;
                live_right.dirty_generation = live_right.dirty_generation.wrapping_add(1);
                // Only mark as clean if no other changes occurred while the trade was in flight
                if live_right.dirty_generation == right_dirty_gen.wrapping_add(1) {
                    live_right.saved_generation = live_right.dirty_generation;
                }
            }
        }

        drop(sessions);
        drop(interactions);
        drop(persistence_guard);

        if !persist_success {
            let mut messages = vec![encode_trade_close()];
            messages.extend(Self::notice(
                "Lỗi lưu trữ dữ liệu giao dịch, giao dịch đã được hủy an toàn.",
            ));
            self.send_current_owner_messages(
                &trade.owners[1 - current_index],
                messages.clone(),
                "trade_persist_failed",
            );
            return self.current_owner_reply(&trade.owners[current_index], messages);
        }

        let left_version = self.client_version(left_session_id);
        let right_version = self.client_version(right_session_id);
        let mut left_messages = vec![
            left_bag,
            encode_currency(&next_left, left_version),
            encode_trade_close(),
        ];
        left_messages.extend(Self::notice("Giao dịch thành công"));
        let mut right_messages = vec![
            right_bag,
            encode_currency(&next_right, right_version),
            encode_trade_close(),
        ];
        right_messages.extend(Self::notice("Giao dịch thành công"));

        // Phase 4: Trade history write outside all locks
        let left_items = trade.participants[0]
            .offer
            .items
            .iter()
            .map(|it| crate::runtime::trade_history::TradeItemRecord {
                slot: it.slot,
                template_id: it.template_id.0,
                quantity: it.quantity,
            })
            .collect();
        let right_items = trade.participants[1]
            .offer
            .items
            .iter()
            .map(|it| crate::runtime::trade_history::TradeItemRecord {
                slot: it.slot,
                template_id: it.template_id.0,
                quantity: it.quantity,
            })
            .collect();
        let trade_record = crate::runtime::trade_history::TradeHistoryRecord {
            trade_id,
            timestamp_ms: crate::runtime::unix_time_millis(),
            player_a_id: trade.players[0].0,
            player_a_name: next_left.name.clone(),
            player_b_id: trade.players[1].0,
            player_b_name: next_right.name.clone(),
            player_a_gold: trade.participants[0].offer.gold,
            player_b_gold: trade.participants[1].offer.gold,
            player_a_items: left_items,
            player_b_items: right_items,
        };
        if let Err(error) = self
            .trade_history
            .record_trade(&self.data_directory.join("runtime"), trade_record)
        {
            logging::event(
                Level::Error,
                "trade",
                "trade_history_write_failed",
                &[("error", error.to_string())],
            );
        }

        let (current_messages, other_messages) = if current_index == 0 {
            (left_messages, right_messages)
        } else {
            (right_messages, left_messages)
        };

        self.send_current_owner_messages(
            &trade.owners[1 - current_index],
            other_messages,
            "trade_commit_send_rejected",
        );
        self.current_owner_reply(&trade.owners[current_index], current_messages)
    }

    pub(crate) fn handle_trade_cancel(&self, session: SessionContext) -> Vec<Message> {
        self.cancel_owned_trade(session.id)
    }

    pub(crate) fn expire_trade_sessions(&self, now: Instant) {
        let mut interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        interactions.trades.prune_pending(now);
        let expired = interactions.trades.take_expired(now);
        if expired.is_empty() {
            return;
        }
        let mut messages = Self::notice("Giao dịch bị hủy bỏ");
        messages.push(encode_trade_close());
        for trade in expired {
            for owner in &trade.owners {
                self.send_owner_messages(owner, messages.clone(), "trade_timeout_send_rejected");
            }
        }
    }

    pub(crate) fn cancel_trade_for_disconnected_session(&self, session_id: u64) {
        self.cancel_owned_trade(session_id);
    }

    fn cancel_owned_trade(&self, session_id: u64) -> Vec<Message> {
        let mut interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        let owner = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return Vec::new();
            };
            let Some(owner) = super::SessionPlayerOwner::from_active(active) else {
                return Vec::new();
            };
            owner
        };
        if interactions
            .trades
            .trade_for_owner(&owner)
            .and_then(|trade_id| interactions.trades.active.get(&trade_id))
            .is_some_and(|trade| trade.committing)
        {
            return Self::notice("Giao dịch đang được hoàn tất, không thể hủy");
        }
        interactions.trades.remove_pending_for_owner(&owner);
        let trade = interactions.trades.remove_for_owner(&owner);
        let Some(trade) = trade else {
            return Vec::new();
        };
        let mut messages = Self::notice("Giao dịch bị hủy bỏ");
        messages.push(encode_trade_close());
        let source_index = trade
            .owners
            .iter()
            .position(|party| party == &owner)
            .expect("retired trade owns source");
        self.send_owner_messages(
            &trade.owners[1 - source_index],
            messages.clone(),
            "trade_disconnect_send_rejected",
        );
        messages
    }

    pub(crate) fn active_trade_blocks_request(
        &self,
        session_id: u64,
        request: &ClientRequest,
    ) -> bool {
        if !is_trade_blocked_request(request) {
            return false;
        }
        let Some(player_id) = self.active_player_id(session_id) else {
            return false;
        };
        let interactions = self
            .interactions
            .lock()
            .expect("interaction registry poisoned");
        let sessions = self.sessions.lock().expect("session state poisoned");
        sessions.owner_for_session(session_id).is_some_and(|owner| {
            owner.player_id == player_id && interactions.trades.trade_for_owner(&owner).is_some()
        })
    }

    pub(crate) fn handle_player_menu(
        &self,
        session: SessionContext,
        player_id: i32,
    ) -> Vec<Message> {
        let target_id = PlayerId(i64::from(player_id));
        let target = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(requester)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để xem thông tin người chơi khác");
            };
            sessions
                .session_for_player(target_id)
                .and_then(|target_session| match sessions.get(&target_session) {
                    Some(SessionState::Active(target))
                        if !nro_domain::is_home_map(requester.map_id)
                            && target.map_id == requester.map_id
                            && target.zone_id == requester.zone_id =>
                    {
                        Some(target.as_ref().clone())
                    }
                    _ => None,
                })
        };
        let Some(target) = target else {
            return Self::notice("Người chơi đó không còn ở khu này");
        };
        let menu = match encode_player_menu(&self.catalog(), &target) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "player_menu", &error),
        };
        let submenu = match encode_player_submenu() {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "player_submenu", &error),
        };
        vec![menu, submenu]
    }

    pub(crate) fn online_player_snapshot(&self, player_id: PlayerId) -> Option<PlayerSnapshot> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let session_id = sessions.session_for_player(player_id)?;
        match sessions.get(&session_id) {
            Some(SessionState::Active(player)) => Some(player.as_ref().clone()),
            _ => None,
        }
    }

    pub(crate) fn online_social_contact(&self, player_id: PlayerId) -> Option<SocialContact> {
        let player = self.online_player_snapshot(player_id)?;
        social_contact_from_player(&self.catalog(), &player).ok()
    }

    pub(crate) fn commit_social_snapshot(
        &self,
        session_id: u64,
        expected: &PlayerSnapshot,
        updated: PlayerSnapshot,
    ) -> bool {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(current)) = sessions.get_mut(&session_id) else {
            return false;
        };
        if current.as_ref() != expected {
            return false;
        }
        debug_assert_eq!(updated.id, expected.id);
        debug_assert_eq!(updated.map_id, expected.map_id);
        debug_assert_eq!(updated.zone_id, expected.zone_id);
        **current = updated;
        true
    }

    pub(crate) fn social_error_notice(error: SocialMutationError) -> Vec<Message> {
        let notice = match error {
            SocialMutationError::DuplicateFriend => "Đã có trong danh sách bạn bè",
            SocialMutationError::FriendNotFound => "Người chơi không có trong danh sách bạn bè",
            SocialMutationError::TargetOffline => {
                "Không tìm thấy người chơi hoặc người chơi đang ngoại tuyến, vui lòng thử lại sau"
            }
            SocialMutationError::ListFull => "Danh sách liên hệ đã đầy",
            SocialMutationError::SelfTarget => "Không thể chọn chính mình",
            SocialMutationError::DuplicateEnemy => "Người chơi đã có trong danh sách kẻ thù",
            SocialMutationError::EnemyNotFound
            | SocialMutationError::InvalidPlayer
            | SocialMutationError::InvalidTargetId
            | SocialMutationError::TargetMismatch
            | SocialMutationError::InvalidTarget => "Không thể thực hiện",
        };
        Self::notice(notice)
    }

    pub(crate) fn handle_friend_request(
        &self,
        session: SessionContext,
        request: FriendRequest,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập để sử dụng danh sách bạn bè");
        };
        match request {
            FriendRequest::OpenList => {
                let contacts: std::collections::HashMap<PlayerId, Option<SocialContact>> = {
                    let sessions = self.sessions.lock().expect("session state poisoned");
                    player
                        .friends
                        .iter()
                        .map(|c| {
                            let contact = sessions.session_for_player(c.id).and_then(|sid| {
                                match sessions.get(&sid) {
                                    Some(SessionState::Active(p)) => {
                                        social_contact_from_player(&self.catalog(), p.as_ref()).ok()
                                    }
                                    _ => None,
                                }
                            });
                            (c.id, contact)
                        })
                        .collect()
                };
                match encode_friend_list(&player, |id| contacts.get(&id).cloned().flatten()) {
                    Ok(message) => vec![message],
                    Err(error) => Self::protocol_failure(session, "friend_list", &error),
                }
            }
            FriendRequest::MakeFriend { target_id } => {
                let target = self.online_player_snapshot(target_id);
                if let Err(error) = validate_make_friend(&player, target_id, target.as_ref()) {
                    return Self::social_error_notice(error);
                }
                let target = target.expect("validated online friend target");
                let title = if player.friends.len() >= 5 {
                    format!(
                        "Bạn có muốn kết bạn với {} với phí là 5 ngọc ?",
                        target.name
                    )
                } else {
                    format!("Bạn có muốn kết bạn với {} ?", target.name)
                };
                let message = match encode_npc_menu(
                    NpcTemplateId(SOCIAL_MENU_NPC_ID),
                    &title,
                    ["Đồng ý", "Từ chối"],
                ) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "make_friend_menu", &error);
                    }
                };
                self.open_npc_menus
                    .lock()
                    .expect("NPC menu registry poisoned")
                    .insert(
                        session.id,
                        OpenNpcMenu {
                            map: player.map_id,
                            npc: NpcTemplateId(SOCIAL_MENU_NPC_ID),
                            context: OpenNpcMenuContext::MakeFriend(target_id),
                        },
                    );
                vec![message]
            }
            FriendRequest::RemoveFriend { target_id } => {
                let before = player.as_ref().clone();
                let mut updated = before.clone();
                let removed = match remove_friend(&mut updated, target_id) {
                    Ok(removed) => removed,
                    Err(error) => return Self::social_error_notice(error),
                };
                let acknowledgement = match encode_friend_removed(target_id) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "friend_removed", &error);
                    }
                };
                if !self.commit_social_snapshot(session.id, &before, updated) {
                    return Self::notice("Danh sách bạn bè đã thay đổi, vui lòng thử lại");
                }
                let mut responses = vec![acknowledgement];
                responses.extend(Self::notice(&format!(
                    "Đã xóa thành công {} khỏi danh sách bạn",
                    removed.name
                )));
                responses
            }
        }
    }

    pub(crate) fn handle_make_friend_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        target_id: PlayerId,
        selection: usize,
    ) -> Vec<Message> {
        if selection == 1 {
            return Vec::new();
        }
        if selection != 0 {
            return Self::notice("Chức năng bạn bè đã chọn không hợp lệ");
        }
        let target = self.online_player_snapshot(target_id);
        let before = player.clone();
        let mut updated = before.clone();
        if let Err(error) = accept_friend(&self.catalog(), &mut updated, target_id, target.as_ref())
        {
            return Self::social_error_notice(error);
        }
        if !self.commit_social_snapshot(session.id, &before, updated) {
            return Self::notice("Danh sách bạn bè đã thay đổi, vui lòng thử lại");
        }
        Self::notice("Kết bạn thành công")
    }

    pub(crate) fn handle_enemy_request(
        &self,
        session: SessionContext,
        request: EnemyRequest,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập để sử dụng danh sách kẻ thù");
        };
        match request {
            EnemyRequest::OpenList => {
                let contacts: std::collections::HashMap<PlayerId, Option<SocialContact>> = {
                    let sessions = self.sessions.lock().expect("session state poisoned");
                    player
                        .enemies
                        .iter()
                        .map(|c| {
                            let contact = sessions.session_for_player(c.id).and_then(|sid| {
                                match sessions.get(&sid) {
                                    Some(SessionState::Active(p)) => {
                                        social_contact_from_player(&self.catalog(), p.as_ref()).ok()
                                    }
                                    _ => None,
                                }
                            });
                            (c.id, contact)
                        })
                        .collect()
                };
                match encode_enemy_list(&player, |id| contacts.get(&id).cloned().flatten()) {
                    Ok(message) => vec![message],
                    Err(error) => Self::protocol_failure(session, "enemy_list", &error),
                }
            }
            EnemyRequest::Revenge { target_id } => {
                let target = self.online_player_snapshot(target_id);
                if let Err(error) = validate_revenge(&player, target_id, target.as_ref()) {
                    return Self::social_error_notice(error);
                }
                let message = match encode_npc_menu(
                    NpcTemplateId(SOCIAL_MENU_NPC_ID),
                    "Bạn muốn đến ngay chỗ hắn, phí là 1 ngọc\nvà được tìm thoải mái trong 5 phút nhé",
                    ["Đồng ý", "Từ chối"],
                ) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "revenge_menu", &error);
                    }
                };
                self.open_npc_menus
                    .lock()
                    .expect("NPC menu registry poisoned")
                    .insert(
                        session.id,
                        OpenNpcMenu {
                            map: player.map_id,
                            npc: NpcTemplateId(SOCIAL_MENU_NPC_ID),
                            context: OpenNpcMenuContext::Revenge(target_id),
                        },
                    );
                vec![message]
            }
            EnemyRequest::RemoveEnemy { target_id } => {
                let before = player.as_ref().clone();
                let mut updated = before.clone();
                if let Err(error) = remove_enemy(&mut updated, target_id) {
                    return Self::social_error_notice(error);
                }
                let refreshed = match encode_enemy_list(&updated, |id| {
                    self.online_social_contact(id)
                }) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "enemy_list_after_remove", &error);
                    }
                };
                if !self.commit_social_snapshot(session.id, &before, updated) {
                    return Self::notice("Danh sách kẻ thù đã thay đổi, vui lòng thử lại");
                }
                vec![refreshed]
            }
        }
    }

    pub(crate) fn handle_revenge_confirmation(
        &self,
        _session: SessionContext,
        player: &PlayerSnapshot,
        target_id: PlayerId,
        selection: usize,
    ) -> Vec<Message> {
        let mut responses = vec![encode_enemy_wait_closed()];
        if selection == 1 {
            return responses;
        }
        if selection != 0 {
            responses.extend(Self::notice("Lựa chọn trả thù không hợp lệ"));
            return responses;
        }
        let target = self.online_player_snapshot(target_id);
        if let Err(error) = validate_revenge(player, target_id, target.as_ref()) {
            responses.extend(Self::social_error_notice(error));
            return responses;
        }
        responses.extend(Self::notice(
            "Chưa hỗ trợ dịch chuyển trả thù; bạn không bị trừ ngọc",
        ));
        responses
    }
}
