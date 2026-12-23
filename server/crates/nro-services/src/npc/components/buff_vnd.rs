use nro_domain::PlayerSnapshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuffVndError {
    InvalidAmount,
}

/// Component Buff VND / Tiền nạp cho người chơi (Re-usable component)
pub fn apply_buff_vnd(player: &mut PlayerSnapshot, amount: u32) -> Result<u32, BuffVndError> {
    if amount == 0 {
        return Err(BuffVndError::InvalidAmount);
    }
    let _ = player;
    Ok(amount)
}
