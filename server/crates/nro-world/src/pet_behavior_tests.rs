use super::*;
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ItemOption, ItemStack, ItemTemplateId,
    ManaUseType, SkillSpec,
};
use std::time::Duration;

fn fixture(status: PetStatus, owner_managed: bool) -> (World, ZoneKey, WorldCommand) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let combat = CombatStats {
        hp: 400,
        max_hp: 1_000,
        mp: 500,
        max_mp: 1_000,
        attack: 100,
        defense: 0,
        critical_percent: 0,
    };
    let mut master = WorldPlayer::new(PlayerId(101), Position { x: 500, y: 300 }, combat.clone());
    master.session_id = 701;
    let identity = master.identity.clone();
    let pet = WorldPet::new(
        PlayerId(101),
        MapId(21),
        Position { x: 450, y: 300 },
        status,
        WorldPetSync {
            combat,
            name: "disciple".to_owned(),
            gender: 0,
            head: 1,
            body: 2,
            leg: 3,
            level: 1,
            aura: -1,
            skills: vec![Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(0),
                    skill_id: 0,
                    skill_type: 1,
                    point: 1,
                    damage_percent: 100,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 1_000,
                },
                None,
            ))],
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
    if owner_managed {
        world
            .execute(WorldCommand::EnableOwnerPetUpdates {
                player_id: PlayerId(101),
                session_id: 701,
                identity,
            })
            .unwrap();
    }
    (world, key, command)
}

fn tick(world: &mut World, command: WorldCommand, owner_managed: bool) -> Vec<WorldUpdate> {
    let mut updates = world.advance_time(Duration::from_millis(100));
    if owner_managed {
        updates.extend(world.execute(command).unwrap().updates);
    }
    updates
}

fn add_mob(world: &mut World, key: ZoneKey, position: Position, hp: i64) {
    world.zones.get_mut(&key).unwrap().mobs.push(MobState {
        index: 0,
        template_id: nro_domain::MobTemplateId(1),
        mob_type: 0,
        hp,
        max_hp: hp,
        alive: true,
        level: 1,
        elite_level: 0,
        damage_percent: 0,
        potential_percent: 100,
        max_potential: 1_000,
        position,
        respawn_at_ms: None,
    });
}

#[test]
fn pet_behavior_cannot_hit_across_the_map_or_spend_mana_outside_skill_range() {
    for template_id in [0, 1, 3, 5, 11] {
        let (mut world, key, _) = fixture(PetStatus::Attack, false);
        add_mob(&mut world, key, Position { x: 1_450, y: 300 }, 1_000);
        let zone = world.zones.get_mut(&key).unwrap();
        zone.pets
            .get_mut(&PlayerId(101))
            .unwrap()
            .skills
            .resize(2, None);
        zone.pets.get_mut(&PlayerId(101)).unwrap().skills[1] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(template_id),
                skill_id: template_id,
                skill_type: 1,
                point: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            None,
        ));
        let before = zone.pets[&PlayerId(101)].combat.clone();
        assert!(matches!(
            zone.pet_attack_mob(PlayerId(101), 0, 100),
            Err(WorldError::TargetOutOfRange)
        ));
        assert_eq!(zone.pets[&PlayerId(101)].combat, before);
        assert_eq!(zone.mobs[0].hp, 1_000);
        let updates = zone.update_pets(100, &mut Vec::new(), true);
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. }))
        );
    }
}

#[test]
fn pet_behavior_approaches_before_attacking_an_out_of_range_ranged_target() {
    for owner_managed in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Attack, owner_managed);
        add_mob(&mut world, key, Position { x: 700, y: 300 }, 1_000);
        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap();
        pet.skills.resize(2, None);
        pet.skills[1] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(3),
                skill_id: 21,
                skill_type: 1,
                point: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            None,
        ));
        let updates = tick(&mut world, command, owner_managed);
        let movement = updates
            .iter()
            .position(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
            .unwrap();
        let attack = updates
            .iter()
            .position(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. }))
            .unwrap();
        assert!(movement < attack);
        let zone = &world.zones[&key];
        assert!(within_range(
            zone.pets[&PlayerId(101)].position,
            zone.mobs[0].position,
            50
        ));
    }
}

#[test]
fn pet_behavior_follow_and_protect_return_from_both_sides_and_heights() {
    for owner_managed in [false, true] {
        for status in [PetStatus::Follow, PetStatus::Protect] {
            for position in [
                Position { x: 250, y: 300 },
                Position { x: 750, y: 300 },
                Position { x: 500, y: 50 },
                Position { x: 500, y: 600 },
            ] {
                let (mut world, key, command) = fixture(status, owner_managed);
                world.combat_enabled = false;
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .pets
                    .get_mut(&PlayerId(101))
                    .unwrap()
                    .position = position;
                let updates = tick(&mut world, command, owner_managed);
                let pet = &world.zones[&key].pets[&PlayerId(101)];
                assert_eq!(pet.position.y, 300);
                assert_eq!((pet.position.x - 500).abs(), 50);
                assert!(
                    updates
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
                );
            }
        }
    }
}

#[test]
fn pet_behavior_follows_at_sixty_and_stops_without_packet_spam() {
    for owner_managed in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Follow, owner_managed);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap()
            .position
            .x = 440;
        let first = tick(&mut world, command.clone(), owner_managed);
        assert!(
            first
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 450);
        let second = tick(&mut world, command, owner_managed);
        assert!(
            !second
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
    }
}

#[test]
fn pet_behavior_protect_returns_at_130_even_with_a_mob_and_recharge() {
    for owner_managed in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Protect, owner_managed);
        let position = Position { x: 370, y: 300 };
        add_mob(&mut world, key, position, 1_000);
        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap();
        pet.position = position;
        pet.recharge = Some(model::PetRecharge {
            skill_id: 56,
            point: 1,
            last_tick_at_ms: 0,
            ticks_completed: 0,
            stop_after_ticks: 10,
        });
        let updates = tick(&mut world, command, owner_managed);
        assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 450);
        assert!(world.zones[&key].pets[&PlayerId(101)].recharge.is_none());
        assert!(
            updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetRechargeStopped { .. }))
        );
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. }))
        );
    }
}

#[test]
fn pet_behavior_protect_does_not_chase_a_mob_beyond_the_master_leash() {
    for owner_managed in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Protect, owner_managed);
        add_mob(&mut world, key, Position { x: 730, y: 300 }, 1_000);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap()
            .position
            .x = 550;
        let updates = tick(&mut world, command, owner_managed);
        assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 550);
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
    }
}

#[test]
fn pet_behavior_attack_mode_is_not_tethered_to_master() {
    for owner_managed in [false, true] {
        let (mut world, key, command) = fixture(PetStatus::Attack, owner_managed);
        world.combat_enabled = false;
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap()
            .position
            .x = 100;
        tick(&mut world, command, owner_managed);
        assert_eq!(world.zones[&key].pets[&PlayerId(101)].position.x, 100);
    }
}

#[test]
fn pet_behavior_dead_and_stunned_pets_cannot_follow() {
    for owner_managed in [false, true] {
        for dead in [false, true] {
            let (mut world, key, command) = fixture(PetStatus::Protect, owner_managed);
            let pet = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .get_mut(&PlayerId(101))
                .unwrap();
            pet.position.x = 100;
            if dead {
                pet.combat.hp = 0;
                pet.last_die_at_ms = 0;
            } else {
                pet.sleep_until_ms = Some(5_000);
            }
            let updates = tick(&mut world, command, owner_managed);
            assert!(
                !updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
            );
        }
    }
}

#[test]
fn pet_behavior_equipment_options_use_reference_ids_without_owner_options() {
    let equipment = vec![ItemStack {
        slot: 5,
        template_id: ItemTemplateId(1771),
        quantity: 1,
        created_at_ms: 0,
        options: [
            (95, 20),
            (96, 16),
            (104, 10),
            (5, 16),
            (19, 7),
            (204, 12),
            (101, 116),
            (160, 50),
            (95, -8),
        ]
        .into_iter()
        .map(|(option_id, param)| ItemOption { option_id, param })
        .collect(),
    }];
    let effects = PetEquipmentEffects::from_equipment(&equipment);
    assert_eq!(effects.hp_leech_percent, 20);
    assert_eq!(effects.mp_leech_percent, 16);
    assert_eq!(effects.mob_hp_leech_percent, 10);
    assert_eq!(effects.critical_damage_percent, 16);
    assert_eq!(effects.mob_damage_percent, 7);
    assert_eq!(effects.boss_damage_percent, 12);
}

#[test]
fn pet_behavior_leech_uses_actual_mob_damage_after_mana_cost_and_publishes_vitals() {
    let (mut world, key, _) = fixture(PetStatus::Attack, false);
    add_mob(&mut world, key, Position { x: 450, y: 300 }, 25);
    world
        .execute(WorldCommand::UpdatePetCombatState {
            master_id: PlayerId(101),
            disciple_charm_active: false,
            equipment_effects: PetEquipmentEffects {
                hp_leech_percent: 20,
                mp_leech_percent: 16,
                mob_hp_leech_percent: 10,
                ..PetEquipmentEffects::default()
            },
        })
        .unwrap();
    let updates = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pet_attack_mob(PlayerId(101), 0, 100)
        .unwrap();
    let pet = &world.zones[&key].pets[&PlayerId(101)];
    let damage = updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PetMobDamaged { damage, .. } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert!((1..=25).contains(&damage));
    assert_eq!(pet.combat.hp, 400 + damage * 20 / 100 + damage * 10 / 100);
    assert_eq!(pet.combat.mp, 490 + damage * 16 / 100);
    assert!(updates.iter().any(|update| matches!(update.event, WorldEvent::PetPointsRecovered { hp, mp, .. } if hp == pet.combat.hp && mp == pet.combat.mp)));
    assert_eq!(world.zones[&key].players[&PlayerId(101)].combat.hp, 400);
}

#[test]
fn pet_behavior_leech_does_not_revive_or_heal_from_zero_damage() {
    let (mut world, key, _) = fixture(PetStatus::Attack, false);
    let pet = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(101))
        .unwrap();
    pet.equipment_effects = PetEquipmentEffects {
        hp_leech_percent: 100,
        mp_leech_percent: 100,
        ..PetEquipmentEffects::default()
    };
    assert!(!pet.recover_attack_vitals(0, true));
    assert!(!pet.recover_attack_vitals(-100, true));
    pet.combat.hp = 0;
    assert!(!pet.recover_attack_vitals(100, true));
    assert_eq!(pet.combat.hp, 0);
}

#[test]
fn pet_behavior_wide_stat_recovery_caps_and_mob_only_leech_are_correct() {
    let (mut world, key, _) = fixture(PetStatus::Attack, false);
    let pet = world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(101))
        .unwrap();
    pet.combat.max_hp = 2_000_000_000_000;
    pet.combat.max_mp = 2_000_000_000_000;
    pet.equipment_effects = PetEquipmentEffects {
        hp_leech_percent: 20,
        mp_leech_percent: 16,
        mob_hp_leech_percent: 10,
        ..PetEquipmentEffects::default()
    };
    assert!(pet.recover_attack_vitals(1_000_000_000_000, false));
    assert_eq!(pet.combat.hp, 200_000_000_400);
    assert_eq!(pet.combat.mp, 160_000_000_500);
    assert!(pet.recover_attack_vitals(i64::MAX, true));
    assert_eq!(pet.combat.hp, 2_000_000_000_000);
    assert_eq!(pet.combat.mp, 2_000_000_000_000);
}

#[test]
fn pet_behavior_removing_equipment_immediately_disables_leech() {
    let (mut world, key, _) = fixture(PetStatus::Attack, false);
    for effects in [
        PetEquipmentEffects {
            hp_leech_percent: 20,
            ..PetEquipmentEffects::default()
        },
        PetEquipmentEffects::default(),
    ] {
        world
            .execute(WorldCommand::UpdatePetCombatState {
                master_id: PlayerId(101),
                disciple_charm_active: false,
                equipment_effects: effects,
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].pets[&PlayerId(101)].equipment_effects,
            effects
        );
    }
    assert!(
        !world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(101))
            .unwrap()
            .recover_attack_vitals(100, true)
    );
}

#[test]
fn pet_behavior_equipment_critical_and_target_damage_bonuses_are_applied_once() {
    let effects = PetEquipmentEffects {
        critical_damage_percent: 16,
        mob_damage_percent: 20,
        boss_damage_percent: 30,
        ..PetEquipmentEffects::default()
    };
    assert_eq!(
        effects.attack_damage(100, false, effects.mob_damage_percent),
        120
    );
    assert_eq!(
        effects.attack_damage(200, true, effects.boss_damage_percent),
        301
    );
}
