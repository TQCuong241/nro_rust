#[test]
fn world_boss_100b_catalog_items_and_manifest_are_registered() {
    let catalog = active_test_catalog();
    // 1. Ngọc Rồng 1–7 sao VIP (1842..=1848)
    for spec in nro_domain::world_boss_rewards::VIP_DRAGON_BALL_SPECS {
        let tpl = catalog
            .items
            .get(&ItemTemplateId(spec.template_id))
            .unwrap_or_else(|| panic!("missing VIP dragon ball template {}", spec.template_id));
        assert_eq!(tpl.item_type, 30);
        assert!(tpl.is_up_to_up);
        assert_eq!(tpl.icon_id, spec.icon_id);
        assert!(RuntimeHandler::is_new_crystal_template(spec.template_id));
        assert_eq!(
            RuntimeHandler::crystal_template_option(spec.template_id),
            Some(ItemOption {
                option_id: spec.option_id,
                param: spec.param,
            })
        );
    }
    // Verify 3-star VIP is +6% Sức đánh (option 50, param 6)
    assert_eq!(
        RuntimeHandler::crystal_template_option(1844),
        Some(ItemOption {
            option_id: 50,
            param: 6,
        })
    );

    // 2. Capsule Thần Linh SKH Tự Chọn (1849)
    let capsule = catalog
        .items
        .get(&nro_domain::world_boss_rewards::DIVINE_SKH_CHOICE_CAPSULE_ID)
        .expect("missing Capsule Thần Linh SKH Tự Chọn (1849)");
    assert_eq!(capsule.item_type, 27);
    assert!(capsule.is_up_to_up);

    // 3. World Boss 100B HP manifest, spawn list & clan list
    let manifest = &crate::custom_world_bosses::WORLD_BOSS_100B_MANIFEST;
    assert_eq!(manifest.legacy_id, crate::custom_world_bosses::WORLD_BOSS_100B_ID);
    assert_eq!(manifest.phases.len(), 1);
    assert_eq!(manifest.phases[0].hp, &[100_000_000_000_i64]);
    assert_eq!(manifest.phases[0].rest_seconds, 1_800);
    assert_eq!(
        crate::custom_world_bosses::WORLD_BOSS_100B_RESPAWN_DELAY_MS,
        1_800_000
    );
    assert!(
        crate::config::DEFAULT_BOSS_SPAWN_IDS
            .contains(&crate::custom_world_bosses::WORLD_BOSS_100B_ID)
    );
    assert!(
        crate::clan_progression::ClanConfig::default()
            .eligible_boss_ids
            .contains(&crate::custom_world_bosses::WORLD_BOSS_100B_ID)
    );
    assert!(crate::custom_world_bosses::is_roaming_custom_boss(
        crate::custom_world_bosses::WORLD_BOSS_100B_ID
    ));
    assert!(crate::custom_world_bosses::is_custom_boss(
        crate::custom_world_bosses::WORLD_BOSS_100B_ID
    ));

    // 4. Verify planet-specific SKH sets never leak across planets (e.g. Thần Kaio 245..=248 is Earth-only!)
    assert!(
        nro_domain::world_boss_rewards::EARTH_SKH_CHOICES
            .iter()
            .any(|s| s.option_ids.contains(&245))
    );
    for (planet, choices) in [
        ("Namek", nro_domain::world_boss_rewards::NAMEK_SKH_CHOICES.as_slice()),
        ("Saiyan", nro_domain::world_boss_rewards::SAIYAN_SKH_CHOICES.as_slice()),
    ] {
        assert!(
            !choices.iter().any(|s| s.option_ids.contains(&245)),
            "{planet} pool must not contain Earth Kaioken set (Thần Vũ Trụ Kaio 245..=248)"
        );
    }
}

#[test]
fn world_boss_100b_rolls_exact_rewards_for_all_planets_and_20_percent_angel_skh() {
    use nro_domain::world_boss_rewards::{
        ANGEL_GEAR_BY_PLANET, DESTRUCTION_GEAR_BY_PLANET, DIVINE_SKH_CHOICE_CAPSULE_ID,
        is_vip_dragon_ball, planet_index, vip_dragon_ball_option,
    };

    let catalog = active_test_catalog();
    let mut seen_vip_balls = std::collections::BTreeSet::new();
    let mut angel_drops = 0_usize;

    for (i, gender) in [Gender::Earth, Gender::Namek, Gender::Saiyan]
        .into_iter()
        .cycle()
        .take(900)
        .enumerate()
    {
        let seed = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let outcome = crate::custom_world_bosses::roll_rewards(
            &catalog,
            crate::custom_world_bosses::WORLD_BOSS_100B_ID,
            0,
            seed,
            100,
            true,
            gender,
        );
        let p_idx = planet_index(gender);

        // Must always drop 3 guaranteed items, or 4 when the 20% Thiên Sứ SKH procs.
        assert!(
            matches!(outcome.drops.len(), 3 | 4),
            "unexpected drop count {} on seed {seed}",
            outcome.drops.len()
        );
        // Every drop belongs to the killer.
        assert!(
            outcome
                .drops
                .iter()
                .all(|d| d.owner == crate::boss_rewards::BossDropOwner::Killer)
        );

        // 1. 1 random Hủy Diệt piece matching killer's planet WITH a valid random Activation Set (SKH)
        let hd = &outcome.drops[0];
        assert!(
            DESTRUCTION_GEAR_BY_PLANET[p_idx].contains(&hd.template_id.0),
            "Hủy Diệt {} did not match planet {gender:?}",
            hd.template_id.0
        );
        assert!(hd.options.iter().any(|o| o.option_id == 21 && o.param == 80));
        assert!(hd.options.iter().any(|o| o.option_id == 30));
        let valid_sets = nro_domain::world_boss_rewards::skh_choices_for_planet(p_idx as u8);
        assert!(
            valid_sets.iter().any(|set| {
                set.option_ids
                    .iter()
                    .all(|opt_id| hd.options.iter().any(|o| o.option_id == *opt_id))
            }),
            "Hủy Diệt drop must carry a complete valid SKH set for {gender:?}: {:?}",
            hd.options
        );

        // 2. 1 random Ngọc Rồng 1–7 sao VIP with its stat option attached
        let vip = &outcome.drops[1];
        assert!(is_vip_dragon_ball(vip.template_id.0));
        assert_eq!(
            vip.options,
            vec![vip_dragon_ball_option(vip.template_id.0).unwrap()]
        );
        seen_vip_balls.insert(vip.template_id.0);

        // 3. 1 Capsule Thần Linh SKH Tự Chọn (1849)
        let cap = &outcome.drops[2];
        assert_eq!(cap.template_id, DIVINE_SKH_CHOICE_CAPSULE_ID);
        assert_eq!(cap.quantity, 1);

        // 4. Optional 20% Thiên Sứ SKH matching killer's planet WITH a complete valid SKH set
        if let Some(angel) = outcome.drops.get(3) {
            angel_drops += 1;
            assert!(
                ANGEL_GEAR_BY_PLANET[p_idx].contains(&angel.template_id.0),
                "Thiên Sứ {} did not match planet {gender:?}",
                angel.template_id.0
            );
            assert!(angel.options.iter().any(|o| o.option_id == 21 && o.param == 80));
            assert!(angel.options.iter().any(|o| o.option_id == 30));
            assert!(
                valid_sets.iter().any(|set| {
                    set.option_ids
                        .iter()
                        .all(|opt_id| angel.options.iter().any(|o| o.option_id == *opt_id))
                }),
                "Thiên Sứ drop must carry a complete valid SKH set for {gender:?}: {:?}",
                angel.options
            );
        }
    }

    assert_eq!(seen_vip_balls.len(), 7, "all 7 VIP dragon balls should drop");
    // Expected ~180 out of 900 (20%); allow comfortable statistical margin.
    assert!(
        (130..=230).contains(&angel_drops),
        "expected ~20% Thiên Sứ SKH drops out of 900, got {angel_drops}"
    );
}

#[test]
fn vip_dragon_ball_sockets_into_crystal_slot_8_and_rejects_slots_1_to_7() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_801), "vipdb8", |player| {
            player.gems = 1_000;
            player.inventory.push(ItemStack {
                slot: 0,
                template_id: ItemTemplateId(650),
                quantity: 1,
                options: vec![
                    ItemOption {
                        option_id: 47,
                        param: 1_500,
                    },
                    ItemOption {
                        option_id: EQUIPMENT_STAR_COUNT_OPTION_ID,
                        param: 8,
                    },
                    ItemOption {
                        option_id: CRYSTAL_STAR_COUNT_OPTION_ID,
                        param: 6,
                    },
                ],
                created_at_ms: 1,
            });
            player.inventory.push(ItemStack {
                slot: 1,
                template_id: ItemTemplateId(1844), // Ngọc Rồng 3 sao VIP (+6% SD)
                quantity: 2,
                options: vec![ItemOption {
                    option_id: 50,
                    param: 6,
                }],
                created_at_ms: 2,
            });
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let config = crate::combine_config::CombineConfig::default();

    // Slot 7 (current star = 6) MUST reject Ngọc Rồng VIP.
    let mut candidate = handler.active_player(session.id).unwrap();
    let err = handler
        .apply_crystal_insert(&mut candidate, 0, 1, &config)
        .expect_err("slot 7 must reject VIP dragon ball");
    assert!(err.contains("ô thứ 8"), "unexpected error: {err}");

    // Slot 8 (current star = 7) MUST accept Ngọc Rồng 3 sao VIP and apply +6% Sức đánh!
    candidate.inventory[0]
        .options
        .iter_mut()
        .find(|o| o.option_id == CRYSTAL_STAR_COUNT_OPTION_ID)
        .unwrap()
        .param = 7;
    let applied = handler
        .apply_crystal_insert(&mut candidate, 0, 1, &config)
        .expect("slot 8 must accept Ngọc Rồng 3 sao VIP");
    assert_eq!(
        applied,
        ItemOption {
            option_id: 50,
            param: 6,
        }
    );
    let gear = &candidate.inventory[0];
    assert!(
        gear.options
            .iter()
            .any(|o| o.option_id == CRYSTAL_STAR_COUNT_OPTION_ID && o.param == 8)
    );
    assert!(gear.options.iter().any(|o| o.option_id == 50 && o.param == 6));
    assert_eq!(candidate.inventory[1].quantity, 1);
}

#[test]
fn divine_skh_choice_capsule_menu_grants_exact_piece_and_rolls_back_on_full_bag() {
    use nro_domain::world_boss_rewards::DIVINE_SKH_CHOICE_CAPSULE_ID;

    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_802), "cap1849", |player| {
            player.inventory_capacity = 20;
            player.inventory.push(ItemStack {
                slot: 0,
                template_id: DIVINE_SKH_CHOICE_CAPSULE_ID,
                quantity: 2,
                options: Vec::new(),
                created_at_ms: 10,
            });
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    let selection = BagItemSelection::Slot(0);
    let player = handler.active_player(session.id).unwrap();

    // Step 1 -> choose Xayda (planet = 2)
    let _ = handler.handle_divine_skh_capsule_planet_selection(session, &player, selection, 2);
    // Step 2 -> choose Găng (slot_index = 2 -> template 566 = Găng Thần Linh Xayda)
    let _ = handler.handle_divine_skh_capsule_slot_selection(session, &player, selection, 2, 2);
    // Step 3 -> Page 0 has 5 sets (Kakarot, Ca Đíc, Nappa, Cađic M, Thần Beerus); pick index 4 = Thần Beerus!
    let responses = handler.handle_divine_skh_capsule_set_selection(
        session, &player, selection, 2, 2, 0, 4,
    );
    assert!(!responses.is_empty());

    let updated = handler.active_player(session.id).unwrap();
    // Capsule decremented 2 -> 1
    let cap = updated
        .inventory
        .iter()
        .find(|i| i.template_id == DIVINE_SKH_CHOICE_CAPSULE_ID)
        .expect("remaining capsule");
    assert_eq!(cap.quantity, 1);
    // Awarded Găng Thần Linh Xayda (566) with Set Beerus (273..=276) + option 21:19 + option 30:0
    let gear = updated
        .inventory
        .iter()
        .find(|i| i.template_id == ItemTemplateId(566))
        .expect("Găng Thần Linh Xayda (566) should be in bag");
    assert!(gear.options.iter().any(|o| o.option_id == 21 && o.param == 19));
    assert!(gear.options.iter().any(|o| o.option_id == 0 && o.param >= 5_500));
    for opt_id in nro_domain::BEERUS_SET_OPTION_IDS {
        assert!(
            gear.options.iter().any(|o| o.option_id == opt_id),
            "missing Beerus option {opt_id}"
        );
    }
    assert!(gear.options.iter().any(|o| o.option_id == 30));

    // Also test full-bag atomic rollback when capsule quantity > 1
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.inventory_capacity = active.inventory.len();
            active
                .inventory
                .iter_mut()
                .find(|i| i.template_id == DIVINE_SKH_CHOICE_CAPSULE_ID)
                .unwrap()
                .quantity = 2;
        }
    }
    let full_player = handler.active_player(session.id).unwrap();
    let _ = handler.handle_divine_skh_capsule_set_selection(
        session, &full_player, selection, 0, 0, 0, 0,
    );
    let after_full = handler.active_player(session.id).unwrap();
    assert_eq!(
        after_full
            .inventory
            .iter()
            .find(|i| i.template_id == DIVINE_SKH_CHOICE_CAPSULE_ID)
            .unwrap()
            .quantity,
        2,
        "capsule must not be consumed on full bag"
    );
}

#[test]
fn world_boss_100b_spawns_with_100b_hp_and_respawns_after_30_minutes() {
    let (mut handler, _, running, worker) =
        active_test_runtime(AccountId(99_803), "wb100b", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let id = crate::custom_world_bosses::WORLD_BOSS_100B_ID;
    handler.managed_boss_ids.push(id);
    let catalog = handler.catalog();
    let definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&catalog, id, id).unwrap();
    assert_eq!(definition.phases[0].max_hp, 100_000_000_000);
    let initial_map = definition.phases[0].map_id;
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: id,
            map_id: initial_map,
            preferred_zone: Some(ZoneId(2)),
            position: None,
        })
        .unwrap();

    // Tick while alive -> records active map, no pending respawn.
    handler.tick_roaming_mabu(1_000);
    // Simulate boss defeat / removal.
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: id })
        .unwrap();
    // Schedule 30-minute respawn at t = 2_000 -> deadline = 1_802_000.
    handler.tick_roaming_mabu(2_000);
    // At 29m59s (1_801_000ms), boss must STILL NOT be respawned!
    handler.tick_roaming_mabu(1_801_000);
    let alive_before = handler
        .world
        .execute(WorldCommand::InspectBosses)
        .unwrap()
        .updates
        .into_iter()
        .any(|u| matches!(u.event, WorldEvent::BossJoined { boss_id, hp, .. } if boss_id == id && hp > 0));
    assert!(!alive_before, "Boss Thế Giới must not respawn before 30 minutes");

    // At 30m00s (1_802_000ms), boss MUST respawn with 100B HP!
    handler.tick_roaming_mabu(1_802_000);
    let respawned_hp = handler
        .world
        .execute(WorldCommand::InspectBosses)
        .unwrap()
        .updates
        .into_iter()
        .find_map(|u| match u.event {
            WorldEvent::BossJoined {
                boss_id,
                hp,
                max_hp,
                ..
            } if boss_id == id => Some((hp, max_hp)),
            _ => None,
        });
    assert_eq!(
        respawned_hp,
        Some((100_000_000_000, 100_000_000_000)),
        "Boss Thế Giới must respawn at 30m with 100B HP"
    );
}
