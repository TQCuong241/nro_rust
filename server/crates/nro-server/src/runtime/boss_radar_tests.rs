fn boss_radar_fixture_item() -> ItemStack {
    ItemStack {
        slot: 0,
        template_id: ItemTemplateId(super::super::boss_radar::BOSS_RADAR_TEMPLATE_ID),
        quantity: 1,
        options: vec![ItemOption {
            option_id: 30,
            param: 0,
        }],
        created_at_ms: 100,
    }
}

#[test]
fn boss_radar_snapshot_opens_from_the_item_and_refreshes_live_locations() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_531), "radarui", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.client_profiles.lock().unwrap().insert(
        session.id,
        ClientProfile {
            client_type: 4,
            zoom_level: 2,
            is_gprs: false,
            width: 1024,
            height: 600,
            is_qwerty: true,
            is_touch: false,
            platform: "desktop|2.3.7|bossradar".to_owned(),
        },
    );
    spawn_boss_radar_fixture(&handler, -93_520, -1, "Broly", MapId(13), ZoneId(3));
    spawn_boss_radar_fixture(&handler, -93_521, -1, "Super Broly", MapId(13), ZoneId(3));
    spawn_boss_radar_fixture(&handler, -93_522, -93_522, "$", MapId(13), ZoneId(4));
    spawn_boss_radar_fixture(
        &handler,
        -93_523,
        -10108,
        "Death Beam",
        MapId(13),
        ZoneId(4),
    );

    let command = nro_protocol::Command::BOSS_RADAR.0;
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    assert_eq!(opened[0].command, command);
    let mut reader = opened[0].reader();
    assert!(reader.read_bool().unwrap());
    assert_eq!(reader.read_u16().unwrap(), 1);
    assert_eq!(reader.read_utf().unwrap(), "Broly");
    assert_eq!(
        reader.read_utf().unwrap(),
        handler.catalog().maps[&MapId(13)].name
    );
    assert_eq!(reader.read_i16().unwrap(), 3);
    assert_eq!(reader.read_utf().unwrap(), "Super Broly");
    assert_eq!(reader.remaining(), 0);

    handler
        .client_profiles
        .lock()
        .unwrap()
        .get_mut(&session.id)
        .unwrap()
        .platform
        .push_str("|bosstimers");
    let extended = handler.handle_boss_radar_snapshot(
        session,
        &handler.active_player(session.id).unwrap(),
        true,
    );
    let mut reader = extended[0].reader();
    assert!(reader.read_bool().unwrap());
    assert_eq!(reader.read_u16().unwrap(), 1);
    assert_eq!(reader.read_utf().unwrap(), "Broly");
    reader.read_utf().unwrap();
    reader.read_i16().unwrap();
    reader.read_utf().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 2);
    assert_eq!(reader.read_u16().unwrap(), 0);
    assert_eq!(reader.remaining(), 0);
    // Expire a real instance in the test worker. Two live forms remain in zone 3.
    let id = -93_524;
    let mut definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&handler.catalog(), -2, id).unwrap();
    definition.canonical_id = Some(-1);
    for phase in &mut definition.phases {
        phase.name = "Broly".to_owned();
        phase.head = 291;
        phase.map_id = MapId(13);
        phase.candidate_map_ids = vec![MapId(13)];
        phase.lifetime_ms = Some(1);
        phase.respawn_delay_ms = 65_000;
    }
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: id,
            map_id: MapId(13),
            preferred_zone: Some(ZoneId(7)),
            position: None,
        })
        .unwrap();
    handler.register_world_boss_instances(HashMap::from([(id, -1)]));
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        let snapshot = handler.handle(session, Message::new(command, Vec::new()));
        let mut packet = snapshot[0].reader();
        assert!(!packet.read_bool().unwrap());
        let live = packet.read_u16().unwrap();
        for _ in 0..live {
            packet.read_utf().unwrap();
            packet.read_utf().unwrap();
            packet.read_i16().unwrap();
            packet.read_utf().unwrap();
        }
        assert_eq!(packet.read_u8().unwrap(), 2);
        let count = packet.read_u16().unwrap();
        if count != 0 {
            assert_eq!((live, count), (1, 1));
            assert_eq!(packet.read_utf().unwrap(), "Broly");
            assert_eq!(
                packet.read_utf().unwrap(),
                handler.catalog().maps[&MapId(13)].name
            );
            assert_eq!(packet.read_i16().unwrap(), 7);
            assert_eq!(packet.read_utf().unwrap(), "");
            assert!((1..=65).contains(&packet.read_i32().unwrap()));
            assert_eq!(packet.remaining(), 0);
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "test boss did not expire"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    handler
        .client_profiles
        .lock()
        .unwrap()
        .get_mut(&session.id)
        .unwrap()
        .platform
        .push_str("|bossicons");
    let extended = handler.handle(session, Message::new(command, Vec::new()));
    let mut packet = extended[0].reader();
    assert!(!packet.read_bool().unwrap());
    for waiting in [false, true] {
        if waiting {
            assert_eq!(packet.read_u8().unwrap(), 2);
        }
        assert_eq!(packet.read_u16().unwrap(), 1);
        assert_eq!(packet.read_utf().unwrap(), "Broly");
        packet.read_utf().unwrap();
        packet.read_i16().unwrap();
        packet.read_utf().unwrap();
        if waiting {
            packet.read_i32().unwrap();
        }
    }
    assert_eq!(packet.read_u8().unwrap(), 3);
    assert_eq!(packet.read_i16().unwrap(), 2893);
    assert_eq!(packet.read_i16().unwrap(), 2893);
    assert_eq!(packet.remaining(), 0);
    // The legacy packet must not contain the scheduled respawn.
    handler
        .client_profiles
        .lock()
        .unwrap()
        .get_mut(&session.id)
        .unwrap()
        .platform = "desktop|2.3.7|bossradar".to_owned();

    for boss_id in [-93_520, -93_521] {
        handler
            .world
            .execute(WorldCommand::DespawnBoss { boss_id })
            .unwrap();
    }
    let refreshed = handler.handle(session, Message::new(command, Vec::new()));
    assert_eq!(refreshed[0], Message::new(command, vec![0, 0, 0]));
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory,
        vec![boss_radar_fixture_item()]
    );
    handler.with_active_player_mut(session.id, |player| player.inventory.clear());
    let rejected = handler.handle(session, Message::new(command, Vec::new()));
    assert_eq!(rejected.len(), 1);
    assert_ne!(rejected[0].command, command);
}

fn spawn_boss_radar_fixture(
    handler: &RuntimeHandler,
    runtime_id: i32,
    canonical_id: i32,
    name: &str,
    map_id: MapId,
    zone_id: ZoneId,
) {
    let mut definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&handler.catalog(), -2, runtime_id)
            .unwrap();
    definition.canonical_id = Some(canonical_id);
    for phase in &mut definition.phases {
        phase.name = name.to_owned();
        if name == "Broly" {
            phase.head = 291;
        }
        phase.map_id = map_id;
        phase.candidate_map_ids = vec![map_id];
        phase.attack = 0;
        phase.skill_id = -1;
        phase.skills.clear();
        phase.start_chat.clear();
        phase.middle_chat.clear();
        phase.lifetime_ms = None;
    }
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: runtime_id,
            map_id,
            preferred_zone: Some(zone_id),
            position: None,
        })
        .unwrap();
    handler.register_world_boss_instances(HashMap::from([(runtime_id, canonical_id)]));
}

fn select_boss_radar_button(
    handler: &RuntimeHandler,
    session: SessionContext,
    menu: &Message,
    label: &str,
) -> Vec<Message> {
    let (_, _, buttons) = decode_npc_menu(menu);
    let selection = buttons.iter().position(|button| button == label).unwrap();
    select_npc(
        handler,
        session,
        SOCIAL_MENU_NPC_ID,
        i8::try_from(selection).unwrap(),
    )
}

#[test]
fn boss_radar_keeps_item_and_only_shows_locations_after_selecting_a_name() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_501), "bossradar", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let original = handler.active_player(session.id).unwrap();
    let empty = handler.handle_bag_item_use(session, 0, None, false);
    let (_, title, buttons) = decode_npc_menu(&empty[0]);
    assert!(title.contains("Hiện không có boss nào còn sống"));
    assert_eq!(buttons, ["Trang trước", "Trang sau", "Làm mới", "Đóng"]);
    for index in 0..7 {
        let boss_id = -93_501 - index;
        spawn_boss_radar_fixture(
            &handler,
            boss_id,
            boss_id,
            &format!("RadarBoss{index}"),
            MapId(13),
            ZoneId(3),
        );
    }

    let opened = handler.handle_bag_item_use(session, 0, None, false);
    assert_eq!(opened.len(), 1);
    let (_, first_page, first_buttons) = decode_npc_menu(&opened[0]);
    let map_name = handler.catalog().maps[&MapId(13)].name.clone();
    assert!(first_page.contains("Đang sống: 7 boss | 7 nhóm"));
    assert!(first_page.contains("Trang 1/2"));
    assert!(!first_page.contains("Khu 3"));
    assert!(!first_page.contains(&map_name));
    assert_eq!(
        &first_buttons[..5],
        [
            "RadarBoss0",
            "RadarBoss1",
            "RadarBoss2",
            "RadarBoss3",
            "RadarBoss4"
        ]
    );
    let details = select_boss_radar_button(&handler, session, &opened[0], "RadarBoss0");
    let (_, detail_title, detail_buttons) = decode_npc_menu(&details[0]);
    assert!(detail_title.contains("RadarBoss0"));
    assert!(detail_title.contains(&map_name));
    assert!(detail_title.contains("Khu 3"));
    assert!(!detail_title.contains("RadarBoss1"));
    assert_eq!(
        detail_buttons,
        ["Trang trước", "Trang sau", "Làm mới", "Quay lại", "Đóng"]
    );
    let back = select_boss_radar_button(&handler, session, &details[0], "Quay lại");
    assert_eq!(decode_npc_menu(&back[0]).2, first_buttons);
    let next = select_boss_radar_button(&handler, session, &back[0], "Trang sau");
    let (_, second_page, second_buttons) = decode_npc_menu(&next[0]);
    assert!(second_page.contains("Trang 2/2"));
    assert_eq!(&second_buttons[..2], ["RadarBoss5", "RadarBoss6"]);
    let refreshed = select_boss_radar_button(&handler, session, &next[0], "Làm mới");
    assert_eq!(decode_npc_menu(&refreshed[0]).1, second_page);
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: -93_501 })
        .unwrap();
    let updated = select_boss_radar_button(&handler, session, &refreshed[0], "Làm mới");
    let (_, updated_page, updated_buttons) = decode_npc_menu(&updated[0]);
    assert!(updated_page.contains("Đang sống: 6 boss"));
    assert!(!updated_buttons.iter().any(|button| button == "RadarBoss0"));
    assert!(select_boss_radar_button(&handler, session, &updated[0], "Đóng").is_empty());
    let current = handler.active_player(session.id).unwrap();
    assert_eq!(current.inventory, original.inventory);
    assert_eq!(current.map_id, original.map_id);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pending_capsule_maps
            .get(&session.id)
            .is_none()
    );
}

#[test]
fn boss_radar_groups_instances_and_the_full_assassin_squad() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_503), "radargroups", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    spawn_boss_radar_fixture(&handler, -1, -1, "Broly", MapId(13), ZoneId(3));
    spawn_boss_radar_fixture(&handler, -100_001, -1, "Super Broly", MapId(79), ZoneId(4));
    spawn_boss_radar_fixture(&handler, -22, -22, "Rambo", MapId(13), ZoneId(5));
    for (boss_id, name) in [
        (-27, "Tiểu đội trưởng"),
        (-26, "Số 1"),
        (-25, "Số 2"),
        (-24, "Số 3"),
        (-23, "Số 4"),
    ] {
        spawn_boss_radar_fixture(&handler, boss_id, boss_id, name, MapId(79), ZoneId(2));
    }
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    let (_, title, buttons) = decode_npc_menu(&opened[0]);
    assert!(title.contains("Đang sống: 8 boss | 3 nhóm"));
    assert_eq!(&buttons[..3], ["Tiểu đội sát thủ", "Broly", "Rambo"]);
    assert_eq!(
        buttons
            .iter()
            .filter(|button| button.as_str() == "Broly")
            .count(),
        1
    );
    assert!(
        !buttons
            .iter()
            .any(|button| button == "Tiểu đội trưởng" || button.starts_with("Số "))
    );
    assert!(!title.contains("Khu "));
    let broly = select_boss_radar_button(&handler, session, &opened[0], "Broly");
    let (_, broly_title, _) = decode_npc_menu(&broly[0]);
    assert!(broly_title.contains("Đang sống: 2 boss | 2 khu vực"));
    assert!(broly_title.contains("Khu 3"));
    assert!(broly_title.contains("Khu 4"));
    assert!(broly_title.contains("Super Broly"));
    assert!(!broly_title.contains("Rambo"));
    assert!(!broly_title.contains("Số 1"));
    let back = select_boss_radar_button(&handler, session, &broly[0], "Quay lại");
    let squad = select_boss_radar_button(&handler, session, &back[0], "Tiểu đội sát thủ");
    let (_, squad_title, _) = decode_npc_menu(&squad[0]);
    assert!(squad_title.contains("Đang sống: 5 boss | 1 khu vực"));
    assert_eq!(squad_title.matches(" - Khu 2").count(), 1);
    for name in ["Tiểu đội trưởng", "Số 1", "Số 2", "Số 3", "Số 4"] {
        assert!(squad_title.contains(name));
    }
    assert!(!squad_title.contains("Broly"));
}

#[test]
fn boss_radar_prioritizes_requested_families_and_groups_their_variants() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_520), "radarpriority", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for (boss_id, name) in [
        (-93_520, "Alpha"),
        (-93_521, "Zulu"),
        (-203, "Black Goku"),
        (-183, "Super Black Goku"),
        (-315, "Tiểu đội trưởng"),
        (-314, "Số 1"),
        (-28, "Fide đại ca 1"),
        (-126, "Fide đại ca 3"),
        (-502, "Fide Vàng"),
        (-609, "$"),
        (-1, "Broly"),
        (-2, "Super Broly"),
        (-500, "Super Broly mới"),
    ] {
        spawn_boss_radar_fixture(&handler, boss_id, boss_id, name, MapId(13), ZoneId(3));
    }
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    let (_, title, buttons) = decode_npc_menu(&opened[0]);
    assert!(title.contains("Đang sống: 12 boss | 6 nhóm"));
    assert_eq!(
        &buttons[..5],
        ["Black Goku", "Tiểu đội sát thủ", "Fide", "Broly", "Alpha"]
    );
    for (label, count, members) in [
        ("Black Goku", 2, vec!["Black Goku", "Super Black Goku"]),
        (
            "Fide",
            3,
            vec!["Fide đại ca 1", "Fide đại ca 3", "Fide Vàng"],
        ),
        ("Broly", 3, vec!["Broly", "Super Broly", "Super Broly mới"]),
    ] {
        let current = handler.handle_bag_item_use(session, 0, None, false);
        let details = select_boss_radar_button(&handler, session, &current[0], label);
        let (_, detail_title, _) = decode_npc_menu(&details[0]);
        assert!(detail_title.contains(&format!("Đang sống: {count} boss | 1 khu vực")));
        for member in members {
            assert!(detail_title.contains(member), "{label}: {member}");
        }
        assert!(!detail_title.contains("Alpha"));
        assert!(!detail_title.contains('$'));
    }
    let current = handler.handle_bag_item_use(session, 0, None, false);
    let next = select_boss_radar_button(&handler, session, &current[0], "Trang sau");
    let (_, next_title, next_buttons) = decode_npc_menu(&next[0]);
    assert!(next_title.contains("Trang 2/2"));
    assert_eq!(&next_buttons[..1], ["Zulu"]);
}

#[test]
fn boss_radar_groups_cell_children_without_unrelated_legacy_id_links() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_521), "radarcell", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    spawn_boss_radar_fixture(&handler, -101, -101, "Siêu Bọ Hung", MapId(103), ZoneId(3));
    for index in 1..=7 {
        let boss_id = -101 - index;
        spawn_boss_radar_fixture(
            &handler,
            boss_id,
            boss_id,
            &format!("Xên con {index}"),
            MapId(103),
            ZoneId(3),
        );
    }
    for (boss_id, name) in [
        (-10104, "Bojack"),
        (-10106, "Fide Vàng"),
        (-100, "Xên bọ hung"),
    ] {
        spawn_boss_radar_fixture(&handler, boss_id, boss_id, name, MapId(13), ZoneId(3));
    }
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    let (_, title, buttons) = decode_npc_menu(&opened[0]);
    assert!(title.contains("Đang sống: 11 boss | 4 nhóm"));
    assert!(buttons.iter().any(|button| button == "Xên Hoàn Thiện"));
    assert!(!buttons.iter().any(|button| button.starts_with("Xên con")));
    let details = select_boss_radar_button(&handler, session, &opened[0], "Xên Hoàn Thiện");
    let (_, detail_title, _) = decode_npc_menu(&details[0]);
    assert!(detail_title.contains("Đang sống: 8 boss | 1 khu vực"));
    assert!(detail_title.contains("Siêu Bọ Hung"));
    assert!(!detail_title.contains("Bojack"));
    assert!(!detail_title.contains("Fide"));
    for index in 1..=7 {
        assert!(detail_title.contains(&format!("Xên con {index}")));
    }
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: -101 })
        .unwrap();
    let refreshed = select_boss_radar_button(&handler, session, &details[0], "Làm mới");
    let (_, refreshed_title, _) = decode_npc_menu(&refreshed[0]);
    assert!(refreshed_title.contains("Máy dò boss - Xên Hoàn Thiện"));
    assert!(refreshed_title.contains("Đang sống: 7 boss | 1 khu vực"));
    assert!(!refreshed_title.contains("Siêu Bọ Hung"));
    for index in 1..=7 {
        handler
            .world
            .execute(WorldCommand::DespawnBoss {
                boss_id: -101 - index,
            })
            .unwrap();
    }
    let empty = select_boss_radar_button(&handler, session, &refreshed[0], "Làm mới");
    assert!(
        decode_npc_menu(&empty[0])
            .1
            .contains("Boss đã chọn hiện không còn sống")
    );
    let back = select_boss_radar_button(&handler, session, &empty[0], "Quay lại");
    assert!(
        !decode_npc_menu(&back[0])
            .2
            .iter()
            .any(|button| button == "Xên Hoàn Thiện")
    );
}

#[test]
fn boss_radar_groups_other_companions_by_their_own_spawn_leader() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_522), "radarcompanions", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for (boss_id, name) in [
        (-37, "King Kong"),
        (-35, "Pic"),
        (-36, "Poc"),
        (-31, "Dr.Kôrê"),
        (-30, "Android 19"),
        (-149, "PiLap"),
        (-150, "Mai"),
        (-151, "Su"),
        (-136, "Siêu Bọ Hung"),
        (-137, "Xên con 1"),
    ] {
        spawn_boss_radar_fixture(&handler, boss_id, boss_id, name, MapId(13), ZoneId(3));
    }
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    let (_, title, buttons) = decode_npc_menu(&opened[0]);
    assert!(title.contains("Đang sống: 10 boss | 4 nhóm"));
    for (label, count, members) in [
        ("King Kong", 3, vec!["King Kong", "Pic", "Poc"]),
        ("Dr.Kôrê", 2, vec!["Dr.Kôrê", "Android 19"]),
        ("PiLap", 3, vec!["PiLap", "Mai", "Su"]),
        ("Xên Hoàn Thiện", 2, vec!["Siêu Bọ Hung", "Xên con 1"]),
    ] {
        assert!(buttons.iter().any(|button| button == label));
        let current = handler.handle_bag_item_use(session, 0, None, false);
        let details = select_boss_radar_button(&handler, session, &current[0], label);
        let (_, detail_title, _) = decode_npc_menu(&details[0]);
        assert!(detail_title.contains(&format!("Đang sống: {count} boss | 1 khu vực")));
        for member in members {
            assert!(detail_title.contains(member), "{label}: {member}");
        }
    }
}

#[test]
fn boss_radar_location_pages_refresh_live_bosses_and_clamp_after_deaths() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_504), "radarpages", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for index in 0..7_i16 {
        let runtime_id = -1 - i32::from(index) * 100_000;
        spawn_boss_radar_fixture(&handler, runtime_id, -1, "Broly", MapId(13), ZoneId(index));
    }
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    let details = select_boss_radar_button(&handler, session, &opened[0], "Broly");
    let (_, first_title, _) = decode_npc_menu(&details[0]);
    assert!(first_title.contains("Đang sống: 7 boss | 7 khu vực"));
    assert!(first_title.contains("Trang 1/2"));
    assert!(first_title.contains(" - Khu 0"));
    assert!(!first_title.contains(" - Khu 5"));
    let next = select_boss_radar_button(&handler, session, &details[0], "Trang sau");
    let (_, second_title, _) = decode_npc_menu(&next[0]);
    assert!(second_title.contains("Trang 2/2"));
    assert!(second_title.contains(" - Khu 5"));
    assert!(second_title.contains(" - Khu 6"));
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: -600_001 })
        .unwrap();
    let refreshed = select_boss_radar_button(&handler, session, &next[0], "Làm mới");
    let (_, refreshed_title, _) = decode_npc_menu(&refreshed[0]);
    assert!(refreshed_title.contains("Đang sống: 6 boss | 6 khu vực"));
    assert!(refreshed_title.contains("Trang 2/2"));
    assert!(!refreshed_title.contains(" - Khu 6"));
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: -500_001 })
        .unwrap();
    let clamped = select_boss_radar_button(&handler, session, &refreshed[0], "Làm mới");
    let (_, clamped_title, _) = decode_npc_menu(&clamped[0]);
    assert!(clamped_title.contains("Đang sống: 5 boss | 5 khu vực"));
    assert!(clamped_title.contains("Trang 1/1"));
    assert!(!clamped_title.contains(" - Khu 5"));
    assert!(select_boss_radar_button(&handler, session, &clamped[0], "Đóng").is_empty());
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory,
        vec![boss_radar_fixture_item()]
    );
}

#[test]
fn boss_radar_selection_keeps_the_original_boss_when_the_roster_changes() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_505), "radarstale", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    spawn_boss_radar_fixture(&handler, -93_510, -93_510, "Alpha", MapId(13), ZoneId(3));
    spawn_boss_radar_fixture(&handler, -93_511, -93_511, "Zulu", MapId(13), ZoneId(4));
    let opened = handler.handle_bag_item_use(session, 0, None, false);
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: -93_510 })
        .unwrap();
    let stale = select_boss_radar_button(&handler, session, &opened[0], "Alpha");
    let (_, stale_title, _) = decode_npc_menu(&stale[0]);
    assert!(stale_title.contains("Boss đã chọn hiện không còn sống"));
    assert!(!stale_title.contains("Zulu"));
    assert!(!stale_title.contains("Khu 4"));
    let back = select_boss_radar_button(&handler, session, &stale[0], "Quay lại");
    let (_, _, buttons) = decode_npc_menu(&back[0]);
    assert_eq!(&buttons[..1], ["Zulu"]);
    let current = select_boss_radar_button(&handler, session, &back[0], "Zulu");
    let (_, current_title, _) = decode_npc_menu(&current[0]);
    assert!(current_title.contains("Zulu"));
    assert!(current_title.contains("Khu 4"));
}

#[test]
fn boss_radar_rechecks_item_ownership_on_both_menu_levels() {
    for open_details in [false, true] {
        let account_id = AccountId(93_506 + i64::from(open_details));
        let (handler, session, running, worker) =
            active_test_runtime(account_id, "radarowner", |player| {
                player.inventory = vec![boss_radar_fixture_item()];
            });
        let _runtime = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        spawn_boss_radar_fixture(&handler, -22, -22, "Rambo", MapId(13), ZoneId(3));
        let mut opened = handler.handle_bag_item_use(session, 0, None, false);
        if open_details {
            opened = select_boss_radar_button(&handler, session, &opened[0], "Rambo");
        }
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                panic!("test player must remain active");
            };
            player.inventory.clear();
        }
        let result = select_boss_radar_button(
            &handler,
            session,
            &opened[0],
            if open_details { "Làm mới" } else { "Rambo" },
        );
        assert_eq!(result[0].command, -25);
        assert!(
            result[0]
                .reader()
                .read_utf()
                .unwrap()
                .contains("Bạn cần có Máy dò boss")
        );
    }
}

#[test]
fn boss_radar_rejects_stale_menu_without_owned_item() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_502), "noradar", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let result = handler.handle_boss_radar_use(session, &player, usize::MAX);
    assert_eq!(result[0].command, -25);
    assert!(
        result[0]
            .reader()
            .read_utf()
            .unwrap()
            .contains("Bạn cần có Máy dò boss")
    );
}

#[test]
fn boss_radar_invalid_button_does_not_consume_the_item() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(93_508), "radarinvalid", |player| {
            player.inventory = vec![boss_radar_fixture_item()];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.handle_bag_item_use(session, 0, None, false);
    let result = select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 127);
    assert_eq!(result[0].command, -25);
    assert!(
        result[0]
            .reader()
            .read_utf()
            .unwrap()
            .contains("không hợp lệ")
    );
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory,
        vec![boss_radar_fixture_item()]
    );
}
