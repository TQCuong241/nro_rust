use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_consignment_cancel(player: &PlayerSnapshot, listing_id: i32) -> bool {
    player.map_id.0 == 84 && listing_id >= 0
}
