use super::super::context::HomeElderMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn process_home_elder_select(
    _player: &PlayerSnapshot,
    current: HomeElderMenu,
    selection: usize,
) -> HomeElderMenu {
    if selection == 0 {
        HomeElderMenu::Talk
    } else {
        current
    }
}
