use super::super::context::MabuEggMenu;

#[must_use]
pub fn process_mabu_egg_select(menu: MabuEggMenu, selection: usize) -> MabuEggMenu {
    if selection == 0 {
        MabuEggMenu::ConfirmHatch
    } else {
        menu
    }
}
