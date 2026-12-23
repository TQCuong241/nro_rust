use super::*;
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, ClanId, CombatError, CombatStats, ItemOption,
    ItemTemplateId, MapId, MobTemplateId, PetStatus, PlayerId, Position, SkillTemplateId,
    TechniqueCore, ZoneId, calculate_java_damage,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
#[allow(clippy::module_inception)]
mod tests {
    use super::*;
    use nro_data::ItemTemplate;
    use nro_domain::{ManaUseType, SkillSpec};
    include!("gameplay_restoration_tests.rs");
    include!("equipment_damage_bonus_tests.rs");

    #[test]
    fn invisibility_skin_matches_1024_original_java_clock_vectors() {
        let mut checked = 0;
        for row in include_str!("../testdata/invisibility_timers_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let mut skin = crate::model::InvisibilityState {
                active: fields[5].parse().unwrap(),
                last_attack_at_ms: fields[3].parse().unwrap(),
                last_boss_hit_at_ms: fields[4].parse().unwrap(),
            };
            let wearing = fields[1].parse::<bool>().unwrap() && fields[2].parse::<bool>().unwrap();
            skin.update(wearing, fields[0].parse().unwrap());
            assert_eq!(skin.active, fields[6].parse::<bool>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 1_024);
    }

    #[test]
    fn invisibility_attack_clock_matches_594_original_java_observations() {
        let mut states = HashMap::new();
        let mut checked = 0;
        for row in include_str!("../testdata/invisibility_attacks_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let role = fields[0].parse::<i8>().unwrap();
            let stamina = fields[1].parse::<i16>().unwrap();
            let template_id = fields[2].parse::<i16>().unwrap();
            let phase = fields[3].parse::<u8>().unwrap();
            let skin = states.entry((role, stamina, template_id)).or_insert(
                crate::model::InvisibilityState {
                    active: true,
                    last_attack_at_ms: 1_699_999_980_000,
                    last_boss_hit_at_ms: 0,
                },
            );
            let entered = role != 2 && stamina > 0 && (role != 1 || phase < 2);
            assert_eq!(entered, fields[5].parse::<bool>().unwrap(), "{row}");
            if entered {
                skin.record_skill_attack(SkillTemplateId(template_id), fields[4].parse().unwrap());
            }
            assert_eq!(
                skin.last_attack_at_ms,
                fields[6].parse::<u64>().unwrap(),
                "{row}"
            );
            assert_eq!(skin.active, fields[7].parse::<bool>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 594);
    }

    #[test]
    fn invisibility_player_injury_matches_56_original_java_hit_observations() {
        let mut checked = 0;
        for row in include_str!("../testdata/invisibility_hits_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            if fields[1].parse::<bool>().unwrap() || fields[6].parse::<bool>().unwrap() {
                continue;
            }
            let role = fields[0].parse::<i8>().unwrap();
            let mut victim = player(1);
            victim.invisibility = crate::model::InvisibilityState {
                active: true,
                last_attack_at_ms: 0,
                last_boss_hit_at_ms: 1_699_999_980_000,
            };
            if !fields[5].parse::<bool>().unwrap() {
                victim.combat.hp = 0;
            }
            if fields[2] == "3" {
                victim.technique.dodge_chance = 1_000;
            }
            let damage = fields[3].parse().unwrap();
            let now_ms = fields[4].parse().unwrap();
            let _result = if role == 2 {
                injure_world_player_by_boss(&mut victim, damage, false, MapId(0), 0, now_ms, -1_000)
            } else {
                let source = if role == 1 { -42 } else { 42 };
                injure_world_player(&mut victim, damage, false, MapId(0), 0, now_ms, source)
            };
            assert_eq!(
                victim.invisibility.last_boss_hit_at_ms,
                fields[7].parse::<u64>().unwrap(),
                "{row}"
            );
            assert_eq!(
                victim.is_invisible(),
                fields[8].parse::<bool>().unwrap(),
                "{row}"
            );
            checked += 1;
        }
        assert_eq!(checked, 56);
    }

    #[test]
    fn invisibility_equipment_flag_matches_20_original_java_option_vectors() {
        let mut checked = 0;
        for row in include_str!("../testdata/invisibility_options_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            if fields[0] != "0" {
                continue;
            }
            let equipment = vec![nro_domain::ItemStack {
                slot: 5,
                template_id: ItemTemplateId(1),
                quantity: 1,
                created_at_ms: 0,
                options: vec![ItemOption {
                    option_id: fields[1].parse().unwrap(),
                    param: fields[2].parse().unwrap(),
                }],
            }];
            assert_eq!(
                nro_domain::equipment_wears_invisibility(&equipment),
                fields[3].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                nro_domain::equipment_wears_invisibility(&[]),
                fields[4].parse::<bool>().unwrap(),
                "{row}"
            );
            checked += 1;
        }
        assert_eq!(checked, 20);
    }

    #[test]
    fn invisibility_zone_tick_matches_20_original_java_home_map_vectors() {
        let mut checked = 0;
        for row in include_str!("../testdata/invisibility_maps_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let role = fields[0].parse::<i8>().unwrap();
            if role == 2 || !fields[2].parse::<bool>().unwrap() {
                continue;
            }
            let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
            let zone = world.zones.get_mut(&key).unwrap();
            zone.key.map_id = MapId(fields[1].parse().unwrap());
            zone.players.get_mut(&PlayerId(1)).unwrap().effects =
                PlayerCombatEffects::default().with_wearing_invisibility(true);
            zone.pets
                .get_mut(&PlayerId(1))
                .unwrap()
                .wearing_invisibility = true;
            zone.update(10_000, false, &HashMap::new(), &mut JavaRandom::new(0));
            let invisible = if role == 0 {
                zone.players[&PlayerId(1)].is_invisible()
            } else {
                zone.pets[&PlayerId(1)].is_invisible()
            };
            assert_eq!(invisible, fields[3].parse::<bool>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 20);
    }

    #[test]
    fn invisibility_only_updates_on_skin_tick_and_equipment_sync_keeps_both_clocks() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        world.set_combat_enabled(false);
        world
            .execute(WorldCommand::UpdatePlayerCombatState {
                player_id: PlayerId(1),
                stamina: 1_000,
                effects: PlayerCombatEffects::default().with_wearing_invisibility(true),
            })
            .unwrap();
        world.advance_time(Duration::from_millis(5_000));
        assert!(!world.zones[&key].players[&PlayerId(1)].is_invisible());
        world.advance_time(Duration::from_millis(1));
        assert!(world.zones[&key].players[&PlayerId(1)].is_invisible());
        assert!(!world.zones[&key].pets[&PlayerId(1)].is_invisible());
        let skin = crate::model::InvisibilityState {
            active: true,
            last_attack_at_ms: 5_001,
            last_boss_hit_at_ms: 4_001,
        };
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players.get_mut(&PlayerId(1)).unwrap().invisibility = skin;
        zone.pets.get_mut(&PlayerId(1)).unwrap().invisibility = skin;
        zone.update_skill_effects(5_001);
        assert_eq!(zone.players[&PlayerId(1)].invisibility, skin);
        assert_eq!(zone.pets[&PlayerId(1)].invisibility, skin);
        let mut sync = zone.pets[&PlayerId(1)].sync_state();
        sync.wearing_invisibility = true;
        sync.combat.max_hp += 1;
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        world
            .execute(WorldCommand::UpdatePlayerCombatState {
                player_id: PlayerId(1),
                stamina: 1_000,
                effects: PlayerCombatEffects::default(),
            })
            .unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].invisibility, skin);
        assert_eq!(world.zones[&key].pets[&PlayerId(1)].invisibility, skin);
        assert!(
            world.zones[&key].pets[&PlayerId(1)]
                .sync_state()
                .wearing_invisibility
        );
        world.advance_time(Duration::from_millis(1));
        assert!(!world.zones[&key].players[&PlayerId(1)].is_invisible());
        assert!(!world.zones[&key].pets[&PlayerId(1)].is_invisible());
        let detached = world
            .zones
            .get_mut(&key)
            .unwrap()
            .leave_pet(PlayerId(1))
            .unwrap();
        world.detached_pets.insert(PlayerId(1), detached);
        let before = world.detached_pets[&PlayerId(1)].invisibility;
        let mut sync = world.detached_pets[&PlayerId(1)].sync_state();
        sync.wearing_invisibility = false;
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        assert_eq!(world.detached_pets[&PlayerId(1)].invisibility, before);
        assert!(!world.detached_pets[&PlayerId(1)].wearing_invisibility);
    }

    #[test]
    fn invisibility_attack_preparation_release_and_rejections_cover_all_four_target_routes() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for template_id in [10, 11] {
            for target_route in 0..4 {
                let mut world = World::new();
                world
                    .add_zone(Zone::with_content(
                        key.map_id,
                        key.zone_id,
                        10,
                        vec![mob(0, 100_000)],
                    ))
                    .unwrap();
                let mut caster = player(1);
                caster.targeting.pk_type = PK_ALL;
                caster.invisibility = crate::model::InvisibilityState {
                    active: true,
                    last_attack_at_ms: 1_000,
                    last_boss_hit_at_ms: 0,
                };
                caster.learn_skill(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(template_id),
                        skill_id: template_id,
                        point: 1,
                        skill_type: 1,
                        damage_percent: 1,
                        mana_use: 1,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 1_000,
                    },
                    None,
                ));
                caster.selected_skill = Some(SkillTemplateId(template_id));
                let mut victim = player(2);
                victim.combat.hp = 100_000;
                victim.combat.max_hp = 100_000;
                for joined in [caster, victim] {
                    world
                        .execute(WorldCommand::Join {
                            player: joined,
                            map_id: key.map_id,
                            preferred_zone: Some(key.zone_id),
                        })
                        .unwrap();
                }
                let mut definition = boss_definition(-28);
                definition.phases.truncate(1);
                definition.phases[0].max_hp = 100_000;
                definition.phases[0].start_chat.clear();
                world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                        position: Some(Position::default()),
                    })
                    .unwrap();
                world
                    .execute(WorldCommand::RegisterPet {
                        pet: pet(2, PetStatus::Follow, Position::default()),
                    })
                    .unwrap();
                let command = || {
                    if target_route == 0 {
                        WorldCommand::AttackMob {
                            player_id: PlayerId(1),
                            mob_index: 0,
                        }
                    } else {
                        WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(match target_route {
                                1 => 2,
                                2 => -28,
                                _ => -2,
                            }),
                        }
                    }
                };
                world.now_ms = 20_000;
                let prepared = world.execute(command()).unwrap();
                assert!(
                    prepared
                        .updates
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::SkillCharging { .. }))
                );
                assert_eq!(
                    world.zones[&key].players[&PlayerId(1)]
                        .invisibility
                        .last_attack_at_ms,
                    20_000
                );
                assert!(world.zones[&key].players[&PlayerId(1)].is_invisible());
                world.now_ms += 1;
                assert_eq!(world.execute(command()), Err(WorldError::SkillCharging));
                assert_eq!(
                    world.zones[&key].players[&PlayerId(1)]
                        .invisibility
                        .last_attack_at_ms,
                    20_000
                );
                world.now_ms = if template_id == 10 { 24_000 } else { 23_000 };
                world.execute(command()).unwrap();
                let released_at_ms = world.now_ms;
                assert_eq!(
                    world.zones[&key].players[&PlayerId(1)]
                        .invisibility
                        .last_attack_at_ms,
                    released_at_ms
                );
                assert!(world.zones[&key].players[&PlayerId(1)].is_invisible());
                world.now_ms += 1;
                assert!(world.execute(command()).is_err());
                assert_eq!(
                    world.zones[&key].players[&PlayerId(1)]
                        .invisibility
                        .last_attack_at_ms,
                    released_at_ms
                );
            }
        }
    }

    #[test]
    fn invisibility_pet_accepted_attack_stamps_clock_but_cooldown_does_not() {
        for template_id in [0, 1, 2, 3, 4, 5, 9, 17, 20] {
            let (mut world, key) = world_with_combat_pet(false);
            let zone = world.zones.get_mut(&key).unwrap();
            zone.mobs[0].hp = 100_000;
            zone.mobs[0].max_hp = 100_000;
            let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
            disciple.wearing_invisibility = true;
            disciple.invisibility.active = true;
            disciple.skills[0].as_mut().unwrap().spec.template_id = SkillTemplateId(template_id);
            zone.pet_attack_mob(PlayerId(1), 0, 20_000).unwrap();
            assert_eq!(
                zone.pets[&PlayerId(1)].invisibility.last_attack_at_ms,
                20_000,
                "template={template_id}"
            );
            assert!(zone.pets[&PlayerId(1)].is_invisible());
            assert!(matches!(
                zone.pet_attack_mob(PlayerId(1), 0, 20_001),
                Err(WorldError::Combat(CombatError::Cooldown { .. }))
            ));
            assert_eq!(
                zone.pets[&PlayerId(1)].invisibility.last_attack_at_ms,
                20_000
            );
            zone.update_skill_effects(20_001);
            assert!(zone.pets[&PlayerId(1)].is_invisible());
            zone.update(20_001, false, &HashMap::new(), &mut JavaRandom::new(0));
            assert!(!zone.pets[&PlayerId(1)].is_invisible());
        }
    }

    #[test]
    fn invisibility_boss_hit_is_explicit_and_runs_before_dodge_even_for_zero_damage() {
        let mut world = world_with_boss_skill(0, 1, 1_000);
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let zone = world.zones.get_mut(&key).unwrap();
        let victim = zone.players.get_mut(&PlayerId(1)).unwrap();
        victim.invisibility.active = true;
        victim.technique.dodge_chance = 1_000;
        zone.bosses
            .get_mut(&-28)
            .unwrap()
            .target_cache
            .last_target_at_ms = 5_000;
        let updates = zone.update_bosses(10_000, &mut Vec::new(), true, &mut world.random);
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged { damage: 0, .. }
        )));
        assert!(!zone.players[&PlayerId(1)].is_invisible());
        assert_eq!(
            zone.players[&PlayerId(1)].invisibility.last_boss_hit_at_ms,
            10_000
        );
        for source in [-1_000, 1_000] {
            let mut victim = player(1);
            victim.invisibility.active = true;
            injure_world_player(&mut victim, 0, false, MapId(0), 0, 20_000, source).unwrap();
            assert!(victim.is_invisible());
            assert_eq!(victim.invisibility.last_boss_hit_at_ms, 0);
            injure_world_player_by_boss(
                &mut victim,
                0,
                false,
                MapId(0),
                0,
                20_000,
                i32::try_from(source).unwrap(),
            )
            .unwrap();
            assert!(!victim.is_invisible());
            assert_eq!(victim.invisibility.last_boss_hit_at_ms, 20_000);
        }
    }

    #[test]
    fn invisibility_map_transfer_keeps_player_and_pet_skin_clocks() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        let skin = crate::model::InvisibilityState {
            active: true,
            last_attack_at_ms: 123,
            last_boss_hit_at_ms: 456,
        };
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players.get_mut(&PlayerId(1)).unwrap().invisibility = skin;
        zone.pets.get_mut(&PlayerId(1)).unwrap().invisibility = skin;
        world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: MapId(1),
                position: Position::default(),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let destination = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        assert_eq!(
            world.zones[&destination].players[&PlayerId(1)].invisibility,
            skin
        );
        assert_eq!(
            world.zones[&destination].pets[&PlayerId(1)].invisibility,
            skin
        );
    }

    #[test]
    fn invisibility_rejected_casts_and_support_casts_do_not_reset_attack_clock() {
        let (mut world, key) = world_with_combat_pet(false);
        world.now_ms = 20_000;
        let zone = world.zones.get_mut(&key).unwrap();
        let caster = zone.players.get_mut(&PlayerId(1)).unwrap();
        caster.invisibility = crate::model::InvisibilityState {
            active: true,
            last_attack_at_ms: 123,
            last_boss_hit_at_ms: 456,
        };
        for (template_id, skill_type) in [(0, 1), (6, 2)] {
            caster.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(template_id),
                    skill_id: template_id,
                    point: 1,
                    skill_type,
                    damage_percent: 100,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 1_000,
                },
                None,
            ));
        }
        caster.selected_skill = Some(SkillTemplateId(0));
        caster.combat.mp = 0;
        let attack = || WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        };
        assert!(matches!(
            world.execute(attack()),
            Err(WorldError::Combat(CombatError::InsufficientMana { .. }))
        ));
        let caster = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        caster.combat.mp = 100;
        caster.stamina = 0;
        assert_eq!(world.execute(attack()), Err(WorldError::StaminaExhausted));
        let caster = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        caster.stamina = 1_000;
        caster.position.x = 1_001;
        assert_eq!(world.execute(attack()), Err(WorldError::TargetOutOfRange));
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(6),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default().with_wearing_invisibility(true),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::default(),
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)].invisibility,
            crate::model::InvisibilityState {
                active: true,
                last_attack_at_ms: 123,
                last_boss_hit_at_ms: 456,
            }
        );
    }

    #[test]
    fn invisibility_skin_still_updates_after_death_without_changing_its_clocks() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        world.set_combat_enabled(false);
        let zone = world.zones.get_mut(&key).unwrap();
        let caster = zone.players.get_mut(&PlayerId(1)).unwrap();
        caster.effects = PlayerCombatEffects::default().with_wearing_invisibility(true);
        caster.combat.hp = 0;
        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        disciple.wearing_invisibility = true;
        disciple.combat.hp = 0;
        world.advance_time(Duration::from_millis(5_001));
        assert!(world.zones[&key].players[&PlayerId(1)].is_invisible());
        assert!(world.zones[&key].pets[&PlayerId(1)].is_invisible());
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)]
                .invisibility
                .last_attack_at_ms,
            0
        );
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)]
                .invisibility
                .last_boss_hit_at_ms,
            0
        );
    }

    fn player(id: i64) -> WorldPlayer {
        WorldPlayer::new(
            PlayerId(id),
            Position::default(),
            CombatStats {
                hp: 100,
                max_hp: 100,
                mp: 100,
                max_mp: 100,
                attack: 10,
                defense: 0,
                critical_percent: 0,
            },
        )
    }

    #[test]
    fn skill_channel_validation_respects_world_stun_and_death() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        let validate = || WorldCommand::ValidateSkillChannel {
            player_id: PlayerId(1),
        };
        assert!(world.execute(validate()).is_ok());
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .blinded_until_ms = Some(world.now_ms + 1_000);
        assert_eq!(world.execute(validate()), Err(WorldError::PlayerStunned));
        assert_eq!(
            world.execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 12_000, y: 100 },
            }),
            Err(WorldError::PlayerStunned)
        );
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].position,
            Position::default()
        );
        world.advance_time(Duration::from_millis(1_000));
        assert_eq!(world.execute(validate()), Err(WorldError::PlayerStunned));
        world.advance_time(Duration::from_millis(1));
        assert!(world.execute(validate()).is_ok());
        assert!(
            world
                .execute(WorldCommand::Move {
                    player_id: PlayerId(1),
                    position: Position { x: 12_000, y: 100 },
                })
                .is_ok()
        );
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].position.x,
            12_000
        );
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .combat
            .hp = 0;
        assert_eq!(
            world.execute(validate()),
            Err(WorldError::PlayerDead(PlayerId(1)))
        );
    }

    #[test]
    fn healing_notifies_observers_without_leaking_private_mp() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        let mut healer = player(1);
        healer.combat.hp = 40;
        healer.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(7),
                skill_id: 7,
                point: 1,
                skill_type: 2,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            None,
        ));
        let mut ally = player(2);
        ally.combat.hp = 20;
        ally.combat.mp = 30;
        for participant in [healer, ally, player(3)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }

        let healed = world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(7),
                status: 0,
                target_id: Some(PlayerId(2)),
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 100,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::default(),
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        assert!(healed.updates.iter().any(|update| matches!(
            update,
            WorldUpdate {
                recipients,
                event: WorldEvent::PlayerHealAnimation {
                    caster_id: PlayerId(1), target_id: PlayerId(2), skill_id: 7, ..
                },
            } if recipients.len() == 3 && recipients.contains(&PlayerId(3))
        )));
        assert!(healed.updates.iter().any(|update| matches!(
            update,
            WorldUpdate {
                recipients,
                event: WorldEvent::PlayerHpObserved {
                    player_id: PlayerId(2), hp: 70, max_hp: 100, ..
                },
            } if recipients.len() == 2 && recipients.contains(&PlayerId(1)) && recipients.contains(&PlayerId(3))
        )));
        assert!(healed.updates.iter().any(|update| matches!(
            update,
            WorldUpdate {
                recipients,
                event: WorldEvent::PlayerHpObserved {
                    player_id: PlayerId(1), hp: 90, max_hp: 100, ..
                },
            } if recipients.len() == 2 && recipients.contains(&PlayerId(2)) && recipients.contains(&PlayerId(3))
        )));
        assert!(
            healed
                .updates
                .iter()
                .filter(|update| matches!(update.event, WorldEvent::PlayerVitalsChanged { .. }))
                .all(|update| update.recipients.len() == 1)
        );
    }

    #[test]
    fn black_ball_maps_start_with_the_matching_static_ball() {
        let templates = HashMap::new();
        for map_id in 85_i16..=91 {
            let items = java_static_map_items(MapId(map_id), &templates);
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].template_id, ItemTemplateId(map_id + 287));
            assert_eq!(items[0].quantity, 1);
            assert_eq!(items[0].owner, None);
            assert!(items[0].position.x > 0 && items[0].position.y > 0);
        }
    }

    fn fighter(id: i64, attack: i64) -> WorldPlayer {
        let mut player = player(id);
        player.combat.attack = attack;
        player.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(0),
                skill_id: 0,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        player.selected_skill = Some(SkillTemplateId(0));
        player
    }

    #[test]
    fn technique_core_and_critical_affix_stack_on_outgoing_damage() {
        let mut player = player(1);
        player.technique_core = TechniqueCore::Truth;
        player.technique.critical_damage_percent = 25;

        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(1), 100, false, 0),
            250
        );
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(1), 100, true, 0),
            256
        );
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(3), 100, true, 0),
            102
        );
    }

    #[test]
    fn activation_critical_damage_stacks_with_fragment_critical_damage() {
        let mut player = player(1);
        player.activation_sets.critical_damage_percent = 20;
        player.technique.critical_damage_percent = 30;

        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(0), 200, true, 0),
            247
        );
    }

    #[test]
    fn timed_item_combat_effects_apply_java_reductions_and_critical_food() {
        let mut normal = player(1);
        normal.combat.hp = 1_000;
        normal.combat.max_hp = 1_000;
        normal.combat.defense = 100;
        normal.effects = normal.effects.with_cell_armor(true, false);
        let result = injure_world_player(&mut normal, 300, false, MapId(0), 0, 1, 2).unwrap();
        assert_eq!(
            result.damage, 100,
            "defense is applied before the 50% armor cut"
        );

        let mut super_armor = player(2);
        super_armor.combat.hp = 1_000;
        super_armor.combat.max_hp = 1_000;
        super_armor.combat.defense = 100;
        super_armor.effects = super_armor.effects.with_cell_armor(true, true);
        let result = injure_world_player(&mut super_armor, 300, false, MapId(0), 0, 1, 3).unwrap();
        assert_eq!(
            result.damage, 80,
            "super armor keeps 40% post-defense damage"
        );

        let mut critical_food = player(3);
        critical_food.effects = critical_food.effects.with_critical_meal(true);
        assert_eq!(
            apply_outgoing_technique_damage(&critical_food, SkillTemplateId(0), 200, true, 0),
            210
        );
    }

    #[test]
    fn fragment_reduction_and_rebirth_cooldown_apply_in_live_world_state() {
        let mut player = player(1);
        player.technique.damage_reduction_percent = 20;
        let hit = injure_world_player(&mut player, 50, false, MapId(0), 0, 1_000, 2).unwrap();
        assert_eq!((hit.damage, hit.hp_remaining), (49, 51));

        let skill = ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 6,
                point: 1,
                skill_type: 3,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            Some(0),
        );
        assert!(matches!(
            ensure_player_skill_ready(&player, &skill, 750),
            Err(CombatError::Cooldown { .. })
        ));
        player.technique_core = TechniqueCore::Rebirth;
        assert_eq!(ensure_player_skill_ready(&player, &skill, 750), Ok(1));
    }

    fn mob(index: i16, hp: i64) -> MobState {
        MobState {
            index,
            template_id: MobTemplateId(0),
            mob_type: 0,
            hp,
            max_hp: hp,
            alive: true,
            level: 1,
            elite_level: 0,
            damage_percent: 5,
            potential_percent: 50,
            max_potential: hp / 2,
            position: Position::default(),
            respawn_at_ms: None,
        }
    }

    fn ordinary_mob(index: i16, hp: i64) -> MobState {
        MobState {
            template_id: MobTemplateId(1),
            ..mob(index, hp)
        }
    }

    fn auto_attacking_mob(index: i16, hp: i64) -> MobState {
        let mut mob = mob(index, hp);
        mob.template_id = MobTemplateId(19);
        mob.mob_type = 1;
        mob
    }

    #[test]
    fn configure_zone_mobs_only_resets_the_requested_instance_zone() {
        let mut world = World::new();
        let configured_zone = ZoneKey {
            map_id: MapId(53),
            zone_id: ZoneId(1),
        };
        let untouched_zone = ZoneKey {
            map_id: MapId(53),
            zone_id: ZoneId(2),
        };
        let mut configured_mob = mob(0, 100);
        configured_mob.hp = 0;
        configured_mob.alive = false;
        configured_mob.respawn_at_ms = Some(5_000);
        let untouched_mob = mob(0, 200);
        world
            .add_zone(Zone::with_content(
                configured_zone.map_id,
                configured_zone.zone_id,
                10,
                vec![configured_mob],
            ))
            .unwrap();
        world
            .add_zone(Zone::with_content(
                untouched_zone.map_id,
                untouched_zone.zone_id,
                10,
                vec![untouched_mob],
            ))
            .unwrap();

        let response = world
            .execute(WorldCommand::ConfigureZoneMobs {
                zone: configured_zone,
                configurations: vec![WorldMobConfiguration {
                    index: 0,
                    max_hp: 12_345,
                    level: 42,
                    elite_level: 1,
                    damage_percent: 77,
                    potential_percent: 88,
                }],
            })
            .unwrap();

        let configured = &world.zones[&configured_zone].mobs[0];
        assert_eq!((configured.hp, configured.max_hp), (12_345, 12_345));
        assert!(configured.alive);
        assert_eq!(configured.respawn_at_ms, None);
        assert_eq!(configured.level, 42);
        assert_eq!(configured.elite_level, 1);
        assert_eq!(configured.damage_percent, 77);
        assert_eq!(configured.potential_percent, 88);
        assert_eq!(world.zones[&configured_zone].dead_mobs_count, 0);
        assert_eq!(world.zones[&untouched_zone].mobs[0], untouched_mob);
        assert_eq!(response.updates.len(), 1);
    }

    fn boss_definition(id: i32) -> WorldBossDefinition {
        WorldBossDefinition {
            id,
            canonical_id: Some(id),
            notify_disabled: false,
            zone_01_spawn_disabled: false,
            phases: vec![
                WorldBossPhase {
                    name: "Boss phase one".to_owned(),
                    gender: 0,
                    head: 10,
                    body: 11,
                    leg: 12,
                    flag_bag: -1,
                    aura: -1,
                    effect_front: -1,
                    flag: 0,
                    attack: 10,
                    max_hp: 10,
                    max_mp: 100,
                    defense: 0,
                    map_id: MapId(0),
                    candidate_map_ids: vec![MapId(0)],
                    respawn_delay_ms: 0,
                    lifetime_ms: Some(DEFAULT_BOSS_LIFETIME_MS),
                    skill_id: 4,
                    attack_cooldown_ms: 100,
                    skills: Vec::new(),
                    start_chat: vec!["|-1|Ready".to_owned()],
                    middle_chat: vec!["|-1|Fight".to_owned()],
                    end_chat: vec!["|-1|Defeated".to_owned()],
                    appear_type: WorldBossAppearType::Default,
                    companion_ids: Vec::new(),
                },
                WorldBossPhase {
                    name: "Boss phase two".to_owned(),
                    gender: 1,
                    head: 20,
                    body: 21,
                    leg: 22,
                    flag_bag: 83,
                    aura: 7,
                    effect_front: 2,
                    flag: 1,
                    attack: 20,
                    max_hp: 20,
                    max_mp: 100,
                    defense: 0,
                    map_id: MapId(0),
                    candidate_map_ids: vec![MapId(0)],
                    respawn_delay_ms: 1_000,
                    lifetime_ms: Some(DEFAULT_BOSS_LIFETIME_MS),
                    skill_id: 5,
                    attack_cooldown_ms: 200,
                    skills: Vec::new(),
                    start_chat: vec!["|-1|Again".to_owned()],
                    middle_chat: Vec::new(),
                    end_chat: Vec::new(),
                    appear_type: WorldBossAppearType::Default,
                    companion_ids: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn solar_flare_stuns_hostile_boss_and_pet_but_skips_immune_and_waiting_targets() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.targeting.pk_type = model::PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 106,
                point: 1,
                skill_type: 3,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        let mut immune_player = player(2);
        immune_player.activation_sets.solar_flare_immune = true;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![mob(0, 100)],
            ))
            .unwrap();
        for participant in [caster, immune_player, player(3), player(4)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(3, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        let mut immune_pet = pet(4, PetStatus::Attack, Position::default());
        immune_pet.activation_sets.solar_flare_immune = true;
        world
            .execute(WorldCommand::RegisterPet { pet: immune_pet })
            .unwrap();
        for boss_id in [-28, -29] {
            world
                .execute(WorldCommand::RegisterBoss {
                    definition: boss_definition(boss_id),
                })
                .unwrap();
            world
                .execute(WorldCommand::SpawnBoss {
                    boss_id,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                    position: Some(Position::default()),
                })
                .unwrap();
        }
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-29)
            .unwrap()
            .state = BossState::Waiting;

        let response = world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(6),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        let affected = response
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::SolarFlare {
                    affected_players, ..
                } => Some(affected_players),
                _ => None,
            })
            .unwrap();
        let source = include_str!("../testdata/owner_solar_flare_mixed_java_points.tsv")
            .lines()
            .nth(3)
            .unwrap()
            .split('\t')
            .collect::<Vec<_>>();
        assert_eq!(&source[..4], &["2", "mixed-join", "1", "0"]);
        let original_targets = source[5]
            .split(',')
            .map(|identity| PlayerId(identity.parse().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(affected, &original_targets);
        for target_id in affected {
            assert!(response.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectApplied { player_id, effect_id: 40, .. } if player_id == *target_id
            )));
        }
        let zone = world.zones.get_mut(&zone_key).unwrap();
        assert!(!zone.players[&PlayerId(2)].is_blinded(0));
        assert!(
            zone.pets[&PlayerId(3)]
                .blinded_until_ms
                .is_some_and(|until| until == 3_000)
        );
        assert_eq!(zone.pets[&PlayerId(4)].blinded_until_ms, None);
        assert_eq!(zone.bosses[&-28].blinded_until_ms, Some(3_000));
        assert_eq!(zone.bosses[&-29].blinded_until_ms, None);
        assert_eq!(
            zone.pet_attack_mob(PlayerId(3), 0, 2_999),
            Err(WorldError::PlayerStunned)
        );
        assert!(
            zone.update_bosses(2_999, &mut Vec::new(), true, &mut world.random)
                .iter()
                .all(|update| {
                    !matches!(
                        update.event,
                        WorldEvent::BossPlayerDamaged { boss_id: -28, .. }
                    )
                })
        );
        assert!(
            zone.update_bosses(3_000, &mut Vec::new(), true, &mut world.random)
                .iter()
                .all(|update| {
                    !matches!(
                        update.event,
                        WorldEvent::BossPlayerDamaged { boss_id: -28, .. }
                    )
                })
        );
        let source_target =
            include_str!("../testdata/owner_solar_flare_mixed_boss_targets_java.tsv")
                .lines()
                .nth(3)
                .unwrap()
                .split('\t')
                .collect::<Vec<_>>();
        assert_eq!(&source_target[..4], &["2", "mixed-join", "1", "0"]);
        assert_eq!(source_target[7], "true");
        let original_pet = PlayerId(source_target[6].parse().unwrap());
        let resumed_targets = zone
            .update_bosses(3_001, &mut Vec::new(), true, &mut world.random)
            .into_iter()
            .filter_map(|update| match update.event {
                WorldEvent::BossPlayerDamaged {
                    boss_id: -28,
                    target_id,
                    ..
                } => Some(target_id),
                WorldEvent::BossPetDamaged {
                    boss_id: -28,
                    pet_id,
                    ..
                } => Some(pet_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(resumed_targets, vec![original_pet]);
        let cleared = zone.update_skill_effects(3_001);
        for target_id in [PlayerId(-28), PlayerId(-3), PlayerId(3), PlayerId(4)] {
            assert!(cleared.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved { player_id, effect_id: 40, .. } if player_id == target_id
            )));
        }
        assert_eq!(zone.bosses[&-28].blinded_until_ms, None);
        assert_eq!(zone.pets[&PlayerId(3)].blinded_until_ms, None);
        assert!(
            !zone
                .update_skill_effects(3_002)
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 40, .. }
                ))
        );
    }

    fn world_with_defender(effects: PlayerCombatEffects, hp: i64) -> World {
        let mut regular = mob(0, 100);
        regular.elite_level = 0;
        let mut elite = mob(1, 100);
        elite.elite_level = 1;
        let mut defender = player(1);
        defender.combat.hp = hp;
        defender.combat.defense = 0;
        defender.effects = effects;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![regular, elite],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: defender,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
    }

    fn item_template(id: i16, item_type: i8) -> ItemTemplate {
        ItemTemplate {
            id: ItemTemplateId(id),
            name: format!("item {id}"),
            item_type,
            gender: 3,
            description: String::new(),
            level: 0,
            power_required: 0,
            icon_id: 0,
            part: -1,
            is_up_to_up: true,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        }
    }

    fn drop_map_item(
        world: &mut World,
        zone: ZoneKey,
        template_id: i16,
        owner: PlayerId,
    ) -> WorldResponse {
        world
            .execute(WorldCommand::DropMapItem {
                zone,
                template_id: ItemTemplateId(template_id),
                quantity: 1,
                position: Position { x: 50, y: 80 },
                owner: Some(owner),
                options: Vec::new(),
            })
            .unwrap()
    }

    #[test]
    fn zone_owns_player_movement() {
        let mut zone = Zone::new(MapId(1), ZoneId(0));
        zone.join(player(1)).unwrap();
        zone.move_player(PlayerId(1), Position { x: 50, y: 80 })
            .unwrap();
        assert_eq!(zone.player_count(), 1);
        assert_eq!(
            zone.leave(PlayerId(1)).unwrap().position,
            Position { x: 50, y: 80 }
        );
    }

    #[test]
    fn update_combat_replaces_live_world_stats_after_equipment_change() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        let equipped_combat = CombatStats {
            hp: 130,
            max_hp: 250,
            mp: 115,
            max_mp: 180,
            attack: 77,
            defense: 23,
            critical_percent: 12,
        };
        let response = world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat: equipped_combat.clone(),
            })
            .unwrap();

        assert_eq!(response.location, Some(zone_key));
        assert!(response.updates.is_empty());
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].combat,
            equipped_combat
        );
    }

    #[test]
    fn map_item_owner_publication_pick_and_expiry_match_java_timers() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                Vec::new(),
            ))
            .unwrap();
        world.register_item_template(item_template(18, 12));
        world.register_item_template(item_template(460, 27));
        for player_id in [1, 2] {
            world
                .execute(WorldCommand::Join {
                    player: player(player_id),
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }

        let dropped = drop_map_item(&mut world, zone_key, 18, PlayerId(1));
        assert_eq!(dropped.map_items[0].id, 0);
        assert!(matches!(
            world.execute(WorldCommand::InspectMapItem {
                player_id: PlayerId(2),
                item_id: 0,
            }),
            Err(WorldError::MapItemOwnedByAnotherPlayer(0))
        ));

        assert!(world.advance_time(Duration::from_secs(45)).is_empty());
        let inspected = world
            .execute(WorldCommand::InspectMapItem {
                player_id: PlayerId(2),
                item_id: 0,
            })
            .unwrap();
        assert_eq!(inspected.map_items[0].owner, None);
        let picked = world
            .execute(WorldCommand::PickMapItem {
                player_id: PlayerId(2),
                item_id: 0,
            })
            .unwrap();
        assert!(matches!(
            picked.updates[0].event,
            WorldEvent::MapItemPicked {
                player_id: PlayerId(2),
                ..
            }
        ));
        assert!(
            world
                .execute(WorldCommand::ListMapItems {
                    player_id: PlayerId(1),
                })
                .unwrap()
                .map_items
                .is_empty()
        );

        drop_map_item(&mut world, zone_key, 18, PlayerId(1));
        let updates = world.advance_time(Duration::from_secs(50));
        assert!(matches!(
            updates[0].event,
            WorldEvent::MapItemDisappeared { item_id: 1, .. }
        ));

        drop_map_item(&mut world, zone_key, 460, PlayerId(123_456_789));
        let updates = world.advance_time(Duration::from_secs(5));
        assert!(matches!(
            updates[0].event,
            WorldEvent::MapItemDisappeared { item_id: 2, .. }
        ));
    }

    #[test]
    fn satellite_items_heal_enable_progression_and_enforce_the_java_zone_limit() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![mob(0, 10_000)],
            ))
            .unwrap();
        for template_id in 342..=345 {
            world.register_item_template(item_template(template_id, 22));
        }
        let mut owner = fighter(1, 10);
        owner.combat.hp = 50;
        owner.combat.mp = 50;
        world
            .execute(WorldCommand::Join {
                player: owner,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        for template_id in [342_i16, 343, 345] {
            world
                .execute(WorldCommand::PlaceSatellite {
                    player_id: PlayerId(1),
                    template_id: ItemTemplateId(template_id),
                    options: Vec::new(),
                })
                .unwrap();
        }
        assert!(matches!(
            world.execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(344),
                options: Vec::new(),
            }),
            Err(WorldError::SatelliteLimitReached(key)) if key == zone_key
        ));
        assert!(matches!(
            world.execute(WorldCommand::PickMapItem {
                player_id: PlayerId(1),
                item_id: 0,
            }),
            Err(WorldError::MapItemUnpickable(0))
        ));

        let updates = world.advance_time(Duration::from_millis(1));
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::SatelliteVitalsRestored {
                player_id: PlayerId(1),
                hp: 60,
                mp: 60,
                hp_recovered: 10,
                mp_recovered: 10,
                ..
            }
        )));
        let attack = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(attack.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobDamaged {
                satellite_intelligent: true,
                ..
            }
        )));

        world.advance_time(Duration::from_millis(179_999));
        assert!(
            world
                .execute(WorldCommand::ListMapItems {
                    player_id: PlayerId(1),
                })
                .unwrap()
                .map_items
                .is_empty()
        );
    }

    #[test]
    fn satellite_effects_are_shared_only_with_nearby_clan_members() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world.register_item_template(item_template(345, 22));

        for (id, clan_id, x) in [(1, 7, 0), (2, 7, 100), (3, 8, 100), (4, 7, 200)] {
            let mut member = player(id);
            member.clan_id = Some(ClanId(clan_id));
            member.position = Position { x, y: 0 };
            member.combat.hp = 50;
            world
                .execute(WorldCommand::Join {
                    player: member,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }

        let placed = world
            .execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(345),
                options: Vec::new(),
            })
            .unwrap();
        assert_eq!(placed.map_items[0].clan_id, Some(ClanId(7)));

        let updates = world.advance_time(Duration::from_millis(1));
        let healed: HashSet<_> = updates
            .iter()
            .filter_map(|update| match update.event {
                WorldEvent::SatelliteVitalsRestored { player_id, .. } => Some(player_id),
                _ => None,
            })
            .collect();
        assert_eq!(healed, HashSet::from([PlayerId(1), PlayerId(2)]));
    }

    #[test]
    fn defense_satellite_reduces_java_mob_damage_by_twenty_percent() {
        let mut world = world_with_defender(PlayerCombatEffects::default(), 100);
        world.register_item_template(item_template(344, 22));
        world
            .execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(344),
                options: Vec::new(),
            })
            .unwrap();
        world.advance_time(Duration::from_millis(1));

        let response = world
            .execute(WorldCommand::MobAttackPlayer {
                mob_index: 0,
                player_id: PlayerId(1),
                raw_damage: 50,
            })
            .unwrap();
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::PlayerDamaged {
                damage: 40,
                hp_remaining: 60,
                ..
            }
        ));
    }

    #[test]
    fn mob_targeting_skips_a_protected_temporary_enemy_and_attacks_the_next_player() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![auto_attacking_mob(0, 100)],
            ))
            .unwrap();
        world.register_item_template(item_template(344, 22));
        let attacker = fighter(1, 10);
        let mut fallback = player(2);
        fallback.position = Position { x: 80, y: 0 };
        for joined in [attacker, fallback] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        world
            .execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(344),
                options: Vec::new(),
            })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(1));

        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerDamaged {
                source_mob_index: Some(0),
                target_id: PlayerId(2),
                damage: 10,
                hp_remaining: 90,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
    }

    #[test]
    fn mob_targeting_does_not_mutate_combat_when_every_player_is_protected() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![auto_attacking_mob(0, 100)],
            ))
            .unwrap();
        world.register_item_template(item_template(344, 22));
        for (id, x) in [(1, 0), (2, 50)] {
            let mut protected = player(id);
            protected.clan_id = Some(ClanId(7));
            protected.position = Position { x, y: 0 };
            world
                .execute(WorldCommand::Join {
                    player: protected,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(344),
                options: Vec::new(),
            })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(1));

        assert!(
            updates
                .iter()
                .all(|update| !matches!(update.event, WorldEvent::PlayerDamaged { .. }))
        );
        assert!(
            world.zones[&zone_key]
                .players
                .values()
                .all(|player| player.combat.hp == 100)
        );
        assert_eq!(world.zones[&zone_key].mob_ai[&0].last_attack_at_ms, Some(1));
    }

    #[test]
    fn mob_targeting_resumes_after_the_defense_satellite_effect_expires() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![auto_attacking_mob(0, 100)],
            ))
            .unwrap();
        world.register_item_template(item_template(344, 22));
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::PlaceSatellite {
                player_id: PlayerId(1),
                template_id: ItemTemplateId(344),
                options: Vec::new(),
            })
            .unwrap();

        assert!(
            world
                .advance_time(Duration::from_mins(3))
                .iter()
                .all(|update| !matches!(update.event, WorldEvent::PlayerDamaged { .. }))
        );
        assert!(
            world
                .advance_time(Duration::from_millis(2_999))
                .iter()
                .all(|update| !matches!(update.event, WorldEvent::PlayerDamaged { .. }))
        );
        assert_eq!(
            world.zones[&zone_key].mob_ai[&0].last_attack_at_ms,
            Some(182_999)
        );
        assert_eq!(world.advance_time(Duration::from_millis(1)), Vec::new());
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
        assert_eq!(
            world.zones[&zone_key].mob_ai[&0].last_attack_at_ms,
            Some(182_999)
        );
        assert_eq!(world.advance_time(Duration::from_millis(1_999)), Vec::new());
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
        let resumed = world.advance_time(Duration::from_millis(1));

        assert!(resumed.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(1),
                damage: 10,
                hp_remaining: 90,
                ..
            }
        )));
    }

    #[test]
    fn map_52_item_726_disappears_when_its_owner_leaves() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(52),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                Vec::new(),
            ))
            .unwrap();
        world.register_item_template(item_template(726, 27));
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        drop_map_item(&mut world, zone_key, 726, PlayerId(1));

        world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(1),
            })
            .unwrap();
        let updates = world.advance_time(Duration::ZERO);

        assert!(matches!(
            updates[0].event,
            WorldEvent::MapItemDisappeared { item_id: 0, .. }
        ));
        assert!(world.zones[&zone_key].map_items().is_empty());
    }

    #[test]
    fn map_52_personal_item_is_created_once_and_only_announced_to_its_owner() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(52),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                Vec::new(),
            ))
            .unwrap();
        world.register_item_template(item_template(726, 27));
        for player_id in [1, 2] {
            world
                .execute(WorldCommand::Join {
                    player: player(player_id),
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        let command = || WorldCommand::EnsureOwnedMapItem {
            player_id: PlayerId(1),
            map_id: zone_key.map_id,
            template_id: ItemTemplateId(726),
            quantity: 1,
            position: Position { x: 200, y: 336 },
            options: vec![
                ItemOption {
                    option_id: 30,
                    param: 0,
                },
                ItemOption {
                    option_id: 93,
                    param: 1,
                },
            ],
        };

        let created = world.execute(command()).unwrap();
        assert_eq!(created.updates[0].recipients, [PlayerId(1)]);
        assert_eq!(created.map_items[0].template_id, ItemTemplateId(726));
        assert_eq!(created.map_items[0].options.len(), 2);

        let existing = world.execute(command()).unwrap();
        assert!(existing.updates.is_empty());
        assert_eq!(existing.map_items, created.map_items);
        assert_eq!(world.zones[&zone_key].map_items().len(), 1);
        assert!(
            world
                .execute(WorldCommand::ListMapItems {
                    player_id: PlayerId(2),
                })
                .unwrap()
                .map_items
                .is_empty()
        );
    }

    #[test]
    fn java_shared_task_items_remain_in_the_zone_after_pickup() {
        for (map_id, template_id) in [(21, 74), (42, 78)] {
            let mut world = World::new();
            let zone_key = ZoneKey {
                map_id: MapId(map_id),
                zone_id: ZoneId(0),
            };
            world
                .add_zone(Zone::with_content(
                    zone_key.map_id,
                    zone_key.zone_id,
                    10,
                    Vec::new(),
                ))
                .unwrap();
            world.register_item_template(item_template(template_id, 12));
            world
                .execute(WorldCommand::Join {
                    player: player(1),
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
            world
                .execute(WorldCommand::DropMapItem {
                    zone: zone_key,
                    template_id: ItemTemplateId(template_id),
                    quantity: 1,
                    position: Position { x: 50, y: 80 },
                    owner: None,
                    options: Vec::new(),
                })
                .unwrap();

            let picked = world
                .execute(WorldCommand::PickMapItem {
                    player_id: PlayerId(1),
                    item_id: 0,
                })
                .unwrap();

            assert!(matches!(
                picked.updates[0].event,
                WorldEvent::MapItemPicked { .. }
            ));
            assert_eq!(world.zones[&zone_key].map_items().len(), 1);
        }
    }

    #[test]
    fn relocation_rolls_back_when_target_is_full() {
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(MapId(1), ZoneId(0), 2, Vec::new()))
            .unwrap();
        world
            .add_zone(Zone::with_content(MapId(1), ZoneId(1), 1, Vec::new()))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: MapId(1),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: MapId(1),
                preferred_zone: Some(ZoneId(1)),
            })
            .unwrap();
        assert!(
            world
                .execute(WorldCommand::ChangeZone {
                    player_id: PlayerId(1),
                    zone_id: ZoneId(1),
                })
                .is_ok()
        );
        // Preferred full zones fall back to the first available zone.
        assert_eq!(
            world.location_of(PlayerId(1)),
            Some(ZoneKey {
                map_id: MapId(1),
                zone_id: ZoneId(0),
            })
        );
    }

    #[test]
    fn realtime_clock_rebases_a_bootstrapped_boss_lifetime() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skill_id = -1;
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        assert_eq!(world.zones[&zone_key].bosses[&-28].spawned_at_ms, 0);

        world.enable_realtime_clock();
        assert_eq!(
            world.zones[&zone_key].bosses[&-28].spawned_at_ms,
            world.now_ms
        );
        assert!(
            world
                .advance_time(Duration::from_millis(DEFAULT_BOSS_LIFETIME_MS - 1))
                .is_empty()
        );
        assert!(world.zones[&zone_key].bosses[&-28].alive);
    }

    #[test]
    fn worker_processes_commands_and_stops_cleanly() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let worker = spawn_world(world, Arc::clone(&running), Duration::from_millis(1), 8).unwrap();
        let handle = worker.handle();
        handle
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: MapId(0),
                preferred_zone: None,
            })
            .unwrap();
        running.store(false, Ordering::Release);
        let metrics = worker.join().unwrap();
        assert_eq!(metrics.commands, 1);
    }

    #[test]
    fn worker_uses_realtime_clock_for_fast_demon_and_combo_cooldowns() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut attacker = player(1);
        attacker.combat.attack = 100;
        attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(2),
                skill_id: 14,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 400,
            },
            None,
        ));
        attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(17),
                skill_id: 107,
                point: 1,
                skill_type: 1,
                damage_percent: 160,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 350,
            },
            None,
        ));
        attacker.selected_skill = Some(SkillTemplateId(2));

        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![mob(0, 1_000_000)],
            ))
            .unwrap();
        let running = Arc::new(AtomicBool::new(true));
        // A long simulation tick makes this test catch the old tick-quantized
        // cooldown clock: commands must still observe elapsed wall time.
        let worker =
            spawn_world(world, Arc::clone(&running), Duration::from_millis(500), 16).unwrap();
        let handle = worker.handle();
        handle
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        handle
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        handle
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(17),
            })
            .unwrap();
        handle
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();

        std::thread::sleep(Duration::from_millis(320));
        assert!(
            handle
                .execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
                .is_ok()
        );

        std::thread::sleep(Duration::from_millis(80));
        handle
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(2),
            })
            .unwrap();
        assert!(
            handle
                .execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
                .is_ok()
        );

        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }

    #[test]
    fn mob_combat_matches_java_cooldown_death_and_respawn_rules() {
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![ordinary_mob(0, 100)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: fighter(1, 1_000),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();

        let first = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(first.updates[0].recipients, vec![PlayerId(1)]);
        assert!(matches!(
            first.updates[0].event,
            WorldEvent::PlayerVitalsChanged {
                player_id: PlayerId(1),
                ..
            }
        ));
        assert!(matches!(
            first.updates[1].event,
            WorldEvent::MobDamaged {
                damage: 99,
                hp_remaining: 1,
                died: false,
                ..
            }
        ));
        assert!(matches!(
            world.execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            }),
            Err(WorldError::Combat(CombatError::Cooldown { .. }))
        ));

        world.advance_time(Duration::from_millis(450));
        let second = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(matches!(
            second.updates[1].event,
            WorldEvent::MobDamaged {
                damage: 1,
                hp_remaining: 0,
                died: true,
                ..
            }
        ));

        assert_eq!(
            world.advance_time(Duration::from_millis(4_999)),
            vec![inactive_dead_mob_update(
                ZoneKey {
                    map_id: MapId(0),
                    zone_id: ZoneId(0)
                },
                vec![PlayerId(1)]
            )]
        );
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        assert_eq!(
            world.advance_time(Duration::from_millis(1)),
            vec![inactive_dead_mob_update(key, vec![PlayerId(1)])]
        );
        assert!(!world.zones[&key].mobs[0].alive);
        assert_eq!(
            world.advance_time(Duration::from_millis(1)),
            vec![WorldUpdate {
                recipients: vec![PlayerId(1)],
                event: WorldEvent::MobRespawned {
                    zone: key,
                    mob_index: 0,
                    template_id: MobTemplateId(1),
                    elite_level: 0,
                    hp: 100
                },
            }]
        );
    }

    #[test]
    fn clan_instance_mobs_do_not_respawn_after_death() {
        // Map 150 is explicitly not part of Java's Destron Gas instance range.
        assert_eq!(java_mob_respawn_deadline(MapId(150), 10), Some(5_010));

        for map_id in [135, 138, 141, 144, 147, 149, 151, 152] {
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    MapId(map_id),
                    ZoneId(0),
                    10,
                    vec![ordinary_mob(0, 100)],
                ))
                .unwrap();
            world
                .execute(WorldCommand::Join {
                    player: fighter(1, 1_000),
                    map_id: MapId(map_id),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();

            world
                .execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
                .unwrap();
            world.advance_time(Duration::from_millis(450));
            world
                .execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
                .unwrap();

            assert_eq!(
                world.advance_time(Duration::from_mins(1)),
                vec![inactive_dead_mob_update(
                    ZoneKey {
                        map_id: MapId(map_id),
                        zone_id: ZoneId(0)
                    },
                    vec![PlayerId(1)]
                )]
            );
            let key = ZoneKey {
                map_id: MapId(map_id),
                zone_id: ZoneId(0),
            };
            let dead_mob = &world.zones[&key].mobs[0];
            assert!(!dead_mob.alive);
            assert_eq!(dead_mob.hp, 0);
            assert_eq!(dead_mob.respawn_at_ms, None);
        }
    }

    #[test]
    fn player_attacks_are_rejected_outside_the_authoritative_range() {
        let mut distant_mob = mob(0, 100);
        distant_mob.position = Position { x: 700, y: 0 };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![distant_mob],
            ))
            .unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        let mut target = player(2);
        target.position = Position { x: 700, y: 0 };
        for joined in [attacker, target] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }

        assert_eq!(
            world.execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            }),
            Err(WorldError::TargetOutOfRange)
        );
        assert_eq!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            }),
            Err(WorldError::TargetOutOfRange)
        );
        assert_eq!(
            world.zones[&ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            }]
                .players[&PlayerId(1)]
                .combat
                .mp,
            100
        );
    }

    #[test]
    fn non_attack_skill_types_cannot_damage_or_consume_resources() {
        for (template_id, skill_type) in [(7, 2), (19, 3)] {
            let template_id = SkillTemplateId(template_id);
            let mut attacker = player(1);
            attacker.targeting.pk_type = PK_ALL;
            attacker.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id,
                    skill_id: template_id.0,
                    point: 1,
                    skill_type,
                    damage_percent: 500,
                    mana_use: 25,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 1_000,
                },
                None,
            ));
            attacker.selected_skill = Some(template_id);

            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    key.map_id,
                    key.zone_id,
                    10,
                    vec![mob(0, 100)],
                ))
                .unwrap();
            for joined in [attacker, player(2)] {
                world
                    .execute(WorldCommand::Join {
                        player: joined,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            }

            let expected = Err(WorldError::SkillCannotAttack {
                template_id,
                skill_type,
            });
            assert_eq!(
                world.execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                }),
                expected
            );
            assert_eq!(
                world.execute(WorldCommand::AttackPlayer {
                    attacker_id: PlayerId(1),
                    target_id: PlayerId(2),
                }),
                expected
            );

            let zone = &world.zones[&key];
            let unchanged_attacker = &zone.players[&PlayerId(1)];
            assert_eq!(unchanged_attacker.combat.mp, 100);
            assert_eq!(
                unchanged_attacker.skills[&template_id].last_used_at_ms,
                None
            );
            assert_eq!(zone.mobs[0].hp, 100);
            assert_eq!(zone.players[&PlayerId(2)].combat.hp, 100);
        }
    }

    #[test]
    fn special_attack_skills_apply_status_without_damaging_targets() {
        for template_id in [18, 23] {
            let template_id = SkillTemplateId(template_id);
            let mut attacker = player(1);
            attacker.targeting.pk_type = PK_ALL;
            attacker.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id,
                    skill_id: template_id.0,
                    point: 1,
                    skill_type: 1,
                    damage_percent: 500,
                    mana_use: 25,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 1_000,
                },
                None,
            ));
            attacker.selected_skill = Some(template_id);

            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    key.map_id,
                    key.zone_id,
                    10,
                    vec![mob(0, 100)],
                ))
                .unwrap();
            for joined in [attacker, player(2)] {
                world
                    .execute(WorldCommand::Join {
                        player: joined,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            }

            let mob_cast = world
                .execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
                .unwrap();
            assert!(
                !mob_cast
                    .updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
            );
            world.now_ms = 1_000;
            let player_cast = world
                .execute(WorldCommand::AttackPlayer {
                    attacker_id: PlayerId(1),
                    target_id: PlayerId(2),
                })
                .unwrap();
            assert!(
                !player_cast
                    .updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
            );

            let zone = &world.zones[&key];
            let attacker = &zone.players[&PlayerId(1)];
            assert_eq!(attacker.combat.mp, 50);
            assert_eq!(attacker.skills[&template_id].last_used_at_ms, Some(1_000));
            assert_eq!(zone.mobs[0].hp, 100);
            assert_eq!(zone.players[&PlayerId(2)].combat.hp, 100);
        }
    }

    #[test]
    fn strength_and_immortality_match_java_mob_attack_order() {
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![mob(0, 10_000)],
            ))
            .unwrap();
        let mut attacker = fighter(1, 100);
        attacker.effects = attacker.effects.with_strength(true);
        attacker
            .skills
            .get_mut(&SkillTemplateId(0))
            .unwrap()
            .spec
            .cooldown_ms = 0;
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();

        let base_damage =
            calculate_java_damage(100, 100, false, deterministic_variance(0, PlayerId(1).0, 0))
                .unwrap();
        let strengthened = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(strengthened.updates[0].recipients, vec![PlayerId(1)]);
        assert!(matches!(
            strengthened.updates[0].event,
            WorldEvent::PlayerVitalsChanged {
                player_id: PlayerId(1),
                ..
            }
        ));
        assert!(matches!(
            strengthened.updates[1].event,
            WorldEvent::MobDamaged { damage, .. }
                if damage == apply_strength_charm(base_damage).unwrap()
        ));

        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat: CombatStats {
                    hp: 1,
                    max_hp: 100,
                    mp: 100,
                    max_mp: 100,
                    attack: 100,
                    defense: 0,
                    critical_percent: 0,
                },
            })
            .unwrap();
        world
            .execute(WorldCommand::UpdatePlayerCombatState {
                player_id: PlayerId(1),
                effects: PlayerCombatEffects::default()
                    .with_strength(true)
                    .with_immortality(true),
                stamina: 1_000,
            })
            .unwrap();
        let protected = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(matches!(
            protected.updates[1].event,
            WorldEvent::MobDamaged { damage: 0, .. }
        ));
    }

    #[test]
    fn armor_charm_halves_regular_mob_damage() {
        let mut world = world_with_defender(PlayerCombatEffects::default().with_armor(true), 100);
        let armored = world
            .execute(WorldCommand::MobAttackPlayer {
                mob_index: 0,
                player_id: PlayerId(1),
                raw_damage: 40,
            })
            .unwrap();
        assert!(matches!(
            armored.updates[0].event,
            WorldEvent::PlayerDamaged {
                damage: 20,
                hp_remaining: 80,
                ..
            }
        ));

        let elite = world
            .execute(WorldCommand::MobAttackPlayer {
                mob_index: 1,
                player_id: PlayerId(1),
                raw_damage: 40,
            })
            .unwrap();
        assert!(matches!(
            elite.updates[0].event,
            WorldEvent::PlayerDamaged {
                damage: 10,
                hp_remaining: 70,
                ..
            }
        ));
    }

    #[test]
    fn elite_mob_forces_ten_percent_damage_and_retaliates_on_hit() {
        let mut elite = ordinary_mob(0, 100);
        elite.elite_level = 1;
        elite.hp = elite_mob_hp(elite.max_hp);
        let mut attacker = fighter(1, 10_000);
        attacker
            .skills
            .get_mut(&SkillTemplateId(0))
            .unwrap()
            .spec
            .cooldown_ms = 0;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![elite]))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();

        let response = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(response.updates[0].recipients, vec![PlayerId(1)]);
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::PlayerVitalsChanged {
                player_id: PlayerId(1),
                ..
            }
        ));
        assert!(matches!(
            response.updates[1].event,
            WorldEvent::PlayerDamaged {
                source_mob_index: Some(0),
                damage: 10,
                hp_remaining: 90,
                ..
            }
        ));
        assert!(matches!(
            response.updates[2].event,
            WorldEvent::MobDamaged {
                damage: 100,
                hp_remaining: 900,
                mob_level: 1,
                mob_max_hp: 100,
                ..
            }
        ));
    }

    #[test]
    fn immortality_charm_keeps_one_hp_against_mob_damage() {
        let mut world =
            world_with_defender(PlayerCombatEffects::default().with_immortality(true), 10);
        let immortal = world
            .execute(WorldCommand::MobAttackPlayer {
                mob_index: 0,
                player_id: PlayerId(1),
                raw_damage: 100,
            })
            .unwrap();
        assert!(matches!(
            immortal.updates[0].event,
            WorldEvent::PlayerDamaged {
                damage: 9,
                hp_remaining: 1,
                died: false,
                ..
            }
        ));
    }

    #[test]
    fn heroic_charm_blocks_elite_mob_damage() {
        let mut world = world_with_defender(PlayerCombatEffects::default().with_heroic(true), 100);
        let heroic = world
            .execute(WorldCommand::MobAttackPlayer {
                mob_index: 1,
                player_id: PlayerId(1),
                raw_damage: 100,
            })
            .unwrap();
        assert!(matches!(
            heroic.updates[0].event,
            WorldEvent::PlayerDamaged {
                damage: 0,
                hp_remaining: 100,
                died: false,
                ..
            }
        ));
    }

    #[test]
    fn endurance_skips_the_java_five_hundred_attack_stamina_cost() {
        let mut fighter = player(1);
        fighter.stamina = 2;
        fighter.attacks_since_stamina_loss = PLAYER_ATTACKS_PER_STAMINA - 1;
        assert!(fighter.record_attack_stamina());
        assert_eq!(fighter.stamina, 1);

        fighter.effects = fighter.effects.with_endurance(true);
        fighter.attacks_since_stamina_loss = PLAYER_ATTACKS_PER_STAMINA - 1;
        assert!(!fighter.record_attack_stamina());
        assert_eq!(fighter.stamina, 1);
        assert_eq!(
            fighter.attacks_since_stamina_loss,
            PLAYER_ATTACKS_PER_STAMINA - 1
        );

        fighter.stamina = 0;
        assert_eq!(
            fighter.ensure_attack_stamina(),
            Err(WorldError::StaminaExhausted)
        );
    }

    #[test]
    fn player_death_revive_and_protection_are_owned_by_world() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let mut attacker = fighter(1, 1_000);
        attacker.targeting.pk_type = PK_ALL;
        for player in [attacker, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        let hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert_eq!(hit.updates[0].recipients, vec![PlayerId(1)]);
        assert!(matches!(
            hit.updates[0].event,
            WorldEvent::PlayerVitalsChanged {
                player_id: PlayerId(1),
                ..
            }
        ));
        assert!(matches!(
            hit.updates[1].event,
            WorldEvent::PlayerDamaged {
                hp_remaining: 0,
                died: true,
                ..
            }
        ));
        world
            .execute(WorldCommand::RevivePlayer {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert_eq!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            }),
            Err(WorldError::ReviveProtection)
        );
    }

    #[test]
    fn revive_if_dead_reads_authoritative_world_state() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let mut attacker = fighter(1, 1_000);
        attacker.targeting.pk_type = PK_ALL;
        for joined in [attacker, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();

        let revived = world
            .execute(WorldCommand::RevivePlayerIfDead {
                player_id: PlayerId(2),
                full_vitals: false,
            })
            .unwrap();
        assert!(matches!(
            revived.updates.first().map(|update| &update.event),
            Some(WorldEvent::PlayerRevived { hp: 1, mp: 1, .. })
        ));

        let no_op = world
            .execute(WorldCommand::RevivePlayerIfDead {
                player_id: PlayerId(2),
                full_vitals: true,
            })
            .unwrap();
        assert!(no_op.updates.is_empty());
    }

    #[test]
    fn player_attack_requires_java_pk_policy_and_marks_the_victim_enemy_list() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        for joined in [fighter(1, 20), player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }

        assert_eq!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            }),
            Err(WorldError::PlayerTargetNotAllowed(PlayerId(2)))
        );
        let pk = world
            .execute(WorldCommand::UpdatePlayerTargeting {
                player_id: PlayerId(1),
                pk_type: PK_ALL,
                flag: 0,
                kill_target: None,
                pvp_opponents: Vec::new(),
            })
            .unwrap();
        assert!(matches!(
            pk.updates[0].event,
            WorldEvent::PlayerPkChanged {
                player_id: PlayerId(1),
                pk_type: PK_ALL,
                ..
            }
        ));
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(
            world.zones[&zone_key].players[&PlayerId(2)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(1))
        );
    }

    #[test]
    fn player_flag_change_preserves_pk_targets_and_updates_the_pet() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        let mut joined = player(1);
        joined.targeting.pk_type = PK_PVP;
        joined.targeting.kill_target = Some(PlayerId(2));
        joined.targeting.pvp_opponents.insert(PlayerId(3));
        world
            .execute(WorldCommand::Join {
                player: joined,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position::default()),
            })
            .unwrap();

        let response = world
            .execute(WorldCommand::UpdatePlayerFlag {
                player_id: PlayerId(1),
                flag: 8,
            })
            .unwrap();
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::PlayerFlagChanged {
                player_id: PlayerId(1),
                pet_id: Some(PlayerId(-1)),
                flag: 8,
                ..
            }
        ));
        let player = &world.zones[&zone_key].players[&PlayerId(1)];
        assert_eq!(player.targeting.pk_type, PK_PVP);
        assert_eq!(player.targeting.kill_target, Some(PlayerId(2)));
        assert!(player.targeting.pvp_opponents.contains(&PlayerId(3)));
        assert_eq!(player.targeting.flag, 8);
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(1)].targeting.flag, 8);
        assert_eq!(
            world.execute(WorldCommand::UpdatePlayerFlag {
                player_id: PlayerId(1),
                flag: 12,
            }),
            Err(WorldError::InvalidFlag(12))
        );
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].targeting.flag,
            8
        );
    }

    #[test]
    fn player_attack_can_target_an_enemy_pet_and_enable_pet_retaliation() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        for joined in [attacker, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Protect, Position { x: 100, y: 0 }),
            })
            .unwrap();

        let response = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerPetDamaged {
                attacker_id: PlayerId(1),
                master_id: PlayerId(2),
                pet_id: PlayerId(-2),
                attacker_mp: 99,
                ..
            }
        )));
        assert!(world.zones[&zone_key].pets[&PlayerId(2)].combat.hp < 100);
        assert!(
            world.zones[&zone_key].pets[&PlayerId(2)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(1))
        );
        let retaliation = world.advance_time(Duration::from_millis(10));
        assert!(retaliation.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetPlayerDamaged {
                master_id: PlayerId(2),
                pet_id: PlayerId(-2),
                target_id: PlayerId(1),
                ..
            }
        )));
    }

    #[test]
    fn player_cannot_attack_their_own_pet() {
        let (mut world, _) = world_with_registered_pet(PetStatus::Protect);
        assert_eq!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-1),
            }),
            Err(WorldError::CannotAttackOwnPet)
        );
    }

    #[test]
    fn cosmetic_companion_registers_follows_relocates_and_removes() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(old_key.map_id, old_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(target_key.map_id, target_key.zone_id))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 100, y: 200 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();

        let registered = world
            .execute(WorldCommand::RegisterCompanion {
                companion: companion(1, Position::default()),
            })
            .unwrap();
        assert!(registered.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CompanionJoined {
                master_id: PlayerId(1),
                companion_id: PlayerId(-310_720_021),
                zone,
                position: Position { x: 90, y: 200 },
                head: 900,
                body: 901,
                leg: 902,
                hp: 500_000,
                max_hp: 500_000,
                ..
            } if zone == old_key
        )));
        assert_eq!(world.companion_count(), 1);
        assert_eq!(world.zones[&old_key].player_count(), 1);

        let moved = world
            .execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 300, y: 400 },
            })
            .unwrap();
        assert!(moved.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CompanionMoved {
                companion_id: PlayerId(-310_720_021),
                position: Position { x: 250, y: 400 },
                ..
            }
        )));

        let relocated = world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: target_key.map_id,
                position: Position { x: 700, y: 800 },
                preferred_zone: Some(target_key.zone_id),
            })
            .unwrap();
        assert!(relocated.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CompanionLeft { zone, .. } if zone == old_key
        )));
        assert!(relocated.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CompanionJoined {
                zone,
                position: Position { x: 690, y: 800 },
                ..
            } if zone == target_key
        )));
        assert_eq!(world.location_of(PlayerId(1)), Some(target_key));
        assert_eq!(
            world.zones[&target_key].companions[&PlayerId(1)].position,
            Position { x: 690, y: 800 }
        );

        let removed = world
            .execute(WorldCommand::RemoveCompanion {
                master_id: PlayerId(1),
            })
            .unwrap();
        assert!(removed.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CompanionLeft {
                companion_id: PlayerId(-310_720_021),
                zone,
                ..
            } if zone == target_key
        )));
        assert_eq!(world.companion_count(), 0);
    }

    #[test]
    fn cosmetic_companion_relocation_rolls_back_when_target_zone_is_full() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                old_key.map_id,
                old_key.zone_id,
                2,
                Vec::new(),
            ))
            .unwrap();
        world
            .add_zone(Zone::with_content(
                target_key.map_id,
                target_key.zone_id,
                1,
                Vec::new(),
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterCompanion {
                companion: companion(1, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: target_key.map_id,
                preferred_zone: Some(target_key.zone_id),
            })
            .unwrap();

        assert_eq!(
            world.execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: target_key.map_id,
                position: Position { x: 10, y: 20 },
                preferred_zone: Some(target_key.zone_id),
            }),
            Err(WorldError::NoAvailableZone(MapId(1)))
        );
        assert_eq!(world.location_of(PlayerId(1)), Some(old_key));
        assert_eq!(world.companion_count(), 1);
        assert!(world.zones[&old_key].companions.contains_key(&PlayerId(1)));
        assert!(world.zones[&old_key].players.contains_key(&PlayerId(1)));
    }

    fn pet(master_id: i64, status: PetStatus, position: Position) -> WorldPet {
        let skills = vec![
            Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(0),
                    skill_id: 4,
                    point: 1,
                    skill_type: 1,
                    damage_percent: 100,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 500,
                },
                None,
            )),
            None,
            None,
            None,
        ];
        WorldPet::new(
            PlayerId(master_id),
            MapId(21),
            position,
            status,
            WorldPetSync {
                aura: -1,
                combat: CombatStats {
                    hp: 100,
                    max_hp: 100,
                    mp: 100,
                    max_mp: 100,
                    attack: 100,
                    defense: 0,
                    critical_percent: 0,
                },
                name: "disciple".to_owned(),
                gender: 0,
                head: 285,
                body: 286,
                leg: 287,
                level: 1,
                skills,
                selected_skill: Some(PetSkillSelection {
                    slot: 0,
                    skill_id: 4,
                }),
                disciple_charm_active: false,
                wearing_invisibility: false,
                activation_sets: ActivationSetBonuses::default(),
            },
        )
        .unwrap()
    }

    fn companion(master_id: i64, position: Position) -> WorldCompanion {
        WorldCompanion::new(
            PlayerId(-310_720_020 - master_id),
            PlayerId(master_id),
            position,
            0,
            900,
            901,
            902,
        )
        .unwrap()
    }

    fn world_with_registered_pet(status: PetStatus) -> (World, ZoneKey) {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, status, Position::default()),
            })
            .unwrap();
        (world, zone_key)
    }

    #[test]
    fn pet_aura_survives_equipment_sync_and_map_rejoin() {
        let (mut world, zone_key) = world_with_registered_pet(PetStatus::Follow);
        let master_id = PlayerId(1);
        for expected_aura in [95, 37, 13, -1] {
            let mut sync = world.zones[&zone_key].pets[&master_id].sync_state();
            sync.aura = expected_aura;
            world
                .execute(WorldCommand::SyncPet { master_id, sync })
                .unwrap();
            let pet = world.zones[&zone_key].pets[&master_id].clone();
            assert_eq!(pet.aura, expected_aura);
            assert_eq!(pet.sync_state().aura, expected_aura);
            world
                .execute(WorldCommand::RemovePet { master_id })
                .unwrap();
            let response = world.execute(WorldCommand::RegisterPet { pet }).unwrap();
            assert!(response.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetJoined { aura, .. } if aura == expected_aura
            )));
        }
    }

    #[test]
    fn pet_aura_reaches_observers_after_zone_and_map_changes() {
        let (mut world, initial_zone) = world_with_registered_pet(PetStatus::Follow);
        let master_id = PlayerId(1);
        let mut sync = world.zones[&initial_zone].pets[&master_id].sync_state();
        sync.aura = 95;
        world
            .execute(WorldCommand::SyncPet { master_id, sync })
            .unwrap();
        for (map_id, zone_id, observer_id) in [(MapId(0), ZoneId(1), 2), (MapId(1), ZoneId(0), 3)] {
            world.add_zone(Zone::new(map_id, zone_id)).unwrap();
            world
                .execute(WorldCommand::Join {
                    player: player(observer_id),
                    map_id,
                    preferred_zone: Some(zone_id),
                })
                .unwrap();
            let command = if map_id == initial_zone.map_id {
                WorldCommand::ChangeZone {
                    player_id: master_id,
                    zone_id,
                }
            } else {
                WorldCommand::ChangeMap {
                    player_id: master_id,
                    map_id,
                    position: Position::default(),
                    preferred_zone: Some(zone_id),
                }
            };
            let response = world.execute(command).unwrap();
            assert!(response.updates.iter().any(|update| {
                update.recipients.contains(&PlayerId(observer_id))
                    && matches!(update.event, WorldEvent::PetJoined { aura: 95, .. })
            }));
        }
    }

    #[test]
    fn fusion_waiting_keeps_visible_child_and_allows_retry_without_duplicate_fusion() {
        let (mut world, zone_key) = world_with_registered_pet(PetStatus::Follow);
        let master_id = PlayerId(1);
        let stale = world.zones[&zone_key].pets[&master_id].clone();
        let identity = stale.actor_identity();
        let session_id = world.zones[&zone_key].players[&master_id].session_id;
        let current = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .pets
            .get_mut(&master_id)
            .unwrap();
        current.combat.hp = 70;
        current.combat.mp = 30;
        current.skills[0].as_mut().unwrap().last_used_at_ms = Some(1_234);
        let response = world
            .execute(WorldCommand::SetPetFusionWaiting {
                master_id,
                identity: identity.clone(),
                session_id,
            })
            .unwrap();
        let waiting = &world.zones[&zone_key].pets[&master_id];
        assert_eq!(
            (waiting.status, waiting.combat.hp, waiting.combat.mp),
            (PetStatus::Fusion, 70, 30)
        );
        assert_eq!(waiting.position, stale.position);
        assert_eq!(waiting.actor_identity(), identity);
        assert_eq!(
            waiting.skills[0].as_ref().unwrap().last_used_at_ms,
            Some(1_234)
        );
        assert!(world.detached_pets.is_empty());
        assert_eq!(response.updates.len(), 1);
        let WorldEvent::PetStatusChanged { status, actor, .. } = &response.updates[0].event else {
            panic!("waiting request emits only a status observation");
        };
        assert_eq!(*status, PetStatus::Fusion);
        assert_eq!(actor.identity, identity);
        assert_eq!(actor.session_id, session_id);
        assert_eq!(actor.presence.zone, Some(zone_key));
        let combat = world.zones[&zone_key].players[&master_id].combat.clone();
        world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: stale.clone(),
                combat: combat.clone(),
            })
            .unwrap();
        assert!(!world.zones[&zone_key].pets.contains_key(&master_id));
        let fused = world.detached_pets[&master_id].clone();
        assert_eq!(
            (fused.status, fused.combat.hp, fused.combat.mp),
            (PetStatus::Fusion, 70, 30)
        );
        assert_eq!(fused.actor_identity(), identity);
        assert_eq!(
            fused.skills[0].as_ref().unwrap().last_used_at_ms,
            Some(1_234)
        );
        assert_eq!(
            world
                .execute(WorldCommand::FusePetAndUpdateCombat { pet: stale, combat })
                .unwrap_err(),
            WorldError::PetUnavailable
        );
        assert_eq!(world.detached_pets[&master_id], fused);
    }

    #[test]
    fn fusion_waiting_rejects_wrong_identity_owner_dead_home_and_detached_without_mutation() {
        for scenario in ["identity", "owner", "dead", "going-home", "detached"] {
            let (mut world, zone_key) = world_with_registered_pet(PetStatus::Follow);
            let master_id = PlayerId(1);
            let pet = world.zones[&zone_key].pets[&master_id].clone();
            let identity = if scenario == "identity" {
                ActorIdentity::default()
            } else {
                pet.actor_identity()
            };
            let owner_session = world.zones[&zone_key].players[&master_id].session_id;
            let session_id = if scenario == "owner" {
                owner_session.wrapping_add(1)
            } else {
                owner_session
            };
            if scenario == "dead" {
                world
                    .zones
                    .get_mut(&zone_key)
                    .unwrap()
                    .pets
                    .get_mut(&master_id)
                    .unwrap()
                    .combat
                    .hp = 0;
            } else if scenario == "going-home" {
                world
                    .execute(WorldCommand::ChangePetStatus {
                        master_id,
                        status: PetStatus::GoHome,
                    })
                    .unwrap();
            } else if scenario == "detached" {
                let combat = world.zones[&zone_key].players[&master_id].combat.clone();
                world
                    .execute(WorldCommand::FusePetAndUpdateCombat { pet, combat })
                    .unwrap();
            }
            let visible = world.zones[&zone_key].pets.clone();
            let detached = world.detached_pets.clone();
            let sequence = world.pet_event_sequence;
            let error = world
                .execute(WorldCommand::SetPetFusionWaiting {
                    master_id,
                    identity,
                    session_id,
                })
                .unwrap_err();
            let expected = match scenario {
                "going-home" => WorldError::PetGoingHome(master_id),
                "detached" => WorldError::PetNotFound(master_id),
                _ => WorldError::PetUnavailable,
            };
            assert_eq!(error, expected, "{scenario}");
            assert_eq!(world.zones[&zone_key].pets, visible, "{scenario}");
            assert_eq!(world.detached_pets, detached, "{scenario}");
            assert_eq!(world.pet_event_sequence, sequence, "{scenario}");
        }
    }

    #[test]
    fn fusion_return_keeps_live_pet_vitals_and_skill_clock_instead_of_stale_factory_state() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let stale = world.zones[&key].pets[&PlayerId(1)].clone();
        let identity = stale.actor_identity();
        let current = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap();
        current.combat.hp = 70;
        current.combat.mp = 30;
        current.skills[0].as_mut().unwrap().last_used_at_ms = Some(1_234);
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: stale.clone(),
                combat: combat.clone(),
            })
            .unwrap();
        world
            .execute(WorldCommand::AttachPetAndUpdateCombat { pet: stale, combat })
            .unwrap();
        let returned = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!((returned.combat.hp, returned.combat.mp), (70, 30));
        assert_eq!(returned.actor_identity(), identity);
        assert_eq!(
            returned.skills[0].as_ref().unwrap().last_used_at_ms,
            Some(1_234)
        );
    }

    #[test]
    fn fusion_attachment_rebases_retained_pet_after_master_moves() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let stale = world.zones[&key].pets[&PlayerId(1)].clone();
        let identity = stale.actor_identity();
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: stale.clone(),
                combat: combat.clone(),
            })
            .unwrap();
        world
            .execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 900, y: 321 },
            })
            .unwrap();
        world
            .execute(WorldCommand::AttachPetAndUpdateCombat { pet: stale, combat })
            .unwrap();
        let returned = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!(returned.position, Position { x: 850, y: 321 });
        assert_eq!(returned.actor_identity(), identity);
    }

    #[test]
    fn fusion_attachment_explicit_offset_uses_live_master_for_living_and_dead_pet() {
        for hp in [0, 70] {
            for x_offset in [-10, 0, 10] {
                let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
                let mut stale = world.zones[&key].pets[&PlayerId(1)].clone();
                let identity = stale.actor_identity();
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .pets
                    .get_mut(&PlayerId(1))
                    .unwrap()
                    .combat
                    .hp = 70;
                let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
                world
                    .execute(WorldCommand::FusePetAndUpdateCombat {
                        pet: stale.clone(),
                        combat: combat.clone(),
                    })
                    .unwrap();
                world.detached_pets.get_mut(&PlayerId(1)).unwrap().combat.hp = hp;
                world
                    .execute(WorldCommand::Move {
                        player_id: PlayerId(1),
                        position: Position { x: 900, y: 321 },
                    })
                    .unwrap();
                stale.status = PetStatus::Protect;
                stale.spaceship_model = 0;
                let response = world
                    .execute(WorldCommand::AttachPetNearMasterAndUpdateCombat {
                        pet: stale,
                        combat,
                        x_offset,
                    })
                    .unwrap();
                let returned = if hp == 0 {
                    &world.detached_pets[&PlayerId(1)]
                } else {
                    &world.zones[&key].pets[&PlayerId(1)]
                };
                let expected = Position {
                    x: 900 + x_offset,
                    y: 321,
                };
                assert_eq!(returned.position, expected);
                assert_eq!(returned.spaceship_model, 0);
                assert_eq!(returned.actor_identity(), identity);
                assert_eq!(returned.combat.hp, hp);
                let joined = response
                    .updates
                    .iter()
                    .filter_map(|update| match update.event {
                        WorldEvent::PetJoined {
                            position,
                            spaceship_model,
                            ..
                        } => Some((position, spaceship_model)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    joined,
                    if hp == 0 {
                        Vec::new()
                    } else {
                        vec![(expected, 0)]
                    }
                );
            }
        }
    }

    #[test]
    fn retained_fusion_pet_matches_16_executed_java_rows_including_hidden_death() {
        let mut checked = 0;
        for row in include_str!("../testdata/pet_fusion_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let status = PetStatus::try_from(fields[2].parse::<i8>().unwrap()).unwrap();
            let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
            let stale = world.zones[&key].pets[&PlayerId(1)].clone();
            let identity = stale.actor_identity();
            let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
            let current = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .get_mut(&PlayerId(1))
                .unwrap();
            current.status = status;
            current.combat.hp = fields[5].parse().unwrap();
            current.combat.mp = fields[6].parse().unwrap();
            current.skills[0].as_mut().unwrap().last_used_at_ms = Some(1_234);
            let fused = world.execute(WorldCommand::FusePetAndUpdateCombat {
                pet: stale.clone(),
                combat: combat.clone(),
            });
            if fields[0] == "dead" {
                assert_eq!(fused.unwrap_err(), WorldError::PetUnavailable, "{row}");
                let unchanged = &world.zones[&key].pets[&PlayerId(1)];
                assert_eq!(
                    (
                        unchanged.combat.hp,
                        unchanged.combat.mp,
                        i8::from(unchanged.status)
                    ),
                    (
                        fields[7].parse().unwrap(),
                        fields[8].parse().unwrap(),
                        fields[9].parse().unwrap()
                    ),
                    "{row}"
                );
                assert_eq!(unchanged.actor_identity(), identity, "{row}");
                assert!(world.detached_pets.is_empty(), "{row}");
            } else {
                fused.unwrap();
                let hidden = &world.detached_pets[&PlayerId(1)];
                assert_eq!(hidden.actor_identity(), identity, "{row}");
                assert_eq!(hidden.status, PetStatus::Fusion, "{row}");
                assert!(world.pet_zone_of(PlayerId(1)).is_none(), "{row}");
                assert_eq!(
                    world
                        .execute(WorldCommand::ChangePetStatus {
                            master_id: PlayerId(1),
                            status: PetStatus::Protect
                        })
                        .unwrap_err(),
                    WorldError::PetUnavailable,
                    "{row}"
                );
                if matches!(fields[0], "late_hit" | "late_death") {
                    let mut sync = world.detached_pets[&PlayerId(1)].sync_state();
                    sync.combat.hp = fields[7].parse().unwrap();
                    world
                        .execute(WorldCommand::SyncPet {
                            master_id: PlayerId(1),
                            sync,
                        })
                        .unwrap();
                }
                let mut restored = stale;
                restored.status = PetStatus::Protect;
                let returned = world
                    .execute(WorldCommand::AttachPetAndUpdateCombat {
                        pet: restored,
                        combat,
                    })
                    .unwrap();
                let joins = returned
                    .updates
                    .iter()
                    .filter(|update| matches!(update.event, WorldEvent::PetJoined { .. }))
                    .count();
                assert_eq!(joins, fields[10].parse::<usize>().unwrap(), "{row}");
                let current = if joins == 0 {
                    &world.detached_pets[&PlayerId(1)]
                } else {
                    &world.zones[&key].pets[&PlayerId(1)]
                };
                assert_eq!(
                    (
                        current.combat.hp,
                        current.combat.mp,
                        i8::from(current.status)
                    ),
                    (
                        fields[7].parse().unwrap(),
                        fields[8].parse().unwrap(),
                        fields[9].parse().unwrap()
                    ),
                    "{row}"
                );
                assert_eq!(
                    current.actor_identity() == identity,
                    fields[11].parse::<bool>().unwrap(),
                    "{row}"
                );
                assert_eq!(
                    current.skills[0].as_ref().unwrap().last_used_at_ms,
                    Some(1_234),
                    "{row}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 16);
    }

    #[test]
    fn fusion_actor_mismatch_rolls_back_detach_and_restore() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let original = world.zones[&key].pets[&PlayerId(1)].clone();
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        let wrong = original
            .clone()
            .with_actor_identity(ActorIdentity::default());
        assert_eq!(
            world
                .execute(WorldCommand::FusePetAndUpdateCombat {
                    pet: wrong.clone(),
                    combat: combat.clone()
                })
                .unwrap_err(),
            WorldError::PetUnavailable
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(1)], original);
        assert!(world.detached_pets.is_empty());
        world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: original.clone(),
                combat: combat.clone(),
            })
            .unwrap();
        assert_eq!(
            world
                .execute(WorldCommand::AttachPetAndUpdateCombat {
                    pet: wrong,
                    combat: combat.clone()
                })
                .unwrap_err(),
            WorldError::PetUnavailable
        );
        assert_eq!(world.detached_pets[&PlayerId(1)].status, PetStatus::Fusion);
        assert_eq!(
            world.detached_pets[&PlayerId(1)].actor_identity(),
            original.actor_identity()
        );
        world
            .execute(WorldCommand::AttachPetAndUpdateCombat {
                pet: original,
                combat,
            })
            .unwrap();
    }

    #[test]
    fn pet_skill_sync_keeps_same_slot_clock_but_resets_replaced_skill_identity() {
        for detached in [false, true] {
            let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
            let current = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .get_mut(&PlayerId(1))
                .unwrap();
            current.skills[0].as_mut().unwrap().last_used_at_ms = Some(2_000);
            let mut sync = current.sync_state();
            sync.skills[0].as_mut().unwrap().last_used_at_ms = Some(1_000);
            if detached {
                let pet = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .leave_pet(PlayerId(1))
                    .unwrap();
                world.detached_pets.insert(PlayerId(1), pet);
            }
            world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(1),
                    sync: sync.clone(),
                })
                .unwrap();
            let current = if detached {
                &world.detached_pets[&PlayerId(1)]
            } else {
                &world.zones[&key].pets[&PlayerId(1)]
            };
            assert_eq!(
                current.skills[0].as_ref().unwrap().last_used_at_ms,
                Some(2_000)
            );
            sync.skills[0].as_mut().unwrap().spec.skill_id += 1;
            sync.skills[0].as_mut().unwrap().last_used_at_ms = None;
            world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(1),
                    sync,
                })
                .unwrap();
            let current = if detached {
                &world.detached_pets[&PlayerId(1)]
            } else {
                &world.zones[&key].pets[&PlayerId(1)]
            };
            assert_eq!(current.skills[0].as_ref().unwrap().last_used_at_ms, None);
        }
    }

    fn world_with_combat_pet(disciple_charm_active: bool) -> (World, ZoneKey) {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut elite = mob(1, 100);
        elite.elite_level = 1;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![mob(0, 100), elite],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Protect, Position::default());
        disciple.disciple_charm_active = disciple_charm_active;
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        (world, zone_key)
    }

    #[test]
    fn pet_shield_blocks_mob_attacks_until_it_expires() {
        let (mut world, key) = world_with_combat_pet(false);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .shield_until_ms = Some(15_000);
        let before_version = world.zones[&key].pets[&PlayerId(1)].combat_version;
        let hit = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 30,
            })
            .unwrap();
        assert!(hit.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetDamaged {
                damage: 0,
                hp_remaining: 100,
                ..
            }
        )));
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)].shield_until_ms,
            Some(15_000)
        );
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)].combat_version,
            before_version + 1
        );
        world.now_ms = 15_000;
        let boundary = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 30,
            })
            .unwrap();
        assert!(boundary.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetDamaged {
                damage: 0,
                hp_remaining: 100,
                ..
            }
        )));
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)].shield_until_ms,
            Some(15_000)
        );
        world.now_ms = 15_001;
        let expired = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 30,
            })
            .unwrap();
        assert!(expired.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetDamaged {
                damage: 30,
                hp_remaining: 70,
                ..
            }
        )));
        assert!(expired.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-1),
                effect_id: 33,
                ..
            }
        )));
        assert_eq!(world.zones[&key].pets[&PlayerId(1)].shield_until_ms, None);
    }

    #[test]
    fn sync_pet_death_removes_shield_and_detached_sync_keeps_slot_four() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .shield_until_ms = Some(15_000);
        let mut sync = world.zones[&key].pets[&PlayerId(1)].sync_state();
        sync.combat.hp = 0;
        let death = world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        assert!(death.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-1),
                effect_id: 33,
                ..
            }
        )));
        assert_eq!(world.zones[&key].pets[&PlayerId(1)].shield_until_ms, None);

        let detached = world
            .zones
            .get_mut(&key)
            .unwrap()
            .leave_pet(PlayerId(1))
            .unwrap();
        let mut sync = detached.sync_state();
        sync.skills[3] = sync.skills[0].clone();
        sync.skills[3].as_mut().unwrap().spec.template_id = SkillTemplateId(19);
        world.detached_pets.insert(PlayerId(1), detached);
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        assert_eq!(
            world.detached_pets[&PlayerId(1)]
                .skill_at(3)
                .unwrap()
                .spec
                .template_id,
            SkillTemplateId(19)
        );
    }

    #[test]
    fn mob_damage_uses_disciple_charm_before_the_elite_override() {
        let (mut world, zone_key) = world_with_combat_pet(false);
        world
            .execute(WorldCommand::UpdatePetCombatState {
                master_id: PlayerId(1),
                disciple_charm_active: true,
                equipment_effects: crate::PetEquipmentEffects::default(),
            })
            .unwrap();

        let regular = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 40,
            })
            .unwrap();
        assert!(matches!(
            regular.updates[0].event,
            WorldEvent::PetDamaged {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                source_mob_index: 0,
                damage: 20,
                hp_remaining: 80,
                died: false,
                ..
            }
        ));

        let elite = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 1,
                master_id: PlayerId(1),
                raw_damage: 40,
            })
            .unwrap();
        assert!(matches!(
            elite.updates[0].event,
            WorldEvent::PetDamaged {
                source_mob_index: 1,
                damage: 10,
                hp_remaining: 70,
                died: false,
                ..
            }
        ));
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(1)].combat.hp, 70);
    }

    #[test]
    fn mob_damage_can_kill_a_pet_and_keeps_zero_hp_in_world() {
        let (mut world, zone_key) = world_with_combat_pet(false);

        let response = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 1_000,
            })
            .unwrap();
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::PetDamaged {
                damage: 100,
                hp_remaining: 0,
                died: true,
                ..
            }
        ));
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(1)].combat.hp, 0);
        assert_eq!(
            world.execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 1,
            }),
            Err(WorldError::Combat(CombatError::Dead))
        );
    }

    #[test]
    fn pets_do_not_consume_player_capacity_and_publish_presence() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                1,
                Vec::new(),
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        let joined = world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position { x: 0, y: 0 }),
            })
            .unwrap();
        assert!(matches!(
            joined.updates[0].event,
            WorldEvent::PetJoined { .. }
        ));
        assert_eq!(world.player_count(), 1);
        assert_eq!(world.pet_count(), 1);
        assert_eq!(world.zones[&zone_key].recipients(), [PlayerId(1)]);
        assert!(matches!(
            world.execute(WorldCommand::Join {
                player: player(2),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            }),
            Err(WorldError::NoAvailableZone(MapId(0)))
        ));
    }

    #[test]
    fn pet_follow_tick_keeps_the_java_fifty_pixel_offset() {
        let mut world = World::new();
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 500, y: 336 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position { x: 0, y: 0 }),
            })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(10));
        let moved = updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::PetMoved { position, .. } => Some(position),
                _ => None,
            })
            .unwrap();
        assert_eq!(moved, Position { x: 450, y: 336 });
    }

    #[test]
    fn pet_attack_uses_nearest_mob_and_respects_skill_cooldown() {
        let mut near = ordinary_mob(0, 100);
        near.position = Position { x: 100, y: 0 };
        let mut far = ordinary_mob(1, 100);
        far.position = Position { x: 250, y: 0 };
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![near, far],
            ))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 100, y: 0 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        let mut attacking_pet = pet(1, PetStatus::Attack, Position { x: 100, y: 0 });
        attacking_pet.combat.attack = 50;
        world
            .execute(WorldCommand::RegisterPet { pet: attacking_pet })
            .unwrap();

        let first = world.advance_time(Duration::from_millis(10));
        assert!(first.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                mob_index: 0,
                pet_id: PlayerId(-1),
                skill_template_id: SkillTemplateId(0),
                used_at_ms: 10,
                pet_mp: 99,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].mobs[0].hp, 50);
        assert_eq!(world.zones[&zone_key].mobs[1].hp, 100);
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(1)].combat.mp, 99);
        assert_eq!(
            world.zones[&zone_key].pets[&PlayerId(1)].skills[0]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            Some(10)
        );

        let cooldown = world.advance_time(Duration::from_millis(10));
        assert!(
            !cooldown
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. }))
        );
        let after_cooldown = world.advance_time(Duration::from_millis(500));
        assert!(
            after_cooldown
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMobDamaged { .. }))
        );
    }

    #[test]
    fn pet_shield_casts_once_blocks_player_hits_breaks_and_expires() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        for participant in [attacker, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(2, PetStatus::Protect, Position { x: 100, y: 0 });
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(19),
                skill_id: 120,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        assert!(
            !zone
                .update_pets(0, &mut Vec::new(), true)
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetSkillUsed { .. }))
        );
        let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
        disciple.skills[3] = disciple.skills[2].take();
        let started = zone.update_pets(0, &mut Vec::new(), true);
        assert!(started.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(-2),
                effect_id: 33,
                duration_ms: 15_000,
                ..
            }
        )));
        assert!(started.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                master_id: PlayerId(2),
                pet_mp: 90,
                skill_template_id: SkillTemplateId(19),
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(2)].combat.mp, 90);
        assert!(
            !zone
                .update_pets(1_000, &mut Vec::new(), true)
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetSkillUsed { .. }))
        );
        let hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(hit.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerPetDamaged {
                damage: 1,
                hp_remaining: 99,
                ..
            }
        )));
        let mut attack_stats = world.zones[&key].players[&PlayerId(1)].combat.clone();
        attack_stats.attack = 200;
        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat: attack_stats,
            })
            .unwrap();
        world.now_ms = 500;
        let broken = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(broken.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 33,
                ..
            }
        )));
        assert_eq!(world.zones[&key].pets[&PlayerId(2)].combat.hp, 98);

        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(2))
            .unwrap();
        pet.shield_until_ms = Some(16_000);
        let boundary = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(16_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 33,
                ..
            }
        )));
        let expired = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(16_001);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 33,
                ..
            }
        )));
    }

    #[test]
    fn pet_solar_flare_uses_slot_three_before_shield_and_respects_targets() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 100)],
            ))
            .unwrap();
        let mut enemy = player(2);
        enemy.targeting.pk_type = PK_ALL;
        let mut immune = player(4);
        immune.targeting.pk_type = PK_ALL;
        immune.activation_sets.solar_flare_immune = true;
        for participant in [player(1), enemy, player(3), immune] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[1] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 37,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 5_000,
            },
            None,
        ));
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(19),
                skill_id: 120,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Follow, Position::default()),
            })
            .unwrap();
        let mut immune_pet = pet(4, PetStatus::Follow, Position::default());
        immune_pet.activation_sets.solar_flare_immune = true;
        world
            .execute(WorldCommand::RegisterPet { pet: immune_pet })
            .unwrap();
        for boss_id in [-28, -29] {
            world
                .execute(WorldCommand::RegisterBoss {
                    definition: boss_definition(boss_id),
                })
                .unwrap();
            world
                .execute(WorldCommand::SpawnBoss {
                    boss_id,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                    position: Some(Position::default()),
                })
                .unwrap();
        }
        let zone = world.zones.get_mut(&key).unwrap();
        zone.bosses.get_mut(&-29).unwrap().state = BossState::Waiting;
        assert!(zone.try_pet_solar_flare(PlayerId(1), 0).is_none());
        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        disciple.skills[2] = disciple.skills[1].take();
        let first = zone.update_pets(0, &mut Vec::new(), true);
        assert!(
            first.iter().any(|update| matches!(&update.event,
                WorldEvent::SolarFlare {
                    caster_id: PlayerId(-1), skill_id: 37, duration_ms: 3_000,
                    affected_players, affected_mobs, ..
                } if affected_players == &[PlayerId(-28), PlayerId(-2), PlayerId(2)]
                    && affected_mobs == &[0]
            )),
            "{first:?}"
        );
        assert!(first.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                master_id: PlayerId(1),
                skill_template_id: SkillTemplateId(6),
                pet_mp: 90,
                ..
            }
        )));
        assert!(!first.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied { effect_id: 33, .. }
                | WorldEvent::PetMobDamaged {
                    master_id: PlayerId(1),
                    ..
                }
        )));
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[2]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            Some(0)
        );
        assert_eq!(zone.players[&PlayerId(2)].blinded_until_ms, Some(3_000));
        assert_eq!(zone.players[&PlayerId(1)].blinded_until_ms, None);
        assert_eq!(zone.players[&PlayerId(4)].blinded_until_ms, None);
        assert_eq!(zone.pets[&PlayerId(2)].blinded_until_ms, Some(3_000));
        assert_eq!(zone.pets[&PlayerId(4)].blinded_until_ms, None);
        assert_eq!(zone.bosses[&-28].blinded_until_ms, Some(3_000));
        assert_eq!(zone.bosses[&-29].blinded_until_ms, None);
        let next = zone.update_pets(1_000, &mut Vec::new(), true);
        assert!(next.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(19),
                pet_mp: 80,
                ..
            }
        )));
        assert!(
            !next
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SolarFlare { .. }))
        );
        assert!(
            !zone
                .update_skill_effects(3_000)
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 40, .. }
                ))
        );
        let expired = zone.update_skill_effects(3_001);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 40,
                ..
            }
        )));
    }

    #[test]
    fn pet_solar_flare_skips_humanoids_offline_and_waits_for_control_to_end() {
        let key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        let mut zone = Zone::with_content(key.map_id, key.zone_id, 10, vec![mob(0, 100)]);
        zone.map_type = 1;
        let mut enemy = player(2);
        enemy.targeting.pk_type = PK_ALL;
        zone.join(player(1)).unwrap();
        zone.join(enemy).unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 37,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 5_000,
            },
            None,
        ));
        disciple.blinded_until_ms = Some(500);
        zone.join_pet(disciple).unwrap();
        let blocked = zone.update_pets(0, &mut Vec::new(), true);
        assert!(
            !blocked
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SolarFlare { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);

        assert!(
            !zone
                .update_pets(500, &mut Vec::new(), true)
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SolarFlare { .. }))
        );
        let cast = zone.update_pets(501, &mut Vec::new(), true);
        assert!(cast.iter().any(|update| matches!(&update.event,
            WorldEvent::SolarFlare {
                caster_id: PlayerId(-1), affected_players, affected_mobs, ..
            } if affected_players.is_empty() && affected_mobs == &[0]
        )));
        assert_eq!(zone.players[&PlayerId(2)].blinded_until_ms, None);
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 90);
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[2]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            Some(501)
        );
    }

    #[test]
    fn late_observer_receives_pet_and_boss_control_effects() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut master = player(1);
        master.targeting.pk_type = PK_ALL;
        for participant in [master, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 37,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 5_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Follow, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        assert!(zone.try_pet_solar_flare(PlayerId(1), 500).is_some());
        zone.pets.get_mut(&PlayerId(2)).unwrap().sleep_until_ms = Some(4_000);
        zone.pets.get_mut(&PlayerId(2)).unwrap().sleep_caster_id = Some(PlayerId(1));
        let boss = zone.bosses.get_mut(&-28).unwrap();
        boss.held_until_ms = Some(4_000);
        boss.held_by = Some(PlayerId(1));

        world.now_ms = 1_000;
        world
            .execute(WorldCommand::Join {
                player: player(3),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(3),
            })
            .unwrap();
        for target_id in [PlayerId(-2), PlayerId(-28)] {
            assert!(visible.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied {
                    player_id, effect_id: 40, duration_ms: 2_500, ..
                } if player_id == target_id
            )));
        }
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(1),
                player_id: PlayerId(-2),
                effect_id: 41,
                ..
            }
        )));
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(1),
                player_id: PlayerId(-28),
                effect_id: 32,
                ..
            }
        )));
        world.now_ms = 4_000;
        let boundary = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(3),
            })
            .unwrap();
        for (target_id, effect) in [(PlayerId(-2), 41), (PlayerId(-28), 32)] {
            assert!(boundary.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied { player_id, effect_id, duration_ms: 0, .. }
                    if player_id == target_id && effect_id == effect
            )));
        }
        world.now_ms = 4_001;
        let expired = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(3),
            })
            .unwrap();
        assert!(!expired.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(-2) | PlayerId(-28),
                ..
            }
        )));
    }

    #[test]
    fn pet_ai_waits_for_living_master_and_control_effects_before_moving_or_casting() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut zone = Zone::with_content(key.map_id, key.zone_id, 10, vec![mob(0, 100)]);
        zone.join(player(1)).unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 37,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 5_000,
            },
            None,
        ));
        zone.join_pet(disciple).unwrap();

        zone.players.get_mut(&PlayerId(1)).unwrap().combat.hp = 0;
        let blocked = zone.update_pets(0, &mut Vec::new(), true);
        assert!(
            !blocked
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SolarFlare { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);

        zone.players.get_mut(&PlayerId(1)).unwrap().combat.hp = 100;
        let cast = zone.update_pets(500, &mut Vec::new(), true);
        assert!(
            cast.iter()
                .any(|update| matches!(update.event, WorldEvent::SolarFlare { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 90);

        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        disciple.status = PetStatus::Follow;
        disciple.position = Position { x: 300, y: 0 };
        disciple.blinded_until_ms = Some(1_500);
        let stunned = zone.update_pets(1_000, &mut Vec::new(), true);
        assert!(
            !stunned
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].position.x, 300);
        assert!(
            !zone
                .update_pets(1_500, &mut Vec::new(), true)
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
        let recovered = zone.update_pets(1_501, &mut Vec::new(), true);
        assert!(
            recovered
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        );
    }

    #[test]
    fn instance_map_shields_take_ten_damage_from_player_hits() {
        let key = ZoneKey {
            map_id: MapId(53),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        let mut target = player(2);
        target.shield_until_ms = Some(15_000);
        target.shield_visual_active = true;
        for participant in [attacker, target] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let player_hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(player_hit.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerDamaged {
                damage: 10,
                hp_remaining: 90,
                ..
            }
        )));

        let mut disciple = pet(2, PetStatus::Protect, Position { x: 100, y: 0 });
        disciple.shield_until_ms = Some(15_000);
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        world.now_ms = 500;
        let pet_hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(pet_hit.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerPetDamaged {
                damage: 10,
                hp_remaining: 90,
                ..
            }
        )));
    }

    #[test]
    fn egg_minion_pierces_shield_but_only_the_five_piece_set_can_finish_a_pet() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        attacker.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 100,
            max_hp: 100,
            damage: 60,
            expires_at_ms: None,
        });
        for participant in [attacker, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(2, PetStatus::Protect, Position { x: 100, y: 0 });
        disciple.shield_until_ms = Some(15_000);
        disciple.combat.defense = 90;
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();

        let first = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(
            first.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EggMinionAttackedPlayer {
                    target_id: PlayerId(-2),
                    damage: 60,
                    target_hp: 39,
                    combat_version: 3,
                    pet_master_id: Some(PlayerId(2)),
                    ..
                }
            )),
            "{:?}",
            first.updates
        );
        world.now_ms = 500;
        let second = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(
            !second
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::EggMinionAttackedPlayer { .. }))
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(2)].combat.hp, 38);

        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .activation_sets
            .immortal_egg_minion = true;
        world.now_ms = 1_000;
        let fatal = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(fatal.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionAttackedPlayer { target_hp: 0, .. }
        )));
        assert!(fatal.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 33,
                ..
            }
        )));
        assert_eq!(world.zones[&key].pets[&PlayerId(2)].shield_until_ms, None);
    }

    #[test]
    fn egg_minion_player_hit_ignores_shield_and_keeps_one_combat_version() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut attacker = fighter(1, 20);
        attacker.targeting.pk_type = PK_ALL;
        attacker.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 100,
            max_hp: 100,
            damage: 60,
            expires_at_ms: None,
        });
        let mut target = player(2);
        target.shield_until_ms = Some(15_000);
        target.shield_visual_active = true;
        for participant in [attacker, target] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(
            hit.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EggMinionAttackedPlayer {
                    target_id: PlayerId(2),
                    damage: 60,
                    target_hp: 39,
                    combat_version: 3,
                    pet_master_id: None,
                    ..
                }
            )),
            "{:?}",
            hit.updates
        );
        assert_eq!(
            world.zones[&key].players[&PlayerId(2)].shield_until_ms,
            Some(15_000)
        );
        assert_eq!(world.zones[&key].players[&PlayerId(2)].combat_version, 3);

        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .activation_sets
            .immortal_egg_minion = true;
        world.now_ms = 500;
        let fatal = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(fatal.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionAttackedPlayer {
                target_id: PlayerId(2),
                target_hp: 0,
                combat_version: 5,
                ..
            }
        )));
        assert!(fatal.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 33,
                ..
            }
        )));
    }

    #[test]
    fn egg_minion_does_not_finish_a_mob_or_boss_without_the_five_piece_set() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 100)],
            ))
            .unwrap();
        let mut attacker = fighter(1, 10);
        attacker.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 100,
            max_hp: 100,
            damage: 60,
            expires_at_ms: None,
        });
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        world.zones.get_mut(&key).unwrap().mobs[0].hp = 70;
        let mob_hit = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(
            !mob_hit
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::EggMinionAttackedMob { .. }))
        );
        assert!(world.zones[&key].mobs[0].alive);

        let mut definition = boss_definition(-28);
        definition.phases[0].max_hp = 100;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .hp = 65;
        world.now_ms = 500;
        let boss_hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(
            !boss_hit
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::EggMinionAttackedPlayer { .. }))
        );
        assert!(world.zones[&key].bosses[&-28].alive);

        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .activation_sets
            .immortal_egg_minion = true;
        world.now_ms = 1_000;
        let fatal = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(fatal.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionAttackedPlayer {
                target_id: PlayerId(-28),
                target_hp: 0,
                ..
            }
        )));
        assert!(fatal.updates.iter().any(|update| matches!(&update.event,
            WorldEvent::EggMinionKilledBoss {
                owner_id: PlayerId(1), boss_id: -28, boss_name, phase_index: 0, ..
            } if boss_name == "Boss phase one"
        )));
        assert!(
            fatal
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. }))
        );
        assert!(fatal.updates.iter().any(|update| matches!(&update.event,
            WorldEvent::BossChat { boss_id: -28, text, .. } if text == "Defeated"
        )));
        assert!(!world.zones[&key].bosses[&-28].alive);
        assert_eq!(world.zones[&key].bosses[&-28].respawn_at_ms, Some(1_000));
    }

    #[test]
    fn pet_approaches_distant_target_without_a_ranged_skill() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut distant_mob = mob(0, 1_000);
        distant_mob.position.x = 250;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![distant_mob],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(12),
                skill_id: 70,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        disciple.select_skill_slot(2);
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&zone_key).unwrap();
        assert!(matches!(
            zone.pet_attack_mob(PlayerId(1), 0, 0),
            Err(WorldError::TargetOutOfRange)
        ));
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);
        let updates = zone.update_pets(0, &mut Vec::new(), true);
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMoved {
                pet_id: PlayerId(-1),
                position: Position { x: 210, y: 0 },
                ..
            }
        )));
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                skill_template_id: SkillTemplateId(0),
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].position.x, 210);
    }

    #[test]
    fn pet_approaches_distant_enemy_player_or_boss_before_melee() {
        for target_player in [true, false] {
            let zone_key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
                .unwrap();
            let mut master = player(1);
            master.targeting.pk_type = PK_ALL;
            let target_id = if target_player {
                PlayerId(2)
            } else {
                PlayerId(-28)
            };
            master.targeting.temporary_enemies.insert(target_id);
            world
                .execute(WorldCommand::Join {
                    player: master,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
            if target_player {
                let mut enemy = player(2);
                enemy.position.x = 250;
                world
                    .execute(WorldCommand::Join {
                        player: enemy,
                        map_id: zone_key.map_id,
                        preferred_zone: Some(zone_key.zone_id),
                    })
                    .unwrap();
            } else {
                world
                    .execute(WorldCommand::RegisterBoss {
                        definition: boss_definition(-28),
                    })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: zone_key.map_id,
                        preferred_zone: Some(zone_key.zone_id),
                        position: Some(Position { x: 250, y: 0 }),
                    })
                    .unwrap();
            }
            world
                .execute(WorldCommand::RegisterPet {
                    pet: pet(1, PetStatus::Attack, Position::default()),
                })
                .unwrap();
            let updates =
                world
                    .zones
                    .get_mut(&zone_key)
                    .unwrap()
                    .update_pets(0, &mut Vec::new(), true);
            assert!(updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetMoved {
                    pet_id: PlayerId(-1),
                    position: Position { x: 210, y: 0 },
                    ..
                }
            )));
            assert!(updates.iter().any(|update| if target_player {
                matches!(
                    update.event,
                    WorldEvent::PetPlayerDamaged {
                        skill_template_id: SkillTemplateId(0),
                        ..
                    }
                )
            } else {
                matches!(
                    update.event,
                    WorldEvent::PetBossDamaged {
                        skill_template_id: SkillTemplateId(0),
                        ..
                    }
                )
            }));
        }
    }

    #[test]
    fn pet_prefers_learned_ranged_skill_for_distant_mob_player_and_boss() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut distant_mob = mob(0, 1_000);
        distant_mob.position.x = 100;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![distant_mob],
            ))
            .unwrap();
        let mut master = player(1);
        master.targeting.pk_type = PK_ALL;
        master
            .targeting
            .temporary_enemies
            .extend([PlayerId(2), PlayerId(-28)]);
        let mut enemy = player(2);
        enemy.position.x = 100;
        for participant in [master, enemy] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.targeting.pk_type = PK_ALL;
        disciple.skills[1] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(3),
                skill_id: 21,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let mut definition = boss_definition(-28);
        definition.phases[0].max_hp = 1_000;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position { x: 100, y: 0 }),
            })
            .unwrap();
        let zone = world.zones.get_mut(&zone_key).unwrap();
        let mob_updates = zone.pet_attack_mob(PlayerId(1), 0, 0).unwrap();
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(1));
        assert!(mob_updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                skill_template_id: SkillTemplateId(3),
                ..
            }
        )));
        let player_updates = zone
            .pet_attack_player(PlayerId(1), PlayerId(2), 500)
            .unwrap();
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(1));
        assert!(player_updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetPlayerDamaged {
                skill_template_id: SkillTemplateId(3),
                ..
            }
        )));
        let (boss_updates, _) = zone.pet_attack_boss(PlayerId(1), -28, 1_000).unwrap();
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(1));
        assert!(boss_updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetBossDamaged {
                skill_template_id: SkillTemplateId(3),
                ..
            }
        )));
        zone.pets.get_mut(&PlayerId(1)).unwrap().position.x = 80;
        let melee_updates = zone.pet_attack_mob(PlayerId(1), 0, 1_500).unwrap();
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(0));
        assert!(melee_updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                skill_template_id: SkillTemplateId(0),
                ..
            }
        )));
    }

    #[test]
    fn pet_failed_support_attempt_selects_skill_before_cooldown() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Attack);
        let zone = world.zones.get_mut(&key).unwrap();
        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(19),
                skill_id: 120,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            Some(1),
        ));
        let updates = zone.update_pets(100, &mut Vec::new(), true);
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetSkillUsed { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(3));
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);
    }

    #[test]
    fn pet_selection_matches_original_java_helpers_and_normal_branches() {
        let fixture = include_str!("../testdata/pet_selection_java.tsv");
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut cases = 0;
        for row in fixture.lines() {
            let fields: Vec<_> = row.split('\t').collect();
            let value = |index: usize| fields[index].parse::<i32>().unwrap();
            let length = value(1) as usize;
            let templates = [0, value(2), value(3), value(4), 19, 13, value(5)];
            let cooldown_mask = value(6);
            let target_kind = value(9);
            let target_position = Position {
                x: value(10) as i16,
                y: 0,
            };
            let mut world = World::new();
            if target_kind == 1 {
                let mut target = mob(0, 100_000);
                target.position = target_position;
                world
                    .add_zone(Zone::with_content(
                        key.map_id,
                        key.zone_id,
                        10,
                        vec![target],
                    ))
                    .unwrap();
            } else {
                world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            }
            let mut master = player(1);
            master.position = Position { x: 50, y: 0 };
            master.targeting.pk_type = PK_ALL;
            master
                .targeting
                .temporary_enemies
                .extend([PlayerId(2), PlayerId(-28)]);
            world
                .execute(WorldCommand::Join {
                    player: master,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            if target_kind == 2 {
                let mut target = player(2);
                target.position = target_position;
                target.combat.hp = 100_000;
                target.combat.max_hp = 100_000;
                world
                    .execute(WorldCommand::Join {
                        player: target,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            } else if target_kind == 3 {
                let mut definition = boss_definition(-28);
                definition.phases[0].max_hp = 100_000;
                world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                        position: Some(target_position),
                    })
                    .unwrap();
            }
            let status = if fields[0] == "normal-protect" {
                PetStatus::Protect
            } else {
                PetStatus::Attack
            };
            let mut disciple = pet(1, status, Position::default());
            disciple.skills = templates[..length]
                .iter()
                .enumerate()
                .map(|(slot, &template)| {
                    if template < 0 {
                        return None;
                    }
                    let bit = match slot {
                        2 => 1,
                        3 => 2,
                        6 => 4,
                        _ => 8,
                    };
                    Some(ActiveSkill::new(
                        SkillSpec {
                            template_id: SkillTemplateId(template as i16),
                            skill_id: 100 + template as i16,
                            point: 1,
                            skill_type: if matches!(template, 0 | 3 | 9) { 1 } else { 3 },
                            damage_percent: 100,
                            mana_use: 10,
                            mana_use_type: ManaUseType::Fixed,
                            cooldown_ms: 30_000,
                        },
                        (cooldown_mask & bit != 0).then_some(1_000),
                    ))
                })
                .collect();
            disciple.selected_skill = None;
            disciple.select_skill_slot(0);
            disciple.combat.hp = i64::from(value(7));
            disciple.combat.mp = i64::from(value(8));
            match value(11) {
                1 => disciple.monkey_until_ms = Some(100_000),
                2 => disciple.shield_until_ms = Some(100_000),
                3 => {
                    disciple.egg_minion = Some(WorldEggMinion {
                        template_id: 8,
                        hp: 1,
                        max_hp: 1,
                        damage: 1,
                        expires_at_ms: None,
                    })
                }
                _ => {}
            }
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            let updates = zone.update_pets(1_000, &mut Vec::new(), true);
            let expected_slot = (value(12) >= 0).then(|| value(12) as usize);
            let expected_id = (value(13) != -2).then(|| value(13) as i16);
            assert_eq!(
                zone.pets[&PlayerId(1)].selected_skill_slot(),
                expected_slot,
                "{row}"
            );
            assert_eq!(
                zone.pets[&PlayerId(1)].selected_skill_id(),
                expected_id,
                "{row}"
            );
            let cast_templates: Vec<_> = updates
                .iter()
                .filter_map(|update| match update.event {
                    WorldEvent::PetMobDamaged {
                        skill_template_id, ..
                    }
                    | WorldEvent::PetPlayerDamaged {
                        skill_template_id, ..
                    }
                    | WorldEvent::PetBossDamaged {
                        skill_template_id, ..
                    } => Some(skill_template_id.0),
                    WorldEvent::PetSkillUsed {
                        skill_template_id,
                        skill_index,
                        ..
                    } if skill_index > 0 && matches!(skill_template_id.0, 6 | 8 | 12 | 13 | 19) => {
                        Some(skill_template_id.0)
                    }
                    _ => None,
                })
                .collect();
            let expected_casts: Vec<_> = if fields[14] == "-" {
                Vec::new()
            } else {
                fields[14]
                    .split(',')
                    .map(|template| template.parse::<i16>().unwrap())
                    .collect()
            };
            assert_eq!(cast_templates, expected_casts, "{row}: {updates:?}");
            cases += 1;
        }
        assert_eq!(cases, 4_442);
    }

    #[test]
    fn pet_selection_distinguishes_empty_missing_and_disabled_slots() {
        for length in 0..=7 {
            let (mut world, key) = world_with_registered_pet(PetStatus::Attack);
            let zone = world.zones.get_mut(&key).unwrap();
            let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
            let learned = disciple.skill_at(0).unwrap().clone();
            disciple.skills = vec![None; length];
            disciple.selected_skill = Some(PetSkillSelection {
                slot: 99,
                skill_id: 777,
            });
            for slot in [4, 5] {
                if slot < length {
                    let mut disabled = learned.clone();
                    disabled.spec.template_id = SkillTemplateId(19);
                    disabled.spec.skill_type = 3;
                    disciple.skills[slot] = Some(disabled);
                }
            }
            let updates = zone.update_pets(1_000, &mut Vec::new(), true);
            let expected_slot = match length {
                7 => 6,
                4..=6 => 3,
                3 => 2,
                _ => 99,
            };
            assert_eq!(
                zone.pets[&PlayerId(1)].selected_skill_slot(),
                Some(expected_slot),
                "length={length}"
            );
            assert_eq!(
                zone.pets[&PlayerId(1)].selected_skill_id(),
                Some(if length < 3 { 777 } else { -1 })
            );
            assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);
            assert!(
                !updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::PetSkillUsed { .. }))
            );
        }
    }

    #[test]
    fn pet_monkey_reversion_keeps_empty_selected_id_separate_from_monkey_id() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let disciple = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap();
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(13),
                skill_id: 86,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 600_000,
            },
            None,
        ));
        disciple.select_skill_slot(1);
        disciple.monkey_until_ms = Some(0);
        disciple.monkey_level = 1;
        disciple.monkey_head = Some(192);
        let expired = world.advance_time(Duration::from_millis(1));
        assert_eq!(
            expired
                .iter()
                .filter(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyReverted {
                        player_id: PlayerId(-1),
                        selected_skill_id: Some(-1),
                        monkey_skill_id: Some(86),
                        ..
                    }
                ))
                .count(),
            1
        );
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)].selected_skill_id(),
            Some(-1)
        );
    }

    #[test]
    fn pet_sync_keeps_selected_skill_identity_after_list_replacement() {
        for detached in [false, true] {
            let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
            let disciple = world
                .zones
                .get_mut(&key)
                .unwrap()
                .pets
                .get_mut(&PlayerId(1))
                .unwrap();
            disciple.skills[3] = disciple.skills[0].clone();
            disciple.skills[3].as_mut().unwrap().spec.skill_id = 120;
            disciple.select_skill_slot(3);
            let mut sync = disciple.sync_state();
            sync.skills.truncate(1);
            sync.selected_skill = Some(PetSkillSelection {
                slot: 0,
                skill_id: 4,
            });
            if detached {
                let pet = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .leave_pet(PlayerId(1))
                    .unwrap();
                world.detached_pets.insert(PlayerId(1), pet);
            }
            world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(1),
                    sync,
                })
                .unwrap();
            let disciple = if detached {
                &world.detached_pets[&PlayerId(1)]
            } else {
                &world.zones[&key].pets[&PlayerId(1)]
            };
            assert_eq!(disciple.skills.len(), 1);
            assert_eq!(disciple.selected_skill_id(), Some(120));
            assert_eq!(disciple.selected_skill_slot(), Some(3));
            let restored = WorldPet::new(
                PlayerId(1),
                MapId(21),
                Position::default(),
                PetStatus::Follow,
                disciple.sync_state(),
            )
            .unwrap();
            assert_eq!(restored.skills.len(), 1);
            assert_eq!(restored.selected_skill_id(), Some(120));
            assert_eq!(restored.selected_skill_slot(), Some(3));
        }
    }

    #[test]
    fn pet_duplicate_templates_keep_slot_specific_levels_and_cooldowns() {
        let (mut world, key) = world_with_combat_pet(false);
        let zone = world.zones.get_mut(&key).unwrap();
        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        let mut first = disciple.skill_at(0).unwrap().clone();
        first.spec.template_id = SkillTemplateId(3);
        first.spec.skill_id = 100;
        first.last_used_at_ms = Some(1_000);
        let mut second = first.clone();
        second.spec.point = 2;
        second.spec.skill_id = 200;
        second.last_used_at_ms = None;
        disciple.skills[0] = Some(first);
        disciple.skills[1] = Some(second);
        disciple.position = Position::default();
        zone.mobs[0].position = Position { x: 100, y: 0 };
        let hit = zone.pet_attack_mob(PlayerId(1), 0, 1_000).unwrap();
        assert!(hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                skill_index: 1,
                skill_id: 200,
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_id(), Some(200));
        assert_eq!(
            zone.pets[&PlayerId(1)].skill_at(0).unwrap().last_used_at_ms,
            Some(1_000)
        );
        assert_eq!(
            zone.pets[&PlayerId(1)].skill_at(1).unwrap().last_used_at_ms,
            Some(1_000)
        );
        zone.mobs[0].position = Position::default();
        assert!(zone.pet_attack_mob(PlayerId(1), 0, 1_001).is_err());
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_id(), Some(100));
    }

    #[test]
    fn pet_slot_seven_failed_cast_still_short_circuits_normal_attack() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Attack);
        let mut enemy = player(2);
        enemy.position = Position { x: 100, y: 0 };
        world
            .execute(WorldCommand::Join {
                player: enemy,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .targeting
            .pk_type = PK_ALL;
        zone.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .targeting
            .temporary_enemies
            .insert(PlayerId(2));
        let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
        let first = disciple.skill_at(0).unwrap().clone();
        disciple.skills.resize(7, None);
        disciple.skills[6] = Some(first);
        disciple.position = Position::default();
        let updates = zone.update_pets(1_000, &mut Vec::new(), true);
        assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(6));
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 100);
        assert_eq!(zone.players[&PlayerId(2)].combat.hp, 100);
        assert!(!updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMoved { .. } | WorldEvent::PetPlayerDamaged { .. }
        )));
    }

    #[test]
    fn admin_pet_first_skill_is_free_against_mobs_players_and_bosses_at_zero_ki() {
        for template_id in [0, 2, 4, 9, 17] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    key.map_id,
                    key.zone_id,
                    10,
                    vec![mob(0, 10_000)],
                ))
                .unwrap();
            let mut master = player(1);
            master.targeting.pk_type = PK_ALL;
            master
                .targeting
                .temporary_enemies
                .extend([PlayerId(2), PlayerId(-28)]);
            for participant in [master, player(2)] {
                world
                    .execute(WorldCommand::Join {
                        player: participant,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            }
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.combat.hp = 1;
            disciple.combat.mp = 0;
            disciple.skills[0] = Some(
                ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(template_id),
                        skill_id: 51,
                        point: 1,
                        skill_type: 1,
                        damage_percent: 100,
                        mana_use: 50,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 500,
                    },
                    None,
                )
                .without_resource_cost(),
            );
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let mut definition = boss_definition(-28);
            definition.phases[0].max_hp = 10_000;
            world
                .execute(WorldCommand::RegisterBoss { definition })
                .unwrap();
            world
                .execute(WorldCommand::SpawnBoss {
                    boss_id: -28,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                    position: Some(Position::default()),
                })
                .unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            let mob_hit = zone.pet_attack_mob(PlayerId(1), 0, 0).unwrap();
            let player_hit = zone
                .pet_attack_player(PlayerId(1), PlayerId(2), 500)
                .unwrap();
            let (boss_hit, _) = zone.pet_attack_boss(PlayerId(1), -28, 1_000).unwrap();
            assert!(mob_hit.iter().any(|update| matches!(update.event,
                WorldEvent::PetMobDamaged { skill_template_id, damage, .. } if skill_template_id == SkillTemplateId(template_id) && damage > 0
            )));
            assert!(player_hit.iter().any(|update| matches!(update.event,
                WorldEvent::PetPlayerDamaged { skill_template_id, damage, .. } if skill_template_id == SkillTemplateId(template_id) && damage > 0
            )));
            assert!(boss_hit.iter().any(|update| matches!(update.event,
                WorldEvent::PetBossDamaged { skill_template_id, damage, .. } if skill_template_id == SkillTemplateId(template_id) && damage > 0
            )));
            let disciple = &zone.pets[&PlayerId(1)];
            assert_eq!((disciple.combat.hp, disciple.combat.mp), (1, 0));
            assert_eq!(disciple.skill_at(0).unwrap().last_used_at_ms, Some(1_000));
            let hp_before = zone.mobs[0].hp;
            assert!(matches!(
                zone.pet_attack_mob(PlayerId(1), 0, 1_449),
                Err(WorldError::Combat(nro_domain::CombatError::Cooldown {
                    remaining_ms: 1
                }))
            ));
            assert_eq!(zone.mobs[0].hp, hp_before);
            zone.pet_attack_mob(PlayerId(1), 0, 1_450).unwrap();
            assert_eq!(
                (
                    zone.pets[&PlayerId(1)].combat.hp,
                    zone.pets[&PlayerId(1)].combat.mp
                ),
                (1, 0)
            );
        }
    }

    #[test]
    fn admin_pet_first_skill_ai_attacks_at_one_hp_and_zero_ki() {
        for (template_id, distance) in [(9, 0), (17, 0), (9, 150), (17, 150)] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    key.map_id,
                    key.zone_id,
                    10,
                    vec![mob(0, 10_000)],
                ))
                .unwrap();
            world
                .execute(WorldCommand::Join {
                    player: player(1),
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.combat.hp = 1;
            disciple.combat.mp = 0;
            let mut skill = disciple.skills[0].take().unwrap();
            skill.spec.template_id = SkillTemplateId(template_id);
            disciple.skills[0] = Some(skill.without_resource_cost());
            disciple.skills[1] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(1),
                    skill_id: 11,
                    point: 1,
                    skill_type: 1,
                    damage_percent: 100,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 1_000,
                },
                None,
            ));
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            zone.mobs[0].position.x = distance;
            let updates = zone.update_pets(100, &mut Vec::new(), true);
            assert!(updates.iter().any(|update| matches!(update.event,
                WorldEvent::PetMobDamaged { skill_template_id, .. } if skill_template_id == SkillTemplateId(template_id)
            )));
            assert_eq!(
                (
                    zone.pets[&PlayerId(1)].combat.hp,
                    zone.pets[&PlayerId(1)].combat.mp
                ),
                (1, 0)
            );
            assert_eq!(zone.pets[&PlayerId(1)].selected_skill_slot(), Some(0));
            assert_eq!(
                zone.pets[&PlayerId(1)].skill_at(1).unwrap().last_used_at_ms,
                None
            );
        }
    }

    #[test]
    fn pet_kaioken_spends_hp_once_per_target_and_rejects_insufficient_hp() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        let mut master = player(1);
        master.targeting.pk_type = PK_ALL;
        master
            .targeting
            .temporary_enemies
            .extend([PlayerId(2), PlayerId(-28)]);
        for participant in [master, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.select_skill_slot(2);
        disciple.skills[0] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(9),
                skill_id: 51,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let mut definition = boss_definition(-28);
        definition.phases[0].max_hp = 1_000;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        let mob_hit = zone.pet_attack_mob(PlayerId(1), 0, 0).unwrap();
        let player_hit = zone
            .pet_attack_player(PlayerId(1), PlayerId(2), 500)
            .unwrap();
        let (boss_hit, _) = zone.pet_attack_boss(PlayerId(1), -28, 1_000).unwrap();
        for (updates, expected_hp) in [(&mob_hit, 90), (&player_hit, 80), (&boss_hit, 70)] {
            assert!(updates.iter().any(|update| matches!(update.event,
                WorldEvent::PetVitalsChanged { master_id: PlayerId(1), hp, .. } if hp == expected_hp
            )));
            assert!(updates.iter().any(|update| matches!(update.event,
                WorldEvent::PlayerHpObserved { player_id: PlayerId(-1), hp, .. } if hp == expected_hp
            )));
        }
        assert!(mob_hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged {
                skill_template_id: SkillTemplateId(9),
                ..
            }
        )));
        assert!(player_hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetPlayerDamaged {
                skill_template_id: SkillTemplateId(9),
                ..
            }
        )));
        assert!(boss_hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetBossDamaged {
                skill_template_id: SkillTemplateId(9),
                ..
            }
        )));
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        assert_eq!(pet.combat.hp, 70);
        assert_eq!(pet.combat.mp, 70);
        pet.combat.hp = 10;
        let hp_before = zone.mobs[0].hp;
        assert_eq!(
            zone.pet_attack_mob(PlayerId(1), 0, 1_500),
            Err(WorldError::Combat(CombatError::InsufficientHp {
                required: 10,
                available: 10
            }))
        );
        assert_eq!(zone.mobs[0].hp, hp_before);
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 70);
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[0]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            Some(1_000)
        );
        zone.pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .activation_sets
            .kaioken_hp_cost_percent = 5;
        zone.pets.get_mut(&PlayerId(1)).unwrap().combat.hp = 11;
        let discounted = zone.pet_attack_mob(PlayerId(1), 0, 2_000).unwrap();
        assert!(
            discounted
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetVitalsChanged { hp: 6, .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 6);
        assert_eq!(
            zone.pet_attack_mob(PlayerId(1), 0, 2_500),
            Err(WorldError::Combat(CombatError::InsufficientHp {
                required: 10,
                available: 6
            }))
        );
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.max_hp = 199;
        pet.combat.hp = 199;
        let rounded = zone.pet_attack_mob(PlayerId(1), 0, 2_500).unwrap();
        assert!(
            rounded
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetVitalsChanged { hp: 194, .. }))
        );
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.max_hp = 3_000_000_000;
        pet.combat.hp = 3_000_000_000;
        zone.pet_attack_mob(PlayerId(1), 0, 3_000).unwrap();
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, i64::from(i32::MAX));
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.max_hp = 50_000_000_000;
        pet.combat.hp = 50_000_000_000;
        assert_eq!(
            zone.pet_attack_mob(PlayerId(1), 0, 3_500),
            Err(WorldError::Combat(CombatError::InsufficientHp {
                required: i64::from(i32::MAX),
                available: i64::from(i32::MAX),
            }))
        );
    }

    #[test]
    fn pet_kaioken_ai_uses_slot_three_before_shield_on_all_target_types() {
        for target_kind in ["mob", "player", "boss"] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut target_mob = mob(0, 1_000);
            target_mob.position.x = 100;
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    key.map_id,
                    key.zone_id,
                    10,
                    vec![target_mob],
                ))
                .unwrap();
            let mut master = player(1);
            master.targeting.pk_type = PK_ALL;
            master
                .targeting
                .temporary_enemies
                .extend([PlayerId(2), PlayerId(-28)]);
            world
                .execute(WorldCommand::Join {
                    player: master,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            if target_kind == "player" {
                let mut enemy = player(2);
                enemy.position.x = 100;
                world
                    .execute(WorldCommand::Join {
                        player: enemy,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            }
            if target_kind == "boss" {
                let mut definition = boss_definition(-28);
                definition.phases[0].max_hp = 1_000;
                world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                        position: Some(Position { x: 100, y: 0 }),
                    })
                    .unwrap();
            }
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.skills[2] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(9),
                    skill_id: 51,
                    point: 1,
                    skill_type: 1,
                    damage_percent: 100,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 500,
                },
                None,
            ));
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(19),
                    skill_id: 120,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 30_000,
                },
                None,
            ));
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            let mut killed_bosses = Vec::new();
            let cast = zone.update_pets(0, &mut killed_bosses, true);
            assert!(
                cast.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PetMoved {
                        pet_id: PlayerId(-1),
                        position: Position { x: 60, y: 0 },
                        ..
                    }
                )),
                "{target_kind}: {cast:?}"
            );
            assert!(
                cast.iter().any(|update| match target_kind {
                    "mob" => matches!(
                        update.event,
                        WorldEvent::PetMobDamaged {
                            skill_template_id: SkillTemplateId(9),
                            ..
                        }
                    ),
                    "player" => matches!(
                        update.event,
                        WorldEvent::PetPlayerDamaged {
                            skill_template_id: SkillTemplateId(9),
                            ..
                        }
                    ),
                    _ => matches!(
                        update.event,
                        WorldEvent::PetBossDamaged {
                            skill_template_id: SkillTemplateId(9),
                            ..
                        }
                    ),
                }),
                "{target_kind}: {cast:?}"
            );
            assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 90, "{target_kind}");
            assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 90, "{target_kind}");
            assert_eq!(
                zone.pets[&PlayerId(1)].skills[2]
                    .as_ref()
                    .unwrap()
                    .last_used_at_ms,
                Some(0)
            );
            assert_eq!(
                zone.pets[&PlayerId(1)].skills[0]
                    .as_ref()
                    .unwrap()
                    .last_used_at_ms,
                Some(0)
            );
            assert!(cast.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetSkillUsed {
                    skill_template_id: SkillTemplateId(0),
                    ..
                }
            )));
            assert!(!cast.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectApplied { effect_id: 33, .. }
            )));
            let shield = zone.update_pets(1, &mut killed_bosses, true);
            assert!(
                shield.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PetSkillUsed {
                        skill_template_id: SkillTemplateId(19),
                        ..
                    }
                )),
                "{target_kind}: {shield:?}"
            );
        }
    }

    #[test]
    fn pet_kaioken_kills_boss_through_normal_death_event() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut master = player(1);
        master.targeting.pk_type = PK_ALL;
        master.targeting.temporary_enemies.insert(PlayerId(-28));
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut definition = boss_definition(-28);
        definition.phases[0].max_hp = 1;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(9),
                skill_id: 51,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let updates = world.advance_time(Duration::from_millis(1));
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetBossDamaged {
                master_id: PlayerId(1),
                boss_id: -28,
                skill_template_id: SkillTemplateId(9),
                died: true,
                ..
            }
        )));
        assert!(
            updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. }))
        );
        assert!(!world.zones[&key].bosses[&-28].alive);
    }

    #[test]
    fn pet_kaioken_ai_with_low_hp_falls_through_to_shield() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.hp = 10;
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(9),
                skill_id: 51,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(19),
                skill_id: 120,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        let cast = zone.update_pets(0, &mut Vec::new(), true);
        assert!(!cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMobDamaged { .. }
                | WorldEvent::PetSkillUsed {
                    skill_template_id: SkillTemplateId(9) | SkillTemplateId(0),
                    ..
                }
        )));
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(19),
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 10);
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 90);
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[2]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            None
        );
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[0]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            None
        );
        assert_eq!(zone.mobs[0].hp, 1_000);
    }

    #[test]
    fn pet_recharge_from_slot_three_heals_over_time_before_shield() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        for participant in [player(1), player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.hp = 20;
        disciple.combat.mp = 20;
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(8),
                skill_id: 56,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 55_000,
            },
            None,
        ));
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(19),
                skill_id: 120,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        let started = zone.update_pets(0, &mut Vec::new(), true);
        assert!(started.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(8),
                pet_mp: 10,
                ..
            }
        )));
        assert!(started.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStarted {
                pet_id: PlayerId(-1),
                skill_id: 56,
                ..
            }
        ) && update.recipients.contains(&PlayerId(2))));
        assert_eq!(
            zone.pets[&PlayerId(1)].skills[2]
                .as_ref()
                .unwrap()
                .last_used_at_ms,
            Some(0)
        );
        assert!(zone.update_pets(500, &mut Vec::new(), true).is_empty());
        for tick in 1..=3 {
            let updates = zone.update_pets(tick * 1_000, &mut Vec::new(), true);
            assert!(updates.iter().any(|update| matches!(update.event,
                WorldEvent::PetRecharged { hp, mp, .. }
                    if hp == 20 + tick as i64 * 4 && mp == 10 + tick as i64 * 4
            )));
            assert!(!updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetSkillUsed {
                    skill_template_id: SkillTemplateId(19),
                    ..
                } | WorldEvent::PetRechargeStopped { .. }
            )));
        }
        let finished = zone.update_pets(4_000, &mut Vec::new(), true);
        assert!(finished.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRecharged { hp: 36, mp: 26, .. }
        )));
        assert!(finished.iter().any(|update| matches!(&update.event,
            WorldEvent::PetChat { pet_id: PlayerId(-1), text, .. }
                if text == "Phục hồi năng lượng 36%"
        )));
        assert!(finished.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStopped {
                pet_id: PlayerId(-1),
                ..
            }
        )));
        assert!(finished.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(19),
                pet_mp: 16,
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 36);
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 16);
        assert!(zone.pets[&PlayerId(1)].recharge.is_none());
    }

    #[test]
    fn pet_recharge_stops_on_control_and_sync_death_and_is_visible_to_late_joiner() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Protect, Position::default());
        disciple.combat.hp = 20;
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(8),
                skill_id: 56,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 55_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        zone.update_pets(0, &mut Vec::new(), true);
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStarted {
                pet_id: PlayerId(-1),
                skill_id: 56,
                ..
            }
        ) && update.recipients == [PlayerId(2)]));
        let zone = world.zones.get_mut(&key).unwrap();
        zone.pets.get_mut(&PlayerId(1)).unwrap().blinded_until_ms = Some(10_000);
        let stopped = zone.update_pets(1_000, &mut Vec::new(), true);
        assert!(stopped.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStopped {
                pet_id: PlayerId(-1),
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 20);
        zone.pets.get_mut(&PlayerId(1)).unwrap().blinded_until_ms = None;
        let restarted = zone.update_pets(55_000, &mut Vec::new(), true);
        assert!(restarted.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStarted {
                pet_id: PlayerId(-1),
                ..
            }
        )));
        let mut sync = zone.pets[&PlayerId(1)].sync_state();
        sync.combat.hp = 0;
        let dead = world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        assert!(dead.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStopped {
                pet_id: PlayerId(-1),
                ..
            }
        )));
    }

    #[test]
    fn pet_recharge_without_another_action_runs_up_to_ten_ticks() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.hp = 1;
        disciple.skills[2] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(8),
                skill_id: 56,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 55_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        zone.update_pets(0, &mut Vec::new(), true);
        for tick in 1..10 {
            let updates = zone.update_pets(tick * 1_000, &mut Vec::new(), true);
            assert!(
                !updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::PetRechargeStopped { .. }))
            );
            assert!(zone.pets[&PlayerId(1)].recharge.is_some());
        }
        let completed = zone.update_pets(10_000, &mut Vec::new(), true);
        assert!(completed.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetRechargeStopped {
                pet_id: PlayerId(-1),
                ..
            }
        )));
        assert_eq!(zone.pets[&PlayerId(1)].combat.hp, 41);
        assert!(zone.pets[&PlayerId(1)].recharge.is_none());
    }

    #[test]
    fn pet_monkey_from_slot_four_prepares_then_restores_stats_without_stacking() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.hp = 40;
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(13),
                skill_id: 86,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 120_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let start = world.advance_time(Duration::ZERO);
        assert!(start.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyPreparing {
                player_id: PlayerId(-1),
                skill_id: 86,
                ..
            }
        )));
        assert!(start.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(13),
                pet_mp: 90,
                ..
            }
        )));
        assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.max_hp, 100);
        assert!(
            !world
                .advance_time(Duration::from_millis(1_499))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let preparing = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(preparing.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyPreparing {
                player_id: PlayerId(-1),
                ..
            }
        )));
        let boundary = world.advance_time(Duration::from_millis(1));
        assert!(
            !boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        let transformed = world.advance_time(Duration::from_millis(1));
        assert!(transformed.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyTransformed {
                player_id: PlayerId(-1),
                skill_id: 86,
                head: 192,
                duration_ms: 60_000,
                ..
            }
        )));
        let pet = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!(
            (
                pet.combat.hp,
                pet.combat.max_hp,
                pet.combat.attack,
                pet.combat.mp
            ),
            (80, 140, 104, 90)
        );
        let sync = pet.sync_state();
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyAppearanceObserved {
                player_id: PlayerId(-1),
                ..
            }
        )));
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        let pet = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!(
            (pet.combat.hp, pet.combat.max_hp, pet.combat.attack),
            (80, 140, 104)
        );
        let boundary = world.advance_time(Duration::from_secs(60));
        assert!(
            !boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
        );
        assert_eq!(world.zones[&key].pets[&PlayerId(1)].combat.max_hp, 140);
        let reverted = world.advance_time(Duration::from_millis(1));
        assert!(reverted.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyReverted {
                player_id: PlayerId(-1),
                ..
            }
        )));
        let pet = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!(
            (pet.combat.hp, pet.combat.max_hp, pet.combat.attack),
            (80, 100, 100)
        );
    }

    #[test]
    fn pet_monkey_preparation_is_cancelled_by_sync_death() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(13),
                skill_id: 86,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 120_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        world.advance_time(Duration::ZERO);
        let mut sync = world.zones[&key].pets[&PlayerId(1)].sync_state();
        sync.combat.hp = 0;
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        let updates = world.advance_time(Duration::from_secs(2));
        assert!(!updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyTransformed {
                player_id: PlayerId(-1),
                ..
            }
        )));
        assert!(
            world.zones[&key].pets[&PlayerId(1)]
                .monkey_prepare_until_ms
                .is_none()
        );
    }

    #[test]
    fn pet_monkey_and_whistle_restore_base_stats_in_either_order() {
        for monkey_expires_first in [false, true] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            world
                .execute(WorldCommand::Join {
                    player: player(1),
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            world
                .execute(WorldCommand::RegisterPet {
                    pet: pet(1, PetStatus::Attack, Position::default()),
                })
                .unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            let disciple = zone.pets.get_mut(&PlayerId(1)).unwrap();
            disciple.combat.max_hp = 196;
            disciple.combat.hp = 196;
            disciple.combat.attack = 104;
            disciple.monkey_until_ms = Some(if monkey_expires_first { 10_000 } else { 20_000 });
            disciple.monkey_level = 1;
            disciple.monkey_head = Some(192);
            disciple.monkey_base_max_hp = Some(100);
            disciple.monkey_base_attack = Some(100);
            disciple.whistle_until_ms = Some(if monkey_expires_first { 20_000 } else { 10_000 });
            disciple.whistle_percent = 40;
            disciple.whistle_base_max_hp = Some(140);
            zone.update_skill_effects(10_000);
            assert_eq!(zone.pets[&PlayerId(1)].combat.max_hp, 196);
            zone.update_skill_effects(10_001);
            let disciple = &zone.pets[&PlayerId(1)];
            assert_eq!(disciple.combat.max_hp, 140);
            assert_eq!(disciple.combat.hp, 140);
            assert_eq!(
                disciple.combat.attack,
                if monkey_expires_first { 100 } else { 104 }
            );
            zone.update_skill_effects(20_000);
            assert_eq!(zone.pets[&PlayerId(1)].combat.max_hp, 140);
            zone.update_skill_effects(20_001);
            let disciple = &zone.pets[&PlayerId(1)];
            assert_eq!(
                (
                    disciple.combat.hp,
                    disciple.combat.max_hp,
                    disciple.combat.attack
                ),
                (100, 100, 100)
            );
            assert!(disciple.monkey_base_max_hp.is_none());
            assert!(disciple.whistle_base_max_hp.is_none());
        }
    }

    #[test]
    fn pet_egg_from_slot_four_spawns_follows_hits_and_expires() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(12),
                skill_id: 79,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        let cast = zone.update_pets(0, &mut Vec::new(), true);
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionSpawned {
                owner_id: PlayerId(-1),
                template_id: 8,
                hp: 30,
                ..
            }
        )));
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetSkillUsed {
                skill_template_id: SkillTemplateId(12),
                pet_mp: 90,
                ..
            }
        )));
        assert_eq!(
            zone.pets[&PlayerId(1)].egg_minion.as_ref().unwrap().damage,
            30
        );
        let hit = zone.update_pets(500, &mut Vec::new(), true);
        assert!(hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionAttackedMob {
                owner_id: PlayerId(-1),
                mob_index: 0,
                damage: 30,
                ..
            }
        )));
        assert!(
            !hit.iter()
                .any(|update| matches!(update.event, WorldEvent::EggMinionSpawned { .. }))
        );
        let expired = zone.update_skill_effects(120_000);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EggMinionDied {
                owner_id: PlayerId(-1),
                ..
            }
        )));
        assert!(zone.pets[&PlayerId(1)].egg_minion.is_none());
    }

    #[test]
    fn pet_egg_honors_player_limit_and_rewards_boss_kill_to_master() {
        for target_kind in ["player", "boss"] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            let mut master = player(1);
            master.targeting.pk_type = PK_ALL;
            master
                .targeting
                .temporary_enemies
                .extend([PlayerId(2), PlayerId(-28)]);
            world
                .execute(WorldCommand::Join {
                    player: master,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            if target_kind == "player" {
                let mut target = player(2);
                target.combat.max_hp = 1_000;
                target.combat.hp = 1_000;
                world
                    .execute(WorldCommand::Join {
                        player: target,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            } else {
                let mut definition = boss_definition(-28);
                definition.phases[0].max_hp = 110;
                world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                        position: Some(Position::default()),
                    })
                    .unwrap();
            }
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(12),
                    skill_id: 79,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 30_000,
                },
                None,
            ));
            disciple.activation_sets.immortal_egg_minion = target_kind == "boss";
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            world.advance_time(Duration::ZERO);
            let hit = world.advance_time(Duration::from_millis(500));
            assert!(
                hit.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::EggMinionAttackedPlayer {
                        owner_id: PlayerId(-1),
                        damage: 1..=30,
                        ..
                    }
                )),
                "{target_kind}: {hit:?}"
            );
            if target_kind == "boss" {
                assert!(
                    hit.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::EggMinionKilledBoss {
                            owner_id: PlayerId(1),
                            boss_id: -28,
                            ..
                        }
                    )),
                    "{hit:?}"
                );
                assert!(hit.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::BossLeft { boss_id: -28, .. }
                )));
            } else {
                let target = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(2))
                    .unwrap();
                target.combat.hp = 50;
                target.combat.defense = 10_000;
                let blocked =
                    world
                        .zones
                        .get_mut(&key)
                        .unwrap()
                        .update_pets(1_000, &mut Vec::new(), true);
                assert!(!blocked.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::EggMinionAttackedPlayer { .. }
                )));
            }
        }
    }

    #[test]
    fn pet_egg_cannot_finish_a_regular_mob() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 29)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.attack = 1;
        disciple.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 30,
            max_hp: 30,
            damage: 30,
            expires_at_ms: Some(120_000),
        });
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let hit = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_pets(500, &mut Vec::new(), true);
        assert!(
            hit.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetMobDamaged { mob_index: 0, .. }
            ))
        );
        assert!(
            !hit.iter()
                .any(|update| matches!(update.event, WorldEvent::EggMinionAttackedMob { .. }))
        );
        assert!(world.zones[&key].mobs[0].alive);
    }

    #[test]
    fn player_egg_recast_removes_old_minion_before_spawn_and_combat_sync_death_cleans_up() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut owner = player(1);
        owner.skills.insert(
            SkillTemplateId(12),
            ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(12),
                    skill_id: 79,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 30_000,
                },
                None,
            ),
        );
        owner.egg_minion = Some(WorldEggMinion {
            template_id: 11,
            hp: 42,
            max_hp: 42,
            damage: 42,
            expires_at_ms: Some(120_000),
        });
        for participant in [owner, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let cast = world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(12),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: nro_domain::TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        assert!(matches!(cast.updates[0].event,
            WorldEvent::SkillActivated { player_id: PlayerId(1), skill_id: 79, zone } if zone == key
        ));
        assert_eq!(cast.updates[0].recipients, [PlayerId(2)]);
        assert!(matches!(cast.updates[1].event,
            WorldEvent::EggMinionDied { owner_id: PlayerId(1), zone } if zone == key
        ));
        assert!(matches!(
            cast.updates[2].event,
            WorldEvent::EggMinionSpawned {
                owner_id: PlayerId(1),
                template_id: 8,
                hp: 30,
                ..
            }
        ));
        assert_eq!(cast.updates[1].recipients, [PlayerId(1), PlayerId(2)]);
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)]
                .egg_minion
                .as_ref()
                .unwrap()
                .hp,
            30
        );
        let mut combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        combat.hp = 0;
        let dead = world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat,
            })
            .unwrap();
        assert!(
            dead.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EggMinionDied { owner_id: PlayerId(1), zone } if zone == key
            ) && update.recipients == [PlayerId(1), PlayerId(2)])
        );
        assert!(world.zones[&key].players[&PlayerId(1)].egg_minion.is_none());
    }

    #[test]
    fn egg_stats_clip_at_java_int_max_before_scaling_for_player_and_pet() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let mut owner = player(1);
        owner.combat.max_hp = 10_000_000_000;
        owner.combat.hp = owner.combat.max_hp;
        owner.combat.attack = 10_000_000_000;
        owner.skills.insert(
            SkillTemplateId(12),
            ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(12),
                    skill_id: 85,
                    point: 7,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 30_000,
                },
                None,
            ),
        );
        world
            .execute(WorldCommand::Join {
                player: owner,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(12),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: nro_domain::TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        let expected = i64::from(i32::MAX) * 90 / 100;
        let player_egg = world.zones[&key].players[&PlayerId(1)]
            .egg_minion
            .as_ref()
            .unwrap();
        assert_eq!(
            (player_egg.template_id, player_egg.hp, player_egg.damage),
            (50, expected, expected)
        );

        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.combat.max_hp = 10_000_000_000;
        disciple.combat.hp = disciple.combat.max_hp;
        disciple.combat.attack = 10_000_000_000;
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(12),
                skill_id: 85,
                point: 7,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let updates = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_pets(0, &mut Vec::new(), true);
        assert!(updates.iter().any(|update| matches!(update.event,
            WorldEvent::EggMinionSpawned { owner_id: PlayerId(-1), hp, .. } if hp == expected
        )));
        let pet_egg = world.zones[&key].pets[&PlayerId(1)]
            .egg_minion
            .as_ref()
            .unwrap();
        assert_eq!(
            (pet_egg.template_id, pet_egg.hp, pet_egg.damage),
            (50, expected, expected)
        );

        let equipment = (0..5_u16)
            .map(|slot| nro_domain::ItemStack {
                slot,
                template_id: ItemTemplateId(i16::try_from(slot).unwrap()),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 132,
                    param: 0,
                }],
                created_at_ms: 0,
            })
            .collect::<Vec<_>>();
        let set_bonus = nro_domain::activation_set_bonuses(&equipment);
        assert_eq!(set_bonus.skill_damage_percent(SkillTemplateId(12)), 100);
        world.advance_time(Duration::from_millis(30_000));
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players.get_mut(&PlayerId(1)).unwrap().combat.attack = 1_500_000_000;
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.attack = 1_500_000_000;
        pet.activation_sets = set_bonus;
        pet.egg_minion = None;
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(12),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: nro_domain::TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: set_bonus,
                },
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)]
                .egg_minion
                .as_ref()
                .unwrap()
                .damage,
            expected
        );
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_pets(30_000, &mut Vec::new(), true);
        assert_eq!(
            world.zones[&key].pets[&PlayerId(1)]
                .egg_minion
                .as_ref()
                .unwrap()
                .damage,
            expected
        );
    }

    #[test]
    fn pet_egg_dies_in_the_same_response_as_the_lethal_mob_attack() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 100)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Follow, Position::default());
        disciple.combat.hp = 10;
        disciple.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 30,
            max_hp: 30,
            damage: 30,
            expires_at_ms: None,
        });
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let killed = world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id: PlayerId(1),
                raw_damage: 100,
            })
            .unwrap();
        assert!(killed.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetDamaged {
                pet_id: PlayerId(-1),
                died: true,
                ..
            }
        )));
        assert!(killed.updates.iter().any(|update| matches!(update.event,
            WorldEvent::EggMinionDied { owner_id: PlayerId(-1), zone } if zone == key
        )));
        assert!(world.zones[&key].pets[&PlayerId(1)].egg_minion.is_none());
    }

    #[test]
    fn egg_minions_leave_and_enter_zones_with_their_owners() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let new_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(1),
        };
        let mut world = World::new();
        for key in [old_key, new_key] {
            world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        }
        for (id, key) in [(1, old_key), (2, old_key), (3, new_key)] {
            world
                .execute(WorldCommand::Join {
                    player: player(id),
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let egg = WorldEggMinion {
            template_id: 8,
            hp: 30,
            max_hp: 30,
            damage: 30,
            expires_at_ms: Some(120_000),
        };
        world
            .zones
            .get_mut(&old_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .egg_minion = Some(egg.clone());
        let mut disciple = pet(1, PetStatus::Follow, Position::default());
        disciple.egg_minion = Some(egg);
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();

        let moved = world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: new_key.zone_id,
            })
            .unwrap();
        for owner_id in [PlayerId(1), PlayerId(-1)] {
            assert!(moved.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EggMinionLeft { owner_id: actual, zone } if actual == owner_id && zone == old_key
            ) && update.recipients == [PlayerId(2)]));
            assert!(moved.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EggMinionSpawned { owner_id: actual, zone, .. }
                    if actual == owner_id && zone == new_key
            ) && update.recipients == [PlayerId(3)]));
        }
        assert!(
            world.zones[&new_key].players[&PlayerId(1)]
                .egg_minion
                .is_some()
        );
        assert!(
            world.zones[&new_key].pets[&PlayerId(1)]
                .egg_minion
                .is_some()
        );
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert_eq!(
            visible
                .updates
                .iter()
                .filter(
                    |update| matches!(update.event, WorldEvent::EggMinionSpawned { .. })
                        && update.recipients == [PlayerId(1)]
                )
                .count(),
            2
        );

        let removed = world
            .execute(WorldCommand::RemovePet {
                master_id: PlayerId(1),
            })
            .unwrap();
        assert!(
            removed
                .updates
                .iter()
                .any(|update| matches!(update.event,
                    WorldEvent::EggMinionLeft { owner_id: PlayerId(-1), zone } if zone == new_key
                ) && update.recipients == [PlayerId(1), PlayerId(3)])
        );
        let left = world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert!(left.updates.iter().any(|update| matches!(update.event,
            WorldEvent::EggMinionLeft { owner_id: PlayerId(1), zone } if zone == new_key
        ) && update.recipients == [PlayerId(3)]));
    }

    #[test]
    fn pet_egg_goes_home_and_returns_or_expires_while_detached() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let new_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let home_key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        for expires_while_detached in [false, true] {
            let mut world = World::new();
            for key in [old_key, new_key, home_key] {
                world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            }
            for (id, key) in [(1, old_key), (2, old_key), (3, new_key), (4, home_key)] {
                world
                    .execute(WorldCommand::Join {
                        player: player(id),
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
            }
            let mut disciple = pet(1, PetStatus::Follow, Position::default());
            disciple.egg_minion = Some(WorldEggMinion {
                template_id: 8,
                hp: 30,
                max_hp: 30,
                damage: 30,
                expires_at_ms: Some(if expires_while_detached {
                    PET_GO_HOME_DELAY_MS / 2
                } else {
                    120_000
                }),
            });
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            world
                .execute(WorldCommand::ChangePetStatus {
                    master_id: PlayerId(1),
                    status: PetStatus::GoHome,
                })
                .unwrap();
            let moved = world
                .execute(WorldCommand::ChangeMap {
                    player_id: PlayerId(1),
                    map_id: new_key.map_id,
                    position: Position::default(),
                    preferred_zone: Some(new_key.zone_id),
                })
                .unwrap();
            assert!(moved.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EggMinionLeft { owner_id: PlayerId(-1), zone } if zone == old_key
            ) && update.recipients == [PlayerId(2)]));
            assert!(!moved.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EggMinionSpawned {
                    owner_id: PlayerId(-1),
                    ..
                }
            )));

            if expires_while_detached {
                let expired = world.advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS / 2));
                assert!(expired.iter().any(|update| matches!(update.event,
                    WorldEvent::EggMinionDied { owner_id: PlayerId(-1), zone } if zone == new_key
                ) && update.recipients == [PlayerId(1)]));
                assert!(world.detached_pets[&PlayerId(1)].egg_minion.is_none());
            }
            let home = world.advance_time(Duration::from_millis(if expires_while_detached {
                PET_GO_HOME_DELAY_MS / 2
            } else {
                PET_GO_HOME_DELAY_MS
            }));
            assert_eq!(home.iter().filter(|update| matches!(update.event,
                WorldEvent::EggMinionSpawned { owner_id: PlayerId(-1), zone, .. } if zone == home_key
            ) && update.recipients == [PlayerId(4)]).count(), usize::from(!expires_while_detached));
            assert_eq!(
                world.zones[&home_key].pets[&PlayerId(1)]
                    .egg_minion
                    .is_some(),
                !expires_while_detached
            );

            let returned = world
                .execute(WorldCommand::ChangePetStatus {
                    master_id: PlayerId(1),
                    status: PetStatus::Follow,
                })
                .unwrap();
            assert_eq!(returned.updates.iter().filter(|update| matches!(update.event,
                WorldEvent::EggMinionLeft { owner_id: PlayerId(-1), zone } if zone == home_key
            ) && update.recipients == [PlayerId(4)]).count(), usize::from(!expires_while_detached));
            assert_eq!(returned.updates.iter().filter(|update| matches!(update.event,
                WorldEvent::EggMinionSpawned { owner_id: PlayerId(-1), zone, .. } if zone == new_key
            ) && update.recipients == [PlayerId(1), PlayerId(3)]).count(), usize::from(!expires_while_detached));
            if !expires_while_detached {
                let mut sync = world.zones[&new_key].pets[&PlayerId(1)].sync_state();
                sync.skills[3] = None;
                let removed = world
                    .execute(WorldCommand::SyncPet {
                        master_id: PlayerId(1),
                        sync,
                    })
                    .unwrap();
                assert!(removed.updates.iter().any(|update| matches!(update.event,
                    WorldEvent::EggMinionDied { owner_id: PlayerId(-1), zone } if zone == new_key
                )));
                assert!(
                    world.zones[&new_key].pets[&PlayerId(1)]
                        .egg_minion
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn detached_pet_sync_removes_egg_if_skill_is_no_longer_learned() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let pet = world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap();
        pet.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(12),
                skill_id: 79,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 30_000,
            },
            None,
        ));
        pet.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 30,
            max_hp: 30,
            damage: 30,
            expires_at_ms: None,
        });
        let detached = world
            .zones
            .get_mut(&key)
            .unwrap()
            .leave_pet(PlayerId(1))
            .unwrap();
        let mut sync = detached.sync_state();
        sync.skills[3] = None;
        world.detached_pets.insert(PlayerId(1), detached);
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync,
            })
            .unwrap();
        assert!(world.detached_pets[&PlayerId(1)].egg_minion.is_none());
    }

    #[test]
    fn disciple_charm_doubles_pet_damage_only_against_mobs() {
        fn pet_mob_damage(charm_active: bool) -> i64 {
            let zone_key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::with_content(
                    zone_key.map_id,
                    zone_key.zone_id,
                    10,
                    vec![mob(0, 1_000)],
                ))
                .unwrap();
            world
                .execute(WorldCommand::Join {
                    player: player(1),
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.combat.attack = 50;
            disciple.disciple_charm_active = charm_active;
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            world
                .advance_time(Duration::from_millis(10))
                .into_iter()
                .find_map(|update| match update.event {
                    WorldEvent::PetMobDamaged { damage, .. } => Some(damage),
                    _ => None,
                })
                .unwrap()
        }

        fn pet_player_damage(charm_active: bool) -> i64 {
            let zone_key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world
                .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
                .unwrap();
            let mut master = player(1);
            master.targeting.pk_type = PK_ALL;
            master.targeting.temporary_enemies.insert(PlayerId(2));
            let mut target = player(2);
            target.position = Position { x: 100, y: 0 };
            for joined in [master, target] {
                world
                    .execute(WorldCommand::Join {
                        player: joined,
                        map_id: zone_key.map_id,
                        preferred_zone: Some(zone_key.zone_id),
                    })
                    .unwrap();
            }
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.combat.attack = 50;
            disciple.disciple_charm_active = charm_active;
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            world
                .advance_time(Duration::from_millis(10))
                .into_iter()
                .find_map(|update| match update.event {
                    WorldEvent::PetPlayerDamaged { damage, .. } => Some(damage),
                    _ => None,
                })
                .unwrap()
        }

        let normal = pet_mob_damage(false);
        let charmed = pet_mob_damage(true);
        assert_eq!(charmed, normal * 2);
        assert_eq!(pet_player_damage(false), pet_player_damage(true));
    }

    #[test]
    fn pet_prioritizes_the_nearest_java_eligible_player_before_mobs() {
        let mut nearby_mob = mob(0, 100);
        nearby_mob.position = Position { x: 20, y: 0 };
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                zone_key.map_id,
                zone_key.zone_id,
                10,
                vec![nearby_mob],
            ))
            .unwrap();
        let mut master = player(1);
        master.position = Position::default();
        master.targeting.pk_type = PK_ALL;
        let mut target = player(2);
        target.position = Position { x: 100, y: 0 };
        for joined in [master, target] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::SetTemporaryEnemy {
                victim_id: PlayerId(1),
                attacker_id: PlayerId(2),
            })
            .unwrap();
        let mut disciple = pet(1, PetStatus::Protect, Position::default());
        disciple.combat.attack = 50;
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(10));
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetPlayerDamaged {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                target_id: PlayerId(2),
                skill_template_id: SkillTemplateId(0),
                used_at_ms: 10,
                pet_mp: 99,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].mobs[0].hp, 100);
        assert!(world.zones[&zone_key].players[&PlayerId(2)].combat.hp < 100);
        assert!(
            world.zones[&zone_key].players[&PlayerId(2)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(-1))
        );
    }

    #[test]
    fn pet_requires_both_a_temporary_enemy_and_java_pvp_permission() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        let master = player(1);
        let mut target = player(2);
        target.position = Position { x: 100, y: 0 };
        for joined in [master, target] {
            world
                .execute(WorldCommand::Join {
                    player: joined,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::SetTemporaryEnemy {
                victim_id: PlayerId(1),
                attacker_id: PlayerId(2),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Attack, Position::default()),
            })
            .unwrap();

        assert!(
            world
                .advance_time(Duration::from_millis(10))
                .iter()
                .all(|update| !matches!(update.event, WorldEvent::PetPlayerDamaged { .. }))
        );
        world
            .execute(WorldCommand::UpdatePlayerTargeting {
                player_id: PlayerId(1),
                pk_type: PK_PVP,
                flag: 0,
                kill_target: None,
                pvp_opponents: vec![PlayerId(2)],
            })
            .unwrap();
        assert!(
            world
                .advance_time(Duration::from_millis(10))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetPlayerDamaged { .. }))
        );
    }

    #[test]
    fn pet_status_transitions_schedule_go_home_and_reject_early_return() {
        let (mut world, zone_key) = world_with_registered_pet(PetStatus::Follow);

        for status in [PetStatus::Protect, PetStatus::Attack] {
            let response = world
                .execute(WorldCommand::ChangePetStatus {
                    master_id: PlayerId(1),
                    status,
                })
                .unwrap();
            assert!(matches!(
                response.updates[0].event,
                WorldEvent::PetStatusChanged {
                    master_id: PlayerId(1),
                    status: actual,
                    ..
                } if actual == status
            ));
            assert_eq!(world.zones[&zone_key].pets[&PlayerId(1)].status, status);
        }

        let going_home = world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
            })
            .unwrap();
        assert!(matches!(
            going_home.updates[0].event,
            WorldEvent::PetStatusChanged {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
                ..
            }
        ));
        assert_eq!(
            world.zones[&zone_key].pets[&PlayerId(1)].status,
            PetStatus::GoHome
        );
        assert_eq!(
            world.execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::Follow,
            }),
            Err(WorldError::PetGoingHome(PlayerId(1)))
        );
        assert_eq!(
            world.execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position { x: -50, y: 0 }),
            }),
            Err(WorldError::AlreadyPresent)
        );

        assert!(
            world
                .advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS - 1))
                .is_empty()
        );
        assert_eq!(world.pet_count(), 1);
        let departed = world.advance_time(Duration::from_millis(1));
        assert!(matches!(
            departed.as_slice(),
            [WorldUpdate {
                event: WorldEvent::PetLeft {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    zone,
                    ..
                },
                ..
            }] if *zone == zone_key
        ));
        assert_eq!(world.pet_count(), 0);
    }

    #[test]
    fn pet_fusion_world_mutations_commit_atomically_and_restore_on_failure() {
        let (mut world, zone_key) = world_with_registered_pet(PetStatus::Protect);
        let original_combat = world.zones[&zone_key].players[&PlayerId(1)].combat.clone();
        let invalid = CombatStats {
            max_hp: 0,
            ..original_combat.clone()
        };
        assert!(matches!(
            world.execute(WorldCommand::DetachPetAndUpdateCombat {
                master_id: PlayerId(1),
                combat: invalid.clone(),
            }),
            Err(WorldError::Combat(_))
        ));
        assert_eq!(world.pet_count(), 1);
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].combat,
            original_combat
        );

        let fused_combat = CombatStats {
            hp: 200,
            max_hp: 200,
            mp: 300,
            max_mp: 300,
            attack: 200,
            defense: 0,
            critical_percent: 0,
        };
        world
            .execute(WorldCommand::DetachPetAndUpdateCombat {
                master_id: PlayerId(1),
                combat: fused_combat.clone(),
            })
            .unwrap();
        assert_eq!(world.pet_count(), 0);
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].combat,
            fused_combat
        );

        let replacement = pet(1, PetStatus::Protect, Position { x: -50, y: 0 });
        assert!(matches!(
            world.execute(WorldCommand::AttachPetAndUpdateCombat {
                pet: replacement.clone(),
                combat: invalid,
            }),
            Err(WorldError::Combat(_))
        ));
        assert_eq!(world.pet_count(), 0);
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].combat,
            fused_combat
        );

        let restored = world
            .execute(WorldCommand::AttachPetAndUpdateCombat {
                pet: replacement,
                combat: original_combat.clone(),
            })
            .unwrap();
        assert!(
            restored
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetJoined { .. }))
        );
        assert_eq!(world.pet_count(), 1);
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].combat,
            original_combat
        );
    }

    #[test]
    fn pet_can_be_registered_again_after_go_home_departure() {
        let (mut world, zone_key) = world_with_registered_pet(PetStatus::Follow);
        world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
            })
            .unwrap();
        let departed = world.advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS));
        assert!(matches!(
            departed.as_slice(),
            [WorldUpdate {
                event: WorldEvent::PetLeft {
                    master_id: PlayerId(1),
                    pet_id: PlayerId(-1),
                    zone,
                    ..
                },
                ..
            }] if *zone == zone_key
        ));
        assert_eq!(world.pet_count(), 0);

        let returned = world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position { x: -50, y: 0 }),
            })
            .unwrap();
        assert!(matches!(
            returned.updates.as_slice(),
            [
                WorldUpdate {
                    event: WorldEvent::PetJoined { .. },
                    ..
                },
                WorldUpdate {
                    event: WorldEvent::PetStatusChanged {
                        status: PetStatus::Follow,
                        ..
                    },
                    ..
                }
            ]
        ));
        assert_eq!(world.pet_count(), 1);
        assert_eq!(
            world.execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::Fusion,
            }),
            Err(WorldError::PetStatusUnsupported(PetStatus::Fusion))
        );
        assert_eq!(
            world.zones[&zone_key].pets[&PlayerId(1)].status,
            PetStatus::Follow
        );
    }

    fn world_with_arrived_home_pet() -> (World, ZoneKey, ZoneKey, Vec<WorldUpdate>) {
        let master_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let home_key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(master_key.map_id, master_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(home_key.map_id, home_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: master_key.map_id,
                preferred_zone: Some(master_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: home_key.map_id,
                preferred_zone: Some(home_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
            })
            .unwrap();

        assert!(
            world
                .advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS - 1))
                .is_empty()
        );
        let arrived = world.advance_time(Duration::from_millis(1));
        (world, master_key, home_key, arrived)
    }

    #[test]
    fn pet_patrols_the_java_home_coordinates() {
        let (mut world, master_key, home_key, arrived) = world_with_arrived_home_pet();
        assert!(arrived.iter().any(|update| matches!(
            update,
            WorldUpdate {
                event: WorldEvent::PetLeft { zone, .. },
                ..
            } if *zone == master_key
        )));
        assert!(arrived.iter().any(|update| matches!(
            update,
            WorldUpdate {
                recipients,
                event: WorldEvent::PetJoined { zone, .. },
            } if *zone == home_key && recipients == &[PlayerId(2)]
        )));
        assert!(arrived.iter().any(|update| matches!(
            update,
            WorldUpdate {
                event: WorldEvent::PetMoved {
                    zone,
                    position: Position { x: 250, y: 336 },
                    ..
                },
                ..
            } if *zone == home_key
        )));
        assert!(arrived.iter().any(|update| matches!(
            update,
            WorldUpdate {
                recipients,
                event: WorldEvent::PetHomePatrolChat { zone, .. },
            } if *zone == home_key && recipients == &[PlayerId(1)]
        )));
        assert_eq!(world.pet_count(), 1);
        assert!(!world.zones[&master_key].pets.contains_key(&PlayerId(1)));
        assert_eq!(
            world.zones[&home_key].pets[&PlayerId(1)].position,
            Position { x: 250, y: 336 }
        );

        assert!(
            world
                .advance_time(Duration::from_millis(PET_HOME_PATROL_INTERVAL_MS))
                .is_empty()
        );
        let second_patrol = world.advance_time(Duration::from_millis(1));
        assert!(second_patrol.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetMoved {
                position: Position { x: 200, y: 336 },
                ..
            }
        )));
    }

    #[test]
    fn pet_returns_from_its_home_map_to_the_master_zone() {
        let (mut world, master_key, home_key, _) = world_with_arrived_home_pet();
        let returned = world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::Follow,
            })
            .unwrap();
        assert!(matches!(
            returned.updates.as_slice(),
            [
                WorldUpdate {
                    event: WorldEvent::PetLeft { zone: left_zone, .. },
                    ..
                },
                WorldUpdate {
                    event: WorldEvent::PetJoined {
                        zone: joined_zone,
                        position: Position { x: -50, y: 0 },
                        ..
                    },
                    ..
                },
                WorldUpdate {
                    event: WorldEvent::PetStatusChanged {
                        status: PetStatus::Follow,
                        ..
                    },
                    ..
                }
            ] if *left_zone == home_key && *joined_zone == master_key
        ));
        assert!(world.zones[&home_key].pets.is_empty());
        assert_eq!(
            world.zones[&master_key].pets[&PlayerId(1)].status,
            PetStatus::Follow
        );
    }

    #[test]
    fn relocating_master_keeps_an_in_flight_pet_detached_until_home_arrival() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let home_key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(old_key.map_id, old_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(target_key.map_id, target_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(home_key.map_id, home_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
            })
            .unwrap();

        let relocated = world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: target_key.map_id,
                position: Position { x: 100, y: 336 },
                preferred_zone: Some(target_key.zone_id),
            })
            .unwrap();

        assert_eq!(world.location_of(PlayerId(1)), Some(target_key));
        assert_eq!(world.pet_count(), 0);
        assert!(relocated.updates.iter().any(
            |update| matches!(update.event, WorldEvent::PetLeft { zone, .. } if zone == old_key)
        ));
        assert!(
            !relocated
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetJoined { .. }))
        );

        let arrived_home = world.advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS));
        assert!(arrived_home.iter().any(
            |update| matches!(update.event, WorldEvent::PetJoined { zone, .. } if zone == home_key)
        ));
        assert!(
            !arrived_home.iter().any(
                |update| matches!(update.event, WorldEvent::PetJoined { zone, .. } if zone == target_key)
            )
        );
        assert_eq!(world.pet_count(), 1);
        assert_eq!(
            world.zones[&home_key].pets[&PlayerId(1)].status,
            PetStatus::GoHome
        );
    }

    #[test]
    fn pet_relocates_with_master_and_failed_pet_join_rolls_back_both_entities() {
        let old_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(old_key.map_id, old_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(target_key.map_id, target_key.zone_id))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 100, y: 200 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();
        let original_pet_position = Position { x: 50, y: 200 };
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, original_pet_position),
            })
            .unwrap();

        // Seed an inconsistent duplicate only to force the pet-join rollback branch.
        world.zones.get_mut(&target_key).unwrap().pets.insert(
            PlayerId(1),
            pet(1, PetStatus::Follow, Position { x: 900, y: 900 }),
        );
        assert_eq!(
            world.execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: target_key.map_id,
                position: Position { x: 400, y: 500 },
                preferred_zone: Some(target_key.zone_id),
            }),
            Err(WorldError::AlreadyPresent)
        );
        assert_eq!(world.location_of(PlayerId(1)), Some(old_key));
        assert!(world.zones[&old_key].players.contains_key(&PlayerId(1)));
        assert_eq!(
            world.zones[&old_key].pets[&PlayerId(1)].position,
            original_pet_position
        );
        assert!(!world.zones[&target_key].players.contains_key(&PlayerId(1)));

        world.zones.get_mut(&target_key).unwrap().pets.clear();
        let response = world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(1),
                map_id: target_key.map_id,
                position: Position { x: 400, y: 500 },
                preferred_zone: Some(target_key.zone_id),
            })
            .unwrap();
        assert_eq!(world.location_of(PlayerId(1)), Some(target_key));
        assert_eq!(
            world.zones[&target_key].pets[&PlayerId(1)].position,
            Position { x: 350, y: 500 }
        );
        assert!(response.updates.iter().any(
            |update| matches!(update.event, WorldEvent::PetLeft { zone, .. } if zone == old_key)
        ));
        assert!(response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetJoined { zone, .. } if zone == target_key
        )));
    }

    #[test]
    fn replacing_pet_and_changing_map_is_one_visible_world_transition() {
        let old_key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(old_key.map_id, old_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(target_key.map_id, target_key.zone_id))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 700, y: 336 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();
        let mut old_pet = pet(1, PetStatus::Protect, Position { x: 650, y: 336 });
        old_pet.name = "old disciple".to_owned();
        old_pet.egg_minion = Some(WorldEggMinion {
            template_id: 8,
            hp: 30,
            max_hp: 30,
            damage: 30,
            expires_at_ms: None,
        });
        world
            .execute(WorldCommand::RegisterPet { pet: old_pet })
            .unwrap();

        let mut mabu = pet(1, PetStatus::Follow, Position::default());
        mabu.name = "$Mabư".to_owned();
        mabu.gender = 1;
        mabu.egg_minion = Some(WorldEggMinion {
            template_id: 11,
            hp: 40,
            max_hp: 40,
            damage: 40,
            expires_at_ms: None,
        });
        let response = world
            .execute(WorldCommand::ReplacePetAndChangeMap {
                pet: mabu,
                map_id: target_key.map_id,
                position: Position { x: 400, y: 432 },
                preferred_zone: Some(target_key.zone_id),
            })
            .unwrap();

        assert_eq!(world.location_of(PlayerId(1)), Some(target_key));
        assert!(world.zones[&old_key].pets.is_empty());
        let live_pet = &world.zones[&target_key].pets[&PlayerId(1)];
        assert_eq!(live_pet.name, "$Mabư");
        assert_eq!(live_pet.gender, 1);
        assert_eq!(live_pet.status, PetStatus::Follow);
        assert_eq!(live_pet.position, Position { x: 350, y: 432 });
        assert_eq!(
            response
                .updates
                .iter()
                .filter(|update| matches!(update.event, WorldEvent::PetLeft { .. }))
                .count(),
            1
        );
        assert_eq!(
            response
                .updates
                .iter()
                .filter(|update| matches!(update.event,
                    WorldEvent::EggMinionLeft { owner_id: PlayerId(-1), zone } if zone == old_key
                ))
                .count(),
            1
        );
        assert!(response.updates.iter().any(|update| matches!(update.event,
            WorldEvent::EggMinionSpawned {
                owner_id: PlayerId(-1), zone, template_id: 11, ..
            } if zone == target_key
        )));
        assert!(response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetLeft { zone, .. } if zone == old_key
        )));
        assert!(response.updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::PetJoined { zone, name, .. }
                if *zone == target_key && name == "$Mabư"
        )));
        assert!(!response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetJoined { zone, .. } if zone == old_key
        )));
    }

    #[test]
    fn failed_pet_replacement_restores_the_complete_world_checkpoint() {
        let old_key = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        let target_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(old_key.map_id, old_key.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(target_key.map_id, target_key.zone_id))
            .unwrap();
        let mut master = player(1);
        master.position = Position { x: 700, y: 336 };
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: old_key.map_id,
                preferred_zone: Some(old_key.zone_id),
            })
            .unwrap();
        let old_position = Position { x: 650, y: 336 };
        let mut old_pet = pet(1, PetStatus::Protect, old_position);
        old_pet.name = "old disciple".to_owned();
        world
            .execute(WorldCommand::RegisterPet { pet: old_pet })
            .unwrap();
        world
            .zones
            .get_mut(&target_key)
            .unwrap()
            .players
            .insert(PlayerId(1), player(1));

        let mut mabu = pet(1, PetStatus::Follow, Position::default());
        mabu.name = "$Mabư".to_owned();
        assert_eq!(
            world.execute(WorldCommand::ReplacePetAndChangeMap {
                pet: mabu,
                map_id: target_key.map_id,
                position: Position { x: 400, y: 432 },
                preferred_zone: Some(target_key.zone_id),
            }),
            Err(WorldError::AlreadyPresent)
        );

        assert_eq!(world.location_of(PlayerId(1)), Some(old_key));
        assert_eq!(
            world.zones[&old_key].players[&PlayerId(1)].position,
            Position { x: 700, y: 336 }
        );
        let restored_pet = &world.zones[&old_key].pets[&PlayerId(1)];
        assert_eq!(restored_pet.name, "old disciple");
        assert_eq!(restored_pet.status, PetStatus::Protect);
        assert_eq!(restored_pet.position, old_position);
        assert!(world.zones[&target_key].pets.is_empty());
        assert!(world.zones[&target_key].players.contains_key(&PlayerId(1)));
    }

    #[test]
    fn boss_registration_spawn_and_presence_are_world_owned() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();

        let spawned = world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position { x: 25, y: 50 }),
            })
            .unwrap();

        assert_eq!(world.registered_boss_count(), 1);
        assert_eq!(world.boss_count(), 1);
        assert_eq!(spawned.location, Some(zone_key));
        assert!(spawned.updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::BossJoined {
                boss_id: -28,
                phase_index: 0,
                name,
                position: Position { x: 25, y: 50 },
                ..
            } if name == "Boss phase one"
        )));
        assert!(spawned.updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::BossChat { boss_id: -28, text, .. } if text == "Ready"
        )));

        let listed = world
            .execute(WorldCommand::ListBosses {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert_eq!(listed.updates.len(), 1);
        assert_eq!(listed.updates[0].recipients, [PlayerId(1)]);
        assert!(matches!(
            listed.updates[0].event,
            WorldEvent::BossJoined { boss_id: -28, .. }
        ));

        let inspected = world.execute(WorldCommand::InspectBosses).unwrap();
        assert_eq!(inspected.location, None);
        assert_eq!(inspected.updates.len(), 1);
        assert!(matches!(
            inspected.updates[0].event,
            WorldEvent::BossJoined {
                boss_id: -28,
                zone,
                position: Position { x: 25, y: 50 },
                ..
            } if zone == zone_key
        ));
    }

    #[test]
    fn spawning_a_boss_wakes_java_appear_with_another_companions() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();

        let mut parent = boss_definition(-28);
        parent.phases[0].companion_ids = vec![-29];
        let mut companion = boss_definition(-29);
        companion.phases[0].appear_type = WorldBossAppearType::AppearWithAnother;
        world
            .execute(WorldCommand::RegisterBoss { definition: parent })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: companion,
            })
            .unwrap();

        let spawned = world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position { x: 100, y: 200 }),
            })
            .unwrap();
        assert_eq!(world.boss_count(), 2);
        assert!(spawned.updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::BossJoined {
                boss_id: -29,
                position: Position { x: 70, y: 200 },
                phase_index: 0,
                ..
            }
        )));
        assert!(
            spawned
                .updates
                .iter()
                .any(|update| matches!(&update.event, WorldEvent::BossJoined { boss_id: -28, .. }))
        );
    }

    #[test]
    fn player_kills_boss_and_world_respawns_the_next_phase() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: fighter(1, 100),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        let killed = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(killed.updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::BossDamaged {
                player_id: PlayerId(1),
                boss_id: -28,
                boss_name,
                phase_index: 0,
                hp_remaining: 0,
                attacker_mp: 99,
                died: true,
                ..
            } if boss_name == "Boss phase one"
        )));
        assert!(
            killed
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. }))
        );
        assert!(
            world
                .execute(WorldCommand::ListBosses {
                    player_id: PlayerId(1),
                })
                .unwrap()
                .updates
                .is_empty()
        );

        let respawned = world.advance_time(Duration::from_millis(1));
        assert!(respawned.iter().any(|update| matches!(
            &update.event,
            WorldEvent::BossJoined {
                boss_id: -28,
                phase_index: 1,
                name,
                hp: 20,
                max_hp: 20,
                ..
            } if name == "Boss phase two"
        )));
    }

    #[test]
    fn next_boss_form_is_published_after_departure_in_the_same_combat_response() {
        let zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone.map_id, zone.zone_id))
            .unwrap();
        for id in [1, 2] {
            world
                .execute(WorldCommand::Join {
                    player: fighter(id, 100),
                    map_id: zone.map_id,
                    preferred_zone: Some(zone.zone_id),
                })
                .unwrap();
        }
        let mut definition = boss_definition(-28);
        definition.phases[1].appear_type = WorldBossAppearType::AnotherLevel;
        let mut final_phase = definition.phases[1].clone();
        final_phase.head = 30;
        final_phase.max_hp = 30;
        definition.phases[1].respawn_delay_ms = 0;
        definition.phases.push(final_phase);
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone.map_id,
                preferred_zone: Some(zone.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        for (attacker, phase, expected_hp, expected_head) in [(1, 1, 20, 20), (2, 2, 30, 30)] {
            let response = world
                .execute(WorldCommand::AttackPlayer {
                    attacker_id: PlayerId(attacker),
                    target_id: PlayerId(-28),
                })
                .unwrap();
            let left = response
                .updates
                .iter()
                .position(|update| {
                    matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. })
                })
                .unwrap();
            let joined = response
                .updates
                .iter()
                .position(|update| {
                    matches!(update.event, WorldEvent::BossJoined {
                        boss_id: -28, phase_index, hp, head, ..
                    } if phase_index == phase && hp == expected_hp && head == expected_head)
                })
                .expect("the next form must be included in the lethal hit response");
            assert!(left < joined);
            for player_id in [PlayerId(1), PlayerId(2)] {
                assert!(response.updates[left].recipients.contains(&player_id));
                assert!(response.updates[joined].recipients.contains(&player_id));
            }
            assert!(!world.advance_time(Duration::from_millis(1)).iter().any(|update| {
                matches!(update.event, WorldEvent::BossJoined { boss_id: -28, .. })
            }));
        }
    }

    #[test]
    fn undefeated_boss_expires_and_the_next_phase_spawns() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut definition = boss_definition(-28);
        definition.phases[0].skill_id = -1;
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        let before_deadline =
            world.advance_time(Duration::from_millis(DEFAULT_BOSS_LIFETIME_MS - 1));
        assert!(
            !before_deadline
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. }))
        );

        let expired = world.advance_time(Duration::from_millis(1));
        let left_index = expired
            .iter()
            .position(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -28, .. }))
            .expect("expired boss must leave the clients' zone");
        let joined_index = expired
            .iter()
            .position(|update| {
                matches!(
                    &update.event,
                    WorldEvent::BossJoined {
                        boss_id: -28,
                        phase_index: 1,
                        name,
                        hp: 20,
                        max_hp: 20,
                        ..
                    } if name == "Boss phase two"
                )
            })
            .expect("normal zero-delay lifecycle must spawn the next phase");
        assert!(left_index < joined_index);
        assert!(
            !expired
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossDamaged { .. }))
        );
        let boss = &world.zones[&zone_key].bosses[&-28];
        assert!(boss.alive);
        assert_eq!(boss.phase_index, 1);
        assert_eq!(boss.spawned_at_ms, DEFAULT_BOSS_LIFETIME_MS);
    }

    #[test]
    fn timed_out_parent_removes_companions_from_the_previous_phase() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut parent = boss_definition(-28);
        parent.phases[0].skill_id = -1;
        parent.phases[0].companion_ids = vec![-29];
        parent.phases[1].skill_id = -1;
        parent.phases[1].companion_ids.clear();
        let mut companion = boss_definition(-29);
        companion.phases.truncate(1);
        companion.phases[0].skill_id = -1;
        companion.phases[0].appear_type = WorldBossAppearType::AppearWithAnother;

        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition: parent })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: companion,
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        assert_eq!(world.boss_count(), 2);

        let expired = world.advance_time(Duration::from_millis(DEFAULT_BOSS_LIFETIME_MS));

        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossLeft {
                boss_id: -29,
                zone,
            } if zone == zone_key
        )));
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossJoined {
                boss_id: -28,
                phase_index: 1,
                ..
            }
        )));
        assert!(
            !expired
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -29, .. }))
        );
        assert_eq!(world.boss_count(), 1);
        assert!(!world.boss_locations.contains_key(&-29));
        assert!(!world.zones[&zone_key].bosses.contains_key(&-29));
    }

    #[test]
    fn killed_parent_removes_companions_before_the_next_phase() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut parent = boss_definition(-28);
        parent.phases[0].companion_ids = vec![-29];
        parent.phases[1].companion_ids.clear();
        let mut companion = boss_definition(-29);
        companion.phases.truncate(1);
        companion.phases[0].skill_id = -1;
        companion.phases[0].appear_type = WorldBossAppearType::AppearWithAnother;

        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: fighter(1, 100),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition: parent })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: companion,
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        let killed = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();

        assert!(
            killed
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -29, .. }))
        );
        assert!(
            !killed
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossDamaged { boss_id: -29, .. }))
        );
        assert!(!world.boss_locations.contains_key(&-29));
        assert!(!world.zones[&zone_key].bosses.contains_key(&-29));

        let respawned = world.advance_time(Duration::from_millis(1));
        assert!(respawned.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossJoined {
                boss_id: -28,
                phase_index: 1,
                ..
            }
        )));
        assert!(
            !respawned
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -29, .. }))
        );
        assert_eq!(world.boss_count(), 1);
    }

    #[test]
    fn pet_killed_parent_uses_the_old_phase_for_companion_cleanup() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut parent = boss_definition(-28);
        parent.phases[0].max_hp = 50;
        parent.phases[0].skill_id = -1;
        parent.phases[0].companion_ids = vec![-29];
        parent.phases[1].skill_id = -1;
        parent.phases[1].companion_ids.clear();
        let mut companion = boss_definition(-29);
        companion.phases.truncate(1);
        companion.phases[0].skill_id = -1;
        companion.phases[0].appear_type = WorldBossAppearType::AppearWithAnother;

        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: fighter(1, 1),
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition: parent })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: companion,
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();

        let killed = world.advance_time(Duration::from_millis(500));

        assert!(killed.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetBossDamaged {
                boss_id: -28,
                died: true,
                ..
            }
        )));
        assert!(
            killed
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossLeft { boss_id: -29, .. }))
        );
        assert!(!world.boss_locations.contains_key(&-29));
        assert!(!world.zones[&zone_key].bosses.contains_key(&-29));

        let respawned = world.advance_time(Duration::from_millis(1));
        assert!(respawned.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossJoined {
                boss_id: -28,
                phase_index: 1,
                ..
            }
        )));
        assert!(
            !respawned
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -29, .. }))
        );
        assert_eq!(world.boss_count(), 1);
    }

    #[test]
    fn boss_lifetime_and_respawn_progress_without_players_in_the_zone() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skill_id = -1;
        definition.phases[0].respawn_delay_ms = 1_000;
        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        assert!(
            world
                .advance_time(Duration::from_secs(DEFAULT_BOSS_LIFETIME_MS / 1_000))
                .is_empty()
        );
        let expired = &world.zones[&zone_key].bosses[&-28];
        assert!(!expired.alive);
        assert_eq!(expired.hp, 0);
        assert_eq!(
            expired.respawn_at_ms,
            Some(DEFAULT_BOSS_LIFETIME_MS + 1_000)
        );
        assert!(world.advance_time(Duration::from_millis(999)).is_empty());
        assert!(!world.zones[&zone_key].bosses[&-28].alive);

        let announcements = world.advance_time(Duration::from_millis(1));
        assert_eq!(announcements.len(), 1);
        assert!(matches!(
            announcements[0].event,
            WorldEvent::BossAppeared { boss_id: -28, .. }
        ));
        assert!(announcements[0].recipients.is_empty());
        let respawned = &world.zones[&zone_key].bosses[&-28];
        assert!(respawned.alive);
        assert_eq!(respawned.hp, respawned.max_hp);
        assert_eq!(respawned.spawned_at_ms, DEFAULT_BOSS_LIFETIME_MS + 1_000);

        assert!(
            world
                .advance_time(Duration::from_millis(DEFAULT_BOSS_LIFETIME_MS - 1))
                .is_empty()
        );
        assert!(world.zones[&zone_key].bosses[&-28].alive);
        assert!(world.advance_time(Duration::from_millis(1)).is_empty());
        assert!(!world.zones[&zone_key].bosses[&-28].alive);
    }

    #[test]
    fn empty_zone_respawn_restores_companions_for_the_new_phase() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut parent = boss_definition(-28);
        parent.phases.truncate(1);
        parent.phases[0].skill_id = -1;
        parent.phases[0].respawn_delay_ms = 1_000;
        parent.phases[0].companion_ids = vec![-29];
        let mut companion = boss_definition(-29);
        companion.phases.truncate(1);
        companion.phases[0].skill_id = -1;
        companion.phases[0].appear_type = WorldBossAppearType::AppearWithAnother;

        let mut world = World::new();
        world
            .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition: parent })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: companion,
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        assert_eq!(world.boss_count(), 2);

        assert!(
            world
                .advance_time(Duration::from_millis(DEFAULT_BOSS_LIFETIME_MS))
                .is_empty()
        );
        assert_eq!(world.boss_count(), 1);
        assert!(!world.zones[&zone_key].bosses[&-28].alive);

        let announcements = world.advance_time(Duration::from_secs(1));
        assert_eq!(announcements.len(), 2);
        assert!(announcements.iter().all(|update| {
            update.recipients.is_empty() && matches!(update.event, WorldEvent::BossAppeared { .. })
        }));
        assert!(world.zones[&zone_key].bosses[&-28].alive);
        assert!(world.zones[&zone_key].bosses[&-29].alive);
        assert_eq!(world.boss_count(), 2);
    }

    #[test]
    fn boss_hypnosis_blocks_actions_without_damage_and_expires() {
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 222,
            template_id: SkillTemplateId(22),
            point: 3,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 100,
            weight: 1,
            damage_percent: 100,
        }];
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        let updates = world.advance_time(Duration::from_millis(101));
        let activation = updates
            .iter()
            .position(|update| {
                matches!(
                    update.event,
                    WorldEvent::SkillActivated {
                        player_id: PlayerId(-28),
                        skill_id: 222,
                        ..
                    }
                ) && update.recipients == vec![PlayerId(1)]
            })
            .unwrap();
        let effect = updates
            .iter()
            .position(|update| {
                matches!(
                    update.event,
                    WorldEvent::EffectApplied {
                        player_id: PlayerId(1),
                        effect_id: 41,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(activation < effect);
        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(1),
                effect_id: 41,
                duration_ms: 7_000,
                ..
            }
        )));
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
        assert_eq!(
            world.execute(WorldCommand::ValidateSkillChannel {
                player_id: PlayerId(1),
            }),
            Err(WorldError::PlayerStunned)
        );
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied { effect_id: 41, .. }
        )));
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .state = BossState::Waiting;
        assert!(
            !world
                .advance_time(Duration::from_millis(7_000))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 41, .. }
                ))
        );
        assert!(
            world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(1),
                        effect_id: 41,
                        ..
                    }
                ))
        );
        assert!(
            world
                .execute(WorldCommand::ValidateSkillChannel {
                    player_id: PlayerId(1),
                })
                .is_ok()
        );
    }

    #[test]
    fn boss_fresh_target_pool_does_not_attack_hidden_players_or_draw_a_skill() {
        let mut world = world_with_boss_skill(0, 1, 0);
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let zone = world.zones.get_mut(&key).unwrap();
        for player in zone.players.values_mut() {
            player.effects = PlayerCombatEffects::default().with_wearing_invisibility(true);
        }
        zone.bosses.get_mut(&-28).unwrap().target_cache =
            crate::boss_target::BossTargetCache::default();
        let updates = world.advance_time(Duration::from_millis(6_000));
        assert!(!updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged { .. } | WorldEvent::BossPetDamaged { .. }
        )));
        let zone = &world.zones[&key];
        assert!(
            zone.players
                .values()
                .all(|player| player.is_invisible() && player.combat.hp == 100)
        );
        let boss = &zone.bosses[&-28];
        assert!(boss.target_cache.target.is_none());
        assert!(boss.selected_skill_index.is_none());
        assert_eq!(boss.skill_selection_count, 0);
        let row = include_str!("../testdata/boss_target_cache_java.tsv")
            .lines()
            .skip(1)
            .find(|row| row.starts_with("0\t1\t0\t"))
            .unwrap();
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(
            boss.target_cache.timeout_ms,
            fields[10].parse::<u64>().unwrap()
        );
        assert_eq!(world.random.draws, fields[11].parse::<u64>().unwrap());
    }

    #[test]
    fn boss_zone_target_order_and_pet_damage_route_match_fresh_java_cache_choices() {
        let mut checked = 0;
        for row in include_str!("../testdata/boss_target_cache_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            if fields[1] != "0" || fields[2] != "0" {
                continue;
            }
            let seed = fields[0].parse::<i64>().unwrap();
            let mut random = JavaRandom::new(seed);
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut zone = Zone::new(key.map_id, key.zone_id);
            for (id, x) in [(30, 20), (10, 40)] {
                let mut target = player(id);
                target.position = Position { x, y: 0 };
                zone.join(target).unwrap();
            }
            zone.join_home_pet(pet(40, PetStatus::Follow, Position { x: 60, y: 0 }))
                .unwrap();
            let mut definition = boss_definition(-28);
            definition.phases.truncate(1);
            let boss =
                WorldBoss::from_definition(definition, 0, key, Position::default(), 0).unwrap();
            zone.bosses.insert(-28, boss);
            let updates = zone.update_bosses(101, &mut Vec::new(), true, &mut random);
            let expected = PlayerId(fields[6].parse::<i64>().unwrap());
            assert_eq!(
                zone.boss_target_order,
                vec![
                    crate::boss_target::BossTargetKey::Player(PlayerId(30)),
                    crate::boss_target::BossTargetKey::Player(PlayerId(10)),
                    crate::boss_target::BossTargetKey::Pet(PlayerId(40)),
                ]
            );
            let victims = updates
                .iter()
                .filter_map(|update| match update.event {
                    WorldEvent::BossPlayerDamaged {
                        target_id,
                        damage: 10,
                        hp_remaining: 90,
                        ..
                    } => Some(target_id),
                    WorldEvent::BossPetDamaged {
                        pet_id,
                        master_id: PlayerId(40),
                        damage: 10,
                        hp_remaining: 90,
                        ..
                    } => Some(pet_id),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(victims, vec![expected], "{row}");
            assert_eq!(
                zone.bosses[&-28].target_cache.timeout_ms,
                fields[10].parse::<u64>().unwrap(),
                "{row}"
            );
            assert_eq!(random.draws, fields[11].parse::<u64>().unwrap(), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 6);
    }

    #[test]
    fn boss_zone_cache_preserves_a_returned_object_but_resamples_a_same_id_replacement() {
        for replace in [false, true] {
            let mut world = world_with_boss_skill(0, 1, 0);
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let zone = world.zones.get_mut(&key).unwrap();
            let returned = zone.leave(PlayerId(1)).unwrap();
            zone.join(if replace { player(1) } else { returned })
                .unwrap();
            let updates = zone.update_bosses(101, &mut Vec::new(), true, &mut world.random);
            assert!(updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::BossPlayerDamaged {
                    target_id: PlayerId(1),
                    ..
                }
            )));
            assert_eq!(
                zone.bosses[&-28].target_cache.last_target_at_ms,
                if replace { 101 } else { 0 }
            );
            let reference = include_str!("../testdata/boss_zone_attack_java.tsv")
                .lines()
                .skip(1)
                .map(|row| row.split('\t').collect::<Vec<_>>())
                .find(|fields| fields[0] == if replace { "3" } else { "2" } && fields[8] == "2")
                .unwrap();
            assert_eq!(world.random.draws, reference[22].parse::<u64>().unwrap());
        }
    }

    fn boss_with_only_visible_pet(template_id: i16) -> (World, ZoneKey) {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players.get_mut(&PlayerId(1)).unwrap().effects =
            PlayerCombatEffects::default().with_wearing_invisibility(true);
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.skills.clear();
        pet.selected_skill = None;
        world.advance_time(Duration::from_millis(6_000));
        assert!(world.zones[&key].players[&PlayerId(1)].is_invisible());
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 223,
            template_id: SkillTemplateId(template_id),
            point: 1,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 0,
            weight: 0,
            damage_percent: 100,
        }];
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        (world, key)
    }

    fn pet_event_actor(event: &WorldEvent) -> Option<&PetActorContext> {
        match event {
            WorldEvent::PetJoined { actor, .. }
            | WorldEvent::PetLeft { actor, .. }
            | WorldEvent::PetStatusChanged { actor, .. }
            | WorldEvent::PetStateObserved { actor, .. }
            | WorldEvent::BossPetDamaged { actor, .. } => Some(actor),
            _ => None,
        }
    }

    #[test]
    fn pet_source_presence_is_shared_by_status_and_state_then_changes_only_on_departure_or_join() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let initial = world.pet_presence[&PlayerId(1)].2;
        assert_eq!(initial.zone, Some(key));
        assert_ne!(initial.sequence, 0);
        let changed = world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::Protect,
            })
            .unwrap();
        let status = changed
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap();
        assert_eq!(status.presence, initial);
        assert!(status.sequence > initial.sequence);
        let retained = world.zones[&key].pets[&PlayerId(1)].clone();
        let observed = world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync: retained.sync_state(),
            })
            .unwrap();
        let frozen = observed
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap()
            .clone();
        assert_eq!(frozen.presence, initial);
        assert!(frozen.sequence > status.sequence);
        let removed = world
            .execute(WorldCommand::RemovePet {
                master_id: PlayerId(1),
            })
            .unwrap();
        let departed = removed
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap();
        assert_eq!(
            departed.presence,
            PetPresenceContext {
                sequence: departed.sequence,
                zone: None
            }
        );
        assert!(departed.sequence > frozen.sequence);
        let returned = world
            .execute(WorldCommand::RegisterPet { pet: retained })
            .unwrap();
        let contexts = returned
            .updates
            .iter()
            .filter_map(|update| pet_event_actor(&update.event))
            .collect::<Vec<_>>();
        assert_eq!(contexts.len(), 2);
        let joined = contexts[0];
        assert_eq!(
            joined.presence,
            PetPresenceContext {
                sequence: joined.sequence,
                zone: Some(key)
            }
        );
        assert_eq!(contexts[1].presence, joined.presence);
        assert!(joined.sequence > departed.sequence && contexts[1].sequence > joined.sequence);
        assert!(contexts.iter().all(
            |actor| actor.identity == frozen.identity && actor.session_id == frozen.session_id
        ));
        assert_eq!(frozen.presence, initial);
    }

    #[test]
    fn ordinary_pet_departures_keep_source_stamps_but_do_not_broadcast_offline() {
        for map_type in [0, 1] {
            for scenario in 0..6 {
                let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
                world.zones.get_mut(&key).unwrap().map_type = map_type;
                world
                    .execute(WorldCommand::Join {
                        player: player(2),
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
                let retained = world.zones[&key].pets[&PlayerId(1)].clone();
                let identity = retained.actor_identity();
                let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
                let updates = match scenario {
                    0 => {
                        world
                            .execute(WorldCommand::RemovePet {
                                master_id: PlayerId(1),
                            })
                            .unwrap()
                            .updates
                    }
                    1 => {
                        world
                            .execute(WorldCommand::ReplacePetAndUpdateCombat {
                                pet: pet(1, PetStatus::Follow, Position::default()),
                                combat,
                            })
                            .unwrap()
                            .updates
                    }
                    2 => {
                        world
                            .execute(WorldCommand::FusePetAndUpdateCombat {
                                pet: retained,
                                combat,
                            })
                            .unwrap()
                            .updates
                    }
                    3 => {
                        world
                            .execute(WorldCommand::Leave {
                                player_id: PlayerId(1),
                            })
                            .unwrap()
                            .updates
                    }
                    4 => {
                        world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
                        world
                            .execute(WorldCommand::ChangeZone {
                                player_id: PlayerId(1),
                                zone_id: ZoneId(1),
                            })
                            .unwrap()
                            .updates
                    }
                    5 => {
                        world.add_zone(Zone::new(MapId(21), ZoneId(0))).unwrap();
                        world
                            .execute(WorldCommand::ChangePetStatus {
                                master_id: PlayerId(1),
                                status: PetStatus::GoHome,
                            })
                            .unwrap();
                        world.advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS))
                    }
                    _ => unreachable!(),
                };
                let departures = updates
                    .iter()
                    .filter(|update| matches!(update.event, WorldEvent::PetLeft { .. }))
                    .collect::<Vec<_>>();
                assert_eq!(
                    departures.len(),
                    1,
                    "map_type={map_type} scenario={scenario}"
                );
                let update = departures[0];
                assert_eq!(
                    update.recipients.is_empty(),
                    map_type == 1,
                    "map_type={map_type} scenario={scenario}"
                );
                let WorldEvent::PetLeft { zone, actor, .. } = &update.event else {
                    unreachable!()
                };
                assert_eq!(*zone, key);
                assert_eq!(actor.identity, identity);
                assert_ne!(actor.sequence, 0);
                assert_eq!(
                    actor.presence,
                    PetPresenceContext {
                        sequence: actor.sequence,
                        zone: None
                    }
                );
            }
        }
    }

    #[test]
    fn world_departure_authorization_is_exact_and_shared_only_by_departure_reply_clones() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let retained = world.zones[&key].pets[&PlayerId(1)].clone();
        let observed = world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync: retained.sync_state(),
            })
            .unwrap();
        assert!(
            observed
                .updates
                .iter()
                .filter_map(|update| pet_event_actor(&update.event))
                .all(|actor| actor.departure.is_none())
        );
        let response = world
            .execute(WorldCommand::RemovePet {
                master_id: PlayerId(1),
            })
            .unwrap();
        let actor = response
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap();
        let authorization = actor.departure.as_ref().unwrap();
        assert!(authorization.authorizes(PlayerId(1), PlayerId(-1), key, actor));
        assert!(!authorization.authorizes(PlayerId(2), PlayerId(-1), key, actor));
        assert!(!authorization.authorizes(PlayerId(1), PlayerId(-2), key, actor));
        let mut changed = actor.clone();
        changed.sequence += 1;
        assert!(!authorization.authorizes(PlayerId(1), PlayerId(-1), key, &changed));
        let cloned = response.clone();
        let cloned_actor = cloned
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap();
        let cloned_authorization = cloned_actor.departure.as_ref().unwrap();
        authorization.record_published(100);
        assert!(cloned_authorization.was_published(100));
        assert!(!cloned_authorization.was_published(101));
        assert_eq!(response, cloned);
        let returned = world
            .execute(WorldCommand::RegisterPet { pet: retained })
            .unwrap();
        assert!(
            returned
                .updates
                .iter()
                .filter_map(|update| pet_event_actor(&update.event))
                .all(|actor| actor.departure.is_none())
        );
        assert!(authorization.authorizes(PlayerId(1), PlayerId(-1), key, actor));
    }

    #[test]
    fn player_publication_seals_are_exact_and_recipient_receipts_are_shared_by_reply_clones() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let mut observer = player(2);
        observer.session_id = 77;
        let joined = world
            .execute(WorldCommand::Join {
                player: observer,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let WorldEvent::PlayerJoined {
            actor: observer_actor,
            ..
        } = &joined.updates[0].event
        else {
            unreachable!()
        };
        let departed = world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(1),
            })
            .unwrap();
        let WorldEvent::PlayerLeft {
            player_id,
            zone,
            actor,
        } = &departed.updates[0].event
        else {
            unreachable!()
        };
        let authorization = actor.publication.as_ref().unwrap();
        assert!(authorization.authorizes(*player_id, *zone, actor));
        assert!(authorization.authorizes_recipient(PlayerId(2), 77, observer_actor));
        assert!(!authorization.authorizes_recipient(PlayerId(2), 78, observer_actor));
        for variant in 0..8 {
            let mut changed = actor.clone();
            match variant {
                0 => changed.identity = ActorIdentity::default(),
                1 => changed.session_id += 1,
                2 => changed.zone.zone_id = ZoneId(9),
                3 => changed.sequence += 1,
                4 => changed.presence.sequence += 1,
                5 => changed.presence.zone = Some(key),
                6 => changed.source = crate::player_publication::PlayerPublicationSource::default(),
                7 => changed.sequence = 0,
                _ => unreachable!(),
            }
            assert!(
                !authorization.authorizes(*player_id, *zone, &changed),
                "variant={variant}"
            );
        }
        assert!(!authorization.authorizes(PlayerId(9), *zone, actor));
        let cloned = departed.clone();
        let WorldEvent::PlayerLeft {
            actor: cloned_actor,
            ..
        } = &cloned.updates[0].event
        else {
            unreachable!()
        };
        authorization.record_published(77);
        assert!(cloned_actor.publication.as_ref().unwrap().was_published(77));
        assert!(!authorization.was_published(78));
    }

    #[test]
    fn player_publication_migration_cohort_expires_on_a_later_membership_but_not_a_same_area_noop()
    {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
        let moved = world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: ZoneId(1),
            })
            .unwrap();
        let actors = moved
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::PlayerLeft { actor, .. } | WorldEvent::PlayerJoined { actor, .. } => {
                    Some(actor)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(actors.len(), 2);
        assert!(actors[0].sequence < actors[1].sequence);
        for actor in &actors {
            let authorization = actor.publication.as_ref().unwrap();
            assert!(authorization.authorizes(PlayerId(1), actor.zone, actor));
            assert_eq!(authorization.latest_presence(), actors[1].presence);
        }
        assert!(
            world
                .execute(WorldCommand::ChangeZone {
                    player_id: PlayerId(1),
                    zone_id: ZoneId(1)
                })
                .unwrap()
                .updates
                .is_empty()
        );
        assert!(
            actors
                .iter()
                .all(|actor| actor.publication.as_ref().unwrap().is_current())
        );
        let returned = world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: key.zone_id,
            })
            .unwrap();
        assert!(
            actors
                .iter()
                .all(|actor| !actor.publication.as_ref().unwrap().is_current())
        );
        let current = returned
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerJoined { actor, .. } => Some(actor),
                _ => None,
            })
            .unwrap();
        assert!(current.sequence > actors[1].sequence);
        assert_eq!(current.presence.zone, Some(key));
    }

    fn combat_action_fighter(session_id: u64) -> WorldPlayer {
        let mut source = fighter(1, 20);
        source.session_id = session_id;
        source.targeting.pk_type = PK_ALL;
        source.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 106,
                point: 1,
                skill_type: 3,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        source
    }

    fn world_with_player_combat_action() -> (World, PlayerCombatAuthorization) {
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![mob(0, 1_000), mob(1, 1_000)],
            ))
            .unwrap();
        world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        let joined = world
            .execute(WorldCommand::Join {
                player: combat_action_fighter(11),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let source = joined
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerJoined { actor, .. } => actor.publication.clone(),
                _ => None,
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(2),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        (world, source.capture_combat_authorization().unwrap())
    }

    fn player_combat_action_state() -> PlayerCombatStateUpdate {
        PlayerCombatStateUpdate {
            effects: PlayerCombatEffects::default(),
            stamina: 417,
            technique: TechniqueBonuses::default(),
            core: TechniqueCore::None,
            activation_sets: ActivationSetBonuses::default(),
        }
    }

    fn player_combat_action_command(kind: usize, player_id: PlayerId) -> WorldCommand {
        match kind {
            0 => WorldCommand::AttackMob {
                player_id,
                mob_index: 0,
            },
            1 => WorldCommand::AttackMobWithState {
                player_id,
                mob_index: 0,
                combat_state: player_combat_action_state(),
            },
            2 => WorldCommand::AttackPlayer {
                attacker_id: player_id,
                target_id: PlayerId(2),
            },
            3 => WorldCommand::AttackPlayerWithState {
                attacker_id: player_id,
                target_id: PlayerId(2),
                combat_state: player_combat_action_state(),
            },
            4 => WorldCommand::ExecuteSkillNotFocus {
                player_id,
                template_id: SkillTemplateId(6),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: player_combat_action_state(),
            },
            5 => WorldCommand::SelectSkill {
                player_id,
                template_id: SkillTemplateId(6),
            },
            _ => panic!("unsupported combat action fixture"),
        }
    }

    #[test]
    fn player_combat_actions_accept_current_unbound_and_bound_sources() {
        for bound in [false, true] {
            for kind in 0..6 {
                let (mut world, captured) = world_with_player_combat_action();
                if bound {
                    world
                        .execute(WorldCommand::SetPlayerCombatScope {
                            player_id: PlayerId(1),
                            scope: ActorIdentity::default(),
                        })
                        .unwrap();
                }
                let authorization = captured
                    .source_authorization()
                    .capture_combat_authorization()
                    .unwrap();
                let action = authorization
                    .authorize(player_combat_action_command(kind, PlayerId(1)))
                    .unwrap();
                let response = world
                    .execute(WorldCommand::PlayerCombatAction { action })
                    .unwrap();
                let zone = &world.zones[&ZoneKey {
                    map_id: MapId(0),
                    zone_id: ZoneId(0),
                }];
                match kind {
                    0 | 1 => assert!(zone.mobs[0].hp < 1_000),
                    2 | 3 => assert!(zone.players[&PlayerId(2)].combat.hp < 100),
                    4 => assert!(zone.players[&PlayerId(2)].blinded_until_ms.is_some()),
                    5 => assert_eq!(
                        zone.players[&PlayerId(1)].selected_skill,
                        Some(SkillTemplateId(6))
                    ),
                    _ => unreachable!(),
                }
                assert!(!response.updates.is_empty(), "bound={bound} kind={kind}");
                if matches!(kind, 2 | 3) {
                    let observation = response
                        .updates
                        .iter()
                        .find_map(|update| match &update.event {
                            WorldEvent::PlayerCombatObserved { observation } => Some(observation),
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(observation.scope().is_some(), bound);
                    assert!(observation.source_authorization().is_current());
                }
            }
        }
    }

    #[test]
    fn player_combat_actions_reject_replacement_roundtrip_and_scope_rebind_before_mutation() {
        for transition in [
            "new_sid",
            "reused_sid",
            "map_roundtrip",
            "zone_roundtrip",
            "first_scope",
            "new_scope",
        ] {
            for kind in 0..6 {
                let (mut world, unbound) = world_with_player_combat_action();
                if transition == "new_scope" {
                    world
                        .execute(WorldCommand::SetPlayerCombatScope {
                            player_id: PlayerId(1),
                            scope: ActorIdentity::default(),
                        })
                        .unwrap();
                }
                let authorization = unbound
                    .source_authorization()
                    .capture_combat_authorization()
                    .unwrap();
                let action = authorization
                    .authorize(player_combat_action_command(kind, PlayerId(1)))
                    .unwrap();
                match transition {
                    "new_sid" | "reused_sid" => {
                        world
                            .execute(WorldCommand::LeaveSession {
                                player_id: PlayerId(1),
                                session_id: 11,
                            })
                            .unwrap();
                        let session_id = if transition == "new_sid" { 12 } else { 11 };
                        world
                            .execute(WorldCommand::Join {
                                player: combat_action_fighter(session_id),
                                map_id: MapId(0),
                                preferred_zone: Some(ZoneId(0)),
                            })
                            .unwrap();
                    }
                    "map_roundtrip" => {
                        for map_id in [MapId(1), MapId(0)] {
                            world
                                .execute(WorldCommand::ChangeMap {
                                    player_id: PlayerId(1),
                                    map_id,
                                    position: Position::default(),
                                    preferred_zone: Some(ZoneId(0)),
                                })
                                .unwrap();
                        }
                    }
                    "zone_roundtrip" => {
                        for zone_id in [ZoneId(1), ZoneId(0)] {
                            world
                                .execute(WorldCommand::ChangeZone {
                                    player_id: PlayerId(1),
                                    zone_id,
                                })
                                .unwrap();
                        }
                    }
                    "first_scope" | "new_scope" => {
                        world
                            .execute(WorldCommand::SetPlayerCombatScope {
                                player_id: PlayerId(1),
                                scope: ActorIdentity::default(),
                            })
                            .unwrap();
                        assert!(authorization.source_authorization().is_current());
                    }
                    _ => unreachable!(),
                }
                let before = format!("{world:?}");
                assert_eq!(
                    world.execute(WorldCommand::PlayerCombatAction { action }),
                    Err(WorldError::PlayerNotFound),
                    "{transition} kind={kind}"
                );
                assert_eq!(format!("{world:?}"), before, "{transition} kind={kind}");
                let key = world.location_of(PlayerId(1)).unwrap();
                let mut actor = world.zones[&key].players[&PlayerId(1)].actor_context(key);
                assert!(actor.seal_current(PlayerId(1)));
                let current = actor
                    .publication
                    .unwrap()
                    .capture_combat_authorization()
                    .unwrap();
                let action = current
                    .authorize(player_combat_action_command(kind, PlayerId(1)))
                    .unwrap();
                assert!(
                    world
                        .execute(WorldCommand::PlayerCombatAction { action })
                        .is_ok(),
                    "{transition} kind={kind}"
                );
            }
        }
    }

    #[test]
    fn player_combat_authorization_rejects_foreign_unsupported_and_nested_commands() {
        let (mut world, authorization) = world_with_player_combat_action();
        let before = format!("{world:?}");
        for kind in 0..6 {
            assert!(
                authorization
                    .authorize(player_combat_action_command(kind, PlayerId(2)))
                    .is_none()
            );
        }
        let current = authorization
            .authorize(player_combat_action_command(0, PlayerId(1)))
            .unwrap();
        for command in [
            WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 20, y: 30 },
            },
            WorldCommand::Leave {
                player_id: PlayerId(1),
            },
            WorldCommand::SetPlayerCombatScope {
                player_id: PlayerId(1),
                scope: ActorIdentity::default(),
            },
            WorldCommand::UpdatePlayerCombatState {
                player_id: PlayerId(1),
                effects: PlayerCombatEffects::default(),
                stamina: 999,
            },
            WorldCommand::PlayerAction {
                authorization: authorization.source_authorization().clone(),
                command: Box::new(player_combat_action_command(0, PlayerId(1))),
            },
            WorldCommand::PlayerCombatAction {
                action: current.clone(),
            },
        ] {
            assert!(authorization.authorize(command).is_none());
        }
        assert_eq!(format!("{world:?}"), before);
        assert!(
            world
                .execute(WorldCommand::PlayerCombatAction { action: current })
                .is_ok()
        );
    }

    #[test]
    fn player_combat_action_seals_the_entire_body_and_rejects_a_foreign_scope_source() {
        let (world, authorization) = world_with_player_combat_action();
        let key = world.location_of(PlayerId(1)).unwrap();
        let scope = world.zones[&key].players[&PlayerId(1)]
            .combat_observation_scope
            .clone();
        let mut original = WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(26),
            status: 21,
            target_id: Some(PlayerId(2)),
            aim: Some(SpecialSkillAim {
                dir: -1,
                dx: 12,
                dy: 34,
                x: 56,
                y: 78,
            }),
            combat_state: player_combat_action_state(),
        };
        let expected = original.clone();
        let action = authorization.authorize(original.clone()).unwrap();
        let WorldCommand::ExecuteSkillNotFocus {
            player_id,
            template_id,
            status,
            target_id,
            aim,
            combat_state,
        } = &mut original
        else {
            unreachable!()
        };
        *player_id = PlayerId(2);
        *template_id = SkillTemplateId(6);
        *status = 0;
        *target_id = None;
        *aim = None;
        combat_state.stamina = 999;
        combat_state.core = TechniqueCore::Truth;
        assert_ne!(original, expected);
        let foreign = crate::combat_observation::CombatObservationScopeSource::default();
        assert_eq!(action.execute_if_current(&foreign, |_| 7), None);
        assert_eq!(action.skill_template(), Some(SkillTemplateId(26)));
        assert_eq!(
            action.execute_if_current(&scope, |command| {
                assert_eq!(command, expected);
                9
            }),
            Some(9)
        );
        assert_eq!(action.clone().execute_if_current(&scope, |_| 11), None);
    }

    #[test]
    fn player_combat_action_clones_cannot_repeat_damage_or_restore_consumed_stamina() {
        let (mut world, authorization) = world_with_player_combat_action();
        let key = world.location_of(PlayerId(1)).unwrap();
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .attacks_since_stamina_loss = PLAYER_ATTACKS_PER_STAMINA - 1;
        let action = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let replay = action.clone();
        world
            .execute(WorldCommand::PlayerCombatAction { action })
            .unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].stamina, 416);
        assert!(world.zones[&key].mobs[0].hp < 1_000);
        assert_eq!(world.zones[&key].mobs[1].hp, 1_000);
        world.advance_time(Duration::from_millis(1_001));
        let before = format!("{world:?}");
        assert_eq!(
            world.execute(WorldCommand::PlayerCombatAction { action: replay }),
            Err(WorldError::PlayerNotFound)
        );
        assert_eq!(format!("{world:?}"), before);
        let fresh = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        assert!(
            world
                .execute(WorldCommand::PlayerCombatAction { action: fresh })
                .is_ok()
        );
    }

    #[test]
    fn player_combat_action_consumes_the_receipt_even_when_the_raw_command_fails() {
        let (mut world, authorization) = world_with_player_combat_action();
        let action = authorization
            .authorize(WorldCommand::AttackMobWithState {
                player_id: PlayerId(1),
                mob_index: 99,
                combat_state: player_combat_action_state(),
            })
            .unwrap();
        assert!(
            world
                .execute(WorldCommand::PlayerCombatAction {
                    action: action.clone()
                })
                .is_err()
        );
        let key = world.location_of(PlayerId(1)).unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].stamina, 417);
        world
            .execute(WorldCommand::UpdatePlayerCombatState {
                player_id: PlayerId(1),
                effects: PlayerCombatEffects::default(),
                stamina: 17,
            })
            .unwrap();
        let before = format!("{world:?}");
        assert_eq!(
            world.execute(WorldCommand::PlayerCombatAction { action }),
            Err(WorldError::PlayerNotFound)
        );
        assert_eq!(format!("{world:?}"), before);
        let fresh = authorization
            .authorize(player_combat_action_command(0, PlayerId(1)))
            .unwrap();
        assert!(
            world
                .execute(WorldCommand::PlayerCombatAction { action: fresh })
                .is_ok()
        );
    }

    #[test]
    fn player_combat_action_holds_the_membership_lease_through_the_mutation_callback() {
        use std::{sync::mpsc, thread};
        let (world, authorization) = world_with_player_combat_action();
        let key = world.location_of(PlayerId(1)).unwrap();
        let mut actor = world.zones[&key].players[&PlayerId(1)].actor_context(key);
        let next_sequence = authorization
            .source_authorization()
            .latest_presence()
            .sequence
            + 100;
        let scope = actor.scope_source.clone();
        let action = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let executing = thread::spawn(move || {
            action.execute_if_current(&scope, |_| {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                7
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let (retired_tx, retired_rx) = mpsc::channel();
        let retiring = thread::spawn(move || {
            attempted_tx.send(()).unwrap();
            actor.issue(next_sequence, None);
            retired_tx.send(()).unwrap();
        });
        attempted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let retired_early = retired_rx.recv_timeout(Duration::from_millis(100));
        release_tx.send(()).unwrap();
        assert_eq!(executing.join().unwrap(), Some(7));
        retiring.join().unwrap();
        assert_eq!(retired_early, Err(mpsc::RecvTimeoutError::Timeout));
        assert!(!authorization.source_authorization().is_current());
    }

    #[test]
    fn player_combat_action_holds_the_scope_lease_through_the_mutation_callback() {
        use std::{sync::mpsc, thread};
        let (world, authorization) = world_with_player_combat_action();
        let key = world.location_of(PlayerId(1)).unwrap();
        let scope = world.zones[&key].players[&PlayerId(1)]
            .combat_observation_scope
            .clone();
        let current = scope.clone();
        let action = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let executing = thread::spawn(move || {
            action.execute_if_current(&current, |_| {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                7
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let (bound_tx, bound_rx) = mpsc::channel();
        let binding = thread::spawn(move || {
            attempted_tx.send(()).unwrap();
            scope.bind(ActorIdentity::default());
            bound_tx.send(()).unwrap();
        });
        attempted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let bound_early = bound_rx.recv_timeout(Duration::from_millis(100));
        release_tx.send(()).unwrap();
        assert_eq!(executing.join().unwrap(), Some(7));
        binding.join().unwrap();
        assert_eq!(bound_early, Err(mpsc::RecvTimeoutError::Timeout));
        assert!(authorization.source_authorization().is_current());
        assert_eq!(authorization.publish_if_current(|| 9), None);
    }

    #[test]
    fn player_combat_actions_are_fenced_by_the_actual_world_worker() {
        let (world, authorization) = world_with_player_combat_action();
        let stale = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let worker =
            spawn_world(world, Arc::clone(&running), Duration::from_millis(5), 32).unwrap();
        let handle = worker.handle();
        handle
            .execute(WorldCommand::SetPlayerCombatScope {
                player_id: PlayerId(1),
                scope: ActorIdentity::default(),
            })
            .unwrap();
        let rejected = handle.execute(WorldCommand::PlayerCombatAction { action: stale });
        let fresh = authorization
            .source_authorization()
            .capture_combat_authorization()
            .unwrap();
        let action = fresh
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let applied = handle.execute(WorldCommand::PlayerCombatAction {
            action: action.clone(),
        });
        let replay = handle.execute(WorldCommand::PlayerCombatAction { action });
        running.store(false, Ordering::Release);
        worker.join().unwrap();
        assert_eq!(rejected, Err(WorldError::PlayerNotFound));
        assert!(
            applied
                .unwrap()
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        assert_eq!(replay, Err(WorldError::PlayerNotFound));
    }

    fn actor_combat_receipt_context(world: &World) -> PlayerActorContext {
        let key = world.location_of(PlayerId(1)).unwrap();
        let mut actor = world.zones[&key].players[&PlayerId(1)].actor_context(key);
        assert!(actor.seal_current(PlayerId(1)));
        actor
    }

    fn world_with_actor_mob_receipt(
        bound: bool,
    ) -> (World, WorldResponse, PlayerCombatObservation) {
        let (mut world, captured) = world_with_player_combat_action();
        if bound {
            world
                .execute(WorldCommand::SetPlayerCombatScope {
                    player_id: PlayerId(1),
                    scope: ActorIdentity::default(),
                })
                .unwrap();
        }
        let authorization = captured
            .source_authorization()
            .capture_combat_authorization()
            .unwrap();
        let action = authorization
            .authorize(player_combat_action_command(1, PlayerId(1)))
            .unwrap();
        let response = world
            .execute(WorldCommand::PlayerCombatAction { action })
            .unwrap();
        let observation = response
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerCombatObserved { observation }
                    if matches!(observation.event(), WorldEvent::MobDamaged { .. }) =>
                {
                    Some(observation.clone())
                }
                _ => None,
            })
            .unwrap();
        (world, response, observation)
    }

    #[test]
    fn actor_combat_receipts_require_the_authentic_body_allocation_and_consumer_kind() {
        let (world, response, observation) = world_with_actor_mob_receipt(false);
        let actor = actor_combat_receipt_context(&world);
        let mut forged = PlayerActorContext::for_encoding(actor.zone);
        forged.identity = actor.identity.clone();
        forged.session_id = actor.session_id;
        forged.sequence = actor.sequence;
        forged.presence = actor.presence;
        forged.publication = actor.publication.clone();
        let mut changed = response.clone();
        let event = changed
            .updates
            .iter_mut()
            .find(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
            .unwrap();
        let WorldEvent::MobDamaged { damage, .. } = &mut event.event else {
            unreachable!()
        };
        *damage += 1;
        let mut missing = response.clone();
        missing
            .updates
            .retain(|update| !matches!(update.event, WorldEvent::MobDamaged { .. }));
        let mut called = false;
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::BossReward,
                &response,
                &actor,
                || {
                    called = true;
                    Some(3)
                }
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &changed,
                &actor,
                || {
                    called = true;
                    Some(3)
                }
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &missing,
                &actor,
                || {
                    called = true;
                    Some(3)
                }
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &forged,
                || {
                    called = true;
                    Some(3)
                }
            ),
            None
        );
        assert!(!called);
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &actor,
                || None::<u8>
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &actor,
                || Some(7)
            ),
            Some(7)
        );
        assert_eq!(
            observation.clone().consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response.clone(),
                &actor,
                || Some(9)
            ),
            None
        );
    }

    #[test]
    fn actor_combat_receipts_cover_each_actual_delayed_aoe_hit() {
        let (mut world, captured) = world_with_player_combat_action();
        world
            .execute(WorldCommand::LearnSkill {
                player_id: PlayerId(1),
                skill: ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(24),
                        skill_id: 157,
                        point: 1,
                        skill_type: 4,
                        damage_percent: 100,
                        mana_use: 0,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 0,
                    },
                    None,
                ),
            })
            .unwrap();
        let action = captured
            .authorize(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(24),
                status: 20,
                target_id: None,
                aim: None,
                combat_state: player_combat_action_state(),
            })
            .unwrap();
        let charging = world
            .execute(WorldCommand::PlayerCombatAction { action })
            .unwrap();
        assert!(
            !charging
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        assert!(
            !world
                .advance_time(Duration::from_millis(1_999))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        let response = WorldResponse {
            updates: world.advance_time(Duration::from_millis(1)),
            location: Some(ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            }),
            map_items: Vec::new(),
        };
        assert_eq!(response.updates.iter().filter(|update| matches!(update.event, WorldEvent::MobDamaged { damage, .. } if damage > 0)).count(), 2);
        let observations = response
            .updates
            .iter()
            .filter_map(|update| match &update.event {
                WorldEvent::PlayerCombatObserved { observation }
                    if matches!(observation.event(), WorldEvent::MobDamaged { .. }) =>
                {
                    Some(observation)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            observations.len(),
            2,
            "every actual delayed hit needs its own authentic World receipt"
        );
        let actor = actor_combat_receipt_context(&world);
        for observation in observations {
            assert_eq!(
                observation.consume_for_actor(
                    PlayerCombatConsumer::MobProgression,
                    &response,
                    &actor,
                    || Some(7)
                ),
                Some(7)
            );
            assert_eq!(
                observation.clone().consume_for_actor(
                    PlayerCombatConsumer::MobProgression,
                    &response.clone(),
                    &actor,
                    || Some(9)
                ),
                None
            );
        }
        assert!(
            !world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
    }

    #[test]
    fn actor_combat_receipts_allow_rendered_drop_outputs_without_allowing_damage_rewrites() {
        let (mut world, mut response, observation) = world_with_actor_mob_receipt(false);
        world.register_item_template(item_template(1, 0));
        let actor = actor_combat_receipt_context(&world);
        let dropped = world
            .execute(WorldCommand::DropMapItem {
                zone: actor.zone,
                template_id: ItemTemplateId(1),
                quantity: 1,
                position: Position::default(),
                owner: Some(PlayerId(1)),
                options: Vec::new(),
            })
            .unwrap();
        let event = response
            .updates
            .iter_mut()
            .find(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
            .unwrap();
        let WorldEvent::MobDamaged { drops, .. } = &mut event.event else {
            unreachable!()
        };
        drops.extend(dropped.map_items.clone());
        assert!(!drops.is_empty());
        response.updates.extend(dropped.updates);
        response.map_items.extend(dropped.map_items);
        assert!(!observation.is_present(&response));
        let mut altered = response.clone();
        let event = altered
            .updates
            .iter_mut()
            .find(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
            .unwrap();
        let WorldEvent::MobDamaged { hp_remaining, .. } = &mut event.event else {
            unreachable!()
        };
        *hp_remaining -= 1;
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &altered,
                &actor,
                || Some(3)
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &actor,
                || Some(7)
            ),
            Some(7)
        );
    }

    #[test]
    fn actor_combat_receipts_reject_new_and_reused_session_allocations() {
        for reused in [false, true] {
            let (mut world, response, observation) = world_with_actor_mob_receipt(false);
            world
                .execute(WorldCommand::LeaveSession {
                    player_id: PlayerId(1),
                    session_id: 11,
                })
                .unwrap();
            world
                .execute(WorldCommand::Join {
                    player: combat_action_fighter(if reused { 11 } else { 12 }),
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
            let replacement = actor_combat_receipt_context(&world);
            let mut called = false;
            assert_eq!(
                observation.consume_for_actor(
                    PlayerCombatConsumer::MobProgression,
                    &response,
                    &replacement,
                    || {
                        called = true;
                        Some(7)
                    }
                ),
                None
            );
            assert!(!called);
        }
    }

    #[test]
    fn actor_combat_receipts_preserve_the_same_actor_across_map_membership_and_scope_changes() {
        for transition in [
            "away",
            "map_roundtrip",
            "zone_roundtrip",
            "first_scope",
            "new_scope",
        ] {
            let (mut world, response, observation) =
                world_with_actor_mob_receipt(transition == "new_scope");
            match transition {
                "away" | "map_roundtrip" => {
                    world
                        .execute(WorldCommand::ChangeMap {
                            player_id: PlayerId(1),
                            map_id: MapId(1),
                            position: Position::default(),
                            preferred_zone: Some(ZoneId(0)),
                        })
                        .unwrap();
                    if transition == "map_roundtrip" {
                        world
                            .execute(WorldCommand::ChangeMap {
                                player_id: PlayerId(1),
                                map_id: MapId(0),
                                position: Position::default(),
                                preferred_zone: Some(ZoneId(0)),
                            })
                            .unwrap();
                    }
                }
                "zone_roundtrip" => {
                    for zone_id in [ZoneId(1), ZoneId(0)] {
                        world
                            .execute(WorldCommand::ChangeZone {
                                player_id: PlayerId(1),
                                zone_id,
                            })
                            .unwrap();
                    }
                }
                "first_scope" | "new_scope" => {
                    world
                        .execute(WorldCommand::SetPlayerCombatScope {
                            player_id: PlayerId(1),
                            scope: ActorIdentity::default(),
                        })
                        .unwrap();
                }
                _ => unreachable!(),
            }
            let current = actor_combat_receipt_context(&world);
            assert_eq!(
                observation.consume_for_actor(
                    PlayerCombatConsumer::MobProgression,
                    &response,
                    &current,
                    || Some(7)
                ),
                Some(7),
                "{transition}"
            );
            assert_eq!(
                observation.clone().consume_for_actor(
                    PlayerCombatConsumer::MobProgression,
                    &response,
                    &current,
                    || Some(9)
                ),
                None,
                "{transition}"
            );
        }
    }

    #[test]
    fn actor_combat_receipts_hold_the_current_membership_lease_through_profile_mutation() {
        use std::{sync::mpsc, thread};
        let (world, response, observation) = world_with_actor_mob_receipt(false);
        let current = actor_combat_receipt_context(&world);
        let mut retirement = current.clone();
        let next = current.sequence + 1;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let consuming = thread::spawn(move || {
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &current,
                || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                    Some(7)
                },
            )
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let (retired_tx, retired_rx) = mpsc::channel();
        let retiring = thread::spawn(move || {
            attempted_tx.send(()).unwrap();
            retirement.issue(next, None);
            retired_tx.send(()).unwrap();
        });
        attempted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let retired_early = retired_rx.recv_timeout(Duration::from_millis(100));
        release_tx.send(()).unwrap();
        assert_eq!(consuming.join().unwrap(), Some(7));
        retiring.join().unwrap();
        assert_eq!(retired_early, Err(mpsc::RecvTimeoutError::Timeout));
    }

    #[test]
    fn actor_combat_receipts_apply_one_actual_boss_death_and_reject_tampered_identity_fields() {
        let (mut world, authorization) = world_with_player_combat_action();
        let mut definition = boss_definition(-28);
        definition.phases[0].max_hp = 1;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        let action = authorization
            .authorize(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        let response = world
            .execute(WorldCommand::PlayerCombatAction { action })
            .unwrap();
        let observation = response
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerCombatObserved { observation }
                    if matches!(
                        observation.event(),
                        WorldEvent::BossDamaged { died: true, .. }
                    ) =>
                {
                    Some(observation.clone())
                }
                _ => None,
            })
            .unwrap();
        let actor = actor_combat_receipt_context(&world);
        let mut altered = response.clone();
        let event = altered
            .updates
            .iter_mut()
            .find(|update| matches!(update.event, WorldEvent::BossDamaged { .. }))
            .unwrap();
        let WorldEvent::BossDamaged { boss_id, .. } = &mut event.event else {
            unreachable!()
        };
        *boss_id -= 1;
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::BossReward,
                &altered,
                &actor,
                || Some(3)
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::MobProgression,
                &response,
                &actor,
                || Some(3)
            ),
            None
        );
        assert_eq!(
            observation.consume_for_actor(
                PlayerCombatConsumer::BossReward,
                &response,
                &actor,
                || Some(7)
            ),
            Some(7)
        );
        assert_eq!(
            observation.clone().consume_for_actor(
                PlayerCombatConsumer::BossReward,
                &response.clone(),
                &actor,
                || Some(9)
            ),
            None
        );
    }

    fn world_with_combat_observation() -> (World, PlayerCombatObservation) {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
        let source = fighter(1, 20);
        let position = source.position;
        world
            .execute(WorldCommand::Join {
                player: source,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(position),
            })
            .unwrap();
        let response = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        let observation = response
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerCombatObserved { observation } => Some(observation.clone()),
                _ => None,
            })
            .unwrap();
        (world, observation)
    }

    #[test]
    fn combat_observation_binds_payload_preserves_membership_and_consumes_each_scope_once() {
        let (world, observation) = world_with_combat_observation();
        let source = observation.source_authorization();
        assert!(source.is_current());
        assert_eq!(
            source.latest_presence().sequence,
            world.player_event_sequence
        );
        assert_eq!(observation.boss_canonical_id(), Some(-28));
        let original = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: Vec::new(),
                event: observation.event().clone(),
            }],
            ..WorldResponse::default()
        };
        assert!(observation.is_present(&original));
        let mut changed = original.clone();
        let WorldEvent::BossDamaged { damage, .. } = &mut changed.updates[0].event else {
            panic!("real boss damage expected");
        };
        *damage += 1;
        assert!(!observation.is_present(&changed));
        let consumer = ActorIdentity::default();
        assert_eq!(
            observation.consume_if_current(&consumer, || None::<u8>),
            None
        );
        assert_eq!(
            observation.consume_if_current(&consumer, || Some(7)),
            Some(7)
        );
        assert_eq!(
            observation
                .clone()
                .consume_if_current(&consumer, || Some(8)),
            None
        );
        assert_eq!(
            observation.consume_if_current(&ActorIdentity::default(), || Some(9)),
            Some(9)
        );
    }

    #[test]
    fn combat_observation_rejects_replacement_and_same_actor_roundtrip_before_callback() {
        for mode in 0..3 {
            let (mut world, observation) = world_with_combat_observation();
            let (_, session_id, _) = observation.source_authorization().source_owner();
            if mode == 0 {
                world
                    .execute(WorldCommand::ChangeZone {
                        player_id: PlayerId(1),
                        zone_id: ZoneId(1),
                    })
                    .unwrap();
                world
                    .execute(WorldCommand::ChangeZone {
                        player_id: PlayerId(1),
                        zone_id: ZoneId(0),
                    })
                    .unwrap();
            } else {
                world
                    .execute(WorldCommand::LeaveSession {
                        player_id: PlayerId(1),
                        session_id,
                    })
                    .unwrap();
                let mut successor = player(1);
                successor.session_id = if mode == 1 {
                    session_id + 1_000
                } else {
                    session_id
                };
                world
                    .execute(WorldCommand::Join {
                        player: successor,
                        map_id: MapId(0),
                        preferred_zone: Some(ZoneId(0)),
                    })
                    .unwrap();
            }
            assert!(!observation.source_authorization().is_current());
            let mut called = false;
            assert_eq!(
                observation.consume_if_current(&ActorIdentity::default(), || {
                    called = true;
                    Some(7)
                }),
                None
            );
            assert!(!called);
        }
    }

    #[test]
    fn combat_observation_consumption_holds_the_world_source_lease_through_mutation() {
        use std::{sync::mpsc, thread};
        let (world, observation) = world_with_combat_observation();
        let zone = observation.zone();
        let mut actor = world.zones[&zone].players[&PlayerId(1)].actor_context(zone);
        let next_sequence = observation
            .source_authorization()
            .latest_presence()
            .sequence
            + 1;
        let held = observation.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let consuming = thread::spawn(move || {
            held.consume_if_current(&ActorIdentity::default(), || {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                Some(7)
            })
        });
        started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let (issued_tx, issued_rx) = mpsc::channel();
        let issuing = thread::spawn(move || {
            attempted_tx.send(()).unwrap();
            actor.issue(next_sequence, None);
            issued_tx.send(()).unwrap();
        });
        attempted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(
            issued_rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        release_tx.send(()).unwrap();
        assert_eq!(consuming.join().unwrap(), Some(7));
        issued_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        issuing.join().unwrap();
        assert!(!observation.source_authorization().is_current());
    }

    #[test]
    fn combat_observation_scope_rebinding_preserves_membership_but_rejects_old_receipts() {
        let (mut world, observation) = world_with_combat_observation();
        let authorization = observation.source_authorization().clone();
        let fresh_scope = ActorIdentity::default();
        assert_eq!(
            world.execute(WorldCommand::PlayerAction {
                authorization: authorization.clone(),
                command: Box::new(WorldCommand::SetPlayerCombatScope {
                    player_id: PlayerId(2),
                    scope: fresh_scope.clone()
                })
            }),
            Err(WorldError::PlayerNotFound)
        );
        assert_eq!(
            observation.consume_if_current(&ActorIdentity::default(), || Some(3)),
            Some(3)
        );
        world
            .execute(WorldCommand::PlayerAction {
                authorization: authorization.clone(),
                command: Box::new(WorldCommand::SetPlayerCombatScope {
                    player_id: PlayerId(1),
                    scope: fresh_scope,
                }),
            })
            .unwrap();
        assert!(authorization.is_current());
        let mut called = false;
        assert_eq!(
            observation.consume_if_current(&ActorIdentity::default(), || {
                called = true;
                Some(7)
            }),
            None
        );
        assert_eq!(
            observation.publish_if_current(&[], || {
                called = true;
                9
            }),
            None
        );
        assert!(!called);
    }

    #[test]
    fn combat_observation_scope_lease_blocks_rebinding_through_the_callback() {
        use std::{sync::mpsc, thread};
        let (world, observation) = world_with_combat_observation();
        let scope = world.zones[&observation.zone()].players[&PlayerId(1)]
            .combat_observation_scope
            .clone();
        let held = observation.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let publishing = thread::spawn(move || {
            held.publish_if_current(&[], || {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                7
            })
        });
        started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let (bound_tx, bound_rx) = mpsc::channel();
        let binding = thread::spawn(move || {
            attempted_tx.send(()).unwrap();
            scope.bind(ActorIdentity::default());
            bound_tx.send(()).unwrap();
        });
        attempted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(
            bound_rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        release_tx.send(()).unwrap();
        assert_eq!(publishing.join().unwrap(), Some(7));
        bound_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        binding.join().unwrap();
        assert!(observation.source_authorization().is_current());
        assert_eq!(observation.publish_if_current(&[], || 8), None);
    }

    #[test]
    fn owned_player_actions_reject_replacement_and_returned_memberships_before_mutation() {
        for reused_session in [false, true] {
            let mut world = World::new();
            let source = ZoneKey {
                map_id: MapId(5),
                zone_id: ZoneId(0),
            };
            world
                .add_zone(Zone::new(source.map_id, source.zone_id))
                .unwrap();
            world.add_zone(Zone::new(MapId(6), ZoneId(0))).unwrap();
            let mut original = player(42);
            original.session_id = 17;
            let joined = world
                .execute(WorldCommand::Join {
                    player: original,
                    map_id: source.map_id,
                    preferred_zone: Some(source.zone_id),
                })
                .unwrap();
            let authorization = joined
                .updates
                .iter()
                .find_map(|update| match &update.event {
                    WorldEvent::PlayerJoined { actor, .. } => actor.publication.clone(),
                    _ => None,
                })
                .unwrap();
            world
                .execute(WorldCommand::LeaveSession {
                    player_id: PlayerId(42),
                    session_id: 17,
                })
                .unwrap();
            let mut replacement = player(42);
            replacement.session_id = if reused_session { 17 } else { 18 };
            world
                .execute(WorldCommand::Join {
                    player: replacement,
                    map_id: source.map_id,
                    preferred_zone: Some(source.zone_id),
                })
                .unwrap();
            let before = format!("{world:?}");
            for command in [
                WorldCommand::ChangeMap {
                    player_id: PlayerId(42),
                    map_id: MapId(6),
                    position: Position::default(),
                    preferred_zone: Some(ZoneId(0)),
                },
                WorldCommand::ChangeZone {
                    player_id: PlayerId(42),
                    zone_id: ZoneId(0),
                },
                WorldCommand::UpdatePlayerFlag {
                    player_id: PlayerId(42),
                    flag: 9,
                },
                WorldCommand::RevivePlayerIfDead {
                    player_id: PlayerId(42),
                    full_vitals: true,
                },
                WorldCommand::UpdateCombat {
                    player_id: PlayerId(42),
                    combat: player(42).combat,
                },
            ] {
                assert_eq!(
                    world.execute(WorldCommand::PlayerAction {
                        authorization: authorization.clone(),
                        command: Box::new(command)
                    }),
                    Err(WorldError::PlayerNotFound)
                );
                assert_eq!(format!("{world:?}"), before);
            }
        }
        let mut world = World::new();
        for map in [MapId(5), MapId(6)] {
            world.add_zone(Zone::new(map, ZoneId(0))).unwrap();
        }
        let joined = world
            .execute(WorldCommand::Join {
                player: player(42),
                map_id: MapId(5),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let authorization = joined
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerJoined { actor, .. } => actor.publication.clone(),
                _ => None,
            })
            .unwrap();
        for map in [MapId(6), MapId(5)] {
            world
                .execute(WorldCommand::ChangeMap {
                    player_id: PlayerId(42),
                    map_id: map,
                    position: Position::default(),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        let before = format!("{world:?}");
        assert_eq!(
            world.execute(WorldCommand::PlayerAction {
                authorization,
                command: Box::new(WorldCommand::UpdatePlayerFlag {
                    player_id: PlayerId(42),
                    flag: 9
                })
            }),
            Err(WorldError::PlayerNotFound)
        );
        assert_eq!(format!("{world:?}"), before);
    }

    #[test]
    fn owned_player_actions_only_authorize_supported_actions_on_the_source() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(5), ZoneId(0))).unwrap();
        let joined = world
            .execute(WorldCommand::Join {
                player: player(42),
                map_id: MapId(5),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(43),
                map_id: MapId(5),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let authorization = joined
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PlayerJoined { actor, .. } => actor.publication.clone(),
                _ => None,
            })
            .unwrap();
        let before = format!("{world:?}");
        for command in [
            WorldCommand::UpdatePlayerFlag {
                player_id: PlayerId(43),
                flag: 9,
            },
            WorldCommand::Leave {
                player_id: PlayerId(42),
            },
        ] {
            assert_eq!(
                world.execute(WorldCommand::PlayerAction {
                    authorization: authorization.clone(),
                    command: Box::new(command)
                }),
                Err(WorldError::PlayerNotFound)
            );
            assert_eq!(format!("{world:?}"), before);
        }
        let valid = world
            .execute(WorldCommand::PlayerAction {
                authorization,
                command: Box::new(WorldCommand::UpdatePlayerFlag {
                    player_id: PlayerId(42),
                    flag: 9,
                }),
            })
            .unwrap();
        assert!(valid.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerFlagChanged {
                player_id: PlayerId(42),
                flag: 9,
                ..
            }
        )));
    }

    #[test]
    fn session_scoped_departure_matches_nine_executed_java_pair_removal_rows() {
        let mut checked = 0;
        let mut duplicate_admission_rejected = 0;
        for row in include_str!("../testdata/session_removal_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 12, "{row}");
            let master_id = PlayerId(fields[0].parse().unwrap());
            let old_present = fields[1].parse::<bool>().unwrap();
            let new_present = fields[2].parse::<bool>().unwrap();
            let key = ZoneKey {
                map_id: MapId(5),
                zone_id: ZoneId(0),
            };
            let mut world = World::new();
            world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            if old_present || new_present {
                let mut owner = player(master_id.0);
                owner.session_id = if old_present { 17 } else { 18 };
                world
                    .execute(WorldCommand::Join {
                        player: owner,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
                world
                    .execute(WorldCommand::RegisterPet {
                        pet: pet(master_id.0, PetStatus::Follow, Position::default()),
                    })
                    .unwrap();
            }
            if old_present && new_present {
                let before = format!("{world:?}");
                let mut newer = player(master_id.0);
                newer.session_id = 18;
                assert_eq!(
                    world.execute(WorldCommand::Join {
                        player: newer,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id)
                    }),
                    Err(WorldError::AlreadyInWorld)
                );
                assert_eq!(format!("{world:?}"), before);
                duplicate_admission_rejected += 1;
                continue;
            }
            let response = world
                .execute(WorldCommand::LeaveSession {
                    player_id: master_id,
                    session_id: 17,
                })
                .unwrap();
            let zone = &world.zones[&key];
            assert_eq!(
                zone.players
                    .get(&master_id)
                    .is_some_and(|owner| owner.session_id == 17),
                fields[3].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.pets
                    .get(&master_id)
                    .is_some_and(|pet| pet.owner_session_id == 17),
                fields[4].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.players
                    .get(&master_id)
                    .is_some_and(|owner| owner.session_id == 18),
                fields[5].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.pets
                    .get(&master_id)
                    .is_some_and(|pet| pet.owner_session_id == 18),
                fields[6].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.players.len(),
                fields[7].parse::<usize>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.pets.len(),
                fields[8].parse::<usize>().unwrap(),
                "{row}"
            );
            assert_eq!(
                zone.players.len() + zone.pets.len(),
                fields[9].parse::<usize>().unwrap(),
                "{row}"
            );
            assert_eq!(fields[9], fields[10], "{row}");
            assert_eq!(fields[11], "true", "{row}");
            assert_eq!(response.updates.is_empty(), !old_present, "{row}");
            let before_replay = format!("{world:?}");
            assert_eq!(
                world
                    .execute(WorldCommand::LeaveSession {
                        player_id: master_id,
                        session_id: 17
                    })
                    .unwrap(),
                WorldResponse::default()
            );
            assert_eq!(format!("{world:?}"), before_replay);
            checked += 1;
        }
        assert_eq!((checked, duplicate_admission_rejected), (9, 3));
    }

    #[test]
    fn stale_session_departure_preserves_visible_remote_and_fused_pet_checkpoints() {
        for status in [PetStatus::Follow, PetStatus::GoHome, PetStatus::Fusion] {
            let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
            world
                .execute(WorldCommand::Leave {
                    player_id: PlayerId(1),
                })
                .unwrap();
            let mut newer = player(1);
            newer.session_id = 18;
            world
                .execute(WorldCommand::Join {
                    player: newer,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            world
                .execute(WorldCommand::RegisterPet {
                    pet: pet(1, PetStatus::Follow, Position::default()),
                })
                .unwrap();
            world
                .execute(WorldCommand::RegisterCompanion {
                    companion: WorldCompanion::new(
                        PlayerId(-2_001),
                        PlayerId(1),
                        Position::default(),
                        0,
                        1,
                        2,
                        3,
                    )
                    .unwrap(),
                })
                .unwrap();
            if status == PetStatus::GoHome {
                world.add_zone(Zone::new(MapId(21), ZoneId(0))).unwrap();
                world
                    .execute(WorldCommand::ChangePetStatus {
                        master_id: PlayerId(1),
                        status,
                    })
                    .unwrap();
                world.advance_time(Duration::from_millis(PET_GO_HOME_DELAY_MS));
                assert_eq!(world.pet_zone_of(PlayerId(1)).unwrap().map_id, MapId(21));
            } else if status == PetStatus::Fusion {
                world
                    .execute(WorldCommand::FusePetAndUpdateCombat {
                        pet: world.zones[&key].pets[&PlayerId(1)].clone(),
                        combat: world.zones[&key].players[&PlayerId(1)].combat.clone(),
                    })
                    .unwrap();
                assert!(world.detached_pets.contains_key(&PlayerId(1)));
            }
            let before = format!("{world:?}");
            let presence = world.pet_presence[&PlayerId(1)].clone();
            for stale_session in [0, 17, 19, 18 + (1_u64 << 32), u64::MAX] {
                assert_eq!(
                    world
                        .execute(WorldCommand::LeaveSession {
                            player_id: PlayerId(1),
                            session_id: stale_session
                        })
                        .unwrap(),
                    WorldResponse::default()
                );
                assert_eq!(
                    format!("{world:?}"),
                    before,
                    "status={status:?} session={stale_session}"
                );
                assert_eq!(world.pet_presence[&PlayerId(1)], presence);
            }
            let accepted = world
                .execute(WorldCommand::LeaveSession {
                    player_id: PlayerId(1),
                    session_id: 18,
                })
                .unwrap();
            assert!(accepted.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PlayerLeft {
                    player_id: PlayerId(1),
                    ..
                }
            )));
            assert!(world.location_of(PlayerId(1)).is_none());
            assert!(world.pet_zone_of(PlayerId(1)).is_none());
            assert!(world.companion_zone_of(PlayerId(1)).is_none());
            assert!(!world.detached_pets.contains_key(&PlayerId(1)));
        }
    }

    #[test]
    fn fused_pet_observations_keep_the_hidden_source_presence_until_actual_return() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let retained = world.zones[&key].pets[&PlayerId(1)].clone();
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        let fused = world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: retained.clone(),
                combat: combat.clone(),
            })
            .unwrap();
        let departed = fused
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PetLeft { actor, .. } => Some(actor),
                _ => None,
            })
            .unwrap();
        let hidden = departed.presence;
        assert_eq!(
            hidden,
            PetPresenceContext {
                sequence: departed.sequence,
                zone: None
            }
        );
        for actor in fused
            .updates
            .iter()
            .filter_map(|update| pet_event_actor(&update.event))
        {
            assert_eq!(actor.presence, hidden);
        }
        let observed = world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(1),
                sync: world.detached_pets[&PlayerId(1)].sync_state(),
            })
            .unwrap();
        let observation = observed
            .updates
            .iter()
            .find_map(|update| pet_event_actor(&update.event))
            .unwrap();
        assert_eq!(observation.zone, key);
        assert_eq!(observation.presence, hidden);
        assert!(observation.sequence > departed.sequence);
        let returned = world
            .execute(WorldCommand::AttachPetAndUpdateCombat {
                pet: retained,
                combat,
            })
            .unwrap();
        let joined = returned
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PetJoined { actor, .. } => Some(actor),
                _ => None,
            })
            .unwrap();
        assert_eq!(joined.identity, observation.identity);
        assert_eq!(
            joined.presence,
            PetPresenceContext {
                sequence: joined.sequence,
                zone: Some(key)
            }
        );
        assert!(joined.sequence > observation.sequence);
        assert_eq!(observation.presence, hidden);
    }

    #[test]
    fn actual_boss_pet_hits_inherit_source_presence_without_becoming_new_joins() {
        let (mut world, key) = boss_with_only_visible_pet(0);
        let initial = world.pet_presence[&PlayerId(1)].2;
        for _ in 0..2 {
            let hits = world.advance_time(Duration::from_millis(101));
            let actor = hits
                .iter()
                .find_map(|update| match &update.event {
                    WorldEvent::BossPetDamaged { actor, .. } => Some(actor),
                    _ => None,
                })
                .unwrap();
            assert_eq!(actor.presence, initial);
            assert!(actor.sequence > initial.sequence);
            assert_eq!(actor.zone, key);
            assert_eq!(world.pet_presence[&PlayerId(1)].2, initial);
        }
    }

    #[test]
    fn pet_source_registry_rebinds_replacement_and_is_cleaned_when_the_owner_leaves() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let original = world.pet_presence[&PlayerId(1)].clone();
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .session_id = 501;
        let replacement = pet(1, PetStatus::Follow, Position::default());
        let identity = replacement.actor_identity();
        let replaced = world
            .execute(WorldCommand::ReplacePetAndUpdateCombat {
                pet: replacement,
                combat,
            })
            .unwrap();
        let joined = replaced
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PetJoined { actor, .. } => Some(actor),
                _ => None,
            })
            .unwrap();
        assert_ne!(joined.identity, original.0);
        assert_eq!(joined.identity, identity);
        assert_eq!(joined.session_id, 501);
        assert_eq!(
            world.pet_presence[&PlayerId(1)],
            (identity, 501, joined.presence)
        );
        world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert!(!world.pet_presence.contains_key(&PlayerId(1)));
    }

    #[test]
    fn pet_actor_sequences_follow_registration_not_construction_and_survive_relocation() {
        let (mut world, key) = world_with_registered_pet(PetStatus::Follow);
        let early = pet(1, PetStatus::Follow, Position::default());
        let early_identity = early.actor_identity();
        let later = pet(1, PetStatus::Follow, Position::default());
        let later_identity = later.actor_identity();
        assert_ne!(early_identity, later_identity);
        let combat = world.zones[&key].players[&PlayerId(1)].combat.clone();
        let registered_later = world
            .execute(WorldCommand::ReplacePetAndUpdateCombat {
                pet: later,
                combat: combat.clone(),
            })
            .unwrap();
        let registered_early = world
            .execute(WorldCommand::ReplacePetAndUpdateCombat { pet: early, combat })
            .unwrap();
        let joined_actor = |response: &WorldResponse| {
            response
                .updates
                .iter()
                .find_map(|update| match &update.event {
                    WorldEvent::PetJoined { actor, .. } => Some(actor.clone()),
                    _ => None,
                })
                .unwrap()
        };
        let later_actor = joined_actor(&registered_later);
        let early_actor = joined_actor(&registered_early);
        assert_eq!(later_actor.identity, later_identity);
        assert_eq!(early_actor.identity, early_identity);
        assert!(early_actor.sequence > later_actor.sequence);
        let destination = ZoneId(key.zone_id.0 + 1);
        world.add_zone(Zone::new(key.map_id, destination)).unwrap();
        let relocated = world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: destination,
            })
            .unwrap();
        let departed = relocated
            .updates
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PetLeft { actor, .. } => Some(actor.clone()),
                _ => None,
            })
            .unwrap();
        let arrived = joined_actor(&relocated);
        assert_eq!(departed.identity, early_identity);
        assert_eq!(arrived.identity, early_identity);
        assert!(early_actor.sequence < departed.sequence && departed.sequence < arrived.sequence);
        assert_eq!(
            arrived.zone,
            ZoneKey {
                map_id: key.map_id,
                zone_id: destination
            }
        );
        assert_eq!(
            departed.presence,
            PetPresenceContext {
                sequence: departed.sequence,
                zone: None
            }
        );
        assert_eq!(
            arrived.presence,
            PetPresenceContext {
                sequence: arrived.sequence,
                zone: Some(arrived.zone)
            }
        );
    }

    #[test]
    fn boss_pet_hit_changes_hp_retaliation_and_skin_clock_then_death_cleans_controls() {
        let (mut world, key) = boss_with_only_visible_pet(0);
        let owner_hp = world.zones[&key].players[&PlayerId(1)].combat.hp;
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .pets
            .get_mut(&PlayerId(1))
            .unwrap()
            .shield_until_ms = Some(10_000);
        let hit = world.advance_time(Duration::from_millis(101));
        assert!(hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPetDamaged {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                damage: 1,
                hp_remaining: 99,
                died: false,
                ..
            }
        )));
        let pet = &world.zones[&key].pets[&PlayerId(1)];
        assert!(pet.targeting.temporary_enemies.contains(&PlayerId(-28)));
        assert_eq!(pet.invisibility.last_boss_hit_at_ms, 6_101);
        assert!(!pet.is_invisible());
        let zone = world.zones.get_mut(&key).unwrap();
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.hp = 1;
        pet.held_by = Some(PlayerId(1));
        pet.held_until_ms = Some(10_000);
        pet.sleep_caster_id = Some(PlayerId(1));
        pet.sleep_until_ms = Some(10_000);
        let death = world.advance_time(Duration::from_millis(101));
        assert!(death.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPetDamaged {
                pet_id: PlayerId(-1),
                died: true,
                hp_remaining: 0,
                ..
            }
        )));
        let pet = &world.zones[&key].pets[&PlayerId(1)];
        assert_eq!(pet.combat.hp, 0);
        assert_eq!(pet.shield_until_ms, None);
        assert_eq!(pet.held_until_ms, None);
        assert_eq!(pet.sleep_until_ms, None);
        assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, owner_hp);
    }

    #[test]
    fn boss_hypnosis_hold_and_teleport_use_the_selected_pet_without_searching_a_player() {
        for template_id in [22, 23, 20] {
            let (mut world, key) = boss_with_only_visible_pet(template_id);
            let owner_hp = world.zones[&key].players[&PlayerId(1)].combat.hp;
            let cast = world.advance_time(Duration::from_millis(101));
            assert!(
                !cast
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
            );
            let pet = &world.zones[&key].pets[&PlayerId(1)];
            let (effect_id, duration_ms) = match template_id {
                22 => {
                    assert_eq!(pet.sleep_until_ms, Some(11_101));
                    (41, 5_000)
                }
                23 => {
                    assert_eq!(pet.held_by, Some(PlayerId(-28)));
                    assert_eq!(pet.held_until_ms, Some(11_101));
                    (32, 5_000)
                }
                20 => {
                    assert_eq!(pet.teleport_blinded_until_ms, Some(7_101));
                    (40, 1_000)
                }
                _ => unreachable!(),
            };
            assert!(cast.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied { caster_id: PlayerId(-28), player_id: PlayerId(-1), effect_id: actual_effect, duration_ms: actual_duration, .. }
                    if actual_effect == effect_id && actual_duration == duration_ms
            )));
            assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, owner_hp);
        }
    }

    fn cache_boss_target(
        world: &mut World,
        key: ZoneKey,
        boss_id: i32,
        target_key: crate::boss_target::BossTargetKey,
        now_ms: u64,
    ) {
        let zone = world.zones.get_mut(&key).unwrap();
        let candidates =
            crate::zone::boss_target_candidates(&zone.boss_target_order, &zone.players, &zone.pets);
        let target = candidates
            .into_iter()
            .find(|target| target.key == target_key)
            .unwrap();
        zone.bosses.get_mut(&boss_id).unwrap().target_cache = crate::boss_target::BossTargetCache {
            target: Some(target),
            last_target_at_ms: now_ms,
            timeout_ms: 6_000,
        };
    }

    fn world_with_boss_skill(template_id: i16, point: i32, cooldown_ms: u64) -> World {
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 223,
            template_id: SkillTemplateId(template_id),
            point,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms,
            weight: 1,
            damage_percent: 100,
        }];
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        for participant in [player(1), player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let zone = world.zones.get_mut(&key).unwrap();
        let target = &zone.players[&PlayerId(1)];
        zone.bosses.get_mut(&-28).unwrap().target_cache = crate::boss_target::BossTargetCache {
            target: Some(crate::boss_target::BossTargetCandidate {
                key: crate::boss_target::BossTargetKey::Player(target.id),
                identity: target.identity.clone(),
                id: target.id,
                position: target.position,
                alive: true,
                invisible: false,
                holding_mabu: false,
                held_by_mabu: false,
                owned_by_boss: false,
            }),
            last_target_at_ms: 0,
            timeout_ms: 6_000,
        };
        world
    }

    #[test]
    fn boss_java_reference_mana_admission_and_commit() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut checked = 0;
        for row in include_str!("../testdata/boss_mana_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            if fields[7] != "true"
                || fields[8] != "true"
                || fields[9] != "false"
                || fields[10] != "0"
            {
                continue;
            }
            let mut world = world_with_boss_skill(fields[0].parse().unwrap(), 1, 0);
            let zone = world.zones.get_mut(&key).unwrap();
            let boss = zone.bosses.get_mut(&-28).unwrap();
            boss.hp = fields[3].parse().unwrap();
            boss.max_hp = fields[4].parse().unwrap();
            boss.mp = fields[5].parse().unwrap();
            boss.max_mp = fields[6].parse().unwrap();
            boss.definition.phases[0].max_mp = boss.mp;
            let skill = &mut boss.definition.phases[0].skills[0];
            skill.mana_use_type = fields[1].parse().unwrap();
            skill.mana_use = fields[2].parse().unwrap();
            let updates = zone.update_bosses(1_000, &mut Vec::new(), true, &mut world.random);
            let ready = fields[11] == "true";
            let boss = &zone.bosses[&-28];
            assert_eq!(boss.attack_count, usize::from(ready), "admission: {row}");
            assert_eq!(
                boss.skill_last_used_at_ms.get(&0).copied(),
                ready.then_some(1_000),
                "cooldown: {row}"
            );
            assert_eq!(boss.mp, fields[12].parse::<i64>().unwrap(), "mana: {row}");
            assert_eq!(boss.hp, fields[14].parse::<i64>().unwrap(), "hp: {row}");
            assert_eq!(
                updates
                    .iter()
                    .filter(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
                    .count(),
                usize::from(ready),
                "attack: {row}"
            );
            checked += 1;
        }
        assert_eq!(checked, 185);
    }

    #[test]
    fn boss_java_reference_mana_refills_base_before_control_and_empty_zone_guards() {
        let fixture = include_str!("../testdata/boss_refill_java.tsv");
        assert_eq!(fixture.lines().skip(1).count(), 63);
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(
                fields[5],
                if fields[1] == "1" { "7" } else { "100" },
                "{row}"
            );
            assert_eq!(fields[6], if fields[1] == "1" { "0" } else { "1" }, "{row}");
        }
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for empty_zone in [false, true] {
            for guard in 0..8 {
                let mut world = world_with_boss_skill(0, 1, 0);
                let zone = world.zones.get_mut(&key).unwrap();
                if empty_zone {
                    for id in zone.recipients() {
                        zone.leave(id).unwrap();
                    }
                    assert!(zone.recipients().is_empty());
                }
                let boss = zone.bosses.get_mut(&-28).unwrap();
                boss.mp = 7;
                boss.max_mp = 200;
                match guard {
                    0 => boss.state = BossState::Waiting,
                    1 => boss.blinded_until_ms = Some(2_000),
                    2 => boss.sleep_until_ms = Some(2_000),
                    3 => boss.held_until_ms = Some(2_000),
                    4 => boss.holding_until_ms = Some(2_000),
                    5 => {
                        boss.alive = false;
                        boss.respawn_at_ms = Some(2_000);
                    }
                    6 => {
                        boss.cadich_monkey_preparation =
                            Some(crate::model::CadichMonkeyPreparation {
                                finishes_at_ms: 2_000,
                                target_id: PlayerId(1),
                                target_name: "Goku".to_owned(),
                            })
                    }
                    7 => {}
                    _ => unreachable!(),
                }
                zone.update_bosses(1_000, &mut Vec::new(), guard != 7, &mut world.random);
                assert_eq!(
                    zone.bosses[&-28].mp, 100,
                    "empty={empty_zone} guard={guard}"
                );
                assert_eq!(
                    zone.bosses[&-28].attack_count, 0,
                    "empty={empty_zone} guard={guard}"
                );
            }
        }
    }

    #[test]
    fn boss_java_reference_mana_all_cast_branches_spend_once() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for template_id in [0, 8, 13, 22, 23, 6, 20] {
            for mana_use_type in [0, 1, 2] {
                let mut world = world_with_boss_skill(template_id, 1, 0);
                let zone = world.zones.get_mut(&key).unwrap();
                let boss = zone.bosses.get_mut(&-28).unwrap();
                boss.max_hp = 1_000;
                boss.hp = 500;
                boss.mp = 7;
                let skill = &mut boss.definition.phases[0].skills[0];
                skill.mana_use = 10;
                skill.mana_use_type = mana_use_type;
                zone.update_bosses(1_000, &mut Vec::new(), true, &mut world.random);
                let boss = &zone.bosses[&-28];
                assert_eq!(
                    boss.mp,
                    if mana_use_type == 2 { 0 } else { 90 },
                    "template={template_id} mana_type={mana_use_type}"
                );
                assert_eq!(boss.attack_count, 1);
                assert_eq!(boss.skill_last_used_at_ms.get(&0), Some(&1_000));
            }
        }
    }

    #[test]
    fn boss_java_reference_mana_rejected_cast_does_not_apply_effects_or_commit() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for template_id in [0, 8, 13, 22, 23, 6, 20] {
            let mut world = world_with_boss_skill(template_id, 1, 0);
            let zone = world.zones.get_mut(&key).unwrap();
            zone.bosses.get_mut(&-28).unwrap().definition.phases[0].skills[0].mana_use = 101;
            let before = zone.bosses[&-28].clone();
            let updates = zone.update_bosses(1_000, &mut Vec::new(), true, &mut world.random);
            let boss = &zone.bosses[&-28];
            assert!(updates.is_empty(), "template={template_id}: {updates:?}");
            assert_eq!(
                (boss.hp, boss.max_hp, boss.attack, boss.position, boss.mp),
                (
                    before.hp,
                    before.max_hp,
                    before.attack,
                    before.position,
                    before.mp
                )
            );
            assert_eq!(boss.attack_count, 0);
            assert!(boss.skill_last_used_at_ms.is_empty());
            assert!(zone.players.values().all(|target| target.combat.hp == 100
                && target.sleep_until_ms.is_none()
                && target.held_until_ms.is_none()
                && target.blinded_until_ms.is_none()
                && target.teleport_blinded_until_ms.is_none()));
        }
    }

    #[test]
    fn boss_java_reference_mana_refill_does_not_spend_on_cooldown_or_range_miss() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(0, 1, 1_000);
        let zone = world.zones.get_mut(&key).unwrap();
        zone.bosses.get_mut(&-28).unwrap().definition.phases[0].skills[0].mana_use = 10;
        zone.update_bosses(1_000, &mut Vec::new(), true, &mut world.random);
        assert_eq!(zone.bosses[&-28].mp, 90);
        zone.update_bosses(1_101, &mut Vec::new(), true, &mut world.random);
        assert_eq!(zone.bosses[&-28].mp, 100);
        assert_eq!(zone.bosses[&-28].attack_count, 1);
        assert_eq!(
            zone.bosses[&-28].skill_last_used_at_ms.get(&0),
            Some(&1_000)
        );
        zone.update_bosses(1_951, &mut Vec::new(), true, &mut world.random);
        assert_eq!(zone.bosses[&-28].mp, 90);
        assert_eq!(zone.bosses[&-28].attack_count, 2);
        for target in zone.players.values_mut() {
            target.position = Position { x: 501, y: 0 };
        }
        zone.update_bosses(3_000, &mut Vec::new(), true, &mut world.random);
        assert_eq!(zone.bosses[&-28].mp, 100);
        assert_eq!(zone.bosses[&-28].attack_count, 2);
        assert_eq!(
            zone.bosses[&-28].skill_last_used_at_ms.get(&0),
            Some(&1_951)
        );
        for id in zone.recipients() {
            zone.leave(id).unwrap();
        }
        assert!(zone.recipients().is_empty());
        zone.update_bosses(4_000, &mut Vec::new(), true, &mut world.random);
        assert_eq!(zone.bosses[&-28].mp, 100);
        assert_eq!(zone.bosses[&-28].attack_count, 2);
    }

    fn java_seed_for_joint_slot_prefix(prefix: &str) -> i64 {
        let length = prefix.split(',').count();
        let scenario = match length {
            2 => "1",
            4 => "0",
            _ => panic!("unsupported joint prefix"),
        };
        let rows = include_str!("../testdata/boss_zone_attack_java.tsv")
            .lines()
            .skip(1)
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .filter(|fields| {
                fields[0] == scenario && matches!(fields[9], "101" | "202" | "303" | "404")
            })
            .take(length)
            .collect::<Vec<_>>();
        assert_eq!(
            rows.iter()
                .map(|fields| fields[15])
                .collect::<Vec<_>>()
                .join(","),
            prefix
        );
        rows[0][1].parse().unwrap()
    }

    #[test]
    fn boss_java_reference_coupled_attacks_flow_through_production_zone() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        let mut scenario = None;
        let mut moves = 0;
        let mut previous_uses = 0;
        let mut checked = 0;
        let mut cooldown_moves = 0;
        let mut mana_moves = 0;
        let mut out_of_range_moves = 0;
        let mut non_pk_frames = 0;
        for row in include_str!("../testdata/boss_zone_attack_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let target_position = Position {
                x: fields[4].parse().unwrap(),
                y: fields[5].parse().unwrap(),
            };
            let mana_blocked = fields[7] == "true";
            if scenario != Some(fields[0]) {
                scenario = Some(fields[0]);
                moves = 0;
                previous_uses = 0;
                let slots = fields[2].parse::<usize>().unwrap();
                world = world_with_boss_skill(
                    if slots == 2 { 13 } else { 0 },
                    1,
                    fields[3].parse().unwrap(),
                );
                world.random = JavaRandom::new(fields[1].parse().unwrap());
                let zone = world.zones.get_mut(&key).unwrap();
                zone.players.get_mut(&PlayerId(1)).unwrap().position = target_position;
                if fields[0] == "2" || fields[6] == "true" {
                    let returned = zone.leave(PlayerId(1)).unwrap();
                    zone.join(if fields[6] == "true" {
                        player(1)
                    } else {
                        returned
                    })
                    .unwrap();
                }
                let boss = zone.bosses.get_mut(&-28).unwrap();
                if slots == 2 {
                    let mut ordinary = boss.phase().skills[0];
                    ordinary.template_id = SkillTemplateId(0);
                    ordinary.skill_id = 4;
                    ordinary.cooldown_ms = 100;
                    boss.definition.phases[0].skills.push(ordinary);
                }
                if mana_blocked {
                    boss.definition.phases[0].skills[0].mana_use = boss.phase().max_mp + 1;
                }
            }
            let now_ms = fields[9].parse().unwrap();
            world.now_ms = now_ms;
            let zone = world.zones.get_mut(&key).unwrap();
            for target in zone.players.values_mut() {
                target.combat.hp = target.combat.max_hp;
            }
            let boss = zone.bosses.get_mut(&-28).unwrap();
            boss.pk_type = fields[10].parse().unwrap();
            let in_range_before =
                java_boss_within_attack_range(boss.position, target_position, 100);
            let previous_draws = world.random.draws;
            let updates = zone.update_bosses(now_ms, &mut Vec::new(), true, &mut world.random);
            let moved = updates
                .iter()
                .filter(|update| matches!(update.event, WorldEvent::BossMoved { boss_id: -28, .. }))
                .count();
            moves += moved;
            let boss = &zone.bosses[&-28];
            assert_eq!(
                boss.effective_pk_type(),
                fields[10].parse::<i8>().unwrap(),
                "pk: {row}"
            );
            assert_eq!(
                boss.target_cache.target.as_ref().map(|target| target.id.0),
                Some(fields[11].parse().unwrap()),
                "target: {row}"
            );
            assert_eq!(
                boss.target_cache.last_target_at_ms,
                fields[12].parse::<u64>().unwrap(),
                "cache time: {row}"
            );
            assert_eq!(
                boss.target_cache.timeout_ms,
                fields[13].parse::<u64>().unwrap(),
                "ttl: {row}"
            );
            assert_eq!(
                boss.last_attack_at_ms,
                fields[14].parse::<u64>().unwrap(),
                "attempt time: {row}"
            );
            assert_eq!(
                boss.selected_skill_index.map_or(-1, |index| index as i32),
                fields[15].parse::<i32>().unwrap(),
                "slot: {row}"
            );
            assert_eq!(
                boss.selected_skill_id.unwrap_or(-1),
                fields[16].parse::<i16>().unwrap(),
                "wire: {row}"
            );
            assert_eq!(
                boss.skill_selection_count,
                fields[17].parse::<usize>().unwrap(),
                "selections: {row}"
            );
            assert_eq!(
                boss.attack_count,
                fields[18].parse::<usize>().unwrap(),
                "uses: {row}"
            );
            assert_eq!(
                boss.position,
                Position {
                    x: fields[19].parse().unwrap(),
                    y: fields[20].parse().unwrap()
                },
                "position: {row}"
            );
            assert_eq!(moves, fields[21].parse::<usize>().unwrap(), "moves: {row}");
            assert_eq!(
                world.random.draws,
                fields[22].parse::<u64>().unwrap(),
                "draws: {row}"
            );
            if moved > 0 && in_range_before && boss.attack_count == previous_uses {
                if mana_blocked {
                    mana_moves += 1;
                } else if fields[3] == "2000" {
                    cooldown_moves += 1;
                }
            }
            if moved > 0 && !in_range_before {
                out_of_range_moves += 1;
            }
            if boss.pk_type == PK_NON {
                assert!(updates.is_empty(), "non-pk: {row}");
                assert_eq!(world.random.draws, previous_draws, "non-pk draws: {row}");
                non_pk_frames += 1;
            }
            previous_uses = boss.attack_count;
            checked += 1;
        }
        assert_eq!(checked, 847);
        assert_eq!(non_pk_frames, 77);
        assert!(cooldown_moves > 0 && mana_moves > 0 && out_of_range_moves > 0);
    }

    #[test]
    fn boss_zone_can_damage_home_pet_with_an_away_owner_and_no_observers() {
        let mut world = World::new();
        for map_id in [MapId(0), MapId(21)] {
            world.add_zone(Zone::new(map_id, ZoneId(0))).unwrap();
        }
        let mut master = player(1);
        master.session_id = 7_331;
        world
            .execute(WorldCommand::Join {
                player: master,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Follow, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::ChangePetStatus {
                master_id: PlayerId(1),
                status: PetStatus::GoHome,
            })
            .unwrap();
        world.set_combat_enabled(false);
        let arrival = world.advance_time(Duration::from_millis(2_000));
        let home = ZoneKey {
            map_id: MapId(21),
            zone_id: ZoneId(0),
        };
        assert!(arrival.iter().any(|update| matches!(update.event, WorldEvent::PetJoined { master_id: PlayerId(1), zone, .. } if zone == home)));
        let home_actor = arrival
            .iter()
            .find_map(|update| match &update.event {
                WorldEvent::PetJoined { actor, .. } => Some(actor.clone()),
                _ => None,
            })
            .unwrap();
        let zone = world.zones.get_mut(&home).unwrap();
        assert!(zone.players.is_empty());
        let position = zone.pets[&PlayerId(1)].position;
        let hp = zone.pets[&PlayerId(1)].combat.hp;
        let previous_version = zone.pets[&PlayerId(1)].combat_version;
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].map_id = home.map_id;
        definition.phases[0].candidate_map_ids = vec![home.map_id];
        definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 1,
            template_id: SkillTemplateId(1),
            point: 1,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 0,
            weight: 0,
            damage_percent: 100,
        }];
        let boss = WorldBoss::from_definition(definition, 0, home, position, 2_000).unwrap();
        zone.bosses.insert(-28, boss);
        world.set_combat_enabled(true);
        let updates = world.advance_time(Duration::from_millis(101));
        assert!(updates.iter().any(|update| update.recipients.is_empty() && matches!(update.event,
            WorldEvent::BossPetDamaged { master_id: PlayerId(1), pet_id: PlayerId(-1), damage: 10, hp_remaining,
                session_id: 7_331, combat_version, ref actor, .. } if hp_remaining == hp - 10 && combat_version == previous_version + 1
                    && actor.identity == home_actor.identity && actor.session_id == 7_331 && actor.zone == home
                    && actor.sequence > home_actor.sequence
        )), "before_version={previous_version} updates={updates:?} boss={:?} candidates={:?}",
            world.zones[&home].bosses[&-28], crate::zone::boss_target_candidates(&world.zones[&home].boss_target_order, &world.zones[&home].players, &world.zones[&home].pets));
        assert_eq!(
            world.zones[&home].pets[&PlayerId(1)].status,
            PetStatus::GoHome
        );
        assert_eq!(world.zones[&home].pets[&PlayerId(1)].combat.hp, hp - 10);
        assert_eq!(
            world.zones[&ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0)
            }]
                .players[&PlayerId(1)]
                .combat
                .hp,
            100
        );
    }

    #[test]
    fn boss_presence_reports_stored_pk_and_waiting_non_pk_without_attack_draws() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for (pk_type, state, expected) in [
            (PK_NON, BossState::Active, PK_NON),
            (3, BossState::Active, 3),
            (PK_ALL, BossState::Waiting, PK_NON),
        ] {
            let mut world = world_with_boss_skill(0, 1, 0);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-28)
                .unwrap();
            boss.pk_type = pk_type;
            boss.state = state;
            let listed = world
                .execute(WorldCommand::ListBosses {
                    player_id: PlayerId(1),
                })
                .unwrap();
            assert!(listed.updates.iter().any(|update| matches!(update.event,
                WorldEvent::BossJoined { boss_id: -28, pk_type, .. } if pk_type == expected
            )));
            let before = world.random.clone();
            let updates = world.advance_time(Duration::from_millis(101));
            assert!(!updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::BossMoved { .. }
                    | WorldEvent::BossPlayerDamaged { .. }
                    | WorldEvent::BossPetDamaged { .. }
            )));
            assert_eq!(world.random, before);
            let boss = &world.zones[&key].bosses[&-28];
            assert_eq!(boss.last_skill_selection_at_ms, None);
            assert_eq!(boss.last_attack_at_ms, 0);
        }
    }

    #[test]
    fn boss_post_movement_melee_miss_still_injures_and_records_use_for_players_and_pets() {
        let fields = include_str!("../testdata/boss_zone_attack_java.tsv")
            .lines()
            .skip(1)
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .find(|fields| fields[0] == "76" && fields[8] == "2")
            .unwrap();
        let position = Position {
            x: fields[19].parse().unwrap(),
            y: fields[20].parse().unwrap(),
        };
        assert!(!java_boss_within_attack_range(
            position,
            Position::default(),
            100
        ));
        for map_id in [MapId(0), MapId(113), MapId(141)] {
            for pet_target in [false, true] {
                for defense in [0, 10] {
                    for shield in [false, true] {
                        let key = ZoneKey {
                            map_id,
                            zone_id: ZoneId(0),
                        };
                        let mut zone = Zone::new(map_id, key.zone_id);
                        let mut victim = player(1);
                        victim.combat.defense = defense;
                        victim.shield_until_ms = shield.then_some(1_000);
                        zone.join(victim).unwrap();
                        if pet_target {
                            let mut disciple = pet(1, PetStatus::Follow, Position::default());
                            disciple.combat.defense = defense;
                            disciple.shield_until_ms = shield.then_some(1_000);
                            zone.join_home_pet(disciple).unwrap();
                        }
                        let target_key = if pet_target {
                            crate::boss_target::BossTargetKey::Pet(PlayerId(1))
                        } else {
                            crate::boss_target::BossTargetKey::Player(PlayerId(1))
                        };
                        let target = crate::zone::boss_target_candidates(
                            &zone.boss_target_order,
                            &zone.players,
                            &zone.pets,
                        )
                        .into_iter()
                        .find(|target| target.key == target_key)
                        .unwrap();
                        let mut definition = boss_definition(-28);
                        definition.phases.truncate(1);
                        definition.phases[0].map_id = map_id;
                        definition.phases[0].candidate_map_ids = vec![map_id];
                        definition.phases[0].skills = vec![WorldBossSkill {
                            skill_id: 223,
                            template_id: SkillTemplateId(0),
                            point: 1,
                            mana_use: 0,
                            mana_use_type: 0,
                            cooldown_ms: 0,
                            weight: 0,
                            damage_percent: 100,
                        }];
                        let mut boss =
                            WorldBoss::from_definition(definition, 0, key, Position::default(), 0)
                                .unwrap();
                        boss.target_cache = crate::boss_target::BossTargetCache {
                            target: Some(target),
                            last_target_at_ms: 0,
                            timeout_ms: 6_000,
                        };
                        zone.bosses.insert(-28, boss);
                        let mut random = JavaRandom::new(fields[1].parse().unwrap());
                        let updates = zone.update_bosses(101, &mut Vec::new(), true, &mut random);
                        let expected = if shield {
                            if is_java_instance_map(map_id) { 10 } else { 1 }
                        } else if map_id == MapId(113) {
                            10 - defense
                        } else {
                            i64::from(defense > 0)
                        };
                        let movement = updates.iter().position(|update| matches!(update.event,
                            WorldEvent::BossMoved { boss_id: -28, position: actual, .. } if actual == position
                        )).unwrap();
                        let hit = updates.iter().position(|update| match update.event {
                            WorldEvent::BossPlayerDamaged { damage, hp_remaining, .. } if !pet_target => damage == expected && hp_remaining == 100 - expected,
                            WorldEvent::BossPetDamaged { damage, hp_remaining, .. } if pet_target => damage == expected && hp_remaining == 100 - expected,
                            _ => false,
                        }).unwrap_or_else(|| panic!("map={map_id:?} pet={pet_target} defense={defense} shield={shield} expected={expected} updates={updates:?}"));
                        assert!(movement < hit);
                        let boss = &zone.bosses[&-28];
                        assert_eq!(boss.position, position);
                        assert_eq!(boss.attack_count, 1);
                        assert_eq!(boss.skill_last_used_at_ms[&0], 101);
                        assert_eq!(random.draws, fields[22].parse::<u64>().unwrap());
                        let (skin, targeting) = if pet_target {
                            let target = &zone.pets[&PlayerId(1)];
                            (&target.invisibility, &target.targeting)
                        } else {
                            let target = &zone.players[&PlayerId(1)];
                            (&target.invisibility, &target.targeting)
                        };
                        assert_eq!(skin.last_boss_hit_at_ms, 101);
                        assert!(targeting.temporary_enemies.contains(&PlayerId(-28)));
                    }
                }
            }
        }
    }

    fn world_with_cadich(max_hp: i64, hp: i64, attack: i64) -> World {
        let mut definition = boss_definition(-15);
        definition.phases.truncate(1);
        let phase = &mut definition.phases[0];
        phase.max_hp = max_hp;
        phase.attack = attack;
        phase.start_chat.clear();
        phase.middle_chat.clear();
        phase.end_chat.clear();
        phase.skills = [4, 3, 5, 1, 13]
            .into_iter()
            .map(|template_id| WorldBossSkill {
                skill_id: 100 + template_id,
                template_id: SkillTemplateId(template_id),
                point: 1,
                mana_use: 0,
                mana_use_type: 0,
                cooldown_ms: 1_000,
                weight: 1,
                damage_percent: 100,
            })
            .collect();
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let mut target = player(1);
        target.name = "Goku".to_owned();
        target.combat.hp = 10_000;
        target.combat.max_hp = 10_000;
        world
            .execute(WorldCommand::Join {
                player: target,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -15,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-15)
            .unwrap()
            .hp = hp;
        cache_boss_target(
            &mut world,
            key,
            -15,
            crate::boss_target::BossTargetKey::Player(PlayerId(1)),
            0,
        );
        world
    }

    #[test]
    fn cadich_monkey_waits_two_seconds_and_does_not_consume_a_skill_cast() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_cadich(100, 49, 100);
        let started = world.advance_time(Duration::from_millis(1_000));
        assert!(
            matches!(started[0].event, WorldEvent::BossChat { boss_id: -15, ref text, .. }
            if text == "Ha ha ha, ha ha ha")
        );
        assert!(matches!(
            started[1].event,
            WorldEvent::MonkeyCastStarted {
                player_id: PlayerId(-15),
                skill_id: 113,
                ..
            }
        ));
        let boss = world.zones[&key].bosses.get(&-15).unwrap();
        assert!(!boss.is_monkey(1_000));
        assert_eq!(
            (boss.hp, boss.max_hp, boss.attack, boss.attack_count),
            (49, 100, 100, 0)
        );
        assert_eq!(boss.selected_skill_id, None);
        assert!(boss.skill_last_used_at_ms.is_empty());
        assert!(world.advance_time(Duration::from_millis(1_999)).is_empty());
        let finished = world.advance_time(Duration::from_millis(1));
        assert!(
            matches!(finished[0].event, WorldEvent::BossChat { boss_id: -15, ref text, .. }
            if text == "Thế nào Goku? Mi đã thấy phép biến hình của người Xayda rồi chứ?")
        );
        assert!(finished.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyTransformed {
                player_id: PlayerId(-15),
                level: 1,
                duration_ms: 100_000,
                ..
            }
        )));
        let boss = world.zones[&key].bosses.get(&-15).unwrap();
        assert_eq!((boss.hp, boss.max_hp, boss.attack), (140, 140, 104));
        assert_eq!(boss.monkey_until_ms, Some(103_000));
        assert_eq!(boss.selected_skill_id, None);
        assert_eq!(boss.attack_count, 0);
        assert!(boss.skill_last_used_at_ms.is_empty());
    }

    #[test]
    fn cadich_monkey_threshold_uses_java_integer_division_and_not_the_random_skill_slot() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for (max_hp, hp) in [(100, 50), (101, 50), (3, 1)] {
            let mut world = world_with_cadich(max_hp, hp, 1);
            for _ in 0..10 {
                let updates = world.advance_time(Duration::from_millis(1_000));
                assert!(
                    !updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyCastStarted { .. } | WorldEvent::MonkeyTransformed { .. }
                    )),
                    "max_hp={max_hp} hp={hp}"
                );
            }
            assert_eq!(world.zones[&key].bosses[&-15].max_hp, max_hp);
        }
    }

    #[test]
    fn cadich_monkey_stats_preserve_64_bit_hp_for_152_original_vectors() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut cases = 0;
        for line in include_str!("../testdata/cadich_npoint_java.tsv")
            .lines()
            .skip(1)
        {
            let values: Vec<i64> = line
                .split('\t')
                .map(|field| field.parse().unwrap())
                .collect();
            assert_eq!(values.len(), 11);
            let mut world = world_with_cadich(values[8], 1, values[9]);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-15)
                .unwrap();
            boss.cadich_monkey_used = true;
            boss.cadich_monkey_preparation = Some(crate::model::CadichMonkeyPreparation {
                finishes_at_ms: 3_000,
                target_id: PlayerId(1),
                target_name: "Goku".to_owned(),
            });
            world.advance_time(Duration::from_millis(3_000));
            let boss = &world.zones[&key].bosses[&-15];
            assert_eq!(
                (boss.hp, boss.max_hp, boss.attack),
                (
                    values[8].saturating_mul(2).min(values[4]),
                    values[4],
                    values[5]
                ),
                "{line}"
            );
            assert_eq!(values[6], 110);
            assert!(boss.is_monkey(3_000));
            let boundary = world
                .zones
                .get_mut(&key)
                .unwrap()
                .update_skill_effects(103_000);
            assert!(
                !boundary
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
            );
            world
                .zones
                .get_mut(&key)
                .unwrap()
                .update_skill_effects(103_001);
            let boss = &world.zones[&key].bosses[&-15];
            assert_eq!(
                (boss.hp, boss.max_hp, boss.attack),
                (values[7], values[8], values[9]),
                "{line}"
            );
            assert_eq!(values[10], 0);
            cases += 1;
        }
        assert_eq!(cases, 152);
    }

    #[test]
    fn cadich_attack_branch_matches_108_original_java_vectors_with_controlled_targets_and_rng() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut cases = 0;
        for line in include_str!("../testdata/cadich_attack_java.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 19);
            let mut world =
                world_with_cadich(fields[0].parse().unwrap(), fields[1].parse().unwrap(), 100);
            let zone = world.zones.get_mut(&key).unwrap();
            let boss = zone.bosses.get_mut(&-15).unwrap();
            boss.last_attack_at_ms = fields[3].parse().unwrap();
            boss.cadich_monkey_used = fields[4].parse().unwrap();
            boss.selected_skill_id = Some(104);
            match fields[5] {
                "0" => zone.players.clear(),
                "1" => zone.players.get_mut(&PlayerId(1)).unwrap().combat.hp = 0,
                "2" => (),
                other => panic!("invalid target state {other}"),
            }
            let started = world.advance_time(Duration::from_millis(fields[2].parse().unwrap()));
            let transformed: bool = fields[6].parse().unwrap();
            assert_eq!(
                started
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyCastStarted { .. })),
                transformed,
                "{line}"
            );
            if transformed {
                world.advance_time(Duration::from_millis(2_000));
                assert_eq!(fields[17], "0");
            }
            let boss = &world.zones[&key].bosses[&-15];
            assert_eq!(world.now_ms, fields[7].parse::<u64>().unwrap(), "{line}");
            assert_eq!(
                (boss.hp, boss.max_hp, boss.attack),
                (
                    fields[8].parse().unwrap(),
                    fields[9].parse().unwrap(),
                    fields[10].parse().unwrap(),
                ),
                "{line}"
            );
            assert_eq!(
                boss.last_attack_at_ms,
                fields[11].parse::<u64>().unwrap(),
                "{line}"
            );
            assert_eq!(
                boss.selected_skill_id,
                Some(fields[12].parse().unwrap()),
                "{line}"
            );
            assert_eq!(
                boss.cadich_monkey_used,
                fields[13].parse::<bool>().unwrap(),
                "{line}"
            );
            assert_eq!(
                boss.monkey_level,
                fields[14].parse::<u8>().unwrap(),
                "{line}"
            );
            assert_eq!(
                boss.monkey_until_ms.map_or(0, |until| until - world.now_ms),
                fields[15].parse::<u64>().unwrap(),
                "{line}"
            );
            assert_eq!(
                boss.attack_count,
                fields[16].parse::<usize>().unwrap(),
                "{line}"
            );
            cases += 1;
        }
        assert_eq!(cases, 108);
    }

    #[test]
    fn cadich_damage_guards_match_24_original_java_injured_vectors() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut cases = 0;
        for line in include_str!("../testdata/cadich_injured_java.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<&str> = line.split('\t').collect();
            let mut world = world_with_cadich(100, fields[0].parse().unwrap(), 100);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-15)
                .unwrap();
            if fields[2].parse::<bool>().unwrap() {
                boss.cadich_monkey_preparation = Some(crate::model::CadichMonkeyPreparation {
                    finishes_at_ms: 2_000,
                    target_id: PlayerId(1),
                    target_name: "Goku".to_owned(),
                });
            }
            let applied =
                boss.damage_after_immunity(fields[1].parse::<i64>().unwrap().min(boss.hp));
            boss.hp -= applied;
            assert_eq!(
                boss.reported_damage(applied),
                fields[4].parse::<i64>().unwrap(),
                "{line}"
            );
            assert_eq!(boss.hp, fields[5].parse::<i64>().unwrap(), "{line}");
            assert_eq!(boss.hp == 0, fields[6].parse::<bool>().unwrap(), "{line}");
            cases += 1;
        }
        assert_eq!(cases, 24);
    }

    #[test]
    fn cadich_monkey_finishes_in_flight_despite_stun_and_disabled_combat_but_never_recasts() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_cadich(100, 49, 100);
        world.advance_time(Duration::from_millis(1_000));
        let zone = world.zones.get_mut(&key).unwrap();
        zone.bosses.get_mut(&-15).unwrap().sleep_until_ms = Some(5_000);
        let completed = zone.update_bosses(3_000, &mut Vec::new(), false, &mut world.random);
        assert!(
            completed
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        zone.update_skill_effects(103_001);
        zone.bosses.get_mut(&-15).unwrap().hp = 49;
        let next = zone.update_bosses(104_000, &mut Vec::new(), true, &mut world.random);
        assert!(!next.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyCastStarted { .. } | WorldEvent::MonkeyTransformed { .. }
        )));
        let boss = zone.bosses.get_mut(&-15).unwrap();
        respawn_boss_state(boss, 105_000);
        assert!(boss.cadich_monkey_used);
        assert!(boss.cadich_monkey_preparation.is_none());
    }

    #[test]
    fn cadich_monkey_uses_canonical_identity_not_runtime_id_or_custom_id_collision() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for canonical_id in [Some(-15), None, Some(-28)] {
            let mut world = world_with_cadich(100, 49, 100);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-15)
                .unwrap();
            boss.definition.canonical_id = canonical_id;
            boss.id = -19;
            boss.definition.phases[0].skills.truncate(3);
            let updates = world.advance_time(Duration::from_millis(1_000));
            assert_eq!(
                updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyCastStarted {
                        player_id: PlayerId(-19),
                        ..
                    }
                )),
                canonical_id == Some(-15)
            );
        }
    }

    #[test]
    fn cadich_monkey_finishes_after_target_leaves_and_empty_target_attempts_keep_java_cadence() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_cadich(100, 49, 100);
        world.zones.get_mut(&key).unwrap().players.clear();
        assert!(world.advance_time(Duration::from_millis(1_000)).is_empty());
        assert_eq!(world.zones[&key].bosses[&-15].last_attack_at_ms, 1_000);
        let mut target = player(1);
        target.name = "Goku".to_owned();
        world.zones.get_mut(&key).unwrap().join(target).unwrap();
        assert!(world.advance_time(Duration::from_millis(100)).is_empty());
        let start = world.advance_time(Duration::from_millis(1));
        assert!(
            start
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyCastStarted { .. }))
        );
        world.zones.get_mut(&key).unwrap().players.clear();
        let finish = world.advance_time(Duration::from_millis(2_000));
        assert!(finish.iter().any(|update| matches!(update.event,
            WorldEvent::BossChat { ref text, .. } if text.contains("Goku")
        )));
        assert_eq!(world.zones[&key].bosses[&-15].max_hp, 140);
    }

    #[test]
    fn cadich_monkey_removal_and_death_cannot_complete_a_stale_preparation() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for remove in [false, true] {
            let mut world = world_with_cadich(100, 49, 100);
            world.advance_time(Duration::from_millis(1_000));
            if remove {
                world
                    .execute(WorldCommand::RemoveBoss { boss_id: -15 })
                    .unwrap();
            } else {
                let boss = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .bosses
                    .get_mut(&-15)
                    .unwrap();
                boss.definition.phases[0].respawn_delay_ms = 10_000;
                mark_boss_dead(boss, 1_000);
                assert!(boss.cadich_monkey_preparation.is_none());
            }
            let updates = world.advance_time(Duration::from_millis(2_000));
            assert!(
                !updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
            );
        }
    }

    #[test]
    fn cadich_monkey_is_immune_to_normal_piercing_pet_and_both_egg_attack_paths() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for source in ["player", "piercing", "player_egg", "pet", "pet_egg"] {
            let mut world = world_with_cadich(100, 49, 100);
            world.advance_time(Duration::from_millis(4_000));
            let zone = world.zones.get_mut(&key).unwrap();
            let attacker = zone.players.get_mut(&PlayerId(1)).unwrap();
            attacker.targeting.temporary_enemies.insert(PlayerId(-15));
            let mut melee = pet(1, PetStatus::Attack, Position::default()).skills[0]
                .as_ref()
                .unwrap()
                .clone();
            if source == "piercing" {
                melee.spec.template_id = SkillTemplateId(11);
                attacker.prepare_laser_at_ms = Some(0);
            }
            attacker.selected_skill = Some(melee.spec.template_id);
            attacker.learn_skill(melee);
            if source.ends_with("egg") {
                attacker.activation_sets.immortal_egg_minion = true;
                attacker.egg_minion = Some(WorldEggMinion {
                    template_id: 8,
                    hp: 50,
                    max_hp: 50,
                    damage: 50,
                    expires_at_ms: Some(120_000),
                });
            }
            let updates = if source.starts_with("pet") {
                let mut disciple = pet(1, PetStatus::Attack, Position::default());
                if source.ends_with("egg") {
                    disciple.activation_sets.immortal_egg_minion = true;
                    disciple.egg_minion = attacker.egg_minion.take();
                }
                world
                    .execute(WorldCommand::RegisterPet { pet: disciple })
                    .unwrap();
                world.advance_time(Duration::from_millis(250))
            } else {
                world
                    .execute(WorldCommand::AttackPlayer {
                        attacker_id: PlayerId(1),
                        target_id: PlayerId(-15),
                    })
                    .unwrap()
                    .updates
            };
            assert_eq!(world.zones[&key].bosses[&-15].hp, 49, "{source}");
            assert!(
                updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::BossDamaged {
                        boss_id: -15,
                        damage: 0,
                        died: false,
                        ..
                    } | WorldEvent::PetBossDamaged {
                        boss_id: -15,
                        damage: 0,
                        died: false,
                        ..
                    }
                )),
                "{source}"
            );
            if source.ends_with("egg") {
                assert!(
                    updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::EggMinionAttackedPlayer {
                            target_id: PlayerId(-15),
                            damage: 0,
                            ..
                        }
                    )),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn cadich_monkey_is_immune_to_self_destruct_channels_and_mafuba_ticks() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for template_id in [14, 24, 25] {
            let mut world = world_with_cadich(10_000, 4_999, 100);
            world.advance_time(Duration::from_millis(4_000));
            let caster = world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .get_mut(&PlayerId(1))
                .unwrap();
            caster.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(template_id),
                    skill_id: 100 + template_id,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 100,
                    mana_use: 0,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 0,
                },
                None,
            ));
            caster.selected_skill = Some(SkillTemplateId(template_id));
            caster.prepare_bomb_at_ms = Some(0);
            caster.prepare_special_skill_at_ms = Some(0);
            caster.special_skill_template_id = Some(SkillTemplateId(template_id));
            caster.special_skill_dir = Some(1);
            let response = world
                .execute(WorldCommand::ExecuteSkillNotFocus {
                    player_id: PlayerId(1),
                    template_id: SkillTemplateId(template_id),
                    status: if template_id == 14 { 0 } else { 21 },
                    target_id: None,
                    aim: Some(SpecialSkillAim {
                        dir: 1,
                        ..SpecialSkillAim::default()
                    }),
                    combat_state: PlayerCombatStateUpdate {
                        effects: PlayerCombatEffects::default(),
                        stamina: 1_000,
                        technique: TechniqueBonuses::default(),
                        core: TechniqueCore::default(),
                        activation_sets: ActivationSetBonuses::default(),
                    },
                })
                .unwrap();
            assert_eq!(
                world.zones[&key].bosses[&-15].hp, 4_999,
                "template={template_id}"
            );
            assert!(
                response.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::BossDamaged {
                        boss_id: -15,
                        damage: 0,
                        died: false,
                        ..
                    }
                )),
                "template={template_id} updates={:?}",
                response.updates
            );
        }
        let mut world = world_with_cadich(10_000, 4_999, 100);
        world.advance_time(Duration::from_millis(1_000));
        let zone = world.zones.get_mut(&key).unwrap();
        zone.players.get_mut(&PlayerId(1)).unwrap().combat.attack = 1_000;
        zone.bosses.get_mut(&-15).unwrap().mafuba_seal = Some(MafubaSeal {
            until_ms: 10_000,
            next_tick_ms: 1_500,
            damage: 1_000,
            caster_id: PlayerId(1),
            skill_id: 126,
            type_item: 0,
        });
        let immune = zone.update_mafuba(1_500);
        assert_eq!(zone.bosses[&-15].hp, 4_999);
        assert!(
            !immune
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossDamaged { .. }))
        );
        zone.bosses.get_mut(&-15).unwrap().cadich_monkey_preparation = None;
        let damaged = zone.update_mafuba(2_000);
        assert!(damaged.iter().any(
            |update| matches!(update.event, WorldEvent::BossDamaged { damage, .. } if damage > 0)
        ));
    }

    #[test]
    fn cadich_lethal_damage_is_reported_as_zero_like_original_injured_override() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_cadich(100, 1, 100);
        let attacker = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        let melee = pet(1, PetStatus::Attack, Position::default()).skills[0]
            .as_ref()
            .unwrap()
            .clone();
        attacker.learn_skill(melee);
        attacker.selected_skill = Some(SkillTemplateId(0));
        attacker.targeting.temporary_enemies.insert(PlayerId(-15));
        let killed = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-15),
            })
            .unwrap();
        assert!(killed.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossDamaged {
                boss_id: -15,
                damage: 0,
                hp_remaining: 0,
                died: true,
                ..
            }
        )));
    }

    #[test]
    fn boss_hold_locks_target_without_damage_and_preserves_caster_for_late_observer() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(23, 3, 100);
        let cast = world.advance_time(Duration::from_millis(101));
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::SkillActivated {
                player_id: PlayerId(-28),
                skill_id: 223,
                ..
            }
        ) && update.recipients == vec![PlayerId(1), PlayerId(2)]));
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(-28),
                player_id: PlayerId(1),
                effect_id: 32,
                duration_ms: 15_000,
                ..
            }
        )));
        assert!(
            !cast
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
        assert_eq!(
            world.execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 10, y: 0 },
            }),
            Err(WorldError::PlayerStunned)
        );
        assert_eq!(
            world.execute(WorldCommand::ValidateSkillChannel {
                player_id: PlayerId(1),
            }),
            Err(WorldError::PlayerStunned)
        );

        world.set_combat_enabled(false);
        assert!(
            !world
                .advance_time(Duration::from_millis(50))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 32, .. }
                ))
        );
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(-28),
                player_id: PlayerId(1),
                effect_id: 32,
                duration_ms: 14_950,
                ..
            }
        ) && update.recipients == vec![PlayerId(2)]));
        assert!(
            !world
                .advance_time(Duration::from_millis(14_950))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 32, .. }
                ))
        );
        let expired = world.advance_time(Duration::from_millis(1));
        for target in [PlayerId(1), PlayerId(-28)] {
            assert!(expired.iter().any(|update| matches!(update.event,
                WorldEvent::EffectRemoved { player_id, effect_id: 32, .. } if player_id == target
            )));
        }
        world.set_combat_enabled(true);
        assert!(
            world
                .execute(WorldCommand::ValidateSkillChannel {
                    player_id: PlayerId(1)
                })
                .is_ok()
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
    }

    #[test]
    fn boss_monkey_all_levels_casts_instantly_without_damage_and_reverts_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let heads = [192, 195, 196, 199, 197, 200, 198];
        for point in 1..=7 {
            let mut world = world_with_boss_skill(13, point, 100);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-28)
                .unwrap();
            boss.hp = 500;
            boss.max_hp = 1_000;
            boss.attack = 100;
            let player_hp = world.zones[&key].players[&PlayerId(1)].combat.hp;
            let cast = world.advance_time(Duration::from_millis(101));
            let duration_ms = (point as u64 + 5) * 10_000;
            assert_eq!(
                cast.iter()
                    .filter(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyCastStarted {
                            player_id: PlayerId(-28),
                            skill_id: 223,
                            ..
                        }
                    ))
                    .count(),
                1
            );
            assert!(
                !cast
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyPreparing { .. }))
            );
            assert_eq!(cast.iter().filter(|update| matches!(update.event,
                WorldEvent::MonkeyTransformed { player_id: PlayerId(-28), skill_id: 223, level,
                    duration_ms: duration, head, body: 193, leg: 194, .. }
                    if i32::from(level) == point && duration == duration_ms && head == heads[(point - 1) as usize]
            )).count(), 1, "point={point}");
            assert!(
                !cast
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
            );
            assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, player_hp);
            let boss = &world.zones[&key].bosses[&-28];
            assert_eq!(
                (boss.hp, boss.max_hp, boss.attack),
                (
                    1_000,
                    1_000 + 1_000 * i64::from(point + 3) * 10 / 100,
                    100 + i64::from(point + 3)
                )
            );
            world.set_combat_enabled(false);
            let boundary = world.advance_time(Duration::from_millis(duration_ms));
            assert!(!boundary.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyReverted {
                    player_id: PlayerId(-28),
                    ..
                }
            )));
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(visible.updates.iter().any(|update| matches!(update.event,
                WorldEvent::MonkeyAppearanceObserved { player_id: PlayerId(-28), head, body: 193, leg: 194, .. }
                    if head == heads[(point - 1) as usize]
            )));
            assert!(
                !visible
                    .updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
            );
            let expired = world.advance_time(Duration::from_millis(1));
            assert_eq!(
                expired
                    .iter()
                    .filter(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyReverted {
                            player_id: PlayerId(-28),
                            selected_skill_id: Some(223),
                            monkey_skill_id: Some(223),
                            ..
                        }
                    ))
                    .count(),
                1
            );
            let boss = &world.zones[&key].bosses[&-28];
            assert_eq!((boss.hp, boss.max_hp, boss.attack), (1_000, 1_000, 100));
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
            );
        }
    }

    #[test]
    fn boss_monkey_first_use_with_three_million_ms_cooldown_does_not_block_other_skills() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 3_000_000);
        world.random = JavaRandom::new(java_seed_for_joint_slot_prefix("0,1,0,1"));
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        let mut ordinary = boss.phase().skills[0];
        ordinary.skill_id = 4;
        ordinary.template_id = SkillTemplateId(0);
        ordinary.cooldown_ms = 100;
        boss.definition.phases[0].skills.push(ordinary);
        let cast = world.advance_time(Duration::from_millis(101));
        assert!(
            cast.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyTransformed {
                    player_id: PlayerId(-28),
                    ..
                }
            )),
            "first use must not wait for its own cooldown"
        );
        let first_hit = world.advance_time(Duration::from_millis(101));
        assert!(first_hit.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged {
                boss_id: -28,
                skill_id: 4,
                critical: true,
                ..
            }
        )));
        let cooling = world.advance_time(Duration::from_millis(101));
        assert!(!cooling.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyTransformed { .. } | WorldEvent::BossPlayerDamaged { .. }
        )));
        let second_hit = world.advance_time(Duration::from_millis(101));
        assert!(
            second_hit.iter().any(|update| matches!(
                update.event,
                WorldEvent::BossPlayerDamaged {
                    boss_id: -28,
                    skill_id: 4,
                    critical: true,
                    ..
                }
            )),
            "a cooling skill must not freeze selection of other skills"
        );
        let boss = &world.zones[&key].bosses[&-28];
        assert_eq!(boss.skill_last_used_at_ms[&0], 101);
        assert_eq!(boss.skill_last_used_at_ms[&1], 404);
        assert_eq!((boss.skill_selection_count, boss.attack_count), (4, 3));
    }

    #[test]
    fn boss_skill_cooldown_matches_java_grace_and_does_not_share_other_skill_history() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 3_000_000);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        for cooldown_ms in [0_u64, 1, 49, 50, 51, 100, 60_000, 3_000_000] {
            assert!(!boss.skill_is_cooling(1, cooldown_ms, 0));
            boss.skill_last_used_at_ms.insert(0, 100);
            let ready_after_ms = cooldown_ms.saturating_sub(50);
            for elapsed in [
                0,
                ready_after_ms.saturating_sub(1),
                ready_after_ms,
                ready_after_ms + 1,
            ] {
                assert_eq!(
                    boss.skill_is_cooling(0, cooldown_ms, 100 + elapsed),
                    cooldown_ms >= 50 && elapsed <= ready_after_ms
                );
                assert!(!boss.skill_is_cooling(1, cooldown_ms, 100 + elapsed));
            }
        }
    }

    #[test]
    fn boss_java_reference_controlled_clock_cooldown_vectors() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 1_000);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        let fixture = include_str!("../testdata/boss_skill_cooldown_java.tsv");
        let mut checked = 0;
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let cooldown = fields[0].parse::<u64>().unwrap();
            let last = fields[1].parse::<i64>().unwrap();
            let now = fields[2].parse::<u64>().unwrap();
            let accepted = fields[3].parse::<bool>().unwrap();
            boss.skill_last_used_at_ms.clear();
            if last >= 0 {
                boss.skill_last_used_at_ms
                    .insert(0, u64::try_from(last).unwrap());
            }
            assert_eq!(!boss.skill_is_cooling(0, cooldown, now), accepted, "{row}");
            assert!(!boss.skill_is_cooling(1, cooldown, now), "{row}");
            checked += 1;
        }
        assert_eq!(checked, 96);
    }

    #[test]
    fn boss_java_reference_same_wire_independent_slot_trace() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 1_000);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        boss.definition.phases[0].skills[0].skill_id = 231;
        let mut second = boss.phase().skills[0];
        second.cooldown_ms = 2_000;
        boss.definition.phases[0].skills.push(second);
        let fixture = include_str!("../testdata/boss_skill_selection_java.tsv");
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let when = fields[1].parse::<u64>().unwrap();
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-28)
                .unwrap();
            let index = fields[0].parse::<usize>().unwrap();
            let skill = boss.phase().skills[index];
            boss.selected_skill_index = Some(index);
            boss.selected_skill_id = Some(skill.skill_id);
            let accepted = !boss.skill_is_cooling(index, skill.cooldown_ms, when);
            if accepted {
                boss.record_selected_skill_use(when);
            }
            let last_first = boss
                .skill_last_used_at_ms
                .get(&0)
                .copied()
                .map_or(-1, |time| i64::try_from(time).unwrap());
            let last_second = boss
                .skill_last_used_at_ms
                .get(&1)
                .copied()
                .map_or(-1, |time| i64::try_from(time).unwrap());
            let selected_cooldown = boss
                .selected_skill_index
                .map(|index| boss.phase().skills[index].cooldown_ms);
            actual.push((
                boss.selected_skill_index,
                boss.selected_skill_id,
                selected_cooldown,
                accepted,
                last_first,
                last_second,
            ));
            expected.push((
                Some(fields[0].parse::<usize>().unwrap()),
                Some(fields[2].parse::<i16>().unwrap()),
                Some(fields[3].parse::<u64>().unwrap()),
                fields[4].parse::<bool>().unwrap(),
                fields[5].parse::<i64>().unwrap(),
                fields[6].parse::<i64>().unwrap(),
            ));
        }
        assert_eq!(actual, expected);
        assert_eq!(actual.len(), 4);
    }

    fn assert_controlled_boss_selection_java_trace(fixture: &str, mixed_targets: bool) {
        const EPOCH: u64 = 1_700_000_000_000;
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut profile = None;
        let mut world = World::new();
        let mut checked = 0;
        for row in fixture.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let seed = fields[0].parse::<i64>().unwrap();
            let slots = fields[1].parse::<usize>().unwrap();
            if profile != Some((seed, slots)) {
                world = world_with_boss_skill(0, 1, 0);
                world.random = JavaRandom::new(seed);
                world.now_ms = EPOCH;
                profile = Some((seed, slots));
                let boss = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .bosses
                    .get_mut(&-28)
                    .unwrap();
                let mut prototype = boss.phase().skills[0];
                prototype.weight = 0;
                let phase = &mut boss.definition.phases[0];
                phase.lifetime_ms = None;
                phase.middle_chat.clear();
                phase.skills = (0..slots)
                    .map(|index| WorldBossSkill {
                        skill_id: 100 + index as i16 / 2,
                        cooldown_ms: if mixed_targets {
                            match index {
                                0 => 3_000_000,
                                1 => 2_000,
                                _ => 0,
                            }
                        } else {
                            0
                        },
                        weight: if index == 1 { u32::MAX } else { 0 },
                        ..prototype
                    })
                    .collect();
            }
            let target = fields[4].parse::<i32>().unwrap();
            let zone = world.zones.get_mut(&key).unwrap();
            for id in zone.recipients() {
                zone.leave(id).unwrap();
            }
            if target != 0 {
                let mut participant = player(1);
                participant.combat.hp = if target == 2 { 0 } else { 100 };
                participant.position.x = if target == 3 { 101 } else { 0 };
                zone.join(participant).unwrap();
            }
            assert_eq!(zone.recipients().is_empty(), target == 0);
            let when = fields[3].parse::<u64>().unwrap();
            let boss = zone.bosses.get_mut(&-28).unwrap();
            let now_ms = EPOCH + when;
            let mut accepted = false;
            if boss.try_skill_selection_attempt(now_ms) && matches!(target, 1 | 3) {
                let index = boss.select_defined_skill(slots, &mut world.random).unwrap();
                if !boss.skill_is_cooling(index, boss.phase().skills[index].cooldown_ms, now_ms)
                    && target == 1
                {
                    boss.record_selected_skill_use(now_ms);
                    boss.last_attack_at_ms = now_ms;
                    boss.attack_count += 1;
                    accepted = true;
                }
            }
            let boss = &world.zones[&key].bosses[&-28];
            let selected = boss.selected_skill_index;
            let relative = |time: Option<u64>| time.map_or(-1, |value| (value - EPOCH) as i64);
            let actual = (
                relative(boss.last_skill_selection_at_ms),
                selected.map_or(-1, |index| index as i64),
                boss.selected_skill_id.map_or(-1, i64::from),
                selected.map_or(-1, |index| boss.phase().skills[index].cooldown_ms as i64),
                accepted,
                relative(
                    selected.and_then(|index| boss.skill_last_used_at_ms.get(&index).copied()),
                ),
                boss.attack_count,
                boss.skill_selection_count,
            );
            let expected = (
                fields[5].parse::<i64>().unwrap(),
                fields[6].parse::<i64>().unwrap(),
                fields[7].parse::<i64>().unwrap(),
                fields[8].parse::<i64>().unwrap(),
                fields[9].parse::<bool>().unwrap(),
                fields[10].parse::<i64>().unwrap(),
                fields[11].parse::<usize>().unwrap(),
                fields[12].parse::<usize>().unwrap(),
            );
            assert_eq!(actual, expected, "{row}");
            checked += 1;
        }
        assert_eq!(checked, 320);
    }

    #[test]
    fn boss_java_reference_uniform_slot_selection_can_repeat_and_ignores_weights() {
        assert_controlled_boss_selection_java_trace(
            include_str!("../testdata/boss_uniform_selection_java.tsv"),
            false,
        );
    }

    #[test]
    fn boss_java_reference_attempt_timer_stamps_before_target_and_cooldown_failures() {
        assert_controlled_boss_selection_java_trace(
            include_str!("../testdata/boss_selection_java.tsv"),
            true,
        );
    }

    #[test]
    fn boss_java_reference_controlled_skill_random_stream_is_shared_between_bosses() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(0, 1, 0);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        let skill = boss.phase().skills[0];
        boss.definition.phases[0].skills = (0..23)
            .map(|index| WorldBossSkill {
                skill_id: 100 + index as i16 / 2,
                ..skill
            })
            .collect();
        let mut second = boss.definition.clone();
        second.id = -29;
        second.canonical_id = Some(-29);
        world
            .execute(WorldCommand::RegisterBoss { definition: second })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -29,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        for boss in world.zones.get_mut(&key).unwrap().bosses.values_mut() {
            assert!(boss.try_skill_selection_attempt(1_000));
            let index = boss.select_defined_skill(23, &mut world.random).unwrap();
            assert!(!boss.skill_is_cooling(index, 0, 1_000));
            boss.record_selected_skill_use(1_000);
            boss.attack_count += 1;
        }
        assert_eq!(
            world.zones[&key]
                .bosses
                .values()
                .filter(|boss| boss.attack_count == 1)
                .count(),
            2
        );
        let mut actual =
            [-28, -29].map(|id| world.zones[&key].bosses[&id].selected_skill_index.unwrap());
        actual.sort_unstable();
        let mut expected = include_str!("../testdata/boss_uniform_selection_java.tsv")
            .lines()
            .skip(1)
            .filter_map(|row| {
                let fields = row.split('\t').collect::<Vec<_>>();
                (fields[0] == "0" && fields[1] == "23" && matches!(fields[3], "0" | "101"))
                    .then(|| fields[6].parse::<usize>().unwrap())
            })
            .collect::<Vec<_>>();
        expected.sort_unstable();
        assert_eq!(actual.as_slice(), expected.as_slice());
        let mut after_two_draws = JavaRandom::new(0);
        after_two_draws.index(23);
        after_two_draws.index(23);
        assert_eq!(world.random, after_two_draws);
    }

    #[test]
    fn boss_skill_selection_cadence_is_strictly_after_one_hundred_ms() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 100);
        let initial_boundary = world.advance_time(Duration::from_millis(100));
        assert!(
            !initial_boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        assert_eq!(world.zones[&key].bosses[&-28].skill_selection_count, 0);
        let first = world.advance_time(Duration::from_millis(1));
        assert!(
            first
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        let boundary = world.advance_time(Duration::from_millis(100));
        assert!(
            !boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        assert_eq!(world.zones[&key].bosses[&-28].skill_selection_count, 1);
        let after = world.advance_time(Duration::from_millis(1));
        assert!(
            after
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
        );
        let boss = &world.zones[&key].bosses[&-28];
        assert_eq!(boss.last_skill_selection_at_ms, Some(202));
        assert_eq!(boss.skill_last_used_at_ms[&0], 202);
        assert_eq!(boss.skill_selection_count, 2);
    }

    #[test]
    fn boss_monkey_recast_preserves_64_bit_base_and_current_hp() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for base_hp in [1_000, 2_000_000_000] {
                let mut world = world_with_boss_skill(13, point, 100);
                let boss = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .bosses
                    .get_mut(&-28)
                    .unwrap();
                boss.hp = base_hp;
                boss.max_hp = base_hp;
                boss.attack = 100;
                for deadline in [101, 202] {
                    let cast = world.advance_time(Duration::from_millis(deadline - world.now_ms));
                    assert_eq!(
                        cast.iter()
                            .filter(|update| matches!(
                                update.event,
                                WorldEvent::MonkeyTransformed {
                                    player_id: PlayerId(-28),
                                    ..
                                }
                            ))
                            .count(),
                        1
                    );
                    let boss = &world.zones[&key].bosses[&-28];
                    assert_eq!(
                        boss.max_hp,
                        base_hp + base_hp * i64::from(point + 3) * 10 / 100
                    );
                    assert_eq!(boss.attack, 100 + i64::from(point + 3));
                    assert_eq!(boss.hp, boss.max_hp);
                    assert_eq!(
                        boss.monkey_until_ms,
                        Some(deadline + (point as u64 + 5) * 10_000)
                    );
                }
                world.set_combat_enabled(false);
                let expired =
                    world.advance_time(Duration::from_millis((point as u64 + 5) * 10_000 + 1));
                assert_eq!(
                    expired
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MonkeyReverted {
                                player_id: PlayerId(-28),
                                ..
                            }
                        ))
                        .count(),
                    1
                );
                let boss = &world.zones[&key].bosses[&-28];
                assert_eq!((boss.hp, boss.max_hp, boss.attack), (base_hp, base_hp, 100));
            }
        }
    }

    #[test]
    fn boss_monkey_ordinary_attack_is_critical_and_reversion_keeps_two_skill_ids() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 100);
        world.random = JavaRandom::new(java_seed_for_joint_slot_prefix("0,1"));
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        let mut ordinary = boss.phase().skills[0];
        ordinary.skill_id = 4;
        ordinary.template_id = SkillTemplateId(0);
        boss.definition.phases[0].skills.push(ordinary);
        world.advance_time(Duration::from_millis(101));
        let hit = world.advance_time(Duration::from_millis(101));
        let expected =
            calculate_java_damage(10, 100, true, deterministic_variance(202, -28, 1)).unwrap();
        assert!(hit.iter().any(|update| matches!(update.event,
            WorldEvent::BossPlayerDamaged { boss_id: -28, skill_id: 4, damage, critical: true, .. }
                if damage == expected
        )));
        world.set_combat_enabled(false);
        let expired = world.advance_time(Duration::from_millis(59_900));
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyReverted {
                player_id: PlayerId(-28),
                selected_skill_id: Some(4),
                monkey_skill_id: Some(223),
                ..
            }
        )));
    }

    #[test]
    fn boss_monkey_presence_and_replay_use_current_clock_and_boss_outfit_priority() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for type_item in 0..=2 {
            let mut world = world_with_boss_skill(13, 7, 100);
            world.advance_time(Duration::from_millis(101));
            world.set_combat_enabled(false);
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&-28)
                .unwrap();
            boss.chocolate_until_ms = Some(200_000);
            boss.mafuba_seal = Some(MafubaSeal {
                until_ms: 1_000,
                next_tick_ms: 1_000,
                damage: 0,
                caster_id: PlayerId(1),
                skill_id: 166,
                type_item,
            });
            let sealed = match type_item {
                0 => [1221, 1222, 1223],
                1 => [-1, -1, -1],
                _ => [1218, 1219, 1220],
            };
            for (now_ms, expected) in [
                (101, sealed),
                (1_000, [198, 193, 194]),
                (120_102, [10, 11, 12]),
            ] {
                world.now_ms = now_ms;
                let listed = world
                    .execute(WorldCommand::ListBosses {
                        player_id: PlayerId(2),
                    })
                    .unwrap();
                assert!(listed.updates.iter().any(|update| matches!(update.event,
                    WorldEvent::BossJoined { boss_id: -28, head, body, leg, .. } if [head, body, leg] == expected
                )), "now={now_ms} type={type_item}");
                let replay = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(2),
                    })
                    .unwrap();
                assert!(!replay.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyTransformed { .. } | WorldEvent::MonkeyCastStarted { .. }
                )));
                assert!(replay.updates.iter().any(|update| match update.event {
                    WorldEvent::MonkeyAppearanceObserved {
                        player_id: PlayerId(-28),
                        head,
                        body,
                        leg,
                        ..
                    } => now_ms <= 120_101 && [head, body, leg] == expected,
                    WorldEvent::CharacterAppearanceChanged {
                        player_id: PlayerId(-28),
                        head,
                        body,
                        leg,
                        ..
                    } => now_ms > 120_101 && [head, body, leg] == expected,
                    _ => false,
                }));
            }
            assert_eq!(world.zones[&key].bosses[&-28].max_hp, 20);
        }
    }

    #[test]
    fn boss_monkey_death_reverts_once_before_respawn_for_player_pet_and_egg() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for killer in ["player", "pet", "egg"] {
            let mut world = world_with_boss_skill(13, 1, 100);
            world.advance_time(Duration::from_millis(101));
            let zone = world.zones.get_mut(&key).unwrap();
            let boss = zone.bosses.get_mut(&-28).unwrap();
            boss.hp = 1;
            boss.sleep_until_ms = Some(10_000);
            boss.definition.phases[0].respawn_delay_ms = 5_000;
            zone.players
                .get_mut(&PlayerId(1))
                .unwrap()
                .targeting
                .temporary_enemies
                .insert(PlayerId(-28));
            let killed = if killer == "player" {
                let melee = pet(1, PetStatus::Attack, Position::default()).skills[0]
                    .as_ref()
                    .unwrap()
                    .clone();
                let attacker = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                attacker.learn_skill(melee);
                attacker.selected_skill = Some(SkillTemplateId(0));
                world
                    .execute(WorldCommand::AttackPlayer {
                        attacker_id: PlayerId(1),
                        target_id: PlayerId(-28),
                    })
                    .unwrap()
                    .updates
            } else {
                let mut disciple = pet(1, PetStatus::Attack, Position::default());
                if killer == "egg" {
                    world
                        .zones
                        .get_mut(&key)
                        .unwrap()
                        .bosses
                        .get_mut(&-28)
                        .unwrap()
                        .hp = 2;
                    disciple.combat.attack = 1;
                    disciple.activation_sets.immortal_egg_minion = true;
                    disciple.egg_minion = Some(WorldEggMinion {
                        template_id: 8,
                        hp: 50,
                        max_hp: 50,
                        damage: 50,
                        expires_at_ms: Some(120_000),
                    });
                }
                world
                    .execute(WorldCommand::RegisterPet { pet: disciple })
                    .unwrap();
                world.advance_time(Duration::from_millis(500))
            };
            assert!(
                killed.iter().any(|update| match killer {
                    "player" => matches!(
                        update.event,
                        WorldEvent::BossDamaged {
                            boss_id: -28,
                            died: true,
                            ..
                        }
                    ),
                    "pet" => matches!(
                        update.event,
                        WorldEvent::PetBossDamaged {
                            boss_id: -28,
                            died: true,
                            ..
                        }
                    ),
                    _ => matches!(
                        update.event,
                        WorldEvent::EggMinionKilledBoss { boss_id: -28, .. }
                    ),
                }),
                "killer={killer}"
            );
            assert_eq!(
                killed
                    .iter()
                    .filter(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyReverted {
                            player_id: PlayerId(-28),
                            ..
                        }
                    ))
                    .count(),
                1,
                "killer={killer}"
            );
            let boss = &world.zones[&key].bosses[&-28];
            assert_eq!((boss.hp, boss.max_hp, boss.attack), (0, 10, 10));
            assert_eq!(boss.monkey_until_ms, None);
            world.set_combat_enabled(false);
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
            );
            let respawned = world.advance_time(Duration::from_millis(5_000));
            assert!(respawned.iter().any(|update| matches!(
                update.event,
                WorldEvent::BossJoined {
                    boss_id: -28,
                    head: 10,
                    body: 11,
                    leg: 12,
                    hp: 10,
                    max_hp: 10,
                    ..
                }
            )));
            let boss = &world.zones[&key].bosses[&-28];
            assert_eq!(boss.monkey_base_max_hp, None);
            assert_eq!(boss.monkey_base_attack, None);
            assert_eq!(boss.selected_skill_id, None);
            assert!(boss.skill_last_used_at_ms.is_empty());
            assert_eq!(boss.last_skill_selection_at_ms, None);
            assert_eq!(boss.selected_skill_index, None);
            assert_eq!(boss.skill_selection_count, 0);
        }
    }

    #[test]
    fn boss_monkey_lifetime_reverts_before_immediate_respawn() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(13, 1, 100);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .definition
            .phases[0]
            .lifetime_ms = Some(200);
        world.advance_time(Duration::from_millis(101));
        world.set_combat_enabled(false);
        let expired = world.advance_time(Duration::from_millis(100));
        let reverted = expired
            .iter()
            .position(|update| {
                matches!(
                    update.event,
                    WorldEvent::MonkeyReverted {
                        player_id: PlayerId(-28),
                        ..
                    }
                )
            })
            .expect("revert before reset");
        let rejoined = expired
            .iter()
            .position(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -28, .. }))
            .expect("boss rejoins");
        assert!(reverted < rejoined);
        let boss = &world.zones[&key].bosses[&-28];
        assert_eq!((boss.hp, boss.max_hp, boss.attack), (10, 10, 10));
        assert_eq!(boss.monkey_until_ms, None);
    }

    #[test]
    fn boss_hold_blocks_other_skills_until_release_then_keeps_cached_target() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(23, 3, 100);
        world.advance_time(Duration::from_millis(101));
        {
            let zone = world.zones.get_mut(&zone_key).unwrap();
            zone.bosses.get_mut(&-28).unwrap().position = Position { x: 200, y: 0 };
            zone.players.get_mut(&PlayerId(2)).unwrap().position = Position { x: 200, y: 0 };
        }
        let blocked = world.advance_time(Duration::from_millis(100));
        assert!(!blocked.iter().any(|update| matches!(
            update.event,
            WorldEvent::SkillActivated {
                player_id: PlayerId(-28),
                ..
            } | WorldEvent::BossPlayerDamaged { .. }
        )));
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].held_by,
            Some(PlayerId(-28))
        );
        let released = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .release_holds_by(PlayerId(-28));
        assert!(released.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(1),
                effect_id: 32,
                ..
            }
        )));
        let recast = world.advance_time(Duration::from_millis(100));
        assert!(recast.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(1),
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(1)].held_by,
            Some(PlayerId(-28))
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(2)].held_by, None);

        let boss = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        boss.definition.phases[0].skills[0].template_id = SkillTemplateId(0);
        assert!(
            !world
                .advance_time(Duration::from_millis(100))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        let released = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .release_holds_by(PlayerId(-28));
        assert!(released.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(1),
                effect_id: 32,
                ..
            }
        )));
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .position = Position { x: 200, y: 0 };
        let attack = world.advance_time(Duration::from_millis(100));
        assert!(
            attack
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
    }

    #[test]
    fn boss_hold_respects_charge_preparations_without_fake_damage() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for preparation in 0..3 {
            let mut world = world_with_boss_skill(23, 3, 100);
            let target = world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .players
                .get_mut(&PlayerId(1))
                .unwrap();
            match preparation {
                0 => target.prepare_qckk_at_ms = Some(0),
                1 => target.prepare_laser_at_ms = Some(0),
                _ => target.prepare_bomb_at_ms = Some(0),
            }
            let cast = world.advance_time(Duration::from_millis(101));
            assert!(cast.iter().any(|update| matches!(
                update.event,
                WorldEvent::SkillActivated {
                    player_id: PlayerId(-28),
                    ..
                }
            )));
            assert!(!cast.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectApplied { effect_id: 32, .. }
                    | WorldEvent::BossPlayerDamaged { .. }
            )));
            assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
            assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
            assert_eq!(world.zones[&zone_key].bosses[&-28].attack_count, 1);
            assert_eq!(world.zones[&zone_key].bosses[&-28].last_attack_at_ms, 101);
            assert_eq!(
                world.zones[&zone_key].bosses[&-28].holding_until_ms,
                Some(15_101)
            );
            assert!(
                !world
                    .advance_time(Duration::from_millis(100))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::SkillActivated {
                            player_id: PlayerId(-28),
                            ..
                        }
                    ))
            );
            world.set_combat_enabled(false);
            let boundary = world.advance_time(Duration::from_millis(14_900));
            assert!(!boundary.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved {
                    player_id: PlayerId(-28),
                    effect_id: 32,
                    ..
                }
            )));
            assert_eq!(
                world.zones[&zone_key].bosses[&-28].holding_until_ms,
                Some(15_101)
            );
            let expired = world.advance_time(Duration::from_millis(1));
            assert!(expired.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved {
                    player_id: PlayerId(-28),
                    effect_id: 32,
                    ..
                }
            )));
            assert_eq!(world.zones[&zone_key].bosses[&-28].holding_until_ms, None);
        }
    }

    #[test]
    fn boss_hold_releases_when_caster_is_controlled_dead_or_removed() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for interruption in 0..6 {
            let mut world = world_with_boss_skill(23, 3, 100);
            world.advance_time(Duration::from_millis(101));
            world.set_combat_enabled(false);
            let boss = world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .bosses
                .get_mut(&-28)
                .unwrap();
            match interruption {
                0 => boss.blinded_until_ms = Some(1_000),
                1 => boss.sleep_until_ms = Some(1_000),
                2 => boss.held_until_ms = Some(1_000),
                3 => {
                    boss.mafuba_seal = Some(MafubaSeal {
                        until_ms: 1_000,
                        next_tick_ms: 1_000,
                        damage: 0,
                        type_item: 0,
                        caster_id: PlayerId(2),
                        skill_id: 26,
                    })
                }
                4 => boss.teleport_blinded_until_ms = Some(1_000),
                _ => boss.alive = false,
            }
            let released = world.advance_time(Duration::from_millis(1));
            assert!(
                released.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(1),
                        effect_id: 32,
                        ..
                    }
                )),
                "interruption={interruption}"
            );
            assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
        }
        let mut world = world_with_boss_skill(23, 3, 100);
        world.advance_time(Duration::from_millis(101));
        let removed = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .leave_boss(-28)
            .unwrap();
        assert!(removed.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(1),
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
    }

    #[test]
    fn killing_a_holding_boss_releases_the_target_in_the_same_response() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(23, 3, 100);
        world.advance_time(Duration::from_millis(101));
        let attacker = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap();
        attacker.combat.attack = 100;
        attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(0),
                skill_id: 0,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 100,
            },
            None,
        ));
        attacker.selected_skill = Some(SkillTemplateId(0));
        let killed = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(2),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(
            killed
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossDamaged { died: true, .. }))
        );
        assert!(killed.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(1),
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].held_by, None);
    }

    fn player_teleport_world(point: u8) -> World {
        let position = Position { x: 400, y: 30 };
        let mut caster = player(1);
        caster.combat.hp = 1_000;
        caster.combat.max_hp = 1_000;
        caster.combat.mp = 1_000;
        caster.combat.max_mp = 1_000;
        caster.targeting.pk_type = PK_ALL;
        for template_id in [0, 11, 19, 20, 22] {
            caster.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(template_id),
                    skill_id: template_id,
                    point,
                    skill_type: if template_id == 19 { 3 } else { 1 },
                    damage_percent: if template_id == 20 { 500 } else { 100 },
                    mana_use: if template_id == 20 { 10 } else { 1 },
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 100,
                },
                None,
            ));
        }
        caster.selected_skill = Some(SkillTemplateId(20));
        let mut enemy = player(2);
        enemy.position = position;
        enemy.combat.hp = 1_000;
        enemy.combat.max_hp = 1_000;
        enemy.targeting.pk_type = PK_ALL;
        enemy.activation_sets.solar_flare_immune = true;
        let mut observer = player(3);
        observer.position = Position { x: 1_000, y: 0 };
        let mut target_mob = mob(0, 1_000);
        target_mob.position = position;
        target_mob.damage_percent = 0;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![target_mob],
            ))
            .unwrap();
        for participant in [caster, enemy, observer] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        let mut target_pet = pet(2, PetStatus::Follow, position);
        target_pet.combat.hp = 1_000;
        target_pet.combat.max_hp = 1_000;
        target_pet.targeting.pk_type = PK_ALL;
        target_pet.activation_sets.solar_flare_immune = true;
        world
            .execute(WorldCommand::RegisterPet { pet: target_pet })
            .unwrap();
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 1_000;
        definition.phases[0].skill_id = -1;
        definition.phases[0].respawn_delay_ms = 60_000;
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(position),
            })
            .unwrap();
        world
    }

    fn attack_player_teleport_target(
        world: &mut World,
        target: &ControlTarget,
    ) -> Result<WorldResponse, WorldError> {
        let command = match *target {
            ControlTarget::Mob(mob_index) => WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index,
            },
            ControlTarget::Player(target_id) => WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id,
            },
            ControlTarget::Boss(boss_id) => WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(i64::from(boss_id)),
            },
            ControlTarget::Pet(master_id) => WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-master_id.0),
            },
        };
        world.execute(command)
    }

    fn teleport_damage(response: &WorldResponse) -> (i64, bool) {
        response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::MobDamaged {
                    damage, critical, ..
                }
                | WorldEvent::PlayerDamaged {
                    damage, critical, ..
                }
                | WorldEvent::BossDamaged {
                    damage, critical, ..
                }
                | WorldEvent::PlayerPetDamaged {
                    damage, critical, ..
                } => Some((damage, critical)),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn player_teleport_damage_and_next_critical_cover_all_target_types() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for target in [
            ControlTarget::Mob(0),
            ControlTarget::Player(PlayerId(2)),
            ControlTarget::Boss(-28),
            ControlTarget::Pet(PlayerId(2)),
        ] {
            let mut world = player_teleport_world(1);
            world.zones.get_mut(&zone_key).unwrap().mob_ai.clear();
            let cast = attack_player_teleport_target(&mut world, &target).unwrap();
            assert_eq!(teleport_damage(&cast), (21, true));
            let caster = &world.zones[&zone_key].players[&PlayerId(1)];
            assert_eq!(caster.position, Position { x: 400, y: 30 });
            assert_eq!(caster.combat.mp, 990);
            assert!(caster.critical_after_teleport);
            let moved = cast
                .updates
                .iter()
                .position(|update| {
                    matches!(
                        update.event,
                        WorldEvent::PlayerTeleported {
                            player_id: PlayerId(1),
                            ..
                        }
                    )
                })
                .unwrap();
            let hit = cast
                .updates
                .iter()
                .position(|update| {
                    matches!(
                        update.event,
                        WorldEvent::MobDamaged { .. }
                            | WorldEvent::PlayerDamaged { .. }
                            | WorldEvent::BossDamaged { .. }
                            | WorldEvent::PlayerPetDamaged { .. }
                    )
                })
                .unwrap();
            let blind = cast
                .updates
                .iter()
                .position(|update| {
                    matches!(
                        update.event,
                        WorldEvent::EffectApplied { effect_id: 40, .. }
                            | WorldEvent::MobEffectApplied { effect_id: 40, .. }
                    )
                })
                .unwrap();
            assert!(moved < hit && hit < blind);
            if let ControlTarget::Player(target_id) = target {
                assert!(
                    cast.updates
                        .iter()
                        .any(|update| update.recipients == [target_id]
                            && matches!(
                                update.event, WorldEvent::PlayerItemTimerChanged {
                                    player_id, icon_id: 3779, duration_ms: 1_000, ..
                                } if player_id == target_id
                            ))
                );
            }
            world
                .execute(WorldCommand::SelectSkill {
                    player_id: PlayerId(1),
                    template_id: SkillTemplateId(0),
                })
                .unwrap();
            world.advance_time(Duration::from_millis(100));
            let follow_up = attack_player_teleport_target(&mut world, &target).unwrap();
            let (damage, critical) = teleport_damage(&follow_up);
            assert!((19..=21).contains(&damage) && critical);
            assert!(!world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
            world.advance_time(Duration::from_millis(100));
            let ordinary = attack_player_teleport_target(&mut world, &target).unwrap();
            assert_eq!(teleport_damage(&ordinary), (10, false));
        }
    }

    #[test]
    fn player_teleport_stun_restores_late_observers_and_expires_for_all_targets() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for target in [
            ControlTarget::Mob(0),
            ControlTarget::Player(PlayerId(2)),
            ControlTarget::Boss(-28),
            ControlTarget::Pet(PlayerId(2)),
        ] {
            let mut world = player_teleport_world(7);
            attack_player_teleport_target(&mut world, &target).unwrap();
            let target_id = match target {
                ControlTarget::Mob(index) => {
                    assert!(world.zones[&zone_key].mob_is_blinded(index, 0));
                    None
                }
                ControlTarget::Player(target_id) => {
                    assert_eq!(
                        world.execute(WorldCommand::ValidateSkillChannel {
                            player_id: target_id
                        }),
                        Err(WorldError::PlayerStunned)
                    );
                    Some(target_id)
                }
                ControlTarget::Boss(boss_id) => {
                    let zone = world.zones.get_mut(&zone_key).unwrap();
                    zone.bosses.get_mut(&boss_id).unwrap().definition.phases[0].skill_id = 4;
                    assert!(
                        !zone
                            .update_bosses(100, &mut Vec::new(), true, &mut world.random)
                            .iter()
                            .any(|update| matches!(
                                update.event,
                                WorldEvent::BossPlayerDamaged { .. }
                            ))
                    );
                    Some(PlayerId(i64::from(boss_id)))
                }
                ControlTarget::Pet(master_id) => {
                    assert_eq!(
                        world
                            .zones
                            .get_mut(&zone_key)
                            .unwrap()
                            .pet_attack_mob(master_id, 0, 0),
                        Err(WorldError::PlayerStunned)
                    );
                    Some(PlayerId(-master_id.0))
                }
            };
            world.set_combat_enabled(false);
            assert!(
                !world
                    .advance_time(Duration::from_millis(3_999))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 40, .. }
                            | WorldEvent::MobEffectRemoved { effect_id: 40, .. }
                    ))
            );
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            assert!(visible.updates.iter().any(|update| match update.event {
                WorldEvent::EffectApplied {
                    player_id,
                    effect_id: 40,
                    duration_ms: 1,
                    ..
                } => Some(player_id) == target_id,
                WorldEvent::MobEffectApplied {
                    caster_id: PlayerId(1),
                    mob_index: 0,
                    effect_id: 40,
                    ..
                } => target_id.is_none(),
                _ => false,
            }));
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| match update.event {
                        WorldEvent::EffectRemoved {
                            player_id,
                            effect_id: 40,
                            ..
                        } => Some(player_id) == target_id,
                        WorldEvent::MobEffectRemoved {
                            mob_index: 0,
                            effect_id: 40,
                            ..
                        } => target_id.is_none(),
                        _ => false,
                    })
            );
            let expired = world.advance_time(Duration::from_millis(1));
            assert!(expired.iter().any(|update| match update.event {
                WorldEvent::EffectRemoved {
                    player_id,
                    effect_id: 40,
                    ..
                } => Some(player_id) == target_id,
                WorldEvent::MobEffectRemoved {
                    mob_index: 0,
                    effect_id: 40,
                    ..
                } => target_id.is_none(),
                _ => false,
            }));
        }
    }

    #[test]
    fn mob_control_effects_restore_late_observers_and_clear_expired_casters() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in [1, 7] {
            for (template_id, effect_id, duration_ms) in [
                (20, 40, (u64::from(point) + 1) * 500),
                (22, 41, (u64::from(point) + 4) * 1_000),
                (23, 32, u64::from(point) * 5_000),
            ] {
                let mut world = player_teleport_world(point);
                let caster = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                caster.position = Position { x: 400, y: 30 };
                caster.learn_skill(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(template_id),
                        skill_id: template_id,
                        point,
                        skill_type: 1,
                        damage_percent: 100,
                        mana_use: 1,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 100,
                    },
                    None,
                ));
                caster.selected_skill = Some(SkillTemplateId(template_id));
                world
                    .execute(WorldCommand::AttackMob {
                        player_id: PlayerId(1),
                        mob_index: 0,
                    })
                    .unwrap();
                world.set_combat_enabled(false);
                let expiry_ms = duration_ms + 1;
                world.advance_time(Duration::from_millis(expiry_ms - 1));
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(visible.updates.iter().any(|update| update.recipients == [PlayerId(3)] && matches!(
                    update.event, WorldEvent::MobEffectApplied {
                        caster_id: PlayerId(1), mob_index: 0, effect_id: actual_effect, ..
                    } if actual_effect == effect_id
                )));
                let expired = world.advance_time(Duration::from_millis(1));
                assert!(expired.iter().any(|update| matches!(update.event,
                    WorldEvent::MobEffectRemoved { mob_index: 0, effect_id: actual_effect, .. }
                        if actual_effect == effect_id
                )));
                let state = &world.zones[&key].mob_ai[&0];
                assert_eq!(state.blind_caster_id, None);
                assert_eq!(state.teleport_blind_caster_id, None);
                assert_eq!(state.teleport_blinded_until_ms, None);
                assert_eq!(state.sleep_caster_id, None);
                assert_eq!(state.held_by, None);
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(!visible.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MobEffectApplied { mob_index: 0, .. }
                )));
                world.set_combat_enabled(true);
                world
                    .execute(WorldCommand::AttackMob {
                        player_id: PlayerId(1),
                        mob_index: 0,
                    })
                    .unwrap();
                world.set_combat_enabled(false);
                let now_ms = world.now_ms;
                let zone = world.zones.get_mut(&key).unwrap();
                let hp = zone.mobs[0].hp;
                zone.damage_mob_with_options(0, hp / 2, now_ms, PlayerId(1), true)
                    .unwrap();
                zone.damage_mob_with_options(0, hp, now_ms, PlayerId(1), true)
                    .unwrap();
                assert_eq!(zone.mobs[0].hp, 0);
                assert!(!zone.mobs[0].alive);
                if matches!(template_id, 20 | 22) {
                    let expected_effect = WorldUpdate {
                        recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                        event: WorldEvent::MobEffectRemoved {
                            zone: key,
                            mob_index: 0,
                            effect_id,
                        },
                    };
                    let teleport_removal = WorldUpdate {
                        recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                        event: WorldEvent::MobEffectRemoved {
                            zone: key,
                            mob_index: 0,
                            effect_id: 40,
                        },
                    };
                    let expected_updates = if template_id == 22 {
                        vec![expected_effect, teleport_removal]
                    } else {
                        vec![teleport_removal]
                    };
                    assert_eq!(zone.update_skill_effects(now_ms), expected_updates);
                }
                if template_id == 23 {
                    let holding = zone.players[&PlayerId(1)].holding;
                    assert!(holding.active);
                    assert_eq!(holding.target, Some(WorldSkillTarget::Mob(0)));
                    assert_eq!(holding.started_at_ms, now_ms);
                    assert_eq!(holding.duration_ms, duration_ms);
                    assert_eq!(
                        zone.update_skill_effects(now_ms),
                        vec![
                            inactive_dead_mob_update(
                                key,
                                vec![PlayerId(1), PlayerId(2), PlayerId(3)]
                            ),
                            WorldUpdate {
                                recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                                event: WorldEvent::MobEffectRemoved {
                                    zone: key,
                                    mob_index: 0,
                                    effect_id: 32
                                }
                            },
                        ]
                    );
                    assert_eq!(zone.players[&PlayerId(1)].holding, holding);
                    assert_eq!(zone.update_holding_effects(now_ms), Vec::new());
                    assert_eq!(zone.players[&PlayerId(1)].holding, holding);
                }
                assert_eq!(zone.mob_ai[&0].blind_caster_id, None);
                assert_eq!(zone.mob_ai[&0].teleport_blind_caster_id, None);
                assert_eq!(zone.mob_ai[&0].teleport_blinded_until_ms, None);
                assert_eq!(zone.mob_ai[&0].sleep_caster_id, None);
                assert_eq!(zone.mob_ai[&0].held_by, None);
                let respawn_at_ms = zone.mobs[0].respawn_at_ms.unwrap();
                if template_id == 23 {
                    let holding = world.zones[&key].players[&PlayerId(1)].holding;
                    assert!(holding.active);
                    assert_eq!(holding.target, Some(WorldSkillTarget::Mob(0)));
                    let deadline_ms = holding.deadline_ms();
                    let first_boundary_ms = deadline_ms.min(respawn_at_ms.saturating_add(1));
                    assert!(world.now_ms <= first_boundary_ms);
                    world.advance_time(Duration::from_millis(first_boundary_ms - world.now_ms));
                    assert_eq!(world.zones[&key].players[&PlayerId(1)].holding, holding);
                    assert!(world.now_ms <= deadline_ms);
                    world.advance_time(Duration::from_millis(deadline_ms - world.now_ms));
                    let zone = world.zones.get_mut(&key).unwrap();
                    assert_eq!(zone.players[&PlayerId(1)].holding, holding);
                    assert_eq!(zone.update_holding_effects(deadline_ms), Vec::new());
                    assert_eq!(zone.players[&PlayerId(1)].holding, holding);
                    assert_eq!(
                        zone.update_holding_effects(deadline_ms + 1),
                        vec![
                            WorldUpdate {
                                recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                                event: WorldEvent::MobEffectRemoved {
                                    zone: key,
                                    mob_index: 0,
                                    effect_id: 32
                                }
                            },
                            WorldUpdate {
                                recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                                event: WorldEvent::EffectRemoved {
                                    zone: key,
                                    player_id: PlayerId(1),
                                    effect_id: 32
                                }
                            },
                        ]
                    );
                    let released = zone.players[&PlayerId(1)].holding;
                    assert!(!released.active);
                    assert_eq!(released.target, None);
                    assert_eq!(released.started_at_ms, holding.started_at_ms);
                    assert_eq!(released.duration_ms, holding.duration_ms);
                    world.advance_time(Duration::from_millis(1));
                } else {
                    assert_eq!(
                        world.advance_time(Duration::from_millis(
                            respawn_at_ms.saturating_sub(now_ms)
                        )),
                        vec![
                            inactive_dead_mob_update(
                                key,
                                vec![PlayerId(1), PlayerId(2), PlayerId(3)]
                            ),
                            WorldUpdate {
                                recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                                event: WorldEvent::BossChat {
                                    boss_id: -28,
                                    zone: key,
                                    text: "Fight".to_owned()
                                }
                            },
                        ]
                    );
                    assert!(!world.zones[&key].mobs[0].alive);
                    assert_eq!(
                        world.advance_time(Duration::from_millis(1)),
                        vec![WorldUpdate {
                            recipients: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
                            event: WorldEvent::MobRespawned {
                                zone: key,
                                mob_index: 0,
                                template_id: MobTemplateId(0),
                                elite_level: 0,
                                hp: 1_000
                            },
                        }]
                    );
                }
                assert!(world.zones[&key].mobs[0].alive);
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(!visible.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MobEffectApplied { mob_index: 0, .. }
                )));
            }
        }
    }

    #[test]
    fn mob_solar_flare_first_cast_stuns_and_replays_player_and_pet_casters() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for use_pet in [false, true] {
            let mut world = player_teleport_world(1);
            let position = Position { x: 400, y: 30 };
            let skill = ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(6),
                    skill_id: 37,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 5_000,
                },
                None,
            );
            world.zones.get_mut(&key).unwrap().mob_ai.remove(&0);
            assert!(!world.zones[&key].mob_ai.contains_key(&0));
            let caster_id = if use_pet {
                let mut disciple = pet(1, PetStatus::Attack, position);
                disciple.skills[2] = Some(skill);
                world
                    .execute(WorldCommand::RegisterPet { pet: disciple })
                    .unwrap();
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .try_pet_solar_flare(PlayerId(1), 0)
                    .unwrap();
                PlayerId(-1)
            } else {
                let caster = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                caster.position = position;
                caster.learn_skill(skill);
                world
                    .execute(WorldCommand::ExecuteSkillNotFocus {
                        player_id: PlayerId(1),
                        template_id: SkillTemplateId(6),
                        status: 0,
                        target_id: None,
                        aim: None,
                        combat_state: PlayerCombatStateUpdate {
                            effects: PlayerCombatEffects::default(),
                            stamina: 1_000,
                            technique: TechniqueBonuses::default(),
                            core: TechniqueCore::None,
                            activation_sets: ActivationSetBonuses::default(),
                        },
                    })
                    .unwrap();
                PlayerId(1)
            };
            assert!(world.zones[&key].mob_is_blinded(0, 2_999));
            assert_eq!(
                world.zones[&key].mob_ai[&0].blind_caster_id,
                Some(caster_id)
            );
            world.set_combat_enabled(false);
            world.advance_time(Duration::from_millis(2_999));
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            assert!(
                visible
                    .updates
                    .iter()
                    .any(|update| update.recipients == [PlayerId(3)]
                        && matches!(
                            update.event, WorldEvent::MobEffectApplied {
                                caster_id: actual_caster, mob_index: 0, effect_id: 40, ..
                            } if actual_caster == caster_id
                        ))
            );
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::MobEffectRemoved {
                            mob_index: 0,
                            effect_id: 40,
                            ..
                        }
                    ))
            );
            assert!(world.zones[&key].mob_is_blinded(0, 3_000));
            let expired = world.advance_time(Duration::from_millis(1));
            assert!(expired.iter().any(|update| matches!(
                update.event,
                WorldEvent::MobEffectRemoved {
                    mob_index: 0,
                    effect_id: 40,
                    ..
                }
            )));
            assert!(!world.zones[&key].mob_is_blinded(0, 3_001));
            assert_eq!(world.zones[&key].mob_ai[&0].blind_caster_id, None);
        }
    }

    #[test]
    fn overlapping_solar_flare_and_teleport_keep_independent_java_deadlines() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for teleport_first in [false, true] {
            for target in [
                ControlTarget::Mob(0),
                ControlTarget::Player(PlayerId(2)),
                ControlTarget::Boss(-28),
                ControlTarget::Pet(PlayerId(2)),
            ] {
                let mut world = blind_overlap_world(if teleport_first { 7 } else { 1 });
                if teleport_first {
                    attack_player_teleport_target(&mut world, &target).unwrap();
                    cast_overlap_solar_flare(&mut world);
                } else {
                    cast_overlap_solar_flare(&mut world);
                    world
                        .execute(WorldCommand::SelectSkill {
                            player_id: PlayerId(1),
                            template_id: SkillTemplateId(20),
                        })
                        .unwrap();
                    attack_player_teleport_target(&mut world, &target).unwrap();
                }
                world.set_combat_enabled(false);
                let (first_expiry, last_expiry) = if teleport_first {
                    (3_000, 4_000)
                } else {
                    (1_000, 3_000)
                };
                let boundary = world.advance_time(Duration::from_millis(first_expiry));
                assert!(
                    !boundary
                        .iter()
                        .any(|update| blind_overlap_removed(update, &target))
                );
                assert_blind_overlap_target_controlled(&mut world, &target, first_expiry, true);
                let first = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    first
                        .iter()
                        .filter(|update| blind_overlap_removed(update, &target))
                        .count(),
                    1
                );
                assert_blind_overlap_target_controlled(&mut world, &target, first_expiry + 1, true);
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(visible.updates.iter().any(|update| blind_overlap_visible(
                    update,
                    &target,
                    last_expiry - first_expiry - 1
                )));
                world.advance_time(Duration::from_millis(last_expiry - first_expiry - 1));
                assert_blind_overlap_target_controlled(&mut world, &target, last_expiry, true);
                let last = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    last.iter()
                        .filter(|update| blind_overlap_removed(update, &target))
                        .count(),
                    1
                );
                assert_blind_overlap_target_controlled(&mut world, &target, last_expiry + 1, false);
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(
                    !visible
                        .updates
                        .iter()
                        .any(|update| blind_overlap_visible(update, &target, 0))
                );
                assert!(!world.zones[&key].mob_is_blinded(0, last_expiry + 1));
            }
        }
    }

    #[test]
    fn recasting_blind_skills_resets_only_the_same_java_effect_source() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for recast_solar in [false, true] {
            for target in [
                ControlTarget::Mob(0),
                ControlTarget::Player(PlayerId(2)),
                ControlTarget::Boss(-28),
                ControlTarget::Pet(PlayerId(2)),
            ] {
                let mut world = blind_overlap_world(7);
                if recast_solar {
                    world
                        .zones
                        .get_mut(&key)
                        .unwrap()
                        .players
                        .get_mut(&PlayerId(1))
                        .unwrap()
                        .skills
                        .get_mut(&SkillTemplateId(6))
                        .unwrap()
                        .spec
                        .point = 7;
                }
                cast_overlap_solar_flare(&mut world);
                world
                    .execute(WorldCommand::SelectSkill {
                        player_id: PlayerId(1),
                        template_id: SkillTemplateId(20),
                    })
                    .unwrap();
                attack_player_teleport_target(&mut world, &target).unwrap();
                world.set_combat_enabled(false);
                world.advance_time(Duration::from_millis(500));
                let template_id = SkillTemplateId(if recast_solar { 6 } else { 20 });
                let mut skill =
                    world.zones[&key].players[&PlayerId(1)].skills[&template_id].clone();
                skill.spec.point = 1;
                world
                    .execute(WorldCommand::LearnSkill {
                        player_id: PlayerId(1),
                        skill,
                    })
                    .unwrap();
                world
                    .execute(WorldCommand::SelectSkill {
                        player_id: PlayerId(1),
                        template_id,
                    })
                    .unwrap();
                world.set_combat_enabled(true);
                if recast_solar {
                    cast_overlap_solar_flare(&mut world);
                } else {
                    attack_player_teleport_target(&mut world, &target).unwrap();
                }
                world.set_combat_enabled(false);
                let (first_expiry, last_expiry) = if recast_solar {
                    (3_500, 4_000)
                } else {
                    (1_500, 3_000)
                };
                let (solar_deadline, teleport_deadline) = blind_overlap_deadlines(&world, &target);
                assert_eq!(
                    (solar_deadline, teleport_deadline),
                    if recast_solar {
                        (Some(first_expiry), Some(last_expiry))
                    } else {
                        (Some(last_expiry), Some(first_expiry))
                    }
                );
                let boundary = world.advance_time(Duration::from_millis(first_expiry - 500));
                assert!(
                    !boundary
                        .iter()
                        .any(|update| blind_overlap_removed(update, &target))
                );
                assert_blind_overlap_target_controlled(&mut world, &target, first_expiry, true);
                let first = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    first
                        .iter()
                        .filter(|update| blind_overlap_removed(update, &target))
                        .count(),
                    1
                );
                assert_blind_overlap_target_controlled(&mut world, &target, first_expiry + 1, true);
                world.advance_time(Duration::from_millis(last_expiry - first_expiry - 1));
                assert_blind_overlap_target_controlled(&mut world, &target, last_expiry, true);
                let last = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    last.iter()
                        .filter(|update| blind_overlap_removed(update, &target))
                        .count(),
                    1
                );
                assert_eq!(blind_overlap_deadlines(&world, &target), (None, None));
                assert_blind_overlap_target_controlled(&mut world, &target, last_expiry + 1, false);
            }
        }
    }

    #[test]
    fn equal_blind_deadlines_expire_both_java_sources_once() {
        for target in [
            ControlTarget::Mob(0),
            ControlTarget::Player(PlayerId(2)),
            ControlTarget::Boss(-28),
            ControlTarget::Pet(PlayerId(2)),
        ] {
            let mut world = blind_overlap_world(5);
            cast_overlap_solar_flare(&mut world);
            world
                .execute(WorldCommand::SelectSkill {
                    player_id: PlayerId(1),
                    template_id: SkillTemplateId(20),
                })
                .unwrap();
            attack_player_teleport_target(&mut world, &target).unwrap();
            assert_eq!(
                blind_overlap_deadlines(&world, &target),
                (Some(3_000), Some(3_000))
            );
            world.set_combat_enabled(false);
            world.advance_time(Duration::from_millis(2_999));
            assert_blind_overlap_target_controlled(&mut world, &target, 2_999, true);
            let boundary = world.advance_time(Duration::from_millis(1));
            assert!(
                !boundary
                    .iter()
                    .any(|update| blind_overlap_removed(update, &target))
            );
            assert_blind_overlap_target_controlled(&mut world, &target, 3_000, true);
            let expired = world.advance_time(Duration::from_millis(1));
            assert_eq!(
                expired
                    .iter()
                    .filter(|update| blind_overlap_removed(update, &target))
                    .count(),
                2
            );
            assert_eq!(blind_overlap_deadlines(&world, &target), (None, None));
            assert_blind_overlap_target_controlled(&mut world, &target, 3_001, false);
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| blind_overlap_removed(update, &target))
            );
        }
    }

    #[test]
    fn overlapping_blind_replay_keeps_the_victims_own_teleport_timer() {
        let target = ControlTarget::Player(PlayerId(2));
        let mut world = blind_overlap_world(7);
        cast_overlap_solar_flare(&mut world);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(20),
            })
            .unwrap();
        attack_player_teleport_target(&mut world, &target).unwrap();
        world.set_combat_enabled(false);
        for now_ms in [1_000, 3_000, 3_999, 4_000] {
            world.advance_time(Duration::from_millis(now_ms - world.now_ms));
            let own = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(
                own.updates
                    .iter()
                    .any(|update| update.recipients == [PlayerId(2)]
                        && matches!(
                            update.event, WorldEvent::PlayerItemTimerChanged {
                                player_id: PlayerId(2), icon_id: 3779, duration_ms, ..
                            } if duration_ms == 4_000 - now_ms
                        ))
            );
            let observer = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            assert!(observer.updates.iter().any(|update| blind_overlap_visible(
                update,
                &target,
                4_000 - now_ms
            )));
            assert!(!observer.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PlayerItemTimerChanged { icon_id: 3779, .. }
            )));
        }
        world.advance_time(Duration::from_millis(1));
        let own = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(!own.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerItemTimerChanged { icon_id: 3779, .. }
        )));
    }

    #[test]
    fn boss_teleport_stun_survives_shorter_solar_flare_from_another_player() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = blind_overlap_world(7);
        let zone = world.zones.get_mut(&key).unwrap();
        let solar = zone.players[&PlayerId(1)].skills[&SkillTemplateId(6)].clone();
        let second_caster = zone.players.get_mut(&PlayerId(2)).unwrap();
        second_caster.position = Position { x: 500, y: 30 };
        second_caster.learn_skill(solar);
        zone.bosses.get_mut(&-28).unwrap().definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 130,
            template_id: SkillTemplateId(20),
            point: 7,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 100,
            weight: 1,
            damage_percent: 500,
        }];
        cache_boss_target(
            &mut world,
            key,
            -28,
            crate::boss_target::BossTargetKey::Player(PlayerId(1)),
            0,
        );
        let cast = world.advance_time(Duration::from_millis(101));
        assert!(cast.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged {
                target_id: PlayerId(1),
                critical: true,
                ..
            }
        )));
        world.set_combat_enabled(false);
        world.advance_time(Duration::from_millis(100));
        world.set_combat_enabled(true);
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(2),
                template_id: SkillTemplateId(6),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        world.set_combat_enabled(false);
        let target = ControlTarget::Player(PlayerId(1));
        assert_eq!(
            blind_overlap_deadlines(&world, &target),
            (Some(3_201), Some(4_101))
        );
        for now_ms in [3_201, 3_202, 4_101, 4_102] {
            world.advance_time(Duration::from_millis(now_ms - world.now_ms));
            assert_blind_overlap_target_controlled(&mut world, &target, now_ms, now_ms <= 4_101);
        }
    }

    #[test]
    fn mob_blind_replay_retains_the_longer_source_caster_after_the_other_expires() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for teleport_first in [false, true] {
            let mut world = blind_overlap_world(if teleport_first { 7 } else { 1 });
            let mut caster_pet = pet(1, PetStatus::Attack, Position { x: 400, y: 30 });
            caster_pet.skills[2] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(6),
                    skill_id: 37,
                    point: 1,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 100,
                },
                None,
            ));
            world
                .execute(WorldCommand::RegisterPet { pet: caster_pet })
                .unwrap();
            if teleport_first {
                attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .try_pet_solar_flare(PlayerId(1), 0)
                    .unwrap();
            } else {
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .try_pet_solar_flare(PlayerId(1), 0)
                    .unwrap();
                attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
            }
            let state = &world.zones[&key].mob_ai[&0];
            assert_eq!(state.blind_caster_id, Some(PlayerId(-1)));
            assert_eq!(state.teleport_blind_caster_id, Some(PlayerId(1)));
            world.set_combat_enabled(false);
            let (first_expiry, last_expiry, remaining_caster) = if teleport_first {
                (3_000, 4_000, PlayerId(1))
            } else {
                (1_000, 3_000, PlayerId(-1))
            };
            for now_ms in [first_expiry, first_expiry + 1] {
                world.advance_time(Duration::from_millis(now_ms - world.now_ms));
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert_eq!(
                    visible
                        .updates
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MobEffectApplied {
                                mob_index: 0,
                                effect_id: 40,
                                ..
                            }
                        ))
                        .count(),
                    1
                );
                assert!(visible.updates.iter().any(|update| matches!(update.event,
                    WorldEvent::MobEffectApplied { caster_id, mob_index: 0, effect_id: 40, .. }
                        if caster_id == remaining_caster
                )));
            }
            let state = &world.zones[&key].mob_ai[&0];
            assert_eq!(
                state.blind_caster_id,
                if teleport_first {
                    None
                } else {
                    Some(PlayerId(-1))
                }
            );
            assert_eq!(
                state.teleport_blind_caster_id,
                if teleport_first {
                    Some(PlayerId(1))
                } else {
                    None
                }
            );
            world.advance_time(Duration::from_millis(last_expiry - first_expiry));
            assert_eq!(world.zones[&key].mob_ai[&0].blind_caster_id, None);
            assert_eq!(world.zones[&key].mob_ai[&0].teleport_blind_caster_id, None);
            assert!(!world.zones[&key].mob_is_blinded(0, last_expiry + 1));
        }
    }

    fn blind_overlap_deadlines(
        world: &World,
        target: &ControlTarget,
    ) -> (Option<u64>, Option<u64>) {
        let zone = &world.zones[&ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        }];
        match *target {
            ControlTarget::Mob(index) => {
                let state = &zone.mob_ai[&index];
                (state.blinded_until_ms, state.teleport_blinded_until_ms)
            }
            ControlTarget::Player(player_id) => {
                let state = &zone.players[&player_id];
                (state.blinded_until_ms, state.teleport_blinded_until_ms)
            }
            ControlTarget::Boss(boss_id) => {
                let state = &zone.bosses[&boss_id];
                (state.blinded_until_ms, state.teleport_blinded_until_ms)
            }
            ControlTarget::Pet(master_id) => {
                let state = &zone.pets[&master_id];
                (state.blinded_until_ms, state.teleport_blinded_until_ms)
            }
        }
    }

    fn blind_overlap_world(teleport_point: u8) -> World {
        let mut world = player_teleport_world(teleport_point);
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let zone = world.zones.get_mut(&key).unwrap();
        let caster = zone.players.get_mut(&PlayerId(1)).unwrap();
        caster.position = Position { x: 400, y: 30 };
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(6),
                skill_id: 37,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 100,
            },
            None,
        ));
        zone.players
            .get_mut(&PlayerId(2))
            .unwrap()
            .activation_sets
            .solar_flare_immune = false;
        zone.pets
            .get_mut(&PlayerId(2))
            .unwrap()
            .activation_sets
            .solar_flare_immune = false;
        zone.bosses.get_mut(&-28).unwrap().definition.phases[0].skill_id = 4;
        world
    }

    fn cast_overlap_solar_flare(world: &mut World) {
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(6),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
    }

    fn blind_overlap_target_id(target: &ControlTarget) -> Option<PlayerId> {
        match *target {
            ControlTarget::Mob(_) => None,
            ControlTarget::Player(target_id) => Some(target_id),
            ControlTarget::Boss(boss_id) => Some(PlayerId(i64::from(boss_id))),
            ControlTarget::Pet(master_id) => Some(PlayerId(-master_id.0)),
        }
    }

    fn blind_overlap_removed(update: &WorldUpdate, target: &ControlTarget) -> bool {
        match update.event {
            WorldEvent::MobEffectRemoved {
                mob_index,
                effect_id: 40,
                ..
            } => matches!(*target, ControlTarget::Mob(index) if index == mob_index),
            WorldEvent::EffectRemoved {
                player_id,
                effect_id: 40,
                ..
            } => Some(player_id) == blind_overlap_target_id(target),
            _ => false,
        }
    }

    fn blind_overlap_visible(
        update: &WorldUpdate,
        target: &ControlTarget,
        remaining_ms: u64,
    ) -> bool {
        match update.event {
            WorldEvent::MobEffectApplied {
                mob_index,
                effect_id: 40,
                ..
            } => matches!(*target, ControlTarget::Mob(index) if index == mob_index),
            WorldEvent::EffectApplied {
                player_id,
                effect_id: 40,
                duration_ms,
                ..
            } => {
                Some(player_id) == blind_overlap_target_id(target)
                    && (remaining_ms == 0 || duration_ms == remaining_ms)
            }
            _ => false,
        }
    }

    fn assert_blind_overlap_target_controlled(
        world: &mut World,
        target: &ControlTarget,
        now_ms: u64,
        expected: bool,
    ) {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        match *target {
            ControlTarget::Mob(index) => {
                assert_eq!(world.zones[&key].mob_is_blinded(index, now_ms), expected)
            }
            ControlTarget::Player(player_id) => {
                world.set_combat_enabled(true);
                let result = world.execute(WorldCommand::ValidateSkillChannel { player_id });
                world.set_combat_enabled(false);
                if expected {
                    assert_eq!(result, Err(WorldError::PlayerStunned));
                } else {
                    assert!(result.is_ok());
                }
            }
            ControlTarget::Boss(boss_id) => {
                cache_boss_target(
                    world,
                    key,
                    boss_id,
                    crate::boss_target::BossTargetKey::Player(PlayerId(1)),
                    now_ms,
                );
                let updates = world.zones.get_mut(&key).unwrap().update_bosses(
                    now_ms,
                    &mut Vec::new(),
                    true,
                    &mut world.random,
                );
                assert_eq!(updates.iter().any(|update| matches!(update.event,
                    WorldEvent::BossPlayerDamaged { boss_id: actual_id, .. } if actual_id == boss_id
                )), !expected);
            }
            ControlTarget::Pet(master_id) => {
                let result = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .pet_attack_mob(master_id, 0, now_ms);
                if expected {
                    assert_eq!(result, Err(WorldError::PlayerStunned));
                } else {
                    assert!(result.is_ok(), "{result:?}");
                }
            }
        }
    }

    fn java_duration_world(point: u8, template_id: i16) -> World {
        let mut world = blind_overlap_world(point);
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let caster = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(template_id),
                skill_id: template_id + 120,
                point,
                skill_type: if matches!(template_id, 13 | 19 | 21) {
                    3
                } else {
                    1
                },
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(template_id));
        world
    }

    fn java_duration_support_cast(world: &mut World, template_id: i16) -> WorldResponse {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let activation_sets = world.zones[&key].players[&PlayerId(1)].activation_sets;
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(template_id),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::None,
                    activation_sets,
                },
            })
            .unwrap()
    }

    fn assert_java_control_duration(template_id: i16, effect: u8) {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let deadline = if template_id == 22 {
                (u64::from(point) + 4) * 1_000
            } else {
                u64::from(point) * 5_000
            };
            for target in [
                ControlTarget::Mob(0),
                ControlTarget::Player(PlayerId(2)),
                ControlTarget::Boss(-28),
                ControlTarget::Pet(PlayerId(2)),
            ] {
                let mut world = java_duration_world(point, template_id);
                attack_player_teleport_target(&mut world, &target).unwrap();
                if let ControlTarget::Mob(index) = target {
                    let state = &world.zones[&key].mob_ai[&index];
                    assert_eq!(
                        if template_id == 22 {
                            state.sleep_until_ms
                        } else {
                            state.held_until_ms
                        },
                        Some(deadline)
                    );
                }
                world.set_combat_enabled(false);
                let removed = |update: &WorldUpdate| match update.event {
                    WorldEvent::MobEffectRemoved {
                        mob_index,
                        effect_id,
                        ..
                    } => {
                        effect_id == effect
                            && matches!(target, ControlTarget::Mob(index) if index == mob_index)
                    }
                    WorldEvent::EffectRemoved {
                        player_id,
                        effect_id,
                        ..
                    } => effect_id == effect && Some(player_id) == blind_overlap_target_id(&target),
                    _ => false,
                };
                let boundary = world.advance_time(Duration::from_millis(deadline));
                assert!(
                    !boundary.iter().any(removed),
                    "template={template_id}, point={point}"
                );
                assert_blind_overlap_target_controlled(&mut world, &target, deadline, true);
                let visible = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert_eq!(visible.updates.iter().filter(|update| match update.event {
                    WorldEvent::MobEffectApplied { caster_id: PlayerId(1), mob_index, effect_id, .. } => {
                        effect_id == effect && matches!(target, ControlTarget::Mob(index) if index == mob_index)
                    }
                    WorldEvent::EffectApplied { caster_id: PlayerId(1), player_id, effect_id, duration_ms: 0, .. } => {
                        effect_id == effect && Some(player_id) == blind_overlap_target_id(&target)
                    }
                    _ => false,
                }).count(), 1);
                let expired = world.advance_time(Duration::from_millis(1));
                assert_eq!(expired.iter().filter(|update| removed(update)).count(), 1);
                assert_eq!(
                    expired
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::EffectRemoved {
                                player_id: PlayerId(1),
                                effect_id: 32,
                                ..
                            }
                        ))
                        .count(),
                    usize::from(template_id == 23)
                );
                assert_blind_overlap_target_controlled(&mut world, &target, deadline + 1, false);
                assert!(
                    !world
                        .advance_time(Duration::from_millis(1))
                        .iter()
                        .any(removed)
                );
            }
        }
    }

    #[test]
    fn hypnosis_all_levels_and_targets_use_the_strict_java_expiry_boundary() {
        assert_java_control_duration(22, 41);
    }

    #[test]
    fn hold_all_levels_and_targets_use_the_strict_java_expiry_boundary() {
        assert_java_control_duration(23, 32);
    }

    #[test]
    fn boss_hold_all_levels_keeps_caster_and_target_until_after_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let mut world = world_with_boss_skill(23, point, 100);
            world.advance_time(Duration::from_millis(101));
            world.set_combat_enabled(false);
            let deadline = 101 + u64::try_from(point).unwrap() * 5_000;
            let boundary = world.advance_time(Duration::from_millis(deadline - world.now_ms));
            assert!(!boundary.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved { effect_id: 32, .. }
            )));
            assert_eq!(
                world.zones[&key].players[&PlayerId(1)].held_by,
                Some(PlayerId(-28))
            );
            assert_eq!(
                world.zones[&key].bosses[&-28].holding_until_ms,
                Some(deadline)
            );
            let idle = world.zones.get_mut(&key).unwrap().update_bosses(
                deadline,
                &mut Vec::new(),
                true,
                &mut world.random,
            );
            assert!(!idle.iter().any(|update| matches!(
                update.event,
                WorldEvent::BossPlayerDamaged { .. } | WorldEvent::SkillActivated { .. }
            )));
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(visible.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectApplied {
                    caster_id: PlayerId(-28),
                    player_id: PlayerId(1),
                    effect_id: 32,
                    duration_ms: 0,
                    ..
                }
            )));
            let expired = world.advance_time(Duration::from_millis(1));
            let removals: Vec<_> = expired
                .iter()
                .filter_map(|update| match update.event {
                    WorldEvent::EffectRemoved {
                        player_id,
                        effect_id: 32,
                        ..
                    } => Some(player_id),
                    _ => None,
                })
                .collect();
            assert_eq!(removals, vec![PlayerId(1), PlayerId(-28)]);
            assert_eq!(world.zones[&key].players[&PlayerId(1)].held_by, None);
            assert_eq!(world.zones[&key].bosses[&-28].holding_until_ms, None);
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 32, .. }
                    ))
            );
        }
    }

    #[test]
    fn shield_all_levels_preserves_player_and_pet_flags_and_replay_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let mut world = java_duration_world(point, 19);
            java_duration_support_cast(&mut world, 19);
            let zone = world.zones.get_mut(&key).unwrap();
            let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
            disciple.status = PetStatus::Protect;
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(19),
                    skill_id: 120,
                    point,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 0,
                },
                None,
            ));
            zone.update_pets(0, &mut Vec::new(), true);
            let deadline = (u64::from(point) + 2) * 5_000;
            assert_eq!(zone.players[&PlayerId(1)].shield_until_ms, Some(deadline));
            assert_eq!(zone.pets[&PlayerId(2)].shield_until_ms, Some(deadline));
            world.set_combat_enabled(false);
            let boundary = world.advance_time(Duration::from_millis(deadline));
            assert!(!boundary.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved { effect_id: 33, .. }
            )));
            assert!(world.zones[&key].players[&PlayerId(1)].shield_active(deadline));
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            for target_id in [PlayerId(1), PlayerId(-2)] {
                assert_eq!(visible.updates.iter().filter(|update| matches!(update.event,
                    WorldEvent::EffectApplied { player_id, effect_id: 33, duration_ms: 0, .. } if player_id == target_id
                )).count(), 1);
            }
            let zone = world.zones.get_mut(&key).unwrap();
            assert!(
                !zone
                    .update_pets(deadline, &mut Vec::new(), true)
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::PetSkillUsed {
                            skill_template_id: SkillTemplateId(19),
                            ..
                        }
                    ))
            );
            assert_eq!(zone.pets[&PlayerId(2)].shield_until_ms, Some(deadline));
            let expired = world.advance_time(Duration::from_millis(1));
            for target_id in [PlayerId(1), PlayerId(-2)] {
                assert_eq!(expired.iter().filter(|update| matches!(update.event,
                    WorldEvent::EffectRemoved { player_id, effect_id: 33, .. } if player_id == target_id
                )).count(), 1);
            }
            assert_eq!(
                world.zones[&key].players[&PlayerId(1)].shield_until_ms,
                None
            );
            assert_eq!(world.zones[&key].pets[&PlayerId(2)].shield_until_ms, None);
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 33, .. }
                    ))
            );
        }
    }

    #[test]
    fn shield_defense_all_levels_keeps_blocking_both_attack_routes_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for on_pet in [false, true] {
                for mob_attack in [false, true] {
                    let mut world = java_duration_world(point, 19);
                    world
                        .zones
                        .get_mut(&key)
                        .unwrap()
                        .players
                        .get_mut(&PlayerId(1))
                        .unwrap()
                        .selected_skill = Some(SkillTemplateId(0));
                    let deadline = (u64::from(point) + 2) * 5_000;
                    let zone = world.zones.get_mut(&key).unwrap();
                    if on_pet {
                        zone.pets.get_mut(&PlayerId(2)).unwrap().shield_until_ms = Some(deadline);
                    } else {
                        let target = zone.players.get_mut(&PlayerId(2)).unwrap();
                        target.shield_until_ms = Some(deadline);
                        target.shield_visual_active = true;
                    }
                    let command = || {
                        if mob_attack {
                            if on_pet {
                                WorldCommand::MobAttackPet {
                                    mob_index: 0,
                                    master_id: PlayerId(2),
                                    raw_damage: 30,
                                }
                            } else {
                                WorldCommand::MobAttackPlayer {
                                    mob_index: 0,
                                    player_id: PlayerId(2),
                                    raw_damage: 30,
                                }
                            }
                        } else {
                            WorldCommand::AttackPlayer {
                                attacker_id: PlayerId(1),
                                target_id: if on_pet { PlayerId(-2) } else { PlayerId(2) },
                            }
                        }
                    };
                    world.now_ms = deadline;
                    let before = if on_pet {
                        world.zones[&key].pets[&PlayerId(2)].combat.hp
                    } else {
                        world.zones[&key].players[&PlayerId(2)].combat.hp
                    };
                    let hit = world.execute(command()).unwrap();
                    let boundary_hp = if on_pet {
                        world.zones[&key].pets[&PlayerId(2)].combat.hp
                    } else {
                        world.zones[&key].players[&PlayerId(2)].combat.hp
                    };
                    assert_eq!(
                        before - boundary_hp,
                        if mob_attack { 0 } else { 1 },
                        "point={point}, pet={on_pet}, mob={mob_attack}"
                    );
                    assert!(!hit.updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 33, .. }
                    )));
                    world.now_ms += 1;
                    world
                        .zones
                        .get_mut(&key)
                        .unwrap()
                        .players
                        .get_mut(&PlayerId(1))
                        .unwrap()
                        .skills
                        .get_mut(&SkillTemplateId(0))
                        .unwrap()
                        .last_used_at_ms = None;
                    world.execute(command()).unwrap();
                    let after = if on_pet {
                        world.zones[&key].pets[&PlayerId(2)].combat.hp
                    } else {
                        world.zones[&key].players[&PlayerId(2)].combat.hp
                    };
                    assert!(boundary_hp - after > 1);
                }
            }
        }
    }

    #[test]
    fn shield_timer_clear_is_explicit_only_for_break_or_death_not_natural_expiry() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for removal in 0..3 {
            let mut zone = Zone::new(key.map_id, key.zone_id);
            let mut target = player(2);
            target.shield_until_ms = if removal == 1 { None } else { Some(5_000) };
            target.shield_visual_active = true;
            if removal == 2 {
                target.combat.hp = 0;
            }
            zone.join(target).unwrap();
            zone.join(player(3)).unwrap();
            let updates = zone.update_skill_effects(5_001);
            assert_eq!(
                updates
                    .iter()
                    .filter(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved {
                            player_id: PlayerId(2),
                            effect_id: 33,
                            ..
                        }
                    ))
                    .count(),
                1
            );
            let cleared: Vec<_> = updates
                .iter()
                .filter(|update| {
                    matches!(
                        update.event,
                        WorldEvent::PlayerItemTimerChanged {
                            player_id: PlayerId(2),
                            icon_id: 3784,
                            duration_ms: 0,
                            ..
                        }
                    )
                })
                .collect();
            assert_eq!(cleared.len(), usize::from(removal != 0));
            if removal != 0 {
                assert_eq!(cleared[0].recipients, vec![PlayerId(2)]);
            }
            assert!(
                !zone
                    .update_skill_effects(5_002)
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 33, .. }
                            | WorldEvent::PlayerItemTimerChanged { icon_id: 3784, .. }
                    ))
            );
        }
    }

    #[test]
    fn whistle_all_levels_retains_hp_and_replay_until_after_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let mut world = java_duration_world(point, 21);
            java_duration_support_cast(&mut world, 21);
            let percent = (i64::from(point) + 3) * 10;
            let buffed_hp = 1_000 + 1_000 * percent / 100;
            world.set_combat_enabled(false);
            let boundary = world.advance_time(Duration::from_millis(30_000));
            assert!(!boundary.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved { effect_id: 39, .. }
                    | WorldEvent::WhistleStatsChanged { percent: 0, .. }
            )));
            assert_eq!(
                world.zones[&key].players[&PlayerId(2)].combat.max_hp,
                buffed_hp
            );
            assert_eq!(
                world.zones[&key].pets[&PlayerId(2)].combat.max_hp,
                buffed_hp
            );
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            for target_id in [PlayerId(2), PlayerId(-2)] {
                assert_eq!(visible.updates.iter().filter(|update| matches!(update.event,
                    WorldEvent::EffectApplied { player_id, effect_id: 39, duration_ms: 0, .. } if player_id == target_id
                )).count(), 1);
            }
            let expired = world.advance_time(Duration::from_millis(1));
            for target_id in [PlayerId(2), PlayerId(-2)] {
                assert_eq!(expired.iter().filter(|update| matches!(update.event,
                    WorldEvent::EffectRemoved { player_id, effect_id: 39, .. } if player_id == target_id
                )).count(), 1);
            }
            assert_eq!(
                (
                    world.zones[&key].players[&PlayerId(2)].combat.hp,
                    world.zones[&key].players[&PlayerId(2)].combat.max_hp
                ),
                (1_000, 1_000)
            );
            assert_eq!(
                (
                    world.zones[&key].pets[&PlayerId(2)].combat.hp,
                    world.zones[&key].pets[&PlayerId(2)].combat.max_hp
                ),
                (1_000, 1_000)
            );
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(|update| matches!(
                        update.event,
                        WorldEvent::EffectRemoved { effect_id: 39, .. }
                            | WorldEvent::WhistleStatsChanged { percent: 0, .. }
                    ))
            );
        }
    }

    #[test]
    fn pet_control_ai_keeps_movement_locked_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for template_id in [22, 23] {
            for point in 1..=7 {
                let mut world = java_duration_world(point, template_id);
                attack_player_teleport_target(&mut world, &ControlTarget::Pet(PlayerId(2)))
                    .unwrap();
                let deadline = if template_id == 22 {
                    (u64::from(point) + 4) * 1_000
                } else {
                    u64::from(point) * 5_000
                };
                let zone = world.zones.get_mut(&key).unwrap();
                zone.players.get_mut(&PlayerId(2)).unwrap().position.x = 0;
                assert!(
                    !zone
                        .update_pets(deadline, &mut Vec::new(), true)
                        .iter()
                        .any(|update| matches!(
                            update.event,
                            WorldEvent::PetMoved { .. } | WorldEvent::PetSkillUsed { .. }
                        ))
                );
                assert_eq!(zone.pets[&PlayerId(2)].position.x, 400);
                zone.update_skill_effects(deadline + 1);
                let recovered = zone.update_pets(deadline + 1, &mut Vec::new(), true);
                assert!(recovered.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PetMoved {
                        pet_id: PlayerId(-2),
                        ..
                    }
                )));
            }
        }
    }

    #[test]
    fn chocolate_all_levels_and_targets_preserves_appearance_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for target in [
                ControlTarget::Mob(0),
                ControlTarget::Player(PlayerId(2)),
                ControlTarget::Boss(-28),
                ControlTarget::Pet(PlayerId(2)),
            ] {
                let mut world = java_duration_world(point, 18);
                let zone = world.zones.get_mut(&key).unwrap();
                let victim = zone.players.get_mut(&PlayerId(2)).unwrap();
                victim.original_head = Some(10);
                victim.original_body = Some(11);
                victim.original_leg = Some(12);
                let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
                disciple.head = 20;
                disciple.body = 21;
                disciple.leg = 22;
                let boss = zone.bosses.get_mut(&-28).unwrap();
                boss.head = 30;
                boss.body = 31;
                boss.leg = 32;
                attack_player_teleport_target(&mut world, &target).unwrap();
                world.set_combat_enabled(false);
                let is_reverted = |update: &WorldUpdate| match update.event {
                    WorldEvent::MobBodyChanged {
                        mob_index,
                        icon_id: None,
                        ..
                    } => matches!(target, ControlTarget::Mob(index) if index == mob_index),
                    WorldEvent::CharacterAppearanceChanged {
                        player_id, head, ..
                    } => Some(player_id) == blind_overlap_target_id(&target) && head != 412,
                    _ => false,
                };
                let boundary = world.advance_time(Duration::from_millis(30_000));
                assert!(!boundary.iter().any(is_reverted), "point={point}");
                let expected_outfit = if matches!(target, ControlTarget::Boss(_)) {
                    [30, 31, 32]
                } else {
                    [412, 413, 414]
                };
                let replay = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert_eq!(
                    replay
                        .updates
                        .iter()
                        .filter(|update| match update.event {
                            WorldEvent::MobBodyChanged {
                                mob_index,
                                icon_id: Some(4133),
                                ..
                            } => matches!(target, ControlTarget::Mob(index) if index == mob_index),
                            WorldEvent::CharacterAppearanceChanged {
                                player_id,
                                head,
                                body,
                                leg,
                                ..
                            } =>
                                Some(player_id) == blind_overlap_target_id(&target)
                                    && [head, body, leg] == expected_outfit,
                            _ => false,
                        })
                        .count(),
                    1
                );
                let expired = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    expired.iter().filter(|update| is_reverted(update)).count(),
                    1
                );
                assert!(
                    !world
                        .advance_time(Duration::from_millis(1))
                        .iter()
                        .any(is_reverted)
                );
            }
        }
    }

    #[test]
    fn player_monkey_preparation_is_controlling_until_java_strict_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for multiplier in [1, 5] {
                let mut world = java_duration_world(point, 13);
                let caster = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                caster.combat.hp = 500;
                caster.combat.attack = 100;
                if multiplier == 5 {
                    caster.activation_sets.monkey_duration_percent = 400;
                }
                let original_mp = caster.combat.mp;
                let prepared = java_duration_support_cast(&mut world, 13);
                assert!(
                    prepared.updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyPreparing {
                            player_id: PlayerId(1),
                            skill_id: 133,
                            ..
                        }
                    )),
                    "point={point} multiplier={multiplier}"
                );
                assert!(
                    !prepared
                        .updates
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
                );
                let caster = &world.zones[&key].players[&PlayerId(1)];
                assert_eq!(
                    (caster.combat.hp, caster.combat.max_hp, caster.combat.attack),
                    (500, 1_000, 100)
                );
                assert_eq!(caster.combat.mp, original_mp - 1);
                assert_eq!(caster.skills[&SkillTemplateId(13)].last_used_at_ms, Some(0));
                world.set_combat_enabled(false);
                for elapsed_ms in [0, 1_499, 1] {
                    let updates = world.advance_time(Duration::from_millis(elapsed_ms));
                    assert!(!updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyTransformed { .. }
                    )));
                    world.set_combat_enabled(true);
                    for command in [
                        WorldCommand::Move {
                            player_id: PlayerId(1),
                            position: Position { x: 400, y: 30 },
                        },
                        WorldCommand::ValidateSkillChannel {
                            player_id: PlayerId(1),
                        },
                        WorldCommand::AttackMob {
                            player_id: PlayerId(1),
                            mob_index: 0,
                        },
                        WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(2),
                        },
                        WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(-28),
                        },
                    ] {
                        assert_eq!(world.execute(command), Err(WorldError::PlayerStunned));
                    }
                    world.set_combat_enabled(false);
                    let replay = world
                        .execute(WorldCommand::ListPlayerSkillEffects {
                            player_id: PlayerId(3),
                        })
                        .unwrap();
                    assert!(replay.updates.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyPreparing {
                            player_id: PlayerId(1),
                            skill_id: 133,
                            ..
                        }
                    )));
                }
                let transformed = world.advance_time(Duration::from_millis(1));
                let duration_ms = (u64::from(point) + 5) * 10_000 * multiplier;
                assert_eq!(transformed.iter().filter(|update| matches!(update.event,
                    WorldEvent::MonkeyTransformed { player_id: PlayerId(1), level, duration_ms: duration, .. }
                    if level == point && duration == duration_ms
                )).count(), 1);
                let caster = &world.zones[&key].players[&PlayerId(1)];
                assert_eq!(caster.monkey_until_ms, Some(1_501 + duration_ms));
                assert_eq!(caster.combat.hp, 1_000);
                assert_eq!(caster.combat.mp, original_mp - 1);
                assert_eq!(caster.combat.attack, 100 + i64::from(point + 3));
                assert!(!caster.is_blinded(world.now_ms));
                assert!(
                    !world
                        .advance_time(Duration::from_millis(1))
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
                );
            }
        }
    }

    #[test]
    fn player_monkey_recast_with_five_piece_duration_keeps_64_bit_base_stats() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for base_hp in [1_000, 2_000_000_000] {
                let mut world = java_duration_world(point, 13);
                let caster = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                caster.combat.hp = base_hp;
                caster.combat.max_hp = base_hp;
                caster.combat.attack = 100;
                caster.activation_sets.monkey_duration_percent = 400;
                caster
                    .skills
                    .get_mut(&SkillTemplateId(13))
                    .unwrap()
                    .spec
                    .cooldown_ms = 0;
                let boosted_max = base_hp + base_hp * i64::from(point + 3) * 10 / 100;
                let expected_hp = boosted_max;
                let duration_ms = (u64::from(point) + 5) * 50_000;
                for cast_number in 1..=2 {
                    world.set_combat_enabled(true);
                    let started_at = world.now_ms;
                    java_duration_support_cast(&mut world, 13);
                    world.set_combat_enabled(false);
                    let finished = world.advance_time(Duration::from_millis(1_501));
                    assert_eq!(finished.iter().filter(|update| matches!(update.event,
                        WorldEvent::MonkeyTransformed { player_id: PlayerId(1), duration_ms: duration, .. } if duration == duration_ms
                    )).count(), 1);
                    let caster = &world.zones[&key].players[&PlayerId(1)];
                    assert_eq!(
                        (caster.combat.hp, caster.combat.max_hp, caster.combat.attack),
                        (expected_hp, boosted_max, 100 + i64::from(point + 3)),
                        "point={point} cast={cast_number} base_hp={base_hp}"
                    );
                    assert_eq!(caster.monkey_base_max_hp, Some(base_hp));
                    assert_eq!(caster.monkey_base_attack, Some(100));
                    assert_eq!(
                        caster.skills[&SkillTemplateId(13)].last_used_at_ms,
                        Some(started_at)
                    );
                    assert_eq!(caster.monkey_until_ms, Some(world.now_ms + duration_ms));
                }
                let old_deadline = world.advance_time(Duration::from_millis(duration_ms - 1_501));
                assert!(!old_deadline.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyReverted {
                        player_id: PlayerId(1),
                        ..
                    }
                )));
                let expired = world.advance_time(Duration::from_millis(1_502));
                assert_eq!(
                    expired
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MonkeyReverted {
                                player_id: PlayerId(1),
                                ..
                            }
                        ))
                        .count(),
                    1
                );
                let caster = &world.zones[&key].players[&PlayerId(1)];
                assert_eq!(
                    (caster.combat.hp, caster.combat.max_hp, caster.combat.attack),
                    (base_hp, base_hp, 100)
                );
            }
        }
    }

    #[test]
    fn pet_monkey_finish_preserves_64_bit_hp_without_recasting_an_active_form() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let mut world = world_with_boss_skill(13, i32::from(point), 3_000_000);
            let mut disciple = pet(1, PetStatus::Attack, Position::default());
            disciple.combat.hp = 2_000_000_000;
            disciple.combat.max_hp = 2_000_000_000;
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(13),
                    skill_id: 133,
                    point,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 0,
                },
                None,
            ));
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let prepared = world.advance_time(Duration::ZERO);
            assert!(prepared.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyPreparing {
                    player_id: PlayerId(-1),
                    ..
                }
            )));
            world.set_combat_enabled(false);
            world.advance_time(Duration::from_millis(1_501));
            let pet = &world.zones[&key].pets[&PlayerId(1)];
            assert_eq!(pet.combat.hp, pet.combat.max_hp);
            assert_eq!(
                pet.combat.max_hp,
                2_000_000_000 + 2_000_000_000 * i64::from(point + 3) * 10 / 100
            );
            assert_eq!(pet.combat.attack, 100 + i64::from(point + 3));
            assert_eq!(pet.skill_at(3).unwrap().last_used_at_ms, Some(0));
            world.set_combat_enabled(true);
            let active = world.advance_time(Duration::from_millis(1));
            assert!(!active.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyPreparing {
                    player_id: PlayerId(-1),
                    ..
                }
            )));
            assert_eq!(
                world.zones[&key].pets[&PlayerId(1)].skills[3]
                    .as_ref()
                    .unwrap()
                    .last_used_at_ms,
                Some(0)
            );
        }
    }

    #[test]
    fn monkey_expiry_all_levels_and_set_durations_preserves_player_stats_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for multiplier in [1, 5] {
                let mut world = java_duration_world(point, 13);
                let caster = world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap();
                caster.combat.attack = 100;
                if multiplier == 5 {
                    caster.activation_sets.monkey_duration_percent = 400;
                }
                java_duration_support_cast(&mut world, 13);
                world.set_combat_enabled(false);
                world.advance_time(Duration::from_millis(1_501));
                let duration_ms = (u64::from(point) + 5) * 10_000 * multiplier;
                let deadline = world.now_ms + duration_ms;
                let boundary = world.advance_time(Duration::from_millis(duration_ms));
                assert!(!boundary.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyReverted {
                        player_id: PlayerId(1),
                        ..
                    }
                )));
                let caster = &world.zones[&key].players[&PlayerId(1)];
                assert_eq!(caster.monkey_until_ms, Some(deadline));
                assert!(caster.is_monkey(deadline));
                assert_eq!(
                    caster.combat.max_hp,
                    1_000 + 1_000 * i64::from(point + 3) * 10 / 100
                );
                assert_eq!(caster.combat.attack, 100 + i64::from(point + 3));
                let replay = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(replay.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyAppearanceObserved {
                        player_id: PlayerId(1),
                        body: 193,
                        leg: 194,
                        ..
                    }
                )));
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(1))
                    .unwrap()
                    .selected_skill = Some(SkillTemplateId(0));
                world.set_combat_enabled(true);
                let hit = world
                    .execute(WorldCommand::AttackPlayer {
                        attacker_id: PlayerId(1),
                        target_id: PlayerId(2),
                    })
                    .unwrap();
                assert!(hit.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PlayerDamaged { critical: true, .. }
                )));
                world.set_combat_enabled(false);
                let expired = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    expired
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MonkeyReverted {
                                player_id: PlayerId(1),
                                ..
                            }
                        ))
                        .count(),
                    1
                );
                let caster = &world.zones[&key].players[&PlayerId(1)];
                assert_eq!(
                    (caster.combat.hp, caster.combat.max_hp, caster.combat.attack),
                    (1_000, 1_000, 100)
                );
                assert!(!caster.is_monkey(deadline + 1));
                assert!(
                    !world
                        .advance_time(Duration::from_millis(1))
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
                );
            }
        }
    }

    #[test]
    fn player_monkey_preparation_death_restores_control_once_without_transforming() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for death_at_ms in [0, 1_499, 1_500] {
            let mut world = java_duration_world(1, 13);
            java_duration_support_cast(&mut world, 13);
            world.set_combat_enabled(false);
            world.advance_time(Duration::from_millis(death_at_ms));
            world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .get_mut(&PlayerId(1))
                .unwrap()
                .combat
                .hp = 0;
            let cancelled = world.advance_time(Duration::ZERO);
            assert_eq!(
                cancelled
                    .iter()
                    .filter(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyPreparationFinished {
                            player_id: PlayerId(1),
                            ..
                        }
                    ))
                    .count(),
                1
            );
            assert!(
                !cancelled
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
            );
            let caster = &world.zones[&key].players[&PlayerId(1)];
            assert_eq!(caster.monkey_prepare_until_ms, None);
            assert_eq!(caster.monkey_until_ms, None);
            assert_eq!(caster.combat.max_hp, 1_000);
            let repeated = world.advance_time(Duration::from_millis(1_501));
            assert!(!repeated.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyPreparationFinished { .. } | WorldEvent::MonkeyTransformed { .. }
            )));
        }
    }

    #[test]
    fn player_monkey_completion_reads_current_selected_point_like_java() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = java_duration_world(1, 13);
        java_duration_support_cast(&mut world, 13);
        world.set_combat_enabled(false);
        let caster = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        caster
            .skills
            .get_mut(&SkillTemplateId(0))
            .unwrap()
            .spec
            .point = 7;
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(0),
            })
            .unwrap();
        let completed = world.advance_time(Duration::from_millis(1_501));
        assert!(completed.iter().any(|update| matches!(
            update.event,
            WorldEvent::MonkeyTransformed {
                player_id: PlayerId(1),
                skill_id: 133,
                level: 7,
                duration_ms: 120_000,
                monkey_head: 198,
                ..
            }
        )));
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)].monkey_until_ms,
            Some(121_501)
        );
    }

    #[test]
    fn death_then_revive_before_next_tick_cannot_resume_monkey_preparation() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for scheduled_death in [false, true] {
            for command in [
                WorldCommand::RevivePlayer {
                    player_id: PlayerId(1),
                },
                WorldCommand::RevivePlayerAt {
                    player_id: PlayerId(1),
                    hp: 100,
                    mp: 100,
                },
                WorldCommand::RevivePlayerIfDead {
                    player_id: PlayerId(1),
                    full_vitals: false,
                },
            ] {
                let mut world = java_duration_world(1, 13);
                java_duration_support_cast(&mut world, 13);
                let death = if scheduled_death {
                    let zone = world.zones.get_mut(&key).unwrap();
                    let position = zone.players[&PlayerId(1)].position;
                    let boss = zone.bosses.get_mut(&-28).unwrap();
                    boss.position = position;
                    boss.state = BossState::Active;
                    boss.attack = 10_000;
                    boss.definition.phases[0].skills = vec![WorldBossSkill {
                        skill_id: 0,
                        template_id: SkillTemplateId(0),
                        point: 1,
                        mana_use: 0,
                        mana_use_type: 0,
                        cooldown_ms: 0,
                        weight: 1,
                        damage_percent: 100,
                    }];
                    cache_boss_target(
                        &mut world,
                        key,
                        -28,
                        crate::boss_target::BossTargetKey::Player(PlayerId(1)),
                        0,
                    );
                    world.advance_time(Duration::from_millis(1_000))
                } else {
                    world
                        .execute(WorldCommand::MobAttackPlayer {
                            mob_index: 0,
                            player_id: PlayerId(1),
                            raw_damage: 10_000,
                        })
                        .unwrap()
                        .updates
                };
                assert!(death.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PlayerDamaged {
                        target_id: PlayerId(1),
                        died: true,
                        ..
                    } | WorldEvent::BossPlayerDamaged {
                        target_id: PlayerId(1),
                        died: true,
                        ..
                    }
                )));
                assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 0);
                assert_eq!(
                    death
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MonkeyPreparationFinished {
                                player_id: PlayerId(1),
                                ..
                            }
                        ))
                        .count(),
                    1,
                    "scheduled_death={scheduled_death}"
                );
                let revived = world.execute(command).unwrap();
                assert!(!revived.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyPreparationFinished { .. }
                )));
                assert_eq!(
                    world.zones[&key].players[&PlayerId(1)].monkey_prepare_until_ms,
                    None
                );
                world.set_combat_enabled(false);
                let completed = world.advance_time(Duration::from_millis(1_501));
                assert!(!completed.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyTransformed { .. }
                        | WorldEvent::MonkeyPreparationFinished { .. }
                )));
                assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.max_hp, 1_000);
            }
        }
    }

    #[test]
    fn monkey_reversion_carries_separate_current_and_monkey_skill_ids() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = java_duration_world(1, 13);
        world.set_combat_enabled(false);
        let zone = world.zones.get_mut(&key).unwrap();
        let caster = zone.players.get_mut(&PlayerId(1)).unwrap();
        caster.selected_skill = Some(SkillTemplateId(0));
        caster
            .skills
            .get_mut(&SkillTemplateId(0))
            .unwrap()
            .spec
            .skill_id = 7;
        caster.monkey_until_ms = Some(0);
        caster.monkey_level = 1;
        caster.monkey_head = Some(192);
        let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
        disciple.skills[3] = Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(13),
                skill_id: 86,
                point: 1,
                skill_type: 3,
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 600_000,
            },
            None,
        ));
        disciple.skills[0].as_mut().unwrap().spec.skill_id = 17;
        disciple.select_skill_slot(0);
        disciple.monkey_until_ms = Some(0);
        disciple.monkey_level = 1;
        disciple.monkey_head = Some(192);
        let expired = world.advance_time(Duration::from_millis(1));
        for (target, selected, monkey) in [(PlayerId(1), 7, 133), (PlayerId(-2), 17, 86)] {
            assert_eq!(expired.iter().filter(|update| matches!(update.event,
                WorldEvent::MonkeyReverted { player_id, selected_skill_id: Some(current), monkey_skill_id: Some(transformation), .. }
                    if player_id == target && current == selected && transformation == monkey
            )).count(), 1);
        }
        assert!(
            !world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
        );
    }

    #[test]
    fn pet_monkey_sync_preserves_java_appearance_priority_and_monkey_flag() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for bottle in [None, Some(0), Some(1), Some(2)] {
            let mut world = world_with_boss_skill(13, 7, 100);
            world.set_combat_enabled(false);
            let mut disciple = pet(1, PetStatus::Follow, Position::default());
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(13),
                    skill_id: 133,
                    point: 7,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 3_000_000,
                },
                Some(17),
            ));
            disciple.monkey_until_ms = Some(100_000);
            disciple.monkey_level = 7;
            disciple.monkey_head = Some(198);
            disciple.monkey_base_max_hp = Some(100);
            disciple.monkey_base_attack = Some(100);
            disciple.combat.max_hp = 200;
            disciple.combat.attack = 110;
            disciple.chocolate_until_ms = Some(200_000);
            disciple.mafuba_seal = bottle.map(|type_item| MafubaSeal {
                until_ms: 1_000,
                next_tick_ms: 1_000,
                damage: 0,
                caster_id: PlayerId(2),
                skill_id: 166,
                type_item,
            });
            world
                .execute(WorldCommand::RegisterPet { pet: disciple })
                .unwrap();
            let mut sync = world.zones[&key].pets[&PlayerId(1)].sync_state();
            (sync.head, sync.body, sync.leg) = (10, 11, 12);
            let observed = world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(1),
                    sync,
                })
                .unwrap();
            let expected = match bottle {
                Some(0) => [1221, 1222, 1223],
                Some(1) => [-1, -1, -1],
                Some(2) => [1218, 1219, 1220],
                _ => [198, 193, 194],
            };
            assert!(observed.updates.iter().any(|update| matches!(update.event,
                WorldEvent::MonkeyAppearanceObserved { player_id: PlayerId(-1), head, body, leg, .. }
                    if [head, body, leg] == expected
            )), "bottle={bottle:?}");
            assert!(!observed.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyTransformed { .. } | WorldEvent::PetAppearanceChanged { .. }
            )));
            let pet = &world.zones[&key].pets[&PlayerId(1)];
            assert_eq!((pet.combat.max_hp, pet.combat.attack), (200, 110));
            assert_eq!(pet.skill_at(3).unwrap().last_used_at_ms, Some(17));
            world.advance_time(Duration::from_millis(100_001));
            let sync = world.zones[&key].pets[&PlayerId(1)].sync_state();
            let reverted = world
                .execute(WorldCommand::SyncPet {
                    master_id: PlayerId(1),
                    sync,
                })
                .unwrap();
            assert!(reverted.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetAppearanceChanged {
                    pet_id: PlayerId(-1),
                    head: 412,
                    body: 413,
                    leg: 414,
                    ..
                }
            )));
        }
    }

    #[test]
    fn monkey_chocolate_mafuba_appearance_layers_preserve_java_priority_and_monkey_flag() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let heads = [192, 195, 196, 199, 197, 200, 198];
        for point in 1..=7 {
            for target in [
                ControlTarget::Player(PlayerId(2)),
                ControlTarget::Pet(PlayerId(2)),
            ] {
                for type_item in [0, 1, 2] {
                    let mut world = java_duration_world(point, 18);
                    let target_id = blind_overlap_target_id(&target).unwrap();
                    let head = heads[usize::from(point - 1)];
                    let zone = world.zones.get_mut(&key).unwrap();
                    if target_id.0 > 0 {
                        let victim = zone.players.get_mut(&target_id).unwrap();
                        victim.original_head = Some(10);
                        victim.original_body = Some(11);
                        victim.original_leg = Some(12);
                        victim.monkey_until_ms = Some(100_000);
                        victim.monkey_level = point;
                        victim.monkey_head = Some(head);
                    } else {
                        let victim = zone.pets.get_mut(&PlayerId(2)).unwrap();
                        (victim.head, victim.body, victim.leg) = (10, 11, 12);
                        victim.monkey_until_ms = Some(100_000);
                        victim.monkey_level = point;
                        victim.monkey_head = Some(head);
                    }
                    let parts = |event: &WorldEvent| match event {
                        WorldEvent::MonkeyAppearanceObserved {
                            player_id,
                            head,
                            body,
                            leg,
                            ..
                        } if *player_id == target_id => Some((true, [*head, *body, *leg])),
                        WorldEvent::CharacterAppearanceChanged {
                            player_id,
                            head,
                            body,
                            leg,
                            ..
                        }
                        | WorldEvent::MonkeyReverted {
                            player_id,
                            head,
                            body,
                            leg,
                            ..
                        } if *player_id == target_id => Some((false, [*head, *body, *leg])),
                        _ => None,
                    };
                    let cast = attack_player_teleport_target(&mut world, &target).unwrap();
                    assert_eq!(
                        cast.updates
                            .iter()
                            .filter_map(|update| parts(&update.event))
                            .collect::<Vec<_>>(),
                        vec![(true, [head, 193, 194])]
                    );
                    world.set_combat_enabled(false);
                    let seal = crate::model::MafubaSeal {
                        until_ms: 1_000,
                        next_tick_ms: 1_000,
                        damage: 0,
                        caster_id: PlayerId(1),
                        skill_id: 26,
                        type_item,
                    };
                    let zone = world.zones.get_mut(&key).unwrap();
                    if target_id.0 > 0 {
                        zone.players.get_mut(&target_id).unwrap().mafuba_seal = Some(seal);
                    } else {
                        zone.pets.get_mut(&PlayerId(2)).unwrap().mafuba_seal = Some(seal);
                    }
                    let replay = world
                        .execute(WorldCommand::ListPlayerSkillEffects {
                            player_id: PlayerId(3),
                        })
                        .unwrap();
                    let visible = replay
                        .updates
                        .iter()
                        .filter_map(|update| parts(&update.event))
                        .collect::<Vec<_>>();
                    assert!(!visible.is_empty());
                    let bottle = match type_item {
                        0 => [1221, 1222, 1223],
                        1 => [-1, -1, -1],
                        _ => [1218, 1219, 1220],
                    };
                    assert!(
                        visible
                            .iter()
                            .all(|appearance| *appearance == (true, bottle))
                    );
                    let opened = world.advance_time(Duration::from_millis(1_000));
                    assert!(
                        opened
                            .iter()
                            .filter_map(|update| parts(&update.event))
                            .any(|appearance| appearance == (true, [head, 193, 194]))
                    );
                    let chocolate_expired = world.advance_time(Duration::from_millis(29_001));
                    assert!(
                        chocolate_expired
                            .iter()
                            .filter_map(|update| parts(&update.event))
                            .any(|appearance| appearance == (true, [head, 193, 194]))
                    );
                    let zone = world.zones.get_mut(&key).unwrap();
                    if target_id.0 > 0 {
                        zone.players.get_mut(&target_id).unwrap().chocolate_until_ms =
                            Some(150_000);
                    } else {
                        zone.pets.get_mut(&PlayerId(2)).unwrap().chocolate_until_ms = Some(150_000);
                    }
                    let monkey_expired = world.advance_time(Duration::from_millis(70_000));
                    assert!(
                        monkey_expired
                            .iter()
                            .filter_map(|update| parts(&update.event))
                            .any(|appearance| appearance == (false, [412, 413, 414]))
                    );
                    let restored = world.advance_time(Duration::from_millis(50_000));
                    assert!(
                        restored
                            .iter()
                            .filter_map(|update| parts(&update.event))
                            .any(|appearance| appearance == (false, [10, 11, 12]))
                    );
                }
            }
        }
    }

    #[test]
    fn pet_monkey_expiry_all_levels_and_set_durations_preserves_stats_at_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            for multiplier in [1, 5] {
                let mut world = java_duration_world(point, 0);
                let zone = world.zones.get_mut(&key).unwrap();
                let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
                disciple.status = PetStatus::Attack;
                disciple.combat.attack = 100;
                if multiplier == 5 {
                    disciple.activation_sets.monkey_duration_percent = 400;
                }
                disciple.skills[3] = Some(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(13),
                        skill_id: 86,
                        point,
                        skill_type: 3,
                        damage_percent: 0,
                        mana_use: 1,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 600_000,
                    },
                    None,
                ));
                zone.update_pets(0, &mut Vec::new(), true);
                world.set_combat_enabled(false);
                world.advance_time(Duration::from_millis(1_501));
                let duration = (u64::from(point) + 5) * 10_000 * multiplier;
                let deadline = 1_501 + duration;
                let boundary = world.advance_time(Duration::from_millis(duration));
                assert!(!boundary.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyReverted {
                        player_id: PlayerId(-2),
                        ..
                    }
                )));
                let disciple = &world.zones[&key].pets[&PlayerId(2)];
                assert_eq!(disciple.monkey_until_ms, Some(deadline));
                assert_eq!(
                    disciple.combat.max_hp,
                    1_000 + 1_000 * i64::from(point + 3) * 10 / 100
                );
                assert_eq!(disciple.combat.attack, 100 + i64::from(point + 3));
                let replay = world
                    .execute(WorldCommand::ListPlayerSkillEffects {
                        player_id: PlayerId(3),
                    })
                    .unwrap();
                assert!(replay.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyAppearanceObserved {
                        player_id: PlayerId(-2),
                        body: 193,
                        leg: 194,
                        ..
                    }
                )));
                assert!(!replay.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::MonkeyTransformed {
                        player_id: PlayerId(-2),
                        ..
                    } | WorldEvent::MonkeyPreparing {
                        player_id: PlayerId(-2),
                        ..
                    }
                )));
                let expired = world.advance_time(Duration::from_millis(1));
                assert_eq!(
                    expired
                        .iter()
                        .filter(|update| matches!(
                            update.event,
                            WorldEvent::MonkeyReverted {
                                player_id: PlayerId(-2),
                                ..
                            }
                        ))
                        .count(),
                    1
                );
                let disciple = &world.zones[&key].pets[&PlayerId(2)];
                assert_eq!(
                    (
                        disciple.combat.hp,
                        disciple.combat.max_hp,
                        disciple.combat.attack
                    ),
                    (1_000, 1_000, 100)
                );
                assert_eq!(disciple.monkey_until_ms, None);
                assert!(
                    !world
                        .advance_time(Duration::from_millis(1))
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
                );
            }
        }
    }

    #[test]
    fn pet_monkey_preparation_all_levels_keeps_actions_locked_through_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let mut world = java_duration_world(point, 0);
            let zone = world.zones.get_mut(&key).unwrap();
            let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
            disciple.status = PetStatus::Attack;
            disciple.skills[3] = Some(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(13),
                    skill_id: 86,
                    point,
                    skill_type: 3,
                    damage_percent: 0,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 600_000,
                },
                None,
            ));
            let prepared = zone.update_pets(0, &mut Vec::new(), true);
            assert!(prepared.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyPreparing {
                    player_id: PlayerId(-2),
                    ..
                }
            )));
            assert_eq!(
                zone.pet_attack_mob(PlayerId(2), 0, 0),
                Err(WorldError::PlayerStunned)
            );
            zone.pets.get_mut(&PlayerId(2)).unwrap().status = PetStatus::Follow;
            zone.players.get_mut(&PlayerId(2)).unwrap().position.x = 0;
            world.set_combat_enabled(false);
            let boundary = world.advance_time(Duration::from_millis(1_500));
            assert!(
                !boundary
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
            );
            assert_eq!(
                world.zones[&key].pets[&PlayerId(2)].monkey_prepare_until_ms,
                Some(1_500)
            );
            let replay = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(3),
                })
                .unwrap();
            assert!(replay.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::MonkeyPreparing {
                    player_id: PlayerId(-2),
                    ..
                }
            )));
            let zone = world.zones.get_mut(&key).unwrap();
            let idle = zone.update_pets(1_500, &mut Vec::new(), true);
            assert!(!idle.iter().any(|update| matches!(
                update.event,
                WorldEvent::PetMoved {
                    pet_id: PlayerId(-2),
                    ..
                }
            )));
            assert_eq!(
                zone.pet_attack_mob(PlayerId(2), 0, 1_500),
                Err(WorldError::PlayerStunned)
            );
            let transformed = world.advance_time(Duration::from_millis(1));
            assert_eq!(transformed.iter().filter(|update| matches!(update.event,
                WorldEvent::MonkeyTransformed { player_id: PlayerId(-2), level, .. } if level == point
            )).count(), 1);
            assert_eq!(
                world.zones[&key].pets[&PlayerId(2)].monkey_until_ms,
                Some(1_501 + (u64::from(point) + 5) * 10_000)
            );
        }
    }

    #[test]
    fn equal_monkey_and_whistle_deadlines_keep_both_bonuses_until_after_java_deadline() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = java_duration_world(1, 21);
        let zone = world.zones.get_mut(&key).unwrap();
        let owner = zone.players.get_mut(&PlayerId(2)).unwrap();
        owner.combat.max_hp = 196;
        owner.combat.hp = 196;
        owner.monkey_until_ms = Some(30_000);
        owner.monkey_level = 1;
        owner.monkey_head = Some(192);
        owner.monkey_base_max_hp = Some(100);
        owner.whistle_until_ms = Some(30_000);
        owner.whistle_percent = 40;
        owner.whistle_base_max_hp = Some(140);
        let disciple = zone.pets.get_mut(&PlayerId(2)).unwrap();
        disciple.combat.max_hp = 196;
        disciple.combat.hp = 196;
        disciple.monkey_until_ms = Some(30_000);
        disciple.monkey_level = 1;
        disciple.monkey_head = Some(192);
        disciple.monkey_base_max_hp = Some(100);
        disciple.whistle_until_ms = Some(30_000);
        disciple.whistle_percent = 40;
        disciple.whistle_base_max_hp = Some(140);
        let boundary = zone.update_skill_effects(30_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved { effect_id: 39, .. }
        )));
        let owner = &zone.players[&PlayerId(2)];
        let disciple = &zone.pets[&PlayerId(2)];
        assert_eq!(
            (
                owner.combat.hp,
                owner.combat.max_hp,
                owner.whistle_base_max_hp
            ),
            (196, 196, Some(140))
        );
        assert_eq!(
            (
                disciple.combat.hp,
                disciple.combat.max_hp,
                disciple.whistle_base_max_hp
            ),
            (196, 196, Some(140))
        );
        let expired = zone.update_skill_effects(30_001);
        assert_eq!(
            expired
                .iter()
                .filter(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 39, .. }
                ))
                .count(),
            2
        );
        let owner = &zone.players[&PlayerId(2)];
        let disciple = &zone.pets[&PlayerId(2)];
        assert_eq!(
            (
                owner.combat.hp,
                owner.combat.max_hp,
                owner.whistle_base_max_hp
            ),
            (100, 100, None)
        );
        assert_eq!(
            (
                disciple.combat.hp,
                disciple.combat.max_hp,
                disciple.whistle_base_max_hp
            ),
            (100, 100, None)
        );
    }

    #[test]
    fn player_teleport_bonus_damage_matches_seeded_java_reference_for_all_targets() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for (target, expected) in [
            (ControlTarget::Mob(0), 210),
            (ControlTarget::Player(PlayerId(2)), 210),
            (ControlTarget::Boss(-28), 217),
            (ControlTarget::Pet(PlayerId(2)), 219),
        ] {
            let mut world = player_teleport_world(1);
            world.zones.get_mut(&zone_key).unwrap().mobs[0].template_id = MobTemplateId(1);
            let caster = world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .players
                .get_mut(&PlayerId(1))
                .unwrap();
            caster.combat.attack = 97;
            caster.technique.critical_damage_percent = 30;
            caster.effects = caster.effects.with_critical_meal(true);
            let cast = attack_player_teleport_target(&mut world, &target).unwrap();
            assert_eq!(teleport_damage(&cast), (expected, true));
        }
    }

    #[test]
    fn player_teleport_failures_do_not_arm_or_consume_the_follow_up_critical() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = player_teleport_world(1);
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .position
            .x = 5_001;
        assert_eq!(
            attack_player_teleport_target(&mut world, &ControlTarget::Player(PlayerId(2))),
            Err(WorldError::TargetOutOfRange)
        );
        let caster = &world.zones[&zone_key].players[&PlayerId(1)];
        assert!(!caster.critical_after_teleport);
        assert_eq!(caster.combat.mp, 1_000);
        assert_eq!(caster.position, Position::default());
        assert_eq!(caster.skills[&SkillTemplateId(20)].last_used_at_ms, None);
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .position
            .x = 400;
        attack_player_teleport_target(&mut world, &ControlTarget::Player(PlayerId(2))).unwrap();
        assert!(
            attack_player_teleport_target(&mut world, &ControlTarget::Player(PlayerId(2))).is_err()
        );
        assert!(world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(0),
            })
            .unwrap();
        world
            .execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position::default(),
            })
            .unwrap();
        assert_eq!(
            attack_player_teleport_target(&mut world, &ControlTarget::Player(PlayerId(2))),
            Err(WorldError::TargetOutOfRange)
        );
        assert!(world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
    }

    #[test]
    fn player_teleport_critical_survives_support_charge_sync_and_zone_transfer() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = player_teleport_world(1);
        attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
        let combat = world.zones[&zone_key].players[&PlayerId(1)].combat.clone();
        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat,
            })
            .unwrap();
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(19),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: Default::default(),
                    stamina: 1_000,
                    technique: Default::default(),
                    core: Default::default(),
                    activation_sets: Default::default(),
                },
            })
            .unwrap();
        assert!(world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(11),
            })
            .unwrap();
        let prepared = attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
        assert!(
            prepared
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SkillCharging { .. }))
        );
        assert!(world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
        world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
        world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: ZoneId(1),
            })
            .unwrap();
        let other_zone = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(1),
        };
        assert!(world.zones[&other_zone].players[&PlayerId(1)].critical_after_teleport);
        world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: ZoneId(0),
            })
            .unwrap();
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(0),
            })
            .unwrap();
        let hit = attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
        assert!(teleport_damage(&hit).1);
        assert!(!world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
    }

    #[test]
    fn player_teleport_kills_do_not_leave_stun_or_emit_live_effects() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for target in [
            ControlTarget::Mob(0),
            ControlTarget::Player(PlayerId(2)),
            ControlTarget::Boss(-28),
            ControlTarget::Pet(PlayerId(2)),
        ] {
            let mut world = player_teleport_world(1);
            let zone = world.zones.get_mut(&zone_key).unwrap();
            match target {
                ControlTarget::Mob(index) => {
                    zone.mobs
                        .iter_mut()
                        .find(|mob| mob.index == index)
                        .unwrap()
                        .hp = 1
                }
                ControlTarget::Player(player_id) => {
                    zone.players.get_mut(&player_id).unwrap().combat.hp = 1
                }
                ControlTarget::Boss(boss_id) => zone.bosses.get_mut(&boss_id).unwrap().hp = 1,
                ControlTarget::Pet(master_id) => {
                    zone.pets.get_mut(&master_id).unwrap().combat.hp = 1
                }
            }
            let cast = attack_player_teleport_target(&mut world, &target).unwrap();
            assert_eq!(teleport_damage(&cast), (1, true));
            assert!(!cast.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::EffectApplied { effect_id: 40, .. }
                    | WorldEvent::MobEffectApplied { effect_id: 40, .. }
            )));
            assert!(world.zones[&zone_key].players[&PlayerId(1)].critical_after_teleport);
        }
    }

    #[test]
    fn player_teleport_damage_keeps_64_bit_stats_and_minimum_damage() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for (attack, expected) in [(0, 1), (10_000_000_000, 9_999_999_999)] {
            let mut world = player_teleport_world(1);
            let zone = world.zones.get_mut(&zone_key).unwrap();
            zone.mobs[0].template_id = MobTemplateId(1);
            zone.players.get_mut(&PlayerId(1)).unwrap().combat.attack = attack;
            zone.mobs[0].hp = 10_000_000_000;
            zone.mobs[0].max_hp = 10_000_000_000;
            let cast = attack_player_teleport_target(&mut world, &ControlTarget::Mob(0)).unwrap();
            assert_eq!(teleport_damage(&cast), (expected, true));
        }
    }

    #[test]
    fn boss_teleport_moves_stuns_and_critically_hits_before_the_next_critical_attack() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(20, 3, 100);
        {
            let zone = world.zones.get_mut(&zone_key).unwrap();
            zone.players.get_mut(&PlayerId(1)).unwrap().position = Position { x: 200, y: 30 };
            zone.players.get_mut(&PlayerId(2)).unwrap().position = Position { x: 450, y: 30 };
            zone.bosses.get_mut(&-28).unwrap().definition.phases[0].skills[0].damage_percent = 500;
        }
        let cast = world.advance_time(Duration::from_millis(101));
        let position = Position { x: 200, y: 30 };
        assert_eq!(world.zones[&zone_key].bosses[&-28].position, position);
        assert_eq!(world.zones[&zone_key].bosses[&-28].last_move_at_ms, 101);
        let teleport = cast.iter().position(|update| matches!(update.event,
            WorldEvent::PlayerTeleported { player_id: PlayerId(-28), position: actual, .. } if actual == position
        )).unwrap();
        let hit = cast
            .iter()
            .position(|update| {
                matches!(
                    update.event,
                    WorldEvent::BossPlayerDamaged {
                        boss_id: -28,
                        target_id: PlayerId(1),
                        critical: true,
                        damage: 19..=21,
                        ..
                    }
                )
            })
            .unwrap();
        let blind = cast
            .iter()
            .position(|update| {
                matches!(
                    update.event,
                    WorldEvent::EffectApplied {
                        caster_id: PlayerId(-28),
                        player_id: PlayerId(1),
                        effect_id: 40,
                        duration_ms: 2_000,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(teleport < hit && hit < blind);
        assert!(cast.iter().any(|update| update.recipients == [PlayerId(1)]
            && matches!(
                update.event,
                WorldEvent::PlayerItemTimerChanged {
                    player_id: PlayerId(1),
                    icon_id: 3779,
                    duration_ms: 2_000,
                    ..
                }
            )));
        assert!(world.zones[&zone_key].bosses[&-28].critical_after_teleport);
        assert_eq!(
            world.execute(WorldCommand::Move {
                player_id: PlayerId(1),
                position: Position { x: 210, y: 30 },
            }),
            Err(WorldError::PlayerStunned)
        );
        world.set_combat_enabled(false);
        assert!(
            !world
                .advance_time(Duration::from_millis(1_999))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(1),
                        effect_id: 40,
                        ..
                    }
                ))
        );
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(1),
                effect_id: 40,
                duration_ms: 1,
                ..
            }
        )));
        assert!(
            !world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(1),
                        effect_id: 40,
                        ..
                    }
                ))
        );
        assert!(
            world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(1),
                        effect_id: 40,
                        ..
                    }
                ))
        );

        let skill = &mut world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .definition
            .phases[0]
            .skills[0];
        skill.template_id = SkillTemplateId(0);
        skill.damage_percent = 200;
        world.set_combat_enabled(true);
        let follow_up = world.advance_time(Duration::from_millis(100));
        assert!(follow_up.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged {
                critical: true,
                damage: 38..=42,
                ..
            }
        )));
        assert!(!world.zones[&zone_key].bosses[&-28].critical_after_teleport);
        let ordinary = world.advance_time(Duration::from_millis(101));
        assert!(ordinary.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged {
                critical: false,
                damage: 20,
                ..
            }
        )));
    }

    #[test]
    fn boss_teleport_does_not_bypass_java_boss_range_or_combat_controls() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(20, 1, 100);
        {
            let zone = world.zones.get_mut(&zone_key).unwrap();
            for player in zone.players.values_mut() {
                player.position = Position { x: 501, y: 0 };
            }
        }
        let distant = world.advance_time(Duration::from_millis(100));
        assert!(!distant.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerTeleported { .. } | WorldEvent::BossPlayerDamaged { .. }
        )));
        assert_eq!(world.zones[&zone_key].bosses[&-28].last_attack_at_ms, 0);
        assert!(!world.zones[&zone_key].bosses[&-28].critical_after_teleport);
        for player in world.zones.get_mut(&zone_key).unwrap().players.values_mut() {
            player.position = Position { x: 500, y: 0 };
        }
        world.set_combat_enabled(false);
        assert!(
            !world
                .advance_time(Duration::from_millis(100))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::PlayerTeleported { .. } | WorldEvent::BossPlayerDamaged { .. }
                ))
        );
        world.set_combat_enabled(true);
        let boss = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        boss.blinded_until_ms = Some(1_000);
        assert!(
            !world
                .advance_time(Duration::from_millis(100))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::PlayerTeleported { .. } | WorldEvent::BossPlayerDamaged { .. }
                ))
        );
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .blinded_until_ms = None;
        let boundary = world.advance_time(Duration::from_millis(100));
        assert!(boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerTeleported {
                player_id: PlayerId(-28),
                ..
            }
        )));
    }

    #[test]
    fn boss_teleport_critical_survives_support_skills_but_not_death_or_respawn() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = world_with_boss_skill(20, 1, 100);
        world.advance_time(Duration::from_millis(101));
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .definition
            .phases[0]
            .skills[0]
            .template_id = SkillTemplateId(23);
        world.advance_time(Duration::from_millis(101));
        assert!(world.zones[&zone_key].bosses[&-28].critical_after_teleport);
        let boss = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        boss.definition.phases[0].skills[0].template_id = SkillTemplateId(0);
        let boundary = world.advance_time(Duration::from_millis(5_000));
        assert!(
            !boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        assert!(world.zones[&zone_key].bosses[&-28].critical_after_teleport);
        let follow_up = world.advance_time(Duration::from_millis(1));
        assert!(follow_up.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged { critical: true, .. }
        )));
        let boss = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap();
        boss.critical_after_teleport = true;
        mark_boss_dead(boss, 300);
        assert!(!boss.critical_after_teleport);
        boss.critical_after_teleport = true;
        respawn_boss_state(boss, 400);
        assert!(!boss.critical_after_teleport);
    }

    #[test]
    fn boss_range_mapping_matches_original_getter_for_all_skill_templates() {
        for template_id in 0..=26 {
            let expected = match template_id {
                0 | 2 | 4 | 9 | 17 => 100,
                1 | 3 | 5 => 300,
                _ => 500,
            };
            assert_eq!(
                java_boss_skill_attack_range(SkillTemplateId(template_id)),
                expected,
                "template={template_id}"
            );
        }
    }

    #[test]
    fn boss_java_reference_range_diagonal_boundary_casts() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut checked = 0;
        for row in include_str!("../testdata/boss_range_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            let template_id = fields[0].parse::<i16>().unwrap();
            let mut world = world_with_boss_skill(template_id, 1, 0);
            let zone = world.zones.get_mut(&key).unwrap();
            zone.players.remove(&PlayerId(2));
            zone.bosses.get_mut(&-28).unwrap().position = Position {
                x: fields[1].parse().unwrap(),
                y: fields[2].parse().unwrap(),
            };
            zone.players.get_mut(&PlayerId(1)).unwrap().position = Position {
                x: fields[3].parse().unwrap(),
                y: fields[4].parse().unwrap(),
            };
            assert_eq!(
                java_boss_skill_attack_range(SkillTemplateId(template_id)),
                fields[5].parse::<i32>().unwrap(),
                "range: {row}"
            );
            zone.update_bosses(1_000, &mut Vec::new(), true, &mut world.random);
            assert_eq!(
                zone.bosses[&-28].attack_count,
                usize::from(fields[7] == "true"),
                "cast: {row}"
            );
            checked += 1;
        }
        assert_eq!(checked, 90);
    }

    #[test]
    fn boss_solar_flare_target_range_is_five_hundred_but_effect_radius_is_level_specific() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for point in 1..=7 {
            let radius = 120 + point * 30;
            for distance in [radius, radius + 1, 500, 501] {
                let mut world = world_with_boss_skill(6, point, 100);
                let zone = world.zones.get_mut(&key).unwrap();
                for target in zone.players.values_mut() {
                    target.position.x = distance as i16;
                }
                let cast = world.advance_time(Duration::from_millis(101));
                let flare = cast.iter().find_map(|update| match &update.event {
                    WorldEvent::SolarFlare {
                        caster_id: PlayerId(-28),
                        affected_players,
                        affected_mobs,
                        ..
                    } => Some((affected_players, affected_mobs)),
                    _ => None,
                });
                assert_eq!(
                    flare.is_some(),
                    distance <= 500,
                    "point={point} distance={distance}"
                );
                if let Some((affected_players, affected_mobs)) = flare {
                    let expected = if distance <= radius {
                        vec![PlayerId(1), PlayerId(2)]
                    } else {
                        Vec::new()
                    };
                    assert_eq!(affected_players, &expected);
                    assert!(affected_mobs.is_empty());
                }
                assert!(
                    !cast
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
                );
                let boss = &world.zones[&key].bosses[&-28];
                assert_eq!(
                    boss.skill_last_used_at_ms.get(&0).copied(),
                    (distance <= 500).then_some(101)
                );
                for target in world.zones[&key].players.values() {
                    assert_eq!(target.blinded_until_ms.is_some(), distance <= radius);
                    assert_eq!(target.combat.hp, 100);
                }
            }
        }
    }

    #[test]
    fn boss_solar_flare_blinds_players_and_pets_without_damage_or_immune_targets() {
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].skills = vec![WorldBossSkill {
            skill_id: 106,
            template_id: SkillTemplateId(6),
            point: 2,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 100,
            weight: 1,
            damage_percent: 100,
        }];
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        let mut immune = player(2);
        immune.activation_sets.solar_flare_immune = true;
        let mut pet_master = player(3);
        pet_master.position.x = 1_000;
        for participant in [player(1), immune, pet_master] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(3, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        cache_boss_target(
            &mut world,
            zone_key,
            -28,
            crate::boss_target::BossTargetKey::Player(PlayerId(1)),
            0,
        );
        let updates = world.advance_time(Duration::from_millis(101));
        assert!(updates.iter().any(|update| matches!(
            &update.event,
            WorldEvent::SolarFlare {
                caster_id: PlayerId(-28), skill_id: 106, duration_ms: 4_000,
                affected_players, affected_mobs, ..
            } if affected_players == &[PlayerId(-3), PlayerId(1)] && affected_mobs.is_empty()
        )));
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.hp, 100);
        assert!(!world.zones[&zone_key].players[&PlayerId(2)].is_blinded(100));
        assert!(
            world.zones[&zone_key].pets[&PlayerId(3)]
                .blinded_until_ms
                .is_some_and(|until| until == 4_101)
        );
        world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .bosses
            .get_mut(&-28)
            .unwrap()
            .state = BossState::Waiting;
        assert!(
            !world
                .advance_time(Duration::from_millis(4_000))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 40, .. }
                ))
        );
        let expired = world.advance_time(Duration::from_millis(1));
        for player_id in [PlayerId(-3), PlayerId(1)] {
            assert!(expired.iter().any(|update| matches!(
                update.event, WorldEvent::EffectRemoved { player_id: target, effect_id: 40, .. }
                    if target == player_id
            )));
        }
    }

    #[test]
    fn player_hypnosis_stuns_boss_and_hostile_pet_without_damage() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(22),
                skill_id: 142,
                point: 1,
                skill_type: 1,
                damage_percent: 500,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(22));
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        for participant in [caster, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();

        let pet_cast = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert!(pet_cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(1),
                player_id: PlayerId(-2),
                effect_id: 41,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].combat.hp, 100);
        assert_eq!(
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .pet_attack_mob(PlayerId(2), 0, 0),
            Err(WorldError::PlayerStunned)
        );

        world.now_ms = 1_000;
        let boss_cast = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(boss_cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(1),
                player_id: PlayerId(-28),
                effect_id: 41,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].bosses[&-28].hp, 10);
        assert!(
            !world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .update_bosses(1_000, &mut Vec::new(), true, &mut world.random)
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::BossPlayerDamaged { boss_id: -28, .. }
                ))
        );
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap();
        for (target_id, duration_ms) in [(PlayerId(-2), 4_000), (PlayerId(-28), 5_000)] {
            assert!(visible.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied {
                    caster_id: PlayerId(1), player_id, effect_id: 41,
                    duration_ms: remaining, ..
                } if player_id == target_id && remaining == duration_ms
            )));
        }
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(6_000);
        assert!(boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 41,
                ..
            }
        )));
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-28),
                effect_id: 41,
                ..
            }
        )));
        assert_eq!(
            world.zones[&zone_key].bosses[&-28].sleep_caster_id,
            Some(PlayerId(1))
        );
        let cleared = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(6_001);
        assert!(!cleared.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-2),
                effect_id: 41,
                ..
            }
        )));
        assert!(cleared.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(-28),
                effect_id: 41,
                ..
            }
        )));
        assert_eq!(
            world.zones[&zone_key].pets[&PlayerId(2)].sleep_caster_id,
            None
        );
        assert_eq!(world.zones[&zone_key].bosses[&-28].sleep_caster_id, None);
    }

    #[test]
    fn player_hold_locks_targets_and_releases_on_recast_or_expiry() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(23),
                skill_id: 143,
                point: 1,
                skill_type: 1,
                damage_percent: 500,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(23));
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        for participant in [caster, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();

        let cast = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(1),
                player_id: PlayerId(2),
                effect_id: 32,
                duration_ms: 5_000,
                ..
            }
        )));
        assert!(
            !cast
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(2)].combat.hp, 100);
        assert_eq!(
            world.execute(WorldCommand::Move {
                player_id: PlayerId(2),
                position: Position { x: 10, y: 0 },
            }),
            Err(WorldError::PlayerStunned)
        );

        world.now_ms = 600;
        let recast = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        assert!(recast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 32,
                ..
            }
        )));
        assert!(!world.zones[&zone_key].players[&PlayerId(2)].is_blinded(600));
        assert_eq!(world.zones[&zone_key].bosses[&-28].hp, 10);
        assert_eq!(
            world.zones[&zone_key].bosses[&-28].held_by,
            Some(PlayerId(1))
        );

        world.now_ms = 1_200;
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        assert_eq!(world.zones[&zone_key].bosses[&-28].held_by, None);
        assert_eq!(
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .pet_attack_mob(PlayerId(2), 0, 1_200),
            Err(WorldError::PlayerStunned)
        );

        world.now_ms = 1_800;
        let mob_cast = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(mob_cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobEffectApplied {
                caster_id: PlayerId(1),
                mob_index: 0,
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].held_by, None);
        assert_eq!(world.zones[&zone_key].mobs[0].hp, 1_000);
        assert!(world.zones[&zone_key].mob_is_blinded(0, 6_799));
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(6_800);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobEffectRemoved {
                mob_index: 0,
                effect_id: 32,
                ..
            }
        )));
        assert!(world.zones[&zone_key].mob_is_blinded(0, 6_800));
        let expired = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(6_801);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobEffectRemoved {
                mob_index: 0,
                effect_id: 32,
                ..
            }
        )));
        assert!(!world.zones[&zone_key].mob_is_blinded(0, 6_801));
    }

    #[test]
    fn player_hold_invalid_target_preserves_mana_and_cooldown() {
        let mut caster = player(1);
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(23),
                skill_id: 143,
                point: 7,
                skill_type: 1,
                damage_percent: 500,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(23));
        let mut far_mob = mob(0, 1_000);
        far_mob.position.x = 1_000;
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![far_mob]))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: caster,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        assert_eq!(
            world.execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            }),
            Err(WorldError::TargetOutOfRange)
        );
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.mp, 100);
        world.zones.get_mut(&zone_key).unwrap().mobs[0].position.x = 10;
        let cast = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobEffectApplied {
                mob_index: 0,
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.mp, 90);
        assert_eq!(
            world.zones[&zone_key].mob_ai[&0].held_until_ms,
            Some(35_000)
        );
    }

    #[test]
    fn player_hold_breaks_when_caster_attacks_or_target_leaves() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = fighter(1, 10);
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(23),
                skill_id: 143,
                point: 1,
                skill_type: 1,
                damage_percent: 0,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(23));
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        for participant in [caster, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        let hold = || WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        };
        world.execute(hold()).unwrap();
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(0),
            })
            .unwrap();
        let follow_up = world.execute(hold()).unwrap();
        assert!(follow_up.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(2)].held_by, None);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(23),
            })
            .unwrap();
        world.execute(hold()).unwrap();
        let left = world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(2),
            })
            .unwrap();
        assert!(left.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 32,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.mp, 97);
    }

    #[test]
    fn chocolate_changes_appearance_without_damage_and_restores_after_thirty_seconds() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(18),
                skill_id: 118,
                point: 7,
                skill_type: 1,
                damage_percent: 500,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(18));
        let mut victim = player(2);
        victim.original_head = Some(10);
        victim.original_body = Some(11);
        victim.original_leg = Some(12);
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        for participant in [caster, victim] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();

        let mob_cast = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(mob_cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: Some(4133),
                ..
            }
        )));
        assert!(
            !mob_cast
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        assert_eq!(world.zones[&zone_key].mobs[0].hp, 1_000);

        world.now_ms = 1_000;
        let cast = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 412,
                body: 413,
                leg: 414,
                ..
            }
        )));
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerItemTimerChanged {
                player_id: PlayerId(2),
                icon_id: 4133,
                duration_ms: 30_000,
                ..
            }
        )));
        assert_eq!(world.zones[&zone_key].players[&PlayerId(2)].combat.hp, 100);
        assert!(
            world
                .execute(WorldCommand::Move {
                    player_id: PlayerId(2),
                    position: Position { x: 5, y: 0 }
                })
                .is_ok()
        );

        world.now_ms = 2_000;
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-2),
            })
            .unwrap();
        world.now_ms = 3_000;
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(3),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        let visible = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(3),
            })
            .unwrap();
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: Some(4133),
                ..
            }
        )));
        assert!(visible.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 412,
                ..
            }
        )));

        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(30_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
        let expired_mob = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(30_001);
        assert!(expired_mob.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(31_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                ..
            }
        )));
        let expired_player = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(31_001);
        assert!(expired_player.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 10,
                body: 11,
                leg: 12,
                ..
            }
        )));
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(32_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(-2),
                ..
            }
        )));
        let expired_pet = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(32_001);
        assert!(expired_pet.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(-2),
                ..
            }
        )));
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(33_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(-28),
                ..
            }
        )));
        let expired_boss = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(33_001);
        assert!(expired_boss.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(-28),
                ..
            }
        )));
    }

    #[test]
    fn whistle_buffs_same_flag_non_namek_and_expires_without_stacking() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(21),
                skill_id: 135,
                point: 1,
                skill_type: 3,
                damage_percent: 40,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(21));
        let mut namek = player(3);
        namek.gender = Gender::Namek;
        let mut enemy = player(4);
        enemy.targeting.flag = 1;
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        for participant in [caster, player(2), namek, enemy] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: MapId(0),
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        let command = || WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(21),
            status: 0,
            target_id: None,
            aim: None,
            combat_state: PlayerCombatStateUpdate {
                effects: PlayerCombatEffects::default(),
                stamina: 1_000,
                technique: TechniqueBonuses::default(),
                core: TechniqueCore::default(),
                activation_sets: ActivationSetBonuses::default(),
            },
        };
        let cast = world.execute(command()).unwrap();
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(2),
                effect_id: 39,
                duration_ms: 30_000,
                ..
            }
        )));
        assert!(
            !cast
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
        );
        for target_id in [PlayerId(1), PlayerId(2)] {
            let target = &world.zones[&zone_key].players[&target_id];
            assert_eq!((target.combat.hp, target.combat.max_hp), (140, 140));
        }
        assert_eq!(world.zones[&zone_key].players[&PlayerId(3)].combat.hp, 10);
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(3)].combat.max_hp,
            100
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(4)].combat.hp, 100);
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].combat.max_hp, 140);
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.mp, 90);

        let mut updated_combat = world.zones[&zone_key].players[&PlayerId(2)].combat.clone();
        updated_combat.max_hp = 141;
        updated_combat.hp = 100;
        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(2),
                combat: updated_combat,
            })
            .unwrap();
        let mut pet_sync = world.zones[&zone_key].pets[&PlayerId(2)].sync_state();
        pet_sync.combat.max_hp = 101;
        pet_sync.combat.hp = 100;
        world
            .execute(WorldCommand::SyncPet {
                master_id: PlayerId(2),
                sync: pet_sync,
            })
            .unwrap();
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(2)].whistle_base_max_hp,
            Some(101)
        );
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].combat.max_hp, 141);
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].combat.hp, 140);
        assert!(cast.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetVitalsChanged {
                master_id: PlayerId(2),
                hp: 140,
                ..
            }
        )));

        world.now_ms = 1_000;
        world.execute(command()).unwrap();
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(2)].combat.max_hp,
            141
        );
        assert_eq!(world.zones[&zone_key].players[&PlayerId(1)].combat.mp, 80);
        let still_active = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(30_000);
        assert!(!still_active.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 39,
                ..
            }
        )));
        let boundary = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(31_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 39,
                ..
            }
        )));
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(2)].combat.max_hp,
            141
        );
        let expired = world
            .zones
            .get_mut(&zone_key)
            .unwrap()
            .update_skill_effects(31_001);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 39,
                ..
            }
        )));
        assert_eq!(
            world.zones[&zone_key].players[&PlayerId(2)].combat.max_hp,
            101
        );
        assert_eq!(world.zones[&zone_key].pets[&PlayerId(2)].combat.max_hp, 101);
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetVitalsChanged {
                master_id: PlayerId(2),
                hp: 101,
                ..
            }
        )));
    }

    #[test]
    fn monkey_and_whistle_restore_stats_in_either_expiration_order() {
        let zone_key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        for whistle_first in [true, false] {
            let mut caster = player(1);
            caster.combat.max_hp = 101;
            caster.combat.hp = 101;
            caster.combat.attack = 101;
            for (template, skill_type) in [(13, 3), (21, 3)] {
                caster.learn_skill(ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(template),
                        skill_id: template,
                        point: 1,
                        skill_type,
                        damage_percent: 40,
                        mana_use: 1,
                        mana_use_type: ManaUseType::Fixed,
                        cooldown_ms: 0,
                    },
                    None,
                ));
            }
            let mut world = World::new();
            world
                .add_zone(Zone::new(zone_key.map_id, zone_key.zone_id))
                .unwrap();
            world
                .execute(WorldCommand::Join {
                    player: caster,
                    map_id: zone_key.map_id,
                    preferred_zone: Some(zone_key.zone_id),
                })
                .unwrap();
            let cast = |world: &mut World, template| {
                world
                    .execute(WorldCommand::ExecuteSkillNotFocus {
                        player_id: PlayerId(1),
                        template_id: SkillTemplateId(template),
                        status: 0,
                        target_id: None,
                        aim: None,
                        combat_state: PlayerCombatStateUpdate {
                            effects: PlayerCombatEffects::default(),
                            stamina: 1_000,
                            technique: TechniqueBonuses::default(),
                            core: TechniqueCore::default(),
                            activation_sets: ActivationSetBonuses::default(),
                        },
                    })
                    .unwrap();
                if template == 13 {
                    let prepared = world.advance_time(Duration::from_millis(1_501));
                    assert!(prepared.iter().any(|update| matches!(
                        update.event,
                        WorldEvent::MonkeyTransformed { .. }
                    )));
                }
            };
            cast(&mut world, if whistle_first { 21 } else { 13 });
            world.now_ms = if whistle_first { 1_000 } else { 45_000 };
            cast(&mut world, if whistle_first { 13 } else { 21 });
            let player = &world.zones[&zone_key].players[&PlayerId(1)];
            assert_eq!(player.combat.max_hp, 197);
            assert_eq!(player.combat.attack, 105);
            assert_eq!(player.whistle_base_max_hp, Some(141));

            let mut updated_combat = player.combat.clone();
            updated_combat.max_hp = 201;
            updated_combat.attack = 107;
            world
                .execute(WorldCommand::UpdateCombat {
                    player_id: PlayerId(1),
                    combat: updated_combat,
                })
                .unwrap();

            let first_expiry = if whistle_first { 30_000 } else { 61_501 };
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .update_skill_effects(first_expiry);
            assert_eq!(
                world.zones[&zone_key].players[&PlayerId(1)].combat.max_hp,
                201
            );
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .update_skill_effects(first_expiry + 1);
            let player = &world.zones[&zone_key].players[&PlayerId(1)];
            assert_eq!(player.combat.max_hp, 144);
            assert_eq!(player.combat.attack, if whistle_first { 107 } else { 103 });

            let last_expiry = if whistle_first { 62_501 } else { 75_000 };
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .update_skill_effects(last_expiry);
            assert_eq!(
                world.zones[&zone_key].players[&PlayerId(1)].combat.max_hp,
                144
            );
            world
                .zones
                .get_mut(&zone_key)
                .unwrap()
                .update_skill_effects(last_expiry + 1);
            let player = &world.zones[&zone_key].players[&PlayerId(1)];
            assert_eq!(player.combat.max_hp, 103);
            assert_eq!(player.combat.attack, 103);
            assert_eq!(player.whistle_base_max_hp, None);
            assert_eq!(player.monkey_base_max_hp, None);
        }
    }

    #[test]
    fn whistle_in_offline_map_only_buffs_caster_even_for_namek() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.gender = Gender::Namek;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(21),
                skill_id: 135,
                point: 1,
                skill_type: 3,
                damage_percent: 40,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(21));
        let mut zone = Zone::new(key.map_id, key.zone_id);
        zone.map_type = 1;
        let mut world = World::new();
        world.add_zone(zone).unwrap();
        for participant in [caster, player(2)] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(2, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(21),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::default(),
                    activation_sets: ActivationSetBonuses::default(),
                },
            })
            .unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.max_hp, 140);
        assert_eq!(world.zones[&key].players[&PlayerId(2)].combat.max_hp, 100);
        assert_eq!(world.zones[&key].pets[&PlayerId(2)].combat.max_hp, 100);
    }

    #[test]
    fn mafuba_selects_limited_players_then_seals_and_drains_after_animation() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.combat.hp = 1_000;
        caster.combat.max_hp = 1_000;
        caster.combat.mp = 1_000;
        caster.combat.max_mp = 1_000;
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(26),
                skill_id: 169,
                point: 4,
                skill_type: 4,
                damage_percent: 550,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(26));
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
        for mut participant in [caster, player(2), player(3), player(4)] {
            participant.combat.hp = 1_000;
            participant.combat.max_hp = 1_000;
            if participant.id == PlayerId(2) {
                participant.original_head = Some(10);
                participant.original_body = Some(11);
                participant.original_leg = Some(12);
            }
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }
        let command = |status| WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(26),
            status,
            target_id: None,
            aim: Some(SpecialSkillAim {
                dir: 1,
                ..SpecialSkillAim::default()
            }),
            combat_state: PlayerCombatStateUpdate {
                effects: PlayerCombatEffects::default(),
                stamina: 1_000,
                technique: TechniqueBonuses::default(),
                core: TechniqueCore::default(),
                activation_sets: ActivationSetBonuses::default(),
            },
        };
        world.execute(command(20)).unwrap();
        world.now_ms = 2_000;
        let fired = world.execute(command(21)).unwrap();
        assert!(fired.updates.iter().any(|update| matches!(&update.event,
            WorldEvent::SpecialSkillFired { targets, duration_ms: 5_000, .. }
                if targets == &vec![WorldSkillTarget::Player(PlayerId(2)), WorldSkillTarget::Player(PlayerId(3))]
        )));
        assert!(!fired.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobDamaged { .. } | WorldEvent::PlayerDamaged { .. }
        )));
        assert_eq!(world.zones[&key].players[&PlayerId(2)].combat.hp, 1_000);
        assert!(
            world
                .zones
                .get_mut(&key)
                .unwrap()
                .update_mafuba(5_499)
                .is_empty()
        );
        let sealed = world.zones.get_mut(&key).unwrap().update_mafuba(5_500);
        assert!(sealed.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 1221,
                body: 1222,
                leg: 1223,
                ..
            }
        )));
        assert!(sealed.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerItemTimerChanged {
                player_id: PlayerId(2),
                icon_id: 11175,
                duration_ms: 11_000,
                ..
            }
        )));
        assert!(world.zones[&key].players[&PlayerId(2)].is_blinded(5_500));
        world.now_ms = 5_500;
        let late_join = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(4),
            })
            .unwrap();
        assert!(late_join.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 1221,
                ..
            }
        )));
        let ticks = world.zones.get_mut(&key).unwrap().update_mafuba(6_000);
        assert!(ticks.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage: 40,
                hp_remaining: 960,
                ..
            }
        )));
        world.now_ms = 6_000;
        world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(1),
                zone_id: ZoneId(1),
            })
            .unwrap();
        let mut caster_combat = world.zones[&ZoneKey {
            map_id: key.map_id,
            zone_id: ZoneId(1),
        }]
            .players[&PlayerId(1)]
            .combat
            .clone();
        caster_combat.max_hp = 2_000;
        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat: caster_combat,
            })
            .unwrap();
        let cross_zone_tick = world.advance_time(Duration::from_millis(500));
        assert!(cross_zone_tick.iter().any(|update| matches!(
            update.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage: 80,
                hp_remaining: 880,
                ..
            }
        )));
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .chocolate_until_ms = Some(6_000);
        let boundary = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(6_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                ..
            }
        )));
        let chocolate_ended = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(6_001);
        assert!(chocolate_ended.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 1221,
                ..
            }
        )));
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .chocolate_until_ms = Some(18_000);
        assert_eq!(world.zones[&key].players[&PlayerId(4)].combat.hp, 1_000);
        assert_eq!(world.zones[&key].mobs[0].hp, 1_000);
        let ended = world.zones.get_mut(&key).unwrap().update_mafuba(16_500);
        assert!(ended.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 412,
                body: 413,
                leg: 414,
                ..
            }
        )));
        assert!(!world.zones[&key].players[&PlayerId(2)].is_blinded(16_500));
        let boundary = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(18_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                ..
            }
        )));
        let reverted = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(18_001);
        assert!(reverted.iter().any(|update| matches!(
            update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2),
                head: 10,
                body: 11,
                leg: 12,
                ..
            }
        )));
    }

    #[test]
    fn mafuba_seal_follows_target_to_new_zone_and_ends_on_death() {
        let first = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let second = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(1),
        };
        let third = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.combat.max_hp = 1_000;
        caster.combat.hp = 1_000;
        caster.targeting.pk_type = PK_ALL;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(26),
                skill_id: 166,
                point: 1,
                skill_type: 4,
                damage_percent: 550,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        let mut target = player(2);
        target.combat.max_hp = 1_000;
        target.combat.hp = 1_000;
        target.original_head = Some(10);
        target.original_body = Some(11);
        target.original_leg = Some(12);
        let mut world = World::new();
        world
            .add_zone(Zone::new(first.map_id, first.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(second.map_id, second.zone_id))
            .unwrap();
        world
            .add_zone(Zone::new(third.map_id, third.zone_id))
            .unwrap();
        for participant in [caster, target] {
            world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id: first.map_id,
                    preferred_zone: Some(first.zone_id),
                })
                .unwrap();
        }
        let cast = |status| WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(26),
            status,
            target_id: None,
            aim: None,
            combat_state: PlayerCombatStateUpdate {
                effects: PlayerCombatEffects::default(),
                stamina: 1_000,
                technique: TechniqueBonuses::default(),
                core: TechniqueCore::default(),
                activation_sets: ActivationSetBonuses::default(),
            },
        };
        world.execute(cast(20)).unwrap();
        world.now_ms = 2_000;
        world.execute(cast(21)).unwrap();
        world.zones.get_mut(&first).unwrap().update_mafuba(5_500);
        world.now_ms = 5_500;
        world
            .execute(WorldCommand::ChangeZone {
                player_id: PlayerId(2),
                zone_id: second.zone_id,
            })
            .unwrap();
        assert_eq!(world.location_of(PlayerId(2)), Some(second));
        assert!(world.zones[&second].players[&PlayerId(2)].is_blinded(5_500));
        let tick = world.advance_time(Duration::from_millis(500));
        assert!(tick.iter().any(|update| matches!(update.event,
            WorldEvent::PlayerDamaged { target_id: PlayerId(2), zone, damage: 10, hp_remaining: 990, .. }
                if zone == second
        )));
        world
            .execute(WorldCommand::ChangeMap {
                player_id: PlayerId(2),
                map_id: third.map_id,
                position: Position::default(),
                preferred_zone: Some(third.zone_id),
            })
            .unwrap();
        assert_eq!(world.location_of(PlayerId(2)), Some(third));
        assert!(world.zones[&third].players[&PlayerId(2)].is_blinded(6_000));
        world
            .execute(WorldCommand::ForcePlayerDeath {
                player_id: PlayerId(2),
            })
            .unwrap();
        let ended = world.advance_time(Duration::from_millis(500));
        assert!(ended.iter().any(|update| matches!(update.event,
            WorldEvent::CharacterAppearanceChanged {
                player_id: PlayerId(2), zone, head: 10, body: 11, leg: 12,
            } if zone == third
        )));
        assert!(
            world.zones[&third].players[&PlayerId(2)]
                .mafuba_seal
                .is_none()
        );
    }

    #[test]
    fn mafuba_seals_mob_without_instant_damage_and_rice_cooker_doubles_duration() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut caster = player(1);
        caster.combat.hp = 1_000;
        caster.combat.max_hp = 1_000;
        caster.combat.mp = 1_000;
        caster.combat.max_mp = 1_000;
        caster.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(26),
                skill_id: 166,
                point: 1,
                skill_type: 4,
                damage_percent: 550,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        caster.selected_skill = Some(SkillTemplateId(26));
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1_000)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: caster,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let command = |status| WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(26),
            status,
            target_id: None,
            aim: None,
            combat_state: PlayerCombatStateUpdate {
                effects: PlayerCombatEffects::default().with_rice_cooker(true),
                stamina: 1_000,
                technique: TechniqueBonuses::default(),
                core: TechniqueCore::default(),
                activation_sets: ActivationSetBonuses::default(),
            },
        };
        world.execute(command(20)).unwrap();
        world.now_ms = 2_000;
        let fired = world.execute(command(21)).unwrap();
        assert!(fired.updates.iter().any(|update| matches!(&update.event,
            WorldEvent::SpecialSkillFired { type_item: 2, targets, .. }
                if targets == &vec![WorldSkillTarget::Mob(0)]
        )));
        assert_eq!(world.zones[&key].mobs[0].hp, 1_000);
        let sealed = world.zones.get_mut(&key).unwrap().update_mafuba(5_500);
        assert!(sealed.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: Some(11166),
                ..
            }
        )));
        assert!(sealed.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobInjured {
                mob_index: 0,
                damage: 10,
                hp_remaining: 990,
                ..
            }
        )));
        assert!(
            !sealed
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        assert_eq!(world.zones[&key].mob_ai[&0].mafuba_last_tick_ms, 5_500);
        assert_eq!(
            world.zones[&key].mob_ai[&0].mafuba_seal.unwrap().until_ms,
            16_500
        );
        assert!(world.zones[&key].mob_is_blinded(0, 5_500));
        world.now_ms = 5_500;
        let late_join = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert!(late_join.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: Some(11166),
                ..
            }
        )));
        let tick = world.zones.get_mut(&key).unwrap().update_mafuba(6_000);
        assert!(tick.is_empty());
        assert_eq!(world.zones[&key].mobs[0].hp, 990);
        let mut updated_caster = world.zones[&key].players[&PlayerId(1)].combat.clone();
        updated_caster.max_hp = 2_000;
        world
            .execute(WorldCommand::UpdateCombat {
                player_id: PlayerId(1),
                combat: updated_caster,
            })
            .unwrap();
        let next_tick = world.zones.get_mut(&key).unwrap().update_mafuba(6_500);
        assert!(next_tick.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobInjured {
                mob_index: 0,
                damage: 20,
                hp_remaining: 970,
                ..
            }
        )));
        assert_eq!(next_tick.len(), 1);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .mob_ai
            .get_mut(&0)
            .unwrap()
            .chocolate_until_ms = Some(6_000);
        let boundary = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(6_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged { mob_index: 0, .. }
        )));
        let chocolate_ended = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(6_001);
        assert!(chocolate_ended.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .mob_ai
            .get_mut(&0)
            .unwrap()
            .chocolate_until_ms = Some(30_000);
        let boundary = world.zones.get_mut(&key).unwrap().update_mafuba(16_500);
        assert!(
            !boundary
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobBodyChanged { .. }))
        );
        assert!(boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobInjured {
                mob_index: 0,
                damage: 20,
                hp_remaining: 950,
                ..
            }
        )));
        assert!(world.zones[&key].mob_ai[&0].mafuba_seal.is_some());
        let ended = world.zones.get_mut(&key).unwrap().update_mafuba(16_501);
        assert!(ended.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
        assert_eq!(ended.len(), 1);
        assert!(world.zones[&key].mob_ai[&0].mafuba_seal.is_none());
        assert_eq!(world.zones[&key].mob_ai[&0].mafuba_last_tick_ms, 16_500);
        assert!(!world.zones[&key].mob_is_blinded(0, 16_501));
        let boundary = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(30_000);
        assert!(!boundary.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
        let reverted = world
            .zones
            .get_mut(&key)
            .unwrap()
            .update_skill_effects(30_001);
        assert!(reverted.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobBodyChanged {
                mob_index: 0,
                icon_id: None,
                ..
            }
        )));
    }

    #[test]
    fn mafuba_can_seal_enemy_pet_or_boss_without_immediate_damage() {
        for seal_pet in [true, false] {
            let key = ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            };
            let mut caster = player(1);
            caster.combat.hp = 1_000;
            caster.combat.max_hp = 1_000;
            caster.combat.mp = 1_000;
            caster.combat.max_mp = 1_000;
            caster.learn_skill(ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(26),
                    skill_id: 166,
                    point: 1,
                    skill_type: 4,
                    damage_percent: 550,
                    mana_use: 10,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms: 0,
                },
                None,
            ));
            caster.selected_skill = Some(SkillTemplateId(26));
            let mut world = World::new();
            world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
            world
                .execute(WorldCommand::Join {
                    player: caster,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
            if seal_pet {
                let mut owner = player(2);
                owner.position.x = 300;
                owner.targeting.pk_type = PK_ALL;
                world
                    .execute(WorldCommand::Join {
                        player: owner,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
                let mut target_pet = pet(2, PetStatus::Attack, Position::default());
                target_pet.combat.hp = 1_000;
                target_pet.combat.max_hp = 1_000;
                world
                    .execute(WorldCommand::RegisterPet { pet: target_pet })
                    .unwrap();
            } else {
                let mut definition = boss_definition(-28);
                definition.phases[0].max_hp = 1_000;
                world
                    .execute(WorldCommand::RegisterBoss { definition })
                    .unwrap();
                world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: -28,
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                        position: Some(Position::default()),
                    })
                    .unwrap();
            }
            let command = |status| WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(26),
                status,
                target_id: None,
                aim: None,
                combat_state: PlayerCombatStateUpdate {
                    effects: PlayerCombatEffects::default(),
                    stamina: 1_000,
                    technique: TechniqueBonuses::default(),
                    core: TechniqueCore::default(),
                    activation_sets: ActivationSetBonuses::default(),
                },
            };
            world.execute(command(20)).unwrap();
            world.now_ms = 2_000;
            let fired = world.execute(command(21)).unwrap();
            let expected = if seal_pet {
                WorldSkillTarget::Pet(PlayerId(2))
            } else {
                WorldSkillTarget::Boss(-28)
            };
            assert!(fired.updates.iter().any(|update| matches!(&update.event,
                WorldEvent::SpecialSkillFired { targets, .. } if targets == &vec![expected]
            )));
            if seal_pet {
                assert_eq!(world.zones[&key].pets[&PlayerId(2)].combat.hp, 1_000);
            } else {
                assert_eq!(world.zones[&key].bosses[&-28].hp, 1_000);
            }
            world.zones.get_mut(&key).unwrap().update_mafuba(5_500);
            if seal_pet {
                assert!(world.zones[&key].pets[&PlayerId(2)].mafuba_seal.is_some());
                let mut sync = world.zones[&key].pets[&PlayerId(2)].sync_state();
                sync.body = 77;
                let response = world
                    .execute(WorldCommand::SyncPet {
                        master_id: PlayerId(2),
                        sync,
                    })
                    .unwrap();
                assert!(response.updates.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PetAppearanceChanged { body: 1222, .. }
                )));
            } else {
                assert!(world.zones[&key].bosses[&-28].mafuba_seal.is_some());
            }
            world.zones.get_mut(&key).unwrap().update_mafuba(6_000);
            if seal_pet {
                assert_eq!(world.zones[&key].pets[&PlayerId(2)].combat.hp, 990);
            } else {
                assert_eq!(world.zones[&key].bosses[&-28].hp, 990);
            }
        }
    }

    #[test]
    fn boss_tick_attacks_a_live_player_and_marks_retaliation() {
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 1_000;
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        world
            .execute(WorldCommand::Join {
                player: player(1),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(100));

        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::BossPlayerDamaged {
                boss_id: -28,
                target_id: PlayerId(1),
                damage: 10,
                hp_remaining: 90,
                ..
            }
        )));
        assert!(
            world.zones[&ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            }]
                .players[&PlayerId(1)]
                .targeting
                .temporary_enemies
                .contains(&PlayerId(-28))
        );
    }

    #[test]
    fn attacking_master_allows_the_pet_to_retaliate_against_boss() {
        let mut definition = boss_definition(-28);
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 1_000;
        definition.phases[0].skill_id = -1;
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        world
            .execute(WorldCommand::Join {
                player: fighter(1, 10),
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterPet {
                pet: pet(1, PetStatus::Attack, Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
                position: Some(Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-28),
            })
            .unwrap();

        let updates = world.advance_time(Duration::from_millis(500));

        assert!(updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::PetBossDamaged {
                master_id: PlayerId(1),
                pet_id: PlayerId(-1),
                boss_id: -28,
                skill_template_id: SkillTemplateId(0),
                pet_mp: 99,
                ..
            }
        )));
    }

    #[test]
    fn invalid_boss_registration_and_spawn_leave_world_unchanged() {
        let mut world = World::new();
        world.add_zone(Zone::new(MapId(0), ZoneId(0))).unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        let mut invalid = boss_definition(-28);
        invalid.phases[0].map_id = MapId(99);
        assert_eq!(
            world.execute(WorldCommand::RegisterBoss {
                definition: invalid,
            }),
            Err(WorldError::ZoneNotFound)
        );
        assert_eq!(world.registered_boss_count(), 0);
        assert_eq!(world.boss_count(), 0);

        world
            .execute(WorldCommand::RegisterBoss {
                definition: boss_definition(-28),
            })
            .unwrap();
        assert_eq!(
            world.execute(WorldCommand::SpawnBoss {
                boss_id: -28,
                map_id: MapId(1),
                preferred_zone: Some(ZoneId(0)),
                position: None,
            }),
            Err(WorldError::BossMapMismatch {
                boss_id: -28,
                expected: MapId(0),
                actual: MapId(1),
            })
        );
        assert_eq!(world.boss_count(), 0);
    }

    #[test]
    fn broly_activation_set_reduces_incoming_damage_by_eighty_percent() {
        let mut victim = player(1);
        victim.combat.hp = 100_000;
        victim.combat.defense = 0;
        victim.activation_sets.damage_reduction_percent = 80;

        // Deal 10,000 damage
        let res = injure_world_player(&mut victim, 10_000, true, MapId(0), 0, 1_000, 999).unwrap();

        // 80% reduction: 10,000 * (100 - 80)% = 2,000 damage taken
        assert_eq!(res.damage, 2_000);
        assert_eq!(res.hp_remaining, 98_000);
    }

    #[test]
    fn frieza_activation_set_reduces_skill_cooldown_by_eighty_percent() {
        let mut p = player(1);
        p.activation_sets.frieza_cooldown_reduction_percent = 80;

        let skill = ActiveSkill::new(
            SkillSpec {
                skill_id: 1,
                template_id: SkillTemplateId(1), // Kamejoko
                skill_type: 1,
                point: 7,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: nro_domain::ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            Some(1_000),
        );

        // Standard cooldown is 1000ms, with 80% reduction effective cooldown is 200ms
        // At 1100ms (100ms elapsed): not ready
        assert!(ensure_player_skill_ready(&p, &skill, 1_100).is_err());
        // At 1250ms (250ms elapsed >= 200ms): ready!
        assert!(ensure_player_skill_ready(&p, &skill, 1_250).is_ok());
    }

    #[test]
    fn test_zone_drop_item_id_wraps_around_and_avoids_collision() {
        use crate::model::MapItemOwnership;
        use crate::zone::Zone;
        use nro_domain::{ItemTemplateId, MapId, Position, ZoneId};

        let mut zone = Zone::new(MapId(1), ZoneId(0));
        let template = item_template(18, 0);

        // Set next_item_id near i16::MAX
        zone.next_item_id = i16::MAX as i32 - 1; // 32766
        let it1 = zone.insert_map_item(
            &template,
            1,
            Position { x: 10, y: 10 },
            MapItemOwnership::player(None),
            Vec::new(),
            1000,
        );
        assert_eq!(it1.id, 32766);

        let it2 = zone.insert_map_item(
            &template,
            1,
            Position { x: 10, y: 10 },
            MapItemOwnership::player(None),
            Vec::new(),
            1000,
        );
        assert_eq!(it2.id, 32767);

        // Next item must wrap around to 0
        let it3 = zone.insert_map_item(
            &template,
            1,
            Position { x: 10, y: 10 },
            MapItemOwnership::player(None),
            Vec::new(),
            1000,
        );
        assert_eq!(it3.id, 0);

        // Now test collision avoidance: if id 1 already exists, next drop picks 2
        zone.items.push(crate::model::MapItem {
            id: 1,
            template_id: ItemTemplateId(18),
            template_name: "Blocked".to_owned(),
            item_type: 0,
            quantity: 1,
            position: Position { x: 10, y: 10 },
            owner: None,
            clan_id: None,
            options: Vec::new(),
            created_at_ms: 1000,
        });
        zone.next_item_id = 1;
        let it4 = zone.insert_map_item(
            &template,
            1,
            Position { x: 10, y: 10 },
            MapItemOwnership::player(None),
            Vec::new(),
            1000,
        );
        assert_eq!(it4.id, 2);
    }

    #[test]
    fn kaioken_consumes_max_hp_and_rejects_when_insufficient() {
        let template_id = SkillTemplateId(9);
        let mut attacker = player(1);
        attacker.combat.hp = 100;
        attacker.combat.max_hp = 100;
        attacker.targeting.pk_type = PK_ALL;
        attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id,
                skill_id: 9,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        attacker.selected_skill = Some(template_id);

        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(
                key.map_id,
                key.zone_id,
                10,
                vec![mob(0, 1000)],
            ))
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();

        // 1st hit: 10% of 100 = 10 HP cost. HP becomes 90.
        let hit = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert!(
            hit.updates
                .iter()
                .any(|u| matches!(u.event, WorldEvent::MobDamaged { .. }))
        );
        assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 90);

        // Advance time to clear cooldown
        world.advance_time(std::time::Duration::from_millis(1000));

        // Reduce HP to 10. Next use requires 10 HP and should fail because hp <= cost
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .combat
            .hp = 10;
        let fail = world.execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        });
        assert!(matches!(
            fail,
            Err(WorldError::Combat(CombatError::InsufficientHp { .. }))
        ));
        let player = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        player.combat.max_hp = 199;
        player.combat.hp = 199;
        world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 189);
        world.advance_time(std::time::Duration::from_millis(1_000));
        let player = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        player.combat.max_hp = 99;
        player.combat.hp = 99;
        world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(world.zones[&key].players[&PlayerId(1)].combat.hp, 99);
        world.advance_time(std::time::Duration::from_millis(1_000));
        let player = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap();
        player.combat.max_hp = 3_000_000_000;
        player.combat.hp = 3_000_000_000;
        world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)].combat.hp,
            i64::from(i32::MAX)
        );
    }

    #[test]
    fn makankosappo_scales_with_max_mp_and_pierces_defense() {
        let template_id = SkillTemplateId(11);
        let mut attacker = player(1);
        attacker.combat.max_mp = 500;
        attacker.combat.mp = 500;
        attacker.combat.attack = 50;
        attacker.targeting.pk_type = PK_ALL;
        attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id,
                skill_id: 11,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 50,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 1_000,
            },
            None,
        ));
        attacker.selected_skill = Some(template_id);

        let mut target = player(2);
        target.combat.hp = 2000;
        target.combat.max_hp = 2000;
        target.combat.defense = 400; // 400 defense!
        target.targeting.pk_type = PK_ALL;

        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(key.map_id, key.zone_id, 10, vec![]))
            .unwrap();
        for p in [attacker, target] {
            world
                .execute(WorldCommand::Join {
                    player: p,
                    map_id: key.map_id,
                    preferred_zone: Some(key.zone_id),
                })
                .unwrap();
        }

        let _charge = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        assert!(
            _charge
                .updates
                .iter()
                .any(|u| matches!(u.event, WorldEvent::SkillCharging { .. }))
        );
        world.now_ms += 3_000;

        // Makankosappo deals damage based on max MP (500), and pierces defense (400 defense ignored!)
        let hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();

        let dmg = hit
            .updates
            .iter()
            .find_map(|u| match &u.event {
                WorldEvent::PlayerDamaged { damage, .. } => Some(*damage),
                _ => None,
            })
            .expect("PlayerDamaged event missing");

        // Damage is >= 400 because it ignored target's 400 defense
        assert!(dmg >= 450, "Expected piercing damage >= 450, got {dmg}");
    }

    #[test]
    fn broly_and_super_broly_limit_incoming_damage_to_one_percent_unless_piercing() {
        let mut attacker = fighter(1, 50_000);
        attacker.targeting.pk_type = PK_ALL;
        let phase = WorldBossPhase {
            name: "Broly".to_owned(),
            gender: 2,
            head: 291,
            body: 292,
            leg: 293,
            flag_bag: -1,
            aura: -1,
            effect_front: -1,
            flag: 0,
            attack: 100,
            max_hp: 100_000,
            max_mp: 100,
            defense: 0,
            map_id: MapId(0),
            candidate_map_ids: vec![MapId(0)],
            respawn_delay_ms: 1_000,
            lifetime_ms: None,
            skills: Vec::new(),
            skill_id: -1,
            attack_cooldown_ms: 100,
            start_chat: Vec::new(),
            middle_chat: Vec::new(),
            end_chat: Vec::new(),
            appear_type: WorldBossAppearType::Default,
            companion_ids: Vec::new(),
        };

        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(key.map_id, key.zone_id, 10, vec![]))
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: WorldBossDefinition {
                    id: -1,
                    canonical_id: Some(-1),
                    notify_disabled: false,
                    zone_01_spawn_disabled: false,
                    phases: vec![phase],
                },
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -1,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();

        let hit = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-1),
            })
            .unwrap();

        let dmg = hit
            .updates
            .iter()
            .find_map(|u| match &u.event {
                WorldEvent::BossDamaged { damage, .. } => Some(*damage),
                _ => None,
            })
            .unwrap();

        assert_eq!(
            dmg, 1_000,
            "Broly damage must be capped at 1% of max HP (1,000), got {dmg}"
        );
    }

    #[test]
    fn ginyu_force_sequential_spawns_combat_and_transitions() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(key.map_id, key.zone_id, 10, vec![]))
            .unwrap();

        let make_boss_def = |id: i32, name: &str, companions: Vec<i32>| WorldBossDefinition {
            id,
            canonical_id: Some(id),
            notify_disabled: false,
            zone_01_spawn_disabled: false,
            phases: vec![WorldBossPhase {
                name: name.to_owned(),
                gender: 2,
                head: 180,
                body: 181,
                leg: 182,
                flag_bag: -1,
                aura: -1,
                effect_front: -1,
                flag: 0,
                attack: 100,
                max_hp: 10_000,
                max_mp: 100,
                defense: 0,
                map_id: MapId(0),
                candidate_map_ids: vec![MapId(0)],
                respawn_delay_ms: 1_000,
                lifetime_ms: None,
                skills: Vec::new(),
                skill_id: -1,
                attack_cooldown_ms: 100,
                start_chat: Vec::new(),
                middle_chat: Vec::new(),
                end_chat: Vec::new(),
                appear_type: if companions.is_empty() {
                    WorldBossAppearType::AppearWithAnother
                } else {
                    WorldBossAppearType::Default
                },
                companion_ids: companions,
            }],
        };

        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-23, "Số 4", vec![]),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-24, "Số 3", vec![]),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-25, "Số 2", vec![]),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-26, "Số 1", vec![]),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-27, "Tiểu đội trưởng", vec![-25, -26, -24, -23]),
            })
            .unwrap();

        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -27,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position::default()),
            })
            .unwrap();

        let zone = &world.zones[&key];
        assert_eq!(
            zone.bosses.len(),
            5,
            "All 5 Ginyu Force members must be spawned together"
        );
        assert_eq!(
            zone.bosses[&-23].state,
            BossState::Active,
            "Số 4 must be Active initially"
        );
        assert_eq!(
            zone.bosses[&-24].state,
            BossState::Waiting,
            "Số 3 must be Waiting initially"
        );
        assert_eq!(
            zone.bosses[&-25].state,
            BossState::Waiting,
            "Số 2 must be Waiting initially"
        );
        assert_eq!(
            zone.bosses[&-26].state,
            BossState::Waiting,
            "Số 1 must be Waiting initially"
        );
        assert_eq!(
            zone.bosses[&-27].state,
            BossState::Waiting,
            "Tiểu đội trưởng must be Waiting initially"
        );

        let mut attacker = fighter(1, 50_000);
        attacker.targeting.pk_type = PK_ALL;
        attacker.position = Position { x: -60, y: 0 };
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();

        let fail_attack = world.execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-27),
        });
        assert!(matches!(fail_attack, Err(WorldError::BossWaitingTurn)));

        let kill_so4 = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-23),
            })
            .unwrap();
        assert!(kill_so4.updates.iter().any(|u| matches!(
            &u.event,
            WorldEvent::BossDamaged {
                boss_id: -23,
                died: true,
                ..
            }
        )));

        assert_eq!(
            world.zones[&key].bosses[&-24].state,
            BossState::Active,
            "Số 3 must wake up after Số 4 dies"
        );
        assert_eq!(world.zones[&key].bosses[&-25].state, BossState::Waiting);
        assert_eq!(world.zones[&key].bosses[&-27].state, BossState::Waiting);

        world.advance_time(Duration::from_millis(500));
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-24),
            })
            .unwrap();

        assert_eq!(
            world.zones[&key].bosses[&-25].state,
            BossState::Active,
            "Số 2 must wake up after Số 3 dies"
        );
        assert_eq!(
            world.zones[&key].bosses[&-26].state,
            BossState::Active,
            "Số 1 must wake up after Số 3 dies"
        );
        assert_eq!(
            world.zones[&key].bosses[&-27].state,
            BossState::Waiting,
            "Leader must still wait for pair"
        );

        world.advance_time(Duration::from_millis(500));
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-25),
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].bosses[&-27].state,
            BossState::Waiting,
            "Leader must still wait while Số 1 lives"
        );

        world.advance_time(Duration::from_millis(500));
        world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-26),
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].bosses[&-27].state,
            BossState::Active,
            "Leader must wake up after both Số 2 and Số 1 die"
        );

        world.advance_time(Duration::from_millis(500));
        let hit_leader = world.execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-27),
        });
        assert!(hit_leader.is_ok(), "Attacking active Leader must succeed");
    }

    #[test]
    fn android_19_and_dr_kore_absorb_ki_blast_and_heal() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(key.map_id, key.zone_id, 10, vec![]))
            .unwrap();

        let make_boss_def = |id: i32, name: &str, hp: i64| WorldBossDefinition {
            id,
            canonical_id: Some(id),
            notify_disabled: false,
            zone_01_spawn_disabled: false,
            phases: vec![WorldBossPhase {
                name: name.to_owned(),
                gender: 0,
                head: 249,
                body: 250,
                leg: 251,
                flag_bag: -1,
                aura: -1,
                effect_front: -1,
                flag: 0,
                attack: 100,
                max_hp: hp,
                max_mp: 100,
                defense: 0,
                map_id: MapId(0),
                candidate_map_ids: vec![MapId(0)],
                respawn_delay_ms: 1_000,
                lifetime_ms: None,
                skills: Vec::new(),
                skill_id: -1,
                attack_cooldown_ms: 100,
                start_chat: Vec::new(),
                middle_chat: Vec::new(),
                end_chat: Vec::new(),
                appear_type: WorldBossAppearType::Default,
                companion_ids: Vec::new(),
            }],
        };

        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-30, "Android 19", 100_000),
            })
            .unwrap();
        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -30,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position { x: 50, y: 0 }),
            })
            .unwrap();

        // Lower Android 19's HP to 50,000 so we can observe absorption
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-30)
            .unwrap()
            .hp = 50_000;

        // Player with Kamejoko (Skill 1)
        let mut blast_attacker = fighter(1, 1_000);
        blast_attacker.targeting.pk_type = PK_ALL;
        blast_attacker.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(1),
                skill_id: 1,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
        blast_attacker.selected_skill = Some(SkillTemplateId(1));
        world
            .execute(WorldCommand::Join {
                player: blast_attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();

        // 1. Attack Android 19 with Kamejoko:
        // Damage must be 0, and Android 19 must HEAL by 80% of damage!
        let hit_res = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-30),
            })
            .unwrap();

        let dmg = hit_res
            .updates
            .iter()
            .find_map(|u| match &u.event {
                WorldEvent::BossDamaged { damage, .. } => Some(*damage),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            dmg, 0,
            "Ki blast damage against Android 19 must be 0 (absorbed)"
        );

        let boss_hp = world.zones[&key].bosses[&-30].hp;
        assert!(
            boss_hp > 50_000,
            "Android 19 HP must increase after absorbing ki blast, was 50,000, now {boss_hp}"
        );
        assert!(hit_res.updates.iter().any(
            |u| matches!(&u.event, WorldEvent::BossChat { text, .. } if text.contains("Hấp thụ"))
        ));
        assert!(
            hit_res
                .updates
                .iter()
                .any(|u| matches!(&u.event, WorldEvent::BossVitalsChanged { boss_id: -30, .. }))
        );

        // 2. Attack with melee punch (Skill 0): damage is NOT absorbed!
        world.advance_time(Duration::from_millis(500));
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(0),
            })
            .unwrap();

        let hp_before_punch = world.zones[&key].bosses[&-30].hp;
        let punch_res = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-30),
            })
            .unwrap();

        let punch_dmg = punch_res
            .updates
            .iter()
            .find_map(|u| match &u.event {
                WorldEvent::BossDamaged { damage, .. } => Some(*damage),
                _ => None,
            })
            .unwrap();
        assert!(
            punch_dmg > 0,
            "Melee damage against Android 19 must deal positive damage, got {punch_dmg}"
        );
        assert_eq!(
            world.zones[&key].bosses[&-30].hp,
            hp_before_punch - punch_dmg
        );
    }

    #[test]
    fn android_groups_sequential_spawns_combat_and_transitions() {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world
            .add_zone(Zone::with_content(key.map_id, key.zone_id, 10, vec![]))
            .unwrap();

        let make_boss_def = |id: i32, name: &str, companions: Vec<i32>| WorldBossDefinition {
            id,
            canonical_id: Some(id),
            notify_disabled: false,
            zone_01_spawn_disabled: false,
            phases: vec![WorldBossPhase {
                name: name.to_owned(),
                gender: 0,
                head: 255,
                body: 256,
                leg: 257,
                flag_bag: -1,
                aura: -1,
                effect_front: -1,
                flag: 0,
                attack: 100,
                max_hp: 10_000,
                max_mp: 100,
                defense: 0,
                map_id: MapId(0),
                candidate_map_ids: vec![MapId(0)],
                respawn_delay_ms: 1_000,
                lifetime_ms: None,
                skills: Vec::new(),
                skill_id: -1,
                attack_cooldown_ms: 100,
                start_chat: Vec::new(),
                middle_chat: Vec::new(),
                end_chat: Vec::new(),
                appear_type: if companions.is_empty() {
                    WorldBossAppearType::AppearWithAnother
                } else {
                    WorldBossAppearType::Default
                },
                companion_ids: companions,
            }],
        };

        // Register Android 19 (-30) and Dr. Kore (-31)
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-30, "Android 19", vec![]),
            })
            .unwrap();
        world
            .execute(WorldCommand::RegisterBoss {
                definition: make_boss_def(-31, "Dr.Kôrê", vec![-30]),
            })
            .unwrap();

        world
            .execute(WorldCommand::SpawnBoss {
                boss_id: -31,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
                position: Some(Position { x: 0, y: 0 }),
            })
            .unwrap();

        // Verify initial state: Android 19 is Active, Dr. Kore is Waiting
        assert_eq!(world.zones[&key].bosses[&-30].state, BossState::Active);
        assert_eq!(world.zones[&key].bosses[&-31].state, BossState::Waiting);

        let mut attacker = fighter(1, 50_000);
        attacker.targeting.pk_type = PK_ALL;
        attacker.position = Position { x: -10, y: 0 };
        world
            .execute(WorldCommand::Join {
                player: attacker,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();

        // Attacking Dr. Kore (-31) while waiting is rejected
        let fail_attack = world.execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-31),
        });
        assert!(matches!(fail_attack, Err(WorldError::BossWaitingTurn)));

        // Killing Android 19 (-30) wakes up Dr. Kore (-31)
        let kill_19 = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-30),
            })
            .unwrap();
        assert!(kill_19.updates.iter().any(|u| matches!(
            &u.event,
            WorldEvent::BossDamaged {
                boss_id: -30,
                died: true,
                ..
            }
        )));

        assert_eq!(
            world.zones[&key].bosses[&-31].state,
            BossState::Active,
            "Dr. Kore must wake up after Android 19 dies"
        );

        // Attacking active Dr. Kore now succeeds
        world.advance_time(Duration::from_millis(500));
        let hit_kore = world.execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-31),
        });
        assert!(hit_kore.is_ok(), "Attacking active Dr. Kore must succeed");
    }

    include!("fusion_waiting_update_tests.rs");
    include!("pet_point_recovery_tests.rs");
    include!("broly_growth_tests.rs");
    include!("boss_notification_tests.rs");
    include!("pet_progression_mob_tests.rs");
    include!("solar_flare_humanoid_order_tests_v3.rs");
    include!("solar_flare_owner_own_pet_tests_v3.rs");
    include!("solar_flare_owner_mob_tests_v1.rs");
    include!("solar_flare_mob_effect_update_tests_v1.rs");
    include!("inactive_dead_mob_update_tests_v2.rs");
    include!("pet_master_defense_tests.rs");
    include!("revive_protection_tests.rs");
}
