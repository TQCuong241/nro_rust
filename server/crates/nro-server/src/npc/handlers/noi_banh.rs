use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_noi_banh_access(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 0 || player.map_id.0 == 7 || player.map_id.0 == 14
}
