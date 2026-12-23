#[test]
fn post_future_gold_keeps_the_future_anchor_and_reaches_five_million() {
    let rules = MobFarmRules::default();
    rules.validate().unwrap();
    assert_eq!(rules.map_gold_ranges[&MapId(92)], (25_000, 125_000));
    assert_eq!(rules.map_gold_ranges[&MapId(183)], (1_000_000, 5_000_000));
    assert_eq!(rules.map_gold_ranges[&MapId(155)], (430_000, 2_150_000));
    assert_eq!(rules.map_gold_ranges[&MapId(165)], (663_000, 3_315_000));
}

#[test]
fn post_future_gold_leaves_all_earlier_maps_and_side_instances_unchanged() {
    let catalog = catalog();
    let rules = MobFarmRules::default();
    let mut checked = 0;
    for map in catalog.maps.values() {
        if map.id.0 >= 92 && map.map_type == 0 {
            continue;
        }
        let Some(mob_id) = map
            .mob_spawns
            .iter()
            .find(|spawn| spawn.template_id.0 > 0)
            .map(|spawn| spawn.template_id)
        else {
            continue;
        };
        let average_hp = mob_farm_average_hp(&catalog, map.id, mob_id).unwrap();
        let expected = DEFAULT_MAP_GOLD_RANGES
            .iter()
            .find_map(|&(map_id, minimum, maximum)| {
                (map.id == MapId(map_id)).then_some((minimum, maximum))
            })
            .unwrap_or_else(|| gold_range_for_hp(average_hp));
        assert_eq!(rules.gold_range(&catalog, map.id, mob_id), Some(expected));
        assert_eq!(mob_gold_range(&catalog, map.id, mob_id), Some(expected));
        checked += 1;
    }
    assert!(checked >= 50);
}

#[test]
fn post_future_gold_progresses_geometrically_with_real_map_difficulty() {
    let catalog = catalog();
    let rules = MobFarmRules::default();
    let mut difficulties = Vec::new();
    let mut map_ids = std::collections::HashSet::new();
    for (map_id, minimum, maximum) in DEFAULT_POST_FUTURE_MAP_GOLD_RANGES {
        assert!(map_ids.insert(map_id));
        assert!(map_id >= 92);
        assert!(maximum <= 5_000_000);
        assert_eq!(maximum, minimum * 5);
        let map = &catalog.maps[&MapId(map_id)];
        assert_eq!(map.map_type, 0);
        let mob_id = map
            .mob_spawns
            .iter()
            .find(|spawn| spawn.template_id.0 > 0)
            .unwrap()
            .template_id;
        let average_hp = mob_farm_average_hp(&catalog, map.id, mob_id).unwrap();
        let progress = ((average_hp as f64 / 200_000.0).ln()
            / (100_000_000.0_f64 / 200_000.0).ln())
        .clamp(0.0, 1.0);
        let expected_minimum =
            (25_000.0 * 40.0_f64.powf(progress) / 1_000.0).round() as i32 * 1_000;
        assert_eq!(minimum, expected_minimum, "map={map_id}, hp={average_hp}");
        assert_eq!(
            rules.gold_range(&catalog, map.id, mob_id),
            Some((minimum, maximum))
        );
        assert_eq!(
            mob_gold_range(&catalog, map.id, mob_id),
            Some((minimum, maximum))
        );
        difficulties.push((average_hp, minimum, maximum));
    }
    difficulties.sort_unstable();
    for adjacent in difficulties.windows(2) {
        assert!(adjacent[0].1 <= adjacent[1].1);
        assert!(adjacent[0].2 <= adjacent[1].2);
    }
    assert_eq!(difficulties.last().unwrap().2, 5_000_000);
}

#[test]
fn post_future_gold_does_not_reward_a_weak_map_just_for_its_high_id() {
    let catalog = catalog();
    let map = &catalog.maps[&MapId(172)];
    let mob_id = map.mob_spawns[0].template_id;
    let average_hp = mob_farm_average_hp(&catalog, map.id, mob_id).unwrap();
    assert_eq!(
        MobFarmRules::default().gold_range(&catalog, map.id, mob_id),
        Some(gold_range_for_hp(average_hp))
    );
    assert!(gold_range_for_hp(average_hp).1 < 125_000);
}

#[test]
fn post_future_gold_still_honors_explicit_admin_overrides() {
    let catalog = catalog();
    let mut rules = MobFarmRules::default();
    rules.map_gold_ranges.insert(MapId(183), (42_000, 84_000));
    rules.validate().unwrap();
    let mob_id = catalog.maps[&MapId(183)].mob_spawns[0].template_id;
    assert_eq!(
        rules.gold_range(&catalog, MapId(183), mob_id),
        Some((42_000, 84_000))
    );
    assert_eq!(
        rules.gold_range(&catalog, MapId(183), MobTemplateId(0)),
        None
    );
}
