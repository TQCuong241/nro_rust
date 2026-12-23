use super::ordinary_shop::debit_normal_shop_offer;
use super::shop_inventory::compact_shop_bag;
use super::{
    ActivePlayerSession, OpenNpcMenu, OpenNpcMenuContext, OpenedShopSnapshot, RuntimeHandler,
    SessionPlayerOwner, SessionState, charm_shop_minutes, find_shop_offer, resolve_shop_for_player,
    visible_shop_snapshot,
};
use nro_data::GameCatalog;
use nro_domain::ItemTemplateId;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_compacted_item_bag_update, encode_currency, encode_shop};
use std::sync::Arc;

impl RuntimeHandler {
    pub(super) fn handle_charm_shop_purchase(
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
            || self.opened_shop_purchase_id(session.id, player, opened) != Some(opened.shop.id)
        {
            return Vec::new();
        }
        let before_disciple = player.charms.disciple_until_ms;
        let mut messages =
            self.apply_charm_shop_purchase(session, owner, opened, item_id, &catalog, player);
        messages.push(encode_currency(player, self.client_version(session.id)));
        let sync_disciple = before_disciple != player.charms.disciple_until_ms;
        let updated = sync_disciple.then(|| player.as_ref().clone());
        drop(sessions);
        if let Some(updated) = updated {
            self.sync_pet_combat_state(&updated);
        }
        messages
    }

    fn apply_charm_shop_purchase(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &OpenedShopSnapshot,
        item_id: ItemTemplateId,
        catalog: &GameCatalog,
        player: &mut ActivePlayerSession,
    ) -> Vec<Message> {
        let Some(offer) = find_shop_offer(&opened.shop, item_id).filter(|offer| offer.is_sell)
        else {
            return Self::notice("Không thể thực hiện");
        };
        let Some(minutes) = charm_shop_minutes(&opened.shop.tag_name) else {
            return Self::notice("Cửa hàng bùa này hiện không khả dụng");
        };
        if catalog
            .items
            .get(&item_id)
            .is_none_or(|template| template.item_type != 13)
            || player.charms.deadline(item_id).is_none()
        {
            return Self::notice("Không tìm thấy dữ liệu bùa này");
        }
        let mut next = player.as_ref().clone();
        if let Err(error) = debit_normal_shop_offer(&mut next, offer) {
            return Self::notice(error);
        }
        let now_ms = self.shop_time_millis();
        if let Err(error) = next.charms.add_minutes(item_id, minutes, now_ms) {
            return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
        }
        compact_shop_bag(&mut next);
        if let Err(error) = next.validate() {
            return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
        }
        let bag = match encode_compacted_item_bag_update(catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "charm_shop_bag_update", &error),
        };
        let mut messages = vec![bag];
        let refreshed = if let Some(shop) = self.live_shop_template_for_tag(&opened.shop.tag_name) {
            let shop = resolve_shop_for_player(&shop, &next, now_ms);
            let shop = visible_shop_snapshot(catalog, &shop, next.gender, true);
            let message = match encode_shop(catalog, &shop, next.gender, true) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "charm_shop_refresh", &error),
            };
            messages.push(message);
            Some(shop)
        } else {
            messages.extend(Self::notice(&format!(
                "Cửa hàng {} không tồn tại!",
                opened.shop.tag_name
            )));
            None
        };
        **player = next;
        if let Some(shop) = refreshed {
            let pending = OpenNpcMenu {
                map: player.map_id,
                npc: shop.npc_id,
                context: OpenNpcMenuContext::Shop(shop.id),
            };
            player.opened_shop = Some(Arc::new(OpenedShopSnapshot {
                owner: owner.clone(),
                map: player.map_id,
                shop,
            }));
            self.open_npc_menus
                .lock()
                .expect("NPC menu registry poisoned")
                .insert(session.id, pending);
        }
        messages
    }
}
