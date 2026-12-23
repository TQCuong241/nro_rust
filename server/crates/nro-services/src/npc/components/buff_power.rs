use nro_domain::PlayerSnapshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuffPowerError {
    InvalidAmount,
}

pub fn apply_buff_power(player: &mut PlayerSnapshot, amount: u64) -> Result<i64, BuffPowerError> {
    if amount == 0 {
        return Err(BuffPowerError::InvalidAmount);
    }
    let added = i64::try_from(amount).unwrap_or(i64::MAX);
    player.power += added;
    player.potential += added;
    Ok(player.power)
}
