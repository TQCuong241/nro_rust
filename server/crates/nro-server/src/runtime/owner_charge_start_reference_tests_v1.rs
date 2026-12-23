#[test]
fn owner_charge_start_after_actual_upgrade_matches_original_cooldown_reference() {
    use std::{fmt::Write as _, fs};
    use nro_domain::SkillTemplateId;

    let original = include_str!("../../testdata/owner_charge_start_java_points.tsv");
    assert_eq!(original.lines().count(), 9);
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut upgrades = String::from("case\tscenario\towner_packets\tpeer_packets\toutside_packets\n");
    let mut owner_witnesses = String::from("case\tscenario\towner_wire_packets\n");
    let mut clocks = String::from("case\tuse_entered_ms\tuse_completed_ms\tinitial_clock\tlearned_clock_before\tlearned_clock_after\trecovery_before\trecovery_after\tstamina_before\tstamina_after\tordinary_clocks_unchanged\tchanged_learned_clock_inside_call\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut upgrade_deliveries = 0;
    let mut reselections = 0;
    let mut admitted = 0;
    let mut clock_errors = 0;
    let mut unexpected_owner_deliveries = 0;
    let render_messages = |messages: &[nro_protocol::Message]| {
        let mut stream = String::new();
        for (index, message) in messages.iter().enumerate() {
            if index > 0 { stream.push(','); }
            write!(&mut stream, "{}:", message.command).unwrap();
            for value in message.payload.iter() { write!(&mut stream, "{value:02x}").unwrap(); }
        }
        stream
    };
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 21);
        let starting_point = fields[2].parse::<i32>().unwrap();
        let recently_used = fields[3].parse::<bool>().unwrap();
        let reselect = fields[4].parse::<bool>().unwrap();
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
        let (_, next_skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(starting_point + 1).unwrap()).unwrap();
        assert_eq!(next_skill.price, fields[5].parse::<i16>().unwrap());
        let initial_clock = if recently_used { unix_time_millis().saturating_sub(1_000) } else { 0 };
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.skills = initial.skills;
            active.selected_skill = initial.selected_skill;
            active.skills[0].last_used_at_ms = initial_clock;
            active.power = 2_000_000.max(next_skill.power_required);
            active.gems = fields[6].parse().unwrap();
            active.energy_recharge_count = 0;
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        assert!(!fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id));
        let mut upgrade_request = nro_protocol::MessageWriter::new();
        upgrade_request.write_i8(17);
        upgrade_request.write_i8(0);
        upgrade_request.write_i16(next_skill.price);
        let responses = fixture.handler.handle(fixture.owner, upgrade_request.into_message(-30));
        assert_eq!(responses.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        upgrade_deliveries += responses.len();
        writeln!(&mut upgrades, "{}\t{}\t{}\t\t", fields[0], fields[1], render_messages(&responses)).unwrap();
        let upgraded = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(upgraded.skills[0].point, u8::try_from(starting_point + 1).unwrap());
        assert_eq!(upgraded.skills[0].last_used_at_ms, 0);
        assert_eq!(upgraded.selected_skill, Some(SkillTemplateId(8)));
        assert_eq!(upgraded.gems, 1_000);
        if reselect {
            let mut selection = nro_protocol::MessageWriter::new();
            selection.write_i16(8);
            assert!(fixture.handler.handle(fixture.owner, selection.into_message(34)).is_empty());
            reselections += 1;
        }
        drain_training_armor_setup(&mut fixture);
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let learned_before = fixture.handler.active_player(fixture.owner.id).unwrap().skills[0].last_used_at_ms;
        let mut start_request = nro_protocol::MessageWriter::new();
        start_request.write_i8(0);
        let entered = unix_time_millis();
        let start_replies = fixture.handler.handle(fixture.owner, start_request.into_message(-45));
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats();
        let learned_after = player.skills[0].last_used_at_ms;
        let learned_changed = learned_after != learned_before;
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let ordinary_clocks_unchanged = recovery_after == recovery_before && stamina_after == stamina_before;
        let changed_clock_inside_call = !learned_changed || (learned_after >= entered.saturating_sub(1) && learned_after <= completed);
        if !ordinary_clocks_unchanged { clock_errors += 1; }
        if !changed_clock_inside_call { clock_errors += 1; }
        let owner_packets = render_messages(&start_replies);
        let owner_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -981);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -982);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -983);
        unexpected_owner_deliveries += if owner_wire.is_empty() { 0 } else { owner_wire.split(',').count() };
        writeln!(&mut owner_witnesses, "{}\t{}\t{owner_wire}", fields[0], fields[1]).unwrap();
        deliveries += start_replies.len() + [&peer_packets, &outside_packets].into_iter().map(|stream| if stream.is_empty() { 0 } else { stream.split(',').count() }).sum::<usize>();
        let charging = fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id);
        let count = fixture.handler.energy_recharge_count(fixture.owner.id);
        if charging { admitted += 1; }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{count}\t{charging}\t{}\t{}\t{}\t{}\t{}\t{learned_changed}\t{owner_packets}\t{peer_packets}\t{outside_packets}", fields[..7].join("\t"), player.gems, player.skills[0].point, charging, player.hp, player.mp, player.stamina, stats.max_hp, stats.max_mp).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{initial_clock}\t{learned_before}\t{learned_after}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{ordinary_clocks_unchanged}\t{changed_clock_inside_call}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_START_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_START_TIMES") { fs::write(path, &clocks).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_START_PHASE") { fs::write(path, &upgrades).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_START_OWNER_WIRE") { fs::write(path, &owner_witnesses).unwrap(); }
    println!("OWNER_CHARGE_START_REFERENCE cases={cases} starts={admitted} deliveries={deliveries} upgrade_deliveries={upgrade_deliveries} reselections={reselections} clock_errors={clock_errors} unexpected_owner_deliveries={unexpected_owner_deliveries}");
    assert_eq!(cases, 8);
    assert_eq!(admitted, 6);
    assert_eq!(deliveries, 18);
    assert_eq!(upgrade_deliveries, 16);
    assert_eq!(reselections, 4);
    assert_eq!(clock_errors, 0);
    assert_eq!(unexpected_owner_deliveries, 0);
    assert_eq!(capture, original);
}
