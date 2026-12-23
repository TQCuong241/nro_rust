use nro_data::{GameCatalog, ShopTemplate};
use nro_domain::Gender;
use nro_protocol::Message;

/// Mở giao diện cửa hàng (Re-usable NPC component: Open Shop)
pub fn open_shop_component(
    catalog: &GameCatalog,
    shop: &ShopTemplate,
    gender: Gender,
) -> Result<Message, String> {
    super::super::common::shop::open_npc_shop(catalog, shop, gender)
}
