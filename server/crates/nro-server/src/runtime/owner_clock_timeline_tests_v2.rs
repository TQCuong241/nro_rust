#[test]
fn owner_clock_timeline_replays_actual_original_npoint_update_and_publication_boundaries() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_npoint_clock_java_points.tsv");
    let original_clocks = include_str!("../../testdata/owner_npoint_clock_java_clocks.tsv");
    let original_publication = include_str!("../../testdata/owner_npoint_clock_java_publication.tsv");
    assert_eq!(original.lines().count(), 5);
    assert_eq!(original_clocks.lines().count(), 5);
    assert_eq!(original_publication.lines().count(), 16);
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut cases = 0;
    let mut deliveries = 0;
    let mut clock_reads = 0;
    for (line, clock_line) in original.lines().skip(1).zip(original_clocks.lines().skip(1)) {
        let fields = line.split('\t').collect::<Vec<_>>();
        let times = clock_line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 8);
        assert_eq!(times.len(), 10);
        assert_eq!(fields[0], times[0]);
        let source_times = times[1..].iter().map(|time| time.parse::<i64>().unwrap()).collect::<Vec<_>>();
        let recovery_before = u64::try_from(source_times[3]).unwrap();
        let recovery_after = u64::try_from(source_times[4]).unwrap();
        let stamina_before = u64::try_from(source_times[5]).unwrap();
        let stamina_after = u64::try_from(source_times[6]).unwrap();
        let timeline = [u64::try_from(source_times[1]).unwrap(), recovery_after, recovery_after, stamina_after];
        let expected_reads = if stamina_after == stamina_before { 3 } else { 4 };
        let publications = original_publication.lines().skip(1).map(|entry| entry.split('\t').collect::<Vec<_>>())
            .filter(|entry| entry[0] == fields[0]).collect::<Vec<_>>();
        assert_eq!(publications.len(), expected_reads);
        for entry in &publications[..3] {
            assert_eq!(entry[5].parse::<u64>().unwrap(), recovery_before);
            assert_eq!(entry[6].parse::<u64>().unwrap(), stamina_before);
            assert_eq!(entry[7], "998");
        }
        if expected_reads == 4 {
            assert_eq!(publications[3][5].parse::<u64>().unwrap(), recovery_after);
            assert_eq!(publications[3][6].parse::<u64>().unwrap(), stamina_after);
            assert_eq!(publications[3][7], fields[4]);
        }
        let expected_health: [String; 3] = std::array::from_fn(|index| {
            let role = ["owner", "peer", "outside"][index];
            publications[..3].iter().filter(|entry| entry[1] == role).map(|entry| entry[2]).collect::<Vec<_>>().join(",")
        });
        let mut fixture = passive_owner_fixture(&passive_source_fields("initial"));
        fixture.handler.start_owner_updates(fixture.owner.id);
        drain_training_armor_setup(&mut fixture);
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.owner_point_recovery_at_ms = recovery_before;
            active.owner_stamina_recovery_at_ms = stamina_before;
        }
        let handler = Arc::clone(&fixture.handler);
        let mut packets: [Vec<String>; 3] = std::array::from_fn(|_| Vec::new());
        let mut reads = 0;
        handler.update_owner_point_recovery_with_clock(fixture.owner.id, || {
            for (index, collected) in packets.iter_mut().enumerate() {
                let batch = revival_wire_packets(&handler, fixture.recipients[index].id, &mut fixture.clients[index], -941 - i32::try_from(index).unwrap());
                if reads == 1 { assert_eq!(batch, expected_health[index]); } else { assert!(batch.is_empty()); }
                if !batch.is_empty() { collected.push(batch); }
            }
            let now_ms = timeline[reads];
            reads += 1;
            now_ms
        });
        assert_eq!(reads, expected_reads);
        clock_reads += reads;
        for (index, collected) in packets.iter_mut().enumerate() {
            let batch = revival_wire_packets(&handler, fixture.recipients[index].id, &mut fixture.clients[index], -944 - i32::try_from(index).unwrap());
            if !batch.is_empty() { collected.push(batch); }
        }
        let streams: [String; 3] = std::array::from_fn(|index| packets[index].join(","));
        deliveries += streams.iter().map(|stream| if stream.is_empty() { 0 } else { stream.split(',').count() }).sum::<usize>();
        let player = handler.active_player(fixture.owner.id).unwrap();
        let (healing_clock, stamina_clock, _) = passive_clock_state(&fixture);
        assert_eq!((healing_clock, stamina_clock), (recovery_after, stamina_after));
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], player.hp, player.mp, player.stamina, streams[0], streams[1], streams[2]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CLOCK_TIMELINE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    println!("OWNER_CLOCK_TIMELINE cases={cases} deliveries={deliveries} clock_reads={clock_reads} synthetic_clock=true");
    assert_eq!(cases, 4);
    assert_eq!(deliveries, 15);
    assert_eq!(clock_reads, 15);
    assert_eq!(capture, original);
}
