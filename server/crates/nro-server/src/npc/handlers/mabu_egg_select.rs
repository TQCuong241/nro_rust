use super::super::context::{MabuEggMenu, OpenNpcMenuContext};
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_mabu_egg_select_action(
    player: &PlayerSnapshot,
    menu: MabuEggMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, selection);
    (OpenNpcMenuContext::MabuEgg(menu), "Ma Bử trứng response")
}
