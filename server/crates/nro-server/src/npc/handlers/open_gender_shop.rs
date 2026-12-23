use super::super::context::GenderShopNpc;
use nro_domain::{Gender, PlayerSnapshot};

#[must_use]
pub fn validate_gender_shop_open(player: &PlayerSnapshot, shop_npc: GenderShopNpc) -> bool {
    matches!(
        (player.gender, shop_npc),
        (Gender::Earth, GenderShopNpc::Bulma)
            | (Gender::Namek, GenderShopNpc::Dende)
            | (Gender::Saiyan, GenderShopNpc::Appule)
    )
}
