use super::*;
use nro_data::GameCatalog;
use nro_domain::{
    AccountId, ClanId, Gender, ItemOption, ItemStack, ItemTemplateId, MapId, MobTemplateId,
    NpcTemplateId, PlayerSnapshot,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use std::sync::OnceLock;

fn catalog() -> &'static GameCatalog {
    static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        GameCatalog::from_nosql_dir(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap()
    })
}

fn player() -> PlayerSnapshot {
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(80_001),
            name: "questfarm".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    repository
        .load_by_account(AccountId(80_001))
        .unwrap()
        .unwrap()
}

fn item(slot: u16, template_id: i16, quantity: i64) -> ItemStack {
    ItemStack {
        slot,
        template_id: ItemTemplateId(template_id),
        quantity,
        options: Vec::new(),
        created_at_ms: 123,
    }
}

#[test]
fn xen_solo_quests_complete_at_catalog_thresholds_without_guildmates() {
    for (task_id, task_index, mob_id, required) in [
        (24, 4, 58, 1_000),
        (25, 3, 60, 900),
        (27, 4, 62, 800),
        (28, 4, 65, 700),
    ] {
        let task = &catalog().tasks[&task_id];
        assert_eq!(task.sub_tasks[usize::from(task_index)].max_count, required);
        for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
            for clan_id in [None, Some(ClanId(80_001))] {
                let mut player = player();
                player.gender = gender;
                player.clan_id = clan_id;
                player.main_task.id = task_id;
                player.main_task.index = task_index;
                player.main_task.count = 0;

                for other_mob in [0, 58, 60, 62, 65] {
                    if other_mob != mob_id {
                        assert_eq!(
                            advance_kill_mob_task(
                                catalog(),
                                &mut player,
                                MobTemplateId(other_mob),
                                1,
                            )
                            .unwrap(),
                            TaskProgressUpdate::NoChange,
                        );
                        assert_eq!(player.main_task.count, 0);
                    }
                }

                for count in 1..=required {
                    let update = advance_kill_mob_task(
                        catalog(),
                        &mut player,
                        MobTemplateId(mob_id),
                        u64::try_from(count).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(player.main_task.id, task_id);
                    if count < required {
                        assert_eq!(update, TaskProgressUpdate::CountUpdated);
                        assert_eq!(player.main_task.index, task_index);
                        assert_eq!(player.main_task.count, count);
                    } else {
                        assert_eq!(update, TaskProgressUpdate::NextSubTask);
                        assert_eq!(player.main_task.index, task_index + 1);
                        assert_eq!(player.main_task.count, 0);
                    }
                }
                assert_eq!(player.clan_id, clan_id);
                assert_eq!(
                    advance_kill_mob_task(catalog(), &mut player, MobTemplateId(mob_id), 2_000)
                        .unwrap(),
                    TaskProgressUpdate::NoChange,
                );
                assert_eq!(player.main_task.index, task_index + 1);
                assert_eq!(player.main_task.count, 0);
            }
        }
    }
}

#[test]
fn xen_solo_quest_packets_remove_guild_help_without_changing_counts_or_rewards() {
    for (task_id, task_index, required) in
        [(24, 4, 1_000), (25, 3, 900), (27, 4, 800), (28, 4, 700)]
    {
        let task = &catalog().tasks[&task_id];
        let original = task.clone();
        for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
            let mut player = player();
            player.gender = gender;
            player.main_task.id = task_id;
            player.main_task.index = task_index;
            player.main_task.count = required - 1;
            let before = player.clone();
            let message = encode_main_task(catalog(), &player).unwrap();
            assert_eq!(message.command, 40);
            let mut reader = message.reader();
            assert_eq!(reader.read_i16().unwrap(), task_id);
            assert_eq!(reader.read_u8().unwrap(), task_index);
            assert_eq!(
                reader.read_utf().unwrap(),
                format!("{}[{task_id}]", task.name)
            );
            let detail = reader.read_utf().unwrap();
            assert_eq!(
                detail,
                task.detail.replace("Cùng 2 đồng bang diệt", "Tiêu diệt")
            );
            assert!(!detail.contains("đồng bang"));
            assert!(detail.contains("Thưởng 1 Tr sức mạnh"));
            assert!(detail.contains("Thưởng 1 Tr tiềm năng"));
            assert_eq!(usize::from(reader.read_u8().unwrap()), task.sub_tasks.len());
            for _ in &task.sub_tasks {
                reader.read_utf().unwrap();
                reader.read_i8().unwrap();
                reader.read_i16().unwrap();
                reader.read_utf().unwrap();
            }
            assert_eq!(reader.read_i16().unwrap(), required - 1);
            for sub_task in &task.sub_tasks {
                assert_eq!(reader.read_i16().unwrap(), sub_task.max_count);
            }
            assert_eq!(reader.remaining(), 0);
            assert_eq!(player, before);
        }
        assert_eq!(catalog().tasks[&task_id], original);
    }

    let mut unrelated = catalog().clone();
    let task = unrelated.tasks.get_mut(&13).unwrap();
    task.detail = "Cùng 2 đồng bang diệt 30 quái".to_owned();
    let mut player = player();
    player.main_task.id = 13;
    player.main_task.index = 0;
    let message = encode_main_task(&unrelated, &player).unwrap();
    let mut reader = message.reader();
    reader.read_i16().unwrap();
    reader.read_u8().unwrap();
    reader.read_utf().unwrap();
    assert_eq!(reader.read_utf().unwrap(), "Cùng 2 đồng bang diệt 30 quái");
}

#[test]
fn chicken_delivery_consumes_ten_across_stacks_and_does_not_consume_twice() {
    let mut player = player();
    player.main_task.id = 2;
    player.main_task.index = 1;
    player.main_task.count = 0;
    player.inventory = vec![item(0, 73, 6), item(1, 13, 2), item(2, 73, 7)];
    assert_eq!(
        advance_talk_npc_task(catalog(), &mut player, NpcTemplateId(0), 500).unwrap(),
        TaskProgressUpdate::NextMainTask
    );
    assert_eq!((player.main_task.id, player.main_task.index), (3, 0));
    assert_eq!(player.inventory, vec![item(1, 13, 2), item(2, 73, 3)]);
    let inventory = player.inventory.clone();
    assert_eq!(
        advance_talk_npc_task(catalog(), &mut player, NpcTemplateId(0), 600).unwrap(),
        TaskProgressUpdate::NoChange
    );
    assert_eq!(player.inventory, inventory);
}

#[test]
fn insufficient_delivery_and_invalid_next_task_leave_bag_and_task_unchanged() {
    let mut catalog = GameCatalog::default();
    for (task_id, index, template, quantity) in [(2, 1, 73, 9), (3, 2, 78, 0)] {
        let mut player = player();
        player.main_task.id = task_id;
        player.main_task.index = index;
        player.main_task.count = 0;
        player.inventory = vec![item(0, template, quantity)];
        let before = player.clone();
        assert!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(0), 500).is_err());
        assert_eq!(player, before);
    }
    let mut player = player();
    player.main_task.id = 2;
    player.main_task.index = 1;
    player.main_task.count = 0;
    player.inventory = vec![item(0, 73, 10)];
    let before = player.clone();
    catalog.tasks.insert(2, nro_data::TaskMainTemplate {
        id: 2, name: String::new(), detail: String::new(), power_potential_reward: 1_000,
        sub_tasks: vec![0, 1].into_iter().map(|_| nro_data::TaskSubTemplate {
            name: String::new(), max_count: 1, notify: String::new(), npc_id: 0, map_id: 21,
        }).collect(),
    });
    assert!(advance_talk_npc_task(&catalog, &mut player, NpcTemplateId(0), 500).is_err());
    assert_eq!(player, before);
}

#[test]
fn baby_delivery_removes_one_baby_for_every_race() {
    for (gender, npc, task) in [
        (Gender::Earth, 0, 4),
        (Gender::Namek, 2, 5),
        (Gender::Saiyan, 1, 6),
    ] {
        let mut player = player();
        player.gender = gender;
        player.main_task.id = 3;
        player.main_task.index = 2;
        player.main_task.count = 0;
        player.inventory = vec![item(0, 78, 1), item(1, 13, 3)];
        player.inventory_slot_created_at_ms[0] = 123;
        assert_eq!(
            advance_talk_npc_task(catalog(), &mut player, NpcTemplateId(npc), 500).unwrap(),
            TaskProgressUpdate::NextMainTask
        );
        assert_eq!(player.main_task.id, task);
        assert_eq!(player.inventory, vec![item(1, 13, 3)]);
        assert_eq!(player.inventory_slot_created_at_ms[0], 0);
    }
}

#[test]
fn first_quest_dialogue_uses_each_planets_names() {
    for (gender, village) in [
        (Gender::Earth, "Làng Aru"),
        (Gender::Namek, "Làng Mori"),
        (Gender::Saiyan, "Làng Kakarot"),
    ] {
        let mut player = player();
        player.gender = gender;
        let mut completed = player.main_task;
        completed.id = 0;
        completed.index = 5;
        let text = talk_npc_task_dialogue(catalog(), &player, completed);
        assert!(text.contains(village));
        assert!(!text.contains('%'));
    }
}

#[test]
fn santa_is_visible_only_in_the_six_supported_locations() {
    let mut player = player();
    for map_id in 0..=255 {
        player.map_id = MapId(map_id);
        assert_eq!(
            java_npc_visible_to_player(&player, NpcTemplateId(39)),
            matches!(map_id, 0 | 5 | 7 | 13 | 14 | 20),
            "map={map_id}"
        );
        assert!(java_npc_visible_to_player(&player, NpcTemplateId(0)));
    }
}

#[test]
fn gold_bars_stack_additively_to_999_percent_without_consumption() {
    let mut player = player();
    player.equipment.clear();
    player.inventory.clear();
    player.intrinsic = Default::default();
    assert_eq!(mob_farm::boosted_mob_gold_quantity(&player, 100, 0), 100);
    player.inventory = vec![item(0, GOLD_BAR_TEMPLATE_ID, 1)];
    assert_eq!(mob_farm::boosted_mob_gold_quantity(&player, 100, 0), 101);
    player.inventory = vec![
        item(0, GOLD_BAR_TEMPLATE_ID, 400),
        item(1, GOLD_BAR_TEMPLATE_ID, 599),
    ];
    let before = player.clone();
    assert_eq!(mob_farm::boosted_mob_gold_quantity(&player, 100, 0), 1_099);
    assert_eq!(player, before);
    player
        .inventory
        .push(item(2, GOLD_BAR_TEMPLATE_ID, i64::from(i32::MAX)));
    assert_eq!(mob_farm::boosted_mob_gold_quantity(&player, 100, 0), 1_099);
    assert_eq!(
        mob_farm::boosted_mob_gold_quantity(&player, i32::MAX, 0),
        i32::MAX
    );
}

#[test]
fn gold_bar_bonus_preserves_equipment_luck_and_clover_and_ignores_storage() {
    let mut player = player();
    player.intrinsic = Default::default();
    let mut costume = item(5, 10, 1);
    costume.options = vec![
        ItemOption {
            option_id: 100,
            param: 25,
        },
        ItemOption {
            option_id: 236,
            param: 40,
        },
    ];
    player.equipment = vec![costume];
    player.inventory = vec![item(0, GOLD_BAR_TEMPLATE_ID, 100), item(1, 1635, 1)];
    player.box_items = vec![item(0, GOLD_BAR_TEMPLATE_ID, 999)];
    assert_eq!(
        mob_farm::boosted_mob_gold_quantity(&player, 1_000, 0),
        2_950
    );
}

#[test]
fn gohan_set_boosts_mob_gold_by_two_hundred_fifty_percent_and_luck_by_five_hundred() {
    let mut player = player();
    player.intrinsic = Default::default();
    player.equipment = (0..5)
        .map(|slot| {
            let mut it = item(slot, 0, 1);
            it.options = vec![
                ItemOption {
                    option_id: 233,
                    param: 0,
                },
                ItemOption {
                    option_id: 234,
                    param: 0,
                },
            ];
            it
        })
        .collect();
    player.setup_clothes();
    let bonuses = player.activation_set_bonuses();
    assert_eq!(bonuses.luck_bonus, 500);
    assert_eq!(bonuses.gold_drop_percent, 250);
    assert_eq!(player.effective_luck_percent(), 500);
    assert_eq!(
        mob_farm::boosted_mob_gold_quantity(&player, 1_000, 0),
        3_500
    );
}

#[test]
fn critical_boss_and_mob_options_reach_their_separate_combat_stats() {
    let mut player = player();
    player.intrinsic = Default::default();
    let mut costume = item(5, 10, 1);
    costume.options = vec![
        ItemOption {
            option_id: 5,
            param: 25,
        },
        ItemOption {
            option_id: 204,
            param: 30,
        },
        ItemOption {
            option_id: 19,
            param: 40,
        },
    ];
    player.equipment = vec![costume];
    let bonuses = player.combat_technique_bonuses_at(0);
    assert_eq!(bonuses.critical_damage_percent, 250);
    assert_eq!(bonuses.boss_damage_percent, 300);
    assert_eq!(bonuses.mob_damage_percent, 400);
}

#[test]
fn costume_options_follow_requested_order_and_keep_unknown_options_stable() {
    let expected = [
        77, 103, 50, 14, 5, 204, 117, 0, 6, 7, 95, 96, 101, 160, 100, 236, 97, 94, 47, 108,
    ];
    let mut options: Vec<_> = expected
        .into_iter()
        .rev()
        .map(|option_id| ItemOption {
            option_id,
            param: 123,
        })
        .collect();
    options.extend([
        ItemOption {
            option_id: 209,
            param: 1,
        },
        ItemOption {
            option_id: 208,
            param: 2,
        },
    ]);
    test_game::sort_costume_options(&mut options);
    assert_eq!(
        options
            .iter()
            .map(|option| option.option_id)
            .collect::<Vec<_>>(),
        expected.into_iter().chain([209, 208]).collect::<Vec<_>>()
    );
    assert!(options[..20].iter().all(|option| option.param == 123));
}

#[test]
fn charm_shop_tabs_replace_legacy_separators_and_broken_imported_text() {
    for (shop_id, expected) in [(6, "Bùa\n1 giờ"), (7, "Bùa\n8 giờ"), (8, "Bùa\n1 tháng")] {
        let mut shop = catalog().shops[&shop_id].clone();
        shop.tabs[0].name = "Bua<>broken\\nlabel".to_owned();
        let message = encode_shop(catalog(), &shop, Gender::Earth, false).unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), expected);
    }
}

#[test]
fn each_farm_map_has_all_equipment_slots_with_correct_race_and_tier() {
    for map_id in catalog().maps.keys() {
        let Some((minimum, maximum)) = map_equipment_drops::map_equipment_levels(*map_id) else {
            continue;
        };
        for (gender, code) in [(Gender::Earth, 0), (Gender::Namek, 1), (Gender::Saiyan, 2)] {
            let pool = map_equipment_drops::map_equipment_pool(catalog(), *map_id, gender);
            assert!(!pool.is_empty(), "map={map_id}, gender={code}");
            for slot in 0..=4 {
                assert!(
                    pool.iter().any(|id| catalog().items[id].item_type == slot),
                    "map={map_id}, slot={slot}"
                );
            }
            for id in pool {
                let template = &catalog().items[&id];
                assert!((minimum..=maximum).contains(&template.level));
                assert!(template.gender == code || template.gender == 3);
                assert!(template.level <= 13);
                assert_eq!(template.level == 13, (105..=110).contains(&map_id.0));
            }
        }
    }
    let pool = map_equipment_drops::map_equipment_pool(catalog(), MapId(77), Gender::Saiyan);
    assert!(
        [241, 253, 265, 277]
            .iter()
            .all(|id| pool.contains(&ItemTemplateId(*id)))
    );
    assert!(
        map_equipment_drops::map_equipment_pool(catalog(), MapId(21), Gender::Earth).is_empty()
    );
}

#[test]
fn random_map_equipment_has_real_base_stats_and_only_complete_matching_activation_sets() {
    for (map, gender, sets) in [
        (1, Gender::Earth, &[127, 128, 129, 233, 245, 250, 273][..]),
        (77, Gender::Saiyan, &[133, 134, 135, 233, 241, 252, 273][..]),
        (105, Gender::Namek, &[130, 131, 132, 233, 237, 251, 273][..]),
    ] {
        let pool = map_equipment_drops::map_equipment_pool(catalog(), MapId(map), gender);
        let mut seen = std::collections::HashSet::new();
        let mut seen_sets = std::collections::BTreeSet::new();
        let mut normal_items = 0;
        for seed in 0..100_000 {
            if let Some(drop) =
                map_equipment_drops::roll_map_equipment_drop(catalog(), MapId(map), gender, seed)
            {
                assert!(pool.contains(&drop.template_id));
                assert_eq!(drop.quantity, 1);
                assert!(drop.options.iter().any(|option| option.option_id == 30));
                assert!(drop.options.iter().any(|option| matches!(
                    option.option_id,
                    0 | 6 | 7 | 14 | 22 | 23 | 47
                ) && option.param > 0));
                let activation = map_equipment_drops::map_equipment_activation_options(gender)
                    .iter()
                    .find(|activation| {
                        drop.options
                            .iter()
                            .any(|option| option.option_id == activation[0])
                    });
                if let Some(activation) = activation {
                    assert!(activation.iter().all(|option_id| {
                        drop.options
                            .iter()
                            .any(|option| option.option_id == *option_id && option.param == 0)
                    }));
                    seen_sets.insert(activation[0]);
                } else {
                    normal_items += 1;
                    assert!(catalog().items[&drop.template_id].level >= 9);
                }
                seen.insert(catalog().items[&drop.template_id].item_type);
            }
        }
        assert_eq!(seen.len(), 5, "map={map}");
        assert_eq!(seen_sets, sets.iter().copied().collect(), "map={map}");
        assert_eq!(normal_items == 0, map == 1, "map={map}");
    }
}

#[test]
fn map_equipment_exposes_seven_choices_per_race_and_seventeen_unique_sets() {
    let mut all_sets = std::collections::BTreeSet::new();
    for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
        let sets = map_equipment_drops::map_equipment_activation_options(gender);
        assert_eq!(sets.len(), 7);
        let mut race_sets = std::collections::BTreeSet::new();
        for activation in sets {
            assert!(race_sets.insert(activation[0]));
            all_sets.insert(activation[0]);
            for option_id in *activation {
                assert!(
                    (0..255).contains(option_id)
                        || nro_domain::BEERUS_SET_OPTION_IDS.contains(option_id)
                );
                assert!(
                    catalog()
                        .item_options
                        .iter()
                        .any(|option| option.id == *option_id)
                );
            }
        }
        assert!(race_sets.contains(&233));
        assert!(race_sets.contains(&273));
    }
    assert_eq!(all_sets.len(), 17);
}

#[test]
fn map_equipment_new_activation_choices_apply_their_existing_runtime_bonuses() {
    for (gender, option_id) in [
        (Gender::Earth, 245),
        (Gender::Namek, 237),
        (Gender::Saiyan, 241),
        (Gender::Saiyan, 252),
        (Gender::Earth, 233),
    ] {
        let activation = map_equipment_drops::map_equipment_activation_options(gender)
            .iter()
            .find(|activation| activation[0] == option_id)
            .unwrap();
        let equipment = (0..5)
            .map(|slot| {
                let mut equipment = item(slot, 0, 1);
                equipment.options = activation
                    .iter()
                    .map(|option_id| ItemOption {
                        option_id: *option_id,
                        param: 0,
                    })
                    .collect();
                equipment
            })
            .collect::<Vec<_>>();
        let bonuses = nro_domain::activation_set_bonuses(&equipment);
        match option_id {
            245 => assert!(bonuses.critical_percent > 0),
            237 => assert!(bonuses.critical_damage_percent > 0),
            241 => assert!(bonuses.max_hp_percent > 0),
            252 => assert_eq!(bonuses.damage_reduction_percent, 80),
            233 => assert!(bonuses.luck_bonus > 0 && bonuses.gold_drop_percent > 0),
            _ => unreachable!(),
        }
    }
}

#[test]
fn map_equipment_drop_is_one_percent_total_and_preserves_global_rate_scaling() {
    assert_eq!(map_equipment_drops::EQUIPMENT_DROP_DENOMINATOR, 100);
    let mut baseline_drops = 0;
    let mut boosted_drops = 0;
    for seed in 0..10_000 {
        let mut expected_rng = item_use::RewardRng::new(seed);
        let expected = expected_rng.chance(1, 100);
        let baseline =
            map_equipment_drops::roll_map_equipment_drop(catalog(), MapId(1), Gender::Earth, seed);
        assert_eq!(baseline.is_some(), expected, "seed={seed}");
        baseline_drops += usize::from(baseline.is_some());
        assert!(
            map_equipment_drops::roll_map_equipment_drop_with_rate(
                catalog(),
                MapId(1),
                Gender::Earth,
                seed,
                0,
            )
            .is_none()
        );
        boosted_drops += usize::from(
            map_equipment_drops::roll_map_equipment_drop_with_rate(
                catalog(),
                MapId(1),
                Gender::Earth,
                seed,
                200,
            )
            .is_some(),
        );
        assert!(
            map_equipment_drops::roll_map_equipment_drop_with_rate(
                catalog(),
                MapId(1),
                Gender::Earth,
                seed,
                10_000,
            )
            .is_some()
        );
        assert!(
            map_equipment_drops::roll_map_equipment_drop_with_rate(
                catalog(),
                MapId(21),
                Gender::Earth,
                seed,
                10_000,
            )
            .is_none()
        );
    }
    assert!(
        (70..=130).contains(&baseline_drops),
        "drops={baseline_drops}"
    );
    assert!(
        (150..=250).contains(&boosted_drops),
        "drops={boosted_drops}"
    );
}
