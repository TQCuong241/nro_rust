use nro_data::{GameCatalog, ShopOfferTemplate, ShopTemplate};
use nro_domain::{ItemTemplateId, NpcTemplateId};

pub(super) const fn item_allowed(npc_id: NpcTemplateId, item_id: ItemTemplateId) -> bool {
    npc_id.0 == 39
        || (npc_id.0 == 79 && item_id.0 == 1765)
        || !matches!(
            item_id.0,
            457 | 1535 | 1553 | 1590 | 1591 | 1592 | 1594 | 1635 | 1693 | 1696 | 1763..=1789 | 1793..=1798
        )
}

pub(super) fn is_one_gem_costume(
    catalog: &GameCatalog,
    shop_type: i8,
    tag: &str,
    offer: &ShopOfferTemplate,
) -> bool {
    // Special shops with a payment item ignore currency_type. Haircuts also use type 5.
    offer.cost == 1
        && offer.currency_type == 1
        && (shop_type == 0 || (shop_type == 3 && offer.icon_item_id.0 == 0))
        && tag != "SANTA_HEAD"
        && catalog
            .items
            .get(&offer.item_id)
            .is_some_and(|item| item.item_type == 5)
}

pub(super) fn filter_shop(catalog: &GameCatalog, mut shop: ShopTemplate) -> ShopTemplate {
    let npc_id = shop.npc_id;
    for tab in &mut shop.tabs {
        tab.offers.retain(|offer| {
            item_allowed(npc_id, offer.item_id)
                && !is_one_gem_costume(catalog, shop.shop_type, &shop.tag_name, offer)
        });
    }
    shop
}

#[cfg(test)]
mod tests {
    use super::item_allowed;
    use nro_domain::{ItemTemplateId, NpcTemplateId};

    #[test]
    fn santa_shop_prefixed_costumes_and_blue_content_remain_exclusive() {
        for item_id in 1763..=1789 {
            for npc_id in [7, 8, 9, 10, 19, 21, 39] {
                assert_eq!(
                    item_allowed(NpcTemplateId(npc_id), ItemTemplateId(item_id)),
                    npc_id == 39,
                    "NPC {npc_id}, item {item_id}"
                );
            }
        }
        assert!(item_allowed(NpcTemplateId(7), ItemTemplateId(1762)));
    }

    #[test]
    fn santa_shop_custom_x4_costumes_are_santa_only() {
        for item_id in 1793..=1798 {
            for npc_id in [7, 8, 9, 10, 19, 21, 39] {
                assert_eq!(
                    item_allowed(NpcTemplateId(npc_id), ItemTemplateId(item_id)),
                    npc_id == 39,
                    "NPC {npc_id}, item {item_id}"
                );
            }
        }
        for item_id in [1790, 1791, 1792, 1799] {
            assert!(item_allowed(NpcTemplateId(7), ItemTemplateId(item_id)));
        }
    }
}
