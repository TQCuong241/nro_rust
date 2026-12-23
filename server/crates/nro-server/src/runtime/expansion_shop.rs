use super::ordinary_shop::debit_normal_shop_offer;
use super::shop_inventory::compact_shop_bag;
use super::{
    ActivePlayerSession, OpenNpcMenu, OpenNpcMenuContext, OpenedShopSnapshot, RuntimeHandler,
    SessionPlayerOwner, SessionState, charm_shop_minutes, find_shop_offer, resolve_shop_for_player,
    unix_time_millis, visible_shop_snapshot,
};
use nro_data::{GameCatalog, ShopTemplate};
use nro_domain::ItemTemplateId;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    encode_compacted_item_bag_update, encode_currency, encode_notice, encode_shop,
};
use std::sync::Arc;

pub(super) fn uses_expansion_purchase(shop: &ShopTemplate, item_id: ItemTemplateId) -> bool {
    shop.shop_type == 0
        && shop.tag_name != "SANTA_HEAD"
        && charm_shop_minutes(&shop.tag_name).is_none()
        && matches!(item_id.0, 517 | 518 | 1627)
}

impl RuntimeHandler {
    pub(super) fn handle_expansion_purchase(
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
        let mut messages =
            self.apply_expansion_purchase(session, owner, opened, item_id, &catalog, player);
        messages.push(encode_currency(player, self.client_version(session.id)));
        messages
    }

    fn apply_expansion_purchase(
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
        if player
            .inventory_capacity
            .saturating_sub(player.inventory.len())
            .to_le_bytes()[0]
            == 0
        {
            return Self::notice("Hành trang đã đầy");
        }
        let maximum_reached = match item_id.0 {
            517 => player.inventory_capacity >= 100,
            518 => player.box_capacity >= 100,
            1627 => player.inventory_capacity >= 150,
            _ => return Self::notice("Vật phẩm mở rộng này chưa được hỗ trợ"),
        };
        if maximum_reached {
            let mut messages = Self::notice("Đã đạt mức tối đa");
            messages.push(encode_currency(player, self.client_version(session.id)));
            return messages;
        }
        if catalog
            .items
            .get(&item_id)
            .is_none_or(|template| template.item_type != 27)
        {
            return Self::notice("Không tìm thấy dữ liệu vật phẩm mở rộng này");
        }
        let mut next = player.as_ref().clone();
        if let Err(error) = debit_normal_shop_offer(&mut next, offer) {
            return Self::notice(error);
        }
        let now_ms = unix_time_millis();
        let text = if item_id.0 == 518 {
            next.box_capacity += 1;
            next.box_slot_created_at_ms.push(now_ms);
            "Rương đồ của bạn đã được mở rộng thêm 1 ô"
        } else {
            next.inventory_capacity += 1;
            next.inventory_slot_created_at_ms.push(now_ms);
            "Hành trang của bạn đã được mở rộng thêm 1 ô"
        };
        compact_shop_bag(&mut next);
        if let Err(error) = next.validate() {
            return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
        }
        let notice = match encode_notice(text) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "expansion_notice", &error),
        };
        let bag = match encode_compacted_item_bag_update(catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "expansion_bag_update", &error),
        };
        let mut messages = vec![notice, bag];
        let refreshed = self
            .live_shop_template_for_tag(&opened.shop.tag_name)
            .map(|shop| {
                let shop = resolve_shop_for_player(&shop, &next, now_ms);
                visible_shop_snapshot(catalog, &shop, next.gender, true)
            });
        if let Some(shop) = &refreshed {
            match encode_shop(catalog, shop, next.gender, true) {
                Ok(message) => messages.push(message),
                Err(error) => {
                    return Self::protocol_failure(session, "expansion_shop_refresh", &error);
                }
            }
        } else {
            messages.extend(Self::notice(&format!(
                "Cửa hàng {} không tồn tại!",
                opened.shop.tag_name
            )));
        }
        messages.extend(Self::notice("Bạn đã mua thành công"));
        **player = next;
        if let Some(shop) = refreshed {
            self.open_npc_menus
                .lock()
                .expect("NPC menu registry poisoned")
                .insert(
                    session.id,
                    OpenNpcMenu {
                        map: player.map_id,
                        npc: shop.npc_id,
                        context: OpenNpcMenuContext::Shop(shop.id),
                    },
                );
            player.opened_shop = Some(Arc::new(OpenedShopSnapshot {
                owner: owner.clone(),
                map: player.map_id,
                shop,
            }));
        }
        messages
    }
}
