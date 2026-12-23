const FUSION_APPEARANCE_CASES: [(i8, Gender, (i16, i16, i16)); 9] = [
    (4, Gender::Earth, (380, 381, 382)),
    (4, Gender::Namek, (391, 392, 393)),
    (4, Gender::Saiyan, (380, 381, 382)),
    (6, Gender::Earth, (383, 384, 385)),
    (6, Gender::Namek, (391, 392, 393)),
    (6, Gender::Saiyan, (383, 384, 385)),
    (8, Gender::Earth, (870, 871, 872)),
    (8, Gender::Namek, (873, 874, 875)),
    (8, Gender::Saiyan, (867, 868, 869)),
];

#[test]
fn blue_fusion_uses_new_parts_in_both_equipment_orders_and_restores_outfits() {
    let catalog = test_catalog();
    for (fusion_type, gender, _) in FUSION_APPEARANCE_CASES {
        for (owner_costume, pet_costume) in [(1590, 1763), (1763, 1590)] {
            let mut player = player();
            player.gender = gender;
            player.equipment_capacity = 6;
            player.equipment_slot_created_at_ms = vec![0; 6];
            player.equipment = vec![ItemStack {
                slot: 5,
                template_id: ItemTemplateId(owner_costume),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            }];
            let mut pet = packet_pet();
            pet.fusion_type = 0;
            pet.equipment_capacity = 6;
            pet.equipment_slot_created_at_ms = vec![0; 6];
            pet.equipment = vec![ItemStack {
                template_id: ItemTemplateId(pet_costume),
                ..player.equipment[0].clone()
            }];
            player.pet = Some(pet);
            let original_parts = player_appearance_parts(&catalog, &player);
            let original_equipment = player.equipment.clone();
            let original_pet_equipment = player.pet.as_ref().unwrap().equipment.clone();
            match fusion_type {
                4 => crate::begin_pet_fusion(&mut player),
                6 => crate::begin_porata_fusion(&mut player),
                8 => crate::begin_porata2_fusion(&mut player),
                _ => unreachable!(),
            }
            .unwrap();
            assert_eq!(
                player_appearance_parts(&catalog, &player),
                GOGETA_BLUE_PARTS
            );
            assert_eq!(player_aura(&catalog, &player), 90);
            crate::finish_pet_fusion(&mut player).unwrap();
            assert_eq!(player_appearance_parts(&catalog, &player), original_parts);
            assert_eq!(player.equipment, original_equipment);
            assert_eq!(
                player.pet.as_ref().unwrap().equipment,
                original_pet_equipment
            );
        }
    }
}

#[test]
fn blue_fusion_requires_both_blue_costumes_and_a_fused_disciple() {
    assert!(is_blue_goku_cadic_fusion(Some(1590), Some(1763)));
    assert!(is_blue_goku_cadic_fusion(Some(1763), Some(1590)));
    for (owner, pet) in [
        (Some(1590), Some(1693)),
        (Some(1553), Some(1763)),
        (Some(1763), Some(1763)),
        (Some(1590), Some(1590)),
        (None, Some(1763)),
        (Some(1590), None),
    ] {
        assert!(!is_blue_goku_cadic_fusion(owner, pet));
    }
    let catalog = test_catalog();
    for (costume_id, aura) in [(CADIC_BLUE_COSTUME_ID, 60), (GOGETA_BLUE_COSTUME_ID, 90)] {
        let mut player = player();
        player.equipment = vec![ItemStack {
            slot: 5,
            template_id: ItemTemplateId(costume_id),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        }];
        let template = &catalog.items[&ItemTemplateId(costume_id)];
        assert_eq!(
            player_appearance_parts(&catalog, &player),
            (template.head, template.body, template.leg)
        );
        assert_eq!(player_aura(&catalog, &player), aura);
    }
}

#[test]
fn fusion_outfit_overrides_costume_and_restores_it_after_unfusion() {
    let catalog = test_catalog();
    for (fusion_type, gender, expected_parts) in FUSION_APPEARANCE_CASES {
        let mut player = player();
        player.gender = gender;
        player.equipment_capacity = 6;
        player.equipment_slot_created_at_ms = vec![0; 6];
        player.equipment.push(ItemStack {
            slot: 5,
            template_id: ItemTemplateId(1371),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });
        player.pet = Some(packet_pet());
        let original_parts = player_appearance_parts(&catalog, &player);
        let original_equipment = player.equipment.clone();
        let original_pet_equipment = player.pet.as_ref().unwrap().equipment.clone();
        assert_eq!(original_parts, (1317, 1318, 1319));

        match fusion_type {
            4 => crate::begin_pet_fusion(&mut player),
            6 => crate::begin_porata_fusion(&mut player),
            8 => crate::begin_porata2_fusion(&mut player),
            _ => unreachable!(),
        }
        .unwrap();
        assert_eq!(
            player_appearance_parts(&catalog, &player),
            expected_parts,
            "fusion={fusion_type} gender={gender:?}"
        );
        assert_eq!(player.pet.as_ref().unwrap().fusion_type, fusion_type);

        crate::finish_pet_fusion(&mut player).unwrap();
        assert_eq!(player_appearance_parts(&catalog, &player), original_parts);
        assert_eq!(player.equipment, original_equipment);
        assert_eq!(
            player.pet.as_ref().unwrap().equipment,
            original_pet_equipment
        );
    }
}

#[test]
fn fusion_outfit_preserves_gogeta_priority_and_rejects_matching_costumes() {
    let catalog = test_catalog();
    for (fusion_type, gender, standard_parts) in FUSION_APPEARANCE_CASES {
        for (owner_costume, pet_costume, expected_parts) in [
            (1553, 1693, (1578, 1581, 1582)),
            (1693, 1553, (1578, 1581, 1582)),
            (1553, 1553, standard_parts),
            (1693, 1693, standard_parts),
        ] {
            let mut player = player();
            player.gender = gender;
            player.equipment_capacity = 6;
            player.equipment_slot_created_at_ms = vec![0; 6];
            player.equipment.push(ItemStack {
                slot: 5,
                template_id: ItemTemplateId(owner_costume),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            });
            let mut pet = packet_pet();
            pet.fusion_type = fusion_type;
            pet.equipment_capacity = 6;
            pet.equipment_slot_created_at_ms = vec![0; 6];
            pet.equipment.push(ItemStack {
                template_id: ItemTemplateId(pet_costume),
                ..player.equipment[0].clone()
            });
            player.pet = Some(pet);
            let before = player.clone();

            assert_eq!(player_appearance_parts(&catalog, &player), expected_parts);
            assert_eq!(
                player_aura(&catalog, &player),
                if owner_costume == pet_costume { 84 } else { 91 }
            );
            assert_eq!(player, before);
        }
    }
}
