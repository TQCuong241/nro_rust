use nro_domain::MapId;

#[must_use]
pub fn calculate_spaceship_target(planet: u8) -> Option<MapId> {
    match planet {
        0 => Some(MapId(24)),
        1 => Some(MapId(25)),
        2 => Some(MapId(26)),
        _ => None,
    }
}
