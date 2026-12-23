use super::super::context::GenderShopNpc;
use nro_domain::Gender;

#[must_use]
pub fn select_gender_shop_id(shop_npc: GenderShopNpc, gender: Gender) -> i16 {
    super::shop::shop_id_for_gender(shop_npc, gender)
}
