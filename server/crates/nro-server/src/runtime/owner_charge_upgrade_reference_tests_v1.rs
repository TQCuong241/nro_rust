#[test]
fn owner_charge_after_actual_upgrade_and_reselection_matches_original_reference_identity() {
    use std::{fmt::Write as _, fs};
    use nro_domain::SkillTemplateId;

    let original = include_str!("../../testdata/owner_charge_upgrade_java_points.tsv");
    let original_upgrades = include_str!("../../testdata/owner_charge_upgrade_java_upgrade_packets.tsv");
    assert_eq!(original.lines().count(), 9);
    assert_eq!(original_upgrades.lines().count(), 9);
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut upgrades = format!("{}\n", original_upgrades.lines().next().unwrap());
    let mut clocks = String::from("case\tcallback_entered_ms\tcallback_completed_ms\trecovery_before\trecovery_after\tstamina_before\tstamina_after\thealing_clock_correct\tstamina_clock_correct\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut upgrade_deliveries = 0;
    let mut clock_errors = 0;
    let mut reselections = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 21);
        let starting_point = fields[2].parse::<i32>().unwrap();
        let reselect = fields[4].parse::<bool>().unwrap();
        let count_before = fields[5].parse::<u32>().unwrap();
        let mut source_input = passive_source_fields("initial");
        source_input[2] = "0";
        source_input[3] = "300";
        source_input[4] = "700";
        source_input[5] = "998";
        source_input[13] = "zero";
        source_input[14] = "zero";
        let mut fixture = passive_owner_fixture(&source_input);
        let initial = charging_runtime_player("visible", "low", starting_point);
        let catalog = fixture.handler.catalog();
        let (_, starting_skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(starting_point).unwrap()).unwrap();
        let (_, upgraded_skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(starting_point + 1).unwrap()).unwrap();
        assert_eq!(upgraded_skill.price, fields[6].parse::<i16>().unwrap());
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.skills = initial.skills;
            active.selected_skill = initial.selected_skill;
            active.power = 2_000_000.max(upgraded_skill.power_required);
            active.gems = fields[7].parse().unwrap();
            active.energy_recharge_count = count_before;
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        let mut recharge = nro_services::EnergyRechargeSession::new(fixture.owner.id, PlayerId(101), starting_point, starting_skill.skill_id, unix_time_millis());
        recharge.ticks_completed = count_before;
        fixture.handler.scheduled.lock().unwrap().energy_recharges.insert(fixture.owner.id, recharge);
        let mut upgrade_request = nro_protocol::MessageWriter::new();
        upgrade_request.write_i8(17);
        upgrade_request.write_i8(0);
        upgrade_request.write_i16(upgraded_skill.price);
        let responses = fixture.handler.handle(fixture.owner, upgrade_request.into_message(-30));
        assert_eq!(responses.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        let mut upgrade_packets = String::new();
        for (index, message) in responses.iter().enumerate() {
            if index > 0 { upgrade_packets.push(','); }
            write!(&mut upgrade_packets, "{}:", message.command).unwrap();
            for value in message.payload.iter() { write!(&mut upgrade_packets, "{value:02x}").unwrap(); }
        }
        upgrade_deliveries += responses.len();
        writeln!(&mut upgrades, "{}\t{}\t{upgrade_packets}\t\t", fields[0], fields[1]).unwrap();
        let upgraded = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(upgraded.skills.len(), 1);
        assert_eq!(i32::from(upgraded.skills[0].point), starting_point + 1);
        assert_eq!(upgraded.gems, 1000);
        assert_eq!(upgraded.selected_skill, Some(SkillTemplateId(8)));
        if reselect {
            let mut select_request = nro_protocol::MessageWriter::new();
            select_request.write_i16(8);
            assert!(fixture.handler.handle(fixture.owner, select_request.into_message(34)).is_empty());
            reselections += 1;
        }
        assert_eq!(fixture.handler.scheduled.lock().unwrap().energy_recharges[&fixture.owner.id].skill_point, starting_point);
        fixture.handler.start_owner_updates(fixture.owner.id);
        while unix_time_millis() < live_owner_deadline(&fixture.handler, fixture.owner) { thread::sleep(Duration::from_millis(1)); }
        drain_training_armor_setup(&mut fixture);
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let entered = unix_time_millis();
        fixture.handler.tick_owner_updates(entered);
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats();
        let rates = player.point_recovery_rates();
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let healing_clock_correct = recovery_after >= entered && recovery_after <= completed;
        let stamina_clock_correct = stamina_after >= entered && stamina_after <= completed;
        if !healing_clock_correct { clock_errors += 1; }
        if !stamina_clock_correct { clock_errors += 1; }
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -981);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -982);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -983);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|stream| if stream.is_empty() { 0 } else { stream.split(',').count() }).sum::<usize>();
        let count = fixture.handler.energy_recharge_count(fixture.owner.id);
        let charging = fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id);
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[..8].join("\t"), player.gems, player.hp, player.mp, player.stamina, count, charging, stats.max_hp, stats.max_mp, rates.hp, rates.mp, owner_packets, peer_packets, outside_packets).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{healing_clock_correct}\t{stamina_clock_correct}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_UPGRADE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_UPGRADE_TIMES") { fs::write(path, &clocks).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_UPGRADE_PHASE") { fs::write(path, &upgrades).unwrap(); }
    println!("OWNER_CHARGE_UPGRADE_REFERENCE cases={cases} deliveries={deliveries} upgrade_deliveries={upgrade_deliveries} reselections={reselections} clock_errors={clock_errors}");
    assert_eq!(cases, 8);
    assert_eq!(deliveries, 88);
    assert_eq!(upgrade_deliveries, 16);
    assert_eq!(reselections, 4);
    assert_eq!(clock_errors, 0);
    assert_eq!(capture, original);
}
