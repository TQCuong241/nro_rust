use crate::{DataError, GameCatalog, NpcSpawn, ShopOfferTemplate, ShopTabTemplate, ShopTemplate};
use nro_domain::{
    CAPSULE_2_ICON_ID, CAPSULE_2_TEMPLATE_ID, CAPSULE_DETECTOR_2_ICON_ID, CAPSULE_DETECTOR_2_PRICE,
    CAPSULE_DETECTOR_2_TEMPLATE_ID, COOLER_BUNMA_MAP_ID, COOLER_BUNMA_NPC_ID, COOLER_BUNMA_SHOP_ID,
    COOLER_BUNMA_SHOP_TAB_ID, ItemTemplateId, NpcTemplateId, Position,
};

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    let (Some(capsule), Some(detector), Some(bunma)) = (
        catalog.items.get(&ItemTemplateId(380)).cloned(),
        catalog.items.get(&ItemTemplateId(379)).cloned(),
        catalog.npcs.get(&NpcTemplateId(37)).cloned(),
    ) else {
        return Ok(());
    };
    if !catalog.maps.contains_key(&COOLER_BUNMA_MAP_ID) {
        return Ok(());
    }
    for (mut item, id, icon, name, description) in [
        (
            capsule,
            CAPSULE_2_TEMPLATE_ID,
            CAPSULE_2_ICON_ID,
            "Viên Capsule kì bí cấp 2",
            "Chỉ rơi khi tự hạ quái trên các map lạnh Cold (105-110) với Máy dò Capsule cấp 2. Mở: 50% vàng ngẫu nhiên 1.000-10.000.000; 40% vật phẩm cấp 2; 10% sao pha lê +2.000 HP, +2.000 KI hoặc +500 sức đánh.",
        ),
        (
            detector,
            CAPSULE_DETECTOR_2_TEMPLATE_ID,
            CAPSULE_DETECTOR_2_ICON_ID,
            "Máy dò Capsule kì bí cấp 2",
            "Dùng trong 30 phút để tự hạ quái trên các map lạnh Cold (105-110), có 1,5% cơ bản rơi Capsule kì bí cấp 2. Không rơi ở bản đồ khác. Dùng thêm cộng thời gian, tối đa 300 phút.",
        ),
    ] {
        if catalog
            .items
            .get(&id)
            .is_some_and(|existing| existing.name != name || existing.item_type != item.item_type)
        {
            return Err(DataError::InvalidTemplate {
                kind: "item",
                reason: "Cooler capsule item ID is assigned to another item",
            });
        }
        item.id = id;
        item.name = name.to_owned();
        item.description = description.to_owned();
        item.level = 2;
        item.icon_id = icon;
        item.is_up_to_up = true;
        catalog.items.insert(id, item);
    }

    let mut cooler_bunma = bunma;
    cooler_bunma.id = COOLER_BUNMA_NPC_ID;
    if catalog
        .npcs
        .get(&cooler_bunma.id)
        .is_some_and(|npc| npc != &cooler_bunma)
    {
        return Err(DataError::InvalidTemplate {
            kind: "npc",
            reason: "Cooler Bunma NPC ID is assigned to another NPC",
        });
    }
    catalog.npcs.insert(cooler_bunma.id, cooler_bunma);
    let map = catalog
        .maps
        .get_mut(&COOLER_BUNMA_MAP_ID)
        .expect("checked Cooler map");
    if !map.npc_ids.contains(&COOLER_BUNMA_NPC_ID) {
        map.npc_ids.push(COOLER_BUNMA_NPC_ID);
    }
    if !map
        .npc_spawns
        .iter()
        .any(|spawn| spawn.template_id == COOLER_BUNMA_NPC_ID)
    {
        map.npc_spawns.push(NpcSpawn {
            template_id: COOLER_BUNMA_NPC_ID,
            position: Position { x: 1560, y: 432 },
        });
    }
    let shop = ShopTemplate {
        id: COOLER_BUNMA_SHOP_ID,
        npc_id: COOLER_BUNMA_NPC_ID,
        tag_name: "BUNMA_COOLER".to_owned(),
        shop_type: 0,
        tabs: vec![ShopTabTemplate {
            id: COOLER_BUNMA_SHOP_TAB_ID,
            name: "Máy dò\ncấp 2".to_owned(),
            index: 0,
            offers: vec![ShopOfferTemplate {
                item_id: CAPSULE_DETECTOR_2_TEMPLATE_ID,
                icon_item_id: ItemTemplateId(0),
                currency_type: 0,
                cost: CAPSULE_DETECTOR_2_PRICE,
                is_new: true,
                is_sell: true,
                options: Vec::new(),
            }],
        }],
    };
    if catalog
        .shops
        .get(&shop.id)
        .is_some_and(|existing| existing != &shop)
        || catalog.shops.values().any(|existing| {
            existing.id != shop.id
                && existing
                    .tabs
                    .iter()
                    .any(|tab| tab.id == COOLER_BUNMA_SHOP_TAB_ID)
        })
    {
        return Err(DataError::InvalidTemplate {
            kind: "shop",
            reason: "Cooler Bunma shop or tab ID is already assigned",
        });
    }
    catalog.shops.insert(shop.id, shop);
    Ok(())
}

#[cfg(test)]
mod tests;
