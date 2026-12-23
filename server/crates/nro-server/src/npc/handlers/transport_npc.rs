use nro_domain::{MapId, PlayerSnapshot};

#[must_use]
pub fn validate_npc_transport(player: &PlayerSnapshot, target_map: MapId) -> bool {
    player.map_id.0 >= 0 && target_map.0 >= 0
}
