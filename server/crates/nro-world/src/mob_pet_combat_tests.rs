use super::*;
use nro_domain::{ManaUseType, SkillSpec};

fn mob_pet_combat_world(template_id: i16, elite_level: i8, map_id: MapId) -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id,
        zone_id: ZoneId(0),
    };
    let mut enemy = MobState {
        index: 0,
        template_id: MobTemplateId(template_id),
        mob_type: 1,
        hp: 1_000,
        max_hp: 1_000,
        alive: true,
        level: 1,
        elite_level,
        damage_percent: 5,
        potential_percent: 50,
        max_potential: 500,
        position: Position { x: 200, y: 0 },
        respawn_at_ms: None,
    };
    if elite_level > 0 {
        enemy.hp = elite_mob_hp(enemy.max_hp);
    }
    let combat = CombatStats {
        hp: 100,
        max_hp: 100,
        mp: 100,
        max_mp: 100,
        attack: 10,
        defense: 0,
        critical_percent: 0,
    };
    let master = WorldPlayer::new(PlayerId(1), Position::default(), combat.clone());
    let disciple = WorldPet::new(
        PlayerId(1),
        MapId(21),
        enemy.position,
        PetStatus::Attack,
        WorldPetSync {
            combat,
            aura: -1,
            name: "disciple".to_owned(),
            gender: 0,
            head: 285,
            body: 286,
            leg: 287,
            level: 1,
            skills: vec![
                Some(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(0),
                        skill_id: 4,
                        point: 1,
                        skill_type: 1,
                        damage_percent: 100,
                        mana_use: 1,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 10_000,
                    },
                    None,
                )),
                None,
                None,
                None,
            ],
            selected_skill: Some(PetSkillSelection {
                slot: 0,
                skill_id: 4,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    let mut world = World::new();
    world
        .add_zone(Zone::with_content(map_id, key.zone_id, 10, vec![enemy]))
        .unwrap();
    world
        .execute(WorldCommand::Join {
            player: master,
            map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    world
        .execute(WorldCommand::RegisterPet { pet: disciple })
        .unwrap();
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .mob_ai
        .get_mut(&0)
        .unwrap()
        .fixed_attack_damage = 20;
    (world, key)
}

#[test]
fn mob_pet_combat_normal_mob_retaliates_against_attacking_disciple() {
    let (mut world, key) = mob_pet_combat_world(1, 0, MapId(0));
    let attack = world.advance_time(Duration::from_millis(10));
    assert!(attack.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetMobDamaged {
            pet_id: PlayerId(-1),
            ..
        }
    )));
    let retaliation = world.advance_time(Duration::from_millis(1_001));
    assert!(retaliation.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            master_id: PlayerId(1),
            pet_id: PlayerId(-1),
            source_mob_index: 0,
            damage: 20,
            hp_remaining: 80,
            ..
        }
    )));
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 80);
    assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 100);
}

#[test]
fn mob_pet_combat_retaliation_works_with_owner_managed_disciple_updates() {
    for elite_level in [0, 1] {
        let (mut world, key) = mob_pet_combat_world(1, elite_level, MapId(0));
        let master = &world.zones[&key].players[&PlayerId(1)];
        let session_id = master.session_id;
        let identity = master.identity.clone();
        let pet_identity = world.zones[&key].pets[&PlayerId(1)].actor_identity();
        world
            .execute(WorldCommand::EnableOwnerPetUpdates {
                player_id: PlayerId(1),
                session_id,
                identity: identity.clone(),
            })
            .unwrap();
        world.advance_time(Duration::from_millis(10));
        let attack = world
            .execute(WorldCommand::UpdateOwnerPet {
                player_id: PlayerId(1),
                session_id,
                identity,
                pet_identity,
            })
            .unwrap();
        assert!(
            attack
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. })),
            "elite level {elite_level}"
        );
        if elite_level == 0 {
            let retaliation = world.advance_time(Duration::from_millis(1_001));
            assert!(retaliation.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetDamaged {
                    damage: 20,
                    hp_remaining: 80,
                    ..
                }
            )));
        } else {
            assert!(attack.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetDamaged {
                    damage: 10,
                    hp_remaining: 90,
                    ..
                }
            )));
        }
    }
}

#[test]
fn mob_pet_combat_aggressive_mob_can_target_idle_disciple() {
    let (mut world, key) = mob_pet_combat_world(19, 0, MapId(0));
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap()
        .status = PetStatus::Protect;
    let updates = world.advance_time(Duration::from_millis(10));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 20,
            hp_remaining: 80,
            ..
        }
    )));
    assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 100);
}

#[test]
fn mob_pet_combat_elite_retaliates_when_disciple_attacks() {
    let (mut world, key) = mob_pet_combat_world(1, 1, MapId(0));
    let updates = world.advance_time(Duration::from_millis(10));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            master_id: PlayerId(1),
            pet_id: PlayerId(-1),
            source_mob_index: 0,
            damage: 10,
            hp_remaining: 90,
            died: false,
            ..
        }
    )));
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 90);
}

#[test]
fn mob_pet_combat_elite_retaliation_respects_disciple_shield() {
    let (mut world, key) = mob_pet_combat_world(1, 1, MapId(0));
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap()
        .shield_until_ms = Some(10);
    let updates = world.advance_time(Duration::from_millis(10));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 0,
            hp_remaining: 100,
            died: false,
            ..
        }
    )));
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 100);
}

#[test]
fn mob_pet_combat_elite_retaliation_can_kill_attacking_disciple() {
    let (mut world, key) = mob_pet_combat_world(1, 1, MapId(0));
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .hp = 5;
    let updates = world.advance_time(Duration::from_millis(10));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 5,
            hp_remaining: 0,
            died: true,
            ..
        }
    )));
    assert!(
        updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { pet_mp: 0, .. }))
    );
    let disciple = &world.zones[&key].pets[&PlayerId(1)];
    assert_eq!(disciple.combat.hp, 0);
    assert_eq!(disciple.combat.mp, 0);
}

#[test]
fn mob_pet_combat_elite_retaliates_even_on_a_lethal_disciple_hit() {
    let (mut world, key) = mob_pet_combat_world(1, 1, MapId(0));
    world.zones.get_mut(&key).unwrap().mobs[0].hp = 1;
    let updates = world.advance_time(Duration::from_millis(10));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 10,
            hp_remaining: 90,
            ..
        }
    )));
    assert!(
        updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { died: true, .. }))
    );
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 90);
}

#[test]
fn mob_pet_combat_instance_elite_uses_normal_disciple_targeting() {
    let (mut world, key) = mob_pet_combat_world(1, 1, MapId(53));
    let attack = world.advance_time(Duration::from_millis(10));
    assert!(
        !attack
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PetDamaged { .. }))
    );
    let retaliation = world.advance_time(Duration::from_millis(1_001));
    assert!(retaliation.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetDamaged {
            damage: 20,
            hp_remaining: 80,
            ..
        }
    )));
    assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.hp, 80);
}
