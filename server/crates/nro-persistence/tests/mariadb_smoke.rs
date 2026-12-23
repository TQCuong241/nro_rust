use nro_domain::{
    Gender, IntrinsicState, ItemOption, ItemStack, ItemTemplateId, ItemTimeState, LearnedSkill,
    MapId, PetSnapshot, Position, SkillTemplateId, ZoneId,
};
use nro_persistence::{
    AccountRepository, MariaDbCliRepository, MariaDbConfig, NewPlayer, PersistenceError,
    PlayerRepository,
};

fn pet_fixture() -> PetSnapshot {
    PetSnapshot {
        type_pet: 1,
        gender: 2,
        name: r#"Rong "Chill" \ VIP"#.to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 1_234,
        status: 3,
        limit_power: 1,
        power: 5_000,
        potential: 6_000,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 100,
        base_mp: 120,
        base_damage: 20,
        base_defense: 3,
        base_critical: 4,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 150,
        mp: 125,
        equipment: vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(9),
            quantity: 1,
            options: vec![ItemOption {
                option_id: 47,
                param: 2,
            }],
            created_at_ms: 55,
        }],
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![55, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        skills: vec![LearnedSkill {
            template_id: SkillTemplateId(4),
            point: 1,
            last_used_at_ms: 12_345,
            current_level: 2,
        }],
    }
}

#[test]
fn configured_mariadb_login_create_save_and_reload_round_trip() {
    if std::env::var("NRO_RUN_MARIADB_TEST").as_deref() != Ok("1") {
        return;
    }

    let config = MariaDbConfig::from_env()
        .expect("MariaDB environment is valid")
        .expect("NRO_DB_USER is configured");
    let repository = MariaDbCliRepository::new(config);
    repository.ping().expect("MariaDB responds");
    repository
        .apply_compatibility_migrations()
        .expect("compatibility migration applies");

    let account = repository
        .authenticate("phase8rust", "phase8pass")
        .expect("fixture account query succeeds")
        .expect("fixture account exists");
    let mut player = repository
        .load_by_account(account.id)
        .expect("fixture player query succeeds")
        .unwrap_or_else(|| {
            repository
                .create(&NewPlayer {
                    account_id: account.id,
                    name: "rustdb8".to_owned(),
                    gender: Gender::Saiyan,
                    head: 6,
                })
                .expect("fixture player is created");
            repository
                .load_by_account(account.id)
                .expect("created player query succeeds")
                .expect("created player exists")
        });

    player.gold = player.gold.saturating_add(7);
    player.gems = player.gems.saturating_add(3);
    player.map_id = MapId(39);
    player.zone_id = ZoneId(0);
    player.position = Position { x: 120, y: 384 };
    player.magic_tree.level = 7;
    player.magic_tree.current_peas = 12;
    player.magic_tree.is_upgrading = true;
    player.magic_tree.last_harvest_at_ms = 111;
    player.magic_tree.last_upgrade_at_ms = 222;
    player.charms.wisdom_until_ms = 333;
    player.charms.attraction_until_ms = 444;
    player.intrinsic = IntrinsicState {
        id: 24,
        param1: 15,
        param2: 2,
        count_open: 3,
        effect_active: true,
        skill_id: 25,
        cooldown_ms: 5_000,
        last_used_at_ms: 123_456,
        technique: nro_domain::TechniqueState::default(),
    };
    player.event_points.lucky_money = player.event_points.lucky_money.saturating_add(17);
    player.event_points.fireworks = player.event_points.fireworks.saturating_add(13);
    player.skill_shortcuts = [4, 5, 6, -1, -1, -1, -1, -1, -1, -1];
    let mut item_time = [0_i64; 33];
    item_time[19] = 120_000;
    item_time[26] = 180_000;
    player.item_time = ItemTimeState::from_legacy(&item_time, now_ms()).unwrap();
    player.pet = Some(pet_fixture());
    let expected_version = player.version;
    let next_version = repository
        .save(&player, expected_version)
        .expect("fixture player saves");
    assert_eq!(next_version, expected_version + 1);

    let reloaded = repository
        .load_by_account(account.id)
        .expect("saved player query succeeds")
        .expect("saved player exists");
    assert_eq!(reloaded.version, next_version);
    assert_eq!(
        (reloaded.map_id, reloaded.position),
        (MapId(39), player.position)
    );
    assert_eq!((reloaded.gold, reloaded.gems), (player.gold, player.gems));
    assert_eq!(reloaded.magic_tree, player.magic_tree);
    assert_eq!(reloaded.charms, player.charms);
    assert_eq!(reloaded.intrinsic, player.intrinsic);
    assert_eq!(reloaded.event_points, player.event_points);
    assert_eq!(reloaded.clan_id, player.clan_id);
    assert_eq!(reloaded.equipment, player.equipment);
    assert_eq!(reloaded.inventory, player.inventory);
    assert_eq!(reloaded.box_items, player.box_items);
    assert_eq!(reloaded.main_task, player.main_task);
    assert_eq!(reloaded.mabu_egg, player.mabu_egg);
    assert_eq!(reloaded.skills, player.skills);
    assert_eq!(reloaded.skill_shortcuts, player.skill_shortcuts);
    assert!(reloaded.item_time.demon_tail_active(now_ms()));
    assert!(reloaded.item_time.mask_active(now_ms()));
    assert_eq!(reloaded.pet, player.pet);
    assert!(matches!(
        repository.save(&player, expected_version),
        Err(PersistenceError::Conflict { actual, .. }) if actual == next_version
    ));
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}
