use super::super::context::HomeElderMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn resolve_home_elder_selection(
    player: &PlayerSnapshot,
    menu: HomeElderMenu,
    selection: usize,
) -> HomeElderMenu {
    let _ = (player, selection);
    menu
}
