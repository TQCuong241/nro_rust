fn pet_equipment_fixture_packet_text(indices: &str, dictionary: &[&str]) -> String {
    if indices.is_empty() {
        return String::new();
    }
    indices.split(',').map(|index| dictionary[index.parse::<usize>().unwrap()].to_owned()).collect::<Vec<_>>().join(";")
}

#[test]
fn runtime_pet_equipment_use_matches_original_get_item_on_all_templates_and_both_capacities() {
    let reference = include_str!("../../testdata/pet_equipment_capacity_java.tsv");
    let dictionary = include_str!("../../testdata/pet_equipment_capacity_packets_java.tsv").lines().skip(1).enumerate().map(|(index, row)| {
        let (encoded_index, packet) = row.split_once('\t').unwrap();
        assert_eq!(encoded_index.parse::<usize>().unwrap(), index);
        packet
    }).collect::<Vec<_>>();
    assert_eq!(dictionary.len(), 17_497);
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for map in [0, 21] {
        let account = AccountId(3_300 + i64::from(map));
        let (handler, session, running, worker) = active_test_runtime(account, "petcmp", |player| {
            player.map_id = MapId(map);
            player.pet = None;
        });
        let original = handler.active_player(session.id).unwrap();
        assert_eq!(original.id, PlayerId(1));
        assert_eq!(handler.catalog().items.len(), 1_764);
        let mut peer = original.clone();
        peer.id = PlayerId(2);
        peer.account_id = AccountId(account.0 + 10_000);
        peer.name = "petpeer".to_owned();
        let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
        assert!(handler.activate_player(peer_session, peer));
        let original_peer = handler.active_player(peer_session.id).unwrap();
        let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
        for row in reference.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 32);
            if fields[2].parse::<i16>().unwrap() != map {
                continue;
            }
            let version = fields[0].parse::<u16>().unwrap();
            set_boss_hunt_gateway_client_version(&handler, session, version);
            if fields[8] == "0" {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
                **player = original.as_ref().clone();
                player.reset_point_calculation_state();
                player.gender = Gender::Earth;
                player.head = handler.catalog().items[&ItemTemplateId(412)].head;
                player.power = 2_000_000;
                player.base_hp = 1_000;
                player.base_mp = 1_200;
                player.base_damage = 75;
                player.max_hp = 1_000;
                player.max_mp = 1_200;
                player.hp = 650;
                player.mp = 700;
                player.base_defense = 7;
                player.base_critical = 3;
                player.potential = 123_456_789;
                player.intrinsic = nro_domain::IntrinsicState::default();
                player.item_time = nro_domain::ItemTimeState::default();
                player.black_ball_rewards = nro_domain::BlackBallRewardState::default();
                player.inventory_capacity = fields[10].parse().unwrap();
                player.inventory_slot_created_at_ms = follow_fixture_clocks(fields[14]);
                player.inventory = follow_fixture_items(fields[12], &player.inventory_slot_created_at_ms);
                player.equipment_capacity = 13;
                player.equipment_slot_created_at_ms = (200..213).collect();
                player.equipment.clear();
                player.pet = if fields[4] == "0" { None } else {
                    let mut pet = basic_pet_snapshot(1);
                    pet.name = "Đệ tử".to_owned();
                    pet.gender = fields[3].parse().unwrap();
                    pet.power = fields[11].parse().unwrap();
                    pet.potential = 123_456_789;
                    pet.base_hp = 1_000;
                    pet.base_mp = 1_200;
                    pet.base_damage = 75;
                    pet.base_defense = 7;
                    pet.base_critical = 3;
                    pet.hp = 650;
                    pet.mp = 700;
                    pet.equipment_capacity = fields[31].parse().unwrap();
                    pet.equipment_slot_created_at_ms = follow_fixture_clocks(fields[18]);
                    pet.equipment = follow_fixture_items(fields[16], &pet.equipment_slot_created_at_ms);
                    pet.skills.push(LearnedSkill { template_id: SkillTemplateId(0), point: 1, last_used_at_ms: 0, current_level: 1 });
                    Some(pet)
                };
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
            let source_before_matches = hair_fixture_item_text(&before.inventory) == fields[12]
                && follow_fixture_clock_text(&before.inventory_slot_created_at_ms) == fields[14]
                && before.pet.as_ref().map_or_else(String::new, |pet| hair_fixture_item_text(&pet.equipment)) == fields[16]
                && before.pet.as_ref().map_or_else(String::new, |pet| follow_fixture_clock_text(&pet.equipment_slot_created_at_ms)) == fields[18];
            let input_slot = fields[9].parse::<i8>().unwrap();
            let messages = handler.handle(session, Message::new(-40, vec![6, input_slot.to_be_bytes()[0]]));
            let packets = ordinary_wire_packets(&handler, session, &mut clients[0], messages);
            let case = format!("pet-equipment-{}", fields[1]);
            let peer_packets = hair_peer_packets(&handler, peer_session, &mut clients[1], &case, version);
            let actual = handler.active_player(session.id).unwrap();
            let mut expected = before.clone();
            expected.inventory_slot_created_at_ms = follow_fixture_clocks(fields[15]);
            expected.inventory = follow_fixture_items(fields[13], &expected.inventory_slot_created_at_ms);
            if let Some(pet) = expected.pet.as_mut() {
                pet.equipment_slot_created_at_ms = follow_fixture_clocks(fields[19]);
                pet.equipment = follow_fixture_items(fields[17], &pet.equipment_slot_created_at_ms);
            }
            let expected_owner = pet_equipment_fixture_packet_text(fields[26], &dictionary);
            let expected_peer = pet_equipment_fixture_packet_text(fields[27], &dictionary);
            let state_equal = point_storage_projection(&actual) == point_storage_projection(&expected);
            if !source_before_matches || !state_equal || packets != expected_owner || peer_packets != expected_peer {
                mismatch_count += 1;
                if mismatches.len() < 4 {
                    mismatches.push(format!("case={} template={} profile={} capacity={} map={map} attempt={} source_before={source_before_matches} state_equal={state_equal} owner={packets} expected_owner={expected_owner} peer={peer_packets} expected_peer={expected_peer}", fields[1], fields[29], fields[4], fields[31], fields[8]));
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
    assert_eq!(checked, 190_080);
    println!("PET_EQUIPMENT_USE_JAVA checked={checked} mismatches={mismatch_count}");
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
}

#[test]
fn runtime_pet_equipment_use_safety_revalidates_snapshot_serialization_and_owner() {
    let (handler, session, running, worker) = active_test_runtime(AccountId(3_399), "petsafe", |player| {
        player.pet = Some(basic_pet_snapshot(1));
        let pet = player.pet.as_mut().unwrap();
        pet.power = 1_500_000;
        pet.equipment_capacity = 13;
        pet.equipment_slot_created_at_ms.resize(13, 123);
        player.inventory.retain(|item| item.slot != 5);
        player.inventory.push(ItemStack { slot: 5, template_id: ItemTemplateId(1288), quantity: 1, options: Vec::new(), created_at_ms: 100 });
        player.inventory_slot_created_at_ms[5] = 100;
    });
    let baseline = handler.active_player(session.id).unwrap();
    let owner = handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap();
    let original_catalog = handler.catalog();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id]);
    let mut checked = 0;
    for mode in 0..9 {
        *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
            **player = baseline.as_ref().clone();
            match mode {
                0 => player.inventory.iter_mut().find(|item| item.slot == 5).unwrap().quantity = 2,
                1 => player.pet.as_mut().unwrap().power += 1,
                2 => { player.pet = None; }
                3 => player.gold += 1,
                4 => { player.inventory_slot_created_at_ms.pop(); }
                5 => {
                    player.inventory.retain(|item| item.slot != 6);
                    player.inventory.push(ItemStack { slot: 6, template_id: ItemTemplateId(869), quantity: 1, options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 106 });
                    player.inventory_slot_created_at_ms[6] = 106;
                }
                6 => {
                    let pet = player.pet.as_mut().unwrap();
                    pet.equipment.push(ItemStack { slot: 0, template_id: ItemTemplateId(0), quantity: 1, options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 200 });
                    pet.equipment_slot_created_at_ms[0] = 200;
                }
                7 => {}
                8 => player.pet.as_mut().unwrap().name = "x".repeat(65_536),
                _ => unreachable!(),
            }
        }
        if mode >= 5 {
            let mut store = handler.catalog_store.write().unwrap();
            let catalog = Arc::make_mut(&mut store);
            match mode {
                5 | 6 => catalog.item_options.iter_mut().find(|option| option.id == 21).unwrap().name = "x".repeat(65_536),
                7 => { catalog.items.remove(&ItemTemplateId(1288)); }
                8 => {}
                _ => unreachable!(),
            }
        }
        let before = handler.active_player(session.id).unwrap();
        if mode == 8 {
            before.validate().unwrap();
            assert!(nro_services::encode_pet_detail(&handler.catalog(), before.pet.as_ref().unwrap(), handler.client_version(session.id)).is_err());
        }
        let expected_snapshot = if mode < 4 { baseline.as_ref() } else { before.as_ref() };
        let messages = handler.handle_pet_equipment_transfer(session, &owner, expected_snapshot, 5);
        if mode < 4 {
            assert!(messages.is_empty(), "stale snapshot mode {mode}");
        } else {
            assert!(!messages.is_empty(), "invalid-state notice mode {mode}");
        }
        assert_eq!(handler.active_player(session.id).unwrap(), before, "rollback mode {mode}");
        checked += 1;
    }
    *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        **player = baseline.as_ref().clone();
    }
    assert_no_message(&mut clients[0]);
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    handler.world.execute(WorldCommand::LeaveSession { player_id: baseline.id, session_id: session.id }).unwrap();
    assert!(handler.handle_pet_equipment_transfer(session, &owner, &baseline, 5).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), baseline);
    checked += 1;
    handler.sessions.lock().unwrap().remove(session.id);
    assert!(handler.activate_player(session, baseline.clone()));
    assert_ne!(handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap(), owner);
    assert!(handler.handle_pet_equipment_transfer(session, &owner, &baseline, 5).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), baseline);
    checked += 1;
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert_eq!(checked, 11);
    println!("PET_EQUIPMENT_USE_SAFETY checked={checked}");
}
