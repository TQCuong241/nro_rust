use super::shop_inventory::compact_shop_bag;
use super::{RuntimeHandler, SessionPlayerOwner, SessionState, unix_time_millis};
use nro_domain::{ItemTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    BagItemSelection, encode_chienlinh, encode_compacted_item_bag_update, encode_item_body_update,
    encode_ok_notice, encode_pet_follow, encode_player_appearance, encode_player_aura,
    encode_player_hp_observer, encode_player_stats, selected_bag_item_slot,
};

impl RuntimeHandler {
    pub(super) fn handle_follow_bag_item_use(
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
            .filter(|template| matches!(template.item_type, 72 | 75))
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
                Err(error) => Self::protocol_failure(session, "follow_power_notice", &error),
            };
        }
        let mut next = player.as_ref().clone();
        compact_shop_bag(&mut next);
        next.refresh_derived_vitals_at(unix_time_millis());
        if let Err(error) = next.validate() {
            return Self::notice(&error.to_string());
        }
        let notice = match encode_ok_notice("Trang bị không phù hợp!") {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "follow_equipment_notice", &error);
            }
        };
        let bag = match encode_compacted_item_bag_update(&catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "follow_bag_update", &error),
        };
        let body = match encode_item_body_update(&catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "follow_body_update", &error),
        };
        let aura = encode_player_aura(&catalog, &next);
        let appearance = encode_player_appearance(&catalog, &next);
        let hp = encode_player_hp_observer(&next);
        let stats = encode_player_stats(&next);
        let small_id = Some(template.icon_id.wrapping_sub(1));
        let follow = if template.item_type == 75 {
            encode_chienlinh(next.id, small_id)
        } else {
            encode_pet_follow(next.id, small_id)
        };
        let messages = vec![
            notice,
            bag.clone(),
            body,
            aura.clone(),
            appearance.clone(),
            stats,
            aura.clone(),
            appearance.clone(),
            follow.clone(),
            bag,
        ];
        let offline = catalog
            .maps
            .get(&next.map_id)
            .is_some_and(|map| map.map_type == 1);
        let peer_messages = if offline {
            vec![aura.clone(), aura]
        } else {
            vec![
                aura.clone(),
                appearance.clone(),
                hp,
                aura,
                appearance,
                follow,
            ]
        };
        **player = next.clone();
        drop(sessions);
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                peer_messages.clone(),
                "follow_use_broadcast",
            );
        }
        messages
    }
}
