use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_magic_tree_action(player: &PlayerSnapshot, action: i8) -> bool {
    player.map_id.0 >= 0 && (0..=5).contains(&action)
}
