#[test]
fn consignment_gold_bar_record_roundtrip_preserves_currency_marker_and_sale_state() {
    for (gold_price, ruby_price) in [(100, -1), (-1, 100), (100, -2)] {
        for sold in [false, true] {
            let mut record = test_consignment_record(91, gold_price);
            record.ruby_price = ruby_price;
            record.sold = sold;
            record.item_id = nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID;
            record.quantity = 9_999;
            assert_eq!(
                parse_consignment_line(&encode_consignment_record(&record)),
                Some(record)
            );
        }
    }
}

#[test]
fn good_child_ticket_stacks_roundtrip_in_bag_and_box_without_quantity_loss() {
    let mut player = test_player(AccountId(92), PlayerId(92), "ticketcodec");
    let ticket = nro_domain::ItemStack {
        slot: 0,
        template_id: nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
        quantity: 9_999,
        options: vec![nro_domain::ItemOption {
            option_id: 73,
            param: 0,
        }],
        created_at_ms: 123_456,
    };
    player.inventory = vec![ticket.clone()];
    player.inventory_slot_created_at_ms.fill(0);
    player.inventory_slot_created_at_ms[0] = ticket.created_at_ms;
    player.box_items = vec![ticket.clone()];
    player.box_items[0].quantity = 5;
    player.box_slot_created_at_ms[0] = ticket.created_at_ms;
    player.validate().unwrap();
    assert_eq!(
        parse_player_line(&crate::encode_player_document(&player)),
        Some(player)
    );
}
