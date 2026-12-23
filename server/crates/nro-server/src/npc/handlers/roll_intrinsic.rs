use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_intrinsic_roll(player: &PlayerSnapshot, vip: bool) -> bool {
    if vip {
        player.gems >= 100
    } else {
        player.gold >= 100_000
    }
}
