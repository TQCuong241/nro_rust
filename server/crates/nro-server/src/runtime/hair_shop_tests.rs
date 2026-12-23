fn hair_fixture_items(text: &str) -> Vec<ItemStack> {
    let mut items = boss_hunt_purchase_fixture_items(text);
    for item in &mut items {
        item.created_at_ms = 100 + u64::from(item.slot);
    }
    items
}

fn hair_fixture_item_text(items: &[ItemStack]) -> String {
    let mut ordered = items.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|item| item.slot);
    ordered
        .into_iter()
        .map(|item| {
            let options = item
                .options
                .iter()
                .map(|option| format!("{}={}", option.option_id, option.param))
                .collect::<Vec<_>>()
                .join(",");
            format!("{}:{}:{}:{options}", item.slot, item.template_id.0, item.quantity)
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn hair_fixture_timestamps(items: &[ItemStack], capacity: usize) -> Vec<u64> {
    let mut timestamps = vec![0; capacity];
    for item in items {
        timestamps[usize::from(item.slot)] = item.created_at_ms;
    }
    timestamps
}

fn hair_fixture_parts(catalog: &GameCatalog, player: &PlayerSnapshot, version: u16) -> String {
    let (head, body, leg) = player_appearance_parts(catalog, player);
    let packet = nro_services::encode_player_data(catalog, player, version).unwrap();
    let offset = packet.payload.len() - 5;
    let aura = i16::from_be_bytes(packet.payload[offset..offset + 2].try_into().unwrap());
    format!("{head}:{body}:{leg}:{aura}")
}

fn hair_peer_packets(
    handler: &RuntimeHandler,
    peer: SessionContext,
    client: &mut (TcpStream, CipherState),
    case: &str,
    version: u16,
) -> String {
    let marker = Message::new(42, format!("hair-barrier-{version}-{case}").into_bytes());
    handler.send_session_messages(peer.id, vec![marker.clone()], "test_hair_peer_barrier");
    let mut packets = Vec::new();
    loop {
        let message = read_ordinary_message(&mut client.0, &mut client.1);
        if message == marker {
            break;
        }
        packets.push(message);
        assert!(packets.len() < 16, "unexpected hair peer packets before marker");
    }
    mabu_fight_packet_text(&packets)
}

fn mutate_hair_fixture(handler: &RuntimeHandler, session: SessionContext, mutation: &str) {
    match mutation {
        "-1" => {}
        "20" => {
            Arc::make_mut(&mut handler.catalog_store.write().unwrap()).shops.remove(&5);
        }
        "21" => {
            Arc::make_mut(&mut handler.catalog_store.write().unwrap())
                .shops.get_mut(&5).unwrap().tag_name = "HAIR_RETAGGED".to_owned();
        }
        "22" => {
            let mut store = handler.catalog_store.write().unwrap();
            let catalog = Arc::make_mut(&mut store);
            let mut replacement = catalog.shops.remove(&5).unwrap();
            replacement.id = 37;
            replacement.npc_id = NpcTemplateId(7);
            catalog.shops.insert(37, replacement);
        }
        "23" => {
            Arc::make_mut(&mut handler.catalog_store.write().unwrap())
                .shops.get_mut(&5).unwrap().tabs[0].offers.clear();
        }
        "24" | "25" | "26" => {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
            let opened = Arc::make_mut(player.opened_shop.as_mut().unwrap());
            if mutation == "25" {
                opened.shop.tabs[0].offers.clear();
            } else {
                for offer in opened.shop.tabs.iter_mut().flat_map(|tab| &mut tab.offers) {
                    offer.cost = if mutation == "24" { i64::from(i32::MAX) } else { -1 };
                    offer.currency_type = if mutation == "24" { 4 } else { 3 };
                    if mutation == "26" {
                        offer.options = opened_shop_fixture_options("31=99");
                    }
                }
            }
        }
        _ => unreachable!(),
    }
}

fn assert_hair_shop_gateway_profile(profile: &str, reference: &str, expected_count: usize) {
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for map in [0, 21] {
        let account = AccountId(2_000 + i64::from(map));
        let (handler, session, running, worker) = active_test_runtime(account, "hairparity", |player| {
            player.map_id = MapId(map);
            player.pet = None;
        });
        let original_catalog = handler.catalog();
        let stock = original_catalog.shops[&5].clone();
        let mut peer = handler.active_player(session.id).unwrap();
        peer.id = PlayerId(2);
        peer.account_id = AccountId(account.0 + 10_000);
        peer.name = "hairpeer".to_owned();
        let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
        assert!(handler.activate_player(peer_session, peer));
        let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
        let mut opening_packets = String::new();
        for row in reference.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 37);
            assert_eq!(fields[2], profile);
            if fields[3].parse::<i16>().unwrap() != map {
                continue;
            }
            let version = fields[0].parse::<u16>().unwrap();
            set_boss_hunt_gateway_client_version(&handler, session, version);
            if fields[8] == "0" {
                let capacity = fields[15].parse::<usize>().unwrap();
                {
                    let mut sessions = handler.sessions.lock().unwrap();
                    let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
                    player.gender = match fields[4] { "0" => Gender::Earth, "1" => Gender::Namek, "2" => Gender::Saiyan, _ => unreachable!() };
                    player.head = fields[24].parse().unwrap();
                    player.power = fields[12].parse().unwrap();
                    player.gold = fields[16].parse().unwrap(); player.gems = fields[17].parse().unwrap();
                    player.ruby = fields[18].parse().unwrap(); player.coupon = fields[19].parse().unwrap();
                    player.inventory_capacity = capacity;
                    player.inventory = hair_fixture_items(fields[30]);
                    player.inventory_slot_created_at_ms = hair_fixture_timestamps(&player.inventory, capacity);
                    player.equipment_capacity = 11;
                    player.equipment = hair_fixture_items(fields[32]);
                    player.equipment_slot_created_at_ms = hair_fixture_timestamps(&player.equipment, 11);
                    let fusion = fields[13].parse::<i8>().unwrap();
                    player.pet = if fusion != 0 || fields[14] != "-1" {
                        let mut pet = basic_pet_snapshot(0);
                        pet.fusion_type = fusion;
                        pet.fusion_remaining_ms = if fusion == 0 { 0 } else { 60_000 };
                        pet.equipment_capacity = 11;
                        pet.equipment = hair_fixture_items(fields[33]);
                        pet.equipment_slot_created_at_ms = hair_fixture_timestamps(&pet.equipment, 11);
                        Some(pet)
                    } else { None };
                    player.event_currency = 40;
                    player.event_points.boss_hunt = 71;
                    player.event_points.fireworks = 81;
                    player.event_points.lucky_money = 91;
                }
                {
                    let mut store = handler.catalog_store.write().unwrap();
                    let catalog = Arc::make_mut(&mut store);
                    catalog.shops.insert(5, stock.clone());
                    if let Some(original) = original_catalog.shops.get(&37) {
                        catalog.shops.insert(37, original.clone());
                    } else {
                        catalog.shops.remove(&37);
                    }
                }
                let player = handler.active_player(session.id).unwrap();
                let opening = handler.handle_open_shop(session, &player, OpenNpcMenu {
                    map: player.map_id, npc: NpcTemplateId(39), context: OpenNpcMenuContext::Registry(0),
                }, 5);
                opening_packets = ordinary_wire_packets(&handler, session, &mut clients[0], opening);
                mutate_hair_fixture(&handler, session, fields[7]);
            }
            let before = handler.active_player(session.id).unwrap();
            let before_view = charm_fixture_view(&handler, session);
            let before_parts = hair_fixture_parts(&handler.catalog(), &before, version);
            let messages = buy_shop_item_request(&handler, session, 0, fields[6].parse().unwrap());
            let packets = ordinary_wire_packets(&handler, session, &mut clients[0], messages);
            let peer_packets = hair_peer_packets(&handler, peer_session, &mut clients[1], fields[1], version);
            let after = handler.active_player(session.id).unwrap();
            let after_view = charm_fixture_view(&handler, session);
            let after_parts = hair_fixture_parts(&handler.catalog(), &after, version);
            let mut expected_after = before.clone();
            expected_after.head = fields[25].parse().unwrap();
            let state_matches = after == expected_after
                && before.head.to_string() == fields[24]
                && ordinary_fixture_money(&before).iter().zip(&fields[16..20]).all(|(actual, expected)| actual == expected)
                && ordinary_fixture_money(&after).iter().zip(&fields[20..24]).all(|(actual, expected)| actual == expected)
                && before_parts == fields[26] && after_parts == fields[27]
                && before_view == fields[28] && after_view == fields[29]
                && hair_fixture_item_text(&before.inventory) == fields[30]
                && hair_fixture_item_text(&after.inventory) == fields[31]
                && hair_fixture_item_text(&before.equipment) == fields[32]
                && before.pet.as_ref().map_or_else(String::new, |pet| hair_fixture_item_text(&pet.equipment)) == fields[33]
                && before.inventory_capacity == fields[15].parse::<usize>().unwrap()
                && after.inventory_capacity == before.inventory_capacity;
            let wire_matches = opening_packets == fields[34] && packets == fields[35] && peer_packets == fields[36];
            if !state_matches || !wire_matches {
                mismatch_count += 1;
                if mismatches.len() < 4 {
                    mismatches.push(format!("case={} version={version} map={map} gender={} request={} mutation={} attempt={} state={state_matches} wire={wire_matches} head={} expected={} parts={after_parts} expected={} packets={packets} expected={} peer={peer_packets} expected={}", fields[1], fields[4], fields[6], fields[7], fields[8], after.head, fields[25], fields[27], fields[35], fields[36]));
                }
            }
            checked += 1;
        }
        assert_no_message(&mut clients[0]);
        assert_no_message(&mut clients[1]);
        handler.outbound.write().unwrap().clear();
        drop(clients); drop(network);
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
    assert_eq!(checked, expected_count);
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
}

#[test]
fn hair_shop_gateway_actual_matches_original_1944_encrypted_steps() {
    assert_hair_shop_gateway_profile("actual", include_str!("../../testdata/hair_shop_actual_java.tsv"), 1944);
}

#[test]
fn hair_shop_gateway_cached_matches_original_2184_encrypted_steps() {
    assert_hair_shop_gateway_profile("cached", include_str!("../../testdata/hair_shop_cached_java.tsv"), 2184);
}

#[test]
fn hair_shop_gateway_appearance_matches_original_8736_encrypted_steps() {
    assert_hair_shop_gateway_profile("appearance", include_str!("../../testdata/hair_shop_appearance_java.tsv"), 8736);
}

#[test]
fn hair_shop_gateway_aura_matches_original_8160_encrypted_steps() {
    assert_hair_shop_gateway_profile("aura", include_str!("../../testdata/hair_shop_aura_java.tsv"), 8160);
}

#[test]
fn hair_shop_gateway_owner_view_validation_and_full_cold_journal() {
    let expected = include_str!("../../testdata/hair_shop_cached_java.tsv")
        .lines().skip(1).map(|row| row.split('\t').collect::<Vec<_>>())
        .find(|fields| fields[0] == "214" && fields[3] == "0" && fields[4] == "1"
            && fields[6] == "0" && fields[7] == "24" && fields[8] == "0").unwrap();
    let (handler, session, running, worker) = active_test_runtime(AccountId(2_050), "hairctl50", |player| {
        player.map_id = MapId(0); player.gender = Gender::Namek; player.pet = None;
        player.head = expected[24].parse().unwrap(); player.power = expected[12].parse().unwrap();
        player.gold = expected[16].parse().unwrap(); player.gems = expected[17].parse().unwrap();
        player.ruby = expected[18].parse().unwrap(); player.coupon = expected[19].parse().unwrap();
        player.inventory_capacity = 5; player.inventory = hair_fixture_items(expected[30]);
        player.inventory_slot_created_at_ms = hair_fixture_timestamps(&player.inventory, 5);
        player.equipment_capacity = 11; player.equipment.clear(); player.equipment_slot_created_at_ms = vec![0; 11];
        player.event_currency = 40; player.event_points.boss_hunt = 71;
        player.event_points.fireworks = 81; player.event_points.lucky_money = 91;
    });
    set_boss_hunt_gateway_client_version(&handler, session, 214);
    let (network, mut clients) = open_packet_clients(&handler, &[session.id]);
    let before = handler.active_player(session.id).unwrap();
    let opening = handler.handle_open_shop(session, &before, OpenNpcMenu {
        map: before.map_id, npc: NpcTemplateId(39), context: OpenNpcMenuContext::Registry(0),
    }, 5);
    assert_eq!(ordinary_wire_packets(&handler, session, &mut clients[0], opening), expected[34]);
    mutate_hair_fixture(&handler, session, "24");
    let before = handler.active_player(session.id).unwrap();
    let opened = opened_shop_fixture_view(&handler, session);
    let owner = opened.owner.clone();
    let pending = handler.open_npc_menus.lock().unwrap()[&session.id];
    let mut wrong_owner = owner.clone(); wrong_owner.session_id = wrong_owner.session_id.wrapping_add(1);
    assert!(handler.handle_hair_shop_purchase(session, &wrong_owner, &opened, ItemTemplateId(0)).is_empty());
    let stale = Arc::new(opened.as_ref().clone());
    assert!(handler.handle_hair_shop_purchase(session, &owner, &stale, ItemTemplateId(0)).is_empty());
    handler.open_npc_menus.lock().unwrap().insert(session.id, OpenNpcMenu { map: MapId(21), ..pending });
    assert!(handler.handle_hair_shop_purchase(session, &owner, &opened, ItemTemplateId(0)).is_empty());
    handler.open_npc_menus.lock().unwrap().insert(session.id, pending);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    let template = {
        let mut store = handler.catalog_store.write().unwrap();
        Arc::make_mut(&mut store).items.remove(&ItemTemplateId(0)).unwrap()
    };
    let rejected = buy_shop_item_request(&handler, session, 0, 0);
    assert_eq!(rejected.iter().map(|message| message.command).collect::<Vec<_>>(), [-25, 6]);
    ordinary_wire_packets(&handler, session, &mut clients[0], rejected);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    Arc::make_mut(&mut handler.catalog_store.write().unwrap()).items.insert(ItemTemplateId(0), template);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        player.inventory[0].quantity = 0;
    }
    let invalid = handler.active_player(session.id).unwrap();
    let rejected = buy_shop_item_request(&handler, session, 0, 0);
    assert_eq!(rejected.iter().map(|message| message.command).collect::<Vec<_>>(), [-25, 6]);
    ordinary_wire_packets(&handler, session, &mut clients[0], rejected);
    assert_eq!(handler.active_player(session.id).unwrap(), invalid);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else { unreachable!(); };
        player.inventory[0].quantity = before.inventory[0].quantity;
    }
    assert!(Arc::ptr_eq(&opened, &opened_shop_fixture_view(&handler, session)));
    assert_eq!(handler.open_npc_menus.lock().unwrap()[&session.id], pending);
    let temp_root = std::env::temp_dir().canonicalize().unwrap();
    let root = temp_root.join(format!("nro-hair-shop-{}-{}", std::process::id(), unix_time_nanos()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("accounts.json"), format!(r#"{{"_id":{},"username":"hairjr50","password":"secret","ban":0}}"#, before.account_id.0)).unwrap();
    fs::write(root.join("players.json"), nro_persistence::encode_player_document(&before)).unwrap();
    let config = nro_persistence::MongoDbConfig { use_change_journal: true, ..Default::default() };
    let repository = nro_persistence::MongoDbRepository::new(config.clone()); repository.load_from_dir(&root).unwrap();
    let messages = buy_shop_item_request(&handler, session, 0, 0);
    assert_eq!(ordinary_wire_packets(&handler, session, &mut clients[0], messages), expected[35]);
    let after = handler.active_player(session.id).unwrap();
    let mut expected_after = before.clone(); expected_after.head = -1;
    assert_eq!(after, expected_after);
    assert_eq!(charm_fixture_view(&handler, session), expected[29]);
    assert!(Arc::ptr_eq(&opened, &opened_shop_fixture_view(&handler, session)));
    assert_eq!(handler.open_npc_menus.lock().unwrap()[&session.id], pending);
    assert_eq!(save_active_sessions(&repository, &handler.sessions).saved, 1);
    assert!(root.join("players.journal").is_file());
    let reloaded = nro_persistence::MongoDbRepository::new(config); reloaded.load_from_dir(&root).unwrap();
    let saved = reloaded.load_by_account(before.account_id).unwrap().unwrap();
    let mut saved_expected = after.clone(); saved_expected.version += 1;
    assert_eq!(point_storage_projection(&saved), point_storage_projection(&saved_expected));
    assert_eq!(handler.active_player(session.id).unwrap(), saved_expected);
    assert_no_message(&mut clients[0]); handler.outbound.write().unwrap().clear(); drop(clients); drop(network);
    running.store(false, Ordering::Release); worker.join().unwrap(); drop(repository); drop(reloaded);
    let resolved_root = root.canonicalize().unwrap();
    assert_eq!(resolved_root.parent(), Some(temp_root.as_path()));
    assert!(resolved_root.file_name().unwrap().to_string_lossy().starts_with("nro-hair-shop-"));
    fs::remove_dir_all(&resolved_root).unwrap();
}
