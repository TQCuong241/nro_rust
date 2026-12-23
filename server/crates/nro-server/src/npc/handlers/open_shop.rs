use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_shop_open(player: &PlayerSnapshot, shop_id: i16) -> bool {
    player.map_id.0 >= 0 && shop_id >= 0
}
