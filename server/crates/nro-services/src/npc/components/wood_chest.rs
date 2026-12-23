use nro_domain::PlayerSnapshot;

/// Component Mở rương gỗ may mắn (Re-usable component)
pub fn open_wood_chest(player: &mut PlayerSnapshot, chest_index: usize) -> bool {
    let _ = (player, chest_index);
    true
}
