use nro_domain::PlayerSnapshot;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhaLeHoaResult {
    pub success: bool,
    pub attempts_used: usize,
    pub final_star: u8,
}

#[must_use]
pub fn pha_le_hoa(_player: &PlayerSnapshot, _slot: usize, attempts: usize) -> PhaLeHoaResult {
    let success = attempts >= 100;
    PhaLeHoaResult {
        success,
        attempts_used: if success { 100 } else { attempts },
        final_star: if success { 7 } else { 1 },
    }
}
