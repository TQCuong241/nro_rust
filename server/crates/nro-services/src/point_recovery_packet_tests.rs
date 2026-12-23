fn point_recovery_packet_world(encoded: &str, dead: bool) -> nro_world::World {
    let options = if encoded.is_empty() {
        Vec::new()
    } else {
        encoded
            .split(',')
            .map(|entry| {
                let (option_id, param) = entry.split_once(':').unwrap();
                nro_domain::ItemOption {
                    option_id: option_id.parse().unwrap(),
                    param: param.parse().unwrap(),
                }
            })
            .collect()
    };
    let mut snapshot = nro_domain::PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "poratadisciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(nro_domain::PetStatus::Follow),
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
        equipment: if encoded.is_empty() {
            Vec::new()
        } else {
            vec![nro_domain::ItemStack {
                slot: 0,
                template_id: nro_domain::ItemTemplateId(0),
                quantity: 1,
                options,
                created_at_ms: 0,
            }]
        },
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        skills: Vec::new(),
    };
    snapshot.setup_clothes();
    snapshot.refresh_derived_vitals();
    snapshot.refresh_derived_vitals();
    let stats = snapshot.derived_stats();
    let key = nro_world::ZoneKey {
        map_id: MapId(0),
        zone_id: nro_domain::ZoneId(0),
    };
    let mut world = nro_world::World::new();
    world.set_combat_enabled(false);
    world
        .add_zone(nro_world::Zone::new(key.map_id, key.zone_id))
        .unwrap();
    for (player_id, session_id) in [(101, 701), (102, 702)] {
        let mut owner = nro_world::WorldPlayer::new(
            PlayerId(player_id),
            Position { x: 500, y: 300 },
            nro_domain::CombatStats {
                hp: 650,
                max_hp: 1003,
                mp: 700,
                max_mp: 1207,
                attack: 79,
                defense: 28,
                critical_percent: 3,
            },
        );
        owner.session_id = session_id;
        world
            .execute(nro_world::WorldCommand::Join {
                player: owner,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
    }
    let actor = WorldPet::new(
        PlayerId(101),
        MapId(21),
        Position { x: 450, y: 300 },
        nro_domain::PetStatus::Follow,
        nro_world::WorldPetSync {
            aura: -1,
            combat: nro_domain::CombatStats {
                hp: snapshot.hp,
                max_hp: stats.max_hp,
                mp: snapshot.mp,
                max_mp: stats.max_mp,
                attack: stats.attack,
                defense: stats.defense,
                critical_percent: u8::try_from(stats.critical).unwrap(),
            },
            name: snapshot.name.clone(),
            gender: 0,
            head: 285,
            body: 286,
            leg: 287,
            level: 0,
            skills: Vec::new(),
            selected_skill: None,
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: snapshot.activation_set_bonuses(),
        },
    )
    .unwrap();
    let identity = actor.actor_identity();
    let mut death = actor.sync_state();
    death.combat.hp = 0;
    world
        .execute(nro_world::WorldCommand::RegisterPet { pet: actor })
        .unwrap();
    world
        .execute(nro_world::WorldCommand::SetPetPointRecoveryRates {
            master_id: PlayerId(101),
            identity: identity.clone(),
            session_id: 701,
            rates: snapshot.point_recovery_rates(),
        })
        .unwrap();
    world
        .execute(nro_world::WorldCommand::SetPetFusionWaiting {
            master_id: PlayerId(101),
            identity,
            session_id: 701,
        })
        .unwrap();
    if dead {
        world
            .execute(nro_world::WorldCommand::SyncPet {
                master_id: PlayerId(101),
                sync: death,
            })
            .unwrap();
    }
    world
}

#[test]
fn pet_point_recovery_world_packets_match_executed_original_java() {
    let reference = include_str!("../../nro-world/testdata/point_recovery_update_java.tsv");
    let mut checked = 0;
    let mut packets = 0;
    let mut mismatches = Vec::new();
    let mut capture = "case\towner_packets\tpeer_packets\n".to_owned();
    for row in reference.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let mut world = point_recovery_packet_world(fields[2], fields[3] == "true");
        let updates =
            world.advance_time(std::time::Duration::from_millis(fields[4].parse().unwrap()));
        let messages = encode_targeted_world_response(&WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        })
        .unwrap();
        let mut actual = Vec::new();
        for player_id in [PlayerId(101), PlayerId(102)] {
            let encoded = messages
                .iter()
                .filter(|packet| packet.recipients.contains(&player_id))
                .map(|packet| {
                    let mut payload = String::with_capacity(packet.message.payload.len() * 2);
                    for byte in packet.message.payload.iter() {
                        std::fmt::Write::write_fmt(&mut payload, format_args!("{byte:02x}"))
                            .unwrap();
                    }
                    format!("{}:{payload}", packet.message.command)
                })
                .collect::<Vec<_>>();
            packets += encoded.len();
            actual.push(encoded.join(","));
        }
        if actual[0] != fields[14] || actual[1] != fields[15] {
            mismatches.push(format!(
                "case={} expected={:?} actual={actual:?}",
                fields[0],
                &fields[14..16]
            ));
        }
        capture.push_str(&format!("{}\t{}\t{}\n", fields[0], actual[0], actual[1]));
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_POINT_RECOVERY_UPDATE_PACKET_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    println!(
        "POINT_RECOVERY_UPDATE_PACKETS cases={checked} packets={packets} mismatches={}",
        mismatches.len()
    );
    assert_eq!(checked, 480);
    assert_eq!(packets, 160);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
