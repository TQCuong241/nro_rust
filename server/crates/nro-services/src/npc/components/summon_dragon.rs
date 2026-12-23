use nro_domain::PlayerSnapshot;

/// Gọi rồng thần thực hiện ước nguyện (Re-usable NPC component)
#[must_use]
pub fn summon_dragon_component(player: &PlayerSnapshot, wish_id: u8) -> &'static str {
    super::super::features::dragon::summon_dragon_wish(player, wish_id)
}
