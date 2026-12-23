struct CrystalCombineRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for CrystalCombineRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn flat_crystal_cases() -> [(i16, i16, i16, i32, &'static str); 3] {
    [
        (1790, 14778, 6, 2_000, "+2000 HP"),
        (1791, 14779, 7, 2_000, "+2000 KI"),
        (1792, 14780, 0, 500, "+500 sức đánh"),
    ]
}

#[test]
fn dragon_balls_insert_the_legacy_star_bonus_and_consume_one_ball() {
    for (template_id, option_id, param) in [
        (14, 108, 2),
        (15, 94, 2),
        (16, 50, 3),
        (17, 81, 5),
        (18, 80, 5),
        (19, 103, 5),
        (20, 77, 5),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(99_500 + i64::from(template_id)),
            "ballinsert",
            |player| {
                flat_crystal_fixture(player, template_id, 1);
                player.inventory[1].options.push(ItemOption {
                    option_id: 50,
                    param: 99,
                });
            },
        );
        let _runtime = CrystalCombineRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let before = handler.active_player(session.id).unwrap();
        assert_eq!(handler.crystal_insert_slots(&before, &[0, 1]), Some((0, 1)));
        assert_eq!(handler.crystal_insert_slots(&before, &[1, 0]), Some((0, 1)));
        assert_eq!(handler.crystal_insert_slots(&before, &[1, 1]), None);
        assert_eq!(
            handler.crystal_option_for_item(&before.inventory[1]),
            Some((ItemOption { option_id, param }, false))
        );
        let menu = handler.handle_combine_request(session, 1, &[1, 0]);
        assert!(menu.iter().any(|message| message.command == 32));
        let messages = handler.handle_ep_sao_combine(session, 0, 1);
        let after = handler.active_player(session.id).unwrap();
        assert!(messages.iter().any(|message| message.command == -81));
        assert!(messages.contains(&encode_currency(&after, handler.client_version(session.id))));
        assert_eq!(
            after.inventory[1].quantity,
            before.inventory[1].quantity - 1
        );
        assert_eq!(after.gems + after.ruby, before.gems + before.ruby - 10);
        assert_eq!(
            RuntimeHandler::crystal_star_state(&after.inventory[0]),
            (1, 1)
        );
        assert!(
            after.inventory[0]
                .options
                .contains(&ItemOption { option_id, param })
        );
        assert!(
            !after.inventory[0]
                .options
                .iter()
                .any(|option| option.param == 99)
        );
        let rejected = handler.handle_ep_sao_combine(session, 0, 1);
        assert!(!rejected.iter().any(|message| message.command == -81));
        assert_eq!(handler.active_player(session.id).unwrap(), after);
    }
}

fn reported_dragon_ball_crystal_fixture(player: &mut PlayerSnapshot) {
    flat_crystal_fixture(player, 16, 6);
    player.map_id = MapId(5);
    player.inventory_capacity = 100;
    player.inventory_slot_created_at_ms.resize(100, 0);
    player.inventory[0].slot = 54;
    player.inventory[0].template_id = ItemTemplateId(152);
    player.inventory[0].options.extend([
        ItemOption {
            option_id: 47,
            param: 24,
        },
        ItemOption {
            option_id: 132,
            param: 0,
        },
        ItemOption {
            option_id: 144,
            param: 0,
        },
        ItemOption {
            option_id: 30,
            param: 0,
        },
    ]);
    player.inventory[1].slot = 46;
    player.inventory[1].quantity = 1_623;
    player.inventory[1].options = vec![ItemOption {
        option_id: 73,
        param: 0,
    }];
    player.inventory_slot_created_at_ms[54] = 1;
    player.inventory_slot_created_at_ms[46] = 1;
}

fn open_crystal_insert_from_ba_hat_mit(handler: &RuntimeHandler, session: SessionContext) {
    let base = open_npc(handler, session, BA_HAT_MIT_NPC_ID);
    assert!(base.iter().any(|message| message.command == 32));
    let submenu = select_npc(handler, session, BA_HAT_MIT_NPC_ID, 0);
    let (_, _, options) = decode_npc_menu(
        submenu
            .iter()
            .find(|message| message.command == 32)
            .unwrap(),
    );
    assert_eq!(options[0], "Ép sao\ntrang bị");
    let tab = select_npc(handler, session, BA_HAT_MIT_NPC_ID, 0);
    let mut reader = tab
        .iter()
        .find(|message| message.command == -81)
        .unwrap()
        .reader();
    assert_eq!(reader.read_i8().unwrap(), 0);
    assert!(
        reader
            .read_utf()
            .unwrap()
            .contains("Ngọc Rồng từ 1 đến 7 sao")
    );
    assert!(matches!(
        handler
            .open_npc_menus
            .lock()
            .unwrap()
            .get(&session.id)
            .map(|pending| pending.context),
        Some(OpenNpcMenuContext::Combine(CombineOperation::CrystalInsert))
    ));
}

fn request_crystal_combine(
    handler: &RuntimeHandler,
    session: SessionContext,
    item_indices: &[i8],
) -> Vec<Message> {
    let mut request = MessageWriter::new();
    request.write_i8(1);
    request.write_i8(i8::try_from(item_indices.len()).unwrap());
    for &slot in item_indices {
        request.write_i8(slot);
    }
    handler.handle(session, request.into_message(-81))
}

fn request_auto_crystal(
    handler: &RuntimeHandler,
    session: SessionContext,
    target: u8,
    selection: &[(i8, i16)],
) -> (Vec<Message>, String, String) {
    let mut request = MessageWriter::new();
    request.write_u8(10);
    request.write_u8(target);
    request.write_u8(u8::try_from(selection.len()).unwrap());
    for &(slot, template_id) in selection {
        request.write_i8(slot);
        request.write_i16(template_id);
    }
    let messages = handler.handle(session, request.into_message(-81));
    let result = messages
        .iter()
        .filter(|msg| msg.command == -81 && msg.payload.first() == Some(&11))
        .collect::<Vec<_>>();
    assert_eq!(result.len(), 1);
    let mut reader = result[0].reader();
    assert_eq!(reader.read_u8().unwrap(), 11);
    let summary = reader.read_utf().unwrap();
    let detail = reader.read_utf().unwrap();
    assert_eq!(reader.remaining(), 0);
    (messages, summary, detail)
}

#[test]
fn auto_crystal_menu_keeps_manual_options_and_applies_only_the_confirmed_target() {
    for insert in [false, true] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(99_570 + i64::from(insert)),
            "automenustar",
            |player| {
                flat_crystal_fixture(player, 16, 3);
                player.map_id = MapId(5);
                player.gold = 100_000_000;
            },
        );
        let _runtime = CrystalCombineRuntimeGuard {
            running,
            worker: Some(worker),
        };
        mark_v231_client(&handler, session);
        handler
            .client_profiles
            .lock()
            .unwrap()
            .get_mut(&session.id)
            .unwrap()
            .platform
            .push_str("|autocrystalmenu");
        handler.combine_config.write().unwrap().pha_le_hoa_ratios = [100.0; 8];

        if insert {
            open_crystal_insert_from_ba_hat_mit(&handler, session);
        } else {
            open_npc(&handler, session, BA_HAT_MIT_NPC_ID);
            select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
            select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 1);
            let opened = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
            assert!(
                !opened
                    .iter()
                    .any(|msg| msg.command == -81 && msg.payload.first() == Some(&10))
            );
        }
        let before = handler.active_player(session.id).unwrap();
        let slots: &[i8] = if insert { &[0, 1] } else { &[0] };
        let preview = request_crystal_combine(&handler, session, slots);
        let (_, _, options) =
            decode_npc_menu(preview.iter().find(|msg| msg.command == 32).unwrap());
        let (cancel, auto, target_index) = if insert { (1, 2, 1) } else { (3, 4, 0) };
        assert_eq!(options[cancel], "Từ chối");
        assert!(options[auto].contains("Auto"));
        let targets = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, auto as i8);
        let (_, _, stars) = decode_npc_menu(targets.iter().find(|msg| msg.command == 32).unwrap());
        assert_eq!(stars[target_index], if insert { "2 sao" } else { "4 sao" });
        assert_eq!(handler.active_player(session.id).unwrap(), before);

        let result = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, target_index as i8);
        assert!(
            result
                .iter()
                .any(|msg| msg.command == -81 && msg.payload.first() == Some(&11))
        );
        let after = handler.active_player(session.id).unwrap();
        assert_eq!(
            RuntimeHandler::crystal_star_state(&after.inventory[0]),
            if insert { (2, 3) } else { (0, 4) }
        );
        assert_eq!(
            after.gold,
            before.gold - if insert { 0 } else { 40_000_000 }
        );
        select_npc(&handler, session, BA_HAT_MIT_NPC_ID, target_index as i8);
        assert_eq!(handler.active_player(session.id).unwrap(), after);
    }
}

#[test]
fn auto_crystal_drilling_checks_context_and_charges_only_affordable_levels() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_560), "autodrill", |player| {
            flat_crystal_fixture(player, 16, 0);
            player.map_id = MapId(5);
            player.gold = 16_000_000;
        });
    let _runtime = CrystalCombineRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.combine_config.write().unwrap().pha_le_hoa_ratios = [100.0; 8];
    let before = handler.active_player(session.id).unwrap();
    let (_, reason, _) = request_auto_crystal(&handler, session, 3, &[(0, 0)]);
    assert!(reason.contains("mở lại"));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    open_npc(&handler, session, BA_HAT_MIT_NPC_ID);
    select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
    select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 1);
    let opened = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
    assert!(opened.contains(&Message::new(-81, vec![10, 1, 8])));
    let (_, reason, _) = request_auto_crystal(&handler, session, 3, &[(0, 99)]);
    assert!(reason.contains("thay đổi"));
    assert_eq!(handler.active_player(session.id).unwrap(), before);

    let (messages, summary, detail) = request_auto_crystal(&handler, session, 3, &[(0, 0)]);
    assert_eq!(summary, "Thiếu vàng · 2/3 lỗ · 2 lần");
    assert!(detail.contains("lỗ 1: 1, lỗ 2: 1"));
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gold, before.gold - 15_000_000);
    assert_eq!(after.gems, before.gems - 3);
    assert_eq!(
        RuntimeHandler::crystal_star_state(&after.inventory[0]),
        (0, 2)
    );
    assert!(messages.contains(&encode_currency(&after, handler.client_version(session.id))));
    assert!(messages.contains(&encode_item_bag_update(&handler.catalog(), &after).unwrap()));
    let (_, reason, _) = request_auto_crystal(&handler, session, 3, &[(0, 0)]);
    assert!(reason.contains("Thiếu vàng"));
    assert_eq!(handler.active_player(session.id).unwrap(), after);
}

#[test]
fn auto_crystal_insert_stops_at_the_requested_star_and_uses_only_selected_stack() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_561), "autoinsert", |player| {
            flat_crystal_fixture(player, 16, 5);
            player.map_id = MapId(5);
            player.inventory[1].quantity = 2;
            let mut other_material = player.inventory[1].clone();
            other_material.slot = 2;
            player.inventory.push(other_material);
        });
    let _runtime = CrystalCombineRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_crystal_insert_from_ba_hat_mit(&handler, session);
    let before = handler.active_player(session.id).unwrap();
    let (_, summary, _) = request_auto_crystal(&handler, session, 1, &[(1, 16), (0, 0)]);
    assert_eq!(summary, "Đã ép 1/1 sao");
    let once = handler.active_player(session.id).unwrap();
    assert_eq!(once.inventory[1].quantity, 1);
    assert_eq!(once.gems, before.gems - 5);
    assert_eq!(once.ruby, 0);
    let (_, summary, detail) = request_auto_crystal(&handler, session, 3, &[(0, 0), (1, 16)]);
    assert_eq!(summary, "Đã ép 2/3 sao");
    assert!(detail.contains("không còn trong hành trang"));
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        RuntimeHandler::crystal_star_state(&after.inventory[0]),
        (2, 5)
    );
    assert!(after.inventory[0].options.contains(&ItemOption {
        option_id: 50,
        param: 6
    }));
    assert_eq!(
        after
            .inventory
            .iter()
            .find(|item| item.slot == 2)
            .unwrap()
            .quantity,
        2
    );
    assert!(!after.inventory.iter().any(|item| item.slot == 1));
    assert_eq!(after.gems, once.gems - 10);
    let (_, _, _) = request_auto_crystal(&handler, session, 3, &[(0, 0), (1, 16)]);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
}

#[test]
fn crystal_insert_three_star_dragon_ball_through_the_npc_menu_with_real_bag_slots() {
    for item_indices in [[54, 46], [46, 54]] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(99_540),
            "ballslots",
            reported_dragon_ball_crystal_fixture,
        );
        let _runtime = CrystalCombineRuntimeGuard {
            running,
            worker: Some(worker),
        };
        open_crystal_insert_from_ba_hat_mit(&handler, session);
        let before = handler.active_player(session.id).unwrap();
        let preview = request_crystal_combine(&handler, session, &item_indices);
        let (_, title, _) = decode_npc_menu(
            preview
                .iter()
                .find(|message| message.command == 32)
                .unwrap(),
        );
        assert!(title.contains("Ngọc Rồng 3 sao"));
        assert!(title.contains("+3% sức đánh"));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        let cancelled = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 1);
        assert!(!cancelled.contains(&encode_combine_success()));
        assert_eq!(handler.active_player(session.id).unwrap(), before);

        open_crystal_insert_from_ba_hat_mit(&handler, session);
        let preview = request_crystal_combine(&handler, session, &item_indices);
        assert!(preview.iter().any(|message| message.command == 32));
        let messages = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
        assert!(messages.contains(&encode_combine_success()));
        let after = handler.active_player(session.id).unwrap();
        let equipment = after.inventory.iter().find(|item| item.slot == 54).unwrap();
        assert_eq!(RuntimeHandler::crystal_star_state(equipment), (1, 6));
        assert!(equipment.options.contains(&ItemOption {
            option_id: 50,
            param: 3
        }));
        assert!(equipment.options.contains(&ItemOption {
            option_id: 47,
            param: 24
        }));
        assert_eq!(
            after
                .inventory
                .iter()
                .find(|item| item.slot == 46)
                .unwrap()
                .quantity,
            1_622
        );
        assert_eq!(after.gems + after.ruby, before.gems + before.ruby - 10);
        assert_eq!(after.gold, before.gold);
        assert!(messages.contains(&encode_currency(&after, handler.client_version(session.id))));
        let stale_confirmation = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
        assert!(!stale_confirmation.contains(&encode_combine_success()));
        assert_eq!(handler.active_player(session.id).unwrap(), after);
    }
}

#[test]
fn crystal_insert_single_equipment_explains_the_missing_material_and_allows_retry() {
    let (handler, session, running, worker) = active_test_runtime(
        AccountId(99_541),
        "ballmissing",
        reported_dragon_ball_crystal_fixture,
    );
    let _runtime = CrystalCombineRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_crystal_insert_from_ba_hat_mit(&handler, session);
    let before = handler.active_player(session.id).unwrap();
    let messages = request_crystal_combine(&handler, session, &[54]);
    assert!(!messages.iter().any(|message| message.command == 32));
    let notice = messages
        .iter()
        .find(|message| message.command == -25)
        .unwrap();
    let text = notice.reader().read_utf().unwrap();
    assert!(text.contains("2 vật phẩm"));
    assert!(text.contains("Ngọc Rồng"));
    assert!(text.contains("Pha lê hoá trang bị"));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    let retried = request_crystal_combine(&handler, session, &[54, 46]);
    assert!(retried.iter().any(|message| message.command == 32));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn crystalization_single_equipment_uses_its_own_npc_menu() {
    let (handler, session, running, worker) = active_test_runtime(
        AccountId(99_542),
        "crystalroute",
        reported_dragon_ball_crystal_fixture,
    );
    let _runtime = CrystalCombineRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let base = open_npc(&handler, session, BA_HAT_MIT_NPC_ID);
    assert!(base.iter().any(|message| message.command == 32));
    let submenu = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
    assert!(submenu.iter().any(|message| message.command == 32));
    let methods = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 1);
    assert!(methods.iter().any(|message| message.command == 32));
    let tab = select_npc(&handler, session, BA_HAT_MIT_NPC_ID, 0);
    assert!(tab.iter().any(|message| message.command == -81));
    assert!(matches!(
        handler
            .open_npc_menus
            .lock()
            .unwrap()
            .get(&session.id)
            .map(|pending| pending.context),
        Some(OpenNpcMenuContext::Combine(CombineOperation::Crystalize))
    ));
    let before = handler.active_player(session.id).unwrap();
    let preview = request_crystal_combine(&handler, session, &[54]);
    assert!(preview.iter().any(|message| message.command == 32));
    assert!(!preview.iter().any(|message| message.command == -25));
    assert!(matches!(
        handler
            .open_npc_menus
            .lock()
            .unwrap()
            .get(&session.id)
            .map(|pending| pending.context),
        Some(OpenNpcMenuContext::BaHatMit(BaHatMitMenu::StartCombine {
            slot: 54
        }))
    ));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}
#[test]
fn crystalization_publishes_the_authoritative_wallet_after_every_attempt() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_530), "crystalwallet", |player| {
            flat_crystal_fixture(player, 16, 0);
            player.gold = 100_000_000;
            player.gems = 100;
        });
    let _runtime = CrystalCombineRuntimeGuard {
        running,
        worker: Some(worker),
    };
    {
        let mut config = handler.combine_config.write().unwrap();
        config.pha_le_hoa_golds.fill(123);
        config.pha_le_hoa_gems.fill(2);
        config.pha_le_hoa_ratios.fill(100.0);
    }
    let before = handler.active_player(session.id).unwrap();
    let messages = handler.handle_pha_le_hoa_combine(session, &before, 0, 1);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gold, before.gold - 123);
    assert_eq!(after.gems, before.gems - 2);
    assert_eq!(
        messages
            .iter()
            .filter(|message| message.command == 6)
            .count(),
        1
    );
    assert!(messages.contains(&encode_currency(&after, handler.client_version(session.id))));
    assert!(messages.iter().any(|message| message.command == -36));
    assert!(messages.iter().any(|message| message.command == -81));
    {
        let mut config = handler.combine_config.write().unwrap();
        config.pha_le_hoa_golds.fill(1);
        config.pha_le_hoa_gems.fill(1);
        config.pha_le_hoa_ratios.fill(0.0);
    }
    let messages = handler.handle_pha_le_hoa_combine(session, &after, 0, 3);
    let attempted = handler.active_player(session.id).unwrap();
    assert!((1..=3).contains(&(after.gold - attempted.gold)));
    assert_eq!(after.gold - attempted.gold, after.gems - attempted.gems);
    assert!(messages.contains(&encode_currency(
        &attempted,
        handler.client_version(session.id)
    )));
}

fn flat_crystal_fixture(player: &mut PlayerSnapshot, template_id: i16, holes: i32) {
    player.gems = 30;
    player.ruby = 5;
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);
    player.pet = None;
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory = vec![
        ItemStack {
            slot: 0,
            template_id: ItemTemplateId(0),
            quantity: 1,
            options: vec![ItemOption {
                option_id: EQUIPMENT_STAR_COUNT_OPTION_ID,
                param: holes,
            }],
            created_at_ms: 1,
        },
        ItemStack {
            slot: 1,
            template_id: ItemTemplateId(template_id),
            quantity: 3,
            options: vec![ItemOption {
                option_id: 30,
                param: 0,
            }],
            created_at_ms: 1,
        },
    ];
    player.setup_clothes();
    player.refresh_derived_vitals_at(0);
}

fn flat_crystal_equipped_stats(player: &PlayerSnapshot) -> nro_domain::DerivedPlayerStats {
    let mut equipped = player.clone();
    equipped.equipment = vec![
        player
            .inventory
            .iter()
            .find(|item| item.slot == 0)
            .unwrap()
            .clone(),
    ];
    equipped.setup_clothes();
    equipped.refresh_derived_vitals_at(0);
    equipped.derived_stats_at(0)
}

#[test]
fn flat_crystal_catalog_and_fallback_match_requested_stats() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_400), "flatstars", |_| {});
    for (template_id, icon_id, option_id, param, description) in flat_crystal_cases() {
        let catalog = handler.catalog();
        let template = &catalog.items[&ItemTemplateId(template_id)];
        assert_eq!(template.item_type, 30);
        assert_eq!(template.level, 1);
        assert_eq!(template.icon_id, icon_id);
        assert!(!RuntimeHandler::is_new_crystal_template(template_id));
        let expected = ItemOption { option_id, param };
        assert_eq!(
            RuntimeHandler::crystal_template_option(template_id),
            Some(expected.clone())
        );
        assert_eq!(
            RuntimeHandler::crystal_option_description(expected.clone()),
            description
        );
        for options in [
            Vec::new(),
            vec![ItemOption {
                option_id: 30,
                param: 0,
            }],
            vec![expected.clone()],
        ] {
            let crystal = ItemStack {
                slot: 0,
                template_id: ItemTemplateId(template_id),
                quantity: 1,
                options,
                created_at_ms: 1,
            };
            assert_eq!(
                handler.crystal_option_for_item(&crystal),
                Some((expected.clone(), false))
            );
        }
    }
    assert!(handler.active_player(session.id).is_some());
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn flat_crystal_insertion_merges_consumes_and_applies_when_equipped() {
    for (case_index, (template_id, _, option_id, param, _)) in
        flat_crystal_cases().into_iter().enumerate()
    {
        for equipment_template in [0, 196] {
            let (handler, session, running, worker) = active_test_runtime(
                AccountId(99_410 + case_index as i64 * 2 + i64::from(equipment_template != 0)),
                "flatmerge",
                |player| {
                    flat_crystal_fixture(player, template_id, 3);
                    player.inventory[0].template_id = ItemTemplateId(equipment_template);
                    player.inventory[0].options.push(ItemOption {
                        option_id,
                        param: 100,
                    });
                },
            );
            let before = handler.active_player(session.id).unwrap();
            let stats_before = flat_crystal_equipped_stats(&before);
            assert_eq!(handler.crystal_insert_slots(&before, &[0, 1]), Some((0, 1)));
            assert_eq!(handler.crystal_insert_slots(&before, &[1, 0]), Some((0, 1)));
            assert_eq!(handler.crystal_insert_slots(&before, &[0, 0]), None);
            let menu = handler.handle_combine_request(session, 1, &[1, 0]);
            assert!(menu.iter().any(|message| message.command == 32));
            for count in 1..=3 {
                let messages = handler.handle_ep_sao_combine(session, 0, 1);
                assert!(messages.iter().any(|message| message.command == -81));
                let after = handler.active_player(session.id).unwrap();
                let equipment = after.inventory.iter().find(|item| item.slot == 0).unwrap();
                assert_eq!(RuntimeHandler::crystal_star_state(equipment), (count, 3));
                let carried = equipment
                    .options
                    .iter()
                    .filter(|option| option.option_id == option_id)
                    .collect::<Vec<_>>();
                assert_eq!(carried.len(), 1);
                assert_eq!(carried[0].param, 100 + param * count);
                assert_eq!(after.ruby, 0);
                assert_eq!(after.gems, 35 - i64::from(count) * 10);
                assert_eq!(
                    after
                        .inventory
                        .iter()
                        .find(|item| item.slot == 1)
                        .map(|item| item.quantity),
                    (count < 3).then_some(i64::from(3 - count))
                );
                assert_eq!(after.derived_stats_at(0), before.derived_stats_at(0));
                let mut expected_stats = stats_before;
                let bonus = i64::from(param * count);
                match option_id {
                    6 => expected_stats.max_hp += bonus,
                    7 => expected_stats.max_mp += bonus,
                    0 => expected_stats.attack += bonus,
                    _ => unreachable!(),
                }
                assert_eq!(flat_crystal_equipped_stats(&after), expected_stats);
            }
            assert_eq!(
                handler
                    .active_player(session.id)
                    .unwrap()
                    .inventory_slot_created_at_ms[1],
                0
            );
            running.store(false, Ordering::Release);
            worker.join().unwrap();
        }
    }
}

#[test]
fn flat_crystal_rejection_never_spends_or_consumes_materials() {
    for (case_index, (template_id, _, _, _, _)) in flat_crystal_cases().into_iter().enumerate() {
        for (reject_index, (filled, holes, gems)) in
            [(0, 0, 30), (0, 1, 0), (7, 8, 300), (8, 8, 300)]
                .into_iter()
                .enumerate()
        {
            let (handler, session, running, worker) = active_test_runtime(
                AccountId(99_430 + case_index as i64 * 4 + reject_index as i64),
                "flatblock",
                |player| {
                    flat_crystal_fixture(player, template_id, holes);
                    player.gems = gems;
                    player.ruby = 0;
                    player.inventory[0].options.push(ItemOption {
                        option_id: CRYSTAL_STAR_COUNT_OPTION_ID,
                        param: filled,
                    });
                },
            );
            let before = handler.active_player(session.id).unwrap();
            let messages = handler.handle_ep_sao_combine(session, 0, 1);
            assert_eq!(messages.first().map(|message| message.command), Some(-25));
            assert!(!messages.iter().any(|message| message.command == -81));
            assert_eq!(handler.active_player(session.id).unwrap(), before);
            running.store(false, Ordering::Release);
            worker.join().unwrap();
        }
    }
}

#[test]
fn flat_crystal_direct_use_does_not_consume_or_grant_base_stats() {
    for (case_index, (template_id, _, _, _, _)) in flat_crystal_cases().into_iter().enumerate() {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(99_450 + case_index as i64), "flatuse", |player| {
                flat_crystal_fixture(player, template_id, 1)
            });
        let before = handler.active_player(session.id).unwrap();
        let messages = handler.handle_bag_item_use(session, 1, None, false);
        assert!(messages.iter().any(|message| message.command == -25));
        let after = handler.active_player(session.id).unwrap();
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.equipment, before.equipment);
        assert_eq!(after.gems, before.gems);
        assert_eq!(after.ruby, before.ruby);
        assert_eq!(after.derived_stats_at(0), before.derived_stats_at(0));
        assert_eq!(after.base_hp, before.base_hp);
        assert_eq!(after.base_mp, before.base_mp);
        assert_eq!(after.base_damage, before.base_damage);
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}
