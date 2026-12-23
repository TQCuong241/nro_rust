use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_mabu_egg_access(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 5
}
