use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_consignment_bump(player: &PlayerSnapshot, listing_id: i16) -> bool {
    player.gems >= 5 && listing_id >= 0
}
