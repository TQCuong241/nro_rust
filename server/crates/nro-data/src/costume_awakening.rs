use crate::{DataError, GameCatalog, ItemOptionTemplate, ShopOfferTemplate};
use nro_domain::costume_awakening::{
    ALL_SPECIAL_OPTIONS, AWAKENING_STONE_GOLD_BAR_COST, AWAKENING_STONE_ICON_ID,
    AWAKENING_STONE_TEMPLATE_ID, REFORGE_STONE_GOLD_BAR_COST, REFORGE_STONE_ICON_ID,
    REFORGE_STONE_TEMPLATE_ID, SPECIAL_OPTION_LAST_ID,
};
use nro_domain::{ItemTemplateId, NpcTemplateId};

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    // 1. Register Special Awakening option templates (278..=293).
    for spec in ALL_SPECIAL_OPTIONS {
        if let Some(existing) = catalog
            .item_options
            .iter_mut()
            .find(|option| option.id == spec.option_id)
        {
            existing.name = spec.name.to_owned();
            existing.option_type = 10;
        }
    }
    for id in 0..=SPECIAL_OPTION_LAST_ID {
        if catalog.item_options.iter().any(|option| option.id == id) {
            continue;
        }
        if let Some(spec) = ALL_SPECIAL_OPTIONS.iter().find(|s| s.option_id == id) {
            catalog.item_options.push(ItemOptionTemplate {
                id,
                name: spec.name.to_owned(),
                option_type: 10,
            });
        } else {
            catalog.item_options.push(ItemOptionTemplate {
                id,
                name: String::new(),
                option_type: 0,
            });
        }
    }
    catalog.item_options.sort_by_key(|option| option.id);

    // 2. Register Đá Tẩy Dòng Ẩn (1840) & Đá Thức Tỉnh (1841).
    let Some(base) = catalog.items.get(&ItemTemplateId(380)).cloned() else {
        return Ok(());
    };
    for (id, icon_id, name, description) in [
        (
            REFORGE_STONE_TEMPLATE_ID,
            REFORGE_STONE_ICON_ID,
            "Đá Tẩy Dòng Ẩn",
            "Dùng tại Bà Hạt Mít để tẩy lại 5 dòng ẩn cao cấp của cải trang sự kiện vĩnh viễn (giữ nguyên SĐ/HP/KI, cấp và Dòng Ẩn Đặc Biệt). Có thể ký gửi.",
        ),
        (
            AWAKENING_STONE_TEMPLATE_ID,
            AWAKENING_STONE_ICON_ID,
            "Đá Thức Tỉnh",
            "Dùng tại Bà Hạt Mít để khai mở hoặc roll lại 1 Dòng Ẩn Đặc Biệt cho cải trang sự kiện vĩnh viễn (ưu tiên hành tinh, giữ nguyên SĐ/HP/KI và 5 dòng thường). Có thể ký gửi.",
        ),
    ] {
        let mut item = base.clone();
        item.id = id;
        item.name = name.to_owned();
        item.description = description.to_owned();
        item.icon_id = icon_id;
        item.item_type = 27;
        item.is_up_to_up = true;
        item.gold = 0;
        item.gems = 0;
        item.power_required = 0;
        catalog.items.insert(id, item);
    }

    // 3. Add both stones to permanent Santa Shop (Shop 9, tab 25) for 5 & 10 Gold Bars.
    if let Some(tab) = catalog
        .shops
        .get_mut(&9)
        .filter(|shop| shop.tag_name == "SANTA" && shop.npc_id == NpcTemplateId(39))
        .and_then(|shop| shop.tabs.iter_mut().find(|tab| tab.id == 25))
    {
        for (item_id, cost) in [
            (REFORGE_STONE_TEMPLATE_ID, REFORGE_STONE_GOLD_BAR_COST),
            (AWAKENING_STONE_TEMPLATE_ID, AWAKENING_STONE_GOLD_BAR_COST),
        ] {
            if !tab.offers.iter().any(|offer| offer.item_id == item_id) {
                tab.offers.push(ShopOfferTemplate {
                    item_id,
                    icon_item_id: ItemTemplateId(457),
                    currency_type: 0,
                    cost,
                    is_new: true,
                    is_sell: true,
                    options: Vec::new(),
                });
            }
        }
    }

    // 4. Also expose both stones in Noel Santa Shop (Shop 902) for convenience during Noel.
    if let Some(tab) = catalog
        .shops
        .get_mut(&crate::noel::NOEL_SANTA_SHOP_ID)
        .and_then(|shop| shop.tabs.first_mut())
    {
        for (item_id, cost) in [
            (REFORGE_STONE_TEMPLATE_ID, REFORGE_STONE_GOLD_BAR_COST),
            (AWAKENING_STONE_TEMPLATE_ID, AWAKENING_STONE_GOLD_BAR_COST),
        ] {
            if !tab.offers.iter().any(|offer| offer.item_id == item_id) {
                tab.offers.push(ShopOfferTemplate {
                    item_id,
                    icon_item_id: ItemTemplateId(457),
                    currency_type: 0,
                    cost,
                    is_new: true,
                    is_sell: true,
                    options: Vec::new(),
                });
            }
        }
    }

    Ok(())
}
