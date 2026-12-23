use nro_domain::PlayerSnapshot;

#[must_use]
pub fn handle_generic_menu_select(player: &PlayerSnapshot, selection: usize) -> &'static str {
    let _ = (player, selection);
    "Option selected"
}
