fn solar_mixed_original_payload(packet: &str, expected_command: i8) -> Vec<u8> {
    let (command, payload) = packet.split_once(':').unwrap();
    assert_eq!(command.parse::<i8>().unwrap(), expected_command);
    assert_eq!(payload.len() % 2, 0);
    (0..payload.len()).step_by(2).map(|index| u8::from_str_radix(&payload[index..index + 2], 16).unwrap()).collect()
}

#[test]
fn solar_flare_mixed_join_rejoin_events_and_rng_match_actual_original() {
    use std::{fmt::Write as _, fs};
    let original = include_str!("../testdata/owner_solar_flare_mixed_java_points.tsv");
    let original_targets = include_str!("../testdata/owner_solar_flare_mixed_boss_targets_java.tsv").lines().skip(1).collect::<Vec<_>>();
    assert_eq!(original_targets.len(), 16);
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
    let position = Position { x: 500, y: 300 };
    let mut capture = String::from("case\tscenario\tpoint\tseed\thumanoid_ids\tbefore_random\tafter_random\ttarget_ids\tchat_texts\teffect_target_ids\thp\tmp\tstamina\tblind_states\n");
    let mut target_capture = String::from("case\tscenario\tpoint\tseed\tbefore_random\tafter_random\ttarget_id\ttimeout_ms\n");
    let mut cases = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 14);
        let point = fields[2].parse::<u8>().unwrap();
        let seed = fields[3].parse::<i64>().unwrap();
        let mut world = World::with_random_seed(seed);
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        for identity in [1, 2, 3, 4] {
            let mut participant = player(identity);
            participant.position = position;
            participant.combat.hp = 300;
            participant.combat.max_hp = 1003;
            participant.combat.mp = 1207;
            participant.combat.max_mp = 1207;
            participant.activation_sets.solar_flare_immune = identity == 2;
            if identity == 1 {
                participant.targeting.pk_type = PK_ALL;
                participant.stamina = 998;
                let (template, level) = catalog.skill_level(0, SkillTemplateId(6), point).unwrap();
                participant.learn_skill(ActiveSkill::new(SkillSpec {
                    template_id: template.id, skill_id: level.skill_id, point, skill_type: template.skill_type,
                    damage_percent: level.damage, mana_use: level.mana_use,
                    mana_use_type: ManaUseType::try_from(template.mana_use_type).unwrap(), cooldown_ms: level.cooldown_ms,
                }, None));
            }
            world.execute(WorldCommand::Join { player: participant, map_id: key.map_id, preferred_zone: Some(key.zone_id) }).unwrap();
        }
        for master in [3, 4] {
            let mut disciple = pet(master, PetStatus::Attack, position);
            disciple.combat.hp = 300;
            disciple.combat.max_hp = 1003;
            disciple.activation_sets.solar_flare_immune = master == 4;
            world.execute(WorldCommand::RegisterPet { pet: disciple }).unwrap();
        }
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 300;
        definition.phases[0].attack = 0;
        definition.phases[0].start_chat.clear();
        world.execute(WorldCommand::RegisterBoss { definition }).unwrap();
        world.execute(WorldCommand::SpawnBoss { boss_id: -28, map_id: key.map_id, preferred_zone: Some(key.zone_id), position: Some(position) }).unwrap();
        if fields[1] == "mixed-rejoin" {
            let zone = world.zones.get_mut(&key).unwrap();
            let third = zone.leave(PlayerId(3)).unwrap();
            zone.join(third).unwrap();
            let boss = zone.bosses[&-28].clone();
            zone.leave_boss(-28).unwrap();
            zone.join_boss(boss, 0).unwrap();
            let disciple = zone.leave_pet(PlayerId(3)).unwrap();
            zone.join_pet(disciple).unwrap();
        }
        let zone = &world.zones[&key];
        let traversal = zone.humanoid_order.iter().map(|target| match *target {
            HumanoidKey::Player(identity) => identity.0.to_string(),
            HumanoidKey::Pet(master) => zone.pets[&master].id.0.to_string(),
            HumanoidKey::Boss(identity) => identity.to_string(),
        }).collect::<Vec<_>>().join(",");
        assert_eq!(traversal, fields[4], "{line}");
        let before = format!("{:?}", world.random);
        assert_eq!(before, format!("JavaRandom {{ state: {}, draws: 0 }}", fields[7]), "{line}");
        let response = world.execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1), template_id: SkillTemplateId(6), status: 0, target_id: None, aim: None,
            combat_state: PlayerCombatStateUpdate { effects: PlayerCombatEffects::default(), stamina: 998,
                technique: TechniqueBonuses::default(), core: TechniqueCore::None, activation_sets: ActivationSetBonuses::default() },
        }).unwrap();
        let after = format!("{:?}", world.random);
        let targets = fields[5].split(',').map(|identity| PlayerId(identity.parse().unwrap())).collect::<Vec<_>>();
        let expected_draws = fields[6].split(',').count();
        assert_eq!(expected_draws, targets.len());
        assert_eq!(after, format!("JavaRandom {{ state: {}, draws: {expected_draws} }}", fields[8]), "{line}");
        assert_eq!(response.updates.len(), targets.len() * 2 + 2, "{line}");
        let public = fields[10].split(',').collect::<Vec<_>>();
        assert_eq!(public.len(), targets.len() * 2 + 1);
        let mut chats = Vec::new();
        let mut effects = Vec::new();
        for (index, identity) in targets.iter().enumerate() {
            let bytes = solar_mixed_original_payload(public[index * 2], 44);
            assert_eq!(&bytes[..4], &i32::try_from(identity.0).unwrap().to_be_bytes());
            assert_eq!(usize::from(u16::from_be_bytes(bytes[4..6].try_into().unwrap())), bytes.len() - 6);
            let original_text = std::str::from_utf8(&bytes[6..]).unwrap();
            match &response.updates[index * 2].event {
                WorldEvent::ActorChat { actor_id, zone, text } => {
                    assert_eq!(actor_id, identity); assert_eq!(*zone, key); assert_eq!(text, original_text, "{line}"); chats.push(text.clone());
                }
                event => panic!("Expected original-order victim chat: {event:?}"),
            }
            match response.updates[index * 2 + 1].event {
                WorldEvent::EffectApplied { caster_id, player_id, zone, effect_id, duration_ms } => {
                    assert_eq!(caster_id, *identity); assert_eq!(player_id, *identity); assert_eq!(zone, key);
                    assert_eq!(effect_id, 40); assert_eq!(duration_ms, (u64::from(point) + 2) * 1000); effects.push(player_id.0.to_string());
                }
                ref event => panic!("Expected original-order blind start: {event:?}"),
            }
            assert_eq!(response.updates[index * 2].recipients, vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]);
            assert_eq!(response.updates[index * 2 + 1].recipients, vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]);
        }
        let actual_targets;
        match &response.updates[targets.len() * 2].event {
            WorldEvent::SolarFlare { caster_id, skill_id, duration_ms, zone, affected_players, affected_mobs } => {
                assert_eq!(*caster_id, PlayerId(1)); assert_eq!(*skill_id, i16::from(point) + 41); assert_eq!(*zone, key);
                assert_eq!(*duration_ms, (u64::from(point) + 2) * 1000); assert_eq!(affected_players, &targets); assert!(affected_mobs.is_empty());
                actual_targets = affected_players.iter().map(|identity| identity.0.to_string()).collect::<Vec<_>>().join(",");
            }
            event => panic!("Expected Solar after all victim side effects: {event:?}"),
        }
        let combined = solar_mixed_original_payload(fields[9].split(',').next_back().unwrap(), -30);
        assert_eq!(combined.len(), 25); assert_eq!(combined[0], 4);
        let source_hp = i32::from_be_bytes(combined[13..17].try_into().unwrap());
        let source_mp = i32::from_be_bytes(combined[17..21].try_into().unwrap());
        let caster = &world.zones[&key].players[&PlayerId(1)];
        assert_eq!(caster.combat.hp, i64::from(source_hp)); assert_eq!(caster.combat.mp, i64::from(source_mp)); assert_eq!(caster.stamina, 998);
        assert!(matches!(response.updates.last().unwrap().event, WorldEvent::PlayerSkillPointsChanged { player_id: PlayerId(1), hp: Some(hp), mp: Some(mp), .. } if hp == i64::from(source_hp) && mp == i64::from(source_mp)));
        assert_eq!(response.updates.last().unwrap().recipients, vec![PlayerId(1)]);
        let zone = &world.zones[&key];
        let deadline = Some((u64::from(point) + 2) * 1000);
        assert_eq!(zone.players[&PlayerId(2)].blinded_until_ms, None); assert_eq!(zone.pets[&PlayerId(4)].blinded_until_ms, None);
        assert_eq!(zone.players[&PlayerId(3)].blinded_until_ms, deadline); assert_eq!(zone.players[&PlayerId(4)].blinded_until_ms, deadline);
        assert_eq!(zone.pets[&PlayerId(3)].blinded_until_ms, deadline); assert_eq!(zone.bosses[&-28].blinded_until_ms, deadline);
        let blind_states = [zone.players[&PlayerId(3)].is_blinded(0), zone.players[&PlayerId(4)].is_blinded(0),
            zone.pets[&PlayerId(3)].blinded_until_ms.is_some_and(|until| until > 0), zone.bosses[&-28].blinded_until_ms.is_some_and(|until| until > 0),
            zone.players[&PlayerId(2)].is_blinded(0), zone.pets[&PlayerId(4)].blinded_until_ms.is_some_and(|until| until > 0)]
            .into_iter().map(|blinded| blinded.to_string()).collect::<Vec<_>>().join(",");
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{traversal}\t{before}\t{after}\t{actual_targets}\t{}\t{}\t{}\t{}\t{}\t{blind_states}", fields[0], fields[1], fields[2], fields[3], chats.join("|"), effects.join(","), caster.combat.hp, caster.combat.mp, caster.stamina).unwrap();
        let source_target = original_targets[cases].split('\t').collect::<Vec<_>>();
        assert_eq!(source_target.len(), 11); assert_eq!(&source_target[..4], &fields[..4]);
        let zone = world.zones.get_mut(&key).unwrap();
        let candidates = crate::zone::boss_target_candidates(&zone.boss_target_order, &zone.players, &zone.pets);
        assert_eq!(candidates.iter().map(|candidate| candidate.id.0.to_string()).collect::<Vec<_>>().join(","), source_target[4]);
        let before_target = format!("{:?}", world.random);
        let boss = zone.bosses.get_mut(&-28).unwrap();
        let selected = boss.target_cache.select(Some(&candidates), 3001, &mut world.random).unwrap();
        let after_target = format!("{:?}", world.random);
        assert_eq!(before_target, format!("JavaRandom {{ state: {}, draws: 4 }}", source_target[5]));
        assert_eq!(after_target, format!("JavaRandom {{ state: {}, draws: 6 }}", source_target[9]));
        assert_eq!(selected.id.0.to_string(), source_target[6]); assert_eq!(boss.target_cache.timeout_ms.to_string(), source_target[8]);
        writeln!(&mut target_capture, "{}\t{}\t{}\t{}\t{before_target}\t{after_target}\t{}\t{}", fields[0], fields[1], fields[2], fields[3], selected.id.0, boss.target_cache.timeout_ms).unwrap();
        cases += 1;
    }
    if let Ok(path) = std::env::var("NRO_OWNER_SOLAR_MIXED_CAPTURE") { fs::write(path, capture).unwrap(); }
    if let Ok(path) = std::env::var("NRO_OWNER_SOLAR_MIXED_TARGET_CAPTURE") { fs::write(path, target_capture).unwrap(); }
    eprintln!("SOLAR_MIXED_ORIGINAL_REFERENCE cases={cases} rng_states={} target_events={}", cases * 2, cases * 4);
    eprintln!("SOLAR_MIXED_BOSS_TARGET_REFERENCE cases={cases} rng_states={}", cases * 2);
    assert_eq!(cases, 16);
}
