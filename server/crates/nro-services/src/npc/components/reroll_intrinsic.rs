use crate::intrinsic::{IntrinsicPayment, IntrinsicRollOutcome, reroll_intrinsic};
use nro_data::GameCatalog;
use nro_domain::PlayerSnapshot;

pub fn reroll_intrinsic_component(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    payment: IntrinsicPayment,
    seed: u64,
) -> Result<IntrinsicRollOutcome, String> {
    reroll_intrinsic(catalog, player, payment, seed).map_err(|err| err.to_string())
}
