fn slot_one_lifecycle_fixture(point: u8) -> LiveOwnerFixture {
    use nro_domain::{Gender, LearnedSkill, SkillTemplateId};
    let mut source = passive_source_fields("initial");
    source[2] = "0"; source[3] = "300"; source[4] = "1207"; source[5] = "998";
    source[13] = "zero"; source[14] = "zero";
    let fixture = passive_owner_fixture(&source);
    let catalog = fixture.handler.catalog();
    let (_, next) = catalog.skill_level(0, SkillTemplateId(6), point + 1).unwrap();
    {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.gender = Gender::Earth;
        active.skills = vec![
            LearnedSkill { template_id: SkillTemplateId(0), point: 1, last_used_at_ms: 0, current_level: 0 },
            LearnedSkill { template_id: SkillTemplateId(6), point, last_used_at_ms: 0, current_level: 0 },
        ];
        active.selected_skill = Some(SkillTemplateId(6));
        active.power = 2_000_000.max(next.power_required);
        active.gems = 1_000 + i64::from(next.price);
    }
    reset_charging_world_player(&fixture.handler, fixture.owner);
    fixture
}

fn slot_one_lifecycle_messages(messages: &[nro_protocol::Message]) -> String {
    use std::fmt::Write as _;
    let mut stream = String::new();
    for (index, message) in messages.iter().enumerate() {
        if index > 0 { stream.push(','); }
        write!(&mut stream, "{}:", message.command).unwrap();
        for value in message.payload.iter() { write!(&mut stream, "{value:02x}").unwrap(); }
    }
    stream
}

fn slot_one_lifecycle_phase(fixture: &mut LiveOwnerFixture, replies: &[nro_protocol::Message]) -> [String; 4] {
    [
        slot_one_lifecycle_messages(replies),
        revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -971),
        revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -972),
        revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -973),
    ]
}

#[test]
fn owner_slot_one_lifecycle_reconstruction_matches_actual_original_factory() {
    use nro_domain::SkillTemplateId;
    use std::{fmt::Write as _, fs};
    let original = include_str!("../../testdata/owner_upgrade_slot_one_java_lifecycle.tsv");
    assert_eq!(original.lines().count(), 5);
    let mut capture = String::from("case\tstarting_point\tinitial_cooldown_ms\tlearned_point\trestored_catalog_cooldown_ms\tsaved_clock\trestored_current_level\n");
    let mut phases = String::from("case\tphase\towner_reply_packets\towner_wire_packets\tpeer_packets\toutside_packets\n");
    let mut cases = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 10);
        assert_eq!(&fields[8..], &["true", "true"]);
        let point = fields[1].parse::<u8>().unwrap();
        let mut fixture = slot_one_lifecycle_fixture(point);
        drain_training_armor_setup(&mut fixture);
        let initial = fixture.handler.active_player(fixture.owner.id).unwrap();
        let initial_skill = fixture.handler.active_skill(&initial, SkillTemplateId(6)).unwrap();
        assert_eq!(initial_skill.spec.cooldown_ms, fields[2].parse::<u64>().unwrap());
        let (_, next) = fixture.handler.catalog().skill_level(0, SkillTemplateId(6), point + 1).map(|(template, level)| (template.clone(), level.clone())).unwrap();
        let mut request = nro_protocol::MessageWriter::new();
        request.write_i8(17); request.write_i8(1); request.write_i16(next.price);
        let replies = fixture.handler.handle(fixture.owner, request.into_message(-30));
        assert_eq!(replies.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        let streams = slot_one_lifecycle_phase(&mut fixture, &replies);
        writeln!(&mut phases, "{}\tupgrade\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
        let mut persisted = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(persisted.skills[1].point, fields[3].parse::<u8>().unwrap());
        assert_eq!(persisted.skills[1].last_used_at_ms, 0);
        persisted.skills[1].last_used_at_ms = fields[6].parse().unwrap();
        persisted.skills[1].current_level = fields[7].parse().unwrap();
        let reconstructed = fixture.handler.world_player(&persisted, fixture.owner.id + 5_000);
        let restored = reconstructed.skills.get(&SkillTemplateId(6)).unwrap();
        assert_eq!(restored.spec.cooldown_ms, fields[5].parse::<u64>().unwrap());
        assert_ne!(restored.spec.cooldown_ms, fields[4].parse::<u64>().unwrap());
        assert_eq!(restored.spec.point, persisted.skills[1].point);
        assert_eq!(restored.last_used_at_ms, Some(persisted.skills[1].last_used_at_ms));
        writeln!(&mut capture, "{}\t{point}\t{}\t{}\t{}\t{}\t{}", fields[0], initial_skill.spec.cooldown_ms, restored.spec.point, restored.spec.cooldown_ms, restored.last_used_at_ms.unwrap(), persisted.skills[1].current_level).unwrap();
        cases += 1;
    }
    if let Ok(base) = std::env::var("NRO_OWNER_SLOT_ONE_LIFECYCLE_CAPTURE_BASE") {
        fs::write(format!("{base}-factory.tsv"), capture).unwrap();
        fs::write(format!("{base}-factory-phases.tsv"), phases).unwrap();
    }
    println!("OWNER_SLOT_ONE_FACTORY cases={cases} original_factory_rows=4 catalog_reconstruction_errors=0");
    assert_eq!(cases, 4);
}

#[test]
fn owner_slot_one_lifecycle_repeat_and_map_sync_matches_original_complete_use_wire() {
    use nro_domain::SkillTemplateId;
    use std::{fmt::Write as _, fs, thread, time::Duration};
    let original = include_str!("../../testdata/owner_upgrade_slot_one_java_repeat.tsv");
    assert_eq!(original.lines().count(), 5);
    let mut capture = String::from("case\tlearned_point\tfirst_used\tsecond_used\tfirst_learned_clock_changed\tsecond_learned_clock_changed\thp\tmp\tfirst_owner_reply_packets\tfirst_owner_wire_packets\tfirst_peer_packets\tfirst_outside_packets\tsecond_owner_reply_packets\tsecond_owner_wire_packets\tsecond_peer_packets\tsecond_outside_packets\n");
    let mut phases = String::from("case\tphase\towner_reply_packets\towner_wire_packets\tpeer_packets\toutside_packets\n");
    let mut clocks = String::from("case\tfirst_entered_ms\tfirst_completed_ms\tfirst_learned_clock\tsecond_entered_ms\tsecond_completed_ms\tsecond_learned_clock\n");
    let mut cases = 0;
    let mut uses = 0;
    let mut learned_updates = 0;
    let mut deliveries = 0;
    let mut clock_errors = 0;
    let mut semantic_errors = 0;
    let mut wire_errors = 0;
    let mut errors = Vec::new();
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 17);
        let point = fields[1].parse::<u8>().unwrap();
        let mut fixture = slot_one_lifecycle_fixture(point);
        drain_training_armor_setup(&mut fixture);
        let catalog = fixture.handler.catalog();
        let (_, next) = catalog.skill_level(0, SkillTemplateId(6), point + 1).unwrap();
        let mut upgrade = nro_protocol::MessageWriter::new();
        upgrade.write_i8(17); upgrade.write_i8(1); upgrade.write_i16(next.price);
        let replies = fixture.handler.handle(fixture.owner, upgrade.into_message(-30));
        assert_eq!(replies.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
        let streams = slot_one_lifecycle_phase(&mut fixture, &replies);
        writeln!(&mut phases, "{}\tupgrade\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
        let mut selection = nro_protocol::MessageWriter::new(); selection.write_i16(6);
        let replies = fixture.handler.handle(fixture.owner, selection.into_message(34));
        assert!(replies.is_empty());
        let streams = slot_one_lifecycle_phase(&mut fixture, &replies);
        writeln!(&mut phases, "{}\tselect\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
        let repeat_point = (point + 2).min(7);
        let (_, repeat) = catalog.skill_level(0, SkillTemplateId(6), repeat_point).unwrap();
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.gems = if point == 6 { 1_000 } else { 1_000 + i64::from(repeat.price) };
            active.power = active.power.max(repeat.power_required);
        }
        let mut upgrade = nro_protocol::MessageWriter::new();
        upgrade.write_i8(17); upgrade.write_i8(1); upgrade.write_i16(if point == 6 { 0 } else { repeat.price });
        let replies = fixture.handler.handle(fixture.owner, upgrade.into_message(-30));
        if point == 6 { assert_eq!(replies.len(), 1); } else { assert_eq!(replies.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]); }
        let streams = slot_one_lifecycle_phase(&mut fixture, &replies);
        writeln!(&mut phases, "{}\trepeat-upgrade\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
        let mut streams_by_use = Vec::new();
        let mut use_times: Vec<(u64, u64, u64)> = Vec::new();
        let mut previous_clock = 0;
        for ordinal in 0..2 {
            if ordinal == 1 {
                let current = fixture.handler.active_player(fixture.owner.id).unwrap();
                let response = fixture.handler.world.execute(WorldCommand::UpdateCombat { player_id: current.id, combat: RuntimeHandler::combat_stats(&current) }).unwrap();
                fixture.handler.dispatch_encoded_world_response(&response, None).unwrap();
                let response = fixture.handler.world.execute(WorldCommand::UpdatePlayerCombatState { player_id: current.id, effects: RuntimeHandler::combat_effects(&current, unix_time_millis()), stamina: current.stamina }).unwrap();
                fixture.handler.dispatch_encoded_world_response(&response, None).unwrap();
                let streams = slot_one_lifecycle_phase(&mut fixture, &[]);
                writeln!(&mut phases, "{}\tcombat-sync\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
                for map_id in [MapId(21), current.map_id] {
                    let response = fixture.handler.world.execute(WorldCommand::ChangeMap { player_id: current.id, map_id, position: current.position, preferred_zone: Some(ZoneId(0)) }).unwrap();
                    fixture.handler.sessions.lock().unwrap().set_location(fixture.owner.id, map_id, ZoneId(0), Some(current.position));
                    fixture.handler.dispatch_world_response_excluding_player(&response, Some(current.id));
                    let streams = slot_one_lifecycle_phase(&mut fixture, &[]);
                    writeln!(&mut phases, "{}\tmap-{}\t{}\t{}\t{}\t{}", fields[0], map_id.0, streams[0], streams[1], streams[2], streams[3]).unwrap();
                }
                thread::sleep(Duration::from_millis(1_100));
            }
            let entered = unix_time_millis();
            if ordinal == 1 { assert!((1_000..=5_000).contains(&entered.saturating_sub(use_times[0].1))); }
            let replies = fixture.handler.handle(fixture.owner, nro_protocol::Message::new(-45, vec![0]));
            let completed = unix_time_millis();
            let player = fixture.handler.active_player(fixture.owner.id).unwrap();
            let learned_clock = player.skills[1].last_used_at_ms;
            let changed = learned_clock != previous_clock;
            let streams = slot_one_lifecycle_phase(&mut fixture, &replies);
            let used = replies.iter().any(|message| message.command == -45 && message.payload.first() == Some(&0)) || streams[1].split(',').any(|packet| packet.starts_with("-45:00"));
            uses += usize::from(used); learned_updates += usize::from(changed);
            for stream in &streams { if !stream.is_empty() { deliveries += stream.split(',').count(); } }
            if changed != fields[7 + ordinal].parse::<bool>().unwrap() || (changed && !(entered.saturating_sub(1)..=completed).contains(&learned_clock)) { clock_errors += 1; errors.push(format!("case={} phase={ordinal} clock={previous_clock}->{learned_clock} call={entered}..{completed}", fields[0])); }
            if used.to_string() != fields[5 + ordinal] { semantic_errors += 1; errors.push(format!("case={} phase={ordinal} used={used}", fields[0])); }
            for (channel, expected) in ["", fields[11 + ordinal * 3], fields[12 + ordinal * 3], fields[13 + ordinal * 3]].iter().enumerate() {
                if streams[channel] != *expected { wire_errors += 1; errors.push(format!("case={} phase={ordinal} channel={channel} native={:?} source={expected:?}", fields[0], streams[channel])); }
            }
            writeln!(&mut phases, "{}\tuse-{ordinal}\t{}\t{}\t{}\t{}", fields[0], streams[0], streams[1], streams[2], streams[3]).unwrap();
            streams_by_use.push((used, changed, streams)); use_times.push((entered, completed, learned_clock)); previous_clock = learned_clock;
        }
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        for (name, actual, expected) in [("learned_point", player.skills[1].point.to_string(), fields[2]), ("hp", player.hp.to_string(), fields[9]), ("mp", player.mp.to_string(), fields[10])] {
            if actual != expected { semantic_errors += 1; errors.push(format!("case={} {name} native={actual} source={expected}", fields[0])); }
        }
        let first = &streams_by_use[0]; let second = &streams_by_use[1];
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], player.skills[1].point, first.0, second.0, first.1, second.1, player.hp, player.mp, first.2[0], first.2[1], first.2[2], first.2[3], second.2[0], second.2[1], second.2[2], second.2[3]).unwrap();
        writeln!(&mut clocks, "{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[0], use_times[0].0, use_times[0].1, use_times[0].2, use_times[1].0, use_times[1].1, use_times[1].2).unwrap();
        cases += 1;
    }
    if let Ok(base) = std::env::var("NRO_OWNER_SLOT_ONE_LIFECYCLE_CAPTURE_BASE") {
        fs::write(format!("{base}-repeat.tsv"), capture).unwrap(); fs::write(format!("{base}-repeat-clocks.tsv"), clocks).unwrap(); fs::write(format!("{base}-repeat-phases.tsv"), phases).unwrap();
    }
    println!("OWNER_SLOT_ONE_REPEAT cases={cases} uses={uses} learned_updates={learned_updates} deliveries={deliveries} clock_errors={clock_errors} semantic_errors={semantic_errors} wire_errors={wire_errors} actual_combat_sync=4 actual_map_roundtrips=4");
    assert_eq!(cases, 4); assert_eq!(uses, 8); assert_eq!(learned_updates, 2); assert_eq!(deliveries, 24);
    assert_eq!(clock_errors, 0, "{}", errors.join("\n")); assert_eq!(semantic_errors, 0, "{}", errors.join("\n")); assert_eq!(wire_errors, 0, "{}", errors.join("\n"));
}
