use super::{
    PET_FUSION_RETRY_DELAY, PendingPetFusion, RuntimeHandler, SessionState, pet_status_text,
    pet_appearance_parts, seeded_range_i32, unix_time_millis, unix_time_nanos,
};
use crate::logging::{self, Level};
use nro_domain::{PetStatus, PlayerId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    PET_FUSION_DURATION_MS, PET_FUSION_TYPE, absorb_pet_with_htvv, begin_pet_fusion,
    consume_generic_bag_item, encode_fusion_effect, encode_fusion_item_time, encode_have_pet,
    encode_htvv_potential_gain, encode_item_bag_update, encode_pet_appearance, encode_pet_information,
    encode_player_appearance, encode_player_stats, encode_zone_chat, finish_pet_fusion,
};
use nro_world::{WorldCommand, WorldError, WorldResponse};
use std::time::{Duration, Instant};

impl RuntimeHandler {
    pub(crate) fn handle_pet_rename_chat(
        &self,
        session: SessionContext,
        name_raw: &str,
    ) -> Vec<Message> {
        let name = name_raw.trim();
        if name.is_empty()
            || name.len() > 10
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            return Self::notice("Tên không hợp lệ (tối đa 10 ký tự, không chứa ký tự đặc biệt)");
        }
        let (updated_player, world_pet) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi đặt tên đệ tử");
            };
            if active.pet.is_none() {
                return Self::notice("Bạn chưa có đệ tử");
            }
            let item_pos = active
                .inventory
                .iter()
                .position(|item| item.template_id.0 == 400);
            let Some(pos) = item_pos else {
                return Self::notice("Bạn cần thẻ đặt tên đệ tử, mua tại Santa");
            };
            let mut candidate = active.as_ref().clone();
            let now_ms = unix_time_millis();
            let slot = usize::from(candidate.inventory[pos].slot);
            if let Err(error) = consume_generic_bag_item(
                &self.catalog(),
                &mut candidate,
                nro_services::BagItemSelection::Slot(slot),
                now_ms,
            ) {
                return Self::notice(&error.to_string());
            }
            if let Some(pet) = candidate.pet.as_mut() {
                pet.name = format!("${}", name.to_lowercase());
            }
            if let Err(error) = candidate.validate() {
                return Self::notice(&error.to_string());
            }
            let world_pet = candidate.pet.as_ref().and_then(|pet| {
                (pet.hp > 0)
                    .then(|| PetStatus::try_from(pet.status).ok())
                    .flatten()
                    .filter(|status| status.is_world_present())
                    .and_then(|status| self.world_pet_with_status(&candidate, status))
            });
            active.replace_dirty(candidate.clone());
            (candidate, world_pet)
        };
        if let Some(world_pet) = world_pet {
            let _ = self.world.execute(WorldCommand::SyncPet {
                master_id: updated_player.id,
                sync: world_pet.sync_state(),
            });
        }
        let bag = match encode_item_bag_update(&self.catalog(), &updated_player) {
            Ok(msg) => msg,
            Err(error) => return Self::protocol_failure(session, "pet_rename_bag", &error),
        };
        let mut responses = vec![bag];
        responses.extend(Self::notice(&format!("Đã đổi tên đệ tử thành {name}")));
        responses
    }

    pub(crate) fn handle_pet_information(&self, session: SessionContext) -> Vec<Message> {
        let client_version = self.client_version(session.id);
        self.with_active_player(session.id, |player| {
            let catalog = self.catalog();
            let mut messages = match encode_pet_information(&catalog, player, client_version) {
                Ok(messages) => messages,
                Err(error) => return Self::protocol_failure(session, "pet_information", &error),
            };
            if let Some(pet) = player.pet.as_ref().filter(|pet| {
                pet.hp <= 0 || !PetStatus::try_from(pet.status).is_ok_and(PetStatus::is_world_present)
            }) {
                let (head, body, leg) = pet_appearance_parts(&catalog, pet);
                messages.push(encode_pet_appearance(
                    PlayerId(player.id.0.saturating_neg()),
                    head,
                    body,
                    leg,
                ));
            }
            messages
        })
        .unwrap_or_default()
    }

    pub(crate) fn pet_fusion_remaining_ms(
        &self,
        session_id: u64,
        fallback_ms: u64,
        now: Instant,
    ) -> u64 {
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pet_fusions
            .get(&session_id)
            .map_or(fallback_ms, |pending| {
                u64::try_from(
                    pending
                        .completes_at
                        .saturating_duration_since(now)
                        .as_millis(),
                )
                .unwrap_or(u64::MAX)
            })
    }

    pub(crate) fn sync_pet_fusion_remaining_for_session(&self, session_id: u64, now: Instant) {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let remaining = scheduled.pet_fusions.get(&session_id).map_or(0, |pending| {
            u64::try_from(
                pending
                    .completes_at
                    .saturating_duration_since(now)
                    .as_millis(),
            )
            .unwrap_or(u64::MAX)
        });
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if let Some(SessionState::Active(player)) = sessions.get_mut(&session_id)
            && let Some(pet) = player.pet.as_mut()
            && pet.fusion_type == PET_FUSION_TYPE
        {
            pet.fusion_remaining_ms = remaining;
        }
    }

    pub(crate) fn sync_pet_fusion_remaining(&self, now: Instant) {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        for (session_id, state) in sessions.iter_mut() {
            let SessionState::Active(player) = state else {
                continue;
            };
            let Some(pet) = player.pet.as_mut() else {
                continue;
            };
            if pet.fusion_type != PET_FUSION_TYPE {
                continue;
            }
            pet.fusion_remaining_ms = scheduled.pet_fusions.get(session_id).map_or(0, |pending| {
                u64::try_from(
                    pending
                        .completes_at
                        .saturating_duration_since(now)
                        .as_millis(),
                )
                .unwrap_or(u64::MAX)
            });
        }
    }

    pub(crate) fn handle_pet_fusion(&self, session: SessionContext) -> Vec<Message> {
        let started_at = Instant::now();
        let (player, response, prefix, started) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi hợp thể với đệ tử");
            };
            let Some(existing_pet) = active.pet.as_ref() else {
                return Vec::new();
            };
            if existing_pet.fusion_type != 0 || existing_pet.hp <= 0 {
                return Self::notice("Không thể thực hiện");
            }
            let pet_id = PlayerId(active.id.0.saturating_neg());
            let status_text = pet_status_text(existing_pet.type_pet, PetStatus::Fusion);
            let chat = match encode_zone_chat(pet_id, status_text) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "pet_fusion_chat", &error),
            };
            let cooldown = scheduled.fusion_cooldown_remaining(session.id, started_at);
            if !cooldown.is_zero() {
                let elapsed_seconds = scheduled
                    .last_pet_unfusions
                    .get(&session.id)
                    .map_or(0, |last| {
                        started_at.saturating_duration_since(*last).as_secs()
                    });
                let seconds = (nro_services::PET_UNFUSION_COOLDOWN_MS / 1_000)
                    .saturating_sub(elapsed_seconds);
                let mut prefix = vec![chat];
                prefix.extend(Self::notice(&format!("Vui lòng đợi {seconds} giây nữa")));
                let Some(actor) = active.pet_actor.as_ref() else {
                    return Self::notice("Không thể thực hiện");
                };
                let response = match self.world.execute(WorldCommand::SetPetFusionWaiting {
                    master_id: active.id,
                    identity: actor.identity.clone(),
                    session_id: session.id,
                }) {
                    Ok(response) => response,
                    Err(_) => return Self::notice("Không thể thực hiện"),
                };
                let mut candidate = active.as_ref().clone();
                active.capture_pet_world_response(&response, &mut candidate);
                **active = candidate.clone();
                (candidate, response, prefix, false)
            } else {
                let mut candidate = active.as_ref().clone();
                if let Some(pet) = candidate.pet.as_mut()
                    && pet.status == i8::from(PetStatus::Fusion)
                {
                    pet.status = i8::from(PetStatus::Follow);
                }
                if let Err(error) = begin_pet_fusion(&mut candidate) {
                    return Self::notice(&error.to_string());
                }
                let Some(pet) = self.world_pet_for_restore(&candidate, PetStatus::Follow) else {
                    return Self::notice("Không thể đồng bộ trạng thái hợp thể của đệ tử");
                };
                let pet = active.preserve_pet_actor(pet);
                let response = match self.world.execute(WorldCommand::FusePetAndUpdateCombat {
                    pet,
                    combat: Self::combat_stats(&candidate),
                }) {
                    Ok(response) => response,
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "pet",
                            "fusion_world_rejected",
                            &[
                                ("session_id", session.id.to_string()),
                                ("player_id", candidate.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        return if matches!(error, WorldError::PetGoingHome(_)) {
                            Self::notice("Không thể thực hiện")
                        } else {
                            Self::notice("Không thể áp dụng hợp thể với đệ tử")
                        };
                    }
                };
                active.capture_pet_world_response(&response, &mut candidate);
                **active = candidate.clone();
                active.pet_fusion_generation = active.pet_fusion_generation.wrapping_add(1);
                scheduled.pet_fusions.insert(
                    session.id,
                    PendingPetFusion {
                        session,
                        completes_at: started_at + Duration::from_millis(PET_FUSION_DURATION_MS),
                        generation: active.pet_fusion_generation,
                    },
                );
                (
                    candidate,
                    response,
                    vec![
                        chat,
                        encode_fusion_item_time(active.gender, PET_FUSION_DURATION_MS),
                    ],
                    true,
                )
            }
        };

        let mut messages = if self.queue_pet_owner_prefix(session, &player, prefix.clone()) {
            Vec::new()
        } else {
            prefix
        };
        self.dispatch_world_response(&response);
        if !started {
            return messages;
        }
        let effect = encode_fusion_effect(PET_FUSION_TYPE, player.id);
        let aura = nro_services::encode_player_aura(&self.catalog(), &player);
        let appearance = encode_player_appearance(&self.catalog(), &player);
        self.broadcast_player_effect_messages(
            &player,
            &[
                effect.clone(),
                aura.clone(),
                appearance.clone(),
                nro_services::encode_player_hp_observer(&player),
            ],
        );
        messages.extend([effect, aura, appearance, encode_player_stats(&player)]);
        messages
    }

    pub(crate) fn handle_pet_htvv(&self, session: SessionContext) -> Vec<Message> {
        let (player, pet_id, status_text, response, potential_gain) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi hấp thụ đệ tử");
            };
            let Some(existing_pet) = active.pet.as_ref() else {
                return Self::notice("Bạn cần có đệ tử");
            };
            let pet_id = PlayerId(active.id.0.saturating_neg());
            let status_text = pet_status_text(existing_pet.type_pet, PetStatus::Htvv);
            let mut candidate = active.as_ref().clone();
            let outcome = match absorb_pet_with_htvv(&mut candidate) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let response = match self.world.execute(WorldCommand::DetachPetAndUpdateCombat {
                master_id: candidate.id,
                combat: Self::combat_stats(&candidate),
            }) {
                Ok(response) => response,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "pet",
                        "htvv_world_rejected",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", candidate.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    return Self::notice("Không thể áp dụng hợp thể vĩnh viễn");
                }
            };
            **active = candidate.clone();
            active.pet_actor = None;
            active.pet_combat_version = 0;
            active.pet_fusion_generation = active.pet_fusion_generation.wrapping_add(1);
            scheduled.pet_fusions.remove(&session.id);
            (
                candidate,
                pet_id,
                status_text,
                response,
                outcome.potential_gain,
            )
        };

        let effect = encode_fusion_effect(PET_FUSION_TYPE, player.id);
        if self
            .catalog()
            .maps
            .get(&player.map_id)
            .is_some_and(|map| map.map_type != 1)
        {
            self.broadcast_player_effect_messages(&player, std::slice::from_ref(&effect));
        }
        self.dispatch_world_response_excluding_player(&response, Some(player.id));
        let mut messages = match encode_zone_chat(pet_id, status_text) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "pet_htvv_chat", &error),
        };
        messages.push(effect);
        let prefix = messages;
        let mut suffix = Vec::new();
        if potential_gain > 0 {
            suffix.push(encode_htvv_potential_gain(potential_gain));
        }
        suffix.push(encode_have_pet(&player));
        let has_sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .contains_key(&session.id);
        if has_sender {
            let owner = super::pet_publication::OwnerDeparturePackets {
                session_id: session.id,
                player_id: player.id,
                zone: nro_world::ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                },
                prefix,
                suffix,
            };
            if let Err(error) = self.dispatch_owner_departure_packets(&response, owner) {
                return Self::protocol_failure(session, "pet_htvv_publication", &error);
            }
            Vec::new()
        } else {
            let mut messages = prefix;
            match nro_services::encode_targeted_world_response(&response) {
                Ok(targeted) => messages.extend(
                    targeted
                        .into_iter()
                        .filter(|packet| packet.recipients.contains(&player.id))
                        .map(|packet| packet.message),
                ),
                Err(error) => return Self::protocol_failure(session, "pet_htvv_departure", &error),
            }
            messages.extend(suffix);
            messages
        }
    }

    pub(super) fn complete_due_owner_fusion_actions(
        &self,
        session_id: u64,
        now: Instant,
    ) -> Vec<super::ScheduledMessageBatch> {
        let pending = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return Vec::new();
            };
            if (21..=23).contains(&active.map_id.0) {
                return Vec::new();
            }
            let due = scheduled
                .pet_fusions
                .get(&session_id)
                .is_some_and(|pending| {
                    now.saturating_duration_since(pending.completes_at)
                        .as_millis()
                        > 0
                });
            if due {
                scheduled.pet_fusions.remove(&session_id)
            } else {
                None
            }
        };
        let Some(pending) = pending else {
            return Vec::new();
        };
        let messages = self.expire_pet_fusion(pending, now);
        if messages.is_empty() {
            Vec::new()
        } else {
            vec![super::ScheduledMessageBatch {
                session: pending.session,
                kind: super::ScheduledMessageKind::PetFusion,
                messages,
            }]
        }
    }

    pub(crate) fn expire_pet_fusion(
        &self,
        pending: PendingPetFusion,
        completed_at: Instant,
    ) -> Vec<Message> {
        let outcome: Result<
            Option<(PlayerSnapshot, WorldResponse, Message, Message)>,
            &'static str,
        > = (|| {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&pending.session.id) else {
                return Ok(None);
            };
            if active.pet_fusion_generation != pending.generation
                || active
                    .pet
                    .as_ref()
                    .is_none_or(|pet| pet.fusion_type != PET_FUSION_TYPE)
            {
                return Ok(None);
            }
            let mut candidate = active.as_ref().clone();
            if let Err(error) = finish_pet_fusion(&mut candidate) {
                logging::event(
                    Level::Warn,
                    "pet",
                    "fusion_expiry_rejected",
                    &[
                        ("session_id", pending.session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Ok(None);
            }
            let point_prefix = encode_player_stats(&candidate);
            let hp_prefix = nro_services::encode_player_hp_observer(&candidate);
            candidate.refresh_derived_vitals();
            let command = if candidate.pet.as_ref().is_some_and(|pet| pet.hp <= 0) {
                WorldCommand::UpdateCombat {
                    player_id: candidate.id,
                    combat: Self::combat_stats(&candidate),
                }
            } else {
                let Some(pet) = self.world_pet_for_restore(&candidate, PetStatus::Protect) else {
                    return Err("pet_world_entity_unavailable");
                };
                let mut pet = active.preserve_pet_actor(pet);
                let mut seed = self.drop_secret
                    ^ self
                        .drop_counter
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    ^ unix_time_nanos();
                let x_offset =
                    i16::try_from(seeded_range_i32(&mut seed, -10, 10)).unwrap_or_default();
                pet.spaceship_model = 0;
                WorldCommand::AttachPetNearMasterAndUpdateCombat {
                    pet,
                    combat: Self::combat_stats(&candidate),
                    x_offset,
                }
            };
            let response = match self.world.execute(command) {
                Ok(response) => response,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "pet",
                        "fusion_expiry_world_rejected",
                        &[
                            ("session_id", pending.session.id.to_string()),
                            ("player_id", candidate.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    return Err("world_attach_failed");
                }
            };
            active.capture_pet_world_response(&response, &mut candidate);
            **active = candidate.clone();
            active.pet_fusion_generation = active.pet_fusion_generation.wrapping_add(1);
            scheduled.pet_fusions.remove(&pending.session.id);
            scheduled
                .last_pet_unfusions
                .insert(pending.session.id, completed_at);
            Ok(Some((candidate, response, point_prefix, hp_prefix)))
        })();
        let Some((player, response, point_prefix, hp_prefix)) = (match outcome {
            Ok(outcome) => outcome,
            Err(reason) => return self.retry_pet_fusion(pending, completed_at, reason),
        }) else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        if !self.queue_pet_owner_prefix(pending.session, &player, vec![point_prefix.clone()]) {
            messages.push(point_prefix);
        }
        self.broadcast_player_effect_messages(&player, &[hp_prefix]);
        self.dispatch_world_response(&response);
        let effect = encode_fusion_effect(0, player.id);
        let aura = nro_services::encode_player_aura(&self.catalog(), &player);
        let appearance = encode_player_appearance(&self.catalog(), &player);
        let hp = nro_services::encode_player_hp_observer(&player);
        self.broadcast_player_effect_messages(
            &player,
            &[effect.clone(), aura.clone(), appearance.clone(), hp],
        );
        messages.extend([effect, aura, appearance, encode_player_stats(&player)]);
        messages
    }

    pub(crate) fn retry_pet_fusion(
        &self,
        pending: PendingPetFusion,
        completed_at: Instant,
        reason: &str,
    ) -> Vec<Message> {
        logging::event(
            Level::Warn,
            "pet",
            "fusion_expiry_retry_scheduled",
            &[
                ("session_id", pending.session.id.to_string()),
                ("reason", reason.to_owned()),
            ],
        );
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if let Some(SessionState::Active(active)) = sessions.get_mut(&pending.session.id)
            && active.pet_fusion_generation == pending.generation
            && let Some(pet) = active.pet.as_mut()
            && pet.fusion_type == PET_FUSION_TYPE
        {
            pet.fusion_remaining_ms =
                u64::try_from(PET_FUSION_RETRY_DELAY.as_millis()).unwrap_or(u64::MAX);
            scheduled.pet_fusions.insert(
                pending.session.id,
                PendingPetFusion {
                    completes_at: completed_at + PET_FUSION_RETRY_DELAY,
                    ..pending
                },
            );
        }
        Vec::new()
    }

    pub(crate) fn handle_pet_transform(&self, session: SessionContext) -> Vec<Message> {
        let catalog = self.catalog();
        let outcome = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let Some(pet) = active.pet.as_ref() else {
                return Self::notice("Bạn chưa có đệ tử");
            };
            if !nro_domain::is_admin_pet_type(pet.type_pet) {
                return Self::notice("Chỉ Đệ tử Admin mới có chức năng biến hình!");
            }
            if pet.fusion_type != 0 {
                return Self::notice("Không thể biến hình đệ tử khi đang hợp thể");
            }
            let mut updated = active.as_ref().clone();
            let next_type = if updated.pet.as_ref().is_some_and(|p| p.type_pet == 11) {
                12
            } else {
                11
            };
            if let Some(p) = updated.pet.as_mut() {
                p.type_pet = next_type;
            }
            let (head, body, leg) = updated
                .pet
                .as_ref()
                .map_or((2_355, 2_356, 2_357), |p| pet_appearance_parts(&catalog, p));
            active.replace_dirty(updated.clone());
            let world_pet = self.world_pet(&updated);
            Some((updated.id, next_type, head, body, leg, world_pet))
        };
        let Some((player_id, next_type, head, body, leg, world_pet)) = outcome else {
            return Vec::new();
        };
        if let Some(pet) = world_pet
            && let Ok(response) = self.world.execute(WorldCommand::SyncPet {
                master_id: player_id,
                sync: pet.sync_state(),
            })
        {
            self.dispatch_world_response(&response);
        }
        let pet_id = PlayerId(player_id.0.saturating_neg());
        let (chat_text, notice_text) = if next_type == 11 {
            (
                "Biến hình: Broly Chibi!",
                "Đệ tử Admin đã chuyển sang dạng cải trang Broly Chibi!",
            )
        } else {
            (
                "Trở về dạng bình thường!",
                "Đệ tử Admin đã chuyển sang trạng thái bình thường (hiển thị cải trang/đồ đang mặc)!",
            )
        };
        let mut replies = Vec::new();
        replies.push(encode_pet_appearance(pet_id, head, body, leg));
        if let Ok(chat) = encode_zone_chat(pet_id, chat_text) {
            replies.push(chat);
        }
        replies.extend(Self::notice(notice_text));
        replies.extend(self.handle_pet_information(session));
        replies
    }

    pub(crate) fn handle_pet_status(&self, session: SessionContext, status: i8) -> Vec<Message> {
        if status == 6 {
            return self.handle_pet_transform(session);
        }
        if status == i8::from(PetStatus::Fusion) {
            return self.handle_pet_fusion(session);
        }
        if status == i8::from(PetStatus::Htvv) {
            return self.handle_pet_htvv(session);
        }
        let Ok(status_value) = PetStatus::try_from(status) else {
            return Self::notice("Trạng thái đệ tử không hợp lệ");
        };
        let info = self.with_active_player(session.id, |player| {
            player
                .pet
                .as_ref()
                .map(|pet| (player.id, pet.type_pet, pet.status, pet.fusion_type))
        });
        let Some(Some((player_id, type_pet, raw_status, fusion_type))) = info else {
            return Vec::new();
        };
        if fusion_type != 0 {
            return Self::notice("Không thể đổi trạng thái đệ tử khi đang hợp thể");
        }
        let pet_id = PlayerId(player_id.0.saturating_neg());
        let status_text = pet_status_text(type_pet, status_value);
        let current_status = PetStatus::try_from(raw_status).ok();
        let response = self.world.execute(WorldCommand::ChangePetStatus {
            master_id: player_id,
            status: status_value,
        });
        let response = match response {
            Err(WorldError::PetNotFound(_))
                if status_value.is_world_present()
                    && matches!(
                        current_status,
                        Some(
                            PetStatus::GoHome
                                | PetStatus::Follow
                                | PetStatus::Protect
                                | PetStatus::Attack
                        )
                    ) =>
            {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    return Vec::new();
                };
                if active.pet.as_ref().is_some_and(|pet| pet.hp <= 0) {
                    let derived = active.pet_derived_stats_at(unix_time_millis());
                    if let (Some(pet), Some(stats)) = (active.pet.as_mut(), derived) {
                        pet.hp = stats.max_hp.max(1);
                        pet.mp = stats.max_mp.max(1);
                    }
                }
                let Some(world_pet) = self.world_pet_with_status(active, status_value) else {
                    return Self::notice("Không thể thực hiện");
                };
                let world_pet = active.preserve_pet_actor(world_pet);
                let actor_identity = world_pet.actor_identity();
                let res = self
                    .world
                    .execute(WorldCommand::RegisterPet { pet: world_pet });
                if let Ok(response) = &res {
                    active.bind_pet_actor(actor_identity, response);
                    let mut updated = active.as_ref().clone();
                    if let Some(pet) = updated.pet.as_mut() {
                        pet.status = i8::from(status_value);
                    }
                    active.replace_dirty(updated);
                }
                res
            }
            response => response,
        };
        match response {
            Ok(response) => self.dispatch_world_response(&response),
            Err(WorldError::PetNotFound(_))
                if status_value == PetStatus::GoHome
                    && current_status == Some(PetStatus::GoHome) => {}
            Err(WorldError::AlreadyPresent | WorldError::PetGoingHome(_)) => {
                return Self::notice("Không thể thực hiện");
            }
            Err(error) => return Self::notice(&error.to_string()),
        }
        match encode_zone_chat(pet_id, status_text) {
            Ok(message) => {
                let mut replies = vec![message];
                replies.extend(self.handle_pet_information(session));
                replies
            }
            Err(error) => Self::protocol_failure(session, "pet_status_chat", &error),
        }
    }
}
