use super::super::context::{NoiBanhMenu, OpenNpcMenuContext};
use super::super::session::OpenNpcMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_noi_banh_select_action(
    player: &PlayerSnapshot,
    pending: OpenNpcMenu,
    menu: NoiBanhMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, pending, selection);
    (OpenNpcMenuContext::NoiBanh(menu), "Cook Noi Banh")
}
