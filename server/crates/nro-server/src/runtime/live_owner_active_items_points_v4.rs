#[derive(Default)]
struct LiveItemTraceResult {
    callbacks: Vec<u64>,
    clears_at_ms: [Option<u64>; 2],
}

struct LiveItemTraceGuard {
    running: Arc<AtomicBool>,
    observed_callbacks: Arc<std::sync::atomic::AtomicUsize>,
    worker: Option<thread::JoinHandle<LiveItemTraceResult>>,
}

fn live_item_stored_flags(player: &PlayerSnapshot) -> [bool; 2] {
    [LegacyItemTimeEffect::Blood, LegacyItemTimeEffect::Energy]
        .map(|effect| player.item_time.legacy_effect_remaining_ms(effect, 0) > 0)
}

impl LiveItemTraceGuard {
    fn start(handler: &Arc<RuntimeHandler>, owner: SessionContext, initial_deadline: u64, flags: [bool; 2]) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let observed_callbacks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (ready_tx, ready_rx) = mpsc::channel();
        let runtime = Arc::clone(handler);
        let observer_running = Arc::clone(&running);
        let observed = Arc::clone(&observed_callbacks);
        let worker = thread::spawn(move || {
            let mut result = LiveItemTraceResult::default();
            let mut previous_deadline = initial_deadline;
            let mut previous_flags = flags;
            let mut first_sample = true;
            while observer_running.load(Ordering::Acquire) {
                let (deadline, current_flags) = {
                    let sessions = runtime.sessions.lock().unwrap();
                    let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
                        panic!("Live item owner is no longer active");
                    };
                    (active.owner_next_update_at_ms, live_item_stored_flags(active))
                };
                let sampled_ms = unix_time_millis();
                if first_sample {
                    assert_eq!(deadline, initial_deadline);
                    assert_eq!(current_flags, flags);
                    ready_tx.send(()).unwrap();
                    first_sample = false;
                }
                if deadline != previous_deadline {
                    assert!(deadline >= previous_deadline + 990 && deadline <= previous_deadline + 1_200);
                    result.callbacks.push(deadline - 1_000);
                    previous_deadline = deadline;
                }
                for index in 0..2 {
                    if previous_flags[index] && !current_flags[index] {
                        assert!(result.clears_at_ms[index].is_none());
                        result.clears_at_ms[index] = Some(sampled_ms);
                    }
                }
                previous_flags = current_flags;
                observed.store(result.callbacks.len(), Ordering::Release);
                thread::sleep(Duration::from_millis(1));
            }
            result
        });
        ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        Self { running, observed_callbacks, worker: Some(worker) }
    }

    fn stop(&mut self) -> Option<LiveItemTraceResult> {
        self.running.store(false, Ordering::Release);
        self.worker.take().map(|worker| worker.join().unwrap())
    }
}

impl Drop for LiveItemTraceGuard {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn live_active_item_fixture(fields: &[&str]) -> (LiveOwnerFixture, [bool; 2], [i64; 2], u64) {
    let input = [fields[0], fields[21], fields[22], fields[2], fields[3], fields[4], fields[8]];
    let fixture = live_owner_fixture(&input);
    let flags = match fields[1] {
        "none" => [false, false], "blood" => [true, false], "mana" => [false, true], "both" => [true, true],
        _ => panic!("Unknown actual item input profile"),
    };
    let effects = [LegacyItemTimeEffect::Blood, LegacyItemTimeEffect::Energy];
    let initial_ms = unix_time_millis();
    let (player, initial_stats) = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.owner_train_armor_sweep_at_ms = initial_ms;
        active.owner_point_recovery_at_ms = initial_ms;
        for (effect, enabled) in effects.iter().zip(flags) {
            if enabled { active.item_time.activate_legacy_effect(*effect, 600_000, initial_ms); }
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
        for (effect, enabled) in effects.iter().zip(flags) {
            if enabled { active.item_time.activate_legacy_effect(*effect, fields[5].parse().unwrap(), seeded_ms); }
        }
        assert_eq!(live_item_stored_flags(active), flags);
        nro_services::active_timed_item_states(active, seeded_ms)
    };
    assert_eq!(pending.len(), flags.into_iter().filter(|enabled| *enabled).count());
    for state in pending {
        assert_eq!(state.remaining_ms, fields[5].parse::<u64>().unwrap());
        fixture.handler.scheduled.lock().unwrap().timed_item_expiries.insert(
            (fixture.owner.id, state.state_key),
            PendingTimedItemExpiry { session: fixture.owner, state_key: state.state_key, icon_id: state.icon_id,
                completes_at: seeded_at + Duration::from_millis(state.remaining_ms) },
        );
    }
    (fixture, flags, initial_stats, seeded_ms)
}

#[test]
fn live_owner_item_expiry_pipeline_matches_actual_java_player_run() {
    use std::fmt::Write as _;
    let reference = include_str!("../../testdata/live_owner_active_items_java.tsv");
    let mut capture = reference.lines().next().unwrap().to_owned() + "\toutside_packets\n";
    let mut clocks = String::from("case\tcallback\tseeded_ms\tstarted_ms\tcallback_ms\trequest_before_ms\trequest_after_ms\tlast_use\tblood_clear_ms\tmana_clear_ms\n");
    let mut cases = 0;
    let mut callbacks = 0;
    let mut deliveries = 0;
    let mut field_mismatches = 0;
    let mut temporal_mismatches = 0;
    let mut samples = Vec::new();
    for line in reference.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 23);
        let case = fields[0].parse::<i32>().unwrap();
        let (mut fixture, flags, initial_stats, seeded_ms) = live_active_item_fixture(&fields);
        let started = Instant::now();
        let started_ms = unix_time_millis();
        assert!(started_ms >= seeded_ms && started_ms <= seeded_ms + 10);
        fixture.handler.start_owner_updates(fixture.owner.id);
        let initial_deadline = live_owner_deadline(&fixture.handler, fixture.owner);
        assert!(initial_deadline >= started_ms + 500 && initial_deadline <= unix_time_millis() + 500);
        let mut trace = LiveItemTraceGuard::start(&fixture.handler, fixture.owner, initial_deadline, flags);
        let mut global = LiveOwnerWorkerGuard::start(&fixture.handler);
        let delay = Duration::from_millis(fields[4].parse().unwrap());
        while started.elapsed() < delay { thread::sleep(Duration::from_millis(1)); }
        send_charging_input(&mut fixture.clients[0], &Message::new(-45, vec![0]));
        let marker = Message::new(0, case.to_be_bytes().to_vec());
        send_charging_input(&mut fixture.clients[0], &marker);
        let prefix = read_charging_barrier(&mut fixture.clients[0], &marker);
        let request = fixture.windows.recv_timeout(Duration::from_secs(3)).unwrap();
        while trace.observed_callbacks.load(Ordering::Acquire) < 3 {
            assert!(started.elapsed() < Duration::from_secs(6), "Live item callbacks did not arrive");
            thread::sleep(Duration::from_millis(1));
        }
        global.stop();
        let observed = trace.stop().unwrap();
        assert_eq!(observed.callbacks.len(), 3);
        assert!((490..=850).contains(&(observed.callbacks[0] - started_ms)));
        assert!(request.last_use_after >= request.before.saturating_sub(1) && request.last_use_after <= request.after.saturating_sub(1));
        if fields[4] == "100" { assert!(request.after < observed.callbacks[0]); }
        else { assert!(request.before > observed.callbacks[0] && request.after < observed.callbacks[1]); }
        for (index, enabled) in flags.iter().enumerate() {
            let valid = if *enabled {
                observed.clears_at_ms[index].is_some_and(|cleared| cleared >= observed.callbacks[0] && cleared < observed.callbacks[1])
            } else { observed.clears_at_ms[index].is_none() };
            if !valid {
                temporal_mismatches += 1;
                if samples.len() < 20 { samples.push(format!("case={case} effect={index} clear={:?} first_callback={}", observed.clears_at_ms[index], observed.callbacks[0])); }
            }
        }
        let mut packets = Vec::new();
        for (index, recipient) in fixture.recipients.iter().enumerate() {
            let tail = charging_wire_packets(&fixture.handler, recipient.id, &mut fixture.clients[index], case);
            packets.push(if index == 0 && !prefix.is_empty() {
                if tail.is_empty() { prefix.clone() } else { format!("{prefix},{tail}") }
            } else { tail });
        }
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats_at(0);
        let remaining_flags = live_item_stored_flags(&player);
        let charging = fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id);
        let values = [initial_stats[0].to_string(), initial_stats[1].to_string(), player.power.to_string(),
            stats.max_hp.to_string(), stats.max_mp.to_string(), player.hp.to_string(), player.mp.to_string(),
            fixture.handler.energy_recharge_count(fixture.owner.id).to_string(), charging.to_string(),
            (request.last_use_after != 0).to_string(), remaining_flags[0].to_string(), remaining_flags[1].to_string(),
            packets[0].clone(), packets[1].clone(), observed.callbacks.len().to_string()];
        for (index, value) in values.iter().enumerate() {
            if value != fields[index + 6] {
                field_mismatches += 1;
                if samples.len() < 20 { samples.push(format!("case={case} field={} native={value:?} source={:?}", index + 6, fields[index + 6])); }
            }
        }
        if !packets[2].is_empty() { field_mismatches += 1; samples.push(format!("case={case} outside packets={:?}", packets[2])); }
        for packet in &packets { deliveries += packet.split(',').filter(|value| !value.is_empty()).count(); }
        let skill = player.skills.iter().find(|skill| skill.template_id == SkillTemplateId(8)).unwrap();
        let skill_id = fixture.handler.catalog().skill_level(2, SkillTemplateId(8), skill.point).unwrap().1.skill_id;
        assert_eq!(skill.point.to_string(), fields[21]);
        assert_eq!(skill_id.to_string(), fields[22]);
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}", fields[..6].join("\t"), values.join("\t"), skill.point, skill_id, packets[2]).unwrap();
        for (ordinal, callback) in observed.callbacks.iter().enumerate() {
            writeln!(&mut clocks, "{case}\t{ordinal}\t{seeded_ms}\t{started_ms}\t{callback}\t{}\t{}\t{}\t{}\t{}",
                request.before, request.after, request.last_use_after,
                observed.clears_at_ms[0].map_or(-1_i128, i128::from), observed.clears_at_ms[1].map_or(-1_i128, i128::from)).unwrap();
        }
        callbacks += observed.callbacks.len();
        cases += 1;
    }
    if let Some(path) = std::env::var_os("NRO_LIVE_ACTIVE_ITEMS_CAPTURE") {
        let path = PathBuf::from(path);
        fs::write(&path, capture).unwrap();
        fs::write(path.with_extension("clocks.tsv"), clocks).unwrap();
    }
    println!("LIVE_ACTIVE_ITEMS_NATIVE cases={cases} callbacks={callbacks} deliveries={deliveries} field_mismatches={field_mismatches} temporal_mismatches={temporal_mismatches} direct_owner_updates=0 forced_owner_due_inputs=0 actual_global_worker=1 actual_expiry_input_metadata=1 incoming_encrypted_transport=1");
    assert_eq!(cases, 64);
    assert_eq!(field_mismatches, 0, "{}", samples.join("\n"));
    assert_eq!(temporal_mismatches, 0, "{}", samples.join("\n"));
}
