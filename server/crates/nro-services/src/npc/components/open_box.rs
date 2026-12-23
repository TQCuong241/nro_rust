use nro_domain::PlayerSnapshot;

/// Component Mở rương đồ cá nhân (Re-usable component)
#[must_use]
pub fn open_personal_box(player: &PlayerSnapshot) -> usize {
    player.inventory.len()
}
