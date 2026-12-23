fn rebirth_runtime(
    account_id: i64,
    repository: Option<Arc<GameRepository>>,
) -> (RuntimeHandler, SessionContext, Arc<AtomicBool>, WorldWorker) {
    active_test_runtime_with_repo(
        AccountId(account_id),
        &format!("rebirth{account_id}"),
        repository,
        |player| {
            player.map_id = MapId(43);
            player.power = nro_domain::REBIRTH_REQUIRED_POWER;
            player.potential = 9_876_543_210_123;
            player.base_hp = 20_000;
            player.base_mp = 30_000;
            player.base_damage = 5_000;
            player.base_defense = 80;
            player.base_critical = 15;
            player.refresh_derived_vitals();
            player.hp = player.max_hp;
            player.mp = player.max_mp;
        },
    )
}

fn rebirth_open_prompt(handler: &RuntimeHandler, session: SessionContext) -> Vec<Message> {
    let root = open_npc(handler, session, 42);
    assert!(root.iter().any(|message| message.command == 32));
    let prompt = select_npc(handler, session, 42, 2);
    assert!(prompt.iter().any(|message| message.command == 32));
    prompt
}

#[test]
fn rebirth_king_menu_keeps_existing_power_limit_options_and_displays_permanent_bonus() {
    let (handler, session, running, worker) = rebirth_runtime(88_001, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.rebirth_count = 4;
    }
    let opened = open_npc(&handler, session, 42);
    let menu = opened.iter().find(|message| message.command == 32).unwrap();
    let (npc, title, options) = decode_npc_menu(menu);
    assert_eq!(npc, 42);
    assert!(title.contains("Chuyển sinh: 4/10"));
    assert!(title.contains("+20% HP, KI, SĐ"));
    assert!(title.contains("Giới hạn sức mạnh hiện tại:"));
    assert!(title.contains("Bản thân: 17.999.999.999 SM"));
    assert!(title.contains("Đệ tử: Chưa có đệ tử"));
    assert_eq!(
        options,
        [
            "Bản thân\n500tr vàng",
            "Đệ tử\n500tr vàng",
            "Chuyển\nsinh",
            "Từ chối"
        ]
    );
}

#[test]
fn power_limit_king_menu_shows_separate_caps_and_refreshes_without_changing_the_player() {
    let (handler, session, running, worker) = rebirth_runtime(88_021, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for (player_limit, pet_limit, expected_player, expected_pet) in [
        (0, 5, "17.999.999.999 SM", "50.010.000.000 SM"),
        (5, 0, "50.010.000.000 SM", "17.999.999.999 SM"),
        (13, 13, "180.010.000.000 SM", "180.010.000.000 SM"),
        (-1, 127, "Chưa xác định", "Chưa xác định"),
    ] {
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            active.limit_power = player_limit;
            let mut pet = basic_pet_snapshot(0);
            pet.limit_power = pet_limit;
            active.pet = Some(pet);
        }
        let before = handler.active_player(session.id).unwrap();
        let opened = open_npc(&handler, session, 42);
        let menu = opened.iter().find(|message| message.command == 32).unwrap();
        let (_, title, options) = decode_npc_menu(menu);
        assert!(title.contains(&format!("Bản thân: {expected_player}")), "{title}");
        assert!(title.contains(&format!("Đệ tử: {expected_pet}")), "{title}");
        assert_eq!(options.len(), 4);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn power_limit_menu_formats_full_i64_caps_and_handles_missing_catalog_data() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut catalog = GameCatalog::from_nosql_dir(&data).unwrap();
    catalog.power_limits[0].power = i64::MAX;
    assert_eq!(
        rebirth::power_limit_text(&catalog, 0),
        "9.223.372.036.854.775.807 SM"
    );
    assert_eq!(rebirth::power_limit_text(&catalog, -1), "Chưa xác định");
    assert_eq!(rebirth::power_limit_text(&catalog, 127), "Chưa xác định");
    catalog.power_limits.clear();
    assert_eq!(rebirth::power_limit_text(&catalog, 0), "Chưa xác định");
}

#[test]
fn rebirth_confirmation_warns_before_reset_and_cancel_preserves_everything() {
    let (handler, session, running, worker) = rebirth_runtime(88_002, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let prompt = rebirth_open_prompt(&handler, session);
    let menu = prompt.iter().find(|message| message.command == 32).unwrap();
    let (_, title, options) = decode_npc_menu(menu);
    assert!(title.contains("Sức mạnh sẽ về 0"));
    assert!(title.contains("Giữ nguyên toàn bộ tiềm năng"));
    assert!(title.contains("+0% -> +5%"));
    assert_eq!(options, ["Đồng ý\nChuyển sinh", "Hủy"]);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    select_npc(&handler, session, 42, 1);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    select_npc(&handler, session, 42, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn rebirth_success_resets_stats_updates_client_power_and_cannot_be_replayed() {
    let (handler, session, running, worker) = rebirth_runtime(88_003, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    rebirth_open_prompt(&handler, session);
    let messages = select_npc(&handler, session, 42, 0);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.rebirth_count, 1);
    assert_eq!(after.rebirth_bonus_percent(), 5);
    assert_eq!(after.power, 0);
    assert_eq!(after.potential, before.potential);
    assert_eq!(
        (after.base_hp, after.base_mp, after.base_damage),
        (200, 100, 10)
    );
    assert_eq!((after.base_defense, after.base_critical), (0, 0));
    assert_eq!((after.hp, after.mp), (after.max_hp, after.max_mp));
    assert_eq!(after.equipment, before.equipment);
    assert_eq!(after.skills, before.skills);
    assert!(messages.iter().any(|message| message.command == -42));
    let data = messages
        .iter()
        .find(|message| message.command == -30)
        .unwrap();
    let mut reader = data.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i32().unwrap(), after.id.0 as i32);
    reader.read_u8().unwrap();
    reader.read_i8().unwrap();
    reader.read_i16().unwrap();
    assert_eq!(reader.read_utf().unwrap(), after.name);
    reader.read_u8().unwrap();
    reader.read_u8().unwrap();
    assert_eq!(reader.read_i64().unwrap(), 0);
    select_npc(&handler, session, 42, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
}

#[test]
fn rebirth_insufficient_power_and_maximum_count_never_open_confirmation() {
    for (account_id, power, count) in [
        (88_004, nro_domain::REBIRTH_REQUIRED_POWER - 1, 0),
        (88_005, nro_domain::REBIRTH_REQUIRED_POWER, 10),
    ] {
        let (handler, session, running, worker) = rebirth_runtime(account_id, None);
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            active.power = power;
            active.rebirth_count = count;
        }
        let before = handler.active_player(session.id).unwrap();
        open_npc(&handler, session, 42);
        let rejected = select_npc(&handler, session, 42, 2);
        assert!(!rejected.iter().any(|message| message.command == 32));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn rebirth_confirmation_rechecks_current_power_and_count() {
    for (account_id, stale_count) in [(88_006, false), (88_007, true)] {
        let (handler, session, running, worker) = rebirth_runtime(account_id, None);
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        rebirth_open_prompt(&handler, session);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            if stale_count {
                active.rebirth_count = 1;
            } else {
                active.power = nro_domain::REBIRTH_REQUIRED_POWER - 1;
            }
        }
        let before = handler.active_player(session.id).unwrap();
        select_npc(&handler, session, 42, 0);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn rebirth_requires_a_real_menu_and_rejects_confirmation_after_map_change() {
    let (handler, session, running, worker) = rebirth_runtime(88_008, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    select_npc(&handler, session, 42, 2);
    select_npc(&handler, session, 42, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    rebirth_open_prompt(&handler, session);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.map_id = MapId(0);
    }
    let before = handler.active_player(session.id).unwrap();
    select_npc(&handler, session, 42, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn rebirth_confirmation_rechecks_alive_status_before_resetting_power() {
    let (handler, session, running, worker) = rebirth_runtime(88_012, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    rebirth_open_prompt(&handler, session);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.hp = 0;
    }
    let before = handler.active_player(session.id).unwrap();
    let messages = select_npc(&handler, session, 42, 0);
    assert!(!messages.iter().any(|message| message.command == -30));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn rebirth_is_saved_immediately_before_success_is_returned() {
    let memory = Arc::new(nro_persistence::MemoryGameRepository::new());
    let repository = Arc::new(GameRepository::Memory(Arc::clone(&memory)));
    let (handler, session, running, worker) =
        rebirth_runtime(88_009, Some(Arc::clone(&repository)));
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let stored = repository
        .load_by_account(AccountId(88_009))
        .unwrap()
        .unwrap();
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.version = stored.version;
    }
    rebirth_open_prompt(&handler, session);
    let messages = select_npc(&handler, session, 42, 0);
    assert!(messages.iter().any(|message| message.command == -30));
    let active = handler.active_player(session.id).unwrap();
    let stored = repository
        .load_by_account(active.account_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.rebirth_count, 1);
    assert_eq!(stored.power, 0);
    assert_eq!(stored.potential, active.potential);
    assert_eq!(stored.version, active.version);
    assert_eq!(stored.derived_stats(), active.derived_stats());
}

#[test]
fn rebirth_save_failure_keeps_power_potential_and_world_vitals_unchanged() {
    let memory = Arc::new(nro_persistence::MemoryGameRepository::new());
    let repository = Arc::new(GameRepository::Memory(memory));
    let (handler, session, running, worker) =
        rebirth_runtime(88_010, Some(Arc::clone(&repository)));
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let stored_before = repository
        .load_by_account(before.account_id)
        .unwrap()
        .unwrap();
    assert_ne!(stored_before.version, before.version);
    rebirth_open_prompt(&handler, session);
    let messages = select_npc(&handler, session, 42, 0);
    assert!(!messages.iter().any(|message| message.command == -30));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(
        repository
            .load_by_account(before.account_id)
            .unwrap()
            .unwrap(),
        stored_before
    );
    let killed = handler
        .world
        .execute(WorldCommand::ForcePlayerDeath {
            player_id: before.id,
        })
        .unwrap();
    assert!(killed.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PlayerDamaged { target_id, damage, .. } if target_id == before.id && damage == before.hp
    )));
}

#[test]
fn rebirth_world_failure_does_not_reset_character_or_persist_a_bonus() {
    let (handler, session, running, worker) = rebirth_runtime(88_011, None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    rebirth_open_prompt(&handler, session);
    let before = handler.active_player(session.id).unwrap();
    handler
        .world
        .execute(WorldCommand::LeaveSession {
            player_id: before.id,
            session_id: session.id,
        })
        .unwrap();
    let messages = select_npc(&handler, session, 42, 0);
    assert!(!messages.iter().any(|message| message.command == -30));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}
