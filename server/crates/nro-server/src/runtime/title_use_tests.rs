#[test]
fn runtime_title_use_matches_executed_java_callers_on_encrypted_owner_and_peer_packets() {
    let reference = include_str!("../../testdata/title_use_java.tsv");
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for map in [0, 21] {
        let account = AccountId(3_200 + i64::from(map));
        let (handler, session, running, worker) = active_test_runtime(account, "titlecmp", |player| {
            player.map_id = MapId(map);
            player.pet = None;
        });
        let original = handler.active_player(session.id).unwrap();
        assert_eq!(original.id, PlayerId(1));
        assert_eq!(handler.catalog().items.values().filter(|template| matches!(template.item_type, 98 | 99)).count(), 25);
        let mut peer = original.clone();
        peer.id = PlayerId(2);
        peer.account_id = AccountId(account.0 + 10_000);
        peer.name = "titlepeer".to_owned();
        let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
        assert!(handler.activate_player(peer_session, peer));
        let original_peer = handler.active_player(peer_session.id).unwrap();
        let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
        for row in reference.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 28);
            if fields[3].parse::<i16>().unwrap() != map {
                continue;
            }
            let version = fields[0].parse::<u16>().unwrap();
            set_boss_hunt_gateway_client_version(&handler, session, version);
            if fields[9] == "0" {
                let stats = fields[13].split(':').map(|value| value.parse::<i64>().unwrap()).collect::<Vec<_>>();
                assert_eq!(stats.len(), 14);
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
                **player = original.as_ref().clone();
                player.reset_point_calculation_state();
                player.gender = match fields[4] { "0" => Gender::Earth, "1" => Gender::Namek, "2" => Gender::Saiyan, _ => unreachable!() };
                player.head = fields[12].parse().unwrap();
                player.power = fields[6].parse().unwrap();
                player.base_hp = stats[0];
                player.base_mp = stats[1];
                player.base_damage = stats[2];
                player.max_hp = stats[3];
                player.max_mp = stats[4];
                player.hp = stats[5];
                player.mp = stats[6];
                player.base_defense = stats[9];
                player.base_critical = i32::try_from(stats[11]).unwrap();
                player.potential = stats[12];
                player.pet = None;
                player.intrinsic = nro_domain::IntrinsicState::default();
                player.item_time = nro_domain::ItemTimeState::default();
                player.black_ball_rewards = nro_domain::BlackBallRewardState::default();
                player.inventory_capacity = fields[11].parse().unwrap();
                player.inventory_slot_created_at_ms = follow_fixture_clocks(fields[16]);
                player.inventory = follow_fixture_items(fields[14], &player.inventory_slot_created_at_ms);
                player.equipment_capacity = 13;
                player.equipment_slot_created_at_ms = follow_fixture_clocks(fields[20]);
                player.equipment = follow_fixture_items(fields[18], &player.equipment_slot_created_at_ms);
                player.gold = 123;
                player.gems = 456;
                player.ruby = 789;
                player.coupon = 909;
                player.event_currency = 40;
                player.event_points.boss_hunt = 71;
                player.event_points.fireworks = 81;
                player.event_points.lucky_money = 91;
                player.validate().unwrap();
            }
            let before = handler.active_player(session.id).unwrap();
            let source_before_matches = hair_fixture_item_text(&before.inventory) == fields[14]
                && follow_fixture_clock_text(&before.inventory_slot_created_at_ms) == fields[16]
                && hair_fixture_item_text(&before.equipment) == fields[18]
                && follow_fixture_clock_text(&before.equipment_slot_created_at_ms) == fields[20];
            let messages = item_action_request(&handler, session, 0, 1, fields[10].parse().unwrap());
            let packets = ordinary_wire_packets(&handler, session, &mut clients[0], messages);
            let case = format!("title-{}-{}", fields[1], fields[9]);
            let peer_packets = hair_peer_packets(&handler, peer_session, &mut clients[1], &case, version);
            let actual = handler.active_player(session.id).unwrap();
            let mut expected = before.clone();
            expected.inventory_slot_created_at_ms = follow_fixture_clocks(fields[17]);
            expected.inventory = follow_fixture_items(fields[15], &expected.inventory_slot_created_at_ms);
            expected.equipment_slot_created_at_ms = follow_fixture_clocks(fields[21]);
            expected.equipment = follow_fixture_items(fields[19], &expected.equipment_slot_created_at_ms);
            let state_equal = point_storage_projection(&actual) == point_storage_projection(&expected);
            if !source_before_matches || !state_equal || packets != fields[24] || peer_packets != fields[25] {
                mismatch_count += 1;
                if mismatches.len() < 4 {
                    mismatches.push(format!("case={} kind={} power={} map={map} attempt={} source_before={source_before_matches} state_equal={state_equal} owner={packets} expected_owner={} peer={peer_packets} expected_peer={}", fields[1], fields[2], fields[6], fields[9], fields[24], fields[25]));
                }
            }
            checked += 1;
        }
        assert_eq!(handler.active_player(peer_session.id).unwrap(), original_peer);
        assert_no_message(&mut clients[0]);
        assert_no_message(&mut clients[1]);
        handler.outbound.write().unwrap().clear();
        drop(clients);
        drop(network);
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
    assert_eq!(checked, 14_400);
    println!("TITLE_USE_JAVA checked={checked} mismatches={mismatch_count}");
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
}

#[test]
fn runtime_title_use_safety_revalidates_selection_serialization_and_owner() {
    let (handler, session, running, worker) = active_test_runtime(AccountId(3_299), "titlectl", |player| {
        player.pet = None;
        player.inventory.retain(|item| item.slot != 5);
        player.inventory.push(ItemStack {
            slot: 5, template_id: ItemTemplateId(1288), quantity: 1,
            options: Vec::new(), created_at_ms: 100,
        });
        player.inventory_slot_created_at_ms[5] = 100;
    });
    let baseline = handler.active_player(session.id).unwrap();
    let original_catalog = handler.catalog();
    let owner = handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap();
    let mut peer = baseline.clone();
    peer.id = PlayerId(2);
    peer.account_id = AccountId(13_299);
    peer.name = "titlepeer".to_owned();
    let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
    assert!(handler.activate_player(peer_session, peer));
    let original_peer = handler.active_player(peer_session.id).unwrap();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
    let mut checked = 0;
    for mode in 0..6 {
        *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
            **player = baseline.as_ref().clone();
            match mode {
                0 => player.inventory.iter_mut().find(|item| item.slot == 5).unwrap().quantity = 2,
                1 => { player.inventory_slot_created_at_ms.pop(); }
                2 => {
                    player.inventory.retain(|item| item.slot != 6);
                    player.inventory.push(ItemStack {
                        slot: 6, template_id: ItemTemplateId(869), quantity: 1,
                        options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 106,
                    });
                    player.inventory_slot_created_at_ms[6] = 106;
                    player.validate().unwrap();
                }
                3 => {
                    player.equipment.retain(|item| item.slot != 12);
                    player.equipment.push(ItemStack {
                        slot: 12, template_id: ItemTemplateId(1733), quantity: 1,
                        options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 212,
                    });
                    player.equipment_slot_created_at_ms[12] = 212;
                    player.validate().unwrap();
                }
                4 | 5 => {}
                _ => unreachable!(),
            }
        }
        if mode >= 2 {
            let mut store = handler.catalog_store.write().unwrap();
            let catalog = Arc::make_mut(&mut store);
            match mode {
                2 | 3 => catalog.item_options.iter_mut().find(|option| option.id == 21).unwrap().name = "x".repeat(65_536),
                4 => { catalog.items.remove(&ItemTemplateId(1288)); }
                5 => catalog.items.get_mut(&ItemTemplateId(1288)).unwrap().item_type = 35,
                _ => unreachable!(),
            }
        }
        let before = handler.active_player(session.id).unwrap();
        if mode == 2 {
            assert!(encode_item_bag_update(&handler.catalog(), &before).is_err());
        } else if mode == 3 {
            assert!(encode_item_body_update(&handler.catalog(), &before).is_err());
        }
        let messages = handler.handle_title_bag_item_use(session, &owner, &baseline, BagItemSelection::Slot(5), ItemTemplateId(1288));
        if matches!(mode, 0 | 4 | 5) {
            assert!(messages.is_empty(), "admission mode {mode}");
        } else {
            assert!(!messages.is_empty(), "native invalid-state notice mode {mode}");
        }
        assert_eq!(handler.active_player(session.id).unwrap(), before, "admission mode {mode}");
        checked += 1;
    }
    *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        **player = baseline.as_ref().clone();
    }
    {
        let mut store = handler.catalog_store.write().unwrap();
        Arc::make_mut(&mut store).items.get_mut(&ItemTemplateId(1288)).unwrap().power_required = 1_200;
    }
    let mut outer_gate = baseline.as_ref().clone();
    outer_gate.power = 1_199;
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        **player = outer_gate.clone();
    }
    let messages = handler.handle_title_bag_item_use(session, &owner, &outer_gate, BagItemSelection::Slot(5), ItemTemplateId(1288));
    assert_eq!(messages, vec![nro_services::encode_ok_notice("Sức mạnh không đủ yêu cầu").unwrap()]);
    assert_eq!(handler.active_player(session.id).unwrap().as_ref(), &outer_gate);
    checked += 1;
    *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        **player = baseline.as_ref().clone();
    }
    for slot in [-2, 127] {
        let messages = item_action_request(&handler, session, 0, 1, slot);
        assert!(messages.is_empty() || messages.iter().all(|message| message.command == -25));
        assert_eq!(handler.active_player(session.id).unwrap(), baseline);
        checked += 1;
    }
    handler.world.execute(WorldCommand::LeaveSession { player_id: baseline.id, session_id: session.id }).unwrap();
    assert!(handler.handle_title_bag_item_use(session, &owner, &baseline, BagItemSelection::Slot(5), ItemTemplateId(1288)).is_empty());
    assert!(item_action_request(&handler, session, 0, 1, 5).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), baseline);
    checked += 1;
    handler.sessions.lock().unwrap().remove(session.id);
    assert!(handler.activate_player(session, baseline.clone()));
    let reactivated = handler.active_player(session.id).unwrap();
    assert_ne!(handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap(), owner);
    assert!(handler.handle_title_bag_item_use(session, &owner, &baseline, BagItemSelection::Slot(5), ItemTemplateId(1288)).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), reactivated);
    assert_eq!(handler.active_player(peer_session.id).unwrap(), original_peer);
    checked += 1;
    assert_no_message(&mut clients[0]);
    assert_no_message(&mut clients[1]);
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert_eq!(checked, 11);
    println!("TITLE_USE_SAFETY checked={checked}");
}
