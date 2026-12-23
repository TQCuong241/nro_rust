#[test]
fn owner_armor_clock_predecessor_delays_match_actual_original_player_update() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_armor_clock_java_points.tsv");
    assert_eq!(original.lines().count(), 4);
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut clocks = String::from("case\tcallback_ms\tphase_entered_ms\tphase_completed_ms\tarmor_before\tarmor_after\tarmor_clock_correct\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut clock_errors = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 9);
        let case_id = fields[0].parse::<usize>().unwrap();
        let due = fields[5].parse::<bool>().unwrap();
        let mut fixture = passive_owner_fixture(&passive_source_fields("initial"));
        fixture.handler.start_owner_updates(fixture.owner.id);
        while unix_time_millis() < live_owner_deadline(&fixture.handler, fixture.owner) {
            thread::sleep(Duration::from_millis(1));
        }
        drain_training_armor_setup(&mut fixture);
        let callback = unix_time_millis();
        let armor_before = match case_id { 0 => 0, 1 => callback - 59_000, 2 => callback, _ => unreachable!() };
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.owner_point_recovery_at_ms = 0;
            active.owner_stamina_recovery_at_ms = callback;
            active.owner_train_armor_sweep_at_ms = armor_before;
        }
        if case_id != 0 { thread::sleep(Duration::from_millis(1_500)); }
        let entered = unix_time_millis();
        fixture.handler.tick_owner_updates(callback);
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let armor_after = {
            let sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
            active.owner_train_armor_sweep_at_ms
        };
        let armor_clock_correct = if due { armor_after >= entered && armor_after <= completed } else { armor_after == armor_before };
        let armor_advanced = armor_after != armor_before;
        if !armor_clock_correct { clock_errors += 1; }
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -951);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -952);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -953);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|packets| if packets.is_empty() { 0 } else { packets.split(',').count() }).sum::<usize>();
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], player.hp, player.mp, player.stamina, armor_advanced, owner_packets, peer_packets, outside_packets).unwrap();
        writeln!(&mut clocks, "{case_id}\t{callback}\t{entered}\t{completed}\t{armor_before}\t{armor_after}\t{armor_clock_correct}").unwrap();
        if case_id == 1 { assert!(callback - armor_before == 59_000 && entered - armor_before > 60_000); }
        if case_id == 2 { assert!(entered - armor_before < 60_000); }
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_ARMOR_CLOCK_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_ARMOR_CLOCK_TIMES") { fs::write(path, &clocks).unwrap(); }
    println!("OWNER_ARMOR_CLOCK cases={cases} deliveries={deliveries} clock_errors={clock_errors}");
    assert_eq!(cases, 3);
    assert_eq!(capture, original);
    assert_eq!(deliveries, 18);
    assert_eq!(clock_errors, 0);
}
