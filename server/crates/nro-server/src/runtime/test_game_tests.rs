#[test]
fn mob_farm_runtime_base_cap_preserves_gold_and_map_percentage_bonuses() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(9_305), "farm305", |_| {});
    assert!(!handler.test_game.enabled);
    let catalog = handler.catalog();
    for map_id in [1, 2, 3, 4, 63, 105, 155] {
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
        assert!(hits.iter().all(|drop| drop.quantity <= 500_000));
    }
    let map_id = MapId(155);
    let mob_id = catalog.maps[&map_id].mob_spawns[0].template_id;
    let (seed, base) = (0..1_000)
        .find_map(|seed| {
            handler
                .roll_default_mob_gold(map_id, mob_id, seed)
                .filter(|drop| drop.quantity > 250_000)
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
        boosted.quantity > 500_000,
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

fn enable_test_game(handler: &mut RuntimeHandler) {
    handler.test_game = nro_services::test_game::TestGameConfig {
        enabled: true,
        ..nro_services::test_game::TestGameConfig::default()
    };
    let mut catalog = handler.catalog().as_ref().clone();
    nro_services::test_game::prepare_test_game_catalog(&mut catalog, handler.test_game).unwrap();
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
}

fn configure_test_game_player(player: &mut PlayerSnapshot) {
    player.map_id = MapId(5);
    player.position = Position { x: 440, y: 504 };
    player.pet = None;
    player.main_task.id = 30;
    player.inventory.clear();
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 3,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 0,
    });
}

#[test]
fn test_game_runtime_santa_exchange_open_and_duplicate_confirmation_are_safe() {
    use nro_services::test_game::{
        TEST_CADIC_BOX, TEST_CADIC_COSTUME, TEST_GOKU_BOX, TEST_GOKU_COSTUME,
    };
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(9_301), "testbox301", configure_test_game_player);
    enable_test_game(&mut handler);
    for (selection, box_id, costume_id) in [
        (0, TEST_GOKU_BOX, TEST_GOKU_COSTUME),
        (1, TEST_CADIC_BOX, TEST_CADIC_COSTUME),
    ] {
        let before = handler.active_player(session.id).unwrap();
        assert!(!handler.handle_open_npc_menu(session, 39).is_empty());
        assert!(
            !handler
                .handle_confirm_npc_menu(session, 39, selection)
                .is_empty()
        );
        let exchanged = handler.active_player(session.id).unwrap();
        let bars = |player: &PlayerSnapshot| {
            player
                .inventory
                .iter()
                .filter(|item| item.template_id.0 == 457)
                .map(|item| item.quantity)
                .sum::<i32>()
        };
        assert_eq!(bars(&exchanged), bars(&before) - 1);
        assert!(
            exchanged
                .inventory
                .iter()
                .any(|item| item.template_id == box_id)
        );
        handler.handle_confirm_npc_menu(session, 39, selection);
        assert_eq!(
            handler.active_player(session.id).unwrap().inventory,
            exchanged.inventory
        );
        let opened = handler.handle_bag_item_use(session, -1, Some(box_id.0), false);
        assert!(!opened.is_empty());
        let after = handler.active_player(session.id).unwrap();
        assert!(
            !after
                .inventory
                .iter()
                .any(|item| item.template_id == box_id)
        );
        let costume = after
            .inventory
            .iter()
            .find(|item| item.template_id == costume_id)
            .unwrap();
        assert_eq!(costume.quantity, 1);
        assert_eq!(costume.options.len(), 15);
        assert!(costume.options.iter().any(|opt| opt.option_id == 30));
        let hidden_options: Vec<_> = costume.options.iter().filter(|opt| {
            nro_services::test_game::COSTUME_HIDDEN_OPTION_POOL.iter().any(|d| d.option_id == opt.option_id)
        }).collect();
        assert_eq!(hidden_options.len(), 10);
        for opt in hidden_options {
            let def = nro_services::test_game::COSTUME_HIDDEN_OPTION_POOL
                .iter()
                .find(|d| d.option_id == opt.option_id)
                .unwrap();
            assert!((def.min..=def.max).contains(&opt.param));
        }
        assert_eq!((after.gold, after.gems), (before.gold, before.gems));
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn test_game_runtime_rejects_unopened_wrong_npc_and_stale_zone_exchange() {
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(9_302), "testbox302", configure_test_game_player);
    enable_test_game(&mut handler);
    let before = handler.active_player(session.id).unwrap().inventory.clone();
    handler.handle_confirm_npc_menu(session, 39, 0);
    assert_eq!(handler.active_player(session.id).unwrap().inventory, before);
    handler.handle_open_npc_menu(session, 39);
    handler.handle_confirm_npc_menu(session, 13, 0);
    assert_eq!(handler.active_player(session.id).unwrap().inventory, before);
    handler.handle_open_npc_menu(session, 39);
    handler.with_active_player_mut(session.id, |player| player.zone_id = ZoneId(1));
    handler.handle_confirm_npc_menu(session, 39, 0);
    assert_eq!(handler.active_player(session.id).unwrap().inventory, before);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn test_game_runtime_full_bag_exchange_and_opening_do_not_lose_items() {
    use nro_services::test_game::TEST_GOKU_BOX;
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(9_303), "testbox303", |player| {
            configure_test_game_player(player);
            player.inventory_capacity = 1;
            player.inventory_slot_created_at_ms = vec![0];
        });
    enable_test_game(&mut handler);
    let before = handler.active_player(session.id).unwrap().inventory.clone();
    handler.handle_open_npc_menu(session, 39);
    handler.handle_confirm_npc_menu(session, 39, 0);
    assert_eq!(handler.active_player(session.id).unwrap().inventory, before);
    handler.with_active_player_mut(session.id, |player| {
        player.inventory[0].template_id = TEST_GOKU_BOX;
        player.inventory[0].quantity = 2;
        player.inventory[0].options = vec![ItemOption {
            option_id: 30,
            param: 0,
        }];
    });
    let before_open = handler.active_player(session.id).unwrap().inventory.clone();
    handler.handle_bag_item_use(session, -1, Some(TEST_GOKU_BOX.0), false);
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory,
        before_open
    );
    handler.test_game.enabled = false;
    handler.handle_bag_item_use(session, -1, Some(TEST_GOKU_BOX.0), false);
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory,
        before_open
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn test_game_runtime_farming_uses_real_mob_death_and_currency_pickup() {
    assert_mob_farm_runtime_rewards(true, MapId(1), 1);
}

#[test]
fn mob_farm_runtime_gold_and_chill_coins_work_without_test_mode() {
    assert_mob_farm_runtime_rewards(false, MapId(1), 1);
}

#[test]
fn mob_farm_runtime_coin_cap_is_picked_up_without_test_mode() {
    assert_mob_farm_runtime_rewards(false, MapId(155), 15);
}

#[test]
fn test_game_runtime_coin_cap_is_picked_up() {
    assert_mob_farm_runtime_rewards(true, MapId(155), 15);
}

fn assert_mob_farm_runtime_rewards(test_mode: bool, map_id: MapId, expected_coins: i32) {
    let account = 9_304 + i64::from(map_id.0) * 2 + i64::from(test_mode);
    let name = format!("farm{account}");
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(account), &name, |player| {
            player.map_id = map_id;
            player.pet = None;
            player.base_damage = 10_000;
            player.gold = 0;
            player.gems = 0;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    if test_mode {
        enable_test_game(&mut handler);
    }
    handler.test_game.bar_chance_percent = 100;
    handler.chill_coin_drop_percent = 100;
    handler
        .world
        .execute(WorldCommand::ConfigureMobs {
            map_id,
            template_id: None,
            max_hp: Some(200),
            damage_percent: Some(0),
            potential_percent: None,
        })
        .unwrap();
    let catalog = handler.catalog();
    let spawn = &catalog.maps[&map_id].mob_spawns[0];
    let (minimum_gold, maximum_gold) =
        nro_services::mob_farm::mob_gold_range(&catalog, map_id, spawn.template_id).unwrap();
    let position = spawn.position;
    handler.handle_move(session, position.x, Some(position.y));
    let context = handler.capture_combat_context(session.id).unwrap();
    let action = context
        .authorization
        .authorize(WorldCommand::AttackMobWithState {
            player_id: context.player_id(),
            mob_index: 0,
            combat_state: context.combat_state,
        })
        .unwrap();
    let first_hit = handler
        .world
        .execute(WorldCommand::PlayerCombatAction { action })
        .unwrap();
    assert!(
        first_hit.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobDamaged {
                died: false,
                hp_remaining: 1,
                ..
            }
        )),
        "Java's first-hit one-shot protection must remain active: {first_hit:?}"
    );
    handler.apply_world_response(&first_hit);
    thread::sleep(Duration::from_millis(1_100));
    let context = handler.capture_combat_context(session.id).unwrap();
    let action = context
        .authorization
        .authorize(WorldCommand::AttackMobWithState {
            player_id: context.player_id(),
            mob_index: 0,
            combat_state: context.combat_state,
        })
        .unwrap();
    let mut response = handler
        .world
        .execute(WorldCommand::PlayerCombatAction { action })
        .unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MobDamaged { died: true, .. }))
    );
    handler.attach_mob_drops(&mut response);
    let drop_count = response.map_items.len();
    handler.attach_mob_drops(&mut response);
    assert_eq!(response.map_items.len(), drop_count);
    let gold: Vec<_> = response
        .map_items
        .iter()
        .filter(|item| [76, 188, 189, 190].contains(&item.template_id.0))
        .cloned()
        .collect();
    assert!(gold.len() <= 1, "must not add a second test gold reward");
    assert!(
        gold.iter()
            .all(|item| (minimum_gold..=maximum_gold).contains(&item.quantity))
    );
    let gems: Vec<_> = response
        .map_items
        .iter()
        .filter(|item| item.template_id.0 == 77)
        .cloned()
        .collect();
    let bars: Vec<_> = response
        .map_items
        .iter()
        .filter(|item| item.template_id.0 == 457)
        .cloned()
        .collect();
    assert_eq!(gems.len(), usize::from(test_mode));
    assert_eq!(bars.len(), usize::from(test_mode));
    assert!(gems.iter().all(|item| (100..=300).contains(&item.quantity)));
    let coins: Vec<_> = response
        .map_items
        .iter()
        .filter(|item| item.template_id.0 == 1705)
        .cloned()
        .collect();
    assert_eq!(coins.len(), 1);
    assert_eq!(coins[0].quantity, expected_coins);
    let before = handler.active_player(session.id).unwrap();
    for item in gold.iter().chain(&gems).chain(&bars).chain(&coins) {
        assert_eq!(item.owner, Some(before.id));
        assert!(
            !handler
                .pick_map_item(session, i16::try_from(item.id).unwrap(), false)
                .is_empty()
        );
    }
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        after.gold - before.gold,
        gold.iter()
            .map(|item| i64::from(item.quantity))
            .sum::<i64>()
    );
    assert_eq!(
        after.gems - before.gems,
        gems.iter()
            .map(|item| i64::from(item.quantity))
            .sum::<i64>()
    );
    assert_eq!(
        after
            .inventory
            .iter()
            .filter(|item| item.template_id.0 == 457)
            .map(|item| item.quantity)
            .sum::<i32>(),
        i32::from(test_mode)
    );
    assert_eq!(
        after
            .inventory
            .iter()
            .filter(|item| item.template_id.0 == 1705)
            .map(|item| item.quantity)
            .sum::<i32>(),
        expected_coins
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
