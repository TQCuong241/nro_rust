use cuongbro_client_rust::{
    assets::AssetStore,
    controller::dispatch_server_message,
    gameplay::handle_mod_chat_command,
    input::{MovementInput, step_movement},
    network::NetworkSession,
    state::{ActivePanel, GameState, ScreenMode},
};
use nro_data::GameCatalog;
use nro_domain::{
    AccountId, Gender, ItemOption, ItemStack, ItemTemplateId, MapId, NpcTemplateId, PlayerId,
    PlayerSnapshot, Position, ZoneId,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_services::{
    encode_client_ready_with_items, encode_data_update, encode_item_updates,
    encode_login_bootstrap, encode_map_update, encode_npc_menu, encode_skill_update,
    encode_zone_chat,
};
use std::path::Path;

#[test]
fn secondary_panels_decode_real_server_shops_zones_and_detailed_stats() {
    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    let player = sample_player();
    let mut state = GameState::new("offline".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, requests) = NetworkSession::local();
    for shop_type in [0, 3] {
        let shop = catalog
            .shops
            .values()
            .filter(|shop| shop.shop_type == shop_type)
            .max_by_key(|shop| {
                shop.tabs
                    .iter()
                    .map(|tab| tab.offers.len())
                    .max()
                    .unwrap_or(0)
            })
            .unwrap();
        // Match nro-network's send order. Extended options replace the payload,
        // so select the wide price fields on that payload afterwards.
        let packet = nro_services::encode_shop(&catalog, shop, Gender::Earth, true)
            .unwrap()
            .with_extended_item_options(true)
            .with_wide_numbers(true, true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
        let decoded = state.shop.as_ref().unwrap();
        assert_eq!(decoded.shop_type as i8, shop_type);
        assert_eq!(decoded.tabs.len(), shop.tabs.len());
        assert_eq!(decoded.selected_offer, None);
        for (source, tab) in shop.tabs.iter().zip(&decoded.tabs) {
            let offers: Vec<_> = source.offers.iter().filter(|offer| offer.is_sell).collect();
            assert_eq!(tab.offers.len(), offers.len());
            for (offer, decoded) in offers.iter().zip(&tab.offers) {
                assert_eq!(decoded.template_id, offer.item_id.0);
                if shop_type == 3 {
                    assert_eq!(decoded.special_cost, offer.cost);
                    assert_eq!(decoded.gem_cost, 0);
                } else {
                    assert_eq!(decoded.gold_cost + decoded.gem_cost, offer.cost);
                }
            }
        }
    }
    let mut map = catalog.maps.get(&MapId(0)).unwrap().clone();
    map.zones = 30;
    let populations = [(ZoneId(0), 2_usize), (ZoneId(21), 8_usize)]
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    let packet = nro_services::encode_zone_list(&map, &populations);
    dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
    assert_eq!(state.zones.len(), 30);
    assert_eq!(state.zones[21].current_players, 8);
    assert_eq!(state.zones[29].zone_id, 29);
    for pet in [false, true] {
        let packet = nro_services::encode_detailed_stats(&player, pet, 0).unwrap();
        dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
    }
    assert!(state.detailed_stats[0].as_ref().unwrap().available);
    assert!(state.detailed_stats[0].as_ref().unwrap().rows.len() > 12);
    assert_eq!(state.detailed_stats[0].as_ref().unwrap().rows[0].0, "HP");
    assert!(!state.detailed_stats[1].as_ref().unwrap().available);
    assert!(requests.try_recv().is_err());
}

fn sample_player() -> PlayerSnapshot {
    let repo = MemoryPlayerRepository::new();
    repo.create(&NewPlayer {
        account_id: AccountId(77),
        name: "CuongRust".to_owned(),
        gender: Gender::Earth,
        head: 0,
    })
    .unwrap();
    let mut player = repo.load_by_account(AccountId(77)).unwrap().unwrap();
    player.id = PlayerId(77);
    player.map_id = MapId(0);
    player.zone_id = ZoneId(0);
    player.position = Position { x: 180, y: 336 };
    player.power = 150_000_000;
    player.potential = 95_000_000;
    player.gold = 2_500_000_000;
    player.gems = 15_000;
    player.ruby = 8_000;
    player.hp = 45_000;
    player.max_hp = 50_000;
    player.mp = 30_000;
    player.max_mp = 35_000;
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(13),
        quantity: 25,
        options: vec![ItemOption {
            option_id: 48,
            param: 100,
        }],
        created_at_ms: 0,
    });
    player
}

#[test]
fn home_tree_uses_real_server_packets_for_all_three_races() {
    let data_dir = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data_dir).unwrap();
    for (gender, home, icon) in [
        (Gender::Earth, 21, 84),
        (Gender::Namek, 22, 371),
        (Gender::Saiyan, 23, 378),
    ] {
        let mut player = sample_player();
        player.gender = gender;
        player.map_id = MapId(home);
        player.magic_tree.current_peas = 5;
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut assets = AssetStore::discover(2);
        let (mut network, requests) = NetworkSession::local();
        for packet in encode_client_ready_with_items(&catalog, data_dir, &player, 237, &[]).unwrap()
        {
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut network,
                &packet
                    .with_wide_numbers(true, true)
                    .with_extended_item_options(true),
            );
        }
        assert!(
            requests
                .try_iter()
                .any(|packet| packet == cuongbro_client_rust::protocol::build_magic_tree(2))
        );
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut network,
            &nro_services::encode_magic_tree_state(&player, 0).unwrap(),
        );
        let tree = state.magic_tree.as_ref().unwrap();
        assert_eq!(
            (tree.icon_id, tree.current_peas, tree.max_peas),
            (icon, 5, 5)
        );
        assert!(cuongbro_client_rust::magic_tree::visible(&state));
        let npc = state
            .map
            .npcs
            .iter()
            .find(|npc| npc.template_id == 4)
            .unwrap()
            .clone();
        state.target.npc_index = Some(npc.index);
        state.player.x = npc.x;
        state.player.y = npc.y;
        cuongbro_client_rust::gameplay::interact_primary_target(&mut state, &mut network);
        assert!(
            requests
                .try_iter()
                .any(|packet| packet == cuongbro_client_rust::protocol::build_magic_tree(1))
        );
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut network,
            &nro_services::encode_magic_tree_menu(player.magic_tree).unwrap(),
        );
        assert_eq!(state.active_panel, ActivePanel::NpcMenu);
        let menu = state.npc_dialog.as_ref().unwrap();
        assert_eq!(menu.npc_id, 4);
        assert_eq!(menu.options[0], "Thu\nhoạch");
        cuongbro_client_rust::map_transition::begin_receiving(&mut state);
        assert!(state.magic_tree.is_none());
    }
}

#[test]
fn home_gates_survive_map_packets_arriving_before_player_gender_for_every_race() {
    let data_dir = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data_dir).unwrap();
    for (gender, village, home, code) in [
        (Gender::Earth, 0, 21, 0),
        (Gender::Namek, 7, 22, 1),
        (Gender::Saiyan, 14, 23, 2),
    ] {
        let mut player = sample_player();
        player.gender = gender;
        player.map_id = MapId(village);
        let mut assets = AssetStore::discover(2);
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut net = NetworkSession::new();
        let packets =
            encode_client_ready_with_items(&catalog, data_dir, &player, 237, &[]).unwrap();
        assert_eq!(packets[1].command, -24);
        assert_eq!(packets[2].command, -30);
        for packet in packets {
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut net,
                &packet
                    .with_wide_numbers(true, true)
                    .with_extended_item_options(true),
            );
        }
        assert_eq!(state.player.gender, code);
        let map = &catalog.maps[&MapId(village)];
        let home_gate = map
            .waypoints
            .iter()
            .find(|gate| gate.target_map_id == MapId(home))
            .unwrap();
        assert_eq!(state.map.received_waypoints.len(), map.waypoints.len());
        assert!(
            state
                .map
                .waypoints
                .iter()
                .any(|gate| gate.min_x == home_gate.min_x
                    && gate.min_y == home_gate.min_y
                    && gate.max_x == home_gate.max_x
                    && gate.max_y == home_gate.max_y),
            "home gate missing for {gender:?}"
        );
    }
}

#[test]
fn equipped_mounts_from_server_packets_board_during_normal_flight() {
    use cuongbro_client_rust::mounts::MountPhase;

    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    for (gender, template_id, mount_id) in [
        (Gender::Earth, 346, 346),
        (Gender::Namek, 347, 347),
        (Gender::Saiyan, 348, 348),
        (Gender::Earth, 349, 349),
        (Gender::Namek, 350, 350),
        (Gender::Saiyan, 351, 351),
        (Gender::Saiyan, 396, 396),
        (Gender::Saiyan, 532, 532),
        (Gender::Saiyan, 1563, 30034),
    ] {
        let mut player = sample_player();
        player.gender = gender;
        player.main_task.id = 5;
        player.equipment.push(ItemStack {
            slot: 9,
            template_id: ItemTemplateId(template_id),
            quantity: 1,
            options: vec![],
            created_at_ms: 0,
        });
        let mut state = GameState::new("offline".into(), 14445);
        let mut assets = AssetStore::discover(2);
        let (mut net, _requests) = NetworkSession::local();
        let mut packets = encode_login_bootstrap(&catalog, data).unwrap();
        packets.push(encode_map_update(&catalog).unwrap());
        packets.extend(encode_item_updates(&catalog).unwrap());
        packets.extend(encode_client_ready_with_items(&catalog, data, &player, 237, &[]).unwrap());
        for packet in packets {
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut net,
                &packet
                    .with_wide_numbers(true, true)
                    .with_extended_item_options(true),
            );
        }
        let mut remote = player.clone();
        remote.id = PlayerId(78);
        let presence =
            nro_services::encode_player_presence_with_targeting(&catalog, &remote, 237, 0, 0)
                .unwrap()
                .with_wide_numbers(true, true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &presence);
        assert_eq!(state.remote_players[&78].visuals.mount.id, mount_id);
        let mut boarded = false;
        let mut trace = Vec::new();
        for frame in 0..100 {
            step_movement(
                &mut state,
                &mut net,
                MovementInput::from_buttons(false, true, (8..40).contains(&frame), false, false),
                0.01,
            );
            boarded |= state.player.visuals.mount.phase == MountPhase::Riding;
            if frame % 10 == 0 {
                trace.push((
                    state.player.x,
                    state.player.y,
                    state.player.motion.phase,
                    state.player.visuals.mount.phase,
                ));
            }
        }
        assert_eq!(
            state.player.visuals.mount.id, mount_id,
            "template {template_id}"
        );
        assert!(boarded, "template {template_id}: {trace:?}");
        player.equipment.retain(|item| item.slot != 9);
        let unequipped = nro_services::encode_item_body_update(&catalog, &player)
            .unwrap()
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &unequipped);
        step_movement(&mut state, &mut net, Default::default(), 0.01);
        assert_eq!(state.player.visuals.mount.id, -1);
        assert_eq!(state.player.visuals.mount.phase, MountPhase::Idle);
    }
}

#[test]
fn full_server_packet_pipeline_decodes_into_rust_client_state() {
    let data_dir = Path::new("../server/data");
    if !data_dir.is_dir() {
        return;
    }
    let catalog = GameCatalog::from_nosql_dir(data_dir).unwrap();
    let player = sample_player();

    let mut assets = AssetStore::discover(2);
    let mut state = GameState::new("127.0.0.1".to_owned(), 14_445);
    let mut net = NetworkSession::new();

    for pkt in encode_login_bootstrap(&catalog, data_dir).unwrap() {
        let pkt = pkt
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &pkt);
    }
    assert!(!state.tile_sets.is_empty());
    assert!(!state.bg_item_defs.is_empty());

    let data_pkt = encode_data_update(data_dir).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &data_pkt);
    assert!(!assets.parts.is_empty());
    assert!(!assets.small_regions.is_empty());

    let map_pkt = encode_map_update(&catalog).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &map_pkt);
    assert!(!state.map_names.is_empty());
    assert!(!state.npc_templates.is_empty());
    assert!(!state.mob_templates.is_empty());

    let skill_pkt = encode_skill_update(&catalog).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &skill_pkt);
    assert!(!state.skill_levels_by_id.is_empty());

    for item_pkt in encode_item_updates(&catalog).unwrap() {
        let item_pkt = item_pkt.with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &item_pkt);
    }
    assert!(!state.item_templates.is_empty());
    assert!(!state.item_option_templates.is_empty());

    for pkt in encode_client_ready_with_items(&catalog, data_dir, &player, 237, &[]).unwrap() {
        let pkt = pkt
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &pkt);
    }

    assert_eq!(state.screen, ScreenMode::Game);
    assert_eq!(state.player.id, 77);
    assert_eq!(state.player.name, "CuongRust");
    assert_eq!(state.player.gold, 2_500_000_000);
    assert_eq!(state.map.map_id, 0);
    assert!(state.map.tmw > 0 && state.map.tmh > 0);
    assert!(!state.map.waypoints.is_empty());
    assert!(
        state
            .player
            .inventory
            .first()
            .and_then(|x| x.as_ref())
            .is_some()
    );

    assert!(!state.map.is_loading);
    assert_eq!(state.active_panel, ActivePanel::None);
    let starting_x = state.player.x;
    for _ in 0..48 {
        step_movement(
            &mut state,
            &mut net,
            MovementInput::from_buttons(false, true, false, false, false),
            1.0 / 240.0,
        );
    }
    assert!(
        state.player.x > starting_x,
        "decoded player must be able to walk"
    );

    assert_eq!(state.head_avatars.len(), catalog.head_avatars.len());
    assert!(state.head_avatars.contains_key(&state.player.head));
    let npc_menu = encode_npc_menu(NpcTemplateId(5), "Chào con!", ["Cửa hàng", "Đóng"]).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &npc_menu);
    assert_eq!(state.active_panel, ActivePanel::NpcMenu);
    assert_eq!(state.npc_dialog.as_ref().unwrap().options.len(), 2);

    let chat = encode_zone_chat(PlayerId(77), "Xin chào từ Rust Client!").unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &chat);
    assert_eq!(
        state.player.chat.as_ref().unwrap().text,
        "Xin chào từ Rust Client!"
    );

    assert!(handle_mod_chat_command(&mut state, &mut net, "ts"));
    assert!(state.mod_config.auto_attack);
    assert!(handle_mod_chat_command(&mut state, &mut net, "anhat"));
    assert!(state.mod_config.auto_pick);
    assert!(handle_mod_chat_command(&mut state, &mut net, "xmp5"));
    assert_eq!(state.mod_config.xmap_target, Some(5));
}

#[test]
fn standalone_bootstrap_and_successive_map_templates_land_on_real_csharp_tile_surfaces() {
    use std::time::{SystemTime, UNIX_EPOCH};
    let data = Path::new("../server/data");
    if !data.is_dir() {
        return;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("cuongbro-standalone-map-pipeline-{stamp}"));
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    let mut player = sample_player();
    let mut assets = AssetStore::standalone(2, &root);
    assets.configure_server("mock", 14445);
    let mut state = GameState::new("mock".to_owned(), 14445);
    let mut network = NetworkSession::new();
    assert!(assets.server_data_dir.is_none() && assets.unity_resources_dir.is_none());
    let mut packets = encode_login_bootstrap(&catalog, data).unwrap();
    packets.push(encode_data_update(data).unwrap());
    packets.push(encode_map_update(&catalog).unwrap());
    packets.push(encode_skill_update(&catalog).unwrap());
    packets.extend(encode_item_updates(&catalog).unwrap());
    packets.extend(encode_client_ready_with_items(&catalog, data, &player, 237, &[]).unwrap());
    for packet in packets {
        dispatch_server_message(
            &mut state,
            &mut assets,
            &mut network,
            &packet
                .with_wide_numbers(true, true)
                .with_extended_item_options(true),
        );
    }
    assert!(state.map.is_loading);
    assert!(state.pending_map_info.is_some());
    assert!(!assets.parts.is_empty());
    for map_id in [0, 7, 14] {
        if map_id != 0 {
            player.map_id = MapId(map_id);
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut network,
                &nro_services::encode_clear_map(),
            );
            let packet = nro_services::encode_map_info(&catalog, data, &player)
                .unwrap()
                .with_wide_numbers(true, true)
                .with_extended_item_options(true);
            dispatch_server_message(&mut state, &mut assets, &mut network, &packet);
        }
        assert!(state.map.is_loading);
        let template = nro_services::encode_map_template(data, map_id as u8).unwrap();
        dispatch_server_message(&mut state, &mut assets, &mut network, &template);
        assert!(!state.map.is_loading, "map={map_id}, logs={:?}", state.logs);
        assert!(state.pending_map_info.is_none());
        assert_eq!(state.screen, ScreenMode::Game);
        for _ in 0..120 {
            step_movement(&mut state, &mut network, MovementInput::default(), 0.01);
        }
        assert_eq!(
            state.player.motion.phase,
            cuongbro_client_rust::movement::MotionPhase::Standing,
            "map={map_id}"
        );
        assert_eq!(state.player.y % 24, 0);
        assert_ne!(
            state
                .map
                .tile_type_at_pixel(i32::from(state.player.x), i32::from(state.player.y))
                & cuongbro_client_rust::state::T_TOP,
            0
        );
        assert_eq!(
            assets.load_local_tile_map_data(i32::from(map_id)).unwrap()[..2],
            [52, 24]
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn live_tcp_encrypted_session_roundtrip_with_nro_network_server() {
    use cuongbro_client_rust::{
        network::NetworkEvent,
        protocol::{build_login, build_move, build_zone_chat},
    };
    use nro_network::SessionIo;
    use nro_protocol::Command;
    use std::{
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };

    let data_dir = Path::new("../server/data");
    if !data_dir.is_dir() {
        return;
    }
    let catalog = GameCatalog::from_nosql_dir(data_dir).unwrap();
    let player = sample_player();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server_thread = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut session = SessionIo::new(stream, 8 * 1024 * 1024);

        // 1. Plain -27 handshake from client
        let hs = session.read_client_message().unwrap();
        assert_eq!(hs.command, Command::HANDSHAKE.0);
        session.complete_handshake().unwrap();

        // 2. Encrypted -29 sub 2 client profile
        let profile = session.read_client_message().unwrap();
        assert_eq!(profile.command, -29);
        assert_eq!(profile.payload.first(), Some(&2));

        // 3. Encrypted -29 sub 0 login request
        let login = session.read_client_message().unwrap();
        assert_eq!(login.command, -29);
        assert_eq!(login.payload.first(), Some(&0));

        // 4. Send bootstrap + client ready over encrypted TCP wire (including 24-bit extended frames)
        for pkt in encode_login_bootstrap(&catalog, data_dir).unwrap() {
            let pkt = pkt
                .with_wide_numbers(true, true)
                .with_extended_item_options(true);
            session.write_server_message(&pkt).unwrap();
        }
        let data_pkt = encode_data_update(data_dir).unwrap();
        session.write_server_message(&data_pkt).unwrap();
        let map_pkt = encode_map_update(&catalog).unwrap();
        session.write_server_message(&map_pkt).unwrap();
        let skill_pkt = encode_skill_update(&catalog).unwrap();
        session.write_server_message(&skill_pkt).unwrap();
        for item_pkt in encode_item_updates(&catalog).unwrap() {
            let item_pkt = item_pkt.with_extended_item_options(true);
            session.write_server_message(&item_pkt).unwrap();
        }
        for pkt in encode_client_ready_with_items(&catalog, data_dir, &player, 237, &[]).unwrap() {
            let pkt = pkt
                .with_wide_numbers(true, true)
                .with_extended_item_options(true);
            session.write_server_message(&pkt).unwrap();
        }

        // 5. Read encrypted client gameplay commands (finish_update / move / chat)
        let mut saw_move = false;
        let mut saw_chat = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && (!saw_move || !saw_chat) {
            let msg = session.read_client_message().unwrap();
            assert!(msg.command != -29 || msg.payload.first() != Some(&0));
            if msg.command == -7 {
                saw_move = true;
            } else if msg.command == 44 {
                saw_chat = true;
                let reply = encode_zone_chat(PlayerId(77), "Server nhận được chat!").unwrap();
                session.write_server_message(&reply).unwrap();
            }
        }
        assert!(saw_move && saw_chat);
    });

    let mut assets = AssetStore::discover(2);
    let mut state = GameState::new("127.0.0.1".to_owned(), addr.port());
    let mut net = NetworkSession::new();
    net.connect("127.0.0.1", addr.port(), 1024, 600, 2);
    assert!(net.send(build_login("testuser", "testpass", 0).unwrap()));

    let mut handshake_seen = false;
    let mut gameplay_sent = false;
    let mut got_chat_reply = false;
    let deadline = Instant::now() + Duration::from_secs(10);

    while Instant::now() < deadline && !got_chat_reply {
        for evt in net.poll_events() {
            match evt {
                NetworkEvent::HandshakeComplete(_) => {
                    handshake_seen = true;
                }
                NetworkEvent::Message(msg) => {
                    dispatch_server_message(&mut state, &mut assets, &mut net, &msg);
                    if state.screen == ScreenMode::Game && !gameplay_sent {
                        gameplay_sent = true;
                        net.send(build_move(210, 336, false, true));
                        net.send(build_zone_chat("Test TCP Rust Client").unwrap());
                    }
                    if state
                        .player
                        .chat
                        .as_ref()
                        .is_some_and(|c| c.text == "Server nhận được chat!")
                    {
                        got_chat_reply = true;
                    }
                }
                NetworkEvent::Error(err) => panic!("network error: {err}"),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(10));
    }

    assert!(handshake_seen);
    assert_eq!(state.screen, ScreenMode::Game);
    assert!(got_chat_reply);
    net.close();
    server_thread.join().unwrap();
}

#[test]
fn wide_stats_matches_csharp_roslyn_oracle() {
    use cuongbro_client_rust::state::{bar_pixels, format_number_vi, format_wide_compact};

    let oracle_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tools")
        .join("csharp-oracle")
        .join("wide_stats_oracle_output.txt");
    let raw = std::fs::read_to_string(&oracle_path)
        .expect("Roslyn C# oracle output file must exist for differential check");
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let mut checked = 0usize;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let parts: Vec<&str> = line.split('|').collect();
        match parts.as_slice() {
            ["EXACT", value, expected] => {
                let v: i64 = value.parse().unwrap();
                assert_eq!(format_number_vi(v), *expected, "FormatExact({v})");
                checked += 1;
            }
            ["COMPACT", value, suffix, expected] => {
                let v: i64 = value.parse().unwrap();
                assert_eq!(
                    format_wide_compact(v, suffix),
                    *expected,
                    "FormatCompact({v}, {suffix:?})"
                );
                checked += 1;
            }
            ["BAR", cur, max, width, expected] => {
                let cur: f64 = cur.parse().unwrap();
                let max: f64 = max.parse().unwrap();
                let width: i32 = width.parse().unwrap();
                let expected: i32 = expected.parse().unwrap();
                assert_eq!(
                    bar_pixels(cur, max, width),
                    expected,
                    "BarPixels({cur}, {max}, {width})"
                );
                checked += 1;
            }
            other => panic!("unexpected oracle row: {other:?}"),
        }
    }
    assert_eq!(checked, 67);
}

#[test]
fn pet_packets_decode_real_server_pet_information_and_preserve_on_malformed() {
    use cuongbro_client_rust::protocol::{build_pet_info, build_pet_status};
    use cuongbro_client_rust::state::PetSkillSlot;
    use nro_domain::{LearnedSkill, PetSnapshot, PointCalculationState, SkillTemplateId};
    use nro_protocol::Message;

    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    let mut player = sample_player();
    let pet = PetSnapshot {
        type_pet: 0,
        gender: 2,
        name: "Đệ tử".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 2,
        limit_power: 0,
        power: 1_500_000_000,
        potential: 250_000,
        stamina: 850,
        max_stamina: 1000,
        base_hp: 200_000,
        base_mp: 150_000,
        base_damage: 12_000,
        base_defense: 500,
        base_critical: 5,
        point_state: PointCalculationState::default(),
        hp: 180_000,
        mp: 140_000,
        equipment: Vec::new(),
        equipment_capacity: 7,
        equipment_slot_created_at_ms: Vec::new(),
        skills: vec![
            LearnedSkill {
                template_id: SkillTemplateId(0),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            },
            LearnedSkill {
                template_id: SkillTemplateId(-1),
                point: 0,
                last_used_at_ms: 0,
                current_level: 0,
            },
        ],
    };
    player.pet = Some(pet);

    let packets = nro_services::encode_pet_information(&catalog, &player, 237)
        .expect("server must encode pet information");
    assert_eq!(packets.len(), 2);

    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    for packet in packets {
        let wide = packet
            .with_wide_numbers(true, true)
            .with_extended_item_options(true);
        dispatch_server_message(&mut state, &mut assets, &mut net, &wide);
    }

    assert!(state.player.have_pet);
    assert!(state.pet.loaded);
    assert_eq!(state.pet.name, "Đệ tử");
    assert_eq!(state.pet.power, 1_500_000_000);
    assert_eq!(state.pet.potential, 250_000);
    assert_eq!(state.pet.base_hp, 200_000);
    assert_eq!(state.pet.base_mp, 150_000);
    assert_eq!(state.pet.base_damage, 12_000);
    assert_eq!(state.pet.base_defense, 500);
    assert_eq!(state.pet.base_critical, 5);
    assert_eq!(state.pet.hp, 180_000);
    assert_eq!(state.pet.mp, 140_000);
    assert_eq!(state.pet.status, 2);
    assert_eq!(state.pet.stamina, 850);
    assert_eq!(state.pet.max_stamina, 1000);
    assert_eq!(state.pet.skills.len(), 4);
    assert!(matches!(state.pet.skills[0], PetSkillSlot::Learned { .. }));
    assert!(matches!(state.pet.skills[1], PetSkillSlot::Locked { .. }));

    // Real server detailed stats for pet (cmd 111, subject = 1).
    let pet_details = nro_services::encode_detailed_stats(&player, true, 0).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &pet_details);
    let pet_stats = state.detailed_stats[1].as_ref().unwrap();
    assert!(pet_stats.available);
    assert!(!pet_stats.rows.is_empty());

    // Truncated -107 mode 2 packet must not corrupt existing valid pet state.
    let truncated = Message::new(-107, vec![2, 0, 1]);
    dispatch_server_message(&mut state, &mut assets, &mut net, &truncated);
    assert!(state.pet.loaded);
    assert_eq!(state.pet.name, "Đệ tử");
    assert_eq!(state.pet.power, 1_500_000_000);

    // Outgoing pet requests match C# Service.cs (-107 empty, -108 status byte).
    assert_eq!(build_pet_info(), Message::new(-107, Vec::new()));
    assert_eq!(build_pet_status(4), Message::new(-108, vec![4]));

    // Mode 0 clears pet ownership and snapshot.
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &Message::new(-107, vec![0]),
    );
    assert!(!state.player.have_pet);
    assert!(!state.pet.loaded);

    // Outgoing pet stat increase (-30 sub 18) decodes cleanly on server.
    let pet_up = cuongbro_client_rust::protocol::build_increase_pet_point(2, 10);
    assert_eq!(
        nro_services::decode_request(pet_up).unwrap(),
        nro_services::ClientRequest::IncreasePetPoint {
            stat_type: 2,
            point: 10,
        }
    );
}

#[test]
fn shop_sale_request_and_confirmation_match_server_protocol() {
    use cuongbro_client_rust::protocol::build_sale_item;
    use nro_protocol::MessageWriter;

    let ask = build_sale_item(0, 1, 3);
    assert_eq!(
        nro_services::decode_request(ask).unwrap(),
        nro_services::ClientRequest::SellItem {
            action: 0,
            container: 1,
            slot: 3,
        }
    );
    let confirm = build_sale_item(1, 1, 3);
    assert_eq!(
        nro_services::decode_request(confirm).unwrap(),
        nro_services::ClientRequest::SellItem {
            action: 1,
            container: 1,
            slot: 3,
        }
    );

    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    let mut w = MessageWriter::new();
    w.write_i8(1);
    w.write_i16(3);
    w.write_utf("Bạn có muốn bán với giá 5.000 vàng?").unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &w.into_message(7));
    let pending = state.pending_sale.as_ref().unwrap();
    assert_eq!(pending.item_type, 1);
    assert_eq!(pending.slot, 3);
    assert_eq!(pending.info, "Bạn có muốn bán với giá 5.000 vàng?");

    // Malformed cmd 7 preserves existing pending_sale.
    let bad = nro_protocol::Message::new(7, vec![1]);
    dispatch_server_message(&mut state, &mut assets, &mut net, &bad);
    assert_eq!(state.pending_sale.as_ref().unwrap().slot, 3);
}

#[test]
fn clan_packets_decode_real_server_messages_and_roundtrip_requests() {
    use cuongbro_client_rust::protocol::{
        build_clan_ask_join, build_clan_ask_pea, build_clan_donate, build_clan_invite,
        build_clan_join_decision, build_clan_leave, build_clan_member_list, build_request_clan,
        build_search_clan,
    };

    // Outgoing clan requests match nro-services server decoders byte-for-byte.
    assert_eq!(
        nro_services::decode_request(build_search_clan("Rồng").unwrap()).unwrap(),
        nro_services::ClientRequest::ClanList {
            search: "Rồng".to_owned(),
        }
    );
    assert_eq!(
        nro_services::decode_request(build_clan_member_list(42)).unwrap(),
        nro_services::ClientRequest::ClanMemberList { clan_id: 42 }
    );
    assert_eq!(
        nro_services::decode_request(build_request_clan(-1)).unwrap(),
        nro_services::ClientRequest::MyClan
    );
    assert_eq!(
        nro_services::decode_request(build_clan_ask_pea()).unwrap(),
        nro_services::ClientRequest::ClanAskForPea
    );
    assert_eq!(
        nro_services::decode_request(build_clan_ask_join(42)).unwrap(),
        nro_services::ClientRequest::ClanAskForJoin { clan_id: 42 }
    );
    assert_eq!(
        nro_services::decode_request(build_clan_donate(99)).unwrap(),
        nro_services::ClientRequest::ClanDonate { message_id: 99 }
    );
    assert_eq!(
        nro_services::decode_request(build_clan_join_decision(123, 0)).unwrap(),
        nro_services::ClientRequest::ClanJoinDecision {
            message_id: 123,
            action: 0,
        }
    );
    assert_eq!(
        nro_services::decode_request(build_clan_leave()).unwrap(),
        nro_services::ClientRequest::LeaveClan
    );
    assert_eq!(
        nro_services::decode_request(build_clan_invite(1, 0, 42, 777)).unwrap(),
        nro_services::ClientRequest::ClanAcceptInvite { clan_id: 42 }
    );

    // Incoming real server clan packets decode into GameState.
    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    let empty = nro_services::encode_empty_clan_list();
    dispatch_server_message(&mut state, &mut assets, &mut net, &empty);
    assert!(state.clan.search_results.is_empty());
    assert!(state.clan.search_report.is_some());

    let invite = nro_services::encode_clan_invite("SưPhụ", "Rồng", 42).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &invite);
    let inv = state.clan.pending_invite.as_ref().unwrap();
    assert_eq!(inv.clan_id, 42);
    assert_eq!(inv.code, 758_435);
    assert!(inv.text.contains("Rồng"));

    let no_clan = nro_services::encode_no_clan();
    dispatch_server_message(&mut state, &mut assets, &mut net, &no_clan);
    assert_eq!(state.player.clan_id, -1);
    assert!(state.clan.my_clan.is_none());
}

#[test]
fn trade_two_clients_exchange_gold_and_a_stack_with_server_packets() {
    use cuongbro_client_rust::{
        fleet_automation::{
            AutoTradeFilter, start_auto_trade_receive, start_auto_trade_send, tick_wave2_automation,
        },
        state::{ItemTemplate, RemotePlayer},
    };
    use nro_services::{ClientRequest, TradeOffer, TradeRequest};
    use std::time::{Duration, Instant};

    let catalog = GameCatalog::from_nosql_dir(Path::new("../server/data")).unwrap();
    let mut players = [sample_player(), sample_player()];
    players[1].id = PlayerId(78);
    players[1].name = "Receiver".to_owned();
    players[0].gold = 3_500_000_000;
    players[1].gold = 100;
    players[1].inventory.clear();
    players[0].inventory = vec![ItemStack {
        slot: 2,
        template_id: ItemTemplateId(194),
        quantity: 5,
        options: vec![ItemOption {
            option_id: 86,
            param: 1,
        }],
        created_at_ms: 10,
    }];
    players[0].inventory_slot_created_at_ms[2] = 10;
    let mut clients = players.each_ref().map(|p| {
        let mut state = GameState::new("offline".into(), 14445);
        state.screen = ScreenMode::Game;
        state.map.map_id = 0;
        state.map.zone_id = 0;
        state.map.is_loading = false;
        state.player.id = p.id.0 as i32;
        state.item_templates.insert(
            194,
            ItemTemplate {
                id: 194,
                item_type: catalog.items[&ItemTemplateId(194)].item_type as i8,
                ..Default::default()
            },
        );
        let (net, rx) = NetworkSession::local();
        (state, net, rx)
    });
    let mut assets = AssetStore::discover(2);
    let mut deliver = |i: usize, packet: nro_protocol::Message| {
        let (state, net, _) = &mut clients[i];
        let wire = packet
            .with_extended_item_options(true)
            .with_wide_numbers(true, true);
        dispatch_server_message(state, &mut assets, net, &wire);
    };
    for (i, player) in players.iter().enumerate() {
        deliver(i, nro_services::encode_item_bag_update(&catalog, player).unwrap());
        deliver(i, nro_services::encode_currency(player, 237));
    }
    clients[0].0.remote_players.insert(
        78,
        RemotePlayer {
            id: 78,
            name: "Receiver".into(),
            ..Default::default()
        },
    );
    start_auto_trade_receive(&mut clients[1].0, 0, 0);
    start_auto_trade_send(
        &mut clients[0].0,
        "Receiver".into(),
        Some(78),
        0,
        0,
        AutoTradeFilter {
            include_gold: true,
            keep_gold: 500_000_000,
            custom_template_ids: vec![194],
            ..Default::default()
        },
        false,
    );
    let mut offers = [TradeOffer::default(), TradeOffer::default()];
    let mut accepted = [false; 2];
    for _ in 0..16 {
        for i in 0..2 {
            let other = 1 - i;
            let (state, net, rx) = &mut clients[i];
            state.mod_config.auto_trade_task.as_mut().unwrap().last_step =
                Instant::now() - Duration::from_secs(1);
            tick_wave2_automation(state, net);
            let sent: Vec<_> = rx.try_iter().filter(|m| m.command == -86).collect();
            for packet in sent {
                let ClientRequest::Trade(action) =
                    nro_services::decode_request_with_economy(packet, true).unwrap()
                else {
                    panic!("expected a trade request")
                };
                let mut deliver = |to: usize, msg: nro_protocol::Message| {
                    let (s, n, _) = &mut clients[to];
                    let wire = msg.with_extended_item_options(true).with_wide_numbers(true, true);
                    dispatch_server_message(s, &mut assets, n, &wire);
                };
                match action {
                    TradeRequest::Invite { player_id } => {
                        assert_eq!((i, player_id), (0, 78));
                        deliver(other, nro_services::encode_trade_invite(players[i].id));
                    }
                    TradeRequest::AcceptInvite { player_id } => {
                        assert_eq!((i, player_id), (1, 77));
                        deliver(other, nro_services::encode_trade_open(players[i].id));
                        deliver(i, nro_services::encode_trade_open(players[other].id));
                    }
                    TradeRequest::AddOffer { slot: -1, quantity } => offers[i].gold = quantity,
                    TradeRequest::AddOffer { slot, quantity } => {
                        let item = nro_services::prepare_trade_item(
                            &catalog,
                            &players[i],
                            slot as usize,
                            quantity,
                        )
                        .unwrap();
                        offers[i].add_item(item).unwrap();
                    }
                    TradeRequest::Lock => deliver(other, nro_services::encode_trade_locked(&offers[i])),
                    TradeRequest::Accept => {
                        assert!(!accepted[i]);
                        accepted[i] = true;
                    }
                    TradeRequest::Cancel => panic!("unexpected trade cancellation"),
                }
            }
        }
        if accepted == [true; 2] {
            break;
        }
    }
    assert_eq!(accepted, [true; 2]);
    assert_eq!(clients[1].0.trade.partner_gold, 3_000_000_000);
    assert_eq!(clients[1].0.trade.partner_items[0].quantity, 5);
    let [left, right] = &mut players;
    nro_services::execute_player_trade(&catalog, left, &offers[0], right, &offers[1]).unwrap();
    for ((state, net, _), player) in clients.iter_mut().zip(&players) {
        for packet in [
            nro_services::encode_item_bag_update(&catalog, player).unwrap(),
            nro_services::encode_currency(player, 237),
            nro_services::encode_trade_close(),
        ] {
            let wire = packet
                .with_extended_item_options(true)
                .with_wide_numbers(true, true);
            dispatch_server_message(state, &mut assets, net, &wire);
        }
        assert_eq!(state.active_panel, ActivePanel::None);
        assert!(state.trade.partner_id.is_none());
    }
    assert_eq!(clients[0].0.player.gold, 500_000_000);
    assert_eq!(clients[1].0.player.gold, 3_000_000_100);
    assert!(clients[0].0.player.inventory.iter().flatten().next().is_none());
    let received = clients[1].0.player.inventory[0].as_ref().unwrap();
    assert_eq!((received.template_id, received.quantity), (194, 5));
}

#[test]
fn trade_friend_and_enemy_packets_match_server_protocol() {
    use cuongbro_client_rust::protocol::{build_enemy, build_friend, build_trade};
    use nro_services::{EnemyRequest, FriendRequest, TradeRequest};

    // Trade requests match nro-services decoders.
    assert_eq!(
        nro_services::decode_request(build_trade(0, 42, -1, 0)).unwrap(),
        nro_services::ClientRequest::Trade(TradeRequest::Invite { player_id: 42 })
    );
    assert_eq!(
        nro_services::decode_request(build_trade(1, 42, -1, 0)).unwrap(),
        nro_services::ClientRequest::Trade(TradeRequest::AcceptInvite { player_id: 42 })
    );
    assert_eq!(
        nro_services::decode_request(build_trade(5, -1, -1, 0)).unwrap(),
        nro_services::ClientRequest::Trade(TradeRequest::Lock)
    );
    assert_eq!(
        nro_services::decode_request(build_trade(7, -1, -1, 0)).unwrap(),
        nro_services::ClientRequest::Trade(TradeRequest::Accept)
    );
    assert_eq!(
        nro_services::decode_request(build_trade(3, -1, -1, 0)).unwrap(),
        nro_services::ClientRequest::Trade(TradeRequest::Cancel)
    );

    // Friend & Enemy requests match nro-services decoders.
    assert_eq!(
        nro_services::decode_request(build_friend(0, -1)).unwrap(),
        nro_services::ClientRequest::Friend(FriendRequest::OpenList)
    );
    assert_eq!(
        nro_services::decode_request(build_friend(2, 55)).unwrap(),
        nro_services::ClientRequest::Friend(FriendRequest::RemoveFriend {
            target_id: PlayerId(55)
        })
    );
    assert_eq!(
        nro_services::decode_request(build_enemy(0, -1)).unwrap(),
        nro_services::ClientRequest::Enemy(EnemyRequest::OpenList)
    );
    assert_eq!(
        nro_services::decode_request(build_enemy(2, 66)).unwrap(),
        nro_services::ClientRequest::Enemy(EnemyRequest::RemoveEnemy {
            target_id: PlayerId(66)
        })
    );

    // Incoming real server trade / friend / enemy packets decode cleanly.
    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();
    let player = sample_player();

    let invite = nro_services::encode_trade_invite(PlayerId(42));
    dispatch_server_message(&mut state, &mut assets, &mut net, &invite);
    assert_eq!(state.trade.pending_invite_from, Some(42));
    assert_eq!(state.active_panel, ActivePanel::None);
    assert_eq!(state.trade.partner_id, None);

    let open = nro_services::encode_trade_open(PlayerId(42));
    dispatch_server_message(&mut state, &mut assets, &mut net, &open);
    assert_eq!(state.trade.partner_id, Some(42));
    assert_eq!(state.trade.pending_invite_from, None);
    assert_eq!(state.active_panel, ActivePanel::Trade);

    let offer = nro_services::TradeOffer {
        gold: 3_500_000_000,
        items: vec![nro_services::TradeOfferedItem {
            slot: 4,
            template_id: ItemTemplateId(457),
            quantity: 9_999,
            options: vec![ItemOption { option_id: 47, param: 15 }],
            created_at_ms: 0,
        }],
    };
    let locked = nro_services::encode_trade_locked(&offer)
        .with_extended_item_options(true)
        .with_wide_numbers(true, true);
    dispatch_server_message(&mut state, &mut assets, &mut net, &locked);
    assert!(state.trade.partner_locked);
    assert_eq!(state.trade.partner_gold, offer.gold);
    assert_eq!(state.trade.partner_items.len(), 1);
    let item = &state.trade.partner_items[0];
    assert_eq!((item.template_id, item.quantity), (457, 9_999));
    assert_eq!((item.options[0].option_id, item.options[0].param), (47, 15));

    let close = nro_services::encode_trade_close();
    dispatch_server_message(&mut state, &mut assets, &mut net, &close);
    assert_eq!(state.trade.partner_id, None);
    assert!(!state.trade.partner_locked);
    assert!(state.trade.partner_items.is_empty());
    assert_eq!(state.active_panel, ActivePanel::None);

    let friends_empty = nro_services::encode_friend_list(&player, |_| None).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &friends_empty);
    assert_eq!(state.active_panel, ActivePanel::Friends);
    assert!(state.friends.is_empty());

    let enemies_empty = nro_services::encode_enemy_list(&player, |_| None).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &enemies_empty);
    assert_eq!(state.active_panel, ActivePanel::Enemies);
    assert!(state.enemies.is_empty());
}

#[test]
fn capsule_map_achievements_clan_flags_and_consignment_match_server_protocol() {
    use cuongbro_client_rust::protocol::{
        build_choose_capsule_map, build_consignment_bump, build_consignment_buy,
        build_consignment_claim, build_consignment_list, build_consignment_page,
        build_get_clan_flags,
    };

    // Outgoing requests match nro-services decoders.
    assert_eq!(
        nro_services::decode_request(build_choose_capsule_map(2)).unwrap(),
        nro_services::ClientRequest::ChooseCapsuleMap { index: 2 }
    );
    assert_eq!(
        nro_services::decode_request(build_get_clan_flags(1, 0, "").unwrap()).unwrap(),
        nro_services::ClientRequest::CreateClanFlags
    );
    assert_eq!(
        nro_services::decode_request(build_get_clan_flags(2, 5, "BangChill").unwrap()).unwrap(),
        nro_services::ClientRequest::CreateClanAccept {
            img_id: 5,
            name: "BangChill".to_owned(),
        }
    );
    assert_eq!(
        nro_services::decode_request(build_consignment_page(1, 2)).unwrap(),
        nro_services::ClientRequest::ConsignmentPage { tab: 1, page: 2 }
    );
    assert_eq!(
        nro_services::decode_request(build_consignment_buy(77)).unwrap(),
        nro_services::ClientRequest::ConsignmentBuy { listing_id: 77 }
    );
    assert_eq!(
        nro_services::decode_request(build_consignment_claim(2, 77)).unwrap(),
        nro_services::ClientRequest::ConsignmentClaim {
            action: 2,
            listing_id: 77,
        }
    );
    assert_eq!(
        nro_services::decode_request(build_consignment_bump(77)).unwrap(),
        nro_services::ClientRequest::ConsignmentBump { listing_id: 77 }
    );
    let list_packet = build_consignment_list(3, 1, 50_000, 4);
    assert_eq!(list_packet.command, -100);

    // Incoming real server packets decode into GameState.
    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    let map0 = catalog.maps.get(&MapId(0)).unwrap();
    let map5 = catalog.maps.get(&MapId(5)).unwrap();
    let capsule = nro_services::encode_capsule_map_list(&[(map0, false), (map5, true)]).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &capsule);
    assert_eq!(state.active_panel, ActivePanel::CapsuleMap);
    assert_eq!(state.capsule_maps.len(), 2);
    assert_eq!(state.capsule_maps[0].map_name, map0.name);
    assert_eq!(
        state.capsule_maps[1].map_name,
        format!("Về chỗ cũ: {}", map5.name)
    );

    let ach = nro_services::encode_achievement_list(&[nro_services::AchievementEntry {
        info1: "Thợ săn quái".to_owned(),
        info2: "Tiêu diệt 100 quái".to_owned(),
        money: 10,
        is_finish: true,
        is_receive: false,
    }])
    .unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &ach);
    assert_eq!(state.active_panel, ActivePanel::Achievements);
    assert_eq!(state.achievements.len(), 1);
    assert!(state.achievements[0].finished);
    assert!(!state.achievements[0].received);
}

#[test]
fn consignment_page_and_radar_collection_match_real_server_packets() {
    use cuongbro_client_rust::protocol::{build_radar_open, build_radar_toggle};
    use nro_domain::RadarCard;
    use nro_services::{
        ConsignmentMarket, encode_consignment_page, encode_consignment_shop, radar,
    };

    assert_eq!(
        nro_services::decode_request(build_radar_open()).unwrap(),
        nro_services::ClientRequest::Radar { card_id: None }
    );
    assert_eq!(
        nro_services::decode_request(build_radar_toggle(1142)).unwrap(),
        nro_services::ClientRequest::Radar {
            card_id: Some(1142)
        }
    );

    let data = Path::new("../server/data");
    let catalog = GameCatalog::from_nosql_dir(data).unwrap();
    let player = sample_player();
    let market = ConsignmentMarket::default();

    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    let shop_msg = encode_consignment_shop(&catalog, &market, &player, 237)
        .unwrap()
        .with_wide_numbers(true, true)
        .with_extended_item_options(true);
    dispatch_server_message(&mut state, &mut assets, &mut net, &shop_msg);
    let shop = state.shop.as_ref().unwrap();
    assert_eq!(shop.shop_type, 2);
    assert_eq!(shop.tabs.len(), 5);

    let page_msg = encode_consignment_page(&catalog, &market, &player, 0, 0, 237)
        .unwrap()
        .with_wide_numbers(true, true)
        .with_extended_item_options(true);
    dispatch_server_message(&mut state, &mut assets, &mut net, &page_msg);
    assert_eq!(state.consignment_pages[0], 0);

    let radar_msg = radar::encode_radar_collection(&catalog, &player)
        .unwrap()
        .with_extended_item_options(true);
    dispatch_server_message(&mut state, &mut assets, &mut net, &radar_msg);
    assert_eq!(state.active_panel, ActivePanel::Radar);
    assert!(!state.radar_cards.is_empty());

    let first_id = state.radar_cards[0].id;
    let updates = radar::encode_radar_card_updates(&RadarCard {
        template_id: ItemTemplateId(first_id),
        amount: 3,
        max_amount: 10,
        level: 2,
        active: true,
        options: Vec::new(),
    });
    for msg in updates {
        dispatch_server_message(&mut state, &mut assets, &mut net, &msg);
    }
    let updated = state.radar_cards.iter().find(|c| c.id == first_id).unwrap();
    assert!(updated.active);
    assert_eq!(updated.level, 2);
    assert_eq!(updated.amount, 3);
    assert_eq!(updated.max_amount, 10);
}

#[test]
fn radar_menu_preserves_both_portraits_and_tracks_namec_toggle_and_aura_packets() {
    use cuongbro_client_rust::{
        protocol::build_radar_toggle, render::toggle_panel, state::RadarPortrait,
    };
    use nro_services::{ClientRequest, decode_request, encode_player_aura, radar};

    let catalog = GameCatalog::from_nosql_dir(Path::new("../server/data")).unwrap();
    let mut player = sample_player();
    let namec = &catalog.radars[&1142];
    player.radar_cards.push(nro_domain::RadarCard {
        template_id: ItemTemplateId(1142),
        level: 2,
        amount: 0,
        max_amount: namec.max as u8,
        active: false,
        options: vec![],
    });
    let mut state = GameState::new("offline".to_owned(), 14445);
    state.player.id = 77;
    let mut assets = AssetStore::standalone(2, "target/radar-parity");
    let (mut net, requests) = NetworkSession::local();
    toggle_panel(&mut state, &mut net, ActivePanel::Radar);
    assert_eq!(
        decode_request(requests.try_recv().unwrap()).unwrap(),
        ClientRequest::Radar { card_id: None }
    );
    let snapshot = radar::encode_radar_collection(&catalog, &player)
        .unwrap()
        .with_extended_item_options(true);
    dispatch_server_message(&mut state, &mut assets, &mut net, &snapshot);
    assert_eq!(state.radar_cards.len(), catalog.radars.len());
    let card = |id| state.radar_cards.iter().find(|c| c.id == id).unwrap();
    assert_eq!(card(830).portrait, RadarPortrait::Mob(3));
    assert_eq!(
        card(840).portrait,
        RadarPortrait::Character {
            head: 141,
            body: 142,
            leg: 143,
            bag: -1,
        }
    );
    assert!(!card(1142).active);
    for active in [true, false] {
        let ClientRequest::Radar { card_id: Some(id) } =
            decode_request(build_radar_toggle(1142)).unwrap()
        else {
            panic!("expected a radar toggle");
        };
        radar::toggle_radar_card(&catalog, &mut player, id, 1000).unwrap();
        for update in radar::encode_radar_card_updates(&player.radar_cards[0]) {
            dispatch_server_message(&mut state, &mut assets, &mut net, &update);
        }
        let aura = encode_player_aura(&catalog, &player);
        dispatch_server_message(&mut state, &mut assets, &mut net, &aura);
        assert_eq!(state.active_panel, ActivePanel::Radar);
        let updated = state.radar_cards.iter().find(|c| c.id == id).unwrap();
        assert_eq!(updated.active, active);
        assert_eq!(
            state.player.visuals.aura,
            if active { namec.aura_id } else { -1 }
        );
    }
}

#[test]
fn typed_input_combine_combat_flag_player_menu_and_chat_match_server_protocol() {
    use cuongbro_client_rust::protocol::{
        build_choose_combat_flag, build_combat_flag_menu, build_combine, build_global_chat,
        build_player_menu, build_private_chat, build_typed_input,
    };
    use nro_domain::NpcTemplateId;
    use nro_services::{
        InputFieldKind, encode_combat_flag_entity, encode_combat_flag_icon,
        encode_combat_flag_menu, encode_combine_fail, encode_combine_info, encode_combine_success,
        encode_input_form, encode_open_tab_combine, encode_player_menu,
    };

    // Outbound client requests match nro-services decoders.
    match nro_services::decode_request(build_typed_input(&["GIFTCODE1".to_owned()]).unwrap())
        .unwrap()
    {
        nro_services::ClientRequest::TypedInput(submission) => {
            assert_eq!(submission.values(), &["GIFTCODE1".to_owned()]);
        }
        other => panic!("unexpected typed input request: {other:?}"),
    }
    assert_eq!(
        nro_services::decode_request(build_combine(1, &[0, 2])).unwrap(),
        nro_services::ClientRequest::Combine {
            action: 1,
            item_indices: vec![0, 2],
        }
    );
    assert_eq!(
        nro_services::decode_request(build_combat_flag_menu()).unwrap(),
        nro_services::ClientRequest::OpenCombatFlagMenu
    );
    assert_eq!(
        nro_services::decode_request(build_choose_combat_flag(8)).unwrap(),
        nro_services::ClientRequest::ChooseCombatFlag { flag: 8 }
    );
    assert_eq!(
        nro_services::decode_request(build_player_menu(77)).unwrap(),
        nro_services::ClientRequest::PlayerMenu { player_id: 77 }
    );
    assert_eq!(
        nro_services::decode_request(build_global_chat("hello world").unwrap()).unwrap(),
        nro_services::ClientRequest::GlobalChat {
            text: "hello world".to_owned(),
        }
    );
    assert_eq!(
        nro_services::decode_request(build_private_chat(77, "chào bạn").unwrap()).unwrap(),
        nro_services::ClientRequest::PrivateChat {
            player_id: 77,
            text: "chào bạn".to_owned(),
        }
    );

    // Inbound real server packets decode cleanly into GameState.
    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    state.player.id = 45;
    let mut assets = AssetStore::discover(2);
    let (mut net, _rx) = NetworkSession::local();

    let form_msg = encode_input_form(
        "GiftCode",
        [
            ("Mã quà", InputFieldKind::Any),
            ("Số lượng", InputFieldKind::Numeric),
        ],
    )
    .unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &form_msg);
    let form = state.typed_input.as_ref().unwrap();
    assert_eq!(form.title, "GiftCode");
    assert_eq!(form.fields.len(), 2);
    assert_eq!(form.fields[1].kind, 0);

    let open_combine =
        encode_open_tab_combine("Chọn trang bị và đá", "Pha lê hóa", NpcTemplateId(21)).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &open_combine);
    assert_eq!(state.active_panel, ActivePanel::Combine);
    assert_eq!(state.combine.top_text, "Pha lê hóa");
    assert_eq!(state.combine.npc_id, 21);

    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &encode_combine_info(&[1, 3]).unwrap(),
    );
    assert_eq!(state.combine.selected_bag_slots, vec![1, 3]);
    dispatch_server_message(&mut state, &mut assets, &mut net, &encode_combine_success());
    assert!(state.combine.selected_bag_slots.is_empty());
    assert!(
        state
            .combine
            .last_result
            .as_deref()
            .unwrap()
            .contains("thành công")
    );
    dispatch_server_message(&mut state, &mut assets, &mut net, &encode_combine_fail());
    assert!(
        state
            .combine
            .last_result
            .as_deref()
            .unwrap()
            .contains("thất bại")
    );

    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &encode_combat_flag_menu(),
    );
    assert_eq!(state.active_panel, ActivePanel::CombatFlag);
    assert!(!state.combat_flags.is_empty());
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &encode_combat_flag_entity(PlayerId(45), 8),
    );
    assert_eq!(state.player.flag, 8);
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &encode_combat_flag_icon(8).unwrap(),
    );
    assert!(state.combat_flag_icons.contains_key(&8));

    let catalog = GameCatalog::from_nosql_dir(Path::new("../server/data")).unwrap();
    let other = sample_player();
    let menu_msg = encode_player_menu(&catalog, &other).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &menu_msg);
    assert_eq!(state.active_panel, ActivePanel::PlayerMenu);
    let menu = state.player_menu.as_ref().unwrap();
    assert_eq!(menu.player_id, other.id.0 as i32);
    assert_eq!(menu.power, other.power);

    // Mabư egg (-122 / -117), event bar (-115), and global/private chat (92).
    let egg = nro_services::encode_mabu_egg_status(
        nro_domain::MabuEggState {
            created_at_ms: 0,
            incubation_ms: 120_000,
        },
        30_000,
    );
    dispatch_server_message(&mut state, &mut assets, &mut net, &egg);
    assert_eq!(state.mabu_egg.as_ref().unwrap().remaining_seconds, 90);
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &nro_services::encode_mabu_egg_removed(),
    );
    assert!(state.mabu_egg.is_none());

    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &nro_services::encode_mabu_battle_points(45, 100),
    );
    let bar = state.event_bar.as_ref().unwrap();
    assert_eq!(bar.label, "TL");
    assert_eq!((bar.current, bar.maximum), (45, 100));

    let gchat = nro_services::encode_global_chat(&catalog, &other, "xin chao").unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &gchat);
    let last_chat = state.global_chat_feed.back().unwrap();
    assert!(!last_chat.is_private);
    assert_eq!(last_chat.text, "xin chao");

    let pchat = nro_services::encode_private_chat(&catalog, &other, "rieng tu", 237).unwrap();
    dispatch_server_message(&mut state, &mut assets, &mut net, &pchat);
    let last_priv = state.global_chat_feed.back().unwrap();
    assert!(last_priv.is_private);
    assert_eq!(last_priv.text, "rieng tu");

    // Bag drop item (-43 action 2) matches nro-services::decode_item_action.
    assert_eq!(
        nro_services::decode_request(cuongbro_client_rust::protocol::build_drop_bag_item(3))
            .unwrap(),
        nro_services::ClientRequest::UseBagItem {
            action: 2,
            container: 1,
            slot: 3,
            template_id: None,
        }
    );
}
