use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_magic_tree_access(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 21 || player.map_id.0 == 22 || player.map_id.0 == 23
}
