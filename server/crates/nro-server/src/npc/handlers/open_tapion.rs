use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_tapion_open(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 19
}
