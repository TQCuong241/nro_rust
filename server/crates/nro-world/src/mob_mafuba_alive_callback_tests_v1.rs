use super::*;

fn initialize_alive_native_history(state: &mut model::MobAiState, owner: &mut WorldPlayer, last_tick: u64, caster_type: u8, setup_ms: u64) {
    let _ = (owner, caster_type);
    state.mafuba_seal.as_mut().unwrap().next_tick_ms = if last_tick == 0 { setup_ms + 500 } else { last_tick + 500 };
}

fn alive_native_history(state: &model::MobAiState, owner: &WorldPlayer) -> (String, String) {
    let _ = owner;
    (state.mafuba_seal.map_or_else(|| "-1".to_owned(), |seal| seal.next_tick_ms.saturating_sub(500).to_string()), "unrepresented".to_owned())
}

fn alive_native_effect_injury(event: &WorldEvent) -> Option<String> {
    let _ = event;
    None
}

include!("mob_mafuba_alive_callback_observer_core_v1.rs");
