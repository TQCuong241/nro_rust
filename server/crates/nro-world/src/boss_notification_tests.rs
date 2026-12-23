fn boss_notification_world(notify_disabled: bool) -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    for zone_id in [ZoneId(0), ZoneId(1)] {
        world.add_zone(Zone::new(key.map_id, zone_id)).unwrap();
    }
    let mut definition = boss_definition(-99);
    definition.notify_disabled = notify_disabled;
    for phase in &mut definition.phases {
        phase.attack = 0;
        phase.skills.clear();
        phase.start_chat.clear();
        phase.middle_chat.clear();
        phase.lifetime_ms = None;
    }
    world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    (world, key)
}

#[test]
fn boss_notification_is_emitted_for_a_real_spawn_in_an_empty_zone() {
    let (mut world, key) = boss_notification_world(false);
    let response = world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -99,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
            position: None,
        })
        .unwrap();
    assert_eq!(response.updates.len(), 1);
    assert!(response.updates[0].recipients.is_empty());
    assert!(matches!(response.updates[0].event,
        WorldEvent::BossAppeared { boss_id: -99, zone, .. } if zone == key));
    assert!(!response.updates[0].event.is_coalescable());
    assert_eq!(response.updates[0].event.coalesce_key(), None);

    let joined = world
        .execute(WorldCommand::Join {
            player: fighter(1, 100),
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    assert!(
        !joined
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
    );

    let listed = world
        .execute(WorldCommand::ListBosses {
            player_id: PlayerId(1),
        })
        .unwrap();
    assert!(
        listed
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -99, .. }))
    );
    assert!(
        !listed
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
    );
    let inspected = world.execute(WorldCommand::InspectBosses).unwrap();
    assert!(
        !inspected
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
    );
    for zone_id in [ZoneId(1), ZoneId(0)] {
        let changed = world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id,
            })
            .unwrap();
        assert!(
            !changed
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
        );
    }
}

#[test]
fn boss_notification_respawns_follow_disabled_flags_even_without_local_players() {
    for notify_disabled in [false, true] {
        let (mut world, key) = boss_notification_world(notify_disabled);
        let spawned = world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -99,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: None,
            })
            .unwrap();
        assert_eq!(
            spawned
                .updates
                .iter()
                .filter(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
                .count(),
            usize::from(!notify_disabled)
        );
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-99)
            .unwrap();
        boss.alive = false;
        boss.hp = 0;
        boss.respawn_at_ms = Some(1);
        let updates = world.advance_time(Duration::from_millis(1));
        assert_eq!(world.zones[&key].bosses[&-99].phase_index, 1);
        assert_eq!(
            updates
                .iter()
                .filter(|update| matches!(update.event, WorldEvent::BossAppeared { .. }))
                .count(),
            usize::from(!notify_disabled)
        );
    }
}

#[test]
fn boss_notification_phase_rules_match_java_ginyu_and_bojack_overrides() {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for canonical_id in (-321..=-311).chain(-27..=-23).chain([-1, -2, -3, -99]) {
        for instance_id in [canonical_id, canonical_id - 100_000] {
            let mut definition = boss_definition(instance_id);
            definition.canonical_id = Some(canonical_id);
            let boss =
                WorldBoss::from_definition(definition, 1, key, Position::default(), 0).unwrap();
            let suppress_second_phase = matches!(canonical_id, -321 | -319..=-311 | -27..=-23);
            assert_eq!(
                boss_appearance_update(&boss, key).is_none(),
                suppress_second_phase,
                "boss {instance_id}, canonical {canonical_id}"
            );
        }
    }
}

#[test]
fn boss_radar_reports_remaining_world_time_without_broadcasting_or_faking_spawns() {
    let (mut world, key) = boss_notification_world(false);
    world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -99,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
            position: None,
        })
        .unwrap();
    let boss = world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&-99)
        .unwrap();
    boss.alive = false;
    boss.hp = 0;
    boss.respawn_at_ms = Some(u64::MAX);
    assert!(
        world
            .execute(WorldCommand::InspectBossRadar)
            .unwrap()
            .updates
            .is_empty()
    );
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&-99)
        .unwrap()
        .respawn_at_ms = Some(6500);
    assert!(
        world
            .execute(WorldCommand::InspectBosses)
            .unwrap()
            .updates
            .is_empty()
    );
    for (elapsed, remaining) in [(0, 6500), (2500, 4000)] {
        world.advance_time(Duration::from_millis(elapsed));
        let radar = world.execute(WorldCommand::InspectBossRadar).unwrap();
        assert_eq!(radar.updates.len(), 1);
        assert!(radar.updates[0].recipients.is_empty());
        assert!(matches!(&radar.updates[0].event,
            WorldEvent::BossRadarRespawn{boss_id:-99,zone,remaining_ms,..} if *zone==key && *remaining_ms==remaining));
    }
    world.advance_time(Duration::from_millis(4000));
    let radar = world.execute(WorldCommand::InspectBossRadar).unwrap();
    assert!(matches!(
        &radar.updates[0].event,
        WorldEvent::BossJoined { boss_id: -99, .. }
    ));
}
