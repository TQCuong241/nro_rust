#[test]
fn npoint_recovery_options_match_executed_original_java() {
    let reference = include_str!("../testdata/point_recovery_stats_java.tsv");
    let mut capture = "case\tpet\toptions\tmax_hp\tmax_mp\trecovery_hp\trecovery_mp\n".to_owned();
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for row in reference.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let mut inputs = ["0"; 14];
        inputs[4] = "13";
        let is_pet = fields[1] == "true";
        inputs[9..14].copy_from_slice(if is_pet {
            &["337", "779", "43", "3", "2"]
        } else {
            &["1003", "1207", "79", "7", "3"]
        });
        let equipment = if fields[2].is_empty() {
            Vec::new()
        } else {
            vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(0),
                quantity: 1,
                options: fields[2]
                    .split(',')
                    .map(|entry| {
                        let (option_id, param) = entry.split_once(':').unwrap();
                        ItemOption {
                            option_id: option_id.parse().unwrap(),
                            param: param.parse().unwrap(),
                        }
                    })
                    .collect(),
                created_at_ms: 0,
            }]
        };
        let (stats, rates) = if is_pet {
            let mut subject = phase_pet(&inputs);
            subject.equipment = equipment;
            subject.setup_clothes();
            subject.refresh_derived_vitals();
            (subject.derived_stats(), subject.point_recovery_rates())
        } else {
            let mut subject = phase_owner(&inputs).unwrap();
            subject.equipment = equipment;
            subject.setup_clothes();
            subject.refresh_derived_vitals_at(0);
            (subject.derived_stats_at(0), subject.point_recovery_rates())
        };
        let actual = [stats.max_hp, stats.max_mp, rates.hp, rates.mp];
        let expected = fields[3..7]
            .iter()
            .map(|value| value.parse::<i64>().unwrap())
            .collect::<Vec<_>>();
        if actual.as_slice() != expected {
            mismatches.push(format!(
                "case={} expected={expected:?} actual={actual:?}",
                fields[0]
            ));
        }
        capture.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            fields[0], fields[1], fields[2], actual[0], actual[1], actual[2], actual[3]
        ));
        checked += 1;
    }
    if let Ok(path) = std::env::var("NRO_POINT_RECOVERY_STATS_NATIVE_CAPTURE") {
        std::fs::write(path, capture).unwrap();
    }
    println!(
        "NPOINT_RECOVERY_STATS cases={checked} mismatches={}",
        mismatches.len()
    );
    assert_eq!(checked, 160);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn npoint_recovery_cache_changes_only_on_explicit_calculation() {
    let mut inputs = ["0"; 14];
    inputs[4] = "13";
    inputs[9..14].copy_from_slice(&["337", "779", "43", "3", "2"]);
    let mut subject = phase_pet(&inputs);
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates::default()
    );
    subject.setup_clothes();
    subject.refresh_derived_vitals();
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates { hp: 3, mp: 7 }
    );
    subject.equipment.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 1,
        options: vec![
            ItemOption {
                option_id: 27,
                param: 13,
            },
            ItemOption {
                option_id: 28,
                param: -17,
            },
        ],
        created_at_ms: 0,
    });
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates { hp: 3, mp: 7 }
    );
    subject.refresh_derived_vitals();
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates { hp: 16, mp: -10 }
    );
    subject.refresh_derived_vitals();
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates { hp: 29, mp: -27 }
    );
    let cached = subject.point_recovery_rates();
    subject.equipment.clear();
    assert_eq!(subject.point_recovery_rates(), cached);
    subject.refresh_derived_vitals();
    assert_eq!(
        subject.point_recovery_rates(),
        PointRecoveryRates { hp: 29, mp: -27 }
    );
}
