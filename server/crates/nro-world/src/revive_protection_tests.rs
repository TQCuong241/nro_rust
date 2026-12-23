fn revival_protection_fixture() -> (World, ZoneKey) {
    let (mut world, key, _) = pet_master_defense_fixture(PetStatus::Attack, false);
    let skill = world.zones[&key].pets[&PlayerId(1)].skills[0]
        .clone()
        .unwrap();
    let zone = world.zones.get_mut(&key).unwrap();
    let owner = zone.players.get_mut(&PlayerId(1)).unwrap();
    owner.skills.insert(SkillTemplateId(0), skill);
    owner.selected_skill = Some(SkillTemplateId(0));
    owner.targeting.pk_type = PK_ALL;
    owner.targeting.temporary_enemies.insert(PlayerId(2));
    zone.players.get_mut(&PlayerId(2)).unwrap().position.x = 40;
    let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
    disciple.targeting.pk_type = PK_ALL;
    disciple.targeting.temporary_enemies.insert(PlayerId(2));
    let mut nearby_mob = mob(0, 1_000);
    nearby_mob.position = Position { x: 30, y: 0 };
    zone.mobs.push(nearby_mob);
    world
        .execute(WorldCommand::RegisterPet {
            pet: pet(2, PetStatus::Follow, Position { x: 40, y: 0 }),
        })
        .unwrap();
    (world, key)
}

fn revival_protection_learn(world: &mut World, key: ZoneKey, template_id: i16, skill_type: i8) {
    let owner = world
        .zones
        .get_mut(&key)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap();
    let mut skill = owner.skills[&SkillTemplateId(0)].clone();
    skill.spec.template_id = SkillTemplateId(template_id);
    skill.spec.skill_type = skill_type;
    skill.spec.point = 3;
    skill.spec.cooldown_ms = 0;
    owner.skills.insert(SkillTemplateId(template_id), skill);
    owner.selected_skill = Some(SkillTemplateId(template_id));
}

fn revival_protection_cast(template_id: i16, status: i8) -> WorldCommand {
    WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(template_id),
        status,
        target_id: None,
        aim: Some(SpecialSkillAim {
            dir: 1,
            dx: 500,
            dy: 0,
            ..SpecialSkillAim::default()
        }),
        combat_state: PlayerCombatStateUpdate {
            effects: PlayerCombatEffects::default(),
            stamina: 1_000,
            technique: TechniqueBonuses::default(),
            core: TechniqueCore::default(),
            activation_sets: ActivationSetBonuses::default(),
        },
    }
}

#[test]
fn revival_protection_player_commands_start_a_three_second_window() {
    for variant in 0..3 {
        let (mut world, key) = revival_protection_fixture();
        world.now_ms = 10_000;
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .combat
            .hp = 0;
        let command = match variant {
            0 => WorldCommand::RevivePlayer {
                player_id: PlayerId(1),
            },
            1 => WorldCommand::RevivePlayerAt {
                player_id: PlayerId(1),
                hp: 100,
                mp: 100,
            },
            2 => WorldCommand::RevivePlayerIfDead {
                player_id: PlayerId(1),
                full_vitals: true,
            },
            _ => unreachable!(),
        };
        world.execute(command).unwrap();
        let owner = &world.zones[&key].players[&PlayerId(1)];
        assert_eq!(owner.last_revived_at_ms, Some(10_000));
        assert!(owner.revive_protected_at(10_000));
        assert!(owner.revive_protected_at(12_999));
        assert!(!owner.revive_protected_at(13_000));
    }
}

#[test]
fn revival_protection_disciple_revival_restores_full_vitals_and_starts_three_seconds() {
    let (mut world, key) = revival_protection_fixture();
    world.set_combat_enabled(false);
    let mut sync = world.zones[&key].pets[&PlayerId(1)].sync_state();
    sync.combat.hp = 0;
    sync.combat.mp = 0;
    world
        .execute(WorldCommand::SyncPet {
            master_id: PlayerId(1),
            sync,
        })
        .unwrap();
    world.advance_time(Duration::from_millis(30_000));
    let disciple = &world.zones[&key].pets[&PlayerId(1)];
    assert_eq!(disciple.combat.hp, disciple.combat.max_hp);
    assert_eq!(disciple.combat.mp, disciple.combat.max_mp);
    assert_eq!(disciple.last_revived_at_ms, Some(30_000));
    assert!(disciple.revive_protected_at(32_999));
    assert!(!disciple.revive_protected_at(33_000));
}

#[test]
fn revival_protection_blocks_mob_damage_until_exactly_three_seconds() {
    for elapsed in [0, 1_500, 2_999, 3_000] {
        for target_pet in [false, true] {
            let (mut world, key) = revival_protection_fixture();
            let zone = world.zones.get_mut(&key).unwrap();
            zone.players
                .get_mut(&PlayerId(1))
                .unwrap()
                .last_revived_at_ms = Some(0);
            zone.pets.get_mut(&PlayerId(1)).unwrap().last_revived_at_ms = Some(0);
            world.now_ms = elapsed;
            let command = if target_pet {
                WorldCommand::MobAttackPet {
                    mob_index: 0,
                    master_id: PlayerId(1),
                    raw_damage: 20,
                }
            } else {
                WorldCommand::MobAttackPlayer {
                    mob_index: 0,
                    player_id: PlayerId(1),
                    raw_damage: 20,
                }
            };
            world.execute(command).unwrap();
            let hp = if target_pet {
                world.zones[&key].pets[&PlayerId(1)].combat.hp
            } else {
                world.zones[&key].players[&PlayerId(1)].combat.hp
            };
            if elapsed < 3_000 {
                assert_eq!(hp, 100);
            } else {
                assert!(hp < 100);
            }
        }
    }
}

#[test]
fn revival_protection_blocks_boss_damage_for_players_and_disciples() {
    for elapsed in [2_999, 3_000] {
        let (mut world, key) = revival_protection_fixture();
        let owner = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        owner.last_revived_at_ms = Some(0);
        let result =
            injure_world_player_by_boss(owner, 20, true, key.map_id, 0, elapsed, -28).unwrap();
        assert_eq!(result.damage == 0, elapsed < 3_000);

        let (mut world, key) = boss_with_only_visible_pet(0);
        let revived_at = world.now_ms;
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .last_revived_at_ms = Some(revived_at);
        let updates = world.advance_time(Duration::from_millis(elapsed));
        assert!(
            updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPetDamaged { .. }))
        );
        let hp = world.zones[&key].pets[&PlayerId(1)].combat.hp;
        assert_eq!(hp == 100, elapsed < 3_000);
    }
}

#[test]
fn revival_protection_blocks_outgoing_pvp_without_spending_mana() {
    for elapsed in [0, 1_500, 2_999, 3_000] {
        for target_id in [PlayerId(2), PlayerId(-2)] {
            let (mut world, key) = revival_protection_fixture();
            world.now_ms = elapsed;
            world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .get_mut(&PlayerId(1))
                .unwrap()
                .last_revived_at_ms = Some(0);
            let before = world.zones[&key].players[&PlayerId(1)].clone();
            let result = world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id,
            });
            if elapsed < 3_000 {
                assert_eq!(result, Err(WorldError::ReviveProtection));
                assert_eq!(world.zones[&key].players[&PlayerId(1)], before);
            } else {
                assert!(result.is_ok(), "target={target_id:?}: {result:?}");
            }
        }
    }
}

#[test]
fn revival_protection_blocks_incoming_pvp_to_players_and_disciples() {
    for elapsed in [2_999, 3_000] {
        for target_id in [PlayerId(1), PlayerId(-1)] {
            let (mut world, key) = revival_protection_fixture();
            world.now_ms = elapsed;
            let zone = world.zones.get_mut(&key).unwrap();
            zone.players
                .get_mut(&PlayerId(1))
                .unwrap()
                .last_revived_at_ms = Some(0);
            zone.pets.get_mut(&PlayerId(1)).unwrap().last_revived_at_ms = Some(0);
            let result = world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(2),
                target_id,
            });
            if elapsed < 3_000 {
                assert_eq!(result, Err(WorldError::ReviveProtection));
            } else {
                assert!(result.is_ok());
            }
        }
    }
}

#[test]
fn revival_protection_allows_player_and_disciple_pve_during_the_window() {
    let (mut world, key) = revival_protection_fixture();
    let zone = world.zones.get_mut(&key).unwrap();
    zone.players
        .get_mut(&PlayerId(1))
        .unwrap()
        .last_revived_at_ms = Some(0);
    zone.pets.get_mut(&PlayerId(1)).unwrap().last_revived_at_ms = Some(0);
    world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    let hp_after_player = world.zones[&key].mobs[0].hp;
    assert!(hp_after_player < 1_000);
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pet_attack_mob(PlayerId(1), 0, 0)
        .unwrap();
    assert!(world.zones[&key].mobs[0].hp < hp_after_player);
    assert_eq!(
        world.zones[&key].players[&PlayerId(1)].last_revived_at_ms,
        Some(0)
    );
    assert_eq!(
        world.zones[&key].pets[&PlayerId(1)].last_revived_at_ms,
        Some(0)
    );
}

#[test]
fn revival_protection_blocks_disciple_pvp_and_owner_proxy_attacks() {
    for protected_actor in 0..3 {
        let (mut world, key) = revival_protection_fixture();
        let zone = world.zones.get_mut(&key).unwrap();
        match protected_actor {
            0 => zone.pets.get_mut(&PlayerId(1)).unwrap().last_revived_at_ms = Some(0),
            1 => {
                zone.players
                    .get_mut(&PlayerId(1))
                    .unwrap()
                    .last_revived_at_ms = Some(0)
            }
            2 => {
                zone.players
                    .get_mut(&PlayerId(2))
                    .unwrap()
                    .last_revived_at_ms = Some(0)
            }
            _ => unreachable!(),
        }
        assert_eq!(
            zone.pet_attack_player(PlayerId(1), PlayerId(2), 2_999),
            Err(WorldError::ReviveProtection)
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);
        assert!(
            zone.pet_attack_player(PlayerId(1), PlayerId(2), 3_000)
                .is_ok()
        );
    }
}

#[test]
fn revival_protection_auto_retaliation_waits_until_protection_expires() {
    for owner_managed in [false, true] {
        let (mut world, key, command) =
            pet_master_defense_fixture(PetStatus::Follow, owner_managed);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .last_revived_at_ms = Some(0);
        pet_master_defense_hit_owner(&mut world);
        assert!(!pet_master_defense_hits_attacker(&pet_master_defense_tick(
            &mut world,
            command.clone()
        )));
        world.now_ms = 2_990;
        assert!(pet_master_defense_hits_attacker(&pet_master_defense_tick(
            &mut world, command
        )));
    }
}

#[test]
fn revival_protection_solar_flare_cannot_bypass_protection_in_either_direction() {
    for protected_caster in [false, true] {
        let (mut world, key) = revival_protection_fixture();
        revival_protection_learn(&mut world, key, 6, 2);
        let zone = world.zones.get_mut(&key).unwrap();
        if protected_caster {
            zone.players
                .get_mut(&PlayerId(1))
                .unwrap()
                .last_revived_at_ms = Some(0);
        } else {
            zone.players
                .get_mut(&PlayerId(2))
                .unwrap()
                .last_revived_at_ms = Some(0);
            zone.pets.get_mut(&PlayerId(2)).unwrap().last_revived_at_ms = Some(0);
        }
        world.execute(revival_protection_cast(6, 0)).unwrap();
        let zone = &world.zones[&key];
        assert!(zone.players[&PlayerId(2)].blind_until_ms().is_none());
        assert!(zone.pets[&PlayerId(2)].blind_until_ms().is_none());
        assert!(zone.mob_is_blinded(0, 0));
    }
}

#[test]
fn revival_protection_disciple_solar_flare_remains_pve_only() {
    for protected_actor in 0..3 {
        let (mut world, key) = revival_protection_fixture();
        let zone = world.zones.get_mut(&key).unwrap();
        let mut flare = zone.pets[&PlayerId(1)].skills[0].clone().unwrap();
        flare.spec.template_id = SkillTemplateId(6);
        flare.spec.point = 3;
        zone.pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .skills
            .resize(3, None);
        zone.pets.get_mut(&PlayerId(1)).unwrap().skills[2] = Some(flare);
        match protected_actor {
            0 => zone.pets.get_mut(&PlayerId(1)).unwrap().last_revived_at_ms = Some(0),
            1 => {
                zone.players
                    .get_mut(&PlayerId(1))
                    .unwrap()
                    .last_revived_at_ms = Some(0)
            }
            2 => {
                zone.players
                    .get_mut(&PlayerId(2))
                    .unwrap()
                    .last_revived_at_ms = Some(0);
                zone.pets.get_mut(&PlayerId(2)).unwrap().last_revived_at_ms = Some(0);
            }
            _ => unreachable!(),
        }
        assert!(zone.try_pet_solar_flare(PlayerId(1), 0).is_some());
        assert!(zone.players[&PlayerId(2)].blind_until_ms().is_none());
        assert!(zone.pets[&PlayerId(2)].blind_until_ms().is_none());
        assert!(zone.mob_is_blinded(0, 0));
    }
}

#[test]
fn revival_protection_aimed_aoe_can_hit_mobs_but_not_players() {
    let (mut world, key) = revival_protection_fixture();
    revival_protection_learn(&mut world, key, 24, 4);
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .last_revived_at_ms = Some(0);
    world.execute(revival_protection_cast(24, 20)).unwrap();
    world.now_ms = 2_000;
    let response = world.execute(revival_protection_cast(24, 21)).unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
    );
    assert!(
        !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
    );
    assert_eq!(world.zones[&key].players[&PlayerId(2)].combat.hp, 1_000);
    assert_eq!(world.zones[&key].players[&PlayerId(3)].combat.hp, 100);
}

#[test]
fn revival_protection_control_skills_cannot_target_players_or_disciples() {
    for template_id in [18, 22, 23] {
        for target_id in [PlayerId(2), PlayerId(-2)] {
            for protected_caster in [false, true] {
                let (mut world, key) = revival_protection_fixture();
                revival_protection_learn(&mut world, key, template_id, 1);
                let zone = world.zones.get_mut(&key).unwrap();
                if protected_caster {
                    zone.players
                        .get_mut(&PlayerId(1))
                        .unwrap()
                        .last_revived_at_ms = Some(0);
                } else {
                    zone.players
                        .get_mut(&PlayerId(2))
                        .unwrap()
                        .last_revived_at_ms = Some(0);
                    zone.pets.get_mut(&PlayerId(2)).unwrap().last_revived_at_ms = Some(0);
                }
                assert_eq!(
                    world.execute(WorldCommand::AttackPlayer {
                        attacker_id: PlayerId(1),
                        target_id
                    }),
                    Err(WorldError::ReviveProtection)
                );
                assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.mp, 100);
            }
        }
    }
}

#[test]
fn revival_protection_mafuba_ticks_do_not_bypass_invulnerability() {
    let (mut world, key) = revival_protection_fixture();
    let zone = world.zones.get_mut(&key).unwrap();
    let seal = crate::MafubaSeal {
        until_ms: 10_000,
        next_tick_ms: 500,
        damage: 20,
        caster_id: PlayerId(2),
        skill_id: 169,
        type_item: 0,
    };
    let owner = zone.players.get_mut(&PlayerId(1)).unwrap();
    owner.combat.hp = 1_000;
    owner.combat.max_hp = 1_000;
    owner.last_revived_at_ms = Some(0);
    owner.mafuba_seal = Some(seal);
    let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
    disciple.combat.hp = 1_000;
    disciple.combat.max_hp = 1_000;
    disciple.last_revived_at_ms = Some(0);
    disciple.mafuba_seal = Some(seal);
    zone.update_mafuba(2_999);
    assert_eq!(zone.players[&PlayerId(1)].combat.hp, 1_000);
    assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 1_000);
    zone.update_mafuba(3_000);
    assert_eq!(zone.players[&PlayerId(1)].combat.hp, 980);
    assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 980);
    zone.update_mafuba(3_500);
    assert_eq!(zone.players[&PlayerId(1)].combat.hp, 960);
    assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 960);
}

fn revival_protection_mafuba_fixture(protected_caster: bool) -> (World, ZoneKey) {
    let (mut world, key) = revival_protection_fixture();
    world.set_combat_enabled(false);
    revival_protection_learn(&mut world, key, 26, 1);
    let zone = world.zones.get_mut(&key).unwrap();
    let caster = zone.players.get_mut(&PlayerId(1)).unwrap();
    caster.combat.hp = 1_000;
    caster.combat.max_hp = 1_000;
    caster
        .skills
        .get_mut(&SkillTemplateId(26))
        .unwrap()
        .spec
        .point = 2;
    caster.last_revived_at_ms = protected_caster.then_some(0);
    let seal = crate::MafubaSeal {
        until_ms: 10_000,
        next_tick_ms: 500,
        damage: 20,
        caster_id: PlayerId(1),
        skill_id: 169,
        type_item: 0,
    };
    let target = zone.players.get_mut(&PlayerId(2)).unwrap();
    target.combat.hp = 1_000;
    target.combat.max_hp = 1_000;
    target.last_revived_at_ms = (!protected_caster).then_some(0);
    target.mafuba_seal = Some(seal);
    let target_pet = zone.pets.get_mut(&PlayerId(2)).unwrap();
    target_pet.combat.hp = 1_000;
    target_pet.combat.max_hp = 1_000;
    target_pet.last_revived_at_ms = (!protected_caster).then_some(0);
    target_pet.mafuba_seal = Some(seal);
    zone.mob_ai.entry(0).or_default().mafuba_seal = Some(seal);
    (world, key)
}

#[test]
fn revival_protection_mafuba_does_not_catch_up_immune_ticks() {
    for protected_caster in [false, true] {
        for (elapsed, hp) in [(2_999, 1_000), (3_000, 980), (3_500, 960)] {
            let (mut world, key) = revival_protection_mafuba_fixture(protected_caster);
            let zone = world.zones.get_mut(&key).unwrap();
            zone.update_mafuba(elapsed);
            assert_eq!(zone.players[&PlayerId(2)].combat.hp, hp);
            assert_eq!(zone.pets[&PlayerId(2)].combat.hp, hp);
            assert_eq!(zone.mobs[0].hp, 980);
        }
    }
}

#[test]
fn revival_protection_mafuba_uses_the_later_source_or_target_deadline() {
    for (caster_revived, target_revived) in [(0, 700), (700, 0), (700, 1_100)] {
        let (mut world, key) = revival_protection_mafuba_fixture(true);
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .last_revived_at_ms = Some(caster_revived);
        zone.players
            .get_mut(&PlayerId(2))
            .unwrap()
            .last_revived_at_ms = Some(target_revived);
        zone.pets.get_mut(&PlayerId(2)).unwrap().last_revived_at_ms = Some(target_revived);
        let deadline = caster_revived.max(target_revived) + 3_000;
        let first_unprotected_tick = deadline.div_ceil(500) * 500;
        zone.update_mafuba(first_unprotected_tick - 1);
        assert_eq!(zone.players[&PlayerId(2)].combat.hp, 1_000);
        assert_eq!(zone.pets[&PlayerId(2)].combat.hp, 1_000);
        zone.update_mafuba(first_unprotected_tick);
        assert_eq!(zone.players[&PlayerId(2)].combat.hp, 980);
        assert_eq!(zone.pets[&PlayerId(2)].combat.hp, 980);
    }
}

#[test]
fn revival_protection_mafuba_remains_pve_only_when_caster_changes_zones() {
    let (mut world, key) = revival_protection_mafuba_fixture(true);
    world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
    world
        .execute(WorldCommand::ChangeZone {
            player_id: PlayerId(1),
            zone_id: ZoneId(1),
        })
        .unwrap();
    world.advance_time(Duration::from_millis(2_999));
    let zone = &world.zones[&key];
    assert_eq!(zone.players[&PlayerId(2)].combat.hp, 1_000);
    assert_eq!(zone.pets[&PlayerId(2)].combat.hp, 1_000);
    assert_eq!(zone.mobs[0].hp, 980);
    world.advance_time(Duration::from_millis(1));
    let zone = &world.zones[&key];
    assert_eq!(zone.players[&PlayerId(2)].combat.hp, 980);
    assert_eq!(zone.pets[&PlayerId(2)].combat.hp, 980);
}

#[test]
fn revival_protection_is_not_extended_by_changing_zones() {
    let (mut world, key) = revival_protection_fixture();
    world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .last_revived_at_ms = Some(0);
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .pets
        .get_mut(&PlayerId(1))
        .unwrap()
        .last_revived_at_ms = Some(0);
    world.now_ms = 1_500;
    world
        .execute(WorldCommand::ChangeZone {
            player_id: PlayerId(1),
            zone_id: ZoneId(1),
        })
        .unwrap();
    let next_key = ZoneKey {
        map_id: key.map_id,
        zone_id: ZoneId(1),
    };
    let owner = &world.zones[&next_key].players[&PlayerId(1)];
    let disciple = &world.zones[&next_key].pets[&PlayerId(1)];
    assert!(owner.revive_protected_at(2_999));
    assert!(disciple.revive_protected_at(2_999));
    assert!(!owner.revive_protected_at(3_000));
    assert!(!disciple.revive_protected_at(3_000));
}
