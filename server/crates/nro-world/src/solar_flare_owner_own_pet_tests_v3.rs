fn own_pet_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    result
}

fn own_pet_original_trace(stream: &str, point: u8) -> String {
    stream.split(',').map(|packet| {
        let command = packet.split_once(':').unwrap().0.parse::<i8>().unwrap();
        let payload = solar_mixed_original_payload(packet, command);
        let duration = (u64::from(point) + 2) * 1000;
        let event = match command {
            44 => {
                let actor = i32::from_be_bytes(payload[..4].try_into().unwrap());
                let length = u16::from_be_bytes(payload[4..6].try_into().unwrap());
                assert_eq!(payload.len(), usize::from(length) + 6);
                format!("chat:{actor}:{}", own_pet_hex(&payload[6..]))
            }
            -124 => {
                assert_eq!(&payload[..3], &[1, 0, 40]);
                assert_eq!(payload.len(), 11);
                let caster = i32::from_be_bytes(payload[3..7].try_into().unwrap());
                let target = i32::from_be_bytes(payload[7..11].try_into().unwrap());
                format!("effect:{caster}:{target}:40:{duration}")
            }
            -45 => {
                assert_eq!(payload[0], 0);
                assert_eq!(payload[7], 0);
                let caster = i32::from_be_bytes(payload[1..5].try_into().unwrap());
                let skill = i16::from_be_bytes(payload[5..7].try_into().unwrap());
                let count = usize::from(payload[8]);
                assert_eq!(payload.len(), 9 + count * 5);
                let targets = payload[9..].chunks_exact(5).map(|target| {
                    assert_eq!(target[4], point + 2);
                    i32::from_be_bytes(target[..4].try_into().unwrap()).to_string()
                }).collect::<Vec<_>>().join(",");
                format!("solar:{caster}:{skill}:{duration}:{targets}:")
            }
            -30 => {
                assert_eq!(payload[0], 4);
                assert_eq!(payload.len(), 25);
                let hp = i32::from_be_bytes(payload[13..17].try_into().unwrap());
                let mp = i32::from_be_bytes(payload[17..21].try_into().unwrap());
                format!("points:101:{hp}:{mp}")
            }
            _ => panic!("Unrecognized complete original own-pet packet: {packet}"),
        };
        let recipients = if command == -30 { "101" } else { "101,102" };
        format!("{recipients}>0,0>{event}")
    }).collect::<Vec<_>>().join("|")
}

fn own_pet_native_trace(update: &WorldUpdate) -> String {
    let recipients = update.recipients.iter().map(|identity| identity.0.to_string()).collect::<Vec<_>>().join(",");
    let (zone, event) = match &update.event {
        WorldEvent::ActorChat { actor_id, zone, text } => (*zone, format!("chat:{}:{}", actor_id.0, own_pet_hex(text.as_bytes()))),
        WorldEvent::EffectApplied { caster_id, player_id, zone, effect_id, duration_ms } =>
            (*zone, format!("effect:{}:{}:{effect_id}:{duration_ms}", caster_id.0, player_id.0)),
        WorldEvent::SolarFlare { caster_id, skill_id, duration_ms, zone, affected_players, affected_mobs } => {
            let players = affected_players.iter().map(|identity| identity.0.to_string()).collect::<Vec<_>>().join(",");
            let mobs = affected_mobs.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
            (*zone, format!("solar:{}:{skill_id}:{duration_ms}:{players}:{mobs}", caster_id.0))
        }
        WorldEvent::PlayerSkillPointsChanged { player_id, zone, hp, mp, .. } =>
            (*zone, format!("points:{}:{}:{}", player_id.0, hp.map_or_else(|| "none".to_owned(), |value| value.to_string()), mp.map_or_else(|| "none".to_owned(), |value| value.to_string()))),
        event => return format!("{recipients}>unrecognized>{event:?}"),
    };
    format!("{recipients}>{},{}>{event}", zone.map_id.0, zone.zone_id.0)
}

#[test]
fn solar_flare_owner_own_pet_matches_actual_original() {
    use std::{fmt::Write as _, fs};
    let original = include_str!("../testdata/owner_solar_flare_own_pet_java_points.tsv");
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
    let outside_key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(1) };
    let position = Position { x: 500, y: 300 };
    let mut capture = String::from("case\tscenario\tpoint\tseed\thumanoid_ids\tbefore_random\tafter_random\tpet_blinded\thp\tmp\tstamina\tevent_count\tevent_trace\n");
    let mut complete_debug = String::new();
    let mut errors = Vec::new();
    let mut cases = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 15);
        let point = fields[2].parse::<u8>().unwrap();
        let seed = fields[3].parse::<i64>().unwrap();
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
        let pet_position = if fields[1] == "own-pet-boundary" {
            Position { x: position.x + 120 + i16::from(point) * 30, y: position.y + 1 }
        } else { Position { x: position.x + 10, y: position.y } };
        let mut disciple = pet(101, PetStatus::Follow, pet_position);
        disciple.combat.hp = 300;
        disciple.combat.max_hp = 1003;
        disciple.combat.mp = 1207;
        disciple.combat.max_mp = 1207;
        disciple.activation_sets.solar_flare_immune = fields[1] == "own-pet-immune";
        world.execute(WorldCommand::RegisterPet { pet: disciple }).unwrap();
        let zone = &world.zones[&key];
        let traversal = zone.humanoid_order.iter().map(|target| match *target {
            HumanoidKey::Player(identity) => identity.0.to_string(),
            HumanoidKey::Pet(master) => zone.pets[&master].id.0.to_string(),
            HumanoidKey::Boss(identity) => identity.to_string(),
        }).collect::<Vec<_>>().join(",");
        assert_eq!(traversal, fields[4]);
        assert_eq!(zone.pets[&PlayerId(101)].id, PlayerId(-101));
        assert_eq!(zone.pets[&PlayerId(101)].status, PetStatus::Follow);
        let before = format!("{:?}", world.random);
        let response = world.execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(101), template_id: SkillTemplateId(6), status: 0, target_id: None, aim: None,
            combat_state: PlayerCombatStateUpdate { effects: PlayerCombatEffects::default(), stamina: 998,
                technique: TechniqueBonuses::default(), core: TechniqueCore::None, activation_sets: ActivationSetBonuses::default() },
        }).unwrap();
        let after = format!("{:?}", world.random);
        let trace = response.updates.iter().map(own_pet_native_trace).collect::<Vec<_>>().join("|");
        let expected_trace = own_pet_original_trace(fields[12], point);
        let expected_draws = usize::from(!fields[5].is_empty());
        if before != format!("JavaRandom {{ state: {}, draws: 0 }}", fields[6]) || after != format!("JavaRandom {{ state: {}, draws: {expected_draws} }}", fields[7]) {
            errors.push(format!("case {} actual RNG state/consumption differs", fields[0]));
        }
        if trace != expected_trace || response.location != Some(key) || !response.map_items.is_empty() {
            errors.push(format!("case {} complete typed event order/routing differs", fields[0]));
        }
        let zone = &world.zones[&key];
        let blinded = zone.pets[&PlayerId(101)].blinded_until_ms.is_some_and(|until| until > 0);
        let caster = &zone.players[&PlayerId(101)];
        if blinded.to_string() != fields[8] || caster.combat.hp.to_string() != fields[9] || caster.combat.mp.to_string() != fields[10] || caster.stamina.to_string() != fields[11] {
            errors.push(format!("case {} actual control/resources differ", fields[0]));
        }
        let expected_deadline = if expected_draws == 0 { None } else { Some((u64::from(point) + 2) * 1000) };
        if zone.pets[&PlayerId(101)].blinded_until_ms != expected_deadline || zone.players[&PlayerId(102)].blinded_until_ms.is_some() || world.zones[&outside_key].players[&PlayerId(103)].blinded_until_ms.is_some() {
            errors.push(format!("case {} exact target/deadline differs", fields[0]));
        }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{traversal}\t{before}\t{after}\t{blinded}\t{}\t{}\t{}\t{}\t{trace}", fields[0], fields[1], fields[2], fields[3], caster.combat.hp, caster.combat.mp, caster.stamina, response.updates.len()).unwrap();
        writeln!(&mut complete_debug, "case={}\n{response:#?}", fields[0]).unwrap();
        cases += 1;
    }
    if let Ok(directory) = std::env::var("NRO_OWNER_SOLAR_OWN_PET_CAPTURE_DIR") {
        fs::write(std::path::Path::new(&directory).join("native-points.tsv"), capture).unwrap();
        fs::write(std::path::Path::new(&directory).join("native-events-debug.log"), complete_debug).unwrap();
    }
    println!("SOLAR_OWN_PET_ORIGINAL_REFERENCE cases={cases} errors={}", errors.len());
    assert_eq!(cases, 24);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
