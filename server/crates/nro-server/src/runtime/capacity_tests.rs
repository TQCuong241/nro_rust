#[test]
#[ignore = "manual release TCP capacity comparison; isolated memory repository only"]
fn encrypted_tcp_capacity_workload() {
    use nro_persistence::{AccountRecord, MemoryGameRepository};

    let count =
        std::env::var("NRO_CAPACITY_CLIENTS").map_or(64, |value| value.parse::<usize>().unwrap());
    let seconds =
        std::env::var("NRO_CAPACITY_SECONDS").map_or(75, |value| value.parse::<u64>().unwrap());
    let spread = std::env::var("NRO_CAPACITY_SPREAD").is_ok_and(|value| value == "1");
    assert!((1..=256).contains(&count) && seconds >= 15);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data_directory = std::env::var_os("NRO_CAPACITY_DATA_DIRECTORY")
        .map_or_else(|| root.join("data"), PathBuf::from);
    let catalog = Arc::new(GameCatalog::from_nosql_dir(&data_directory).unwrap());
    let spread_maps: Vec<_> = (0..7)
        .map(MapId)
        .filter(|map_id| {
            catalog
                .maps
                .get(map_id)
                .is_some_and(|map| !map.mob_spawns.is_empty())
        })
        .collect();
    assert!(
        !spread_maps.is_empty(),
        "capacity fixtures need maps with mobs"
    );
    let repository = Arc::new(MemoryGameRepository::new());
    let mut accounts = Vec::new();
    for index in 0..count {
        let account_id = AccountId(950_000 + index as i64);
        let username = format!("capacity{index}");
        repository.accounts.insert(
            AccountRecord {
                id: account_id,
                username: username.clone(),
                banned: false,
                active: true,
                is_admin: false,
                vip_level: 0,
            },
            "isolated_soak_only".to_owned(),
        );
        repository
            .players
            .create(&NewPlayer {
                account_id,
                name: format!("Cap{index}"),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository
            .players
            .load_by_account(account_id)
            .unwrap()
            .unwrap();
        player.map_id = if spread {
            spread_maps[index % spread_maps.len()]
        } else {
            MapId(0)
        };
        player.zone_id = ZoneId(if spread {
            (index / spread_maps.len() % 8) as i16
        } else {
            0
        });
        let spawns = &catalog.maps[&player.map_id].mob_spawns;
        player.position = spawns[index % spawns.len()].position;
        player.base_hp = 100_000_000;
        player.base_mp = 1_000_000;
        player.base_damage = 100;
        player.inventory_capacity = 100;
        player.inventory_slot_created_at_ms.resize(100, 0);
        player.inventory = (0..60)
            .map(|slot| ItemStack {
                slot,
                template_id: ItemTemplateId(0),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 47,
                    param: 100,
                }],
                created_at_ms: 0,
            })
            .collect();
        if index % 2 == 0 {
            player.pet = Some(basic_pet_snapshot(i8::from(PetStatus::Follow)));
        }
        player.refresh_derived_vitals_at(unix_time_millis());
        player.hp = player.max_hp;
        player.mp = player.max_mp;
        repository.players.save(&player, player.version).unwrap();
        accounts.push((account_id, username));
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let mut config = AppConfig::from_env().unwrap();
    config.bind_addr = address;
    config.data_directory = data_directory;
    config.persistence.use_mongodb = false;
    config.max_connections = count + 8;
    config.max_connections_per_ip = count + 8;
    config.autosave_interval = Duration::from_secs(10);
    let runtime_dir = std::env::temp_dir().join(format!(
        "nro-capacity-{}-{}",
        std::process::id(),
        unix_time_nanos()
    ));
    fs::create_dir(&runtime_dir).unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let stop = SoakStop(Arc::clone(&running));
    let mut world = spawn_world(
        World::from_catalog(&catalog).unwrap(),
        Arc::clone(&running),
        config.world_tick,
        config.world_queue_capacity,
    )
    .unwrap();
    let world_handle = world.handle();
    let updates = world.take_updates().unwrap();
    let handler = Arc::new(
        RuntimeHandler::from_config_with_repository_and_runtime_dir(
            &config,
            world_handle.clone(),
            Arc::clone(&catalog),
            Some(Arc::new(GameRepository::Memory(Arc::clone(&repository)))),
            &runtime_dir,
        )
        .unwrap(),
    );
    let update_handler = Arc::clone(&handler);
    let outbound = thread::spawn(move || {
        while let Ok(updates) = updates.recv() {
            update_handler.dispatch_world_updates(updates);
        }
    });
    let autosave = handler
        .spawn_autosave(Arc::clone(&running), config.autosave_interval)
        .unwrap()
        .unwrap();
    let owners = spawn_global_chat_runtime(Arc::clone(&handler), Arc::clone(&running)).unwrap();
    let network_running = Arc::clone(&running);
    let server = Arc::new(nro_network::TcpGameServer::new_shared(
        config.network_config(),
        Arc::clone(&handler),
    ));
    let network_server = Arc::clone(&server);
    let network = thread::spawn(move || network_server.run(&network_running));
    let mut clients: Vec<_> = accounts
        .iter()
        .map(|(_, username)| SoakTcpClient::connect(address, username))
        .collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let sessions = handler.sessions.lock().unwrap();
        let active = sessions
            .values()
            .filter(|state| {
                matches!(state, SessionState::Active(player)
            if player.owner_next_update_at_ms != u64::MAX)
            })
            .count();
        drop(sessions);
        if active == count {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "not all {count} TCP clients authenticated and started owner updates"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let players: Vec<_> = accounts
        .iter()
        .map(|(account, _)| soak_active_player(&handler, *account).1)
        .collect();
    let zones: HashSet<_> = players
        .iter()
        .map(|player| (player.map_id, player.zone_id))
        .collect();
    let before = handler.live_metrics();
    let started = Instant::now();
    let cpu_started = std::time::SystemTime::now();
    let mut rounds = 0_u64;
    let mut samples = Vec::new();
    let mut missed_cadence = 0_u64;
    let mut maximum_sessions_lock = Duration::ZERO;
    while started.elapsed() < Duration::from_secs(seconds) {
        let round_started = Instant::now();
        let mut pending = Vec::with_capacity(count);
        for (index, client) in clients.iter_mut().enumerate() {
            let acknowledgement = client.acknowledgements.load(Ordering::Acquire);
            let request_at = client.clock.elapsed().as_nanos() as u64;
            let target = players[index].position;
            let mut movement = MessageWriter::new();
            movement.write_i8(0);
            movement.write_i16(target.x + (rounds % 2) as i16 * 2);
            movement.write_i16(target.y);
            client.send(movement.into_message(-7));
            if rounds % 5 == 0 {
                client.send(Message::new(34, 0_i16.to_be_bytes().to_vec()));
                let spawns = &catalog.maps[&players[index].map_id].mob_spawns;
                client.send(Message::new(54, vec![(index % spawns.len()) as u8]));
            }
            client.send(Message::new(29, Vec::new()));
            pending.push((acknowledgement, request_at));
        }
        let lock_started = Instant::now();
        let sessions = handler.sessions.lock().unwrap();
        maximum_sessions_lock = maximum_sessions_lock.max(lock_started.elapsed());
        assert_eq!(
            sessions
                .values()
                .filter(|state| matches!(state, SessionState::Active(_)))
                .count(),
            count
        );
        drop(sessions);
        for (index, (acknowledgement, request_at)) in pending.into_iter().enumerate() {
            while clients[index].acknowledgements.load(Ordering::Acquire) <= acknowledgement {
                assert!(
                    round_started.elapsed() < Duration::from_secs(5),
                    "TCP acknowledgement timeout for client {index}"
                );
                thread::sleep(Duration::from_micros(100));
            }
            samples.push(
                clients[index]
                    .last_ack_ns
                    .load(Ordering::Relaxed)
                    .saturating_sub(request_at),
            );
        }
        rounds += 1;
        if let Some(remaining) = Duration::from_millis(50).checked_sub(round_started.elapsed()) {
            thread::sleep(remaining);
        } else {
            missed_cadence += 1;
        }
    }
    let elapsed = started.elapsed();
    let live = handler.live_metrics();
    let network_metrics = server.metrics();
    let (progressed, recovered) = {
        let sessions = handler.sessions.lock().unwrap();
        let progressed = players.iter().filter(|before| {
            sessions.session_for_player(before.id).and_then(|session_id| sessions.get(&session_id))
                .is_some_and(|state| matches!(state, SessionState::Active(active) if active.power > before.power))
        }).count();
        let recovered = sessions
            .values()
            .filter(|state| {
                matches!(state, SessionState::Active(active)
            if active.owner_point_recovery_at_ms > 0)
            })
            .count();
        (progressed, recovered)
    };
    let frames: u64 = clients
        .iter()
        .map(|client| client.frames.load(Ordering::Relaxed))
        .sum();
    samples.sort_unstable();
    let percentile =
        |percent: usize| samples[(samples.len() * percent).div_ceil(100).saturating_sub(1)] / 1_000;
    let report = serde_json::json!({
        "clients":count,"spread":spread,"occupied_zones":zones.len(),"seconds":elapsed.as_secs_f64(),
        "rounds":rounds,"rounds_over_50ms":missed_cadence,"ack_samples":samples.len(),"frames":frames,
        "rtt_p50_us":percentile(50),"rtt_p95_us":percentile(95),"rtt_p99_us":percentile(99),
        "rtt_max_us":samples.last().unwrap()/1_000,"sessions_lock_max_us":maximum_sessions_lock.as_micros(),
        "world_ticks":live.world_ticks-before.world_ticks,"world_tick_overruns":live.world_tick_overruns-before.world_tick_overruns,
        "world_tick_p99_upper_us":live.world_tick_p99_upper_bound.as_micros(),
        "world_queue_p99_upper_us":live.world_queue_p99_upper_bound.as_micros(),
        "world_command_p99_upper_us":live.world_command_p99_upper_bound.as_micros(),
        "world_commands":live.world_commands-before.world_commands,"world_queue_max":live.world_maximum_queue_depth,
        "world_cancelled":live.world_cancelled_commands,"world_rejected":live.world_rejected_commands,
        "world_dropped_batches":live.world_dropped_update_batches,"autosave_runs":live.autosave_runs,
        "autosave_saved":live.autosave_saved,"autosave_failed":live.autosave_failed,
        "autosave_snapshot_lock_max_us":live.autosave_snapshot_lock_maximum.as_micros(),
        "io_workers":config.network_io_workers,"handler_workers":config.network_handler_workers,
        "players_with_combat_progression":progressed,"owners_with_recovery":recovered,
        "network_queue_full":network_metrics.outbound_queue_full_count,
        "network_slow_client_closed":network_metrics.slow_client_closed_count,
        "network_flood_disconnects":network_metrics.flood_disconnect_count,
        "network_jobs":network_metrics.handler_jobs_completed,
        "network_handler_queue_wait_us_total":network_metrics.handler_queue_wait_micros,
        "network_handler_execution_us_total":network_metrics.handler_exec_micros,
        "world_tick_ms":config.world_tick.as_millis(),"world_queue_capacity":config.world_queue_capacity,
        "started_unix_ms":cpu_started.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis(),
        "scope":"loopback encrypted TCP; memory repository; 20Hz closed-loop move/zone-list, 4Hz attack attempts, 50% pets, 60 inventory items, live owner scheduler, 10s autosave; not a production CCU guarantee"
    });
    println!("TCP_CAPACITY {report}");
    if let Ok(path) = std::env::var("NRO_CAPACITY_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    drop(clients);
    drop(stop);
    network.join().unwrap().unwrap();
    let autosave_final = autosave.join().unwrap();
    owners.join().unwrap();
    world.join().unwrap();
    outbound.join().unwrap();
    assert_eq!(live.active_players, count);
    assert!(live.autosave_runs >= 1 && live.autosave_saved >= count as u64);
    assert_eq!(autosave_final.failed, 0);
    assert!(
        progressed > 0,
        "TCP attacks must cause real combat progression"
    );
    assert_eq!(
        recovered, count,
        "every player must run live owner maintenance"
    );
    assert_eq!(
        network_metrics.outbound_queue_full_count
            + network_metrics.slow_client_closed_count
            + network_metrics.flood_disconnect_count,
        0
    );
    assert_eq!(
        live.world_cancelled_commands
            + live.world_rejected_commands
            + live.world_dropped_update_batches,
        0
    );
    assert!(
        runtime_dir
            .canonicalize()
            .unwrap()
            .starts_with(std::env::temp_dir().canonicalize().unwrap())
    );
    fs::remove_dir_all(&runtime_dir).unwrap();
}

#[test]
#[ignore = "manual task-routing hot-path benchmark with fixture assets"]
fn task_hint_hot_path_benchmark() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(950_999), "hintbench", |player| {
            player.map_id = MapId(0);
        });
    let mut player = handler.active_player(session.id).unwrap();
    let mut catalog = handler.catalog().as_ref().clone();
    let mut task = catalog
        .tasks
        .values()
        .find(|task| !task.sub_tasks.is_empty())
        .unwrap()
        .clone();
    task.id = 99;
    task.sub_tasks[0].map_id = 6;
    catalog.tasks.insert(99, task);
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
    player.main_task.id = 99;
    player.main_task.index = 0;
    let expected = handler.task_count_message(&player);
    let iterations = 20_000;
    let started = Instant::now();
    for _ in 0..iterations {
        assert_eq!(
            std::hint::black_box(handler.task_count_message(std::hint::black_box(&player))),
            expected
        );
    }
    let report = serde_json::json!({"iterations":iterations,"elapsed_us":started.elapsed().as_micros(),"expected_payload":expected.payload.to_vec()});
    println!("TASK_HINT_BENCH {report}");
    if let Ok(path) = std::env::var("NRO_TASK_HINT_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
