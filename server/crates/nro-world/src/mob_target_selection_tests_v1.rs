use super::*;
use std::{fmt::Write as _, fs};

fn selection_actor_input(player: &WorldPlayer) -> String {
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
    .join(",")
}

#[test]
fn original_mob_selector_preserves_arrival_order_and_integer_floor_geometry() {
    let source = include_str!("../testdata/mob_target_selection_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 199);
    let mut capture = String::from(
        "case\trepeat\tseed\torder\tmode\tgeometry\treplay_ms\tselected_id\tcooldown_ms\tfull_selected\tmob_input\towner_input\tpeer_input\towner_defend\tpeer_defend\tactual_humanoid_order\tcached_recipients\tzone_before\tzone_after\trandom_before\trandom_after\n",
    );
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut checked = 0;
    for line in source.lines().skip(1) {
        let row = line.split('\t').collect::<Vec<_>>();
        assert_eq!(row.len(), 199);
        let input = |name: &str| row[columns[name]];
        let number = |name: &str| input(name).parse::<i64>().unwrap();
        let now_ms = number("entered_ms") as u64;
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::with_random_seed(number("seed"));
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![MobState {
                    index: 0,
                    template_id: MobTemplateId(number("template") as i16),
                    mob_type: number("mob_type") as i8,
                    hp: number("before_hp"),
                    max_hp: number("before_max_hp"),
                    alive: true,
                    level: number("mob_level") as i8,
                    elite_level: 0,
                    damage_percent: number("damage_percent") as i16,
                    potential_percent: 0,
                    max_potential: number("before_potential"),
                    position: Position {
                        x: number("mob_x") as i16,
                        y: number("mob_y") as i16,
                    },
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        for identity in input("order").split(',') {
            let prefix = match identity {
                "101" => "owner_before",
                "102" => "peer_before",
                other => panic!("Unexpected actual original player {other}"),
            };
            let mut player = WorldPlayer::new(
                PlayerId(identity.parse().unwrap()),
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
            if input(&format!("{prefix}_defend")) == "true" {
                player.refresh_satellite_effect(ItemTemplateId(344), now_ms);
            }
            let joined = world
                .execute(WorldCommand::Join {
                    player,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
            writeln!(
                &mut observations,
                "case {} complete actual zone ingress {identity}: {joined:#?}",
                input("case")
            )
            .unwrap();
        }
        let ai = world
            .zones
            .get_mut(&key)
            .unwrap()
            .mob_ai
            .get_mut(&0)
            .unwrap();
        ai.fixed_attack_damage = number("fixed_damage");
        if input("mode") != "fallback" {
            ai.temporary_enemies.extend([PlayerId(101), PlayerId(102)]);
        }
        let random_before = format!("{:?}", world.random);
        let zone = &world.zones[&key];
        let mob = zone.mobs[0];
        let mob_input = [
            i64::from(mob.template_id.0),
            i64::from(mob.mob_type),
            i64::from(mob.level),
            mob.hp,
            mob.max_hp,
            i64::from(mob.damage_percent),
            zone.mob_ai[&0].fixed_attack_damage,
        ]
        .map(|value| value.to_string())
        .join(",");
        let zone_before = format!("{zone:?}");
        let selected = zone.select_mob_target(&mob, now_ms);
        let zone_after = format!("{zone:?}");
        let selected_id = selected.as_ref().map_or(-1, |target| target.player_id.0);
        let cooldown_ms = selected
            .as_ref()
            .map_or(-1, |target| target.cooldown_ms as i64);
        let random_after = format!("{:?}", world.random);
        let expected_id = number("selected_id");
        let expected_cooldown = if expected_id == -1 {
            -1
        } else {
            number("interval_after")
        };
        if selected_id != expected_id
            || cooldown_ms != expected_cooldown
            || zone_before != zone_after
            || random_before != random_after
        {
            errors.push(format!("case {} actual complete selector {selected:?} expected_id={expected_id} expected_cooldown={expected_cooldown} input_order={} mode={} geometry={}", input("case"), input("order"), input("mode"), input("geometry")));
        }
        let humanoid_order = zone
            .humanoid_order
            .iter()
            .filter_map(|member| match member {
                zone::HumanoidKey::Player(identity) => Some(identity.0.to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(",");
        let values = [
            input("case").to_owned(),
            input("repeat").to_owned(),
            input("seed").to_owned(),
            input("order").to_owned(),
            input("mode").to_owned(),
            input("geometry").to_owned(),
            now_ms.to_string(),
            selected_id.to_string(),
            cooldown_ms.to_string(),
            format!("{selected:?}"),
            mob_input,
            selection_actor_input(&zone.players[&PlayerId(101)]),
            selection_actor_input(&zone.players[&PlayerId(102)]),
            zone.players[&PlayerId(101)]
                .satellite_defend_active(now_ms)
                .to_string(),
            zone.players[&PlayerId(102)]
                .satellite_defend_active(now_ms)
                .to_string(),
            humanoid_order,
            format!("{:?}", zone.recipients()),
            zone_before,
            zone_after,
            random_before,
            random_after,
        ];
        assert_eq!(values.len(), 21);
        writeln!(&mut capture, "{}", values.join("\t")).unwrap();
        checked += 1;
    }
    if let Ok(directory) = std::env::var("NRO_MOB_TARGET_SELECTION_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-target-selection.tsv"), capture).unwrap();
        fs::write(
            directory.join("native-selector-errors.log"),
            errors.join("\n"),
        )
        .unwrap();
        fs::write(directory.join("native-complete-ingress.log"), observations).unwrap();
    }
    assert_eq!(checked, 432);
    assert_eq!(errors.len(), 0, "{}", errors.join("\n"));
}
