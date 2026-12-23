fn timed_stacking_catalog() -> GameCatalog {
    let mut catalog = GameCatalog::default();
    for template_id in 0..=2160 {
        if is_timed_item_template(ItemTemplateId(template_id)) {
            let mut timed = template(template_id, 27);
            timed.icon_id = template_id + 1;
            catalog.items.insert(timed.id, timed);
        }
    }
    catalog
}

#[test]
fn timed_stacking_all_consumables_stop_at_300_minutes_without_wasting_items() {
    let catalog = timed_stacking_catalog();
    let now_ms = 1_000;
    assert!(catalog.items.len() > 40);
    for template in catalog.items.values() {
        let (state_key, duration_ms) = match timed_item_effect(template.id).unwrap() {
            TimedItemEffect::Legacy(effect, duration)
            | TimedItemEffect::Meal(effect, duration, _) => {
                (TimedItemStateKey::Legacy(effect), duration)
            }
            TimedItemEffect::HolyWater(_) => {
                (TimedItemStateKey::HolyWater, LEGACY_TIMED_ITEM_DURATION_MS)
            }
        };
        let mut player = player();
        let max_uses = MAX_TIMED_ITEM_DURATION_MS / duration_ms;
        player.inventory.push(item(4, template.id.0, 40, 73, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        for used in 1..=max_uses {
            let outcome = use_timed_bag_item(
                &catalog,
                &mut player,
                BagItemSelection::Template(template.id),
                now_ms,
            )
            .unwrap();
            assert_eq!(outcome.state_key, state_key, "item {}", template.id);
            assert_eq!(
                outcome.remaining_ms,
                used * duration_ms,
                "item {}",
                template.id
            );
            assert_eq!(
                player.inventory[0].quantity,
                40 - i64::try_from(used).unwrap()
            );
            let states = active_timed_item_states(&player, now_ms);
            assert_eq!(states.len(), 1, "item {}", template.id);
            assert_eq!(states[0].remaining_ms, outcome.remaining_ms);
            let packets = crate::encode_supported_item_times(&player, now_ms);
            assert_eq!(packets.len(), 1);
            assert_eq!(packets[0].command, -106);
            let mut reader = packets[0].reader();
            assert_eq!(reader.read_i16().unwrap(), states[0].icon_id);
            assert_eq!(
                reader.read_i16().unwrap(),
                i16::try_from(outcome.remaining_ms / 1_000).unwrap()
            );
            assert_eq!(reader.remaining(), 0);
        }
        assert_eq!(max_uses * duration_ms, MAX_TIMED_ITEM_DURATION_MS);
        for attempted_at_ms in [now_ms, now_ms + 1, now_ms + duration_ms - 1] {
            let before = player.clone();
            assert_eq!(
                use_timed_bag_item(
                    &catalog,
                    &mut player,
                    BagItemSelection::Template(template.id),
                    attempted_at_ms
                ),
                Err(ItemUseError::TimedDurationLimit),
                "item {} at {attempted_at_ms}",
                template.id
            );
            assert_eq!(player, before);
        }
        let persisted = &player.item_time;
        player.item_time = nro_domain::ItemTimeState::from_persisted(
            &persisted.legacy_values_at(persisted.rebased_at_ms()),
            persisted.rebased_at_ms(),
            persisted.persisted_holy_water_multiplier(),
            persisted.holy_water_until_ms(),
        )
        .unwrap();
        let restored = active_timed_item_states(&player, now_ms + 45_001);
        assert_eq!(restored.len(), 1);
        assert_eq!(
            restored[0].remaining_ms,
            MAX_TIMED_ITEM_DURATION_MS - 45_001
        );
        let outcome = use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(template.id),
            now_ms + duration_ms,
        )
        .unwrap();
        assert_eq!(outcome.remaining_ms, MAX_TIMED_ITEM_DURATION_MS);
    }
}

#[test]
fn timed_stacking_uses_remaining_time_and_restarts_expired_effects() {
    let catalog = timed_stacking_catalog();
    for template_id in [381, 382, 1150, 663, 880, 899, 1727] {
        let mut player = player();
        player.inventory.push(item(4, template_id, 4, 73, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let selection = BagItemSelection::Template(ItemTemplateId(template_id));
        let first = use_timed_bag_item(&catalog, &mut player, selection, 1_000).unwrap();
        let second_at = 1_000 + first.remaining_ms / 2;
        let second = use_timed_bag_item(&catalog, &mut player, selection, second_at).unwrap();
        assert_eq!(second.remaining_ms, first.remaining_ms * 3 / 2);
        let expired_at = second_at + second.remaining_ms;
        assert!(active_timed_item_states(&player, expired_at).is_empty());
        let third = use_timed_bag_item(&catalog, &mut player, selection, expired_at).unwrap();
        assert_eq!(third.remaining_ms, first.remaining_ms);
        assert_eq!(player.inventory[0].quantity, 1);
    }
}

#[test]
fn timed_stacking_does_not_compound_stats_or_cap_auto_training() {
    let catalog = timed_stacking_catalog();
    for template_id in [381, 382, 383, 384, 385, 1150, 1151, 1152, 1153, 1154, 1727] {
        let mut player = player();
        player.item_time.activate_auto_training(600, 1_000);
        player.inventory.push(item(4, template_id, 3, 73, 0));
        player.inventory_slot_created_at_ms[4] = 40;
        let selection = BagItemSelection::Template(ItemTemplateId(template_id));
        use_timed_bag_item(&catalog, &mut player, selection, 1_000).unwrap();
        let stats = player.derived_stats_at(1_000);
        use_timed_bag_item(&catalog, &mut player, selection, 61_000).unwrap();
        assert_eq!(player.derived_stats_at(61_000), stats);
        assert_eq!(
            player.item_time.auto_training_remaining_minutes(61_000),
            599
        );
    }
}

#[test]
fn timed_stacking_keeps_effects_separate_and_adds_both_tiers() {
    let catalog = timed_stacking_catalog();
    let mut player = player();
    player.base_damage = 1_000;
    player.inventory.extend([
        item(4, 381, 2, 73, 0),
        item(5, 1150, 1, 73, 0),
        item(6, 382, 1, 73, 0),
    ]);
    for slot in 4..=6 {
        player.inventory_slot_created_at_ms[slot] = 40;
    }
    for template_id in [381, 1150, 382, 381] {
        use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(template_id)),
            1_000,
        )
        .unwrap();
    }
    assert_eq!(player.derived_stats_at(1_000).attack, 3_200);
    assert_eq!(
        player
            .item_time
            .legacy_effect_remaining_ms(LegacyItemTimeEffect::Rage, 1_000),
        2 * JAVA_BUFF_DURATION_MS
    );
    for effect in [LegacyItemTimeEffect::SuperRage, LegacyItemTimeEffect::Blood] {
        assert_eq!(
            player.item_time.legacy_effect_remaining_ms(effect, 1_000),
            JAVA_BUFF_DURATION_MS
        );
    }
    assert_eq!(
        player
            .derived_stats_at(1_000 + JAVA_BUFF_DURATION_MS)
            .attack,
        2_000
    );
}

#[test]
fn timed_stacking_food_replacement_does_not_transfer_duration_between_icons() {
    let catalog = timed_stacking_catalog();
    let mut player = player();
    player
        .inventory
        .extend([item(4, 663, 2, 73, 0), item(5, 664, 1, 73, 0)]);
    player.inventory_slot_created_at_ms[4] = 40;
    player.inventory_slot_created_at_ms[5] = 50;
    for template_id in [663, 663, 664] {
        let outcome = use_timed_bag_item(
            &catalog,
            &mut player,
            BagItemSelection::Template(ItemTemplateId(template_id)),
            1_000,
        )
        .unwrap();
        if template_id == 664 {
            assert_eq!(outcome.remaining_ms, JAVA_BUFF_DURATION_MS);
            assert_eq!(outcome.replaced_icon_id, Some(664));
        }
    }
}

#[test]
fn timed_stacking_duration_arithmetic_rejects_overflow() {
    assert_eq!(
        stacked_timed_item_duration(u64::MAX, 1),
        Err(ItemUseError::TimedDurationLimit)
    );
    assert_eq!(
        stacked_timed_item_duration(1, u64::MAX),
        Err(ItemUseError::TimedDurationLimit)
    );
    assert_eq!(
        stacked_timed_item_duration(0, JAVA_BUFF_DURATION_MS),
        Ok(JAVA_BUFF_DURATION_MS)
    );
}
