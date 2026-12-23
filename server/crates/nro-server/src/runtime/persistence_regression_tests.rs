fn persistence_test_repository(player: &PlayerSnapshot) -> MemoryPlayerRepository {
    let repository = MemoryPlayerRepository::new();
    let id = repository
        .create(&NewPlayer {
            account_id: player.account_id,
            name: player.name.clone(),
            gender: player.gender,
            head: player.head,
        })
        .unwrap();
    assert_eq!(id, player.id);
    repository
}

fn assert_gameplay_mutation_saves(
    handler: &RuntimeHandler,
    session: SessionContext,
    repository: &MemoryPlayerRepository,
    before_version: u64,
) {
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.version, before_version);
    let result = save_active_sessions(repository, &handler.sessions);
    assert_eq!((result.saved, result.failed), (1, 0));
    let mut expected = *after;
    expected.version = before_version + 1;
    assert_eq!(
        repository.load_by_account(expected.account_id).unwrap(),
        Some(expected)
    );
    let next = save_active_sessions(repository, &handler.sessions);
    assert_eq!((next.attempted, next.saved, next.failed), (0, 0, 0));
}

#[test]
fn equipment_upgrade_dirties_without_advancing_database_version() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_101), "saveupgrade", |player| {
            player.gold = 1_000_000;
            player.inventory = vec![
                ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(0),
                    quantity: 1,
                    options: vec![ItemOption {
                        option_id: 47,
                        param: 100,
                    }],
                    created_at_ms: 0,
                },
                ItemStack {
                    slot: 1,
                    template_id: ItemTemplateId(223),
                    quantity: 10,
                    options: Vec::new(),
                    created_at_ms: 0,
                },
            ];
        });
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    handler.handle_upgrade_item_combine_request(session, &before, &[0, 1]);
    let after = handler.active_player(session.id).unwrap();
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert!(after.gold < before.gold);
    assert_gameplay_mutation_saves(&handler, session, &repository, before.version);
}

#[test]
fn training_activation_dirties_without_advancing_database_version() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_102), "savetraining", |_| {});
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    handler.handle_training_action(session, &before);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .item_time
            .auto_training_active(unix_time_millis())
    );
    assert_gameplay_mutation_saves(&handler, session, &repository, before.version);
}

#[test]
fn checkin_dirties_without_advancing_database_version() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_103), "savecheckin", |_| {});
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    handler.handle_santa_checkin_confirm(session);
    let after = handler.active_player(session.id).unwrap();
    handler.handle_santa_checkin_confirm(session);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert_eq!(after.gold, before.gold + 200_000);
    assert_eq!(after.gems, before.gems + 5);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
    assert_gameplay_mutation_saves(&handler, session, &repository, before.version);
}

fn prepare_pickup_claim(
    handler: &RuntimeHandler,
    session: SessionContext,
) -> (
    SessionPlayerOwner,
    ZoneKey,
    nro_world::MapItemClaim,
    nro_world::MapItem,
) {
    let player = handler.active_player(session.id).unwrap();
    let owner = handler
        .sessions
        .lock()
        .unwrap()
        .current_owner_for_session(session.id)
        .unwrap();
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let response = handler
        .world
        .execute(WorldCommand::DropMapItem {
            zone,
            template_id: ItemTemplateId(0),
            quantity: 1,
            position: player.position,
            owner: Some(player.id),
            options: vec![ItemOption {
                option_id: 47,
                param: 123,
            }],
        })
        .unwrap();
    let item = response.map_items[0].clone();
    let claim = nro_world::MapItemClaim::default();
    handler
        .execute_player_action(
            &owner,
            WorldCommand::ClaimMapItem {
                player_id: player.id,
                zone,
                expected: item.clone(),
                claim: claim.clone(),
            },
        )
        .unwrap();
    (owner, zone, claim, item)
}

#[test]
fn pickup_preserves_intervening_autosave_vitals_and_progression() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_104), "savepickup", |player| {
            player.inventory.clear();
        });
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    let (owner, zone, claim, item) = prepare_pickup_claim(&handler, session);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("active");
        };
        active.hp = 77;
        active.power += 123;
        active.gold += 777;
    }
    assert_eq!(
        save_active_sessions(&repository, &handler.sessions).saved,
        1
    );
    let saved = handler.active_player(session.id).unwrap();
    handler
        .deliver_claimed_map_item(&owner, zone, &claim)
        .unwrap()
        .unwrap();
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        (after.version, after.hp, after.power, after.gold),
        (saved.version, saved.hp, saved.power, saved.gold)
    );
    assert!(
        after
            .inventory
            .iter()
            .any(|stored| stored.template_id == item.template_id)
    );
    assert_gameplay_mutation_saves(&handler, session, &repository, saved.version);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn pickup_full_bag_after_claim_restores_ground_item() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_105), "fullpickup", |player| {
            player.inventory.clear();
        });
    let (owner, zone, claim, item) = prepare_pickup_claim(&handler, session);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("active");
        };
        active.inventory_capacity = 0;
    }
    assert!(
        handler
            .deliver_claimed_map_item(&owner, zone, &claim)
            .unwrap()
            .is_err()
    );
    std::thread::sleep(Duration::from_millis(40));
    let listed = handler
        .world
        .execute(WorldCommand::ListMapItems {
            player_id: owner.player_id,
        })
        .unwrap();
    assert_eq!(
        listed
            .map_items
            .iter()
            .filter(|ground| **ground == item)
            .count(),
        1
    );
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .is_empty()
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn owner_armor_waiting_for_world_does_not_lock_sessions_or_revert_autosave() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(900_106), "armorlock", |player| {
            player.map_id = MapId(0);
        });
    handler.start_owner_updates(session.id);
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    let now_ms = unix_time_millis() + 60_001;
    let (started, ready) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let handle = handler.world.clone();
        let blocker = scope.spawn(move || {
            handle.execute(WorldCommand::MaintenanceTask(nro_world::WorldTask::new(
                move |_| {
                    started.send(()).unwrap();
                    blocked.recv_timeout(Duration::from_secs(3)).unwrap();
                    Ok(WorldResponse::default())
                },
            )))
        });
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
        let armor =
            scope.spawn(|| handler.update_owner_training_armor_with_clock(session.id, || now_ms));
        let deadline = Instant::now() + Duration::from_secs(1);
        while handler.world.queue_depth() == 0 && Instant::now() < deadline {
            std::thread::yield_now();
        }
        let queued = handler.world.queue_depth() > 0;
        let lock_available = if let Ok(mut sessions) = handler.sessions.try_lock() {
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                unreachable!()
            };
            active.gold += 321;
            true
        } else {
            false
        };
        let batch = if lock_available {
            Some(save_active_sessions(&repository, &handler.sessions))
        } else {
            None
        };
        release.send(()).unwrap();
        blocker.join().unwrap().unwrap();
        armor.join().unwrap();
        assert!(
            queued && lock_available,
            "world wait must not hold the global session registry"
        );
        assert_eq!(batch.unwrap().saved, 1);
    });
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gold, before.gold + 321);
    assert_eq!(after.version, before.version + 1);
    assert_eq!(
        handler
            .sessions
            .lock()
            .unwrap()
            .get(&session.id)
            .and_then(|state| match state {
                SessionState::Active(active) => Some(active.owner_train_armor_sweep_at_ms),
                _ => None,
            }),
        Some(now_ms)
    );
    assert_gameplay_mutation_saves(&handler, session, &repository, after.version);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
