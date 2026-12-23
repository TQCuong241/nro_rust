use super::*;
use crate::{WorldCommand, WorldEvent, WorldPet, WorldPetSync, WorldPlayer, Zone};
use nro_domain::{ActivationSetBonuses, CombatStats, MapId, PetStatus, Position, ZoneId};
use std::time::Duration;

fn fixture(status: PetStatus) -> (World, crate::ZoneKey, WorldCommand) {
    let key = crate::ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let combat = CombatStats {
        hp: 337,
        max_hp: 337,
        mp: 779,
        max_mp: 779,
        attack: 43,
        defense: 3,
        critical_percent: 2,
    };
    let mut master = WorldPlayer::new(PlayerId(101), Position { x: 500, y: 300 }, combat.clone());
    master.session_id = 701;
    let identity = master.identity.clone();
    let pet = WorldPet::new(
        PlayerId(101),
        MapId(21),
        Position { x: 495, y: 300 },
        status,
        WorldPetSync {
            combat,
            aura: -1,
            name: "disciple".to_owned(),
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
        identity: identity.clone(),
        pet_identity: pet.actor_identity(),
    };
    let mut world = World::new();
    world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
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
            identity,
        })
        .unwrap();
    (world, key, command)
}

fn moves(response: &WorldResponse) -> Vec<Position> {
    response
        .updates
        .iter()
        .filter_map(|update| match update.event {
            WorldEvent::PetMoved { position, .. } => Some(position),
            _ => None,
        })
        .collect()
}

#[test]
fn protect_idle_waits_for_next_owner_update_and_global_tick_never_duplicates_it() {
    let (mut world, key, command) = fixture(PetStatus::Protect);
    assert!(world.advance_time(Duration::from_millis(500)).is_empty());
    assert!(moves(&world.execute(command.clone()).unwrap()).is_empty());
    assert!(world.zones[&key].pets[&PlayerId(101)].idle);
    assert!(world.advance_time(Duration::from_secs(1)).is_empty());
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 495);
    assert_eq!(
        moves(&world.execute(command).unwrap()),
        vec![Position { x: 550, y: 300 }]
    );
    assert!(world.advance_time(Duration::from_secs(1)).is_empty());
    assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 550);
}

#[test]
fn owner_idle_timer_is_strict_and_draws_only_when_moving_to_opposite_side() {
    let (mut world, key, command) = fixture(PetStatus::Protect);
    let pet = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(101))
        .unwrap();
    pet.position.x = 550;
    pet.idle = true;
    pet.last_idle_move_at_ms = 1_000;
    pet.idle_move_interval_ms = 5_000;
    world.advance_time(Duration::from_millis(6_000));
    let draws = world.random.draws;
    assert!(moves(&world.execute(command.clone()).unwrap()).is_empty());
    assert_eq!(world.random.draws, draws);
    world.advance_time(Duration::from_millis(1));
    assert_eq!(
        moves(&world.execute(command).unwrap()),
        vec![Position { x: 450, y: 300 }]
    );
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    assert_eq!(pet.last_idle_move_at_ms, 6_001);
    assert!((5_000..=8_000).contains(&pet.idle_move_interval_ms));
    assert_eq!(world.random.draws, draws + 1);
}

#[test]
fn owner_point_recovery_is_strict_scoped_and_covers_retained_fused_pet() {
    for fused in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Protect);
        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap();
        pet.combat.hp = 300;
        pet.combat.mp = 700;
        let pet_identity = pet.identity.clone();
        world
            .execute(WorldCommand::SetPetPointRecoveryRates {
                master_id: PlayerId(101),
                identity: pet_identity,
                session_id: 701,
                rates: nro_domain::PointRecoveryRates { hp: 3, mp: 7 },
            })
            .unwrap();
        if fused {
            world
                .execute(WorldCommand::FusePetAndUpdateCombat {
                    pet: world.zones[&key].pets[&PlayerId(101)].clone(),
                    combat: world.zones[&key].players[&PlayerId(101)].combat.clone(),
                })
                .unwrap();
        }
        world.advance_time(Duration::from_millis(30_000));
        let response = world.execute(command.clone()).unwrap();
        assert!(!response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetPointsRecovered { .. } | WorldEvent::PetStateObserved { .. }
        )));
        assert!(world.advance_time(Duration::from_millis(1)).is_empty());
        let response = world.execute(command.clone()).unwrap();
        assert_eq!(
            response
                .updates
                .iter()
                .filter(|update| matches!(
                    update.event,
                    WorldEvent::PetPointsRecovered { .. } | WorldEvent::PetStateObserved { .. }
                ))
                .count(),
            1
        );
        let pet = if fused {
            &world.detached_pets[&PlayerId(101)]
        } else {
            &world.zones[&key].pets[&PlayerId(101)]
        };
        assert_eq!((pet.combat.hp, pet.combat.mp), (303, 707));
        assert_eq!(pet.point_recovery_last_update_at_ms(), Some(30_001));
        assert!(
            !world
                .execute(command)
                .unwrap()
                .updates
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::PetPointsRecovered { .. } | WorldEvent::PetStateObserved { .. }
                ))
        );
    }
}

#[test]
fn owner_phase_rejects_old_sessions_and_actor_identities_before_side_effects() {
    let (mut world, key, command) = fixture(PetStatus::Protect);
    world.advance_time(Duration::from_secs(31));
    let WorldCommand::UpdateOwnerPet {
        identity,
        pet_identity,
        ..
    } = command
    else {
        unreachable!()
    };
    for (session_id, owner, pet) in [
        (702, identity.clone(), pet_identity.clone()),
        (701, ActorIdentity::default(), pet_identity.clone()),
        (701, identity.clone(), ActorIdentity::default()),
    ] {
        let before = world.zones[&key].clone();
        let random = world.random.clone();
        assert_eq!(
            world.execute(WorldCommand::UpdateOwnerPet {
                player_id: PlayerId(101),
                session_id,
                identity: owner,
                pet_identity: pet,
            }),
            Err(WorldError::PetUnavailable)
        );
        assert_eq!(world.zones[&key], before);
        assert_eq!(world.random, random);
    }
    let before = world.zones[&key].clone();
    assert_eq!(
        world.execute(WorldCommand::EnableOwnerPetUpdates {
            player_id: PlayerId(101),
            session_id: 702,
            identity,
        }),
        Err(WorldError::PetUnavailable)
    );
    assert_eq!(world.zones[&key], before);
}

#[test]
fn follow_owner_does_not_repeat_movement_while_already_near_master() {
    let (mut world, key, command) = fixture(PetStatus::Follow);
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(101))
        .unwrap()
        .position
        .x = 450;
    world.advance_time(Duration::from_millis(500));
    assert!(moves(&world.execute(command).unwrap()).is_empty());
}

#[test]
fn home_pet_in_another_zone_only_patrols_in_owner_phase() {
    let (mut world, key, command) = fixture(PetStatus::Protect);
    let home = crate::ZoneKey {
        map_id: MapId(21),
        zone_id: ZoneId(0),
    };
    world
        .add_zone(Zone::new(home.map_id, home.zone_id))
        .unwrap();
    let mut pet = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .remove(&PlayerId(101))
        .unwrap();
    pet.status = PetStatus::GoHome;
    world
        .zones
        .get_mut(&home)
        .unwrap()
        .pets
        .insert(PlayerId(101), pet);
    assert!(world.advance_time(Duration::from_millis(6_000)).is_empty());
    assert_eq!(world.zones[&home].pets[&PlayerId(101)].position.x, 495);
    assert_eq!(
        moves(&world.execute(command).unwrap()),
        vec![Position { x: 250, y: 336 }]
    );
    assert!(world.advance_time(Duration::from_secs(6)).is_empty());
    assert_eq!(world.zones[&home].pets[&PlayerId(101)].position.x, 250);
}

#[test]
fn owner_home_guard_blocks_pet_ai_and_point_recovery_in_both_loops() {
    for map_id in [MapId(21), MapId(22), MapId(23)] {
        let (mut world, key, command) = fixture(PetStatus::Protect);
        let home = crate::ZoneKey {
            map_id,
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(home.map_id, home.zone_id))
            .unwrap();
        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap();
        pet.idle = true;
        pet.combat.hp = 300;
        let identity = pet.identity.clone();
        world
            .execute(WorldCommand::SetPetPointRecoveryRates {
                master_id: PlayerId(101),
                identity,
                session_id: 701,
                rates: nro_domain::PointRecoveryRates { hp: 3, mp: 7 },
            })
            .unwrap();
        let master = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .remove(&PlayerId(101))
            .unwrap();
        world
            .zones
            .get_mut(&home)
            .unwrap()
            .players
            .insert(PlayerId(101), master);
        world.player_locations.insert(PlayerId(101), home);
        let before = world.zones[&key].pets[&PlayerId(101)].clone();
        assert!(world.advance_time(Duration::from_secs(31)).is_empty());
        assert!(world.execute(command).unwrap().updates.is_empty());
        assert_eq!(world.zones[&key].pets[&PlayerId(101)], before);
    }
}

#[test]
fn fusion_retains_idle_clock_across_reattach_without_global_movement() {
    let (mut world, key, command) = fixture(PetStatus::Protect);
    world.advance_time(Duration::from_millis(500));
    world.execute(command.clone()).unwrap();
    let pet = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(101))
        .unwrap();
    pet.last_idle_move_at_ms = 1_000;
    pet.idle_move_interval_ms = 5_000;
    let mut incoming = pet.clone();
    incoming.idle = false;
    incoming.last_idle_move_at_ms = 0;
    incoming.idle_move_interval_ms = 0;
    let combat = world.zones[&key].players[&PlayerId(101)].combat.clone();
    world
        .execute(WorldCommand::FusePetAndUpdateCombat {
            pet: incoming.clone(),
            combat: combat.clone(),
        })
        .unwrap();
    world.advance_time(Duration::from_millis(5_500));
    assert!(world.execute(command.clone()).unwrap().updates.is_empty());
    world
        .execute(WorldCommand::AttachPetNearMasterAndUpdateCombat {
            pet: incoming,
            combat,
            x_offset: 0,
        })
        .unwrap();
    let retained = &world.zones[&key].pets[&PlayerId(101)];
    assert!(retained.idle);
    assert_eq!(
        (
            retained.last_idle_move_at_ms,
            retained.idle_move_interval_ms
        ),
        (1_000, 5_000)
    );
    assert!(moves(&world.execute(command.clone()).unwrap()).is_empty());
    assert!(world.advance_time(Duration::from_millis(1)).is_empty());
    assert_eq!(
        moves(&world.execute(command).unwrap()),
        vec![Position { x: 550, y: 300 }]
    );
}

#[test]
fn dead_master_dead_pet_and_pet_effect_guard_block_both_owner_ai_modes() {
    for combat_enabled in [false, true] {
        for blocked in [0, 1, 2] {
            let (mut world, key, command) = fixture(PetStatus::Protect);
            world.set_combat_enabled(combat_enabled);
            let zone = world.zones.get_mut(&key).unwrap();
            if blocked == 0 {
                zone.players.get_mut(&PlayerId(101)).unwrap().combat.hp = 0;
            } else {
                let pet = zone.pets.get_mut(&PlayerId(101)).unwrap();
                if blocked == 1 {
                    pet.combat.hp = 0;
                } else {
                    pet.sleep_until_ms = Some(2_000);
                }
            }
            world.advance_time(Duration::from_millis(1_000));
            let pet_before = world.zones[&key].pets[&PlayerId(101)].clone();
            let draws = world.random.draws;
            assert!(world.execute(command).unwrap().updates.is_empty());
            assert_eq!(world.zones[&key].pets[&PlayerId(101)], pet_before);
            assert_eq!(world.random.draws, draws);
        }
    }
}
