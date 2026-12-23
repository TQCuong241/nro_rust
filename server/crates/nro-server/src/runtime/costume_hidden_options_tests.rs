fn hidden_costume_stack(template_id: i16, slot: u16) -> ItemStack {
    ItemStack {
        slot,
        template_id: ItemTemplateId(template_id),
        quantity: 1,
        created_at_ms: 123,
        options: vec![
            ItemOption {
                option_id: 50,
                param: 30,
            },
            ItemOption {
                option_id: 77,
                param: 30,
            },
            ItemOption {
                option_id: 103,
                param: 30,
            },
            ItemOption {
                option_id: 106,
                param: 0,
            },
            ItemOption {
                option_id: 210,
                param: 10,
            },
            ItemOption {
                option_id: 30,
                param: 0,
            },
        ],
    }
}

fn configure_hidden_costume_player(player: &mut PlayerSnapshot) {
    player.power = 100_000_000_000;
    player.inventory_capacity = 80;
    player.inventory_slot_created_at_ms = vec![0; 80];
    player.inventory = vec![hidden_costume_stack(1766, 0)];
    player.equipment.clear();
    player.equipment_slot_created_at_ms.fill(0);
    player.pet = None;
}

fn assert_hidden_costume_revealed(item: &ItemStack) {
    let pool = nro_services::test_game::COSTUME_HIDDEN_OPTION_POOL;
    assert_eq!(item.quantity, 1);
    assert_eq!(item.created_at_ms, 123);
    assert_eq!(item.options.len(), 15);
    assert!(!item.options.iter().any(|option| option.option_id == 210));
    let hidden = item
        .options
        .iter()
        .filter(|option| {
            pool.iter()
                .any(|definition| definition.option_id == option.option_id)
        })
        .collect::<Vec<_>>();
    assert_eq!(hidden.len(), 10);
    assert_eq!(
        hidden
            .iter()
            .map(|option| option.option_id)
            .collect::<HashSet<_>>()
            .len(),
        10
    );
    for option in hidden {
        let definition = pool
            .iter()
            .find(|definition| definition.option_id == option.option_id)
            .unwrap();
        assert!((definition.min..=definition.max).contains(&option.param));
    }
    for base in hidden_costume_stack(item.template_id.0, item.slot)
        .options
        .iter()
        .filter(|option| option.option_id != 210)
    {
        assert!(item.options.contains(base));
    }
}

fn hidden_costume_notice_count(messages: &[Message]) -> usize {
    let expected =
        nro_services::encode_ok_notice("Chúc mừng bạn đã khai mở 10 dòng chỉ số ẩn cho Cải trang!")
            .unwrap();
    messages
        .iter()
        .filter(|message| **message == expected)
        .count()
}

fn assert_hidden_costume_reveal_is_silent(messages: &[Message]) {
    assert_eq!(hidden_costume_notice_count(messages), 0);
    assert!(
        !messages
            .iter()
            .any(|message| matches!(message.command, -26 | -25 | 93))
    );
}

#[test]
fn costume_hidden_options_use_all_new_costumes_and_persist_without_consumption() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(91_001), "hiddencostume", |player| {
            configure_hidden_costume_player(player);
            player.inventory = (1766..=1789)
                .chain(1793..=1798)
                .enumerate()
                .map(|(slot, template_id)| {
                    hidden_costume_stack(template_id, u16::try_from(slot).unwrap())
                })
                .collect();
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let original = handler.active_player(session.id).unwrap();
    let repository = MemoryPlayerRepository::new();
    repository.insert(original.as_ref().clone());
    for (ordinal, template_id) in (1766..=1789).chain(1793..=1798).enumerate() {
        let before = handler.active_player(session.id).unwrap();
        let messages = if ordinal % 2 == 0 {
            item_action_request(&handler, session, 0, 1, i8::try_from(ordinal).unwrap())
        } else {
            handler.handle_bag_item_use(session, -1, Some(template_id), false)
        };
        assert_hidden_costume_reveal_is_silent(&messages);
        assert!(messages.iter().any(|message| message.command == -36));
        let after = handler.active_player(session.id).unwrap();
        let selected = after
            .inventory
            .iter()
            .find(|item| item.template_id == ItemTemplateId(template_id))
            .unwrap();
        assert_hidden_costume_revealed(selected);
        assert_eq!(after.inventory.len(), original.inventory.len());
        assert_eq!(after.equipment, original.equipment);
        assert_eq!(
            (after.gold, after.gems, after.ruby),
            (original.gold, original.gems, original.ruby)
        );
        for previous in before
            .inventory
            .iter()
            .filter(|item| item.template_id.0 != template_id)
        {
            assert!(after.inventory.contains(previous));
        }
    }
    let before = handler.active_player(session.id).unwrap();
    let options = before
        .inventory
        .iter()
        .find(|item| item.template_id.0 == 1766)
        .unwrap()
        .options
        .clone();
    let repeated = handler.handle_bag_item_use(session, -1, Some(1766), true);
    assert_eq!(hidden_costume_notice_count(&repeated), 0);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        after.inventory.len() + after.equipment.len(),
        original.inventory.len()
    );
    assert_eq!(
        after
            .inventory
            .iter()
            .chain(after.equipment.iter())
            .find(|item| item.template_id.0 == 1766)
            .unwrap()
            .options,
        options
    );
    let saved = save_active_sessions(&repository, &handler.sessions);
    assert_eq!((saved.attempted, saved.saved, saved.failed), (1, 1, 0));
    let loaded = repository
        .load_by_account(original.account_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        loaded.inventory,
        handler.active_player(session.id).unwrap().inventory
    );
    assert_eq!(loaded.equipment, after.equipment);
}

#[test]
fn costume_hidden_options_owner_and_disciple_equip_reveal_once_and_keep_rolls() {
    for transfer_type in [4, 6] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(91_010 + i64::from(transfer_type)),
            "hiddenequip",
            |player| {
                configure_hidden_costume_player(player);
                if transfer_type == 6 {
                    let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
                    pet.equipment_capacity = 7;
                    pet.equipment_slot_created_at_ms = vec![0; 7];
                    player.pet = Some(pet);
                }
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = transfer_item_request(&handler, session, transfer_type, 0);
        assert_hidden_costume_reveal_is_silent(&messages);
        let after = handler.active_player(session.id).unwrap();
        let equipment = if transfer_type == 4 {
            &after.equipment
        } else {
            &after.pet.as_ref().unwrap().equipment
        };
        let costume = equipment.iter().find(|item| item.slot == 5).unwrap();
        assert_hidden_costume_revealed(costume);
        let options = costume.options.clone();
        let repository = MemoryPlayerRepository::new();
        repository.insert(after.as_ref().clone());
        let unequip_type = if transfer_type == 4 { 5 } else { 7 };
        let removed = transfer_item_request(&handler, session, unequip_type, 5);
        assert_eq!(hidden_costume_notice_count(&removed), 0);
        let bag = handler.active_player(session.id).unwrap();
        let slot = bag
            .inventory
            .iter()
            .find(|item| item.template_id.0 == 1766)
            .unwrap()
            .slot;
        let repeated = transfer_item_request(
            &handler,
            session,
            transfer_type,
            i8::try_from(slot).unwrap(),
        );
        assert_eq!(hidden_costume_notice_count(&repeated), 0);
        let after = handler.active_player(session.id).unwrap();
        let equipment = if transfer_type == 4 {
            &after.equipment
        } else {
            &after.pet.as_ref().unwrap().equipment
        };
        assert_eq!(
            equipment
                .iter()
                .find(|item| item.slot == 5)
                .unwrap()
                .options,
            options
        );
        let saved = save_active_sessions(&repository, &handler.sessions);
        assert_eq!((saved.saved, saved.failed), (1, 0));
        let loaded = repository
            .load_by_account(after.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(
            (loaded.equipment, loaded.pet),
            (after.equipment.clone(), after.pet.clone())
        );
    }
}

#[test]
fn costume_hidden_options_legacy_equip_only_reveals_the_selected_costume() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(91_030), "hiddenlegacy", |player| {
            configure_hidden_costume_player(player);
            player.equipment = vec![hidden_costume_stack(1767, 5)];
            player.inventory = vec![ItemStack {
                template_id: ItemTemplateId(0),
                options: Vec::new(),
                ..hidden_costume_stack(1766, 0)
            }];
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let messages = handler.handle_item_transfer_kind(
        session,
        nro_services::ItemTransferKind::BagToBody,
        0,
        false,
    );
    assert_eq!(hidden_costume_notice_count(&messages), 0);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        after.equipment.iter().find(|item| item.slot == 5),
        before.equipment.iter().find(|item| item.slot == 5)
    );
    handler.with_active_player_mut(session.id, |player| {
        player.inventory = vec![hidden_costume_stack(1766, 0)]
    });
    let messages = handler.handle_item_transfer_kind(
        session,
        nro_services::ItemTransferKind::BagToBody,
        0,
        false,
    );
    assert_hidden_costume_reveal_is_silent(&messages);
    assert_hidden_costume_revealed(
        handler
            .active_player(session.id)
            .unwrap()
            .equipment
            .iter()
            .find(|item| item.slot == 5)
            .unwrap(),
    );
}

#[test]
fn costume_hidden_options_rejected_equipment_does_not_reveal_or_consume() {
    for transfer_type in [4, 6] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(91_040 + i64::from(transfer_type)),
            "hiddenreject",
            |player| {
                configure_hidden_costume_player(player);
                player.power = 0;
                if transfer_type == 6 {
                    let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
                    pet.equipment_capacity = 7;
                    pet.equipment_slot_created_at_ms = vec![0; 7];
                    player.pet = Some(pet);
                }
            },
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let mut catalog = handler.catalog().as_ref().clone();
        catalog
            .items
            .get_mut(&ItemTemplateId(1766))
            .unwrap()
            .power_required = 2_000_000;
        *handler.catalog_store.write().unwrap() = Arc::new(catalog);
        let before = handler.active_player(session.id).unwrap();
        let messages = transfer_item_request(&handler, session, transfer_type, 0);
        assert_eq!(hidden_costume_notice_count(&messages), 0);
        assert!(messages.iter().any(|message| message.command == -26));
        let after = handler.active_player(session.id).unwrap();
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.equipment, before.equipment);
        assert_eq!(
            after.pet.as_ref().map(|pet| &pet.equipment),
            before.pet.as_ref().map(|pet| &pet.equipment)
        );
    }
}
