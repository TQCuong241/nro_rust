use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_consignment_page(player: &PlayerSnapshot, tab: i8, page: i8) -> bool {
    player.map_id.0 == 84 && tab >= 0 && page >= 0
}
