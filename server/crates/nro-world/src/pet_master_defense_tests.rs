fn pet_master_defense_fixture(
    status: PetStatus,
    owner_managed: bool,
) -> (World, ZoneKey, Option<WorldCommand>) {
    let (mut world, key) = world_with_registered_pet(status);
    let mut attacker = player(2);
    attacker.position = Position { x: 100, y: 0 };
    attacker.combat.hp = 1_000;
    attacker.combat.max_hp = 1_000;
    attacker.targeting.pk_type = PK_ALL;
    attacker.skills.insert(
        SkillTemplateId(0),
        world.zones[&key].pets[&PlayerId(1)].skills[0]
            .clone()
            .unwrap(),
    );
    attacker.selected_skill = Some(SkillTemplateId(0));
    let mut bystander = player(3);
    bystander.targeting.pk_type = PK_ALL;
    for participant in [attacker, bystander] {
        world
            .execute(WorldCommand::Join {
                player: participant,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
    }
    let owner = &world.zones[&key].players[&PlayerId(1)];
    let command = WorldCommand::UpdateOwnerPet {
        player_id: owner.id,
        session_id: owner.session_id,
        identity: owner.identity.clone(),
        pet_identity: world.zones[&key].pets[&PlayerId(1)].actor_identity(),
    };
    if owner_managed {
        world
            .execute(WorldCommand::EnableOwnerPetUpdates {
                player_id: owner.id,
                session_id: owner.session_id,
                identity: owner.identity.clone(),
            })
            .unwrap();
    }
    (world, key, owner_managed.then_some(command))
}

fn pet_master_defense_tick(world: &mut World, command: Option<WorldCommand>) -> Vec<WorldUpdate> {
    let mut updates = world.advance_time(Duration::from_millis(10));
    if let Some(command) = command {
        updates.extend(world.execute(command).unwrap().updates);
    }
    updates
}

fn pet_master_defense_hit_owner(world: &mut World) {
    world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(2),
            target_id: PlayerId(1),
        })
        .unwrap();
}

fn pet_master_defense_hits_attacker(updates: &[WorldUpdate]) -> bool {
    updates.iter().any(|update| {
        matches!(
            update.event,
            WorldEvent::PetPlayerDamaged {
                master_id: PlayerId(1),
                target_id: PlayerId(2),
                ..
            }
        )
    })
}

#[test]
fn pet_master_defense_reacts_to_real_hits_in_follow_protect_and_attack_modes() {
    for owner_managed in [false, true] {
        for status in [PetStatus::Follow, PetStatus::Protect, PetStatus::Attack] {
            for permission in 0..3 {
                let (mut world, key, command) = pet_master_defense_fixture(status, owner_managed);
                let attacker = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(2))
                    .unwrap();
                if permission != 0 {
                    attacker.targeting.pk_type = PK_PVP;
                    if permission == 1 {
                        attacker.targeting.kill_target = Some(PlayerId(1));
                    } else {
                        attacker.targeting.pvp_opponents.insert(PlayerId(1));
                    }
                }
                pet_master_defense_hit_owner(&mut world);
                let updates = pet_master_defense_tick(&mut world, command);
                assert!(
                    pet_master_defense_hits_attacker(&updates),
                    "status={status:?}, owner_managed={owner_managed}, permission={permission}"
                );
                assert!(world.zones[&key].players[&PlayerId(2)].combat.hp < 1_000);
                assert_eq!(world.zones[&key].players[&PlayerId(3)].combat.hp, 100);
                assert_eq!(world.zones[&key].pets[&PlayerId(1)].status, status);
            }
        }
    }
}

#[test]
fn pet_master_defense_preserves_the_pets_own_retaliation_permission() {
    for owner_managed in [false, true] {
        for status in [PetStatus::Follow, PetStatus::Protect, PetStatus::Attack] {
            let (mut world, key, command) = pet_master_defense_fixture(status, owner_managed);
            let attacker = world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .get_mut(&PlayerId(2))
                .unwrap();
            attacker.targeting.pk_type = PK_PVP;
            attacker.targeting.kill_target = Some(PlayerId(-1));
            world
                .execute(WorldCommand::AttackPlayer {
                    attacker_id: PlayerId(2),
                    target_id: PlayerId(-1),
                })
                .unwrap();
            assert!(pet_master_defense_hits_attacker(&pet_master_defense_tick(
                &mut world, command
            )));
        }
    }
}

#[test]
fn pet_master_defense_follow_does_not_start_fights_or_attack_mobs() {
    for owner_managed in [false, true] {
        let (mut world, key, command) =
            pet_master_defense_fixture(PetStatus::Follow, owner_managed);
        world.zones.get_mut(&key).unwrap().mobs.push(mob(0, 100));
        let updates = pet_master_defense_tick(&mut world, command);
        assert!(!pet_master_defense_hits_attacker(&updates));
        assert_eq!(world.zones[&key].players[&PlayerId(2)].combat.hp, 1_000);
        assert_eq!(world.zones[&key].players[&PlayerId(3)].combat.hp, 100);
        assert_eq!(world.zones[&key].mobs[0].hp, 100);
    }
}

#[test]
fn pet_master_defense_keeps_home_and_fusion_modes_passive() {
    for owner_managed in [false, true] {
        for status in [PetStatus::GoHome, PetStatus::Fusion] {
            let (mut world, key, command) =
                pet_master_defense_fixture(PetStatus::Follow, owner_managed);
            let transition = if status == PetStatus::GoHome {
                WorldCommand::ChangePetStatus {
                    master_id: PlayerId(1),
                    status,
                }
            } else {
                WorldCommand::SetPetFusionWaiting {
                    master_id: PlayerId(1),
                    identity: world.zones[&key].pets[&PlayerId(1)].actor_identity(),
                    session_id: world.zones[&key].players[&PlayerId(1)].session_id,
                }
            };
            world.execute(transition).unwrap();
            pet_master_defense_hit_owner(&mut world);
            let updates = pet_master_defense_tick(&mut world, command);
            assert!(!pet_master_defense_hits_attacker(&updates));
            assert_eq!(world.zones[&key].players[&PlayerId(2)].combat.hp, 1_000);
        }
    }
}

#[test]
fn pet_master_defense_respects_death_control_range_and_revive_protection() {
    for owner_managed in [false, true] {
        for blocked_case in 0..6 {
            let (mut world, key, command) =
                pet_master_defense_fixture(PetStatus::Follow, owner_managed);
            pet_master_defense_hit_owner(&mut world);
            let zone = world.zones.get_mut(&key).unwrap();
            match blocked_case {
                0 => zone.pets.get_mut(&PlayerId(1)).unwrap().combat.hp = 0,
                1 => zone.players.get_mut(&PlayerId(1)).unwrap().combat.hp = 0,
                2 => zone.pets.get_mut(&PlayerId(1)).unwrap().sleep_until_ms = Some(1_000),
                3 => {
                    zone.players
                        .get_mut(&PlayerId(2))
                        .unwrap()
                        .last_revived_at_ms = Some(0)
                }
                4 => zone.players.get_mut(&PlayerId(2)).unwrap().position.x = 1_000,
                5 => zone.players.get_mut(&PlayerId(2)).unwrap().combat.hp = 0,
                _ => unreachable!(),
            }
            let updates = pet_master_defense_tick(&mut world, command);
            assert!(
                !pet_master_defense_hits_attacker(&updates),
                "owner_managed={owner_managed}, blocked_case={blocked_case}"
            );
        }
    }
}

#[test]
fn pet_master_defense_rejected_player_hits_do_not_create_an_enemy() {
    for owner_managed in [false, true] {
        let (mut world, key, command) =
            pet_master_defense_fixture(PetStatus::Follow, owner_managed);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .targeting
            .pk_type = PK_NON;
        assert!(matches!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(2),
                target_id: PlayerId(1),
            }),
            Err(WorldError::PlayerTargetNotAllowed(PlayerId(1)))
        ));
        assert!(
            !world.zones[&key].players[&PlayerId(1)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(2))
        );
        assert!(!pet_master_defense_hits_attacker(&pet_master_defense_tick(
            &mut world, command
        )));
    }
}

#[test]
fn pet_master_defense_reacts_when_the_owner_is_hit_by_splash_damage() {
    for owner_managed in [false, true] {
        let (mut world, key, command) =
            pet_master_defense_fixture(PetStatus::Follow, owner_managed);
        let attacker = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap();
        let mut skill = attacker.skills[&SkillTemplateId(0)].clone();
        skill.spec.template_id = SkillTemplateId(10);
        attacker.skills.insert(SkillTemplateId(10), skill);
        attacker.selected_skill = Some(SkillTemplateId(10));
        attacker.prepare_qckk_at_ms = Some(0);
        world.now_ms = 4_000;
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(2),
                target_id: PlayerId(3),
            })
            .unwrap();
        assert!(world.zones[&key].players[&PlayerId(1)].combat.hp < 100);
        assert!(
            world.zones[&key].players[&PlayerId(1)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(2))
        );
        assert!(pet_master_defense_hits_attacker(&pet_master_defense_tick(
            &mut world, command
        )));
    }
}
