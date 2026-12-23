struct LiveOwnerWorkerGuard {
    running: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<crate::runtime::workers::GlobalChatMetrics>>,
}

impl LiveOwnerWorkerGuard {
    fn start(handler: &Arc<RuntimeHandler>) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let worker = spawn_global_chat_runtime(Arc::clone(handler), Arc::clone(&running)).unwrap();
        Self { running, worker: Some(worker) }
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

impl Drop for LiveOwnerWorkerGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

struct LiveOwnerFixture {
    handler: Arc<RuntimeHandler>,
    owner: SessionContext,
    recipients: [SessionContext; 3],
    clients: Vec<(TcpStream, CipherState)>,
    network: Option<PacketServer>,
    windows: mpsc::Receiver<ChargingControllerWindow>,
    world: Option<ChargingWorldGuard>,
}

impl Drop for LiveOwnerFixture {
    fn drop(&mut self) {
        self.handler.outbound.write().unwrap().clear();
        self.clients.clear();
        drop(self.network.take());
        drop(self.world.take());
    }
}

fn live_owner_deadline(handler: &RuntimeHandler, owner: SessionContext) -> u64 {
    let sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
        panic!("Live owner session is no longer active");
    };
    active.owner_next_update_at_ms
}

fn live_owner_fixture(fields: &[&str]) -> LiveOwnerFixture {
    let level = fields[1].parse::<i32>().unwrap();
    let map_id = MapId(fields[4].parse().unwrap());
    let (runtime, owner, running, worker) = active_test_runtime(AccountId(101), "livesched", |player| {
        *player = charging_runtime_player(fields[3], "low", level);
        player.power = fields[6].parse().unwrap();
        player.map_id = map_id;
        player.main_task.index = 2;
        player.gold = 2_147_483_648;
        player.gems = 7;
        player.ruby = 11;
    });
    let world = ChargingWorldGuard { running, worker: Some(worker) };
    let catalog = runtime.catalog();
    let (_, skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(level).unwrap()).unwrap();
    assert_eq!(skill.skill_id, fields[2].parse::<i16>().unwrap());
    assert_eq!(runtime.active_player(owner.id).unwrap().power, 2_000_000.max(skill.power_required));
    let peer = add_active_test_player(&runtime, owner, AccountId(102), "phase-peer", |player| {
        player.id = PlayerId(102);
        player.pet = None;
        player.gender = Gender::Earth;
        player.power = 2_000_000;
        player.hp = 650;
        player.mp = 700;
        player.stamina = 0;
        player.max_stamina = 0;
        player.position = Position { x: 0, y: 0 };
        player.skills.clear();
        player.selected_skill = None;
    });
    let outside = add_active_test_player(&runtime, owner, AccountId(103), "phase-outside", |player| {
        player.id = PlayerId(103);
        player.zone_id = ZoneId(1);
        player.pet = None;
    });
    runtime.client_profiles.lock().unwrap().insert(owner.id, nro_services::ClientProfile {
        client_type: 0, zoom_level: 1, is_gprs: false, width: 800, height: 600,
        is_qwerty: true, is_touch: false, platform: "desktop|2.3.1".to_owned(),
    });
    assert_eq!(runtime.client_version(owner.id), 231);
    let mut catalog = runtime.catalog().as_ref().clone();
    for identity in [0, 21, 22, 23] {
        catalog.maps.get_mut(&MapId(identity)).unwrap().waypoints.clear();
    }
    *runtime.catalog_store.write().unwrap() = Arc::new(catalog);
    let handler = Arc::new(runtime);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&owner.id) else { unreachable!() };
        active.owner_train_armor_sweep_at_ms = unix_time_millis();
        active.owner_point_recovery_at_ms = active.owner_train_armor_sweep_at_ms;
    }
    let recipients = [owner, peer, outside];
    for recipient in recipients {
        assert_eq!(live_owner_deadline(&handler, recipient), u64::MAX);
    }
    let (network, clients, windows) = open_charging_controller_clients(&handler, &recipients);
    LiveOwnerFixture { handler, owner, recipients, clients, network: Some(network), windows, world: Some(world) }
}

fn live_owner_observe_callbacks(
    fixture: &LiveOwnerFixture,
    initial_deadline: u64,
    started: Instant,
) -> Vec<u64> {
    let mut callbacks = Vec::new();
    let mut previous = initial_deadline;
    while callbacks.len() < 3 {
        assert!(started.elapsed() < Duration::from_secs(6), "Live owner callbacks did not arrive");
        let deadline = live_owner_deadline(&fixture.handler, fixture.owner);
        if deadline != previous {
            assert!(deadline >= previous + 990 && deadline <= previous + 1_200);
            callbacks.push(deadline - 1_000);
            previous = deadline;
        }
        thread::sleep(Duration::from_millis(1));
    }
    callbacks
}

#[test]
fn live_owner_global_worker_matches_actual_java_player_run() {
    use std::fmt::Write as _;
    let fixture = include_str!("../../testdata/live_owner_java.tsv");
    let mut capture = String::from("case\tlevel\tskill_id\tscene\tmap_id\trequest_delay_ms\tpower\tmax_hp\tmax_mp\thp\tmp\tcount\tcharging\tlast_use_written\towner_packets\tpeer_packets\tcallbacks\toutside_packets\n");
    let mut clocks = String::from("case\tcallback\tstarted_ms\tcallback_ms\trequest_before_ms\trequest_after_ms\tlast_use\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 17);
        let mut runtime = live_owner_fixture(&fields);
        let case = fields[0].parse::<i32>().unwrap();
        let started = Instant::now();
        let started_ms = unix_time_millis();
        runtime.handler.start_owner_updates(runtime.owner.id);
        let initial_deadline = live_owner_deadline(&runtime.handler, runtime.owner);
        assert!(initial_deadline >= started_ms + 500 && initial_deadline <= unix_time_millis() + 500);
        let mut global = LiveOwnerWorkerGuard::start(&runtime.handler);
        let delay = Duration::from_millis(fields[5].parse().unwrap());
        while started.elapsed() < delay {
            thread::sleep(Duration::from_millis(1));
        }
        send_charging_input(&mut runtime.clients[0], &Message::new(-45, vec![0]));
        let marker = Message::new(0, case.to_be_bytes().to_vec());
        send_charging_input(&mut runtime.clients[0], &marker);
        let prefix = read_charging_barrier(&mut runtime.clients[0], &marker);
        let request = runtime.windows.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(request.last_use_after >= request.before.saturating_sub(1) && request.last_use_after <= request.after.saturating_sub(1));
        let callbacks = live_owner_observe_callbacks(&runtime, initial_deadline, started);
        global.stop();
        assert!((490..=850).contains(&(callbacks[0] - started_ms)));
        if fields[5] == "100" {
            assert!(request.after < callbacks[0]);
        } else {
            assert!(request.before > callbacks[0] && request.after < callbacks[1]);
        }
        let mut packets = Vec::new();
        for (index, recipient) in runtime.recipients.iter().enumerate() {
            let tail = charging_wire_packets(&runtime.handler, recipient.id, &mut runtime.clients[index], case);
            packets.push(if index == 0 && !prefix.is_empty() {
                if tail.is_empty() { prefix.clone() } else { format!("{prefix},{tail}") }
            } else { tail });
        }
        let player = runtime.handler.active_player(runtime.owner.id).unwrap();
        let stats = player.derived_stats_at(0);
        let charging = runtime.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&runtime.owner.id);
        let values = vec![stats.max_hp.to_string(), stats.max_mp.to_string(), player.hp.to_string(), player.mp.to_string(),
            runtime.handler.energy_recharge_count(runtime.owner.id).to_string(), charging.to_string(),
            (request.last_use_after != 0).to_string(), packets[0].clone(), packets[1].clone(), callbacks.len().to_string()];
        for (index, value) in values.iter().enumerate() {
            if value != fields[index + 7] {
                mismatches += 1;
                if samples.len() < 20 {
                    samples.push(format!("case={case} field={} native={value:?} source={:?}", index + 7, fields[index + 7]));
                }
            }
        }
        if !packets[2].is_empty() {
            mismatches += 1;
            samples.push(format!("case={case} unexpected outside packets={:?}", packets[2]));
        }
        for packet in &packets {
            deliveries += packet.split(',').filter(|value| !value.is_empty()).count();
        }
        writeln!(&mut capture, "{}\t{}\t{}", fields[..7].join("\t"), values.join("\t"), packets[2]).unwrap();
        for (ordinal, callback) in callbacks.iter().enumerate() {
            writeln!(&mut clocks, "{case}\t{ordinal}\t{started_ms}\t{callback}\t{}\t{}\t{}", request.before, request.after, request.last_use_after).unwrap();
        }
        cases += 1;
    }
    if let Some(path) = std::env::var_os("NRO_LIVE_OWNER_CAPTURE") {
        let path = PathBuf::from(path);
        fs::write(&path, capture).unwrap();
        fs::write(path.with_extension("clocks.tsv"), clocks).unwrap();
    }
    println!("LIVE_OWNER_NATIVE cases={cases} callbacks={} deliveries={deliveries} mismatches={mismatches} direct_owner_updates=0 forced_owner_due_inputs=0 actual_global_worker=1 incoming_encrypted_transport=1", cases * 3);
    assert_eq!(cases, 112);
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
