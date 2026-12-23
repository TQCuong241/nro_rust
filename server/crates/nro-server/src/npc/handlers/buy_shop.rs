use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_shop_purchase(player: &PlayerSnapshot, shop_id: i16, item_index: usize) -> bool {
    player.map_id.0 >= 0 && shop_id >= 0 && item_index < 100
}
