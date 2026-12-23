use nro_domain::PlayerSnapshot;

#[must_use]
pub fn calculate_npc_reward_multiplier(player: &PlayerSnapshot) -> u32 {
    if player.gems > 0 { 2 } else { 1 }
}
