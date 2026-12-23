use nro_domain::PlayerSnapshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuffGemsError {
    MaxGemsReached,
    InvalidAmount,
}

pub fn apply_buff_gems(player: &mut PlayerSnapshot, amount: u32) -> Result<i64, BuffGemsError> {
    if amount == 0 {
        return Err(BuffGemsError::InvalidAmount);
    }
    let max_gems: i64 = nro_domain::MAX_GAME_VALUE;
    let added = i64::from(amount);
    if player.gems >= max_gems {
        return Err(BuffGemsError::MaxGemsReached);
    }
    let next_gems = (player.gems + added).min(max_gems);
    player.gems = next_gems;
    Ok(next_gems)
}
