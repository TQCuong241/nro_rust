fn queued_pet_progression(
    handler: &RuntimeHandler,
    session: SessionContext,
    change: impl FnOnce(&RuntimeHandler),
) {
    let (started, ready) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    thread::scope(|scope| {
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
        let progression = scope.spawn(|| {
            handler.update_owner_pet_progression(session.id, unix_time_millis());
        });
        let deadline = Instant::now() + Duration::from_secs(1);
        while handler.world.queue_depth() == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        let queued = handler.world.queue_depth() > 0;
        if queued {
            change(handler);
        }
        release.send(()).unwrap();
        blocker.join().unwrap().unwrap();
        progression.join().unwrap();
        assert!(queued, "a changed pet must enqueue world maintenance");
    });
}

#[test]
fn owner_pet_progression_world_wait_preserves_fresh_wallet_autosave_and_training() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_001), "petfresh", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 1_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
    queued_pet_progression(&handler, session, |handler| {
        {
            let mut sessions = handler
                .sessions
                .try_lock()
                .expect("world wait must not lock sessions");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!("active");
            };
            active.gold += 321;
            active.hp = 7;
            active.pet.as_mut().unwrap().potential += 1_000_000_000;
        }
        assert_eq!(
            save_active_sessions(&repository, &handler.sessions).saved,
            1
        );
    });
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        (after.gold, after.hp, after.version),
        (before.gold + 321, 7, before.version + 1)
    );
    let pet = after.pet.as_ref().unwrap();
    assert!(
        pet.potential > 900_000_000,
        "must train from the fresh potential, not the queued copy"
    );
    assert!(pet.potential < 1_001_000_000);
    let previous_pet = before.pet.as_ref().unwrap();
    assert!(
        pet.base_hp > previous_pet.base_hp
            || pet.base_mp > previous_pet.base_mp
            || pet.base_damage > previous_pet.base_damage
    );
    assert_gameplay_mutation_saves(&handler, session, &repository, after.version);
}

#[test]
fn owner_pet_progression_rejects_replaced_actors_and_removed_pets() {
    for scenario in ["owner", "pet", "removed"] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(952_002), "petidentity", |player| {
                player.map_id = MapId(0);
                player.position = Position { x: 30_000, y: 0 };
                player.pet = Some(training_pet(2_000, 1_000_000));
            });
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let before = handler.active_player(session.id).unwrap().pet;
        queued_pet_progression(&handler, session, |handler| {
            let mut sessions = handler
                .sessions
                .try_lock()
                .expect("world wait must not lock sessions");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!("active");
            };
            match scenario {
                "owner" => {
                    active.player_publication.actor.as_mut().unwrap().identity = Default::default()
                }
                "pet" => active.pet_actor.as_mut().unwrap().identity = Default::default(),
                "removed" => active.pet = None,
                _ => unreachable!(),
            }
        });
        assert_eq!(
            handler.active_player(session.id).unwrap().pet,
            if scenario == "removed" { None } else { before },
            "{scenario}"
        );
    }
}

#[test]
fn owner_pet_progression_skips_contended_locks_then_retries_without_losing_points() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_003), "petcontention", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 1_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    {
        let _outbound = handler.outbound.write().unwrap();
        handler.update_owner_pet_progression(session.id, unix_time_millis());
    }
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    thread::scope(|scope| {
        let sessions = handler.sessions.lock().unwrap();
        let (done, observed) = std::sync::mpsc::sync_channel(1);
        let runtime = &handler;
        let progression = scope.spawn(move || {
            runtime.update_owner_pet_progression(session.id, unix_time_millis());
            done.send(()).unwrap();
        });
        let completed = observed.recv_timeout(Duration::from_secs(1)).is_ok();
        drop(sessions);
        progression.join().unwrap();
        assert!(
            completed,
            "maintenance preflight must not wait for sessions"
        );
    });
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    let (started, ready) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    thread::scope(|scope| {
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
        let (done, observed) = std::sync::mpsc::sync_channel(1);
        let runtime = &handler;
        let progression = scope.spawn(move || {
            runtime.update_owner_pet_progression(session.id, unix_time_millis());
            done.send(()).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(1);
        while handler.world.queue_depth() == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        let queued = handler.world.queue_depth() > 0;
        let sessions = handler
            .sessions
            .try_lock()
            .expect("queued maintenance releases sessions");
        release.send(()).unwrap();
        let completed = observed.recv_timeout(Duration::from_secs(1)).is_ok();
        drop(sessions);
        blocker.join().unwrap().unwrap();
        progression.join().unwrap();
        assert!(
            queued && completed,
            "world maintenance must not wait for sessions"
        );
    });
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .pet
            .as_ref()
            .unwrap()
            .potential
            < 1_000_000
    );
}

#[test]
fn owner_pet_progression_noop_does_not_wait_for_or_enqueue_world() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_004), "petnoop", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 0));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let (started, ready) = std::sync::mpsc::sync_channel(1);
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    thread::scope(|scope| {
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
        let (done, observed) = std::sync::mpsc::sync_channel(1);
        let runtime = &handler;
        let progression = scope.spawn(move || {
            runtime.update_owner_pet_progression(session.id, unix_time_millis());
            done.send(()).unwrap();
        });
        let completed = observed.recv_timeout(Duration::from_secs(1)).is_ok();
        let empty = handler.world.queue_depth() == 0;
        release.send(()).unwrap();
        blocker.join().unwrap().unwrap();
        progression.join().unwrap();
        assert!(
            completed && empty,
            "unchanged pets must stay off the world queue"
        );
    });
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn owner_pet_progression_keeps_changed_only_magic_tree_refresh() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(952_007), "pettree", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 1_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let tree = {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("active");
        };
        active.magic_tree.is_upgrading = true;
        active.magic_tree.last_upgrade_at_ms = 0;
        active.magic_tree
    };
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("active");
        };
        let mut expected = tree;
        refresh_magic_tree(&mut expected, unix_time_millis());
        assert_eq!(active.magic_tree, expected);
        active.pet.as_mut().unwrap().potential = 0;
        active.magic_tree = tree;
    }
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    let sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
        panic!("active");
    };
    assert_eq!(active.magic_tree, tree);
}
