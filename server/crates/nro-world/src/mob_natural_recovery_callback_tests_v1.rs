use super::*;

fn initialize_recovery_history(state: &mut model::MobAiState, clock: u64) {
    let _ = (state, clock);
}

fn recovery_history(state: &model::MobAiState) -> String {
    let _ = state;
    "unsupported".to_owned()
}

include!("mob_natural_recovery_observer_core_v1.rs");
