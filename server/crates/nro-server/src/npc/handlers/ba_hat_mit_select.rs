use super::super::context::{BaHatMitMenu, OpenNpcMenuContext};
use super::super::session::OpenNpcMenu;
use nro_domain::PlayerSnapshot;
use nro_protocol::Message;

pub fn handle_ba_hat_mit_select_action(
    player: &PlayerSnapshot,
    pending: OpenNpcMenu,
    menu: BaHatMitMenu,
    selection: usize,
) -> Result<(OpenNpcMenuContext, Vec<Message>), String> {
    let _ = (player, pending, menu, selection);
    Ok((OpenNpcMenuContext::BaHatMit(BaHatMitMenu::Base), Vec::new()))
}
