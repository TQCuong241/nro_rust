use std::{fmt::Write as _, fs};

fn recovery_random_state(random: &JavaRandom) -> u64 {
    format!("{random:?}").split_once("state: ").unwrap().1.split(',').next().unwrap().parse().unwrap()
}

fn recovery_effects(state: &model::MobAiState) -> ([String; 6], [String; 6]) {
    let deadlines = [state.blinded_until_ms, state.sleep_until_ms,
        state.teleport_blinded_until_ms, state.held_until_ms,
        state.chocolate_until_ms, state.mafuba_seal.map(|seal| seal.until_ms)];
    (deadlines.map(|value| value.is_some().to_string()),
        deadlines.map(|value| value.map_or_else(|| "-1".to_owned(), |clock| clock.to_string())))
}

fn recovery_values(mob: &MobState, state: &model::MobAiState, owner: &WorldPlayer) -> Vec<String> {
    let mut enemies = state.temporary_enemies.iter().map(|id| id.0).collect::<Vec<_>>();
    enemies.sort_unstable();
    let mut values = vec![mob.hp.to_string(), mob.max_hp.to_string(), mob.alive.to_string(),
        mob.elite_level.to_string(), mob.max_potential.to_string(),
        mob.respawn_at_ms.map_or_else(|| "-1".to_owned(), |clock| clock.to_string()),
        state.last_attack_at_ms.unwrap_or(0).to_string(), recovery_history(state),
        enemies.iter().map(ToString::to_string).collect::<Vec<_>>().join(","),
        state.mafuba_last_tick_ms.to_string(), owner.combat.hp.to_string(), owner.combat.mp.to_string()];
    let (flags, deadlines) = recovery_effects(state);
    values.extend(flags);
    values.extend(deadlines);
    values
}

fn recovery_events(updates: &[WorldUpdate]) -> String {
    updates.iter().map(|update| {
        let event = match &update.event {
            WorldEvent::MobRespawned { zone, mob_index, template_id, elite_level, hp } =>
                format!("respawn,{},{},{mob_index},{},{elite_level},{hp}", zone.map_id.0, zone.zone_id.0, template_id.0),
            WorldEvent::MobHealthRecovered { zone, mob_index, hp_remaining, reported_damage } =>
                format!("heal,{},{},{mob_index},{hp_remaining},{reported_damage}", zone.map_id.0, zone.zone_id.0),
            other => format!("unexpected:{other:?}"),
        };
        format!("{event}@{}", update.recipients.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join("|")
}

fn recovery_original_events(stream: &str, max_hp: i64, final_hp: i64) -> String {
    if stream.is_empty() { return String::new(); }
    let packets = stream.split(',').collect::<Vec<_>>();
    assert!(matches!(packets.len(), 3 | 4));
    let mut events = Vec::new();
    let mut ordinal = 0;
    let mut hp = max_hp;
    while ordinal < packets.len() {
        let (command, payload) = packets[ordinal].split_once(':').unwrap();
        let bytes = payload.as_bytes().chunks_exact(2).map(|value|
            u8::from_str_radix(std::str::from_utf8(value).unwrap(), 16).unwrap()).collect::<Vec<_>>();
        assert_eq!(bytes[0], 0);
        match command {
            "-13" => {
                assert_eq!(bytes.len(), 7);
                if bytes[2] > 0 { hp = if max_hp <= 20_000_000 { max_hp * 10 } else { 2_000_000_000 }; }
                let wire_hp = i32::from_be_bytes(bytes[3..7].try_into().unwrap());
                assert_eq!(i64::from(wire_hp), hp.min(i64::from(i32::MAX)));
                assert_eq!(packets[ordinal + 1], format!("87:00{}", &payload[6..]));
                events.push(format!("respawn,0,0,0,{},{},{hp}@101,102", bytes[1], bytes[2]));
                ordinal += 2;
            }
            "-9" => {
                assert_eq!(bytes.len(), 11);
                assert_eq!(&bytes[9..], &[0, 255]);
                hp = final_hp;
                let wire_hp = i32::from_be_bytes(bytes[1..5].try_into().unwrap());
                let damage = i32::from_be_bytes(bytes[5..9].try_into().unwrap());
                assert_eq!(i64::from(wire_hp), hp.min(i64::from(i32::MAX)));
                assert_eq!(damage, 1);
                events.push(format!("heal,0,0,0,{hp},{damage}@101,102"));
                ordinal += 1;
            }
            other => panic!("Unexpected whole original recovery packet {other}"),
        }
    }
    assert_eq!(hp, final_hp);
    events.join("|")
}

#[test]
fn full_native_wide_hp_recovery_callbacks_match_original_states_and_whole_streams() {
    let source = include_str!("../testdata/mob_natural_recovery_wide_hp_java.tsv");
    let columns = source.lines().next().unwrap().split('\t').enumerate()
        .map(|(index, name)| (name, index)).collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 81);
    let rows = source.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(rows.len(), 1536);
    assert!(rows.iter().all(|row| row.len() == columns.len()));
    let effects = ["solar", "sleep", "teleport", "rope", "chocolate", "mafuba"];
    let fields = ["hp", "max_hp", "alive", "elite", "potential", "respawn_deadline_ms",
        "last_attack_ms", "recovery_ms", "enemies", "mafuba_last_tick_ms", "owner_hp", "owner_mp"];
    let mut header = ["case", "phase", "seed", "template", "companion_elite", "entered_ms", "completed_ms",
        "replay_ms", "random_before", "random_after", "draws_before", "draws_after", "companion_before", "companion_after"]
        .map(str::to_owned).to_vec();
    for prefix in ["before", "after"] {
        header.extend(fields.map(|field| format!("{prefix}_{field}")));
        header.extend(effects.map(|effect| format!("{prefix}_{effect}")));
        header.extend(effects.map(|effect| format!("{prefix}_{effect}_deadline_ms")));
    }
    header.push("events".to_owned());
    let mut capture = header.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut observed = 0;
    for identity in 0..384 {
        let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
        let integer = |row: &[&'static str], name: &str| input(row, name).parse::<i64>().unwrap();
        let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
        let group = rows.iter().filter(|row| integer(row, "case") == identity).collect::<Vec<_>>();
        assert_eq!(group.len(), 4);
        assert_eq!(group.iter().map(|row| input(row, "phase")).collect::<Vec<_>>(), ["injury", "seed", "recovery", "alive-repeat"]);
        let setup = group[1];
        let first = group[2];
        let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
        let death = clock(first, "before_last_death_ms");
        let target = MobState {
            index: 0, template_id: MobTemplateId(integer(first, "template") as i16), mob_type: 0,
            hp: integer(first, "before_hp"), max_hp: integer(first, "before_max_hp"), alive: false,
            level: 0, elite_level: integer(first, "before_elite") as i8, damage_percent: 0,
            potential_percent: integer(first, "potential_percent") as i16, max_potential: integer(first, "before_potential"),
            position: Position::default(), respawn_at_ms: Some(death + 5_000),
        };
        let companion = MobState { index: 1, template_id: MobTemplateId(0), hp: 100, max_hp: 100,
            alive: true, elite_level: integer(first, "companion_elite") as i8, respawn_at_ms: None, ..target };
        let mut world = World::with_random_seed(integer(setup, "seed"));
        world.add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![target, companion])).unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        for (player_id, map_id) in [(101, 0), (102, 0), (103, 1)] {
            let player = WorldPlayer::new(PlayerId(player_id), Position::default(), CombatStats {
                hp: 300, max_hp: 1003, mp: integer(first, "owner_mp"), max_mp: integer(first, "owner_mp"),
                attack: 0, defense: 0, critical_percent: 0,
            });
            let response = world.execute(WorldCommand::Join { player, map_id: MapId(map_id), preferred_zone: Some(ZoneId(0)) }).unwrap();
            writeln!(&mut observations, "case {identity} complete setup join: {response:#?}").unwrap();
        }
        let mut state = model::MobAiState {
            blinded_until_ms: Some(clock(first, "before_solar_started_ms") + clock(first, "before_solar_duration_ms")),
            ..model::MobAiState::default()
        };
        initialize_recovery_history(&mut state, clock(first, "before_recovery_ms"));
        world.zones.get_mut(&key).unwrap().mob_ai.insert(0, state);
        writeln!(&mut observations, "case {identity} explicit post-original-injury callback inputs; no native death-caller parity claimed; actual original seed phase {}->{}; native random {:?}",
            input(setup, "random_before"), input(setup, "random_after"), world.random).unwrap();
        let mut potential_roll = JavaRandom::new((clock(first, "random_before") ^ 0x5_deec_e66d) as i64);
        let potential_percent = integer(first, "potential_percent") + i64::from(potential_roll.next_int(5).unwrap()) - 2;
        let wide_potential = (i128::from(integer(first, "before_max_hp")) * i128::from(potential_percent) / 100)
            .clamp(0, i128::from(i64::MAX)) as i64;
        for row in &group[2..] {
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_players = world.zones[&key].players.clone();
            let before_companion = format!("{:?}", world.zones[&key].mobs[1]);
            let random_before = recovery_random_state(&world.random);
            let draws_before = world.random.draws;
            let replay = if input(row, "before_recovery_ms") != input(row, "after_recovery_ms") {
                clock(row, "after_recovery_ms")
            } else { clock(row, "entered_ms") };
            world.now_ms = replay;
            let updates = world.advance_time(Duration::ZERO);
            let zone = &world.zones[&key];
            let after_mob = zone.mobs[0];
            let after_ai = &zone.mob_ai[&0];
            let after_companion = format!("{:?}", zone.mobs[1]);
            let actual_events = recovery_events(&updates);
            let expected_events = recovery_original_events(input(row, "owner_packets"), integer(row, "before_max_hp"), integer(row, "after_hp"));
            let before_values = recovery_values(&before_mob, &before_ai, &before_players[&PlayerId(101)]);
            let after_values = recovery_values(&after_mob, after_ai, &zone.players[&PlayerId(101)]);
            let mut values = vec![identity.to_string(), input(row, "phase").to_owned(), input(row, "seed").to_owned(),
                input(row, "template").to_owned(), input(row, "companion_elite").to_owned(),
                input(row, "entered_ms").to_owned(), input(row, "completed_ms").to_owned(), replay.to_string(),
                random_before.to_string(), recovery_random_state(&world.random).to_string(), draws_before.to_string(), world.random.draws.to_string(),
                before_companion.clone(), after_companion.clone()];
            values.extend(before_values.iter().cloned());
            values.extend(after_values.iter().cloned());
            values.push(actual_events.clone());
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            writeln!(&mut observations, "case {identity} phase {} replay {replay} entry {} completion {} before mob {before_mob:#?}\nbefore AI {before_ai:#?}\nbefore players {before_players:#?}\nafter mob {after_mob:#?}\nafter AI {after_ai:#?}\nafter players {:#?}\ncomplete native World.advance_time return {updates:#?}",
                input(row, "phase"), input(row, "entered_ms"), input(row, "completed_ms"), zone.players).unwrap();
            let mut differences = Vec::new();
            for (prefix, mob, ai, native) in [("before", &before_mob, &before_ai, &before_values), ("after", &after_mob, after_ai, &after_values)] {
                for (index, field) in fields[..5].iter().enumerate() {
                    let expected = if *field == "potential" && integer(first, "after_hp") > 0
                        && (prefix == "after" || input(row, "phase") == "alive-repeat") { wide_potential.to_string() }
                        else if *field == "alive" { (integer(row, &format!("{prefix}_hp")) > 0).to_string() }
                        else { input(row, &format!("{prefix}_{field}")).to_owned() };
                    if native[index] != expected { differences.push(format!("{prefix} {field}: native {} original {expected}", native[index])); }
                }
                for (index, field) in [(6, "last_attack_ms"), (7, "recovery_ms"), (8, "enemies"), (9, "mafuba_last_tick_ms")] {
                    if native[index] != input(row, &format!("{prefix}_{field}")) { differences.push(format!("{prefix} {field}: native {} original {}", native[index], input(row, &format!("{prefix}_{field}")))); }
                }
                let (flags, deadlines) = recovery_effects(ai);
                for (index, effect) in effects.iter().enumerate() {
                    let expected_flag = input(row, &format!("{prefix}_{effect}"));
                    let expected_deadline = if expected_flag == "true" {
                        (clock(row, &format!("{prefix}_{effect}_started_ms")) + clock(row, &format!("{prefix}_{effect}_duration_ms"))).to_string()
                    } else { "-1".to_owned() };
                    if flags[index] != expected_flag || deadlines[index] != expected_deadline { differences.push(format!("{prefix} effect {effect} differs")); }
                }
                assert_eq!(mob.index, 0);
            }
            if actual_events != expected_events { differences.push(format!("whole typed return: native {actual_events}; original {expected_events}")); }
            if random_before != clock(row, "random_before") || recovery_random_state(&world.random) != clock(row, "random_after") { differences.push("whole shared JDK RNG state differs".to_owned()); }
            if before_values[11] != input(row, "owner_mp") || after_values[11] != input(row, "owner_mp") { differences.push("owner MP differs".to_owned()); }
            if before_players != zone.players || before_companion != after_companion { differences.push("unrelated players or companion mutated".to_owned()); }
            if !differences.is_empty() { errors.push(format!("case {identity} phase {}: {}", input(row, "phase"), differences.join("; "))); }
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_NATURAL_RECOVERY_WIDE_HP_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("native-full-observation.log"), observations).unwrap();
        fs::write(directory.join("native-state-and-typed-errors.log"), errors.join("\n")).unwrap();
    }
    assert_eq!(observed, 768);
    assert!(errors.is_empty(), "{} of {observed} original callbacks differ:\n{}", errors.len(), errors.join("\n"));
}
