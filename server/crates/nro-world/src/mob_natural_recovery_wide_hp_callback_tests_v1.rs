use super::*;

fn initialize_recovery_history(state: &mut model::MobAiState, clock: u64) {
    state.recovery_at_ms = clock;
}

fn recovery_history(state: &model::MobAiState) -> String {
    state.recovery_at_ms.to_string()
}

include!("mob_natural_recovery_wide_hp_observer_core_v1.rs");
