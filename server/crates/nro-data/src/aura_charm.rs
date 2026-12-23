use crate::{DataError, GameCatalog, ItemTemplate, ShopOfferTemplate};
use nro_domain::{AURA_CHARM_ICON_ID, AURA_CHARM_ITEM_ID, ItemTemplateId};

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    if !catalog
        .shops
        .values()
        .any(|shop| matches!(shop.tag_name.as_str(), "BUA_1H" | "BUA_8H" | "BUA_1M"))
    {
        return Ok(());
    }
    if let Some(existing) = catalog.items.get(&AURA_CHARM_ITEM_ID) {
        if existing.item_type != 13 || existing.name != "Bùa Aura" {
            return Err(DataError::InvalidTemplate {
                kind: "item",
                reason: "Aura charm item ID is already assigned to another item",
            });
        }
    } else {
        catalog.items.insert(
            AURA_CHARM_ITEM_ID,
            ItemTemplate {
                id: AURA_CHARM_ITEM_ID,
                name: "Bùa Aura".to_owned(),
                item_type: 13,
                gender: 3,
                description: "Cho phép hạ quái đang đầy HP bằng một đòn khi sát thương đủ lớn. Không tăng sát thương, không áp dụng cho boss, người chơi hoặc giới hạn quái đặc biệt. Tự kích hoạt từ lúc mua.".to_owned(),
                level: 0,
                power_required: 0,
                icon_id: AURA_CHARM_ICON_ID,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
    }
    for shop in catalog
        .shops
        .values_mut()
        .filter(|shop| matches!(shop.tag_name.as_str(), "BUA_1H" | "BUA_8H" | "BUA_1M"))
    {
        if shop
            .tabs
            .iter()
            .flat_map(|tab| &tab.offers)
            .any(|offer| offer.item_id == AURA_CHARM_ITEM_ID)
        {
            continue;
        }
        let base_offer = shop
            .tabs
            .iter()
            .flat_map(|tab| &tab.offers)
            .find(|offer| offer.item_id == ItemTemplateId(214))
            .cloned();
        if let Some(tab) = shop.tabs.first_mut() {
            tab.offers.push(ShopOfferTemplate {
                item_id: AURA_CHARM_ITEM_ID,
                icon_item_id: AURA_CHARM_ITEM_ID,
                currency_type: base_offer.as_ref().map_or(1, |offer| offer.currency_type),
                cost: base_offer.as_ref().map_or(500, |offer| offer.cost),
                is_new: true,
                is_sell: true,
                options: Vec::new(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ShopTabTemplate, ShopTemplate};
    use nro_domain::NpcTemplateId;

    fn catalog_with_charm_shops() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        for (shop_id, tag) in [(6, "BUA_1H"), (7, "BUA_8H"), (8, "BUA_1M")] {
            catalog.shops.insert(
                shop_id,
                ShopTemplate {
                    id: shop_id,
                    npc_id: NpcTemplateId(21),
                    tag_name: tag.to_owned(),
                    shop_type: 0,
                    tabs: vec![ShopTabTemplate {
                        id: shop_id,
                        name: tag.to_owned(),
                        index: 0,
                        offers: vec![ShopOfferTemplate {
                            item_id: ItemTemplateId(214),
                            icon_item_id: ItemTemplateId(214),
                            currency_type: 1,
                            cost: i64::from(shop_id) * 100,
                            is_new: false,
                            is_sell: true,
                            options: Vec::new(),
                        }],
                    }],
                },
            );
        }
        catalog
    }

    #[test]
    fn aura_charm_is_registered_in_each_hat_mit_duration_shop_once() {
        let mut catalog = catalog_with_charm_shops();
        register(&mut catalog).unwrap();
        register(&mut catalog).unwrap();
        let item = &catalog.items[&AURA_CHARM_ITEM_ID];
        assert_eq!(item.name, "Bùa Aura");
        assert_eq!(item.icon_id, AURA_CHARM_ICON_ID);
        assert_eq!(item.item_type, 13);
        for shop in catalog.shops.values() {
            let offers: Vec<_> = shop.tabs[0]
                .offers
                .iter()
                .filter(|offer| offer.item_id == AURA_CHARM_ITEM_ID)
                .collect();
            assert_eq!(offers.len(), 1);
            assert_eq!(offers[0].cost, i64::from(shop.id) * 100);
            assert_eq!(offers[0].currency_type, 1);
            assert!(offers[0].is_sell);
        }
    }

    #[test]
    fn aura_charm_registration_rejects_an_item_id_collision() {
        let mut catalog = catalog_with_charm_shops();
        register(&mut catalog).unwrap();
        catalog.items.get_mut(&AURA_CHARM_ITEM_ID).unwrap().name = "Another item".to_owned();
        assert!(register(&mut catalog).is_err());
    }
}
