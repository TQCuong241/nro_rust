use super::super::context::GenderShopNpc;
use nro_domain::Gender;

#[must_use]
pub fn shop_id_for_gender(npc: GenderShopNpc, gender: Gender) -> i16 {
    match (npc, gender) {
        (GenderShopNpc::Bulma, Gender::Earth) => 0,
        (GenderShopNpc::Bulma, _) => 3,
        (GenderShopNpc::Dende, Gender::Namek) => 1,
        (GenderShopNpc::Dende, _) => 4,
        (GenderShopNpc::Appule, Gender::Saiyan) => 2,
        (GenderShopNpc::Appule, _) => 5,
    }
}
