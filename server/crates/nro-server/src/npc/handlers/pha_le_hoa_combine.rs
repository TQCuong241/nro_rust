use nro_domain::PlayerSnapshot;
use nro_services::npc::pha_le_hoa::{PhaLeHoaResult, pha_le_hoa};

#[must_use]
pub fn execute_pha_le_hoa(player: &PlayerSnapshot, slot: usize, attempts: usize) -> PhaLeHoaResult {
    pha_le_hoa(player, slot, attempts)
}
