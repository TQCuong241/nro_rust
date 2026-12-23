struct QuestFarmRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for QuestFarmRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

#[test]
fn xen_solo_quests_send_kill_progress_and_completion_without_guild_help() {
    for (task_id, task_index, mob_id, required, map_id) in [
        (24, 4, 58, 1_000, 92),
        (25, 3, 60, 900, 94),
        (27, 4, 62, 800, 97),
        (28, 4, 65, 700, 100),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(80_500 + i64::from(task_id)),
            "xensolo",
            |player| {
                player.clan_id = None;
                player.map_id = MapId(map_id);
                player.main_task.id = task_id;
                player.main_task.index = task_index;
                player.main_task.count = required - 2;
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let player = handler.active_player(session.id).unwrap();
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        let response = |player_id, mob_template_id, died| WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player.id],
                event: WorldEvent::MobDamaged {
                    player_id,
                    skill_id: 0,
                    zone,
                    mob_index: 0,
                    mob_template_id: nro_domain::MobTemplateId(mob_template_id),
                    mob_position: player.position,
                    mob_level: 1,
                    mob_max_hp: 2,
                    mob_max_potential: 1,
                    damage: 1,
                    hp_remaining: if died { 0 } else { 1 },
                    attacker_mp: player.mp,
                    critical: false,
                    satellite_intelligent: false,
                    died,
                    drops: Vec::new(),
                },
            }],
            location: Some(zone),
            map_items: Vec::new(),
        };

        for ignored in [
            response(PlayerId(player.id.0 + 1), mob_id, true),
            response(player.id, mob_id, false),
            response(player.id, 0, true),
        ] {
            assert!(
                handler
                    .apply_kill_mob_task(session, player.id, &ignored)
                    .is_empty()
            );
            assert_eq!(
                handler.active_player(session.id).unwrap().main_task.count,
                required - 2
            );
        }

        let killed = response(player.id, mob_id, true);
        let messages = handler.apply_kill_mob_task(session, player.id, &killed);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].command, 43);
        assert_eq!(messages[0].reader().read_i16().unwrap(), required - 1);
        let counted = handler.active_player(session.id).unwrap();
        assert_eq!(counted.main_task.index, task_index);
        assert_eq!(counted.main_task.count, required - 1);

        assert_eq!(
            handler.apply_kill_mob_task(session, player.id, &killed),
            vec![nro_services::encode_next_sub_task()],
        );
        let completed = handler.active_player(session.id).unwrap();
        assert_eq!(completed.clan_id, None);
        assert_eq!(completed.main_task.id, task_id);
        assert_eq!(completed.main_task.index, task_index + 1);
        assert_eq!(completed.main_task.count, 0);
        assert!(
            handler
                .apply_kill_mob_task(session, player.id, &killed)
                .is_empty()
        );
    }
}

#[test]
fn quest_farm_first_home_talk_closes_spinner_and_sends_dialogue_for_each_race() {
    for (gender, map, npc, avatar) in [
        (Gender::Earth, 21, 0, 349),
        (Gender::Namek, 22, 2, 347),
        (Gender::Saiyan, 23, 1, 348),
    ] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(80_100 + map), "questtalk", |player| {
                player.gender = gender;
                player.map_id = MapId(map as i16);
                player.main_task.id = 0;
                player.main_task.index = 2;
                player.main_task.count = 0;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = handler.handle_open_npc_menu(session, npc);
        assert_eq!(messages[0], nro_services::encode_hide_wait_dialog());
        assert!(messages.iter().any(|message| message.command == 41));
        let dialogue = messages
            .iter()
            .find(|message| message.command == 38)
            .expect("quest dialogue must dismiss the client's wait state");
        let mut reader = dialogue.reader();
        assert_eq!(reader.read_i16().unwrap(), TUTORIAL_NPC_CON_MEO.0);
        assert!(reader.read_utf().unwrap().contains("rađa"));
        assert_eq!(reader.read_i16().unwrap(), avatar);
        let player = handler.active_player(session.id).unwrap();
        assert_eq!((player.main_task.id, player.main_task.index), (0, 3));
        assert!(
            !handler
                .open_npc_menus
                .lock()
                .unwrap()
                .contains_key(&session.id)
        );
        let repeat = handler.handle_open_npc_menu(session, npc);
        assert!(repeat.iter().any(|message| message.command == 32));
        assert_eq!(
            handler.active_player(session.id).unwrap().main_task.index,
            3
        );
    }
}

#[test]
fn quest_farm_delivery_updates_bag_and_requires_actual_items() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_201), "questbag", |player| {
            player.map_id = MapId(21);
            player.main_task.id = 2;
            player.main_task.index = 1;
            player.main_task.count = 0;
            player.inventory = vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(73),
                quantity: 9,
                options: Vec::new(),
                created_at_ms: 0,
            }];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let rejected = handler.handle_open_npc_menu(session, 0);
    assert_eq!(rejected[0], nro_services::encode_hide_wait_dialog());
    assert!(
        !rejected
            .iter()
            .any(|message| matches!(message.command, 40 | 41))
    );
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory[0].quantity,
        9
    );
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!("active session missing");
        };
        player.inventory[0].quantity = 10;
    }
    let accepted = handler.handle_open_npc_menu(session, 0);
    assert!(accepted.iter().any(|message| message.command == 40));
    assert!(accepted.iter().any(|message| message.command == -36));
    assert!(accepted.iter().any(|message| message.command == 38));
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.main_task.id, 3);
    assert!(
        !player
            .inventory
            .iter()
            .any(|item| item.template_id == ItemTemplateId(73))
    );
}

#[test]
fn quest_farm_santa_rejects_home_open_and_delegated_shop_but_opens_in_village() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_202), "villagesanta", |player| {
            player.map_id = MapId(21);
            player.main_task.id = 10;
            player.main_task.index = 0;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let messages = handler.handle_open_npc_menu(session, 39);
    assert!(!messages.iter().any(|message| message.command == 32));
    let player = handler.active_player(session.id).unwrap();
    for shop_id in [5, 9, 25] {
        let shop = handler.handle_open_delegated_shop(session, &player, shop_id);
        assert!(!shop.iter().any(|message| message.command == -44));
    }
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!("active session missing");
        };
        player.map_id = MapId(0);
    }
    let village = handler.handle_open_npc_menu(session, 39);
    assert!(village.iter().any(|message| message.command == 32));
}

#[test]
fn quest_farm_santa_menu_opens_default_costume_and_hair_shops_in_each_village() {
    for (map, gender) in [(0, Gender::Earth), (7, Gender::Namek), (14, Gender::Saiyan)] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(80_300 + i64::from(map)), "santashops", |player| {
                player.map_id = MapId(map);
                player.gender = gender;
                player.main_task.id = 10;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };

        for (selection, shop_id) in [(0, 9), (1, 25), (2, 5)] {
            let menu = open_npc(&handler, session, 39);
            let (npc_id, _, options) = decode_npc_menu(
                menu.iter()
                    .find(|message| message.command == 32)
                    .expect("Santa should expose his shops in every village"),
            );
            assert_eq!(npc_id, 39);
            assert_eq!(
                options,
                [
                    "Cửa hàng Santa\n[Hộp CT, Cỏ 4 Lá]",
                    "Cải trang\nPhụ kiện",
                    "Tiệm\nHớt tóc",
                    "Từ chối",
                ]
            );

            let messages = select_npc(&handler, session, 39, selection);
            let shop_message = messages
                .iter()
                .find(|message| message.command == -44)
                .expect("each Santa shop entry should open a shop");
            let player = handler.active_player(session.id).unwrap();
            assert_eq!(handler.opened_shop_id(session.id, &player), Some(shop_id));
            let opened = {
                let sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                    panic!("active session missing");
                };
                player.opened_shop.clone().unwrap()
            };
            assert_eq!(opened.shop.npc_id, NpcTemplateId(39));
            assert_eq!(
                *shop_message,
                nro_services::encode_shop(&handler.catalog(), &opened.shop, gender, false).unwrap()
            );
            let items = decode_normal_shop_item_ids(shop_message);
            match shop_id {
                9 => {
                    assert!(items.contains(&1814));
                    assert!(!items.contains(&1813));
                    assert!(items.contains(&1635));
                }
                25 => {
                    assert!(items.contains(&618));
                    assert!(!items.contains(&1813));
                    assert_eq!(
                        opened
                            .shop
                            .tabs
                            .iter()
                            .map(|tab| tab.name.as_str())
                            .collect::<Vec<_>>(),
                        ["Cải trang", "Pet", "Ván Bay", "Đeo Lưng"]
                    );
                }
                5 => {
                    assert!(!items.is_empty());
                    assert!(items.iter().all(|id| {
                        handler.catalog().items[&ItemTemplateId(*id)].gender == gender_code(gender)
                    }));
                }
                _ => unreachable!(),
            }
        }

        open_npc(&handler, session, 39);
        assert!(select_npc(&handler, session, 39, 3).is_empty());
    }
}

#[test]
fn quest_farm_santa_costumes_are_purchased_from_the_selected_shop() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_320), "santacostume", |player| {
            player.map_id = MapId(0);
            player.main_task.id = 10;
            player.gems = 10_000;
            player.ruby = 0;
            player.inventory.clear();
            player.inventory_slot_created_at_ms.fill(0);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    open_npc(&handler, session, 39);
    select_npc(&handler, session, 39, 0);
    let before = handler.active_player(session.id).unwrap();
    buy_shop_item_request(&handler, session, 1, 618);
    assert_eq!(handler.active_player(session.id).unwrap(), before);

    open_npc(&handler, session, 39);
    select_npc(&handler, session, 39, 1);
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(handler.opened_shop_id(session.id, &player), Some(25));
    let offer = {
        let sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
            panic!("active session missing");
        };
        find_shop_offer(
            &player.opened_shop.as_ref().unwrap().shop,
            ItemTemplateId(618),
        )
        .expect("the costume shop should sell Luffy")
        .clone()
    };
    assert_eq!(offer.currency_type, 1);
    let messages = buy_shop_item_request(&handler, session, 1, 618);
    assert!(messages.iter().any(|message| message.command == -36));
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.gems, before.gems - offer.cost);
    assert_eq!(after.ruby, before.ruby);
    assert_eq!(after.gold, before.gold);
    assert_eq!(after.inventory.len(), 1);
    assert_eq!(after.inventory[0].template_id, ItemTemplateId(618));
    assert_eq!(after.inventory[0].quantity, 1);
    assert_eq!(
        after.inventory[0].options,
        offer
            .options
            .iter()
            .map(|option| ItemOption {
                option_id: option.option_id,
                param: option.param,
            })
            .collect::<Vec<_>>()
    );

    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!("active session missing");
        };
        player.map_id = MapId(21);
    }
    let outside_village = handler.active_player(session.id).unwrap();
    buy_shop_item_request(&handler, session, 1, 618);
    assert_eq!(handler.active_player(session.id).unwrap(), outside_village);
}

#[test]
fn tau_pay_pay_quest_spawns_bosses_and_completes_tasks_9_and_10_end_to_end() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_977), "tau77tester", |player| {
            player.map_id = MapId(47);
            player.position = Position { x: 600, y: 336 };
            player.main_task.id = 9;
            player.main_task.index = 0;
            player.main_task.count = 0;
            player.base_damage = 50_000;
            player.base_hp = 50_000;
            player.hp = 50_000;
            player.base_mp = 50_000;
            player.mp = 50_000;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    // 1) Talk to Bo Mong (NPC 17) in Rung Karin (Map 47) -> advances (9, 0) -> (9, 1) and spawns Tau Pay Pay (-117)
    let _ = handler.handle_open_npc_menu(session, 17);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (9, 1));

    let tau_runtime_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::TAU_PAY_PAY_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    let inspect = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    assert!(
        inspect.updates.iter().any(|u| matches!(
            u.event,
            WorldEvent::BossJoined { boss_id, zone, hp, .. }
                if boss_id == tau_runtime_id
                    && zone == ZoneKey { map_id: MapId(47), zone_id: p.zone_id }
                    && hp > 0
        )),
        "Tau Pay Pay (-117) should be alive in Rung Karin after talking to Bo Mong"
    );

    // 2) Encounter Tau Pay Pay (hit or get hit) -> advances (9, 1) -> (9, 2)
    let encounter_resp = WorldResponse {
        updates: vec![WorldUpdate {
            recipients: vec![p.id],
            event: WorldEvent::BossPlayerDamaged {
                boss_id: tau_runtime_id,
                skill_id: 0,
                target_id: p.id,
                zone: ZoneKey {
                    map_id: MapId(47),
                    zone_id: p.zone_id,
                },
                damage: 50,
                hp_remaining: p.hp - 50,
                critical: false,
                died: false,
                combat_version: 1,
                session_id: session.id,
            },
        }],
        location: Some(ZoneKey {
            map_id: MapId(47),
            zone_id: p.zone_id,
        }),
        map_items: Vec::new(),
    };
    let encounter_msgs = handler.apply_tau_pay_pay_encounter_progress(&encounter_resp);
    assert!(!encounter_msgs.is_empty());
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (9, 2));

    // 3) Fly up to Karin Tower (Map 46) -> advances (9, 2) -> (9, 3)
    let _ = handler.handle_npc_map_change(session, &p, MapId(46));
    let _ = handler.handle_finish_load_map(session);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(p.map_id, MapId(46));
    assert_eq!((p.main_task.id, p.main_task.index), (9, 3));

    // 4) Talk to Than Meo Karin (NPC 18) -> advances (9, 3) -> (10, 0)
    let _ = handler.handle_open_npc_menu(session, 18);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (10, 0));

    // 5) Open Than Meo Karin and select "Thach dau Than Meo" (index 2) -> confirm (index 0) -> spawns boss Karin (-10024) in Map 46 and hides NPC 18
    let _ = handler.handle_open_npc_menu(session, 18);
    let confirm_prompt = handler.handle_confirm_npc_menu(session, 18, 2);
    assert!(!confirm_prompt.is_empty());
    let train_msgs = handler.handle_confirm_npc_menu(session, 18, 0);
    assert!(!train_msgs.is_empty());
    assert!(
        train_msgs
            .iter()
            .any(|msg| *msg == nro_services::encode_hide_npc(18, true)),
        "Challenging Karin must emit HideNpc(18, true)"
    );
    let karin_runtime_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::THAN_MEO_KARIN_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    let inspect = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    assert!(
        inspect.updates.iter().any(|u| matches!(
            u.event,
            WorldEvent::BossJoined { boss_id, zone, hp, .. }
                if boss_id == karin_runtime_id
                    && zone == ZoneKey { map_id: MapId(46), zone_id: p.zone_id }
                    && hp > 0
        )),
        "Than Meo Karin (-10024) should spawn on Karin Tower when selecting Tap luyen on Task 10.0"
    );

    // 6) Kill Than Meo Karin (-10024) via real world combat -> advances (10, 0) -> (10, 1) AND unlocks Yajiro (progress 0 -> 1) without granting boss_hunt points
    let _ = handler.handle_move(session, 360, Some(408));
    let _ = handler.handle_attack_player(session, karin_runtime_id);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (10, 1));
    assert_eq!(p.practice().progress, 1);
    assert_eq!(p.event_points.boss_hunt, 0);

    // 7) Return to Rung Karin (Map 47) -> Tau Pay Pay (-117) is present; wait out 1s skill cooldown, read live boss position AFTER sleep, move near him and kill him -> advances (10, 1) -> (10, 2)
    let _ = handler.handle_npc_map_change(session, &p, MapId(47));
    let _ = handler.handle_finish_load_map(session);
    let p = handler.active_player(session.id).unwrap();
    let tau_runtime_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::TAU_PAY_PAY_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    std::thread::sleep(std::time::Duration::from_millis(1_050));
    let inspect = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    let tau_pos = inspect
        .updates
        .iter()
        .find_map(|u| match u.event {
            WorldEvent::BossJoined {
                boss_id,
                zone,
                position,
                hp,
                ..
            } if boss_id == tau_runtime_id
                && zone
                    == ZoneKey {
                        map_id: MapId(47),
                        zone_id: p.zone_id,
                    }
                && hp > 0 =>
            {
                Some(position)
            }
            _ => None,
        })
        .expect("Tau Pay Pay (-117) must be alive in Rung Karin on Task 10.1");
    let _ = handler.handle_move(session, tau_pos.x, Some(tau_pos.y));
    let moved_p = handler.active_player(session.id).unwrap();
    assert!(
        (i32::from(moved_p.position.x) - i32::from(tau_pos.x)).abs() <= 24,
        "player move to live Tau Pay Pay position must be accepted"
    );
    let _ = handler.handle_attack_player(session, tau_runtime_id);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (10, 2));
    assert_eq!(p.event_points.boss_hunt, 0);

    // 8) Talk to Bo Mong (NPC 17) -> advances (10, 2) -> (10, 3)
    let _ = handler.handle_open_npc_menu(session, 17);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (10, 3));

    // 9) Report to Planet Elder (Ông Gohan NPC 0 in Nhà Gôhan Map 21 for Earth) -> completes Task 10 -> (11, 0)
    let _ = handler.handle_npc_map_change(session, &p, MapId(21));
    let _ = handler.handle_finish_load_map(session);
    let _ = handler.handle_open_npc_menu(session, 0);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!((p.main_task.id, p.main_task.index), (11, 0));
}

#[test]
fn karin_practice_unlocks_yajiro_popo_thuong_de_and_ticks_power_potential() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_978), "practicetest", |player| {
            player.map_id = MapId(46);
            player.position = Position { x: 350, y: 408 };
            player.main_task.id = 12;
            player.main_task.index = 0;
            player.base_damage = 500_000;
            player.base_hp = 500_000;
            player.hp = 500_000;
            player.base_mp = 500_000;
            player.mp = 500_000;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    // 1) Challenge Karin (tier 0) -> kill -> unlocks Yajiro (progress 0 -> 1)
    let _ = handler.handle_open_npc_menu(session, 18);
    let _ = handler.handle_confirm_npc_menu(session, 18, 2); // Thach dau Than Meo
    let msgs = handler.handle_confirm_npc_menu(session, 18, 0); // Dong y
    assert!(msgs.iter().any(|m| *m == nro_services::encode_hide_npc(18, true)));
    let p = handler.active_player(session.id).unwrap();
    let karin_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::THAN_MEO_KARIN_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    let _ = handler.handle_move(session, 379, Some(408));
    let _ = handler.handle_attack_player(session, karin_id);
    assert_eq!(handler.active_player(session.id).unwrap().practice().progress, 1);

    // 2) Challenge Yajiro (tier 1) -> kill -> unlocks Mr. Popo (progress 1 -> 2)
    std::thread::sleep(std::time::Duration::from_millis(1_050));
    let _ = handler.handle_open_npc_menu(session, 18);
    let _ = handler.handle_confirm_npc_menu(session, 18, 2); // Thach dau Yajiro
    let _ = handler.handle_confirm_npc_menu(session, 18, 0); // Dong y
    let p = handler.active_player(session.id).unwrap();
    let yajiro_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::YAJIRO_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    let _ = handler.handle_move(session, 300, Some(408));
    let _ = handler.handle_attack_player(session, yajiro_id);
    assert_eq!(handler.active_player(session.id).unwrap().practice().progress, 2);

    // 3) Start Practice mode with Yajiro (from mastered menu index 2) -> verify 60s tick grants +40 power & +40 potential
    let _ = handler.handle_open_npc_menu(session, 18);
    let _ = handler.handle_confirm_npc_menu(session, 18, 2); // Tap luyen Yajiro on RootMastered
    let _ = handler.handle_confirm_npc_menu(session, 18, 0); // Dong y
    let before = handler.active_player(session.id).unwrap();
    let future_ms = unix_time_millis() + 61_000;
    handler.tick_active_practices(future_ms);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(after.power, before.power + 40);
    assert_eq!(after.potential, before.potential + 40);

    // 4) Move to Than dien (45) with progress=3 and challenge Thuong De -> warps into Map 49 & spawns boss -360
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.practice_mut().progress = 3;
        }
    }
    let p = handler.active_player(session.id).unwrap();
    let _ = handler.handle_npc_map_change(session, &p, MapId(45));
    let _ = handler.handle_finish_load_map(session);
    let _ = handler.handle_open_npc_menu(session, 19);
    let _ = handler.handle_confirm_npc_menu(session, 19, 2); // Thach dau Thuong De
    let _ = handler.handle_confirm_npc_menu(session, 19, 0); // Dong y
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(p.map_id, MapId(49), "Challenging Thuong De must warp into Time Chamber (Map 49)");
    let thuong_de_id = crate::world_bosses::runtime_boss_instance_id(
        crate::world_bosses::THUONG_DE_BOSS_ID,
        usize::try_from(p.zone_id.0.max(0)).unwrap_or(0),
    );
    std::thread::sleep(std::time::Duration::from_millis(1_050));
    let inspect = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    let thuong_de_pos = inspect
        .updates
        .iter()
        .find_map(|u| match u.event {
            WorldEvent::BossJoined {
                boss_id,
                zone,
                position,
                hp,
                ..
            } if boss_id == thuong_de_id
                && zone
                    == ZoneKey {
                        map_id: MapId(49),
                        zone_id: p.zone_id,
                    }
                && hp > 0 =>
            {
                Some(position)
            }
            _ => None,
        })
        .expect("Thuong De (-360) must be alive in Time Chamber (Map 49)");
    let _ = handler.handle_move(session, thuong_de_pos.x, Some(thuong_de_pos.y));
    let _ = handler.handle_attack_player(session, thuong_de_id);
    assert_eq!(handler.active_player(session.id).unwrap().practice().progress, 4);
}

#[test]
fn offline_practice_grants_power_and_potential_after_30_minutes_on_login() {
    let now_ms = 1_800_000_000_000_u64;
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_979), "offlinetest", |player| {
            player.map_id = MapId(0);
            player.gems = 5;
            player.power = 10_000;
            player.potential = 1_000;
            player.practice_mut().progress = 1; // Yajiro: 40/min
            player.practice_mut().auto_train_registered = true;
            player.practice_mut().last_logout_ms = now_ms - 60 * 60_000; // 60 minutes offline
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    let msgs = handler.apply_offline_practice_reward_on_login(session, now_ms);
    assert!(!msgs.is_empty());
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(p.power, 10_000 + 2_400);
    assert_eq!(p.potential, 1_000 + 2_400);
    assert_eq!(p.gems, 4, "remote offline auto-train deducts 1 gem");

    // Re-calling immediately must NOT double-grant.
    let repeat = handler.apply_offline_practice_reward_on_login(session, now_ms + 1_000);
    assert!(repeat.is_empty());
    assert_eq!(handler.active_player(session.id).unwrap().power, 12_400);

    // Standing on Karin Tower (Map 46) for 45 minutes offline grants for FREE (0 gem).
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.map_id = MapId(46);
            active.practice_mut().progress = 0; // Karin: 20/min
            active.practice_mut().last_logout_ms = now_ms;
        }
    }
    let free_msgs = handler.apply_offline_practice_reward_on_login(session, now_ms + 45 * 60_000);
    assert!(!free_msgs.is_empty());
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(p.power, 12_400 + 900);
    assert_eq!(p.potential, 3_400 + 900);
    assert_eq!(p.gems, 4, "training-map offline reward must not charge gems");
}

#[test]
fn super_divine_water_requires_karin_victory_and_blocks_duplicates() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_980), "stttest", |player| {
            player.map_id = MapId(46);
            player.main_task.id = 9;
            player.main_task.index = 3;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    // Before beating Karin: refused
    let _ = handler.handle_super_divine_water_reward_guarded(session);
    assert!(
        !handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .iter()
            .any(|s| s.template_id == ItemTemplateId(727))
    );

    // After beating Karin: granted once
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.practice_mut().progress = 1;
        }
    }
    let _ = handler.handle_super_divine_water_reward_guarded(session);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(
        p.inventory
            .iter()
            .filter(|s| s.template_id == ItemTemplateId(727))
            .count(),
        1
    );
    assert!(p.practice().super_divine_water_claimed);

    // Removing the bottle and re-claiming is still refused because claimed flag is persisted
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.inventory.clear();
        }
    }
    let _ = handler.handle_super_divine_water_reward_guarded(session);
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .is_empty(),
        "claimed flag must prevent duplicate Super Divine Water claims"
    );
}

#[test]
fn map_45_portals_enter_time_chamber_49_and_return_to_45() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_981), "portal45test", |player| {
            player.map_id = MapId(45);
            player.position = Position { x: 708, y: 228 };
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    let map45 = handler.catalog().maps.get(&MapId(45)).unwrap().clone();
    assert_eq!(
        map45
            .waypoints
            .iter()
            .filter(|wp| wp.target_map_id == MapId(49))
            .count(),
        2,
        "Map 45 must declare both original right-side portals into Map 49"
    );

    let _ = handler.handle_change_map_waypoint(session);
    let p = handler.active_player(session.id).unwrap();
    assert_eq!(p.map_id, MapId(49));

    // Return via left portal (0..24, 432..456) on Map 49
    let _ = handler.handle_move(session, 12, Some(444));
    let _ = handler.handle_change_map_waypoint(session);
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(45));
}

#[test]
fn cdrd_validation_karin_two_beans_and_lucky_spin_work_end_to_end() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_982), "cdrdspintest", |player| {
            player.map_id = MapId(48);
            player.clan_id = None;
            player.power = 10_000;
            player.gold = 150_000_000;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };

    // 1) CDRD rejects player without clan
    let _ = handler.handle_open_npc_menu(session, 20);
    let _ = handler.handle_confirm_npc_menu(session, 20, 3); // Con duong ran doc (RootBubbles false)
    let _ = handler.handle_confirm_npc_menu(session, 20, 0); // Chon cap do
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(48));

    // 2) CDRD with clan + >= 80B power + valid level 50 -> warps to Map 141
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.clan_id = Some(nro_domain::ClanId(1));
            active.power = 90_000_000_000;
        }
    }
    let _ = handler.handle_open_npc_menu(session, 20);
    let _ = handler.handle_confirm_npc_menu(session, 20, 3);
    let _ = handler.handle_confirm_npc_menu(session, 20, 0);
    let _ = handler.handle_typed_input_submission(session, &["50".to_owned()]);
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(141));
    assert_eq!(
        handler
            .active_player(session.id)
            .unwrap()
            .practice()
            .cdrd_entries_today,
        1
    );

    // 3) Karin CDRD bean gift grants TWO item 63 beans (fixing C# qty=1 bug)
    let p = handler.active_player(session.id).unwrap();
    let _ = handler.handle_npc_map_change(session, &p, MapId(46));
    {
        let mut sessions = handler.sessions.lock().unwrap();
        if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
            active.practice_mut().cdrd_status = 1;
        }
    }
    let _ = handler.handle_open_npc_menu(session, 18);
    let _ = handler.handle_confirm_npc_menu(session, 18, 0);
    let p = handler.active_player(session.id).unwrap();
    let bean_qty: i64 = p
        .inventory
        .iter()
        .filter(|s| s.template_id == ItemTemplateId(63))
        .map(|s| s.quantity)
        .sum();
    assert_eq!(bean_qty, 2, "Karin CDRD reward must grant 2 Senzu beans (item 63)");
    assert_eq!(p.practice().cdrd_status, 2);

    // 4) Lucky Spin (cmd -127) deducts 10M/spin, awards catalog items, updates spin count & Top
    let spin_msgs = handler.handle(session, Message::new(-127, vec![1, 3]));
    assert!(
        spin_msgs.iter().any(|m| m.command == -127),
        "Lucky Spin must emit -127 response packet"
    );
    let after_spin = handler.active_player(session.id).unwrap();
    assert_eq!(after_spin.gold, 120_000_000);
    assert_eq!(after_spin.practice().lucky_spin_count, 3);
    let top_msgs = handler.handle_lucky_spin_top(session, &after_spin);
    assert!(top_msgs.iter().any(|m| m.command == -96));
}

#[test]
fn clan_creation_immediately_sends_join_clan_sub_task_update() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_601), "clantask", |player| {
            player.clan_id = None;
            player.gold = 100_000_000;
            player.gems = 10_000;
            player.main_task.id = 12;
            player.main_task.index = 0;
            player.main_task.count = 0;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let flag_id = handler
        .catalog()
        .flag_bags
        .keys()
        .copied()
        .find_map(|id| u8::try_from(id).ok())
        .unwrap_or(1);
    let messages = handler.handle_create_clan(session, flag_id, "SoloClan");
    assert!(
        messages
            .iter()
            .any(|message| *message == nro_services::encode_next_sub_task()),
        "creating a clan on task (12, 0) must immediately send command 41 (NextSubTask)"
    );
    let updated = handler.active_player(session.id).unwrap();
    assert!(updated.clan_id.is_some());
    assert_eq!((updated.main_task.id, updated.main_task.index), (12, 1));
}

#[test]
fn clan_solo_mob_quests_send_kill_progress_and_completion_without_guild_help() {
    for (task_id, task_index, mob_id, required, map_id) in [
        (13, 0, 16, 30, 27),
        (13, 1, 17, 30, 31),
        (13, 2, 18, 30, 36),
        (15, 1, 22, 30, 30),
        (15, 2, 23, 30, 34),
        (15, 3, 24, 30, 38),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(80_610 + i64::from(mob_id)),
            "clansolo",
            |player| {
                player.clan_id = None;
                player.map_id = MapId(map_id);
                player.main_task.id = task_id;
                player.main_task.index = task_index;
                player.main_task.count = required - 2;
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let player = handler.active_player(session.id).unwrap();
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        let killed = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player.id],
                event: WorldEvent::MobDamaged {
                    player_id: player.id,
                    skill_id: 0,
                    zone,
                    mob_index: 0,
                    mob_template_id: nro_domain::MobTemplateId(mob_id),
                    mob_position: player.position,
                    mob_level: 1,
                    mob_max_hp: 2,
                    mob_max_potential: 1,
                    damage: 1,
                    hp_remaining: 0,
                    attacker_mp: player.mp,
                    critical: false,
                    satellite_intelligent: false,
                    died: true,
                    drops: Vec::new(),
                },
            }],
            location: Some(zone),
            map_items: Vec::new(),
        };

        let messages = handler.apply_kill_mob_task(session, player.id, &killed);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].command, 43);
        assert_eq!(messages[0].reader().read_i16().unwrap(), required - 1);

        assert_eq!(
            handler.apply_kill_mob_task(session, player.id, &killed),
            vec![nro_services::encode_next_sub_task()],
        );
        let completed = handler.active_player(session.id).unwrap();
        assert_eq!(completed.main_task.id, task_id);
        assert_eq!(completed.main_task.index, task_index + 1);
        assert_eq!(completed.main_task.count, 0);
    }
}

#[test]
fn super_broly_variants_grant_disciple_on_kill_in_runtime() {
    for (idx, boss_id) in [-2_i32, -64, -66, -500].into_iter().enumerate() {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(80_650 + idx as i64),
            "sbrolypet",
            |player| {
                player.pet = None;
                player.map_id = MapId(13);
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let player = handler.active_player(session.id).unwrap();
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        let mut response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player.id],
                event: WorldEvent::BossDamaged {
                    player_id: player.id,
                    boss_id,
                    boss_name: "Super Broly".to_owned(),
                    skill_id: 0,
                    zone,
                    boss_position: player.position,
                    phase_index: 0,
                    boss_max_hp: 1_500_000,
                    damage: 1_500_000,
                    hp_remaining: 0,
                    attacker_mp: player.mp,
                    critical: false,
                    died: true,
                },
            }],
            location: Some(zone),
            map_items: Vec::new(),
        };
        let personal = handler.attach_boss_drops(&mut response);
        assert_eq!(personal.len(), 1, "boss {boss_id}");
        assert_eq!(personal[0].0, session.id, "boss {boss_id}");
        assert!(
            personal[0]
                .1
                .iter()
                .any(|m| *m == nro_services::encode_notice("Bạn đã nhận được đệ tử Broly").unwrap()),
            "boss {boss_id} should notify player about receiving Broly disciple"
        );
        let updated = handler.active_player(session.id).unwrap();
        let pet = updated.pet.as_ref().expect("player must receive Broly pet");
        assert_eq!(pet.type_pet, 0);
        assert_eq!(pet.name, "$[Broly]Đệ tử");
    }
}

#[test]
fn expansion_purchase_uses_bird_notice_instead_of_modal_ok_dialog() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(80_660), "expbird", |player| {
            player.map_id = MapId(0);
            player.gold = 10_000_000_000;
            player.gems = 100_000;
            player.ruby = 100_000;
            player.inventory_capacity = 20;
            player.inventory_slot_created_at_ms = vec![0; 20];
            player.box_capacity = 20;
            player.box_slot_created_at_ms = vec![0; 20];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let _ = open_npc(&handler, session, 39);
    let _ = select_npc(&handler, session, 39, 0);

    let bag_messages = buy_shop_item_request(&handler, session, 0, 517);
    assert!(
        !bag_messages.iter().any(|m| m.command == -26),
        "inventory expansion must not send modal dialog command -26"
    );
    assert!(
        bag_messages.iter().any(|m| {
            *m == nro_services::encode_notice("Hành trang của bạn đã được mở rộng thêm 1 ô")
                .unwrap()
        }),
        "inventory expansion must send flying-bird command -25 notice"
    );
    assert_eq!(handler.active_player(session.id).unwrap().inventory_capacity, 21);

    let box_messages = buy_shop_item_request(&handler, session, 0, 518);
    assert!(
        !box_messages.iter().any(|m| m.command == -26),
        "box expansion must not send modal dialog command -26"
    );
    assert!(
        box_messages.iter().any(|m| {
            *m == nro_services::encode_notice("Rương đồ của bạn đã được mở rộng thêm 1 ô")
                .unwrap()
        }),
        "box expansion must send flying-bird command -25 notice"
    );
    assert_eq!(handler.active_player(session.id).unwrap().box_capacity, 21);
}
