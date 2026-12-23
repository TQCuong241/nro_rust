use nro_domain::PlayerSnapshot;

/// Component Đổi tên nhân vật (Re-usable component)
pub fn change_character_name(player: &mut PlayerSnapshot, new_name: &str) -> bool {
    let _ = (player, new_name);
    true
}
