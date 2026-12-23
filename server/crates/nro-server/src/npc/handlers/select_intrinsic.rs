use super::super::context::IntrinsicMenu;

#[must_use]
pub fn process_intrinsic_select(menu: IntrinsicMenu, selection: usize) -> IntrinsicMenu {
    if selection == 0 {
        IntrinsicMenu::ConfirmGold
    } else if selection == 1 {
        IntrinsicMenu::ConfirmVip
    } else {
        menu
    }
}
