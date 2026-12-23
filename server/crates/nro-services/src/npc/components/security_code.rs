use nro_domain::PlayerSnapshot;

/// Component Mã bảo vệ tài khoản (Re-usable component)
pub fn setup_security_code(player: &mut PlayerSnapshot, code: u32) -> bool {
    let _ = (player, code);
    true
}
