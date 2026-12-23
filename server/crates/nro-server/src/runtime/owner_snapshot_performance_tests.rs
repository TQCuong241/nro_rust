fn owner_snapshot_fixture(player: &mut PlayerSnapshot) {
    player.map_id = MapId(0);
    player.position = Position { x: 30_000, y: 0 };
    player.inventory_capacity = 100;
    player.inventory_slot_created_at_ms.resize(100, 0);
    player.inventory = (0..60)
        .map(|slot| ItemStack {
            slot,
            template_id: ItemTemplateId(0),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 47,
                param: 100,
            }],
            created_at_ms: 0,
        })
        .collect();
    player.pet = Some(training_pet(2_000, 0));
}

#[test]
fn owner_task_hint_keeps_payload_and_magic_tree_refresh_without_full_snapshots() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_005), "ownerhint", owner_snapshot_fixture);
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("active");
        };
        active.magic_tree.is_upgrading = true;
        active.magic_tree.last_upgrade_at_ms = 0;
        active.magic_tree.current_peas = 0;
        active.player.clone()
    };
    assert_eq!(
        handler.owner_task_count_message(session.id).unwrap(),
        handler.task_count_message(&before)
    );
    let after = {
        let sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
            panic!("active");
        };
        active.player.clone()
    };
    let mut expected = before;
    refresh_magic_tree(&mut expected.magic_tree, unix_time_millis());
    assert_eq!(after.magic_tree.level, expected.magic_tree.level);
    assert!(!after.magic_tree.is_upgrading);
    assert_eq!(after, expected);
    assert!(handler.owner_task_count_message(u64::MAX).is_none());
}

#[test]
#[ignore = "manual release owner snapshot/no-op maintenance comparison; memory fixtures only"]
fn owner_snapshot_hot_path_benchmark() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_006), "snapshotbench", owner_snapshot_fixture);
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let expected = handler.task_count_message(&player);
    assert_eq!(
        handler.owner_task_count_message(session.id).unwrap(),
        expected
    );
    let iterations = 20_000;
    let legacy = || {
        let started = Instant::now();
        for _ in 0..iterations {
            let player = handler.active_player(session.id).unwrap();
            std::hint::black_box(player.map_id);
            {
                let sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                    panic!("active");
                };
                let mut next = active.player.as_ref().clone();
                assert!(
                    !nro_services::advance_pet_progression(
                        &handler.catalog(),
                        &mut next,
                        unix_time_millis(),
                        handler.next_drop_entropy(),
                    )
                    .unwrap()
                    .changed()
                );
            }
            let player = handler.active_player(session.id).unwrap();
            assert_eq!(
                std::hint::black_box(handler.task_count_message(&player)),
                expected
            );
        }
        started.elapsed().as_micros()
    };
    let optimized = || {
        let started = Instant::now();
        for _ in 0..iterations {
            std::hint::black_box(
                handler
                    .with_active_player(session.id, |player| player.map_id)
                    .unwrap(),
            );
            handler.update_owner_pet_progression(session.id, unix_time_millis());
            assert_eq!(
                std::hint::black_box(handler.owner_task_count_message(session.id).unwrap()),
                expected
            );
        }
        started.elapsed().as_micros()
    };
    let mut legacy_us = Vec::new();
    let mut optimized_us = Vec::new();
    for round in 0..6 {
        if round % 2 == 0 {
            legacy_us.push(legacy());
            optimized_us.push(optimized());
        } else {
            optimized_us.push(optimized());
            legacy_us.push(legacy());
        }
    }
    assert_eq!(handler.active_player(session.id).unwrap(), player);
    let report = serde_json::json!({
        "iterations": iterations,
        "inventory_items": 60,
        "pet_potential": 0,
        "legacy_us": legacy_us,
        "optimized_us": optimized_us,
        "scope": "two owner queries plus unchanged-pet progression, not full owner tick or CCU",
        "expected_payload": expected.payload.to_vec(),
    });
    println!("OWNER_SNAPSHOT_BENCH {report}");
    if let Ok(path) = std::env::var("NRO_OWNER_SNAPSHOT_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
}
