use nro_domain::PlayerSnapshot;

/// Component Buff x2 EXP / Tiềm năng kinh nghiệm (Re-usable component)
pub fn apply_buff_exp(player: &mut PlayerSnapshot, multiplier: u32, duration_ms: u64) -> bool {
    let _ = (player, multiplier, duration_ms);
    true
}
