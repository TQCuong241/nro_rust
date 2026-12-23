#[test]
fn fusion_waiting_point_update_matches_executed_original_java_vitals() {
    let reference = include_str!("../testdata/fusion_waiting_update_java.tsv");
    let mut capture = "case\thp\tmp\tstatus\tpresent\tworld_updates\n".to_owned();
    let mut checked = 0;
    let mut mismatches = std::collections::BTreeMap::<&str, usize>::new();
    let mut samples = Vec::new();
    let mut generated_updates = 0;
    for row in reference.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 20);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let mut snapshot = nro_domain::PetSnapshot {
            type_pet: fields[2].parse().unwrap(),
            gender: fields[1].parse().unwrap(),
            name: "poratadisciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: i8::from(PetStatus::Follow),
            limit_power: 0,
            power: 2_000_000,
            potential: 0,
            stamina: 0,
            max_stamina: 0,
            base_hp: 337,
            base_mp: 779,
            base_damage: 43,
            base_defense: 3,
            base_critical: 2,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 300,
            mp: 700,
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            skills: Vec::new(),
        };
        snapshot.setup_clothes();
        snapshot.refresh_derived_vitals();
        let derived = snapshot.derived_stats();
        let master_id = PlayerId(101);
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.set_combat_enabled(false);
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(master_id.0),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut actor = pet(master_id.0, PetStatus::Follow, Position { x: 540, y: 300 });
        actor.combat = CombatStats {
            hp: snapshot.hp,
            max_hp: derived.max_hp,
            mp: snapshot.mp,
            max_mp: derived.max_mp,
            attack: derived.attack,
            defense: derived.defense,
            critical_percent: u8::try_from(derived.critical).unwrap(),
        };
        actor.gender = snapshot.gender;
        actor.skills.clear();
        actor.selected_skill = None;
        let identity = actor.actor_identity();
        world
            .execute(WorldCommand::RegisterPet { pet: actor })
            .unwrap();
        let session_id = world.zones[&key].players[&master_id].session_id;
        world
            .execute(WorldCommand::SetPetPointRecoveryRates {
                master_id,
                identity: identity.clone(),
                session_id,
                rates: snapshot.point_recovery_rates(),
            })
            .unwrap();
        world
            .execute(WorldCommand::SetPetFusionWaiting {
                master_id,
                identity: identity.clone(),
                session_id,
            })
            .unwrap();
        if fields[3] == "true" {
            let current = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .get_mut(&master_id)
                .unwrap();
            let mut sync = current.sync_state();
            sync.combat.hp = 0;
            world
                .execute(WorldCommand::SyncPet { master_id, sync })
                .unwrap();
        }
        let elapsed = fields[4].parse::<u64>().unwrap();
        let updates = world.advance_time(Duration::from_millis(elapsed));
        generated_updates += updates.len();
        let current = &world.zones[&key].pets[&master_id];
        let actual = [
            current.combat.hp.to_string(),
            current.combat.mp.to_string(),
            i8::from(current.status).to_string(),
            world.pet_zone_of(master_id).is_some().to_string(),
        ];
        let source_stats = fields[8].split(',').collect::<Vec<_>>();
        let expected = [source_stats[6], source_stats[7], fields[5], fields[6]];
        for (index, name) in ["hp", "mp", "status", "presence"].into_iter().enumerate() {
            if actual[index] != expected[index] {
                *mismatches.entry(name).or_default() += 1;
                if samples.len() < 12 {
                    samples.push(format!(
                        "case={} field={name} expected={} actual={}",
                        fields[0], expected[index], actual[index]
                    ));
                }
            }
        }
        assert_eq!(current.actor_identity(), identity);
        assert_eq!(
            current.point_recovery_last_update_at_ms(),
            Some(if fields[13] == "true" { elapsed } else { 0 })
        );
        capture.push_str(&format!(
            "{}\t{}\t{}\n",
            fields[0],
            actual.join("\t"),
            updates.len()
        ));
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_FUSION_WAITING_UPDATE_WORLD_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    let mismatch_count = mismatches.values().sum::<usize>();
    println!(
        "FUSION_WAITING_UPDATE_WORLD cases={checked} world_updates={generated_updates} mismatches={mismatch_count} fields={mismatches:?}"
    );
    for sample in samples {
        println!("{sample}");
    }
    assert_eq!(checked, 216);
    assert_eq!(mismatch_count, 0);
}
