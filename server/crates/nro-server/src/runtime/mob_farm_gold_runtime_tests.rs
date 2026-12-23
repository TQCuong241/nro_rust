#[test]
fn mob_farm_runtime_post_future_gold_keeps_chance_and_percentage_bonuses() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_305), "farm305", |_| {});
    assert!(!handler.test_game.enabled);
    let catalog = handler.catalog();
    for map_id in [1, 2, 3, 4, 63, 92, 100, 105, 155, 165, 183] {
        let map_id = MapId(map_id);
        let mob_id = catalog.maps[&map_id]
            .mob_spawns
            .iter()
            .find(|spawn| spawn.template_id.0 > 0)
            .unwrap()
            .template_id;
        let (minimum, maximum) =
            nro_services::mob_farm::mob_gold_range(&catalog, map_id, mob_id).unwrap();
        let hits: Vec<_> = (0..1_000)
            .filter_map(|seed| handler.roll_default_mob_gold(map_id, mob_id, seed))
            .collect();
        assert!(
            (150..=250).contains(&hits.len()),
            "gold must retain its 20% chance"
        );
        assert!(
            hits.iter()
                .all(|drop| (minimum..=maximum).contains(&drop.quantity))
        );
        let base_cap = if map_id.0 < 92 { 500_000 } else { 5_000_000 };
        assert!(hits.iter().all(|drop| drop.quantity <= base_cap));
    }
    let map_id = MapId(183);
    let mob_id = catalog.maps[&map_id].mob_spawns[0].template_id;
    let (seed, base) = (0..1_000)
        .find_map(|seed| {
            handler
                .roll_default_mob_gold(map_id, mob_id, seed)
                .filter(|drop| drop.quantity > 2_500_000)
                .map(|drop| (seed, drop.quantity))
        })
        .unwrap();
    handler
        .live_ops
        .mutate(|state| {
            state.gold_rate_percent = 150;
            state.mob_overrides.insert(
                (map_id.0, Some(mob_id.0)),
                crate::live_ops::LiveMobOverride {
                    map_id: map_id.0,
                    mob_template_id: Some(mob_id.0),
                    max_hp: None,
                    damage_percent: None,
                    potential_percent: None,
                    reward_rate_percent: 200,
                },
            );
            Ok(())
        })
        .unwrap();
    let boosted = handler.roll_default_mob_gold(map_id, mob_id, seed).unwrap();
    assert_eq!(boosted.quantity, base * 3);
    assert!(
        boosted.quantity > 5_000_000,
        "the base cap must not erase percentage bonuses"
    );
    assert!((0..100).all(|seed| {
        handler
            .roll_default_mob_gold(MapId(1), nro_domain::MobTemplateId(0), seed)
            .is_none()
    }));
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn mob_farm_runtime_post_future_gold_pickup_preserves_full_amount() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_306), "farm306", |player| {
            player.map_id = MapId(183);
            player.gold = 0;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    let player = handler.active_player(session.id).unwrap();
    let zone = nro_world::ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let mut total = 0_i64;
    for quantity in [5_000_000, 15_000_000] {
        let dropped = handler
            .world
            .execute(WorldCommand::DropMapItem {
                zone,
                template_id: ItemTemplateId(190),
                quantity,
                position: player.position,
                owner: Some(player.id),
                options: Vec::new(),
            })
            .unwrap();
        let item = &dropped.map_items[0];
        assert_eq!(item.quantity, quantity);
        assert!(
            !handler
                .pick_map_item(session, i16::try_from(item.id).unwrap(), false)
                .is_empty()
        );
        total += i64::from(quantity);
        assert_eq!(handler.active_player(session.id).unwrap().gold, total);
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

fn gold183_diagnostic_item(
    slot: u16,
    template_id: i16,
    quantity: i64,
    options: Vec<ItemOption>,
) -> ItemStack {
    ItemStack {
        slot,
        template_id: ItemTemplateId(template_id),
        quantity,
        options,
        created_at_ms: 0,
    }
}

fn gold183_diagnostic_reset(player: &mut PlayerSnapshot) {
    player.map_id = MapId(183);
    player.gold = 0;
    player.inventory.clear();
    player.inventory_slot_created_at_ms.fill(0);
    player.equipment.clear();
    player.pet = None;
    player.intrinsic = IntrinsicState::default();
    player.item_time = ItemTimeState::default();
    player.clan_id = None;
    player.set_clan_bonuses(nro_domain::ClanBonuses::default());
}

fn gold183_diagnostic_gohan(player: &mut PlayerSnapshot) {
    player.equipment = [0, 6, 21, 27, 12]
        .into_iter()
        .enumerate()
        .map(|(slot, template_id)| {
            gold183_diagnostic_item(
                u16::try_from(slot).unwrap(),
                template_id,
                1,
                vec![ItemOption {
                    option_id: 233,
                    param: 0,
                }],
            )
        })
        .collect();
    player.setup_clothes();
    assert_eq!(player.activation_set_bonuses().gold_drop_percent, 250);
}

fn gold183_diagnostic_assert_range(label: &str, player: &PlayerSnapshot, expected: (i32, i32)) {
    let actual = (
        nro_services::mob_farm::boosted_mob_gold_quantity(player, 1_000_000, 1_000),
        nro_services::mob_farm::boosted_mob_gold_quantity(player, 5_000_000, 1_000),
    );
    assert_eq!(actual, expected, "{label}");
    println!("gold183 {label}: dropped={}..{}", actual.0, actual.1);
}

#[test]
fn mob_farm_gold183_diagnostic_bonus_components_and_saved_loadout() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_307), "gold307", gold183_diagnostic_reset);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut player = handler.active_player(session.id).unwrap();
    gold183_diagnostic_assert_range("base", &player, (1_000_000, 5_000_000));
    player
        .inventory
        .push(gold183_diagnostic_item(0, 457, 999, vec![]));
    gold183_diagnostic_assert_range("999_bars", &player, (10_990_000, 54_950_000));
    player.inventory[0].quantity = 3_973;
    gold183_diagnostic_assert_range("3973_bars_still_capped", &player, (10_990_000, 54_950_000));
    player
        .inventory
        .push(gold183_diagnostic_item(1, 1635, 1, vec![]));
    gold183_diagnostic_assert_range("bars_and_clover", &player, (11_490_000, 57_450_000));
    player.equipment.push(gold183_diagnostic_item(
        5,
        1781,
        1,
        vec![ItemOption {
            option_id: 236,
            param: 484,
        }],
    ));
    gold183_diagnostic_assert_range(
        "saved_cuong_bro_gold_bonuses",
        &player,
        (13_910_000, 69_550_000),
    );
    assert_eq!(
        nro_services::mob_farm::boosted_mob_gold_quantity(&player, 430_000, 1_000),
        5_981_300
    );
    assert_eq!(
        nro_services::mob_farm::boosted_mob_gold_quantity(&player, 2_150_000, 1_000),
        29_906_500
    );
    player.equipment[0].options.push(ItemOption {
        option_id: 100,
        param: 550,
    });
    gold183_diagnostic_assert_range("equipment_gold_and_luck", &player, (19_410_000, 97_050_000));
    gold183_diagnostic_gohan(&mut player);
    gold183_diagnostic_assert_range("bars_clover_gohan", &player, (13_990_000, 69_950_000));
    player.clan_id = Some(ClanId(9_307));
    player.set_clan_bonuses(handler.clan_config.bonuses(9));
    gold183_diagnostic_assert_range("max_example_clan9", &player, (41_970_000, 209_850_000));
    player.intrinsic.technique.core = TechniqueCore::GoldenMoney;
    gold183_diagnostic_assert_range(
        "max_example_golden_money",
        &player,
        (43_470_000, 217_350_000),
    );
}

#[test]
fn mob_farm_gold183_diagnostic_max_bonus_survives_runtime_pickup() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_308), "gold308", |player| {
            gold183_diagnostic_reset(player);
            player.inventory = vec![
                gold183_diagnostic_item(0, 457, 999, vec![]),
                gold183_diagnostic_item(1, 1635, 1, vec![]),
            ];
            gold183_diagnostic_gohan(player);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut total = 0_i64;
    for (golden_money, expected_drops, expected_awards) in [
        (
            false,
            [41_970_000, 209_850_000],
            [41_970_000_i64, 209_850_000],
        ),
        (
            true,
            [43_470_000, 217_350_000],
            [65_205_000_i64, 326_025_000],
        ),
    ] {
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                panic!("gold183 test player must remain active");
            };
            player.clan_id = Some(ClanId(9_308));
            player.set_clan_bonuses(handler.clan_config.bonuses(9));
            if golden_money {
                player.intrinsic.technique.core = TechniqueCore::GoldenMoney;
            }
        }
        let player = handler.active_player(session.id).unwrap();
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        for ((base, expected_drop), expected_award) in [1_000_000, 5_000_000]
            .into_iter()
            .zip(expected_drops)
            .zip(expected_awards)
        {
            let quantity = nro_services::mob_farm::boosted_mob_gold_quantity(&player, base, 1_000);
            assert_eq!(quantity, expected_drop);
            let dropped = handler
                .world
                .execute(WorldCommand::DropMapItem {
                    zone,
                    template_id: ItemTemplateId(190),
                    quantity,
                    position: player.position,
                    owner: Some(player.id),
                    options: Vec::new(),
                })
                .unwrap();
            let item = &dropped.map_items[0];
            assert_eq!(item.quantity, expected_drop);
            assert!(
                !handler
                    .pick_map_item(session, i16::try_from(item.id).unwrap(), false)
                    .is_empty()
            );
            total += expected_award;
            assert_eq!(handler.active_player(session.id).unwrap().gold, total);
            println!(
                "gold183 pickup golden_money={golden_money}: dropped={quantity} awarded={expected_award}"
            );
        }
    }
}

#[test]
fn mob_farm_gold183_diagnostic_death_to_drop_to_wallet_for_owner_and_pet() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_309), "gold309", |player| {
            gold183_diagnostic_reset(player);
            player.inventory = vec![
                gold183_diagnostic_item(0, 457, 999, vec![]),
                gold183_diagnostic_item(1, 1635, 1, vec![]),
            ];
            gold183_diagnostic_gohan(player);
            player.charms.attraction_until_ms = i64::MAX;
            player.pet = Some(basic_pet_snapshot(i8::from(PetStatus::Follow)));
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!("gold183 test player must remain active");
        };
        player.clan_id = Some(ClanId(9_309));
        player.set_clan_bonuses(handler.clan_config.bonuses(9));
    }
    let player = handler.active_player(session.id).unwrap();
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let mob_template_id = handler.catalog().maps[&player.map_id].mob_spawns[0].template_id;
    let mut expected_wallet = 0_i64;
    for killed_by_pet in [false, true] {
        let mut count = 0;
        let mut observed_min = i32::MAX;
        let mut observed_max = 0;
        for _ in 0..500 {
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
                    mob_max_hp: 100_000_000,
                    mob_max_potential: 100,
                    damage: 100_000_000,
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
                    mob_max_hp: 100_000_000,
                    mob_max_potential: 100,
                    damage: 100_000_000,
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
                location: Some(zone),
                map_items: Vec::new(),
            };
            handler.attach_mob_drops(&mut response);
            for item in response.map_items.iter().filter(|item| item.item_type == 9) {
                assert!(
                    (41_970_000..=209_850_000).contains(&item.quantity),
                    "gold183 pet={killed_by_pet} item={item:?}"
                );
                assert_eq!(item.owner, Some(player.id));
                assert!(
                    !handler
                        .pick_map_item(session, i16::try_from(item.id).unwrap(), false)
                        .is_empty()
                );
                expected_wallet += i64::from(item.quantity);
                assert_eq!(
                    handler.active_player(session.id).unwrap().gold,
                    expected_wallet
                );
                count += 1;
                observed_min = observed_min.min(item.quantity);
                observed_max = observed_max.max(item.quantity);
            }
        }
        assert!(
            count > 0,
            "gold183 must generate gold for owner and disciple kills"
        );
        println!(
            "gold183 simulated_deaths=500 pet={killed_by_pet} gold_drops={count} observed={observed_min}..{observed_max} wallet={expected_wallet}"
        );
    }
}
