fn consignment_gold_bars(slot: u16, quantity: i64, bound: bool) -> ItemStack {
    ItemStack {
        slot,
        template_id: ItemTemplateId(crate::item_use::GOLD_BAR_TEMPLATE_ID),
        quantity,
        options: if bound {
            vec![ItemOption {
                option_id: 30,
                param: 0,
            }]
        } else {
            Vec::new()
        },
        created_at_ms: 10,
    }
}

fn consignment_bar_count(player: &PlayerSnapshot) -> i64 {
    player
        .inventory
        .iter()
        .filter(|item| item.template_id == ItemTemplateId(crate::item_use::GOLD_BAR_TEMPLATE_ID))
        .map(|item| i64::from(item.quantity))
        .sum()
}

#[test]
fn consignment_gold_bar_currency_roundtrip_does_not_reinterpret_old_currencies() {
    for (money_type, currency, prices) in [
        (0, ConsignmentCurrency::Gold, (100, -1)),
        (1, ConsignmentCurrency::Ruby, (-1, 100)),
        (2, ConsignmentCurrency::GoldBar, (100, -2)),
    ] {
        let mut seller = player(1);
        let mut market = ConsignmentMarket::default();
        market
            .list_item(&mut seller, listing(0, money_type, 100, 1))
            .unwrap();
        let restored = ConsignmentMarket::from_listings(market.listings().to_vec()).unwrap();
        assert_eq!(restored, market);
        let listed = &restored.listings()[0];
        assert_eq!(listed.currency(), currency);
        assert_eq!(listed.price(), 100);
        assert_eq!((listed.gold_price, listed.ruby_price), prices);
        let message = encode_consignment_page(&catalog(), &restored, &seller, 3, 0, 231).unwrap();
        let mut reader = message.reader();
        for expected in [3, 1, 0, 1] {
            assert_eq!(reader.read_u8().unwrap(), expected);
        }
        assert_eq!(reader.read_i16().unwrap(), 100);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(i64::from(reader.read_i32().unwrap()), prices.0);
        assert_eq!(i64::from(reader.read_i32().unwrap()), prices.1.max(-1));
    }
}

#[test]
fn consignment_gold_bar_purchase_spends_multiple_unlocked_stacks_not_wallet() {
    let mut market = ConsignmentMarket::default();
    let mut seller = player(1);
    let id = market
        .list_item(&mut seller, listing(0, 2, 100, 1))
        .unwrap();
    assert_eq!(seller.gems, 15);
    let mut buyer = player(2);
    buyer.inventory = vec![
        consignment_gold_bars(0, 40, false),
        consignment_gold_bars(1, 100, true),
        consignment_gold_bars(2, 70, false),
    ];
    let wallets = (buyer.gold, buyer.gems, buyer.ruby);
    market.buy_item(&mut buyer, id).unwrap();
    assert_eq!(consignment_bar_count(&buyer), 110);
    assert_eq!(buyer.inventory[0], consignment_gold_bars(0, 100, true));
    assert_eq!(buyer.inventory[1], consignment_gold_bars(1, 10, false));
    assert_eq!(buyer.inventory[2].template_id, ItemTemplateId(100));
    assert_eq!((buyer.gold, buyer.gems, buyer.ruby), wallets);
    buyer.validate().unwrap();
    let bought = buyer.clone();
    assert_eq!(
        market.buy_item(&mut buyer, id),
        Err(ConsignmentError::AlreadySold)
    );
    assert_eq!(buyer, bought);
}

#[test]
fn consignment_gold_bar_purchase_rejects_insufficient_and_bound_bars_atomically() {
    for inventory in [
        Vec::new(),
        vec![consignment_gold_bars(0, 9, false)],
        vec![
            consignment_gold_bars(0, 9, false),
            consignment_gold_bars(1, 100, true),
        ],
    ] {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        let id = market.list_item(&mut seller, listing(0, 2, 10, 1)).unwrap();
        let mut buyer = player(2);
        buyer.inventory = inventory;
        let before = buyer.clone();
        let before_market = market.clone();
        assert_eq!(
            market.buy_item(&mut buyer, id),
            Err(ConsignmentError::InsufficientGoldBars)
        );
        assert_eq!(buyer, before);
        assert_eq!(market, before_market);
    }
}

#[test]
fn consignment_gold_bar_purchase_rolls_back_full_bag_or_uses_slot_freed_by_payment() {
    let mut market = ConsignmentMarket::default();
    let mut seller = player(1);
    let id = market.list_item(&mut seller, listing(0, 2, 10, 1)).unwrap();
    let mut buyer = player(2);
    buyer.inventory_capacity = 1;
    buyer.inventory_slot_created_at_ms = vec![10];
    buyer.inventory = vec![consignment_gold_bars(0, 11, false)];
    let before = buyer.clone();
    let before_market = market.clone();
    assert_eq!(
        market.buy_item(&mut buyer, id),
        Err(ConsignmentError::InventoryFull)
    );
    assert_eq!(buyer, before);
    assert_eq!(market, before_market);
    buyer.inventory[0].quantity = 10;
    market.buy_item(&mut buyer, id).unwrap();
    assert_eq!(buyer.inventory.len(), 1);
    assert_eq!(buyer.inventory[0].template_id, ItemTemplateId(100));
    assert_eq!(consignment_bar_count(&buyer), 0);
}

#[test]
fn consignment_gold_bar_payout_is_real_bars_after_fee_and_cannot_be_reclaimed() {
    for (price, expected) in [(1, 1), (19, 19), (20, 19), (100, 95)] {
        let mut market = ConsignmentMarket::default();
        let mut seller = player(1);
        let mut buyer = player(2);
        buyer.inventory = vec![consignment_gold_bars(0, price, false)];
        let id = market
            .list_item(&mut seller, listing(0, 2, price, 1))
            .unwrap();
        market.buy_item(&mut buyer, id).unwrap();
        let wallets = (seller.gold, seller.gems, seller.ruby);
        assert_eq!(
            market.claim_money(&mut seller, id),
            Ok((ConsignmentCurrency::GoldBar, expected))
        );
        assert_eq!(consignment_bar_count(&seller), expected);
        assert_eq!((seller.gold, seller.gems, seller.ruby), wallets);
        assert!(market.listings().is_empty());
        let paid = seller.clone();
        assert_eq!(
            market.claim_money(&mut seller, id),
            Err(ConsignmentError::ListingNotFound)
        );
        assert_eq!(seller, paid);
    }
}

#[test]
fn consignment_gold_bar_payout_remains_claimable_when_bag_is_full() {
    let mut market = ConsignmentMarket::default();
    let mut seller = player(1);
    seller.inventory_capacity = 1;
    seller.inventory_slot_created_at_ms = vec![10];
    let id = market
        .list_item(&mut seller, listing(0, 2, 100, 1))
        .unwrap();
    let mut buyer = player(2);
    buyer.inventory = vec![consignment_gold_bars(0, 100, false)];
    market.buy_item(&mut buyer, id).unwrap();
    let before = seller.clone();
    let before_market = market.clone();
    assert_eq!(
        market.claim_money(&mut seller, id),
        Err(ConsignmentError::InventoryFull)
    );
    assert_eq!(seller, before);
    assert_eq!(market, before_market);
    seller.inventory.clear();
    assert_eq!(
        market.claim_money(&mut seller, id),
        Ok((ConsignmentCurrency::GoldBar, 95))
    );
    assert_eq!(consignment_bar_count(&seller), 95);
}

#[test]
fn consignment_gold_bar_payout_merges_and_splits_at_existing_bar_limit() {
    let mut market = ConsignmentMarket::default();
    let mut seller = player(1);
    let id = market
        .list_item(&mut seller, listing(0, 2, 100, 1))
        .unwrap();
    let mut buyer = player(2);
    buyer.inventory = vec![consignment_gold_bars(0, 100, false)];
    market.buy_item(&mut buyer, id).unwrap();
    seller.inventory = vec![consignment_gold_bars(0, 99_999_990, false)];
    market.claim_money(&mut seller, id).unwrap();
    assert_eq!(
        seller
            .inventory
            .iter()
            .map(|item| item.quantity)
            .collect::<Vec<_>>(),
        [100_000_000, 85]
    );
}

#[test]
fn consignment_gold_bar_cancel_restores_goods_not_money() {
    let mut market = ConsignmentMarket::default();
    let mut seller = player(1);
    let wallets = (seller.gold, seller.ruby);
    let id = market
        .list_item(&mut seller, listing(0, 2, 100, 2))
        .unwrap();
    market.cancel_item(&mut seller, id).unwrap();
    assert_eq!(seller.inventory[0].quantity, 3);
    assert_eq!(consignment_bar_count(&seller), 0);
    assert_eq!((seller.gold, seller.ruby), wallets);
}

#[test]
fn consignment_good_child_tickets_are_eligible_and_stack_but_bound_tickets_are_not() {
    let mut seller = player(1);
    seller.inventory[0].template_id = nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID;
    seller.inventory[0].quantity = 5;
    seller.inventory[0].options.clear();
    assert!(item_can_consign(&seller.inventory[0], 27));
    let mut market = ConsignmentMarket::default();
    let mut ticket_listing = listing(0, 2, 10, 2);
    ticket_listing.item_type = 27;
    let id = market.list_item(&mut seller, ticket_listing).unwrap();
    let mut buyer = player(2);
    buyer.inventory = vec![
        seller.inventory[0].clone(),
        consignment_gold_bars(1, 10, false),
    ];
    buyer.inventory[0].quantity = 9_998;
    buyer.inventory_capacity = 2;
    buyer.inventory_slot_created_at_ms = vec![10; 2];
    market.buy_item(&mut buyer, id).unwrap();
    assert_eq!(
        buyer
            .inventory
            .iter()
            .map(|item| item.quantity)
            .collect::<Vec<_>>(),
        [9_999, 1]
    );
    assert!(
        buyer
            .inventory
            .iter()
            .all(|item| item.template_id == nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID)
    );
    seller.inventory[0].options.push(ItemOption {
        option_id: 30,
        param: 0,
    });
    let before = seller.clone();
    assert!(!item_can_consign(&seller.inventory[0], 27));
    assert_eq!(
        market.list_item(&mut seller, ticket_listing),
        Err(ConsignmentError::ItemNotEligible)
    );
    assert_eq!(seller, before);
}
