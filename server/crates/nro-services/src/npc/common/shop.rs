use crate::shop_packets::encode_shop;
use nro_data::{GameCatalog, ShopTemplate};
use nro_domain::Gender;
use nro_protocol::Message;

pub fn open_npc_shop(
    catalog: &GameCatalog,
    shop: &ShopTemplate,
    gender: Gender,
) -> Result<Message, String> {
    encode_shop(catalog, shop, gender, true).map_err(|err| err.to_string())
}
