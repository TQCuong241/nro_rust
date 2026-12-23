use super::{
    ActiveShenron, BLACK_BALL_FIRST_ITEM, BLACK_BALL_FIRST_MAP, BLACK_BALL_PICK_SECOND,
    BLACK_BALL_REPICK_DELAY_MS, BlackBallHolder, BlackBallPhase, CAPSULE_BUNDLE_TEMPLATE_ID,
    CAPSULE_SPECIAL_TEMPLATE_ID, CapsuleMapChoice, OpenNpcMenu, OpenNpcMenuContext,
    PendingTimedItemExpiry, RuntimeHandler, SHENRON_ONE_STAR_WISHES_FIRST,
    SHENRON_ONE_STAR_WISHES_SECOND, SHENRON_PUMPKIN_STAR, SHENRON_PUMPKIN_WISHES,
    SHENRON_THREE_STAR_WISHES, SHENRON_TUTORIAL, SHENRON_TWO_STAR_WISHES, SHENRON_WISH_TIMEOUT_MS,
    SOCIAL_MENU_NPC_ID, SessionPlayerOwner, SessionState, TIME_RING_TEMPLATE_ID,
    TIME_RING_TRANSPORT_SECONDS, TIME_RING_TRANSPORT_TYPE, TimedItemStateKey, add_shenron_power,
    black_ball_clock, black_ball_default_flag, black_ball_seconds_until,
    capsule_destination_is_restricted, capsule_return_is_allowed, discard_is_restricted_map,
    format_java_money, gender_code, is_black_ball_item, is_black_ball_map, is_mabu_egg_home_map,
    pea_cooldown_active, reroll_shenron_pet_skills, reserve_item_pick, seeded_range_i32,
    shenron_wish_label, unix_time_millis, unix_time_nanos, update_live_ranking_stats,
    upgrade_shenron_glove,
};
use crate::boss_rewards::{RewardRng, special_pet};
use crate::logging::{self, Level};
use nro_domain::santa_consumables::{
    CRYSTAL_CAPSULE_TEMPLATE_ID, PUMPKIN_CAPSULE_TEMPLATE_ID, PUMPKIN_DRAGON_BALL_FIRST_ID,
    PUMPKIN_DRAGON_BALL_LAST_ID, TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
};
use nro_domain::{
    CAPSULE_2_TEMPLATE_ID, Gender, InventoryItem, ItemOption, ItemTemplateId, LegacyItemTimeEffect,
    MapId, NpcTemplateId, PetStatus, PlayerId, PlayerSnapshot, Position, SENZU_BEAN_11_ICON_ID,
    SENZU_BEAN_11_TEMPLATE_ID, TrainingArmorLocation, Wallet, ZoneId,
};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    BagItemSelection, EconomyService, GOLD_BAR_TEMPLATE_ID, GOLD_PER_BAR, GoldBarUseAmount,
    ItemTransferKind, KRAI_CAPSULE_TEMPLATE_ID, MYSTERIOUS_CAPSULE_TEMPLATE_ID,
    MapItemPickupOutcome, MapItemPlayerUpdate, PlayerItemContainer, SantaConsumableOutcome,
    ServiceError, TargetedMessage, TaskProgressUpdate, advance_get_item_box_task, bean_pack_reward,
    begin_porata_fusion, begin_porata2_fusion, change_normal_pet, consume_generic_bag_item,
    consume_pet_senzu_bean, deliver_map_item, discard_item, discard_item_name,
    encode_auto_training_status, encode_call_dragon_appear, encode_call_dragon_depart,
    encode_capsule_map_list, encode_currency, encode_flag_bag,
    encode_flag_bag_value, encode_fusion_effect, encode_have_pet, encode_intrinsic_info,
    encode_item_action_confirmation, encode_item_bag_update, encode_item_body_update,
    encode_item_box_update, encode_item_time, encode_mabu_egg_status, encode_main_task,
    encode_map_item_pickup, encode_next_sub_task, encode_notice, encode_npc_menu,
    encode_open_item_box, encode_open_item_effect, encode_pet_ate_bean, encode_pet_detail,
    encode_pet_follow, encode_pet_information, encode_player_appearance, encode_player_effect,
    encode_player_hp, encode_player_mp, encode_player_speed, encode_player_stamina,
    encode_player_stats, encode_power_potential_gain, encode_remove_player_effect,
    encode_skill_book_result, encode_supported_item_times, encode_time_transport, encode_zone_chat,
    equip_fragment_item, equipped_pet_follow, equipped_player_effects, finish_pet_fusion,
    fragment_slot_for_template, fragment_slot_name, is_random_reward_box_template,
    is_timed_item_template, learn_skill_book, open_activation_set_box, open_bean_pack,
    open_divine_set_box, open_divine_skh_choice_capsule, open_krai_capsule, open_mysterious_capsule,
    open_pet_skill_replacement_box, open_random_reward_box, pet_skill_book_index,
    pet_skill_replacement_index, place_satellite_bag_item, replace_pet_skill,
    selected_bag_item_slot, selected_bag_item_template_id, selected_bag_item_type,
    toggle_auto_training, transfer_item, upgrade_pet_skill, use_bag_item, use_gold_bars,
    use_santa_consumable, use_super_divine_water, use_timed_bag_item,
};
use nro_world::{WorldCommand, WorldError, WorldResponse, ZoneKey};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

impl RuntimeHandler {
    pub(crate) fn handle_item_transfer(
        &self,
        session: SessionContext,
        transfer_type: i8,
        slot: i8,
    ) -> Vec<Message> {
        let Ok(kind) = ItemTransferKind::try_from(transfer_type) else {
            return Self::notice("Thao tác vật phẩm đã được xử lý");
        };
        let Ok(slot) = usize::try_from(slot) else {
            return Vec::new();
        };
        if kind == ItemTransferKind::BagToBody {
            let (owner, current) = {
                let sessions = self.sessions.lock().expect("session state poisoned");
                let Some(owner) = sessions.current_owner_for_session(session.id) else {
                    return Vec::new();
                };
                let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                    return Vec::new();
                };
                (owner, player.as_ref().clone())
            };
            return self.handle_owner_equipment_transfer(session, &owner, &current, slot);
        }
        self.handle_item_transfer_kind(session, kind, slot, false)
    }

    pub(crate) fn handle_pick_map_item(
        &self,
        session: SessionContext,
        item_id: i16,
    ) -> Vec<Message> {
        self.pick_map_item(session, item_id, true)
    }

    pub(crate) fn pick_map_item(
        &self,
        session: SessionContext,
        item_id: i16,
        enforce_cooldown: bool,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Vec::new();
        };
        if player.hp <= 0 {
            return Vec::new();
        }
        if enforce_cooldown
            && !reserve_item_pick(
                &mut self
                    .last_item_picks
                    .lock()
                    .expect("map item cooldown registry poisoned"),
                session.id,
                Instant::now(),
            )
        {
            return Vec::new();
        }
        let inspected = match self.world.execute(WorldCommand::InspectMapItem {
            player_id: player.id,
            item_id,
        }) {
            Ok(response) => response,
            Err(nro_world::WorldError::MapItemOwnedByAnotherPlayer(_)) => {
                return Self::notice("Không thể nhặt vật phẩm của người khác");
            }
            Err(
                nro_world::WorldError::MapItemNotFound(_)
                | nro_world::WorldError::MapItemUnpickable(_),
            ) => return Vec::new(),
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "map_item_inspect_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("item_id", item_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Vec::new();
            }
        };
        let Some(item) = inspected.map_items.first() else {
            return Vec::new();
        };
        let now_ms = unix_time_millis();
        let has_attraction_charm = player.charms.active_at(ItemTemplateId(219), now_ms);
        if !has_attraction_charm {
            let dx = (i64::from(player.position.x) - i64::from(item.position.x)).abs();
            let dy = (i64::from(player.position.y) - i64::from(item.position.y)).abs();
            if dx * dx + dy * dy > 250 * 250 {
                return Vec::new();
            }
        }
        if is_black_ball_item(item.template_id) {
            return self.pick_black_ball_item(session, &player, item_id, item);
        }

        let owner = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            let Some(SessionState::Active(current)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            if current.id != player.id
                || current.map_id != player.map_id
                || current.zone_id != player.zone_id
            {
                return Vec::new();
            }
            let mut candidate = current.as_ref().clone();
            match deliver_map_item(&self.catalog(), &mut candidate, item, now_ms) {
                Ok(_) => {}
                Err(error) => return Self::notice(&error.to_string()),
            }
            owner
        };

        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        let claim = nro_world::MapItemClaim::default();
        match self.execute_player_action(
            &owner,
            WorldCommand::ClaimMapItem {
                player_id: player.id,
                zone,
                expected: item.clone(),
                claim: claim.clone(),
            },
        ) {
            Ok(_) => {}
            Err(
                nro_world::WorldError::MapItemNotFound(_)
                | nro_world::WorldError::MapItemOwnedByAnotherPlayer(_)
                | nro_world::WorldError::MapItemUnpickable(_),
            ) => return Vec::new(),
            Err(error) => {
                claim.cancel();
                logging::event(
                    Level::Warn,
                    "world",
                    "map_item_pick_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("item_id", item_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Vec::new();
            }
        }
        match self.deliver_claimed_map_item(&owner, zone, &claim) {
            Some(Ok((updated, outcome, delivered, daily_completed))) => {
                let mut messages = self.map_item_pick_messages(session, &updated, outcome, &delivered);
                if daily_completed {
                    messages.extend(Self::notice(
                        "Đã xong nhiệm vụ hàng ngày. Hãy gặp Bò Mộng để nhận thưởng.",
                    ));
                }
                messages
            }
            Some(Err(error)) => Self::notice(&error),
            None => Vec::new(),
        }
    }

    pub(super) fn deliver_claimed_map_item(
        &self,
        owner: &SessionPlayerOwner,
        zone: ZoneKey,
        claim: &nro_world::MapItemClaim,
    ) -> Option<Result<(PlayerSnapshot, MapItemPickupOutcome, nro_world::MapItem, bool), String>> {
        claim.deliver(|item| {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if sessions
                .current_owner_for_session(owner.session_id)
                .as_ref()
                != Some(owner)
            {
                return Err("Phiên nhặt vật phẩm đã thay đổi".to_owned());
            }
            let Some(SessionState::Active(current)) = sessions.get_mut(&owner.session_id) else {
                return Err("Phiên nhặt vật phẩm đã kết thúc".to_owned());
            };
            let now_ms = unix_time_millis();
            let dx = i64::from(current.position.x) - i64::from(item.position.x);
            let dy = i64::from(current.position.y) - i64::from(item.position.y);
            if current.hp <= 0
                || current.map_id != zone.map_id
                || current.zone_id != zone.zone_id
                || (!current.charms.active_at(ItemTemplateId(219), now_ms)
                    && dx * dx + dy * dy > 250 * 250)
            {
                return Err("Không thể nhặt vật phẩm ở vị trí hiện tại".to_owned());
            }
            let mut next = current.as_ref().clone();
            if !self.noel.active(now_ms) && matches!(item.template_id.0,925..=931|1464|1826..=1831){
                return Err("Sự kiện Noel đang đóng.".into())
            }
            if self.noel.active(now_ms) {
                super::noel::pickup(&mut next,item.template_id.0,item.quantity,now_ms)?;
            }
            let outcome = deliver_map_item(&self.catalog(), &mut next, item, now_ms)
                .map_err(|error| error.to_string())?;
            let daily_completed = item.item_type == 9
                && next.item_time.daily_task.record(
                    super::daily_tasks::day_at(now_ms),
                    None,
                    next.gold.saturating_sub(current.gold),
                );
            current.replace_dirty(next.clone());
            Ok((next, outcome, item.clone(), daily_completed))
        })
    }

    fn map_item_pick_messages(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        outcome: MapItemPickupOutcome,
        item: &nro_world::MapItem,
    ) -> Vec<Message> {
        let mut responses = Vec::new();
        match outcome.player_update {
            MapItemPlayerUpdate::None => {}
            MapItemPlayerUpdate::Bag => match encode_item_bag_update(&self.catalog(), player) {
                Ok(message) => responses.push(message),
                Err(error) => {
                    return Self::protocol_failure(session, "map_item_bag_update", &error);
                }
            },
            MapItemPlayerUpdate::Currency => {
                responses.push(encode_currency(player, self.client_version(session.id)));
            }
            MapItemPlayerUpdate::Vitals => {
                if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
                    player_id: player.id,
                    combat: Self::combat_stats(player),
                }) {
                    logging::event(
                        Level::Warn,
                        "world",
                        "map_item_vitals_update_failed",
                        &[
                            ("player_id", player.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                }
                responses.push(encode_player_hp(player));
                responses.push(encode_player_mp(player));
            }
        }
        match encode_map_item_pickup(item) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "map_item_pickup", &error),
        }
        match outcome.task_update {
            TaskProgressUpdate::NoChange => {}
            TaskProgressUpdate::CountUpdated => {
                responses.push(self.task_count_message(player));
            }
            TaskProgressUpdate::NextSubTask => responses.push(encode_next_sub_task()),
            TaskProgressUpdate::NextMainTask => match encode_main_task(&self.catalog(), player) {
                Ok(message) => responses.push(message),
                Err(error) => {
                    return Self::protocol_failure(session, "map_item_task_progress", &error);
                }
            },
        }
        if item.template_id.0 == 78 {
            let client_version = self.client_version(session.id);
            responses.push(encode_flag_bag(&self.catalog(), player, client_version));
            self.broadcast_player_flag_bag(player, client_version);
        }
        if item.template_id.0 == 568
            && is_mabu_egg_home_map(player)
            && let Some(egg) = player.mabu_egg
        {
            responses.push(encode_mabu_egg_status(egg, unix_time_millis()));
        }
        responses.extend(self.personal_drop_update_messages(session, player));
        responses
    }

    pub(crate) fn pick_black_ball_item(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        item_id: i16,
        item: &nro_world::MapItem,
    ) -> Vec<Message> {
        if !is_black_ball_map(player.map_id)
            || item.template_id.0 - BLACK_BALL_FIRST_ITEM != player.map_id.0 - BLACK_BALL_FIRST_MAP
        {
            return Self::notice("Viên Ngọc Sao Đen không thuộc hành tinh này");
        }
        let now_ms = unix_time_millis();
        let clock = black_ball_clock(now_ms);
        match clock.phase {
            BlackBallPhase::Closed => {
                return Self::notice("Đại chiến Sao Đen chưa mở hoặc đã kết thúc");
            }
            BlackBallPhase::WaitingForPickup => {
                return Self::notice(&format!(
                    "Chưa thể nhặt ngọc, hãy đợi thêm {} giây",
                    black_ball_seconds_until(BLACK_BALL_PICK_SECOND, clock)
                ));
            }
            BlackBallPhase::Active => {}
        }
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let state = scheduled.black_ball.zones.entry(zone).or_default();
            if state.finished_day == Some(clock.day) {
                return Self::notice(
                    "Viên ngọc ở khu này đã có chủ, hẹn gặp lại vào đại chiến ngày mai",
                );
            }
            if state.holder.is_some() {
                return Vec::new();
            }
            if now_ms.saturating_sub(state.last_drop_at_ms) < BLACK_BALL_REPICK_DELAY_MS {
                return Self::notice(&format!(
                    "Ngọc vừa rơi, hãy đợi thêm {} giây",
                    BLACK_BALL_REPICK_DELAY_MS
                        .saturating_sub(now_ms.saturating_sub(state.last_drop_at_ms))
                        .div_ceil(1_000)
                ));
            }
            state.holder = Some(BlackBallHolder {
                session_id: session.id,
                player_id: player.id,
                clan_id: player.clan_id,
                template_id: item.template_id,
                held_since_ms: now_ms,
                last_notice_ms: now_ms,
                position: player.position,
            });
        }

        let picked = match self.world.execute(WorldCommand::PickMapItem {
            player_id: player.id,
            item_id,
        }) {
            Ok(response) => response,
            Err(error) => {
                if let Some(state) = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .black_ball
                    .zones
                    .get_mut(&zone)
                    && state
                        .holder
                        .is_some_and(|holder| holder.player_id == player.id)
                {
                    state.holder = None;
                }
                logging::event(
                    Level::Warn,
                    "black_ball",
                    "pickup_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Vec::new();
            }
        };
        self.dispatch_world_updates(picked.updates);
        self.set_black_ball_zone_flags(zone, player.id, player.clan_id, true);
        self.broadcast_black_ball_bag(player, true);
        let mut messages = match encode_map_item_pickup(item) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "black_ball_pickup", &error),
        };
        messages.extend(Self::notice(
            "Đã nhặt Ngọc Rồng Sao Đen. Hãy giữ liên tục 5 phút; rời bản đồ hoặc bị hạ sẽ làm rơi ngọc!",
        ));
        messages
    }

    pub(crate) fn update_black_ball_holder_position(
        &self,
        player_id: PlayerId,
        position: Position,
    ) {
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        for state in scheduled.black_ball.zones.values_mut() {
            if let Some(holder) = state.holder.as_mut()
                && holder.player_id == player_id
            {
                holder.position = position;
                break;
            }
        }
    }

    pub(crate) fn drop_black_ball_for_player(
        &self,
        player_id: PlayerId,
        notice: Option<&str>,
    ) -> bool {
        let now_ms = unix_time_millis();
        let removed = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let found = scheduled.black_ball.zones.iter_mut().find(|(_, state)| {
                state
                    .holder
                    .is_some_and(|holder| holder.player_id == player_id)
            });
            let Some((zone, state)) = found else {
                return false;
            };
            let holder = state.holder.take().expect("holder was checked above");
            state.last_drop_at_ms = now_ms;
            (*zone, holder)
        };

        let (zone, holder) = removed;
        match self.world.execute(WorldCommand::DropMapItem {
            zone,
            template_id: holder.template_id,
            quantity: 1,
            position: holder.position,
            owner: None,
            options: Vec::new(),
        }) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                let mut scheduled = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned");
                let state = scheduled.black_ball.zones.entry(zone).or_default();
                if state.holder.is_none() {
                    state.holder = Some(holder);
                }
                logging::event(
                    Level::Error,
                    "black_ball",
                    "drop_failed",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return false;
            }
        }
        self.set_black_ball_zone_flags(zone, holder.player_id, holder.clan_id, false);
        if let Some(player) = self.online_player_snapshot(player_id) {
            self.broadcast_black_ball_bag(&player, false);
        }
        if let Some(text) = notice {
            self.send_session_messages(
                holder.session_id,
                Self::notice(text),
                "black_ball_drop_notice_rejected",
            );
        }
        true
    }

    pub(crate) fn broadcast_black_ball_bag(&self, player: &PlayerSnapshot, carrying: bool) {
        let session_id = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .session_for_player(player.id);
        let own_message = if carrying {
            encode_flag_bag_value(player.id, 31)
        } else {
            encode_flag_bag(
                &self.catalog(),
                player,
                session_id.map_or(0, |session_id| self.client_version(session_id)),
            )
        };
        if let Some(session_id) = session_id {
            self.send_session_messages(
                session_id,
                vec![own_message.clone()],
                "black_ball_flag_bag_self_rejected",
            );
        }
        let recipients = self.visible_player_ids(player);
        if !recipients.is_empty() {
            self.dispatch_targeted(vec![TargetedMessage {
                recipients,
                message: own_message,
            }]);
        }
    }

    pub(crate) fn set_black_ball_zone_flags(
        &self,
        zone: ZoneKey,
        holder_id: PlayerId,
        clan_id: Option<nro_domain::ClanId>,
        carrying: bool,
    ) {
        let targets = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .values()
                .filter_map(|state| match state {
                    SessionState::Active(player)
                        if player.id == holder_id
                            || (player.map_id == zone.map_id
                                && player.zone_id == zone.zone_id
                                && clan_id
                                    .is_some_and(|clan_id| player.clan_id == Some(clan_id))) =>
                    {
                        Some(player.id)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for player_id in targets {
            let flag = if carrying {
                8
            } else {
                black_ball_default_flag(player_id)
            };
            if let Ok(response) = self
                .world
                .execute(WorldCommand::UpdatePlayerFlag { player_id, flag })
            {
                self.dispatch_world_response(&response);
            }
        }
    }

    pub(crate) fn assign_black_ball_entry_flag_for(
        &self,
        player_id: PlayerId,
        map_id: MapId,
        zone_id: ZoneId,
        clan_id: Option<nro_domain::ClanId>,
    ) {
        if !is_black_ball_map(map_id) {
            return;
        }
        let zone = ZoneKey { map_id, zone_id };
        let holder = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .black_ball
            .zones
            .get(&zone)
            .and_then(|state| state.holder);
        let flag = holder
            .filter(|holder| {
                holder.player_id == player_id
                    || holder
                        .clan_id
                        .is_some_and(|h_clan_id| clan_id == Some(h_clan_id))
            })
            .map_or_else(|| black_ball_default_flag(player_id), |_| 8);
        if let Ok(response) = self
            .world
            .execute(WorldCommand::UpdatePlayerFlag { player_id, flag })
        {
            self.dispatch_world_response(&response);
        }
    }

    pub(crate) fn assign_black_ball_entry_flag(&self, player: &PlayerSnapshot) {
        self.assign_black_ball_entry_flag_for(
            player.id,
            player.map_id,
            player.zone_id,
            player.clan_id,
        );
    }

    pub(crate) fn handle_item_transfer_kind(
        &self,
        session: SessionContext,
        kind: ItemTransferKind,
        slot: usize,
        sync_equipped_effects: bool,
    ) -> Vec<Message> {
        if kind == ItemTransferKind::BagToPetBody {
            let (owner, current) = {
                let sessions = self.sessions.lock().expect("session state poisoned");
                let Some(owner) = sessions.current_owner_for_session(session.id) else {
                    return Vec::new();
                };
                let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                    return Vec::new();
                };
                (owner, player.as_ref().clone())
            };
            return self.handle_pet_equipment_transfer(session, &owner, &current, slot);
        }
        if matches!(kind, ItemTransferKind::BagToBody) {
            let selected_template = {
                let sessions = self.sessions.lock().expect("session state poisoned");
                sessions.get(&session.id).and_then(|s| match s {
                    SessionState::Active(p) => {
                        let Ok(slot_u16) = u16::try_from(slot) else {
                            return None;
                        };
                        p.inventory
                            .iter()
                            .find(|i| i.slot == slot_u16)
                            .map(|i| i.template_id)
                    }
                    _ => None,
                })
            };
            if let Some(template_id) = selected_template {
                if matches!(template_id.0, 401 | 2026) {
                    let Ok(slot_i8) = i8::try_from(slot) else {
                        return Vec::new();
                    };
                    return self.handle_bag_item_use(session, slot_i8, Some(template_id.0), false);
                }
            }
        }
        let (
            player,
            parent_projection,
            outcome,
            previous_effects,
            previous_pet_follow,
            previous_companion,
            previous_aura,
            previous_pet_aura,
            task_update,
        ) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi di chuyển vật phẩm");
            };
            let previous_effects = equipped_player_effects(&self.catalog(), player);
            let previous_pet_follow = equipped_pet_follow(&self.catalog(), player);
            let previous_companion = self.world_companion(player);
            let previous_aura = nro_services::encode_player_aura(&self.catalog(), player);
            let previous_pet_aura = player
                .pet
                .as_ref()
                .map(|pet| nro_services::encode_pet_aura(player.id, pet));
            let selected_target_slot =
                matches!(kind, ItemTransferKind::BagToBody | ItemTransferKind::BagToPetBody)
                    .then(|| {
                        player
                            .inventory
                            .iter()
                            .find(|item| usize::from(item.slot) == slot)
                            .and_then(|item| {
                                self.catalog()
                                    .items
                                    .get(&item.template_id)
                                    .map(|template| template.item_type)
                            })
                            .and_then(|item_type| match item_type {
                                0..=5 => usize::try_from(item_type).ok(),
                                32 => Some(6),
                                21 => Some(7),
                                11 => Some(8),
                                23 | 24 => Some(9),
                                35 => Some(10),
                                99 => Some(11),
                                98 => Some(12),
                                _ => None,
                            })
                    })
                    .flatten();
            let mut outcome =
                match transfer_item(&self.catalog(), player, kind, slot, unix_time_millis()) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            if let Some(target_slot) = selected_target_slot {
                let equipped_item = match kind {
                    ItemTransferKind::BagToBody => player
                        .equipment
                        .iter_mut()
                        .find(|it| usize::from(it.slot) == target_slot),
                    ItemTransferKind::BagToPetBody => player.pet.as_mut().and_then(|pet| {
                        pet.equipment
                            .iter_mut()
                            .find(|it| usize::from(it.slot) == target_slot)
                    }),
                    _ => None,
                };
                if let Some(item) = equipped_item
                    && nro_services::test_game::roll_costume_hidden_options(
                        item,
                        self.next_drop_entropy(),
                    )
                {
                    if kind == ItemTransferKind::BagToBody {
                        outcome.body_changed = true;
                    } else {
                        outcome.pet_body_changed = true;
                    }
                }
            }
            let task_update = self.apply_get_item_box_task(player, kind);
            let parent_projection = player.as_ref().clone();
            player.setup_clothes();
            if let Some(pet) = &mut player.pet {
                pet.setup_clothes();
            }
            player.refresh_derived_vitals_at(unix_time_millis());
            (
                player.as_ref().clone(),
                parent_projection,
                outcome,
                previous_effects,
                previous_pet_follow,
                previous_companion,
                previous_aura,
                previous_pet_aura,
                task_update,
            )
        };

        let current_companion = self.world_companion(&player);
        self.sync_companion_transition(previous_companion, current_companion);
        let current_effects = equipped_player_effects(&self.catalog(), &player);
        let current_pet_follow = equipped_pet_follow(&self.catalog(), &player);
        let removed_effects: Vec<_> = previous_effects
            .iter()
            .filter(|effect| !current_effects.contains(effect))
            .map(|(effect_id, _)| encode_remove_player_effect(player.id, *effect_id))
            .collect();
        self.broadcast_player_effect_messages(&player, &removed_effects);
        let mut responses = removed_effects;
        if previous_pet_follow != current_pet_follow && current_pet_follow.is_none() {
            let message = encode_pet_follow(player.id, None);
            self.broadcast_pet_follow_state(&player, None);
            responses.push(message);
        }
        if outcome.bag_changed {
            match encode_item_bag_update(&self.catalog(), &player) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "item_bag_update", &error),
            }
        }
        if outcome.body_changed
            && let Err(error) =
                self.append_body_transfer_messages(&parent_projection, &mut responses)
        {
            return Self::protocol_failure(session, "item_body_update", &error);
        }
        let client_version = self.client_version(session.id);
        if outcome.pet_body_changed
            && let Err(error) = self.append_pet_transfer_messages(
                &parent_projection,
                client_version,
                &mut responses,
            )
        {
            return Self::protocol_failure(session, "pet_transfer_update", &error);
        }
        if outcome.body_changed || outcome.pet_body_changed {
            let aura = nro_services::encode_player_aura(&self.catalog(), &player);
            if aura != previous_aura {
                responses.push(aura);
            }
        }
        if outcome.pet_body_changed
            && let Some(pet) = &player.pet
        {
            let aura = nro_services::encode_pet_aura(player.id, pet);
            if previous_pet_aura.as_ref() != Some(&aura) {
                self.broadcast_player_effect_messages(&player, std::slice::from_ref(&aura));
                responses.push(aura);
            }
        }
        if outcome.box_changed {
            match encode_item_box_update(&self.catalog(), &player) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "item_box_update", &error),
            }
            responses.push(encode_open_item_box());
        }
        responses.extend(self.task_progress_messages(
            session,
            &player,
            task_update,
            "get_item_box_task_progress",
        ));
        responses.push(encode_flag_bag(&self.catalog(), &player, client_version));
        self.broadcast_player_flag_bag(&player, client_version);
        self.sync_player_equipment_combat(&player);
        if outcome.pet_body_changed
            && let Some(pet) = self.world_pet(&player)
        {
            match self.world.execute(WorldCommand::SyncPet {
                master_id: player.id,
                sync: pet.sync_state(),
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => logging::event(
                    Level::Warn,
                    "pet",
                    "public_transfer_pet_sync_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        responses.extend([
            encode_player_stats(&player),
            encode_player_speed(player.id, player.movement_speed()),
        ]);
        if sync_equipped_effects {
            let effect_messages: Vec<_> = current_effects
                .iter()
                .map(|(effect_id, layer)| encode_player_effect(player.id, *effect_id, *layer))
                .collect();
            self.broadcast_player_effect_messages(&player, &effect_messages);
            responses.extend(effect_messages);
        }
        if previous_pet_follow != current_pet_follow
            && let Some(small_id) = current_pet_follow
        {
            let message = encode_pet_follow(player.id, Some(small_id));
            self.broadcast_pet_follow_state(&player, Some(small_id));
            responses.push(message);
        }
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn append_pet_transfer_messages(
        &self,
        player: &PlayerSnapshot,
        client_version: u16,
        responses: &mut Vec<Message>,
    ) -> Result<(), ServiceError> {
        self.sync_pet_combat_state(player);
        if let Some(world_pet) = self.world_pet(player) {
            match self.world.execute(WorldCommand::SyncPet {
                master_id: world_pet.master_id,
                sync: world_pet.sync_state(),
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => logging::event(
                    Level::Warn,
                    "pet",
                    "pet_equipment_world_sync_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        responses.push(encode_item_body_update(&self.catalog(), player)?);
        responses.push(encode_player_stats(player));
        let pet = player
            .pet
            .as_ref()
            .ok_or(ServiceError::InvalidState("Đệ tử hiện không khả dụng"))?;
        responses.push(encode_pet_detail(&self.catalog(), pet, client_version)?);
        responses.push(encode_player_appearance(&self.catalog(), player));
        self.broadcast_player_appearance(player);
        Ok(())
    }

    fn append_body_transfer_messages(
        &self,
        player: &PlayerSnapshot,
        responses: &mut Vec<Message>,
    ) -> Result<(), ServiceError> {
        self.sync_player_equipment_combat(player);
        responses.push(encode_item_body_update(&self.catalog(), player)?);
        responses.push(encode_player_stats(player));
        responses.push(encode_player_appearance(&self.catalog(), player));
        self.broadcast_player_appearance(player);
        Ok(())
    }

    pub(super) fn sync_player_equipment_combat(&self, player: &PlayerSnapshot) {
        self.sync_pet_combat_state(player);
        let now_ms = unix_time_millis();
        if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(player),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "equipment_stats_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Err(error) = self.world.execute(WorldCommand::UpdatePlayerCombatState {
            player_id: player.id,
            effects: Self::combat_effects(player, now_ms),
            stamina: player.stamina,
        }) {
            logging::event(
                Level::Warn,
                "world",
                "equipment_effects_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Err(error) = self.world.execute(WorldCommand::UpdatePlayerTechnique {
            player_id: player.id,
            technique: player.combat_technique_bonuses_at(unix_time_millis()),
            core: player.intrinsic.technique.core,
            activation_sets: player.activation_set_bonuses(),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "equipment_technique_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
    }

    pub(crate) fn apply_get_item_box_task(
        &self,
        player: &mut PlayerSnapshot,
        kind: ItemTransferKind,
    ) -> TaskProgressUpdate {
        if kind != ItemTransferKind::BoxToBodyOrBag {
            return TaskProgressUpdate::NoChange;
        }
        match advance_get_item_box_task(&self.catalog(), player, unix_time_millis()) {
            Ok(update) => update,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "task",
                    "get_item_box_progress_rejected",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                TaskProgressUpdate::NoChange
            }
        }
    }

    pub(crate) fn handle_item_action(
        &self,
        session: SessionContext,
        action: i8,
        container: i8,
        slot: i8,
        template_id: Option<i16>,
    ) -> Vec<Message> {
        match action {
            0 => self.handle_bag_item_use(session, slot, template_id, false),
            3 => self.handle_bag_item_use(session, slot, template_id, true),
            1 => self.handle_discard_confirmation(session, container, slot),
            2 => self.handle_discard_item(session, container, slot),
            _ => Self::notice("Thao tác vật phẩm đã được xử lý"),
        }
    }

    pub(crate) fn handle_bag_item_use(
        &self,
        session: SessionContext,
        slot: i8,
        template_id: Option<i16>,
        confirmed: bool,
    ) -> Vec<Message> {
        let selection = match (slot, template_id) {
            (-1, Some(template_id)) => {
                BagItemSelection::Template(nro_domain::ItemTemplateId(template_id))
            }
            (-1, None) => return Vec::new(),
            (slot, _) => {
                let Ok(slot) = usize::try_from(slot) else {
                    return Vec::new();
                };
                BagItemSelection::Slot(slot)
            }
        };
        let (current, owner) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let owner = sessions.current_owner_for_session(session.id);
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            player.refresh_magic_tree_at(unix_time_millis());
            (player.player.clone(), owner)
        };
        let selected_template_id = match selected_bag_item_template_id(&current, selection) {
            Ok(template_id) => template_id,
            Err(nro_services::ItemUseError::EmptySlot) => return Vec::new(),
            Err(error) => return Self::notice(&error.to_string()),
        };
        let selected_type = selected_bag_item_type(&self.catalog(), &current, selection).ok();
        if selected_type == Some(22) {
            return if confirmed {
                self.handle_satellite_placement(session, selection)
            } else {
                self.handle_satellite_confirmation(session, &current, selection)
            };
        }
        if let Some(response) = self.handle_non_consumable_bag_item(
            session,
            owner.as_ref(),
            &current,
            selection,
            selected_template_id,
        ) {
            return response;
        }
        self.handle_consumable_bag_item_use(session, selection, selected_type == Some(6))
    }

    fn handle_satellite_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let satellite_count = self
            .world
            .execute(WorldCommand::ListMapItems {
                player_id: player.id,
            })
            .map(|response| {
                response
                    .map_items
                    .iter()
                    .filter(|item| item.item_type == 22)
                    .count()
            });
        match satellite_count {
            Ok(3..) => return Self::notice("Mỗi bản đồ chỉ đặt được 3 Vệ Tinh"),
            Ok(_) => {}
            Err(error) => return Self::notice(&error.to_string()),
        }
        let Some(slot) = selected_bag_item_slot(player, selection)
            .ok()
            .and_then(|slot| i8::try_from(slot).ok())
        else {
            return Vec::new();
        };
        let template_id = match selected_bag_item_template_id(player, selection) {
            Ok(template_id) => template_id,
            Err(error) => return Self::notice(&error.to_string()),
        };
        let catalog = self.catalog();
        let Some(template) = catalog.items.get(&template_id) else {
            return Self::notice("Không tìm thấy dữ liệu vật phẩm vệ tinh");
        };
        let text = format!("Bạn chắc muốn dùng\n{} ?", template.name);
        match encode_item_action_confirmation(0, 1, slot, &text) {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(session, "satellite_confirmation", &error),
        }
    }

    fn handle_satellite_placement(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, response) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let previous = player.as_ref().clone();
            let outcome = match place_satellite_bag_item(
                &self.catalog(),
                player,
                selection,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let response = match self.world.execute(WorldCommand::PlaceSatellite {
                player_id: player.id,
                template_id: outcome.template_id,
                options: outcome.options,
            }) {
                Ok(response) => response,
                Err(error) => {
                    **player = previous;
                    return match error {
                        WorldError::SatelliteLimitReached(_) => {
                            Self::notice("Mỗi bản đồ chỉ đặt được 3 Vệ Tinh")
                        }
                        _ => Self::notice(&error.to_string()),
                    };
                }
            };
            (player.as_ref().clone(), response)
        };

        self.dispatch_world_response(&response);
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "satellite_bag_update", &error),
        };
        let mut responses = vec![bag];
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    #[allow(clippy::too_many_lines)]
    fn handle_non_consumable_bag_item(
        &self,
        session: SessionContext,
        owner: Option<&SessionPlayerOwner>,
        current: &PlayerSnapshot,
        selection: BagItemSelection,
        selected_template_id: nro_domain::ItemTemplateId,
    ) -> Option<Vec<Message>> {
        if (925..=931).contains(&selected_template_id.0){
            return Some(if !self.noel.active(unix_time_millis()){ Self::notice("Sự kiện Noel đang đóng.") }
            else if selected_template_id.0!=925 {Self::notice("Dùng Ngọc Rồng Băng 1 sao khi đã có đủ bộ 7 viên.")}
            else{self.handle_open_shenron_summon_menu(session,current,selection,super::noel::ICE)});
        }
        if matches!(selected_template_id.0,nro_data::noel::CAPSULE|nro_data::noel::BAG|nro_data::noel::CHEST) || (matches!(selected_template_id.0,1115|nro_data::noel::GIFT_BOX|1166..=1169) && self.noel.active(unix_time_millis())) {
            return Some(self.noel_item(session,selected_template_id.0));
        }
        if selected_template_id.0 == super::boss_radar::BOSS_RADAR_TEMPLATE_ID {
            if self.client_boss_radar(session.id) {
                return Some(self.handle_boss_radar_snapshot(session, current, true));
            }
            return Some(self.handle_boss_radar_use(session, current, 0));
        }
        if nro_services::test_game::is_test_costume_box(selected_template_id) {
            return Some(self.handle_test_costume_box_use(session, selection));
        }
        if self
            .catalog()
            .items
            .get(&selected_template_id)
            .is_some_and(|template| template.item_type == 5)
        {
            let response = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if sessions.current_owner_for_session(session.id).as_ref() != owner {
                    return Some(Vec::new());
                }
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    return Some(Vec::new());
                };
                if active.as_ref() != current {
                    return Some(Vec::new());
                }
                let Ok(slot) = selected_bag_item_slot(current, selection) else {
                    return Some(Vec::new());
                };
                let mut next = current.clone();
                if let Some(item) = next.inventory.iter_mut().find(|item| {
                    usize::from(item.slot) == slot && item.template_id == selected_template_id
                }) {
                    if nro_services::test_game::roll_costume_hidden_options(
                        item,
                        self.next_drop_entropy(),
                    ) {
                        let catalog = self.catalog();
                        let messages = encode_item_bag_update(&catalog, &next).map(|bag| vec![bag]);
                        match messages {
                            Ok(messages) => {
                                active.replace_dirty(next);
                                Some(messages)
                            }
                            Err(error) => Some(Self::protocol_failure(
                                session,
                                "costume_hidden_options",
                                &error,
                            )),
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(response) = response {
                return Some(response);
            }
        }
        if fragment_slot_for_template(selected_template_id).is_some() {
            return Some(self.handle_fragment_item_equip(session, current, selection));
        }
        match selected_template_id.0 {
            401 => return Some(self.handle_normal_pet_change(session, selection)),
            2026 => return Some(self.handle_admin_egg_use(session, selection, None)),
            GOLD_BAR_TEMPLATE_ID => {
                return Some(self.handle_open_gold_bar_menu(session, current, selection));
            }
            521 | 1523 | 1524 => return Some(self.handle_auto_training_toggle(session, selection)),
            517 | 1627 => {
                return Some(self.handle_expand_inventory_use(
                    session,
                    selection,
                    selected_template_id.0,
                ));
            }
            518 => return Some(self.handle_expand_box_use(session, selection)),
            400 => return Some(self.open_pet_rename_input(session)),
            568 => {
                return Some(Self::notice(
                    "Trứng Ma Bư được chăm sóc và ấp nở tại nhà của bạn",
                ));
            }
            611 => {
                return Some(Self::notice(
                    "Gặp Quy Lão tại đảo Kamê để mở Bản đồ kho báu",
                ));
            }
            874 => {
                return Some(Self::notice(
                    "Mang Rùa con bị lạc về cho Quy Lão tại đảo Kamê để nhận thưởng",
                ));
            }
            1229 => {
                return Some(Self::notice("Gặp Whis tại hành tinh Bill để học Tuyệt kỹ"));
            }
            1423 | 1438 | 1439 | 1441 => {
                return Some(Self::notice(
                    "Vật phẩm đục lỗ trang bị, gặp Bà Hạt Mít để sử dụng",
                ));
            }
            570..=572 | 1009 => {
                return Some(Self::notice(
                    "Rương báu vật, sẽ mở sau khi hoàn thành thời gian phong ấn",
                ));
            }
            933..=935 => {
                return Some(Self::notice(
                    "Nguyên liệu dùng để nâng cấp bông tai Porata tại NPC Bà Hạt Mít",
                ));
            }
            1066..=1070 => {
                return Some(Self::notice(
                    "Thu thập đủ 999 mảnh để chế tạo trang bị Thần Linh tại NPC Whis",
                ));
            }
            1118..=1127 => {
                return Some(Self::notice(
                    "Thu thập các mảnh WORLD CUP 2022 và đến gặp Quy Lão để đổi thưởng",
                ));
            }
            1690 => {
                return Some(Self::notice(
                    "Sưu tầm 99 phiếu để đổi Capsule kích hoạt tại NPC",
                ));
            }
            1705 => {
                return Some(Self::notice(
                    "Xu dùng để quy đổi vật phẩm VIP tại NPC sự kiện",
                ));
            }
            820 | 821 => {
                return Some(Self::notice(
                    "Vé quay dùng để đập ngọc may mắn tại Thượng Đế",
                ));
            }
            718 => {
                return Some(Self::notice(
                    "Vé tặng ngọc dùng để tặng ngọc cho người chơi khác",
                ));
            }
            1029 => {
                return Some(Self::notice(
                    "Lọ nước phép dùng để nâng cấp Ngọc Rồng Trái Đất Siêu Cấp",
                ));
            }
            726 => {
                return Some(
                    self.handle_open_super_divine_water_item_menu(session, current, selection),
                );
            }
            727 | 728 => return Some(self.handle_super_divine_water_use(session, selection)),
            987 => {
                return Some(Self::notice("Bảo vệ trang bị không bị rớt cấp"));
            }
            1228 => {
                return Some(self.handle_open_divine_set_box_menu(session, current, selection));
            }
            1703 | 1704 => {
                return Some(self.handle_open_activation_box_menu(
                    session,
                    current,
                    selection,
                    selected_template_id.0,
                ));
            }
            id if nro_domain::world_boss_rewards::is_vip_dragon_ball(id) => {
                let stat = nro_domain::world_boss_rewards::vip_dragon_ball_option(id)
                    .map(Self::crystal_option_description)
                    .unwrap_or_default();
                return Some(Self::notice(&format!(
                    "Ngọc Rồng VIP ({stat}): mang tới Bà Hạt Mít (Ép Sao Pha Lê) để nạm vào ô thứ 8"
                )));
            }
            id if id == nro_domain::world_boss_rewards::DIVINE_SKH_CHOICE_CAPSULE_ID.0 => {
                return Some(self.handle_open_divine_skh_capsule_menu(session, current, selection));
            }
            361 => {
                return Some(Self::notice(
                    "Máy dò ngọc rồng Namek cần trạng thái ngọc rồng toàn máy chủ; dữ liệu này chưa được nạp vào world Rust",
                ));
            }
            195 => {
                return Some(Self::notice(
                    "Sử dụng Siêu Thánh Thủy để tẩy toàn bộ điểm tiềm năng tại Thần Mèo Karin",
                ));
            }
            988 => {
                return Some(Self::notice(
                    "Vật phẩm mở rộng giới hạn chứa vàng, liên hệ NPC để nâng cấp sức chứa ví",
                ));
            }
            1232 => {
                return Some(Self::notice(
                    "Bình chứa dùng để tăng số lượng nạn nhân bị Ma phong ba",
                ));
            }
            1403 => {
                return Some(Self::notice(
                    "Rương bí kíp, mở tại NPC Whis để nhận sách kỹ năng",
                ));
            }
            1536|1559=>{
                let id=selected_template_id.0;
                let planet=gender_code(current.gender) as usize;
                let name=["Trái Đất","Namếc","Xayda"][planet];
                let sets:&[&str]=match planet{
                    0=>&["Thiên Xin Hăn","Genki","Kamejoko","Hủy"],
                    1=>&["Picolo","Ốc Tiêu","Pikkoro Daimao","Liên Hoàn","Hủy"],
                    _=>&["Kakarot","Cadic","Nappa","Hủy"],
                };
                let title=if id==1559{format!("Hành tinh {name}. Mở Capsule để nhận 1 món Thần Linh hoặc Hủy Diệt có Set Kích Hoạt ngẫu nhiên?")}
                    else{format!("Hành tinh {name}. Chọn bộ kích hoạt để nhận 1 món Thần Linh.")};
                return Some(self.open_item_menu(session,current,OpenNpcMenuContext::NoelGear{selection,id},&title,if id==1559{&["Xác nhận","Hủy"]}else{sets}));
            }
            1537|1538=>return Some(Self::notice("Hộp quà Set kích hoạt, mở tại NPC Whis hoặc sự kiện để nhận trang bị")),
            453 => {
                return Some(Self::notice(
                    "Chiến thuyền Tennis, vật phẩm phục hồi và hỗ trợ sự kiện",
                ));
            }
            573
            | 574
            | 627
            | 722
            | 737
            | 757
            | 758
            | 818
            | 869..=871
            | 915
            | 984
            | 1135
            | 1136
            | 1187
            | 1501
            | 1516
            | 1605..=1608
            | 1671
            | 1695
            | 1696
            | 1701 => {
                return Some(Self::notice(
                    "Hộp quà / Capsule sự kiện, mở trong thời gian diễn ra sự kiện hoặc tại NPC sự kiện",
                ));
            }
            1404..=1413 | 1425 | 1517 | 1518 | 1532 | 1552 | 1614..=1616 | 1672 => {
                return Some(Self::notice(
                    "Vật phẩm bổ trợ đặc biệt, tác dụng trong thời gian diễn ra sự kiện",
                ));
            }
            1397..=1402 => {
                return Some(Self::notice(
                    "Rương trang bị theo cấp, mở tại NPC sự kiện hoặc trong thời gian sự kiện",
                ));
            }
            669 | 670 | 694 | 1189 | 1190 | 1264 | 1480 | 1481 => {
                return Some(Self::notice(
                    "Vật phẩm sự kiện, sử dụng trong thời gian diễn ra sự kiện",
                ));
            }
            1016 | 1017 => {
                return Some(Self::notice(
                    "Thuốc mỡ Ipana cần dữ liệu hiệu ứng theo thời gian; vật phẩm được giữ nguyên trong hành trang",
                ));
            }
            1115 => {
                return Some(Self::notice(
                    "Máy dò ngọc rồng sự kiện, sử dụng trong thời gian diễn ra sự kiện săn ngọc",
                ));
            }
            _ => {}
        }
        if selected_template_id.0 == TIME_RING_TEMPLATE_ID {
            return Some(self.handle_time_ring_use(session, selection));
        }
        if selected_template_id == PUMPKIN_CAPSULE_TEMPLATE_ID {
            return Some(self.handle_pumpkin_capsule_use(session, selection));
        }
        if matches!(
            selected_template_id,
            CRYSTAL_CAPSULE_TEMPLATE_ID | TRAINING_ARMOR_CHARGE_TEMPLATE_ID
        ) {
            return Some(self.handle_santa_consumable_use(session, selection));
        }
        if selected_template_id.0 == MYSTERIOUS_CAPSULE_TEMPLATE_ID
            || selected_template_id == CAPSULE_2_TEMPLATE_ID
        {
            return Some(self.handle_mysterious_capsule_use(session, selection));
        }
        if is_random_reward_box_template(selected_template_id) {
            return Some(self.handle_random_reward_box_use(session, selection));
        }
        if matches!(
            selected_template_id.0,
            CAPSULE_BUNDLE_TEMPLATE_ID | CAPSULE_SPECIAL_TEMPLATE_ID
        ) {
            return Some(self.handle_capsule_use(session, selection, selected_template_id));
        }
        if selected_template_id.0 == KRAI_CAPSULE_TEMPLATE_ID {
            return Some(self.handle_krai_capsule_use(session, selection));
        }
        if bean_pack_reward(selected_template_id).is_some() {
            return Some(self.handle_bean_pack_use(session, selection));
        }
        if is_timed_item_template(selected_template_id) {
            return Some(self.handle_timed_bag_item_use(session, selection));
        }
        if pet_skill_book_index(selected_template_id).is_some() {
            return Some(self.handle_pet_skill_book_use(session, selection));
        }
        if pet_skill_replacement_index(selected_template_id).is_some() {
            return Some(self.handle_pet_skill_replacement_use(session, selection));
        }
        if selected_template_id.0 == 1753 {
            return Some(self.handle_pet_skill_replacement_box_use(session, selection));
        }
        if selected_template_id.0 == 2006 {
            return Some(self.open_player_rename_input(session));
        }
        if selected_template_id.0 == 2075 {
            return Some(Self::notice(
                "UseItem.java chuyển rocket 2075 vào nhóm hẹn giờ nhưng không tạo timer hay hiệu ứng; Rust giữ nguyên vật phẩm",
            ));
        }
        if matches!(selected_template_id.0, 1348..=1357 | 1364..=1370 | 1372..=1376) {
            return Some(Self::notice(
                "Đây là nguyên liệu sự kiện, không thể dùng trực tiếp",
            ));
        }
        if matches!(selected_template_id.0, 454 | 921) {
            return Some(self.handle_porata_use(session, selection));
        }
        match selected_bag_item_type(&self.catalog(), current, selection) {
            Ok(7 | 37) => Some(self.handle_skill_book_use(session, selection)),
            Ok(6) => None,
            Ok(27) if matches!(selected_template_id.0, 74 | 211 | 212) => None,
            Ok(27) => Some(Self::notice(
                "Đây là nguyên liệu sự kiện, không thể dùng trực tiếp",
            )),
            Ok(72 | 75) => {
                let Some(owner) = owner else {
                    return Some(Vec::new());
                };
                Some(self.handle_follow_bag_item_use(
                    session,
                    owner,
                    current,
                    selection,
                    selected_template_id,
                ))
            }
            Ok(98 | 99) => {
                let Some(owner) = owner else {
                    return Some(Vec::new());
                };
                Some(self.handle_title_bag_item_use(
                    session,
                    owner,
                    current,
                    selection,
                    selected_template_id,
                ))
            }
            Ok(item_type @ (0..=5 | 11 | 21 | 23 | 24 | 32 | 35 | 36)) => {
                let source_slot = match selected_bag_item_slot(current, selection) {
                    Ok(slot) => slot,
                    Err(error) => return Some(Self::notice(&error.to_string())),
                };
                Some(self.handle_item_transfer_kind(
                    session,
                    ItemTransferKind::BagToBody,
                    source_slot,
                    matches!(item_type, 35 | 36),
                ))
            }
            Ok(31) => Some(Self::notice(
                "Vật phẩm sự kiện / bánh đặc biệt, sử dụng trong thời gian diễn ra sự kiện",
            )),
            Ok(14 | 15) => Some(Self::notice(
                "Đá nâng cấp dùng tại NPC Bà Hạt Mít, không thể dùng trực tiếp",
            )),
            Ok(30) => Some(Self::notice(
                "Sao Pha Lê dùng để ép vào trang bị tại NPC Bà Hạt Mít",
            )),
            Ok(93) => Some(Self::notice(
                "Đá nguyên liệu dùng để chế tạo và kích hoạt trang bị tại NPC Whis / Bà Hạt Mít",
            )),
            Ok(13) => Some(Self::notice(
                "Bùa được kích hoạt tự động theo thời gian khi mua tại Santa / Bà Hạt Mít",
            )),
            Ok(28) => Some(Self::notice(
                "Vui lòng sử dụng tính năng Đổi Cờ để thay đổi trạng thái cờ PK",
            )),
            Ok(8 | 9 | 10 | 34) => Some(Self::notice(
                "Vật phẩm tiền tệ hoặc chiến lợi phẩm, không thể dùng trực tiếp từ hành trang",
            )),
            Ok(16) => Some(Self::notice("Vật phẩm nhiệm vụ, không thể dùng trực tiếp")),
            Ok(12) if matches!(selected_template_id.0, 14..=16) => {
                Some(self.handle_open_shenron_summon_menu(
                    session,
                    current,
                    selection,
                    u8::try_from(selected_template_id.0 - 13).unwrap_or(1),
                ))
            }
            Ok(12) if selected_template_id.0 == PUMPKIN_DRAGON_BALL_FIRST_ID => {
                Some(self.handle_open_shenron_summon_menu(
                    session,
                    current,
                    selection,
                    SHENRON_PUMPKIN_STAR,
                ))
            }
            Ok(12) => Some(Self::notice(
                "Chỉ Ngọc Rồng 1, 2, 3 sao hoặc Bí ngô 1 sao mới có thể bắt đầu gọi Rồng Thần",
            )),
            Ok(33) => {
                let Some(owner) = owner else {
                    return Some(Vec::new());
                };
                Some(self.handle_radar_card_use(session, owner, current, selection))
            }
            Ok(29) => Some(Self::notice(
                "Vật phẩm chức năng / sự kiện, sử dụng trong thời gian diễn ra sự kiện",
            )),
            Ok(_) => Some(Self::notice(
                "Hiệu ứng vật phẩm này chưa có dữ liệu runtime tương ứng",
            )),
            Err(error) => Some(Self::notice(&error.to_string())),
        }
    }

    fn handle_fragment_item_equip(
        &self,
        session: SessionContext,
        current: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let inventory_slot = match selected_bag_item_slot(current, selection) {
            Ok(slot) => slot,
            Err(error) => return Self::notice(&error.to_string()),
        };
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để gắn Mảnh Ghép");
            };
            let mut next = player.as_ref().clone();
            let outcome = equip_fragment_item(&mut next, inventory_slot, unix_time_millis());
            if outcome.is_ok() {
                **player = next.clone();
            }
            (next, outcome)
        };
        let (player, outcome) = result;
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => return Self::technique_error_notice(error),
        };
        if !self.sync_technique_player(&player) {
            return Self::notice(
                "Đã gắn Mảnh Ghép nhưng đồng bộ chiến đấu thất bại, hãy vào lại bản đồ",
            );
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "fragment_equip_bag", &error),
        };
        let mut responses = vec![
            bag,
            encode_player_stats(&player),
            encode_player_hp(&player),
            encode_player_mp(&player),
        ];
        responses.extend(Self::notice(&format!(
            "Đã gắn {}{}",
            fragment_slot_name(outcome.slot),
            if outcome.replaced_existing {
                "; mảnh cũ đã trở lại đúng ô hành trang"
            } else {
                ""
            }
        )));
        if let Ok(message) = encode_intrinsic_info(&self.catalog(), &player) {
            responses.push(message);
        }
        responses
    }

    pub(crate) fn handle_admin_egg_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        confirmed_egg_created_at_ms: Option<u64>,
    ) -> Vec<Message> {
        const REQUIRED_PET_POWER: i64 = 60_000_000_000;

        let (player, response, pet_id) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi sử dụng trứng Admin");
            };
            let Some(pet) = active.pet.as_ref() else {
                return Self::notice("Bạn cần có đệ tử trước khi sử dụng trứng Admin!");
            };
            if confirmed_egg_created_at_ms.is_some()
                && !nro_domain::is_admin_pet_type(pet.type_pet)
            {
                return Self::notice("Đệ tử đã thay đổi, vui lòng sử dụng lại trứng Admin!");
            }
            if !matches!(pet.type_pet, 1 | 11 | 12) {
                return Self::notice("Bạn cần có đệ tử Ma Bư hoặc Admin để sử dụng trứng Admin!");
            }
            if pet.type_pet == 1 && pet.power < REQUIRED_PET_POWER {
                return Self::notice(
                    "Đệ tử Ma Bư cần đạt ít nhất 60 tỷ sức mạnh để sử dụng trứng Admin!",
                );
            }
            let slot = match selected_bag_item_slot(active, selection) {
                Ok(slot) => slot,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let Some(egg) = active
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
            else {
                return Self::notice("Trứng Admin đã thay đổi, vui lòng sử dụng lại!");
            };
            if egg.template_id != ItemTemplateId(2026)
                || confirmed_egg_created_at_ms.is_some_and(|expected| egg.created_at_ms != expected)
            {
                return Self::notice("Trứng Admin đã thay đổi, vui lòng sử dụng lại!");
            }
            if nro_domain::is_admin_pet_type(pet.type_pet) && confirmed_egg_created_at_ms.is_none() {
                let player = active.as_ref().clone();
                let created_at_ms = egg.created_at_ms;
                drop(sessions);
                return self.open_item_menu(
                    session,
                    &player,
                    OpenNpcMenuContext::AdminEgg { slot, created_at_ms },
                    "Bạn đang có đệ tử Admin.\nBạn có muốn dùng 1 trứng Admin để đổi sang đệ tử Admin mới không?\nĐệ tử hiện tại sẽ bị thay thế, mất chỉ số, kỹ năng và trang bị cũ.\nĐệ tử mới bắt đầu ở 15 triệu sức mạnh.",
                    &["Đồng ý", "Từ chối"],
                );
            }
            let mut candidate = active.as_ref().clone();
            let now_ms = unix_time_millis();
            if let Err(error) =
                consume_generic_bag_item(&self.catalog(), &mut candidate, selection, now_ms)
            {
                return Self::notice(&error.to_string());
            }

            let limit_power = candidate.pet.as_ref().map_or(0, |p| p.limit_power);
            let mut rng =
                RewardRng::from_seed(now_ms ^ candidate.id.0.unsigned_abs().rotate_left(23));
            let admin_pet = special_pet(
                &candidate,
                &mut rng,
                11,
                "$Admin",
                15_000_000,
                5_000,
                10_000,
                1_000,
                1_500,
                50,
                100,
                100,
                limit_power,
                "Ta là Admin đây!!!",
                "Bạn đã nâng cấp thành công đệ tử Admin",
            );
            candidate.pet = Some(admin_pet.pet);

            let Some(pet) = self.world_pet_with_status(&candidate, PetStatus::Follow) else {
                return Self::notice("Không thể tạo thực thể đệ tử mới");
            };
            let actor_identity = pet.actor_identity();
            let response = match self.world.execute(WorldCommand::ReplacePetAndUpdateCombat {
                pet,
                combat: Self::combat_stats(&candidate),
            }) {
                Ok(response) => response,
                Err(error) => return Self::notice(&error.to_string()),
            };
            active.bind_pet_actor(actor_identity, &response);
            **active = candidate.clone();
            (
                candidate.clone(),
                response,
                PlayerId(candidate.id.0.saturating_neg()),
            )
        };

        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pet_fusions
            .remove(&session.id);

        self.dispatch_world_response(&response);
        let mut responses = match encode_zone_chat(pet_id, "Ta là Admin đây!!!") {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "admin_pet_change_chat", &error),
        };
        match encode_pet_information(&self.catalog(), &player, self.client_version(session.id)) {
            Ok(messages) => responses.extend(messages),
            Err(error) => {
                return Self::protocol_failure(session, "admin_pet_change_info", &error);
            }
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "admin_pet_change_bag", &error),
        };
        responses.push(encode_have_pet(&player));
        responses.push(encode_player_stats(&player));
        responses.push(bag);
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(
            "Chúc mừng bạn đã nâng cấp thành công Đệ Tử Admin!",
        ));
        responses
    }

    fn handle_normal_pet_change(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, response, pet_id) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi đổi đệ tử");
            };
            let mut candidate = active.as_ref().clone();
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(19)
                ^ candidate.id.0.unsigned_abs().rotate_left(41);
            if let Err(error) = change_normal_pet(
                &self.catalog(),
                &mut candidate,
                selection,
                unix_time_millis(),
                seed,
            ) {
                return Self::notice(&error.to_string());
            }
            let Some(pet) = self.world_pet_with_status(&candidate, PetStatus::Follow) else {
                return Self::notice("Không thể tạo thực thể đệ tử mới");
            };
            let actor_identity = pet.actor_identity();
            let response = match self.world.execute(WorldCommand::ReplacePetAndUpdateCombat {
                pet,
                combat: Self::combat_stats(&candidate),
            }) {
                Ok(response) => response,
                Err(error) => return Self::notice(&error.to_string()),
            };
            active.bind_pet_actor(actor_identity, &response);
            **active = candidate.clone();
            (
                candidate.clone(),
                response,
                PlayerId(candidate.id.0.saturating_neg()),
            )
        };

        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pet_fusions
            .remove(&session.id);

        self.dispatch_world_response(&response);
        let mut responses = match encode_zone_chat(pet_id, "Xin hãy thu nhận làm đệ tử") {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "normal_pet_change_chat", &error),
        };
        match encode_pet_information(&self.catalog(), &player, self.client_version(session.id)) {
            Ok(messages) => responses.extend(messages),
            Err(error) => {
                return Self::protocol_failure(session, "normal_pet_change_info", &error);
            }
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "normal_pet_change_bag", &error),
        };
        responses.push(encode_have_pet(&player));
        responses.push(encode_player_stats(&player));
        responses.push(bag);
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_auto_training_toggle(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi dùng tự động luyện tập");
            };
            let outcome = match toggle_auto_training(&self.catalog(), player, selection, now_ms) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "auto_training_bag", &error),
        };
        vec![
            encode_auto_training_status(outcome.enabled),
            encode_item_time(
                4_387,
                if outcome.enabled {
                    outcome.remaining_ms
                } else {
                    0
                },
            ),
            bag,
        ]
    }

    fn handle_expand_inventory_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        template_id: i16,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let max_capacity = if template_id == 1627 { 150 } else { 100 };
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi sử dụng vật phẩm");
            };
            if player.inventory_capacity >= max_capacity {
                return Self::notice("Hành trang của bạn đã đạt giới hạn tối đa");
            }
            if let Err(error) = consume_generic_bag_item(&self.catalog(), player, selection, now_ms)
            {
                return Self::notice(&error.to_string());
            }
            player.inventory_capacity += 1;
            player.inventory_slot_created_at_ms.push(now_ms);
            player.as_ref().clone()
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "expand_inventory_bag", &error),
        };
        let mut responses = vec![bag];
        responses.extend(Self::notice("Hành trang của bạn đã được mở rộng thêm 1 ô"));
        responses
    }

    fn handle_expand_box_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let max_capacity = 100;
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi sử dụng vật phẩm");
            };
            if player.box_capacity >= max_capacity {
                return Self::notice("Rương đồ của bạn đã đạt giới hạn tối đa");
            }
            if let Err(error) = consume_generic_bag_item(&self.catalog(), player, selection, now_ms)
            {
                return Self::notice(&error.to_string());
            }
            player.box_capacity += 1;
            player.box_slot_created_at_ms.push(now_ms);
            player.as_ref().clone()
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "expand_box_bag", &error),
        };
        let item_box = match encode_item_box_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "expand_box_update", &error),
        };
        let mut responses = vec![bag, item_box];
        responses.extend(Self::notice("Rương đồ của bạn đã được mở rộng thêm 1 ô"));
        responses
    }

    fn handle_super_divine_water_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome, response) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi dùng Siêu Thần Thủy");
            };
            let mut candidate = active.as_ref().clone();
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(13)
                ^ candidate.id.0.unsigned_abs().rotate_left(33);
            let outcome = match use_super_divine_water(
                &self.catalog(),
                &mut candidate,
                selection,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let response = if outcome.killed_player {
                self.world.execute(WorldCommand::ForcePlayerDeath {
                    player_id: candidate.id,
                })
            } else {
                self.world.execute(WorldCommand::UpdateCombat {
                    player_id: candidate.id,
                    combat: Self::combat_stats(&candidate),
                })
            };
            let response = match response {
                Ok(response) => response,
                Err(error) => return Self::notice(&error.to_string()),
            };
            **active = candidate.clone();
            (candidate, outcome, response)
        };
        self.dispatch_world_response(&response);

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "super_divine_water_bag", &error),
        };
        let mut responses = vec![bag];
        if outcome.killed_player {
            responses.extend(Self::notice(
                "Bạn đã bị chết vì độc của thuốc tăng lực Siêu Thần Thủy",
            ));
        } else if outcome.power_added > 0 {
            responses.push(encode_power_potential_gain(outcome.power_added));
            responses.push(encode_player_stats(&player));
        } else {
            responses.extend(Self::notice("Sức mạnh của bạn đã đạt giới hạn hiện tại"));
        }
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_pumpkin_capsule_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let catalog = self.catalog();
        let outcome = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            match sessions.get_mut(&session.id) {
                Some(SessionState::Active(active)) => {
                    let mut candidate = active.as_ref().clone();
                    let result = (|| -> Result<(), String> {
                        consume_generic_bag_item(&catalog, &mut candidate, selection, now_ms)
                            .map_err(|error| error.to_string())?;
                        for id in PUMPKIN_DRAGON_BALL_FIRST_ID..=PUMPKIN_DRAGON_BALL_LAST_ID {
                            let template_id = ItemTemplateId(id);
                            let stackable = catalog
                                .items
                                .get(&template_id)
                                .is_some_and(|template| template.is_up_to_up);
                            EconomyService::deliver_item(
                                &mut candidate,
                                InventoryItem {
                                    template_id,
                                    quantity: 1,
                                    options: Vec::new(),
                                    created_at_ms: now_ms,
                                },
                                stackable,
                                i64::from(i32::MAX),
                            )
                            .map_err(|_| {
                                "Hành trang không đủ ô trống để nhận trọn bộ 7 quả Bí Ngô (1-7 sao)"
                                    .to_owned()
                            })?;
                        }
                        Ok(())
                    })();
                    match result {
                        Ok(()) => {
                            active.replace_dirty(candidate.clone());
                            Ok(candidate)
                        }
                        Err(error) => Err(error),
                    }
                }
                _ => Err("Phiên người chơi đã kết thúc".to_owned()),
            }
        };
        let player = match outcome {
            Ok(player) => player,
            Err(error) => return Self::notice(&error),
        };
        let mut responses = match encode_item_bag_update(&catalog, &player) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "pumpkin_capsule_bag", &error),
        };
        responses.extend(Self::notice(
            "Bạn đã mở Capsule Bí Ngô và nhận trọn bộ 7 quả Bí Ngô (1 sao → 7 sao)! Về làng trước nhà dùng Bí ngô 1 sao để gọi Rồng Thần Bí Ngô.",
        ));
        responses
    }

    pub(crate) fn handle_open_shenron_summon_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        star: u8,
    ) -> Vec<Message> {
        let prompt = if star==super::noel::ICE { "Dùng bộ 7 viên Ngọc Rồng Băng để gọi rồng? Ngọc chỉ trừ khi ước thành công.".into() } else if star == SHENRON_PUMPKIN_STAR {
            "Bạn muốn triệu hồi Rồng Thần Bí Ngô từ bộ 7 quả Bí Ngô (1 sao → 7 sao)?".to_owned()
        } else {
            format!("Bạn muốn gọi Rồng Thần từ Ngọc Rồng {star} sao?")
        };
        let action = if star==super::noel::ICE { "Gọi Rồng Băng" } else if star == SHENRON_PUMPKIN_STAR {
            "Gọi Rồng Thần Bí Ngô"
        } else {
            "Gọi Rồng Thần"
        };
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::ShenronSummon { selection, star },
            &prompt,
            &["Hướng dẫn", action],
        )
    }

    pub(crate) fn handle_shenron_summon_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        star: u8,
        menu_selection: usize,
    ) -> Vec<Message> {
        match menu_selection {
            0 if star==super::noel::ICE=>Self::notice("Mang đủ bộ 1–7 sao về làng. Rồng Băng cho bạn 5 phút để chọn 1 trong 12 điều ước."),
            0 => Self::notice(SHENRON_TUTORIAL),
            1 => self.begin_shenron_summon(session, player, selection, star),
            _ => Self::notice("Lựa chọn gọi Rồng Thần không hợp lệ"),
        }
    }

    fn begin_shenron_summon(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        star: u8,
    ) -> Vec<Message> {
        let is_pumpkin = star == SHENRON_PUMPKIN_STAR;
        let ice=star==super::noel::ICE;
        if ice && !self.noel.active(unix_time_millis()){return Self::notice("Noel đang đóng.")}
        if !ice && !is_pumpkin && !matches!(star, 1..=3) {
            return Self::notice("Ngọc Rồng dùng để gọi không hợp lệ");
        }
        if !matches!(player.map_id.0, 0 | 7 | 14) {
            return Self::notice("Chỉ được gọi Rồng Thần ở ngôi làng trước nhà");
        }
        let (begin, end, expected) = if ice {(925,931,ItemTemplateId(925))} else if is_pumpkin {
            (
                PUMPKIN_DRAGON_BALL_FIRST_ID,
                PUMPKIN_DRAGON_BALL_LAST_ID,
                ItemTemplateId(PUMPKIN_DRAGON_BALL_FIRST_ID),
            )
        } else {
            let b = i16::from(star) + 13;
            (b, 20_i16, ItemTemplateId(b))
        };
        if selected_bag_item_template_id(player, selection) != Ok(expected) {
            return Self::notice("Vật phẩm gọi Rồng Thần đã đổi vị trí, hãy mở lại hành trang");
        }
        if let Some(missing) = (begin..=end).find(|template_id| {
            player
                .inventory
                .iter()
                .filter(|item| item.template_id == ItemTemplateId(*template_id))
                .map(|item| item.quantity)
                .sum::<i64>()
                < 1
        }) {
            return Self::notice(&if ice {format!("Bạn còn thiếu Ngọc Rồng Băng {} sao",missing-924)} else if is_pumpkin {
                format!(
                    "Bạn còn thiếu 1 quả Bí ngô {} sao",
                    missing - PUMPKIN_DRAGON_BALL_FIRST_ID + 1
                )
            } else {
                format!("Bạn còn thiếu 1 viên Ngọc Rồng {} sao", missing - 13)
            });
        }

        self.expire_shenron_timeout(unix_time_millis());
        let (summon, player) = {
            // Use the scheduler's lock order. Publish the summon and debit the balls together.
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            if active.id != player.id
                || active.map_id != player.map_id
                || active.zone_id != player.zone_id
            {
                return Self::notice("Nhân vật hoặc khu vực đã thay đổi, hãy gọi lại Rồng Thần");
            }
            let now_ms = unix_time_millis();
            let summon = ActiveShenron {
                session_id: session.id,
                player_id: active.id,
                star,
                map_id: active.map_id,
                zone_id: active.zone_id,
                expires_at_ms: now_ms.saturating_add(SHENRON_WISH_TIMEOUT_MS),
            };
            if let Err(reason) = scheduled.shenron.reserve(summon, now_ms) {
                return Self::notice(&reason);
            }
            let mut candidate = active.as_ref().clone();
            for template_id in (begin..=end).filter(|_|!ice) {
                if let Err(error) = consume_generic_bag_item(
                    &self.catalog(),
                    &mut candidate,
                    BagItemSelection::Template(ItemTemplateId(template_id)),
                    now_ms,
                ) {
                    scheduled.shenron.active.remove(&summon.player_id);
                    return Self::notice(&format!("Không thể dùng bộ Ngọc Rồng: {error}"));
                }
            }
            **active = candidate.clone();
            (summon, candidate)
        };

        let dragon_label = if ice {"Rồng Băng"} else if is_pumpkin {
            "Rồng Thần Bí Ngô"
        } else {
            "Rồng Thần"
        };
        let dragon_kind = super::noel::dragon_kind(star);
        let summon_packet = encode_call_dragon_appear(&player, dragon_kind);
        self.send_shenron_to_spectators(summon, &summon_packet);
        self.broadcast_global_notice(
            &format!(
                "{} vừa gọi {dragon_label} tại bản đồ {} khu {}",
                player.name, player.map_id.0, player.zone_id.0
            ),
            Some(session.id),
        );
        let mut responses = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "shenron_bag", &error),
        };
        responses.push(summon_packet);
        responses.extend(self.open_shenron_wishes(session, &player, star, 0));
        responses
    }

    fn open_shenron_wishes(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        star: u8,
        page: u8,
    ) -> Vec<Message> {
        if let Err(message) = self.validate_active_shenron(session, player, star) {
            return Self::notice(&message);
        }
        let wishes = match (star, page) {
            (super::noel::ICE,0..=5)=>super::noel::wish_page(page),
            (1, 0) => SHENRON_ONE_STAR_WISHES_FIRST.as_slice(),
            (1, 1) => SHENRON_ONE_STAR_WISHES_SECOND.as_slice(),
            (2, 0) => SHENRON_TWO_STAR_WISHES.as_slice(),
            (3, 0) => SHENRON_THREE_STAR_WISHES.as_slice(),
            (SHENRON_PUMPKIN_STAR, 0) => SHENRON_PUMPKIN_WISHES.as_slice(),
            _ => return Self::notice("Danh sách điều ước không hợp lệ"),
        };
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::ShenronWishes { star, page },
            "Ta ban cho ngươi một điều ước. Ngươi có 5 phút để lựa chọn.",
            wishes,
        )
    }

    pub(crate) fn handle_shenron_wish_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        star: u8,
        page: u8,
        selection: usize,
    ) -> Vec<Message> {
        if let Err(message) = self.validate_active_shenron(session, player, star) {
            return Self::notice(&message);
        }
        if star==super::noel::ICE && let Some(next)=super::noel::wish_next(page,selection){
            return self.open_shenron_wishes(session,player,star,next);
        }
        if star == 1 && selection == 4 {
            return self.open_shenron_wishes(session, player, star, u8::from(page == 0));
        }
        let Some(label) = shenron_wish_label(star, page, selection) else {
            return Self::notice("Điều ước đã chọn không hợp lệ");
        };
        let Ok(wish) = u8::try_from(selection) else {
            return Self::notice("Điều ước đã chọn không hợp lệ");
        };
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::ShenronConfirm { star, page, wish },
            "Ngươi có chắc muốn thực hiện điều ước này?",
            &[label, "Từ chối"],
        )
    }

    pub(crate) fn handle_shenron_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        star: u8,
        page: u8,
        wish: u8,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.apply_shenron_wish(session, player, star, page, wish),
            1 => self.open_shenron_wishes(session, player, star, page),
            _ => Self::notice("Lựa chọn xác nhận điều ước không hợp lệ"),
        }
    }

    fn apply_shenron_wish(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        star: u8,
        page: u8,
        wish: u8,
    ) -> Vec<Message> {
        let summon = match self.validate_active_shenron(session, player, star) {
            Ok(summon) => summon,
            Err(message) => return Self::notice(&message),
        };
        let result = {
            // As in the scheduler, always take scheduled before sessions.
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let now_ms = unix_time_millis();
            if scheduled.shenron.active.get(&summon.player_id) != Some(&summon)
                || now_ms >= summon.expires_at_ms
            {
                return Self::notice("Rồng Thần đã rời đi");
            }
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            if active.id != summon.player_id {
                return Self::notice("Điều ước này không thuộc nhân vật của bạn");
            }
            let mut candidate = active.as_ref().clone();
            let wish_result = self
                .mutate_shenron_wish(&mut candidate, star, page, wish, now_ms)
                .and_then(|message| {
                    if star==super::noel::ICE{return Ok(message);}
                    nro_services::radar::grant_namec_radar_fragment(
                        &self.catalog(),
                        &mut candidate,
                        now_ms,
                    )?;
                    Ok(message)
                });
            match wish_result {
                Ok(message) => {
                    candidate.refresh_derived_vitals_at(now_ms);
                    if let Err(error) = candidate.validate() {
                        Err(format!("Dữ liệu sau điều ước không hợp lệ: {error}"))
                    } else {
                        // Consume this exact reservation only once, after all rewards validate.
                        scheduled.shenron.depart(summon, now_ms);
                        **active = candidate.clone();
                        Ok((candidate, message))
                    }
                }
                Err(error) => Err(error),
            }
        };
        let (player, message) = match result {
            Ok(value) => value,
            Err(error) => {
                let mut responses = Self::notice(&error);
                responses.extend(self.open_shenron_wishes(session, player, star, page));
                return responses;
            }
        };

        let depart_packet = encode_call_dragon_depart();
        self.notify_shenron_departure(summon);
        let _ = self.sync_technique_player(&player);
        if let Some(world_pet) = self.world_pet(&player)
            && let Err(error) = self.world.execute(WorldCommand::SyncPet {
                master_id: player.id,
                sync: world_pet.sync_state(),
            })
            && !matches!(error, WorldError::PetNotFound(_))
        {
            logging::event(
                Level::Warn,
                "shenron",
                "pet_wish_sync_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }

        let mut responses = Vec::new();
        if let Ok(packet) = encode_item_bag_update(&self.catalog(), &player) {
            responses.push(packet);
        }
        if let Ok(packet) = encode_item_body_update(&self.catalog(), &player) {
            responses.push(packet);
        }
        responses.extend([
            encode_currency(&player, self.client_version(session.id)),
            encode_player_stats(&player),
            encode_player_hp(&player),
            encode_player_mp(&player),
        ]);
        if player.pet.is_some()
            && let Ok(messages) =
                encode_pet_information(&self.catalog(), &player, self.client_version(session.id))
        {
            responses.extend(messages);
        }
        responses.push(depart_packet);
        if star==super::noel::ICE {responses.extend(Self::notice(&message));return responses;}
        responses.extend(Self::notice(&format!(
            "{message}\nNhận thêm 1 Mảnh Rồng Thần Namec vào hành trang.\nĐiều ước đã trở thành sự thật. Rồng Thần đã rời đi."
        )));
        responses
    }

    fn mutate_shenron_wish(
        &self,
        player: &mut PlayerSnapshot,
        star: u8,
        page: u8,
        wish: u8,
        now_ms: u64,
    ) -> Result<String, String> {
        if star==super::noel::ICE{
            if !self.noel.active(now_ms){return Err("Noel đang đóng. Bộ ngọc vẫn được giữ lại.".into())}
            return super::noel::ice_wish(&self.catalog(),player,page,wish,now_ms,self.next_drop_entropy());
        }
        match (star, page, wish) {
            (1, 0, 0) => {
                player.gold = player
                    .gold
                    .saturating_add(2_000_000_000)
                    .min(Wallet::GOLD_LIMIT);
                Ok("Bạn nhận được 2 tỷ vàng".to_owned())
            }
            (1, 0, 1) => {
                upgrade_shenron_glove(&mut player.equipment)?;
                Ok("Găng đang đeo đã được nâng 1 cấp".to_owned())
            }
            (1, 0, 2) => {
                if player.base_critical >= 9 {
                    return Err("Chí mạng gốc đã quá cao, hãy chọn điều ước khác".to_owned());
                }
                player.base_critical = player.base_critical.saturating_add(2);
                Ok("Chí mạng gốc tăng thêm 2%".to_owned())
            }
            (1, 0, 3) => {
                reroll_shenron_pet_skills(&self.catalog(), player, now_ms)?;
                Ok("Chiêu 2 và 3 của đệ tử đã được đổi".to_owned())
            }
            (1, 1, 0) => {
                let template_id = ItemTemplateId(match player.gender {
                    Gender::Earth => 227,
                    Gender::Namek => 228,
                    Gender::Saiyan => 229,
                });
                let mut seed = now_ms ^ u64::from_le_bytes(player.id.0.to_le_bytes());
                let options = vec![
                    ItemOption {
                        option_id: 97,
                        param: seeded_range_i32(&mut seed, 5, 10),
                    },
                    ItemOption {
                        option_id: 77,
                        param: seeded_range_i32(&mut seed, 10, 20),
                    },
                ];
                let stackable = self
                    .catalog()
                    .items
                    .get(&template_id)
                    .is_some_and(|template| template.is_up_to_up);
                EconomyService::deliver_item(
                    player,
                    InventoryItem {
                        template_id,
                        quantity: 1,
                        options,
                        created_at_ms: now_ms,
                    },
                    stackable,
                    i64::from(i32::MAX),
                )
                .map_err(|error| format!("Không thể nhận cải trang: {error}"))?;
                Ok("Bạn nhận được cải trang VIP".to_owned())
            }
            (1, 1, 1) => {
                player.gems = player
                    .gems
                    .saturating_add(10_000)
                    .min(nro_domain::MAX_GAME_VALUE);
                Ok("Bạn nhận được 10.000 ngọc".to_owned())
            }
            (1, 1, 2) => {
                add_shenron_power(player, 200_000_000);
                Ok("Bạn nhận được 200 triệu sức mạnh và tiềm năng".to_owned())
            }
            (1, 1, 3) => {
                let pet = player
                    .pet
                    .as_mut()
                    .ok_or_else(|| "Bạn chưa có đệ tử".to_owned())?;
                upgrade_shenron_glove(&mut pet.equipment)?;
                Ok("Găng của đệ tử đã được nâng 1 cấp".to_owned())
            }
            (2, 0, 0) => {
                player.gems = player
                    .gems
                    .saturating_add(2_000)
                    .min(nro_domain::MAX_GAME_VALUE);
                Ok("Bạn nhận được 2.000 ngọc".to_owned())
            }
            (2, 0, 1) => {
                add_shenron_power(player, 20_000_000);
                Ok("Bạn nhận được 20 triệu sức mạnh và tiềm năng".to_owned())
            }
            (2, 0, 2) => {
                player.gold = player
                    .gold
                    .saturating_add(200_000_000)
                    .min(Wallet::GOLD_LIMIT);
                Ok("Bạn nhận được 200 triệu vàng".to_owned())
            }
            (3, 0, 0) => {
                player.gems = player
                    .gems
                    .saturating_add(200)
                    .min(nro_domain::MAX_GAME_VALUE);
                Ok("Bạn nhận được 200 ngọc".to_owned())
            }
            (3, 0, 1) => {
                add_shenron_power(player, 2_000_000);
                Ok("Bạn nhận được 2 triệu sức mạnh và tiềm năng".to_owned())
            }
            (3, 0, 2) => {
                player.gold = player
                    .gold
                    .saturating_add(20_000_000)
                    .min(Wallet::GOLD_LIMIT);
                Ok("Bạn nhận được 20 triệu vàng".to_owned())
            }
            (SHENRON_PUMPKIN_STAR, 0, 0) => {
                player.gold = player
                    .gold
                    .saturating_add(5_000_000_000)
                    .min(Wallet::GOLD_LIMIT);
                Ok("Rồng Thần Bí Ngô ban tặng 5 tỷ vàng".to_owned())
            }
            (SHENRON_PUMPKIN_STAR, 0, 1) => {
                player.gems = player
                    .gems
                    .saturating_add(20_000)
                    .min(nro_domain::MAX_GAME_VALUE);
                Ok("Rồng Thần Bí Ngô ban tặng 20.000 ngọc".to_owned())
            }
            (SHENRON_PUMPKIN_STAR, 0, 2) => {
                add_shenron_power(player, 500_000_000);
                Ok("Rồng Thần Bí Ngô ban tặng 500 triệu sức mạnh và tiềm năng".to_owned())
            }
            (SHENRON_PUMPKIN_STAR, 0, 3) => {
                if player.base_critical >= 10 {
                    return Err("Chí mạng gốc đã đạt tối đa 10%, hãy chọn điều ước khác".to_owned());
                }
                player.base_critical = player.base_critical.saturating_add(2).min(10);
                Ok("Chí mạng gốc tăng thêm 2%".to_owned())
            }
            (SHENRON_PUMPKIN_STAR, 0, 4) => {
                upgrade_shenron_glove(&mut player.equipment)?;
                Ok("Găng đang đeo đã được nâng 1 cấp".to_owned())
            }
            _ => Err("Điều ước không hợp lệ".to_owned()),
        }
    }

    fn validate_active_shenron(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        star: u8,
    ) -> Result<ActiveShenron, String> {
        let now_ms = unix_time_millis();
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let Some(&active) = scheduled.shenron.active.get(&player.id) else {
            return Err("Rồng Thần đã rời đi".to_owned());
        };
        if active.session_id != session.id || active.star != star {
            return Err("Điều ước này không thuộc phiên gọi Rồng Thần của bạn".to_owned());
        }
        if active.expires_at_ms <= now_ms {
            scheduled.shenron.depart(active, now_ms);
            drop(scheduled);
            self.notify_shenron_departure(active);
            self.send_session_messages(
                session.id,
                vec![encode_call_dragon_depart()],
                "shenron_timeout",
            );
            return Err("Bạn đã hết 5 phút, Rồng Thần đã rời đi".to_owned());
        }
        Ok(active)
    }

    // Legacy -83 departure packets have no owner ID. Never cover or clear a
    // player's own wish screen when a second character uses the same zone.
    fn send_shenron_to_spectators(&self, summon: ActiveShenron, packet: &Message) {
        let summoners: HashSet<_> = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .shenron
            .active
            .keys()
            .copied()
            .collect();
        let targets: Vec<_> = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .iter()
            .filter_map(|(&id, state)| {
                let SessionState::Active(player) = state else {
                    return None;
                };
                (id != summon.session_id
                    && !summoners.contains(&player.id)
                    && player.map_id == summon.map_id
                    && player.zone_id == summon.zone_id)
                    .then_some(id)
            })
            .collect();
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        for id in targets {
            if let Some(sender) = outbound.get(&id) {
                let _ = sender.send(packet.clone());
            }
        }
    }

    pub(super) fn notify_shenron_departure(&self, summon: ActiveShenron) {
        let remaining = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .shenron
            .active
            .values()
            .filter(|other| other.map_id == summon.map_id && other.zone_id == summon.zone_id)
            .max_by_key(|other| (other.expires_at_ms, other.session_id))
            .copied();
        let packet = remaining
            .and_then(|other| {
                let owner = self.active_player(other.session_id)?;
                (owner.id == other.player_id
                    && owner.map_id == other.map_id
                    && owner.zone_id == other.zone_id)
                    .then(|| {
                        encode_call_dragon_appear(
                            &owner,
                            super::noel::dragon_kind(other.star),
                        )
                    })
            })
            .unwrap_or_else(encode_call_dragon_depart);
        self.send_shenron_to_spectators(summon, &packet);
    }

    pub(crate) fn broadcast_global_notice(&self, text: &str, excluded_session: Option<u64>) {
        let Ok(message) = encode_notice(text) else {
            return;
        };
        let senders = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .iter()
            .filter(|(session_id, _)| excluded_session != Some(**session_id))
            .map(|(session_id, sender)| (*session_id, sender.clone()))
            .collect::<Vec<_>>();
        for (session_id, sender) in senders {
            if let Err(error) = sender.send(message.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "global_notice_send_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn handle_open_gold_bar_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let remaining_gold = Wallet::GOLD_LIMIT.saturating_sub(player.gold);
        if remaining_gold <= 0 {
            return Self::notice("Vàng của bạn đã đạt giới hạn 2.000.000.000.000");
        }
        let bars_to_limit = remaining_gold
            .saturating_add(GOLD_PER_BAR - 1)
            .checked_div(GOLD_PER_BAR)
            .unwrap_or_default();
        let title = format!(
            "Mỗi Thỏi vàng nhận 500 triệu vàng.\nBạn đang có {} vàng.\nDùng tối đa {bars_to_limit} thỏi để đạt 2.000 tỷ vàng.",
            format_java_money(player.gold)
        );
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::GoldBar(selection),
            &title,
            &[
                "Dùng 1 thỏi",
                "Dùng 5 thỏi",
                "Dùng 10 thỏi",
                "Dùng 20 thỏi",
                "Dùng 100 thỏi",
                "Dùng tối đa",
            ],
        )
    }

    pub(crate) fn handle_gold_bar_selection(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        menu_selection: usize,
    ) -> Vec<Message> {
        let amount = match menu_selection {
            0 => GoldBarUseAmount::Fixed(1),
            1 => GoldBarUseAmount::Fixed(5),
            2 => GoldBarUseAmount::Fixed(10),
            3 => GoldBarUseAmount::Fixed(20),
            4 => GoldBarUseAmount::Fixed(100),
            5 => GoldBarUseAmount::Maximum,
            _ => return Self::notice("Lựa chọn số Thỏi vàng không hợp lệ"),
        };
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            let outcome = match use_gold_bars(
                &self.catalog(),
                player,
                selection,
                amount,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };
        if let Err(error) = self.live_ops.update_ranking_counter(player.id.0, |stats| {
            update_live_ranking_stats(stats, &player);
            stats.gold_bars_spent = stats
                .gold_bars_spent
                .saturating_add(u64::try_from(outcome.bars_used).unwrap_or(u64::MAX));
        }) {
            logging::event(
                Level::Warn,
                "ranking",
                "gold_bar_counter_failed",
                &[("player_id", player.id.to_string()), ("error", error)],
            );
        }

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "gold_bar_bag", &error),
        };
        let mut responses = vec![
            bag,
            encode_currency(&player, self.client_version(session.id)),
        ];
        responses.extend(Self::notice(&format!(
            "Đã dùng {} Thỏi vàng, nhận {} vàng. Hiện có {} vàng.",
            outcome.bars_used,
            format_java_money(outcome.gold_added),
            format_java_money(outcome.gold_after)
        )));
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_open_super_divine_water_item_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::SuperDivineWaterItem(selection),
            "Đây là dấu hiệu của Đại Ma Vương Pôcôlô. Bạn có chắc muốn tìm hắn không?",
            &["Đồng ý", "Từ chối"],
        )
    }

    fn handle_open_divine_set_box_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::DivineSetBox(selection),
            "Chọn hành tinh của bộ đồ Thần Linh muốn nhận",
            &["Trái Đất", "Namek", "Xayda"],
        )
    }

    fn handle_open_activation_box_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        box_template_id: i16,
    ) -> Vec<Message> {
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::ActivationBoxPlanet {
                selection,
                box_template_id,
            },
            "Chọn hành tinh của bộ kích hoạt",
            &["Bộ Trái Đất", "Bộ Namec", "Bộ Xayda", "Từ chối"],
        )
    }

    fn open_item_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        context: OpenNpcMenuContext,
        title: &str,
        options: &[&str],
    ) -> Vec<Message> {
        let npc = NpcTemplateId(SOCIAL_MENU_NPC_ID);
        let message = match encode_npc_menu(npc, title, options.iter().copied()) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "item_npc_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context,
                },
            );
        vec![message]
    }

    pub(crate) fn handle_divine_set_box_selection(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        planet: usize,
    ) -> Vec<Message> {
        let Ok(planet) = u8::try_from(planet) else {
            return Self::notice("Lựa chọn hành tinh không hợp lệ");
        };
        if planet > 2 {
            return Self::notice("Lựa chọn hành tinh không hợp lệ");
        }
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(23)
                ^ player.id.0.unsigned_abs().rotate_left(43);
            if let Err(error) = open_divine_set_box(
                &self.catalog(),
                player,
                selection,
                planet,
                unix_time_millis(),
                seed,
            ) {
                return Self::notice(&error.to_string());
            }
            player.as_ref().clone()
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "divine_set_box_bag", &error),
        };
        let planet_name = ["Trái Đất", "Namek", "Xayda"][usize::from(planet)];
        let mut responses = vec![bag];
        responses.extend(Self::notice(&format!(
            "Bạn đã nhận được một bộ Thần Linh {planet_name}",
        )));
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    pub(crate) fn handle_activation_box_planet_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        box_template_id: i16,
        planet: usize,
    ) -> Vec<Message> {
        if planet == 3 {
            return Vec::new();
        }
        let Ok(planet) = u8::try_from(planet) else {
            return Self::notice("Lựa chọn hành tinh không hợp lệ");
        };
        let options: &[&str] = match planet {
            0 => &["Thiên Xin Hăn", "Genki", "Kamejoko", "Từ chối"],
            1 => &[
                "Picolo",
                "Ốc Tiêu",
                "Pikkoro Daimao",
                "Liên Hoàn",
                "Từ chối",
            ],
            2 => &["Kakarot", "Cadic", "Nappa", "Từ chối"],
            _ => return Self::notice("Lựa chọn hành tinh không hợp lệ"),
        };
        let title = if box_template_id == 1703 {
            "Chọn bộ kích hoạt Thần Linh"
        } else {
            "Chọn bộ kích hoạt Hủy Diệt"
        };
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::ActivationBoxSet {
                selection,
                box_template_id,
                planet,
            },
            title,
            options,
        )
    }

    pub(crate) fn handle_activation_box_set_selection(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        box_template_id: i16,
        planet: u8,
        set_index: usize,
    ) -> Vec<Message> {
        let set_count = if planet == 1 { 4 } else { 3 };
        if set_index == set_count {
            return Vec::new();
        }
        let Ok(set_index) = u8::try_from(set_index) else {
            return Self::notice("Lựa chọn bộ kích hoạt không hợp lệ");
        };
        let (player, reward_template_id) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(29)
                ^ player.id.0.unsigned_abs().rotate_left(47);
            let outcome = match open_activation_set_box(
                &self.catalog(),
                player,
                selection,
                planet,
                set_index,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome.rewarded_template_id)
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "activation_set_box_bag", &error);
            }
        };
        let catalog = self.catalog();
        let reward_name = catalog
            .items
            .get(&reward_template_id)
            .map_or("trang bị kích hoạt", |template| template.name.as_str());
        let category = if box_template_id == 1703 {
            "Thần Linh"
        } else {
            "Hủy Diệt"
        };
        let mut responses = vec![bag];
        responses.extend(Self::notice(&format!(
            "Bạn đã nhận được {reward_name} {category} kích hoạt",
        )));
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_open_divine_skh_capsule_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::DivineSkhCapsulePlanet(selection),
            "Capsule Thần Linh SKH Tự Chọn\nBước 1/3: Chọn hành tinh trang bị",
            &["Trái Đất", "Namếc", "Xayda", "Từ chối"],
        )
    }

    pub(crate) fn handle_divine_skh_capsule_planet_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        planet: usize,
    ) -> Vec<Message> {
        if planet == 3 {
            return Vec::new();
        }
        let Ok(planet) = u8::try_from(planet) else {
            return Self::notice("Lựa chọn hành tinh không hợp lệ");
        };
        if planet > 2 {
            return Self::notice("Lựa chọn hành tinh không hợp lệ");
        }
        let planet_name = ["Trái Đất", "Namếc", "Xayda"][usize::from(planet)];
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::DivineSkhCapsuleSlot { selection, planet },
            &format!("Capsule Thần Linh SKH ({planet_name})\nBước 2/3: Chọn món trang bị"),
            &["Áo", "Quần", "Găng", "Giầy", "Nhẫn", "Quay lại", "Từ chối"],
        )
    }

    fn open_divine_skh_capsule_set_page(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        planet: u8,
        slot_index: u8,
        page: u8,
    ) -> Vec<Message> {
        const SETS_PER_PAGE: usize = 5;
        let choices = nro_domain::world_boss_rewards::skh_choices_for_planet(planet);
        let page_count = choices.len().div_ceil(SETS_PER_PAGE).max(1);
        let clamped_page = usize::from(page).min(page_count - 1);
        let start = clamped_page * SETS_PER_PAGE;
        let end = (start + SETS_PER_PAGE).min(choices.len());
        let mut buttons: Vec<&str> = choices[start..end].iter().map(|c| c.label).collect();
        if clamped_page + 1 < page_count {
            buttons.push("Trang sau");
        }
        if clamped_page > 0 {
            buttons.push("Trang trước");
        }
        buttons.push("Quay lại");
        buttons.push("Từ chối");

        let planet_name = ["Trái Đất", "Namếc", "Xayda"][usize::from(planet).min(2)];
        let slot_name =
            nro_domain::world_boss_rewards::GEAR_SLOT_LABELS[usize::from(slot_index).min(4)];
        let title = format!(
            "Capsule Thần Linh SKH ({planet_name} - {slot_name})\nBước 3/3: Chọn Set Kích Hoạt (trang {}/{})",
            clamped_page + 1,
            page_count
        );
        self.open_item_menu(
            session,
            player,
            OpenNpcMenuContext::DivineSkhCapsuleSet {
                selection,
                planet,
                slot_index,
                page: clamped_page as u8,
            },
            &title,
            &buttons,
        )
    }

    pub(crate) fn handle_divine_skh_capsule_slot_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        planet: u8,
        choice: usize,
    ) -> Vec<Message> {
        match choice {
            0..=4 => self.open_divine_skh_capsule_set_page(
                session,
                player,
                selection,
                planet,
                choice as u8,
                0,
            ),
            5 => self.handle_open_divine_skh_capsule_menu(session, player, selection),
            6 => Vec::new(),
            _ => Self::notice("Lựa chọn món trang bị không hợp lệ"),
        }
    }

    pub(crate) fn handle_divine_skh_capsule_set_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: BagItemSelection,
        planet: u8,
        slot_index: u8,
        page: u8,
        choice: usize,
    ) -> Vec<Message> {
        const SETS_PER_PAGE: usize = 5;
        let choices = nro_domain::world_boss_rewards::skh_choices_for_planet(planet);
        let page_count = choices.len().div_ceil(SETS_PER_PAGE).max(1);
        let clamped_page = usize::from(page).min(page_count - 1);
        let start = clamped_page * SETS_PER_PAGE;
        let end = (start + SETS_PER_PAGE).min(choices.len());
        let visible = end - start;

        let mut cursor = visible;
        let next_idx = (clamped_page + 1 < page_count).then(|| {
            let idx = cursor;
            cursor += 1;
            idx
        });
        let prev_idx = (clamped_page > 0).then(|| {
            let idx = cursor;
            cursor += 1;
            idx
        });
        let back_idx = cursor;
        let cancel_idx = cursor + 1;

        if Some(choice) == next_idx {
            return self.open_divine_skh_capsule_set_page(
                session,
                player,
                selection,
                planet,
                slot_index,
                (clamped_page + 1) as u8,
            );
        }
        if Some(choice) == prev_idx {
            return self.open_divine_skh_capsule_set_page(
                session,
                player,
                selection,
                planet,
                slot_index,
                clamped_page.saturating_sub(1) as u8,
            );
        }
        if choice == back_idx {
            return self.handle_divine_skh_capsule_planet_selection(
                session,
                player,
                selection,
                usize::from(planet),
            );
        }
        if choice == cancel_idx {
            return Vec::new();
        }
        if choice >= visible {
            return Self::notice("Lựa chọn Set Kích Hoạt không hợp lệ");
        }

        let set_index = (start + choice) as u8;
        let (updated_player, reward_template_id, set_label) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi đã kết thúc");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(29)
                ^ active.id.0.unsigned_abs().rotate_left(47);
            let outcome = match open_divine_skh_choice_capsule(
                &self.catalog(),
                active,
                selection,
                planet,
                slot_index,
                set_index,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (
                active.as_ref().clone(),
                outcome.rewarded_template_id,
                outcome.set_label,
            )
        };
        let bag = match encode_item_bag_update(&self.catalog(), &updated_player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "divine_skh_capsule_bag", &error);
            }
        };
        let catalog = self.catalog();
        let reward_name = catalog
            .items
            .get(&reward_template_id)
            .map_or("trang bị Thần Linh", |template| template.name.as_str());
        let mut responses = vec![bag];
        responses.extend(Self::notice(&format!(
            "Bạn đã nhận được {reward_name} (Set {set_label}) từ Capsule Thần Linh SKH Tự Chọn!",
        )));
        responses.extend(self.personal_drop_update_messages(session, &updated_player));
        responses
    }

    fn handle_capsule_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        selected_template_id: nro_domain::ItemTemplateId,
    ) -> Vec<Message> {
        let Some(current) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
        };
        let choices = self.capsule_map_choices(session.id, &current);
        if choices.is_empty() {
            return Self::notice("Không có bản đồ nào có thể đến bằng Capsule");
        }
        let catalog = self.catalog();
        let maps = choices
            .iter()
            .filter_map(|choice| {
                catalog
                    .maps
                    .get(&choice.map_id)
                    .map(|map| (map, choice.is_previous))
            })
            .collect::<Vec<_>>();
        if maps.len() != choices.len() {
            return Self::notice("Dữ liệu bản đồ Capsule không hợp lệ");
        }
        let map_list = match encode_capsule_map_list(&maps) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "capsule_map_list", &error),
        };

        let mut responses = vec![map_list];
        if selected_template_id.0 == CAPSULE_BUNDLE_TEMPLATE_ID {
            let bag = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                    return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
                };
                let mut candidate = player.as_ref().clone();
                let consumed = match consume_generic_bag_item(
                    &self.catalog(),
                    &mut candidate,
                    selection,
                    unix_time_millis(),
                ) {
                    Ok(template_id) => template_id,
                    Err(error) => return Self::notice(&error.to_string()),
                };
                if consumed != selected_template_id {
                    return Self::notice("Vật phẩm Capsule đã thay đổi, vui lòng thử lại");
                }
                let bag = match encode_item_bag_update(&self.catalog(), &candidate) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "capsule_bag_update", &error);
                    }
                };
                **player = candidate;
                bag
            };
            responses.push(bag);
        }

        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pending_capsule_maps
            .insert(session.id, choices);
        logging::event(
            Level::Info,
            "content",
            "capsule_opened",
            &[
                ("session_id", session.id.to_string()),
                ("player_id", current.id.to_string()),
                ("item_template_id", selected_template_id.to_string()),
                ("source_map", current.map_id.to_string()),
                ("source_zone", current.zone_id.to_string()),
                ("choice_count", maps.len().to_string()),
            ],
        );
        responses
    }

    fn capsule_map_choices(
        &self,
        session_id: u64,
        player: &PlayerSnapshot,
    ) -> Vec<CapsuleMapChoice> {
        let return_zone = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .capsule_return_zones
            .get(&session_id)
            .copied();
        let mut choices = Vec::new();
        let mut seen = HashSet::new();
        let mut push_choice = |map_id: MapId, is_previous: bool| {
            if map_id == player.map_id
                || !seen.insert(map_id)
                || !self.catalog().maps.contains_key(&map_id)
                || self.npc_landing_position(map_id).is_none()
            {
                return;
            }
            choices.push(CapsuleMapChoice {
                map_id,
                is_previous,
            });
        };

        if let Some(zone) = return_zone
            && capsule_return_is_allowed(zone.map_id)
        {
            push_choice(zone.map_id, true);
        }
        let gender = i16::from(gender_code(player.gender));
        for map_id in [
            21 + gender,
            47,
            45,
            0,
            7,
            14,
            5,
            20,
            13,
            24 + gender,
            27,
            19,
            79,
            84,
            154,
        ] {
            push_choice(MapId(map_id), false);
        }
        choices
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn handle_choose_capsule_map(
        &self,
        session: SessionContext,
        index: i8,
    ) -> Vec<Message> {
        let Ok(index) = usize::try_from(index) else {
            return Self::notice("Lựa chọn bản đồ Capsule không hợp lệ");
        };
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi chuyển bản đồ");
        };
        let (choice, return_zone) = {
            let scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let Some(choice) = scheduled
                .pending_capsule_maps
                .get(&session.id)
                .and_then(|choices| choices.get(index))
                .copied()
            else {
                return Self::notice("Hãy mở Capsule trước khi chọn bản đồ");
            };
            (
                choice,
                scheduled.capsule_return_zones.get(&session.id).copied(),
            )
        };
        if choice.map_id == player.map_id {
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .pending_capsule_maps
                .remove(&session.id);
            return Self::notice("Bạn đang ở bản đồ này");
        }
        if capsule_destination_is_restricted(choice.map_id) {
            return Self::notice("Hiện tại không thể vào khu này bằng Capsule");
        }
        if nro_domain::is_home_map(choice.map_id)
            && choice.map_id != nro_domain::home_map_for_gender(player.gender)
        {
            return Self::notice("Không thể vào nhà của người khác");
        }
        let preferred_zone = if choice.is_previous {
            let Some(zone) = return_zone.filter(|zone| zone.map_id == choice.map_id) else {
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .pending_capsule_maps
                    .remove(&session.id);
                return Self::notice("Điểm quay lại của Capsule đã hết hạn");
            };
            Some(zone.zone_id)
        } else {
            None
        };
        let source_zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        logging::event(
            Level::Info,
            "content",
            "capsule_transport_requested",
            &[
                ("session_id", session.id.to_string()),
                ("player_id", player.id.to_string()),
                ("source_map", player.map_id.to_string()),
                ("source_zone", player.zone_id.to_string()),
                ("target_map", choice.map_id.to_string()),
                (
                    "preferred_zone",
                    preferred_zone.map_or_else(|| "auto".to_owned(), |zone| zone.to_string()),
                ),
                ("choice_index", index.to_string()),
                ("is_previous", choice.is_previous.to_string()),
            ],
        );
        let responses = self.handle_spaceship_map_change_with_animation(
            session,
            &player,
            choice.map_id,
            preferred_zone,
            choice.map_id != MapId(0),
        );
        let succeeded = self
            .active_player(session.id)
            .is_some_and(|active| active.map_id == choice.map_id);
        if succeeded {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled.pending_capsule_maps.remove(&session.id);
            if choice.is_previous {
                scheduled.capsule_return_zones.remove(&session.id);
            } else {
                scheduled
                    .capsule_return_zones
                    .insert(session.id, source_zone);
            }
        } else {
            logging::event(
                Level::Warn,
                "content",
                "capsule_transport_failed",
                &[
                    ("session_id", session.id.to_string()),
                    ("player_id", player.id.to_string()),
                    ("source_map", player.map_id.to_string()),
                    ("source_zone", player.zone_id.to_string()),
                    ("target_map", choice.map_id.to_string()),
                    ("choice_index", index.to_string()),
                ],
            );
        }
        responses
    }

    fn handle_porata_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let changed_at = Instant::now();
        let (player, response, point_prefix, bag_update, selected_template_id) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng bông tai Porata");
            };
            let mut candidate = active.as_ref().clone();
            let selected_template_id = match selected_bag_item_template_id(&candidate, selection) {
                Ok(template_id) if matches!(template_id.0, 454 | 921) => template_id,
                _ => return Vec::new(),
            };
            let catalog = self.catalog();
            let Some(template) = catalog.items.get(&selected_template_id) else {
                return Vec::new();
            };
            if i64::from(template.power_required) > candidate.power {
                return nro_services::encode_ok_notice("Sức mạnh không đủ yêu cầu").map_or_else(
                    |error| Self::protocol_failure(session, "porata_power_notice", &error),
                    |message| vec![message],
                );
            }
            let mut compacted = candidate.clone();
            if let Err(error) = compact_porata_bag(&mut compacted) {
                return Self::notice(&error.to_string());
            }
            let bag_update =
                match nro_services::encode_compacted_item_bag_update(&catalog, &compacted) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "porata_bag_update", &error);
                    }
                };
            let Some(pet) = candidate.pet.as_ref() else {
                **active = compacted;
                let mut messages = Self::notice("Không thể thực hiện");
                messages.push(bag_update);
                return messages;
            };
            if pet.fusion_type == nro_services::PET_FUSION_TYPE {
                **active = compacted;
                let mut messages = Self::notice("Không thể thực hiện");
                messages.push(bag_update);
                return messages;
            }
            let is_currently_fused = pet.fusion_type != 0;
            let mut point_prefix = None;
            let response = if is_currently_fused {
                if let Err(error) = finish_pet_fusion(&mut candidate) {
                    return Self::notice(&error.to_string());
                }
                point_prefix = Some((
                    encode_player_stats(&candidate),
                    nro_services::encode_player_hp_observer(&candidate),
                ));
                candidate.refresh_derived_vitals();
                let Some(world_pet) = self.world_pet_for_restore(&candidate, PetStatus::Protect)
                else {
                    return Self::notice("Không thể khôi phục trạng thái đệ tử");
                };
                let mut world_pet = active.preserve_pet_actor(world_pet);
                let mut seed = self.drop_secret
                    ^ self
                        .drop_counter
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    ^ unix_time_nanos();
                let x_offset =
                    i16::try_from(seeded_range_i32(&mut seed, -10, 10)).unwrap_or_default();
                world_pet.spaceship_model = 0;
                match self
                    .world
                    .execute(WorldCommand::AttachPetNearMasterAndUpdateCombat {
                        pet: world_pet,
                        combat: Self::combat_stats(&candidate),
                        x_offset,
                    }) {
                    Ok(response) => response,
                    Err(error) => return Self::notice(&error.to_string()),
                }
            } else {
                if pet.hp <= 0 {
                    **active = compacted;
                    let mut messages = Self::notice("Yêu cầu phải có đệ tử và đệ tử còn sống");
                    messages.push(bag_update);
                    return messages;
                }
                let cooldown = scheduled.fusion_cooldown_remaining(session.id, changed_at);
                if !cooldown.is_zero() {
                    **active = compacted;
                    let elapsed_seconds = scheduled
                        .last_pet_unfusions
                        .get(&session.id)
                        .map_or(0, |last| {
                            changed_at.saturating_duration_since(*last).as_secs()
                        });
                    let seconds = (nro_services::PET_UNFUSION_COOLDOWN_MS / 1_000)
                        .saturating_sub(elapsed_seconds);
                    let mut messages = Self::notice(&format!("Vui lòng đợi {seconds} giây nữa"));
                    messages.push(bag_update);
                    return messages;
                }
                if let Some(pet) = candidate.pet.as_mut()
                    && pet.status == i8::from(PetStatus::Fusion)
                {
                    pet.status = i8::from(PetStatus::Follow);
                }
                let result = if selected_template_id.0 == 921 {
                    begin_porata2_fusion(&mut candidate)
                } else {
                    begin_porata_fusion(&mut candidate)
                };
                if let Err(error) = result {
                    return Self::notice(&error.to_string());
                }
                let Some(pet) = self.world_pet_for_restore(&candidate, PetStatus::Follow) else {
                    return Self::notice("Không thể đồng bộ trạng thái hợp thể của đệ tử");
                };
                let pet = active.preserve_pet_actor(pet);
                match self.world.execute(WorldCommand::FusePetAndUpdateCombat {
                    pet,
                    combat: Self::combat_stats(&candidate),
                }) {
                    Ok(response) => response,
                    Err(error) => return Self::notice(&error.to_string()),
                }
            };
            scheduled.pet_fusions.remove(&session.id);
            if is_currently_fused {
                scheduled.last_pet_unfusions.insert(session.id, changed_at);
            }
            active.capture_pet_world_response(&response, &mut candidate);
            candidate.inventory = compacted.inventory;
            candidate.inventory_slot_created_at_ms = compacted.inventory_slot_created_at_ms;
            **active = candidate.clone();
            active.pet_fusion_generation = active.pet_fusion_generation.wrapping_add(1);
            (
                candidate,
                response,
                point_prefix,
                bag_update,
                selected_template_id,
            )
        };

        let mut messages = Vec::new();
        if let Some((point, hp)) = point_prefix {
            if !self.queue_pet_owner_prefix(session, &player, vec![point.clone()]) {
                messages.push(point);
            }
            self.broadcast_player_effect_messages(&player, &[hp]);
        }
        self.dispatch_world_response(&response);
        let fusion_type = player.pet.as_ref().map_or(0, |pet| pet.fusion_type);
        let effect = encode_fusion_effect(fusion_type, player.id);
        let aura = nro_services::encode_player_aura(&self.catalog(), &player);
        let appearance = encode_player_appearance(&self.catalog(), &player);
        let point = encode_player_stats(&player);
        let hp = nro_services::encode_player_hp_observer(&player);
        messages.push(effect.clone());
        if fusion_type != 0 && selected_template_id.0 == 921 {
            messages.extend([point, aura.clone(), appearance.clone()]);
            self.broadcast_player_effect_messages(&player, &[effect, hp, aura, appearance]);
        } else {
            messages.extend([aura.clone(), appearance.clone(), point]);
            self.broadcast_player_effect_messages(&player, &[effect, aura, appearance, hp]);
        }
        messages.push(bag_update);
        messages
    }

    pub(super) fn queue_pet_owner_prefix(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        prefix: Vec<Message>,
    ) -> bool {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        let Some(sender) = outbound.get(&session.id) else {
            return false;
        };
        let Some(actor) =
            super::player_publication::player_initializer_context(&sessions, session.id, player)
        else {
            return true;
        };
        let Some(authorization) = actor.publication else {
            return true;
        };
        if let Some(Err(error)) =
            super::player_publication::publish_player_batch(&[authorization], || {
                sender.send_all_reliable(prefix)
            })
        {
            logging::event(
                Level::Warn,
                "network",
                "pet_owner_prefix_rejected",
                &[
                    ("session_id", session.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        true
    }

    fn handle_time_ring_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let player = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let selected_template_id = match selected_bag_item_template_id(player, selection) {
                Ok(template_id) if template_id.0 == TIME_RING_TEMPLATE_ID => template_id,
                Ok(_) => return Self::notice("Vật phẩm đã chọn không phải nhẫn thời gian"),
                Err(error) => return Self::notice(&error.to_string()),
            };
            let catalog = self.catalog();
            let Some(template) = catalog.items.get(&selected_template_id) else {
                return Self::notice("Không tìm thấy dữ liệu nhẫn thời gian");
            };
            if i64::from(template.power_required) > player.power {
                return Self::notice("Bạn chưa đủ sức mạnh để sử dụng vật phẩm này");
            }
            player.as_ref().clone()
        };
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "time_ring_bag_update", &error),
        };
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled.pending_calick_transports.remove(&session.id);
            scheduled.pending_time_ring_transports.insert(session.id);
        }

        let mut responses = vec![encode_time_transport(
            TIME_RING_TRANSPORT_SECONDS,
            TIME_RING_TRANSPORT_TYPE,
        )];
        responses.push(bag);
        responses
    }

    pub(super) fn try_feed_charmed_pet(&self, session_id: u64) {
        let gate = self.session_request_gate(session_id);
        let Ok(_request) = gate.try_lock() else {
            return;
        };
        let now = Instant::now();
        let now_ms = unix_time_millis();
        let (player, bag) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if sessions.current_owner_for_session(session_id).is_none() {
                return;
            }
            let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                return;
            };
            if !active.charms.active_at(ItemTemplateId(522), now_ms) {
                return;
            }
            let (Some(pet), Some(actor)) = (active.pet.as_ref(), active.pet_actor.as_ref()) else {
                return;
            };
            if !PetStatus::try_from(pet.status).is_ok_and(PetStatus::is_world_present) {
                return;
            }
            let mut pea_uses = self
                .last_pea_uses
                .lock()
                .expect("pea cooldown registry poisoned");
            if pea_cooldown_active(&pea_uses, session_id, now) {
                return;
            }

            let catalog = self.catalog();
            let mut candidate = active.as_ref().clone();
            let Ok(recovery) = consume_pet_senzu_bean(&catalog, &mut candidate, now_ms) else {
                return;
            };
            let restore_stamina =
                pet.stamina <= 0 && candidate.pet.as_ref().is_some_and(|pet| pet.stamina > 0);
            let Ok(bag) = encode_item_bag_update(&catalog, &candidate) else {
                return;
            };
            let Ok(response) = self.world.execute(WorldCommand::FeedOwnerPet {
                master_id: candidate.id,
                session_id,
                pet_identity: actor.identity.clone(),
                zone: ZoneKey {
                    map_id: candidate.map_id,
                    zone_id: candidate.zone_id,
                },
                recovery,
                restore_stamina,
            }) else {
                return;
            };
            if response.updates.is_empty() {
                return;
            }
            active.capture_pet_world_response(&response, &mut candidate);
            **active = candidate.clone();
            pea_uses.insert(session_id, now);
            (candidate, bag)
        };
        if let Some(pet) = &player.pet {
            self.send_session_messages(
                session_id,
                vec![encode_pet_ate_bean(player.id, pet), bag],
                "pet_automatic_bean",
            );
            self.broadcast_pet_ate_bean(&player);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_consumable_bag_item_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
        is_bean: bool,
    ) -> Vec<Message> {
        let now = Instant::now();
        let now_ms = unix_time_millis();
        let (player, outcome, pet_ate_bean) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let mut pea_uses = is_bean.then(|| {
                self.last_pea_uses
                    .lock()
                    .expect("pea cooldown registry poisoned")
            });
            if pea_uses
                .as_ref()
                .is_some_and(|uses| pea_cooldown_active(uses, session.id, now))
            {
                return Vec::new();
            }
            let previous_pet = active.pet.clone();
            let pet_status = active.pet.as_ref().and_then(|pet| {
                (pet.hp > 0)
                    .then(|| PetStatus::try_from(pet.status).ok())
                    .flatten()
                    .filter(|status| status.is_world_present())
            });
            let mut candidate = active.as_ref().clone();
            let outcome = match use_bag_item(&self.catalog(), &mut candidate, selection, now_ms) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let pet_ate_bean = if outcome.stamina_recovered == 0 {
                pet_status.is_some_and(|status| {
                    let Some(world_pet) = self.world_pet_with_status(&candidate, status) else {
                        candidate.pet.clone_from(&previous_pet);
                        return false;
                    };
                    match self.world.execute(WorldCommand::SyncPet {
                        master_id: candidate.id,
                        sync: world_pet.sync_state(),
                    }) {
                        Ok(_) => true,
                        Err(error) => {
                            candidate.pet.clone_from(&previous_pet);
                            logging::event(
                                Level::Warn,
                                "pet",
                                "bean_pet_world_sync_failed",
                                &[
                                    ("session_id", session.id.to_string()),
                                    ("player_id", candidate.id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            false
                        }
                    }
                })
            } else {
                false
            };
            **active = candidate.clone();
            if let Some(uses) = pea_uses.as_mut() {
                uses.insert(session.id, now);
            }
            (candidate, outcome, pet_ate_bean)
        };

        let senzu_buff = outcome.consumed_template_id == SENZU_BEAN_11_TEMPLATE_ID;
        if senzu_buff {
            let effect = LegacyItemTimeEffect::SenzuBean11;
            let state_key = TimedItemStateKey::Legacy(effect);
            let remaining_ms = player.item_time.legacy_effect_remaining_ms(effect, now_ms);
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .timed_item_expiries
                .insert(
                    (session.id, state_key),
                    PendingTimedItemExpiry {
                        session,
                        state_key,
                        icon_id: SENZU_BEAN_11_ICON_ID,
                        completes_at: now + Duration::from_millis(remaining_ms),
                    },
                );
        }

        let world_command = if outcome.stamina_recovered > 0 {
            WorldCommand::UpdatePlayerCombatState {
                player_id: player.id,
                effects: Self::combat_effects(&player, unix_time_millis()),
                stamina: player.stamina,
            }
        } else {
            WorldCommand::UpdateCombat {
                player_id: player.id,
                combat: Self::combat_stats(&player),
            }
        };
        if let Err(error) = self.world.execute(world_command) {
            logging::event(
                Level::Warn,
                "world",
                "item_vitals_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if outcome.stamina_recovered == 0 {
            self.broadcast_player_ate_bean(&player);
            if pet_ate_bean {
                self.broadcast_pet_ate_bean(&player);
            }
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "item_bag_update", &error),
        };
        let mut responses = if outcome.stamina_recovered > 0 {
            let text = if outcome.consumed_template_id.0 == 211 {
                "Thể lực của bạn đã được hồi phục 100%"
            } else {
                "Thể lực của bạn đã được hồi phục 20%"
            };
            let notice = match encode_notice(text) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "grape_notice", &error),
            };
            vec![notice, encode_player_stamina(player.stamina), bag]
        } else {
            let mut messages = vec![encode_player_hp(&player), encode_player_mp(&player)];
            if pet_ate_bean && let Some(pet) = player.pet.as_ref() {
                messages.push(encode_pet_ate_bean(player.id, pet));
                match encode_zone_chat(PlayerId(player.id.0.saturating_neg()), "Cám ơn sư phụ")
                {
                    Ok(message) => messages.push(message),
                    Err(error) => {
                        return Self::protocol_failure(session, "pet_bean_chat", &error);
                    }
                }
            }
            messages.push(bag);
            messages
        };
        if senzu_buff {
            responses.insert(0, encode_player_stats(&player));
            responses.extend(encode_supported_item_times(&player, now_ms));
        }
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_timed_bag_item_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let started_at = Instant::now();
        let now_ms = unix_time_millis();
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let outcome = match use_timed_bag_item(&self.catalog(), player, selection, now_ms) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };

        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .timed_item_expiries
            .insert(
                (session.id, outcome.state_key),
                PendingTimedItemExpiry {
                    session,
                    state_key: outcome.state_key,
                    icon_id: outcome.icon_id,
                    completes_at: started_at + Duration::from_millis(outcome.remaining_ms),
                },
            );
        if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(&player),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_combat_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("item_id", outcome.consumed_template_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Err(error) = self.world.execute(WorldCommand::UpdatePlayerCombatState {
            player_id: player.id,
            effects: Self::combat_effects(&player, now_ms),
            stamina: player.stamina,
        }) {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_effect_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("item_id", outcome.consumed_template_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Some(world_pet) = self.world_pet(&player)
            && let Err(error) = self.world.execute(WorldCommand::SyncPet {
                master_id: player.id,
                sync: world_pet.sync_state(),
            })
            && !matches!(&error, WorldError::PetNotFound(_))
        {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_pet_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("item_id", outcome.consumed_template_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "timed_item_bag_update", &error),
        };
        let mut responses = vec![encode_player_stats(&player)];
        if let Some(icon_id) = outcome
            .replaced_icon_id
            .filter(|icon_id| *icon_id != outcome.icon_id)
        {
            responses.push(encode_item_time(icon_id, 0));
        }
        responses.extend(encode_supported_item_times(&player, now_ms));
        responses.push(bag);
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_skill_book_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi học kỹ năng");
            };
            let outcome =
                match learn_skill_book(&self.catalog(), player, selection, unix_time_millis()) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            (player.as_ref().clone(), outcome)
        };

        if let Some(skill) = self.active_skill(&player, outcome.skill_template_id)
            && let Err(error) = self.world.execute(WorldCommand::LearnSkill {
                player_id: player.id,
                skill,
            })
        {
            logging::event(
                Level::Warn,
                "world",
                "learn_skill_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("skill_id", outcome.skill_template_id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "item_bag_update", &error),
        };
        let mut responses = vec![
            encode_skill_book_result(outcome.skill_id, outcome.learned_new),
            bag,
        ];
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_pet_skill_book_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, _outcome, response, pet_id) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nâng cấp kỹ năng đệ tử");
            };
            let mut candidate = active.as_ref().clone();
            let outcome = match upgrade_pet_skill(
                &self.catalog(),
                &mut candidate,
                selection,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let pet_id = PlayerId(candidate.id.0.saturating_neg());
            let response = match candidate.pet.as_ref().and_then(|pet| {
                PetStatus::try_from(pet.status)
                    .ok()
                    .map(|status| (pet, status))
            }) {
                Some((pet, status)) if status.is_world_present() && pet.hp > 0 => {
                    let Some(world_pet) = self.world_pet_with_status(&candidate, status) else {
                        return Self::notice("Không thể áp dụng nâng cấp kỹ năng đệ tử");
                    };
                    match self.world.execute(WorldCommand::SyncPet {
                        master_id: candidate.id,
                        sync: world_pet.sync_state(),
                    }) {
                        Ok(response) => response,
                        Err(error) => {
                            logging::event(
                                Level::Warn,
                                "pet",
                                "skill_upgrade_world_rejected",
                                &[
                                    ("session_id", session.id.to_string()),
                                    ("player_id", candidate.id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            return Self::notice("Không thể áp dụng nâng cấp kỹ năng đệ tử");
                        }
                    }
                }
                _ => WorldResponse::default(),
            };
            **active = candidate.clone();
            (candidate, outcome, response, pet_id)
        };

        self.dispatch_world_response(&response);
        let mut responses = match encode_zone_chat(pet_id, "Cám ơn sư phụ") {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "pet_skill_upgrade_chat", &error),
        };
        match encode_pet_information(&self.catalog(), &player, self.client_version(session.id)) {
            Ok(messages) => responses.extend(messages),
            Err(error) => return Self::protocol_failure(session, "pet_skill_upgrade_info", &error),
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "pet_skill_upgrade_bag", &error),
        };
        responses.push(bag);
        responses
    }

    fn handle_pet_skill_replacement_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome, response, pet_id) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi đổi kỹ năng đệ tử");
            };
            let mut candidate = active.as_ref().clone();
            let outcome = match replace_pet_skill(
                &self.catalog(),
                &mut candidate,
                selection,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let pet_id = PlayerId(candidate.id.0.saturating_neg());
            let response = match candidate.pet.as_ref().and_then(|pet| {
                PetStatus::try_from(pet.status)
                    .ok()
                    .map(|status| (pet, status))
            }) {
                Some((pet, status)) if status.is_world_present() && pet.hp > 0 => {
                    let Some(world_pet) = self.world_pet_with_status(&candidate, status) else {
                        return Self::notice("Không thể áp dụng thay đổi kỹ năng đệ tử");
                    };
                    match self.world.execute(WorldCommand::SyncPet {
                        master_id: candidate.id,
                        sync: world_pet.sync_state(),
                    }) {
                        Ok(response) => response,
                        Err(error) => {
                            logging::event(
                                Level::Warn,
                                "pet",
                                "skill_replacement_world_rejected",
                                &[
                                    ("session_id", session.id.to_string()),
                                    ("player_id", candidate.id.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            return Self::notice("Không thể áp dụng thay đổi kỹ năng đệ tử");
                        }
                    }
                }
                _ => WorldResponse::default(),
            };
            **active = candidate.clone();
            (candidate, outcome, response, pet_id)
        };

        self.dispatch_world_response(&response);
        let catalog = self.catalog();
        let skill_name = catalog
            .skill_level_any_class(outcome.skill_template_id, 1)
            .map_or("kỹ năng mới", |(template, _)| template.name.as_str());
        let chat = format!(
            "Chiêu {} của con đã thành {}!",
            outcome.skill_index.saturating_add(1),
            skill_name
        );
        let mut responses = match encode_zone_chat(pet_id, &chat) {
            Ok(message) => vec![message],
            Err(error) => {
                return Self::protocol_failure(session, "pet_skill_replacement_chat", &error);
            }
        };
        match encode_pet_information(&self.catalog(), &player, self.client_version(session.id)) {
            Ok(messages) => responses.extend(messages),
            Err(error) => {
                return Self::protocol_failure(session, "pet_skill_replacement_info", &error);
            }
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "pet_skill_replacement_bag", &error);
            }
        };
        responses.push(bag);
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }

    fn handle_pet_skill_replacement_box_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mở hộp kỹ năng đệ tử");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(17)
                ^ player.id.0.unsigned_abs().rotate_left(37);
            let outcome = match open_pet_skill_replacement_box(
                &self.catalog(),
                player,
                selection,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "pet_skill_replacement_box_bag", &error);
            }
        };
        let catalog = self.catalog();
        let reward_name = catalog
            .items
            .get(&outcome.rewarded_template_id)
            .map_or("sách đổi kỹ năng đệ tử", |template| {
                template.name.as_str()
            });
        let mut responses = vec![bag];
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(&format!("Bạn đã nhận được {reward_name}")));
        responses
    }

    fn handle_random_reward_box_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mở hộp quà");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(11)
                ^ player.id.0.unsigned_abs().rotate_left(29);
            let outcome = match open_random_reward_box(
                &self.catalog(),
                player,
                selection,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "reward_box_bag", &error),
        };
        let catalog = self.catalog();
        let reward_name = catalog
            .items
            .get(&outcome.rewarded_template_id)
            .map_or("vật phẩm phần thưởng", |template| {
                template.name.as_str()
            });
        let notice_text = match outcome.consumed_template_id.0 {
            1560 => format!("Bạn mở rương nhận được {reward_name}"),
            628 => format!("Bạn đã nhận được cải trang {reward_name}"),
            648 => format!("Bạn mở hộp quà Giáng Sinh nhận được {reward_name}"),
            736 => format!("Bạn mở hộp quà 5 sao nhận được {reward_name}"),
            1591 | 1592 | 1594 => {
                format!("Bạn mở hộp nhận được cải trang VIP {reward_name} với 10 dòng ẩn!")
            }
            _ => format!("Bạn đã nhận được {reward_name}"),
        };
        let mut responses = vec![bag];
        if matches!(outcome.consumed_template_id.0, 648 | 736) {
            responses.push(encode_currency(&player, self.client_version(session.id)));
        }
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(&notice_text));
        if outcome.show_open_effect {
            responses.push(encode_open_item_effect(
                outcome.source_icon_id,
                outcome.reward_icon_id,
            ));
        }
        responses
    }

    fn handle_mysterious_capsule_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mở Capsule bí ẩn");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(17)
                ^ player.id.0.unsigned_abs().rotate_left(37);
            let outcome = match open_mysterious_capsule(
                &self.catalog(),
                player,
                selection,
                unix_time_millis(),
                seed,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "mysterious_capsule_bag", &error);
            }
        };
        let mut responses = vec![bag];
        responses.extend(self.personal_drop_update_messages(session, &player));
        if let Some(rewarded_template_id) = outcome.rewarded_template_id {
            let catalog = self.catalog();
            let reward_name = catalog
                .items
                .get(&rewarded_template_id)
                .map_or("vật phẩm phần thưởng", |template| {
                    template.name.as_str()
                });
            responses.extend(Self::notice(&format!("Bạn đã nhận được {reward_name}")));
        } else {
            responses.extend(Self::notice(&format!(
                "Bạn đã nhận được {} vàng",
                outcome.gold_rewarded
            )));
            responses.push(encode_currency(&player, self.client_version(session.id)));
        }
        responses.push(encode_open_item_effect(
            outcome.source_icon_id,
            outcome.reward_icon_id,
        ));
        responses
    }

    fn handle_santa_consumable_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(17)
                ^ player.id.0.unsigned_abs().rotate_left(37);
            let outcome =
                match use_santa_consumable(&catalog, player, selection, unix_time_millis(), seed) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&catalog, &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "santa_consumable_bag", &error),
        };
        let mut responses = vec![bag];
        let text = match outcome {
            SantaConsumableOutcome::Crystal(Some(template_id)) => {
                let name = catalog
                    .items
                    .get(&template_id)
                    .map_or("Sao Pha Lê", |item| item.name.as_str());
                format!("Bạn đã nhận được {name}")
            }
            SantaConsumableOutcome::Crystal(None) => {
                "Lần này bạn không nhận được Sao Pha Lê".to_owned()
            }
            SantaConsumableOutcome::TrainingArmorMinutes(added, location) => {
                let update = match location {
                    TrainingArmorLocation::Body => Some(encode_item_body_update(&catalog, &player)),
                    TrainingArmorLocation::Bag => None,
                    TrainingArmorLocation::Box => Some(encode_item_box_update(&catalog, &player)),
                };
                if let Some(update) = update {
                    match update {
                        Ok(message) => responses.push(message),
                        Err(error) => {
                            return Self::protocol_failure(
                                session,
                                "santa_consumable_armor",
                                &error,
                            );
                        }
                    }
                }
                format!("Giáp tập luyện đã được cộng {added} phút")
            }
        };
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(&text));
        responses
    }

    fn handle_krai_capsule_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mở Capsule Krai");
            };
            let outcome =
                match open_krai_capsule(&self.catalog(), player, selection, unix_time_millis()) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "krai_capsule_bag", &error),
        };
        let mut responses = vec![bag];
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(&format!(
            "Bạn đã nhận được {} xu chill",
            outcome.rewarded_quantity
        )));
        responses
    }

    fn handle_bean_pack_use(
        &self,
        session: SessionContext,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        let (player, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi sử dụng vật phẩm");
            };
            let outcome =
                match open_bean_pack(&self.catalog(), player, selection, unix_time_millis()) {
                    Ok(outcome) => outcome,
                    Err(error) => return Self::notice(&error.to_string()),
                };
            (player.as_ref().clone(), outcome)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "bean_pack_bag", &error),
        };
        let catalog = self.catalog();
        let bean_name = catalog
            .items
            .get(&outcome.bean_template_id)
            .map_or("Đậu thần", |t| t.name.as_str());
        let mut responses = vec![bag];
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses.extend(Self::notice(&format!(
            "Bạn nhận được {} {}",
            outcome.bean_quantity, bean_name
        )));
        responses
    }

    pub(crate) fn handle_discard_confirmation(
        &self,
        session: SessionContext,
        container: i8,
        slot: i8,
    ) -> Vec<Message> {
        let Ok(container_kind) = PlayerItemContainer::try_from(container) else {
            return Vec::new();
        };
        let Ok(slot_index) = usize::try_from(slot) else {
            return Vec::new();
        };
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi vứt vật phẩm");
        };
        if self
            .interactions
            .lock()
            .expect("interaction registry poisoned")
            .trades
            .by_player
            .contains_key(&player.id)
        {
            return Self::notice("Không thể vứt vật phẩm khi đang giao dịch");
        }
        if discard_is_restricted_map(player.map_id) {
            return Self::notice("Không thể vứt vật phẩm tại bản đồ này");
        }
        let item_name =
            match discard_item_name(&self.catalog(), &player, container_kind, slot_index) {
                Ok(item_name) => item_name,
                Err(error) => return Self::notice(&error.to_string()),
            };
        let text = format!("Bạn chắc chắn muốn vứt {item_name}?");
        match encode_item_action_confirmation(1, container, slot, &text) {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(session, "discard_confirmation", &error),
        }
    }

    pub(crate) fn handle_discard_item(
        &self,
        session: SessionContext,
        container: i8,
        slot: i8,
    ) -> Vec<Message> {
        let Ok(container_kind) = PlayerItemContainer::try_from(container) else {
            return Vec::new();
        };
        let Ok(slot_index) = usize::try_from(slot) else {
            return Vec::new();
        };
        let Some(player_pre) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi vứt vật phẩm");
        };
        if self
            .interactions
            .lock()
            .expect("interaction registry poisoned")
            .trades
            .by_player
            .contains_key(&player_pre.id)
        {
            return Self::notice("Không thể vứt vật phẩm khi đang giao dịch");
        }
        let (player, outcome, previous_pet_follow, previous_companion) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi vứt vật phẩm");
            };
            if discard_is_restricted_map(player.map_id) {
                return Self::notice("Không thể vứt vật phẩm tại bản đồ này");
            }
            let previous_pet_follow = equipped_pet_follow(&self.catalog(), player);
            let previous_companion = self.world_companion(player);
            let outcome = match discard_item(
                &self.catalog(),
                player,
                container_kind,
                slot_index,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (
                player.as_ref().clone(),
                outcome,
                previous_pet_follow,
                previous_companion,
            )
        };

        let mut responses = Vec::new();
        let current_companion = self.world_companion(&player);
        self.sync_companion_transition(previous_companion, current_companion);
        let current_pet_follow = equipped_pet_follow(&self.catalog(), &player);
        if previous_pet_follow != current_pet_follow {
            let message = encode_pet_follow(player.id, current_pet_follow);
            self.broadcast_pet_follow_state(&player, current_pet_follow);
            responses.push(message);
        }
        if outcome.bag_changed {
            match encode_item_bag_update(&self.catalog(), &player) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "item_bag_update", &error),
            }
        }
        if outcome.body_changed {
            if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
                player_id: player.id,
                combat: Self::combat_stats(&player),
            }) {
                logging::event(
                    Level::Warn,
                    "world",
                    "discard_stats_update_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
            if let Err(error) = self.world.execute(WorldCommand::UpdatePlayerCombatState {
                player_id: player.id,
                effects: Self::combat_effects(&player, unix_time_millis()),
                stamina: player.stamina,
            }) {
                logging::event(
                    Level::Warn,
                    "world",
                    "discard_effects_update_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
            match encode_item_body_update(&self.catalog(), &player) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "item_body_update", &error),
            }
            responses.push(encode_player_appearance(&self.catalog(), &player));
            self.broadcast_player_appearance(&player);
        }
        responses.push(encode_player_stats(&player));
        match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "item_bag_update", &error),
        }
        responses.extend(self.personal_drop_update_messages(session, &player));
        responses
    }
}

pub(super) fn compact_porata_bag(
    player: &mut PlayerSnapshot,
) -> Result<(), nro_services::ItemTransferError> {
    if player.inventory_slot_created_at_ms.len() != player.inventory_capacity {
        return Err(nro_services::ItemTransferError::InvalidState);
    }
    loop {
        let first_empty = (0..player.inventory_capacity).find(|slot| {
            !player
                .inventory
                .iter()
                .any(|item| usize::from(item.slot) == *slot)
        });
        let last_occupied = player
            .inventory
            .iter()
            .map(|item| usize::from(item.slot))
            .max();
        let Some((first, last)) = first_empty
            .zip(last_occupied)
            .filter(|(first, last)| first < last)
        else {
            break;
        };
        if last >= player.inventory_capacity {
            return Err(nro_services::ItemTransferError::InvalidSlot);
        }
        let last_item = player
            .inventory
            .iter_mut()
            .find(|item| usize::from(item.slot) == last)
            .ok_or(nro_services::ItemTransferError::InvalidState)?;
        last_item.slot =
            u16::try_from(first).map_err(|_| nro_services::ItemTransferError::InvalidSlot)?;
        player.inventory_slot_created_at_ms.swap(first, last);
    }
    player.inventory.sort_by_key(|item| item.slot);
    Ok(())
}
