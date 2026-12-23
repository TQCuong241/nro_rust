use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_ba_hat_mit_open(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 5 || player.map_id.0 == 42 || player.map_id.0 == 43 || player.map_id.0 == 44
}
