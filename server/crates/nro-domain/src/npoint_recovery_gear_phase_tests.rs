fn recovery_phase_player(scene: &str, life: u8) -> PlayerSnapshot {
    let mut owner_seed = ["0"; 14];
    owner_seed[4] = "13";
    owner_seed[9..14].copy_from_slice(&["1003", "1207", "79", "7", "3"]);
    let mut pet_seed = owner_seed;
    pet_seed[9..14].copy_from_slice(&["337", "779", "43", "3", "2"]);
    let mut player = phase_owner(&owner_seed).unwrap();
    player.fusion_points = FusionPointBonuses {
        hp: 7,
        mp: 11,
        damage: 13,
    };
    let mut pet = phase_pet(&pet_seed);
    pet.status = 4;
    player.pet = Some(pet);
    player.setup_clothes();
    player.pet.as_mut().unwrap().setup_clothes();
    player.refresh_derived_vitals_at(0);
    let pet = player.pet.as_mut().unwrap();
    pet.refresh_derived_vitals();
    pet.hp = if life & 2 == 0 { 300 } else { 0 };
    pet.mp = 700;
    pet.fusion_type = if scene == "hidden" {
        2
    } else {
        assert_eq!(scene, "visible");
        0
    };
    player.hp = if life & 1 == 0 { 650 } else { 0 };
    player
}

fn recovery_phase_equipment(encoded: &str) -> Vec<ItemStack> {
    if encoded.is_empty() {
        Vec::new()
    } else {
        phase_items(&format!("0:0:{}", encoded.replace(':', "=")))
    }
}

fn recovery_phase_observation(
    stats: DerivedPlayerStats,
    speed: u8,
    hp: i64,
    mp: i64,
    rates: PointRecoveryRates,
) -> [i64; 10] {
    [
        stats.max_hp,
        stats.max_mp,
        stats.attack,
        stats.defense,
        stats.critical,
        i64::from(speed),
        hp,
        mp,
        rates.hp,
        rates.mp,
    ]
}

#[test]
fn recovery_gear_owner_updater_phases_match_full_source_cache_timer_and_life_states() {
    use std::fmt::Write as _;

    let fixture = include_str!("../testdata/recovery_gear_phases_java.tsv");
    let mut capture = format!("{}\n", fixture.lines().next().unwrap());
    let mut player = recovery_phase_player("visible", 0);
    let mut checked = 0;
    let mut scenarios = 0;
    let mut owner_calls = 0;
    let mut pet_calls = 0;
    let mut updates = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 36);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let scenario = fields[1].parse::<usize>().unwrap();
        let phase = fields[2].parse::<usize>().unwrap();
        let role = fields[5];
        let armor_elapsed = fields[9].parse::<i64>().unwrap();
        let recovery_elapsed = fields[10].parse::<i64>().unwrap();
        if phase == 0 {
            assert_eq!(scenario, scenarios);
            player = recovery_phase_player(fields[6], fields[7].parse().unwrap());
            owner_calls = 1;
            pet_calls = 1;
            scenarios += 1;
        }
        let mut owner_clock_changed = false;
        let mut pet_clock_changed = false;
        let mut armor_clock_changed = false;
        match phase {
            1 | 15 | 21 => {
                let equipment = if phase == 15 {
                    Vec::new()
                } else {
                    recovery_phase_equipment(fields[8])
                };
                if role == "owner" {
                    player.equipment = equipment;
                } else {
                    assert_eq!(role, "pet");
                    player.pet.as_mut().unwrap().equipment = equipment;
                }
            }
            2 | 3 | 16 | 18 | 22 => {
                player.refresh_derived_vitals_at(0);
                owner_calls += 1;
            }
            4 | 17 => {
                player.pet.as_mut().unwrap().refresh_derived_vitals();
                pet_calls += 1;
            }
            _ => {}
        }
        if matches!(phase, 5 | 6..=14 | 19 | 23) {
            updates += 1;
            owner_clock_changed = !(0..=30_000).contains(&recovery_elapsed);
            if owner_clock_changed {
                let stats = player.derived_stats_at(0);
                (player.hp, player.mp) = player.point_recovery_rates().recover_vitals(
                    player.hp,
                    player.mp,
                    stats.max_hp,
                    stats.max_mp,
                );
            }
            armor_clock_changed = !(0..=60_000).contains(&armor_elapsed);
            if armor_clock_changed {
                player.refresh_derived_vitals_at(0);
                owner_calls += 1;
            }
            pet_clock_changed = !(0..=30_000).contains(&recovery_elapsed);
            if pet_clock_changed {
                let stats = player.pet_derived_stats_at(0).unwrap();
                let pet = player.pet.as_mut().unwrap();
                (pet.hp, pet.mp) = pet.point_recovery_rates().recover_vitals(
                    pet.hp,
                    pet.mp,
                    stats.max_hp,
                    stats.max_mp,
                );
            }
        }
        let cached_owner = player.point_state.clone();
        let cached_pet = player.pet.as_ref().unwrap().point_state.clone();
        let mut actual = Vec::new();
        for _read in 0..5 {
            let owner = recovery_phase_observation(
                player.derived_stats_at(0),
                player.movement_speed(),
                player.hp,
                player.mp,
                player.point_recovery_rates(),
            );
            let pet = player.pet.as_ref().unwrap();
            let disciple = recovery_phase_observation(
                player.pet_derived_stats_at(0).unwrap(),
                pet.point_state.calculated_speed().unwrap(),
                pet.hp,
                pet.mp,
                pet.point_recovery_rates(),
            );
            let current = owner
                .into_iter()
                .chain(disciple)
                .map(|value| value.to_string())
                .collect::<Vec<_>>();
            if actual.is_empty() {
                actual = current;
            } else {
                assert_eq!(actual, current);
            }
        }
        assert_eq!(cached_owner, player.point_state);
        assert_eq!(cached_pet, player.pet.as_ref().unwrap().point_state);
        actual.extend([
            owner_calls.to_string(),
            pet_calls.to_string(),
            owner_clock_changed.to_string(),
            pet_clock_changed.to_string(),
            armor_clock_changed.to_string(),
        ]);
        assert_eq!(actual.len(), 25);
        for (offset, value) in actual.iter().enumerate() {
            if value != fields[11 + offset] {
                mismatches += 1;
                if samples.len() < 100 {
                    samples.push(format!(
                        "case {checked} phase {} column {}: expected {}, observed {value}",
                        fields[3],
                        offset + 11,
                        fields[offset + 11]
                    ));
                }
            }
        }
        writeln!(
            capture,
            "{}\t{}",
            fields[..11].join("\t"),
            actual.join("\t")
        )
        .unwrap();
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_RECOVERY_GEAR_PHASE_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    println!(
        "RECOVERY_GEAR_PHASES_NATIVE scenarios={scenarios} rows={checked} owner_updates={updates} mismatches={mismatches}"
    );
    assert_eq!(scenarios, 1280);
    assert_eq!(checked, 30_720);
    assert_eq!(updates, 15_360);
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
