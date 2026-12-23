use super::super::context::{HomeElderMenu, OpenNpcMenuContext};
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_home_elder_select_action(
    player: &PlayerSnapshot,
    menu: HomeElderMenu,
    selection: usize,
) -> (OpenNpcMenuContext, &'static str) {
    let _ = player;
    match (menu, selection) {
        (HomeElderMenu::Base, 0) => (
            OpenNpcMenuContext::HomeElder(HomeElderMenu::Talk),
            "Quy Lão Kame chào con!",
        ),
        _ => (
            OpenNpcMenuContext::HomeElder(HomeElderMenu::Base),
            "Trưởng lão chúc con lên đường may mắn!",
        ),
    }
}
