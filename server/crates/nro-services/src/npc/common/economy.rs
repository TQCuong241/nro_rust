use nro_domain::PlayerSnapshot;

#[must_use]
pub fn can_afford_gold(player: &PlayerSnapshot, amount: i64) -> bool {
    player.gold >= amount
}

#[must_use]
pub fn can_afford_gems(player: &PlayerSnapshot, amount: i32) -> bool {
    player.gems >= i64::from(amount)
}
