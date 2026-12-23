use super::*;
use nro_domain::{AccountId, LegacyItemTimeEffect, MobTemplateId};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use std::{collections::BTreeSet, sync::OnceLock};

fn catalog() -> &'static GameCatalog {
    static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&path).unwrap()
    })
}

#[test]
fn equipment_stats_roll_within_fifteen_percent_at_single_point_precision() {
    let original = vec![
        ItemOption {
            option_id: 22,
            param: 20,
        },
        ItemOption {
            option_id: 23,
            param: 20,
        },
        ItemOption {
            option_id: 0,
            param: 1_000,
        },
        ItemOption {
            option_id: 14,
            param: 10,
        },
        ItemOption {
            option_id: 47,
            param: 100,
        },
        ItemOption {
            option_id: 27,
            param: 500,
        },
        ItemOption {
            option_id: 28,
            param: 500,
        },
        ItemOption {
            option_id: 21,
            param: 2_000_000_000,
        },
        ItemOption {
            option_id: 127,
            param: 0,
        },
        ItemOption {
            option_id: 139,
            param: 0,
        },
        ItemOption {
            option_id: 30,
            param: 0,
        },
    ];
    let mut hp_values = BTreeSet::new();
    for seed in 0..2_000 {
        let mut options = original.clone();
        randomize_equipment_stats(&mut options, &mut RewardRng::new(seed));
        for (index, base) in [20_000, 20_000, 1_000, 10, 100, 500, 500]
            .into_iter()
            .enumerate()
        {
            assert!(i64::from(options[index].param) * 100 >= i64::from(base) * 85);
            assert!(i64::from(options[index].param) * 100 <= i64::from(base) * 115);
        }
        assert_eq!(options[0].option_id, 6);
        assert_eq!(options[1].option_id, 7);
        assert_eq!(&options[7..], &original[7..]);
        hp_values.insert(options[0].param);
    }
    assert!(hp_values.len() > 1_000);
    assert!(hp_values.iter().any(|value| value % 100 != 0));
    assert!(hp_values.iter().any(|value| *value < 20_000));
    assert!(hp_values.iter().any(|value| *value > 20_000));
}

#[test]
fn equipment_stat_rolls_preserve_tiny_zero_and_maximum_values() {
    for base in [0, 1, 2, 3, i32::MAX] {
        for seed in 0..100 {
            let mut options = vec![ItemOption {
                option_id: 6,
                param: base,
            }];
            randomize_equipment_stats(&mut options, &mut RewardRng::new(seed));
            assert!(i64::from(options[0].param) * 100 >= i64::from(base) * 85);
            assert!(i64::from(options[0].param) * 100 <= i64::from(base) * 115);
        }
    }
}

#[test]
fn large_scaled_hp_rolls_keep_their_original_units_without_saturation() {
    for option_id in [22, 23] {
        for seed in 0..100 {
            let mut options = vec![ItemOption {
                option_id,
                param: 3_000_000,
            }];
            randomize_equipment_stats(&mut options, &mut RewardRng::new(seed));
            assert_eq!(options[0].option_id, option_id);
            assert!((2_550_000..=3_450_000).contains(&options[0].param));
        }
    }
}

fn assert_equipment_options(drop: &MobDropSpec, gender: Gender) -> bool {
    assert_eq!(drop.quantity, 1);
    assert!(
        drop.options
            .iter()
            .any(|option| option.option_id == 30 && option.param == 0)
    );
    assert!(drop.options.iter().any(|option| {
        matches!(option.option_id, 0 | 6 | 7 | 14 | 22 | 23 | 47) && option.param > 0
    }));
    let matching: Vec<_> = map_equipment_activation_options(gender)
        .iter()
        .filter(|set| drop.options.iter().any(|option| option.option_id == set[0]))
        .collect();
    assert!(matching.len() <= 1);
    let activation = matching.first();
    if let Some(set) = activation {
        assert!(set.iter().all(|id| {
            drop.options
                .iter()
                .any(|option| option.option_id == *id && option.param == 0)
        }));
    }
    for option in &drop.options {
        assert!(
            matches!(
                option.option_id,
                0 | 6 | 7 | 14 | 21 | 22 | 23 | 27 | 28 | 30 | 47
            ) || activation.is_some_and(|set| set.contains(&option.option_id)),
            "unexpected option {} for {gender:?}",
            option.option_id
        );
    }
    activation.is_some()
}

fn assert_activation_ratio(activated: usize, total: usize, expected: u64, context: &str) {
    assert!(total > 0);
    let observed = activated as f64 / total as f64;
    let expected_ratio = expected as f64 / ACTIVATION_CHANCE_SCALE as f64;
    assert!(
        (observed - expected_ratio).abs() <= 0.03,
        "{context}: activated={activated}, total={total}, observed={observed}, expected={expected_ratio}"
    );
}

#[test]
fn activation_tier_schedule_decreases_evenly_from_red_fur_to_divine() {
    for (level, expected) in [
        (-1, 10_000),
        (1, 10_000),
        (8, 10_000),
        (9, 7_000),
        (10, 5_625),
        (11, 4_250),
        (12, 2_875),
        (13, 1_500),
        (14, 1_500),
        (i8::MAX, 1_500),
    ] {
        assert_eq!(
            map_equipment_activation_basis_points(level),
            expected,
            "level={level}"
        );
    }
    let schedule: Vec<_> = (9..=13)
        .map(map_equipment_activation_basis_points)
        .collect();
    assert!(schedule.windows(2).all(|pair| pair[0] - pair[1] == 1_375));
}

#[test]
fn activation_ratios_match_every_tier_race_and_equipment_slot_with_normal_complement() {
    for (level, map) in [(9, 72), (10, 72), (11, 72), (12, 77), (13, 105)] {
        let mut tier_catalog = catalog().clone();
        tier_catalog.items.retain(|_, item| item.level == level);
        for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
            let mut activated = 0;
            let mut normal = 0;
            let mut seen_normal_slots = BTreeSet::new();
            let mut seen_activation_slots = BTreeSet::new();
            let mut seen_sets = BTreeSet::new();
            for seed in 0..5_000 {
                let drop = roll_map_equipment_drop_with_rate(
                    &tier_catalog,
                    MapId(map),
                    gender,
                    seed,
                    10_000,
                )
                .expect("the total equipment roll is guaranteed at the maximum rate");
                let template = &tier_catalog.items[&drop.template_id];
                assert_eq!(template.level, level);
                assert!(
                    template.gender == 3
                        || Gender::try_from(template.gender)
                            .is_ok_and(|item_gender| item_gender == gender)
                );
                if assert_equipment_options(&drop, gender) {
                    activated += 1;
                    seen_activation_slots.insert(template.item_type);
                    for set in map_equipment_activation_options(gender) {
                        if drop.options.iter().any(|option| option.option_id == set[0]) {
                            seen_sets.insert(set[0]);
                        }
                    }
                } else {
                    normal += 1;
                    seen_normal_slots.insert(template.item_type);
                }
            }
            assert_eq!(activated + normal, 5_000);
            assert_activation_ratio(
                activated,
                5_000,
                map_equipment_activation_basis_points(level),
                &format!("level={level}, race={gender:?}"),
            );
            assert_eq!(seen_activation_slots.len(), 5);
            assert_eq!(seen_normal_slots.len(), 5);
            assert_eq!(
                seen_sets.len(),
                map_equipment_activation_options(gender).len()
            );
        }
    }
}

#[test]
fn mixed_map_uses_the_selected_items_tier_and_keeps_lower_equipment_activated() {
    let mut activated = [0; 3];
    let mut total = [0; 3];
    for seed in 0..10_000 {
        let drop =
            roll_map_equipment_drop_with_rate(catalog(), MapId(67), Gender::Saiyan, seed, 10_000)
                .unwrap();
        let level = catalog().items[&drop.template_id].level;
        let index = usize::try_from(level - 7).unwrap();
        assert!(index < 3);
        total[index] += 1;
        activated[index] += usize::from(assert_equipment_options(&drop, Gender::Saiyan));
    }
    assert_eq!(activated[..2], total[..2]);
    for count in total {
        assert!(count > 0);
    }
    assert_activation_ratio(
        activated[2],
        total[2],
        7_000,
        "mixed map's level 9 equipment",
    );
}

#[test]
fn activation_roll_does_not_change_total_equipment_chance_or_global_rate_behavior() {
    for map in [67, 72, 77, 105] {
        let mut drops = 0;
        let mut normal = 0;
        for seed in 0..20_000 {
            let expected = RewardRng::new(seed).chance(1, EQUIPMENT_DROP_DENOMINATOR);
            let drop = roll_map_equipment_drop(catalog(), MapId(map), Gender::Saiyan, seed);
            assert_eq!(drop.is_some(), expected, "map={map}, seed={seed}");
            assert!(
                roll_map_equipment_drop_with_rate(catalog(), MapId(map), Gender::Saiyan, seed, 0)
                    .is_none()
            );
            if let Some(drop) = drop {
                drops += 1;
                normal += usize::from(!assert_equipment_options(&drop, Gender::Saiyan));
                let boosted = roll_map_equipment_drop_with_rate(
                    catalog(),
                    MapId(map),
                    Gender::Saiyan,
                    seed,
                    10_000,
                )
                .unwrap();
                assert_eq!(boosted, drop);
            }
        }
        assert!((140..=260).contains(&drops), "map={map}, drops={drops}");
        assert!(normal > 0, "map={map}");
    }
    assert!(
        roll_map_equipment_drop_with_rate(catalog(), MapId(21), Gender::Earth, 1, 10_000).is_none()
    );
}

#[test]
fn divine_activation_ratio_applies_to_owner_and_disciple_kills_without_clover_boost() {
    let repository = MemoryPlayerRepository::new();
    let id = repository
        .create(&NewPlayer {
            account_id: AccountId(97_100),
            name: "activationrate".to_owned(),
            gender: Gender::Saiyan,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_id(id).unwrap().unwrap();
    player.item_time.activate_legacy_effect(
        LegacyItemTimeEffect::EquipmentDropTicket,
        1_800_000,
        1_000,
    );
    let mut clover_player = player.clone();
    clover_player
        .item_time
        .activate_legacy_effect(LegacyItemTimeEffect::Clover, 1_800_000, 1_000);
    let pool = map_equipment_pool(catalog(), MapId(105), player.gender);
    for killed_by_pet in [false, true] {
        let mut activated = 0;
        for seed in 0..5_000 {
            let context = crate::mob_drops::MobDropContext {
                map_id: MapId(105),
                mob_template_id: MobTemplateId(1),
                mob_index: 0,
                owner_id: player.id,
                account_active: true,
                killed_by_pet,
                now_ms: 2_000,
                server_entropy: seed,
            };
            let normal =
                crate::mob_drops::roll_mob_drops_with_rate(catalog(), &player, context, 10_000);
            let clover = crate::mob_drops::roll_mob_drops_with_rate(
                catalog(),
                &clover_player,
                context,
                10_000,
            );
            let normal: Vec<_> = normal
                .drops
                .iter()
                .filter(|drop| pool.contains(&drop.template_id))
                .collect();
            let clover: Vec<_> = clover
                .drops
                .iter()
                .filter(|drop| pool.contains(&drop.template_id))
                .collect();
            assert_eq!(normal.len(), 1);
            assert_eq!(normal, clover);
            activated += usize::from(assert_equipment_options(normal[0], player.gender));
        }
        assert_activation_ratio(
            activated,
            5_000,
            1_500,
            &format!("disciple kill={killed_by_pet}"),
        );
    }
}

#[test]
fn activation_drop_rate_percent_scales_and_disables_skh_options() {
    let mut synthetic = GameCatalog::default();
    synthetic.items.insert(
        ItemTemplateId(555),
        ItemTemplate {
            id: ItemTemplateId(555),
            name: "Áo Thần Linh".to_owned(),
            item_type: 0,
            gender: 0,
            description: String::new(),
            level: 13,
            power_required: 0,
            icon_id: 1,
            part: 1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        },
    );

    let count_skh = |act_pct: u16, trials: u64| -> (usize, usize) {
        let mut drops = 0usize;
        let mut skh = 0usize;
        for seed in 1..=trials {
            if let Some(drop) = roll_map_equipment_drop_with_rates(
                &synthetic,
                MapId(105),
                Gender::Earth,
                seed,
                100,
                act_pct,
            ) {
                drops += 1;
                if assert_equipment_options(&drop, Gender::Earth) {
                    skh += 1;
                }
            }
        }
        (drops, skh)
    };

    // 0% disables SKH options completely while keeping base equipment drop rate
    let (drops_0, skh_0) = count_skh(0, 2_000);
    assert!(drops_0 > 0, "base equipment still drops when SKH is 0%");
    assert_eq!(skh_0, 0, "0% SKH rate must never attach activation options");

    // 100% baseline matches roll_map_equipment_drop_with_rate exactly
    for seed in 1..=500 {
        let a = roll_map_equipment_drop_with_rate(&synthetic, MapId(105), Gender::Earth, seed, 100);
        let b = roll_map_equipment_drop_with_rates(
            &synthetic,
            MapId(105),
            Gender::Earth,
            seed,
            100,
            100,
        );
        assert_eq!(a, b);
    }

    // 1000% (x10) yields dramatically more SKH drops than 100%
    let (_, skh_100) = count_skh(100, 4_000);
    let (drops_1000, skh_1000) = count_skh(1_000, 4_000);
    assert!(
        drops_1000 > 250 && skh_1000 > skh_100 * 4,
        "1000% SKH rate should increase SKH drops sharply (100%={skh_100}, 1000%={skh_1000}, drops_1000={drops_1000})"
    );

    // 10000% (x100) guarantees every roll drops equipment
    let (drops_max, skh_max) = count_skh(10_000, 500);
    assert_eq!(drops_max, 500);
    assert!(skh_max > 30, "10000% should produce plenty of SKH drops (got {skh_max})");
}
