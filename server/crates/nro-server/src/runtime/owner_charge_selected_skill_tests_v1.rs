#[test]
fn owner_charge_current_selected_skill_full_packets_match_actual_original_player_update() {
    use std::fmt::Write as _;
    let original = include_str!("../../testdata/owner_charge_selected_skill_java_points.tsv");
    assert_eq!(original.lines().count(), 5);
    let mut capture = format!("{}\n", original.lines().next().unwrap());
    let mut clocks = String::from("case\tcallback_entered_ms\tcallback_completed_ms\trecovery_before\trecovery_after\tstamina_before\tstamina_after\thealing_clock_correct\tstamina_clock_correct\n");
    let mut cases = 0;
    let mut deliveries = 0;
    let mut clock_errors = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 24);
        let starting_point = fields[2].parse::<i32>().unwrap();
        let current_point = fields[3].parse::<i32>().unwrap();
        let count_before = fields[9].parse::<u32>().unwrap();
        let mut source_input = passive_source_fields("initial");
        source_input[2] = fields[5];
        source_input[3] = fields[6];
        source_input[4] = fields[7];
        source_input[5] = fields[8];
        source_input[13] = fields[10];
        source_input[14] = fields[11];
        let mut fixture = passive_owner_fixture(&source_input);
        let initial = charging_runtime_player("visible", "low", starting_point);
        let current = charging_runtime_player("visible", "low", current_point);
        let catalog = fixture.handler.catalog();
        let (_, starting_skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(starting_point).unwrap()).unwrap();
        let (_, current_skill) = catalog.skill_level(2, SkillTemplateId(8), u8::try_from(current_point).unwrap()).unwrap();
        assert_eq!(current_skill.skill_id, fields[4].parse::<i16>().unwrap());
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.skills = initial.skills;
            active.selected_skill = initial.selected_skill;
            active.power = 2_000_000.max(starting_skill.power_required);
            active.energy_recharge_count = count_before;
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        let mut recharge = nro_services::EnergyRechargeSession::new(fixture.owner.id, PlayerId(101), starting_point, starting_skill.skill_id, unix_time_millis());
        recharge.ticks_completed = count_before;
        fixture.handler.scheduled.lock().unwrap().energy_recharges.insert(fixture.owner.id, recharge);
        let current_player = {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.skills = current.skills;
            active.selected_skill = current.selected_skill;
            active.power = active.power.max(current_skill.power_required);
            active.as_ref().clone()
        };
        let current_profile = fixture.handler.active_skill(&current_player, SkillTemplateId(8)).unwrap();
        assert_eq!(i32::from(current_profile.spec.point), current_point);
        assert_eq!(current_profile.spec.skill_id, fields[4].parse::<i16>().unwrap());
        assert_eq!(current_player.selected_skill, Some(SkillTemplateId(8)));
        let learned = fixture.handler.world.execute(WorldCommand::LearnSkill { player_id: current_player.id, skill: current_profile }).unwrap();
        assert_eq!(learned.location, Some(ZoneKey { map_id: current_player.map_id, zone_id: current_player.zone_id }));
        fixture.handler.world.execute(WorldCommand::SelectSkill { player_id: current_player.id, template_id: SkillTemplateId(8) }).unwrap();
        {
            let scheduled = fixture.handler.scheduled.lock().unwrap();
            assert_eq!(scheduled.energy_recharges[&fixture.owner.id].skill_point, starting_point);
            assert_ne!(starting_point, current_point);
        }
        fixture.handler.start_owner_updates(fixture.owner.id);
        while unix_time_millis() < live_owner_deadline(&fixture.handler, fixture.owner) { thread::sleep(Duration::from_millis(1)); }
        drain_training_armor_setup(&mut fixture);
        let (recovery_before, stamina_before, _) = passive_clock_state(&fixture);
        let entered = unix_time_millis();
        fixture.handler.tick_owner_updates(entered);
        let completed = unix_time_millis();
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        let selected = player.skills.iter().find(|learned| Some(learned.template_id) == player.selected_skill).unwrap();
        assert_eq!(i32::from(selected.point), current_point);
        let stats = player.derived_stats();
        let rates = player.point_recovery_rates();
        let (recovery_after, stamina_after, _) = passive_clock_state(&fixture);
        let healing_clock_correct = recovery_after >= entered && recovery_after <= completed;
        let stamina_clock_correct = stamina_after >= entered && stamina_after <= completed;
        if !healing_clock_correct { clock_errors += 1; }
        if !stamina_clock_correct { clock_errors += 1; }
        let owner_packets = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -961);
        let peer_packets = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -962);
        let outside_packets = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -963);
        deliveries += [&owner_packets, &peer_packets, &outside_packets].into_iter().map(|stream| if stream.is_empty() { 0 } else { stream.split(',').count() }).sum::<usize>();
        let count = fixture.handler.energy_recharge_count(fixture.owner.id);
        let charging = fixture.handler.scheduled.lock().unwrap().energy_recharges.contains_key(&fixture.owner.id);
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", fields[..12].join("\t"), player.hp, player.mp, player.stamina, count, charging, stats.max_hp, stats.max_mp, rates.hp, rates.mp, owner_packets, peer_packets, outside_packets).unwrap();
        writeln!(&mut clocks, "{}\t{entered}\t{completed}\t{recovery_before}\t{recovery_after}\t{stamina_before}\t{stamina_after}\t{healing_clock_correct}\t{stamina_clock_correct}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_SELECTED_SKILL_CAPTURE") { fs::write(path, &capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_CHARGE_SELECTED_SKILL_TIMES") { fs::write(path, &clocks).unwrap(); }
    println!("OWNER_CHARGE_SELECTED_SKILL cases={cases} deliveries={deliveries} clock_errors={clock_errors}");
    assert_eq!(cases, 4);
    assert_eq!(capture, original);
    assert_eq!(deliveries, 44);
    assert_eq!(clock_errors, 0);
}
