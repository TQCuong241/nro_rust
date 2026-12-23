#[test]
fn fusion_vital_contribution_changes_only_with_owner_calculation() {
    let mut player = recovery_phase_player("hidden", 0);
    let initial = player.derived_stats_at(0);
    assert_eq!((initial.max_hp, initial.max_mp), (1003, 1207));
    player.refresh_derived_vitals_at(0);
    let fused = player.derived_stats_at(0);
    assert_eq!((fused.max_hp, fused.max_mp), (1340, 1986));
    let cached_rates = player.point_recovery_rates();
    let pet = player.pet.as_mut().unwrap();
    pet.base_hp = 800;
    pet.base_mp = 900;
    pet.refresh_derived_vitals();
    assert_eq!(player.derived_stats_at(0), fused);
    assert_eq!(player.point_recovery_rates(), cached_rates);
    player.refresh_derived_vitals_at(0);
    let refreshed = player.derived_stats_at(0);
    assert_eq!((refreshed.max_hp, refreshed.max_mp), (1803, 2107));
    player.pet.as_mut().unwrap().fusion_type = 0;
    assert_eq!(player.derived_stats_at(0), refreshed);
    player.refresh_derived_vitals_at(0);
    assert_eq!(player.derived_stats_at(0), initial);
    player.pet.as_mut().unwrap().fusion_type = 2;
    assert_eq!(player.derived_stats_at(0), initial);
    player.point_state = PointCalculationState::default();
    assert_eq!(player.derived_stats_at(0), refreshed);
    player.pet.as_mut().unwrap().fusion_type = 0;
    assert_eq!(player.derived_stats_at(0), initial);
}
