fn super_admin_test_active_zones(handler: &RuntimeHandler, wanted_id: i32) -> Vec<ZoneKey> {
    handler
        .world
        .execute(WorldCommand::InspectBosses)
        .unwrap()
        .updates
        .into_iter()
        .filter_map(|update| match update.event {
            WorldEvent::BossJoined { boss_id, zone, .. } if boss_id == wanted_id => Some(zone),
            _ => None,
        })
        .collect()
}

fn super_admin_test_spawn_boss(handler: &RuntimeHandler, boss_id: i32, map_id: MapId) {
    let definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&handler.catalog(), boss_id, boss_id)
            .unwrap();
    assert_eq!(definition.phases[0].respawn_delay_ms, u64::MAX);
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id,
            map_id,
            preferred_zone: Some(ZoneId(2)),
            position: None,
        })
        .unwrap();
}

#[test]
fn super_admin_runtime_respawns_once_on_a_different_map_after_fifteen_minutes() {
    let (mut handler, _, running, worker) =
        active_test_runtime(AccountId(96_241), "adminroam", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let boss_id = crate::world_bosses::SUPER_ADMIN_BOSS_ID;
    handler.managed_boss_ids.push(boss_id);
    super_admin_test_spawn_boss(&handler, boss_id, MapId(5));
    handler.tick_super_admin(1_000);

    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id })
        .unwrap();
    handler.tick_super_admin(2_000);
    handler.tick_super_admin(901_000);
    assert!(super_admin_test_active_zones(&handler, boss_id).is_empty());
    let pending = handler.pending_roaming_boss_respawns(901_000);
    assert_eq!(pending, vec![(boss_id, Some(MapId(5)), 1_000)]);

    handler.tick_super_admin(902_000);
    handler.tick_super_admin(902_000);
    let first = super_admin_test_active_zones(&handler, boss_id);
    assert_eq!(first.len(), 1);
    assert_ne!(first[0].map_id, MapId(5));
    assert!((2..handler.catalog().maps[&first[0].map_id].zones).contains(&first[0].zone_id.0));

    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id })
        .unwrap();
    handler.tick_super_admin(903_000);
    handler.tick_super_admin(1_803_000);
    let second = super_admin_test_active_zones(&handler, boss_id);
    assert_eq!(second.len(), 1);
    assert_ne!(second[0].map_id, first[0].map_id);
    assert!(second[0].zone_id.0 >= 2);
}

#[test]
fn super_admin_disabled_roster_does_not_auto_spawn() {
    let (handler, _, running, worker) = active_test_runtime(AccountId(96_242), "adminoff", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.tick_super_admin(1_000);
    handler.tick_super_admin(20_000_000);
    assert!(
        super_admin_test_active_zones(&handler, crate::world_bosses::SUPER_ADMIN_BOSS_ID)
            .is_empty()
    );
    assert!(handler.scheduled.lock().unwrap().roaming_bosses.is_empty());
}

#[test]
fn super_admin_and_mabu_keep_independent_respawn_timers() {
    let (mut handler, _, running, worker) =
        active_test_runtime(AccountId(96_243), "adminmabu", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let admin_id = crate::world_bosses::SUPER_ADMIN_BOSS_ID;
    let mabu_id = crate::roaming_mabu::BOSS_ID;
    handler.managed_boss_ids.extend([admin_id, mabu_id]);
    for boss_id in [admin_id, mabu_id] {
        super_admin_test_spawn_boss(&handler, boss_id, MapId(27));
    }
    handler.tick_super_admin(1_000);
    handler.tick_roaming_mabu(1_000);
    for boss_id in [admin_id, mabu_id] {
        handler
            .world
            .execute(WorldCommand::DespawnBoss { boss_id })
            .unwrap();
    }
    handler.tick_super_admin(2_000);
    handler.tick_roaming_mabu(2_000);
    handler.tick_super_admin(302_000);
    handler.tick_roaming_mabu(302_000);
    assert!(super_admin_test_active_zones(&handler, admin_id).is_empty());
    assert_eq!(super_admin_test_active_zones(&handler, mabu_id).len(), 1);

    handler.tick_super_admin(902_000);
    assert_eq!(super_admin_test_active_zones(&handler, admin_id).len(), 1);
    assert_eq!(super_admin_test_active_zones(&handler, mabu_id).len(), 1);
}
