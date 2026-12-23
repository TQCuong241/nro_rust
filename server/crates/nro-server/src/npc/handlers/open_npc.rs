use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn validate_npc_menu_open(map: MapId, npc: NpcTemplateId) -> bool {
    map.0 >= 0 && npc.0 >= 0
}
