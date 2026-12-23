fn detailed_rows(message: &Message, subject: u8) -> std::collections::BTreeMap<String, String> {
    assert_eq!(message.command, 111);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 1);
    assert_eq!(reader.read_u8().unwrap(), subject);
    assert!(reader.read_bool().unwrap());
    let count = reader.read_u8().unwrap();
    let mut rows = std::collections::BTreeMap::new();
    for _ in 0..count {
        rows.insert(reader.read_utf().unwrap(), reader.read_utf().unwrap());
    }
    assert_eq!(reader.remaining(), 0);
    rows
}

#[test]
fn detailed_stats_requests_require_one_valid_subject() {
    use crate::{ClientRequest, decode_request};
    for (subject, pet) in [(0, false), (1, true)] {
        assert_eq!(
            decode_request(Message::new(111, vec![subject])).unwrap(),
            ClientRequest::DetailedStats { pet }
        );
    }
    for payload in [vec![], vec![2], vec![255], vec![0, 0], vec![1, 1]] {
        assert!(decode_request(Message::new(111, payload)).is_err());
    }
}

#[test]
fn detailed_stats_missing_pet_never_returns_owner_stats() {
    let message = crate::encode_detailed_stats(&player(), true, 1_000).unwrap();
    assert_eq!(&*message.payload, &[1, 1, 0, 0]);
}

#[test]
fn detailed_stats_owner_and_pet_remain_separate_and_preserve_large_values() {
    let mut owner = player();
    owner.base_hp = 2_000_000_000_000;
    owner.base_mp = 1_000_000_000_000;
    owner.base_damage = 5_000_000_000;
    owner.pet = Some(packet_pet());
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    let pet = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    assert_eq!(own["HP"], "2.000.000.000.000");
    assert_eq!(own["KI"], "1.000.000.000.000");
    assert_eq!(own["Sức đánh"], "5.000.000.000");
    assert_eq!(pet["HP"], "130");
    assert_eq!(pet["KI"], "125");
    assert_ne!(own["Sức đánh"], pet["Sức đánh"]);
}

#[test]
fn detailed_stats_bonuses_follow_combat_rules_not_owner_equipment_for_pet() {
    let mut owner = player();
    owner.equipment.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1),
        quantity: 1,
        created_at_ms: 0,
        options: vec![
            ItemOption {
                option_id: 5,
                param: 17,
            },
            ItemOption {
                option_id: 95,
                param: 2,
            },
            ItemOption {
                option_id: 94,
                param: 20,
            },
        ],
    });
    owner.pet = Some(packet_pet());
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    let pet = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    assert_eq!(own["ST chí mạng"], "17%");
    assert_eq!(own["Hút máu"], "2%");
    assert_eq!(own["Giảm ST"], "20%");
    assert_eq!(pet["ST chí mạng"], "0%");
    assert_eq!(pet["Hút máu"], "0%");
    assert_eq!(pet["Giảm ST"], "0%");
    owner.equipment.clear();
    let changed = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(changed["ST chí mạng"], "0%");
}

#[test]
fn detailed_stats_progression_uses_same_multiplicative_equipment_calculation() {
    let mut owner = player();
    for (slot, param) in [(0, 10), (1, 20)] {
        owner.equipment.push(ItemStack {
            slot,
            template_id: ItemTemplateId(1),
            quantity: 1,
            created_at_ms: 0,
            options: vec![ItemOption {
                option_id: 101,
                param,
            }],
        });
    }
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(own["TNSM trang bị"], "32%");
}

#[test]
fn detailed_stats_gold_matches_live_reward_formula() {
    let mut owner = player();
    owner.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 27,
        created_at_ms: 0,
        options: vec![],
    });
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(own["Vàng từ quái"], "27%");
    owner.inventory.push(ItemStack {
        slot: 1,
        template_id: ItemTemplateId(1635),
        quantity: 1,
        created_at_ms: 0,
        options: vec![],
    });
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(own["Vàng từ quái"], "77%");
}

fn detailed_stats_activation_gear(option_id: i16, pieces: u16) -> Vec<ItemStack> {
    (0..pieces)
        .map(|slot| ItemStack {
            slot,
            template_id: ItemTemplateId(slot as i16),
            quantity: 1,
            created_at_ms: 0,
            options: vec![ItemOption {
                option_id,
                param: 0,
            }],
        })
        .collect()
}

#[test]
fn detailed_stats_luck_matches_actual_owner_drop_bonus_for_both_subjects() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(236, 1);
    owner.equipment[0].options[0].param = 484;
    owner.clan_id = Some(nro_domain::ClanId(1));
    owner.set_clan_bonuses(nro_domain::ClanBonuses {
        luck_percent: 300,
        ..nro_domain::ClanBonuses::default()
    });
    let mut pet = packet_pet();
    pet.equipment = detailed_stats_activation_gear(233, 5);
    pet.equipment[0].options.push(ItemOption {
        option_id: 236,
        param: 9_000,
    });
    pet.setup_clothes();
    owner.pet = Some(pet);
    owner.setup_clothes();
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    let pet = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    assert_eq!(owner.effective_luck_percent(), 10_284);
    assert_eq!(owner.effective_item_drop_rate(100), 10_384);
    assert_eq!(own["May mắn"], "10284%");
    assert_eq!(pet["May mắn về sư phụ"], "10284%");
    assert_eq!(pet["May mắn"], "9500%");
    assert!(!own.contains_key("Sét Gohan"));
    assert_eq!(pet["Sét Gohan"], "5/5 món");
}

#[test]
fn detailed_stats_pet_luck_equipment_changes_update_drop_rates_and_ignore_negatives() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(236, 1);
    owner.equipment[0].options[0].param = 20;
    let mut pet = packet_pet();
    pet.equipment = detailed_stats_activation_gear(236, 3);
    for (item, param) in pet.equipment.iter_mut().zip([100, 50, -1_000]) {
        item.options[0].param = param;
    }
    assert_eq!(pet.effective_luck_percent(), 150);
    owner.pet = Some(pet);
    assert_eq!(owner.effective_luck_percent(), 170);
    assert_eq!(owner.effective_item_drop_rate(20), 54);
    owner.pet.as_mut().unwrap().equipment.clear();
    assert_eq!(owner.effective_luck_percent(), 20);
    assert_eq!(owner.effective_item_drop_rate(20), 24);
    let rows = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    assert_eq!(rows["May mắn"], "0%");
    assert_eq!(rows["May mắn về sư phụ"], "20%");
}

#[test]
fn detailed_stats_pet_luck_preserves_set_stacking_and_saturates_safely() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(233, 5);
    owner.setup_clothes();
    let mut pet = packet_pet();
    pet.equipment = detailed_stats_activation_gear(233, 5);
    pet.equipment[0].options.push(ItemOption {
        option_id: 236,
        param: 30,
    });
    pet.setup_clothes();
    owner.pet = Some(pet);
    assert_eq!(owner.effective_luck_percent(), 530);
    assert_eq!(owner.pet.as_ref().unwrap().effective_luck_percent(), 530);
    assert_eq!(owner.effective_item_drop_rate(100), 630);
    owner.pet.as_mut().unwrap().equipment[0].options.extend([
        ItemOption {
            option_id: 236,
            param: i32::MAX,
        },
        ItemOption {
            option_id: 236,
            param: i32::MAX,
        },
        ItemOption {
            option_id: 236,
            param: i32::MAX,
        },
    ]);
    assert_eq!(owner.effective_luck_percent(), u16::MAX);
    assert_eq!(
        owner.pet.as_ref().unwrap().effective_luck_percent(),
        u16::MAX
    );
    assert_eq!(owner.effective_item_drop_rate(u16::MAX), u16::MAX);
}

#[test]
fn detailed_stats_activation_set_names_and_effects_follow_the_selected_subject() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(129, 5);
    owner.setup_clothes();
    let mut pet = packet_pet();
    pet.equipment = detailed_stats_activation_gear(233, 5);
    pet.setup_clothes();
    owner.pet = Some(pet);
    let own = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    let pet = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    assert_eq!(own["Sét Songoku"], "5/5 món");
    assert_eq!(own["ST Kamejoko bộ"], "+100%");
    assert!(!own.contains_key("Sét Gohan"));
    assert_eq!(pet["Sét Gohan"], "5/5 món");
    assert_eq!(pet["May mắn bộ"], "+500%");
    assert_eq!(pet["Vàng bộ"], "+250%");
    assert!(!pet.contains_key("Sét Songoku"));
    assert!(!pet.contains_key("ST Kamejoko bộ"));
}

#[test]
fn detailed_stats_partial_and_non_skill_sets_report_the_real_applied_bonus() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(129, 4);
    owner.setup_clothes();
    let partial = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(partial["Sét Songoku"], "4/5 món");
    assert!(!partial.contains_key("ST Kamejoko bộ"));
    owner.equipment = detailed_stats_activation_gear(135, 5);
    owner.setup_clothes();
    let nappa = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(nappa["Sét Nappa"], "5/5 món");
    assert_eq!(nappa["HP bộ"], "+80%");
    owner.equipment = detailed_stats_activation_gear(273, 2);
    owner.setup_clothes();
    let beerus = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(beerus["Sét Beerus"], "2/5 món");
    assert_eq!(beerus["Sức đánh bộ"], "+20%");
    owner.equipment.clear();
    owner.setup_clothes();
    let none = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(none["Sét kích hoạt"], "Không có");
    assert_eq!(none["May mắn"], "0%");
}

#[test]
fn detailed_stats_critical_meal_matches_combat_and_expires_without_affecting_pet() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(267, 5);
    owner.equipment[0].options.push(ItemOption {
        option_id: 5,
        param: 17,
    });
    owner.setup_clothes();
    owner.pet = Some(packet_pet());
    owner
        .item_time
        .activate_legacy_meal(nro_domain::LegacyItemTimeEffect::Meal2, 1_000, 8_061, 1_000)
        .unwrap();
    let active = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    let pet = detailed_rows(
        &crate::encode_detailed_stats(&owner, true, 1_000).unwrap(),
        1,
    );
    let expired = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 2_001).unwrap(),
        0,
    );
    assert_eq!(active["ST chí mạng"], "145,7%");
    assert_eq!(pet["ST chí mạng"], "0%");
    assert_eq!(expired["ST chí mạng"], "134%");
    owner
        .item_time
        .activate_legacy_meal(nro_domain::LegacyItemTimeEffect::Meal2, 1_000, 8_060, 3_000)
        .unwrap();
    let other_meal = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 3_000).unwrap(),
        0,
    );
    assert_eq!(other_meal["ST chí mạng"], "134%");
}

#[test]
fn detailed_stats_slug_set_labels_the_chain_skill_not_normal_punches() {
    let mut owner = player();
    owner.equipment = detailed_stats_activation_gear(251, 5);
    owner.setup_clothes();
    let rows = detailed_rows(
        &crate::encode_detailed_stats(&owner, false, 1_000).unwrap(),
        0,
    );
    assert_eq!(rows["ST Liên hoàn bộ"], "+50%");
    assert!(!rows.contains_key("ST Đấm bộ"));
    assert_eq!(
        owner
            .activation_set_bonuses()
            .skill_damage_percent(SkillTemplateId(2)),
        0
    );
}

#[test]
fn detailed_stats_export_client_fixtures() {
    let Some(path) = std::env::var_os("NRO_STAT_DETAILS_FIXTURE_PATH") else {
        return;
    };
    let mut owner = player();
    owner.base_hp = 427_981;
    owner.base_mp = 785_471;
    owner.base_damage = 58_350;
    owner.base_defense = 715;
    owner.base_critical = 28;
    owner.equipment.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(1),
        quantity: 1,
        created_at_ms: 0,
        options: vec![
            ItemOption {
                option_id: 5,
                param: 17,
            },
            ItemOption {
                option_id: 94,
                param: 20,
            },
            ItemOption {
                option_id: 108,
                param: 5,
            },
            ItemOption {
                option_id: 95,
                param: 2,
            },
        ],
    });
    let mut pet = packet_pet();
    pet.equipment.clear();
    pet.base_hp = 493_353;
    pet.base_mp = 504_938;
    pet.base_damage = 15_504;
    pet.base_defense = 1_075;
    pet.base_critical = 9;
    owner.equipment[0].options.extend([
        ItemOption {
            option_id: 236,
            param: 484,
        },
        ItemOption {
            option_id: 129,
            param: 0,
        },
    ]);
    owner
        .equipment
        .extend(detailed_stats_activation_gear(129, 5).into_iter().skip(1));
    owner.setup_clothes();
    pet.equipment = detailed_stats_activation_gear(233, 5);
    pet.setup_clothes();
    owner.pet = Some(pet);
    let payload = |message: Message| message.payload.to_vec();
    let own = payload(crate::encode_detailed_stats(&owner, false, 1_000).unwrap());
    let pet = payload(crate::encode_detailed_stats(&owner, true, 1_000).unwrap());
    owner.pet = None;
    let missing = payload(crate::encode_detailed_stats(&owner, true, 1_000).unwrap());
    owner.base_hp = 2_000_000_000_000;
    let large = payload(crate::encode_detailed_stats(&owner, false, 1_000).unwrap());
    std::fs::write(
        path,
        serde_json::to_vec_pretty(
            &serde_json::json!({"owner":own,"pet":pet,"missingPet":missing,"ownerLarge":large}),
        )
        .unwrap(),
    )
    .unwrap();
}
