use super::*;
use nro_domain::{ManaUseType, SkillSpec};
use std::{fmt::Write as _, fs};

fn callback_events(updates: &[WorldUpdate]) -> String {
    updates.iter().map(|update| {
        let event = match &update.event {
            WorldEvent::MobEffectRemoved { zone, mob_index, effect_id } =>
                format!("mob-remove,{},{},{mob_index},{effect_id}", zone.map_id.0, zone.zone_id.0),
            WorldEvent::EffectRemoved { zone, player_id, effect_id } =>
                format!("player-remove,{},{},{},{effect_id}", zone.map_id.0, zone.zone_id.0, player_id.0),
            unexpected => format!("unexpected:{unexpected:?}"),
        };
        format!("{event}@{}", update.recipients.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join("|")
}

#[test]
fn actual_rope_cast_and_dead_mob_callback_preserve_original_removal_stream() {
    let source = include_str!("../testdata/owner_linked_mob_rope_java.tsv");
    let columns = source.lines().next().unwrap().split('\t').enumerate()
        .map(|(index, name)| (name, index)).collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 123);
    let rows = source.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(rows.len(), 192);
    assert!(rows.iter().all(|row| row.len() == 123));
    let mut capture = String::from("case\tpoint\tcallback_order\treplay_ms\trandom_before\trandom_after\thp_before\thp_after\tmax_hp\talive_before\talive_after\trope_until_before\trope_until_after\trope_caster_before\trope_caster_after\towner_mp_before\towner_mp_after\tevents\n");
    let mut full_observation = String::new();
    let mut errors = Vec::new();
    let mut cases = 0;
    for phases in rows.chunks_exact(6) {
        let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
        let cast = &phases[0];
        let kill = &phases[1];
        let callback = phases.iter().find(|row| input(row, "phase") == "mob-dead").unwrap();
        assert_eq!(input(cast, "phase"), "cast");
        assert_eq!(input(kill, "phase"), "kill");
        assert!(phases.iter().all(|row| input(row, "case") == input(cast, "case")));
        let integer = |name: &str| input(cast, name).parse::<i64>().unwrap();
        let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
        let point = integer("point") as u8;
        let key = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
        let mut world = World::with_random_seed(integer("seed"));
        world.add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![MobState {
            index: 0, template_id: MobTemplateId(0), mob_type: 0,
            hp: integer("before_hp"), max_hp: integer("before_max_hp"), alive: true,
            level: 0, elite_level: 0, damage_percent: 0, potential_percent: 50,
            max_potential: integer("before_potential"), position: Position { x: 10, y: 0 },
            respawn_at_ms: None,
        }])).unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0), 10)).unwrap();
        let mut owner = WorldPlayer::new(PlayerId(101), Position::default(), CombatStats {
            hp: integer("before_owner_hp"), max_hp: integer("before_owner_hp_max"),
            mp: integer("before_owner_mp"), max_mp: integer("before_owner_mp_max"),
            attack: 0, defense: 0, critical_percent: 0,
        });
        owner.gender = Gender::Saiyan;
        owner.stamina = integer("before_owner_stamina") as i16;
        owner.learn_skill(ActiveSkill::new(SkillSpec {
            template_id: SkillTemplateId(23), skill_id: integer("before_selected_skill_id") as i16,
            point, skill_type: 1, damage_percent: 0,
            mana_use: integer("before_selected_mana_use"),
            mana_use_type: ManaUseType::try_from(integer("before_selected_mana_type") as i8).unwrap(),
            cooldown_ms: integer("before_selected_cooldown") as u64,
        }, None));
        owner.selected_skill = Some(SkillTemplateId(23));
        for (participant, map_id) in [(owner, MapId(0)),
            (WorldPlayer::new(PlayerId(102), Position::default(), CombatStats { hp: 100, max_hp: 100, mp: 100, max_mp: 100, attack: 0, defense: 0, critical_percent: 0 }), MapId(0)),
            (WorldPlayer::new(PlayerId(103), Position::default(), CombatStats { hp: 100, max_hp: 100, mp: 100, max_mp: 100, attack: 0, defense: 0, critical_percent: 0 }), MapId(1))] {
            let joined = world.execute(WorldCommand::Join { player: participant, map_id, preferred_zone: Some(ZoneId(0)) }).unwrap();
            writeln!(&mut full_observation, "case {} join: {joined:#?}", input(cast, "case")).unwrap();
        }
        world.now_ms = clock(cast, "after_rope_started_ms");
        let cast_response = world.execute(WorldCommand::AttackMob { player_id: PlayerId(101), mob_index: 0 }).unwrap();
        writeln!(&mut full_observation, "case {} actual cast: {cast_response:#?}", input(cast, "case")).unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(101)].combat.mp, input(cast, "after_owner_mp").parse::<i64>().unwrap());
        assert_eq!(world.zones[&key].mob_ai[&0].held_by, Some(PlayerId(101)));
        let injury = world.zones.get_mut(&key).unwrap().damage_mob_with_options(
            0, 1000, clock(kill, "after_last_death_ms"), PlayerId(101), true,
        ).unwrap();
        writeln!(&mut full_observation, "case {} actual injury: {injury:#?}", input(cast, "case")).unwrap();
        assert_eq!(world.zones[&key].mobs[0].hp, 0);
        assert!(!world.zones[&key].mobs[0].alive);
        let before_mob = world.zones[&key].mobs[0].clone();
        let before_ai = world.zones[&key].mob_ai[&0].clone();
        let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
        let random_before = format!("{:?}", world.random);
        let now_ms = clock(callback, "entered_ms");
        let updates = world.zones.get_mut(&key).unwrap().update_skill_effects(now_ms);
        let after_mob = &world.zones[&key].mobs[0];
        let after_ai = &world.zones[&key].mob_ai[&0];
        let after_owner = &world.zones[&key].players[&PlayerId(101)];
        let random_after = format!("{:?}", world.random);
        writeln!(&mut full_observation, "case {} before mob: {before_mob:#?}\nbefore AI: {before_ai:#?}\nbefore owner: {before_owner:#?}\nafter mob: {after_mob:#?}\nafter AI: {after_ai:#?}\nafter owner: {after_owner:#?}\ncomplete automatic callback: {updates:#?}", input(cast, "case")).unwrap();
        let optional = |value: Option<u64>| value.map_or_else(|| "-1".to_owned(), |value| value.to_string());
        let identity = |value: Option<PlayerId>| value.map_or_else(|| "-1".to_owned(), |value| value.0.to_string());
        writeln!(&mut capture, "{}\t{point}\t{}\t{now_ms}\t{random_before}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            input(cast, "case"), input(cast, "callback_order"), random_after,
            before_mob.hp, after_mob.hp, after_mob.max_hp, before_mob.alive, after_mob.alive,
            optional(before_ai.held_until_ms), optional(after_ai.held_until_ms),
            identity(before_ai.held_by), identity(after_ai.held_by), before_owner.combat.mp,
            after_owner.combat.mp, callback_events(&updates)).unwrap();
        assert_eq!(input(callback, "owner_packets"), input(callback, "peer_packets"));
        assert_eq!(input(callback, "outside_packets"), "");
        let expected = input(callback, "owner_packets").split(',').map(|raw| {
            let (command, payload) = raw.split_once(':').unwrap();
            assert_eq!(command, "-124");
            let bytes = payload.as_bytes().chunks_exact(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect::<Vec<_>>();
            assert_eq!(bytes.len(), 4);
            assert_eq!(&bytes[..2], &[0, 1]);
            WorldUpdate { recipients: vec![PlayerId(101), PlayerId(102)], event: WorldEvent::MobEffectRemoved { zone: key, mob_index: i16::from(bytes[3]), effect_id: bytes[2] } }
        }).collect::<Vec<_>>();
        if updates != expected || random_before != random_after || after_mob.hp != 0 || after_ai.held_until_ms.is_some() || after_owner.combat.mp != before_owner.combat.mp {
            errors.push(format!("case {} point {point} order {}: complete callback differs\nactual: {updates:#?}\noriginal: {expected:#?}", input(cast, "case"), input(cast, "callback_order")));
        }
        cases += 1;
    }
    if let Ok(directory) = std::env::var("NRO_OWNER_LINKED_MOB_ROPE_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("native-full-observation.log"), full_observation).unwrap();
    }
    assert_eq!(cases, 32);
    assert!(errors.is_empty(), "{} of {cases} original linked-mob death callbacks differ:\n{}", errors.len(), errors.join("\n"));
}
