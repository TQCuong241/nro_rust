use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_intrinsic_open(player: &PlayerSnapshot) -> bool {
    player.map_id.0 >= 0
}
