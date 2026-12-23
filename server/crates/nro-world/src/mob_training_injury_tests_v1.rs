use super::*;
use std::{fmt::Write as _, fs};

const STATE_NAMES: &str = "index\ttemplate\tmob_type\thp\tmax_hp\talive\tlevel\telite\tdamage_percent\tpotential_percent\tpotential\tx\ty\trespawn_ms\tenemies\tlast_attack_ms\tsolar_until\tsolar_caster\tteleport_until\tteleport_caster\tsleep_until\tsleep_caster\trope_until\trope_caster\tchocolate_until\tmafuba_until\tmafuba_tick\tmafuba_damage\tmafuba_caster\tmafuba_skill\tmafuba_type\tdead_mobs_count";

fn optional_clock(value: Option<u64>) -> String {
    value.map_or_else(|| "-1".to_owned(), |clock| clock.to_string())
}

fn optional_player(value: Option<PlayerId>) -> String {
    value.map_or_else(|| "-1".to_owned(), |identity| identity.0.to_string())
}

fn state(mob: &MobState, ai: &crate::model::MobAiState, dead_count: usize) -> String {
    let mut enemies = ai
        .temporary_enemies
        .iter()
        .map(|identity| identity.0)
        .collect::<Vec<_>>();
    enemies.sort_unstable();
    let values = [
        mob.index.to_string(),
        mob.template_id.0.to_string(),
        mob.mob_type.to_string(),
        mob.hp.to_string(),
        mob.max_hp.to_string(),
        mob.alive.to_string(),
        mob.level.to_string(),
        mob.elite_level.to_string(),
        mob.damage_percent.to_string(),
        mob.potential_percent.to_string(),
        mob.max_potential.to_string(),
        mob.position.x.to_string(),
        mob.position.y.to_string(),
        optional_clock(mob.respawn_at_ms),
        enemies
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(","),
        optional_clock(ai.last_attack_at_ms),
        optional_clock(ai.blinded_until_ms),
        optional_player(ai.blind_caster_id),
        optional_clock(ai.teleport_blinded_until_ms),
        optional_player(ai.teleport_blind_caster_id),
        optional_clock(ai.sleep_until_ms),
        optional_player(ai.sleep_caster_id),
        optional_clock(ai.held_until_ms),
        optional_player(ai.held_by),
        optional_clock(ai.chocolate_until_ms),
        optional_clock(ai.mafuba_seal.map(|seal| seal.until_ms)),
        optional_clock(ai.mafuba_seal.map(|seal| seal.next_tick_ms)),
        ai.mafuba_seal
            .map_or_else(|| "-1".to_owned(), |seal| seal.damage.to_string()),
        optional_player(ai.mafuba_seal.map(|seal| seal.caster_id)),
        ai.mafuba_seal
            .map_or_else(|| "-1".to_owned(), |seal| seal.skill_id.to_string()),
        ai.mafuba_seal
            .map_or_else(|| "-1".to_owned(), |seal| seal.type_item.to_string()),
        dead_count.to_string(),
    ];
    values.join("\t")
}

#[test]
fn training_mob_injury_cap_matches_actual_original_direct_and_area() {
    let source = include_str!("../testdata/mob_training_injury_java.tsv");
    let names = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .collect::<Vec<_>>();
    let columns = names
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(names.len(), 77);
    let mut capture =
        String::from("case\troute\treplay_ms\trandom_before\trandom_after\tresults\t");
    capture.push_str(
        &STATE_NAMES
            .split('\t')
            .map(|name| format!("before_{name}"))
            .collect::<Vec<_>>()
            .join("\t"),
    );
    capture.push('\t');
    capture.push_str(
        &STATE_NAMES
            .split('\t')
            .map(|name| format!("after_{name}"))
            .collect::<Vec<_>>()
            .join("\t"),
    );
    capture.push('\n');
    let mut errors = Vec::new();
    let mut cases = 0;
    for row in source.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 77);
        let value = |name: &str| fields[columns[name]];
        let integer = |name: &str| value(name).parse::<i64>().unwrap();
        let clock = |name: &str| value(name).parse::<u64>().unwrap();
        let hp = integer("before_hp");
        let template_id = MobTemplateId(integer("template").try_into().unwrap());
        let expected_hp = integer("after_hp");
        let died = hp > 0 && expected_hp == 0;
        let now_ms = if died {
            clock("after_last_death_ms")
        } else {
            clock("entered_ms")
        };
        for route in ["direct", "area"] {
            let mut world = World::with_random_seed(integer("seed"));
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mob = MobState {
                index: 0,
                template_id,
                mob_type: 1,
                hp,
                max_hp: integer("before_max_hp"),
                alive: hp > 0,
                level: 0,
                elite_level: 0,
                damage_percent: 0,
                potential_percent: 0,
                max_potential: 42,
                position: Position::default(),
                respawn_at_ms: (hp == 0).then(|| clock("before_last_death_ms") + 5000),
            };
            let mut zone = Zone::with_content(MapId(0), ZoneId(0), 10, vec![mob]);
            let ai = zone.mob_ai.get_mut(&0).unwrap();
            ai.temporary_enemies.extend([PlayerId(101), PlayerId(102)]);
            ai.last_attack_at_ms =
                (clock("before_last_attack_ms") != 0).then(|| clock("before_last_attack_ms"));
            let deadline = |effect: &str| {
                (value(&format!("before_{effect}")) == "true").then(|| {
                    clock(&format!("before_{effect}_started_ms"))
                        + clock(&format!("before_{effect}_duration_ms"))
                })
            };
            ai.blinded_until_ms = deadline("solar");
            ai.blind_caster_id = ai.blinded_until_ms.map(|_| PlayerId(101));
            ai.sleep_until_ms = deadline("sleep");
            ai.sleep_caster_id = ai.sleep_until_ms.map(|_| PlayerId(101));
            ai.teleport_blinded_until_ms = deadline("teleport");
            ai.teleport_blind_caster_id = ai.teleport_blinded_until_ms.map(|_| PlayerId(101));
            ai.held_until_ms = deadline("rope");
            ai.held_by = ai.held_until_ms.map(|_| PlayerId(101));
            ai.chocolate_until_ms = deadline("chocolate");
            ai.mafuba_seal = deadline("mafuba").map(|until_ms| MafubaSeal {
                until_ms,
                next_tick_ms: clock("before_mafuba_started_ms") + 500,
                damage: 3,
                caster_id: PlayerId(101),
                skill_id: 24,
                type_item: 0,
            });
            let before_ai = ai.clone();
            let dead_before = zone.dead_mobs_count;
            let before = state(&mob, &before_ai, dead_before);
            world.add_zone(zone).unwrap();
            let random_before = format!("{:?}", world.random);
            let zone = world.zones.get_mut(&key).unwrap();
            let damage = integer("damage");
            let allow_one_shot = value("allow_one_shot") == "true";
            let results;
            let expected_results;
            if route == "direct" {
                let actual = zone
                    .damage_mob_with_options(0, damage, now_ms, PlayerId(0), allow_one_shot)
                    .unwrap();
                let expected = (
                    hp - expected_hp,
                    expected_hp,
                    expected_hp == 0,
                    template_id,
                    Position::default(),
                );
                results = format!("{actual:?}");
                expected_results = format!("{expected:?}");
            } else {
                let actual = zone.damage_mobs_in_area(
                    Position { x: -50, y: 0 },
                    1,
                    100,
                    damage,
                    now_ms,
                    PlayerId(0),
                    allow_one_shot,
                );
                let expected = if hp == 0 {
                    Vec::new()
                } else {
                    vec![crate::zone::DamagedMobAreaResult {
                        index: 0,
                        template_id,
                        position: Position::default(),
                        level: 0,
                        max_hp: mob.max_hp,
                        max_potential: 42,
                        applied_damage: hp - expected_hp,
                        hp_remaining: expected_hp,
                        died,
                    }]
                };
                results = format!("{actual:?}");
                expected_results = format!("{expected:?}");
            }
            let mut expected_mob = mob;
            let mut expected_ai = before_ai;
            expected_mob.hp = expected_hp;
            expected_mob.alive = expected_hp > 0;
            if died {
                expected_mob.respawn_at_ms = Some(now_ms + 5000);
                expected_ai.temporary_enemies.clear();
            }
            let expected = state(&expected_mob, &expected_ai, dead_before + usize::from(died));
            let after = state(&zone.mobs[0], &zone.mob_ai[&0], zone.dead_mobs_count);
            if after != expected || results != expected_results {
                errors.push(format!("case {} route={route}: expected_state={expected:?} actual_state={after:?} expected_results={expected_results} actual_results={results}", value("case")));
            }
            writeln!(
                &mut capture,
                "{}\t{route}\t{now_ms}\t{random_before}\t{:?}\t{results}\t{before}\t{after}",
                value("case"),
                world.random
            )
            .unwrap();
        }
        cases += 1;
    }
    assert_eq!(cases, 1728);
    if let Ok(directory) = std::env::var("NRO_MOB_TRAINING_INJURY_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-training-injury.tsv"), capture).unwrap();
        fs::write(
            directory.join("native-training-errors.log"),
            errors.join("\n") + "\n",
        )
        .unwrap();
    }
    println!(
        "MOB_TRAINING_INJURY_NATIVE_CAPTURE original_cases={cases} native_paths={} state_errors={}",
        cases * 2,
        errors.len()
    );
    assert!(
        errors.is_empty(),
        "{} original-backed injury-state mismatches",
        errors.len()
    );
}
