fn recovery_test_runtime(
    account: i64,
) -> (RuntimeHandler, SessionContext, Arc<AtomicBool>, WorldWorker) {
    active_test_runtime(AccountId(account), &format!("recover{account}"), |player| {
        player.map_id = MapId(0);
        player.base_hp = 1_000;
        player.base_mp = 1_200;
        player.refresh_derived_vitals_at(0);
        player.hp = 300;
        player.mp = 700;
        player.max_stamina = 1_000;
        player.stamina = 998;
    })
}

fn recovery_test_clocks(handler: &RuntimeHandler, session: SessionContext) -> (u64, u64) {
    let sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
        panic!("active");
    };
    (
        active.owner_point_recovery_at_ms,
        active.owner_stamina_recovery_at_ms,
    )
}

#[test]
fn owner_recovery_rejects_disabled_home_and_departed_owner_without_deadlines() {
    for scenario in ["disabled", "home", "departed"] {
        let (handler, session, running, worker) = recovery_test_runtime(951_007);
        if scenario != "disabled" {
            handler.start_owner_updates(session.id);
        }
        if scenario == "home" {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!("active");
            };
            active.player.map_id = MapId(21);
        }
        let before = handler.active_player(session.id).unwrap();
        if scenario == "departed" {
            handler
                .world
                .execute(WorldCommand::Leave {
                    player_id: before.id,
                })
                .unwrap();
        }
        handler.update_owner_point_recovery_with_clock(session.id, || 60_001);
        assert_eq!(
            handler.active_player(session.id).unwrap(),
            before,
            "{scenario}"
        );
        assert_eq!(
            recovery_test_clocks(&handler, session),
            (0, 0),
            "{scenario}"
        );
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}

#[test]
fn owner_recovery_preserves_strict_boundaries_and_phase_clock_order() {
    let (handler, session, running, worker) = recovery_test_runtime(951_001);
    handler.start_owner_updates(session.id);
    let before = handler.active_player(session.id).unwrap();
    handler.update_owner_point_recovery_with_clock(session.id, || 30_000);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(recovery_test_clocks(&handler, session), (0, 0));
    let expected = before.point_recovery_rates().recover_vitals(
        before.hp,
        before.mp,
        before.max_hp,
        before.max_mp,
    );
    let reads = Arc::new(AtomicU64::new(0));
    let observed = Arc::clone(&reads);
    let mut timeline = [30_001, 30_002, 60_001, 60_002].into_iter();
    handler.update_owner_point_recovery_with_clock(session.id, move || {
        observed.fetch_add(1, Ordering::Relaxed);
        timeline.next().expect("exactly four phase clock reads")
    });
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        (after.hp, after.mp, after.stamina),
        (expected.0, expected.1, 999)
    );
    assert_eq!(recovery_test_clocks(&handler, session), (30_002, 60_002));
    assert_eq!(reads.load(Ordering::Relaxed), 4);
    handler.update_owner_point_recovery_with_clock(session.id, || 60_002);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn owner_recovery_preserves_dead_vitals_and_full_stamina_deadlines() {
    let (handler, session, running, worker) = recovery_test_runtime(951_002);
    handler.start_owner_updates(session.id);
    let before = handler.active_player(session.id).unwrap();
    let mut combat = RuntimeHandler::combat_stats(&before);
    combat.hp = 0;
    handler
        .world
        .execute(WorldCommand::UpdateCombat {
            player_id: before.id,
            combat,
        })
        .unwrap();
    handler.update_owner_point_recovery_with_clock(session.id, || 60_001);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!((after.hp, after.mp, after.stamina), (0, before.mp, 999));
    assert_eq!(recovery_test_clocks(&handler, session), (60_001, 60_001));
    handler.update_owner_point_recovery_with_clock(session.id, || 120_002);
    assert_eq!(handler.active_player(session.id).unwrap().stamina, 1_000);
    handler.update_owner_point_recovery_with_clock(session.id, || 180_003);
    assert_eq!(recovery_test_clocks(&handler, session), (180_003, 120_002));
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn owner_recovery_world_wait_does_not_lock_sessions_or_revert_autosave() {
    let (handler, session, running, worker) = recovery_test_runtime(951_003);
    handler.start_owner_updates(session.id);
    let before = handler.active_player(session.id).unwrap();
    let repository = persistence_test_repository(&before);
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
        let recovery =
            scope.spawn(|| handler.update_owner_point_recovery_with_clock(session.id, || 60_001));
        let deadline = Instant::now() + Duration::from_secs(1);
        while handler.world.queue_depth() == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        let queued = handler.world.queue_depth() > 0;
        let available = if let Ok(mut sessions) = handler.sessions.try_lock() {
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!("active");
            };
            active.gold += 321;
            true
        } else {
            false
        };
        let saved = available.then(|| save_active_sessions(&repository, &handler.sessions));
        release.send(()).unwrap();
        blocker.join().unwrap().unwrap();
        recovery.join().unwrap();
        assert!(
            queued && available,
            "owner recovery must release the global sessions lock before waiting for world"
        );
        assert_eq!(saved.unwrap().saved, 1);
    });
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gold, before.gold + 321);
    assert_eq!(after.version, before.version + 1);
    assert_eq!(after.stamina, 999);
    assert_gameplay_mutation_saves(&handler, session, &repository, after.version);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn owner_recovery_skips_contended_locks_without_consuming_deadlines() {
    let (handler, session, running, worker) = recovery_test_runtime(951_004);
    handler.start_owner_updates(session.id);
    let before = handler.active_player(session.id).unwrap();
    {
        let _outbound = handler.outbound.write().unwrap();
        handler.update_owner_point_recovery_with_clock(session.id, || 60_001);
    }
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(recovery_test_clocks(&handler, session), (0, 0));
    thread::scope(|scope| {
        let _sessions = handler.sessions.lock().unwrap();
        let (done, observed) = std::sync::mpsc::sync_channel(1);
        let runtime = &handler;
        let recovery = scope.spawn(move || {
            runtime.update_owner_point_recovery_with_clock(session.id, || 60_001);
            done.send(()).unwrap();
        });
        let completed = observed.recv_timeout(Duration::from_secs(1)).is_ok();
        drop(_sessions);
        recovery.join().unwrap();
        assert!(completed, "maintenance must not wait for the sessions lock");
    });
    assert_eq!(recovery_test_clocks(&handler, session), (0, 0));
    handler.update_owner_point_recovery_with_clock(session.id, || 60_001);
    assert_eq!(handler.active_player(session.id).unwrap().stamina, 999);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn owner_recovery_queued_request_rechecks_identity_and_fresh_deadlines() {
    for invalid_identity in [false, true] {
        let (handler, session, running, worker) =
            recovery_test_runtime(951_005 + i64::from(invalid_identity));
        handler.start_owner_updates(session.id);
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
            let recovery = scope
                .spawn(|| handler.update_owner_point_recovery_with_clock(session.id, || 60_001));
            let deadline = Instant::now() + Duration::from_secs(1);
            while handler.world.queue_depth() == 0 && Instant::now() < deadline {
                thread::yield_now();
            }
            assert!(handler.world.queue_depth() > 0);
            {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    panic!("active");
                };
                if invalid_identity {
                    active.player_publication.actor.as_mut().unwrap().identity =
                        nro_world::ActorIdentity::default();
                } else {
                    active.owner_point_recovery_at_ms = 60_001;
                    active.owner_stamina_recovery_at_ms = 60_001;
                }
            }
            release.send(()).unwrap();
            blocker.join().unwrap().unwrap();
            recovery.join().unwrap();
        });
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        assert_eq!(
            recovery_test_clocks(&handler, session),
            if invalid_identity {
                (0, 0)
            } else {
                (60_001, 60_001)
            }
        );
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}
