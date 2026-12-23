fn new_blue_aura_costumes() -> impl Iterator<Item = i16> {
    (1766..=1789).chain(1793..=1798).filter(|template_id| {
        !matches!(
            template_id,
            1766..=1779 | 1783 | 1787 | 1789 | 1795..=1798
        )
    })
}

const CUSTOM_COSTUME_AURA_CASES: [(i16, i16); 23] = [
    (1762, 37),
    (1764, 90),
    (1766, 87),
    (1767, 37),
    (1768, 10),
    (1769, 80),
    (1770, 89),
    (1771, 31),
    (1772, 5),
    (1773, 12),
    (1774, 20),
    (1775, 2),
    (1776, 22),
    (1777, 22),
    (1778, 16),
    (1779, 16),
    (1783, 77),
    (1787, 13),
    (1789, 5),
    (1795, 16),
    (1796, 24),
    (1797, 14),
    (1798, 95),
];

fn aura_costume(template_id: i16) -> ItemStack {
    ItemStack {
        slot: 5,
        template_id: ItemTemplateId(template_id),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 0,
    }
}

fn assert_costume_aura_packet(message: Message, character_id: i32, expected_aura: i16) {
    assert_eq!(message.command, 127);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 4);
    assert_eq!(reader.read_i32().unwrap(), character_id);
    assert_eq!(reader.read_i16().unwrap(), expected_aura);
    assert_eq!(reader.read_i8().unwrap(), -1);
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn custom_costume_auras_reach_owner_disciple_login_and_map_packets() {
    let catalog = test_catalog();
    for (template_id, aura) in CUSTOM_COSTUME_AURA_CASES {
        assert_eq!(catalog.items[&ItemTemplateId(template_id)].item_type, 5);
        for power in [1, 200_000_000_000] {
            let mut player = player();
            player.power = power;
            player.equipment_capacity = 6;
            player.equipment_slot_created_at_ms = vec![0; 6];
            player.equipment = vec![aura_costume(template_id)];
            let mut pet = packet_pet();
            pet.power = power;
            pet.equipment = player.equipment.clone();
            assert_eq!(
                player_aura(&catalog, &player),
                aura,
                "owner item {template_id}"
            );
            assert_eq!(pet_aura(&pet), aura, "disciple item {template_id}");
            assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, aura);
            assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, aura);
            let [high, low] = aura.to_be_bytes();
            for message in [
                encode_player_data(&catalog, &player, 231).unwrap(),
                encode_player_presence(&catalog, &player, 231).unwrap(),
            ] {
                assert!(message.payload.ends_with(&[high, low, 255, 255, 255]));
            }
        }
    }
}

#[test]
fn custom_costume_auras_require_the_costume_slot_and_restore_power_after_unequip() {
    let catalog = test_catalog();
    for (template_id, aura) in CUSTOM_COSTUME_AURA_CASES {
        let mut player = player();
        player.power = 200_000_000_000;
        player.equipment = vec![aura_costume(template_id)];
        let mut pet = packet_pet();
        pet.power = 1;
        pet.equipment = player.equipment.clone();
        assert_eq!(player_aura(&catalog, &player), aura);
        assert_eq!(pet_aura(&pet), aura);
        player.equipment[0].slot = 0;
        pet.equipment[0].slot = 0;
        assert_eq!(player_aura(&catalog, &player), 84);
        assert_eq!(pet_aura(&pet), -1);
        player.inventory = player.equipment.clone();
        player.equipment.clear();
        pet.equipment.clear();
        assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, 84);
        assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, -1);
    }
}

#[test]
fn goku_god_red_aura_reaches_owner_disciple_login_and_map_packets() {
    let catalog = test_catalog();
    assert_eq!(catalog.items[&ItemTemplateId(1787)].item_type, 5);
    for power in [1, 80_000_000_000, 200_000_000_000] {
        let mut player = player();
        player.power = power;
        player.equipment = vec![aura_costume(1787)];
        player.equipment_capacity = 6;
        player.equipment_slot_created_at_ms = vec![0; 6];
        let mut pet = packet_pet();
        pet.power = power;
        pet.equipment = player.equipment.clone();
        assert_eq!(player_aura(&catalog, &player), 13);
        assert_eq!(pet_aura(&pet), 13);
        assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, 13);
        assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, 13);
        for message in [
            encode_player_data(&catalog, &player, 231).unwrap(),
            encode_player_presence(&catalog, &player, 231).unwrap(),
        ] {
            assert!(message.payload.ends_with(&[0, 13, 255, 255, 255]));
        }
    }
}

#[test]
fn goku_god_red_aura_requires_the_equipped_costume_slot() {
    let catalog = test_catalog();
    let mut player = player();
    player.power = 1;
    player.equipment.clear();
    player.inventory = vec![ItemStack {
        slot: 0,
        ..aura_costume(1787)
    }];
    let mut pet = packet_pet();
    pet.power = 1;
    pet.equipment.clear();
    assert_eq!(player_aura(&catalog, &player), -1);
    assert_eq!(pet_aura(&pet), -1);
    player.equipment = player.inventory.clone();
    pet.equipment = player.inventory.clone();
    assert_eq!(player_aura(&catalog, &player), -1);
    assert_eq!(pet_aura(&pet), -1);
}

#[test]
fn goku_god_red_aura_clears_after_unequip_and_restores_power_auras() {
    let catalog = test_catalog();
    for (power, owner_aura, disciple_aura) in [
        (1, -1, -1),
        (80_000_000_000, 6, 13),
        (200_000_000_000, 84, 13),
    ] {
        let mut player = player();
        player.power = power;
        player.equipment = vec![aura_costume(1787)];
        let mut pet = packet_pet();
        pet.power = power;
        pet.equipment = player.equipment.clone();
        assert_eq!(player_aura(&catalog, &player), 13);
        assert_eq!(pet_aura(&pet), 13);
        player.equipment.clear();
        pet.equipment.clear();
        assert_eq!(player_aura(&catalog, &player), owner_aura);
        assert_eq!(pet_aura(&pet), disciple_aura);
        assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, owner_aura);
        assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, disciple_aura);
    }
}

#[test]
fn goku_god_red_aura_switches_to_blue_and_back_for_owner_and_disciple() {
    let catalog = test_catalog();
    let mut player = player();
    player.power = 1;
    let mut pet = packet_pet();
    pet.power = 1;
    for (template_id, aura) in [(1787, 13), (1788, 60), (1787, 13), (1590, 60)] {
        player.equipment = vec![aura_costume(template_id)];
        pet.equipment = player.equipment.clone();
        assert_eq!(player_aura(&catalog, &player), aura);
        assert_eq!(pet_aura(&pet), aura);
        assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, aura);
        assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, aura);
    }
}

#[test]
fn goku_god_red_aura_overrides_radar_and_restores_it_after_unequip() {
    let catalog = test_catalog();
    let mut player = player();
    player.power = 200_000_000_000;
    player.equipment.clear();
    player.radar_cards = vec![nro_domain::RadarCard {
        template_id: ItemTemplateId(828),
        amount: 0,
        max_amount: u8::try_from(catalog.radars[&828].max).unwrap(),
        level: nro_domain::MAX_RADAR_LEVEL,
        active: true,
        options: Vec::new(),
    }];
    let radar_aura = catalog.radars[&828].aura_id;
    assert_eq!(radar_aura, 1);
    assert_eq!(player_aura(&catalog, &player), radar_aura);
    let original_cards = player.radar_cards.clone();
    player.equipment = vec![aura_costume(1787)];
    assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, 13);
    player.equipment.clear();
    assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, radar_aura);
    assert_eq!(player.radar_cards, original_cards);
}

#[test]
fn new_costume_blue_aura_reaches_owner_disciple_login_and_map_packets() {
    let catalog = test_catalog();
    assert_eq!(new_blue_aura_costumes().count(), 9);
    for template_id in new_blue_aura_costumes() {
        assert_eq!(catalog.items[&ItemTemplateId(template_id)].item_type, 5);
        for power in [1, 200_000_000_000] {
            let mut player = player();
            player.power = power;
            player.equipment = vec![aura_costume(template_id)];
            player.equipment_capacity = 6;
            player.equipment_slot_created_at_ms = vec![0; 6];
            let mut pet = packet_pet();
            pet.power = power;
            pet.equipment = player.equipment.clone();
            assert_eq!(player_aura(&catalog, &player), 60, "item {template_id}");
            assert_eq!(pet_aura(&pet), 60, "disciple item {template_id}");
            assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, 60);
            assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, 60);
            for message in [
                encode_player_data(&catalog, &player, 231).unwrap(),
                encode_player_presence(&catalog, &player, 231).unwrap(),
            ] {
                assert!(message.payload.ends_with(&[0, 60, 255, 255, 255]));
            }
        }
    }
}

#[test]
fn new_costume_blue_aura_requires_the_equipped_costume_slot() {
    let catalog = test_catalog();
    for template_id in new_blue_aura_costumes() {
        let mut player = player();
        player.power = 1;
        player.equipment.clear();
        player.inventory = vec![ItemStack {
            slot: 0,
            ..aura_costume(template_id)
        }];
        assert_eq!(player_aura(&catalog, &player), -1);
        let mut pet = packet_pet();
        pet.power = 1;
        let mut wrong_slot = aura_costume(template_id);
        wrong_slot.slot = 0;
        player.equipment = vec![wrong_slot.clone()];
        pet.equipment = vec![wrong_slot];
        assert_eq!(player_aura(&catalog, &player), -1);
        assert_eq!(pet_aura(&pet), -1);
    }
}

#[test]
fn new_costume_blue_aura_clears_after_unequip_and_restores_power_auras() {
    let catalog = test_catalog();
    for template_id in new_blue_aura_costumes() {
        for (power, owner_aura, disciple_aura) in [(1, -1, -1), (200_000_000_000, 84, 13)] {
            let mut player = player();
            player.power = power;
            player.equipment = vec![aura_costume(template_id)];
            let mut pet = packet_pet();
            pet.power = power;
            pet.equipment = player.equipment.clone();
            assert_eq!(player_aura(&catalog, &player), 60);
            assert_eq!(pet_aura(&pet), 60);
            player.equipment.clear();
            pet.equipment.clear();
            assert_eq!(player_aura(&catalog, &player), owner_aura);
            assert_eq!(pet_aura(&pet), disciple_aura);
            assert_costume_aura_packet(encode_player_aura(&catalog, &player), 45, owner_aura);
            assert_costume_aura_packet(encode_pet_aura(player.id, &pet), -45, disciple_aura);
        }
    }
}

#[test]
fn new_costume_blue_aura_excludes_the_radar_and_crystals() {
    let catalog = test_catalog();
    for template_id in [1765, 1790, 1791, 1792] {
        assert_ne!(catalog.items[&ItemTemplateId(template_id)].item_type, 5);
        let mut player = player();
        player.power = 1;
        player.equipment = vec![aura_costume(template_id)];
        let mut pet = packet_pet();
        pet.power = 1;
        pet.equipment = player.equipment.clone();
        assert_eq!(player_aura(&catalog, &player), -1);
        assert_eq!(pet_aura(&pet), -1);
    }
}
