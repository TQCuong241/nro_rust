use super::*;
use nro_data::GameCatalog;
use nro_domain::PlayerSnapshot;
use nro_domain::{
    AccountId, CHILL_COIN_TEMPLATE_ID, Currency, Gender, InventoryItem, ItemStack, MAX_GAME_VALUE,
    Wallet,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_protocol::MessageWriter;
use std::path::Path;

fn fixture() -> (GameCatalog, PlayerSnapshot) {
    let catalog = GameCatalog::from_nosql_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb"),
    )
    .unwrap();
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1),
            name: "Economy64".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    player.inventory.clear();
    player.inventory_capacity = 4;
    player.inventory_slot_created_at_ms = vec![0; 4];
    player.box_items.clear();
    player.equipment.clear();
    (catalog, player)
}

fn coin(quantity: i64) -> ItemStack {
    ItemStack {
        slot: 0,
        template_id: CHILL_COIN_TEMPLATE_ID,
        quantity,
        options: Vec::new(),
        created_at_ms: 1,
    }
}

fn profile(platform: &str) -> ClientProfile {
    ClientProfile {
        client_type: 1,
        zoom_level: 4,
        is_gprs: false,
        width: 800,
        height: 600,
        is_qwerty: true,
        is_touch: true,
        platform: platform.to_owned(),
    }
}

#[test]
fn wide_economy_currency_credit_caps_all_wallet_money_at_two_trillion() {
    let mut wallet = Wallet {
        gold: MAX_GAME_VALUE - 1,
        gems: MAX_GAME_VALUE - 1,
        ruby: MAX_GAME_VALUE - 1,
        coupon: 0,
        event: 0,
    };
    for currency in [Currency::Gold, Currency::Gems, Currency::Ruby] {
        wallet.credit(currency, 3).unwrap();
    }
    assert_eq!(
        (wallet.gold, wallet.gems, wallet.ruby),
        (MAX_GAME_VALUE, MAX_GAME_VALUE, MAX_GAME_VALUE)
    );
    wallet.debit(Currency::Gems, 3_000_000_000).unwrap();
    assert_eq!(wallet.gems, MAX_GAME_VALUE - 3_000_000_000);
    let before = wallet.clone();
    assert!(wallet.credit(Currency::Ruby, i64::MAX).is_err());
    assert_eq!(wallet, before);
}

#[test]
fn wide_economy_capability_is_exact_and_independent_of_stats_and_version() {
    assert!(!profile("desktop|9.9.9|stats64").supports_wide_economy());
    assert!(!profile("desktop|2.3.1|economy64x").supports_wide_economy());
    assert!(profile("desktop|2.3.1|stats64|economy64").supports_wide_economy());
    assert!(profile("desktop|2.3.1|stats64|economy64").supports_wide_stats());
    assert_eq!(
        profile("desktop|2.3.1|stats64|economy64").version_code(),
        231
    );
}

#[test]
fn wide_economy_currency_packet_keeps_gems_before_ruby_and_legacy_layout() {
    let (_, mut player) = fixture();
    player.gold = MAX_GAME_VALUE;
    player.gems = MAX_GAME_VALUE - 1;
    player.ruby = MAX_GAME_VALUE - 2;
    for version in [213, 231, 239] {
        let message = encode_currency(&player, version);
        let wide = message.clone().with_wide_numbers(false, true);
        let mut reader = wide.reader();
        assert_eq!(reader.read_i64().unwrap(), player.gold);
        assert_eq!(reader.read_i64().unwrap(), player.gems);
        assert_eq!(reader.read_i64().unwrap(), player.ruby);
        assert_eq!(reader.remaining(), 0);
        let mut reader = message.reader();
        if version >= 214 {
            assert_eq!(reader.read_i64().unwrap(), player.gold);
        } else {
            assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        }
        assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn wide_economy_login_money_keeps_ruby_before_gems() {
    let (catalog, mut player) = fixture();
    player.gold = MAX_GAME_VALUE;
    player.ruby = MAX_GAME_VALUE - 1;
    player.gems = MAX_GAME_VALUE - 2;
    player.skills.clear();
    let message = encode_player_data(&catalog, &player, 231)
        .unwrap()
        .with_wide_numbers(true, true);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    reader.read_i32().unwrap();
    reader.read_u8().unwrap();
    reader.read_i8().unwrap();
    reader.read_i16().unwrap();
    reader.read_utf().unwrap();
    reader.read_u8().unwrap();
    reader.read_u8().unwrap();
    reader.read_i64().unwrap();
    reader.read_i16().unwrap();
    reader.read_i16().unwrap();
    reader.read_i8().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i64().unwrap(), player.gold);
    assert_eq!(reader.read_i64().unwrap(), player.ruby);
    assert_eq!(reader.read_i64().unwrap(), player.gems);
    assert_eq!(
        usize::from(reader.read_u8().unwrap()),
        player.equipment_capacity
    );
}

#[test]
fn wide_economy_mixed_recovery_packet_negotiates_stats_and_money_independently() {
    let (_, mut player) = fixture();
    player.gold = MAX_GAME_VALUE;
    player.gems = MAX_GAME_VALUE - 1;
    player.ruby = MAX_GAME_VALUE - 2;
    player.hp = MAX_GAME_VALUE - 3;
    player.mp = MAX_GAME_VALUE - 4;
    for stats in [false, true] {
        for economy in [false, true] {
            let message = encode_player_hp_mp_money(&player, 231).with_wide_numbers(stats, economy);
            let mut reader = message.reader();
            assert_eq!(reader.read_u8().unwrap(), 4);
            assert_eq!(reader.read_i64().unwrap(), player.gold);
            if economy {
                assert_eq!(reader.read_i64().unwrap(), player.gems);
            } else {
                assert_eq!(reader.read_i32().unwrap(), i32::MAX);
            }
            for value in [player.hp, player.mp] {
                if stats {
                    assert_eq!(reader.read_i64().unwrap(), value);
                } else {
                    assert_eq!(reader.read_i32().unwrap(), i32::MAX);
                }
            }
            if economy {
                assert_eq!(reader.read_i64().unwrap(), player.ruby);
            } else {
                assert_eq!(reader.read_i32().unwrap(), i32::MAX);
            }
            assert_eq!(reader.remaining(), 0);
        }
    }
}

#[test]
fn wide_economy_coin_stack_and_bag_wire_preserve_two_trillion_without_extra_slots() {
    let (catalog, mut player) = fixture();
    EconomyService::deliver_item(
        &mut player,
        InventoryItem {
            template_id: CHILL_COIN_TEMPLATE_ID,
            quantity: MAX_GAME_VALUE,
            options: Vec::new(),
            created_at_ms: 1,
        },
        true,
        nro_domain::DEFAULT_ITEM_STACK_LIMIT,
    )
    .unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].quantity, MAX_GAME_VALUE);
    let message = encode_item_bag_update(&catalog, &player)
        .unwrap()
        .with_wide_numbers(false, true);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_u8().unwrap(), 4);
    assert_eq!(reader.read_i16().unwrap(), 1705);
    assert_eq!(reader.read_i64().unwrap(), MAX_GAME_VALUE);
    let before = player.clone();
    assert!(
        EconomyService::deliver_item(
            &mut player,
            InventoryItem {
                template_id: CHILL_COIN_TEMPLATE_ID,
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 1,
            },
            true,
            MAX_GAME_VALUE
        )
        .is_err()
    );
    assert_eq!(player, before);
    assert_eq!(
        transfer_item(&catalog, &mut player, ItemTransferKind::BagToBox, 0, 2),
        Err(ItemTransferError::StorageForbidden)
    );
    assert_eq!(player, before);
}

#[test]
fn wide_economy_coin_total_includes_other_slots_and_box() {
    let (catalog, mut player) = fixture();
    player.box_items.push(coin(MAX_GAME_VALUE - 1));
    player.box_slot_created_at_ms[0] = 1;
    let before = player.clone();
    assert!(
        EconomyService::deliver_item(
            &mut player,
            InventoryItem {
                template_id: CHILL_COIN_TEMPLATE_ID,
                quantity: 2,
                options: Vec::new(),
                created_at_ms: 1,
            },
            true,
            MAX_GAME_VALUE
        )
        .is_err()
    );
    assert_eq!(player, before);
    player.box_items.clear();
    let mut slots = vec![0; 4];
    add_item(
        &catalog,
        &mut player.inventory,
        4,
        &mut slots,
        coin(MAX_GAME_VALUE),
    )
    .unwrap();
    let before = player.inventory.clone();
    assert!(add_item(&catalog, &mut player.inventory, 4, &mut slots, coin(1)).is_err());
    assert_eq!(player.inventory, before);
}

#[test]
fn wide_economy_trade_request_uses_long_amount_only_after_negotiation() {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_i8(-1);
    writer.write_i64(MAX_GAME_VALUE);
    let message = writer.into_message(-86);
    assert!(decode_request(message.clone()).is_err());
    assert_eq!(
        decode_request_with_economy(message, true).unwrap(),
        ClientRequest::Trade(TradeRequest::AddOffer {
            slot: -1,
            quantity: MAX_GAME_VALUE
        })
    );
}

#[test]
fn wide_economy_consignment_request_widens_price_not_listing_quantity() {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(1);
    writer.write_i8(0);
    writer.write_i64(MAX_GAME_VALUE);
    writer.write_i32(9_999);
    assert_eq!(
        decode_request_with_economy(writer.into_message(-100), true).unwrap(),
        ClientRequest::ConsignmentList {
            slot: 1,
            money_type: 0,
            price: MAX_GAME_VALUE,
            quantity: 9_999
        }
    );
}

#[test]
fn wide_economy_trade_moves_large_coins_and_gold_and_rejects_overflow_atomically() {
    let (catalog, mut left) = fixture();
    let (_, mut right) = fixture();
    right.id = nro_domain::PlayerId(2);
    left.inventory.push(coin(MAX_GAME_VALUE));
    left.inventory_slot_created_at_ms[0] = 1;
    left.gold = MAX_GAME_VALUE;
    right.gold = 0;
    let offer = TradeOffer {
        gold: MAX_GAME_VALUE,
        items: vec![prepare_trade_item(&catalog, &left, 0, MAX_GAME_VALUE).unwrap()],
    };
    execute_player_trade(
        &catalog,
        &mut left,
        &offer,
        &mut right,
        &TradeOffer::default(),
    )
    .unwrap();
    assert!(left.inventory.is_empty());
    assert_eq!(left.gold, 0);
    assert_eq!(right.gold, MAX_GAME_VALUE);
    assert_eq!(right.inventory[0].quantity, MAX_GAME_VALUE);
    left.inventory.push(coin(1));
    let offer = TradeOffer {
        gold: 0,
        items: vec![prepare_trade_item(&catalog, &left, 0, 1).unwrap()],
    };
    let before = (left.clone(), right.clone());
    assert!(
        execute_player_trade(
            &catalog,
            &mut left,
            &offer,
            &mut right,
            &TradeOffer::default()
        )
        .is_err()
    );
    assert_eq!((left, right), before);
}

#[test]
fn wide_economy_effective_stats_and_base_stats_cap_after_bonuses() {
    let (_, mut player) = fixture();
    player.base_hp = i64::MAX;
    player.base_mp = i64::MAX;
    player.base_damage = i64::MAX;
    player.base_defense = i64::MAX;
    player.rebirth_count = 10;
    player.hp = i64::MAX;
    player.mp = i64::MAX;
    let potential = player.potential;
    player.refresh_derived_vitals_at(0);
    assert_eq!(
        (
            player.base_hp,
            player.base_mp,
            player.base_damage,
            player.base_defense
        ),
        (
            MAX_GAME_VALUE,
            MAX_GAME_VALUE,
            MAX_GAME_VALUE,
            MAX_GAME_VALUE
        )
    );
    let stats = player.derived_stats_at(0);
    assert_eq!(
        (stats.max_hp, stats.max_mp, stats.attack, stats.defense),
        (
            MAX_GAME_VALUE,
            MAX_GAME_VALUE,
            MAX_GAME_VALUE,
            MAX_GAME_VALUE
        )
    );
    assert_eq!((player.hp, player.mp), (MAX_GAME_VALUE, MAX_GAME_VALUE));
    assert_eq!(player.potential, potential);
}

#[test]
fn wide_economy_pickups_cross_int32_and_stop_at_wallet_and_coin_limits() {
    let (catalog, mut player) = fixture();
    for item_type in [10, 34] {
        let template = catalog
            .items
            .values()
            .find(|template| template.item_type == item_type)
            .unwrap();
        let drop = nro_world::MapItem {
            id: 1,
            template_id: template.id,
            template_name: template.name.clone(),
            item_type,
            quantity: i32::MAX,
            position: player.position,
            owner: Some(player.id),
            clan_id: None,
            options: Vec::new(),
            created_at_ms: 0,
        };
        player.gems = MAX_GAME_VALUE - 1;
        player.ruby = MAX_GAME_VALUE - 1;
        deliver_map_item(&catalog, &mut player, &drop, 0).unwrap();
        let balance = if item_type == 10 {
            player.gems
        } else {
            player.ruby
        };
        assert_eq!(balance, MAX_GAME_VALUE);
    }
    player.inventory.push(coin(MAX_GAME_VALUE - 15));
    let template = &catalog.items[&CHILL_COIN_TEMPLATE_ID];
    let mut drop = nro_world::MapItem {
        id: 2,
        template_id: template.id,
        template_name: template.name.clone(),
        item_type: template.item_type,
        quantity: 15,
        position: player.position,
        owner: Some(player.id),
        clan_id: None,
        options: Vec::new(),
        created_at_ms: 0,
    };
    deliver_map_item(&catalog, &mut player, &drop, 0).unwrap();
    assert_eq!(player.inventory[0].quantity, MAX_GAME_VALUE);
    let before = player.clone();
    drop.quantity = 1;
    assert!(deliver_map_item(&catalog, &mut player, &drop, 0).is_err());
    assert_eq!(player, before);
}

#[test]
fn wide_economy_consignment_large_ruby_price_round_trip_and_claim_limit() {
    let (catalog, mut seller) = fixture();
    let (_, mut buyer) = fixture();
    buyer.id = nro_domain::PlayerId(2);
    buyer.power = CONSIGNMENT_MIN_POWER;
    buyer.ruby = MAX_GAME_VALUE;
    seller.gems = 10;
    seller.ruby = MAX_GAME_VALUE;
    seller.inventory.push(ItemStack {
        template_id: nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
        quantity: 1,
        ..coin(1)
    });
    let mut market = ConsignmentMarket::default();
    let id = market
        .list_item(
            &mut seller,
            NewConsignmentListing {
                slot: 0,
                money_type: 1,
                price: MAX_GAME_VALUE,
                quantity: 1,
                item_type: 27,
                listed_at_ms: 1,
            },
        )
        .unwrap();
    let message = encode_consignment_page(&catalog, &market, &buyer, 3, 0, 231)
        .unwrap()
        .with_wide_numbers(false, true);
    let mut reader = message.reader();
    for expected in [3, 1, 0, 1] {
        assert_eq!(reader.read_u8().unwrap(), expected);
    }
    assert_eq!(
        reader.read_i16().unwrap(),
        nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID.0
    );
    assert_eq!(i32::from(reader.read_i16().unwrap()), id);
    assert_eq!(reader.read_i64().unwrap(), -1);
    assert_eq!(reader.read_i64().unwrap(), MAX_GAME_VALUE);
    reader.read_u8().unwrap();
    assert_eq!(reader.read_i32().unwrap(), 1);
    market.buy_item(&mut buyer, id).unwrap();
    assert_eq!(buyer.ruby, 0);
    let before = (seller.clone(), market.clone());
    assert!(market.claim_money(&mut seller, id).is_err());
    assert_eq!(seller, before.0);
    assert_eq!(market.listings(), before.1.listings());
    seller.ruby = 0;
    let (_, net) = market.claim_money(&mut seller, id).unwrap();
    assert_eq!(net, MAX_GAME_VALUE * 95 / 100);
    assert_eq!(seller.ruby, net);
}

#[test]
fn wide_economy_point_upgrade_reaches_ceiling_then_rejects_without_spending() {
    let (mut catalog, mut player) = fixture();
    catalog.power_limits[0].hp = i64::MAX;
    catalog.power_limits[0].defense = i64::MAX;
    player.limit_power = 0;
    player.base_hp = MAX_GAME_VALUE - 20;
    player.potential = i64::MAX;
    player.refresh_derived_vitals_at(0);
    increase_player_point(&catalog, &mut player, 0, 1, 0).unwrap();
    assert_eq!(player.base_hp, MAX_GAME_VALUE);
    let before = player.clone();
    assert!(increase_player_point(&catalog, &mut player, 0, 1, 0).is_err());
    assert_eq!(player, before);
    player.base_defense = MAX_GAME_VALUE - 1;
    player.potential = i64::MAX;
    increase_player_point(&catalog, &mut player, 3, 1, 0).unwrap();
    assert_eq!(player.base_defense, MAX_GAME_VALUE);
    let before = player.clone();
    assert!(increase_player_point(&catalog, &mut player, 3, 1, 0).is_err());
    assert_eq!(player, before);
}

#[test]
fn wide_economy_secondary_item_paths_preserve_aggregate_limit_and_atomicity() {
    let (_, mut player) = fixture();
    player.box_items.push(coin(MAX_GAME_VALUE - 1));
    player.box_slot_created_at_ms[0] = 1;
    player.gold = 10;
    let mut payment = coin(1);
    payment.template_id = nro_domain::ItemTemplateId(457);
    player.inventory.push(payment);
    player.inventory_slot_created_at_ms[0] = 1;
    let reward = InventoryItem {
        template_id: CHILL_COIN_TEMPLATE_ID,
        quantity: 2,
        options: Vec::new(),
        created_at_ms: 1,
    };
    let offer = nro_domain::ShopOffer {
        item: reward.clone(),
        currency: Currency::Gold,
        unit_price: 1,
        stackable: true,
        max_stack: MAX_GAME_VALUE,
    };
    let before = player.clone();
    assert!(EconomyService::buy(&mut player, &offer, 2).is_err());
    assert_eq!(player, before);
    assert!(EconomyService::combine(&mut player, &[(0, 1)], reward, true, MAX_GAME_VALUE).is_err());
    assert_eq!(player, before);

    let mut left = player.clone();
    left.box_items.clear();
    left.box_slot_created_at_ms.fill(0);
    left.inventory.clear();
    left.inventory.push(coin(2));
    left.inventory_slot_created_at_ms[0] = 1;
    let before = (left.clone(), player.clone());
    assert!(EconomyService::trade(&mut left, 0, 2, &mut player, 0, 1, MAX_GAME_VALUE).is_err());
    assert_eq!((left, player), before);
}
