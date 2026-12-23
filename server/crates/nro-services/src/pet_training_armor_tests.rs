fn training_armor_catalog() -> GameCatalog {
    let mut catalog = catalog();
    for template_id in [529, 530, 531, 534, 535, 536, 1799, 1802] {
        let armor = template(template_id, 32, 3, false);
        catalog.items.insert(armor.id, armor);
    }
    catalog
}

fn training_armor_player(template_id: i16, time: i32) -> PlayerSnapshot {
    let mut player = player();
    let mut disciple = pet(0, 1_500_000);
    disciple.base_hp = 1_000;
    disciple.base_mp = 1_000;
    disciple.base_damage = 1_000;
    disciple.base_defense = 50;
    disciple.base_critical = 5;
    disciple.hp = 1_000;
    disciple.mp = 1_000;
    disciple.refresh_derived_vitals();
    player.pet = Some(disciple);
    let mut armor = item(5, template_id, 1, 500);
    armor.options = vec![ItemOption {
        option_id: 9,
        param: time,
    }];
    player.inventory.push(armor);
    player.inventory_slot_created_at_ms[5] = 500;
    player
}

#[test]
fn pet_training_armor_never_reduces_stats_or_grants_a_training_buff() {
    let catalog = training_armor_catalog();
    for template_id in [529, 530, 531, 534, 535, 536, 1799, 1802] {
        for time in [0, 1, 999, 1_000] {
            let mut player = training_armor_player(template_id, time);
            let before = player.pet.as_ref().unwrap().clone();
            let armor = player
                .inventory
                .iter()
                .find(|item| item.slot == 5)
                .unwrap()
                .clone();
            let outcome = transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::BagToPetBody,
                5,
                900,
            )
            .unwrap();
            assert!(outcome.bag_changed && outcome.pet_body_changed);
            assert!(!outcome.body_changed);
            let after = player.pet.as_ref().unwrap();
            assert_eq!(after.equipment_capacity, 7);
            assert_eq!(after.equipment_slot_created_at_ms.len(), 7);
            assert_eq!(after.equipment_slot_created_at_ms[6], 500);
            assert_eq!(after.equipment[0].slot, 6);
            assert_eq!(after.equipment[0].template_id, armor.template_id);
            assert_eq!(after.equipment[0].options, armor.options);
            assert_eq!(after.derived_stats(), before.derived_stats());
            assert_eq!(
                (after.hp, after.mp, after.stamina),
                (before.hp, before.mp, before.stamina)
            );
            assert_eq!(after.power, before.power);
            assert_eq!(after.potential, before.potential);
            player.sweep_training_armor();
            assert_eq!(
                player.pet.as_ref().unwrap().equipment[0].options,
                armor.options
            );
            transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::PetBodyToBag,
                6,
                1_000,
            )
            .unwrap();
            assert_eq!(
                player.pet.as_ref().unwrap().derived_stats(),
                before.derived_stats()
            );
            assert!(player.pet.as_ref().unwrap().equipment.is_empty());
            assert_eq!(
                player
                    .inventory
                    .iter()
                    .find(|item| item.template_id == armor.template_id)
                    .unwrap()
                    .options,
                armor.options
            );
        }
    }
}

#[test]
fn pet_training_armor_applies_crystal_bonuses_without_the_player_penalty() {
    let catalog = training_armor_catalog();
    let mut player = training_armor_player(1799, 999);
    let armor = player
        .inventory
        .iter_mut()
        .find(|item| item.slot == 5)
        .unwrap();
    armor.options.extend([
        ItemOption {
            option_id: 107,
            param: 3,
        },
        ItemOption {
            option_id: 102,
            param: 3,
        },
        ItemOption {
            option_id: 50,
            param: 3,
        },
        ItemOption {
            option_id: 77,
            param: 5,
        },
        ItemOption {
            option_id: 103,
            param: 5,
        },
    ]);
    let before = player.pet.as_ref().unwrap().derived_stats();
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        5,
        900,
    )
    .unwrap();
    let after = player.pet.as_ref().unwrap().derived_stats();
    assert_eq!(after.attack, before.attack * 103 / 100);
    assert_eq!(after.max_hp, before.max_hp * 105 / 100);
    assert_eq!(after.max_mp, before.max_mp * 105 / 100);
    assert_eq!(after.defense, before.defense);
    assert_eq!(after.critical, before.critical);
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::PetBodyToBag,
        6,
        1_000,
    )
    .unwrap();
    assert_eq!(player.pet.as_ref().unwrap().derived_stats(), before);
}

#[test]
fn pet_training_armor_five_gets_equipment_stats_without_training_attack_changes() {
    let catalog = training_armor_catalog();
    let mut player = training_armor_player(1802, 999);
    let before = player.pet.as_ref().unwrap().derived_stats();
    let armor = player.inventory.iter_mut().find(|item| item.slot == 5).unwrap();
    armor.options.extend([
        ItemOption { option_id: 77, param: 15 },
        ItemOption { option_id: 103, param: 15 },
        ItemOption { option_id: 94, param: 5 },
        ItemOption { option_id: 47, param: 50_000 },
    ]);
    transfer_item(&catalog, &mut player, ItemTransferKind::BagToPetBody, 5, 900).unwrap();
    let worn = player.pet.as_ref().unwrap().derived_stats();
    assert_eq!((worn.max_hp, worn.max_mp, worn.attack), (1_150, 1_150, 1_000));
    assert_eq!(worn.defense, before.defense + 50_000);
    transfer_item(&catalog, &mut player, ItemTransferKind::PetBodyToBag, 6, 1_000).unwrap();
    let removed = player.pet.as_ref().unwrap().derived_stats();
    assert_eq!(removed, before);
}

#[test]
fn pet_training_armor_swaps_at_the_exact_bag_slot_without_losing_options() {
    let catalog = training_armor_catalog();
    let mut player = training_armor_player(529, 20);
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        5,
        900,
    )
    .unwrap();
    let original = player.pet.as_ref().unwrap().equipment[0].clone();
    let mut replacement = item(5, 1799, 1, 600);
    replacement.options = vec![ItemOption {
        option_id: 50,
        param: 3,
    }];
    player.inventory.push(replacement.clone());
    player.inventory_slot_created_at_ms[5] = 600;
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        5,
        1_000,
    )
    .unwrap();
    let equipped = &player.pet.as_ref().unwrap().equipment[0];
    assert_eq!(equipped.slot, 6);
    assert_eq!(equipped.template_id, replacement.template_id);
    assert_eq!(equipped.options, replacement.options);
    let returned = player.inventory.iter().find(|item| item.slot == 5).unwrap();
    assert_eq!(returned.template_id, original.template_id);
    assert_eq!(returned.options, original.options);
    assert_eq!(returned.created_at_ms, original.created_at_ms);
    assert_eq!(
        player.inventory_slot_created_at_ms[5],
        original.created_at_ms
    );
}

#[test]
fn pet_training_armor_rejections_are_atomic_and_keep_equipment_requirements() {
    for (pet_power, required_power, gender, expected) in [
        (1_499_999, 0, 3, ItemTransferError::PetPowerRequired),
        (
            1_500_000,
            2_000_000,
            3,
            ItemTransferError::InsufficientPower,
        ),
        (1_500_000, 0, 2, ItemTransferError::WrongGender),
    ] {
        let mut catalog = training_armor_catalog();
        let template = catalog.items.get_mut(&ItemTemplateId(1799)).unwrap();
        template.power_required = required_power;
        template.gender = gender;
        let mut player = training_armor_player(1799, 999);
        player.pet.as_mut().unwrap().power = pet_power;
        let before = player.clone();
        assert_eq!(
            transfer_item(
                &catalog,
                &mut player,
                ItemTransferKind::BagToPetBody,
                5,
                900
            ),
            Err(expected)
        );
        assert_eq!(player, before);
    }
}

#[test]
fn pet_training_armor_unequip_rejects_a_full_bag_without_losing_the_item() {
    let catalog = training_armor_catalog();
    let mut player = training_armor_player(1799, 999);
    transfer_item(
        &catalog,
        &mut player,
        ItemTransferKind::BagToPetBody,
        5,
        900,
    )
    .unwrap();
    player.inventory = (0..player.inventory_capacity)
        .map(|slot| item(u16::try_from(slot).unwrap(), 201, 1, slot as u64))
        .collect();
    for (slot, time) in player.inventory_slot_created_at_ms.iter_mut().enumerate() {
        *time = slot as u64;
    }
    let before = player.clone();
    assert_eq!(
        transfer_item(
            &catalog,
            &mut player,
            ItemTransferKind::PetBodyToBag,
            6,
            1_000
        ),
        Err(ItemTransferError::InventoryFull)
    );
    assert_eq!(player, before);
}
