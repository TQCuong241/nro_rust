use super::super::context::BaHatMitMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn resolve_ba_hat_mit_selection(
    player: &PlayerSnapshot,
    menu: BaHatMitMenu,
    selection: usize,
) -> (BaHatMitMenu, &'static str) {
    let _ = (player, selection);
    (menu, "Ba Hat Mit action")
}
