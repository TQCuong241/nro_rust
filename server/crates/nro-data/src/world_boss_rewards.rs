use crate::{DataError, GameCatalog};
use nro_domain::ItemTemplateId;
use nro_domain::world_boss_rewards::{
    DIVINE_SKH_CHOICE_CAPSULE_ICON_ID, DIVINE_SKH_CHOICE_CAPSULE_ID, VIP_DRAGON_BALL_SPECS,
};

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    // 1. Register Ngọc Rồng 1–7 sao VIP (1842..=1848), type = 30 (Sao Pha Lê / ô thứ 8).
    let crystal_base = catalog
        .items
        .get(&ItemTemplateId(441))
        .or_else(|| catalog.items.get(&ItemTemplateId(14)))
        .cloned();
    if let Some(base) = crystal_base {
        for spec in VIP_DRAGON_BALL_SPECS {
            let mut item = base.clone();
            item.id = ItemTemplateId(spec.template_id);
            item.name = spec.name.to_owned();
            item.description = spec.description.to_owned();
            item.item_type = 30;
            item.gender = 3;
            item.level = 1;
            item.power_required = 0;
            item.icon_id = spec.icon_id;
            item.part = -1;
            item.is_up_to_up = true;
            item.gold = 0;
            item.gems = 0;
            item.head = -1;
            item.body = -1;
            item.leg = -1;
            catalog.items.insert(item.id, item);
        }
    }

    // 2. Register Capsule Thần Linh SKH Tự Chọn (1849), type = 27.
    let capsule_base = catalog
        .items
        .get(&ItemTemplateId(1559))
        .or_else(|| catalog.items.get(&ItemTemplateId(380)))
        .cloned();
    if let Some(base) = capsule_base {
        let mut item = base;
        item.id = DIVINE_SKH_CHOICE_CAPSULE_ID;
        item.name = "Capsule Thần Linh SKH Tự Chọn".to_owned();
        item.description = "Vật phẩm từ Boss Thế Giới. Sử dụng để tự chọn hành tinh, món trang bị Thần Linh và Set Kích Hoạt mong muốn.".to_owned();
        item.item_type = 27;
        item.gender = 3;
        item.level = 1;
        item.power_required = 0;
        item.icon_id = DIVINE_SKH_CHOICE_CAPSULE_ICON_ID;
        item.part = -1;
        item.is_up_to_up = true;
        item.gold = 0;
        item.gems = 0;
        item.head = -1;
        item.body = -1;
        item.leg = -1;
        catalog.items.insert(item.id, item);
    }

    Ok(())
}
