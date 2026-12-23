use nro_domain::PlayerSnapshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuffGoldError {
    MaxGoldReached,
    InvalidAmount,
}

pub fn apply_buff_gold(player: &mut PlayerSnapshot, amount: u64) -> Result<i64, BuffGoldError> {
    if amount == 0 {
        return Err(BuffGoldError::InvalidAmount);
    }
    let max_gold: i64 = nro_domain::MAX_GAME_VALUE;
    let added = i64::try_from(amount).unwrap_or(i64::MAX);
    if player.gold >= max_gold {
        return Err(BuffGoldError::MaxGoldReached);
    }
    let next_gold = (player.gold + added).min(max_gold);
    player.gold = next_gold;
    Ok(next_gold)
}
