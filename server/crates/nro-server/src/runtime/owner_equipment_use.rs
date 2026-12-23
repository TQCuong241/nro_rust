use super::shop_inventory::compact_shop_bag;
use super::{RuntimeHandler, SessionPlayerOwner, SessionState, unix_time_millis};
use nro_domain::PlayerSnapshot;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    ItemTransferError, ItemTransferKind, ServiceError, encode_compacted_item_bag_update,
    encode_flag_bag, encode_item_body_update, encode_ok_notice, encode_player_appearance,
    encode_player_aura, encode_player_hp_observer, encode_player_speed, encode_player_stats,
    encode_remove_player_effect, transfer_item,
};

impl RuntimeHandler {
    pub(super) fn handle_owner_equipment_transfer(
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
        if slot >= current.inventory_capacity {
            return Vec::new();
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
        let prepared =
            (|| -> Result<bool, ServiceError> {
                if let Some(selected) = current
                    .inventory
                    .iter()
                    .find(|item| usize::from(item.slot) == slot)
                {
                    let template = catalog.items.get(&selected.template_id).ok_or(
                        ServiceError::InvalidState("unknown owner equipment template"),
                    )?;
                    let target_slot = match template.item_type {
                        0..=5 => Some(
                            usize::try_from(template.item_type)
                                .expect("equipment type is nonnegative"),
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
                            .equipment
                            .iter()
                            .find(|item| usize::from(item.slot) == target)
                    });
                    let swapped = match transfer_item(
                        &catalog,
                        &mut next,
                        ItemTransferKind::BagToBody,
                        slot,
                        now_ms,
                    ) {
                        Ok(_) => true,
                        Err(ItemTransferError::WrongGender | ItemTransferError::NotEquipment) => {
                            messages.push(encode_ok_notice("Trang bị không phù hợp!")?);
                            false
                        }
                        Err(ItemTransferError::InsufficientPower) => {
                            messages.push(encode_ok_notice("Sức mạnh không đủ yêu cầu!")?);
                            false
                        }
                        Err(ItemTransferError::InvalidSlot) => return Ok(false),
                        Err(_) => {
                            return Err(ServiceError::InvalidState(
                                "invalid owner equipment transfer",
                            ));
                        }
                    };
                    if swapped
                        && let Some(target) = target_slot
                        && let Some(equipped) = next
                            .equipment
                            .iter_mut()
                            .find(|item| usize::from(item.slot) == target)
                        && nro_services::test_game::roll_costume_hidden_options(
                            equipped,
                            self.next_drop_entropy(),
                        )
                    {
                        next.refresh_derived_vitals_at(now_ms);
                    }
                    if swapped
                        && target_slot.is_some_and(|target| matches!(target, 8 | 11 | 12))
                        && let Some(previous) = previous
                    {
                        let template = catalog.items.get(&previous.template_id).ok_or(
                            ServiceError::InvalidState("unknown replaced owner equipment template"),
                        )?;
                        let removal = encode_remove_player_effect(next.id, template.part);
                        messages.push(removal.clone());
                        peer_messages.push(removal);
                    }
                    compact_shop_bag(&mut next);
                    if !swapped {
                        next.refresh_derived_vitals_at(now_ms);
                    }
                    messages.push(encode_compacted_item_bag_update(&catalog, &next)?);
                    messages.push(encode_item_body_update(&catalog, &next)?);
                    let aura = encode_player_aura(&catalog, &next);
                    let appearance = encode_player_appearance(&catalog, &next);
                    messages.extend([aura.clone(), appearance.clone(), encode_player_stats(&next)]);
                    peer_messages.push(aura);
                    if !offline {
                        peer_messages.extend([appearance, encode_player_hp_observer(&next)]);
                    }
                    let aura = encode_player_aura(&catalog, &next);
                    let appearance = encode_player_appearance(&catalog, &next);
                    messages.extend([aura.clone(), appearance.clone()]);
                    peer_messages.push(aura);
                    if !offline {
                        peer_messages.push(appearance);
                    }
                }
                next.setup_clothes();
                if let Some(pet) = &mut next.pet {
                    pet.setup_clothes();
                }
                next.refresh_derived_vitals_at(now_ms);
                next.validate()
                    .map_err(|_| ServiceError::InvalidState("invalid owner equipment snapshot"))?;
                let flag = encode_flag_bag(&catalog, &next, client_version);
                messages.push(flag.clone());
                if !offline {
                    peer_messages.extend([flag, encode_player_hp_observer(&next)]);
                }
                messages.extend([
                    encode_player_stats(&next),
                    encode_player_speed(next.id, next.movement_speed()),
                ]);
                Ok(true)
            })();
        match prepared {
            Ok(false) => return Vec::new(),
            Err(error) => {
                return Self::protocol_failure(session, "owner_equipment_transfer", &error);
            }
            Ok(true) => {}
        }
        **player = next.clone();
        drop(sessions);
        self.sync_player_equipment_combat(&next);
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                peer_messages.clone(),
                "owner_equipment_broadcast",
            );
        }
        messages
    }
}
