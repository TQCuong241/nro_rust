use super::*;

#[test]
fn wide_stats_equipment_and_recovery_respect_exact_two_trillion_ceiling() {
    let equipment = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 1,
        created_at_ms: 0,
        options: vec![
            ItemOption {
                option_id: 77,
                param: 100,
            },
            ItemOption {
                option_id: 103,
                param: 100,
            },
            ItemOption {
                option_id: 50,
                param: 100,
            },
        ],
    }];
    let stats = derive_equipment_stats(
        MAX_GAME_VALUE,
        MAX_GAME_VALUE,
        MAX_GAME_VALUE,
        0,
        0,
        &equipment,
        true,
    );
    assert_eq!(
        (stats.max_hp, stats.max_mp, stats.attack),
        (MAX_GAME_VALUE, MAX_GAME_VALUE, MAX_GAME_VALUE)
    );
    let rates = PointRecoveryRates {
        hp: 20_000_000_000,
        mp: 20_000_000_000,
    };
    assert_eq!(
        rates.recover_vitals(
            MAX_GAME_VALUE - 1,
            MAX_GAME_VALUE - 1,
            MAX_GAME_VALUE,
            MAX_GAME_VALUE
        ),
        (MAX_GAME_VALUE, MAX_GAME_VALUE)
    );
}

#[test]
fn wide_stats_base_hp_ki_attack_and_defense_exceed_java_int() {
    let stats = derive_equipment_stats(
        5_000_000_000,
        6_000_000_000,
        3_000_000_000,
        3_000_000_000,
        0,
        &[],
        true,
    );
    assert_eq!(stats.max_hp, 5_000_000_000);
    assert_eq!(stats.max_mp, 6_000_000_000);
    assert_eq!(stats.attack, 3_000_000_000);
    assert_eq!(stats.defense, 12_000_000_000);
}

#[test]
fn wide_stats_equipment_additions_accumulate_without_int_wrapping() {
    let equipment = vec![ItemStack {
        slot: 0,
        template_id: ItemTemplateId(0),
        quantity: 1,
        options: vec![
            ItemOption {
                option_id: 2,
                param: 3_000_000,
            },
            ItemOption {
                option_id: 0,
                param: 2_000_000_000,
            },
            ItemOption {
                option_id: 0,
                param: 2_000_000_000,
            },
            ItemOption {
                option_id: 77,
                param: 50,
            },
            ItemOption {
                option_id: 103,
                param: 100,
            },
        ],
        created_at_ms: 0,
    }];
    let stats = derive_equipment_stats(
        1_000_000_000,
        1_000_000_000,
        1_000_000_000,
        0,
        0,
        &equipment,
        true,
    );
    assert_eq!(stats.max_hp, 6_000_000_000);
    assert_eq!(stats.max_mp, 8_000_000_000);
    assert_eq!(stats.attack, 5_000_000_000);
}

#[test]
fn wide_stats_percentage_intermediates_do_not_overflow_or_wrap() {
    assert_eq!(multiply_percent(i64::MAX, 100), i64::MAX);
    assert_eq!(add_percent(i64::MAX / 2, 100), i64::MAX - 1);
    assert_eq!(add_percent(i64::MAX, 100), i64::MAX);
    assert_eq!(java_add_percent(i64::MAX, 50), i64::MAX);
    assert_eq!(java_equipment_base(i64::MAX, 10), i64::MAX);
}

#[test]
fn wide_stats_recovery_restores_more_than_two_billion_per_tick() {
    let rates = PointRecoveryRates {
        hp: 4_000_000_000,
        mp: 5_000_000_000,
    };
    assert_eq!(
        rates.recover_vitals(1_000_000_000, 1_000_000_000, 10_000_000_000, 10_000_000_000),
        (5_000_000_000, 6_000_000_000)
    );
    assert_eq!(
        rates.recover_vitals(0, 0, 10_000_000_000, 10_000_000_000),
        (0, 0)
    );
}

#[test]
fn wide_stats_recovery_saturates_at_maximum_vitals() {
    let rates = PointRecoveryRates {
        hp: i64::MAX,
        mp: i64::MAX,
    };
    assert_eq!(
        rates.recover_vitals(i64::MAX - 10, i64::MAX - 10, i64::MAX, i64::MAX),
        (i64::MAX, i64::MAX)
    );
}

#[test]
fn wide_stats_recovery_percentage_rates_can_exceed_two_billion() {
    let mut state = PointCalculationState::default();
    state.refresh_recovery_rates(DerivedPlayerStats {
        max_hp: 500_000_000_000,
        max_mp: 600_000_000_000,
        attack: 0,
        defense: 0,
        critical: 0,
    });
    assert_eq!(
        state.recovery_rates(),
        PointRecoveryRates {
            hp: 5_000_000_000,
            mp: 6_000_000_000
        }
    );
}

#[test]
fn wide_stats_normal_critical_and_teleport_damage_exceed_two_billion() {
    assert_eq!(
        calculate_java_damage(3_000_000_000, 100, false, 0),
        Ok(3_000_000_000)
    );
    assert_eq!(
        calculate_java_damage(3_000_000_000, 100, true, 0),
        Ok(6_000_000_000)
    );
    assert_eq!(
        calculate_java_teleport_base_damage(10_000_000_000, 0),
        Ok(9_500_000_000)
    );
    assert_eq!(
        calculate_java_teleport_damage(3_000_000_000, 0, 0, false),
        Ok(5_700_000_001)
    );
    assert_eq!(
        apply_java_damage_variance(5_000_000_000, 0, true),
        Ok(5_000_000_001)
    );
}
