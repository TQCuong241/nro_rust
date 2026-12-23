mod senzu_bean_11_tests {
    use super::*;
    use nro_domain::{SENZU_BEAN_11_ICON_ID, SENZU_BEAN_11_TEMPLATE_ID};

    fn native_catalog() -> Arc<GameCatalog> {
        let config = nro_database::MongoConfig {
            uri: std::env::var("NRO_MONGODB_URI")
                .unwrap_or_else(|_| "mongodb://127.0.0.1:27018/?replicaSet=nro-rs".to_owned()),
            database: std::env::var("NRO_MONGODB_DATABASE")
                .unwrap_or_else(|_| "nrochill".to_owned()),
            ..nro_database::MongoConfig::default()
        };
        let database = nro_database::MongoDatabase::connect(&config).unwrap();
        Arc::new(GameCatalog::from_mongodb(&database).unwrap())
    }

    #[test]
    #[ignore = "reads the local MongoDB catalog; gameplay state remains in memory"]
    fn senzu_bean_11_runtime_sends_stats_and_timer_refreshes_and_expires() {
        let catalog = native_catalog();
        assert_eq!(catalog.items[&SENZU_BEAN_11_TEMPLATE_ID].level, 11);
        let (handler, session, running, worker) = active_test_runtime_with_catalog(
            AccountId(38_011),
            "bean11",
            None,
            catalog,
            |player| {
                player.equipment.clear();
                player.equipment_slot_created_at_ms.fill(0);
                player.inventory.clear();
                player.inventory_slot_created_at_ms.fill(0);
                player.base_hp = 4_000_000;
                player.base_mp = 5_000_000;
                player.base_damage = 1_000;
                player.hp = 10;
                player.mp = 20;
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: SENZU_BEAN_11_TEMPLATE_ID,
                    quantity: 2,
                    options: vec![ItemOption {
                        option_id: 2,
                        param: 1_000,
                    }],
                    created_at_ms: 100,
                });
                player.inventory_slot_created_at_ms[0] = 100;
            },
        );
        let before = handler.active_player(session.id).unwrap();
        let baseline = before.derived_stats();
        let responses = item_action_request(&handler, session, 0, 1, 0);
        assert!(responses.iter().any(|message| message.command == -42));
        let timer = responses
            .iter()
            .find(|message| message.command == -106)
            .unwrap();
        let mut reader = timer.reader();
        assert_eq!(reader.read_i16().unwrap(), SENZU_BEAN_11_ICON_ID);
        assert_eq!(reader.read_i16().unwrap(), 180);
        let boosted = handler.active_player(session.id).unwrap();
        assert_eq!(boosted.hp - before.hp, 1_000_000);
        assert_eq!(boosted.mp - before.mp, 1_000_000);
        assert_eq!(boosted.derived_stats().max_hp, baseline.max_hp * 115 / 100);
        assert_eq!(boosted.derived_stats().max_mp, baseline.max_mp * 115 / 100);
        assert_eq!(boosted.derived_stats().attack, baseline.attack * 115 / 100);

        handler.last_pea_uses.lock().unwrap().remove(&session.id);
        let responses = item_action_request(&handler, session, 0, 1, 0);
        let timer = responses
            .iter()
            .find(|message| message.command == -106)
            .unwrap();
        let mut reader = timer.reader();
        assert_eq!(reader.read_i16().unwrap(), SENZU_BEAN_11_ICON_ID);
        assert_eq!(reader.read_i16().unwrap(), 180);
        assert_eq!(
            handler.active_player(session.id).unwrap().derived_stats(),
            boosted.derived_stats()
        );
        let state_key = TimedItemStateKey::Legacy(LegacyItemTimeEffect::SenzuBean11);
        let expires_at = Instant::now();
        {
            let mut scheduled = handler.scheduled.lock().unwrap();
            assert_eq!(scheduled.timed_item_expiries.len(), 1);
            scheduled
                .timed_item_expiries
                .get_mut(&(session.id, state_key))
                .unwrap()
                .completes_at = expires_at;
        }
        let batches = handler.complete_due_owner_item_actions(session.id, expires_at);
        assert_eq!(batches.len(), 1);
        assert!(
            batches[0]
                .messages
                .iter()
                .any(|message| message.command == -42)
        );
        assert_eq!(
            handler.active_player(session.id).unwrap().derived_stats(),
            baseline
        );
        assert!(
            handler
                .scheduled
                .lock()
                .unwrap()
                .timed_item_expiries
                .is_empty()
        );
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }

    #[test]
    #[ignore = "reads the local MongoDB catalog; gameplay state remains in memory"]
    fn senzu_bean_11_runtime_restores_countdown_on_login() {
        let (handler, session, running, worker) = active_test_runtime_with_catalog(
            AccountId(38_012),
            "bean11load",
            None,
            native_catalog(),
            |player| {
                player.item_time.activate_legacy_effect(
                    LegacyItemTimeEffect::SenzuBean11,
                    60_000,
                    unix_time_millis(),
                );
            },
        );
        let state_key = TimedItemStateKey::Legacy(LegacyItemTimeEffect::SenzuBean11);
        assert!(
            handler
                .scheduled
                .lock()
                .unwrap()
                .timed_item_expiries
                .contains_key(&(session.id, state_key))
        );
        let player = handler.active_player(session.id).unwrap();
        let states = active_timed_item_states(&player, unix_time_millis());
        let timer = states
            .iter()
            .find(|timer| timer.state_key == state_key)
            .unwrap();
        assert_eq!(timer.icon_id, SENZU_BEAN_11_ICON_ID);
        assert!((55_000..=60_000).contains(&timer.remaining_ms));
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}
