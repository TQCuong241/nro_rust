use super::super::context::{ConsignmentMenu, OpenNpcMenuContext};
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_consignment_select_action(
    player: &PlayerSnapshot,
    menu: ConsignmentMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, selection);
    (OpenNpcMenuContext::Consignment(menu), "Ký gửi response")
}
