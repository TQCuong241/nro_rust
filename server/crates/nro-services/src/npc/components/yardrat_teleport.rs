use nro_domain::{MapId, PlayerSnapshot};

/// Component Dịch chuyển Yardrat (Re-usable component)
#[must_use]
pub fn teleport_yardrat_component(player: &PlayerSnapshot, zone_id: u8) -> MapId {
    let _ = (player, zone_id);
    MapId(131)
}
