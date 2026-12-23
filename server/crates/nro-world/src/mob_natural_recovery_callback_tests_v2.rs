use super::*;

fn initialize_recovery_history(state: &mut model::MobAiState, clock: u64) {
    state.recovery_at_ms = clock;
}

fn recovery_history(state: &model::MobAiState) -> String {
    state.recovery_at_ms.to_string()
}

include!("mob_natural_recovery_observer_core_v1.rs");

fn recovery_native_zone() -> Zone {
    Zone::with_content(
        MapId(0),
        ZoneId(0),
        10,
        vec![MobState {
            index: 0,
            template_id: MobTemplateId(0),
            mob_type: 0,
            hp: 100,
            max_hp: 100,
            alive: true,
            level: 0,
            elite_level: 0,
            damage_percent: 0,
            potential_percent: 50,
            max_potential: 42,
            position: Position::default(),
            respawn_at_ms: None,
        }],
    )
}

#[test]
fn actual_native_mob_death_paths_retain_recovery_clock_without_repeat_death_reset() {
    let mut zone = recovery_native_zone();
    zone.damage_mob_with_options(0, 100, 1_000, PlayerId(0), true)
        .unwrap();
    assert_eq!(zone.mob_ai[&0].recovery_at_ms, 1_000);
    assert_eq!(zone.mobs[0].respawn_at_ms, Some(6_000));
    zone.damage_mob_with_options(0, 100, 2_000, PlayerId(0), true)
        .unwrap();
    assert_eq!(zone.mob_ai[&0].recovery_at_ms, 1_000);
    let mut area = recovery_native_zone();
    area.mobs.push(MobState {
        index: 1,
        ..area.mobs[0]
    });
    let injuries =
        area.damage_mobs_in_area(Position::default(), 1, 1, 100, 3_000, PlayerId(0), true);
    assert_eq!(injuries.len(), 2);
    assert!(injuries.iter().all(|injury| injury.died));
    assert_eq!(area.mob_ai[&0].recovery_at_ms, 3_000);
    assert_eq!(area.mob_ai[&1].recovery_at_ms, 3_000);
    assert!(area.mobs.iter().all(|mob| mob.respawn_at_ms == Some(8_000)));
}

#[test]
fn native_recovery_stays_inside_initially_dead_callback_and_uses_strict_threshold() {
    let mut random = JavaRandom::new(-1);
    let mut living = recovery_native_zone();
    living.mobs[0].hp = 20;
    assert!(living.update_mob_respawns(100_000, &mut random).is_empty());
    assert_eq!(living.mobs[0].hp, 20);
    assert_eq!(living.mob_ai[&0].recovery_at_ms, 0);
    for (callback, count, recovery_clock) in [(31_000, 1, 1_000), (31_001, 2, 31_001)] {
        let mut zone = recovery_native_zone();
        zone.damage_mob_with_options(0, 100, 1_000, PlayerId(0), true)
            .unwrap();
        let updates = zone.update_mob_respawns(callback, &mut random);
        assert_eq!(updates.len(), count);
        assert!(
            updates
                .iter()
                .all(|update| matches!(update.event, WorldEvent::MobRespawned { .. }))
        );
        assert_eq!(zone.mob_ai[&0].recovery_at_ms, recovery_clock);
        assert!(
            zone.update_mob_respawns(callback + 100_000, &mut random)
                .is_empty()
        );
        assert_eq!(zone.mob_ai[&0].recovery_at_ms, recovery_clock);
    }
    let mut recent = recovery_native_zone();
    recent
        .damage_mob_with_options(0, 100, 1_000, PlayerId(0), true)
        .unwrap();
    assert!(recent.update_mob_respawns(6_000, &mut random).is_empty());
    assert_eq!(recent.update_mob_respawns(6_001, &mut random).len(), 1);
    assert_eq!(recent.mob_ai[&0].recovery_at_ms, 1_000);
    assert!(recent.update_mob_respawns(100_000, &mut random).is_empty());
}
