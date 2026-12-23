fn capsule_two_catalog() -> GameCatalog {
    let mut catalog = timed_stacking_catalog();
    let mut capsule = template(CAPSULE_2_TEMPLATE_ID.0, 27);
    capsule.icon_id = nro_domain::CAPSULE_2_ICON_ID;
    catalog.items.insert(capsule.id, capsule);
    for (template_id, _, _) in nro_domain::CAPSULE_2_CRYSTALS {
        let crystal = template(template_id, 30);
        catalog.items.insert(crystal.id, crystal);
    }
    catalog
}

fn capsule_two_player() -> PlayerSnapshot {
    let mut player = player();
    player.gold = 0;
    player
        .inventory
        .push(item(0, CAPSULE_2_TEMPLATE_ID.0, 2, 73, 0));
    player.inventory_slot_created_at_ms[0] = 100;
    player
}

#[test]
fn level_two_buffs_add_both_tiers_in_either_order_with_independent_expiry() {
    let catalog = timed_stacking_catalog();
    for (normal, stronger) in [(382, 1152), (383, 1151), (381, 1150)] {
        for order in [[normal, stronger], [stronger, normal]] {
            let mut player = player();
            player.equipment.clear();
            player.equipment_slot_created_at_ms.fill(0);
            player.base_hp = 10_000;
            player.base_mp = 10_000;
            player.base_damage = 10_000;
            player
                .inventory
                .extend([item(0, normal, 1, 73, 0), item(1, stronger, 1, 73, 0)]);
            player.inventory_slot_created_at_ms[0] = 10;
            player.inventory_slot_created_at_ms[1] = 20;
            let stat = |player: &PlayerSnapshot, now_ms| {
                let stats = player.derived_stats_at(now_ms);
                match normal {
                    382 => stats.max_hp,
                    383 => stats.max_mp,
                    _ => stats.attack,
                }
            };
            assert_eq!(stat(&player, 1_000), 10_000);
            use_timed_bag_item(
                &catalog,
                &mut player,
                BagItemSelection::Template(ItemTemplateId(order[0])),
                1_000,
            )
            .unwrap();
            assert_eq!(
                stat(&player, 1_000),
                if order[0] == normal { 20_000 } else { 22_000 }
            );
            use_timed_bag_item(
                &catalog,
                &mut player,
                BagItemSelection::Template(ItemTemplateId(order[1])),
                61_000,
            )
            .unwrap();
            assert_eq!(stat(&player, 61_000), 32_000);
            assert_eq!(active_timed_item_states(&player, 61_000).len(), 2);
            player.item_time = nro_domain::ItemTimeState::from_legacy(
                &player.item_time.legacy_values_at(61_000),
                61_000,
            )
            .unwrap();
            assert_eq!(stat(&player, 61_000), 32_000);
            assert_eq!(
                stat(&player, 1_000 + JAVA_BUFF_DURATION_MS),
                if order[1] == normal { 20_000 } else { 22_000 }
            );
            assert_eq!(stat(&player, 61_000 + JAVA_BUFF_DURATION_MS), 10_000);
        }
    }
}

#[test]
fn capsule_two_detector_has_an_independent_persisted_timer_and_icon() {
    let catalog = capsule_two_catalog();
    let mut player = player();
    player.inventory.extend([
        item(0, 379, 1, 73, 0),
        item(1, CAPSULE_DETECTOR_2_TEMPLATE_ID.0, 2, 73, 0),
    ]);
    player.inventory_slot_created_at_ms[0] = 10;
    player.inventory_slot_created_at_ms[1] = 20;
    use_timed_bag_item(
        &catalog,
        &mut player,
        BagItemSelection::Template(ItemTemplateId(379)),
        1_000,
    )
    .unwrap();
    let outcome = use_timed_bag_item(
        &catalog,
        &mut player,
        BagItemSelection::Template(CAPSULE_DETECTOR_2_TEMPLATE_ID),
        2_000,
    )
    .unwrap();
    assert_eq!(
        outcome.state_key,
        TimedItemStateKey::Legacy(LegacyItemTimeEffect::SecondaryDetector)
    );
    assert_eq!(outcome.remaining_ms, LEGACY_TIMED_ITEM_DURATION_MS);
    let states = active_timed_item_states(&player, 2_000);
    assert_eq!(states.len(), 2);
    assert!(
        states
            .iter()
            .any(|state| state.icon_id == CAPSULE_DETECTOR_2_ICON_ID)
    );
    player.item_time =
        nro_domain::ItemTimeState::from_legacy(&player.item_time.legacy_values_at(2_000), 2_000)
            .unwrap();
    assert!(player.item_time.capsule_detector_active(2_001));
    assert!(
        player
            .item_time
            .legacy_effect_active(LegacyItemTimeEffect::SecondaryDetector, 2_001)
    );
    use_timed_bag_item(
        &catalog,
        &mut player,
        BagItemSelection::Template(CAPSULE_DETECTOR_2_TEMPLATE_ID),
        3_000,
    )
    .unwrap();
    assert_eq!(
        player.item_time.capsule_detector_remaining_ms(3_000),
        LEGACY_TIMED_ITEM_DURATION_MS - 2_000
    );
    assert_eq!(
        player
            .item_time
            .legacy_effect_remaining_ms(LegacyItemTimeEffect::SecondaryDetector, 3_000),
        2 * LEGACY_TIMED_ITEM_DURATION_MS - 1_000
    );
}

#[test]
fn capsule_two_rewards_cover_gold_all_level_two_buffs_and_flat_crystals() {
    let catalog = capsule_two_catalog();
    let baseline = capsule_two_player();
    let mut items = std::collections::HashSet::new();
    let (mut gold_count, mut buff_count, mut crystal_count) = (0, 0, 0);
    for seed in 0..10_000 {
        let mut player = baseline.clone();
        player.map_id = nro_domain::MapId(0);
        let outcome = open_mysterious_capsule(
            &catalog,
            &mut player,
            BagItemSelection::Template(CAPSULE_2_TEMPLATE_ID),
            1_000,
            seed,
        )
        .unwrap();
        assert_eq!(outcome.source_icon_id, nro_domain::CAPSULE_2_ICON_ID);
        assert_eq!(outcome.consumed_template_id, CAPSULE_2_TEMPLATE_ID);
        assert_eq!(
            player
                .inventory
                .iter()
                .find(|item| item.template_id == CAPSULE_2_TEMPLATE_ID)
                .unwrap()
                .quantity,
            1
        );
        if let Some(id) = outcome.rewarded_template_id {
            items.insert(id.0);
            assert_eq!(outcome.gold_rewarded, 0);
            let reward = player
                .inventory
                .iter()
                .find(|item| item.template_id == id)
                .unwrap();
            assert_eq!(reward.quantity, 1);
            if nro_domain::CAPSULE_2_BUFF_IDS.contains(&id.0) {
                buff_count += 1;
                assert_eq!(reward.options, vec![option(73, 0)]);
            } else {
                crystal_count += 1;
                let (_, option_id, param) = nro_domain::CAPSULE_2_CRYSTALS
                    .iter()
                    .find(|(template_id, _, _)| *template_id == id.0)
                    .unwrap();
                assert_eq!(reward.options, vec![option(*option_id, *param)]);
            }
        } else {
            gold_count += 1;
            assert!(
                (i64::from(nro_domain::CAPSULE_2_MIN_GOLD)
                    ..=i64::from(nro_domain::CAPSULE_2_MAX_GOLD))
                    .contains(&outcome.gold_rewarded)
            );
            assert_eq!(player.gold, outcome.gold_rewarded);
            assert_eq!(outcome.reward_icon_id, 930);
        }
    }
    assert_eq!(items.len(), 8);
    assert!((4_700..=5_300).contains(&gold_count), "gold {gold_count}");
    assert!((3_700..=4_300).contains(&buff_count), "buffs {buff_count}");
    assert!(
        (800..=1_200).contains(&crystal_count),
        "crystals {crystal_count}"
    );
}

#[test]
fn capsule_two_failures_do_not_consume_capsules_or_mutate_wallet() {
    let catalog = capsule_two_catalog();
    for seed in 0..100 {
        let mut player = capsule_two_player();
        player.inventory_capacity = 1;
        player.inventory_slot_created_at_ms.truncate(1);
        let before = player.clone();
        assert_eq!(
            open_mysterious_capsule(
                &catalog,
                &mut player,
                BagItemSelection::Slot(0),
                1_000,
                seed,
            ),
            Err(ItemUseError::InventoryFull)
        );
        assert_eq!(player, before);
    }
    let mut saw_gold_limit = false;
    let mut saw_missing_item = false;
    for seed in 0..100 {
        let mut player = capsule_two_player();
        player.gold = Wallet::GOLD_LIMIT;
        let before = player.clone();
        if open_mysterious_capsule(
            &catalog,
            &mut player,
            BagItemSelection::Slot(0),
            1_000,
            seed,
        ) == Err(ItemUseError::GoldLimitReached)
        {
            saw_gold_limit = true;
            assert_eq!(player, before);
        }
        let mut broken = catalog.clone();
        broken.items.retain(|id, _| {
            !nro_domain::CAPSULE_2_BUFF_IDS.contains(&id.0)
                && !nro_domain::CAPSULE_2_CRYSTALS
                    .iter()
                    .any(|(template_id, _, _)| *template_id == id.0)
        });
        let mut player = capsule_two_player();
        let before = player.clone();
        if matches!(
            open_mysterious_capsule(&broken, &mut player, BagItemSelection::Slot(0), 1_000, seed),
            Err(ItemUseError::UnknownTemplate(_))
        ) {
            saw_missing_item = true;
            assert_eq!(player, before);
        }
    }
    assert!(saw_gold_limit && saw_missing_item);
}
