fn equipped_disciple(options: &[(i16, i32)], power: i64) -> PetSnapshot {
    PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "Disciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 1,
        limit_power: 0,
        power,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 100,
        base_mp: 100,
        base_damage: 10,
        base_defense: 1,
        base_critical: 1,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 100,
        mp: 100,
        equipment: vec![progression_item(options)],
        equipment_capacity: 1,
        equipment_slot_created_at_ms: vec![0],
        skills: Vec::new(),
    }
}

#[test]
fn pet_equipment_tnsm_option_101_increases_power_and_potential_at_40_billion() {
    let mut catalog = catalog();
    catalog.power_limits[0].power = 180_010_000_000;
    let mut normal = player();
    normal.pet = Some(equipped_disciple(&[], 40_000_000_000));
    let mut equipped = normal.clone();
    equipped.pet = Some(equipped_disciple(
        &[(95, 20), (96, 16), (101, 116)],
        40_000_000_000,
    ));
    let baseline = apply_pet_mob_progression(&catalog, &mut normal, source(), 1)
        .unwrap()
        .unwrap();
    let boosted = apply_pet_mob_progression(&catalog, &mut equipped, source(), 1)
        .unwrap()
        .unwrap();
    assert!(boosted.pet_amount > baseline.pet_amount * 2);
    assert_eq!(
        equipped.pet.as_ref().unwrap().power,
        40_000_000_000 + boosted.pet_amount
    );
    assert_eq!(equipped.pet.as_ref().unwrap().potential, boosted.pet_amount);
}

#[test]
fn pet_equipment_tnsm_still_grants_potential_at_power_limit() {
    let catalog = catalog();
    let mut master = player();
    let limit = catalog.power_limits[0].power;
    master.pet = Some(equipped_disciple(&[(101, 116)], limit));
    let outcome = apply_pet_mob_progression(&catalog, &mut master, source(), 1)
        .unwrap()
        .unwrap();
    assert!(outcome.pet_amount > 0);
    assert_eq!(master.pet.as_ref().unwrap().power, limit);
    assert_eq!(master.pet.as_ref().unwrap().potential, outcome.pet_amount);
    assert!(outcome.master_amount > 0);
}

#[test]
fn pet_equipment_tnsm_does_not_overshoot_power_limit() {
    let catalog = catalog();
    let mut master = player();
    let limit = catalog.power_limits[0].power;
    master.pet = Some(equipped_disciple(&[(101, 116)], limit - 1));
    let outcome = apply_pet_mob_progression(&catalog, &mut master, source(), 1)
        .unwrap()
        .unwrap();
    assert_eq!(master.pet.as_ref().unwrap().power, limit);
    assert_eq!(master.pet.as_ref().unwrap().potential, outcome.pet_amount);
}

#[test]
fn pet_equipment_tnsm_does_not_grant_progression_without_a_real_hit() {
    let mut master = player();
    master.pet = Some(equipped_disciple(&[(101, 116)], 1_000));
    let before = master.clone();
    let mut source = source();
    source.damage = 0;
    assert_eq!(
        apply_pet_mob_progression(&catalog(), &mut master, source, 1).unwrap(),
        None
    );
    assert_eq!(master, before);
}
