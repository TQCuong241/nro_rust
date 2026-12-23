use cuongbro_client_rust::{
    assets::AssetStore,
    controller::{dispatch_queued, dispatch_server_message},
    login::begin_character_creation,
    network::{NetworkEvent, NetworkSession},
    protocol::{build_confirm_npc, build_login, build_open_npc, build_registration},
    state::{GameState, ScreenMode},
    transport, xmap,
};
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn mongosh_eval(js: &str) {
    let out = Command::new("mongosh")
        .args([
            "--quiet",
            "--norc",
            "mongodb://127.0.0.1:27018/?directConnection=true&serverSelectionTimeoutMS=5000",
            "--eval",
            js,
        ])
        .output()
        .expect("run mongosh");
    if !out.status.success() {
        panic!(
            "mongosh failed: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if !text.trim().is_empty() {
        println!("[mongo] {}", text.trim());
    }
}

fn pump_until(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    timeout: Duration,
    mut tick_extra: impl FnMut(&mut GameState, &mut NetworkSession),
    mut cond: impl FnMut(&GameState) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        for ev in net.poll_events() {
            match ev {
                NetworkEvent::HandshakeComplete(_) => {
                    cuongbro_client_rust::resources::connected(state, assets, net);
                }
                NetworkEvent::Message(msg) => {
                    dispatch_server_message(state, assets, net, &msg);
                }
                NetworkEvent::Disconnected(reason) => {
                    panic!("unexpected disconnect: {reason}");
                }
                NetworkEvent::Error(err) => {
                    panic!("unexpected network error: {err}");
                }
                NetworkEvent::Connecting(_) | NetworkEvent::Connected(_) => {}
            }
        }
        dispatch_queued(state, assets, net);
        transport::tick(state, net);
        cuongbro_client_rust::login::update(state, net);
        tick_extra(state, net);
        if cond(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn connect_and_enter_game(
    username: &str,
    password: &str,
    register_first: bool,
    char_name: &str,
) -> (GameState, AssetStore, NetworkSession) {
    let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
    let mut assets = AssetStore::standalone(
        2,
        std::env::temp_dir().join("e2e-future-shared-cache"),
    );
    let mut net = NetworkSession::new();
    net.connect("127.0.0.1", 14445, 1024, 600, 2);

    // Wait for handshake + resource phase Ready
    let res_ok = pump_until(
        &mut state,
        &mut assets,
        &mut net,
        Duration::from_secs(20),
        |_, _| {},
        |s| s.resources.phase == cuongbro_client_rust::resources::ResourcePhase::Ready,
    );
    assert!(
        res_ok,
        "handshake/resource sync timed out: phase={:?} logs={:?}",
        state.resources.phase,
        state.logs.iter().rev().take(6).collect::<Vec<_>>()
    );

    if register_first {
        let fields = [
            "Test User".to_owned(),
            "01/01/2000".to_owned(),
            "VN".to_owned(),
            "001200000001".to_owned(),
            "01/01/2020".to_owned(),
            "VN".to_owned(),
            "0901234567".to_owned(),
            username.to_owned(),
            password.to_owned(),
        ];
        net.send(build_registration(&fields).unwrap());
        let _ = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(3),
            |_, _| {},
            |s| s.modal_notice.is_some(),
        );
        println!("[e2e] register notice={:?}", state.modal_notice);
        state.modal_notice = None;
    }

    state.username = username.to_owned();
    state.password = password.to_owned();
    net.send(build_login(username, password, 0).unwrap());

    let mut created = false;
    let entered = pump_until(
        &mut state,
        &mut assets,
        &mut net,
        Duration::from_secs(12),
        |s, n| {
            if s.screen == ScreenMode::CreateChar && !created {
                created = true;
                s.new_char_name = char_name.to_owned();
                s.new_char_gender = 0; // Earth
                s.new_char_hair = 0;
                begin_character_creation(s, n);
            }
        },
        |s| s.screen == ScreenMode::Game && !s.map.is_loading && s.map.tmw > 0,
    );
    assert!(
        entered,
        "failed to enter game: screen={:?} modal={:?} logs={:?}",
        state.screen,
        state.modal_notice,
        state.logs.iter().rev().take(8).collect::<Vec<_>>()
    );
    // Pump briefly for task packet & map names
    let _ = pump_until(
        &mut state,
        &mut assets,
        &mut net,
        Duration::from_millis(600),
        |_, _| {},
        |s| s.task.is_some() && !s.map_names.is_empty(),
    );
    println!(
        "[e2e] entered game as user={} char={} map={}({}) task={:?} npcs={:?}",
        username,
        state.player.name,
        state.map.map_id,
        xmap::map_name_for_id(&state, state.map.map_id),
        state.task.as_ref().map(|t| (t.task_id, t.index)),
        state
            .map
            .npcs
            .iter()
            .map(|n| n.template_id)
            .collect::<Vec<_>>()
    );
    (state, assets, net)
}

#[test]
#[ignore]
fn live_future_calick_and_xmap_end_to_end() {
    let username = "e2efuture99";
    let password = "Test12345";
    let char_name = "e2efuture99";
    // Pre-cleanup any leftover from prior run
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); const a = d.accounts.findOne({{username: '{username}'}}); if (a) {{ d.players.deleteMany({{account_id: a._id}}); d.accounts.deleteOne({{_id: a._id}}); print('cleaned old test account'); }} d.players.deleteMany({{name: '{char_name}'}});"
    ));

    // Step 0: Register & create character via live server
    let (state0, _assets0, mut net0) = connect_and_enter_game(username, password, true, char_name);
    let player_id = state0.player.id;
    net0.close();
    std::thread::sleep(Duration::from_millis(400));

    // =========================================================================
    // TEST 1: Task 21 on Map 27 (Rừng Bamboo) — Calick MUST BE HIDDEN & BLOCKED
    // =========================================================================
    println!("\n=== TEST 1: Task 21 on Map 27 — Calick hidden & Xmap blocked ===");
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); d.players.updateOne({{_id: {player_id}}}, {{$set: {{location: {{map_id: 27, zone_id: 0, x: 156, y: 192}}, main_task: {{id: 21, index: 0, count: 0, last_updated_at_ms: 0, java_code: 0}}}}}});"
    ));
    {
        let (mut state, mut assets, mut net) =
            connect_and_enter_game(username, password, false, char_name);
        assert_eq!(state.map.map_id, 27, "expected Map 27 Rừng Bamboo");
        assert_eq!(
            state.task.as_ref().map(|t| t.task_id),
            Some(21),
            "expected task 21"
        );
        let has_calick = state.map.npcs.iter().any(|n| n.template_id == 38);
        println!(
            "[test1] map=27 npcs={:?} has_calick={}",
            state
                .map
                .npcs
                .iter()
                .map(|n| n.template_id)
                .collect::<Vec<_>>(),
            has_calick
        );
        assert!(!has_calick, "FAIL: Calick (38) MUST NOT appear at task 21!");

        // Try forged open_npc(38)
        let toasts_before = state.info_toasts.len();
        net.send(build_open_npc(38));
        let got_reject = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(2),
            |_, _| {},
            |s| s.info_toasts.len() > toasts_before || s.npc_dialog.is_some(),
        );
        assert!(got_reject, "expected server rejection notice for open_npc(38)");
        assert!(
            state.npc_dialog.is_none(),
            "Calick dialog MUST NOT open at task 21"
        );
        println!(
            "[test1] open_npc(38) server reply toast={:?}",
            state.info_toasts.back().map(|t| t.0.as_str())
        );

        // Try Xmap to Map 102 at task 21 -> must abort immediately with toast
        let toasts_before = state.info_toasts.len();
        xmap::start_xmap(&mut state, &mut net, 102);
        assert!(
            state.mod_config.xmap_target.is_none(),
            "Xmap to Future MUST abort immediately at task 21"
        );
        assert!(state.info_toasts.len() > toasts_before);
        println!(
            "[test1] xmap(102) at task 21 toast={:?}",
            state.info_toasts.back().map(|t| t.0.as_str())
        );

        net.close();
        std::thread::sleep(Duration::from_millis(400));
    }

    // =========================================================================
    // TEST 2: Task 24.1 -> Calick visible -> Dialogue -> Travel -65/-105 -> Map 102 -> Map 92 -> Map 24
    // =========================================================================
    println!(
        "\n=== TEST 2: Task 24.1 -> Calick dialogue -> Future (102) -> Map 92 -> Past (24) ==="
    );
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); d.players.updateOne({{_id: {player_id}}}, {{$set: {{location: {{map_id: 27, zone_id: 0, x: 156, y: 192}}, main_task: {{id: 24, index: 1, count: 0, last_updated_at_ms: 0, java_code: 0}}}}}});"
    ));
    {
        let (mut state, mut assets, mut net) =
            connect_and_enter_game(username, password, false, char_name);
        assert_eq!(state.map.map_id, 27);
        assert_eq!(
            state.task.as_ref().map(|t| (t.task_id, t.index)),
            Some((24, 1))
        );
        let has_calick = state.map.npcs.iter().any(|n| n.template_id == 38);
        println!(
            "[test2] map=27 npcs={:?} has_calick={}",
            state
                .map
                .npcs
                .iter()
                .map(|n| n.template_id)
                .collect::<Vec<_>>(),
            has_calick
        );
        assert!(has_calick, "FAIL: Calick (38) MUST appear at task 24.1!");

        // First open_npc(38) at (24, 1) -> task dialogue & advances to (24, 2)
        net.send(build_open_npc(38));
        let advanced = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(3),
            |_, _| {},
            |s| s.task.as_ref().is_some_and(|t| (t.task_id, t.index) == (24, 2)),
        );
        assert!(
            advanced,
            "talking to Calick at 24.1 must advance task to 24.2 (got {:?})",
            state.task.as_ref().map(|t| (t.task_id, t.index))
        );
        println!("[test2] Task advanced 24.1 -> 24.2 cleanly!");
        state.npc_dialog = None;

        // Second open_npc(38) -> opens Calick menu
        net.send(build_open_npc(38));
        let menu_open = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(3),
            |_, _| {},
            |s| s.npc_dialog.as_ref().is_some_and(|d| d.npc_id == 38 && !d.options.is_empty()),
        );
        assert!(menu_open, "Calick menu failed to open");
        let opts = state.npc_dialog.as_ref().unwrap().options.clone();
        println!("[test2] Calick menu options={opts:?}");
        assert!(opts.len() >= 2 && opts[1].contains("Tương lai"));

        // Confirm choice 1: "Đi đến Tương lai"
        net.send(build_confirm_npc(38, 1));
        let saw_time_transport = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(4),
            |_, _| {},
            |s| s.transport.time_transport.is_some(),
        );
        assert!(
            saw_time_transport,
            "Client MUST enter TimeTransportState upon receiving -105! (map={} lock={} ships={})",
            state.map.map_id,
            state.transport.lock_ticks,
            state.transport.ships.len()
        );
        println!(
            "[test2] TimeTransport active! type={} duration={:.2}s",
            state.transport.time_transport.as_ref().unwrap().transport_type,
            state.transport.time_transport.as_ref().unwrap().duration_secs
        );

        // Let client auto-complete (~2.6s) and arrive at Map 102!
        let arrived_102 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(6),
            |_, _| {},
            |s| s.map.map_id == 102 && !s.map.is_loading && s.transport.time_transport.is_none(),
        );
        assert!(
            arrived_102,
            "Failed to arrive at Map 102! cur_map={} loading={} tt={:?} toasts={:?}",
            state.map.map_id,
            state.map.is_loading,
            state.transport.time_transport,
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        let npcs_102: Vec<u8> = state.map.npcs.iter().map(|n| n.template_id).collect();
        println!(
            "[test2] ARRIVED at Map 102 ({})! pos=({},{}) npcs={:?} waypoints={:?}",
            xmap::map_name_for_id(&state, state.map.map_id),
            state.player.x,
            state.player.y,
            npcs_102,
            state.map.waypoints.iter().map(|w| &w.name).collect::<Vec<_>>()
        );
        assert!(npcs_102.contains(&37), "Map 102 must have Bunma (37)");
        assert!(npcs_102.contains(&38), "Map 102 must have Calick (38)");

        // Let landing ship settle (~60 ticks) so controls unlock
        for _ in 0..60 {
            transport::tick(&mut state, &mut net);
            dispatch_queued(&mut state, &mut assets, &mut net);
        }
        assert!(
            !state.transport.blocks_actor(state.player.id, true),
            "Player must NOT remain blocked after arriving at Map 102!"
        );

        // Open Bunma (37) on Map 102
        net.send(build_open_npc(37));
        let bunma_ok = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(3),
            |_, _| {},
            |s| s.npc_dialog.as_ref().is_some_and(|d| d.npc_id == 37),
        );
        assert!(bunma_ok, "Bunma (37) on Map 102 failed to open menu");
        println!(
            "[test2] Bunma (37) menu options={:?}",
            state.npc_dialog.as_ref().unwrap().options
        );
        state.npc_dialog = None;

        // Walk through waypoint from 102 -> 92 (Thành phố phía đông)
        let wp92 = state
            .map
            .waypoints
            .first()
            .cloned()
            .expect("Map 102 waypoint to 92");
        let (wx, wy) = xmap::waypoint_teleport_pos(&wp92, state.map.pixel_width().max(1));
        xmap::fast_move_char(&mut state, &mut net, wx, wy);
        cuongbro_client_rust::map_transition::request(&mut state, &mut net, Some(&wp92));
        let arrived_92 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(4),
            |_, _| {},
            |s| s.map.map_id == 92 && !s.map.is_loading,
        );
        assert!(arrived_92, "Failed to enter Map 92 from Map 102!");
        println!(
            "[test2] Entered Map 92 ({})! mobs={} waypoints={:?}",
            xmap::map_name_for_id(&state, state.map.map_id),
            state.map.mobs.len(),
            state.map.waypoints.iter().map(|w| &w.name).collect::<Vec<_>>()
        );
        assert!(!state.map.mobs.is_empty(), "Map 92 must have mobs");

        // Walk back 92 -> 102
        let wp102 = state
            .map
            .waypoints
            .iter()
            .find(|w| w.name.contains("Bunma"))
            .cloned()
            .expect("Map 92 waypoint back to 102");
        let (wx, wy) = xmap::waypoint_teleport_pos(&wp102, state.map.pixel_width().max(1));
        xmap::fast_move_char(&mut state, &mut net, wx, wy);
        cuongbro_client_rust::map_transition::request(&mut state, &mut net, Some(&wp102));
        let back_102 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(4),
            |_, _| {},
            |s| s.map.map_id == 102 && !s.map.is_loading,
        );
        assert!(back_102, "Failed to return to Map 102 from Map 92");

        // Talk to Calick (38) on Map 102 -> choose 1 "Quay về Quá khứ" -> Map 24
        net.send(build_open_npc(38));
        let past_menu = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(3),
            |_, _| {},
            |s| s.npc_dialog.as_ref().is_some_and(|d| d.npc_id == 38),
        );
        assert!(past_menu, "Calick (38) menu on Map 102 failed to open");
        println!(
            "[test2] Calick on 102 options={:?}",
            state.npc_dialog.as_ref().unwrap().options
        );
        net.send(build_confirm_npc(38, 1));
        let arrived_24 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(4),
            |_, _| {},
            |s| s.map.map_id == 24 && !s.map.is_loading,
        );
        assert!(
            arrived_24,
            "Failed to return to Past Map 24! cur_map={}",
            state.map.map_id
        );
        println!(
            "[test2] Returned cleanly to Map 24 ({})!",
            xmap::map_name_for_id(&state, state.map.map_id)
        );

        net.close();
        std::thread::sleep(Duration::from_millis(400));
    }

    // =========================================================================
    // TEST 3: LIVE Xmap from Map 5 (Đảo Kamê) -> Map 102 (Nhà Bunma) at Task 24.3
    // =========================================================================
    println!("\n=== TEST 3: Live Xmap Map 5 (Đảo Kamê) -> Map 102 (Nhà Bunma) at Task 24.3 ===");
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); d.players.updateOne({{_id: {player_id}}}, {{$set: {{hp: 5000000, max_hp: 5000000, 'stats.hp': 5000000, 'stats.max_hp': 5000000, 'stats.base_hp': 5000000, location: {{map_id: 5, zone_id: 0, x: 450, y: 336}}, main_task: {{id: 24, index: 3, count: 0, last_updated_at_ms: 0, java_code: 0}}}}}});"
    ));
    {
        let (mut state, mut assets, mut net) =
            connect_and_enter_game(username, password, false, char_name);
        assert_eq!(state.map.map_id, 5);
        xmap::start_xmap(&mut state, &mut net, 102);
        let mut last_map = state.map.map_id;
        let xmap_ok = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(18),
            |s, n| {
                if s.map.map_id != last_map {
                    println!(
                        "[test3] Xmap hopped: {} -> {} ({})",
                        last_map,
                        s.map.map_id,
                        xmap::map_name_for_id(s, s.map.map_id)
                    );
                    last_map = s.map.map_id;
                }
                xmap::tick_xmap(s, n);
            },
            |s| s.map.map_id == 102 && !s.map.is_loading && s.mod_config.xmap_target.is_none(),
        );
        assert!(
            xmap_ok,
            "Xmap 5 -> 102 FAILED! cur_map={} loading={} target={:?} path={:?} toasts={:?}",
            state.map.map_id,
            state.map.is_loading,
            state.mod_config.xmap_target,
            state.mod_config.xmap_path,
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        println!(
            "[test3] Xmap 5 -> 102 SUCCEEDED! final toast={:?}",
            state.info_toasts.back().map(|t| t.0.as_str())
        );

        // =====================================================================
        // TEST 4: Xmap across ALL Future maps (102 -> 92..100 -> 103) & back to 5
        // =====================================================================
        println!("\n=== TEST 4: Live Xmap 102 -> 103 (Võ đài Xên bọ hung) -> 5 (Đảo Kamê) ===");
        // Let landing ship on 102 settle first
        for _ in 0..60 {
            transport::tick(&mut state, &mut net);
            dispatch_queued(&mut state, &mut assets, &mut net);
        }
        xmap::start_xmap(&mut state, &mut net, 103);
        let mut last_map = state.map.map_id;
        let mut visited_future = vec![last_map];
        let to_103 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(28),
            |s, n| {
                if s.map.map_id != last_map {
                    println!(
                        "[test4] Forward hop: {} -> {} ({}) mobs={}",
                        last_map,
                        s.map.map_id,
                        xmap::map_name_for_id(s, s.map.map_id),
                        s.map.mobs.len()
                    );
                    last_map = s.map.map_id;
                    visited_future.push(last_map);
                }
                xmap::tick_xmap(s, n);
            },
            |s| s.map.map_id == 103 && !s.map.is_loading && s.mod_config.xmap_target.is_none(),
        );
        assert!(
            to_103,
            "Xmap 102 -> 103 FAILED! cur_map={} visited={visited_future:?} path={:?} toasts={:?}",
            state.map.map_id,
            state.mod_config.xmap_path,
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        assert_eq!(
            visited_future,
            vec![102, 92, 93, 94, 96, 97, 98, 99, 100, 103],
            "must traverse every Future map cleanly"
        );
        println!("[test4] Reached Map 103 (Võ đài Xên bọ hung) across all 10 Future maps!");

        // Return via Xmap from 103 -> 5 (Đảo Kamê) via Calick 102 -> 24 -> 2 -> 3 -> 4 -> 5
        xmap::start_xmap(&mut state, &mut net, 5);
        let mut last_map = state.map.map_id;
        let back_5 = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(32),
            |s, n| {
                if s.map.map_id != last_map {
                    println!(
                        "[test4] Return hop: {} -> {} ({})",
                        last_map,
                        s.map.map_id,
                        xmap::map_name_for_id(s, s.map.map_id)
                    );
                    last_map = s.map.map_id;
                }
                xmap::tick_xmap(s, n);
            },
            |s| s.map.map_id == 5 && !s.map.is_loading && s.mod_config.xmap_target.is_none(),
        );
        assert!(
            back_5,
            "Xmap 103 -> 5 FAILED! cur_map={} path={:?} toasts={:?}",
            state.map.map_id,
            state.mod_config.xmap_path,
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        println!("[test4] Returned cleanly via Xmap 103 -> 102 -> 24 -> ... -> 5 (Đảo Kamê)!");

        net.close();
        std::thread::sleep(Duration::from_millis(300));
    }

    // =========================================================================
    // TEST 5: LIVE Time Ring (Nhẫn thời gian, item 992) also uses -105!
    // =========================================================================
    println!("\n=== TEST 5: Live Time Ring (Nhẫn thời gian, -105) round-trip ===");
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); d.players.updateOne({{_id: {player_id}}}, {{$set: {{location: {{map_id: 5, zone_id: 0, x: 450, y: 336}}, main_task: {{id: 31, index: 1, count: 0, last_updated_at_ms: 0, java_code: 0}}, 'inventory.occupied': 1, 'inventory.items': [{{slot: 0, template_id: 992, quantity: 1, options: [], created_at_ms: 10}}]}}}});"
    ));
    {
        let (mut state, mut assets, mut net) =
            connect_and_enter_game(username, password, false, char_name);
        assert_eq!(state.map.map_id, 5);
        net.send(cuongbro_client_rust::protocol::build_use_bag_item(0));
        let saw_ring_tt = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(4),
            |_, _| {},
            |s| s.transport.time_transport.is_some(),
        );
        assert!(
            saw_ring_tt,
            "Time Ring did not trigger -105! toasts={:?}",
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        let ring_type = state.transport.time_transport.as_ref().unwrap().transport_type;
        println!("[test5] Time Ring -105 active! type={ring_type}");
        let arrived_ring = pump_until(
            &mut state,
            &mut assets,
            &mut net,
            Duration::from_secs(7),
            |_, _| {},
            |s| s.map.map_id != 5 && !s.map.is_loading && s.transport.time_transport.is_none(),
        );
        assert!(
            arrived_ring,
            "Time Ring did not complete transport! map={} tt={:?} toasts={:?}",
            state.map.map_id,
            state.transport.time_transport,
            state.info_toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
        );
        println!(
            "[test5] Time Ring arrived cleanly at Map {} ({})!",
            state.map.map_id,
            xmap::map_name_for_id(&state, state.map.map_id)
        );
        net.close();
        std::thread::sleep(Duration::from_millis(300));
    }

    // Cleanup temporary test character + account from MongoDB
    mongosh_eval(&format!(
        "const d = db.getSiblingDB('nrochill'); const p = d.players.findOne({{_id: {player_id}}}); if (p) {{ d.accounts.deleteOne({{_id: p.account_id}}); d.players.deleteOne({{_id: p._id}}); print('cleaned up test char & account'); }}"
    ));
    println!("\n=== ALL 3 LIVE E2E FUTURE/CALICK/XMAP TESTS PASSED! ===");
}
