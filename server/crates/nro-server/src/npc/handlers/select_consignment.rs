use super::super::context::ConsignmentMenu;

#[must_use]
pub fn process_consignment_select(menu: ConsignmentMenu, selection: usize) -> ConsignmentMenu {
    if selection == 0 {
        ConsignmentMenu::Shop
    } else {
        menu
    }
}
