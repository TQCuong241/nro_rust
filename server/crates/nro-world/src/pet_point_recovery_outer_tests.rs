#[test]
fn outer_owner_update_pet_vitals_match_full_source_java() {
    use std::fmt::Write as _;

    let fixture = include_str!("../testdata/owner_point_recovery_update_java.tsv");
    let mut capture = String::from(
        "case\towner_kind\tpet_kind\tdead\telapsed_ms\tpet_max_hp\tpet_max_mp\tpet_hp\tpet_mp\tpet_recovery_hp\tpet_recovery_mp\tpet_clock_changed\tpet_status\tpet_map\tpublic_updates\thidden_updates\n",
    );
    let mut checked = 0;
    let mut public_updates = 0;
    let mut hidden_updates = 0;
    let mut mismatches = Vec::new();
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 21);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let owner_kind = fields[1];
        let pet_kind = fields[2];
        let dead = fields[3].parse::<bool>().unwrap();
        let elapsed_ms = fields[4].parse::<u64>().unwrap();
        let (mut world, key, _, rates) = point_recovery_fixture_world("", MapId(0));
        for map_id in [MapId(21), MapId(22), MapId(23)] {
            world.add_zone(Zone::new(map_id, ZoneId(0))).unwrap();
        }
        if pet_kind == "hidden" {
            let actor = world.zones[&key].pets[&PlayerId(101)].clone();
            let combat = world.zones[&key].players[&PlayerId(101)].combat.clone();
            world
                .execute(WorldCommand::FusePetAndUpdateCombat { pet: actor, combat })
                .unwrap();
        } else if let Some(home) = pet_kind.strip_prefix("home") {
            let home_key = ZoneKey {
                map_id: MapId(home.parse().unwrap()),
                zone_id: ZoneId(0),
            };
            let actor = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .remove(&PlayerId(101))
                .unwrap();
            world
                .zones
                .get_mut(&home_key)
                .unwrap()
                .pets
                .insert(PlayerId(101), actor);
        } else {
            assert_eq!(pet_kind, "visible");
        }
        if dead {
            let actor = if pet_kind == "hidden" {
                &world.detached_pets[&PlayerId(101)]
            } else {
                let pet_key = world.pet_zone_of(PlayerId(101)).unwrap();
                &world.zones[&pet_key].pets[&PlayerId(101)]
            };
            let mut sync = actor.sync_state();
            sync.combat.hp = 0;
            world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(101),
                    sync,
                })
                .unwrap();
        }
        if owner_kind == "null" {
            world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .remove(&PlayerId(101))
                .unwrap();
            world.player_locations.remove(&PlayerId(101));
        } else if let Some(home) = owner_kind.strip_prefix("home") {
            let home_key = ZoneKey {
                map_id: MapId(home.parse().unwrap()),
                zone_id: ZoneId(0),
            };
            let owner = world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .remove(&PlayerId(101))
                .unwrap();
            world
                .zones
                .get_mut(&home_key)
                .unwrap()
                .players
                .insert(PlayerId(101), owner);
            world.player_locations.insert(PlayerId(101), home_key);
        } else {
            assert_eq!(owner_kind, "active");
        }
        world.now_ms = elapsed_ms;
        let updates = world.update_pet_point_recovery();
        let public = updates
            .iter()
            .filter(|update| matches!(update.event, WorldEvent::PetPointsRecovered { .. }))
            .count();
        let hidden = updates
            .iter()
            .filter(|update| matches!(update.event, WorldEvent::PetStateObserved { .. }))
            .count();
        assert_eq!(updates.len(), public + hidden);
        public_updates += public;
        hidden_updates += hidden;
        let pet_key = world.pet_zone_of(PlayerId(101));
        let current = if let Some(pet_key) = pet_key {
            &world.zones[&pet_key].pets[&PlayerId(101)]
        } else {
            &world.detached_pets[&PlayerId(101)]
        };
        let clock_changed = current.point_recovery_last_update_at_ms().unwrap() != 0;
        let status = i8::from(current.status);
        let pet_map = pet_key.map_or(-1, |zone| zone.map_id.0);
        let actual = [
            current.combat.max_hp.to_string(),
            current.combat.max_mp.to_string(),
            current.combat.hp.to_string(),
            current.combat.mp.to_string(),
            rates.hp.to_string(),
            rates.mp.to_string(),
            clock_changed.to_string(),
            status.to_string(),
            pet_map.to_string(),
        ];
        for (offset, value) in actual.iter().enumerate() {
            if value != fields[offset + 10] {
                mismatches.push(format!(
                    "case {checked} column {}: expected {}, observed {value}",
                    offset + 10,
                    fields[offset + 10]
                ));
            }
        }
        assert_eq!(
            public,
            usize::from(
                owner_kind == "active" && pet_kind == "visible" && !dead && elapsed_ms > 30_000
            )
        );
        assert_eq!(
            hidden,
            usize::from(
                owner_kind == "active" && pet_kind == "hidden" && !dead && elapsed_ms > 30_000
            )
        );
        writeln!(
            capture,
            "{checked}\t{owner_kind}\t{pet_kind}\t{dead}\t{elapsed_ms}\t{}\t{public}\t{hidden}",
            actual.join("\t")
        )
        .unwrap();
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_POINT_RECOVERY_OUTER_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    println!(
        "POINT_RECOVERY_OUTER_GATES cases={checked} component_only=true public_updates={public_updates} hidden_updates={hidden_updates} mismatches={}",
        mismatches.len()
    );
    assert_eq!(checked, 150);
    assert_eq!(public_updates, 1);
    assert_eq!(hidden_updates, 1);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn fresh_actor_drops_recovery_state_and_clock() {
    let (mut world, key, identity, rates) = point_recovery_fixture_world("", MapId(0));
    assert_eq!(world.advance_time(Duration::from_millis(30_001)).len(), 1);
    let current = world.zones[&key].pets[&PlayerId(101)].clone();
    let same_actor = current.clone().with_actor_identity(identity);
    assert_eq!(same_actor.point_recovery_last_update_at_ms(), Some(30_001));
    let fresh_identity = ActorIdentity::default();
    let mut replacement = current.with_actor_identity(fresh_identity.clone());
    println!(
        "POINT_RECOVERY_FRESH_ACTOR inherited_clock={:?}",
        replacement.point_recovery_last_update_at_ms()
    );
    assert_eq!(replacement.point_recovery_last_update_at_ms(), None);
    replacement.status = PetStatus::Follow;
    replacement.combat.hp = 300;
    replacement.combat.mp = 700;
    let combat = world.zones[&key].players[&PlayerId(101)].combat.clone();
    world
        .execute(WorldCommand::ReplacePetAndUpdateCombat {
            pet: replacement,
            combat,
        })
        .unwrap();
    world
        .execute(WorldCommand::SetPetFusionWaiting {
            master_id: PlayerId(101),
            identity: fresh_identity.clone(),
            session_id: 701,
        })
        .unwrap();
    assert!(world.advance_time(Duration::ZERO).is_empty());
    assert_eq!(
        world.zones[&key].pets[&PlayerId(101)].point_recovery_last_update_at_ms(),
        None
    );
    world
        .execute(WorldCommand::SetPetPointRecoveryRates {
            master_id: PlayerId(101),
            identity: fresh_identity,
            session_id: 701,
            rates,
        })
        .unwrap();
    assert_eq!(
        world.zones[&key].pets[&PlayerId(101)].point_recovery_last_update_at_ms(),
        Some(0)
    );
    assert_eq!(world.advance_time(Duration::ZERO).len(), 1);
    let current = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!(
        (
            current.combat.hp,
            current.combat.mp,
            current.point_recovery_last_update_at_ms()
        ),
        (303, 707, Some(30_001))
    );
    println!(
        "POINT_RECOVERY_FRESH_ACTOR changed_identity_unbound=true same_identity_retained=true fresh_default_clock_zero=true fresh_first_update=true"
    );
}
