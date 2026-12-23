fn rebirth_test_player(gender: Gender) -> PlayerSnapshot {
    let mut player = new_player_snapshot(
        &NewPlayer {
            account_id: AccountId(91_120),
            name: "RebirthTest".to_owned(),
            gender,
            head: 0,
        },
        PlayerId(91_120),
    );
    player.power = nro_domain::REBIRTH_REQUIRED_POWER;
    player.potential = 9_876_543_210_123;
    player.base_hp = 50_000;
    player.base_mp = 60_000;
    player.base_damage = 70_000;
    player.base_defense = 800;
    player.base_critical = 20;
    player.refresh_derived_vitals_at(0);
    player
}

#[test]
fn rebirth_resets_gender_defaults_and_power_but_not_potential() {
    for (gender, hp, mp, damage) in [
        (Gender::Earth, 200, 100, 10),
        (Gender::Namek, 100, 200, 10),
        (Gender::Saiyan, 100, 100, 15),
    ] {
        let mut player = rebirth_test_player(gender);
        let potential = player.potential;
        player.rebirth(0).unwrap();
        assert_eq!(player.rebirth_count, 1);
        assert_eq!(player.rebirth_bonus_percent(), 5);
        assert_eq!(player.power, 0);
        assert_eq!(player.potential, potential);
        assert_eq!(
            (player.base_hp, player.base_mp, player.base_damage),
            (hp, mp, damage)
        );
        assert_eq!((player.base_defense, player.base_critical), (0, 0));
        assert_eq!((player.hp, player.mp), (player.max_hp, player.max_mp));
        player.validate().unwrap();
    }
}

#[test]
fn rebirth_requires_at_least_120_billion_and_rejections_do_not_mutate() {
    for power in [0, 2_000, nro_domain::REBIRTH_REQUIRED_POWER - 1] {
        let mut player = rebirth_test_player(Gender::Earth);
        player.power = power;
        let before = player.clone();
        assert_eq!(
            player.rebirth(0),
            Err(nro_domain::RebirthError::InsufficientPower)
        );
        assert_eq!(player, before);
    }
    for power in [
        nro_domain::REBIRTH_REQUIRED_POWER,
        nro_domain::REBIRTH_REQUIRED_POWER + 1,
    ] {
        let mut player = rebirth_test_player(Gender::Earth);
        player.power = power;
        player.rebirth(0).unwrap();
        assert_eq!(player.power, 0);
    }
}

#[test]
fn rebirth_needs_new_power_each_time_and_stops_at_ten() {
    let mut player = rebirth_test_player(Gender::Earth);
    let potential = player.potential;
    for count in 1..=nro_domain::MAX_REBIRTHS {
        player.power = nro_domain::REBIRTH_REQUIRED_POWER;
        player.rebirth(0).unwrap();
        assert_eq!(player.rebirth_count, count);
        assert_eq!(player.rebirth_bonus_percent(), count * 5);
        assert_eq!(player.potential, potential);
        if count < nro_domain::MAX_REBIRTHS {
            let before = player.clone();
            assert_eq!(
                player.rebirth(0),
                Err(nro_domain::RebirthError::InsufficientPower)
            );
            assert_eq!(player, before);
        }
    }
    player.power = nro_domain::REBIRTH_REQUIRED_POWER;
    let before = player.clone();
    assert_eq!(
        player.rebirth(0),
        Err(nro_domain::RebirthError::MaximumReached)
    );
    assert_eq!(player, before);
}

#[test]
fn rebirth_cannot_be_used_as_a_dead_player_revive() {
    let mut player = rebirth_test_player(Gender::Earth);
    player.hp = 0;
    let before = player.clone();
    assert_eq!(player.rebirth(0), Err(nro_domain::RebirthError::PlayerDead));
    assert_eq!(player, before);
}

#[test]
fn rebirth_bonus_is_additive_capped_and_not_reapplied_to_cached_stats() {
    let mut player = rebirth_test_player(Gender::Earth);
    let base = player.derived_stats_at(0);
    for count in [0, 1, 2, 5, 10] {
        player.rebirth_count = count;
        let percent = i64::from(count) * 5;
        for _refresh in 0..3 {
            player.refresh_derived_vitals_at(0);
            let stats = player.derived_stats_at(0);
            assert_eq!(stats.max_hp, base.max_hp + base.max_hp * percent / 100);
            assert_eq!(stats.max_mp, base.max_mp + base.max_mp * percent / 100);
            assert_eq!(stats.attack, base.attack + base.attack * percent / 100);
            assert_eq!(stats.defense, base.defense);
            assert_eq!(stats.critical, base.critical);
        }
    }
    player.rebirth_count = 11;
    assert_eq!(player.rebirth_bonus_percent(), 50);
    assert!(player.validate().is_err());
}

#[test]
fn rebirth_preserves_equipment_skills_quests_money_and_unlocked_limit() {
    let mut player = rebirth_test_player(Gender::Earth);
    player.limit_power = 10;
    player.main_task.id = 30;
    player.activity_points = 1_234;
    player.pet = Some(PetSnapshot {
        type_pet: 2,
        gender: 1,
        name: "PetRebirth".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 1,
        limit_power: 3,
        power: 3_000_000,
        potential: 4_000_000,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 500,
        base_mp: 400,
        base_damage: 300,
        base_defense: 20,
        base_critical: 5,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 500,
        mp: 400,
        equipment: Vec::new(),
        equipment_capacity: 6,
        equipment_slot_created_at_ms: vec![0; 6],
        skills: Vec::new(),
    });
    player.radar_cards.push(nro_domain::RadarCard {
        template_id: nro_domain::ItemTemplateId(1_008),
        level: 1,
        amount: 1,
        max_amount: 2,
        active: false,
        options: Vec::new(),
    });
    let before = player.clone();
    player.rebirth(0).unwrap();
    assert_eq!(player.limit_power, before.limit_power);
    assert_eq!(player.activity_points, before.activity_points);
    assert_eq!(player.main_task, before.main_task);
    assert_eq!(player.equipment, before.equipment);
    assert_eq!(player.inventory, before.inventory);
    assert_eq!(player.box_items, before.box_items);
    assert_eq!(player.skills, before.skills);
    assert_eq!(player.skill_shortcuts, before.skill_shortcuts);
    assert_eq!(player.radar_cards, before.radar_cards);
    assert_eq!(crate::encode_pet(&player), crate::encode_pet(&before));
    assert_eq!(
        (player.gold, player.gems, player.ruby),
        (before.gold, before.gems, before.ruby)
    );
}

#[test]
fn rebirth_count_and_bonus_round_trip_in_canonical_json() {
    for count in 0..=nro_domain::MAX_REBIRTHS {
        let mut player = rebirth_test_player(Gender::Earth);
        player.rebirth_count = count;
        let encoded = crate::encode_player_document(&player);
        let mut loaded = parse_player_line(&encoded).unwrap();
        assert_eq!(loaded.rebirth_count, count);
        assert_eq!(loaded.potential, player.potential);
        loaded.refresh_derived_vitals_at(0);
        assert_eq!(loaded.derived_stats_at(0), player.derived_stats_at(0));
    }
}

#[test]
fn rebirth_old_documents_default_to_zero_and_nested_fields_cannot_shadow_count() {
    let player = rebirth_test_player(Gender::Earth);
    let old = crate::encode_player_document(&player).replace(r#","rebirth_count":0"#, "");
    assert!(!old.contains("rebirth_count"));
    assert_eq!(parse_player_line(&old).unwrap().rebirth_count, 0);
    let nested = format!(r#"{{"other":{{"rebirth_count":10}},{}"#, &old[1..]);
    assert_eq!(parse_player_line(&nested).unwrap().rebirth_count, 0);
}

#[test]
fn rebirth_invalid_stored_counts_are_rejected() {
    let player = rebirth_test_player(Gender::Earth);
    let encoded = crate::encode_player_document(&player);
    for invalid in ["-1", "11", "256", "1.5", "true", "null", r#""bad""#] {
        let malformed = encoded.replace(
            r#""rebirth_count":0"#,
            &format!(r#""rebirth_count":{invalid}"#),
        );
        assert!(
            parse_player_line(&malformed).is_none(),
            "accepted count {invalid}"
        );
    }
    let duplicate = format!(r#"{},"rebirth_count":1}}"#, encoded.trim_end_matches('}'));
    assert!(parse_player_line(&duplicate).is_none());
}

#[test]
fn rebirth_bonus_supports_64_bit_combat_stats_without_wrapping() {
    let mut player = rebirth_test_player(Gender::Earth);
    player.equipment.clear();
    player.rebirth_count = 10;
    player.base_hp = 4_000_000_000;
    player.base_mp = 5_000_000_000;
    player.base_damage = 6_000_000_000;
    player.refresh_derived_vitals_at(0);
    let stats = player.derived_stats_at(0);
    assert_eq!(stats.max_hp, 6_000_000_000);
    assert_eq!(stats.max_mp, 7_500_000_000);
    assert_eq!(stats.attack, 9_000_000_000);
    player.base_hp = i64::MAX;
    player.base_mp = i64::MAX;
    player.base_damage = i64::MAX;
    player.refresh_derived_vitals_at(0);
    let stats = player.derived_stats_at(0);
    assert_eq!(
        (stats.max_hp, stats.max_mp, stats.attack),
        (
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE
        )
    );
}

#[test]
fn rebirth_full_sql_dump_import_preserves_count_and_rejects_invalid_counts() {
    let mut player = rebirth_test_player(Gender::Earth);
    player.rebirth(0).unwrap();
    let mut dump = vec!["0".to_owned(); 67];
    for (index, value) in [
        (0, player.id.0.to_string()),
        (1, player.account_id.0.to_string()),
        (2, player.name.clone()),
        (3, player.head.to_string()),
        (4, (player.gender as i8).to_string()),
        (6, "-1".to_owned()),
        (7, crate::encode_inventory(&player)),
        (8, crate::encode_location(&player)),
        (9, crate::encode_points(&player)),
        (10, crate::encode_magic_tree(&player)),
        (11, crate::encode_items_body(&player)),
        (12, crate::encode_items_bag(&player)),
        (13, crate::encode_items_box(&player)),
        (17, "[]".to_owned()),
        (18, "[]".to_owned()),
        (19, crate::encode_intrinsic(&player)),
        (20, crate::encode_item_time_at(&player, 0)),
        (21, crate::encode_main_task(&player)),
        (22, crate::encode_mabu_egg(&player)),
        (23, crate::encode_charms(&player)),
        (24, crate::encode_skills(&player)),
        (25, crate::encode_skill_shortcuts(&player)),
        (26, crate::encode_pet(&player)),
        (27, "[]".to_owned()),
        (32, "[]".to_owned()),
    ] {
        dump[index] = value;
    }
    let loaded = crate::decode_player_dump_row(&dump, 0).unwrap();
    assert_eq!(loaded.rebirth_count, 1);
    assert_eq!(loaded.power, 0);
    assert_eq!(loaded.potential, player.potential);
    for invalid in [-1, 11, 256] {
        dump[9] = crate::encode_points(&player).replace(",1]", &format!(",{invalid}]"));
        assert!(crate::decode_player_dump_row(&dump, 0).is_err());
    }
}

#[test]
fn rebirth_save_reload_and_journal_compaction_preserve_resets_and_permanent_buff() {
    for use_change_journal in [false, true] {
        let root = test_data_dir(if use_change_journal {
            "rebirth-journal"
        } else {
            "rebirth-save"
        });
        fs::create_dir_all(&root).unwrap();
        let mut player = rebirth_test_player(Gender::Earth);
        write_accounts_for_players(&root, &[player.clone()]);
        fs::write(
            root.join(PLAYERS_FILE),
            crate::encode_player_document(&player),
        )
        .unwrap();
        let config = MongoDbConfig {
            use_change_journal,
            ..MongoDbConfig::default()
        };
        let repository = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        player.rebirth(0).unwrap();
        player.version = repository.save(&player, 0).unwrap();
        let reloaded = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let mut stored = reloaded
            .load_by_account(player.account_id)
            .unwrap()
            .unwrap();
        assert_eq!(stored.rebirth_count, 1);
        assert_eq!(stored.power, 0);
        assert_eq!(stored.potential, player.potential);
        stored.refresh_derived_vitals_at(0);
        assert_eq!(stored.derived_stats_at(0), player.derived_stats_at(0));
        reloaded.compact_players().unwrap();
        let compacted = MongoDbRepository::from_data_dir(&root, config).unwrap();
        assert_eq!(
            compacted
                .load_by_account(player.account_id)
                .unwrap()
                .unwrap()
                .rebirth_count,
            1
        );
        drop(compacted);
        drop(reloaded);
        drop(repository);
        fs::remove_dir_all(root).unwrap();
    }
}

fn rebirth_sql_row(player: &PlayerSnapshot) -> Vec<String> {
    let hex = |value: &str| {
        value
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>()
    };
    vec![
        player.id.0.to_string(),
        player.account_id.0.to_string(),
        hex(&player.name),
        (player.gender as i8).to_string(),
        player.head.to_string(),
        hex(&crate::encode_inventory(player)),
        hex(&crate::encode_location(player)),
        hex(&crate::encode_points(player)),
        hex(&crate::encode_items_body(player)),
        hex(&crate::encode_items_bag(player)),
        hex(&crate::encode_items_box(player)),
        hex(&crate::encode_main_task(player)),
        hex(&crate::encode_skills(player)),
        hex(&crate::encode_mabu_egg(player)),
        "0".to_owned(),
        player.version.to_string(),
        hex(&crate::encode_magic_tree(player)),
        hex(&crate::encode_charms(player)),
    ]
}

#[test]
fn rebirth_legacy_sql_points_preserve_count_and_keep_old_layout_until_first_rebirth() {
    let mut player = rebirth_test_player(Gender::Earth);
    assert_eq!(crate::encode_points(&player).split(',').count(), 13);
    assert_eq!(
        crate::decode_player_row(&rebirth_sql_row(&player))
            .unwrap()
            .rebirth_count,
        0
    );
    for count in 1..=nro_domain::MAX_REBIRTHS {
        player.power = nro_domain::REBIRTH_REQUIRED_POWER;
        player.rebirth(0).unwrap();
        assert_eq!(crate::encode_points(&player).split(',').count(), 14);
        let loaded = crate::decode_player_row(&rebirth_sql_row(&player)).unwrap();
        assert_eq!(loaded.rebirth_count, count);
        assert_eq!(loaded.power, 0);
        assert_eq!(loaded.potential, player.potential);
        assert_eq!(loaded.base_hp, player.base_hp);
    }
}
