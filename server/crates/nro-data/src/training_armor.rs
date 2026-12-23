use crate::{DataError, GameCatalog, ShopItemOption};
use nro_domain::{
    ItemTemplateId, TRAINING_ARMOR_4_ICON_ID, TRAINING_ARMOR_4_TEMPLATE_ID,
    TRAINING_ARMOR_5_ICON_ID, TRAINING_ARMOR_5_TEMPLATE_ID,
};

fn armor_five_options() -> Vec<ShopItemOption> {
    [(77, 15), (103, 15), (94, 5), (47, 50_000), (9, 0)]
        .into_iter()
        .map(|(option_id, param)| ShopItemOption { option_id, param })
        .collect()
}

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    let Some(mut base) = catalog
        .items
        .get(&TRAINING_ARMOR_4_TEMPLATE_ID)
        .or_else(|| catalog.items.get(&ItemTemplateId(531)))
        .cloned()
    else {
        return Ok(());
    };
    if base.item_type != 32 {
        return Err(DataError::InvalidTemplate {
            kind: "item",
            reason: "Training armor item ID is already assigned to another item",
        });
    }
    if base.id != TRAINING_ARMOR_4_TEMPLATE_ID {
        base.power_required = 150_000_000;
    }
    for (id, name, icon_id, description) in [
        (
            TRAINING_ARMOR_4_TEMPLATE_ID,
            "Giáp tập luyện cấp 4",
            TRAINING_ARMOR_4_ICON_ID,
            "Khi mặc vào giảm 40% sức đánh; tích thời gian khi chiến đấu. Khi cởi ra tăng 40% sức đánh trong thời gian đã tích.",
        ),
        (
            TRAINING_ARMOR_5_TEMPLATE_ID,
            "Giáp tập luyện cấp 5",
            TRAINING_ARMOR_5_ICON_ID,
            "Tăng 15% HP và KI, giảm 5% sát thương nhận vào, tăng 50.000 giáp khi mặc. Sư phụ mặc giảm 40% sức đánh; khi cởi ra tăng 50% sức đánh trong thời gian đã tích. Đệ tử không bị giảm sức đánh và không nhận hiệu ứng luyện tập.",
        ),
    ] {
        if catalog
            .items
            .get(&id)
            .is_some_and(|item| item.item_type != 32 || item.name != name)
        {
            return Err(DataError::InvalidTemplate {
                kind: "item",
                reason: "Training armor item ID is already assigned to another item",
            });
        }
        let mut armor = catalog
            .items
            .get(&id)
            .cloned()
            .unwrap_or_else(|| base.clone());
        armor.id = id;
        armor.name = name.to_owned();
        armor.description = description.to_owned();
        armor.icon_id = icon_id;
        catalog.items.insert(id, armor);
    }
    for shop in catalog.shops.values_mut() {
        for tab in &mut shop.tabs {
            for offer in tab.offers.iter_mut().filter(|offer| {
                matches!(
                    offer.item_id,
                    TRAINING_ARMOR_4_TEMPLATE_ID | TRAINING_ARMOR_5_TEMPLATE_ID
                )
            }) {
                offer.icon_item_id = offer.item_id;
                if offer.item_id == TRAINING_ARMOR_5_TEMPLATE_ID {
                    offer.options = armor_five_options();
                }
            }
            let additions = tab
                .offers
                .iter()
                .filter(|offer| {
                    offer.item_id == TRAINING_ARMOR_4_TEMPLATE_ID
                        && !tab.offers.iter().any(|existing| {
                            existing.item_id == TRAINING_ARMOR_5_TEMPLATE_ID
                                && existing.currency_type == offer.currency_type
                        })
                })
                .map(|offer| {
                    let mut armor = offer.clone();
                    armor.item_id = TRAINING_ARMOR_5_TEMPLATE_ID;
                    armor.icon_item_id = TRAINING_ARMOR_5_TEMPLATE_ID;
                    armor.is_new = true;
                    armor.options = armor_five_options();
                    armor
                })
                .collect::<Vec<_>>();
            tab.offers.extend(additions);
            if shop.tag_name == "SANTA" {
                let mut advanced = Vec::new();
                tab.offers.retain(|offer| {
                    if matches!(
                        offer.item_id,
                        TRAINING_ARMOR_4_TEMPLATE_ID | TRAINING_ARMOR_5_TEMPLATE_ID
                    ) {
                        advanced.push(offer.clone());
                        false
                    } else {
                        true
                    }
                });
                advanced.sort_by_key(|offer| (offer.currency_type, offer.item_id.0));
                let mut currencies = advanced
                    .iter()
                    .map(|offer| offer.currency_type)
                    .collect::<Vec<_>>();
                currencies.sort_unstable();
                currencies.dedup();
                for currency in currencies {
                    let position = tab
                        .offers
                        .iter()
                        .rposition(|offer| {
                            offer.currency_type == currency
                                && matches!(offer.item_id.0, 529..=531 | 534..=536)
                        })
                        .map_or(tab.offers.len(), |index| index + 1);
                    tab.offers.splice(
                        position..position,
                        advanced
                            .iter()
                            .filter(|offer| offer.currency_type == currency)
                            .cloned(),
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn catalog() -> GameCatalog {
        GameCatalog::from_nosql_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap()
    }

    #[test]
    fn training_armor_registration_is_idempotent_and_preserves_shop_prices() {
        let mut catalog = catalog();
        let items = catalog.items.clone();
        let shops = catalog.shops.clone();
        register(&mut catalog).unwrap();
        register(&mut catalog).unwrap();
        assert_eq!(catalog.items, items);
        assert_eq!(catalog.shops, shops);
    }

    #[test]
    fn training_armor_registration_rejects_item_id_collisions() {
        let mut catalog = catalog();
        let armor = catalog
            .items
            .get_mut(&TRAINING_ARMOR_5_TEMPLATE_ID)
            .unwrap();
        armor.item_type = 0;
        armor.name = "Unrelated item".to_owned();
        let before = armor.clone();
        assert!(register(&mut catalog).is_err());
        assert_eq!(catalog.items[&TRAINING_ARMOR_5_TEMPLATE_ID], before);
    }

    #[test]
    fn santa_training_armor_four_and_five_follow_levels_one_two_three_in_both_currencies() {
        let catalog = catalog();
        let santa = catalog
            .shops
            .values()
            .find(|shop| shop.tag_name == "SANTA")
            .unwrap();
        let tab = santa
            .tabs
            .iter()
            .find(|tab| tab.offers.iter().any(|offer| offer.item_id.0 == 529))
            .unwrap();
        for (currency, price) in [(0, 2_000_000_000), (1, 10_000)] {
            let start = tab
                .offers
                .iter()
                .position(|offer| offer.item_id.0 == 529 && offer.currency_type == currency)
                .unwrap();
            let group = &tab.offers[start..start + 5];
            assert_eq!(
                group
                    .iter()
                    .map(|offer| offer.item_id.0)
                    .collect::<Vec<_>>(),
                [529, 530, 531, 1799, 1802]
            );
            assert!(
                group
                    .iter()
                    .all(|offer| offer.currency_type == currency && offer.is_sell)
            );
            for offer in &group[3..] {
                assert_eq!(offer.cost, price);
                assert_eq!(offer.icon_item_id, offer.item_id);
                assert!(offer.options.iter().any(|option| option.option_id == 9));
            }
        }
        let armor_five = tab
            .offers
            .iter()
            .find(|offer| offer.item_id == TRAINING_ARMOR_5_TEMPLATE_ID)
            .unwrap();
        assert_eq!(armor_five.options, armor_five_options());
    }
}
