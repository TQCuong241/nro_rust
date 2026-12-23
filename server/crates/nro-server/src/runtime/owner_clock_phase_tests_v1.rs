#[test]
fn owner_clock_phase_predecessor_delays_match_actual_original_player_update() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_clock_phase_java_points.tsv");
    assert_eq!(original.lines().count(), 5);
    let expected = original.lines().take(4).map(|line| format!("{line}\n")).collect::<String>();
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut clocks = String::from("case\tcallback_ms\tphase_entered_ms\tphase_completed_ms\trecovery_before\trecovery_after\tstamina_before\tstamina_after\thealing_clock_inside_phase\tstamina_clock_correct\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut clock_errors = 0;
    for line in original.lines().skip(1).take(3) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 8);
        let case_id = fields[0].parse::<usize>().unwrap();
        let mut fixture = passive_owner_fixture(&passive_source_fields("initial"));
        fixture.handler.start_owner_updates(fixture.owner.id);
        while unix_time_millis() < live_owner_deadline(&fixture.handler, fixture.owner) { thread::sleep(Duration::from_millis(1)); }
        drain_training_armor_setup(&mut fixture);
        let callback = unix_time_millis();
        let recovery_before = if case_id == 2 { callback - 30_000 } else { 0 };
        let stamina_before = match case_id { 1 => callback - 59_000, 2 => callback, _ => 0 };
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.owner_point_recovery_at_ms = recovery_before;
            active.owner_stamina_recovery_at_ms = stamina_before;
        }
        if case_id != 0 { thread::sleep(Duration::from_millis(1_500)); }
        let entered = unix_time_millis();
        fixture.handler.tick_owner_updates(callback);
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let healing_clock_inside_phase = recovery_after >= entered && recovery_after <= completed;
        let stamina_clock_correct = if case_id == 2 { stamina_after == stamina_before } else { stamina_after >= entered && stamina_after <= completed };
        if !healing_clock_inside_phase { clock_errors += 1; }
        if !stamina_clock_correct { clock_errors += 1; }
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -931);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -932);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -933);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|packets| if packets.is_empty() { 0 } else { packets.split(',').count() }).sum::<usize>();
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], player.hp, player.mp, player.stamina, owner_packets, peer_packets, outside_packets).unwrap();
        writeln!(&mut clocks, "{case_id}\t{callback}\t{entered}\t{completed}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{healing_clock_inside_phase}\t{stamina_clock_correct}").unwrap();
        if case_id == 1 { assert!(callback - stamina_before == 59_000 && entered - stamina_before > 60_000); }
        if case_id == 2 { assert!(callback - recovery_before == 30_000 && entered - recovery_before > 30_000 && entered - stamina_before < 60_000); }
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CLOCK_PHASE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CLOCK_PHASE_TIMES") { fs::write(path, &clocks).unwrap(); }
    println!("OWNER_CLOCK_PHASE cases={cases} deliveries={deliveries} clock_errors={clock_errors}");
    assert_eq!(cases, 3);
    assert_eq!(capture, expected);
    assert_eq!(deliveries, 14);
    assert_eq!(clock_errors, 0);
}
