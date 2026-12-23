use super::super::context::OpenNpcMenuContext;
use nro_domain::PlayerSnapshot;
use nro_services::MagicTreeMenu;

#[must_use]
pub fn handle_magic_tree_select_action(
    player: &PlayerSnapshot,
    menu: MagicTreeMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = (player, selection);
    (OpenNpcMenuContext::MagicTree(menu), "Cây đậu thần response")
}
