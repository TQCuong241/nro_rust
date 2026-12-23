use crate::EconomyService;
use nro_domain::{Currency, PlayerSnapshot};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeductCurrencyError {
    InsufficientFunds,
}

/// Trừ vàng / ngọc nguyên tử của người chơi (Re-usable NPC component)
pub fn deduct_player_currency(
    player: &mut PlayerSnapshot,
    currency: Currency,
    amount: i64,
) -> Result<(), DeductCurrencyError> {
    EconomyService::debit_currency(player, currency, amount)
        .map_err(|_| DeductCurrencyError::InsufficientFunds)
}
