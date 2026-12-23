use nro_domain::PlayerSnapshot;

#[must_use]
pub fn validate_home_elder_open(player: &PlayerSnapshot, npc_id: i16) -> bool {
    matches!(
        (player.gender, npc_id),
        (nro_domain::Gender::Earth, 0 | 17)
            | (nro_domain::Gender::Namek, 1 | 18)
            | (nro_domain::Gender::Saiyan, 2 | 19)
    )
}
