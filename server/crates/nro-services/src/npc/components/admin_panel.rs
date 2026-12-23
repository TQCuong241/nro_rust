use nro_domain::PlayerSnapshot;

/// Component Menu Quản trị Admin / GM (Re-usable component)
#[must_use]
pub fn execute_admin_action(player: &PlayerSnapshot, command_id: u8) -> &'static str {
    let _ = (player, command_id);
    "Đã thực hiện lệnh quản trị"
}
