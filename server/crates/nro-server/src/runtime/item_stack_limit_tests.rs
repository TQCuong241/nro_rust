fn stack_limit_test_item(template_id: ItemTemplateId, quantity: i64) -> InventoryItem {
    InventoryItem {
        template_id,
        quantity,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 10,
    }
}

#[test]
fn item_stack_limit_shop_fills_9999_splits_overflow_and_rolls_back_when_full() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_401), "stackshop", |player| {
            player.inventory.clear();
            player.inventory_capacity = 2;
            player.inventory_slot_created_at_ms = vec![0; 2];
        });
    let mut player = handler.active_player(session.id).unwrap();
    let catalog = handler.catalog();
    let template = &catalog.items[&ItemTemplateId(194)];
    assert!(template.is_up_to_up);
    for quantity in [9_998, 3] {
        super::super::shop_inventory::deliver_shop_bag_item(
            &mut player,
            stack_limit_test_item(template.id, quantity),
            template,
        )
        .unwrap();
    }
    assert_eq!(
        player
            .inventory
            .iter()
            .map(|item| item.quantity)
            .collect::<Vec<_>>(),
        [9_999, 2]
    );
    let before = player.clone();
    assert!(
        super::super::shop_inventory::deliver_shop_bag_item(
            &mut player,
            stack_limit_test_item(template.id, 9_999),
            template,
        )
        .is_err()
    );
    assert_eq!(player, before);
    player.inventory.clear();
    let mut equipment = template.clone();
    equipment.is_up_to_up = false;
    super::super::shop_inventory::deliver_shop_bag_item(
        &mut player,
        stack_limit_test_item(equipment.id, 2),
        &equipment,
    )
    .unwrap();
    assert_eq!(
        player
            .inventory
            .iter()
            .map(|item| item.quantity)
            .collect::<Vec<_>>(),
        [1, 1]
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn item_stack_limit_shop_and_pending_admin_rewards_share_9999_limit() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_402), "stackreward", |player| {
            player.inventory.clear();
            player.inventory_capacity = 1;
            player.inventory_slot_created_at_ms = vec![0];
        });
    let mut player = handler.active_player(session.id).unwrap();
    apply_shop_delivery(
        &mut player,
        ShopDelivery::Item {
            item: stack_limit_test_item(ItemTemplateId(194), 9_998),
            stackable: true,
        },
        10,
    )
    .unwrap();
    let reward = StoredAdminReward {
        id: "stack-9999".to_owned(),
        template_id: ItemTemplateId(194),
        quantity: 1,
        options: vec![ItemOption {
            option_id: 73,
            param: 0,
        }],
        message: String::new(),
    };
    apply_pending_admin_reward(&mut player, &reward, 20, true).unwrap();
    assert_eq!(player.inventory[0].quantity, 9_999);
    apply_pending_admin_reward(&mut player, &reward, 20, true).unwrap();
    assert_eq!(player.inventory[0].quantity, 9_999);
    player.inventory.clear();
    apply_shop_delivery(
        &mut player,
        ShopDelivery::Item {
            item: stack_limit_test_item(ItemTemplateId(457), 10_000),
            stackable: true,
        },
        30,
    )
    .unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].quantity, 10_000);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn item_stack_limit_pickup_and_bag_packets_keep_full_9999_quantity() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_403), "stackpickup", |player| {
            player.inventory.clear();
            player.inventory_capacity = 1;
            player.inventory_slot_created_at_ms = vec![0];
        });
    let player = handler.active_player(session.id).unwrap();
    let dropped = handler
        .world
        .execute(WorldCommand::DropMapItem {
            zone: ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            },
            template_id: ItemTemplateId(194),
            quantity: 9_999,
            position: player.position,
            owner: Some(player.id),
            options: Vec::new(),
        })
        .unwrap();
    assert!(
        !handler
            .pick_map_item(
                session,
                i16::try_from(dropped.map_items[0].id).unwrap(),
                false
            )
            .is_empty()
    );
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.inventory[0].quantity, 9_999);
    let packet = encode_item_bag_update(&handler.catalog(), &player).unwrap();
    let mut reader = packet.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_u8().unwrap(), 1);
    assert_eq!(reader.read_i16().unwrap(), 194);
    assert_eq!(reader.read_i32().unwrap(), 9_999);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn item_stack_limit_consignment_lists_and_cancels_9999_without_legacy_corruption() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(9_404), "stackmarket", |player| {
            player.map_id = MapId(84);
            player.power = 17_000_000_000;
            player.gems = 10;
            player.inventory = vec![eligible_consignment_item(0, 9_999)];
            player.inventory_slot_created_at_ms[0] = 10;
        });
    assert!(handler.client_version(session.id) < 222);
    open_consignment(&handler, session);
    let before = handler.active_player(session.id).unwrap();
    consignment_list_request(&handler, session, 0, 0, 50_000, 9_999);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert!(handler.consignment.lock().unwrap().listings().is_empty());
    mark_v231_client(&handler, session);
    open_consignment(&handler, session);
    consignment_list_request(&handler, session, 0, 0, 50_000, 9_999);
    select_npc(&handler, session, CONSIGNMENT_NPC_ID, 0);
    assert_eq!(
        handler.consignment.lock().unwrap().listings()[0].quantity,
        9_999
    );
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .is_empty()
    );
    consignment_listing_request(&handler, session, 1, 1);
    assert_eq!(
        handler.active_player(session.id).unwrap().inventory[0].quantity,
        9_999
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
