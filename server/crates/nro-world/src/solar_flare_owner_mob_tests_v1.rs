fn mob_solar_original_trace(stream: &str, point: u8) -> String {
    stream.split(',').map(|packet| {
        let command = packet.split_once(':').unwrap().0.parse::<i8>().unwrap();
        let payload = solar_mixed_original_payload(packet, command);
        let event = match command {
            -45 => {
                assert_eq!(payload[0], 0);
                let caster = i32::from_be_bytes(payload[1..5].try_into().unwrap());
                let skill = i16::from_be_bytes(payload[5..7].try_into().unwrap());
                let count = usize::from(payload[7]);
                assert_eq!(payload.len(), 9 + count * 2);
                assert_eq!(payload[8 + count * 2], 0);
                let mobs = payload[8..8 + count * 2].chunks_exact(2).map(|target| {
                    assert_eq!(target[1], point + 2);
                    target[0].to_string()
                }).collect::<Vec<_>>().join(",");
                let duration = (u64::from(point) + 2) * 1000;
                format!("solar:{caster}:{skill}:{duration}::{mobs}")
            }
            -30 => {
                assert_eq!(payload.len(), 25);
                assert_eq!(payload[0], 4);
                let hp = i32::from_be_bytes(payload[13..17].try_into().unwrap());
                let mp = i32::from_be_bytes(payload[17..21].try_into().unwrap());
                format!("points:101:{hp}:{mp}")
            }
            _ => panic!("Unrecognized complete original Mob Solar packet: {packet}"),
        };
        let recipients = if command == -30 { "101" } else { "101,102" };
        format!("{recipients}>0,0>{event}")
    }).collect::<Vec<_>>().join("|")
}

#[test]
fn solar_flare_owner_alive_and_dead_mobs_match_actual_original() {
    use std::{fmt::Write as _, fs};
    let original = include_str!("../testdata/owner_solar_flare_mob_java_points.tsv");
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
    let outside_key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(1) };
    let mut capture = String::from("case\tscenario\tpoint\tseed\tmob_alive\tmob_x\tmob_y\tmob_hp\tmob_max_hp\tmob_count\tbefore_random\tafter_random\tmob_blinded\tmob_blind_until_ms\tmob_blind_caster_id\thp\tmp\tstamina\tevent_count\tevent_trace\n");
    let mut complete_debug = String::new();
    let mut errors = Vec::new();
    let mut cases = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 25);
        let point = fields[2].parse::<u8>().unwrap();
        let seed = fields[3].parse::<i64>().unwrap();
        let alive = fields[4].parse::<bool>().unwrap();
        let position = Position { x: fields[7].parse().unwrap(), y: fields[8].parse().unwrap() };
        let mob_position = Position { x: fields[5].parse().unwrap(), y: fields[6].parse().unwrap() };
        let mut world = World::with_random_seed(seed);
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world.add_zone(Zone::new(outside_key.map_id, outside_key.zone_id)).unwrap();
        for identity in [102, 101, 103] {
            let mut participant = player(identity);
            participant.position = position;
            participant.combat.hp = 300;
            participant.combat.max_hp = 1003;
            participant.combat.mp = 1207;
            participant.combat.max_mp = 1207;
            participant.activation_sets.solar_flare_immune = identity == 102;
            participant.stamina = 998;
            if identity == 101 {
                participant.targeting.pk_type = PK_ALL;
                let (template, level) = catalog.skill_level(0, SkillTemplateId(6), point).unwrap();
                participant.learn_skill(ActiveSkill::new(SkillSpec {
                    template_id: template.id, skill_id: level.skill_id, point,
                    skill_type: template.skill_type, damage_percent: level.damage,
                    mana_use: level.mana_use, mana_use_type: ManaUseType::try_from(template.mana_use_type).unwrap(),
                    cooldown_ms: level.cooldown_ms,
                }, None));
            }
            let destination = if identity == 103 { outside_key } else { key };
            world.execute(WorldCommand::Join { player: participant, map_id: destination.map_id, preferred_zone: Some(destination.zone_id) }).unwrap();
        }
        let mob_hp = if alive { 300 } else { 0 };
        world.zones.get_mut(&key).unwrap().mobs.push(crate::model::MobState {
            index: 7, template_id: MobTemplateId(0), mob_type: 1, hp: mob_hp, max_hp: 300,
            alive, level: 0, elite_level: 0, damage_percent: 0, potential_percent: 0,
            max_potential: 0, position: mob_position, respawn_at_ms: None,
        });
        let before = format!("{:?}", world.random);
        let response = world.execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(101), template_id: SkillTemplateId(6), status: 0, target_id: None, aim: None,
            combat_state: PlayerCombatStateUpdate { effects: PlayerCombatEffects::default(), stamina: 998,
                technique: TechniqueBonuses::default(), core: TechniqueCore::None, activation_sets: ActivationSetBonuses::default() },
        }).unwrap();
        let after = format!("{:?}", world.random);
        let trace = response.updates.iter().map(own_pet_native_trace).collect::<Vec<_>>().join("|");
        let expected_trace = mob_solar_original_trace(fields[22], point);
        if trace != expected_trace || response.location != Some(key) || !response.map_items.is_empty() {
            errors.push(format!("case {} complete typed event targets/order/routing differ", fields[0]));
        }
        if before != format!("JavaRandom {{ state: {}, draws: 0 }}", fields[10]) || after != format!("JavaRandom {{ state: {}, draws: 0 }}", fields[11]) {
            errors.push(format!("case {} actual RNG state/zero consumption differs", fields[0]));
        }
        let zone = &world.zones[&key];
        let deadline = zone.mob_ai.get(&7).and_then(|state| state.blinded_until_ms);
        let blind_caster = zone.mob_ai.get(&7).and_then(|state| state.blind_caster_id);
        let blinded = deadline.is_some_and(|until| until > 0);
        let expected_deadline = if fields[9] == "true" { Some((u64::from(point) + 2) * 1000) } else { None };
        let expected_caster = expected_deadline.map(|_| PlayerId(101));
        if blinded.to_string() != fields[12] || deadline != expected_deadline || blind_caster != expected_caster {
            errors.push(format!("case {} immediate Mob control/deadline differs", fields[0]));
        }
        let caster = &zone.players[&PlayerId(101)];
        if caster.combat.hp.to_string() != fields[15] || caster.combat.mp.to_string() != fields[16] || caster.stamina.to_string() != fields[17] {
            errors.push(format!("case {} actual caster resources differ", fields[0]));
        }
        assert_eq!(zone.mobs.len(), 1);
        assert_eq!(zone.mobs[0].alive, alive);
        assert_eq!(zone.mobs[0].hp, mob_hp);
        assert_eq!(zone.mobs[0].max_hp, 300);
        assert_eq!(zone.mobs[0].position, mob_position);
        assert!(zone.players[&PlayerId(101)].blinded_until_ms.is_none());
        assert!(zone.players[&PlayerId(102)].blinded_until_ms.is_none());
        assert!(world.zones[&outside_key].players[&PlayerId(103)].blinded_until_ms.is_none());
        let actual_deadline = deadline.map_or_else(|| "none".to_owned(), |value| value.to_string());
        let actual_caster = blind_caster.map_or_else(|| "none".to_owned(), |identity| identity.0.to_string());
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{alive}\t{}\t{}\t{}\t{}\t{}\t{before}\t{after}\t{blinded}\t{actual_deadline}\t{actual_caster}\t{}\t{}\t{}\t{}\t{trace}", fields[0], fields[1], fields[2], fields[3], mob_position.x, mob_position.y, zone.mobs[0].hp, zone.mobs[0].max_hp, zone.mobs.len(), caster.combat.hp, caster.combat.mp, caster.stamina, response.updates.len()).unwrap();
        writeln!(&mut complete_debug, "case={}\n{response:#?}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(directory) = std::env::var("NRO_OWNER_SOLAR_MOB_CAPTURE_DIR") {
        fs::write(std::path::Path::new(&directory).join("native-points.tsv"), capture).unwrap();
        fs::write(std::path::Path::new(&directory).join("native-events-debug.log"), complete_debug).unwrap();
    }
    println!("SOLAR_MOB_ORIGINAL_REFERENCE cases={cases} errors={}", errors.len());
    assert_eq!(cases, 48);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
