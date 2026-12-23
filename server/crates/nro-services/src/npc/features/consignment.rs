use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_consignment_access(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 84
}
