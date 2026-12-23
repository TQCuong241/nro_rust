use super::shop_inventory::compact_shop_bag;
use super::{RuntimeHandler, SessionPlayerOwner, SessionState, unix_time_millis};
use nro_domain::{ItemTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    BagItemSelection, ItemTransferError, ItemTransferKind, encode_compacted_item_bag_update,
    encode_item_body_update, encode_ok_notice, encode_player_appearance, encode_player_aura,
    encode_player_effect, encode_player_hp_observer, encode_player_stats,
    encode_remove_player_effect, selected_bag_item_slot, transfer_item,
};

impl RuntimeHandler {
    pub(super) fn handle_title_bag_item_use(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        current: &PlayerSnapshot,
        selection: BagItemSelection,
        template_id: ItemTemplateId,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let Some(template) = catalog
            .items
            .get(&template_id)
            .filter(|template| matches!(template.item_type, 98 | 99))
        else {
            return Vec::new();
        };
        let Ok(slot) = selected_bag_item_slot(current, selection) else {
            return Vec::new();
        };
        let Some(selected) = current
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == slot && item.template_id == template_id)
        else {
            return Vec::new();
        };
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return Vec::new();
        }
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        if selected_bag_item_slot(player, selection).ok() != Some(slot)
            || player
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
                != Some(selected)
        {
            return Vec::new();
        }
        if let Err(error) = player.validate() {
            return Self::notice(&error.to_string());
        }
        if i64::from(template.power_required) > player.power {
            return match encode_ok_notice("Sức mạnh không đủ yêu cầu") {
                Ok(message) => vec![message],
                Err(error) => Self::protocol_failure(session, "title_power_notice", &error),
            };
        }
        let target_slot = if template.item_type == 99 { 11 } else { 12 };
        let Some(previous_clock) = player
            .equipment_slot_created_at_ms
            .get(target_slot)
            .copied()
        else {
            return Self::notice("Vị trí trang bị không hợp lệ");
        };
        let previous = player
            .equipment
            .iter()
            .find(|item| usize::from(item.slot) == target_slot);
        let now_ms = unix_time_millis();
        let mut next = player.as_ref().clone();
        let notice = match transfer_item(
            &catalog,
            &mut next,
            ItemTransferKind::BagToBody,
            slot,
            now_ms,
        ) {
            Ok(_) => {
                if previous.is_none() {
                    next.inventory_slot_created_at_ms[slot] = previous_clock;
                }
                None
            }
            Err(ItemTransferError::InsufficientPower) => Some("Sức mạnh không đủ yêu cầu!"),
            Err(ItemTransferError::WrongGender | ItemTransferError::NotEquipment) => {
                Some("Trang bị không phù hợp!")
            }
            Err(error) => return Self::notice(&error.to_string()),
        };
        compact_shop_bag(&mut next);
        next.refresh_derived_vitals_at(now_ms);
        if let Err(error) = next.validate() {
            return Self::notice(&error.to_string());
        }
        let bag = match encode_compacted_item_bag_update(&catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "title_bag_update", &error),
        };
        let body = match encode_item_body_update(&catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "title_body_update", &error),
        };
        let mut messages = Vec::new();
        let mut peer_messages = Vec::new();
        if let Some(text) = notice {
            match encode_ok_notice(text) {
                Ok(message) => messages.push(message),
                Err(error) => {
                    return Self::protocol_failure(session, "title_equipment_notice", &error);
                }
            }
        } else if let Some(previous) = previous {
            let Some(template) = catalog.items.get(&previous.template_id) else {
                return Self::notice("Vật phẩm trang bị không hợp lệ");
            };
            let removal = encode_remove_player_effect(next.id, template.part);
            messages.push(removal.clone());
            peer_messages.push(removal);
        }
        let aura = encode_player_aura(&catalog, &next);
        let appearance = encode_player_appearance(&catalog, &next);
        messages.extend([
            bag.clone(),
            body,
            aura.clone(),
            appearance.clone(),
            encode_player_stats(&next),
            aura.clone(),
            appearance.clone(),
        ]);
        if catalog
            .maps
            .get(&next.map_id)
            .is_some_and(|map| map.map_type == 1)
        {
            peer_messages.extend([aura.clone(), aura]);
        } else {
            peer_messages.extend([
                aura.clone(),
                appearance.clone(),
                encode_player_hp_observer(&next),
                aura,
                appearance,
            ]);
        }
        for (effect_slot, layer) in [(11, 1), (12, 0)] {
            if let Some(item) = next.equipment.iter().find(|item| item.slot == effect_slot) {
                let Some(template) = catalog.items.get(&item.template_id) else {
                    return Self::notice("Vật phẩm trang bị không hợp lệ");
                };
                let effect = encode_player_effect(next.id, template.part, layer);
                messages.push(effect.clone());
                peer_messages.push(effect);
            }
        }
        messages.push(bag);
        **player = next.clone();
        drop(sessions);
        self.sync_player_equipment_combat(&next);
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                peer_messages.clone(),
                "title_use_broadcast",
            );
        }
        messages
    }
}
