use nro_services::ConsignmentListing;

fn tickets_consignment_item(slot: u16, quantity: i64) -> ItemStack {
    ItemStack {
        slot,
        template_id: nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
        quantity,
        options: Vec::new(),
        created_at_ms: 10,
    }
}

fn tickets_consignment_bars(slot: u16, quantity: i64) -> ItemStack {
    ItemStack {
        template_id: ItemTemplateId(457),
        ..tickets_consignment_item(slot, quantity)
    }
}

fn tickets_consignment_runtime(
    account: i64,
    repository: Option<Arc<GameRepository>>,
    configure: impl FnOnce(&mut PlayerSnapshot),
) -> (RuntimeHandler, SessionContext, Arc<AtomicBool>, WorldWorker) {
    let (handler, session, running, worker) = active_test_runtime_with_repo(
        AccountId(account),
        &format!("ticket{account}"),
        repository,
        |player| {
            player.map_id = MapId(84);
            player.power = nro_services::CONSIGNMENT_MIN_POWER;
            player.gold = 1_000;
            player.gems = 20;
            player.inventory.clear();
            player.inventory_capacity = 4;
            player.inventory_slot_created_at_ms = vec![0; 4];
            configure(player);
        },
    );
    mark_v231_client(&handler, session);
    (handler, session, running, worker)
}

fn tickets_consignment_sync_version(handler: &RuntimeHandler, session: SessionContext) {
    let player = handler.active_player(session.id).unwrap();
    let stored = handler
        .repository
        .as_ref()
        .unwrap()
        .load_by_account(player.account_id)
        .unwrap()
        .unwrap();
    let mut sessions = handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
        panic!()
    };
    active.version = stored.version;
}

fn tickets_consignment_listing(seller_id: PlayerId, sold: bool) -> ConsignmentListing {
    ConsignmentListing {
        id: 1,
        item_id: nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
        seller_id,
        tab: 3,
        gold_price: 100,
        ruby_price: -2,
        quantity: 2,
        listed_at_ms: 123_456,
        options: Vec::new(),
        sold,
    }
}

fn tickets_consignment_quantity(player: &PlayerSnapshot, id: i16) -> i64 {
    player
        .inventory
        .iter()
        .filter(|item| item.template_id.0 == id)
        .map(|item| item.quantity)
        .sum()
}

#[test]
fn tickets_consignment_login_merges_and_saves_legacy_ticket_stacks_and_sends_quantity() {
    let repository = Arc::new(GameRepository::Memory(Arc::new(
        nro_persistence::MemoryGameRepository::new(),
    )));
    let (handler, session, running, worker) =
        tickets_consignment_runtime(97_001, Some(Arc::clone(&repository)), |player| {
            player.inventory = vec![
                tickets_consignment_item(0, 1),
                tickets_consignment_item(2, 4),
            ];
            player.box_items = vec![
                tickets_consignment_item(1, 1),
                tickets_consignment_item(3, 5),
            ];
            player.inventory_slot_created_at_ms[0] = 10;
            player.inventory_slot_created_at_ms[2] = 20;
            player.box_slot_created_at_ms[1] = 30;
            player.box_slot_created_at_ms[3] = 40;
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    assert!(handler.catalog().items[&nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID].is_up_to_up);
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].quantity, 5);
    assert_eq!(player.box_items.len(), 1);
    assert_eq!(player.box_items[0].quantity, 6);
    let message = encode_item_bag_update(&handler.catalog(), &player).unwrap();
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(
        usize::from(reader.read_u8().unwrap()),
        player.inventory_capacity
    );
    assert_eq!(reader.read_i16().unwrap(), 1194);
    assert_eq!(reader.read_i32().unwrap(), 5);
    tickets_consignment_sync_version(&handler, session);
    assert_eq!(handler.autosave_active_players().saved, 1);
    let stored = repository
        .load_by_account(player.account_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.inventory, player.inventory);
    assert_eq!(stored.box_items, player.box_items);
    handler.disconnected(session);
    assert!(handler.activate_player(session, Box::new(stored)));
    let reloaded = handler.active_player(session.id).unwrap();
    assert_eq!(reloaded.inventory, player.inventory);
    assert_eq!(reloaded.box_items, player.box_items);
}

#[test]
fn tickets_consignment_pickup_stacks_to_9999_and_splits_overflow() {
    let (handler, session, running, worker) = tickets_consignment_runtime(97_002, None, |player| {
        player.inventory = vec![tickets_consignment_item(0, 9_998)];
        player.inventory_capacity = 2;
        player.inventory_slot_created_at_ms = vec![10, 0];
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let dropped = handler
        .world
        .execute(WorldCommand::DropMapItem {
            zone: ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            },
            template_id: nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
            quantity: 5,
            position: player.position,
            owner: Some(player.id),
            options: Vec::new(),
        })
        .unwrap();
    let messages = handler.pick_map_item(
        session,
        i16::try_from(dropped.map_items[0].id).unwrap(),
        false,
    );
    assert!(messages.iter().any(|message| message.command == -36));
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(
        player
            .inventory
            .iter()
            .map(|item| item.quantity)
            .collect::<Vec<_>>(),
        [9_999, 4]
    );
    player.validate().unwrap();
}

#[test]
fn tickets_consignment_player_trade_transfers_quantity_and_merges_without_duplicates() {
    let (handler, sender_session, running, worker) =
        tickets_consignment_runtime(97_003, None, |player| {
            player.inventory = vec![tickets_consignment_item(0, 5)];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let receiver_session = add_active_test_player(
        &handler,
        sender_session,
        AccountId(97_004),
        "ticketbuyer",
        |player| {
            player.inventory = vec![tickets_consignment_item(0, 2)];
        },
    );
    mark_v231_client(&handler, receiver_session);
    let sender_id = handler.active_player(sender_session.id).unwrap().id;
    let receiver_id = handler.active_player(receiver_session.id).unwrap().id;
    handler.handle_trade_request(
        sender_session,
        TradeRequest::Invite {
            player_id: i32::try_from(receiver_id.0).unwrap(),
        },
    );
    handler.handle_trade_request(
        receiver_session,
        TradeRequest::AcceptInvite {
            player_id: i32::try_from(sender_id.0).unwrap(),
        },
    );
    assert!(
        handler
            .handle_trade_request(
                sender_session,
                TradeRequest::AddOffer {
                    slot: 0,
                    quantity: 5
                }
            )
            .is_empty()
    );
    handler.handle_trade_request(sender_session, TradeRequest::Lock);
    handler.handle_trade_request(receiver_session, TradeRequest::Lock);
    handler.handle_trade_request(sender_session, TradeRequest::Accept);
    let completed = handler.handle_trade_request(receiver_session, TradeRequest::Accept);
    assert!(completed.iter().any(|message| message.command == -36));
    assert!(
        handler
            .active_player(sender_session.id)
            .unwrap()
            .inventory
            .is_empty()
    );
    let receiver = handler.active_player(receiver_session.id).unwrap();
    assert_eq!(receiver.inventory.len(), 1);
    assert_eq!(receiver.inventory[0].template_id.0, 1194);
    assert_eq!(receiver.inventory[0].quantity, 7);
    handler.handle_trade_request(receiver_session, TradeRequest::Accept);
    assert_eq!(
        handler
            .active_player(receiver_session.id)
            .unwrap()
            .inventory,
        receiver.inventory
    );
}

#[test]
fn tickets_consignment_currency_prompt_cancel_stale_item_and_coin_choice_are_safe() {
    let (handler, session, running, worker) = tickets_consignment_runtime(97_005, None, |player| {
        player.inventory = vec![tickets_consignment_item(0, 5)];
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_consignment(&handler, session);
    let before = handler.active_player(session.id).unwrap();
    let prompt = consignment_list_request(&handler, session, 0, 0, 100, 2);
    let (npc, title, options) = decode_npc_menu(&prompt[0]);
    assert_eq!(npc, CONSIGNMENT_NPC_ID);
    assert!(title.contains("100"));
    assert_eq!(options, ["Vàng", "Thỏi vàng", "Hủy"]);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert!(handler.consignment.lock().unwrap().listings().is_empty());
    select_npc(&handler, session, CONSIGNMENT_NPC_ID, 2);
    select_npc(&handler, session, CONSIGNMENT_NPC_ID, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    open_consignment(&handler, session);
    let stale_prompt = consignment_list_request(&handler, session, 0, 0, 100, 2);
    assert_eq!(stale_prompt[0].command, 32);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        player.inventory[0].quantity = 4;
    }
    let changed = handler.active_player(session.id).unwrap();
    let rejected = select_npc(&handler, session, CONSIGNMENT_NPC_ID, 1);
    assert!(rejected.iter().all(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), changed);
    assert!(handler.consignment.lock().unwrap().listings().is_empty());
    consignment_list_request(&handler, session, 0, 0, 100, 2);
    let posted = select_npc(&handler, session, CONSIGNMENT_NPC_ID, 0);
    assert!(posted.iter().any(|message| message.command == -36));
    assert_eq!(
        handler.consignment.lock().unwrap().listings()[0].currency(),
        nro_services::ConsignmentCurrency::Gold
    );
}

#[test]
fn tickets_consignment_bars_buy_requires_confirmation_and_pays_seller_real_bars() {
    let (handler, seller_session, running, worker) =
        tickets_consignment_runtime(97_006, None, |player| {
            player.inventory = vec![tickets_consignment_item(0, 5)];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_consignment(&handler, seller_session);
    consignment_list_request(&handler, seller_session, 0, 0, 100, 2);
    select_npc(&handler, seller_session, CONSIGNMENT_NPC_ID, 1);
    let listed = handler.consignment.lock().unwrap().listings()[0].clone();
    assert_eq!(
        listed.currency(),
        nro_services::ConsignmentCurrency::GoldBar
    );
    assert_eq!(listed.ruby_price, -2);
    let record = consignment::consignment_record_from_listing(&listed);
    assert_eq!(consignment::consignment_listing_from_record(record), listed);
    let buyer_session = add_active_test_player(
        &handler,
        seller_session,
        AccountId(97_007),
        "ticketbars",
        |player| {
            player.gold = 0;
            player.ruby = 0;
            player.inventory = vec![
                tickets_consignment_bars(0, 40),
                tickets_consignment_bars(1, 100),
            ];
        },
    );
    mark_v231_client(&handler, buyer_session);
    open_consignment(&handler, buyer_session);
    let before = handler.active_player(buyer_session.id).unwrap();
    let prompt = consignment_listing_request(&handler, buyer_session, 3, 1);
    let (npc, title, options) = decode_npc_menu(&prompt[0]);
    assert_eq!(npc, CONSIGNMENT_NPC_ID);
    assert!(title.contains("100 thỏi vàng"));
    assert_eq!(options, ["Đồng ý", "Từ chối"]);
    assert_eq!(handler.active_player(buyer_session.id).unwrap(), before);
    select_npc(&handler, buyer_session, CONSIGNMENT_NPC_ID, 1);
    assert_eq!(handler.active_player(buyer_session.id).unwrap(), before);
    consignment_listing_request(&handler, buyer_session, 3, 1);
    let bought = select_npc(&handler, buyer_session, CONSIGNMENT_NPC_ID, 0);
    assert!(bought.iter().any(|message| message.command == -36));
    let buyer = handler.active_player(buyer_session.id).unwrap();
    assert_eq!(tickets_consignment_quantity(&buyer, 457), 40);
    assert_eq!(tickets_consignment_quantity(&buyer, 1194), 2);
    assert_eq!(
        (buyer.gold, buyer.gems, buyer.ruby),
        (before.gold, before.gems, before.ruby)
    );
    select_npc(&handler, buyer_session, CONSIGNMENT_NPC_ID, 0);
    assert_eq!(handler.active_player(buyer_session.id).unwrap(), buyer);
    let seller_before_claim = handler.active_player(seller_session.id).unwrap();
    let claimed = consignment_listing_request(&handler, seller_session, 2, 1);
    assert!(claimed.iter().any(|message| message.command == -36));
    let seller = handler.active_player(seller_session.id).unwrap();
    assert_eq!(tickets_consignment_quantity(&seller, 457), 95);
    assert_eq!(tickets_consignment_quantity(&seller, 1194), 3);
    assert_eq!(
        (seller.gold, seller.gems, seller.ruby),
        (
            seller_before_claim.gold,
            seller_before_claim.gems,
            seller_before_claim.ruby
        )
    );
    consignment_listing_request(&handler, seller_session, 2, 1);
    assert_eq!(handler.active_player(seller_session.id).unwrap(), seller);
    assert!(handler.consignment.lock().unwrap().listings().is_empty());
}

#[test]
fn tickets_consignment_bar_confirmation_rejects_changed_price_without_spending() {
    let (handler, session, running, worker) = tickets_consignment_runtime(97_008, None, |player| {
        player.inventory = vec![tickets_consignment_bars(0, 100)];
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut listing = tickets_consignment_listing(PlayerId(999), false);
    *handler.consignment.lock().unwrap() =
        ConsignmentMarket::from_listings(vec![listing.clone()]).unwrap();
    open_consignment(&handler, session);
    let prompt = consignment_listing_request(&handler, session, 3, 1);
    assert_eq!(prompt[0].command, 32);
    let before = handler.active_player(session.id).unwrap();
    listing.gold_price = 50;
    *handler.consignment.lock().unwrap() =
        ConsignmentMarket::from_listings(vec![listing.clone()]).unwrap();
    let rejected = select_npc(&handler, session, CONSIGNMENT_NPC_ID, 0);
    assert!(rejected.iter().all(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(handler.consignment.lock().unwrap().listings(), &[listing]);
}

#[test]
fn tickets_consignment_buy_save_failure_rolls_back_bars_and_market() {
    let repository = Arc::new(GameRepository::Memory(Arc::new(
        nro_persistence::MemoryGameRepository::new(),
    )));
    let (handler, session, running, worker) =
        tickets_consignment_runtime(97_009, Some(Arc::clone(&repository)), |player| {
            player.inventory = vec![tickets_consignment_bars(0, 100)];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let listing = tickets_consignment_listing(PlayerId(999), false);
    *handler.consignment.lock().unwrap() =
        ConsignmentMarket::from_listings(vec![listing.clone()]).unwrap();
    open_consignment(&handler, session);
    consignment_listing_request(&handler, session, 3, 1);
    let before = handler.active_player(session.id).unwrap();
    let stored_before = repository
        .load_by_account(before.account_id)
        .unwrap()
        .unwrap();
    assert_ne!(before.version, stored_before.version);
    let rejected = select_npc(&handler, session, CONSIGNMENT_NPC_ID, 0);
    assert!(rejected.iter().all(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(
        repository
            .load_by_account(before.account_id)
            .unwrap()
            .unwrap(),
        stored_before
    );
    assert_eq!(handler.consignment.lock().unwrap().listings(), &[listing]);
}

#[test]
fn tickets_consignment_payout_save_failure_preserves_sale_then_retry_persists_bars() {
    let repository = Arc::new(GameRepository::Memory(Arc::new(
        nro_persistence::MemoryGameRepository::new(),
    )));
    let (handler, session, running, worker) =
        tickets_consignment_runtime(97_010, Some(Arc::clone(&repository)), |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let listing = tickets_consignment_listing(before.id, true);
    *handler.consignment.lock().unwrap() =
        ConsignmentMarket::from_listings(vec![listing.clone()]).unwrap();
    open_consignment(&handler, session);
    let rejected = consignment_listing_request(&handler, session, 2, 1);
    assert!(rejected.iter().all(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert_eq!(handler.consignment.lock().unwrap().listings(), &[listing]);
    tickets_consignment_sync_version(&handler, session);
    let claimed = consignment_listing_request(&handler, session, 2, 1);
    assert!(claimed.iter().any(|message| message.command == -36));
    let active = handler.active_player(session.id).unwrap();
    let stored = repository
        .load_by_account(active.account_id)
        .unwrap()
        .unwrap();
    assert_eq!(tickets_consignment_quantity(&stored, 457), 95);
    assert_eq!(stored.inventory, active.inventory);
    assert_eq!(stored.gold, before.gold);
    assert!(handler.consignment.lock().unwrap().listings().is_empty());
}

#[test]
fn tickets_consignment_direct_gold_bar_currency_is_supported() {
    let (handler, session, running, worker) = tickets_consignment_runtime(97_011, None, |player| {
        player.inventory = vec![tickets_consignment_item(0, 5)];
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    open_consignment(&handler, session);
    let posted = consignment_list_request(&handler, session, 0, 2, 100, 2);
    assert!(posted.iter().any(|message| message.command == -36));
    assert_eq!(
        handler.consignment.lock().unwrap().listings()[0].currency(),
        nro_services::ConsignmentCurrency::GoldBar
    );
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.inventory[0].quantity, 3);
    assert_eq!(player.gems, 15);
}
