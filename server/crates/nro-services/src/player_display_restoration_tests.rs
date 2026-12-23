#[test]
fn intrinsic_packets_restore_java_names_ranges_and_gender_tabs() {
    let catalog = test_catalog();
    let mut player = player();
    player.gender = Gender::Earth;
    player.intrinsic.id = 3;
    player.intrinsic.param1 = 23;
    player.intrinsic.param2 = 19;
    player.intrinsic.technique.core = TechniqueCore::Truth;

    let info = encode_intrinsic_info(&catalog, &player).unwrap();
    let mut reader = info.reader();
    assert_eq!(info.command, 112);
    assert_eq!(reader.read_i8().unwrap(), 0);
    assert_eq!(reader.read_i16().unwrap(), 5222);
    assert_eq!(
        reader.read_utf().unwrap(),
        "Thái Dương Hạ San +23% tốc độ -19% KI [10 đến 35]"
    );
    assert_eq!(reader.remaining(), 0);

    for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
        player.gender = gender;
        let list = encode_intrinsic_list(&catalog, &player).unwrap();
        let mut reader = list.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Nội tại");
        let templates = intrinsic_templates_for_gender(&catalog, gender);
        assert_eq!(usize::from(reader.read_u8().unwrap()), templates.len());
        for template in templates {
            assert_eq!(reader.read_i16().unwrap(), java_i16(template.icon));
            assert_eq!(reader.read_utf().unwrap(), intrinsic_description(template));
        }
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn unopened_intrinsic_uses_the_original_java_placeholder() {
    let catalog = test_catalog();
    let info = encode_intrinsic_info(&catalog, &player()).unwrap();
    let mut reader = info.reader();
    assert_eq!(reader.read_i8().unwrap(), 0);
    assert_eq!(reader.read_i16().unwrap(), 5223);
    assert_eq!(
        reader.read_utf().unwrap(),
        "Chưa kích hoạt nội tại\nBấm vào để xem chi tiết"
    );
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn existing_costume_options_are_sorted_only_for_display_in_every_container() {
    let catalog = test_catalog();
    let costume_id = catalog
        .items
        .values()
        .find(|item| item.item_type == 5)
        .unwrap()
        .id;
    let mut player = player();
    let item = ItemStack {
        slot: 0,
        template_id: costume_id,
        quantity: 1,
        options: [30, 97, 103, 14, 77, 50]
            .into_iter()
            .map(|option_id| ItemOption {
                option_id,
                param: 10,
            })
            .collect(),
        created_at_ms: 0,
    };
    let original = item.options.clone();
    player.inventory_capacity = 1;
    player.box_capacity = 1;
    player.equipment_capacity = 1;
    player.inventory = vec![item.clone()];
    player.box_items = vec![item.clone()];
    player.equipment = vec![item];
    for message in [
        encode_item_bag_update(&catalog, &player).unwrap(),
        encode_item_box_update(&catalog, &player).unwrap(),
        encode_item_body_update(&catalog, &player).unwrap(),
    ] {
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        if message.command == -37 {
            let _head = reader.read_i16().unwrap();
        }
        let _capacity = reader.read_u8().unwrap();
        assert_eq!(reader.read_i16().unwrap(), costume_id.0);
        assert_eq!(reader.read_i32().unwrap(), 1);
        let _info = reader.read_utf().unwrap();
        let _content = reader.read_utf().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 6);
        for expected in [77, 103, 50, 14, 97, 30] {
            assert_eq!(reader.read_u8().unwrap(), expected);
            assert_eq!(reader.read_i16().unwrap(), 10);
        }
    }
    assert_eq!(player.inventory[0].options, original);
    assert_eq!(player.box_items[0].options, original);
    assert_eq!(player.equipment[0].options, original);
}
