struct SolarPlayerTargetFixture {
    live: LiveOwnerFixture,
    extra: SessionContext,
    bystander: SessionContext,
    constructor_random: String,
}

impl SolarPlayerTargetFixture {
    fn capture_wire(&mut self, marker: i32) -> [String; 5] {
        let recipients = [self.live.owner, self.live.recipients[1], self.live.recipients[2], self.extra, self.bystander];
        std::array::from_fn(|index| revival_wire_packets(&self.live.handler, recipients[index].id, &mut self.live.clients[index], marker - i32::try_from(index).unwrap()))
    }
}

fn solar_player_target_fixture(fields: &[&str]) -> SolarPlayerTargetFixture {
    let seed = fields[3].parse::<i64>().unwrap();
    let point = fields[2].parse::<u8>().unwrap();
    let (mut runtime, owner, previous_running, previous_worker) = active_test_runtime(AccountId(101), "solartarget", |player| {
        *player = charging_runtime_player("visible", "low", 1);
        player.pet = None;
        player.gender = nro_domain::Gender::Earth;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = Position { x: 500, y: 300 };
        player.hp = 300;
        player.mp = 1207;
        player.stamina = 998;
        player.max_stamina = 1000;
        player.gems = 0;
        player.power = 2_000_000;
        player.main_task.index = 2;
        player.inventory_capacity = 0;
        player.inventory_slot_created_at_ms.clear();
        player.skills = vec![nro_domain::LearnedSkill { template_id: SkillTemplateId(6), point, last_used_at_ms: 0, current_level: 0 }];
        player.selected_skill = Some(SkillTemplateId(6));
        player.refresh_derived_vitals_at(unix_time_millis());
    });
    previous_running.store(false, Ordering::Release);
    previous_worker.join().unwrap();
    let mut catalog = runtime.catalog().as_ref().clone();
    let mut seeded_world = nro_world::World::with_random_seed(seed);
    for identity in [0, 21, 22, 23] {
        let map = catalog.maps.get_mut(&MapId(identity)).unwrap();
        map.waypoints.clear();
        map.mob_spawns.clear();
        map.npc_spawns.clear();
        for zone in 0..map.zones {
            seeded_world.add_zone(nro_world::Zone::with_content(map.id, ZoneId(zone), usize::try_from(map.max_players_per_zone).unwrap(), Vec::new())).unwrap();
        }
    }
    assert_eq!(catalog.maps[&MapId(0)].map_type, 0);
    let initial_world = format!("{seeded_world:?}");
    let prefix = "random: JavaRandom { state: ";
    assert_eq!(initial_world.matches(prefix).count(), 1);
    let start = initial_world.find(prefix).unwrap() + "random: ".len();
    let end = start + initial_world[start..].find('}').unwrap() + 1;
    let constructor_random = initial_world[start..end].to_owned();
    assert_eq!(constructor_random, format!("JavaRandom {{ state: {} }}", fields[14]));
    assert!(initial_world.contains("random_seed_explicit: true"));
    let running = Arc::new(AtomicBool::new(true));
    let worker = spawn_world(seeded_world, Arc::clone(&running), Duration::from_millis(10), 64).unwrap();
    runtime.world = worker.handle();
    *runtime.catalog_store.write().unwrap() = Arc::new(catalog);
    assert!(runtime.activate_player(owner, runtime.active_player(owner.id).unwrap()));
    let world = ChargingWorldGuard { running, worker: Some(worker) };
    let peer = add_active_test_player(&runtime, owner, AccountId(102), "solar-peer", |player| {
        player.id = PlayerId(102);
        player.pet = None;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = Position { x: fields[6].parse().unwrap(), y: fields[7].parse().unwrap() };
        player.hp = 300;
        player.mp = 1207;
        player.stamina = 0;
        player.max_stamina = 0;
        player.skills.clear();
        player.selected_skill = None;
    });
    let peer_snapshot = runtime.active_player(peer.id).unwrap();
    let mut peer_input = runtime.world_player(&peer_snapshot, peer.id);
    peer_input.activation_sets.solar_flare_immune = fields[10].parse().unwrap();
    runtime.world.execute(WorldCommand::Leave { player_id: peer_snapshot.id }).unwrap();
    let joined = runtime.world.execute(WorldCommand::Join { player: peer_input, map_id: MapId(0), preferred_zone: Some(ZoneId(0)) }).unwrap();
    {
        let mut sessions = runtime.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&peer.id) else { unreachable!() };
        active.bind_player_actor(&joined);
    }
    reset_charging_world_player(&runtime, owner);
    let outside = add_active_test_player(&runtime, owner, AccountId(103), "solar-outside", |player| {
        player.id = PlayerId(103);
        player.pet = None;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(1);
        player.skills.clear();
        player.selected_skill = None;
    });
    let extra = add_active_test_player(&runtime, owner, AccountId(202), "solar-extra", |player| {
        player.id = PlayerId(202);
        player.pet = None;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = Position { x: fields[8].parse().unwrap(), y: fields[9].parse().unwrap() };
        player.hp = 300;
        player.mp = 1207;
        player.skills.clear();
        player.selected_skill = None;
    });
    let bystander = add_active_test_player(&runtime, owner, AccountId(404), "solar-bystander", |player| {
        player.id = PlayerId(404);
        player.pet = None;
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = Position { x: 1500, y: 300 };
        player.hp = 300;
        player.mp = 1207;
        player.skills.clear();
        player.selected_skill = None;
    });
    if matches!(fields[1], "high-id-first" | "peer-leaves-and-rejoins") { reset_charging_world_player(&runtime, peer); }
    runtime.world.execute(WorldCommand::UpdatePlayerTargeting {
        player_id: PlayerId(101), pk_type: nro_world::PK_ALL, flag: 0, kill_target: None, pvp_opponents: Vec::new(),
    }).unwrap();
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
        active.owner_point_recovery_at_ms = 0;
        active.owner_stamina_recovery_at_ms = 0;
    }
    let recipients = [owner, peer, outside];
    let all_recipients = [owner, peer, outside, extra, bystander];
    let (network, clients, _) = open_revival_clients(&handler, &all_recipients);
    let (windows_sender, windows) = mpsc::channel();
    drop(windows_sender);
    let live = LiveOwnerFixture { handler, owner, recipients, clients, network: Some(network), windows, world: Some(world) };
    SolarPlayerTargetFixture { live, extra, bystander, constructor_random }
}

#[test]
fn owner_solar_flare_hit_players_match_original_complete_wire_and_rng_inputs() {
    use std::{fmt::Write as _, fs};
    let original = include_str!("../../testdata/owner_solar_flare_target_java_points.tsv");
    assert_eq!(original.lines().count(), 49);
    let mut capture = String::from("case\tscenario\tpoint\tseed\tconstructor_random\tused\tlearned_clock_changed\thp\tmp\tstamina\tpeer_blinded\textra_blinded\tbystander_blinded\towner_reply_packets\towner_wire_packets\tpeer_packets\textra_packets\tbystander_packets\toutside_packets\n");
    let mut clocks = String::from("case\tuse_entered_ms\tuse_completed_ms\tlearned_clock_before\tlearned_clock_after\n");
    let mut phases = String::from("case\tscenario\tphase\towner_reply_packets\towner_wire_packets\tpeer_packets\textra_packets\tbystander_packets\toutside_packets\n");
    let render_messages = |messages: &[nro_protocol::Message]| {
        let mut stream = String::new();
        for (index, message) in messages.iter().enumerate() {
            if index > 0 { stream.push(','); }
            write!(&mut stream, "{}:", message.command).unwrap();
            for value in message.payload.iter() { write!(&mut stream, "{value:02x}").unwrap(); }
        }
        stream
    };
    let packet_count = |stream: &str| if stream.is_empty() { 0 } else { stream.split(',').count() };
    let mut cases = 0;
    let mut admitted = 0;
    let mut deliveries = 0;
    let mut semantic_errors = 0;
    let mut clock_errors = 0;
    let mut wire_errors = 0;
    let mut samples = Vec::new();
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 27);
        let mut fixture = solar_player_target_fixture(&fields);
        let setup = fixture.capture_wire(-2400);
        writeln!(&mut phases, "{}\t{}\tsetup\t\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], setup[0], setup[1], setup[3], setup[4], setup[2]).unwrap();
        let ready = fixture.capture_wire(-2410);
        writeln!(&mut phases, "{}\t{}\tready\t\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], ready[0], ready[1], ready[3], ready[4], ready[2]).unwrap();
        for stream in &ready { wire_errors += usize::from(!stream.is_empty()); }
        let before = fixture.live.handler.active_player(fixture.live.owner.id).unwrap().skills[0].last_used_at_ms;
        let entered = unix_time_millis();
        let replies = fixture.live.handler.handle(fixture.live.owner, nro_protocol::Message::new(-45, vec![0]));
        let completed = unix_time_millis();
        let player = fixture.live.handler.active_player(fixture.live.owner.id).unwrap();
        let after = player.skills[0].last_used_at_ms;
        let changed = after != before;
        let wire = fixture.capture_wire(-2420);
        let owner_reply = render_messages(&replies);
        let used = wire[0].split(',').any(|packet| packet.starts_with("-45:00")) || owner_reply.split(',').any(|packet| packet.starts_with("-45:00"));
        let mut blinded = [false; 3];
        for (index, identity) in [102, 202, 404].into_iter().enumerate() {
            blinded[index] = match fixture.live.handler.world.execute(WorldCommand::ValidateSkillChannel { player_id: PlayerId(identity) }) {
                Err(WorldError::PlayerStunned) => true,
                Ok(_) => false,
                error => panic!("Unexpected target control observation: {error:?}"),
            };
            let expected = fields[12].split(',').any(|value| value == identity.to_string());
            if blinded[index] != expected { semantic_errors += 1; samples.push(format!("case={} target={identity} blinded={} original={expected}", fields[0], blinded[index])); }
        }
        let valid_clock = before == 0 && changed == fields[19].parse::<bool>().unwrap() && after >= entered.saturating_sub(1) && after <= completed;
        clock_errors += usize::from(!valid_clock);
        for (name, actual, expected) in [("used", used.to_string(), "true"), ("hp", player.hp.to_string(), fields[16]), ("mp", player.mp.to_string(), fields[17]), ("stamina", player.stamina.to_string(), fields[18])] {
            if actual != expected { semantic_errors += 1; samples.push(format!("case={} {name} native={actual:?} original={expected:?}", fields[0])); }
        }
        for (name, actual, expected) in [("owner_reply", owner_reply.as_str(), ""), ("owner_wire", wire[0].as_str(), fields[22]), ("peer", wire[1].as_str(), fields[23]), ("extra", wire[3].as_str(), fields[24]), ("bystander", wire[4].as_str(), fields[25]), ("outside", wire[2].as_str(), fields[26])] {
            if actual != expected { wire_errors += 1; samples.push(format!("case={} {name} native={actual:?} original={expected:?}", fields[0])); }
        }
        admitted += usize::from(used);
        deliveries += replies.len() + wire.iter().map(|stream| packet_count(stream)).sum::<usize>();
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{used}\t{changed}\t{}\t{}\t{}\t{}\t{}\t{}\t{owner_reply}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], fields[2], fields[3], fixture.constructor_random, player.hp, player.mp, player.stamina, blinded[0], blinded[1], blinded[2], wire[0], wire[1], wire[3], wire[4], wire[2]).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{before}\t{after}", fields[0]).unwrap();
        writeln!(&mut phases, "{}\t{}\tused\t{owner_reply}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], wire[0], wire[1], wire[3], wire[4], wire[2]).unwrap();
        cases += 1;
    }
    for (name, contents) in [("NRO_OWNER_SOLAR_TARGET_CAPTURE", capture), ("NRO_OWNER_SOLAR_TARGET_TIMES", clocks), ("NRO_OWNER_SOLAR_TARGET_PHASE", phases)] {
        if let Ok(path) = std::env::var(name) { fs::write(path, contents).unwrap(); }
    }
    eprintln!("OWNER_SOLAR_TARGET_REFERENCE cases={cases} uses={admitted} deliveries={deliveries} semantic_errors={semantic_errors} clock_errors={clock_errors} wire_errors={wire_errors}");
    for sample in samples { eprintln!("{sample}"); }
    assert_eq!(cases, 48);
    assert_eq!(admitted, 48);
    assert_eq!(clock_errors, 0);
    assert_eq!(semantic_errors, 0);
    assert_eq!(wire_errors, 0);
    assert_eq!(deliveries, 752);
}
