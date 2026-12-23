fn disciple_mob_fixture(fallback: bool, status: PetStatus) -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut target = if fallback {
        auto_attacking_mob(0, 1_000_000)
    } else {
        ordinary_mob(0, 1_000_000)
    };
    target.position = Position { x: 100, y: 0 };
    let mut world = World::with_random_seed(42);
    world
        .add_zone(Zone::with_content(
            key.map_id,
            key.zone_id,
            10,
            vec![target],
        ))
        .unwrap();
    let mut master = player(1);
    master.position = Position { x: 250, y: 0 };
    master.session_id = 701;
    world
        .execute(WorldCommand::Join {
            player: master,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    world
        .execute(WorldCommand::RegisterPet {
            pet: pet(1, status, Position { x: 100, y: 0 }),
        })
        .unwrap();
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .mob_ai
        .entry(0)
        .or_default()
        .fixed_attack_damage = 30;
    (world, key)
}

#[test]
fn pet_progression_mob_retaliates_against_the_pet_that_actually_attacked_it() {
    let (mut world, key) = disciple_mob_fixture(false, PetStatus::Attack);
    let first = world.advance_time(Duration::from_millis(10));
    assert!(first.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetMobDamaged {
            pet_id: PlayerId(-1),
            mob_index: 0,
            ..
        }
    )));
    assert!(
        world.zones[&key].mob_ai[&0]
            .temporary_enemies
            .contains(&PlayerId(-1))
    );
    let second = world.advance_time(Duration::from_millis(1_001));
    assert!(second.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            master_id: PlayerId(1),
            pet_id: PlayerId(-1),
            source_mob_index: 0,
            damage: 30,
            hp_remaining: 70,
            died: false,
            ..
        }
    )));
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 70);
    assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 100);
}

#[test]
fn pet_progression_mob_can_choose_a_nearby_pet_without_a_previous_hit() {
    let (mut world, key) = disciple_mob_fixture(true, PetStatus::Protect);
    let zone = world.zones.get_mut(&key).unwrap();
    let target = zone.select_mob_target(&zone.mobs[0], 10_000).unwrap();
    assert_eq!(target.player_id, PlayerId(-1));
    assert_eq!(target.pet_master_id, Some(PlayerId(1)));
    assert_eq!(target.cooldown_ms, MOB_FALLBACK_ATTACK_COOLDOWN_MS);
    let updates = zone.update_mob_attacks(10_000);
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 30,
            hp_remaining: 70,
            ..
        }
    )));
    assert!(zone.update_mob_attacks(12_000).is_empty());
    assert_eq!(zone.update_mob_attacks(12_001).len(), 1);
}

#[test]
fn pet_progression_mob_ignores_dead_invisible_and_out_of_range_pets() {
    for (hp, invisible, position) in [
        (0, false, Position { x: 100, y: 0 }),
        (100, true, Position { x: 100, y: 0 }),
        (100, false, Position { x: 401, y: 0 }),
    ] {
        let (mut world, key) = disciple_mob_fixture(true, PetStatus::Protect);
        let zone = world.zones.get_mut(&key).unwrap();
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.hp = hp;
        pet.invisibility.active = invisible;
        pet.position = position;
        zone.mob_ai
            .get_mut(&0)
            .unwrap()
            .temporary_enemies
            .insert(PlayerId(-1));
        assert!(zone.select_mob_target(&zone.mobs[0], 10_000).is_none());
        assert!(zone.update_mob_attacks(10_000).is_empty());
    }
}

#[test]
fn pet_progression_mob_temporary_target_beats_fallback_and_respects_effects() {
    let (mut world, key) = disciple_mob_fixture(true, PetStatus::Protect);
    let zone = world.zones.get_mut(&key).unwrap();
    zone.players.get_mut(&PlayerId(1)).unwrap().position = Position { x: 300, y: 0 };
    zone.mob_ai
        .get_mut(&0)
        .unwrap()
        .temporary_enemies
        .insert(PlayerId(1));
    let target = zone.select_mob_target(&zone.mobs[0], 10_000).unwrap();
    assert_eq!(target.player_id, PlayerId(1));
    assert_eq!(target.pet_master_id, None);
    zone.mob_ai.get_mut(&0).unwrap().sleep_until_ms = Some(10_001);
    assert!(zone.update_mob_attacks(10_000).is_empty());
    assert!(zone.update_mob_attacks(10_001).is_empty());
    assert_eq!(zone.update_mob_attacks(10_002).len(), 1);
}

#[test]
fn pet_progression_mob_damage_uses_disciple_charm_shield_and_real_death() {
    for (charm, shield, expected) in [(true, false, 85), (false, true, 100), (false, false, 70)] {
        let (mut world, key) = disciple_mob_fixture(true, PetStatus::Protect);
        let zone = world.zones.get_mut(&key).unwrap();
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.disciple_charm_active = charm;
        pet.shield_until_ms = shield.then_some(20_000);
        zone.update_mob_attacks(10_000);
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, expected);
    }
    let (mut world, key) = disciple_mob_fixture(true, PetStatus::Protect);
    let zone = world.zones.get_mut(&key).unwrap();
    zone.mob_ai.get_mut(&0).unwrap().fixed_attack_damage = 1_000;
    let updates = zone.update_mob_attacks(10_000);
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            died: true,
            hp_remaining: 0,
            ..
        }
    )));
    let pet = &zone.pets[&PlayerId(1)];
    assert_eq!(
        (pet.combat.hp, pet.combat.mp, pet.last_die_at_ms),
        (0, 0, 10_000)
    );
    assert!(zone.update_mob_attacks(12_001).is_empty());
}

#[test]
fn pet_progression_sync_preserves_live_hp_mana_cooldowns_and_shield() {
    let (mut world, key) = disciple_mob_fixture(false, PetStatus::Protect);
    let live = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap();
    let mut sync = live.sync_state();
    live.combat.hp = 37;
    live.combat.mp = 23;
    live.skills[0].as_mut().unwrap().last_used_at_ms = Some(1_000);
    live.shield_until_ms = Some(20_000);
    sync.combat.max_hp = 200;
    sync.combat.max_mp = 300;
    sync.combat.attack = 222;
    sync.skills[1] = sync.skills[0].clone();
    let identity = live.actor_identity();
    world
        .execute(WorldCommand::SyncPetProgression {
            master_id: PlayerId(1),
            session_id: 701,
            identity,
            sync,
        })
        .unwrap();
    let pet = &world.zones[&key].pets[&PlayerId(1)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (37, 23));
    assert_eq!(
        (pet.combat.max_hp, pet.combat.max_mp, pet.combat.attack),
        (200, 300, 222)
    );
    assert_eq!(pet.skills[0].as_ref().unwrap().last_used_at_ms, Some(1_000));
    assert!(pet.skills[1].is_some());
    assert_eq!(pet.shield_until_ms, Some(20_000));
}

#[test]
fn pet_progression_sync_cannot_resurrect_a_dead_pet_or_accept_another_session() {
    let (mut world, key) = disciple_mob_fixture(false, PetStatus::Protect);
    let pet = &world.zones[&key].pets[&PlayerId(1)];
    let identity = pet.actor_identity();
    let sync = pet.sync_state();
    assert!(
        world
            .execute(WorldCommand::SyncPetProgression {
                master_id: PlayerId(1),
                session_id: 999,
                identity: identity.clone(),
                sync: sync.clone(),
            })
            .is_err()
    );
    assert!(
        world
            .execute(WorldCommand::SyncPetProgression {
                master_id: PlayerId(1),
                session_id: 701,
                identity: crate::ActorIdentity::default(),
                sync: sync.clone(),
            })
            .is_err()
    );
    world
        .execute(WorldCommand::MobAttackPet {
            mob_index: 0,
            master_id: PlayerId(1),
            raw_damage: 1_000,
        })
        .unwrap();
    let response = world
        .execute(WorldCommand::SyncPetProgression {
            master_id: PlayerId(1),
            session_id: 701,
            identity,
            sync,
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetStateObserved { hp: 0, mp: 0, .. }
    )));
    let pet = &world.zones[&key].pets[&PlayerId(1)];
    assert_eq!((pet.combat.hp, pet.combat.mp), (0, 0));
}

#[test]
fn pet_progression_sync_preserves_monkey_growth_when_the_new_base_equals_the_old_total() {
    let (mut world, key) = disciple_mob_fixture(false, PetStatus::Protect);
    let live = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap();
    let mut monkey_skill = live.skills[0].clone();
    monkey_skill.as_mut().unwrap().spec.template_id = SkillTemplateId(13);
    live.skills[3] = monkey_skill;
    live.monkey_until_ms = Some(20_000);
    live.monkey_level = 1;
    live.monkey_base_max_hp = Some(100);
    live.monkey_base_attack = Some(100);
    live.combat.max_hp = 140;
    live.combat.attack = 104;
    live.combat.hp = 37;
    let mut sync = live.sync_state();
    sync.combat.max_hp = 140;
    sync.combat.attack = 104;
    let identity = live.actor_identity();
    world
        .execute(WorldCommand::SyncPetProgression {
            master_id: PlayerId(1),
            session_id: 701,
            identity,
            sync,
        })
        .unwrap();
    let pet = &world.zones[&key].pets[&PlayerId(1)];
    assert_eq!(pet.combat.hp, 37);
    assert_eq!(
        (pet.monkey_base_max_hp, pet.monkey_base_attack),
        (Some(140), Some(104))
    );
    assert_eq!((pet.combat.max_hp, pet.combat.attack), (196, 108));
    assert_eq!(pet.monkey_until_ms, Some(20_000));
}

#[test]
fn pet_progression_mob_records_disciple_area_damage_as_temporary_aggro() {
    let (mut world, key) = disciple_mob_fixture(false, PetStatus::Protect);
    let zone = world.zones.get_mut(&key).unwrap();
    let damaged = zone.damage_mobs_in_area(
        Position { x: 100, y: 0 },
        1,
        300,
        1,
        10_000,
        PlayerId(-1),
        true,
    );
    assert_eq!(damaged.len(), 1);
    assert!(zone.mob_ai[&0].temporary_enemies.contains(&PlayerId(-1)));
    assert_eq!(
        zone.select_mob_target(&zone.mobs[0], 10_000)
            .unwrap()
            .pet_master_id,
        Some(PlayerId(1))
    );
}
