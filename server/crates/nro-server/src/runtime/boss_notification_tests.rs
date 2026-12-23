struct BossNotificationRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for BossNotificationRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn boss_notification_response(boss_id: i32, map_id: i16, name: &str) -> WorldResponse {
    WorldResponse {
        updates: vec![WorldUpdate {
            recipients: Vec::new(),
            event: WorldEvent::BossAppeared {
                boss_id,
                zone: ZoneKey {
                    map_id: MapId(map_id),
                    zone_id: ZoneId(0),
                },
                name: name.to_owned(),
            },
        }],
        location: None,
        map_items: Vec::new(),
    }
}

#[test]
fn boss_notification_encoder_uses_java_command_93_and_utf_payload() {
    let text = "BOSS Super Broly v\u{1eeb}a xu\u{1ea5}t hi\u{1ec7}n t\u{1ea1}i L\u{00e0}ng Aru";
    let message = nro_services::encode_server_notification(text).unwrap();
    assert_eq!(message.command, 93);
    let mut reader = message.reader();
    assert_eq!(reader.read_utf().unwrap(), text);
    assert_eq!(reader.remaining(), 0);
    assert_eq!(nro_services::encode_notice(text).unwrap().command, -25);
}

#[test]
fn boss_notification_cloned_bosses_preserve_the_java_notification_flag() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let legacy = nro_content::LegacyBossCatalog::from_catalog(&catalog);
    for canonical_id in [-1, -2, -28, -20, -21, -22] {
        for runtime_id in [canonical_id, canonical_id - 100_000] {
            let definition = crate::world_bosses::duplicate_legacy_boss_definition(
                &catalog,
                canonical_id,
                runtime_id,
            )
            .unwrap();
            assert_eq!(
                definition.notify_disabled,
                canonical_id == -1
                    || legacy
                        .manifest_for_id(canonical_id)
                        .unwrap()
                        .notify_disabled
            );
        }
    }
}

#[test]
fn boss_notification_queue_preserves_order_and_waits_fifteen_hundred_ms() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(26_401), "bossnoticefifo", |_| {});
    let _runtime = BossNotificationRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut response = boss_notification_response(-28, 0, "Fide");
    response
        .updates
        .extend(boss_notification_response(-2, 0, "Super Broly").updates);
    response
        .updates
        .extend(boss_notification_response(-3, 0, "Cell").updates);
    response.updates.push(response.updates[0].clone());
    handler.queue_boss_appearance_notices(&response);
    assert_eq!(
        handler.scheduled.lock().unwrap().server_notifications.len(),
        3
    );
    let now = Instant::now();
    let first = handler.take_due_server_notification(now).unwrap();
    assert!(first.reader().read_utf().unwrap().starts_with("BOSS Fide "));
    assert!(handler.take_due_server_notification(now).is_none());
    assert!(
        handler
            .take_due_server_notification(now + Duration::from_millis(1_499))
            .is_none()
    );
    let second = handler
        .take_due_server_notification(now + Duration::from_millis(1_500))
        .unwrap();
    assert!(
        second
            .reader()
            .read_utf()
            .unwrap()
            .starts_with("BOSS Super Broly ")
    );
    let late = now + Duration::from_secs(30);
    let third = handler.take_due_server_notification(late).unwrap();
    assert!(third.reader().read_utf().unwrap().starts_with("BOSS Cell "));
    assert!(handler.take_due_server_notification(late).is_none());
}

#[test]
fn boss_notification_suppresses_normal_broly_and_clones_but_keeps_super_broly() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(26_409), "brolynotice", |_| {});
    let _runtime = BossNotificationRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for boss_id in [-1, -100_001, -200_001] {
        handler.queue_boss_appearance_notices(&boss_notification_response(boss_id, 0, "Broly"));
    }
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .server_notifications
            .is_empty()
    );
    for boss_id in [-2, -100_002] {
        handler.queue_boss_appearance_notices(&boss_notification_response(
            boss_id,
            0,
            "Super Broly",
        ));
    }
    let scheduled = handler.scheduled.lock().unwrap();
    assert_eq!(scheduled.server_notifications.len(), 2);
    for message in &scheduled.server_notifications {
        assert!(
            message
                .reader()
                .read_utf()
                .unwrap()
                .starts_with("BOSS Super Broly ")
        );
    }
}

#[test]
fn boss_notification_map_filters_match_java_including_the_map_150_exception() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(26_402), "bossnoticemaps", |_| {});
    let _runtime = BossNotificationRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut catalog = handler.catalog().as_ref().clone();
    let mut offline = catalog.maps[&MapId(0)].clone();
    offline.id = MapId(2_000);
    offline.map_type = 1;
    catalog.maps.insert(offline.id, offline);
    let mut gas_exit = catalog.maps[&MapId(0)].clone();
    gas_exit.id = MapId(150);
    gas_exit.map_type = 0;
    catalog.maps.insert(gas_exit.id, gas_exit);
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
    let mut response = WorldResponse::default();
    for map_id in (53..=62)
        .chain(85..=91)
        .chain([111, 140, 2_000])
        .chain(114..=120)
        .chain(135..=138)
        .chain(141..=144)
        .chain(147..=149)
        .chain(151..=152)
    {
        response
            .updates
            .extend(boss_notification_response(-28, map_id, "Hidden boss").updates);
    }
    handler.queue_boss_appearance_notices(&response);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .server_notifications
            .is_empty()
    );
    for map_id in [0, 7, 14, 150] {
        handler.queue_boss_appearance_notices(&boss_notification_response(
            -28,
            map_id,
            "Visible boss",
        ));
    }
    assert_eq!(
        handler.scheduled.lock().unwrap().server_notifications.len(),
        4
    );
}

#[test]
fn boss_notification_wire_reaches_all_online_players_for_super_in_an_empty_zone() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_403), "bossnoticewire", |player| {
            player.map_id = MapId(0);
        });
    let _runtime = BossNotificationRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let observer = add_active_test_player(
        &handler,
        session,
        AccountId(26_404),
        "bossnoticepeer",
        |player| {
            player.map_id = MapId(7);
            player.zone_id = ZoneId(1);
        },
    );
    let unauthenticated_session = 999_999;
    let (network, mut clients) = open_packet_clients(
        &handler,
        &[session.id, observer.id, unauthenticated_session],
    );
    let mut definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&handler.catalog(), -2, -2).unwrap();
    for phase in &mut definition.phases {
        phase.map_id = MapId(13);
        phase.candidate_map_ids = vec![MapId(13)];
    }
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    let response = handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -2,
            map_id: MapId(13),
            preferred_zone: Some(ZoneId(3)),
            position: None,
        })
        .unwrap();
    assert!(
        response
            .updates
            .iter()
            .all(|update| update.recipients.is_empty())
    );
    handler.dispatch_world_response(&response);
    assert_eq!(
        handler.scheduled.lock().unwrap().server_notifications.len(),
        1
    );
    for client in &mut clients {
        assert_no_message(client);
    }
    handler.dispatch_server_notifications(Instant::now());
    let catalog = handler.catalog();
    let map_name = &catalog.maps[&MapId(13)].name;
    let expected =
        format!("BOSS Super Broly v\u{1eeb}a xu\u{1ea5}t hi\u{1ec7}n t\u{1ea1}i {map_name}");
    for (stream, cipher) in &mut clients[..2] {
        let message = read_message(stream, cipher);
        assert_eq!(message.command, 93);
        let mut reader = message.reader();
        assert_eq!(reader.read_utf().unwrap(), expected);
        assert_eq!(reader.remaining(), 0);
    }
    for client in &mut clients {
        assert_no_message(client);
    }
    let inspected = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    handler.queue_boss_appearance_notices(&inspected);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .server_notifications
            .is_empty()
    );
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}
