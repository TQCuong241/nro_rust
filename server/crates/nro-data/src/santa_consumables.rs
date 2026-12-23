use crate::{DataError, GameCatalog, ShopItemOption, ShopOfferTemplate};
use nro_domain::santa_consumables::{
    CHAN_MENH_CAP_1_GOLD_COST, CHAN_MENH_CAP_1_TEMPLATE_ID, CRYSTAL_CAPSULE_CHANCE_PERCENT,
    CRYSTAL_CAPSULE_TEMPLATE_ID, EQUIPMENT_DROP_RATE_MULTIPLIER, EQUIPMENT_DROP_TICKET_ICON_ID,
    EQUIPMENT_DROP_TICKET_MINUTES, EQUIPMENT_DROP_TICKET_TEMPLATE_ID, PUMPKIN_CAPSULE_ICON_ID,
    PUMPKIN_CAPSULE_TEMPLATE_ID, TRAINING_ARMOR_CHARGE_ICON_ID, TRAINING_ARMOR_CHARGE_MINUTES,
    TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
};
use nro_domain::{ItemTemplateId, MAX_TRAINING_ARMOR_MINUTES, NpcTemplateId};

const DISCIPLE_DOUBLE_BUFF: ItemTemplateId = ItemTemplateId(1628);
const TREASURE_MAP: ItemTemplateId = ItemTemplateId(611);
const SUPPORT_ITEM_GOLD_COST: i64 = 10_000_000;

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    if let Some(base) = catalog.items.get(&ItemTemplateId(380)).cloned() {
        let mut pumpkin_capsule = base.clone();
        pumpkin_capsule.id = PUMPKIN_CAPSULE_TEMPLATE_ID;
        pumpkin_capsule.name = "Capsule Bí Ngô".to_owned();
        pumpkin_capsule.icon_id = PUMPKIN_CAPSULE_ICON_ID;
        pumpkin_capsule.description =
            "Mở ra trọn bộ 7 quả Bí ngô (1 sao đến 7 sao) để gọi Rồng Thần Bí Ngô. Rơi khi đánh Boss."
                .to_owned();
        catalog
            .items
            .insert(PUMPKIN_CAPSULE_TEMPLATE_ID, pumpkin_capsule);
    }

    let Some(tab) = catalog
        .shops
        .get_mut(&9)
        .filter(|shop| shop.tag_name == "SANTA" && shop.npc_id == NpcTemplateId(39))
        .and_then(|shop| shop.tabs.iter_mut().find(|tab| tab.id == 25))
    else {
        return Ok(());
    };
    for id in [DISCIPLE_DOUBLE_BUFF, TREASURE_MAP] {
        if catalog.items.contains_key(&id) && !tab.offers.iter().any(|offer| offer.item_id == id) {
            tab.offers.push(support_offer(id, SUPPORT_ITEM_GOLD_COST));
        }
    }
    if catalog.items.contains_key(&CHAN_MENH_CAP_1_TEMPLATE_ID)
        && !tab
            .offers
            .iter()
            .any(|offer| offer.item_id == CHAN_MENH_CAP_1_TEMPLATE_ID)
    {
        tab.offers.push(ShopOfferTemplate {
            item_id: CHAN_MENH_CAP_1_TEMPLATE_ID,
            icon_item_id: ItemTemplateId(0),
            currency_type: 0,
            cost: CHAN_MENH_CAP_1_GOLD_COST,
            is_new: true,
            is_sell: true,
            options: vec![
                ShopItemOption {
                    option_id: 50,
                    param: 5,
                },
                ShopItemOption {
                    option_id: 77,
                    param: 5,
                },
                ShopItemOption {
                    option_id: 103,
                    param: 5,
                },
            ],
        });
    }
    let Some(base) = catalog.items.get(&ItemTemplateId(380)).cloned() else {
        return Ok(());
    };
    for (id, name, icon_id, cost, description) in [
        (
            CRYSTAL_CAPSULE_TEMPLATE_ID,
            "Capsule Sao Pha Lê",
            2759,
            10_000_000,
            format!(
                "Mở có {CRYSTAL_CAPSULE_CHANCE_PERCENT}% cơ hội nhận 1 Sao Pha Lê (+2.000 HP, +2.000 KI hoặc +500 sức đánh). Dùng sẽ tiêu hao 1 capsule."
            ),
        ),
        (
            TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
            "Nạp thời gian giáp tập luyện",
            TRAINING_ARMOR_CHARGE_ICON_ID,
            100_000_000,
            format!(
                "Cộng tối đa {TRAINING_ARMOR_CHARGE_MINUTES} phút cho giáp tập luyện đang mặc hoặc đang có hiệu lực, tới giới hạn {MAX_TRAINING_ARMOR_MINUTES} phút."
            ),
        ),
        (
            EQUIPMENT_DROP_TICKET_TEMPLATE_ID,
            "Vé săn trang bị",
            EQUIPMENT_DROP_TICKET_ICON_ID,
            10_000_000,
            format!(
                "Tăng x{EQUIPMENT_DROP_RATE_MULTIPLIER} tỷ lệ rơi trang bị từ quái trên mọi bản đồ trong {EQUIPMENT_DROP_TICKET_MINUTES} phút. Mỗi vé cộng thêm thời gian hiệu lực."
            ),
        ),
    ] {
        if catalog
            .items
            .get(&id)
            .is_some_and(|item| item.item_type != base.item_type || item.name != name)
        {
            return Err(DataError::InvalidTemplate {
                kind: "item",
                reason: "Santa consumable item ID is already assigned to another item",
            });
        }
        let mut item = base.clone();
        item.id = id;
        item.name = name.to_owned();
        item.icon_id = icon_id;
        item.description = description;
        catalog.items.insert(id, item);

        tab.offers.retain(|offer| offer.item_id != id);
        tab.offers.push(support_offer(id, cost));
    }
    Ok(())
}

fn support_offer(item_id: ItemTemplateId, cost: i64) -> ShopOfferTemplate {
    ShopOfferTemplate {
        item_id,
        icon_item_id: ItemTemplateId(0),
        currency_type: 0,
        cost,
        is_new: true,
        is_sell: true,
        options: Vec::new(),
    }
}
