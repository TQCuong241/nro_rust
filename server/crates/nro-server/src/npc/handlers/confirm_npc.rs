use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_npc_menu_confirm(player: &PlayerSnapshot, selection: usize) -> bool {
    player.map_id.0 >= 0 && selection < 10
}
