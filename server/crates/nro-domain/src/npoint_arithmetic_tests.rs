use super::*;
use std::collections::BTreeMap;

fn fixture_equipment(encoded: &str) -> Vec<ItemStack> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded
        .split(';')
        .map(|piece| {
            let fields = piece.split(':').collect::<Vec<_>>();
            assert_eq!(fields.len(), 3);
            ItemStack {
                slot: fields[0].parse().unwrap(),
                template_id: ItemTemplateId(fields[1].parse().unwrap()),
                quantity: 1,
                options: if fields[2].is_empty() {
                    Vec::new()
                } else {
                    fields[2]
                        .split(',')
                        .map(|option| {
                            let (option_id, param) = option.split_once('=').unwrap();
                            ItemOption {
                                option_id: option_id.parse().unwrap(),
                                param: param.parse().unwrap(),
                            }
                        })
                        .collect()
                },
                created_at_ms: 0,
            }
        })
        .collect()
}

fn fixture_pet(fields: &[&str], equipment: Vec<ItemStack>) -> PetSnapshot {
    PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "originalnpoint".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 0,
        limit_power: 0,
        power: 2_000_000,
        potential: 0,
        stamina: 0,
        max_stamina: 0,
        base_hp: fields[3].parse().unwrap(),
        base_mp: fields[4].parse().unwrap(),
        base_damage: fields[5].parse().unwrap(),
        base_defense: fields[6].parse().unwrap(),
        base_critical: fields[7].parse().unwrap(),
        point_state: crate::PointCalculationState::default(),
        hp: 650,
        mp: 700,
        equipment,
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        skills: Vec::new(),
    }
}

fn wide_fixture_reference(
    fields: &[&str],
    equipment: &[ItemStack],
    clamp_base: bool,
) -> DerivedPlayerStats {
    let bounded = |value: i128| value.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let percent = |value: i128, amount: i128| bounded(value + value * amount / 100);
    let base: [i128; 4] = std::array::from_fn(|index| {
        let value = fields[3 + index].parse::<i128>().unwrap();
        if clamp_base {
            value.clamp(0, i128::from(MAX_GAME_VALUE))
        } else {
            value
        }
    });
    let mut additions = [0_i128; 4];
    let mut percentages: [Vec<i128>; 3] = std::array::from_fn(|_| Vec::new());
    let mut critical = 0_i32;
    let mut reduction = 0_i16;
    let mut sexy = 0_i32;
    let mut ordered = equipment.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|item| item.slot);
    for option in ordered.iter().flat_map(|item| &item.options) {
        let value = i128::from(option.param);
        match option.option_id {
            0 => additions[2] += value,
            2 => {
                additions[0] += value * 1_000;
                additions[1] += value * 1_000;
            }
            6 => additions[0] += value,
            7 => additions[1] += value,
            14 => critical = critical.wrapping_add(option.param),
            22 => additions[0] += value * 1_000,
            23 => additions[1] += value * 1_000,
            47 => additions[3] += value,
            48 => {
                additions[0] += value;
                additions[1] += value;
            }
            49 | 50 | 147 => percentages[2].push(value),
            77 => percentages[0].push(value),
            103 => percentages[1].push(value),
            117 => sexy = sexy.max(option.param),
            156 => reduction = reduction.wrapping_add(50),
            176 if fields[2] == "owner" => percentages[2].push(10),
            _ => {}
        }
    }
    let mut stats = [0_i128; 3];
    for index in 0..3 {
        stats[index] = bounded(base[index] + additions[index]);
        for amount in &percentages[index] {
            stats[index] = percent(stats[index], *amount);
        }
    }
    stats[2] = bounded(stats[2] + bounded(stats[2] * i128::from(sexy) / 100));
    stats[2] = bounded(stats[2] - bounded(stats[2] * i128::from(reduction) / 100));
    DerivedPlayerStats {
        max_hp: stats[0].clamp(1, i128::from(MAX_GAME_VALUE)) as i64,
        max_mp: stats[1].clamp(1, i128::from(MAX_GAME_VALUE)) as i64,
        attack: stats[2].clamp(0, i128::from(MAX_GAME_VALUE)) as i64,
        defense: bounded(bounded(base[3] * 4) + additions[3]).clamp(0, i128::from(MAX_GAME_VALUE))
            as i64,
        critical: i64::from(fields[7].parse::<i32>().unwrap().wrapping_add(critical)).max(0),
    }
}

#[test]
fn wide_stats_arithmetic_checks_all_original_inputs_with_64_bit_expectations() {
    let mut checked = 0;
    let mut exact = 0;
    let mut safety = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    let mut families = BTreeMap::new();
    let mut actors = BTreeMap::new();
    let mut differing_fields = BTreeMap::new();
    for row in include_str!("../testdata/npoint_arithmetic_java.tsv")
        .lines()
        .skip(1)
    {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 18);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let equipment = fixture_equipment(fields[8]);
        let original = DerivedPlayerStats {
            max_hp: fields[9].parse().unwrap(),
            max_mp: fields[10].parse().unwrap(),
            attack: fields[11].parse().unwrap(),
            defense: fields[12].parse().unwrap(),
            critical: fields[13].parse().unwrap(),
        };
        let expected = DerivedPlayerStats {
            max_hp: original.max_hp.max(1),
            max_mp: original.max_mp.max(1),
            attack: original.attack.max(0),
            defense: original.defense.max(0),
            critical: original.critical.max(0),
        };
        match fields[17] {
            "exact" => {
                assert_eq!(expected, original);
                exact += 1;
            }
            "native-safety-normalization" => {
                assert_ne!(expected, original);
                safety += 1;
            }
            other => panic!("cohort full-source không xác định {other}"),
        }
        let expected = wide_fixture_reference(&fields, &equipment, false);
        let refreshed = wide_fixture_reference(&fields, &equipment, true);
        let (actual, speed, vitals) = match fields[2] {
            "owner" => (
                derive_equipment_stats(
                    fields[3].parse().unwrap(),
                    fields[4].parse().unwrap(),
                    fields[5].parse().unwrap(),
                    fields[6].parse().unwrap(),
                    fields[7].parse().unwrap(),
                    &equipment,
                    true,
                ),
                equipment_movement_speed(&equipment),
                None,
            ),
            "pet" => {
                let mut pet = fixture_pet(&fields, equipment);
                let stats = pet.derived_stats();
                pet.refresh_derived_vitals();
                assert_eq!(pet.validate(), Ok(()), "case={}", fields[0]);
                (stats, 5, Some((pet.hp, pet.mp)))
            }
            other => panic!("actor full-source không xác định {other}"),
        };
        let mut wrong = false;
        for (name, native, java) in [
            ("max_hp", actual.max_hp, expected.max_hp),
            ("max_mp", actual.max_mp, expected.max_mp),
            ("attack", actual.attack, expected.attack),
            ("defense", actual.defense, expected.defense),
            ("critical", actual.critical, expected.critical),
            ("speed", i64::from(speed), fields[14].parse().unwrap()),
        ] {
            if native != java {
                wrong = true;
                *differing_fields.entry(name).or_insert(0) += 1;
            }
        }
        if let Some((hp, mp)) = vitals {
            let expected_vitals = (650_i64.min(refreshed.max_hp), 700_i64.min(refreshed.max_mp));
            if (hp, mp) != expected_vitals {
                wrong = true;
                *differing_fields.entry("pet_vitals").or_insert(0) += 1;
            }
        }
        if wrong {
            mismatches += 1;
            if samples.len() < 24 {
                samples.push(format!(
                    "case={} family={} actor={} original={original:?} expected={expected:?} actual={actual:?}",
                    fields[0], fields[1], fields[2],
                ));
            }
        }
        *families.entry(fields[1]).or_insert(0) += 1;
        *actors.entry(fields[2]).or_insert(0) += 1;
        checked += 1;
    }
    eprintln!(
        "NPOINT_ARITHMETIC_JAVA checked={checked} exact={exact} native_safety={safety} mismatches={mismatches}"
    );
    eprintln!("NPOINT_ARITHMETIC_FIELDS {differing_fields:?}");
    for sample in &samples {
        eprintln!("{sample}");
    }
    assert_eq!(checked, 32_180);
    assert_eq!(exact, 15_798);
    assert_eq!(safety, 16_382);
    assert_eq!(actors, BTreeMap::from([("owner", 16_090), ("pet", 16_090)]));
    assert_eq!(
        families,
        BTreeMap::from([
            ("empty", 20),
            ("single", 8_400),
            ("stack-2", 3_200),
            ("stack-3", 3_200),
            ("ordered-forward", 8_640),
            ("ordered-storage-reversed", 8_640),
            ("short-reduction-wrap-655", 20),
            ("short-reduction-wrap-656", 20),
            ("short-reduction-wrap-1310", 20),
            ("short-reduction-wrap-1311", 20),
        ])
    );
    assert_eq!(mismatches, 0, "complete full-source arithmetic mismatch");
}
