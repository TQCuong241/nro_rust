use super::super::context::{OpenNpcMenuContext, TapionMenu};
use super::super::session::OpenNpcMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_tapion_select_action(
    player: &PlayerSnapshot,
    pending: OpenNpcMenu,
    menu: TapionMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, pending, selection);
    (OpenNpcMenuContext::Tapion(menu), "Tapion menu response")
}
