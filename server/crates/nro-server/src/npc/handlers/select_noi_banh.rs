use super::super::context::NoiBanhMenu;

#[must_use]
pub fn process_noi_banh_select(_current: NoiBanhMenu, selection: usize) -> NoiBanhMenu {
    if selection == 0 {
        NoiBanhMenu::ChooseRecipe
    } else {
        NoiBanhMenu::Dismiss
    }
}
