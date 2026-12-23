#[test]
fn java_intrinsic_damage_bonuses_target_only_their_original_skills() {
    for (intrinsic_id, skill_id) in [(1, 0), (2, 1), (8, 2), (9, 3), (13, 17), (16, 4), (17, 5)] {
        let mut player = fighter(1, 100);
        player.technique.intrinsic = nro_domain::IntrinsicBonuses {
            id: intrinsic_id,
            param1: 25,
        };
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(skill_id), 100, false, 0),
            125
        );
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(9), 100, false, 0),
            100
        );
    }
    let mut player = fighter(1, 100);
    player.technique.intrinsic = nro_domain::IntrinsicBonuses { id: 18, param1: 20 };
    player.monkey_until_ms = Some(10_000);
    assert_eq!(
        apply_outgoing_technique_damage(&player, SkillTemplateId(4), 100, false, 5_000),
        120
    );
    assert_eq!(
        apply_outgoing_technique_damage(&player, SkillTemplateId(4), 100, false, 10_001),
        100
    );
    assert_eq!(
        apply_outgoing_technique_damage(&player, SkillTemplateId(11), 100, false, 5_000),
        100
    );
}

#[test]
fn java_intrinsic_cooldown_reduction_is_enforced_by_the_world() {
    for (intrinsic_id, skill_id) in [
        (3, 6),
        (4, 10),
        (5, 19),
        (10, 7),
        (11, 11),
        (12, 12),
        (15, 19),
        (19, 14),
        (20, 19),
        (21, 21),
    ] {
        let mut player = fighter(1, 100);
        player.technique.intrinsic = nro_domain::IntrinsicBonuses {
            id: intrinsic_id,
            param1: 25,
        };
        let mut skill = player.skills[&SkillTemplateId(0)].clone();
        skill.spec.template_id = SkillTemplateId(skill_id);
        skill.spec.cooldown_ms = 1_000;
        skill.last_used_at_ms = Some(1_000);
        assert!(matches!(
            ensure_player_skill_ready(&player, &skill, 1_699),
            Err(CombatError::Cooldown { .. })
        ));
        assert!(ensure_player_skill_ready(&player, &skill, 1_700).is_ok());
        player.technique.intrinsic.id = 0;
        assert!(matches!(
            ensure_player_skill_ready(&player, &skill, 1_700),
            Err(CombatError::Cooldown { .. })
        ));
    }
}

#[test]
fn java_intrinsic_support_bonus_survives_support_skills_and_is_consumed_once() {
    for (intrinsic_id, skill_id) in [(6, 20), (7, 22), (14, 18), (22, 23)] {
        let mut player = fighter(1, 100);
        player.technique.intrinsic = nro_domain::IntrinsicBonuses {
            id: intrinsic_id,
            param1: 100,
        };
        let mut skill = player.skills[&SkillTemplateId(0)].clone();
        skill.spec.template_id = SkillTemplateId(skill_id);
        player.learn_skill(skill);
        player
            .commit_skill_use(SkillTemplateId(skill_id), 1_000, 0)
            .unwrap();
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(0), 100, false, 1_001),
            200
        );
        assert!(
            player
                .commit_skill_use(SkillTemplateId(0), 1_002, -1)
                .is_err()
        );
        assert_eq!(player.next_intrinsic_attack_percent, 100);
        player
            .commit_skill_use(SkillTemplateId(0), 1_003, 0)
            .unwrap();
        assert_eq!(
            apply_outgoing_technique_damage(&player, SkillTemplateId(0), 100, false, 1_004),
            100
        );
    }
}

#[test]
fn java_intrinsic_next_attack_bonus_applies_to_self_destruct_before_it_is_consumed() {
    let bomb_damage = |bonus| {
        let (mut world, key) = broly_recovery_world(-28, false);
        let zone = world.zones.get_mut(&key).unwrap();
        let player = zone.players.get_mut(&PlayerId(1)).unwrap();
        let mut skill = player.skills[&SkillTemplateId(0)].clone();
        skill.spec.template_id = SkillTemplateId(14);
        skill.spec.skill_type = 3;
        player.learn_skill(skill);
        player.next_intrinsic_attack_percent = bonus;
        let boss = zone.bosses.get_mut(&-28).unwrap();
        boss.hp = 1_000_000;
        boss.max_hp = 1_000_000;
        world
            .execute_skill_not_focus(PlayerId(1), SkillTemplateId(14), 0, None, None)
            .unwrap();
        world.now_ms = 2_000;
        let response = world
            .execute_skill_not_focus(PlayerId(1), SkillTemplateId(14), 0, None, None)
            .unwrap();
        assert_eq!(
            world.zones[&key].players[&PlayerId(1)].next_intrinsic_attack_percent,
            0
        );
        response
            .updates
            .into_iter()
            .find_map(|update| match update.event {
                WorldEvent::BossDamaged { damage, .. } => Some(damage),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(bomb_damage(100), bomb_damage(0) * 2);
}

#[test]
fn java_low_hp_intrinsic_guarantees_critical_at_the_rolled_threshold() {
    let mut player = fighter(1, 100);
    player.technique.intrinsic = nro_domain::IntrinsicBonuses { id: 25, param1: 35 };
    player.combat.hp = 35;
    assert!(player_attack_critical(&player, 0, 1, 2));
    player.combat.hp = 36;
    assert!(!player_attack_critical(&player, 0, 1, 2));
}

fn broly_recovery_world(boss_id: i32, reflected: bool) -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
    let mut player = fighter(1, 100);
    player.combat.hp = 100_000;
    player.combat.max_hp = 100_000;
    player.technique.reflect_damage_percent = if reflected { 1_000 } else { 0 };
    world
        .execute(WorldCommand::Join {
            player,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    let mut definition = boss_definition(boss_id);
    definition.phases.truncate(1);
    let phase = &mut definition.phases[0];
    phase.max_hp = 100_000;
    phase.attack = 1_000;
    phase.start_chat.clear();
    phase.middle_chat.clear();
    phase.skills.clear();
    world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    world
        .execute(WorldCommand::SpawnBoss {
            boss_id,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
            position: Some(Position::default()),
        })
        .unwrap();
    let boss = world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&boss_id)
        .unwrap();
    boss.max_hp = 100_000;
    boss.hp = 50_000;
    (world, key)
}

#[test]
fn broly_reflected_damage_triggers_the_same_heal_and_vitals_as_direct_damage() {
    for boss_id in [-1, -2, -100_001, -100_002] {
        let (mut world, key) = broly_recovery_world(boss_id, true);
        let now_ms = (8_000..9_000)
            .find(|now| deterministic_percent(*now, i64::from(boss_id), 0, 4))
            .unwrap();
        let updates = world.advance_time(Duration::from_millis(now_ms));
        assert!(updates.iter().any(|update| matches!(update.event,
            WorldEvent::BossDamageReflected { boss_id: id, damage, .. } if id == boss_id && damage > 0)), "boss {boss_id}: {updates:?}");
        let boss = &world.zones[&key].bosses[&boss_id];
        assert!(boss.hp > 50_000);
        assert!(boss.max_hp > 100_000);
        assert!(updates.iter().any(|update| matches!(update.event,
            WorldEvent::BossVitalsChanged { boss_id: id, hp, max_hp, .. }
                if id == boss_id && hp == boss.hp && max_hp == boss.max_hp)));
    }
}

#[test]
fn broly_direct_damage_uses_the_shared_recovery_handler() {
    let (mut world, key) = broly_recovery_world(-1, false);
    world.now_ms = (8_000..9_000)
        .find(|now| deterministic_percent(*now, -1, 0, 4))
        .unwrap();
    let response = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(-1),
        })
        .unwrap();
    let boss = &world.zones[&key].bosses[&-1];
    assert!(boss.hp > 50_000);
    assert!(response.updates.iter().any(|update| matches!(update.event,
        WorldEvent::BossVitalsChanged { boss_id: -1, hp, .. } if hp == boss.hp)));
}

#[test]
fn broly_recovery_does_not_trigger_on_zero_damage_or_resurrect_a_dead_boss() {
    let (mut world, key) = broly_recovery_world(-1, false);
    let boss = world
        .zones
        .get_mut(&key)
        .unwrap()
        .bosses
        .get_mut(&-1)
        .unwrap();
    let now_ms = (8_000..9_000)
        .find(|now| deterministic_percent(*now, -1, 0, 4))
        .unwrap();
    assert!(!boss.recover_broly_after_damage(0, now_ms));
    boss.hp = 0;
    assert!(!boss.recover_broly_after_damage(100, now_ms));
    boss.hp = 50_000;
    assert!(boss.recover_broly_after_damage(100, now_ms));
    assert!(!boss.recover_broly_after_damage(100, now_ms + 1));
}
