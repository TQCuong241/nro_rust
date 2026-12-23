use super::*;
use std::{fmt::Write as _, fs};

fn mob_fixture(index: i16, template: i16, hp: i64, elite: i8) -> MobState {
    MobState {
        index,
        template_id: MobTemplateId(template),
        mob_type: 0,
        hp,
        max_hp: hp,
        alive: true,
        level: 0,
        elite_level: elite,
        damage_percent: 0,
        potential_percent: 50,
        max_potential: 0,
        position: Position { x: 1500, y: 300 },
        respawn_at_ms: None,
    }
}

fn mob_state(zone: &Zone, index: i16) -> String {
    let Some(mob) = zone.mobs.iter().find(|mob| mob.index == index) else {
        return ["none"; 10].join(",");
    };
    let ai = &zone.mob_ai[&index];
    format!(
        "{},{},{},{},{},{},{},{},{},{}",
        mob.hp,
        mob.max_hp,
        mob.alive,
        mob.elite_level,
        mob.max_potential,
        ai.blinded_until_ms.is_some(),
        ai.sleep_until_ms.is_some(),
        ai.teleport_blinded_until_ms.is_some(),
        ai.last_attack_at_ms.unwrap_or(0),
        ai.temporary_enemies.len()
    )
}

fn native_events(updates: &[WorldUpdate]) -> String {
    updates
        .iter()
        .map(|update| {
            let recipients = update
                .recipients
                .iter()
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let event = match &update.event {
                WorldEvent::MobRespawned {
                    zone,
                    mob_index,
                    template_id,
                    elite_level,
                    hp,
                } => format!(
                    "respawn,{},{},{mob_index},{},{elite_level},{hp}",
                    zone.map_id.0, zone.zone_id.0, template_id.0
                ),
                WorldEvent::MobEffectRemoved {
                    zone,
                    mob_index,
                    effect_id,
                } => format!(
                    "remove,{},{},{mob_index},{effect_id}",
                    zone.map_id.0, zone.zone_id.0
                ),
                other => {
                    panic!("Unexpected complete native event {other:?}, recipients {recipients}")
                }
            };
            format!("{event}@{recipients}")
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn mob_respawn_boundary_replays_capture_actual_native_states_and_events() {
    let original = include_str!("../testdata/mob_respawn_boundary_java.tsv");
    let mut capture = String::from(
        "case\treplay_ms\ttarget_before\ttarget_after\tcompanion_before\tcompanion_after\trandom_before\trandom_after\tevents\n",
    );
    let mut cases = 0;
    let mut candidates = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 73);
        let number = |index: usize| fields[index].parse::<u64>().unwrap();
        let mut clocks = vec![number(13), number(14)];
        if fields[34] != fields[45] {
            clocks.push(number(45));
        }
        clocks.sort_unstable();
        clocks.dedup();
        for now_ms in clocks {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let seed = fields[2].parse().unwrap();
            let hp = fields[4].parse().unwrap();
            let mut mobs = vec![mob_fixture(
                0,
                fields[3].parse().unwrap(),
                hp,
                fields[5].parse().unwrap(),
            )];
            if fields[7] != "none" {
                mobs.push(mob_fixture(1, 0, 100, 1));
            }
            let mut world = World::with_random_seed(seed);
            world
                .add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, mobs))
                .unwrap();
            world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
            for (identity, x, y, zone_id) in [
                (101, fields[19], fields[20], 0),
                (102, fields[21], fields[22], 0),
                (103, fields[23], fields[24], 1),
            ] {
                let participant = WorldPlayer::new(
                    PlayerId(identity),
                    Position {
                        x: x.parse().unwrap(),
                        y: y.parse().unwrap(),
                    },
                    CombatStats {
                        hp: 300,
                        max_hp: 1003,
                        mp: 1207,
                        max_mp: 1207,
                        attack: 0,
                        defense: 0,
                        critical_percent: 0,
                    },
                );
                world
                    .execute(WorldCommand::Join {
                        player: participant,
                        map_id: MapId(0),
                        preferred_zone: Some(ZoneId(zone_id)),
                    })
                    .unwrap();
            }
            let zone = world.zones.get_mut(&key).unwrap();
            let deadline = number(11) + 9000;
            let ai = zone.mob_ai.get_mut(&0).unwrap();
            match fields[6] {
                "solar" => ai.blinded_until_ms = Some(deadline),
                "sleep" => ai.sleep_until_ms = Some(deadline),
                "teleport" => ai.teleport_blinded_until_ms = Some(deadline),
                "none" => {}
                other => panic!("Unknown original effect {other}"),
            }
            zone.damage_mob_with_options(0, hp, number(10), PlayerId(0), true)
                .unwrap();
            zone.mob_ai.get_mut(&0).unwrap().last_attack_at_ms =
                (number(34) != 0).then(|| number(34));
            if fields[7] == "dead-elite" {
                zone.damage_mob_with_options(1, 100, number(12), PlayerId(0), true)
                    .unwrap();
            }
            let before = mob_state(zone, 0);
            let companion_before = mob_state(zone, 1);
            world.random = JavaRandom::new(seed);
            let random_before = format!("{:?}", world.random);
            let updates = world.zones.get_mut(&key).unwrap().update(
                now_ms,
                true,
                &HashMap::new(),
                &mut world.random,
            );
            let zone = &world.zones[&key];
            writeln!(
                &mut capture,
                "{}\t{now_ms}\t{before}\t{}\t{companion_before}\t{}\t{random_before}\t{:?}\t{}",
                fields[0],
                mob_state(zone, 0),
                mob_state(zone, 1),
                world.random,
                native_events(&updates)
            )
            .unwrap();
            candidates += 1;
        }
        cases += 1;
    }
    assert_eq!(cases, 20736);
    if let Ok(directory) = std::env::var("NRO_MOB_RESPAWN_CAPTURE_DIR") {
        fs::write(
            std::path::Path::new(&directory).join("native-world.tsv"),
            capture,
        )
        .unwrap();
    }
    println!("MOB_RESPAWN_NATIVE_CAPTURE original_cases={cases} bounded_candidates={candidates}");
}
