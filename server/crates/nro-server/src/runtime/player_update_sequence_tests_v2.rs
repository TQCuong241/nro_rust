fn reset_owner_update_sequence_input(
    handler: &RuntimeHandler,
    owner: SessionContext,
    peer: SessionContext,
    outside: SessionContext,
    fields: &[&str],
) {
    reset_charging_lifecycle_input(handler, owner, fields);
    let map_id = MapId(fields[23].parse().unwrap());
    assert_eq!(&fields[24..28], &["0", "2", "0", "0"]);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        for recipient in [owner, peer, outside] {
            let Some(SessionState::Active(active)) = sessions.get_mut(&recipient.id) else {
                panic!("Owner update input session is no longer active");
            };
            active.owner_next_update_at_ms = u64::MAX;
            if recipient.id != outside.id {
                active.player.map_id = map_id;
                active.player.main_task.id = fields[24].parse().unwrap();
                active.player.main_task.index = fields[25].parse().unwrap();
                active.player.main_task.count = fields[26].parse().unwrap();
            }
        }
    }
    reset_charging_world_player(handler, owner);
    reset_charging_world_player(handler, peer);
}
fn relocate_owner_update_input(handler: &RuntimeHandler, recipient: SessionContext, map_id: MapId) {
    let player = handler.active_player(recipient.id).unwrap();
    if player.map_id == map_id {
        return;
    }
    let response = handler.world.execute(WorldCommand::ChangeMap {
        player_id: player.id,
        map_id,
        position: player.position,
        preferred_zone: Some(ZoneId(0)),
    }).unwrap();
    let mut sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get_mut(&recipient.id) else {
        panic!("Owner update input session is no longer active");
    };
    active.player.map_id = map_id;
    active.bind_player_actor(&response);
}

fn seed_owner_update_sequence_stun(handler: &RuntimeHandler, owner: SessionContext, peer: SessionContext) {
    let map_id = handler.active_player(owner.id).unwrap().map_id;
    for recipient in [owner, peer] {
        relocate_owner_update_input(handler, recipient, MapId(0));
    }
    seed_charging_lifecycle_stun(handler, owner, peer);
    for recipient in [owner, peer] {
        relocate_owner_update_input(handler, recipient, map_id);
    }
    assert!(charging_lifecycle_controlled(handler, owner));
}

#[test]
fn owner_update_runtime_full_dispatch_matches_original_java() {
    use std::fmt::Write as _;
    let fixture = include_str!("../../testdata/player_update_sequence_java.tsv");
    let mut groups = Vec::<Vec<Vec<&str>>>::new();
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 28);
        if fields[2] == "0" {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(fields);
    }
    assert_eq!(groups.len(), 672);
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
    let mut catalog = runtime.catalog().as_ref().clone();
    for map_id in [0, 21, 22, 23] {
        catalog.maps.get_mut(&MapId(map_id)).unwrap().waypoints.clear();
    }
    *runtime.catalog_store.write().unwrap() = Arc::new(catalog);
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
    let excluded = 0;
    for group in &groups {
        let mut attempts = 0;
        let accepted = loop {
            attempts += 1;
            assert!(attempts <= 20_000, "Cannot observe a zero-width real controller scenario");
            reset_owner_update_sequence_input(&handler, owner, peer, outside, &group[0]);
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
                    "stun-on" => seed_owner_update_sequence_stun(&handler, owner, peer),
                    "stun-off" => {
                        reset_charging_world_player(&handler, owner);
                        assert!(!charging_lifecycle_controlled(&handler, owner));
                    }
                    "update" => {
                        {
                            let mut sessions = handler.sessions.lock().unwrap();
                            let Some(SessionState::Active(active)) = sessions.get_mut(&owner.id) else {
                                panic!("Owner update input session is no longer active");
                            };
                            active.owner_next_update_at_ms = 0;
                        }
                        if let Some(recharge) = handler.scheduled.lock().unwrap().energy_recharges.get_mut(&owner.id) {
                            recharge.last_tick_at_ms = unix_time_millis() - 1_000;
                        }
                        handler.dispatch_due_runtime_actions(Instant::now());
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
            expected.push(fields[21].to_owned());
            expected.push(fields[22].to_owned());
            expected.push(String::new());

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
    if let Some(path) = std::env::var_os("NRO_OWNER_UPDATE_SEQUENCE_CAPTURE") {
        let path = PathBuf::from(path);
        fs::write(&path, capture).unwrap();
        fs::write(path.with_extension("clocks.tsv"), clocks).unwrap();
    }
    println!("OWNER_UPDATE_SEQUENCE_NATIVE scenarios={} rows={rows} requests={requests} updates={updates} recipients=3 compared_fields=12 deliveries={deliveries} excluded_original_updater_packets={excluded} rejected_windows={rejected_windows} mismatches={mismatches}", groups.len());
    drop(clients);
    drop(network);
    drop(guard);
    assert_eq!(rows, 10_920);
    assert_eq!(requests, 1_120);
    assert_eq!(updates, 8_624);
    assert_eq!(excluded, 0);
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
