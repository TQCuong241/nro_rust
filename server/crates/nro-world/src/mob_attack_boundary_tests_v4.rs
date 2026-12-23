use super::*;
use std::{fmt::Write as _, fs};

fn boundary_events(updates: &[WorldUpdate]) -> String {
    updates.iter().map(|update| {
        let event = match &update.event {
            WorldEvent::PlayerDamaged { zone, source_mob_index, target_id, damage, hp_remaining, critical, died,
                combat_version, session_id, attacker_id, skill_id, attacker_mp } =>
                format!("player-damage,{},{},{},{},{damage},{hp_remaining},{critical},{died},{combat_version},{session_id},{},{},{}",
                    zone.map_id.0, zone.zone_id.0, source_mob_index.map_or_else(|| "none".to_owned(), |value| value.to_string()), target_id.0,
                    attacker_id.map_or_else(|| "none".to_owned(), |value| value.0.to_string()),
                    skill_id.map_or_else(|| "none".to_owned(), |value| value.to_string()),
                    attacker_mp.map_or_else(|| "none".to_owned(), |value| value.to_string())),
            other => panic!("Uncaptured complete boundary update {other:?}"),
        };
        format!("{event}@{}", update.recipients.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join("|")
}

fn boundary_actor_fields(player: &WorldPlayer) -> Vec<String> {
    [
        player.id.0,
        i64::from(player.position.x),
        i64::from(player.position.y),
        player.combat.hp,
        player.combat.max_hp,
        player.combat.mp,
        player.combat.max_mp,
        player.combat.defense,
    ]
    .map(|value| value.to_string())
    .to_vec()
}

#[test]
fn mob_attack_cooldown_and_protected_clock_match_actual_original() {
    let source = include_str!("../testdata/mob_attack_boundary_java.tsv");
    let mut header = String::from(
        "case\trepeat\tseed\tgeometry\tnominal_elapsed\tentered_ms\tcompleted_ms\treplay_ms\tlast_attack_before\tlast_attack_after\tfixed_damage_input\tfixed_damage_actual\tdamage_percent\tmob_hp_before\tmob_hp_after\towner_hp_before\towner_hp_after\tpeer_hp_before\tpeer_hp_after\trandom_before\trandom_after\tdraws_before\tdraws_after\tevents\tupdates",
    );
    for prefix in ["owner_before", "owner_after", "peer_before", "peer_after"] {
        for field in ["id", "x", "y", "hp", "max_hp", "mp", "max_mp", "defense"] {
            write!(&mut header, "\t{prefix}_{field}").unwrap();
        }
    }
    let mut capture = header + "\n";
    let mut ingress_capture = String::from(
        "case\treplay_ms\tdeclared_humanoids\tdeclared_not_bosses\tactual_humanoid_order\tactual_recipients\tzone_before\tzone_after\n",
    );
    let inputs = include_str!("../testdata/mob_attack_boundary_inputs_java_v2.tsv");
    let columns = inputs
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 68);
    let input_rows = inputs
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(input_rows.len(), 72);
    let mut errors = Vec::new();
    let mut cases = 0;
    for row in source.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        let input_fields = &input_rows[cases];
        assert_eq!(input_fields.len(), 68);
        let input = |name: &str| input_fields[columns[name]];
        let number = |name: &str| input(name).parse::<i64>().unwrap();
        for (index, name) in ["case", "repeat", "seed", "geometry", "nominal_elapsed"]
            .iter()
            .enumerate()
        {
            assert_eq!(fields[index], input(name));
        }
        let before = fields[5].parse::<u64>().unwrap();
        let mut clocks = vec![
            fields[6].parse::<u64>().unwrap(),
            fields[7].parse().unwrap(),
        ];
        clocks.sort_unstable();
        clocks.dedup();
        for now_ms in clocks {
            let mut zone = Zone::with_content(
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
                    potential_percent: 0,
                    max_potential: 0,
                    position: Position {
                        x: if fields[3] == "far" { 1500 } else { 550 },
                        y: 300,
                    },
                    respawn_at_ms: None,
                }],
            );
            for identity in input("zone_humanoids").split(',') {
                let prefix = match identity {
                    "101" => "owner",
                    "102" => "peer",
                    other => panic!("Unexpected original admitted player {other}"),
                };
                let mut player = WorldPlayer::new(
                    PlayerId(number(&format!("{prefix}_id"))),
                    Position {
                        x: number(&format!("{prefix}_x")) as i16,
                        y: number(&format!("{prefix}_y")) as i16,
                    },
                    CombatStats {
                        hp: number(&format!("{prefix}_hp")),
                        max_hp: number(&format!("{prefix}_max_hp")),
                        mp: number(&format!("{prefix}_mp")),
                        max_mp: number(&format!("{prefix}_max_mp")),
                        attack: 0,
                        defense: number(&format!("{prefix}_defense")),
                        critical_percent: 0,
                    },
                );
                if fields[3] == "protected" {
                    player.refresh_satellite_effect(ItemTemplateId(344), now_ms);
                }
                zone.join(player).unwrap();
            }
            assert_eq!(zone.recipients(), vec![PlayerId(101), PlayerId(102)]);
            let ai = zone.mob_ai.get_mut(&0).unwrap();
            ai.last_attack_at_ms = Some(before);
            ai.fixed_attack_damage = 100;
            let fixed_damage_actual = ai.fixed_attack_damage;
            let before_owner = zone.players[&PlayerId(101)].clone();
            let before_peer = zone.players[&PlayerId(102)].clone();
            let mut random = JavaRandom::new(fields[2].parse().unwrap());
            let random_before = format!("{random:?}");
            let draws_before = random.draws;
            let zone_before = format!("{zone:?}");
            let updates = zone.update_mob_attacks_with_random(now_ms, &mut random);
            let random_after = format!("{random:?}");
            writeln!(
                &mut ingress_capture,
                "{}\t{now_ms}\t{}\t{}\t{:?}\t{:?}\t{zone_before}\t{zone:?}",
                fields[0],
                input("zone_humanoids"),
                input("zone_not_bosses"),
                zone.humanoid_order,
                zone.recipients()
            )
            .unwrap();
            let actual = zone.mob_ai[&0].last_attack_at_ms.unwrap();
            let due = now_ms - before > 2000;
            let expected = if due { now_ms } else { before };
            let original_stamped = fields[8].parse::<u64>().unwrap() != before;
            let comparable = due == original_stamped;
            let owner_hp = zone.players[&PlayerId(101)].combat.hp;
            let expected_draws = if due && fields[3] == "near" { 4 } else { 0 };
            let valid = actual == expected
                && updates.len() == usize::from(due && fields[3] == "near")
                && random_before == format!("JavaRandom {{ state: {}, draws: 0 }}", fields[11])
                && random.draws == expected_draws
                && fixed_damage_actual == 100
                && zone.mobs[0].hp == 100
                && zone.players[&PlayerId(102)].combat.hp == number("peer_hp")
                && (!comparable
                    || (owner_hp == fields[10].parse::<i64>().unwrap()
                        && random_after
                            == format!(
                                "JavaRandom {{ state: {}, draws: {expected_draws} }}",
                                fields[12]
                            )));
            if !valid {
                errors.push(format!("case {} replay_ms={now_ms} expected_clock={expected} actual_clock={actual} complete_updates={updates:?} random_before={random_before} random_after={random_after}", fields[0]));
            }
            let mut values = fields[..5]
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>();
            values.extend([
                fields[6].to_owned(),
                fields[7].to_owned(),
                now_ms.to_string(),
                before.to_string(),
                actual.to_string(),
                "100".to_owned(),
                fixed_damage_actual.to_string(),
                zone.mobs[0].damage_percent.to_string(),
                "100".to_owned(),
                zone.mobs[0].hp.to_string(),
                "300".to_owned(),
                owner_hp.to_string(),
                number("peer_hp").to_string(),
                zone.players[&PlayerId(102)].combat.hp.to_string(),
                random_before,
                random_after,
                draws_before.to_string(),
                random.draws.to_string(),
                boundary_events(&updates),
                format!("{updates:?}"),
            ]);
            values.extend(boundary_actor_fields(&before_owner));
            values.extend(boundary_actor_fields(&zone.players[&PlayerId(101)]));
            values.extend(boundary_actor_fields(&before_peer));
            values.extend(boundary_actor_fields(&zone.players[&PlayerId(102)]));
            assert_eq!(values.len(), 57);
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
        }
        cases += 1;
    }
    assert_eq!(cases, 72);
    if let Ok(directory) = std::env::var("NRO_MOB_ATTACK_CAPTURE_DIR") {
        fs::write(
            std::path::Path::new(&directory).join("native-attack-boundary.tsv"),
            capture,
        )
        .unwrap();
        fs::write(
            std::path::Path::new(&directory).join("native-attack-boundary-ingress.tsv"),
            ingress_capture,
        )
        .unwrap();
        fs::write(
            std::path::Path::new(&directory).join("native-attack-errors.log"),
            errors.join("\n"),
        )
        .unwrap();
    }
    assert_eq!(errors.len(), 0, "{}", errors.join("\n"));
}
