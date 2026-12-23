use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_shop_sale(player: &PlayerSnapshot, slot: usize) -> bool {
    player.map_id.0 >= 0 && slot < player.inventory.len()
}
