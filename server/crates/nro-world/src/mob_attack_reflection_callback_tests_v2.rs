use super::*;
use nro_domain::{ManaUseType, SkillSpec};
use std::{fmt::Write as _, fs};

fn reflection_actor_fields(player: &WorldPlayer) -> Vec<String> {
    [
        player.id.0,
        i64::from(player.position.x),
        i64::from(player.position.y),
        player.combat.hp,
        player.combat.max_hp,
        player.combat.mp,
        player.combat.max_mp,
        player.combat.defense,
        i64::from(player.technique.reflect_damage_percent),
    ]
    .map(|value| value.to_string())
    .to_vec()
}

fn reflection_events(updates: &[WorldUpdate]) -> String {
    updates.iter().map(|update| {
        let event = match &update.event {
            WorldEvent::MobInjured { zone, mob_index, damage, hp_remaining } =>
                format!("mob-injury,{},{},{mob_index},{damage},{hp_remaining}", zone.map_id.0, zone.zone_id.0),
            WorldEvent::MobDamageReflected { zone, mob_index, damage, hp_remaining } =>
                format!("mob-reflection,{},{},{mob_index},{damage},{hp_remaining}", zone.map_id.0, zone.zone_id.0),
            WorldEvent::PlayerDamaged { zone, source_mob_index, target_id, damage, hp_remaining, critical, died,
                combat_version, session_id, attacker_id, skill_id, attacker_mp } =>
                format!("player-damage,{},{},{},{},{damage},{hp_remaining},{critical},{died},{combat_version},{session_id},{},{},{}",
                    zone.map_id.0, zone.zone_id.0, source_mob_index.map_or_else(|| "none".to_owned(), |value| value.to_string()), target_id.0,
                    attacker_id.map_or_else(|| "none".to_owned(), |value| value.0.to_string()),
                    skill_id.map_or_else(|| "none".to_owned(), |value| value.to_string()),
                    attacker_mp.map_or_else(|| "none".to_owned(), |value| value.to_string())),
            other => format!("unexpected:{other:?}"),
        };
        format!("{event}@{}", update.recipients.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join("|")
}

fn reflection_original_events(row: &[&str], columns: &HashMap<&str, usize>) -> String {
    let integer = |name: &str| row[columns[name]].parse::<i64>().unwrap();
    if row[columns["phase"]] != "first" {
        return String::new();
    }
    let mut expected = vec![format!(
        "player-damage,0,0,0,101,{},{},false,false,2,0,none,none,none@101,102",
        integer("owner_before_hp") - integer("owner_after_hp"),
        integer("owner_after_hp")
    )];
    if integer("owner_before_reflect") != 0 {
        let reflected = integer("before_hp") - integer("after_hp");
        let hp = integer("after_hp");
        expected.push(format!("mob-injury,0,0,0,{reflected},{hp}@101,102"));
        expected.push(format!("mob-reflection,0,0,0,{reflected},{hp}@101,102"));
    }
    expected.join("|")
}

#[test]
fn full_native_mob_reflection_callbacks_match_original_states_rng_and_whole_streams() {
    let source = include_str!("../testdata/mob_attack_reflection_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 194);
    let rows = source
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 1080);
    assert!(rows.iter().all(|row| row.len() == columns.len()));
    let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
    let integer = |row: &[&'static str], name: &str| input(row, name).parse::<i64>().unwrap();
    let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
    let mut header = [
        "case",
        "phase",
        "entered_ms",
        "completed_ms",
        "replay_ms",
        "fixed_damage_input",
        "fixed_damage_actual",
        "damage_percent",
        "level",
        "point",
        "skill_id",
        "caster_type",
        "bottle_type",
        "random_before",
        "random_after",
        "hp_before",
        "hp_after",
        "max_hp",
        "alive_before",
        "alive_after",
        "elite_before",
        "elite_after",
        "potential_before",
        "potential_after",
        "tick_before",
        "tick_after",
        "attack_before",
        "attack_after",
        "recovery_before",
        "recovery_after",
        "solar_before",
        "solar_after",
        "solar_deadline_before",
        "solar_deadline_after",
        "mafuba_before",
        "mafuba_after",
        "mafuba_deadline_before",
        "mafuba_deadline_after",
        "seal_type_before",
        "seal_type_after",
        "seal_caster_before",
        "seal_caster_after",
        "enemies_before",
        "enemies_after",
    ]
    .map(str::to_owned)
    .to_vec();
    for prefix in ["owner_before", "owner_after", "peer_before", "peer_after"] {
        header.extend(
            [
                "id",
                "x",
                "y",
                "hp",
                "max_hp",
                "mp",
                "max_mp",
                "defense",
                "reflection_per_mille",
            ]
            .map(|field| format!("{prefix}_{field}")),
        );
    }
    header.push("events".to_owned());
    assert_eq!(header.len(), 81);
    let mut capture = header.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for identity in 0..360 {
        let setup = &rows[identity * 3];
        let first = &rows[identity * 3 + 1];
        assert_eq!(input(setup, "phase"), "setup");
        assert_eq!(input(first, "phase"), "first");
        assert_eq!(input(first, "case"), identity.to_string());
        let mut world = World::with_random_seed(integer(first, "seed"));
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![MobState {
                    index: 0,
                    template_id: MobTemplateId(19),
                    mob_type: 0,
                    hp: integer(first, "before_hp"),
                    max_hp: integer(first, "before_max_hp"),
                    alive: true,
                    level: integer(first, "level") as i8,
                    elite_level: 0,
                    damage_percent: integer(first, "damage_percent") as i16,
                    potential_percent: 50,
                    max_potential: integer(first, "before_potential"),
                    position: Position { x: 0, y: 0 },
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
        for (player_id, zone_id, prefix) in [(102, 0, "peer"), (101, 0, "owner"), (103, 1, "owner")]
        {
            let mut player = WorldPlayer::new(
                PlayerId(player_id),
                Position {
                    x: integer(first, &format!("{prefix}_before_x")) as i16,
                    y: integer(first, &format!("{prefix}_before_y")) as i16,
                },
                CombatStats {
                    hp: integer(first, &format!("{prefix}_before_hp")),
                    max_hp: integer(first, &format!("{prefix}_before_max_hp")),
                    mp: integer(first, &format!("{prefix}_before_mp")),
                    max_mp: integer(first, &format!("{prefix}_before_max_mp")),
                    attack: 0,
                    defense: integer(first, &format!("{prefix}_before_defense")),
                    critical_percent: 0,
                },
            );
            if player_id == 101 {
                player.technique.reflect_damage_percent =
                    i16::try_from(integer(first, "owner_before_reflect") * 10).unwrap();
                player.learn_skill(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(26),
                        skill_id: integer(first, "skill_id") as i16,
                        point: integer(first, "point") as u8,
                        skill_type: 1,
                        damage_percent: 0,
                        mana_use: 0,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 0,
                    },
                    None,
                ));
                player.selected_skill = Some(SkillTemplateId(26));
                player.mafuba_type_item = integer(first, "caster_bottle_type") as u8;
            }
            let joined = world
                .execute(WorldCommand::Join {
                    player,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(zone_id)),
                })
                .unwrap();
            writeln!(
                &mut observations,
                "case {identity} complete join {player_id}: {joined:#?}"
            )
            .unwrap();
        }
        let seal = (input(first, "before_mafuba") == "true").then(|| MafubaSeal {
            caster_id: PlayerId(101),
            skill_id: integer(first, "skill_id") as i16,
            damage: 0,
            next_tick_ms: 500,
            until_ms: clock(first, "before_mafuba_started_ms")
                + clock(first, "before_mafuba_duration_ms"),
            type_item: integer(first, "bottle_type") as u8,
        });
        world.zones.get_mut(&key).unwrap().mob_ai.insert(
            0,
            model::MobAiState {
                blinded_until_ms: (input(first, "before_solar") == "true").then(|| {
                    clock(first, "before_solar_started_ms")
                        + clock(first, "before_solar_duration_ms")
                }),
                mafuba_seal: seal,
                recovery_at_ms: clock(first, "before_recovery_ms"),
                ..model::MobAiState::default()
            },
        );
        world
            .set_mob_fixed_damage(key, 0, integer(first, "fixed_damage"))
            .unwrap();
        let fixed_damage_actual = world.zones[&key].mob_ai[&0].fixed_attack_damage;
        let mut expected_tick = 0_u64;
        for phase_offset in 1..=2 {
            let row = &rows[identity * 3 + phase_offset];
            let phase = input(row, "phase");
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let before_peer = world.zones[&key].players[&PlayerId(102)].clone();
            let random_before = format!("{:?}", world.random);
            let attack_written =
                input(row, "before_last_attack_ms") != input(row, "after_last_attack_ms");
            let tick_written =
                input(row, "before_mafuba_last_tick_ms") != input(row, "after_mafuba_last_tick_ms");
            let replay_ms = clock(
                row,
                if attack_written {
                    "after_last_attack_ms"
                } else if tick_written {
                    "after_mafuba_last_tick_ms"
                } else {
                    "completed_ms"
                },
            );
            world.now_ms = replay_ms;
            let updates = world.advance_time(Duration::ZERO);
            let after_mob = world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let after_peer = &world.zones[&key].players[&PlayerId(102)];
            let random_after = format!("{:?}", world.random);
            let events = reflection_events(&updates);
            let expected_events = reflection_original_events(row, &columns);
            let draws_before = if phase_offset == 2 && !input(row, "mode").contains("stun") {
                4
            } else {
                0
            };
            let draws_after = if input(row, "mode").contains("stun") {
                0
            } else {
                4
            };
            let expected_before_tick = expected_tick;
            if tick_written {
                expected_tick = replay_ms;
            }
            let matched = before_mob.hp == integer(row, "before_hp")
                && after_mob.hp == integer(row, "after_hp")
                && before_owner.combat.hp == integer(row, "owner_before_hp")
                && after_owner.combat.hp == integer(row, "owner_after_hp")
                && fixed_damage_actual == integer(row, "fixed_damage")
                && events == expected_events
                && before_ai.mafuba_last_tick_ms == expected_before_tick
                && after_ai.mafuba_last_tick_ms == expected_tick
                && before_ai.last_attack_at_ms.unwrap_or(0) == clock(row, "before_last_attack_ms")
                && after_ai.last_attack_at_ms.unwrap_or(0) == clock(row, "after_last_attack_ms")
                && random_before
                    == format!(
                        "JavaRandom {{ state: {}, draws: {draws_before} }}",
                        input(row, "random_before")
                    )
                && random_after
                    == format!(
                        "JavaRandom {{ state: {}, draws: {draws_after} }}",
                        input(row, "random_after")
                    );
            if !matched {
                errors.push(format!("case {identity} phase {phase}: native attack state/RNG/complete typed stream differs"));
            }
            let deadline = |value: Option<u64>| {
                value.map_or_else(|| "-1".to_owned(), |value| value.to_string())
            };
            let enemies = |state: &model::MobAiState| {
                let mut ids = state
                    .temporary_enemies
                    .iter()
                    .map(|id| id.0)
                    .collect::<Vec<_>>();
                ids.sort_unstable();
                ids.into_iter()
                    .map(|id| id.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let mut values = vec![
                identity.to_string(),
                phase.to_owned(),
                input(row, "entered_ms").to_owned(),
                input(row, "completed_ms").to_owned(),
                replay_ms.to_string(),
                integer(row, "fixed_damage").to_string(),
                fixed_damage_actual.to_string(),
                after_mob.damage_percent.to_string(),
                after_mob.level.to_string(),
                integer(row, "point").to_string(),
                integer(row, "skill_id").to_string(),
                after_owner.mafuba_type_item.to_string(),
                integer(row, "bottle_type").to_string(),
                random_before,
                random_after,
                before_mob.hp.to_string(),
                after_mob.hp.to_string(),
                after_mob.max_hp.to_string(),
                before_mob.alive.to_string(),
                after_mob.alive.to_string(),
                before_mob.elite_level.to_string(),
                after_mob.elite_level.to_string(),
                before_mob.max_potential.to_string(),
                after_mob.max_potential.to_string(),
                before_ai.mafuba_last_tick_ms.to_string(),
                after_ai.mafuba_last_tick_ms.to_string(),
                before_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                after_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                before_ai.recovery_at_ms.to_string(),
                after_ai.recovery_at_ms.to_string(),
                before_ai.blinded_until_ms.is_some().to_string(),
                after_ai.blinded_until_ms.is_some().to_string(),
                deadline(before_ai.blinded_until_ms),
                deadline(after_ai.blinded_until_ms),
                before_ai.mafuba_seal.is_some().to_string(),
                after_ai.mafuba_seal.is_some().to_string(),
                deadline(before_ai.mafuba_seal.map(|seal| seal.until_ms)),
                deadline(after_ai.mafuba_seal.map(|seal| seal.until_ms)),
                before_ai
                    .mafuba_seal
                    .map_or(-1, |seal| i16::from(seal.type_item))
                    .to_string(),
                after_ai
                    .mafuba_seal
                    .map_or(-1, |seal| i16::from(seal.type_item))
                    .to_string(),
                before_ai
                    .mafuba_seal
                    .map_or(-1, |seal| seal.caster_id.0)
                    .to_string(),
                after_ai
                    .mafuba_seal
                    .map_or(-1, |seal| seal.caster_id.0)
                    .to_string(),
                enemies(&before_ai),
                enemies(after_ai),
            ];
            values.extend(reflection_actor_fields(&before_owner));
            values.extend(reflection_actor_fields(after_owner));
            values.extend(reflection_actor_fields(&before_peer));
            values.extend(reflection_actor_fields(after_peer));
            values.push(events);
            assert_eq!(values.len(), header.len());
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            writeln!(&mut observations, "case {identity} {phase} replay {replay_ms}\noriginal distinct clocks tick={} attack={}\nactual complete callback: {updates:#?}\nbefore mob/AI: {before_mob:#?} {before_ai:#?}\nafter mob/AI: {after_mob:#?} {after_ai:#?}\nbefore owner: {before_owner:#?}\nafter owner: {after_owner:#?}\nbefore peer: {before_peer:#?}\nafter peer: {after_peer:#?}", input(row, "after_mafuba_last_tick_ms"), input(row, "after_last_attack_ms")).unwrap();
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_ATTACK_REFLECTION_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::create_dir_all(directory).unwrap();
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("full-native-observations.txt"), observations).unwrap();
        fs::write(directory.join("native-errors.txt"), errors.join("\n")).unwrap();
    }
    assert!(
        errors.is_empty(),
        "{} full native callbacks differ; first: {:?}",
        errors.len(),
        errors.first()
    );
}
