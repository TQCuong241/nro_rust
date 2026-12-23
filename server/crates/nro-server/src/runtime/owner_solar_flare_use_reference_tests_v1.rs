#[test]
fn owner_solar_flare_after_actual_upgrade_matches_original_complete_use_wire() {
    use std::{fmt::Write as _, fs};
    use nro_domain::{Gender, LearnedSkill, SkillTemplateId};

    let original = include_str!("../../testdata/owner_solar_flare_use_java_points.tsv");
    assert_eq!(original.lines().count(), 9);
    let mut capture = String::from("case\tscenario\tgems\tlearned_point\tused\tlearned_clock_changed\thp\tmp\tstamina\tmax_hp\tmax_mp\towner_reply_packets\towner_wire_packets\tpeer_packets\toutside_packets\n");
    let mut phases = String::from("case\tscenario\tphase\towner_reply_packets\towner_wire_packets\tpeer_packets\toutside_packets\n");
    let mut clocks = String::from("case\tuse_entered_ms\tuse_completed_ms\tinitial_clock\tlearned_clock_before\tlearned_clock_after\trecovery_before\trecovery_after\tstamina_before\tstamina_after\tchanged_learned_clock_inside_call\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut upgrade_deliveries = 0;
    let mut reselections = 0;
    let mut admitted = 0;
    let mut learned_updates = 0;
    let mut clock_errors = 0;
    let mut semantic_errors = 0;
    let mut wire_errors = 0;
    let mut samples = Vec::new();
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
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 26);
        let starting_point = fields[2].parse::<u8>().unwrap();
        let recently_used = fields[3].parse::<bool>().unwrap();
        let reselect = fields[4].parse::<bool>().unwrap();
        assert_eq!(&fields[5..7], &["6", "0"]);
        let mut source_input = passive_source_fields("initial");
        source_input[2] = "0";
        source_input[3] = "300";
        source_input[4] = "1207";
        source_input[5] = "998";
        source_input[13] = "zero";
        source_input[14] = "zero";
        let mut fixture = passive_owner_fixture(&source_input);
        let catalog = fixture.handler.catalog();
        let (_, next_skill) = catalog.skill_level(0, SkillTemplateId(6), starting_point + 1).unwrap();
        assert_eq!(next_skill.price, fields[7].parse::<i16>().unwrap());
        let initial_clock = if recently_used { unix_time_millis().saturating_sub(1_000) } else { 0 };
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.gender = Gender::Earth;
            active.skills = vec![LearnedSkill { template_id: SkillTemplateId(6), point: starting_point, last_used_at_ms: initial_clock, current_level: 0 }];
            active.selected_skill = Some(SkillTemplateId(6));
            active.power = 2_000_000.max(next_skill.power_required);
            active.gems = fields[8].parse().unwrap();
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        drain_training_armor_setup(&mut fixture);
        let mut upgrade_request = nro_protocol::MessageWriter::new();
        upgrade_request.write_i8(17);
        upgrade_request.write_i8(0);
        upgrade_request.write_i16(next_skill.price);
        let responses = fixture.handler.handle(fixture.owner, upgrade_request.into_message(-30));
        assert_eq!(responses.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        upgrade_deliveries += responses.len();
        let owner_upgrade_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -991);
        let peer_upgrade_wire = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -992);
        let outside_upgrade_wire = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -993);
        writeln!(&mut phases, "{}\t{}\tupgrade\t{}\t{owner_upgrade_wire}\t{peer_upgrade_wire}\t{outside_upgrade_wire}", fields[0], fields[1], render_messages(&responses)).unwrap();
        let upgraded = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(upgraded.skills[0].point, starting_point + 1);
        assert_eq!(upgraded.skills[0].last_used_at_ms, 0);
        assert_eq!(upgraded.selected_skill, Some(SkillTemplateId(6)));
        assert_eq!(upgraded.gems, 1_000);
        if reselect {
            let mut selection = nro_protocol::MessageWriter::new();
            selection.write_i16(6);
            let replies = fixture.handler.handle(fixture.owner, selection.into_message(34));
            assert!(replies.is_empty());
            let owner_selection_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -994);
            let peer_selection_wire = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -995);
            let outside_selection_wire = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -996);
            writeln!(&mut phases, "{}\t{}\tselect\t{}\t{owner_selection_wire}\t{peer_selection_wire}\t{outside_selection_wire}", fields[0], fields[1], render_messages(&replies)).unwrap();
            reselections += 1;
        }
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let learned_before = fixture.handler.active_player(fixture.owner.id).unwrap().skills[0].last_used_at_ms;
        let entered = unix_time_millis();
        let replies = fixture.handler.handle(fixture.owner, nro_protocol::Message::new(-45, vec![0]));
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats();
        let learned_after = player.skills[0].last_used_at_ms;
        let learned_changed = learned_after != learned_before;
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let clock_inside_call = !learned_changed || (learned_after >= entered.saturating_sub(1) && learned_after <= completed);
        let owner_packets = render_messages(&replies);
        let owner_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -997);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -998);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -999);
        let used = replies.iter().any(|message| message.command == -45 && message.payload.first() == Some(&0)) || owner_wire.split(',').any(|packet| packet.starts_with("-45:00"));
        admitted += usize::from(used);
        learned_updates += usize::from(learned_changed);
        deliveries += replies.len() + packet_count(&owner_wire) + packet_count(&peer_packets) + packet_count(&outside_packets);
        if !clock_inside_call || learned_changed != fields[14].parse::<bool>().unwrap() {
            clock_errors += 1;
            samples.push(format!("case={} learned_changed={learned_changed} original={} clock_before={learned_before} clock_after={learned_after} inside_call={clock_inside_call}", fields[0], fields[14]));
        }
        for (name, actual, expected) in [
            ("gems", player.gems.to_string(), fields[9]),
            ("learned_point", player.skills[0].point.to_string(), fields[10]),
            ("used", used.to_string(), fields[11]),
            ("hp", player.hp.to_string(), fields[16]),
            ("mp", player.mp.to_string(), fields[17]),
            ("stamina", player.stamina.to_string(), fields[18]),
            ("max_hp", stats.max_hp.to_string(), fields[19]),
            ("max_mp", stats.max_mp.to_string(), fields[20]),
            ("outside_packets", outside_packets.clone(), fields[25]),
        ] {
            if actual != expected { semantic_errors += 1; samples.push(format!("case={} {name}: native={actual:?} original={expected:?}", fields[0])); }
        }
        for (name, actual, expected) in [
            ("owner_reply_packets", owner_packets.as_str(), ""),
            ("owner_wire_packets", owner_wire.as_str(), fields[23]),
            ("peer_packets", peer_packets.as_str(), fields[24]),
            ("outside_packets", outside_packets.as_str(), fields[25]),
        ] {
            if actual != expected {
                wire_errors += 1;
                samples.push(format!("case={} {name}: native={actual:?} original={expected:?}", fields[0]));
            }
        }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{used}\t{learned_changed}\t{}\t{}\t{}\t{}\t{}\t{owner_packets}\t{owner_wire}\t{peer_packets}\t{outside_packets}", fields[0], fields[1], player.gems, player.skills[0].point, player.hp, player.mp, player.stamina, stats.max_hp, stats.max_mp).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{initial_clock}\t{learned_before}\t{learned_after}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{clock_inside_call}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_SOLAR_FLARE_WIRE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_SOLAR_FLARE_WIRE_TIMES") { fs::write(path, &clocks).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_SOLAR_FLARE_WIRE_PHASE") { fs::write(path, &phases).unwrap(); }
    println!("OWNER_SOLAR_FLARE_WIRE_REFERENCE cases={cases} uses={admitted} learned_updates={learned_updates} deliveries={deliveries} upgrade_deliveries={upgrade_deliveries} reselections={reselections} clock_errors={clock_errors} semantic_errors={semantic_errors} wire_errors={wire_errors}");
    assert_eq!(cases, 8);
    assert_eq!(upgrade_deliveries, 16);
    assert_eq!(reselections, 4);
    assert_eq!(admitted, 6);
    assert_eq!(clock_errors, 0, "{}", samples.join("\n"));
    assert_eq!(semantic_errors, 0, "{}", samples.join("\n"));
    assert_eq!(wire_errors, 0, "{}", samples.join("\n"));
}
