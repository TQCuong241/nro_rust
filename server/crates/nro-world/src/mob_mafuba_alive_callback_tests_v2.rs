use super::*;

fn initialize_alive_native_history(
    state: &mut model::MobAiState,
    owner: &mut WorldPlayer,
    last_tick: u64,
    caster_type: u8,
    setup_ms: u64,
) {
    let _ = setup_ms;
    state.mafuba_last_tick_ms = last_tick;
    state.mafuba_seal.as_mut().unwrap().next_tick_ms = last_tick + 500;
    owner.mafuba_type_item = caster_type;
}

fn alive_native_history(state: &model::MobAiState, owner: &WorldPlayer) -> (String, String) {
    (
        state.mafuba_last_tick_ms.to_string(),
        owner.mafuba_type_item.to_string(),
    )
}

fn alive_native_effect_injury(event: &WorldEvent) -> Option<String> {
    match event {
        WorldEvent::MobInjured {
            zone,
            mob_index,
            damage,
            hp_remaining,
        } => Some(format!(
            "mob-injury,{},{},{mob_index},{damage},{hp_remaining}",
            zone.map_id.0, zone.zone_id.0
        )),
        _ => None,
    }
}

include!("mob_mafuba_alive_callback_observer_core_v1.rs");
