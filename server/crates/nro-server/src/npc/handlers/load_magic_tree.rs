use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_magic_tree_load(player: &PlayerSnapshot) -> bool {
    player.map_id.0 >= 0
}
