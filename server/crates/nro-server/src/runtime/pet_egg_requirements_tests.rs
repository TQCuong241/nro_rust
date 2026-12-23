fn pet_egg_requirements_runtime(
    account_id: i64,
    configure: impl FnOnce(&mut PlayerSnapshot),
) -> (RuntimeHandler, SessionContext, Arc<AtomicBool>, WorldWorker) {
    let (handler, session, running, worker) = active_test_runtime(
        AccountId(account_id),
        &format!("eggreq{account_id}"),
        |player| {
            player.map_id = MapId(21);
            player.position = Position { x: 700, y: 336 };
            player.power = 0;
            player.potential = 0;
            player.gold = MABU_EGG_FAST_HATCH_GOLD;
            player.inventory.clear();
            player.inventory_capacity = 2;
            player.inventory_slot_created_at_ms = vec![0; 2];
            let mut pet = basic_pet_snapshot(0);
            pet.limit_power = 7;
            pet.power = nro_services::MABU_HATCH_REQUIRED_PET_POWER;
            player.pet = Some(pet);
            player.mabu_egg = Some(MabuEggState {
                created_at_ms: 0,
                incubation_ms: 0,
            });
            configure(player);
        },
    );
    assert_eq!(
        handler.catalog().items[&ItemTemplateId(2026)].name,
        "Trứng Admin"
    );
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.inventory.push(ItemStack {
            slot: 0,
            template_id: ItemTemplateId(2026),
            quantity: 2,
            options: Vec::new(),
            created_at_ms: 0,
        });
    }
    (handler, session, running, worker)
}

fn pet_egg_requirements_assert_notice(messages: &[Message], expected: &str) {
    let notice = messages
        .iter()
        .find(|message| message.command == -25)
        .unwrap();
    assert!(notice.reader().read_utf().unwrap().contains(expected));
}

fn pet_egg_requirements_open_hatch_confirmation(handler: &RuntimeHandler, session: SessionContext) {
    open_npc(handler, session, MABU_EGG_NPC_ID);
    let confirmation = select_npc(handler, session, MABU_EGG_NPC_ID, 0);
    let (_, title, _) = decode_npc_menu(&confirmation[0]);
    assert!(title.contains("40 "));
}

fn pet_egg_requirements_open_admin_confirmation(handler: &RuntimeHandler, session: SessionContext) {
    let messages = handler.handle_bag_item_use(session, 0, None, false);
    let menu = messages
        .iter()
        .find(|message| message.command == 32)
        .unwrap();
    let (npc, title, options) = decode_npc_menu(menu);
    assert_eq!(npc, SOCIAL_MENU_NPC_ID);
    assert!(title.contains("Admin"));
    assert!(title.contains("15 "));
    assert_eq!(options.len(), 2);
}

#[test]
fn pet_egg_requirements_mabu_rejects_underpowered_disciple_without_changing_egg_or_gold() {
    for (index, power) in [0, nro_services::MABU_HATCH_REQUIRED_PET_POWER - 1]
        .into_iter()
        .enumerate()
    {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_100 + i64::try_from(index).unwrap(), |player| {
                player.power = 120_000_000_000;
                let pet = player.pet.as_mut().unwrap();
                pet.power = power;
                pet.potential = 120_000_000_000;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        pet_egg_requirements_open_hatch_confirmation(&handler, session);
        let before = handler.active_player(session.id).unwrap();

        let rejected = select_npc(&handler, session, MABU_EGG_NPC_ID, 0);

        pet_egg_requirements_assert_notice(&rejected, "40 ");
        assert!(!rejected.iter().any(|message| message.command == -117));
        assert!(!handler.mabu_hatch_pending(session.id));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn pet_egg_requirements_mabu_requires_an_existing_disciple() {
    let (handler, session, running, worker) =
        pet_egg_requirements_runtime(89_102, |player| player.pet = None);
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    pet_egg_requirements_open_hatch_confirmation(&handler, session);
    let before = handler.active_player(session.id).unwrap();

    let rejected = select_npc(&handler, session, MABU_EGG_NPC_ID, 0);

    pet_egg_requirements_assert_notice(&rejected, "Ma B");
    assert!(!handler.mabu_hatch_pending(session.id));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn pet_egg_requirements_mabu_confirmation_rechecks_current_disciple_power() {
    let (handler, session, running, worker) = pet_egg_requirements_runtime(89_103, |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    pet_egg_requirements_open_hatch_confirmation(&handler, session);
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.pet.as_mut().unwrap().power = nro_services::MABU_HATCH_REQUIRED_PET_POWER - 1;
    }
    let before = handler.active_player(session.id).unwrap();

    let rejected = select_npc(&handler, session, MABU_EGG_NPC_ID, 0);

    pet_egg_requirements_assert_notice(&rejected, "40 ");
    assert!(!handler.mabu_hatch_pending(session.id));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn pet_egg_requirements_mabu_completion_rechecks_power_and_restores_egg_visibility_on_failure() {
    let (handler, session, running, worker) = pet_egg_requirements_runtime(89_104, |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    pet_egg_requirements_open_hatch_confirmation(&handler, session);
    let started = select_npc(&handler, session, MABU_EGG_NPC_ID, 0);
    assert!(started.iter().any(|message| message.command == -117));
    let completes_at = handler.scheduled.lock().unwrap().mabu_hatches[&session.id].completes_at;
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!()
        };
        active.pet.as_mut().unwrap().power = nro_services::MABU_HATCH_REQUIRED_PET_POWER - 1;
    }
    let before = handler.active_player(session.id).unwrap();

    let batches = handler.complete_due_runtime_actions(completes_at);

    let hatch = batches
        .iter()
        .find(|batch| batch.kind == ScheduledMessageKind::MabuHatch)
        .unwrap();
    pet_egg_requirements_assert_notice(&hatch.messages, "40 ");
    assert!(hatch.messages.iter().any(|message| message.command == -122));
    assert!(!handler.mabu_hatch_pending(session.id));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn pet_egg_requirements_admin_rejects_missing_wrong_or_underpowered_disciple_without_consumption() {
    for (index, pet_state) in [
        None,
        Some((0, 120_000_000_000)),
        Some((1, 59_999_999_999)),
        Some((9, 120_000_000_000)),
    ]
    .into_iter()
    .enumerate()
    {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_110 + i64::try_from(index).unwrap(), |player| {
                player.power = 120_000_000_000;
                player.pet = pet_state.map(|(type_pet, power)| {
                    let mut pet = basic_pet_snapshot(0);
                    pet.type_pet = type_pet;
                    pet.power = power;
                    pet.potential = 120_000_000_000;
                    pet
                });
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let before = handler.active_player(session.id).unwrap();
        for action in [0, 3] {
            let rejected = handler.handle_item_action(session, action, 1, 0, None);
            let expected = if pet_state.is_some_and(|(type_pet, _)| type_pet == 1) {
                "60 "
            } else {
                "Admin"
            };
            pet_egg_requirements_assert_notice(&rejected, expected);
            assert_eq!(handler.active_player(session.id).unwrap(), before);
        }
    }
}

#[test]
fn pet_egg_requirements_admin_accepts_sixty_billion_and_requires_confirmation_for_another_egg() {
    for (index, power) in [60_000_000_000, 60_000_000_001].into_iter().enumerate() {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_120 + i64::try_from(index).unwrap(), |player| {
                let pet = player.pet.as_mut().unwrap();
                pet.type_pet = 1;
                pet.power = power;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };

        let accepted = handler.handle_bag_item_use(session, -1, Some(2026), false);

        pet_egg_requirements_assert_notice(&accepted, "Admin");
        let after = handler.active_player(session.id).unwrap();
        let pet = after.pet.as_ref().unwrap();
        assert_eq!(pet.type_pet, 11);
        assert_eq!(pet.power, 15_000_000);
        assert_eq!(pet.limit_power, 7);
        assert_eq!(after.inventory[0].quantity, 1);
        assert_eq!(after.gold, MABU_EGG_FAST_HATCH_GOLD);
        assert_eq!(after.power, 0);

        let replayed = handler.handle_item_action(session, 3, 1, 0, None);

        assert!(replayed.iter().any(|message| message.command == 32));
        assert_eq!(handler.active_player(session.id).unwrap(), after);
    }
}

#[test]
fn pet_egg_requirements_admin_equipment_shortcut_cannot_bypass_required_power() {
    let (handler, session, running, worker) = pet_egg_requirements_runtime(89_122, |player| {
        let pet = player.pet.as_mut().unwrap();
        pet.type_pet = 1;
        pet.power = 59_999_999_999;
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();

    let rejected = handler.handle_item_transfer_kind(
        session,
        nro_services::ItemTransferKind::BagToBody,
        0,
        false,
    );

    pet_egg_requirements_assert_notice(&rejected, "60 ");
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn pet_egg_requirements_admin_existing_disciple_needs_confirmation_but_no_power_threshold() {
    for (index, power) in [0, 15_000_000, 59_999_999_999, 60_000_000_000]
        .into_iter()
        .enumerate()
    {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_130 + i64::try_from(index).unwrap(), |player| {
                let pet = player.pet.as_mut().unwrap();
                pet.type_pet = 11;
                pet.power = power;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let before = handler.active_player(session.id).unwrap();

        pet_egg_requirements_open_admin_confirmation(&handler, session);

        assert_eq!(handler.active_player(session.id).unwrap(), before);

        let accepted = select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);

        pet_egg_requirements_assert_notice(&accepted, "Admin");
        let after = handler.active_player(session.id).unwrap();
        let pet = after.pet.as_ref().unwrap();
        assert_eq!(pet.type_pet, 11);
        assert_eq!(pet.power, 15_000_000);
        assert_eq!(pet.limit_power, 7);
        assert!((5_000..=10_000).contains(&pet.base_hp));
        assert!((1_000..=1_500).contains(&pet.base_damage));
        assert!(!pet.skills.is_empty());
        assert_eq!(after.inventory[0].quantity, 1);
        assert_eq!(after.gold, before.gold);
        assert_eq!(after.power, before.power);
        assert_eq!(after.mabu_egg, before.mabu_egg);
    }
}

#[test]
fn pet_egg_requirements_admin_declining_preserves_disciple_and_egg_and_revokes_confirmation() {
    let (handler, session, running, worker) = pet_egg_requirements_runtime(89_134, |player| {
        let pet = player.pet.as_mut().unwrap();
        pet.type_pet = 11;
        pet.power = 15_000_000;
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    pet_egg_requirements_open_admin_confirmation(&handler, session);

    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 1);

    assert_eq!(handler.active_player(session.id).unwrap(), before);
    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn pet_egg_requirements_admin_client_item_confirmation_cannot_bypass_single_use_menu() {
    let (handler, session, running, worker) = pet_egg_requirements_runtime(89_135, |player| {
        let pet = player.pet.as_mut().unwrap();
        pet.type_pet = 11;
        pet.power = 15_000_000;
    });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();

    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);

    let forged = handler.handle_item_action(session, 3, 1, 0, None);
    assert!(forged.iter().any(|message| message.command == 32));
    assert_eq!(handler.active_player(session.id).unwrap(), before);

    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    let after_first = handler.active_player(session.id).unwrap();
    assert_eq!(after_first.inventory[0].quantity, 1);

    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), after_first);

    pet_egg_requirements_open_admin_confirmation(&handler, session);
    assert_eq!(handler.active_player(session.id).unwrap(), after_first);
    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    let after_second = handler.active_player(session.id).unwrap();
    assert!(after_second.inventory.is_empty());
    assert_eq!(after_second.pet.as_ref().unwrap().type_pet, 11);
    assert_eq!(after_second.pet.as_ref().unwrap().power, 15_000_000);

    select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), after_second);
}

#[test]
fn pet_egg_requirements_admin_confirmation_rechecks_current_disciple_type() {
    for (index, type_pet) in [None, Some(0), Some(1), Some(9)].into_iter().enumerate() {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_140 + i64::try_from(index).unwrap(), |player| {
                player.pet.as_mut().unwrap().type_pet = 11;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        pet_egg_requirements_open_admin_confirmation(&handler, session);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            active.pet = type_pet.map(|type_pet| {
                let mut pet = basic_pet_snapshot(0);
                pet.type_pet = type_pet;
                pet.power = 60_000_000_000;
                pet
            });
        }
        let before = handler.active_player(session.id).unwrap();

        let rejected = select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);

        pet_egg_requirements_assert_notice(&rejected, "Admin");
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn pet_egg_requirements_admin_confirmation_is_bound_to_egg_slot_template_and_creation_time() {
    for scenario in 0..4 {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_150 + scenario, |player| {
                player.pet.as_mut().unwrap().type_pet = 11;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        pet_egg_requirements_open_admin_confirmation(&handler, session);
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            match scenario {
                0 => active.inventory[0].template_id = ItemTemplateId(568),
                1 => {
                    active.inventory[0].created_at_ms = 1;
                    active.inventory_slot_created_at_ms[0] = 1;
                }
                2 => active.inventory.clear(),
                3 => active.inventory[0].slot = 1,
                _ => unreachable!(),
            }
        }
        let before = handler.active_player(session.id).unwrap();

        let rejected = select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);

        assert!(rejected.iter().any(|message| message.command == -25));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn pet_egg_requirements_admin_confirmation_rejects_map_changes_wrong_npc_and_invalid_choices() {
    for scenario in 0..4 {
        let (handler, session, running, worker) =
            pet_egg_requirements_runtime(89_160 + scenario, |player| {
                player.pet.as_mut().unwrap().type_pet = 11;
            });
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        pet_egg_requirements_open_admin_confirmation(&handler, session);
        if scenario == 0 {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                panic!()
            };
            active.map_id = MapId(22);
        }
        let before = handler.active_player(session.id).unwrap();
        let (npc, choice) = match scenario {
            0 => (SOCIAL_MENU_NPC_ID, 0),
            1 => (0, 0),
            2 => (SOCIAL_MENU_NPC_ID, -1),
            3 => (SOCIAL_MENU_NPC_ID, 2),
            _ => unreachable!(),
        };

        let rejected = select_npc(&handler, session, npc, choice);

        assert!(rejected.iter().any(|message| message.command == -25));
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        select_npc(&handler, session, SOCIAL_MENU_NPC_ID, 0);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}
