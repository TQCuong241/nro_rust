use super::*;
use nro_domain::{ManaUseType, SkillSpec};
use std::{fmt::Write as _, fs};

fn finish_effect_fields(state: &model::MobAiState) -> ([String; 6], [String; 6]) {
    let deadlines = [
        state.blinded_until_ms,
        state.sleep_until_ms,
        state.teleport_blinded_until_ms,
        state.held_until_ms,
        state.chocolate_until_ms,
        state.mafuba_seal.map(|seal| seal.until_ms),
    ];
    (
        deadlines.map(|deadline| deadline.is_some().to_string()),
        deadlines
            .map(|deadline| deadline.map_or_else(|| "-1".to_owned(), |value| value.to_string())),
    )
}

fn finish_events(updates: &[WorldUpdate]) -> String {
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
                WorldEvent::MobInjured {
                    zone,
                    mob_index,
                    damage,
                    hp_remaining,
                } => format!(
                    "mob-injury,{},{},{mob_index},{damage},{hp_remaining}",
                    zone.map_id.0, zone.zone_id.0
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

fn finish_original_events(stream: &str) -> String {
    if stream.is_empty() {
        return String::new();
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
                "-112" => {
                    assert_eq!(bytes[1], 0);
                    let icon = match bytes[0] {
                        0 => {
                            assert_eq!(bytes.len(), 2);
                            -1
                        }
                        1 => {
                            assert_eq!(bytes.len(), 4);
                            i32::from(i16::from_be_bytes(bytes[2..4].try_into().unwrap()))
                        }
                        other => panic!("Unexpected original body operation {other}"),
                    };
                    format!("mob-body,0,0,0,{icon}")
                }
                "-9" => {
                    assert_eq!(bytes.len(), 14);
                    assert_eq!(bytes[0], 0);
                    assert_eq!(bytes[9], 0);
                    assert_eq!(&bytes[10..], &[255; 4]);
                    let hp = i32::from_be_bytes(bytes[1..5].try_into().unwrap());
                    let damage = i32::from_be_bytes(bytes[5..9].try_into().unwrap());
                    format!("mob-injury,0,0,0,{damage},{hp}")
                }
                other => panic!("Unexpected complete original finish callback packet {other}"),
            };
            format!("{event}@101,102")
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn full_native_mafuba_finish_callbacks_match_original_states_and_whole_streams() {
    let source = include_str!("../testdata/mob_mafuba_finish_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 85);
    let rows = source
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 432);
    assert!(rows.iter().all(|row| row.len() == columns.len()));
    let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
    let integer = |row: &[&'static str], name: &str| input(row, name).parse::<i64>().unwrap();
    let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
    let effects = ["solar", "sleep", "teleport", "rope", "chocolate", "mafuba"];
    let mut header = [
        "case",
        "phase",
        "replay_ms",
        "entered_ms",
        "completed_ms",
        "random_before",
        "random_after",
        "hp_before",
        "hp_after",
        "max_hp",
        "alive_before",
        "alive_after",
        "owner_mp_before",
        "owner_mp_after",
        "tick_before",
        "tick_after",
        "caster_type_before",
        "caster_type_after",
        "caster_hp_max",
        "skill_id",
        "point",
        "pending_before",
        "pending_after",
        "seal_type_before",
        "seal_type_after",
        "seal_caster_before",
        "seal_caster_after",
        "elite_before",
        "elite_after",
        "potential_before",
        "potential_after",
        "attack_before",
        "attack_after",
        "recovery_before",
        "recovery_after",
        "enemies_before",
        "enemies_after",
    ]
    .map(str::to_owned)
    .to_vec();
    for prefix in [
        "active_before",
        "active_after",
        "deadline_before",
        "deadline_after",
    ] {
        header.extend(effects.map(|effect| format!("{prefix}_{effect}")));
    }
    header.push("events".to_owned());
    assert_eq!(header.len(), 62);
    let mut capture = header.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut worlds = Vec::new();
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for identity in 0..144 {
        let prepare = &rows[identity * 2];
        let finish = &rows[identity * 2 + 1];
        assert_eq!(input(prepare, "case"), identity.to_string());
        assert_eq!(input(prepare, "phase"), "prepare");
        assert_eq!(input(finish, "phase"), "finish");
        let mut world = World::with_random_seed(integer(finish, "seed"));
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![MobState {
                    index: 0,
                    template_id: MobTemplateId(integer(finish, "template") as i16),
                    mob_type: 0,
                    hp: integer(finish, "before_hp"),
                    max_hp: integer(finish, "before_max_hp"),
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
        for (player_id, map_id) in [(101, 0), (102, 0), (103, 1)] {
            let mut player = WorldPlayer::new(
                PlayerId(player_id),
                Position::default(),
                CombatStats {
                    hp: integer(finish, "caster_hp_max"),
                    max_hp: integer(finish, "caster_hp_max"),
                    mp: integer(finish, "caster_mp"),
                    max_mp: integer(finish, "caster_mp"),
                    attack: 0,
                    defense: 0,
                    critical_percent: 0,
                },
            );
            if player_id == 101 {
                player.learn_skill(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(26),
                        skill_id: integer(finish, "skill_id") as i16,
                        point: integer(finish, "point") as u8,
                        skill_type: 1,
                        damage_percent: 0,
                        mana_use: 0,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 0,
                    },
                    None,
                ));
                player.selected_skill = Some(SkillTemplateId(26));
                player.mafuba_type_item = integer(finish, "caster_bottle_type") as u8;
                player.pending_mafuba = Some(model::PendingMafuba {
                    finish_at_ms: clock(finish, "after_mafuba_started_ms"),
                    direction: 1,
                    targets: vec![WorldSkillTarget::Mob(0)],
                    damage: 0,
                    skill_id: integer(finish, "skill_id") as i16,
                    type_item: integer(finish, "bottle_type") as u8,
                });
            }
            let joined = world
                .execute(WorldCommand::Join {
                    player,
                    map_id: MapId(map_id),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
            writeln!(
                &mut observations,
                "case {identity} complete join: {joined:#?}"
            )
            .unwrap();
        }
        world.zones.get_mut(&key).unwrap().mob_ai.insert(
            0,
            model::MobAiState {
                blinded_until_ms: Some(
                    clock(finish, "before_solar_started_ms")
                        + clock(finish, "before_solar_duration_ms"),
                ),
                mafuba_last_tick_ms: clock(finish, "before_mafuba_last_tick_ms"),
                recovery_at_ms: clock(finish, "before_recovery_ms"),
                ..model::MobAiState::default()
            },
        );
        worlds.push(world);
    }
    let mut observed = 0;
    for phase in ["finish", "delayed"] {
        for (identity, world) in worlds.iter_mut().enumerate() {
            let row = &rows[if phase == "finish" {
                identity * 2 + 1
            } else {
                288 + identity
            }];
            assert_eq!(input(row, "case"), identity.to_string());
            assert_eq!(input(row, "phase"), phase);
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let random_before = format!("{:?}", world.random);
            let replay_ms = clock(
                row,
                if phase == "finish" {
                    "after_mafuba_started_ms"
                } else {
                    "after_mafuba_last_tick_ms"
                },
            );
            world.now_ms = replay_ms;
            let updates = world.advance_time(Duration::ZERO);
            let after_mob = world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let random_after = format!("{:?}", world.random);
            let (before_flags, before_deadlines) = finish_effect_fields(&before_ai);
            let (after_flags, after_deadlines) = finish_effect_fields(after_ai);
            let actual_events = finish_events(&updates);
            let expected_events = finish_original_events(input(row, "owner_packets"));
            let expected_flags = |prefix: &str| {
                effects.map(|name| input(row, &format!("{prefix}_{name}")).to_owned())
            };
            let expected_deadlines = |prefix: &str| {
                effects.map(|name| {
                    if input(row, &format!("{prefix}_{name}")) == "true" {
                        (clock(row, &format!("{prefix}_{name}_started_ms"))
                            + clock(row, &format!("{prefix}_{name}_duration_ms")))
                        .to_string()
                    } else {
                        "-1".to_owned()
                    }
                })
            };
            let enemies = |state: &model::MobAiState| {
                let mut values = state
                    .temporary_enemies
                    .iter()
                    .map(|id| id.0)
                    .collect::<Vec<_>>();
                values.sort_unstable();
                values
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            writeln!(&mut observations, "case {identity} phase {phase} replay_ms {replay_ms} original entry {} completion {} before mob: {before_mob:#?}\nbefore AI: {before_ai:#?}\nbefore owner: {before_owner:#?}\nafter mob: {after_mob:#?}\nafter AI: {after_ai:#?}\nafter owner: {after_owner:#?}\ncomplete full callback: {updates:#?}", input(row, "entered_ms"), input(row, "completed_ms")).unwrap();
            let mut values = vec![
                identity.to_string(),
                phase.to_owned(),
                replay_ms.to_string(),
                input(row, "entered_ms").to_owned(),
                input(row, "completed_ms").to_owned(),
                random_before.clone(),
                random_after.clone(),
                before_mob.hp.to_string(),
                after_mob.hp.to_string(),
                after_mob.max_hp.to_string(),
                before_mob.alive.to_string(),
                after_mob.alive.to_string(),
                before_owner.combat.mp.to_string(),
                after_owner.combat.mp.to_string(),
                before_ai.mafuba_last_tick_ms.to_string(),
                after_ai.mafuba_last_tick_ms.to_string(),
                before_owner.mafuba_type_item.to_string(),
                after_owner.mafuba_type_item.to_string(),
                before_owner.combat.max_hp.to_string(),
                before_owner.skills[&SkillTemplateId(26)]
                    .spec
                    .skill_id
                    .to_string(),
                before_owner.skills[&SkillTemplateId(26)]
                    .spec
                    .point
                    .to_string(),
                before_owner.pending_mafuba.is_some().to_string(),
                after_owner.pending_mafuba.is_some().to_string(),
                before_ai
                    .mafuba_seal
                    .map_or(-1, |seal| i32::from(seal.type_item))
                    .to_string(),
                after_ai
                    .mafuba_seal
                    .map_or(-1, |seal| i32::from(seal.type_item))
                    .to_string(),
                before_ai
                    .mafuba_seal
                    .map_or(-1, |seal| seal.caster_id.0)
                    .to_string(),
                after_ai
                    .mafuba_seal
                    .map_or(-1, |seal| seal.caster_id.0)
                    .to_string(),
                before_mob.elite_level.to_string(),
                after_mob.elite_level.to_string(),
                before_mob.max_potential.to_string(),
                after_mob.max_potential.to_string(),
                before_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                after_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                before_ai.recovery_at_ms.to_string(),
                after_ai.recovery_at_ms.to_string(),
                enemies(&before_ai),
                enemies(after_ai),
            ];
            values.extend(before_flags.iter().cloned());
            values.extend(after_flags.iter().cloned());
            values.extend(before_deadlines.iter().cloned());
            values.extend(after_deadlines.iter().cloned());
            values.push(actual_events.clone());
            assert_eq!(values.len(), header.len());
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            if actual_events != expected_events
                || before_flags != expected_flags("before")
                || after_flags != expected_flags("after")
                || before_deadlines != expected_deadlines("before")
                || after_deadlines != expected_deadlines("after")
                || before_mob.hp != integer(row, "before_hp")
                || after_mob.hp != integer(row, "after_hp")
                || before_ai.mafuba_last_tick_ms != clock(row, "before_mafuba_last_tick_ms")
                || after_ai.mafuba_last_tick_ms != clock(row, "after_mafuba_last_tick_ms")
                || before_owner.pending_mafuba.is_some().to_string() != input(row, "pending_before")
                || after_owner.pending_mafuba.is_some().to_string() != input(row, "pending_after")
                || random_before != random_after
                || before_owner.combat.mp != after_owner.combat.mp
            {
                errors.push(format!("case {identity} phase {phase} actual represented state/whole callback differs: before flags {before_flags:?}; after flags {after_flags:?}; before deadlines {before_deadlines:?}; after deadlines {after_deadlines:?}; HP {}->{}; actual {actual_events}; original {expected_events}", before_mob.hp, after_mob.hp));
            }
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_MAFUBA_FINISH_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("native-full-observation.log"), observations).unwrap();
        fs::write(
            directory.join("native-state-and-typed-errors.log"),
            errors.join("\n"),
        )
        .unwrap();
    }
    assert_eq!(observed, 288);
    assert!(
        errors.is_empty(),
        "{} of {observed} original finish callbacks differ:\n{}",
        errors.len(),
        errors.join("\n")
    );
}
