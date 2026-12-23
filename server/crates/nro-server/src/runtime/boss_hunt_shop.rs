use super::shop_inventory::{compact_shop_bag, deliver_shop_bag_item};
use super::{
    ActivePlayerSession, OpenNpcMenu, OpenNpcMenuContext, OpenedShopSnapshot, RuntimeHandler,
    SessionPlayerOwner, SessionState, find_shop_offer, resolve_shop_for_player, unix_time_millis,
    visible_shop_snapshot,
};
use nro_data::GameCatalog;
use nro_domain::{InventoryItem, ItemOption, ItemTemplateId};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_compacted_item_bag_update, encode_currency, encode_shop};
use std::sync::Arc;

struct BossHuntPurchaseReply {
    helper_messages: Vec<Message>,
    currency: Message,
}

impl RuntimeHandler {
    #[cfg(test)]
    pub(super) fn handle_boss_hunt_purchase(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &Arc<OpenedShopSnapshot>,
        item_id: ItemTemplateId,
    ) -> Vec<Message> {
        self.prepare_boss_hunt_purchase_reply(session, owner, opened, item_id)
            .map_or_else(Vec::new, |reply| reply.helper_messages)
    }

    pub(super) fn handle_boss_hunt_gateway_purchase(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &Arc<OpenedShopSnapshot>,
        item_id: ItemTemplateId,
    ) -> Vec<Message> {
        let Some(reply) = self.prepare_boss_hunt_purchase_reply(session, owner, opened, item_id)
        else {
            return Vec::new();
        };
        let mut messages = reply.helper_messages;
        messages.push(reply.currency);
        messages
    }

    fn prepare_boss_hunt_purchase_reply(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &Arc<OpenedShopSnapshot>,
        item_id: ItemTemplateId,
    ) -> Option<BossHuntPurchaseReply> {
        let catalog = self.catalog();
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return None;
        }
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return None;
        };
        if player
            .opened_shop
            .as_ref()
            .is_none_or(|active| !Arc::ptr_eq(active, opened))
        {
            return None;
        }
        let shop = &opened.shop;
        if opened.owner != *owner
            || opened.map != player.map_id
            || self.opened_shop_purchase_id(session.id, player, opened) != Some(shop.id)
        {
            return None;
        }
        let helper_messages =
            self.apply_boss_hunt_purchase(session, owner, opened, item_id, &catalog, player);
        let currency = encode_currency(player, self.client_version(session.id));
        Some(BossHuntPurchaseReply {
            helper_messages,
            currency,
        })
    }

    fn apply_boss_hunt_purchase(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        opened: &Arc<OpenedShopSnapshot>,
        item_id: ItemTemplateId,
        catalog: &GameCatalog,
        player: &mut ActivePlayerSession,
    ) -> Vec<Message> {
        let shop = &opened.shop;
        let Some(offer) = find_shop_offer(shop, item_id).filter(|offer| offer.is_sell) else {
            return Self::notice(
                "Dữ liệu vật phẩm trong cửa hàng bị lỗi, vui lòng báo quản trị viên",
            );
        };
        let empty_count = player
            .inventory_capacity
            .saturating_sub(player.inventory.len());
        if empty_count.to_le_bytes()[0] == 0 {
            return Self::notice("Hành trang đầy rồi dọn bớt đi");
        }
        let empty_slot = (0..player.inventory_capacity).find(|slot| {
            !player
                .inventory
                .iter()
                .any(|item| usize::from(item.slot) == *slot)
        });
        if empty_slot.is_none() {
            return Self::notice("Hành trang đầy rồi dọn bớt đi");
        }
        let price = offer
            .options
            .iter()
            .rev()
            .find(|option| option.option_id == 76)
            .map_or(0, |option| option.param);
        if price <= 0 {
            return Vec::new();
        }
        if player.event_points.boss_hunt < price {
            return Self::notice(&format!(
                "Bạn còn thiếu {} điểm",
                price.wrapping_sub(player.event_points.boss_hunt)
            ));
        }
        let Some(template) = catalog.items.get(&item_id).filter(|template| {
            template.id.0 == 1705 && template.item_type == 27 && template.is_up_to_up
        }) else {
            return Self::notice("Chưa hỗ trợ trao vật phẩm săn boss này");
        };
        let mut options = offer
            .options
            .iter()
            .filter(|option| !matches!(option.option_id, 249 | 76 | 39))
            .map(|option| ItemOption {
                option_id: option.option_id,
                param: option.param,
            })
            .collect::<Vec<_>>();
        if options.is_empty() {
            options.push(ItemOption {
                option_id: 73,
                param: 0,
            });
        }
        let now_ms = unix_time_millis();
        let mut next = player.as_ref().clone();
        if let Err(error) = deliver_shop_bag_item(
            &mut next,
            InventoryItem {
                template_id: item_id,
                quantity: 1,
                options,
                created_at_ms: now_ms,
            },
            template,
        ) {
            return Self::notice(&error);
        }
        compact_shop_bag(&mut next);
        next.event_points.boss_hunt = next.event_points.boss_hunt.wrapping_sub(price);
        if let Err(error) = next.validate() {
            return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
        }
        let bag = match encode_compacted_item_bag_update(catalog, &next) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "boss_hunt_bag_update", &error),
        };
        let mut messages = vec![bag];
        messages.extend(Self::notice(&format!(
            "Bạn đã đổi thành công {}",
            template.name
        )));
        let Some(live_shop) = self.live_shop_template_for_tag(&shop.tag_name) else {
            messages.extend(Self::notice(&format!(
                "Cửa hàng {} không tồn tại!",
                shop.tag_name
            )));
            **player = next;
            return messages;
        };
        let refreshed = resolve_shop_for_player(&live_shop, &next, now_ms);
        let refreshed = visible_shop_snapshot(catalog, &refreshed, next.gender, true);
        let refreshed_shop = match encode_shop(catalog, &refreshed, next.gender, true) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "boss_hunt_shop_refresh", &error),
        };
        messages.push(refreshed_shop);
        **player = next;
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: refreshed.npc_id,
                    context: OpenNpcMenuContext::Shop(refreshed.id),
                },
            );
        player.opened_shop = Some(Arc::new(OpenedShopSnapshot {
            owner: owner.clone(),
            map: player.map_id,
            shop: refreshed,
        }));
        messages
    }
}
