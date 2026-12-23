mod capsule_two_tests {
    use super::*;
    use nro_domain::{
        CAPSULE_2_BUFF_IDS, CAPSULE_2_CRYSTALS, CAPSULE_2_ICON_ID, CAPSULE_2_TEMPLATE_ID,
        CAPSULE_DETECTOR_2_ICON_ID, CAPSULE_DETECTOR_2_PRICE, CAPSULE_DETECTOR_2_TEMPLATE_ID,
        COOLER_BUNMA_MAP_ID, COOLER_BUNMA_NPC_ID, COOLER_BUNMA_SHOP_ID,
    };

    #[test]
    fn capsule_two_bunma_shop_sells_a_working_detector_only_at_cooler() {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(91_802), "cap2shop", |player| {
                player.map_id = COOLER_BUNMA_MAP_ID;
                player.position = Position { x: 1560, y: 432 };
                player.gold = CAPSULE_DETECTOR_2_PRICE * 2;
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let catalog = handler.catalog();
        let map = &catalog.maps[&COOLER_BUNMA_MAP_ID];
        let spawn = map
            .npc_spawns
            .iter()
            .find(|spawn| spawn.template_id == COOLER_BUNMA_NPC_ID)
            .unwrap();
        let geometry = handler.map_geometries.load(map.id, map.tile_id).unwrap();
        assert_eq!(
            geometry.y_physic_in_top(spawn.position.x, spawn.position.y - 1),
            spawn.position.y
        );
        let menu = open_npc(&handler, session, COOLER_BUNMA_NPC_ID.0);
        let menu = menu.iter().find(|message| message.command == 32).unwrap();
        assert_eq!(decode_npc_menu(menu).2[0], "Máy dò Capsule cấp 2");
        let opened = select_npc(&handler, session, COOLER_BUNMA_NPC_ID.0, 0);
        assert!(opened.iter().any(|message| message.command == -44));
        {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                panic!("missing active test player");
            };
            assert_eq!(
                player.opened_shop.as_ref().unwrap().shop.id,
                COOLER_BUNMA_SHOP_ID
            );
        }
        let purchased =
            buy_shop_item_request(&handler, session, 0, CAPSULE_DETECTOR_2_TEMPLATE_ID.0);
        assert!(purchased.iter().any(|message| message.command == -36));
        let player = handler.active_player(session.id).unwrap();
        assert_eq!(player.gold, CAPSULE_DETECTOR_2_PRICE);
        assert_eq!(
            player.inventory[0].template_id,
            CAPSULE_DETECTOR_2_TEMPLATE_ID
        );
        let used = item_action_request(&handler, session, 0, 1, 0);
        let timer = used.iter().find(|message| message.command == -106).unwrap();
        let mut reader = timer.reader();
        assert_eq!(reader.read_i16().unwrap(), CAPSULE_DETECTOR_2_ICON_ID);
        assert_eq!(reader.read_i16().unwrap(), 1_800);
        let player = handler.active_player(session.id).unwrap();
        assert!(player.inventory.is_empty());
        assert!(
            player
                .item_time
                .legacy_effect_active(LegacyItemTimeEffect::SecondaryDetector, unix_time_millis())
        );
        handler
            .with_active_player_mut(session.id, |player| {
                player.map_id = MapId(109);
            })
            .unwrap();
        let before = handler.active_player(session.id).unwrap();
        let rejected =
            buy_shop_item_request(&handler, session, 0, CAPSULE_DETECTOR_2_TEMPLATE_ID.0);
        assert!(!rejected.iter().any(|message| message.command == -36));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        let rejected = open_npc(&handler, session, COOLER_BUNMA_NPC_ID.0);
        assert!(
            !rejected
                .iter()
                .any(|message| message.command == 32 || message.command == -44)
        );
    }

    #[test]
    fn capsule_two_runtime_adds_blood_tiers_and_expiry_keeps_the_other_buff() {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(91_152), "cap2blood", |player| {
                player.equipment.clear();
                player.equipment_slot_created_at_ms.fill(0);
                player.base_hp = 10_000;
                player.hp = 10_000;
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
                for (slot, template_id) in [(0, 382), (1, 1152)] {
                    player.inventory.push(ItemStack {
                        slot,
                        template_id: ItemTemplateId(template_id),
                        quantity: 1,
                        options: Vec::new(),
                        created_at_ms: 100,
                    });
                    player.inventory_slot_created_at_ms[usize::from(slot)] = 100;
                }
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        for expected_hp in [20_000, 32_000] {
            let messages = item_action_request(&handler, session, 0, 1, 0);
            assert!(messages.iter().any(|message| message.command == -106));
            assert!(messages.iter().any(|message| message.command == -42));
            assert_eq!(
                handler
                    .active_player(session.id)
                    .unwrap()
                    .derived_stats_at(unix_time_millis())
                    .max_hp,
                expected_hp
            );
        }
        let due_at = Instant::now();
        handler
            .scheduled
            .lock()
            .unwrap()
            .timed_item_expiries
            .get_mut(&(
                session.id,
                TimedItemStateKey::Legacy(LegacyItemTimeEffect::SuperBlood),
            ))
            .unwrap()
            .completes_at = due_at;
        handler
            .with_active_player_mut(session.id, |player| {
                player.hp = 32_000;
            })
            .unwrap();
        let batches = handler.complete_due_owner_item_actions(session.id, due_at);
        assert_eq!(batches.len(), 1);
        let player = handler.active_player(session.id).unwrap();
        assert_eq!(player.derived_stats_at(unix_time_millis()).max_hp, 20_000);
        assert_eq!(player.hp, 20_000);
        assert!(
            player
                .item_time
                .legacy_effect_active(LegacyItemTimeEffect::Blood, unix_time_millis())
        );
        assert!(
            !player
                .item_time
                .legacy_effect_active(LegacyItemTimeEffect::SuperBlood, unix_time_millis())
        );
    }

    #[test]
    fn capsule_two_runtime_opens_rewards_instead_of_generically_consuming_the_item() {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(91_801), "cap2open", |player| {
                player.gold = 0;
                player.inventory.clear();
                player.inventory_capacity = 3;
                player.inventory_slot_created_at_ms = vec![100, 0, 0];
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: CAPSULE_2_TEMPLATE_ID,
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 100,
                });
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = item_action_request(&handler, session, 0, 1, 0);
        assert!(messages.iter().any(|message| message.command == -36));
        let effect = messages.last().unwrap();
        assert_eq!(effect.command, -81);
        let mut reader = effect.reader();
        assert_eq!(reader.read_i8().unwrap(), 6);
        assert_eq!(reader.read_i16().unwrap(), CAPSULE_2_ICON_ID);
        let player = handler.active_player(session.id).unwrap();
        assert!(
            player
                .inventory
                .iter()
                .all(|item| item.template_id != CAPSULE_2_TEMPLATE_ID)
        );
        assert!(
            player.gold >= 10_000
                || player.inventory.iter().any(|item| CAPSULE_2_BUFF_IDS
                    .contains(&item.template_id.0)
                    || CAPSULE_2_CRYSTALS
                        .iter()
                        .any(|(id, _, _)| *id == item.template_id.0))
        );
    }
}
