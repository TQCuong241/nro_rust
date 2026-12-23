use super::super::context::BaHatMitMenu;
use nro_domain::PlayerSnapshot;

#[must_use]
pub fn process_ba_hat_mit_select(
    player: &PlayerSnapshot,
    current: BaHatMitMenu,
    selection: usize,
) -> (BaHatMitMenu, &'static str) {
    let _ = (player, selection);
    (current, "Selected Ba Hat Mit menu option")
}
