const SANTA_ONLY_TEST_ITEMS: [i16; 10] =
    [457, 1535, 1553, 1590, 1591, 1592, 1594, 1635, 1693, 1696];

#[test]
fn santa_shop_village_merchants_only_show_their_own_shop_and_close() {
    for (npc_id, map, gender) in [
        (7, 0, Gender::Earth),
        (8, 7, Gender::Namek),
        (9, 14, Gender::Saiyan),
    ] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(90_000 + i64::from(npc_id)), "ownshop", |player| {
                player.map_id = MapId(map);
                player.gender = gender;
                player.main_task.id = 10;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = open_npc(&handler, session, npc_id);
        let menu = messages
            .iter()
            .find(|message| message.command == 32)
            .unwrap();
        assert_eq!(decode_npc_menu(menu).2, ["Cửa\nhàng", "Từ chối"]);
        let closed = select_npc(&handler, session, npc_id, 1);
        assert!(!closed.iter().any(|message| message.command == -44));
        let player = handler.active_player(session.id).unwrap();
        assert_eq!(handler.opened_shop_id(session.id, &player), None);
    }
}

#[test]
fn santa_shop_wrong_race_merchants_only_close_without_opening_santa() {
    for (npc_id, map, gender) in [
        (7, 0, Gender::Namek),
        (8, 7, Gender::Earth),
        (9, 14, Gender::Earth),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(90_100 + i64::from(npc_id)),
            "wrongshop",
            |player| {
                player.map_id = MapId(map);
                player.gender = gender;
                player.main_task.id = 10;
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = open_npc(&handler, session, npc_id);
        let menu = messages
            .iter()
            .find(|message| message.command == 32)
            .unwrap();
        assert_eq!(decode_npc_menu(menu).2, ["Đóng"]);
        let closed = select_npc(&handler, session, npc_id, 0);
        assert!(!closed.iter().any(|message| message.command == -44));
    }
}

#[test]
fn santa_shop_elders_do_not_offer_santa_or_open_it_when_closing() {
    for (npc_id, gender) in [
        (QUY_LAO_KAME_NPC_ID, Gender::Earth),
        (TRUONG_LAO_GURU_NPC_ID, Gender::Namek),
        (VUA_VEGETA_NPC_ID, Gender::Saiyan),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(90_200 + i64::from(npc_id)),
            "eldershop",
            |player| {
                player.map_id = MapId(0);
                player.gender = gender;
                player.main_task.id = 10;
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let player = handler.active_player(session.id).unwrap();
        let messages = handler.handle_open_home_elder_menu(session, &player, npc_id);
        let options = decode_npc_menu(&messages[0]).2;
        let expected = if npc_id == QUY_LAO_KAME_NPC_ID {
            vec!["Nói\nchuyện", "Cửa hàng\nSự Kiện", "Từ chối"]
        } else {
            vec!["Nói\nchuyện", "Từ chối"]
        };
        assert_eq!(options, expected);
        let pending = handler.open_npc_menus.lock().unwrap()[&session.id];
        let closed = handler.handle_home_elder_menu_selection(
            session,
            &player,
            pending,
            HomeElderMenu::Base,
            options.len() - 1,
        );
        assert!(!closed.iter().any(|message| message.command == -44));
    }
}

#[test]
fn santa_shop_filters_exclusives_and_one_gem_costumes_across_all_tabs() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(90_300), "shopcatalog", |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let catalog = handler.catalog();
    for shop in catalog.shops.values() {
        let mut expected = shop.clone();
        for tab in &mut expected.tabs {
            tab.offers.retain(|offer| {
                let exclusive = shop.npc_id != NpcTemplateId(39)
                    && SANTA_ONLY_TEST_ITEMS.contains(&offer.item_id.0);
                let withdrawn = catalog.items[&offer.item_id].item_type == 5
                    && (offer.currency_type, offer.cost) == (1, 1)
                    && shop.tag_name != "SANTA_HEAD"
                    && (shop.shop_type == 0 || offer.icon_item_id.0 == 0);
                !exclusive && !withdrawn
            });
        }
        assert_eq!(
            handler.live_shop_template(shop.id),
            Some(expected),
            "shop {}",
            shop.id
        );
    }
}

#[test]
fn santa_shop_rejects_one_gem_costumes_in_old_snapshots_and_live_overrides() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_302), "costumeshop", |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gems = 10_000;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let item_id = ItemTemplateId(618);
    for (currency_type, cost, listed) in [(0, 1, true), (3, 1, true), (1, 2, true), (1, 1, false)] {
        handler
            .live_ops
            .mutate(|state| {
                state.shop_overrides.insert(
                    (25, item_id.0),
                    LiveShopOfferOverride {
                        shop_id: 25,
                        tab_id: 30,
                        item_id,
                        icon_item_id: ItemTemplateId(0),
                        currency_type,
                        cost,
                        is_new: false,
                        is_sell: true,
                        options: Vec::new(),
                        removed: false,
                    },
                );
                Ok(())
            })
            .unwrap();
        let shop = handler.live_shop_template(25).unwrap();
        assert_eq!(find_shop_offer(&shop, item_id).is_some(), listed);
        assert_eq!(
            handler.live_shop_template_for_tag("SANTA_PHUKIEN"),
            Some(shop)
        );
    }

    // Simulate a player who opened the unfiltered shop before the withdrawal.
    mark_shop_open(&handler, session, 25);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!("missing active player");
        };
        let opened = Arc::make_mut(player.opened_shop.as_mut().unwrap());
        let offer = opened
            .shop
            .tabs
            .iter_mut()
            .flat_map(|tab| &mut tab.offers)
            .find(|offer| offer.item_id == item_id)
            .unwrap();
        offer.currency_type = 1;
        offer.cost = 1;
    }
    let before = handler.active_player(session.id).unwrap();
    let messages = buy_shop_item_request(&handler, session, 1, item_id.0);
    assert!(messages.iter().any(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn santa_shop_admin_hides_withdrawn_offers_and_accepts_other_prices() {
    use crate::admin_runtime::AdminRuntimeCommand;
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(90_303), "shopadmin", |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut command = AdminRuntimeCommand {
        id: "shop-test".to_owned(),
        action: "shop.upsert".to_owned(),
        fields: [
            ("shop_id", "9"),
            ("tab_id", "19"),
            ("item_id", "1813"),
            ("currency_type", "1"),
            ("cost", "1"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    };
    let execute = |cmd: &AdminRuntimeCommand| {
        serde_json::from_str::<serde_json::Value>(&handler.execute_admin_runtime_command(cmd))
            .unwrap()
    };
    assert_eq!(execute(&command)["success"], false);
    assert!(handler.live_ops.read().shop_overrides.is_empty());
    command.fields.insert("cost".to_owned(), "200".to_owned());
    let result = execute(&command);
    assert_eq!(result["success"], true);
    let shops = result["data"]["shops"].as_array().unwrap();
    let santa = shops.iter().find(|shop| shop["id"] == 9).unwrap();
    let tab = santa["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tab| tab["id"] == 19)
        .unwrap();
    let offers = tab["offers"].as_array().unwrap();
    assert!(offers.iter().all(|offer| offer["item_id"] != 1813));
    assert!(offers.iter().any(|offer| offer["item_id"] == 1814));
    let shop = handler.live_shop_template(9).unwrap();
    assert_eq!(
        find_shop_offer(&shop, ItemTemplateId(1813)).unwrap().cost,
        200
    );
}

#[test]
fn santa_shop_exclusivity_applies_after_live_shop_overrides() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(90_301), "shopoverride", |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for shop_id in [1, 9] {
        let tab_id = handler.catalog().shops[&shop_id].tabs[0].id;
        handler
            .live_ops
            .mutate(|state| {
                state.shop_overrides.insert(
                    (shop_id, 1635),
                    LiveShopOfferOverride {
                        shop_id,
                        tab_id,
                        item_id: ItemTemplateId(1635),
                        icon_item_id: ItemTemplateId(1635),
                        currency_type: 0,
                        cost: 777,
                        is_new: false,
                        is_sell: true,
                        options: Vec::new(),
                        removed: false,
                    },
                );
                Ok(())
            })
            .unwrap();
        let shop = handler.live_shop_template(shop_id).unwrap();
        let offer = find_shop_offer(&shop, ItemTemplateId(1635));
        if shop_id == 9 {
            assert_eq!(offer.unwrap().cost, 777);
        } else {
            assert!(offer.is_none());
        }
    }
}

#[test]
fn santa_shop_village_purchases_reject_exclusive_items_even_in_old_snapshots() {
    for (shop_id, gender) in [(1, Gender::Earth), (2, Gender::Namek), (3, Gender::Saiyan)] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(90_400 + i64::from(shop_id)),
            "shopguard",
            |player| {
                player.gender = gender;
                player.map_id = MapId(0);
                player.gold = 1_000_000_000_000;
                player.gems = 1_000_000;
                player.ruby = 1_000_000;
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        mark_shop_open(&handler, session, shop_id);
        let before = handler.active_player(session.id).unwrap();
        for item_id in SANTA_ONLY_TEST_ITEMS {
            let messages = buy_shop_item_request(&handler, session, 0, item_id);
            assert!(messages.iter().any(|message| message.command == -25));
            assert_eq!(
                handler.active_player(session.id).unwrap(),
                before,
                "shop {shop_id}, item {item_id}"
            );
        }
    }
}

#[test]
fn santa_shop_keeps_one_gem_non_costumes_and_can_sell_four_leaf_clover() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_500), "santastill", |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gold = 1_000_000_000;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let menu = open_npc(&handler, session, 39);
    let options = decode_npc_menu(menu.iter().find(|message| message.command == 32).unwrap()).2;
    assert!(options[0].contains("Santa"));
    let messages = select_npc(&handler, session, 39, 0);
    let items = decode_normal_shop_item_ids(
        messages
            .iter()
            .find(|message| message.command == -44)
            .unwrap(),
    );
    for item_id in [457, 1635, 1814] {
        assert!(items.contains(&item_id));
    }
    assert!(!items.contains(&1763));
    assert!(!items.contains(&1813));
    let before = handler.active_player(session.id).unwrap();
    let shop = handler.live_shop_template(9).unwrap();
    let cost = find_shop_offer(&shop, ItemTemplateId(1635)).unwrap().cost;
    buy_shop_item_request(&handler, session, 0, 1635);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gold, before.gold - cost);
    assert!(
        after
            .inventory
            .iter()
            .any(|item| item.template_id == ItemTemplateId(1635))
    );
}

#[test]
fn santa_shop_sells_disciple_double_and_treasure_map() {
    let catalog = active_test_catalog();
    let (handler, session, running, worker) = active_test_runtime_with_catalog(
        AccountId(90_503),
        "santapetsupport",
        None,
        catalog,
        |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gold = 20_000_000;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        },
    );
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 39);
    let messages = select_npc(&handler, session, 39, 0);
    let items = decode_normal_shop_item_ids(
        messages.iter().find(|message| message.command == -44).unwrap(),
    );
    for item_id in [1628, TREASURE_MAP_ITEM_ID] {
        assert!(items.contains(&item_id));
        assert!(buy_shop_item_request(&handler, session, 0, item_id)
            .iter()
            .any(|message| message.command == -36));
    }
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.gold, 0);
    let buff_slot = player.inventory.iter()
        .find(|item| item.template_id == ItemTemplateId(1628))
        .unwrap().slot;
    assert_eq!(inventory_template_quantity(&player, ItemTemplateId(TREASURE_MAP_ITEM_ID)), 1);
    let result = item_action_request(&handler, session, 0, 1, i8::try_from(buff_slot).unwrap());
    let mut timer = result.iter()
        .find(|message| message.command == -106)
        .unwrap().reader();
    assert_eq!(timer.read_i16().unwrap(), 13_540);
    assert_eq!(timer.read_i16().unwrap(), 1_800);
    let player = handler.active_player(session.id).unwrap();
    assert!(player.item_time.legacy_effect_active(
        LegacyItemTimeEffect::DiscipleDouble,
        unix_time_millis(),
    ));
    assert_eq!(inventory_template_quantity(&player, ItemTemplateId(TREASURE_MAP_ITEM_ID)), 1);
}

#[test]
fn santa_shop_sells_equipment_drop_ticket_and_starts_thirty_minute_timer() {
    use nro_domain::santa_consumables::{
        EQUIPMENT_DROP_TICKET_ICON_ID, EQUIPMENT_DROP_TICKET_TEMPLATE_ID,
    };
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_502), "santadropticket", |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gold = 10_000_000;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_npc(&handler, session, 39);
    let messages = select_npc(&handler, session, 39, 0);
    let items = decode_normal_shop_item_ids(
        messages.iter().find(|message| message.command == -44).unwrap(),
    );
    assert!(items.contains(&EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0));
    assert!(buy_shop_item_request(&handler, session, 0, EQUIPMENT_DROP_TICKET_TEMPLATE_ID.0)
        .iter().any(|message| message.command == -36));
    let messages = item_action_request(&handler, session, 0, 1, 0);
    let timer = messages.iter().find(|message| message.command == -106).unwrap();
    let mut reader = timer.reader();
    assert_eq!(reader.read_i16().unwrap(), EQUIPMENT_DROP_TICKET_ICON_ID);
    assert_eq!(reader.read_i16().unwrap(), 1_800);
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.gold, 0);
    assert!(player.inventory.is_empty());
    assert!(player.item_time.legacy_effect_active(
        LegacyItemTimeEffect::EquipmentDropTicket,
        unix_time_millis(),
    ));
}

#[test]
fn santa_shop_consumables_apply_to_equipped_and_running_training_armor() {
    use nro_domain::santa_consumables::{
        CRYSTAL_CAPSULE_TEMPLATE_ID, TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
    };
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_501), "santaconsume", |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gold = 1_000_000_000;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
            player.equipment.clear();
            player.equipment_slot_created_at_ms.fill(0);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    open_npc(&handler, session, 39);
    let messages = select_npc(&handler, session, 39, 0);
    let items = decode_normal_shop_item_ids(
        messages
            .iter()
            .find(|message| message.command == -44)
            .unwrap(),
    );
    for id in [
        TRAINING_ARMOR_CHARGE_TEMPLATE_ID,
        CRYSTAL_CAPSULE_TEMPLATE_ID,
    ] {
        assert!(items.contains(&id.0));
        assert!(
            buy_shop_item_request(&handler, session, 0, id.0)
                .iter()
                .any(|message| message.command == -36)
        );
    }
    assert_eq!(handler.active_player(session.id).unwrap().gold, 890_000_000);
    assert!(
        !item_action_request(&handler, session, 0, 1, 0)
            .iter()
            .any(|message| message.command == -36)
    );
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory[0].quantity,
        1
    );

    handler
        .with_active_player_mut(session.id, |player| {
            player.equipment.push(ItemStack {
                slot: 6,
                template_id: nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID,
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 9,
                    param: 850,
                }],
                created_at_ms: 0,
            });
        })
        .unwrap();
    let messages = item_action_request(&handler, session, 0, 1, 0);
    assert!(messages.iter().any(|message| message.command == -36));
    assert!(messages.iter().any(|message| message.command == -37));
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.equipment[0].options[0].param, 950);
    assert_eq!(player.inventory[0].template_id, CRYSTAL_CAPSULE_TEMPLATE_ID);

    assert!(
        item_action_request(&handler, session, 0, 1, 0)
            .iter()
            .any(|message| message.command == -36)
    );
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .iter()
            .all(|item| item.template_id != CRYSTAL_CAPSULE_TEMPLATE_ID)
    );

    handler
        .with_active_player_mut(session.id, |player| {
            player.equipment[0].options[0].param = 9;
            player.refresh_derived_vitals_at(unix_time_millis());
        })
        .unwrap();
    assert!(
        buy_shop_item_request(&handler, session, 0, TRAINING_ARMOR_CHARGE_TEMPLATE_ID.0)
            .iter()
            .any(|message| message.command == -36)
    );
    assert!(
        transfer_item_request(&handler, session, 5, 6)
            .iter()
            .any(|message| message.command == -37)
    );

    let before = handler.active_player(session.id).unwrap();
    let charge_slot = before
        .inventory
        .iter()
        .find(|item| item.template_id == TRAINING_ARMOR_CHARGE_TEMPLATE_ID)
        .unwrap()
        .slot;
    let now_ms = unix_time_millis();
    let attack = before.derived_stats_at(now_ms).attack;
    let messages = item_action_request(&handler, session, 0, 1, i8::try_from(charge_slot).unwrap());
    assert!(messages.iter().any(|message| message.command == -36));
    let mut after = handler.active_player(session.id).unwrap();
    assert!(after.equipment.is_empty());
    let active_armor = after
        .inventory
        .iter()
        .find(|item| item.template_id == nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID)
        .unwrap();
    assert_eq!(active_armor.options[0].param, 109);
    assert_eq!(after.derived_stats_at(now_ms).attack, attack);
    for _ in 0..9 {
        after.sweep_training_armor();
    }
    after.refresh_derived_vitals_at(now_ms);
    assert_eq!(after.derived_stats_at(now_ms).attack, attack);
    assert_eq!(
        after
            .inventory
            .iter()
            .find(|item| item.template_id == nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID)
            .unwrap()
            .options[0]
            .param,
        100
    );
}
