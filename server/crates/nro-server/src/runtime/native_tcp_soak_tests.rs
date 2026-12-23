use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};

struct SoakStop(Arc<AtomicBool>);

impl Drop for SoakStop {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct SoakTcpClient {
    stream: TcpStream,
    cipher: nro_network::CipherState,
    acknowledgements: Arc<AtomicU64>,
    frames: Arc<AtomicU64>,
    last_ack_ns: Arc<AtomicU64>,
    clock: Instant,
    reader: Option<thread::JoinHandle<()>>,
}

impl SoakTcpClient {
    fn connect(address: std::net::SocketAddr, username: &str) -> Self {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match TcpStream::connect(address) {
                Ok(stream) => break stream,
                Err(error) => {
                    assert!(Instant::now() < deadline, "TCP startup: {error}");
                    thread::sleep(Duration::from_millis(10));
                }
            }
        };
        stream.set_nodelay(true).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(&[0xe5, 0, 0]).unwrap();
        let mut header = [0_u8; 3];
        stream.read_exact(&mut header).unwrap();
        assert_eq!(header[0], 0xe5);
        let mut payload = vec![0; usize::from(u16::from_be_bytes([header[1], header[2]]))];
        stream.read_exact(&mut payload).unwrap();
        let mut key = payload[1..].to_vec();
        for index in 1..key.len() {
            key[index] ^= key[index - 1];
        }
        let cipher = nro_network::CipherState::new(&key).unwrap();
        let mut reader_cipher = cipher.clone();
        let mut read_stream = stream.try_clone().unwrap();
        let acknowledgements = Arc::new(AtomicU64::new(0));
        let observed = Arc::clone(&acknowledgements);
        let frames = Arc::new(AtomicU64::new(0));
        let observed_frames = Arc::clone(&frames);
        let last_ack_ns = Arc::new(AtomicU64::new(0));
        let observed_ack_ns = Arc::clone(&last_ack_ns);
        let clock = Instant::now();
        let reader = thread::spawn(move || {
            while let Ok(command) = soak_read_server_frame(&mut read_stream, &mut reader_cipher) {
                observed_frames.fetch_add(1, Ordering::Relaxed);
                if command == 29 {
                    observed_ack_ns.store(clock.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    observed.fetch_add(1, Ordering::Release);
                }
            }
        });
        let mut client = Self {
            stream,
            cipher,
            acknowledgements,
            frames,
            last_ack_ns,
            clock,
            reader: Some(reader),
        };
        let mut profile = MessageWriter::new();
        profile.write_i8(2);
        profile.write_i8(0);
        profile.write_i8(1);
        profile.write_bool(false);
        profile.write_i32(800);
        profile.write_i32(600);
        profile.write_bool(true);
        profile.write_bool(false);
        profile.write_utf("desktop|2.3.1").unwrap();
        client.send(profile.into_message(-29));
        let mut login = MessageWriter::new();
        login.write_i8(0);
        login.write_utf(username).unwrap();
        login.write_utf("isolated_soak_only").unwrap();
        client.send(login.into_message(-29));
        client.send(Message::new(-38, Vec::new()));
        client.send(Message::new(-28, vec![13]));
        client.send(Message::new(-39, Vec::new()));
        client
    }

    fn send(&mut self, message: Message) {
        let wire = nro_network::FrameCodec::new(16 * 1024 * 1024)
            .encode_standard_encrypted(&message, &mut self.cipher)
            .unwrap();
        self.stream.write_all(&wire).unwrap();
    }
}

impl Drop for SoakTcpClient {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn soak_read_server_frame(
    stream: &mut TcpStream,
    cipher: &mut nro_network::CipherState,
) -> std::io::Result<i8> {
    let mut command = [0];
    stream.read_exact(&mut command)?;
    let command = cipher.decrypt_read(command[0]) as i8;
    let length = match Command(command).server_frame_length() {
        nro_protocol::FrameLength::Standard16 => {
            let mut header = [0; 2];
            stream.read_exact(&mut header)?;
            usize::from(u16::from_be_bytes([
                cipher.decrypt_read(header[0]),
                cipher.decrypt_read(header[1]),
            ]))
        }
        nro_protocol::FrameLength::Extended24 => {
            let mut header = [0; 3];
            stream.read_exact(&mut header)?;
            usize::from(cipher.decrypt_read(header[0].wrapping_add(128)))
                | (usize::from(cipher.decrypt_read(header[1].wrapping_add(128))) << 8)
                | (usize::from(cipher.decrypt_read(header[2].wrapping_add(128))) << 16)
        }
    };
    if length > 16 * 1024 * 1024 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload)?;
    cipher.decrypt_slice(&mut payload);
    Ok(command)
}

fn soak_active_player(
    handler: &RuntimeHandler,
    account_id: AccountId,
) -> (u64, Box<PlayerSnapshot>) {
    let sessions = handler.sessions.lock().unwrap();
    sessions
        .iter()
        .find_map(|(session_id, state)| match state {
            SessionState::Active(active) if active.account_id == account_id => {
                Some((*session_id, active.player.clone()))
            }
            _ => None,
        })
        .expect("authenticated TCP player")
}

#[test]
#[ignore = "requires an isolated MongoDB replica set; defaults to 285 seconds"]
fn native_tcp_gameplay_and_autosave_soak() {
    use nro_database::{MongoConfig, MongoDatabase, bson::doc};
    use nro_persistence::{MongoDbConfig, MongoDbRepository};
    let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("isolated test replica URI");
    let seconds = std::env::var("NRO_NATIVE_SOAK_SECONDS")
        .ok()
        .map_or(285, |value| value.parse::<u64>().unwrap());
    let autosave_seconds = std::env::var("NRO_NATIVE_SOAK_AUTOSAVE_SECONDS")
        .ok()
        .map_or(90, |value| value.parse::<u64>().unwrap());
    let count = std::env::var("NRO_NATIVE_SOAK_CLIENTS")
        .ok()
        .map_or(8, |value| value.parse::<usize>().unwrap());
    assert!((1..=16).contains(&count) && autosave_seconds > 0 && seconds >= 3 * autosave_seconds);
    let name = format!("nro_tcp_soak_{}", std::process::id());
    let database = MongoDatabase::connect(&MongoConfig {
        uri: uri.clone(),
        database: name.clone(),
        ..MongoConfig::default()
    })
    .unwrap();
    assert!(database.collection_names().unwrap().is_empty());
    database.ensure_collection("accounts").unwrap();
    database.ensure_collection("players").unwrap();
    let native = MongoDbRepository::connect(MongoDbConfig {
        connection_uri: uri,
        database_name: name,
        use_change_journal: false,
    })
    .unwrap();
    let (mut runtime, placeholder, running, mut worker) =
        active_test_runtime(AccountId(999_900), "soakseed", |_| {});
    let _stop = SoakStop(Arc::clone(&running));
    let placeholder_player = runtime.active_player(placeholder.id).unwrap();
    runtime
        .world
        .execute(WorldCommand::Leave {
            player_id: placeholder_player.id,
        })
        .unwrap();
    runtime.sessions.lock().unwrap().remove(placeholder.id);
    let catalog = runtime.catalog();
    let gold = catalog
        .items
        .values()
        .filter(|item| item.item_type == 9)
        .min_by_key(|item| item.id)
        .unwrap()
        .id;
    let mut accounts = Vec::new();
    for index in 0..count {
        let username = format!("soak_user_{index}");
        let nro_persistence::AccountRegistrationOutcome::Created(account) = native
            .register_account(&username, "isolated_soak_only")
            .unwrap()
        else {
            panic!("new account");
        };
        native
            .create(&NewPlayer {
                account_id: account.id,
                name: format!("Soak{index}"),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = native.load_by_account(account.id).unwrap().unwrap();
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = catalog.maps[&MapId(0)].mob_spawns
            [index % catalog.maps[&MapId(0)].mob_spawns.len()]
        .position;
        player.base_hp = 1_000_000;
        player.base_mp = 1_000_000;
        player.base_damage = 100;
        player.inventory_capacity = 200;
        player.inventory_slot_created_at_ms.resize(200, 0);
        player.refresh_derived_vitals_at(unix_time_millis());
        player.hp = player.max_hp;
        player.mp = player.max_mp;
        native.save(&player, player.version).unwrap();
        database
            .collection("accounts")
            .update_one(doc! {"_id":account.id.0}, doc! {"$set":{"active":1}})
            .run()
            .unwrap();
        accounts.push((account.id, username, player.gold, player.power));
    }
    let repository = Arc::new(GameRepository::MongoDb(Box::new(native)));
    runtime.repository = Some(Arc::clone(&repository));
    let handler = Arc::new(runtime);
    let updates = worker.take_updates().unwrap();
    let update_handler = Arc::clone(&handler);
    let outbound = thread::spawn(move || {
        while let Ok(updates) = updates.recv() {
            update_handler.dispatch_world_updates(updates);
        }
    });
    let autosave = handler
        .spawn_autosave(Arc::clone(&running), Duration::from_secs(autosave_seconds))
        .unwrap()
        .unwrap();
    let owner_updates =
        spawn_global_chat_runtime(Arc::clone(&handler), Arc::clone(&running)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let network_handler = Arc::clone(&handler);
    let network_running = Arc::clone(&running);
    let network = thread::spawn(move || {
        nro_network::TcpGameServer::new_shared(
            nro_network::ServerConfig {
                bind_addr: address,
                max_connections: count + 2,
                max_connections_per_ip: count + 2,
                io_worker_threads: 2,
                handler_worker_threads: 4,
                read_timeout: Duration::from_secs(30),
                ..nro_network::ServerConfig::default()
            },
            network_handler,
        )
        .run(&network_running)
    });
    let mut clients: Vec<_> = accounts
        .iter()
        .map(|(_, username, _, _)| SoakTcpClient::connect(address, username))
        .collect();
    let login_deadline = Instant::now() + Duration::from_secs(10);
    while handler.live_metrics().active_players != count {
        assert!(Instant::now() < login_deadline, "TCP authentication failed");
        thread::sleep(Duration::from_millis(10));
    }
    let shop = catalog
        .shops
        .values()
        .find(|shop| shop.tag_name == "BUNMA")
        .unwrap();
    let offer = shop
        .tabs
        .iter()
        .flat_map(|tab| &tab.offers)
        .filter(|offer| offer.currency_type == 0 && offer.cost > 0 && offer.cost < 10_000)
        .min_by_key(|offer| offer.cost)
        .unwrap();
    for (index, client) in clients.iter_mut().enumerate() {
        let mut movement = MessageWriter::new();
        movement.write_i8(0);
        movement.write_i16(228);
        movement.write_i16(432);
        client.send(movement.into_message(-7));
        client.send(Message::new(33, shop.npc_id.0.to_be_bytes().to_vec()));
        let mut selection = MessageWriter::new();
        selection.write_i16(shop.npc_id.0);
        selection.write_i8(0);
        client.send(selection.into_message(32));
        let mut purchase = MessageWriter::new();
        purchase.write_i8(0);
        purchase.write_i16(offer.item_id.0);
        client.send(purchase.into_message(6));
        let acknowledgement = client.acknowledgements.load(Ordering::Acquire);
        client.send(Message::new(29, Vec::new()));
        let deadline = Instant::now() + Duration::from_secs(5);
        while client.acknowledgements.load(Ordering::Acquire) <= acknowledgement {
            assert!(
                Instant::now() < deadline,
                "TCP shop acknowledgement timeout"
            );
            thread::sleep(Duration::from_millis(1));
        }
        let (_, player) = soak_active_player(&handler, accounts[index].0);
        assert_eq!(
            player.gold,
            accounts[index].2 - offer.cost,
            "real TCP shop purchase must debit gold"
        );
        assert!(
            player
                .inventory
                .iter()
                .any(|item| item.template_id == offer.item_id)
        );
        accounts[index].2 = player.gold;
        let target = catalog.maps[&MapId(0)].mob_spawns
            [index % catalog.maps[&MapId(0)].mob_spawns.len()]
        .position;
        let mut movement = MessageWriter::new();
        movement.write_i8(0);
        movement.write_i16(target.x);
        movement.write_i16(target.y);
        client.send(movement.into_message(-7));
    }
    let started = Instant::now();
    let mut round = 0_u64;
    let mut spread = false;
    let mut latencies = [Vec::new(), Vec::new()];
    while started.elapsed() < Duration::from_secs(seconds) {
        if !spread && started.elapsed() >= Duration::from_secs(seconds / 2) {
            let old_session = soak_active_player(&handler, accounts[0].0).0;
            clients[0] = SoakTcpClient::connect(address, &accounts[0].1);
            let reconnect_deadline = Instant::now() + Duration::from_secs(8);
            loop {
                let sessions = handler.sessions.lock().unwrap();
                let connected = sessions.iter().any(|(session_id, state)| {
                    *session_id != old_session && matches!(state, SessionState::Active(active) if active.account_id == accounts[0].0)
                });
                drop(sessions);
                if connected {
                    break;
                }
                assert!(
                    Instant::now() < reconnect_deadline,
                    "TCP reconnect did not restore the account"
                );
                thread::sleep(Duration::from_millis(10));
            }
            for (index, client) in clients.iter_mut().enumerate() {
                client.send(Message::new(21, vec![(index % 4) as u8]));
            }
            thread::sleep(Duration::from_millis(100));
            spread = true;
        }
        let mut waits = Vec::new();
        for (index, client) in clients.iter_mut().enumerate() {
            let (_, player) = soak_active_player(&handler, accounts[index].0);
            let zone = ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            };
            let equipment = round % 40 == 0;
            let item = handler
                .world
                .execute(WorldCommand::DropMapItem {
                    zone,
                    template_id: if equipment { ItemTemplateId(0) } else { gold },
                    quantity: if equipment { 1 } else { 17 },
                    position: player.position,
                    owner: Some(player.id),
                    options: if equipment {
                        vec![ItemOption {
                            option_id: 47,
                            param: 123,
                        }]
                    } else {
                        Vec::new()
                    },
                })
                .unwrap()
                .map_items
                .remove(0);
            let acknowledgement = client.acknowledgements.load(Ordering::Acquire);
            let request_at = Instant::now();
            let target = catalog.maps[&MapId(0)].mob_spawns
                [index % catalog.maps[&MapId(0)].mob_spawns.len()]
            .position;
            let mut movement = MessageWriter::new();
            movement.write_i8(0);
            movement.write_i16(target.x + (round % 2) as i16 * 2);
            movement.write_i16(target.y);
            client.send(movement.into_message(-7));
            client.send(Message::new(34, 0_i16.to_be_bytes().to_vec()));
            client.send(Message::new(
                54,
                vec![(index % catalog.maps[&MapId(0)].mob_spawns.len()) as u8],
            ));
            client.send(Message::new(-20, (item.id as i16).to_be_bytes().to_vec()));
            client.send(Message::new(29, Vec::new()));
            waits.push((index, acknowledgement, request_at));
        }
        for (index, acknowledgement, request_at) in waits {
            while clients[index].acknowledgements.load(Ordering::Acquire) <= acknowledgement {
                assert!(
                    request_at.elapsed() < Duration::from_secs(5),
                    "TCP gameplay acknowledgement timeout"
                );
                thread::sleep(Duration::from_micros(200));
            }
            latencies[usize::from(spread)].push(request_at.elapsed());
        }
        round += 1;
        thread::sleep(Duration::from_millis(250));
    }
    let autosave_live = handler.autosave_metrics();
    assert!(autosave_live.runs >= 3 && autosave_live.saved >= count as u64);
    assert_eq!(autosave_live.failed, 0);
    let snapshots: Vec<_> = accounts
        .iter()
        .map(|(account, _, _, _)| soak_active_player(&handler, *account).1)
        .collect();
    assert!(
        snapshots
            .iter()
            .enumerate()
            .any(|(index, player)| player.power > accounts[index].3),
        "real combat must award progression"
    );
    let frames: u64 = clients
        .iter()
        .map(|client| client.frames.load(Ordering::Relaxed))
        .sum();
    drop(clients);
    thread::sleep(Duration::from_millis(200));
    running.store(false, Ordering::Release);
    network.join().unwrap().unwrap();
    let autosave_final = autosave.join().unwrap();
    owner_updates.join().unwrap();
    let metrics = worker.join().unwrap();
    outbound.join().unwrap();
    let final_save = handler.shutdown_save_players();
    assert_eq!(final_save.failed, 0);
    for (index, player) in snapshots.iter().enumerate() {
        let persisted = repository
            .load_by_account(player.account_id)
            .unwrap()
            .unwrap();
        assert!(persisted.version >= player.version);
        assert!(persisted.gold > accounts[index].2);
        assert!(
            persisted
                .inventory
                .iter()
                .any(|item| item.template_id == ItemTemplateId(0)
                    && item.options.iter().any(|option| option.param == 123))
        );
    }
    let summaries: Vec<_> = latencies.iter_mut().map(|samples| {
        samples.sort_unstable(); let percentile = |percent: usize| samples[(samples.len() * percent).div_ceil(100).saturating_sub(1)].as_micros();
        serde_json::json!({"samples":samples.len(),"p50_us":percentile(50),"p95_us":percentile(95),"p99_us":percentile(99)})
    }).collect();
    let report = serde_json::json!({"clients":count,"seconds":seconds,"autosave_interval_seconds":autosave_seconds,
        "rounds":round,"frames":frames,"busy_then_spread":summaries,"autosave_runs":autosave_final.runs,"autosave_failed":autosave_final.failed,
        "snapshot_lock_max_us":autosave_live.snapshot_lock_maximum.as_micros(),"world_commands":metrics.commands,"world_ticks":metrics.ticks,
        "world_tick_p99_upper_us":metrics.tick_latency.percentile_upper_bound(99).as_micros(),
        "world_queue_p99_upper_us":metrics.queue_wait.percentile_upper_bound(99).as_micros(),
        "world_command_p99_upper_us":metrics.command_latency.percentile_upper_bound(99).as_micros(),
        "world_cancelled":metrics.cancelled_commands,"world_rejected":metrics.rejected_commands,"world_dropped_batches":metrics.dropped_update_batches,
        "shop_purchases":count,
        "scope":"headless encrypted TCP login, movement, mob attacks, real shop purchases, injected gold/equipment pickup, reconnect, zones, native MongoDB; no asset downloads or trade workload"});
    println!("NATIVE_TCP_SOAK {report}");
    if let Ok(path) = std::env::var("NRO_NATIVE_SOAK_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    assert_eq!(
        metrics.cancelled_commands + metrics.rejected_commands + metrics.dropped_update_batches,
        0
    );
    database.database().drop().run().unwrap();
}
