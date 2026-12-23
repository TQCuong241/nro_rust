#[test]
fn owner_slot_one_upgrade_two_timed_uses_match_original_complete_wire() {
    use nro_domain::{Gender, LearnedSkill, SkillTemplateId};
    use std::{fmt::Write as _, fs, thread, time::Duration};

    let original = include_str!("../../testdata/owner_upgrade_slot_one_java_points.tsv");
    assert_eq!(original.lines().count(), 5);
    let mut capture = String::from("case\tscenario\tlearned_point\tfirst_used\tsecond_used\tfirst_learned_clock_changed\tsecond_learned_clock_changed\thp\tmp\tstamina\tmax_hp\tmax_mp\tfirst_owner_reply_packets\tfirst_owner_wire_packets\tfirst_peer_packets\tfirst_outside_packets\tsecond_owner_reply_packets\tsecond_owner_wire_packets\tsecond_peer_packets\tsecond_outside_packets\n");
    let mut clocks = String::from("case\tfirst_entered_ms\tfirst_completed_ms\tfirst_learned_clock\tsecond_entered_ms\tsecond_completed_ms\tsecond_learned_clock\trecovery_before\trecovery_first\trecovery_second\tstamina_before\tstamina_first\tstamina_second\n");
    let mut phases = String::from("case\tscenario\tphase\towner_reply_packets\towner_wire_packets\tpeer_packets\toutside_packets\n");
    let render = |messages: &[nro_protocol::Message]| {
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
    let mut learned_updates = 0;
    let mut deliveries = 0;
    let mut upgrade_deliveries = 0;
    let mut reselections = 0;
    let mut clock_errors = 0;
    let mut semantic_errors = 0;
    let mut wire_errors = 0;
    let mut samples = Vec::new();
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 25);
        let starting_point = fields[2].parse::<u8>().unwrap();
        let reselect = fields[3].parse::<bool>().unwrap();
        assert_eq!(&fields[4..7], &["1", "6", "1000"]);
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
        let (_, initial_skill) = catalog.skill_level(0, SkillTemplateId(6), starting_point).unwrap();
        assert!(initial_skill.cooldown_ms > 5_000 && next_skill.cooldown_ms > 5_000);
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.gender = Gender::Earth;
            active.skills = vec![
                LearnedSkill { template_id: SkillTemplateId(0), point: 1, last_used_at_ms: 0, current_level: 0 },
                LearnedSkill { template_id: SkillTemplateId(6), point: starting_point, last_used_at_ms: 0, current_level: 0 },
            ];
            active.selected_skill = Some(SkillTemplateId(6));
            active.power = 2_000_000.max(next_skill.power_required);
            active.gems = 1_000 + i64::from(next_skill.price);
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        drain_training_armor_setup(&mut fixture);
        let mut upgrade = nro_protocol::MessageWriter::new();
        upgrade.write_i8(17);
        upgrade.write_i8(1);
        upgrade.write_i16(next_skill.price);
        let replies = fixture.handler.handle(fixture.owner, upgrade.into_message(-30));
        assert_eq!(replies.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        upgrade_deliveries += replies.len();
        let owner_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -981);
        let peer_wire = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -982);
        let outside_wire = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -983);
        writeln!(&mut phases, "{}\t{}\tupgrade\t{}\t{owner_wire}\t{peer_wire}\t{outside_wire}", fields[0], fields[1], render(&replies)).unwrap();
        let upgraded = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(upgraded.skills[1].point, starting_point + 1);
        assert_eq!(upgraded.skills[1].last_used_at_ms, 0);
        assert_eq!(upgraded.gems, 1_000);
        if reselect {
            let mut selection = nro_protocol::MessageWriter::new();
            selection.write_i16(6);
            let replies = fixture.handler.handle(fixture.owner, selection.into_message(34));
            assert!(replies.is_empty());
            let owner_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -984);
            let peer_wire = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -985);
            let outside_wire = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -986);
            writeln!(&mut phases, "{}\t{}\tselect\t{}\t{owner_wire}\t{peer_wire}\t{outside_wire}", fields[0], fields[1], render(&replies)).unwrap();
            reselections += 1;
        }
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let mut use_streams = Vec::new();
        let mut use_clocks = Vec::new();
        let mut previous_learned_clock = 0;
        for ordinal in 0..2 {
            if ordinal == 1 { thread::sleep(Duration::from_millis(1_100)); }
            let entered = unix_time_millis();
            if ordinal == 1 {
                let (first_entered, first_completed, _, _, _) = use_clocks[0];
                assert!((1_000..=5_000).contains(&entered.saturating_sub(first_completed)));
                assert!(entered.saturating_sub(first_entered) < initial_skill.cooldown_ms);
            }
            let replies = fixture.handler.handle(fixture.owner, nro_protocol::Message::new(-45, vec![0]));
            let completed = unix_time_millis();
            let learned_clock = fixture.handler.active_player(fixture.owner.id).unwrap().skills[1].last_used_at_ms;
            let learned_changed = learned_clock != previous_learned_clock;
            let (recovery, stamina, _) = passive_clock_state(&fixture);
            let owner_reply = render(&replies);
            let owner_wire = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -987);
            let peer_wire = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -988);
            let outside_wire = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -989);
            let used = replies.iter().any(|message| message.command == -45 && message.payload.first() == Some(&0)) || owner_wire.split(',').any(|packet| packet.starts_with("-45:00"));
            admitted += usize::from(used);
            learned_updates += usize::from(learned_changed);
            deliveries += replies.len() + packet_count(&owner_wire) + packet_count(&peer_wire) + packet_count(&outside_wire);
            if learned_changed != fields[12 + ordinal].parse::<bool>().unwrap() || (learned_changed && !(entered.saturating_sub(1)..=completed).contains(&learned_clock)) || recovery != recovery_before || stamina != stamina_before {
                clock_errors += 1;
                samples.push(format!("case={} phase={ordinal} clock={previous_learned_clock}->{learned_clock} changed={learned_changed} call={entered}..{completed} recovery={recovery_before}->{recovery} stamina={stamina_before}->{stamina}", fields[0]));
            }
            let expected_used = fields[if ordinal == 0 { 9 } else { 11 }];
            if used.to_string() != expected_used { semantic_errors += 1; samples.push(format!("case={} phase={ordinal} used={used} original={expected_used}", fields[0])); }
            for (name, actual, expected) in [
                ("owner_reply", owner_reply.as_str(), ""),
                ("owner_wire", owner_wire.as_str(), fields[19 + ordinal * 3]),
                ("peer_wire", peer_wire.as_str(), fields[20 + ordinal * 3]),
                ("outside_wire", outside_wire.as_str(), fields[21 + ordinal * 3]),
            ] {
                if actual != expected { wire_errors += 1; samples.push(format!("case={} phase={ordinal} {name}: native={actual:?} original={expected:?}", fields[0])); }
            }
            writeln!(&mut phases, "{}\t{}\tuse-{ordinal}\t{owner_reply}\t{owner_wire}\t{peer_wire}\t{outside_wire}", fields[0], fields[1]).unwrap();
            use_streams.push((used, learned_changed, owner_reply, owner_wire, peer_wire, outside_wire));
            use_clocks.push((entered, completed, learned_clock, recovery, stamina));
            previous_learned_clock = learned_clock;
        }
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats();
        for (name, actual, expected) in [
            ("learned_point", player.skills[1].point.to_string(), fields[8]),
            ("hp", player.hp.to_string(), fields[14]), ("mp", player.mp.to_string(), fields[15]),
            ("stamina", player.stamina.to_string(), fields[16]),
            ("max_hp", stats.max_hp.to_string(), fields[17]), ("max_mp", stats.max_mp.to_string(), fields[18]),
        ] {
            if actual != expected { semantic_errors += 1; samples.push(format!("case={} {name}: native={actual:?} original={expected:?}", fields[0])); }
        }
        let first = &use_streams[0];
        let second = &use_streams[1];
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], player.skills[1].point, first.0, second.0, first.1, second.1, player.hp, player.mp, player.stamina, stats.max_hp, stats.max_mp, first.2, first.3, first.4, first.5, second.2, second.3, second.4, second.5).unwrap();
        let first_clock = use_clocks[0];
        let second_clock = use_clocks[1];
        writeln!(&mut clocks, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{recovery_before}\t{}\t{}\t{stamina_before}\t{}\t{}", fields[0], first_clock.0, first_clock.1, first_clock.2, second_clock.0, second_clock.1, second_clock.2, first_clock.3, second_clock.3, first_clock.4, second_clock.4).unwrap();
        cases += 1;
    }
    for (name, text) in [("NRO_OWNER_UPGRADE_SLOT_ONE_CAPTURE", &capture), ("NRO_OWNER_UPGRADE_SLOT_ONE_TIMES", &clocks), ("NRO_OWNER_UPGRADE_SLOT_ONE_PHASE", &phases)] {
        if let Ok(path) = std::env::var(name) { fs::write(path, text).unwrap(); }
    }
    println!("OWNER_UPGRADE_SLOT_ONE_REFERENCE cases={cases} uses={admitted} learned_updates={learned_updates} deliveries={deliveries} upgrade_deliveries={upgrade_deliveries} reselections={reselections} clock_errors={clock_errors} semantic_errors={semantic_errors} wire_errors={wire_errors}");
    assert_eq!(cases, 4);
    assert_eq!(upgrade_deliveries, 8);
    assert_eq!(reselections, 2);
    assert_eq!(admitted, 6);
    assert_eq!(learned_updates, 4);
    assert_eq!(deliveries, 18);
    assert_eq!(clock_errors, 0, "{}", samples.join("\n"));
    assert_eq!(semantic_errors, 0, "{}", samples.join("\n"));
    assert_eq!(wire_errors, 0, "{}", samples.join("\n"));
}
