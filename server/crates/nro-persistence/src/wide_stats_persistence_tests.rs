use super::*;

#[test]
fn pet_training_armor_seventh_slot_survives_mongodb_serialization() {
    let mut player = wide_player();
    let pet = player.pet.as_mut().unwrap();
    pet.equipment_capacity = 7;
    pet.equipment_slot_created_at_ms.resize(7, 0);
    pet.equipment_slot_created_at_ms[6] = 123_456;
    pet.equipment.push(nro_domain::ItemStack {
        slot: 6,
        template_id: nro_domain::ItemTemplateId(1799),
        quantity: 1,
        options: vec![
            nro_domain::ItemOption {
                option_id: 9,
                param: 999,
            },
            nro_domain::ItemOption {
                option_id: 107,
                param: 3,
            },
            nro_domain::ItemOption {
                option_id: 102,
                param: 3,
            },
            nro_domain::ItemOption {
                option_id: 50,
                param: 3,
            },
            nro_domain::ItemOption {
                option_id: 77,
                param: 5,
            },
            nro_domain::ItemOption {
                option_id: 103,
                param: 5,
            },
        ],
        created_at_ms: 123_456,
    });
    player.refresh_derived_vitals_at(0);
    let encoded = encode_stored_player(&player, &HashMap::new());
    let loaded = parse_player_line(&encoded).unwrap();
    let original = player.pet.as_ref().unwrap();
    let restored = loaded.pet.as_ref().unwrap();
    assert_eq!(restored.equipment_capacity, 7);
    assert_eq!(
        restored.equipment_slot_created_at_ms,
        original.equipment_slot_created_at_ms
    );
    assert_eq!(restored.equipment, original.equipment);
    assert_eq!(restored.derived_stats(), original.derived_stats());
    assert_eq!(restored.power, original.power);
    assert_eq!(restored.skills, original.skills);
}

fn wide_player() -> PlayerSnapshot {
    let mut player = crate::new_player_snapshot(
        &NewPlayer {
            account_id: AccountId(1),
            name: "WideStats".to_owned(),
            gender: Gender::Earth,
            head: 0,
        },
        PlayerId(1),
    );
    player.power = 10_000_000_000;
    player.potential = 9_000_000_000;
    player.base_hp = 8_000_000_000;
    player.base_mp = 7_000_000_000;
    player.base_damage = 6_000_000_000;
    player.base_defense = 5_000_000_000;
    player.refresh_derived_vitals();
    player.hp = 4_000_000_000;
    player.mp = 3_000_000_000;
    player.pet = Some(nro_domain::PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "WidePet".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 1,
        limit_power: 0,
        power: 10_000_000_000,
        potential: 9_000_000_000,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 8_000_000_000,
        base_mp: 7_000_000_000,
        base_damage: 6_000_000_000,
        base_defense: 5_000_000_000,
        base_critical: 0,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 4_000_000_000,
        mp: 3_000_000_000,
        equipment: Vec::new(),
        equipment_capacity: 6,
        equipment_slot_created_at_ms: vec![0; 6],
        skills: Vec::new(),
    });
    player
}

#[test]
fn wide_economy_mongodb_preserves_two_trillion_money_coins_and_stats() {
    let mut player = wide_player();
    player.gold = nro_domain::MAX_GAME_VALUE;
    player.gems = nro_domain::MAX_GAME_VALUE - 1;
    player.ruby = nro_domain::MAX_GAME_VALUE - 2;
    player.base_hp = nro_domain::MAX_GAME_VALUE;
    player.base_mp = nro_domain::MAX_GAME_VALUE;
    player.base_damage = nro_domain::MAX_GAME_VALUE;
    player.inventory = vec![nro_domain::ItemStack {
        slot: 0,
        template_id: nro_domain::CHILL_COIN_TEMPLATE_ID,
        quantity: nro_domain::MAX_GAME_VALUE,
        options: Vec::new(),
        created_at_ms: 1,
    }];
    player.refresh_derived_vitals_at(0);
    let encoded = encode_stored_player(&player, &HashMap::new());
    let loaded = parse_player_line(&encoded).unwrap();
    assert_eq!(
        (loaded.gold, loaded.gems, loaded.ruby),
        (player.gold, player.gems, player.ruby)
    );
    assert_eq!(loaded.inventory, player.inventory);
    assert_eq!(loaded.base_hp, player.base_hp);
    assert_eq!(loaded.base_mp, player.base_mp);
    assert_eq!(loaded.base_damage, player.base_damage);
    let record = ConsignmentRecord {
        id: 1,
        player_id: player.id,
        tab: 2,
        item_id: nro_domain::ItemTemplateId(194),
        gold_price: nro_domain::MAX_GAME_VALUE,
        ruby_price: -1,
        quantity: 9_999,
        options: Vec::new(),
        listed_at_ms: 1,
        sold: false,
    };
    assert_eq!(
        parse_consignment_line(&encode_consignment_record(&record)).unwrap(),
        record
    );
}

#[test]
fn wide_economy_pet_caps_base_and_buffed_stats_without_changing_potential() {
    let mut player = wide_player();
    let pet = player.pet.as_mut().unwrap();
    let potential = pet.potential;
    pet.base_hp = i64::MAX;
    pet.base_mp = i64::MAX;
    pet.base_damage = i64::MAX;
    pet.base_defense = i64::MAX;
    pet.hp = i64::MAX;
    pet.mp = i64::MAX;
    pet.refresh_derived_vitals();
    let stats = pet.derived_stats();
    assert_eq!(
        (pet.base_hp, pet.base_mp, pet.base_damage, pet.base_defense),
        (
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE
        )
    );
    assert_eq!(
        (stats.max_hp, stats.max_mp, stats.attack, stats.defense),
        (
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE
        )
    );
    assert_eq!(
        (pet.hp, pet.mp),
        (nro_domain::MAX_GAME_VALUE, nro_domain::MAX_GAME_VALUE)
    );
    assert_eq!(pet.potential, potential);
}

#[test]
fn wide_economy_legacy_dump_preserves_two_trillion_money_and_item_quantity() {
    use crate::legacy_player::*;
    let mut player = wide_player();
    player.gold = nro_domain::MAX_GAME_VALUE;
    player.gems = nro_domain::MAX_GAME_VALUE - 1;
    player.ruby = nro_domain::MAX_GAME_VALUE - 2;
    player.inventory = vec![nro_domain::ItemStack {
        slot: 0,
        template_id: nro_domain::CHILL_COIN_TEMPLATE_ID,
        quantity: nro_domain::MAX_GAME_VALUE,
        options: Vec::new(),
        created_at_ms: 1,
    }];
    let mut dump = vec!["0".to_owned(); 67];
    for (index, value) in [
        (0, player.id.0.to_string()),
        (1, player.account_id.0.to_string()),
        (2, player.name.clone()),
        (3, player.head.to_string()),
        (4, (player.gender as i8).to_string()),
        (6, "-1".to_owned()),
        (7, encode_inventory(&player)),
        (8, encode_location(&player)),
        (9, encode_points(&player)),
        (10, encode_magic_tree(&player)),
        (11, encode_items_body(&player)),
        (12, encode_items_bag(&player)),
        (13, encode_items_box(&player)),
        (17, "[]".to_owned()),
        (18, "[]".to_owned()),
        (19, encode_intrinsic(&player)),
        (20, encode_item_time_at(&player, 0)),
        (21, encode_main_task(&player)),
        (22, encode_mabu_egg(&player)),
        (23, encode_charms(&player)),
        (24, encode_skills(&player)),
        (25, encode_skill_shortcuts(&player)),
        (26, encode_pet(&player)),
        (27, "[]".to_owned()),
        (32, "[]".to_owned()),
    ] {
        dump[index] = value;
    }
    let loaded = decode_player_dump_row(&dump, 0).unwrap();
    assert_eq!(
        (loaded.gold, loaded.gems, loaded.ruby),
        (player.gold, player.gems, player.ruby)
    );
    assert_eq!(loaded.inventory, player.inventory);
}

fn assert_wide_stats_preserved(before: &PlayerSnapshot, after: &PlayerSnapshot) {
    assert_eq!(crate::encode_points(after), crate::encode_points(before));
    assert_eq!(crate::encode_pet(after), crate::encode_pet(before));
    assert_eq!(after.derived_stats(), before.derived_stats());
    assert_eq!(
        after.pet.as_ref().unwrap().derived_stats(),
        before.pet.as_ref().unwrap().derived_stats()
    );
}

#[test]
fn wide_stats_mongodb_document_round_trip_preserves_player_and_pet() {
    let player = wide_player();
    let encoded = encode_stored_player(&player, &HashMap::new());
    let loaded = parse_player_line(&encoded).unwrap();
    assert_wide_stats_preserved(&player, &loaded);
}

#[test]
fn wide_stats_legacy_dump_round_trip_preserves_player_and_pet() {
    use crate::legacy_player::*;
    let player = wide_player();
    let mut dump = vec!["0".to_owned(); 67];
    for (index, value) in [
        (0, player.id.0.to_string()),
        (1, player.account_id.0.to_string()),
        (2, player.name.clone()),
        (3, player.head.to_string()),
        (4, (player.gender as i8).to_string()),
        (6, "-1".to_owned()),
        (7, encode_inventory(&player)),
        (8, encode_location(&player)),
        (9, encode_points(&player)),
        (10, encode_magic_tree(&player)),
        (11, encode_items_body(&player)),
        (12, encode_items_bag(&player)),
        (13, encode_items_box(&player)),
        (17, "[]".to_owned()),
        (18, "[]".to_owned()),
        (19, encode_intrinsic(&player)),
        (20, encode_item_time_at(&player, 0)),
        (21, encode_main_task(&player)),
        (22, encode_mabu_egg(&player)),
        (23, encode_charms(&player)),
        (24, encode_skills(&player)),
        (25, encode_skill_shortcuts(&player)),
        (26, encode_pet(&player)),
        (27, "[]".to_owned()),
        (32, "[]".to_owned()),
    ] {
        dump[index] = value;
    }
    let loaded = decode_player_dump_row(&dump, 0).unwrap();
    assert_wide_stats_preserved(&player, &loaded);
}
