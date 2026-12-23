use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_task_talk(player: &PlayerSnapshot, npc_id: i16) -> bool {
    player.map_id.0 >= 0 && npc_id >= 0
}
