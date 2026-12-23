fn passive_owner_fixture(fields: &[&str]) -> LiveOwnerFixture {
    let map_id = MapId(fields[2].parse().unwrap());
    let (mut runtime, owner, previous_running, previous_worker) = active_test_runtime(AccountId(101), "passowner", |player| {
        *player = charging_runtime_player("visible", "low", 1);
        player.pet = None;
        player.map_id = map_id;
        player.hp = fields[3].parse().unwrap();
        player.mp = fields[4].parse().unwrap();
        player.stamina = fields[5].parse().unwrap();
        player.max_stamina = 1000;
        player.main_task.index = 2;
        player.inventory_capacity = 0;
        player.inventory_slot_created_at_ms.clear();
        player.refresh_derived_vitals_at(unix_time_millis());
    });
    previous_running.store(false, Ordering::Release);
    previous_worker.join().unwrap();
    let mut catalog = runtime.catalog().as_ref().clone();
    for identity in [0, 21, 22, 23, 39, 113] {
        let map = catalog.maps.get_mut(&MapId(identity)).unwrap();
        map.waypoints.clear();
        map.mob_spawns.clear();
        map.npc_spawns.clear();
    }
    let running = Arc::new(AtomicBool::new(true));
    let worker = spawn_world(World::from_catalog(&catalog).unwrap(), Arc::clone(&running), Duration::from_millis(10), 64).unwrap();
    runtime.world = worker.handle();
    *runtime.catalog_store.write().unwrap() = Arc::new(catalog);
    assert!(runtime.activate_player(owner, runtime.active_player(owner.id).unwrap()));
    let world = ChargingWorldGuard { running, worker: Some(worker) };
    let peer = add_active_test_player(&runtime, owner, AccountId(102), "passive-peer", |player| {
        player.id = PlayerId(102);
        player.pet = None;
        player.map_id = map_id;
        player.zone_id = ZoneId(0);
        player.hp = 650;
        player.mp = 700;
        player.stamina = 0;
        player.max_stamina = 0;
        player.position = Position { x: 0, y: 0 };
        player.skills.clear();
        player.selected_skill = None;
    });
    let outside = add_active_test_player(&runtime, owner, AccountId(103), "passive-outside", |player| {
        player.id = PlayerId(103);
        player.pet = None;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(1);
    });
    runtime.client_profiles.lock().unwrap().insert(owner.id, nro_services::ClientProfile {
        client_type: 0, zoom_level: 1, is_gprs: false, width: 800, height: 600,
        is_qwerty: true, is_touch: false, platform: "desktop|2.3.1".to_owned(),
    });
    assert_eq!(runtime.client_version(owner.id), 231);
    let handler = Arc::new(runtime);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&owner.id) else { unreachable!() };
        active.owner_train_armor_sweep_at_ms = unix_time_millis();
        let source_clock = unix_time_millis();
        active.owner_point_recovery_at_ms = if fields[13] == "fresh" { source_clock } else { 0 };
        active.owner_stamina_recovery_at_ms = if fields[14] == "fresh" { source_clock } else { 0 };
    }
    let recipients = [owner, peer, outside];
    let (network, clients, _) = open_revival_clients(&handler, &recipients);
    let (windows_sender, windows) = mpsc::channel();
    drop(windows_sender);
    LiveOwnerFixture { handler, owner, recipients, clients, network: Some(network), windows, world: Some(world) }
}

#[test]
fn owner_passive_points_full_packets_match_actual_original_player_update() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_passive_points_java.tsv");
    let mut capture = String::from(original.lines().next().unwrap());
    capture.push('\n');
    let mut retained = None;
    let mut cases = 0;
    let mut deliveries = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 18);
        let mut fixture: LiveOwnerFixture = if fields[1] == "full-stamina-next" {
            let fixture: LiveOwnerFixture = retained.take().unwrap();
            let player = {
                let mut sessions = fixture.handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
                active.stamina = fields[5].parse().unwrap();
                active.player.as_ref().clone()
            };
            let source = fixture.handler.world_player(&player, fixture.owner.id);
            fixture.handler.world.execute(WorldCommand::UpdatePlayerCombatState {
                player_id: player.id, effects: source.effects, stamina: player.stamina,
            }).unwrap();
            fixture
        } else { passive_owner_fixture(&fields) };
        drain_training_armor_setup(&mut fixture);
        let before = fixture.handler.active_player(fixture.owner.id).unwrap();
        fixture.handler.start_owner_updates(fixture.owner.id);
        fixture.handler.tick_owner_updates(live_owner_deadline(&fixture.handler, fixture.owner));
        let after = fixture.handler.active_player(fixture.owner.id).unwrap();
        let rates = after.point_recovery_rates();
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -901);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -902);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -903);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|packets| if packets.is_empty() { 0 } else { packets.split(',').count() }).sum::<usize>();
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            fields[0], fields[1], after.map_id.0, before.hp, before.mp, before.stamina,
            after.hp, after.mp, after.stamina, after.derived_stats().max_hp, after.derived_stats().max_mp,
            rates.hp, rates.mp, fields[13], fields[14], owner_packets, peer_packets, outside_packets).unwrap();
        cases += 1;
        if fields[1] == "full-stamina-first" { retained = Some(fixture); }
    }
    if let Ok(path) = std::env::var("NRO_OWNER_PASSIVE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    println!("OWNER_PASSIVE_CAPTURE cases={cases} deliveries={deliveries}");
    assert_eq!(cases, 13);
    assert_eq!(capture, original);
    assert_eq!(deliveries, 31);
}
