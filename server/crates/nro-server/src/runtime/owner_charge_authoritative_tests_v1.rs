#[test]
fn owner_charge_authoritative_vitals_full_packets_match_actual_original_player_update() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_charge_authoritative_java_points.tsv");
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut clocks = String::from("case\tcallback_entered_ms\tcallback_completed_ms\trecovery_before\trecovery_after\tstamina_before\tstamina_after\thealing_clock_correct\tstamina_clock_correct\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut clock_errors = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 26);
        let point = fields[2].parse::<i32>().unwrap();
        let mut source_input = passive_source_fields("initial");
        source_input[2] = fields[4];
        source_input[3] = fields[5];
        source_input[4] = fields[6];
        source_input[5] = fields[7];
        source_input[13] = fields[10];
        source_input[14] = fields[11];
        let mut fixture = passive_owner_fixture(&source_input);
        let learned = charging_runtime_player("visible", "low", point);
        let catalog = fixture.handler.catalog();
        let (_, skill) = catalog.skill_level(2, nro_domain::SkillTemplateId(8), u8::try_from(point).unwrap()).unwrap();
        assert_eq!(skill.skill_id, fields[3].parse::<i16>().unwrap());
        let count_before = fields[8].parse::<u32>().unwrap();
        let charging_before = fields[9].parse::<bool>().unwrap();
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.skills = learned.skills;
            active.selected_skill = learned.selected_skill;
            active.power = 2_000_000.max(skill.power_required);
            active.energy_recharge_count = count_before;
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        if charging_before {
            let mut recharge = nro_services::EnergyRechargeSession::new(fixture.owner.id, nro_domain::PlayerId(101), point, skill.skill_id, unix_time_millis());
            recharge.ticks_completed = count_before;
            fixture.handler.scheduled.lock().unwrap().energy_recharges.insert(fixture.owner.id, recharge);
        }
        fixture.handler.start_owner_updates(fixture.owner.id);
        while unix_time_millis() < live_owner_deadline(&fixture.handler, fixture.owner) { thread::sleep(Duration::from_millis(1)); }
        drain_training_armor_setup(&mut fixture);
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let mut authoritative = fixture.handler.active_player(fixture.owner.id).unwrap();
        authoritative.hp = fields[12].parse().unwrap();
        authoritative.mp = fields[13].parse().unwrap();
        fixture.handler.world.execute(WorldCommand::UpdateCombat {
            player_id: authoritative.id, combat: RuntimeHandler::combat_stats(&authoritative),
        }).unwrap();
        let cached = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!((cached.hp, cached.mp), (fields[5].parse().unwrap(), fields[6].parse().unwrap()));
        let entered = unix_time_millis();
        fixture.handler.tick_owner_updates(entered);
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let stats = player.derived_stats();
        let rates = player.point_recovery_rates();
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let home = (21..=23).contains(&player.map_id.0);
        let healing_due = !home && fields[10] == "zero";
        let stamina_due = !home && fields[11] == "zero" && fields[7].parse::<i16>().unwrap() < 1000;
        let healing_clock_correct = if healing_due { recovery_after >= entered && recovery_after <= completed } else { recovery_after == recovery_before };
        let stamina_clock_correct = if stamina_due { stamina_after >= entered && stamina_after <= completed } else { stamina_after == stamina_before };
        if !healing_clock_correct { clock_errors += 1; }
        if !stamina_clock_correct { clock_errors += 1; }
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -951);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -952);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -953);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|stream| if stream.is_empty() { 0 } else { stream.split(',').count() }).sum::<usize>();
        let count = fixture.handler.energy_recharge_count(fixture.owner.id);
        let charging = fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id);
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[..14].join("\t"), player.hp, player.mp, player.stamina, count, charging, stats.max_hp, stats.max_mp, rates.hp, rates.mp, owner_packets, peer_packets, outside_packets).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{healing_clock_correct}\t{stamina_clock_correct}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_AUTHORITATIVE_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_AUTHORITATIVE_TIMES") { fs::write(path, &clocks).unwrap(); }
    println!("OWNER_CHARGE_AUTHORITATIVE cases={cases} deliveries={deliveries} clock_errors={clock_errors}");
    assert_eq!(cases, 8);
    assert_eq!(deliveries, 84);
    assert_eq!(clock_errors, 0);
    assert_eq!(capture, original);
}
