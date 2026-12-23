#[test]
fn central_rates_scale_live_drops_and_keep_gold_chance_and_disciple_rate_separate() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_940), "rates940", |_| {});
    let rule = crate::live_ops::LiveDropRule {
        id: 1,
        enabled: true,
        source: crate::live_ops::LiveDropSource::Mob,
        source_id: Some(1),
        map_id: Some(1),
        is_global: false,
        min_level: None,
        max_level: None,
        template_id: ItemTemplateId(18),
        quantity_min: 1,
        quantity_max: 1,
        chance_per_million: 400_000,
        public: false,
        options: Vec::new(),
        option_profile: None,
        description: String::new(),
        account_active_required: None,
        required_option: None,
        revision: 1,
    };
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.drop_rules.insert(1, rule.clone());
            let mut gold = rule;
            gold.id = 2;
            gold.template_id = ItemTemplateId(76);
            gold.quantity_min = 100;
            gold.quantity_max = 100;
            state.drop_rules.insert(2, gold);
            Ok(())
        })
        .unwrap();
    let roll = |seed| {
        handler.roll_live_drops(
            crate::live_ops::LiveDropSource::Mob,
            1,
            MapId(1),
            1,
            true,
            false,
            seed,
        )
    };
    let base_gold: Vec<_> = (0..100)
        .map(|seed| {
            roll(seed)
                .into_iter()
                .find(|drop| drop.template_id == ItemTemplateId(76))
        })
        .collect();
    assert!(base_gold.iter().any(Option::is_some));
    assert!(base_gold.iter().any(Option::is_none));
    handler
        .live_ops
        .mutate(|state| {
            state.exp_rate = 2;
            state.disciple_exp_rate = 3;
            state.gold_rate_percent = 300;
            state.item_drop_rate_percent = 300;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        handler.live_mob_server_rate(MapId(1), nro_domain::MobTemplateId(1)),
        2
    );
    assert_eq!(
        handler.live_disciple_mob_server_rate(MapId(1), nro_domain::MobTemplateId(1)),
        3
    );
    for (seed, base) in base_gold.iter().enumerate() {
        let boosted = roll(seed as u64);
        let item = boosted
            .iter()
            .find(|drop| drop.template_id == ItemTemplateId(18))
            .unwrap();
        assert_eq!(item.quantity, 1);
        let gold = boosted
            .iter()
            .find(|drop| drop.template_id == ItemTemplateId(76));
        assert_eq!(gold.is_some(), base.is_some());
        if let Some(gold) = gold {
            assert_eq!(gold.quantity, 300);
        }
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn live_equipment_drop_ticket_restores_configured_mob_chance_without_affecting_other_rewards() {
    use crate::live_ops::{LiveDropRule, LiveDropSource};

    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_949), "ticket949", |_| {});
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.item_drop_rate_percent = 300;
            for (id, source, template_id) in [
                (1, LiveDropSource::Mob, ItemTemplateId(555)),
                (2, LiveDropSource::Mob, ItemTemplateId(18)),
                (3, LiveDropSource::Boss, ItemTemplateId(555)),
            ] {
                state.drop_rules.insert(
                    id,
                    LiveDropRule {
                        id,
                        source,
                        template_id,
                        enabled: true,
                        source_id: None,
                        map_id: None,
                        is_global: true,
                        min_level: None,
                        max_level: None,
                        quantity_min: 1,
                        quantity_max: 1,
                        chance_per_million: 400_000,
                        public: false,
                        options: Vec::new(),
                        option_profile: None,
                        description: String::new(),
                        account_active_required: None,
                        required_option: None,
                        revision: 1,
                    },
                );
            }
            Ok(())
        })
        .unwrap();
    let mut normal_hits = 0;
    for seed in 0..10_000 {
        let map = if seed % 2 == 0 {
            MapId(1)
        } else {
            MapId(105)
        };
        let roll = |source, ticket_active| {
            handler.roll_live_drops_with_equipment_ticket(
                source,
                1,
                map,
                1,
                true,
                false,
                seed,
                20,
                ticket_active,
            )
        };
        let has = |drops: &[RolledLiveDrop], template_id| {
            drops
                .iter()
                .any(|drop| drop.template_id == ItemTemplateId(template_id))
        };
        let normal = roll(LiveDropSource::Mob, false);
        let boosted = roll(LiveDropSource::Mob, true);
        normal_hits += u32::from(has(&normal, 555));
        assert!(has(&boosted, 555));
        assert!(has(&normal, 18));
        assert!(has(&boosted, 18));
        assert!(has(&roll(LiveDropSource::Boss, false), 555));
    }
    assert!((65..=135).contains(&normal_hits), "normal hits {normal_hits}");
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn three_star_dragon_ball_mob_drops_use_thirty_percent_without_adding_boss_rewards() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_941), "three_star_drop", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut rule = crate::drop_rules::baseline_pure_drop_rules()
        .into_iter()
        .find(|rule| rule.template_id == ItemTemplateId(16))
        .unwrap();
    rule.chance_per_million = 100_000;
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.drop_rules.insert(rule.id, rule);
            state.item_drop_rate_percent = 100;
            Ok(())
        })
        .unwrap();
    let mut successes = 0;
    for seed in 0..10_000 {
        let drops = handler.roll_live_drops_with_luck(
            crate::live_ops::LiveDropSource::Mob,
            1,
            MapId(1),
            1,
            false,
            false,
            seed,
            0,
        );
        if let Some(drop) = drops.first() {
            successes += 1;
            assert_eq!(drops.len(), 1);
            assert_eq!(drop.template_id, ItemTemplateId(16));
            assert_eq!(drop.quantity, 1);
            assert!(!drop.public);
        }
        for (source_id, map_id, level, account_active) in
            [(7, MapId(3), 20, true), (99, MapId(155), 100, false)]
        {
            assert_eq!(
                handler
                    .roll_live_drops_with_luck(
                        crate::live_ops::LiveDropSource::Mob,
                        source_id,
                        map_id,
                        level,
                        account_active,
                        false,
                        seed,
                        0,
                    )
                    .len(),
                drops.len()
            );
        }
        assert!(
            handler
                .roll_live_drops_with_luck(
                    crate::live_ops::LiveDropSource::Boss,
                    -4,
                    MapId(59),
                    1,
                    true,
                    false,
                    seed,
                    0,
                )
                .is_empty()
        );
    }
    assert!(
        (60..=150).contains(&successes),
        "{successes} drops in 10,000 kills"
    );
}

#[test]
fn pet_equipment_luck_reaches_live_mob_drops_for_owner_and_pet_kills() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_943), "luckpetmob943", |player| {
            player.map_id = MapId(1);
            player.equipment.clear();
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Protect));
            pet.equipment = vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(1),
                quantity: 1,
                created_at_ms: 0,
                options: vec![ItemOption {
                    option_id: 236,
                    param: 900,
                }],
            }];
            player.pet = Some(pet);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut rule = crate::drop_rules::baseline_pure_drop_rules()
        .into_iter()
        .find(|rule| rule.template_id == ItemTemplateId(16))
        .unwrap();
    rule.chance_per_million = 100_000;
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.drop_rules.insert(rule.id, rule);
            state.item_drop_rate_percent = 100;
            Ok(())
        })
        .unwrap();
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.effective_luck_percent(), 900);
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let mob_template_id = handler.catalog().maps[&player.map_id]
        .mob_spawns
        .iter()
        .find(|spawn| spawn.template_id.0 > 0)
        .unwrap()
        .template_id;
    for killed_by_pet in [false, true] {
        let event = if killed_by_pet {
            WorldEvent::PetMobDamaged {
                master_id: player.id,
                pet_id: PlayerId(-player.id.0),
                skill_template_id: SkillTemplateId(0),
                skill_index: 0,
                skill_id: 0,
                used_at_ms: 1_000,
                zone,
                mob_index: 0,
                mob_template_id,
                mob_position: player.position,
                mob_level: 1,
                mob_max_hp: 100,
                mob_max_potential: 100,
                damage: 100,
                hp_remaining: 0,
                pet_mp: 100,
                critical: false,
                died: true,
                drops: Vec::new(),
            }
        } else {
            WorldEvent::MobDamaged {
                player_id: player.id,
                skill_id: 0,
                zone,
                mob_index: 0,
                mob_template_id,
                mob_position: player.position,
                mob_level: 1,
                mob_max_hp: 100,
                mob_max_potential: 100,
                damage: 100,
                hp_remaining: 0,
                attacker_mp: player.mp,
                critical: false,
                satellite_intelligent: false,
                died: true,
                drops: Vec::new(),
            }
        };
        let mut response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player.id],
                event,
            }],
            ..WorldResponse::default()
        };
        handler.attach_mob_drops(&mut response);
        let drops: Vec<_> = response
            .map_items
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(16))
            .collect();
        assert_eq!(drops.len(), 1, "pet kill={killed_by_pet}");
        assert_eq!(drops[0].quantity, 1);
        assert_eq!(drops[0].owner, Some(player.id));
    }
}

#[test]
fn dragon_balls_four_through_seven_mob_drops_respect_rates_and_are_global() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_942), "balls_drop", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let rules = crate::drop_rules::baseline_pure_drop_rules()
        .into_iter()
        .filter(|rule| rule.enabled && (17..=20).contains(&rule.template_id.0))
        .collect::<Vec<_>>();
    assert_eq!(rules.len(), 4);
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            for rule in &rules {
                state.drop_rules.insert(rule.id, rule.clone());
            }
            state.item_drop_rate_percent = 100;
            Ok(())
        })
        .unwrap();

    let mut counts = std::collections::HashMap::new();
    let samples = 10_000;
    for seed in 0..samples {
        let drops = handler.roll_live_drops_with_luck(
            crate::live_ops::LiveDropSource::Mob,
            1,
            MapId(1),
            1,
            false,
            false,
            seed,
            0,
        );
        for drop in drops {
            assert!((17..=20).contains(&drop.template_id.0));
            assert_eq!(drop.quantity, 1);
            assert!(!drop.public);
            *counts.entry(drop.template_id.0).or_insert(0) += 1;
        }
    }
    assert!((140..=270).contains(counts.get(&17).unwrap()));
    assert!((220..=390).contains(counts.get(&18).unwrap()));
    assert!((310..=500).contains(counts.get(&19).unwrap()));
    assert!((400..=610).contains(counts.get(&20).unwrap()));

    for (source_id, map_id, level) in [(5, MapId(10), 15), (20, MapId(155), 100)] {
        let drops = handler.roll_live_drops_with_luck(
            crate::live_ops::LiveDropSource::Mob,
            source_id,
            map_id,
            level,
            true,
            false,
            123,
            0,
        );
        let same_map1_drops = handler.roll_live_drops_with_luck(
            crate::live_ops::LiveDropSource::Mob,
            1,
            MapId(1),
            1,
            false,
            false,
            123,
            0,
        );
        assert_eq!(drops, same_map1_drops);
    }
}

#[test]
fn equipment_luck_reaches_live_boss_drops_for_owner_pet_and_egg_minion_kills() {
    for luck_on_pet in [false, true] {
        equipment_luck_boss_drop_case(luck_on_pet);
    }
}

fn equipment_luck_boss_drop_case(luck_on_pet: bool) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_942), "luckboss942", |player| {
            let item = ItemStack {
                slot: 0,
                template_id: ItemTemplateId(1),
                quantity: 1,
                created_at_ms: 0,
                options: vec![ItemOption {
                    option_id: 236,
                    param: 900,
                }],
            };
            if luck_on_pet {
                player.equipment.clear();
                let mut pet = basic_pet_snapshot(i8::from(PetStatus::Protect));
                pet.equipment = vec![item];
                player.pet = Some(pet);
            } else {
                player.equipment.push(item);
            }
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let boss_id = -99_942_i32;
    assert_eq!(player.effective_luck_percent(), 900);
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.item_drop_rate_percent = 100;
            state.drop_rules.insert(
                1,
                crate::live_ops::LiveDropRule {
                    id: 1,
                    enabled: true,
                    source: crate::live_ops::LiveDropSource::Boss,
                    source_id: Some(boss_id),
                    map_id: Some(player.map_id.0),
                    is_global: false,
                    min_level: None,
                    max_level: None,
                    template_id: ItemTemplateId(18),
                    quantity_min: 1,
                    quantity_max: 1,
                    chance_per_million: 100_000,
                    public: false,
                    options: Vec::new(),
                    option_profile: None,
                    description: String::new(),
                    account_active_required: None,
                    required_option: None,
                    revision: 1,
                },
            );
            Ok(())
        })
        .unwrap();
    let entropy = (0..1_000)
        .find(|entropy| {
            let seed = entropy
                ^ u64::from_le_bytes(player.id.0.to_le_bytes())
                ^ u64::from(boss_id.unsigned_abs()).rotate_left(21);
            handler
                .roll_live_drops_with_luck(
                    crate::live_ops::LiveDropSource::Boss,
                    boss_id,
                    player.map_id,
                    0,
                    false,
                    false,
                    seed,
                    0,
                )
                .is_empty()
        })
        .unwrap();
    let deaths = [
        WorldEvent::BossDamaged {
            player_id: player.id,
            boss_id,
            boss_name: "Luck boss".to_owned(),
            skill_id: 0,
            zone,
            boss_position: player.position,
            phase_index: 0,
            boss_max_hp: 1,
            damage: 1,
            hp_remaining: 0,
            attacker_mp: player.mp,
            critical: false,
            died: true,
        },
        WorldEvent::PetBossDamaged {
            master_id: player.id,
            pet_id: PlayerId(-player.id.0),
            skill_template_id: SkillTemplateId(0),
            skill_index: 0,
            skill_id: 0,
            used_at_ms: 1,
            zone,
            boss_position: player.position,
            boss_id,
            boss_name: "Luck boss".to_owned(),
            phase_index: 0,
            boss_max_hp: 1,
            damage: 1,
            hp_remaining: 0,
            pet_mp: 100,
            critical: false,
            died: true,
        },
        WorldEvent::EggMinionKilledBoss {
            owner_id: player.id,
            boss_id,
            boss_name: "Luck boss".to_owned(),
            phase_index: 0,
            boss_position: player.position,
            zone,
        },
    ];
    for event in deaths {
        let mut response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player.id],
                event,
            }],
            ..WorldResponse::default()
        };
        handler.attach_boss_drops_with_entropy(&mut response, || entropy);
        let drops: Vec<_> = response
            .map_items
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(18))
            .collect();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].quantity, 1);
        assert_eq!(drops[0].owner, Some(player.id));
    }
}
