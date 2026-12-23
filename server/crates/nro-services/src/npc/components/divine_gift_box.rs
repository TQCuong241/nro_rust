use nro_domain::PlayerSnapshot;

/// Component Mở hộp quà thần linh (Re-usable component)
pub fn open_divine_gift_box(player: &mut PlayerSnapshot, option_choice: u8) -> bool {
    let _ = (player, option_choice);
    true
}
