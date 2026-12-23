fn inactive_dead_mob_update(key: ZoneKey, recipients: Vec<PlayerId>) -> WorldUpdate {
    WorldUpdate { recipients, event: WorldEvent::MobEffectRemoved { mob_index: 0, zone: key, effect_id: 40 } }
}

#[test]
fn inactive_dead_mob_zone_updates_match_actual_original() {
    use std::{fmt::Write as _, fs};
    let original = include_str!("../testdata/owner_dead_mob_update_java.tsv").lines().skip(1).collect::<Vec<_>>();
    assert_eq!(original.len(), 72);
    let mut capture = String::from("case\tmap_id\tmap_type\tseed\tcallback\tmob_id\thp_before\thp_after\tmax_hp\tdead_before\tdead_after\tstun_after\tteleport_after\tbefore_random\tafter_random\tevent_count\tevent_trace\n");
    let mut cases = 0;
    for pair in original.chunks_exact(2) {
        let first = pair[0].split('\t').collect::<Vec<_>>();
        assert_eq!(first.len(), 21);
        let map_id = MapId(first[1].parse().unwrap());
        let map_type = first[2].parse::<i8>().unwrap();
        let seed = first[3].parse::<i64>().unwrap();
        let key = ZoneKey { map_id, zone_id: ZoneId(0) };
        let mut dead_mob = mob(0, 100);
        dead_mob.hp = 0;
        dead_mob.alive = false;
        dead_mob.position = Position { x: 510, y: 300 };
        dead_mob.respawn_at_ms = java_mob_respawn_deadline(map_id, 0);
        let mut zone = Zone::with_content(map_id, key.zone_id, 10, vec![dead_mob]);
        zone.map_type = map_type;
        let mut world = World::with_random_seed(seed);
        world.add_zone(zone).unwrap();
        for identity in [102, 101] {
            let mut participant = player(identity);
            participant.position = Position { x: 500, y: 300 };
            participant.combat.hp = 300;
            participant.combat.max_hp = 1003;
            participant.combat.mp = 1207;
            participant.combat.max_mp = 1207;
            world.execute(WorldCommand::Join { player: participant, map_id, preferred_zone: Some(key.zone_id) }).unwrap();
        }
        let mut complete = Vec::new();
        for (offset, row) in pair.iter().enumerate() {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 21);
            assert_eq!(&fields[..4], &first[..4]);
            let callback = offset + 1;
            assert_eq!(fields[4].parse::<usize>().unwrap(), callback);
            let expected_packets = vec!["-124:00012800"; callback].join(",");
            assert_eq!(fields[18], expected_packets);
            assert_eq!(fields[19], expected_packets);
            assert_eq!(fields[20], "");
            let before = format!("{:?}", world.random);
            let before_dead = !world.zones[&key].mobs[0].alive;
            let hp_before = world.zones[&key].mobs[0].hp;
            let now_ms = if map_id.0 == 0 { offset as u64 } else { 60_000 + offset as u64 };
            let updates = world.zones.get_mut(&key).unwrap().update(now_ms, false, &HashMap::new(), &mut world.random);
            complete.extend(updates);
            let expected = vec![inactive_dead_mob_update(key, vec![PlayerId(101), PlayerId(102)]); callback];
            assert_eq!(complete, expected, "case {} callback {} entire Mob-update stream differs", fields[0], callback);
            let after = format!("{:?}", world.random);
            assert_eq!(before, format!("JavaRandom {{ state: {}, draws: 0 }}", fields[13]));
            assert_eq!(after, format!("JavaRandom {{ state: {}, draws: 0 }}", fields[14]));
            let zone = &world.zones[&key];
            let actual_mob = &zone.mobs[0];
            assert_eq!(zone.mobs.len(), 1);
            assert_eq!(actual_mob.index, 0);
            assert_eq!(actual_mob.hp.to_string(), fields[7]);
            assert_eq!(actual_mob.max_hp.to_string(), fields[8]);
            assert_eq!((!actual_mob.alive).to_string(), fields[10]);
            let solar_active = zone.mob_ai.get(&0).and_then(|state| state.blinded_until_ms).is_some();
            let teleport_active = zone.mob_ai.get(&0).and_then(|state| state.teleport_blinded_until_ms).is_some();
            assert_eq!(solar_active.to_string(), fields[11]);
            assert_eq!(teleport_active.to_string(), fields[12]);
            let trace = complete.iter().map(mob_callback_native_trace).collect::<Vec<_>>().join("|");
            writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t0\t{hp_before}\t{}\t{}\t{before_dead}\t{}\t{solar_active}\t{teleport_active}\t{before}\t{after}\t{}\t{trace}", fields[0], fields[1], fields[2], fields[3], callback, actual_mob.hp, actual_mob.max_hp, !actual_mob.alive, complete.len()).unwrap();
            cases += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_DEAD_MOB_UPDATE_CAPTURE_DIR") {
        fs::write(std::path::Path::new(&directory).join("native-points.tsv"), capture).unwrap();
    }
    println!("INACTIVE_DEAD_MOB_ORIGINAL_REFERENCE callbacks={cases} errors=0");
    assert_eq!(cases, 72);
}
