use super::*;
use nro_data::{PowerLimitTemplate, SkillLevel, SkillTemplate};
use nro_domain::{AccountId, Gender, PetSnapshot, PointCalculationState};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use std::sync::OnceLock;

#[test]
fn prepared_pet_progression_is_transactional_and_matches_owner_application() {
    for power in [2_000, 150_000_000, 1_500_000_000, 20_000_000_000] {
        for potential in [0, 1, 1_000_000_000] {
            let original = player(power, potential);
            for seed in [0, 42, 55, u64::MAX] {
                let prepared =
                    prepare_pet_progression(catalog(), original.pet.as_ref().unwrap(), seed)
                        .unwrap();
                let mut applied = original.clone();
                let outcome =
                    advance_pet_progression(catalog(), &mut applied, 2_000, seed).unwrap();
                match prepared {
                    Some(prepared) => {
                        assert_eq!(prepared.outcome, outcome);
                        let mut expected = original.clone();
                        expected.pet = Some(prepared.pet);
                        expected.refresh_derived_vitals_at(2_000);
                        assert_eq!(applied, expected);
                    }
                    None => {
                        assert!(!outcome.changed());
                        assert_eq!(applied, original);
                    }
                }
            }
        }
    }
    let original = player(150_000_000, 1_000_000);
    let pet = original.pet.as_ref().unwrap();
    let before = pet.clone();
    assert!(prepare_pet_progression(&GameCatalog::default(), pet, 42).is_err());
    assert_eq!(*pet, before);
}

fn catalog() -> &'static GameCatalog {
    static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut catalog = GameCatalog::default();
        catalog.power_limits.push(PowerLimitTemplate {
            id: 0,
            power: 40_000_000_000,
            hp: 1_000_000,
            mp: 1_000_000,
            damage: 100_000,
            defense: 1_000,
            critical: 10,
        });
        for template_id in 0..20 {
            catalog.skills.insert(
                (0, SkillTemplateId(template_id)),
                SkillTemplate {
                    class_id: 0,
                    id: SkillTemplateId(template_id),
                    name: format!("Pet skill {template_id}"),
                    max_point: 7,
                    mana_use_type: 0,
                    skill_type: 1,
                    icon_id: template_id,
                    damage_info: String::new(),
                    slot: template_id,
                    levels: (1..=7)
                        .map(|point| SkillLevel {
                            skill_id: template_id * 7 + i16::from(point),
                            point,
                            power_required: 0,
                            mana_use: 1,
                            cooldown_ms: 1_000,
                            dx: 40,
                            dy: 40,
                            max_fight: 1,
                            damage: 100,
                            price: 0,
                            more_info: String::new(),
                        })
                        .collect(),
                },
            );
        }
        catalog
    })
}

fn player(power: i64, potential: i64) -> PlayerSnapshot {
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(987),
            name: "petpoints".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(987)).unwrap().unwrap();
    let mut skills = vec![LearnedSkill {
        template_id: SkillTemplateId(0),
        point: 1,
        last_used_at_ms: 17,
        current_level: 2,
    }];
    skills.resize_with(4, || LearnedSkill {
        template_id: SkillTemplateId(-1),
        point: 0,
        last_used_at_ms: 0,
        current_level: 0,
    });
    player.pet = Some(PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "Disciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(PetStatus::Protect),
        limit_power: 0,
        power,
        potential,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 1_000,
        base_mp: 1_000,
        base_damage: 100,
        base_defense: 7,
        base_critical: 2,
        point_state: PointCalculationState::default(),
        hp: 800,
        mp: 700,
        equipment: Vec::new(),
        equipment_capacity: 0,
        equipment_slot_created_at_ms: Vec::new(),
        skills,
    });
    player.refresh_derived_vitals_at(1_000);
    player
}

#[test]
fn pet_progression_spends_potential_in_twenty_batched_rounds_without_defense_or_critical() {
    let mut player = player(2_000, 1_000_000_000);
    let before = player.pet.as_ref().unwrap().clone();
    let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert_eq!(PET_AUTO_STAT_ROUNDS, 20);
    assert_eq!(outcome.stat_upgrades, 20);
    assert_eq!(outcome.skills_unlocked, 0);
    assert_eq!(outcome.potential_spent, before.potential - pet.potential);
    assert!(outcome.potential_spent > 0);
    assert!(pet.base_hp > before.base_hp);
    assert!(pet.base_mp > before.base_mp);
    assert!(pet.base_damage > before.base_damage);
    assert_eq!(pet.base_defense, before.base_defense);
    assert_eq!(pet.base_critical, before.base_critical);
    assert_eq!((pet.hp, pet.mp), (before.hp, before.mp));
    assert_eq!(pet.derived_stats().max_hp, pet.base_hp);
    assert_eq!(pet.derived_stats().max_mp, pet.base_mp);
    assert_eq!(pet.derived_stats().attack, pet.base_damage);
    let mut expected = before.clone();
    let mut random = RewardRng::new(42);
    for _ in 0..20 {
        assert_eq!(
            auto_increase_pet_points(catalog(), &mut expected, &mut random, 1),
            Ok(1)
        );
    }
    assert_eq!(
        (pet.base_hp, pet.base_mp, pet.base_damage, pet.potential),
        (
            expected.base_hp,
            expected.base_mp,
            expected.base_damage,
            expected.potential
        )
    );
}

#[test]
fn pet_progression_buys_affordable_points_instead_of_stalling_on_a_large_random_batch() {
    let mut player = player(2_000, 2_000);
    let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert_eq!(outcome.stat_upgrades, 1);
    assert_eq!(pet.potential, 0);
    assert_eq!(pet.base_hp + pet.base_mp, 2_020);
    assert_eq!(pet.base_damage, 100);
    let before = player.clone();
    assert!(
        !advance_pet_progression(catalog(), &mut player, 3_000, 43)
            .unwrap()
            .changed()
    );
    assert_eq!(player, before);
    player.pet.as_mut().unwrap().potential = 1;
    let before = player.clone();
    assert!(
        !advance_pet_progression(catalog(), &mut player, 4_000, 44)
            .unwrap()
            .changed()
    );
    assert_eq!(player, before);
}

#[test]
fn pet_progression_obeys_caps_and_falls_back_to_another_trainable_stat() {
    let mut catalog = catalog().clone();
    let mut player = player(2_000, 1_000_000_000);
    catalog.power_limits[0].hp = 1_000;
    catalog.power_limits[0].mp = 1_000;
    catalog.power_limits[0].damage = 110;
    let outcome = advance_pet_progression(&catalog, &mut player, 2_000, 42).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert!(outcome.stat_upgrades > 0);
    assert_eq!(
        (pet.base_hp, pet.base_mp, pet.base_damage),
        (1_000, 1_000, 110)
    );
    assert_eq!(pet.potential, 1_000_000_000 - (100..110).sum::<i64>() * 100);
    let before = player.clone();
    assert!(
        !advance_pet_progression(&catalog, &mut player, 3_000, 43)
            .unwrap()
            .changed()
    );
    assert_eq!(player, before);
}

#[test]
fn pet_progression_does_not_train_fused_pets() {
    let mut player = player(2_000, 1_000_000_000);
    let pet = player.pet.as_mut().unwrap();
    pet.status = i8::from(PetStatus::Fusion);
    pet.fusion_type = 1;
    let before = player.clone();
    assert!(
        !advance_pet_progression(catalog(), &mut player, 2_000, 42)
            .unwrap()
            .changed()
    );
    assert_eq!(player, before);
}

#[test]
fn pet_progression_unlocks_skills_at_exact_power_thresholds_and_catches_up_old_pets() {
    for (power, unlocked) in [
        (149_999_999, 0),
        (150_000_000, 1),
        (1_499_999_999, 1),
        (1_500_000_000, 2),
        (19_999_999_999, 2),
        (20_000_000_000, 3),
        (40_000_000_000, 3),
    ] {
        let mut player = player(power, 0);
        let original = player.pet.as_ref().unwrap().skills[0].clone();
        let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
        assert_eq!(outcome.skills_unlocked, unlocked, "power {power}");
        let skills = &player.pet.as_ref().unwrap().skills;
        assert_eq!(skills[0], original);
        let choices: [&[i16]; 3] = [&[1, 3, 5], &[6, 8, 9], &[13, 12, 19]];
        for slot in 1..=unlocked {
            assert!(choices[slot - 1].contains(&skills[slot].template_id.0));
            assert_eq!(skills[slot].point, 1);
            assert!(
                catalog()
                    .skill_level_any_class(skills[slot].template_id, 1)
                    .is_some()
            );
        }
        let before = player.clone();
        assert!(
            !advance_pet_progression(catalog(), &mut player, 3_000, 777)
                .unwrap()
                .changed()
        );
        assert_eq!(player, before);
    }
}

#[test]
fn pet_progression_preserves_existing_skills_and_handles_short_persisted_skill_vectors() {
    let mut player = player(20_000_000_000, 0);
    let pet = player.pet.as_mut().unwrap();
    pet.skills.truncate(1);
    let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
    assert_eq!(outcome.skills_unlocked, 3);
    let pet = player.pet.as_mut().unwrap();
    pet.skills[1].point = 7;
    pet.skills[1].last_used_at_ms = 345;
    pet.skills[1].current_level = 5;
    pet.skills[2].point = 0;
    let kept = [
        pet.skills[0].clone(),
        pet.skills[1].clone(),
        pet.skills[3].clone(),
    ];
    assert_eq!(
        advance_pet_progression(catalog(), &mut player, 3_000, 55)
            .unwrap()
            .skills_unlocked,
        1
    );
    let skills = &player.pet.as_ref().unwrap().skills;
    assert_eq!(
        [skills[0].clone(), skills[1].clone(), skills[3].clone()],
        kept
    );
}

#[test]
fn pet_progression_unlocks_all_java_skill_choices_and_rolls_back_missing_catalog_data() {
    let mut seen = [
        std::collections::HashSet::new(),
        std::collections::HashSet::new(),
        std::collections::HashSet::new(),
    ];
    for seed in 0..200 {
        let mut player = player(20_000_000_000, 0);
        advance_pet_progression(catalog(), &mut player, 2_000, seed).unwrap();
        for (index, seen) in seen.iter_mut().enumerate() {
            seen.insert(player.pet.as_ref().unwrap().skills[index + 1].template_id.0);
        }
    }
    assert_eq!(seen.map(|set| set.len()), [3, 3, 3]);
    let mut player = player(150_000_000, 1_000_000);
    let before = player.clone();
    assert!(advance_pet_progression(&GameCatalog::default(), &mut player, 2_000, 42).is_err());
    assert_eq!(player, before);
}

#[test]
fn pet_progression_repairs_empty_skills_and_catches_up_only_earned_slots() {
    for (power, unlocked) in [
        (2_000, 1),
        (149_999_999, 1),
        (150_000_000, 2),
        (1_499_999_999, 2),
        (1_500_000_000, 3),
        (19_999_999_999, 3),
        (20_000_000_000, 4),
        (37_712_717_170, 4),
        (40_000_000_000, 4),
    ] {
        let mut player = player(power, 0);
        player.pet.as_mut().unwrap().skills.clear();
        let mut expected = player.clone();
        let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
        assert_eq!(outcome.skills_unlocked, unlocked, "power {power}");
        assert_eq!(outcome.stat_upgrades, 0);
        assert_eq!(outcome.potential_spent, 0);
        let skills = &player.pet.as_ref().unwrap().skills;
        assert_eq!(skills.len(), 4);
        assert!([0, 2].contains(&skills[0].template_id.0));
        for (slot, skill) in skills.iter().enumerate() {
            assert_eq!(skill.point, u8::from(slot < unlocked));
            if slot < unlocked {
                assert!(
                    catalog()
                        .skill_level_any_class(skill.template_id, skill.point)
                        .is_some()
                );
            } else {
                assert_eq!(skill.template_id, SkillTemplateId(-1));
            }
        }
        expected.pet.as_mut().unwrap().skills = skills.clone();
        assert_eq!(
            player, expected,
            "repair must not change power, stats or inventory"
        );
        let repaired = player.clone();
        assert!(
            !advance_pet_progression(catalog(), &mut player, 3_000, 777)
                .unwrap()
                .changed()
        );
        assert_eq!(player, repaired);
    }
}

#[test]
fn pet_progression_restores_locked_starter_without_rerolling_earned_skills() {
    for template_id in [-1, 0, 2, 4] {
        let mut player = player(40_000_000_000, 0);
        let pet = player.pet.as_mut().unwrap();
        pet.skills[0].template_id = SkillTemplateId(template_id);
        pet.skills[0].point = 0;
        pet.skills[2] = LearnedSkill {
            template_id: SkillTemplateId(9),
            point: 7,
            last_used_at_ms: 789,
            current_level: 6,
        };
        let existing = pet.skills[2].clone();
        let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
        let skills = &player.pet.as_ref().unwrap().skills;
        assert_eq!(outcome.skills_unlocked, 3);
        assert_eq!(skills[0].point, 1);
        if template_id >= 0 {
            assert_eq!(skills[0].template_id, SkillTemplateId(template_id));
        }
        assert_eq!(skills[2], existing);
    }
}

#[test]
fn pet_progression_repairs_invalid_negative_starter_even_with_positive_point() {
    let mut player = player(40_000_000_000, 0);
    player.pet.as_mut().unwrap().skills[0].template_id = SkillTemplateId(-1);
    assert_eq!(
        advance_pet_progression(catalog(), &mut player, 2_000, 42)
            .unwrap()
            .skills_unlocked,
        4
    );
    assert!(
        player
            .pet
            .as_ref()
            .unwrap()
            .skills
            .iter()
            .all(|skill| skill.point == 1 && skill.template_id.0 >= 0)
    );
}

#[test]
fn pet_progression_missing_starter_supports_each_pet_creation_skill_pool() {
    for (type_pet, expected) in [
        (0, vec![0, 2]),
        (1, vec![0, 2, 4]),
        (11, vec![0, 2, 4, 9, 17]),
    ] {
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..100 {
            let mut player = player(2_000, 0);
            let pet = player.pet.as_mut().unwrap();
            pet.type_pet = type_pet;
            pet.skills.clear();
            advance_pet_progression(catalog(), &mut player, 2_000, seed).unwrap();
            seen.insert(player.pet.as_ref().unwrap().skills[0].template_id.0);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), expected);
    }
}

#[test]
fn pet_progression_admin_starter_repair_keeps_combo_and_kaioken_and_learned_skills() {
    for template_id in [0, 2, 4, 9, 17] {
        let mut player = player(2_000, 0);
        let pet = player.pet.as_mut().unwrap();
        pet.type_pet = 11;
        pet.skills[0].template_id = SkillTemplateId(template_id);
        pet.skills[0].point = 0;
        advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
        let starter = player.pet.as_ref().unwrap().skills[0].clone();
        assert_eq!(starter.template_id, SkillTemplateId(template_id));
        assert_eq!(starter.point, 1);
        assert_eq!(starter.last_used_at_ms, 0);
        advance_pet_progression(catalog(), &mut player, 2_000, 99).unwrap();
        assert_eq!(player.pet.as_ref().unwrap().skills[0], starter);
    }
}

#[test]
fn pet_progression_starter_repair_is_atomic_with_later_unlocks_and_stat_training() {
    for missing in ["starter", "later", "stats"] {
        let mut catalog = catalog().clone();
        match missing {
            "starter" => catalog
                .skills
                .retain(|(_, template), _| ![0, 2].contains(&template.0)),
            "later" => catalog
                .skills
                .retain(|(_, template), _| ![1, 3, 5].contains(&template.0)),
            _ => catalog.power_limits.clear(),
        }
        let mut player = player(40_000_000_000, 1_000_000);
        player.pet.as_mut().unwrap().skills.clear();
        let before = player.clone();
        assert!(
            advance_pet_progression(&catalog, &mut player, 2_000, 42).is_err(),
            "missing {missing}"
        );
        assert_eq!(player, before, "missing {missing}");
    }
}

#[test]
fn pet_progression_repairs_missing_starter_while_fused_without_spending_potential() {
    let mut player = player(40_000_000_000, 1_000_000);
    let pet = player.pet.as_mut().unwrap();
    pet.status = i8::from(PetStatus::Fusion);
    pet.fusion_type = 1;
    pet.skills.clear();
    let outcome = advance_pet_progression(catalog(), &mut player, 2_000, 42).unwrap();
    assert_eq!(outcome.skills_unlocked, 4);
    assert_eq!(outcome.stat_upgrades, 0);
    assert_eq!(player.pet.as_ref().unwrap().potential, 1_000_000);
}
