fn point_recovery_fixture_world(
    encoded: &str,
    map_id: MapId,
) -> (
    World,
    ZoneKey,
    ActorIdentity,
    nro_domain::PointRecoveryRates,
) {
    let options = if encoded.is_empty() {
        Vec::new()
    } else {
        encoded
            .split(',')
            .map(|entry| {
                let (option_id, param) = entry.split_once(':').unwrap();
                nro_domain::ItemOption {
                    option_id: option_id.parse().unwrap(),
                    param: param.parse().unwrap(),
                }
            })
            .collect()
    };
    let mut snapshot = nro_domain::PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "poratadisciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(PetStatus::Follow),
        limit_power: 0,
        power: 2_000_000,
        potential: 0,
        stamina: 0,
        max_stamina: 0,
        base_hp: 337,
        base_mp: 779,
        base_damage: 43,
        base_defense: 3,
        base_critical: 2,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 300,
        mp: 700,
        equipment: if encoded.is_empty() {
            Vec::new()
        } else {
            vec![nro_domain::ItemStack {
                slot: 0,
                template_id: ItemTemplateId(0),
                quantity: 1,
                options,
                created_at_ms: 0,
            }]
        },
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        skills: Vec::new(),
    };
    snapshot.setup_clothes();
    snapshot.refresh_derived_vitals();
    snapshot.refresh_derived_vitals();
    let stats = snapshot.derived_stats();
    let rates = snapshot.point_recovery_rates();
    let key = ZoneKey {
        map_id,
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    world.set_combat_enabled(false);
    world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
    for (player_id, session_id) in [(101, 701), (102, 702)] {
        let mut owner = player(player_id);
        owner.session_id = session_id;
        world
            .execute(WorldCommand::Join {
                player: owner,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
    }
    let mut actor = pet(101, PetStatus::Follow, Position { x: 540, y: 300 });
    actor.combat = CombatStats {
        hp: snapshot.hp,
        max_hp: stats.max_hp,
        mp: snapshot.mp,
        max_mp: stats.max_mp,
        attack: stats.attack,
        defense: stats.defense,
        critical_percent: u8::try_from(stats.critical).unwrap(),
    };
    actor.skills.clear();
    actor.selected_skill = None;
    let identity = actor.actor_identity();
    world
        .execute(WorldCommand::RegisterPet { pet: actor })
        .unwrap();
    world
        .execute(WorldCommand::SetPetPointRecoveryRates {
            master_id: PlayerId(101),
            identity: identity.clone(),
            session_id: 701,
            rates,
        })
        .unwrap();
    world
        .execute(WorldCommand::SetPetFusionWaiting {
            master_id: PlayerId(101),
            identity: identity.clone(),
            session_id: 701,
        })
        .unwrap();
    (world, key, identity, rates)
}

fn advance_pet_point_recovery_only(world: &mut World, elapsed_ms: u64) -> Vec<WorldUpdate> {
    world.now_ms = world.now_ms.saturating_add(elapsed_ms);
    let mut updates = world.update_pet_point_recovery();
    world.stamp_pet_updates(&mut updates);
    updates
}

#[test]
fn pet_point_recovery_gear_update_matches_executed_original_java() {
    let reference = include_str!("../testdata/point_recovery_update_java.tsv");
    let mut checked = 0;
    let mut world_updates = 0;
    let mut mismatches = Vec::new();
    let mut capture =
        "case\thp\tmp\trecovery_hp\trecovery_mp\tclock_changed\tstatus\tpresent\tworld_updates\n"
            .to_owned();
    for row in reference.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let (mut world, key, identity, rates) = point_recovery_fixture_world(fields[2], MapId(0));
        if fields[3] == "true" {
            let mut sync = world.zones[&key].pets[&PlayerId(101)].sync_state();
            sync.combat.hp = 0;
            world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(101),
                    sync,
                })
                .unwrap();
        }
        let elapsed = fields[4].parse::<u64>().unwrap();
        let updates = advance_pet_point_recovery_only(&mut world, elapsed);
        world_updates += updates.len();
        let current = &world.zones[&key].pets[&PlayerId(101)];
        let clock_changed = current.point_recovery_last_update_at_ms() != Some(0);
        let actual = [
            current.combat.max_hp.to_string(),
            current.combat.max_mp.to_string(),
            current.combat.hp.to_string(),
            current.combat.mp.to_string(),
            rates.hp.to_string(),
            rates.mp.to_string(),
            clock_changed.to_string(),
            i8::from(current.status).to_string(),
            world.pet_zone_of(PlayerId(101)).is_some().to_string(),
        ];
        if actual.iter().map(String::as_str).collect::<Vec<_>>() != fields[5..14] {
            mismatches.push(format!(
                "case={} expected={:?} actual={actual:?}",
                fields[0],
                &fields[5..14]
            ));
        }
        assert_eq!(current.actor_identity(), identity);
        assert_eq!(
            current.point_recovery_last_update_at_ms(),
            Some(if clock_changed { elapsed } else { 0 })
        );
        for update in &updates {
            let WorldEvent::PetPointsRecovered {
                master_id,
                pet_id,
                actor,
                session_id,
                hp,
                mp,
                max_hp,
                ..
            } = &update.event
            else {
                panic!("unexpected update for case {}: {update:?}", fields[0]);
            };
            assert_eq!(
                (*master_id, *pet_id, *session_id, *hp, *mp, *max_hp),
                (
                    PlayerId(101),
                    PlayerId(-101),
                    701,
                    current.combat.hp,
                    current.combat.mp,
                    current.combat.max_hp
                )
            );
            assert_eq!(actor.identity, identity);
            assert_eq!(actor.presence.zone, Some(key));
            assert_eq!(
                update
                    .recipients
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>(),
                [PlayerId(101), PlayerId(102)].into_iter().collect()
            );
            assert!(actor.sequence > 0);
            assert!(!update.event.is_coalescable());
            assert_eq!(update.event.coalesce_key(), None);
        }
        assert_eq!(
            updates.len(),
            usize::from(fields[3] == "false" && elapsed > 30_000)
        );
        capture.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            fields[0],
            actual[2],
            actual[3],
            actual[4],
            actual[5],
            actual[6],
            actual[7],
            actual[8],
            updates.len()
        ));
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_POINT_RECOVERY_UPDATE_WORLD_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    println!(
        "POINT_RECOVERY_UPDATE_WORLD cases={checked} world_updates={world_updates} mismatches={}",
        mismatches.len()
    );
    assert_eq!(checked, 480);
    assert_eq!(world_updates, 80);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn pet_point_recovery_preserves_clock_when_rates_are_rebound_and_does_not_catch_up() {
    let (mut world, key, identity, rates) = point_recovery_fixture_world("", MapId(0));
    assert_eq!(world.advance_time(Duration::from_millis(30_000)).len(), 0);
    assert_eq!(world.advance_time(Duration::from_millis(1)).len(), 1);
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 303);
    world
        .execute(WorldCommand::SetPetPointRecoveryRates {
            master_id: PlayerId(101),
            identity,
            session_id: 701,
            rates,
        })
        .unwrap();
    assert_eq!(world.advance_time(Duration::from_millis(30_000)).len(), 0);
    assert_eq!(world.advance_time(Duration::from_millis(1)).len(), 1);
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 306);
    assert_eq!(world.advance_time(Duration::from_millis(90_000)).len(), 1);
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 309);
    assert_eq!(world.advance_time(Duration::ZERO).len(), 0);
}

#[test]
fn pet_point_recovery_dead_tick_only_advances_recovery_clock() {
    let (mut world, key, _, _) = point_recovery_fixture_world("", MapId(0));
    let mut sync = world.zones[&key].pets[&PlayerId(101)].sync_state();
    sync.combat.hp = 0;
    world
        .execute(WorldCommand::SyncPet {
            master_id: PlayerId(101),
            sync,
        })
        .unwrap();
    assert!(advance_pet_point_recovery_only(&mut world, 30_001).is_empty());
    let current = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!(
        (
            current.combat.hp,
            current.combat.mp,
            current.point_recovery_last_update_at_ms()
        ),
        (0, 700, Some(30_001))
    );
    let mut sync = current.sync_state();
    sync.combat.hp = 100;
    world
        .execute(WorldCommand::SyncPet {
            master_id: PlayerId(101),
            sync,
        })
        .unwrap();
    assert!(advance_pet_point_recovery_only(&mut world, 0).is_empty());
    assert!(advance_pet_point_recovery_only(&mut world, 30_000).is_empty());
    assert_eq!(advance_pet_point_recovery_only(&mut world, 1).len(), 1);
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 103);
}

#[test]
fn pet_point_recovery_rejects_stale_actor_and_owner_session() {
    let (mut world, key, identity, rates) = point_recovery_fixture_world("", MapId(0));
    let before = world.zones[&key].pets[&PlayerId(101)].clone();
    for (actor, session_id) in [(ActorIdentity::default(), 701), (identity, 702)] {
        assert_eq!(
            world.execute(WorldCommand::SetPetPointRecoveryRates {
                master_id: PlayerId(101),
                identity: actor,
                session_id,
                rates,
            }),
            Err(WorldError::PetUnavailable)
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(101)], before);
    }
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .players
        .get_mut(&PlayerId(101))
        .unwrap()
        .session_id = 703;
    assert!(world.advance_time(Duration::from_millis(30_001)).is_empty());
    assert_eq!(world.zones[&key].pets[&PlayerId(101)], before);
}

#[test]
fn pet_point_recovery_is_not_run_by_owner_update_on_home_maps() {
    for map_id in [MapId(21), MapId(22), MapId(23)] {
        let (mut world, key, _, _) = point_recovery_fixture_world("", map_id);
        assert!(world.advance_time(Duration::from_millis(30_001)).is_empty());
        let current = &world.zones[&key].pets[&PlayerId(101)];
        assert_eq!(
            (
                current.combat.hp,
                current.combat.mp,
                current.point_recovery_last_update_at_ms()
            ),
            (300, 700, Some(0))
        );
    }
}

#[test]
fn pet_point_recovery_keeps_live_vitals_and_clock_through_fusion_and_restore() {
    let (mut world, key, identity, _) = point_recovery_fixture_world("", MapId(0));
    assert_eq!(world.advance_time(Duration::from_millis(30_001)).len(), 1);
    let stale = world.zones[&key].pets[&PlayerId(101)].clone();
    let combat = world.zones[&key].players[&PlayerId(101)].combat.clone();
    world
        .execute(WorldCommand::FusePetAndUpdateCombat {
            pet: stale.clone(),
            combat: combat.clone(),
        })
        .unwrap();
    assert_eq!(world.advance_time(Duration::from_millis(30_001)).len(), 1);
    let hidden = &world.detached_pets[&PlayerId(101)];
    assert_eq!(
        (
            hidden.combat.hp,
            hidden.combat.mp,
            hidden.point_recovery_last_update_at_ms()
        ),
        (306, 714, Some(60_002))
    );
    let hidden_update = world.advance_time(Duration::from_millis(30_001));
    assert!(
        matches!(hidden_update.as_slice(), [WorldUpdate { recipients, event: WorldEvent::PetStateObserved { hp: 309, mp: 721, .. } }] if recipients.is_empty())
    );
    let mut fallback = stale;
    fallback.status = PetStatus::Follow;
    world
        .execute(WorldCommand::AttachPetAndUpdateCombat {
            pet: fallback,
            combat,
        })
        .unwrap();
    let restored = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!(restored.actor_identity(), identity);
    assert_eq!(
        (
            restored.combat.hp,
            restored.combat.mp,
            restored.point_recovery_last_update_at_ms()
        ),
        (309, 721, Some(90_003))
    );
    assert!(
        world
            .advance_time(Duration::from_millis(30_000))
            .iter()
            .all(|update| !matches!(update.event, WorldEvent::PetPointsRecovered { .. }))
    );
}

include!("pet_point_recovery_outer_tests.rs");
