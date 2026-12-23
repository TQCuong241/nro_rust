#[test]
fn equipment_admission_public_transfer_safety() {
    let catalog = GameCatalog::from_nosql_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    ).unwrap();
    let mut base = player();
    base.equipment_capacity = 13;
    base.equipment_slot_created_at_ms = (123..136).collect();
    base.inventory.clear();
    base.power = i64::MAX;
    let mut rejected = 0;
    for template in catalog.items.values().filter(|template| template.item_type == 36) {
        let mut candidate = base.clone();
        candidate.inventory = vec![ItemStack { slot: 5, template_id: template.id, quantity: 1, options: Vec::new(), created_at_ms: 777 }];
        candidate.inventory_slot_created_at_ms[5] = 777;
        let before = candidate.clone();
        assert_eq!(transfer_item(&catalog, &mut candidate, ItemTransferKind::BagToBody, 5, 999), Err(ItemTransferError::NotEquipment));
        assert_eq!(candidate, before);
        rejected += 1;
    }
    assert_eq!(rejected, 12);
    let mut equipped = 0;
    for template in catalog.items.values().filter(|template| template.item_type == 99 && template.part == 0) {
        for actor in 0..2 {
            let mut candidate = base.clone();
            candidate.inventory = vec![ItemStack { slot: 5, template_id: template.id, quantity: 1, options: Vec::new(), created_at_ms: 777 }];
            candidate.inventory_slot_created_at_ms[5] = 777;
            let kind = if actor == 0 { ItemTransferKind::BagToBody } else { ItemTransferKind::BagToPetBody };
            if actor != 0 {
                let mut disciple = pet(0, 1_500_000);
                disciple.equipment_capacity = 13;
                disciple.equipment_slot_created_at_ms.resize(13, 456);
                candidate.pet = Some(disciple);
            }
            let before = candidate.clone();
            let outcome = transfer_item(&catalog, &mut candidate, kind, 5, 999).unwrap();
            assert!(outcome.bag_changed);
            assert!(candidate.inventory.is_empty());
            assert_eq!(candidate.inventory_slot_created_at_ms[5], if actor == 0 { before.equipment_slot_created_at_ms[11] } else { 456 });
            let (body, times) = if actor == 0 { (&candidate.equipment, &candidate.equipment_slot_created_at_ms) } else {
                let disciple = candidate.pet.as_ref().unwrap();
                assert_eq!(disciple.equipment_capacity, 13);
                (&disciple.equipment, &disciple.equipment_slot_created_at_ms)
            };
            let stored = body.iter().find(|item| item.slot == 11).unwrap();
            assert_eq!(stored.template_id, template.id);
            assert_eq!(stored.created_at_ms, 777);
            assert_eq!(times[11], 777);
            if actor != 0 {
                assert_eq!(candidate.equipment, before.equipment);
                assert_eq!(candidate.equipment_slot_created_at_ms, before.equipment_slot_created_at_ms);
            }
            assert_eq!(candidate.gold, before.gold);
            assert_eq!(candidate.gems, before.gems);
            assert_eq!(candidate.ruby, before.ruby);
            assert_eq!(candidate.main_task, before.main_task);
            equipped += 1;
        }
    }
    assert_eq!(equipped, 14);
    let mut unknown = base.clone();
    unknown.inventory = vec![ItemStack { slot: 5, template_id: ItemTemplateId(30_000), quantity: 1, options: Vec::new(), created_at_ms: 777 }];
    unknown.inventory_slot_created_at_ms[5] = 777;
    let before = unknown.clone();
    assert_eq!(transfer_item(&catalog, &mut unknown, ItemTransferKind::BagToBody, 5, 999), Err(ItemTransferError::UnknownTemplate(30_000)));
    assert_eq!(unknown, before);
    let mut invalid = base.clone();
    invalid.hp = -1;
    let before = invalid.clone();
    assert_eq!(transfer_item(&catalog, &mut invalid, ItemTransferKind::BagToBody, 5, 999), Err(ItemTransferError::InvalidState));
    assert_eq!(invalid, before);
}
