#[test]
fn runtime_timed_stacking_updates_packets_and_replaces_original_expiration() {
    for (template_id, state_key, duration_seconds) in [
        (
            381,
            TimedItemStateKey::Legacy(LegacyItemTimeEffect::Rage),
            600,
        ),
        (
            382,
            TimedItemStateKey::Legacy(LegacyItemTimeEffect::Blood),
            600,
        ),
        (
            1150,
            TimedItemStateKey::Legacy(LegacyItemTimeEffect::SuperRage),
            600,
        ),
        (
            880,
            TimedItemStateKey::Legacy(LegacyItemTimeEffect::Meal2),
            600,
        ),
        (1727, TimedItemStateKey::HolyWater, 1_800),
    ] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(30_000 + i64::from(template_id)),
            &format!("stack{template_id}"),
            |player| {
                player.base_hp = 1_000;
                player.base_damage = 1_000;
                player.equipment.clear();
                player.equipment_slot_created_at_ms.fill(0);
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(template_id),
                    quantity: 2,
                    options: Vec::new(),
                    created_at_ms: 100,
                });
                player.inventory_slot_created_at_ms[0] = 100;
            },
        );
        let first = item_action_request(&handler, session, 0, 1, 0);
        assert!(first.iter().any(|message| message.command == -106));
        let first_player = handler.active_player(session.id).unwrap();
        assert_eq!(first_player.inventory[0].quantity, 1);
        let original_deadline = handler
            .scheduled
            .lock()
            .unwrap()
            .timed_item_expiries
            .get(&(session.id, state_key))
            .unwrap()
            .completes_at;
        let second = item_action_request(&handler, session, 0, 1, 0);
        let active = handler.active_player(session.id).unwrap();
        assert!(active.inventory.is_empty(), "item {template_id}");
        assert_eq!(active.derived_stats(), first_player.derived_stats());
        let packet = second
            .iter()
            .find(|message| message.command == -106)
            .unwrap();
        let mut timer = packet.reader();
        assert_eq!(
            timer.read_i16().unwrap(),
            handler.catalog().items[&ItemTemplateId(template_id)].icon_id
        );
        assert!(
            (duration_seconds * 2 - 5..=duration_seconds * 2).contains(&timer.read_i16().unwrap())
        );
        assert_eq!(timer.remaining(), 0);
        let next_deadline = {
            let scheduled = handler.scheduled.lock().unwrap();
            assert_eq!(scheduled.timed_item_expiries.len(), 1);
            scheduled
                .timed_item_expiries
                .get(&(session.id, state_key))
                .unwrap()
                .completes_at
        };
        assert!(
            next_deadline
                > original_deadline
                    + Duration::from_secs(u64::try_from(duration_seconds - 5).unwrap())
        );
        if matches!(state_key, TimedItemStateKey::Legacy(_)) {
            assert!(
                handler
                    .complete_due_owner_item_actions(session.id, original_deadline)
                    .is_empty()
            );
        }
        let due_at = Instant::now();
        handler
            .scheduled
            .lock()
            .unwrap()
            .timed_item_expiries
            .get_mut(&(session.id, state_key))
            .unwrap()
            .completes_at = due_at;
        let batches = if matches!(state_key, TimedItemStateKey::HolyWater) {
            handler.complete_due_runtime_actions(due_at)
        } else {
            handler.complete_due_owner_item_actions(session.id, due_at)
        };
        assert_eq!(batches.len(), 1);
        let restored = handler.active_player(session.id).unwrap();
        assert!(nro_services::active_timed_item_states(&restored, unix_time_millis()).is_empty());
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}

#[test]
fn runtime_timed_stacking_over_300_minutes_preserves_items_and_scheduled_state() {
    for template_id in [382, 1727] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(32_000 + i64::from(template_id)),
            &format!("cap{template_id}"),
            |player| {
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(template_id),
                    quantity: 2,
                    options: Vec::new(),
                    created_at_ms: 100,
                });
                player.inventory_slot_created_at_ms[0] = 100;
                let now_ms = unix_time_millis();
                if template_id == 382 {
                    player.item_time.activate_legacy_effect(
                        LegacyItemTimeEffect::Blood,
                        300 * 60_000,
                        now_ms,
                    );
                } else {
                    player
                        .item_time
                        .activate_holy_water(5, now_ms + 300 * 60_000)
                        .unwrap();
                }
                player.refresh_derived_vitals_at(now_ms);
            },
        );
        let before = handler.active_player(session.id).unwrap();
        let scheduled_before = handler
            .scheduled
            .lock()
            .unwrap()
            .timed_item_expiries
            .iter()
            .map(|(key, pending)| (*key, pending.completes_at))
            .collect::<HashMap<_, _>>();
        let responses = item_action_request(&handler, session, 0, 1, 0);
        assert_eq!(responses.len(), 1);
        assert!(
            responses
                .iter()
                .all(|message| message.command != -36 && message.command != -106)
        );
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        let scheduled_after = handler
            .scheduled
            .lock()
            .unwrap()
            .timed_item_expiries
            .iter()
            .map(|(key, pending)| (*key, pending.completes_at))
            .collect::<HashMap<_, _>>();
        assert_eq!(scheduled_after, scheduled_before);
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}
