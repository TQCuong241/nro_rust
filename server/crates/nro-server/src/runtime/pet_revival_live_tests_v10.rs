struct RevivalOutboundWitnessGuard {
    running: Arc<AtomicBool>,
    started: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<usize>>,
}

impl RevivalOutboundWitnessGuard {
    fn start(fixture: &mut LiveOwnerFixture) -> Self {
        let updates = fixture.world.as_mut().unwrap().worker.as_mut().unwrap().take_updates().unwrap();
        let runtime = Arc::clone(&fixture.handler);
        let started = Arc::new(AtomicBool::new(false));
        let waiting = Arc::new(AtomicBool::new(false));
        let worker_started = Arc::clone(&started);
        let worker_waiting = Arc::clone(&waiting);
        let worker = thread::spawn(move || {
            worker_started.store(true, Ordering::Release);
            let mut batches = 0;
            loop {
                worker_waiting.store(true, Ordering::Release);
                let received = updates.recv();
                worker_waiting.store(false, Ordering::Release);
                let Ok(updates) = received else { return batches; };
                runtime.dispatch_world_updates(updates);
                batches += 1;
            }
        });
        Self { running: Arc::clone(&fixture.world.as_ref().unwrap().running), started, waiting, worker: Some(worker) }
    }

    fn stop(&mut self, fixture: &mut LiveOwnerFixture) -> (usize, bool, bool, bool, bool) {
        let started = self.started.load(Ordering::Acquire);
        let waiting = self.waiting.load(Ordering::Acquire);
        let live = !self.worker.as_ref().unwrap().is_finished();
        drop(fixture.world.take());
        let batches = self.worker.take().unwrap().join().unwrap();
        (batches, started, waiting, live, true)
    }
}

impl Drop for RevivalOutboundWitnessGuard {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.running.store(false, Ordering::Release);
            let _ = worker.join();
        }
    }
}

fn revival_wire_packets(handler: &RuntimeHandler, session_id: u64, client: &mut (TcpStream, CipherState), case: i32) -> String {
    use std::fmt::Write as _;
    let marker = Message::new(0, case.to_be_bytes().to_vec());
    handler.outbound.read().unwrap()[&session_id].send(marker.clone()).unwrap();
    let mut packets = Vec::new();
    loop {
        let message = read_message(&mut client.0, &mut client.1);
        if message == marker { break; }
        let mut packet = format!("{}:", message.command);
        for value in message.payload.iter() { write!(&mut packet, "{value:02x}").unwrap(); }
        packets.push(packet);
    }
    packets.join(",")
}
struct RevivalPassiveTransport {
    runtime: Arc<RuntimeHandler>,
    recipients: Vec<SessionContext>,
    mappings: Mutex<HashMap<u64, SessionContext>>,
    ready: mpsc::Sender<u64>,
    handled: Arc<std::sync::atomic::AtomicUsize>,
}

impl SessionHandler for RevivalPassiveTransport {
    fn ready(&self, session: SessionContext, sender: SessionSender) {
        let mut mappings = self.mappings.lock().unwrap();
        let mapped = self.recipients[mappings.len()];
        mappings.insert(session.id, mapped);
        self.runtime.outbound.write().unwrap().insert(mapped.id, sender);
        self.ready.send(mapped.id).unwrap();
    }

    fn handle(&self, session: SessionContext, message: Message) -> Vec<Message> {
        assert_eq!(message.command, 0);
        assert!(message.payload.is_empty());
        let mapped = self.mappings.lock().unwrap()[&session.id];
        let result = self.runtime.handle(mapped, message);
        assert!(result.is_empty());
        self.handled.fetch_add(1, Ordering::Release);
        result
    }
}

fn open_revival_clients(handler: &Arc<RuntimeHandler>, recipients: &[SessionContext]) -> (PacketServer, Vec<(TcpStream, CipherState)>, Arc<std::sync::atomic::AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let handled = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (ready_tx, ready_rx) = mpsc::channel();
    let transport = RevivalPassiveTransport {
        runtime: Arc::clone(handler), recipients: recipients.to_vec(), mappings: Mutex::new(HashMap::new()),
        ready: ready_tx, handled: Arc::clone(&handled),
    };
    let config = ServerConfig {
        bind_addr: address, max_connections: recipients.len(), max_connections_per_ip: recipients.len(),
        io_worker_threads: 1, handler_worker_threads: 1, read_timeout: Duration::from_secs(10),
        accept_poll_interval: Duration::from_millis(1), ..ServerConfig::default()
    };
    let network = PacketServer { running, worker: Some(thread::spawn(move || TcpGameServer::new(config, transport).run(&server_running))) };
    let mut clients = Vec::new();
    for recipient in recipients {
        clients.push(connect(address));
        assert_eq!(ready_rx.recv_timeout(Duration::from_secs(3)).unwrap(), recipient.id);
    }
    (network, clients, handled)
}

struct RevivalKeepaliveGuard {
    running: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<usize>>,
}

impl RevivalKeepaliveGuard {
    fn start(fixture: &LiveOwnerFixture) -> Self {
        let mut writers = fixture.clients.iter().map(|(stream, cipher)| (stream.try_clone().unwrap(), cipher.clone())).collect::<Vec<_>>();
        let running = Arc::new(AtomicBool::new(true));
        let worker_running = Arc::clone(&running);
        let worker = thread::spawn(move || {
            let mut packets = 0;
            let mut next = Instant::now();
            while worker_running.load(Ordering::Acquire) {
                if Instant::now() >= next {
                    for client in &mut writers { send_charging_input(client, &Message::new(0, Vec::new())); packets += 1; }
                    next = Instant::now() + Duration::from_secs(3);
                }
                thread::sleep(Duration::from_millis(1));
            }
            packets
        });
        Self { running, worker: Some(worker) }
    }

    fn stop(&mut self) -> usize {
        self.running.store(false, Ordering::Release);
        self.worker.take().unwrap().join().unwrap()
    }
}

impl Drop for RevivalKeepaliveGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}
fn pet_revival_fixture() -> (LiveOwnerFixture, Arc<std::sync::atomic::AtomicUsize>) {
    let fields = include_str!("../../testdata/live_owner_real_pet_java.tsv").lines().nth(1).unwrap().split('\t').collect::<Vec<_>>();
    let mut fixture = real_pet_owner_fixture(&fields);
    fixture.handler.outbound.write().unwrap().clear();
    fixture.clients.clear();
    drop(fixture.network.take());
    let (network, clients, handled) = open_revival_clients(&fixture.handler, &fixture.recipients);
    fixture.network = Some(network);
    fixture.clients = clients;
    let (player, identity) = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.hp = 0;
        active.mp = 173;
        active.main_task.index = 0;
        assert!(active.inventory.is_empty());
        active.inventory_capacity = 0;
        active.inventory_slot_created_at_ms.clear();
        let pet = active.pet.as_mut().unwrap();
        pet.fusion_type = 0;
        pet.fusion_remaining_ms = 0;
        pet.status = i8::from(PetStatus::Protect);
        pet.hp = 337;
        pet.mp = 137;
        let identity = active.pet_actor.as_ref().unwrap().identity.clone();
        (active.player.as_ref().clone(), identity)
    };
    let mut pet = fixture.handler.world_pet(&player).unwrap().with_actor_identity(identity);
    pet.position = Position { x: 540, y: 300 };
    let combat = fixture.handler.world_player(&player, fixture.owner.id).combat;
    let attached = fixture.handler.world.execute(WorldCommand::AttachPetNearMasterAndUpdateCombat { pet, combat, x_offset: 40 }).unwrap();
    fixture.handler.dispatch_world_updates(attached.updates);
    (fixture, handled)
}

#[test]
fn natural_live_owner_pet_revival_matches_whole_original_packet_streams() {
    let (mut fixture, handled) = pet_revival_fixture();
    let mut keepalive = RevivalKeepaliveGuard::start(&fixture);
    fixture.clients[1].0.set_read_timeout(None).unwrap();
    let original = include_str!("../../testdata/pet_revival_natural_java_packets.tsv").lines().nth(1).unwrap().split('\t').collect::<Vec<_>>();
    assert_eq!(original.len(), 2);
    let player = fixture.handler.active_player(fixture.owner.id).unwrap();
    let mut sync = fixture.handler.world_pet(&player).unwrap().sync_state();
    sync.combat.hp = 0;
    sync.combat.mp = 0;
    let death_before_ms = unix_time_millis();
    let death = fixture.handler.world.execute(WorldCommand::SyncPet { master_id: player.id, sync }).unwrap();
    let death_after_ms = unix_time_millis();
    fixture.handler.dispatch_world_updates(death.updates);
    let pet = fixture.handler.active_player(fixture.owner.id).unwrap().pet.unwrap();
    assert_eq!((pet.hp, pet.mp), (0, 0));
    let setup_owner = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -701);
    let setup_peer = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -702);
    let setup_outside = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -703);
    let mut outbound = RevivalOutboundWitnessGuard::start(&mut fixture);
    let mut peer_wire = RealPetWireGuard::start(&mut fixture, -704);
    let started = Instant::now();
    let started_ms = unix_time_millis();
    fixture.handler.start_owner_updates(fixture.owner.id);
    let deadline = live_owner_deadline(&fixture.handler, fixture.owner);
    assert!(deadline >= started_ms + 500 && deadline <= unix_time_millis() + 500);
    let mut trace = LiveFusionTraceGuard::start(&fixture.handler, fixture.owner, deadline, [false, false, false]);
    let mut global = LiveOwnerWorkerGuard::start(&fixture.handler);
    let mut first_revival_ms = None;
    while trace.observed_callbacks.load(Ordering::Acquire) < 53 {
        assert!(started.elapsed() < Duration::from_secs(60), "Natural native pet owner callbacks did not complete");
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        if first_revival_ms.is_none() && player.pet.as_ref().unwrap().hp > 0 { first_revival_ms = Some(unix_time_millis()); }
        thread::sleep(Duration::from_millis(1));
    }
    global.stop();
    let written_keepalives = keepalive.stop();
    let handled_keepalives = handled.load(Ordering::Acquire);
    assert!(written_keepalives >= 3 && handled_keepalives >= 3);
    let completed_ms = unix_time_millis();
    let observed = trace.stop().unwrap();
    let final_player = fixture.handler.active_player(fixture.owner.id).unwrap();
    let world_ticks = fixture.handler.world.metrics().unwrap().ticks;
    let (outbound_batches, outbound_started, outbound_waiting, outbound_live, outbound_joined) = outbound.stop(&mut fixture);
    let peer_messages = peer_wire.stop();
    let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -705);
    let peer_packets = real_pet_wire_packets(&peer_messages);
    let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[1], -706);
    let final_pet = final_player.pet.as_ref().unwrap();
    let accepted = owner_packets == original[0] && peer_packets == original[1] && outside_packets.is_empty()
        && observed.callbacks.len() == 53 && final_player.hp == 0 && (final_pet.hp, final_pet.mp) == (337, 779)
        && first_revival_ms.is_some_and(|revived| revived > death_after_ms + 50_000)
        && world_ticks > 0 && outbound_started && outbound_waiting && outbound_live && outbound_joined;
    if let Some(directory) = std::env::var_os("NRO_PET_REVIVAL_CAPTURE") {
        let output = std::path::PathBuf::from(directory);
        std::fs::write(output.join("native_setup_packets.tsv"), format!("owner_packets\tpeer_packets\toutside_packets\n{setup_owner}\t{setup_peer}\t{setup_outside}\n")).unwrap();
        std::fs::write(output.join("native_packets.tsv"), format!("owner_packets\tpeer_packets\toutside_packets\n{owner_packets}\t{peer_packets}\t{outside_packets}\n")).unwrap();
        use std::fmt::Write as _;
        let mut callbacks = String::from("callback\tstarted_ms\n");
        for (ordinal, at) in observed.callbacks.iter().enumerate() {
            writeln!(&mut callbacks, "{}\t{at}", ordinal + 1).unwrap();
        }
        std::fs::write(output.join("native_callbacks.tsv"), callbacks).unwrap();
        std::fs::write(output.join("native_outcome.json"), format!("{{\"accepted\":{accepted},\"callbacks\":{},\"death_before_ms\":{death_before_ms},\"death_after_ms\":{death_after_ms},\"started_ms\":{started_ms},\"completed_ms\":{completed_ms},\"first_revival_ms\":{},\"owner_hp\":{},\"pet_hp\":{},\"pet_mp\":{},\"world_ticks\":{world_ticks},\"outbound_batches\":{outbound_batches},\"outbound_worker_started\":{outbound_started},\"outbound_worker_waiting\":{outbound_waiting},\"outbound_worker_live_before_shutdown\":{outbound_live},\"outbound_worker_joined\":{outbound_joined},\"owner_bag_capacity\":0,\"direct_owner_update_calls\":false,\"forced_owner_due_inputs\":false,\"clock_stubbed\":false,\"raw_packets_filtered\":false,\"raw_packets_normalized\":false,\"death_setup_caller_matches_original\":false,\"source_socket_constructor_proven\":false,\"factory_jdbc_parity_proven\":false,\"goal_complete\":false}}\n", observed.callbacks.len(), first_revival_ms.map_or_else(|| "null".to_owned(), |at| at.to_string()), final_player.hp, final_pet.hp, final_pet.mp)).unwrap();
    }
    assert_eq!(observed.callbacks.len(), 53);
    assert_eq!(owner_packets, original[0]);
    assert_eq!(peer_packets, original[1]);
    assert!(outside_packets.is_empty());
    assert!(accepted);
    println!("LIVE_PET_REVIVAL_NATIVE callbacks=53 packet_deliveries=61 exact_original_stream_matches=2 actual_global_worker=1 actual_world_worker=1 actual_outbound_worker=1 clock_stubbed=0 direct_owner_updates=0 goal_complete=0");
}
