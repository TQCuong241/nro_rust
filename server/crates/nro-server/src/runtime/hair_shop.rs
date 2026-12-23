use super::{OpenedShopSnapshot, RuntimeHandler, SessionPlayerOwner, SessionState};
use nro_domain::ItemTemplateId;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_currency, encode_player_appearance, encode_player_aura};
use std::sync::Arc;

impl RuntimeHandler {
    pub(super) fn handle_hair_shop_purchase(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &Arc<OpenedShopSnapshot>,
        item_id: ItemTemplateId,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return Vec::new();
        }
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        if player
            .opened_shop
            .as_ref()
            .is_none_or(|active| !Arc::ptr_eq(active, opened))
            || opened.owner != *owner
            || opened.map != player.map_id
            || opened.shop.tag_name != "SANTA_HEAD"
            || self.opened_shop_purchase_id(session.id, player, opened) != Some(opened.shop.id)
        {
            return Vec::new();
        }
        let Some(template) = catalog.items.get(&item_id) else {
            let mut messages = Self::notice("Không tìm thấy dữ liệu kiểu tóc này");
            messages.push(encode_currency(player, self.client_version(session.id)));
            return messages;
        };
        let mut next = player.as_ref().clone();
        next.head = template.head;
        if let Err(error) = next.validate() {
            let mut messages = Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
            messages.push(encode_currency(player, self.client_version(session.id)));
            return messages;
        }
        let aura = encode_player_aura(&catalog, &next);
        let appearance = encode_player_appearance(&catalog, &next);
        let mut messages = vec![aura.clone(), appearance.clone()];
        messages.extend(Self::notice("Đổi kiểu tóc thành công"));
        messages.push(encode_currency(&next, self.client_version(session.id)));
        **player = next.clone();
        drop(sessions);
        let offline = catalog
            .maps
            .get(&next.map_id)
            .is_some_and(|map| map.map_type == 1);
        let peer_messages = if offline {
            vec![aura]
        } else {
            vec![aura, appearance]
        };
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                peer_messages.clone(),
                "shop_hair_broadcast",
            );
        }
        messages
    }
}
