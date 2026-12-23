use super::shop_inventory::compact_shop_bag;
use super::{
    RuntimeHandler, SessionPlayerOwner, SessionState, pet_appearance_parts, unix_time_millis,
};
use crate::logging::{self, Level};
use nro_domain::{PlayerId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    ItemTransferError, ItemTransferKind, ServiceError, encode_compacted_item_bag_update,
    encode_flag_bag, encode_flag_bag_value, encode_item_body_update, encode_notice,
    encode_ok_notice, encode_pet_appearance, encode_pet_aura, encode_pet_detail,
    encode_pet_presence, encode_player_appearance, encode_player_aura, encode_player_hp_observer,
    encode_player_speed, encode_player_stats, encode_remove_player_effect, transfer_item,
};
use nro_world::{WorldCommand, WorldEvent};

impl RuntimeHandler {
    pub(super) fn handle_pet_equipment_transfer(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        current: &PlayerSnapshot,
        slot: usize,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let client_version = self.client_version(session.id);
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return Vec::new();
        }
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        if player.as_ref() != current {
            return Vec::new();
        }
        if let Err(error) = player.validate() {
            return Self::notice(&error.to_string());
        }
        let now_ms = unix_time_millis();
        let mut next = current.clone();
        next.bind_point_item_types(
            catalog
                .items
                .values()
                .map(|template| (template.id, template.item_type)),
        );
        let offline = catalog
            .maps
            .get(&next.map_id)
            .is_some_and(|map| map.map_type == 1);
        let mut messages = Vec::new();
        let mut peer_messages = Vec::new();
        let mut pet_changed = false;
        let prepared = (|| -> Result<(), ServiceError> {
            if next.pet.as_ref().is_none_or(|pet| pet.power < 1_500_000) {
                messages.push(encode_notice(
                    "Đệ tử phải đạt 1tr5 sức mạnh mới có thể mặc",
                )?);
            } else if slot >= next.inventory_capacity {
                messages.push(encode_notice("Không thể thực hiện")?);
            } else if let Some(selected) = current
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
            {
                let template = catalog
                    .items
                    .get(&selected.template_id)
                    .ok_or(ServiceError::InvalidState("unknown pet equipment template"))?;
                let target_slot = match template.item_type {
                    0..=5 => Some(
                        usize::try_from(template.item_type).expect("equipment type is nonnegative"),
                    ),
                    32 => Some(6),
                    21 => Some(7),
                    11 => Some(8),
                    23 | 24 => Some(9),
                    35 => Some(10),
                    99 => Some(11),
                    98 => Some(12),
                    _ => None,
                };
                let previous = target_slot.and_then(|target| {
                    current
                        .pet
                        .as_ref()?
                        .equipment
                        .iter()
                        .find(|item| usize::from(item.slot) == target)
                });
                let refresh = match transfer_item(
                    &catalog,
                    &mut next,
                    ItemTransferKind::BagToPetBody,
                    slot,
                    now_ms,
                ) {
                    Ok(_) => {
                        pet_changed = true;
                        true
                    }
                    Err(ItemTransferError::WrongGender | ItemTransferError::NotEquipment) => {
                        messages.push(encode_ok_notice("Trang bị không phù hợp!")?);
                        true
                    }
                    Err(ItemTransferError::InsufficientPower) => {
                        messages.push(encode_ok_notice("Sức mạnh không đủ yêu cầu!")?);
                        true
                    }
                    Err(ItemTransferError::InvalidSlot) => {
                        messages.push(encode_notice("Không thể thực hiện")?);
                        false
                    }
                    Err(_) => {
                        return Err(ServiceError::InvalidState("invalid pet equipment transfer"));
                    }
                };
                if refresh {
                    if pet_changed
                        && let Some(target) = target_slot
                        && let Some(equipped) = next
                            .pet
                            .as_mut()
                            .and_then(|pet| {
                                pet.equipment
                                    .iter_mut()
                                    .find(|item| usize::from(item.slot) == target)
                            })
                        && nro_services::test_game::roll_costume_hidden_options(
                            equipped,
                            self.next_drop_entropy(),
                        )
                    {
                        next.refresh_derived_vitals_at(now_ms);
                    }
                    if pet_changed
                        && target_slot.is_some_and(|target| matches!(target, 8 | 11 | 12))
                        && let Some(previous) = previous
                    {
                        let template = catalog.items.get(&previous.template_id).ok_or(
                            ServiceError::InvalidState("unknown replaced pet equipment template"),
                        )?;
                        let removal =
                            encode_remove_player_effect(PlayerId(-next.id.0), template.part);
                        messages.push(removal.clone());
                        peer_messages.push(removal);
                    }
                    compact_shop_bag(&mut next);
                    messages.push(encode_compacted_item_bag_update(&catalog, &next)?);
                    messages.push(encode_item_body_update(&catalog, &next)?);
                    let owner_aura = encode_player_aura(&catalog, &next);
                    let owner_appearance = encode_player_appearance(&catalog, &next);
                    messages.extend([owner_aura.clone(), owner_appearance.clone()]);
                    peer_messages.push(owner_aura);
                    if !offline {
                        peer_messages.push(owner_appearance);
                    }
                    if pet_changed {
                        messages.push(encode_player_stats(&next));
                        if !offline {
                            peer_messages.push(encode_player_hp_observer(&next));
                        }
                    }
                    let pet = next
                        .pet
                        .as_ref()
                        .ok_or(ServiceError::InvalidState("Đệ tử hiện không khả dụng"))?;
                    if pet_changed {
                        messages.push(encode_pet_detail(&catalog, pet, client_version)?);
                    }
                    let aura = encode_pet_aura(next.id, pet);
                    messages.push(aura.clone());
                    peer_messages.push(aura);
                    if !offline {
                        let (head, body, leg) = pet_appearance_parts(&catalog, pet);
                        let appearance =
                            encode_pet_appearance(PlayerId(-next.id.0), head, body, leg);
                        messages.push(appearance.clone());
                        peer_messages.push(appearance);
                        if target_slot == Some(8) {
                            let pet_bag = pet
                                .equipment
                                .iter()
                                .find(|item| item.slot == 8)
                                .and_then(|item| catalog.items.get(&item.template_id))
                                .map_or(-1_i16, |template| template.part);
                            let bag_msg = encode_flag_bag_value(PlayerId(-next.id.0), pet_bag);
                            messages.push(bag_msg.clone());
                            peer_messages.push(bag_msg);
                        }
                        if target_slot == Some(9)
                            && let Some(world_pet) = Self::build_world_pet_with_catalog(
                                &catalog,
                                &next,
                                nro_domain::PetStatus::try_from(pet.status)
                                    .unwrap_or(nro_domain::PetStatus::Follow),
                                false,
                            )
                            && let Ok(presence) = encode_pet_presence(&world_pet)
                        {
                            messages.push(presence.clone());
                            peer_messages.push(presence);
                        }
                    }
                    let aura = encode_player_aura(&catalog, &next);
                    messages.extend([aura.clone(), encode_player_appearance(&catalog, &next)]);
                    peer_messages.push(aura);
                    if !offline {
                        peer_messages.push(encode_player_appearance(&catalog, &next));
                    }
                }
            }
            next.setup_clothes();
            if let Some(pet) = &mut next.pet {
                pet.setup_clothes();
            }
            next.refresh_derived_vitals_at(now_ms);
            next.validate()
                .map_err(|_| ServiceError::InvalidState("invalid pet equipment snapshot"))?;
            let flag = encode_flag_bag(&catalog, &next, client_version);
            messages.push(flag.clone());
            if !offline {
                peer_messages.extend([flag, encode_player_hp_observer(&next)]);
            }
            messages.extend([
                encode_player_stats(&next),
                encode_player_speed(next.id, next.movement_speed()),
            ]);
            Ok(())
        })();
        if let Err(error) = prepared {
            return Self::protocol_failure(session, "pet_equipment_transfer", &error);
        }
        **player = next.clone();
        drop(sessions);
        self.sync_pet_combat_state(&next);
        if pet_changed && let Some(pet) = self.world_pet(&next) {
            match self.world.execute(WorldCommand::SyncPet {
                master_id: next.id,
                sync: pet.sync_state(),
            }) {
                Ok(mut response) => {
                    response.updates.retain(|update| !matches!(update.event, WorldEvent::PetAppearanceChanged { master_id, .. } if master_id == next.id));
                    self.dispatch_world_response(&response);
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "pet",
                    "pet_equipment_world_sync_failed",
                    &[
                        ("player_id", next.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                peer_messages.clone(),
                "pet_equipment_broadcast",
            );
        }
        messages
    }
}
