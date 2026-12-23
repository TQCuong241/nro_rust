#[test]
fn npoint_porata2_matches_full_original_first_bag_options_and_dependent_phases() {
    let reference = include_str!("../testdata/npoint_porata2_cases_java.tsv");
    let stats_dictionary = include_str!("../testdata/npoint_porata2_stats_java.tsv")
        .lines()
        .skip(1)
        .enumerate()
        .map(|(index, row)| {
            let (encoded_index, stats) = row.split_once('\t').unwrap();
            assert_eq!(encoded_index.parse::<usize>().unwrap(), index);
            stats
                .split(',')
                .map(|value| value.parse().unwrap())
                .collect::<Vec<i64>>()
                .try_into()
                .unwrap()
        })
        .collect::<Vec<[i64; 8]>>();
    let items_dictionary = include_str!("../testdata/npoint_porata2_items_java.tsv")
        .lines()
        .skip(1)
        .enumerate()
        .map(|(index, row)| {
            let (encoded_index, items) = row.split_once('\t').unwrap();
            assert_eq!(encoded_index.parse::<usize>().unwrap(), index);
            items
        })
        .collect::<Vec<_>>();
    assert_eq!(stats_dictionary.len(), 6_657);
    assert_eq!(items_dictionary.len(), 36);
    let mut owner_seed = [""; 14];
    owner_seed[4] = "13";
    owner_seed[9] = "1003";
    owner_seed[10] = "1207";
    owner_seed[11] = "79";
    owner_seed[12] = "7";
    owner_seed[13] = "3";
    let mut pet_seed = owner_seed;
    pet_seed[9] = "337";
    pet_seed[10] = "779";
    pet_seed[11] = "43";
    pet_seed[12] = "3";
    pet_seed[13] = "2";
    let mut player = phase_owner(&owner_seed).unwrap();
    let mut checked = 0;
    let mut scenarios = 0;
    let mut mismatches = 0;
    let mut field_mismatches = BTreeMap::new();
    let mut samples = Vec::new();
    let names = [
        "max_hp", "max_mp", "attack", "defense", "critical", "speed", "hp", "mp",
    ];
    for row in reference.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        if fields[6] == "cold" {
            assert_eq!(fields[1].parse::<usize>().unwrap(), scenarios);
            player = phase_owner(&owner_seed).unwrap();
            player.inventory_capacity = 8;
            player.inventory_slot_created_at_ms = vec![0; 8];
            player.fusion_points = FusionPointBonuses {
                hp: 7,
                mp: 11,
                damage: 13,
            };
            let mut pet = phase_pet(&pet_seed);
            pet.type_pet = fields[2].parse().unwrap();
            pet.hp = 300;
            player.pet = Some(pet);
            scenarios += 1;
        }
        player.equipment = phase_items(items_dictionary[fields[8].parse::<usize>().unwrap()]);
        player.inventory = phase_items(items_dictionary[fields[10].parse::<usize>().unwrap()]);
        if checked % 2 == 1 {
            player.inventory.reverse();
        }
        let pet = player.pet.as_mut().unwrap();
        pet.equipment = phase_items(items_dictionary[fields[9].parse::<usize>().unwrap()]);
        pet.fusion_type = fields[7].parse().unwrap();
        pet.status = if pet.fusion_type == 0 { 0 } else { 4 };
        if fields[6] == "cold" {
            player.setup_clothes();
            player.pet.as_mut().unwrap().setup_clothes();
        }
        player.refresh_derived_vitals_at(0);
        let pet = player.pet.as_ref().unwrap();
        let observations = [
            phase_observation(
                player.derived_stats_at(0),
                player.movement_speed(),
                player.hp,
                player.mp,
            ),
            phase_observation(
                player.pet_derived_stats_at(0).unwrap(),
                equipment_movement_speed(&pet.equipment),
                pet.hp,
                pet.mp,
            ),
        ];
        let worldcups = [
            player.point_state.clothes_observation()[15],
            pet.point_state.clothes_observation()[15],
        ];
        for (actor_index, actor) in ["owner", "pet"].iter().enumerate() {
            let expected = stats_dictionary[fields[11 + actor_index].parse::<usize>().unwrap()];
            assert!(
                expected[0] > 0 && expected[1] > 0 && expected[2..].iter().all(|value| *value >= 0)
            );
            let expected_worldcup = fields[13 + actor_index].parse::<u8>().unwrap();
            let actual = observations[actor_index];
            for (stat_index, name) in names.iter().enumerate() {
                if actual[stat_index] != expected[stat_index] {
                    *field_mismatches
                        .entry(format!("{actor}_{name}"))
                        .or_insert(0_usize) += 1;
                }
            }
            if actual != expected || worldcups[actor_index] != expected_worldcup {
                mismatches += 1;
                if samples.len() < 6 {
                    samples.push(format!("case={} scenario={} actor={actor} pet_type={} fusion={} mask={} profile={} phase={} source={expected:?} native={actual:?} source_worldcup={expected_worldcup} native_worldcup={}", fields[0], fields[1], fields[2], fields[7], fields[4], fields[5], fields[6], worldcups[actor_index]));
                }
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 92_160);
    assert_eq!(scenarios, 11_520);
    println!(
        "NPOINT_PORATA2_JAVA pair_rows={checked} actor_frames={} scenarios={scenarios} exact={} native_safety=0 mismatches={mismatches} field_mismatches={field_mismatches:?}",
        checked * 2,
        checked * 2
    );
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
