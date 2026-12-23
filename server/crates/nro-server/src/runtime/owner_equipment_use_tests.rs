fn owner_equipment_fixture_packet_text(indices: &str, dictionary: &[&str]) -> String {
    if indices.is_empty() {
        return String::new();
    }
    indices.split(',').map(|index| dictionary[index.parse::<usize>().unwrap()].to_owned()).collect::<Vec<_>>().join(";")
}

struct JavaOwnerPointCase {
    before: [i64; 8],
    after: [i64; 8],
    packets: String,
    dispatches: usize,
    projected_bag: bool,
}

fn owner_point_fixture() -> (Vec<JavaOwnerPointCase>, Vec<usize>) {
    let stats = include_str!("../../testdata/owner_npoint_stats_java.tsv").lines().skip(1)
        .enumerate().map(|(index, row)| {
            let (identifier, values) = row.split_once('\t').unwrap();
            assert_eq!(identifier.parse::<usize>().unwrap(), index);
            values.split(',').map(|value| value.parse::<i64>().unwrap())
                .collect::<Vec<_>>().try_into().unwrap()
        }).collect::<Vec<[i64; 8]>>();
    let packets = include_str!("../../testdata/owner_npoint_packets_java.tsv").lines().skip(1)
        .enumerate().map(|(index, row)| {
            let (identifier, packet) = row.split_once('\t').unwrap();
            assert_eq!(identifier.parse::<usize>().unwrap(), index);
            assert!(packet.starts_with("-42:"));
            packet
        }).collect::<Vec<_>>();
    let cases = include_str!("../../testdata/owner_npoint_cases_java.tsv").lines().skip(1)
        .enumerate().map(|(index, row)| {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 7);
            assert_eq!(fields[0].parse::<usize>().unwrap(), index);
            let projected_bag = match (fields[5], fields[6]) {
                ("constructor-admitted", "") => false,
                ("unavailable-non-training-bag-projection", "2026") => true,
                _ => panic!("unknown original Java owner constructor scope"),
            };
            JavaOwnerPointCase {
                before: stats[fields[1].parse::<usize>().unwrap()],
                after: stats[fields[2].parse::<usize>().unwrap()],
                packets: owner_equipment_fixture_packet_text(fields[3], &packets),
                dispatches: fields[4].parse().unwrap(),
                projected_bag,
            }
        }).collect::<Vec<_>>();
    assert_eq!(cases.len(), 12);
    let identifiers = include_str!("../../testdata/owner_npoint_case_ids_java.txt").bytes()
        .filter(|symbol| !matches!(symbol, b'\r' | b'\n')).map(|symbol| {
            let identifier = usize::from(symbol.checked_sub(33).unwrap());
            assert!(identifier < cases.len());
            identifier
        }).collect::<Vec<_>>();
    assert_eq!(identifiers.len(), 224_640);
    assert_eq!(identifiers.iter().filter(|identifier| cases[**identifier].projected_bag).count(), 7_008);
    assert_eq!(identifiers.iter().map(|identifier| cases[*identifier].dispatches).sum::<usize>(), 315_432);
    (cases, identifiers)
}

fn owner_point_observation(player: &PlayerSnapshot) -> [i64; 8] {
    let derived = player.derived_stats_at(0);
    [player.max_hp, player.max_mp, derived.attack, derived.defense, derived.critical,
        i64::from(player.movement_speed()), player.hp, player.mp]
}

fn replace_owner_point_packets(legacy: &str, original_points: &str) -> String {
    let mut points = original_points.split(';').filter(|packet| !packet.is_empty());
    let packets = legacy.split(';').filter(|packet| !packet.is_empty()).map(|packet| {
        if packet.starts_with("-42:") {
            points.next().expect("missing full-original owner point packet")
        } else {
            packet
        }
    }).collect::<Vec<_>>().join(";");
    assert!(points.next().is_none(), "unconsumed full-original owner point packet");
    packets
}

#[test]
fn runtime_owner_equipment_use_matches_original_get_item_on_all_templates_and_both_capacities() {
    let reference = include_str!("../../testdata/owner_equipment_java.tsv");
    let (point_cases, point_identifiers) = owner_point_fixture();
    let dictionary = include_str!("../../testdata/owner_equipment_packets_java.tsv").lines().skip(1).enumerate().map(|(index, row)| {
        let (encoded_index, packet) = row.split_once('\t').unwrap();
        assert_eq!(encoded_index.parse::<usize>().unwrap(), index);
        packet
    }).collect::<Vec<_>>();
    assert_eq!(dictionary.len(), 8_901);
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for map in [0, 21] {
        let account = AccountId(3_400 + i64::from(map));
        let (handler, session, running, worker) = active_test_runtime(account, "ownercmp", |player| {
            player.map_id = MapId(map);
            player.pet = None;
        });
        let original = handler.active_player(session.id).unwrap();
        assert_eq!(original.id, PlayerId(1));
        assert_eq!(handler.catalog().items.len(), 1_764);
        let mut peer = original.clone();
        peer.id = PlayerId(2);
        peer.account_id = AccountId(account.0 + 10_000);
        peer.name = "ownerpeer".to_owned();
        let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
        assert!(handler.activate_player(peer_session, peer));
        let original_peer = handler.active_player(peer_session.id).unwrap();
        let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
        for row in reference.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 34);
            if fields[2].parse::<i16>().unwrap() != map {
                continue;
            }
            let version = fields[0].parse::<u16>().unwrap();
            let point = &point_cases[point_identifiers[fields[1].parse::<usize>().unwrap()]];
            assert_eq!(point.dispatches, fields[21].parse::<usize>().unwrap() - fields[20].parse::<usize>().unwrap());
            assert_eq!(point.projected_bag, [12, 13].iter().any(|column| fields[*column].contains(":2026:")));
            set_boss_hunt_gateway_client_version(&handler, session, version);
            if fields[8] == "0" {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
                **player = original.as_ref().clone();
                player.reset_point_calculation_state();
                player.gender = Gender::try_from(fields[3].parse::<i8>().unwrap()).unwrap();
                player.head = handler.catalog().items[&ItemTemplateId(412)].head;
                player.power = fields[11].parse().unwrap();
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
                player.equipment_capacity = fields[31].parse().unwrap();
                player.equipment_slot_created_at_ms = follow_fixture_clocks(fields[18]);
                player.equipment = follow_fixture_items(fields[16], &player.equipment_slot_created_at_ms);
                player.pet = if fields[32] == "0" { None } else {
                    let mut pet = basic_pet_snapshot(1);
                    pet.name = "Đệ tử".to_owned();
                    pet.gender = 0;
                    pet.power = 1_500_000;
                    pet.potential = 123_456_789;
                    pet.base_hp = 1_000;
                    pet.base_mp = 1_200;
                    pet.base_damage = 75;
                    pet.base_defense = 7;
                    pet.base_critical = 3;
                    pet.hp = 650;
                    pet.mp = 700;
                    pet.equipment_capacity = 13;
                    pet.equipment_slot_created_at_ms = (400..413).collect();
                    pet.equipment.clear();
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
                && hair_fixture_item_text(&before.equipment) == fields[16]
                && follow_fixture_clock_text(&before.equipment_slot_created_at_ms) == fields[18]
                && owner_point_observation(&before) == point.before;
            let input_slot = fields[9].parse::<i8>().unwrap();
            let messages = handler.handle(session, Message::new(-40, vec![4, input_slot.to_be_bytes()[0]]));
            let case = format!("owner-equipment-{}", fields[1]);
            handler.send_session_messages(session.id, messages, "test_owner_equipment_gateway");
            let packets = hair_peer_packets(&handler, session, &mut clients[0], &format!("owner-{case}"), version);
            let peer_packets = hair_peer_packets(&handler, peer_session, &mut clients[1], &case, version);
            let actual = handler.active_player(session.id).unwrap();
            let mut expected = before.clone();
            expected.inventory_slot_created_at_ms = follow_fixture_clocks(fields[15]);
            expected.inventory = follow_fixture_items(fields[13], &expected.inventory_slot_created_at_ms);
            expected.equipment_slot_created_at_ms = follow_fixture_clocks(fields[19]);
            expected.equipment = follow_fixture_items(fields[17], &expected.equipment_slot_created_at_ms);
            expected.max_hp = point.after[0];
            expected.max_mp = point.after[1];
            expected.hp = point.after[6];
            expected.mp = point.after[7];
            let source_point_matches = owner_point_observation(&actual) == point.after;
            let expected_owner = replace_owner_point_packets(
                &owner_equipment_fixture_packet_text(fields[26], &dictionary), &point.packets);
            let expected_peer = owner_equipment_fixture_packet_text(fields[27], &dictionary);
            let state_equal = point_storage_projection(&actual) == point_storage_projection(&expected);
            if !source_before_matches || !source_point_matches || !state_equal || packets != expected_owner || peer_packets != expected_peer {
                mismatch_count += 1;
                if mismatches.len() < 4 {
                    mismatches.push(format!("case={} template={} profile={} capacity={} map={map} attempt={} source_before={source_before_matches} source_point={source_point_matches} actual_point={:?} expected_point={:?} state_equal={state_equal} owner={packets} expected_owner={expected_owner} peer={peer_packets} expected_peer={expected_peer}", fields[1], fields[29], fields[4], fields[31], fields[8], owner_point_observation(&actual), point.after));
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
    assert_eq!(checked, 224_640);
    println!("OWNER_EQUIPMENT_USE_JAVA checked={checked} mismatches={mismatch_count} full_original_point_rows=224640 constructor_admitted=217632 explicit_non_training_bag_projection=7008");
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
}

#[test]
fn runtime_owner_equipment_use_safety_revalidates_snapshot_serialization_and_owner() {
    let (handler, session, running, worker) = active_test_runtime(AccountId(3_499), "ownersafe", |player| {
        player.pet = Some(basic_pet_snapshot(1));
        player.pet.as_mut().unwrap().power = 1_500_000;
        player.inventory.retain(|item| item.slot != 5);
        player.inventory.push(ItemStack { slot: 5, template_id: ItemTemplateId(1288), quantity: 1, options: Vec::new(), created_at_ms: 100 });
        player.inventory_slot_created_at_ms[5] = 100;
    });
    let baseline = handler.active_player(session.id).unwrap();
    let owner = handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap();
    let original_catalog = handler.catalog();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id]);
    let mut checked = 0;
    for mode in 0..10 {
        *handler.catalog_store.write().unwrap() = Arc::clone(&original_catalog);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
            **player = baseline.as_ref().clone();
            match mode {
                0 => player.inventory.iter_mut().find(|item| item.slot == 5).unwrap().quantity = 2,
                1 => player.head += 1,
                2 => player.power += 1,
                3 => player.gold += 1,
                4 => player.pet.as_mut().unwrap().power += 1,
                5 => { player.pet = None; }
                6 => { player.inventory_slot_created_at_ms.pop(); }
                7 => {
                    player.inventory.retain(|item| item.slot != 6);
                    player.inventory.push(ItemStack { slot: 6, template_id: ItemTemplateId(869), quantity: 1, options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 106 });
                    player.inventory_slot_created_at_ms[6] = 106;
                }
                8 => {
                    player.equipment.retain(|item| item.slot != 0);
                    player.equipment.push(ItemStack { slot: 0, template_id: ItemTemplateId(0), quantity: 1, options: vec![ItemOption { option_id: 21, param: 0 }], created_at_ms: 200 });
                    player.equipment_slot_created_at_ms[0] = 200;
                }
                9 => {}
                _ => unreachable!(),
            }
        }
        if mode >= 7 {
            let mut store = handler.catalog_store.write().unwrap();
            let catalog = Arc::make_mut(&mut store);
            match mode {
                7 | 8 => catalog.item_options.iter_mut().find(|option| option.id == 21).unwrap().name = "x".repeat(65_536),
                9 => { catalog.items.remove(&ItemTemplateId(1288)); }
                _ => unreachable!(),
            }
        }
        let before = handler.active_player(session.id).unwrap();
        let expected_snapshot = if mode < 6 { baseline.as_ref() } else { before.as_ref() };
        let messages = handler.handle_owner_equipment_transfer(session, &owner, expected_snapshot, 5);
        if mode < 6 {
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
    assert!(handler.handle_owner_equipment_transfer(session, &owner, &baseline, 5).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), baseline);
    checked += 1;
    handler.sessions.lock().unwrap().remove(session.id);
    assert!(handler.activate_player(session, baseline.clone()));
    assert_ne!(handler.sessions.lock().unwrap().current_owner_for_session(session.id).unwrap(), owner);
    assert!(handler.handle_owner_equipment_transfer(session, &owner, &baseline, 5).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), baseline);
    checked += 1;
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    assert_eq!(checked, 12);
    println!("OWNER_EQUIPMENT_USE_SAFETY checked={checked}");
}
