fn admission_fixture_options(profile: u8) -> Vec<ItemOption> {
    let primary = match profile {
        0..=2 => return Vec::new(),
        3 | 10 => 0,
        4 => -1,
        5 | 6 | 11 | 12 => 1,
        7 | 8 => i32::MAX,
        9 => i32::MIN,
        _ => unreachable!(),
    };
    let mut options = vec![ItemOption { option_id: 21, param: primary }];
    if profile == 10 {
        options.push(ItemOption { option_id: 21, param: i32::MAX });
    }
    if profile == 11 {
        options.push(ItemOption { option_id: 21, param: 0 });
    }
    if profile == 12 {
        options.insert(0, ItemOption { option_id: 73, param: 0 });
    }
    options
}

fn admission_fixture_gear(seeds: &[i16], filled: bool) -> Vec<ItemStack> {
    if !filled {
        return Vec::new();
    }
    seeds.iter().enumerate().map(|(slot, template)| ItemStack {
        slot: u16::try_from(slot).unwrap(),
        template_id: ItemTemplateId(*template),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 100 + u64::try_from(slot).unwrap(),
    }).collect()
}

#[test]
fn equipment_admission_matches_original_174744_steps() {
    let catalog = GameCatalog::from_nosql_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    ).unwrap();
    let reference = include_str!("../testdata/equipment_admission_java.tsv");
    let mut lines = reference.lines();
    assert_eq!(lines.next().unwrap().split('\t').count(), 16);
    let seeds = lines.next().unwrap().strip_prefix("#seeds\t").unwrap()
        .split(',').map(|value| value.parse::<i16>().unwrap()).collect::<Vec<_>>();
    assert_eq!(seeds.len(), 13);
    let base = player();
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for row in lines {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let profile = fields[1].parse::<u8>().unwrap();
        let actor = fields[2].parse::<u8>().unwrap();
        let gender = fields[3].parse::<i8>().unwrap();
        let template_id = fields[4].parse::<i16>().unwrap();
        let power = fields[5].parse::<i64>().unwrap();
        let filled = fields[6] == "1";
        let incoming = ItemStack {
            slot: 1,
            template_id: ItemTemplateId(template_id),
            quantity: 2,
            options: admission_fixture_options(profile),
            created_at_ms: 888,
        };
        let mut before = base.clone();
        before.inventory_capacity = 3;
        before.inventory = vec![
            ItemStack { slot: 0, template_id: ItemTemplateId(14), quantity: 3, options: Vec::new(), created_at_ms: 444 },
            incoming.clone(),
            ItemStack { slot: 2, template_id: ItemTemplateId(13), quantity: 4, options: Vec::new(), created_at_ms: 555 },
        ];
        before.inventory_slot_created_at_ms = vec![444, 888, 555];
        before.equipment_capacity = 13;
        before.equipment = admission_fixture_gear(&seeds, filled);
        before.equipment_slot_created_at_ms = (100..113).collect();
        if actor == 0 {
            before.gender = match gender { 0 => Gender::Earth, 1 => Gender::Namek, 2 => Gender::Saiyan, _ => unreachable!() };
            before.power = power;
            before.pet = None;
        } else {
            assert_eq!(actor, 1);
            let mut disciple = pet(gender, power);
            disciple.equipment_capacity = 13;
            disciple.equipment = admission_fixture_gear(&seeds, filled);
            disciple.equipment_slot_created_at_ms = (100..113).collect();
            before.pet = Some(disciple);
        }
        let mut expected = before.clone();
        if fields[7] == "equipped" {
            let target_slot = fields[8].parse::<u16>().unwrap();
            let (body, times) = if actor == 0 {
                (&mut expected.equipment, &mut expected.equipment_slot_created_at_ms)
            } else {
                let disciple = expected.pet.as_mut().unwrap();
                (&mut disciple.equipment, &mut disciple.equipment_slot_created_at_ms)
            };
            let replaced = body.iter().find(|item| item.slot == target_slot).cloned();
            body.retain(|item| item.slot != target_slot);
            let mut equipped = incoming.clone();
            equipped.slot = target_slot;
            body.push(equipped);
            body.sort_by_key(|item| item.slot);
            times[usize::from(target_slot)] = 888;
            expected.inventory.retain(|item| item.slot != 1);
            match replaced {
                Some(mut old) => {
                    assert_eq!(old.template_id.0.to_string(), fields[9]);
                    assert_eq!(old.quantity.to_string(), fields[10]);
                    assert!(fields[11].is_empty());
                    old.slot = 1;
                    expected.inventory_slot_created_at_ms[1] = old.created_at_ms;
                    expected.inventory.push(old);
                    expected.inventory.sort_by_key(|item| item.slot);
                }
                None => {
                    assert_eq!(fields[9], "-1");
                    assert_eq!(fields[10], "0");
                    assert!(fields[11].is_empty());
                    expected.inventory_slot_created_at_ms[1] = 999;
                }
            }
            assert_eq!(fields[12], "0");
            assert_eq!(fields[13], "-1");
        } else {
            assert_eq!(fields[8], "-1");
            assert_eq!(fields[9], fields[4]);
            assert_eq!(fields[10], "2");
            let option_text = incoming.options.iter().map(|option| format!("{}={}", option.option_id, option.param)).collect::<Vec<_>>().join(",");
            assert_eq!(fields[11], option_text);
            assert_eq!(fields[12], "1");
            assert_eq!(fields[13], if actor == 0 { "1" } else { "41" });
        }
        let mut actual = before.clone();
        let result = if actor == 0 {
            put_body(&catalog, &mut actual, 1, 999)
        } else {
            put_pet_body(&catalog, &mut actual, 1, 999)
        };
        let status = match &result {
            Ok(_) => "equipped",
            Err(ItemTransferError::NotEquipment | ItemTransferError::WrongGender | ItemTransferError::UnknownTemplate(_)) => "equipment",
            Err(ItemTransferError::InsufficientPower | ItemTransferError::PetPowerRequired) => "power",
            Err(_) => "unexpected-native-error",
        };
        let state_matches = actual == expected;
        if status != fields[7] || !state_matches {
            mismatch_count += 1;
            if mismatches.len() < 5 {
                mismatches.push(format!("case={} profile={profile} actor={actor} gender={gender} template={template_id} part={} power={power} filled={filled} status={status} expected={} result={result:?} state={state_matches}", fields[0], catalog.items.get(&ItemTemplateId(template_id)).map_or(-1, |it| it.part), fields[7]));
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 174_744);
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
    println!("EQUIPMENT_ADMISSION_JAVA checked={checked} mismatches={mismatch_count}");
}
