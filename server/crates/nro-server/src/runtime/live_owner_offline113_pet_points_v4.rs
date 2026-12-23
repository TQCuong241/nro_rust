struct Offline113WireGuard {
    sender: SessionSender,
    marker: Message,
    worker: Option<thread::JoinHandle<Vec<(u64, Message)>>>,
}

impl Offline113WireGuard {
    fn start(fixture: &mut LiveOwnerFixture, case: i32, recipient_index: usize) -> Self {
        let mut client = fixture.clients.remove(recipient_index);
        let sender = fixture.handler.outbound.read().unwrap()[&fixture.recipients[recipient_index].id].clone();
        let marker = Message::new(0, case.to_be_bytes().to_vec());
        let stop_marker = marker.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut messages = Vec::new();
            ready_tx.send(()).unwrap();
            loop {
                let message = read_message(&mut client.0, &mut client.1);
                if message == stop_marker { break; }
                messages.push((unix_time_millis(), message));
            }
            messages
        });
        ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        Self { sender, marker, worker: Some(worker) }
    }

    fn stop(&mut self) -> Vec<(u64, Message)> {
        self.sender.send(self.marker.clone()).unwrap();
        self.worker.take().unwrap().join().unwrap()
    }
}

impl Drop for Offline113WireGuard {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = self.sender.send(self.marker.clone());
            let _ = worker.join();
        }
    }
}

fn offline113_owner_fixture(fields: &[&str]) -> LiveOwnerFixture {
    let level = fields[21].parse::<i32>().unwrap();
    let map_id = MapId(fields[3].parse().unwrap());
    let (mut runtime, owner, previous_running, previous_worker) = active_test_runtime(AccountId(101), "offline113", |player| {
        *player = charging_runtime_player("hidden", "low", level);
        player.power = fields[8].parse().unwrap();
        player.map_id = map_id;
        player.main_task.index = 2;
        player.gold = 2_147_483_648;
        player.gems = 7;
        player.ruby = 11;
        let pet = player.pet.as_mut().unwrap();
        pet.hp = 337;
        pet.mp = 779;
        pet.skills = vec![nro_domain::LearnedSkill {
            template_id: SkillTemplateId(4), point: 1, last_used_at_ms: 0, current_level: 0,
        }];
    });
    previous_running.store(false, Ordering::Release);
    previous_worker.join().unwrap();
    let mut catalog = runtime.catalog().as_ref().clone();
    for identity in [0, 21, 22, 23, 113] {
        let map = catalog.maps.get_mut(&MapId(identity)).unwrap();
        map.waypoints.clear();
        map.mob_spawns.clear();
        map.npc_spawns.clear();
    }
    let world = World::from_catalog(&catalog).unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let worker = spawn_world(world, Arc::clone(&running), Duration::from_millis(10), 64).unwrap();
    runtime.world = worker.handle();
    *runtime.catalog_store.write().unwrap() = Arc::new(catalog);
    let loaded = runtime.active_player(owner.id).unwrap();
    assert!(runtime.activate_player(owner, loaded));
    let world = ChargingWorldGuard { running, worker: Some(worker) };
    let catalog = runtime.catalog();
    let (_, skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(level).unwrap()).unwrap();
    assert_eq!(skill.skill_id, fields[22].parse::<i16>().unwrap());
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
    let outside = add_active_test_player(&runtime, owner, AccountId(103), "phase-home", |player| {
        player.id = PlayerId(103);
        player.map_id = MapId(23);
        player.zone_id = ZoneId(0);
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
    runtime.client_profiles.lock().unwrap().insert(owner.id, nro_services::ClientProfile {
        client_type: 0, zoom_level: 1, is_gprs: false, width: 800, height: 600,
        is_qwerty: true, is_touch: false, platform: "desktop|2.3.1".to_owned(),
    });
    assert_eq!(runtime.client_version(owner.id), 231);
    let handler = Arc::new(runtime);
    let recipients = [owner, peer, outside];
    for recipient in recipients {
        assert_eq!(live_owner_deadline(&handler, recipient), u64::MAX);
    }
    let (network, clients, windows) = open_charging_controller_clients(&handler, &recipients);
    LiveOwnerFixture { handler, owner, recipients, clients, network: Some(network), windows, world: Some(world) }
}

fn live_offline113_fixture(fields: &[&str]) -> (LiveOwnerFixture, [i64; 2], u64) {
    let fixture = offline113_owner_fixture(fields);
    let effects = [LegacyItemTimeEffect::Blood, LegacyItemTimeEffect::Energy];
    let initial_ms = unix_time_millis();
    let (player, initial_stats) = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.owner_train_armor_sweep_at_ms = initial_ms;
        active.owner_point_recovery_at_ms = initial_ms;
        let pet = active.pet.as_mut().unwrap();
        pet.fusion_type = PET_FUSION_TYPE;
        pet.status = i8::from(PetStatus::Fusion);
        assert_eq!([pet.hp, pet.mp, pet.potential], [337, 779, 0]);
        for effect in effects {
            active.item_time.activate_legacy_effect(effect, 600_000, initial_ms);
        }
        active.refresh_derived_vitals_at(initial_ms);
        let stats = active.derived_stats_at(initial_ms);
        (active.as_ref().clone(), [stats.max_hp, stats.max_mp])
    };
    fixture.handler.world.execute(WorldCommand::UpdateCombat {
        player_id: player.id, combat: RuntimeHandler::combat_stats(&player),
    }).unwrap();
    fixture.handler.world.execute(WorldCommand::UpdatePlayerCombatState {
        player_id: player.id, effects: RuntimeHandler::combat_effects(&player, initial_ms), stamina: player.stamina,
    }).unwrap();
    let seeded_at = Instant::now();
    let seeded_ms = unix_time_millis();
    let pending = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        for effect in effects {
            active.item_time.activate_legacy_effect(effect, fields[5].parse().unwrap(), seeded_ms);
        }
        assert_eq!(live_fusion_stored_flags(active), [true, true, true]);
        nro_services::active_timed_item_states(active, seeded_ms)
    };
    assert_eq!(pending.len(), 2);
    for state in pending {
        assert_eq!(state.remaining_ms, fields[5].parse::<u64>().unwrap());
        fixture.handler.scheduled.lock().unwrap().timed_item_expiries.insert(
            (fixture.owner.id, state.state_key),
            PendingTimedItemExpiry { session: fixture.owner, state_key: state.state_key, icon_id: state.icon_id,
                completes_at: seeded_at + Duration::from_millis(state.remaining_ms) },
        );
    }
    let remaining_ms = fields[23].parse::<u64>().unwrap();
    let generation = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.pet.as_mut().unwrap().fusion_remaining_ms = remaining_ms;
        assert!(active.pet_actor.as_ref().is_some_and(|actor| actor.zone.is_none()));
        active.pet_fusion_generation
    };
    fixture.handler.scheduled.lock().unwrap().pet_fusions.insert(fixture.owner.id,
        PendingPetFusion { session: fixture.owner, completes_at: seeded_at + Duration::from_millis(remaining_ms), generation });
    (fixture, initial_stats, seeded_ms)
}


#[test]
fn live_owner_offline113_pet_home_packets_match_actual_java_player_run() {
    use std::fmt::Write as _;
    let reference = include_str!("../../testdata/live_owner_offline113_pet_java.tsv");
    let mut groups = std::collections::BTreeMap::<i32, Vec<Vec<&str>>>::new();
    for line in reference.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 40);
        groups.entry(fields[0].parse().unwrap()).or_default().push(fields);
    }
    let header = reference.lines().next().unwrap().split('\t').take(30).collect::<Vec<_>>().join("\t");
    let mut capture = header + "\tpet_map_id\thome_packets\tpet_registered\texact_oracle_match\n";
    let mut clocks = String::from("case\tcallback\tseeded_ms\tstarted_ms\tcallback_ms\trequest_before_ms\trequest_after_ms\tlast_use\tblood_clear_ms\tmana_clear_ms\tfusion_clear_ms\tworld_ticks\tworld_outbound_batches\tauthoritative_pet_map\tactor_pet_map\tregistration_witness\n");
    let mut cases = 0;
    let mut callbacks = 0;
    let mut deliveries = 0;
    let mut field_mismatches = 0;
    let mut temporal_mismatches = 0;
    let mut exact_matches = 0;
    let mut samples = Vec::new();
    assert_eq!(groups.len(), 28);
    for (case, oracles) in groups {
        assert_eq!(case, cases);
        assert_eq!(oracles.len(), 21);
        assert_eq!(oracles.iter().map(|oracle| oracle[35].parse::<i16>().unwrap()).collect::<Vec<_>>(), (-10..=10).collect::<Vec<_>>());
        let fields = &oracles[0];
        let expected = fields[..30].iter().chain(fields[37..40].iter()).copied().collect::<Vec<_>>();
        for oracle in &oracles { assert_eq!(oracle[..30].iter().chain(oracle[37..40].iter()).copied().collect::<Vec<_>>(), expected); }
        let (mut fixture, initial_stats, seeded_ms) = live_offline113_fixture(fields);
        let mut outbound = RealPetOutboundGuard::start(&mut fixture);
        let mut home_wire = Offline113WireGuard::start(&mut fixture, case, 2);
        let mut peer_wire = Offline113WireGuard::start(&mut fixture, case, 1);
        let started = Instant::now();
        let started_ms = unix_time_millis();
        fixture.handler.start_owner_updates(fixture.owner.id);
        let deadline = live_owner_deadline(&fixture.handler, fixture.owner);
        assert!(deadline >= started_ms + 500 && deadline <= unix_time_millis() + 500);
        let mut trace = LiveFusionTraceGuard::start(&fixture.handler, fixture.owner, deadline, [true, true, true]);
        let mut global = LiveOwnerWorkerGuard::start(&fixture.handler);
        let delay_ms = fields[4].parse::<u64>().unwrap();
        while started.elapsed().as_millis() < u128::from(delay_ms) { thread::sleep(Duration::from_millis(1)); }
        send_charging_input(&mut fixture.clients[0], &Message::new(-45, vec![0]));
        let marker = Message::new(0, case.to_be_bytes().to_vec());
        send_charging_input(&mut fixture.clients[0], &marker);
        let prefix = read_charging_barrier(&mut fixture.clients[0], &marker);
        let request = fixture.windows.recv_timeout(Duration::from_secs(3)).unwrap();
        while trace.observed_callbacks.load(Ordering::Acquire) < 3 {
            assert!(started.elapsed() < Duration::from_secs(6), "Live map113 callbacks did not arrive");
            thread::sleep(Duration::from_millis(1));
        }
        global.stop();
        let observed = trace.stop().unwrap();
        assert_eq!(observed.callbacks.len(), 3);
        assert!((490..=850).contains(&(observed.callbacks[0] - started_ms)));
        assert!(observed.callbacks.windows(2).all(|times| (990..=1200).contains(&(times[1] - times[0]))));
        assert!(request.last_use_after >= request.before.saturating_sub(1) && request.last_use_after <= request.after.saturating_sub(1));
        if delay_ms == 100 { assert!(request.after < observed.callbacks[0]); }
        else { assert!(request.before > observed.callbacks[0] && request.after < observed.callbacks[1]); }
        for index in 0..3 {
            let ordinal = usize::from(index == 2 && fields[23] == "1250");
            if !observed.clears_at_ms[index].is_some_and(|cleared| cleared >= observed.callbacks[ordinal] && cleared < observed.callbacks[ordinal + 1]) {
                temporal_mismatches += 1;
                if samples.len() < 24 { samples.push(format!("case={case} phase={index} clear={:?} callbacks={:?}", observed.clears_at_ms[index], observed.callbacks)); }
            }
        }
        let actor_zone = {
            let sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
            active.pet_actor.as_ref().and_then(|actor| actor.zone)
        };
        let registry = fixture.handler.world.execute(WorldCommand::UpdatePetCombatState { master_id: PlayerId(101), disciple_charm_active: false }).unwrap();
        assert!(registry.updates.is_empty());
        let registered = actor_zone.is_some() && actor_zone == registry.location;
        let pet_map = actor_zone.map_or(-1, |zone| i32::from(zone.map_id.0));
        let authoritative_map = registry.location.map_or(-1, |zone| i32::from(zone.map_id.0));
        let world_ticks = fixture.handler.world.metrics().unwrap().ticks;
        assert!(world_ticks > 0);
        let outbound_batches = outbound.stop(&mut fixture);
        let peer_packets = real_pet_wire_packets(&peer_wire.stop());
        let home_packets = real_pet_wire_packets(&home_wire.stop());
        let owner_tail = charging_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], case);
        let owner_packets = if prefix.is_empty() { owner_tail } else if owner_tail.is_empty() { prefix } else { format!("{prefix},{owner_tail}") };
        let actual = offline113_observable(&fixture, fields, Offline113Observed {
            initial_stats, last_use_written: request.last_use_after != 0,
            callbacks: observed.callbacks.len(), packets: [owner_packets, peer_packets, home_packets],
            pet_map, registered,
        });
        for (index, value) in actual.iter().enumerate() {
            if value != expected[index] {
                field_mismatches += 1;
                if samples.len() < 24 { samples.push(format!("case={case} field={index} native={value:?} source={:?}", expected[index])); }
            }
        }
        let exact = actual.iter().zip(&expected).all(|(actual, expected)| actual == expected);
        if exact { exact_matches += 1; }
        for packets in [&actual[18], &actual[19], &actual[31]] { deliveries += packets.split(',').filter(|value| !value.is_empty()).count(); }
        writeln!(&mut capture, "{}\t{exact}", actual.join("\t")).unwrap();
        for (ordinal, callback) in observed.callbacks.iter().enumerate() {
            writeln!(&mut clocks, "{case}\t{ordinal}\t{seeded_ms}\t{started_ms}\t{callback}\t{}\t{}\t{}\t{}\t{}\t{}\t{world_ticks}\t{outbound_batches}\t{authoritative_map}\t{pet_map}\t{registered}", request.before, request.after, request.last_use_after,
                observed.clears_at_ms[0].map_or(-1_i128, i128::from), observed.clears_at_ms[1].map_or(-1_i128, i128::from), observed.clears_at_ms[2].map_or(-1_i128, i128::from)).unwrap();
        }
        callbacks += observed.callbacks.len();
        cases += 1;
    }
    if let Some(path) = std::env::var_os("NRO_LIVE_OFFLINE113_CAPTURE") {
        let path = PathBuf::from(path);
        fs::write(&path, capture).unwrap();
        fs::write(path.with_extension("clocks.tsv"), clocks).unwrap();
    }
    println!("LIVE_OFFLINE113_NATIVE cases={cases} callbacks={callbacks} deliveries={deliveries} exact_source_oracle_matches={exact_matches} field_mismatches={field_mismatches} temporal_mismatches={temporal_mismatches} source_oracles=588 source_offsets=21 direct_owner_updates=0 forced_owner_due_inputs=0 actual_global_worker=1 actual_world_worker=1 actual_world_outbound_worker=1 incoming_encrypted_transport=1 pet_dead=0 raw_packets=1 source_internal_position_native_parity_proven=0 native_rng_stream_parity_proven=0 factory_jdbc_proven=0 samples={samples:?}");
    assert_eq!((cases, callbacks, exact_matches, field_mismatches, temporal_mismatches), (28, 84, 28, 0, 0), "Full map113 raw packet and registration parity differs: {samples:?}");
}

struct Offline113Observed {
    initial_stats: [i64; 2],
    last_use_written: bool,
    callbacks: usize,
    packets: [String; 3],
    pet_map: i32,
    registered: bool,
}

fn offline113_observable(fixture: &LiveOwnerFixture, fields: &[&str], observed: Offline113Observed) -> Vec<String> {
    let player = fixture.handler.active_player(fixture.owner.id).unwrap();
    let stats = player.derived_stats_at(0);
    let flags = live_fusion_stored_flags(&player);
    let (charging, last_unfusion_written) = {
        let scheduled = fixture.handler.scheduled.lock().unwrap();
        (scheduled.energy_recharges.contains_key(&fixture.owner.id), scheduled.last_pet_unfusions.contains_key(&fixture.owner.id))
    };
    let pet = player.pet.as_ref().unwrap();
    let pet_present = {
        let sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
        active.pet_actor.as_ref().is_some_and(|actor| actor.zone.is_some())
    };
    let skill = player.skills.iter().find(|skill| skill.template_id == SkillTemplateId(8)).unwrap();
    let skill_id = fixture.handler.catalog().skill_level(2, SkillTemplateId(8), skill.point).unwrap().1.skill_id;
    let [owner_packets, peer_packets, home_packets] = observed.packets;
    let mut actual = fields[..6].iter().map(|value| (*value).to_owned()).collect::<Vec<_>>();
    actual[3] = player.map_id.0.to_string();
    actual.extend([observed.initial_stats[0].to_string(), observed.initial_stats[1].to_string(), player.power.to_string(),
        stats.max_hp.to_string(), stats.max_mp.to_string(), player.hp.to_string(), player.mp.to_string(),
        fixture.handler.energy_recharge_count(fixture.owner.id).to_string(), charging.to_string(),
        observed.last_use_written.to_string(), flags[0].to_string(), flags[1].to_string(),
        owner_packets, peer_packets, observed.callbacks.to_string(), skill.point.to_string(),
        skill_id.to_string(), fields[23].to_owned(), pet.fusion_type.to_string(), pet.status.to_string(),
        pet.hp.to_string(), last_unfusion_written.to_string(), pet_present.to_string(), pet.mp.to_string(),
        observed.pet_map.to_string(), home_packets, observed.registered.to_string()]);
    assert_eq!(actual.len(), 33);
    actual
}
