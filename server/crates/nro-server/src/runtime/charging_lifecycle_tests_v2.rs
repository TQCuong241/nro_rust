#[derive(Clone, Copy)]
struct ChargingControllerWindow {
    before: u64,
    after: u64,
    last_use_before: u64,
    last_use_after: u64,
}

struct ChargingControllerTransport {
    runtime: Arc<RuntimeHandler>,
    recipients: Vec<SessionContext>,
    mappings: Mutex<HashMap<u64, SessionContext>>,
    ready: mpsc::Sender<u64>,
    windows: mpsc::Sender<ChargingControllerWindow>,
}

fn charging_last_use(handler: &RuntimeHandler, session_id: u64) -> u64 {
    handler.active_player(session_id).unwrap().skills.iter()
        .find(|skill| skill.template_id == SkillTemplateId(8)).unwrap().last_used_at_ms
}

impl SessionHandler for ChargingControllerTransport {
    fn ready(&self, session: SessionContext, sender: SessionSender) {
        let mut mappings = self.mappings.lock().unwrap();
        let mapped = self.recipients[mappings.len()];
        mappings.insert(session.id, mapped);
        self.runtime.outbound.write().unwrap().insert(mapped.id, sender);
        self.ready.send(mapped.id).unwrap();
    }

    fn handle(&self, session: SessionContext, message: Message) -> Vec<Message> {
        if message.command == 0 {
            return vec![message];
        }
        assert_eq!(message.command, -45);
        let mapped = self.mappings.lock().unwrap()[&session.id];
        let last_use_before = charging_last_use(&self.runtime, mapped.id);
        let before = unix_time_millis();
        let result = self.runtime.handle(mapped, message);
        let after = unix_time_millis();
        self.windows.send(ChargingControllerWindow {
            before, after, last_use_before,
            last_use_after: charging_last_use(&self.runtime, mapped.id),
        }).unwrap();
        result
    }
}

fn open_charging_controller_clients(
    handler: &Arc<RuntimeHandler>,
    recipients: &[SessionContext],
) -> (PacketServer, Vec<(TcpStream, CipherState)>, mpsc::Receiver<ChargingControllerWindow>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let (ready_tx, ready_rx) = mpsc::channel();
    let (window_tx, window_rx) = mpsc::channel();
    let transport = ChargingControllerTransport {
        runtime: Arc::clone(handler), recipients: recipients.to_vec(),
        mappings: Mutex::new(HashMap::new()), ready: ready_tx, windows: window_tx,
    };
    let config = ServerConfig {
        bind_addr: address, max_connections: recipients.len(), max_connections_per_ip: recipients.len(),
        io_worker_threads: 1, handler_worker_threads: 1,
        read_timeout: Duration::from_secs(10), accept_poll_interval: Duration::from_millis(1),
        ..ServerConfig::default()
    };
    let network = PacketServer {
        running,
        worker: Some(thread::spawn(move || TcpGameServer::new(config, transport).run(&server_running))),
    };
    let mut clients = Vec::new();
    for recipient in recipients {
        clients.push(connect(address));
        assert_eq!(ready_rx.recv_timeout(Duration::from_secs(3)).unwrap(), recipient.id);
    }
    (network, clients, window_rx)
}

fn send_charging_input(client: &mut (TcpStream, CipherState), message: &Message) {
    let wire = FrameCodec::new(1_024).encode_standard_encrypted(message, &mut client.1).unwrap();
    client.0.write_all(&wire).unwrap();
}

fn read_charging_barrier(client: &mut (TcpStream, CipherState), marker: &Message) -> String {
    use std::fmt::Write as _;
    let mut packets = Vec::new();
    loop {
        let message = read_message(&mut client.0, &mut client.1);
        if &message == marker {
            break;
        }
        assert!(packets.len() < 32, "Charging lifecycle barrier not reached");
        let mut packet = format!("{}:", message.command);
        for value in message.payload.iter() {
            write!(&mut packet, "{value:02x}").unwrap();
        }
        packets.push(packet);
    }
    packets.join(",")
}

fn charging_lifecycle_source_packets(packets: &str) -> String {
    packets.split(',').filter(|packet| !packet.is_empty()).filter(|packet| {
        let (command, payload) = packet.split_once(':').unwrap();
        match command.parse::<i8>().unwrap() {
            -30 => {
                assert!(payload.starts_with("04") || payload.starts_with("05")
                    || payload.starts_with("06") || payload.starts_with("0e"));
                true
            }
            44 | -45 => true,
            43 => false,
            command => panic!("Unexpected original lifecycle command: {command}"),
        }
    }).collect::<Vec<_>>().join(",")
}

fn reset_charging_world_player(handler: &RuntimeHandler, session: SessionContext) {
    let player = handler.active_player(session.id).unwrap();
    handler.world.execute(WorldCommand::Leave { player_id: player.id }).unwrap();
    let response = handler.world.execute(WorldCommand::Join {
        player: handler.world_player(&player, session.id), map_id: player.map_id,
        preferred_zone: Some(player.zone_id),
    }).unwrap();
    let mut sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
        panic!("Charging input session is no longer active");
    };
    active.bind_player_actor(&response);
}

fn charging_lifecycle_controlled(handler: &RuntimeHandler, session: SessionContext) -> bool {
    let player_id = handler.active_player(session.id).unwrap().id;
    match handler.world.execute(WorldCommand::ValidateSkillChannel { player_id }) {
        Ok(_) | Err(WorldError::PlayerDead(_)) => false,
        Err(WorldError::PlayerStunned) => true,
        result => panic!("Unexpected charging control observation: {result:?}"),
    }
}

fn seed_charging_lifecycle_stun(handler: &RuntimeHandler, owner: SessionContext, peer: SessionContext) {
    reset_charging_world_player(handler, peer);
    handler.world.execute(WorldCommand::UpdatePlayerTargeting {
        player_id: PlayerId(102), pk_type: nro_world::PK_ALL, flag: 0,
        kill_target: None, pvp_opponents: Vec::new(),
    }).unwrap();
    let mut combat_state = handler.capture_combat_context(peer.id).unwrap().combat_state;
    combat_state.activation_sets.solar_flare_duration_percent = 30_000;
    let response = handler.world.execute(WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(102), template_id: SkillTemplateId(6), status: 0,
        target_id: None, aim: None, combat_state,
    }).unwrap();
    assert!(response.updates.iter().any(|update| matches!(update.event,
        WorldEvent::EffectApplied { player_id: PlayerId(101), effect_id: 40, .. })));
    assert!(charging_lifecycle_controlled(handler, owner));
}

fn reset_charging_lifecycle_input(handler: &RuntimeHandler, session: SessionContext, fields: &[&str]) {
    let level = fields[3].parse::<i32>().unwrap();
    let vitals = if fields[9] == "dead" { "low" } else { fields[9] };
    let mut owner = charging_runtime_player(fields[5], vitals, level);
    let catalog = handler.catalog();
    let (_, skill) = catalog.skill_level(gender_code(owner.gender), SkillTemplateId(8), u8::try_from(level).unwrap()).unwrap();
    owner.power = owner.power.max(skill.power_required);
    assert_eq!(owner.power, fields[8].parse::<i64>().unwrap());
    assert_eq!(skill.skill_id, fields[4].parse::<i16>().unwrap());
    if fields[9] == "dead" {
        owner.hp = 0;
    }
    owner.gold = 2_147_483_648;
    owner.gems = 7;
    owner.ruby = 11;
    let seed_count = fields[10].parse::<u32>().unwrap();
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("Charging input owner is no longer active");
        };
        *active.player = owner.clone();
        active.energy_recharge_count = seed_count;
    }
    reset_charging_world_player(handler, session);
    let mut scheduled = handler.scheduled.lock().unwrap();
    scheduled.energy_recharges.remove(&session.id);
    if fields[11] == "true" {
        let mut recharge = nro_services::EnergyRechargeSession::new(
            session.id, owner.id, level, skill.skill_id, unix_time_millis(),
        );
        recharge.ticks_completed = seed_count;
        scheduled.energy_recharges.insert(session.id, recharge);
    }
}

#[test]
fn charging_runtime_incoming_controller_lifecycle_matches_original_java() {
    use std::fmt::Write as _;
    let fixture = include_str!("../../testdata/charging_lifecycle_java.tsv");
    let mut groups = Vec::<Vec<Vec<&str>>>::new();
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 23);
        if fields[2] == "0" {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(fields);
    }
    assert_eq!(groups.len(), 168);
    let (runtime, owner, running, worker) = active_test_runtime(AccountId(101), "chargewire", |player| {
        *player = charging_runtime_player("visible", "low", 1);
    });
    let guard = ChargingWorldGuard { running, worker: Some(worker) };
    let peer = add_active_test_player(&runtime, owner, AccountId(102), "phase-peer", |player| {
        player.id = PlayerId(102);
        player.pet = None;
        player.gender = Gender::Earth;
        player.power = 10_000_000_000;
        player.hp = 1_003;
        player.mp = 1_207;
        player.stamina = 30_000;
        player.max_stamina = 30_000;
        player.skills = vec![nro_domain::LearnedSkill {
            template_id: SkillTemplateId(6), point: 1, last_used_at_ms: 0, current_level: 0,
        }];
        player.selected_skill = Some(SkillTemplateId(6));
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
    let handler = Arc::new(runtime);
    let recipients = [owner, peer, outside];
    let (network, mut clients, windows) = open_charging_controller_clients(&handler, &recipients);
    let names = ["max_hp", "max_mp", "hp", "mp", "count", "charging", "controlled",
        "last_use_changed", "cooldown_write_offset", "owner_packets", "peer_packets", "outside_packets"];
    let mut capture = format!("case\tscenario\tstep\t{}\n", names.join("\t"));
    let mut clocks = String::from("case\tscenario\tstep\trequest\tbefore\tafter\tlast_use_before\tlast_use_after\n");
    let mut rejected_windows = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    let mut rows = 0;
    let mut requests = 0;
    let mut updates = 0;
    let mut deliveries = 0;
    let mut excluded = 0;
    for group in &groups {
        let mut attempts = 0;
        let accepted = loop {
            attempts += 1;
            assert!(attempts <= 20_000, "Cannot observe a zero-width real controller scenario");
            reset_charging_lifecycle_input(&handler, owner, &group[0]);
            let mut observations = Vec::new();
            let mut widened = false;
            for fields in group {
                let action = fields[7];
                let case = fields[0].parse::<i32>().unwrap();
                let last_use_before = charging_last_use(&handler, owner.id);
                let before = unix_time_millis();
                let mut window = None;
                let mut owner_packets = None;
                match action {
                    "observe" => {}
                    "seed-low" => {
                        let mut sessions = handler.sessions.lock().unwrap();
                        let Some(SessionState::Active(active)) = sessions.get_mut(&owner.id) else {
                            panic!("Charging owner is no longer active");
                        };
                        active.hp = 1;
                        active.mp = 1;
                        let combat = RuntimeHandler::combat_stats(active);
                        drop(sessions);
                        handler.world.execute(WorldCommand::UpdateCombat { player_id: PlayerId(101), combat }).unwrap();
                    }
                    "stun-on" => seed_charging_lifecycle_stun(&handler, owner, peer),
                    "stun-off" => {
                        reset_charging_world_player(&handler, owner);
                        assert!(!charging_lifecycle_controlled(&handler, owner));
                    }
                    "update" => {
                        let due = handler.scheduled.lock().unwrap().energy_recharges.get(&owner.id)
                            .map_or_else(unix_time_millis, |recharge| recharge.last_tick_at_ms + 1_000);
                        handler.tick_energy_recharges(due);
                    }
                    request if request.starts_with("request-") => {
                        if request.starts_with("request-ready-") {
                            let player = {
                                let mut sessions = handler.sessions.lock().unwrap();
                                let Some(SessionState::Active(active)) = sessions.get_mut(&owner.id) else {
                                    panic!("Charging owner is no longer active");
                                };
                                active.skills.iter_mut().find(|skill| skill.template_id == SkillTemplateId(8))
                                    .unwrap().last_used_at_ms = 0;
                                active.as_ref().clone()
                            };
                            let skill = handler.active_skill(&player, SkillTemplateId(8)).unwrap();
                            handler.world.execute(WorldCommand::LearnSkill { player_id: player.id, skill }).unwrap();
                            handler.world.execute(WorldCommand::SelectSkill { player_id: player.id, template_id: SkillTemplateId(8) }).unwrap();
                        }
                        let status = request.rsplit('-').next().unwrap().parse::<i8>().unwrap();
                        send_charging_input(&mut clients[0], &Message::new(-45, vec![u8::try_from(status).unwrap()]));
                        let marker = Message::new(0, case.to_be_bytes().to_vec());
                        send_charging_input(&mut clients[0], &marker);
                        owner_packets = Some(read_charging_barrier(&mut clients[0], &marker));
                        let measured = windows.recv_timeout(Duration::from_secs(3)).unwrap();
                        widened |= measured.before != measured.after;
                        window = Some(measured);
                    }
                    _ => panic!("Unknown original lifecycle input: {action}"),
                }
                let measured = window.unwrap_or(ChargingControllerWindow {
                    before, after: unix_time_millis(), last_use_before,
                    last_use_after: charging_last_use(&handler, owner.id),
                });
                let mut packets = Vec::new();
                for (index, recipient) in recipients.iter().enumerate() {
                    packets.push(if index == 0 && owner_packets.is_some() {
                        owner_packets.take().unwrap()
                    } else {
                        charging_wire_packets(&handler, recipient.id, &mut clients[index], case)
                    });
                }
                let player = handler.active_player(owner.id).unwrap();
                let stats = player.derived_stats_at(0);
                let changed = measured.last_use_before != measured.last_use_after;
                let offset = if changed {
                    (i128::from(measured.last_use_after) - i128::from(measured.before)).to_string()
                } else { String::new() };
                let charging = handler.scheduled.lock().unwrap().energy_recharges.contains_key(&owner.id);
                let values = vec![stats.max_hp.to_string(), stats.max_mp.to_string(), player.hp.to_string(), player.mp.to_string(),
                    handler.energy_recharge_count(owner.id).to_string(), charging.to_string(),
                    charging_lifecycle_controlled(&handler, owner).to_string(), changed.to_string(), offset,
                    packets[0].clone(), packets[1].clone(), packets[2].clone()];
                observations.push((values, measured));
            }
            if widened {
                rejected_windows += 1;
                continue;
            }
            break observations;
        };
        for (fields, (values, measured)) in group.iter().zip(accepted) {
            rows += 1;
            requests += usize::from(fields[7].starts_with("request-"));
            updates += usize::from(fields[7] == "update");
            let mut expected = fields[12..21].iter().map(|field| (*field).to_owned()).collect::<Vec<_>>();
            expected.push(charging_lifecycle_source_packets(fields[21]));
            expected.push(charging_lifecycle_source_packets(fields[22]));
            expected.push(String::new());
            for packet in fields[21].split(',').filter(|packet| !packet.is_empty()) {
                excluded += usize::from(packet.starts_with("43:"));
            }
            for value in &values[9..] {
                deliveries += value.split(',').filter(|packet| !packet.is_empty()).count();
            }
            for (index, name) in names.iter().enumerate() {
                if values[index] != expected[index] {
                    mismatches += 1;
                    if samples.len() < 24 {
                        samples.push(format!("case={} profile={} action={} {name}: native={:?}, original={:?}",
                            fields[0], fields[6], fields[7], values[index], expected[index]));
                    }
                }
            }
            writeln!(&mut capture, "{}\t{}\t{}\t{}", fields[0], fields[1], fields[2], values.join("\t")).unwrap();
            writeln!(&mut clocks, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], fields[2],
                fields[7].starts_with("request-"), measured.before, measured.after,
                measured.last_use_before, measured.last_use_after).unwrap();
        }
    }
    if let Some(path) = std::env::var_os("NRO_CHARGING_LIFECYCLE_CAPTURE") {
        let path = PathBuf::from(path);
        fs::write(&path, capture).unwrap();
        fs::write(path.with_extension("clocks.tsv"), clocks).unwrap();
    }
    println!("CHARGING_LIFECYCLE_NATIVE scenarios={} rows={rows} requests={requests} updates={updates} recipients=3 compared_fields=12 deliveries={deliveries} excluded_original_updater_packets={excluded} rejected_windows={rejected_windows} mismatches={mismatches}", groups.len());
    drop(clients);
    drop(network);
    drop(guard);
    assert_eq!(rows, 2_730);
    assert_eq!(requests, 280);
    assert_eq!(updates, 2_156);
    assert_eq!(excluded, 2_156);
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
