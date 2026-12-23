use nro_domain::{ManaUseType, SkillSpec};
use std::{fmt::Write as _, fs};

fn alive_effect_fields(state: &model::MobAiState) -> ([String; 6], [String; 6]) {
    let deadlines = [state.blinded_until_ms, state.sleep_until_ms, state.teleport_blinded_until_ms,
        state.held_until_ms, state.chocolate_until_ms, state.mafuba_seal.map(|seal| seal.until_ms)];
    (deadlines.map(|deadline| deadline.is_some().to_string()),
        deadlines.map(|deadline| deadline.map_or_else(|| "-1".to_owned(), |value| value.to_string())))
}

fn alive_events(updates: &[WorldUpdate]) -> String {
    updates.iter().map(|update| {
        let event = alive_native_effect_injury(&update.event).unwrap_or_else(|| match &update.event {
            WorldEvent::MobEffectRemoved { zone, mob_index, effect_id } =>
                format!("mob-remove,{},{},{mob_index},{effect_id}", zone.map_id.0, zone.zone_id.0),
            WorldEvent::MobBodyChanged { zone, mob_index, icon_id } =>
                format!("mob-body,{},{},{mob_index},{}", zone.map_id.0, zone.zone_id.0, icon_id.map_or(-1, i32::from)),
            WorldEvent::MobDamaged { player_id, skill_id, zone, mob_index, mob_template_id, mob_position,
                mob_level, mob_max_hp, mob_max_potential, damage, hp_remaining, attacker_mp, critical,
                satellite_intelligent, died, drops } => {
                assert!(drops.is_empty());
                format!("mob-damage,{},{},{},{skill_id},{mob_index},{},{},{},{mob_level},{mob_max_hp},{mob_max_potential},{damage},{hp_remaining},{attacker_mp},{critical},{satellite_intelligent},{died}",
                    zone.map_id.0, zone.zone_id.0, player_id.0, mob_template_id.0, mob_position.x, mob_position.y)
            }
            other => format!("unexpected:{other:?}"),
        });
        format!("{event}@{}", update.recipients.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join("|")
}

fn alive_original_events(stream: &str) -> String {
    if stream.is_empty() { return String::new(); }
    stream.split(',').map(|raw| {
        let (command, payload) = raw.split_once(':').unwrap();
        let bytes = payload.as_bytes().chunks_exact(2).map(|pair|
            u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect::<Vec<_>>();
        let event = match command {
            "-112" => { assert_eq!(bytes, [0, 0]); "mob-body,0,0,0,-1".to_owned() }
            "-9" => {
                assert_eq!(bytes.len(), 14);
                assert_eq!(bytes[0], 0);
                assert_eq!(bytes[9], 0);
                assert_eq!(&bytes[10..], &[255; 4]);
                let hp = i32::from_be_bytes(bytes[1..5].try_into().unwrap());
                let damage = i32::from_be_bytes(bytes[5..9].try_into().unwrap());
                format!("mob-injury,0,0,0,{damage},{hp}")
            }
            other => panic!("Unexpected complete original alive callback packet {other}"),
        };
        format!("{event}@101,102")
    }).collect::<Vec<_>>().join("|")
}

#[test]
fn full_native_alive_mafuba_callbacks_match_original_states_and_whole_streams() {
    let source = include_str!("../testdata/mob_mafuba_alive_java.tsv");
    let columns = source.lines().next().unwrap().split('\t').enumerate()
        .map(|(index, name)| (name, index)).collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 83);
    let rows = source.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(rows.len(), 6048);
    let effects = ["solar", "sleep", "teleport", "rope", "chocolate", "mafuba"];
    let mut header = ["case", "phase", "replay_ms", "entered_ms", "completed_ms", "random_before", "random_after",
        "hp_before", "hp_after", "max_hp", "alive_before", "alive_after", "owner_mp_before", "owner_mp_after",
        "tick_before", "tick_after", "caster_type_before", "caster_type_after", "caster_hp_max", "skill_id", "point"]
        .map(str::to_owned).to_vec();
    for prefix in ["active_before", "active_after", "deadline_before", "deadline_after"] {
        header.extend(effects.map(|effect| format!("{prefix}_{effect}")));
    }
    header.push("events".to_owned());
    let mut capture = header.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut observed = 0;
    for phases in rows.chunks_exact(3) {
        let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
        let integer = |row: &[&'static str], name: &str| input(row, name).parse::<i64>().unwrap();
        let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
        let setup = &phases[0];
        let first = &phases[1];
        assert_eq!(input(setup, "phase"), "setup");
        let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
        let mut world = World::with_random_seed(integer(setup, "seed"));
        world.add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![MobState {
            index: 0, template_id: MobTemplateId(integer(setup, "template") as i16), mob_type: 0,
            hp: integer(first, "before_hp"), max_hp: integer(first, "before_max_hp"), alive: true,
            level: 0, elite_level: 0, damage_percent: 0, potential_percent: 50, max_potential: 42,
            position: Position::default(), respawn_at_ms: None,
        }])).unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        for (identity, map_id) in [(101, 0), (102, 0), (103, 1)] {
            let mut player = WorldPlayer::new(PlayerId(identity), Position::default(), CombatStats {
                hp: integer(setup, "caster_hp_max"), max_hp: integer(setup, "caster_hp_max"),
                mp: integer(setup, "caster_mp"), max_mp: integer(setup, "caster_mp"), attack: 0, defense: 0, critical_percent: 0,
            });
            if identity == 101 {
                player.learn_skill(ActiveSkill::new(SkillSpec {
                    template_id: SkillTemplateId(26), skill_id: integer(setup, "skill_id") as i16,
                    point: integer(setup, "point") as u8, skill_type: 1, damage_percent: 0, mana_use: 0,
                    mana_use_type: ManaUseType::Fixed, cooldown_ms: 0,
                }, None));
                player.selected_skill = Some(SkillTemplateId(26));
            }
            let joined = world.execute(WorldCommand::Join { player, map_id: MapId(map_id), preferred_zone: Some(ZoneId(0)) }).unwrap();
            writeln!(&mut observations, "case {} complete join: {joined:#?}", input(setup, "case")).unwrap();
        }
        let deadline = |effect: &str| clock(first, &format!("before_{effect}_started_ms")) + clock(first, &format!("before_{effect}_duration_ms"));
        let mut state = model::MobAiState {
            blinded_until_ms: Some(deadline("solar")),
            chocolate_until_ms: (input(first, "before_chocolate") == "true").then(|| deadline("chocolate")),
            mafuba_seal: Some(model::MafubaSeal {
                until_ms: deadline("mafuba"), next_tick_ms: clock(setup, "setup_clock_ms") + 500,
                damage: 0, caster_id: PlayerId(101), skill_id: integer(setup, "skill_id") as i16,
                type_item: integer(setup, "bottle_type") as u8,
            }), ..model::MobAiState::default()
        };
        initialize_alive_native_history(&mut state, world.zones.get_mut(&key).unwrap().players.get_mut(&PlayerId(101)).unwrap(),
            clock(first, "before_mafuba_last_tick_ms"), integer(first, "caster_bottle_type") as u8, clock(setup, "setup_clock_ms"));
        world.zones.get_mut(&key).unwrap().mob_ai.insert(0, state);
        for row in &phases[1..] {
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let before_history = alive_native_history(&before_ai, &before_owner);
            let random_before = format!("{:?}", world.random);
            let replay_ms = if input(row, "before_mafuba_last_tick_ms") != input(row, "after_mafuba_last_tick_ms") {
                clock(row, "after_mafuba_last_tick_ms")
            } else { clock(row, "entered_ms") };
            world.now_ms = replay_ms;
            let updates = world.advance_time(Duration::ZERO);
            let after_mob = world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let after_history = alive_native_history(after_ai, after_owner);
            let random_after = format!("{:?}", world.random);
            let (before_flags, before_deadlines) = alive_effect_fields(&before_ai);
            let (after_flags, after_deadlines) = alive_effect_fields(after_ai);
            let actual_events = alive_events(&updates);
            let expected_events = alive_original_events(input(row, "owner_packets"));
            let expected_before = effects.map(|name| input(row, &format!("before_{name}")).to_owned());
            let expected_after = effects.map(|name| input(row, &format!("after_{name}")).to_owned());
            writeln!(&mut observations, "case {} phase {} replay_ms {replay_ms} original entry {} completion {} before mob: {before_mob:#?}\nbefore AI: {before_ai:#?}\nbefore owner: {before_owner:#?}\nafter mob: {after_mob:#?}\nafter AI: {after_ai:#?}\nafter owner: {after_owner:#?}\ncomplete full callback: {updates:#?}", input(row, "case"), input(row, "phase"), input(row, "entered_ms"), input(row, "completed_ms")).unwrap();
            let mut values = vec![input(row, "case").to_owned(), input(row, "phase").to_owned(), replay_ms.to_string(),
                input(row, "entered_ms").to_owned(), input(row, "completed_ms").to_owned(), random_before.clone(), random_after.clone(),
                before_mob.hp.to_string(), after_mob.hp.to_string(), after_mob.max_hp.to_string(), before_mob.alive.to_string(), after_mob.alive.to_string(),
                before_owner.combat.mp.to_string(), after_owner.combat.mp.to_string(), before_history.0.clone(), after_history.0.clone(),
                before_history.1.clone(), after_history.1.clone(), before_owner.combat.max_hp.to_string(),
                before_owner.skills[&SkillTemplateId(26)].spec.skill_id.to_string(), before_owner.skills[&SkillTemplateId(26)].spec.point.to_string()];
            values.extend(before_flags.iter().cloned()); values.extend(after_flags.iter().cloned());
            values.extend(before_deadlines); values.extend(after_deadlines); values.push(actual_events.clone());
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            if actual_events != expected_events || before_flags != expected_before || after_flags != expected_after
                || before_mob.hp != integer(row, "before_hp") || after_mob.hp != integer(row, "after_hp")
                || before_history.0 != input(row, "before_mafuba_last_tick_ms") || after_history.0 != input(row, "after_mafuba_last_tick_ms")
                || before_history.1 != input(row, "caster_bottle_type") || after_history.1 != input(row, "caster_bottle_type")
                || random_before != random_after || before_owner.combat.mp != after_owner.combat.mp {
                errors.push(format!("case {} phase {} actual state/whole callback differs: before flags {before_flags:?} expected {expected_before:?}; after flags {after_flags:?} expected {expected_after:?}; history {before_history:?}->{after_history:?}; HP {}->{}; actual {actual_events}; original {expected_events}", input(row, "case"), input(row, "phase"), before_mob.hp, after_mob.hp));
            }
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_MAFUBA_ALIVE_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("native-full-observation.log"), observations).unwrap();
        fs::write(directory.join("native-state-and-typed-errors.log"), errors.join("\n")).unwrap();
    }
    assert_eq!(observed, 4032);
    assert!(errors.is_empty(), "{} of {observed} original alive callbacks differ:\n{}", errors.len(), errors.join("\n"));
}
