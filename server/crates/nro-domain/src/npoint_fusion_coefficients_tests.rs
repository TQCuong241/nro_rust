#[test]
fn npoint_fusion_coefficients_match_full_original_signed_owner_and_pet_phases() {
    let reference = include_str!("../testdata/npoint_fusion_coefficients_java.tsv");
    let mut owner_seed = [""; 14];
    owner_seed[4] = "13";
    owner_seed[9] = "1000";
    owner_seed[10] = "1200";
    owner_seed[11] = "75";
    owner_seed[12] = "7";
    owner_seed[13] = "3";
    let mut pet_seed = owner_seed;
    pet_seed[9] = "333";
    pet_seed[10] = "777";
    pet_seed[11] = "44";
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
        assert_eq!(fields.len(), 14);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        if fields[6] == "cold" {
            assert_eq!(fields[1].parse::<usize>().unwrap(), scenarios);
            player = phase_owner(&owner_seed).unwrap();
            let mut pet = phase_pet(&pet_seed);
            pet.type_pet = fields[2].parse().unwrap();
            pet.hp = 300;
            player.pet = Some(pet);
            scenarios += 1;
        }
        let coefficients: [i32; 3] = fields[5]
            .split(',')
            .map(|value| value.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        player.fusion_points = FusionPointBonuses {
            hp: coefficients[0],
            mp: coefficients[1],
            damage: coefficients[2],
        };
        player.equipment = phase_items(fields[8]);
        let pet = player.pet.as_mut().unwrap();
        pet.equipment = phase_items(fields[9]);
        pet.fusion_type = fields[7].parse().unwrap();
        pet.status = if pet.fusion_type == 0 { 0 } else { 4 };
        if matches!(fields[6], "cold" | "clear-worldcup") {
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
            let expected: [i64; 8] = fields[10 + actor_index]
                .split(',')
                .map(|value| value.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            assert!(
                expected[0] > 0 && expected[1] > 0 && expected[2..].iter().all(|value| *value >= 0)
            );
            let expected_worldcup = fields[12 + actor_index].parse::<u8>().unwrap();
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
                    samples.push(format!("case={} scenario={} actor={actor} pet_type={} fusion={} coefficients={} mask={} phase={} source={expected:?} native={actual:?} source_worldcup={expected_worldcup} native_worldcup={}", fields[0], fields[1], fields[2], fields[7], fields[5], fields[4], fields[6], worldcups[actor_index]));
                }
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 18_432);
    assert_eq!(scenarios, 2_304);
    println!(
        "NPOINT_FUSION_COEFFICIENTS_JAVA pair_rows={checked} actor_frames={} scenarios={scenarios} exact={} native_safety=0 mismatches={mismatches} field_mismatches={field_mismatches:?}",
        checked * 2,
        checked * 2
    );
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
