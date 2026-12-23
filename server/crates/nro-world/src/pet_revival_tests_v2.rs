use super::*;

fn fixture() -> (World, ZoneKey, WorldCommand) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut zone = Zone::new(key.map_id, key.zone_id);
    zone.mobs.push(MobState {
        index: 0,
        template_id: MobTemplateId(0),
        mob_type: 0,
        hp: 100,
        max_hp: 100,
        alive: true,
        level: 1,
        elite_level: 0,
        damage_percent: 0,
        potential_percent: 0,
        max_potential: 0,
        position: Position { x: 500, y: 300 },
        respawn_at_ms: None,
    });
    let mut master = WorldPlayer::new(
        PlayerId(101),
        Position { x: 500, y: 300 },
        CombatStats {
            hp: 0,
            max_hp: 1_003,
            mp: 173,
            max_mp: 1_207,
            attack: 79,
            defense: 28,
            critical_percent: 3,
        },
    );
    master.session_id = 701;
    let owner_identity = master.identity.clone();
    let pet = WorldPet::new(
        PlayerId(101),
        MapId(21),
        Position { x: 540, y: 300 },
        PetStatus::Protect,
        WorldPetSync {
            aura: -1,
            combat: CombatStats {
                hp: 337,
                max_hp: 337,
                mp: 137,
                max_mp: 779,
                attack: 43,
                defense: 3,
                critical_percent: 2,
            },
            name: "phase-disciple".to_owned(),
            gender: 0,
            head: 1,
            body: 2,
            leg: 3,
            level: 7,
            skills: Vec::new(),
            selected_skill: None,
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    let command = WorldCommand::UpdateOwnerPet {
        player_id: PlayerId(101),
        session_id: 701,
        identity: owner_identity.clone(),
        pet_identity: pet.actor_identity(),
    };
    let mut world = World::new();
    world.add_zone(zone).unwrap();
    world
        .execute(WorldCommand::Join {
            player: master,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    world.execute(WorldCommand::RegisterPet { pet }).unwrap();
    world
        .execute(WorldCommand::EnableOwnerPetUpdates {
            player_id: PlayerId(101),
            session_id: 701,
            identity: owner_identity,
        })
        .unwrap();
    (world, key, command)
}

fn kill(world: &mut World) {
    let response = world
        .execute(WorldCommand::MobAttackPet {
            mob_index: 0,
            master_id: PlayerId(101),
            raw_damage: 1_000,
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            hp_remaining: 0,
            died: true,
            ..
        }
    )));
}

#[test]
fn actual_lethal_damage_clears_pet_mana_like_original_set_die() {
    let (mut world, key, _) = fixture();
    kill(&mut world);
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (0, 0));
}

#[test]
fn thirty_second_callback_trace_revives_with_dead_master() {
    let (mut world, key, command) = fixture();
    kill(&mut world);
    let mut previous_elapsed = 0;
    let mut actual = Vec::new();
    let mut expected = Vec::new();
    for line in include_str!("../testdata/pet_revival_natural_java_raw.tsv")
        .lines()
        .skip(1)
    {
        let fields = line.split('\t').collect::<Vec<_>>();
        let elapsed = fields[3].parse::<u64>().unwrap() - fields[5].parse::<u64>().unwrap();
        let before = world.zones[&key].pets[&PlayerId(101)].clone();
        assert!(
            world
                .advance_time(Duration::from_millis(elapsed - previous_elapsed))
                .is_empty()
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(101)], before);
        world.execute(command.clone()).unwrap();
        let pet = &world.zones[&key].pets[&PlayerId(101)];
        actual.push((pet.combat.hp, pet.combat.mp));
        expected.push(if elapsed >= 30_000 {
            (
                fields[10].parse::<i64>().unwrap(),
                fields[11].parse::<i64>().unwrap(),
            )
        } else {
            (0, 0)
        });
        assert_eq!(world.zones[&key].players[&PlayerId(101)].combat.hp, 0);
        previous_elapsed = elapsed;
    }
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), 53);
}

#[test]
fn revival_occurs_at_thirty_seconds_and_global_updates_cannot_run_owner_revival() {
    let (mut world, key, command) = fixture();
    world.advance_time(Duration::from_millis(7_000));
    kill(&mut world);
    assert!(world.advance_time(Duration::from_millis(29_999)).is_empty());
    world.execute(command.clone()).unwrap();
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 0);
    assert!(world.advance_time(Duration::from_millis(1)).is_empty());
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 0);
    let response = world.execute(command).unwrap();
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (337, 779));
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetRevived {
            hp: 337,
            mp: 779,
            max_hp: 337,
            ..
        }
    )));
}

#[test]
fn dead_sync_records_a_new_death_instead_of_using_zero_epoch() {
    let (mut world, key, command) = fixture();
    world.advance_time(Duration::from_millis(31_000));
    let mut sync = world.zones[&key].pets[&PlayerId(101)].sync_state();
    sync.combat.hp = 0;
    sync.combat.mp = 137;
    world
        .execute(WorldCommand::SyncPet {
            master_id: PlayerId(101),
            sync,
        })
        .unwrap();
    world.advance_time(Duration::from_millis(29_999));
    world.execute(command.clone()).unwrap();
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 0);
    world.advance_time(Duration::from_millis(1));
    world.execute(command).unwrap();
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (337, 779));
}

#[test]
fn thirty_second_revival_restores_full_vitals_on_the_global_update_path() {
    let (mut world, key, _) = fixture();
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .players
        .get_mut(&PlayerId(101))
        .unwrap()
        .owner_pet_updates_active = false;
    kill(&mut world);
    world.advance_time(Duration::from_millis(29_999));
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 0);
    let updates = world.advance_time(Duration::from_millis(1));
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (337, 779));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetRevived {
            hp: 337,
            mp: 779,
            max_hp: 337,
            ..
        }
    )));
}

#[test]
fn thirty_second_revival_is_not_suspended_on_the_owner_home_maps() {
    for map_id in [21, 22, 23] {
        let (mut world, _, command) = fixture();
        world.add_zone(Zone::new(MapId(map_id), ZoneId(0))).unwrap();
        world.advance_time(Duration::from_millis(7_000));
        kill(&mut world);
        world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(101),
                map_id: MapId(map_id),
                position: Position { x: 500, y: 300 },
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let key = ZoneKey {
            map_id: MapId(map_id),
            zone_id: ZoneId(0),
        };
        world.advance_time(Duration::from_millis(29_999));
        world.execute(command.clone()).unwrap();
        assert_eq!(world.zones[&key].pets[&PlayerId(101)].combat.hp, 0);
        world.advance_time(Duration::from_millis(1));
        let response = world.execute(command.clone()).unwrap();
        let pet = &world.zones[&key].pets[&PlayerId(101)];
        assert_eq!((pet.combat.hp, pet.combat.mp), (337, 779));
        assert!(response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRevived {
                hp: 337,
                mp: 779,
                ..
            }
        )));
        assert!(
            !world
                .execute(command)
                .unwrap()
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetRevived { .. }))
        );
    }
}
