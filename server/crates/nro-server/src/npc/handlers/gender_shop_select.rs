use super::super::context::GenderShopNpc;
use nro_domain::PlayerSnapshot;

pub fn handle_gender_shop_select_action(
    player: &PlayerSnapshot,
    shop_npc: GenderShopNpc,
    selection: usize,
) -> Result<i16, &'static str> {
    let _ = selection;
    if super::open_gender_shop::validate_gender_shop_open(player, shop_npc) {
        Ok(super::shop::shop_id_for_gender(shop_npc, player.gender))
    } else {
        Err("Sai hành tinh hoặc giới tính")
    }
}
