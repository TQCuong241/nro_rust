use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_consignment_buy(player: &PlayerSnapshot, listing_id: i16) -> bool {
    player.gems > 0 && listing_id >= 0
}
