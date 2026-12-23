use super::*;
use std::{fmt::Write as _, fs};

fn body_active_fields(state: &model::MobAiState) -> [String; 6] {
    [
        state.blinded_until_ms.is_some(),
        state.sleep_until_ms.is_some(),
        state.teleport_blinded_until_ms.is_some(),
        state.held_until_ms.is_some(),
        state.chocolate_until_ms.is_some(),
        state.mafuba_seal.is_some(),
    ]
    .map(|active| active.to_string())
}

fn body_deadline_fields(state: &model::MobAiState) -> [String; 6] {
    [
        state.blinded_until_ms,
        state.sleep_until_ms,
        state.teleport_blinded_until_ms,
        state.held_until_ms,
        state.chocolate_until_ms,
        state.mafuba_seal.map(|seal| seal.until_ms),
    ]
    .map(|deadline| deadline.map_or_else(|| "-1".to_owned(), |value| value.to_string()))
}

fn body_events(updates: &[WorldUpdate]) -> String {
    updates
        .iter()
        .map(|update| {
            let event = match &update.event {
                WorldEvent::MobEffectRemoved {
                    zone,
                    mob_index,
                    effect_id,
                } => format!(
                    "mob-remove,{},{},{mob_index},{effect_id}",
                    zone.map_id.0, zone.zone_id.0
                ),
                WorldEvent::MobBodyChanged {
                    zone,
                    mob_index,
                    icon_id,
                } => format!(
                    "mob-body,{},{},{mob_index},{}",
                    zone.map_id.0,
                    zone.zone_id.0,
                    icon_id.map_or(-1, i32::from)
                ),
                other => format!("unexpected:{other:?}"),
            };
            format!(
                "{event}@{}",
                update
                    .recipients
                    .iter()
                    .map(|id| id.0.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn body_original_updates(stream: &str, zone: ZoneKey) -> Vec<WorldUpdate> {
    if stream.is_empty() {
        return Vec::new();
    }
    stream
        .split(',')
        .map(|raw| {
            let (command, payload) = raw.split_once(':').unwrap();
            let bytes = payload
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect::<Vec<_>>();
            let event = match command {
                "-124" => {
                    assert_eq!(bytes.len(), 4);
                    assert_eq!(&bytes[..2], &[0, 1]);
                    WorldEvent::MobEffectRemoved {
                        zone,
                        mob_index: i16::from(bytes[3]),
                        effect_id: bytes[2],
                    }
                }
                "-112" => {
                    assert_eq!(bytes, [0, 0]);
                    WorldEvent::MobBodyChanged {
                        zone,
                        mob_index: 0,
                        icon_id: None,
                    }
                }
                other => panic!("Unexpected actual original full body callback packet {other}"),
            };
            WorldUpdate {
                recipients: vec![PlayerId(101), PlayerId(102)],
                event,
            }
        })
        .collect()
}

#[test]
fn full_native_dead_mob_callbacks_match_all_original_body_cleanup_streams() {
    let source = include_str!("../testdata/mob_body_death_callbacks_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 76);
    let rows = source
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 4096);
    assert!(rows.iter().all(|row| row.len() == 76));
    let effects = ["solar", "sleep", "teleport", "rope", "chocolate", "mafuba"];
    let mut capture = vec![
        "case",
        "phase",
        "mask",
        "mafuba_type",
        "replay_ms",
        "random_before",
        "random_after",
        "hp_before",
        "hp_after",
        "max_hp",
        "alive_before",
        "alive_after",
        "owner_mp_before",
        "owner_mp_after",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for prefix in [
        "active_before",
        "active_after",
        "deadline_before",
        "deadline_after",
    ] {
        capture.extend(effects.map(|effect| format!("{prefix}_{effect}")));
    }
    capture.push("events".to_owned());
    let mut capture = capture.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut observed = 0;
    for phases in rows.chunks_exact(4) {
        let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
        let setup = &phases[0];
        let injury_row = &phases[1];
        assert_eq!(input(setup, "phase"), "setup");
        assert_eq!(input(injury_row, "phase"), "injury");
        assert!(
            phases
                .iter()
                .all(|row| input(row, "case") == input(setup, "case"))
        );
        let integer = |row: &[&'static str], name: &str| input(row, name).parse::<i64>().unwrap();
        let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::with_random_seed(integer(setup, "seed"));
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![MobState {
                    index: 0,
                    template_id: MobTemplateId(19),
                    mob_type: 0,
                    hp: 100,
                    max_hp: 100,
                    alive: true,
                    level: 0,
                    elite_level: 0,
                    damage_percent: 0,
                    potential_percent: 50,
                    max_potential: 42,
                    position: Position::default(),
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        for (identity, map_id) in [(101, 0), (102, 0), (103, 1)] {
            let player = WorldPlayer::new(
                PlayerId(identity),
                Position::default(),
                CombatStats {
                    hp: 300,
                    max_hp: 300,
                    mp: 1207,
                    max_mp: 1207,
                    attack: 0,
                    defense: 0,
                    critical_percent: 0,
                },
            );
            let response = world
                .execute(WorldCommand::Join {
                    player,
                    map_id: MapId(map_id),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
            writeln!(
                &mut observations,
                "case {} complete join: {response:#?}",
                input(setup, "case")
            )
            .unwrap();
        }
        let deadline = clock(setup, "setup_clock_ms") + 9000;
        let mask = integer(setup, "mask");
        let state = model::MobAiState {
            temporary_enemies: HashSet::from([PlayerId(101), PlayerId(102)]),
            blinded_until_ms: (mask & 1 != 0).then_some(deadline),
            sleep_until_ms: (mask & 2 != 0).then_some(deadline),
            teleport_blinded_until_ms: (mask & 4 != 0).then_some(deadline),
            held_until_ms: (mask & 8 != 0).then_some(deadline),
            chocolate_until_ms: (mask & 16 != 0).then_some(deadline),
            mafuba_seal: (mask & 32 != 0).then_some(model::MafubaSeal {
                until_ms: deadline,
                next_tick_ms: 500,
                damage: 0,
                caster_id: PlayerId(101),
                skill_id: 0,
                type_item: integer(setup, "mafuba_type") as u8,
            }),
            ..model::MobAiState::default()
        };
        assert_eq!(
            body_active_fields(&state),
            effects.map(|name| input(setup, &format!("after_{name}")).to_owned())
        );
        world.zones.get_mut(&key).unwrap().mob_ai.insert(0, state);
        let injury = world
            .zones
            .get_mut(&key)
            .unwrap()
            .damage_mob_with_options(
                0,
                1000,
                clock(injury_row, "after_last_death_ms"),
                PlayerId(-1),
                true,
            )
            .unwrap();
        writeln!(
            &mut observations,
            "case {} actual injury: {injury:#?}",
            input(setup, "case")
        )
        .unwrap();
        assert_eq!(world.zones[&key].mobs[0].hp, 0);
        for row in &phases[2..] {
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let random_before = format!("{:?}", world.random);
            world.now_ms = clock(row, "entered_ms");
            let updates = world.advance_time(Duration::ZERO);
            let after_mob = world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let random_after = format!("{:?}", world.random);
            writeln!(&mut observations, "case {} phase {} before mob: {before_mob:#?}\nbefore AI: {before_ai:#?}\nbefore owner: {before_owner:#?}\nafter mob: {after_mob:#?}\nafter AI: {after_ai:#?}\nafter owner: {after_owner:#?}\ncomplete full callback: {updates:#?}", input(row, "case"), input(row, "phase")).unwrap();
            let expected = body_original_updates(input(row, "owner_packets"), key);
            assert_eq!(input(row, "owner_packets"), input(row, "peer_packets"));
            assert_eq!(input(row, "outside_packets"), "");
            let before_flags = body_active_fields(&before_ai);
            let after_flags = body_active_fields(after_ai);
            let expected_before =
                effects.map(|name| input(row, &format!("before_{name}")).to_owned());
            let expected_after =
                effects.map(|name| input(row, &format!("after_{name}")).to_owned());
            let mut values = vec![
                input(row, "case").to_owned(),
                input(row, "phase").to_owned(),
                mask.to_string(),
                input(row, "mafuba_type").to_owned(),
                world.now_ms.to_string(),
                random_before.clone(),
                random_after.clone(),
                before_mob.hp.to_string(),
                after_mob.hp.to_string(),
                after_mob.max_hp.to_string(),
                before_mob.alive.to_string(),
                after_mob.alive.to_string(),
                before_owner.combat.mp.to_string(),
                after_owner.combat.mp.to_string(),
            ];
            values.extend(before_flags.iter().cloned());
            values.extend(after_flags.iter().cloned());
            values.extend(body_deadline_fields(&before_ai));
            values.extend(body_deadline_fields(after_ai));
            values.push(body_events(&updates));
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            if updates != expected
                || before_flags != expected_before
                || after_flags != expected_after
                || random_before != random_after
                || after_mob.hp != 0
                || after_mob.alive
                || before_owner.combat.mp != after_owner.combat.mp
            {
                errors.push(format!("case {} phase {} mask {mask}: actual state/whole callback differs\nbefore active: {before_flags:?}, expected: {expected_before:?}\nafter active: {after_flags:?}, expected: {expected_after:?}\nactual: {updates:#?}\noriginal: {expected:#?}", input(row, "case"), input(row, "phase")));
            }
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_BODY_DEATH_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("native-full-observation.log"), observations).unwrap();
        fs::write(
            directory.join("native-state-and-typed-errors.log"),
            errors.join("\n"),
        )
        .unwrap();
    }
    assert_eq!(observed, 2048);
    assert!(
        errors.is_empty(),
        "{} of {observed} actual original body callbacks differ:\n{}",
        errors.len(),
        errors.join("\n")
    );
}
