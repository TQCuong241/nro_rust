#[test]
fn calick_registry_adds_the_missing_past_menu_without_changing_other_routes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let current = NpcMenuRegistry::from_catalog(&catalog);
    let mut without_past_calick = catalog.clone();
    for (map_id, map) in &mut without_past_calick.maps {
        if *map_id != MapId(102) {
            map.npc_ids.retain(|npc| *npc != NpcTemplateId(38));
        }
    }
    let previous = NpcMenuRegistry::from_catalog(&without_past_calick);
    println!(
        "Ca Lich menu counts: previous={}, current={}",
        previous.menu_count(),
        current.menu_count()
    );
    assert_eq!(current.menu_count(), previous.menu_count() + 1);
    assert!(previous.resolve(MapId(27), NpcTemplateId(38), 0).is_none());
    assert_eq!(
        current.select(MapId(27), NpcTemplateId(38), 0, 1).unwrap(),
        &MenuAction::Custom("calick_future".to_owned()),
    );
    assert_eq!(
        current.select(MapId(102), NpcTemplateId(38), 0, 1).unwrap(),
        &MenuAction::Custom("calick_past".to_owned()),
    );
    for (map, npc) in [(24, 10), (25, 11), (26, 12), (102, 37)] {
        assert_eq!(
            current.resolve(MapId(map), NpcTemplateId(npc), 0),
            previous.resolve(MapId(map), NpcTemplateId(npc), 0),
        );
    }
}

#[test]
fn calick_future_menu_and_round_trip_match_java() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_001), "calicktrip", |player| {
            player.map_id = MapId(27);
            player.position = Position { x: 156, y: 192 };
            player.main_task.id = 24;
            player.main_task.index = 0;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    let opened = open_npc(&handler, session, 38);
    let menu = opened.iter().find(|message| message.command == 32).unwrap();
    let (npc, title, options) = decode_npc_menu(menu);
    assert_eq!(npc, 38);
    assert_eq!(title, "Chào chú, cháu có thể giúp gì?");
    assert_eq!(options, ["Kể\nChuyện", "Đi đến\nTương lai", "Từ chối"]);

    let before = handler.active_player(session.id).unwrap();
    let started = select_npc(&handler, session, 38, 1);
    assert_eq!(
        started
            .iter()
            .map(|message| message.command)
            .collect::<Vec<_>>(),
        [-65, -105]
    );
    let mut reader = started[1].reader();
    assert_eq!(reader.read_i16().unwrap(), 60);
    assert_eq!(reader.read_i8().unwrap(), 0);
    assert_eq!(reader.remaining(), 0);
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(27));

    let arrived = handler.handle(session, Message::new(-105, Vec::new()));
    assert!(arrived.iter().any(|message| message.command == -24));
    assert!(arrived.iter().any(|message| message.command == -65));
    let future = handler.active_player(session.id).unwrap();
    assert_eq!(future.map_id, MapId(102));
    assert!((60..=200).contains(&future.position.x));
    assert_eq!(future.position.y, 5);
    assert_eq!(future.inventory, before.inventory);
    assert_eq!(
        (future.gold, future.gems, future.ruby),
        (before.gold, before.gems, before.ruby)
    );

    let opened = open_npc(&handler, session, 38);
    let menu = opened.iter().find(|message| message.command == 32).unwrap();
    assert_eq!(decode_npc_menu(menu).2, ["Kể\nChuyện", "Quay về\nQuá khứ"]);
    let returned = select_npc(&handler, session, 38, 1);
    assert!(returned.iter().any(|message| message.command == -24));
    let past = handler.active_player(session.id).unwrap();
    assert_eq!(past.map_id, MapId(24));
    assert_eq!(past.position.y, 5);

    let replay = handler.handle(session, Message::new(-105, Vec::new()));
    assert!(!replay.iter().any(|message| message.command == -24));
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(24));
}

#[test]
fn calick_future_timeout_completes_once_without_client_callback() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_002), "calickwait", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 38);
    let before = Instant::now();
    select_npc(&handler, session, 38, 1);
    handler.dispatch_due_runtime_actions(before + Duration::from_secs(59));
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(27));

    open_npc(&handler, session, 38);
    assert!(select_npc(&handler, session, 38, 1).is_empty());
    handler.dispatch_due_runtime_actions(Instant::now() + Duration::from_secs(61));
    assert_eq!(
        handler.active_player(session.id).unwrap().map_id,
        MapId(102)
    );
    let arrived = handler.active_player(session.id).unwrap();
    handler.dispatch_due_runtime_actions(Instant::now() + Duration::from_secs(120));
    assert_eq!(handler.active_player(session.id).unwrap(), arrived);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_calick_transports
            .is_empty()
    );
}

#[test]
fn calick_visibility_and_menu_require_java_task_progress() {
    for task in [19, 20, 21, 22, 23, 24] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(85_010 + task), "calickgate", |player| {
                player.map_id = MapId(27);
                player.main_task.id = task as i16;
                player.main_task.index = 0;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let before = handler.active_player(session.id).unwrap();
        assert_eq!(
            nro_services::java_npc_visible_to_player(&before, NpcTemplateId(38)),
            task >= 24,
        );
        let opened = open_npc(&handler, session, 38);
        assert_eq!(
            opened.iter().any(|message| message.command == 32),
            task >= 24
        );
        if task < 24 {
            let rejected = select_npc(&handler, session, 38, 1);
            assert!(!rejected.iter().any(|message| message.command == -105));
            assert_eq!(handler.active_player(session.id).unwrap(), before);
            assert!(
                handler
                    .scheduled
                    .lock()
                    .unwrap()
                    .pending_calick_transports
                    .is_empty()
            );
        }
    }
}

#[test]
fn calick_story_uses_java_tutorial_packet_and_each_npcs_avatar() {
    for (map, npc) in [(27, 38), (102, 38), (102, 37)] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(85_100 + map + npc), "calickstory", |player| {
                player.map_id = MapId(map as i16);
                player.main_task.id = 24;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        open_npc(&handler, session, npc as i16);
        let before = handler.active_player(session.id).unwrap();
        let story = select_npc(&handler, session, npc as i16, 0);
        assert_eq!(story.len(), 1);
        assert_eq!(story[0].command, 38);
        let mut reader = story[0].reader();
        assert_eq!(reader.read_i16().unwrap(), npc as i16);
        let text = reader.read_utf().unwrap();
        assert!(text.starts_with("20 năm trước bọn Android sát thủ"));
        assert!(text.contains("mẹ cháu đã chế tạo thành công cỗ máy thời gian"));
        assert!(text.ends_with("Khi nào chú cần sự giúp đỡ của cháu hãy đến đây nhé"));
        assert_eq!(
            reader.read_i16().unwrap(),
            handler.catalog().npcs[&NpcTemplateId(npc as i16)].avatar
        );
        assert_eq!(reader.remaining(), 0);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn calick_task_dialogue_precedes_transport_menu_like_java() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_003), "calicktask", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
            player.main_task.index = 1;
            player.main_task.count = 0;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let dialogue = open_npc(&handler, session, 38);
    assert!(dialogue.iter().any(|message| message.command == 38));
    assert!(!dialogue.iter().any(|message| message.command == 32));
    let player = handler.active_player(session.id).unwrap();
    assert_eq!((player.main_task.id, player.main_task.index), (24, 2));
    assert_eq!(player.map_id, MapId(27));
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_calick_transports
            .is_empty()
    );
}

#[test]
fn calick_rejects_forged_and_stale_menu_selections() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_004), "calickstale", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    assert!(
        !select_npc(&handler, session, 38, 1)
            .iter()
            .any(|message| message.command == -105)
    );
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    open_npc(&handler, session, 38);
    handler.handle_npc_map_change(session, &before, MapId(24));
    assert!(
        !select_npc(&handler, session, 38, 1)
            .iter()
            .any(|message| message.command == -105)
    );
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_calick_transports
            .is_empty()
    );
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(24));
}

#[test]
fn calick_pending_trip_cannot_pull_player_back_after_another_map_change() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_005), "calickcancel", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 38);
    select_npc(&handler, session, 38, 1);
    let player = handler.active_player(session.id).unwrap();
    handler.handle_npc_map_change(session, &player, MapId(24));
    let callback = handler.handle(session, Message::new(-105, Vec::new()));
    assert!(!callback.iter().any(|message| message.command == -24));
    handler.dispatch_due_runtime_actions(Instant::now() + Duration::from_secs(61));
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(24));
}

#[test]
fn calick_disconnect_clears_pending_trip_and_cannot_affect_relogin() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_006), "calickrelog", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 38);
    select_npc(&handler, session, 38, 1);
    let player = handler.active_player(session.id).unwrap();
    handler.disconnected(session);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_calick_transports
            .is_empty()
    );
    let replacement = SessionContext {
        id: session.id + 100_000,
        ..session
    };
    assert!(handler.activate_player(replacement, player));
    handler.dispatch_due_runtime_actions(Instant::now() + Duration::from_secs(61));
    assert_eq!(
        handler.active_player(replacement.id).unwrap().map_id,
        MapId(27)
    );
    let replay = handler.handle(replacement, Message::new(-105, Vec::new()));
    assert!(!replay.iter().any(|message| message.command == -24));
}

#[test]
fn calick_time_ring_and_future_trip_do_not_share_pending_destinations() {
    for future_first in [true, false] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(85_007 + i64::from(future_first)),
            "calickring",
            |player| {
                player.map_id = MapId(27);
                player.main_task.id = 31;
                player.main_task.index = 1;
                player.inventory.retain(|item| item.slot != 0);
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(TIME_RING_TEMPLATE_ID),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 10,
                });
                player.inventory_slot_created_at_ms[0] = 10;
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let start_future = || {
            open_npc(&handler, session, 38);
            select_npc(&handler, session, 38, 1)
        };
        if future_first {
            start_future();
            item_action_request(&handler, session, 0, 1, 0);
        } else {
            item_action_request(&handler, session, 0, 1, 0);
            start_future();
        }
        let arrived = handler.handle(session, Message::new(-105, Vec::new()));
        assert!(arrived.iter().any(|message| message.command == -24));
        let expected = if future_first {
            TIME_RING_PLANET_ENTRY_MAP
        } else {
            102
        };
        assert_eq!(
            handler.active_player(session.id).unwrap().map_id,
            MapId(expected)
        );
        handler.dispatch_due_runtime_actions(Instant::now() + Duration::from_secs(61));
        let active = handler.active_player(session.id).unwrap();
        assert_eq!(active.map_id, MapId(expected));
        assert_eq!(
            active
                .inventory
                .iter()
                .find(|item| item.template_id.0 == TIME_RING_TEMPLATE_ID)
                .unwrap()
                .quantity,
            1
        );
    }
}

#[test]
fn calick_missing_future_map_does_not_mutate_player_location() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_009), "calickfull", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 38);
    select_npc(&handler, session, 38, 1);
    let before = handler.active_player(session.id).unwrap();
    let mut catalog = handler.catalog().as_ref().clone();
    catalog.maps.remove(&MapId(102));
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
    let failed = handler.handle(session, Message::new(-105, Vec::new()));
    assert!(failed.iter().any(|message| message.command == -25));
    assert!(!failed.iter().any(|message| message.command == -24));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_calick_transports
            .is_empty()
    );
}

#[test]
fn calick_tennis_spaceship_uses_java_model_and_restores_vitals() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(85_010), "calicktennis", |player| {
            player.map_id = MapId(27);
            player.main_task.id = 24;
            player.has_tennis_spaceship = true;
            player.hp = 1;
            player.mp = 1;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 38);
    let started = select_npc(&handler, session, 38, 1);
    let mut reader = started[0].reader();
    reader.read_i32().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 3);
    handler.handle(session, Message::new(-105, Vec::new()));
    let active = handler.active_player(session.id).unwrap();
    assert_eq!(active.map_id, MapId(102));
    assert_eq!((active.hp, active.mp), (active.max_hp, active.max_mp));
}
