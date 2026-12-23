use super::*;
use nro_domain::{ManaUseType, SkillSpec};

fn ginyu_force_spawn_test_world(map_id: MapId, companions_allow_map: bool) -> (World, ZoneKey) {
    let mut world = World::new();
    for zone_map in [MapId(0), MapId(1)] {
        world.add_zone(Zone::new(zone_map, ZoneId(0))).unwrap();
    }
    for boss_id in [-27, -26, -25, -24, -23] {
        let mut definition = WorldBossDefinition {
            id: boss_id,
            canonical_id: Some(boss_id),
            notify_disabled: false,
            zone_01_spawn_disabled: false,
            phases: vec![WorldBossPhase {
                name: format!("Ginyu {boss_id}"),
                gender: 2,
                head: 180,
                body: 181,
                leg: 182,
                flag_bag: -1,
                aura: -1,
                effect_front: -1,
                flag: 0,
                attack: 0,
                max_hp: 10,
                max_mp: 100,
                defense: 0,
                map_id: MapId(0),
                candidate_map_ids: Vec::new(),
                respawn_delay_ms: 0,
                lifetime_ms: Some(10_000),
                skill_id: -1,
                attack_cooldown_ms: 1_000,
                skills: Vec::new(),
                start_chat: Vec::new(),
                middle_chat: Vec::new(),
                end_chat: Vec::new(),
                appear_type: WorldBossAppearType::Default,
                companion_ids: Vec::new(),
            }],
        };
        let phase = &mut definition.phases[0];
        phase.candidate_map_ids = if boss_id == -27 || companions_allow_map {
            vec![MapId(0), MapId(1)]
        } else {
            vec![MapId(0)]
        };
        if boss_id == -27 {
            phase.companion_ids = vec![-25, -26, -24, -23];
            phase.respawn_delay_ms = 1_000;
        } else {
            phase.appear_type = WorldBossAppearType::AppearWithAnother;
        }
        world
            .execute(WorldCommand::RegisterBoss { definition })
            .unwrap();
    }
    let response = world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -27,
            map_id,
            preferred_zone: Some(ZoneId(0)),
            position: Some(Position::default()),
        })
        .unwrap();
    (world, response.location.unwrap())
}

fn assert_ginyu_force_initial_turns(world: &World, key: ZoneKey) {
    let bosses = &world.zones[&key].bosses;
    assert_eq!(bosses.len(), 5);
    for boss_id in [-27, -26, -25, -24, -23] {
        let boss = &bosses[&boss_id];
        assert!(boss.alive, "boss {boss_id}");
        assert_eq!(boss.zone, key);
        assert_eq!(boss.phase().map_id, key.map_id);
        assert_eq!(boss.hp, boss.max_hp);
        assert_eq!(
            boss.state,
            if boss_id == -23 {
                BossState::Active
            } else {
                BossState::Waiting
            },
            "boss {boss_id}"
        );
    }
}

#[test]
fn ginyu_force_companions_follow_leader_to_candidate_map() {
    let (world, key) = ginyu_force_spawn_test_world(MapId(1), true);
    assert_ginyu_force_initial_turns(&world, key);
}

#[test]
fn ginyu_force_companions_reject_unlisted_map() {
    let (world, key) = ginyu_force_spawn_test_world(MapId(1), false);
    assert_eq!(world.boss_count(), 1);
    assert_eq!(world.boss_location_of(-27), Some(key));
    for boss_id in [-26, -25, -24, -23] {
        assert!(!world.is_boss_spawned(boss_id));
    }
}

#[test]
fn ginyu_force_respawn_restores_team_and_turn_order_for_two_rounds() {
    let (mut world, key) = ginyu_force_spawn_test_world(MapId(0), true);
    let mut attacker = WorldPlayer::new(
        PlayerId(1),
        Position { x: -60, y: 0 },
        CombatStats {
            hp: 100_000,
            max_hp: 100_000,
            mp: 100,
            max_mp: 100,
            attack: 50_000,
            defense: 0,
            critical_percent: 0,
        },
    );
    attacker.learn_skill(ActiveSkill::new(
        SkillSpec {
            template_id: SkillTemplateId(0),
            skill_id: 0,
            point: 1,
            skill_type: 1,
            damage_percent: 100,
            mana_use: 1,
            mana_use_type: ManaUseType::Fixed,
            cooldown_ms: 500,
        },
        None,
    ));
    attacker.selected_skill = Some(SkillTemplateId(0));
    attacker.targeting.pk_type = PK_ALL;
    world
        .execute(WorldCommand::Join {
            player: attacker,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();

    for _round in 0..2 {
        assert_ginyu_force_initial_turns(&world, key);
        assert!(matches!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(-27),
            }),
            Err(WorldError::BossWaitingTurn)
        ));
        for boss_id in [-23, -24, -25, -26, -27] {
            world.advance_time(Duration::from_millis(500));
            world
                .execute(WorldCommand::AttackPlayer {
                    attacker_id: PlayerId(1),
                    target_id: PlayerId(i64::from(boss_id)),
                })
                .unwrap();
            assert!(!world.zones[&key].bosses[&boss_id].alive);
        }
        for boss_id in [-26, -25, -24, -23] {
            assert!(!world.is_boss_spawned(boss_id));
        }
        world.advance_time(Duration::from_millis(999));
        assert!(!world.zones[&key].bosses[&-27].alive);
        world.advance_time(Duration::from_millis(1));
    }
    assert_ginyu_force_initial_turns(&world, key);
}

#[test]
fn ginyu_force_lifetime_respawn_restores_team_on_candidate_map() {
    let (mut world, key) = ginyu_force_spawn_test_world(MapId(1), true);
    assert_ginyu_force_initial_turns(&world, key);
    world.advance_time(Duration::from_millis(10_000));
    assert!(!world.zones[&key].bosses[&-27].alive);
    for boss_id in [-26, -25, -24, -23] {
        assert!(!world.is_boss_spawned(boss_id));
    }
    world.advance_time(Duration::from_millis(1_000));
    assert_ginyu_force_initial_turns(&world, key);
}

#[test]
fn custom_standalone_boss_ids_never_collide_with_ginyu_or_android_roles() {
    // Custom roaming bosses at <= -4_000_000 (Mabu, Vuong Lam, Ly Mo Uyen, Luffy)
    // must never be classified as Ginyu Force / Android turn-locked squad bosses.
    for custom_id in [-4_000_022, -4_000_023, -4_000_024, -4_000_025, -4_000_026, -4_000_030] {
        assert_eq!(boss_ginyu_role(custom_id), None, "boss {custom_id}");
        assert_eq!(boss_android_role(custom_id), None, "boss {custom_id}");
    }
    // Real legacy multi-instance copies still match their squad roles.
    assert_eq!(boss_ginyu_role(-100_023), Some(GinyuRole::So4));
    assert_eq!(boss_ginyu_role(-400_024), Some(GinyuRole::So3));
    assert_eq!(boss_android_role(-100_030), Some(AndroidRole::Android19));
}
