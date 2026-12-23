use nro_domain::{MapId, PlayerSnapshot};

#[must_use]
pub fn validate_spaceship_transport(player: &PlayerSnapshot, planet: u8) -> Option<MapId> {
    if player.map_id.0 >= 0 {
        super::transport::calculate_spaceship_target(planet)
    } else {
        None
    }
}
