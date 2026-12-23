fn broly_growth_world(boss_id: i32, max_hp: i64) -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
    world
        .execute(WorldCommand::Join {
            player: fighter(1, 100),
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    let mut definition = boss_definition(boss_id);
    definition.phases.truncate(1);
    let phase = &mut definition.phases[0];
    phase.max_hp = max_hp;
    phase.attack = 0;
    phase.start_chat.clear();
    phase.middle_chat.clear();
    phase.skills.clear();
    world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    world
        .execute(WorldCommand::SpawnBoss {
            boss_id,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
            position: Some(Position::default()),
        })
        .unwrap();
    let boss = world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&boss_id)
        .unwrap();
    boss.max_hp = max_hp;
    boss.hp = max_hp;
    (world, key)
}

#[test]
fn super_broly_spawns_with_full_random_health_between_one_and_sixteen_million() {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for (boss_id, canonical_id) in [
        (-2, None),
        (-100_002, None),
        (-200_002, Some(-2)),
        (42, Some(-2)),
    ] {
        let mut observed_health = HashSet::new();
        for spawn_index in 0..64 {
            let mut definition = boss_definition(boss_id);
            definition.canonical_id = canonical_id;
            definition.phases.truncate(1);
            definition.phases[0].max_hp = 1_000;
            definition.phases[0].attack = 100;
            let boss = WorldBoss::from_definition(
                definition,
                0,
                key,
                Position::default(),
                spawn_index * 1_000,
            )
            .unwrap();
            assert!(
                (1_000_000..=16_000_000).contains(&boss.max_hp),
                "boss {boss_id}: {}",
                boss.max_hp
            );
            assert_eq!(boss.hp, boss.max_hp);
            assert_eq!(boss.attack, 50);
            observed_health.insert(boss.max_hp);
        }
        assert!(observed_health.len() > 1, "boss {boss_id}");
    }
}

#[test]
fn super_broly_respawns_with_fresh_full_health_within_the_spawn_range() {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for (boss_id, canonical_id) in [(-2, None), (-100_002, None), (42, Some(-2))] {
        let mut definition = boss_definition(boss_id);
        definition.canonical_id = canonical_id;
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 1_000;
        definition.phases[0].attack = 100;
        let mut boss =
            WorldBoss::from_definition(definition, 0, key, Position::default(), 0).unwrap();
        let mut observed_health = HashSet::new();
        for respawn_index in 1..=64 {
            boss.max_hp = 99_000_000;
            mark_boss_dead(&mut boss, respawn_index * 10_000 - 1);
            respawn_boss_state(&mut boss, respawn_index * 10_000);
            assert!((1_000_000..=16_000_000).contains(&boss.max_hp));
            assert_eq!(boss.hp, boss.max_hp);
            assert!(boss.alive);
            assert_eq!(boss.attack, 50);
            observed_health.insert(boss.max_hp);
        }
        assert!(observed_health.len() > 1, "boss {boss_id}");
    }
}

#[test]
fn normal_broly_and_other_bosses_keep_their_configured_spawn_health() {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for (boss_id, canonical_id) in [
        (-1, None),
        (-100_001, None),
        (-28, None),
        (-63, None),
        (42, Some(-1)),
    ] {
        let mut definition = boss_definition(boss_id);
        definition.canonical_id = canonical_id;
        definition.phases.truncate(1);
        definition.phases[0].max_hp = 100_000;
        let mut boss =
            WorldBoss::from_definition(definition, 0, key, Position::default(), 0).unwrap();
        assert_eq!((boss.hp, boss.max_hp), (100_000, 100_000));
        boss.hp = 1;
        boss.max_hp = 99_000_000;
        respawn_boss_state(&mut boss, 10_000);
        assert_eq!((boss.hp, boss.max_hp), (100_000, 100_000));
    }
}

#[test]
fn broly_max_hp_growth_is_twenty_five_percent_below_one_million() {
    let now_ms = 10_000;
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_growth_world(boss_id, 100_000);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&boss_id)
            .unwrap();
        boss.grow_broly_max_hp(now_ms);
        assert_eq!(boss.max_hp, 125_000);
        assert_eq!(boss.attack, (boss.max_hp / 100) * 5);
    }
}

#[test]
fn broly_growth_switches_to_original_rate_at_one_million_and_keeps_the_hp_cap() {
    for boss_id in [-1, -2] {
        let (mut world, key) = broly_growth_world(boss_id, 999_999);
        let boss = world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&boss_id)
            .unwrap();
        boss.grow_broly_max_hp(10_000);
        assert_eq!(boss.max_hp, BROLY_SUPER_THRESHOLD_HP);
        let now_ms = 20_000;
        let original_increase = BROLY_SUPER_THRESHOLD_HP / (80 + (now_ms % 21) as i64);
        boss.grow_broly_max_hp(now_ms);
        assert_eq!(boss.max_hp, BROLY_SUPER_THRESHOLD_HP + original_increase);
        boss.max_hp = 16_070_776;
        boss.grow_broly_max_hp(30_000);
        assert_eq!(boss.max_hp, 16_070_777);
    }
}

#[test]
fn broly_recharge_uses_both_growth_rates_and_publishes_live_vitals() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_growth_world(boss_id, 999_999);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&boss_id)
            .unwrap()
            .definition
            .phases[0]
            .skills = vec![WorldBossSkill {
            template_id: SkillTemplateId(8),
            skill_id: 223,
            point: 1,
            mana_use: 0,
            mana_use_type: 0,
            cooldown_ms: 1_000,
            weight: 1,
            damage_percent: 100,
        }];
        for now_ms in [10_000_u64, 20_000] {
            let updates = world.advance_time(Duration::from_millis(10_000));
            let boss = &world.zones[&key].bosses[&boss_id];
            let expected_max = if now_ms == 10_000 {
                BROLY_SUPER_THRESHOLD_HP
            } else {
                BROLY_SUPER_THRESHOLD_HP + BROLY_SUPER_THRESHOLD_HP / (80 + (now_ms % 21) as i64)
            };
            assert_eq!(boss.max_hp, expected_max, "boss {boss_id} at {now_ms}");
            assert_eq!(boss.hp, boss.max_hp);
            assert!(updates.iter().any(|update| matches!(update.event,
                WorldEvent::BossVitalsChanged { boss_id: id, hp, max_hp, .. }
                    if id == boss_id && hp == boss.hp && max_hp == boss.max_hp)));
        }
    }
}

#[test]
fn broly_on_hit_growth_publishes_final_health_after_the_damage_animation() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_growth_world(boss_id, 100_000);
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&boss_id)
            .unwrap()
            .hp = 50_000;
        let now_ms = (8_000..9_000)
            .find(|now| deterministic_percent(*now, i64::from(boss_id), 0, 4))
            .unwrap();
        world.now_ms = now_ms;
        let response = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(i64::from(boss_id)),
            })
            .unwrap();
        let boss = &world.zones[&key].bosses[&boss_id];
        assert_eq!(boss.max_hp, 125_000);
        let damage_index = response
            .updates
            .iter()
            .position(|update| matches!(update.event, WorldEvent::BossDamaged { .. }))
            .unwrap();
        let WorldEvent::BossDamaged { damage, .. } = response.updates[damage_index].event else {
            unreachable!();
        };
        assert_eq!(boss.hp, 50_000 - damage + 125_000 / 4);
        let vitals_index = response
            .updates
            .iter()
            .position(|update| {
                matches!(update.event, WorldEvent::BossVitalsChanged { hp, max_hp, .. }
                if hp == boss.hp && max_hp == boss.max_hp)
            })
            .unwrap();
        assert!(damage_index < vitals_index);
    }
}

#[test]
fn broly_and_super_broly_do_not_heal_on_hit_while_held_or_stunned() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_growth_world(boss_id, 2_000_000);
        let now_ms = (8_000..9_000)
            .find(|now| deterministic_percent(*now, i64::from(boss_id), 0, 4))
            .unwrap();
        {
            let boss = world
                .zones
                .get_mut(&key)
                .unwrap()
                .bosses
                .get_mut(&boss_id)
                .unwrap();
            boss.hp = 1_000_000;
            boss.held_until_ms = Some(now_ms + 5_000);
        }
        world.now_ms = now_ms;
        let response = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(i64::from(boss_id)),
            })
            .unwrap();
        let boss = &world.zones[&key].bosses[&boss_id];
        assert_eq!(boss.max_hp, 2_000_000, "boss {boss_id} grew while held");
        let WorldEvent::BossDamaged { damage, .. } = response
            .updates
            .iter()
            .find_map(|u| match u.event {
                WorldEvent::BossDamaged { .. } => Some(&u.event),
                _ => None,
            })
            .unwrap()
        else {
            unreachable!();
        };
        assert_eq!(boss.hp, 1_000_000 - *damage, "boss {boss_id} healed while held");
    }
}

#[test]
fn broly_recovery_never_revives_a_boss_killed_above_one_million_hp() {
    let (mut world, key) = broly_growth_world(-1, BROLY_SUPER_THRESHOLD_HP + 1);
    world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&-1)
        .unwrap()
        .hp = 1;
    let response = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-1),
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(update.event,
        WorldEvent::BossDamaged { boss_id: -1, boss_max_hp, died: true,
            hp_remaining: 0, .. } if boss_max_hp > BROLY_SUPER_THRESHOLD_HP)));
    assert!(!world.zones[&key].bosses[&-1].alive);
    assert!(
        !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossVitalsChanged { .. }))
    );
}

#[test]
fn broly_self_destruct_overkill_reports_a_death_without_negative_health() {
    for boss_id in [-1, -100_001] {
        let (mut world, key) = broly_growth_world(boss_id, BROLY_SUPER_THRESHOLD_HP + 1);
        let zone = world.zones.get_mut(&key).unwrap();
        let player = zone.players.get_mut(&PlayerId(1)).unwrap();
        let mut skill = player.skills[&SkillTemplateId(0)].clone();
        skill.spec.template_id = SkillTemplateId(14);
        skill.spec.skill_type = 3;
        player.learn_skill(skill);
        zone.bosses.get_mut(&boss_id).unwrap().hp = 1;
        world
            .execute_skill_not_focus(PlayerId(1), SkillTemplateId(14), 0, None, None)
            .unwrap();
        world.now_ms = 2_000;
        let response = world
            .execute_skill_not_focus(PlayerId(1), SkillTemplateId(14), 0, None, None)
            .unwrap();
        assert!(response.updates.iter().any(|update| matches!(update.event,
            WorldEvent::BossDamaged {
                boss_id: id, boss_max_hp, hp_remaining: 0, died: true, ..
            } if id == boss_id && boss_max_hp > BROLY_SUPER_THRESHOLD_HP)));
        let boss = &world.zones[&key].bosses[&boss_id];
        assert!(!boss.alive);
        assert_eq!(boss.hp, 0);
    }
}

#[test]
fn broly_lethal_hits_use_the_same_growth_rates_for_players_and_pets() {
    let now_ms = 10_000;
    for boss_id in [-1, -100_001] {
        for initial_max_hp in [100_000, 999_999, 1_000_000, 1_000_001] {
            for pet_attack in [false, true] {
                let (mut world, key) = broly_growth_world(boss_id, initial_max_hp);
                world
                    .execute(WorldCommand::Join {
                        player: fighter(2, 100),
                        map_id: key.map_id,
                        preferred_zone: Some(key.zone_id),
                    })
                    .unwrap();
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .bosses
                    .get_mut(&boss_id)
                    .unwrap()
                    .hp = 1;
                let updates = if pet_attack {
                    world
                        .execute(WorldCommand::RegisterPet {
                            pet: pet(1, PetStatus::Attack, Position::default()),
                        })
                        .unwrap();
                    let zone = world.zones.get_mut(&key).unwrap();
                    zone.players
                        .get_mut(&PlayerId(1))
                        .unwrap()
                        .targeting
                        .temporary_enemies
                        .insert(PlayerId(i64::from(boss_id)));
                    zone.pet_attack_boss(PlayerId(1), boss_id, now_ms)
                        .unwrap()
                        .0
                } else {
                    world.now_ms = now_ms;
                    world
                        .execute(WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(i64::from(boss_id)),
                        })
                        .unwrap()
                        .updates
                };
                let boss = &world.zones[&key].bosses[&boss_id];
                if initial_max_hp > BROLY_SUPER_THRESHOLD_HP {
                    assert!(!boss.alive);
                    assert_eq!(boss.hp, 0);
                    assert!(!updates.iter().any(|update| {
                        matches!(update.event, WorldEvent::BossVitalsChanged { .. })
                    }));
                    continue;
                }
                let increase = (initial_max_hp / (80 + (now_ms % 21) as i64)).max(1);
                let expected_max_hp = if initial_max_hp < BROLY_SUPER_THRESHOLD_HP {
                    (initial_max_hp + (initial_max_hp / 4).max(1)).min(BROLY_SUPER_THRESHOLD_HP)
                } else {
                    initial_max_hp + increase
                };
                assert!(boss.alive);
                assert_eq!(boss.max_hp, expected_max_hp);
                assert_eq!(boss.hp, expected_max_hp);
                assert_eq!(boss.attack, (expected_max_hp / 100) * 5);
                let damage_index = updates
                    .iter()
                    .position(|update| {
                        matches!(
                            update.event,
                            WorldEvent::BossDamaged { died: false, .. }
                                | WorldEvent::PetBossDamaged { died: false, .. }
                        )
                    })
                    .unwrap();
                let vitals_index = updates
                    .iter()
                    .position(|update| {
                        matches!(update.event, WorldEvent::BossVitalsChanged { hp, max_hp, .. }
                        if hp == expected_max_hp && max_hp == expected_max_hp)
                    })
                    .unwrap();
                assert!(damage_index < vitals_index);
                let mut recipients = updates[vitals_index].recipients.clone();
                recipients.sort_unstable();
                assert_eq!(recipients, vec![PlayerId(1), PlayerId(2)]);
            }
        }
    }
}

#[test]
fn broly_damage_is_five_times_the_previous_scaling_on_spawn_growth_and_respawn() {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for boss_id in [-1, -2, -100_001, -100_002, -28, -63] {
        for original_attack in [0, 1, 19, 10_000, i64::MAX] {
            let mut definition = boss_definition(boss_id);
            definition.phases.truncate(1);
            definition.phases[0].attack = original_attack;
            definition.phases[0].max_hp = 100_000;
            let mut boss =
                WorldBoss::from_definition(definition, 0, key, Position::default(), 50_000)
                    .unwrap();
            let expected_attack = if boss.is_broly() && original_attack > 0 {
                (original_attack / 10).max(1) * 5
            } else {
                original_attack
            };
            assert_eq!(boss.attack, expected_attack, "boss {boss_id}");
            boss.grow_broly_max_hp(60_000);
            let expected_growth_attack = if boss.is_broly() {
                (boss.max_hp / 100) * 5
            } else {
                boss.max_hp / 10
            };
            assert_eq!(boss.attack, expected_growth_attack);
            respawn_boss_state(&mut boss, 70_000);
            assert_eq!(boss.attack, expected_attack);
            assert_eq!(boss.last_special_ms, 70_000);
        }
    }
}

#[test]
fn broly_alone_recovers_twenty_five_percent_every_ten_seconds_without_a_target() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_growth_world(boss_id, 100_000);
        world
            .execute(WorldCommand::Leave {
                player_id: PlayerId(1),
            })
            .unwrap();
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&boss_id)
            .unwrap()
            .hp = 50_000;
        world.advance_time(Duration::from_millis(9_999));
        assert_eq!(world.zones[&key].bosses[&boss_id].max_hp, 100_000);
        world.advance_time(Duration::from_millis(1));
        let boss = &world.zones[&key].bosses[&boss_id];
        assert_eq!((boss.hp, boss.max_hp), (81_250, 125_000));
        world.advance_time(Duration::from_millis(9_999));
        assert_eq!(world.zones[&key].bosses[&boss_id].hp, 81_250);
        world.advance_time(Duration::from_millis(1));
        let boss = &world.zones[&key].bosses[&boss_id];
        assert_eq!((boss.hp, boss.max_hp), (120_312, 156_250));
    }
}

#[test]
fn broly_idle_recovery_waits_ten_seconds_after_a_late_spawn_or_respawn() {
    let (mut world, key) = broly_growth_world(-1, 100_000);
    world.set_combat_enabled(false);
    world.now_ms = 60_000;
    let boss = world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&-1)
        .unwrap();
    boss.spawned_at_ms = 60_000;
    boss.last_special_ms = 0;
    world.advance_time(Duration::from_millis(9_999));
    assert_eq!(world.zones[&key].bosses[&-1].max_hp, 100_000);
    world.advance_time(Duration::from_millis(1));
    assert_eq!(world.zones[&key].bosses[&-1].max_hp, 125_000);
    respawn_boss_state(
        world
            .zones
            .get_mut(&key)
            .unwrap()
            .bosses
            .get_mut(&-1)
            .unwrap(),
        70_000,
    );
    world.advance_time(Duration::from_millis(9_999));
    assert_eq!(world.zones[&key].bosses[&-1].max_hp, 100_000);
    world.advance_time(Duration::from_millis(1));
    assert_eq!(world.zones[&key].bosses[&-1].max_hp, 125_000);
}

#[test]
fn broly_attack_rate_is_two_per_second_with_fallback_repeated_or_rotating_skills() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        for (skill_count, cooldown_ms) in
            [(0, 0), (0, 1_000), (1, 0), (1, 1_000), (3, 0), (3, 1_000)]
        {
            let (mut world, key) = broly_growth_world(boss_id, 100_000);
            let zone = world.zones.get_mut(&key).unwrap();
            let player = zone.players.get_mut(&PlayerId(1)).unwrap();
            player.combat.hp = 1_000_000;
            player.combat.max_hp = 1_000_000;
            let boss = zone.bosses.get_mut(&boss_id).unwrap();
            boss.attack = 10;
            boss.definition.phases[0].attack_cooldown_ms = cooldown_ms;
            if skill_count > 0 {
                boss.definition.phases[0].skills = (0..skill_count)
                    .map(|index| WorldBossSkill {
                        template_id: SkillTemplateId(1),
                        skill_id: 10 + index,
                        point: 1,
                        mana_use: 0,
                        mana_use_type: 0,
                        cooldown_ms,
                        weight: 1,
                        damage_percent: 100,
                    })
                    .collect();
            }
            let mut attack_times = Vec::new();
            for now_ms in (20..=3_500).step_by(20) {
                let updates = world.advance_time(Duration::from_millis(20));
                if updates.iter().any(|update| {
                    matches!(update.event,
                    WorldEvent::BossPlayerDamaged { boss_id: id, .. } if id == boss_id)
                }) {
                    attack_times.push(now_ms);
                }
            }
            assert_eq!(
                attack_times,
                [500, 1_000, 1_500, 2_000, 2_500, 3_000, 3_500],
                "boss {boss_id}, skills={skill_count}, cooldown={cooldown_ms}"
            );
        }
    }
}

#[test]
fn broly_cooldowns_are_halved_with_a_half_second_floor_only_for_broly() {
    for boss_id in [-1, -2, -100_001, -100_002, -28, -63] {
        let (world, key) = broly_growth_world(boss_id, 100_000);
        let mut boss = world.zones[&key].bosses[&boss_id].clone();
        for (cooldown_ms, scaled_ms) in [(0, 500), (1_000, 500), (2_000, 1_000), (4_000, 2_000)] {
            let expected_ms = if boss.is_broly() {
                scaled_ms
            } else {
                cooldown_ms
            };
            assert_eq!(boss.scaled_broly_cooldown_ms(cooldown_ms), expected_ms);
            boss.skill_last_used_at_ms.insert(0, 1_000);
            assert_eq!(
                boss.skill_is_cooling(0, cooldown_ms, 1_000),
                expected_ms >= 50
            );
            if expected_ms >= 50 {
                assert!(boss.skill_is_cooling(0, cooldown_ms, 1_000 + expected_ms - 50));
            }
            assert!(!boss.skill_is_cooling(0, cooldown_ms, 1_000 + expected_ms));
        }
    }
}
