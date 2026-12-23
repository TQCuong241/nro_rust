use super::shop_inventory::{compact_shop_bag, deliver_shop_bag_item};
use super::{
    ActivePlayerSession, OpenedShopSnapshot, RuntimeHandler, SHOP_MAGIC_BEAN_PARAMS,
    SessionPlayerOwner, SessionState, charm_shop_minutes, find_shop_offer,
    shop_magic_bean_template, unix_time_millis,
};
use nro_data::{GameCatalog, ShopOfferTemplate, ShopTemplate};
use nro_domain::{InventoryItem, ItemOption, ItemTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{encode_compacted_item_bag_update, encode_currency};
use std::sync::Arc;

pub(super) fn uses_ordinary_bag_purchase(
    catalog: &GameCatalog,
    shop: &ShopTemplate,
    item_id: ItemTemplateId,
) -> bool {
    shop.shop_type == 0
        && shop.tag_name != "SANTA_HEAD"
        && charm_shop_minutes(&shop.tag_name).is_none()
        && !matches!(
            item_id.0,
            74 | 77 | 78 | 353..=360 | 362 | 517 | 518 | 568 | 711 | 1627
        )
        && catalog
            .items
            .get(&item_id)
            .is_none_or(|template| template.item_type != 13)
}

pub(super) fn debit_normal_shop_offer(
    player: &mut PlayerSnapshot,
    offer: &ShopOfferTemplate,
) -> Result<(), &'static str> {
    let price = i32::try_from(offer.cost).map_err(|_| "Giá trong cửa hàng này không hợp lệ")?;
    if price < 0 {
        return Err("Giá trong cửa hàng này không hợp lệ");
    }
    let price = i64::from(price);
    let costs = match offer.currency_type {
        0 => [price, 0, 0, 0],
        1 => [0, price, 0, 0],
        3 => [0, 0, price, 0],
        4 => [0, 0, 0, price],
        _ => return Err("Loại tiền thanh toán này hiện chưa được hỗ trợ"),
    };
    for (balance, cost, notice) in [
        (player.gold, costs[0], "Bạn không có đủ vàng"),
        (player.gems, costs[1], "Bạn không có đủ ngọc"),
        (player.ruby, costs[2], "Bạn không có đủ hồng ngọc"),
        (player.coupon, costs[3], "Bạn không có đủ điểm"),
    ] {
        if balance < cost {
            return Err(notice);
        }
    }
    player.gold -= costs[0];
    player.gems -= costs[1];
    player.ruby -= costs[2];
    player.coupon -= costs[3];
    Ok(())
}

impl RuntimeHandler {
    pub(super) fn handle_ordinary_bag_purchase(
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
            self.apply_ordinary_bag_purchase(session, opened, item_id, &catalog, player);
        messages.push(encode_currency(player, self.client_version(session.id)));
        messages
    }

    fn apply_ordinary_bag_purchase(
        &self,
        session: SessionContext,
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
        let Some(template) = catalog.items.get(&item_id) else {
            return Self::notice("Dữ liệu vật phẩm này hiện không khả dụng");
        };
        let mut next = player.as_ref().clone();
        if let Err(error) = debit_normal_shop_offer(&mut next, offer) {
            return Self::notice(error);
        }
        let mut item = InventoryItem {
            template_id: item_id,
            quantity: 1,
            options: offer
                .options
                .iter()
                .filter(|option| !matches!(option.option_id, 249 | 76 | 39))
                .map(|option| ItemOption {
                    option_id: option.option_id,
                    param: option.param,
                })
                .collect(),
            created_at_ms: unix_time_millis(),
        };
        if let Some(bean_template_id) = shop_magic_bean_template(item_id.0) {
            let Some(param) = next
                .magic_tree
                .level
                .checked_sub(1)
                .and_then(|level| SHOP_MAGIC_BEAN_PARAMS.get(usize::from(level)))
                .copied()
            else {
                return Self::notice("Cấp cây đậu thần không hợp lệ");
            };
            item.template_id = ItemTemplateId(bean_template_id);
            item.quantity = 30;
            item.options = vec![ItemOption {
                option_id: if next.magic_tree.level > 2 { 2 } else { 48 },
                param,
            }];
        } else if matches!(item_id.0, 1523 | 1524) {
            item.template_id = ItemTemplateId(521);
            item.options = offer
                .options
                .iter()
                .map(|option| ItemOption {
                    option_id: option.option_id,
                    param: option.param,
                })
                .collect();
        }
        let Some(delivered_template) = catalog.items.get(&item.template_id) else {
            return Self::notice("Không tìm thấy dữ liệu vật phẩm được nhận");
        };
        if item_id.0 == 453 {
            next.has_tennis_spaceship = true;
        } else if let Err(error) = deliver_shop_bag_item(&mut next, item, delivered_template) {
            return Self::notice(&error);
        }
        compact_shop_bag(&mut next);
        if let Err(error) = next.validate() {
            return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
        }
        let bag = match encode_compacted_item_bag_update(catalog, &next) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "ordinary_shop_bag_update", &error);
            }
        };
        let mut messages = vec![bag];
        messages.extend(Self::notice(&format!("Mua thành công {}", template.name)));
        **player = next;
        messages
    }
}
