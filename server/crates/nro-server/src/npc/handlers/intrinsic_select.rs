use super::super::context::{IntrinsicMenu, OpenNpcMenuContext};
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_intrinsic_select_action(
    player: &PlayerSnapshot,
    menu: IntrinsicMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, selection);
    (OpenNpcMenuContext::Intrinsic(menu), "Nội tại response")
}
