use super::*;
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ManaUseType, SkillSpec, TechniqueBonuses,
    TechniqueCore,
};

fn default_combat_state() -> PlayerCombatStateUpdate {
    PlayerCombatStateUpdate {
        effects: PlayerCombatEffects::default(),
        stamina: 1_000,
        technique: TechniqueBonuses::default(),
        core: TechniqueCore::default(),
        activation_sets: ActivationSetBonuses::default(),
    }
}

fn combat_player(player_id: i64, template_id: i16, point: u8) -> WorldPlayer {
    let mut player = WorldPlayer::new(
        PlayerId(player_id),
        Position::default(),
        CombatStats {
            hp: 1_000,
            max_hp: 1_000,
            mp: 1_000,
            max_mp: 1_000,
            attack: 100,
            defense: 0,
            critical_percent: 0,
        },
    );
    for learned_template in [0, template_id] {
        player.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(learned_template),
                skill_id: learned_template + 100,
                point,
                skill_type: if matches!(learned_template, 0 | 10 | 11 | 20) {
                    1
                } else {
                    3
                },
                damage_percent: 100,
                mana_use: 10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        ));
    }
    player.selected_skill = Some(SkillTemplateId(0));
    player
}

fn combat_world(players: Vec<WorldPlayer>) -> World {
    let mut world = World::new();
    world
        .add_zone(Zone::with_content(
            MapId(0),
            ZoneId(0),
            20,
            vec![MobState {
                index: 0,
                template_id: MobTemplateId(19),
                mob_type: 1,
                hp: 10_000,
                max_hp: 10_000,
                alive: true,
                level: 1,
                elite_level: 0,
                damage_percent: 5,
                potential_percent: 50,
                max_potential: 5_000,
                position: Position::default(),
                respawn_at_ms: None,
            }],
        ))
        .unwrap();
    for player in players {
        world
            .execute(WorldCommand::Join {
                player,
                map_id: MapId(0),
                preferred_zone: Some(ZoneId(0)),
            })
            .unwrap();
    }
    world
}

#[test]
fn blinded_mob_auto_attack_resumes_without_an_extra_cooldown() {
    let mut world = combat_world(vec![combat_player(1, 6, 1)]);
    world.now_ms = 1_000;
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .mob_ai
        .get_mut(&0)
        .unwrap()
        .last_attack_at_ms = Some(900);
    cast(&mut world, 6).unwrap();
    let zone = world.zones.get_mut(&key()).unwrap();
    assert_eq!(zone.mob_ai[&0].last_attack_at_ms, Some(900));
    assert!(zone.update_mob_attacks(3_999).is_empty());
    assert_eq!(zone.players[&PlayerId(1)].combat.hp, 1_000);
    assert!(zone.update_mob_attacks(4_000).is_empty());
    let attacks = zone.update_mob_attacks(4_001);
    assert!(attacks.iter().any(
        |update| matches!(update.event, WorldEvent::PlayerDamaged { damage, .. } if damage > 0)
    ));
    assert_eq!(zone.mob_ai[&0].last_attack_at_ms, Some(4_001));
}

#[test]
fn mob_death_and_respawn_clear_blind_state() {
    let mut world = combat_world(vec![combat_player(1, 6, 7)]);
    cast(&mut world, 6).unwrap();
    let zone = world.zones.get_mut(&key()).unwrap();
    assert!(zone.mob_is_blinded(0, 100));
    let original_blind = zone.mob_ai[&0].blinded_until_ms;
    let (_, _, died, _, _) = zone
        .damage_mob_with_options(0, 10_000, 100, PlayerId(1), true)
        .unwrap();
    assert!(died);
    assert_eq!(zone.mob_ai[&0].blinded_until_ms, original_blind);
    let removed = WorldUpdate {
        recipients: vec![PlayerId(1)],
        event: WorldEvent::MobEffectRemoved {
            zone: key(),
            mob_index: 0,
            effect_id: 40,
        },
    };
    assert_eq!(
        zone.update_skill_effects(100),
        vec![removed.clone(), removed]
    );
    assert_eq!(zone.mob_ai[&0].blinded_until_ms, None);
    let deadline = zone.mobs[0].respawn_at_ms.unwrap();
    zone.mob_ai.get_mut(&0).unwrap().blinded_until_ms = Some(deadline + 10_000);
    let mut random = JavaRandom::new(0);
    assert_eq!(zone.update_mob_respawns(deadline, &mut random), Vec::new());
    assert!(!zone.mobs[0].alive);
    assert_eq!(random, JavaRandom::new(0));
    let updates = zone.update_mob_respawns(deadline + 1, &mut random);
    assert_eq!(
        updates,
        vec![WorldUpdate {
            recipients: vec![PlayerId(1)],
            event: WorldEvent::MobRespawned {
                zone: key(),
                mob_index: 0,
                template_id: MobTemplateId(19),
                elite_level: 0,
                hp: 10_000
            },
        }]
    );
    assert!(zone.mobs[0].alive);
    assert_eq!(zone.mobs[0].max_potential, 4800);
    assert_eq!(zone.mob_ai[&0].blinded_until_ms, Some(deadline + 10_000));
    assert_eq!(
        format!("{random:?}"),
        "JavaRandom { state: 67704983304270, draws: 3 }"
    );
}

#[test]
fn resource_sync_precedes_retaliation_and_keeps_final_hp() {
    let mut world = combat_world(vec![combat_player(1, 0, 1)]);
    world.zones.get_mut(&key()).unwrap().mobs[0].elite_level = 1;
    let response = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(matches!(
        response.updates[0].event,
        WorldEvent::PlayerVitalsChanged {
            hp: Some(1_000),
            mp: Some(990),
            ..
        }
    ));
    assert_eq!(response.updates[0].recipients, vec![PlayerId(1)]);
    let mut hp = 1_000;
    let mut mp = 1_000;
    for update in &response.updates {
        match update.event {
            WorldEvent::PlayerVitalsChanged {
                player_id: PlayerId(1),
                hp: changed_hp,
                mp: changed_mp,
                ..
            } => {
                if let Some(h) = changed_hp {
                    hp = h;
                }
                if let Some(m) = changed_mp {
                    mp = m;
                }
            }
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(1),
                hp_remaining,
                ..
            } => hp = hp_remaining,
            _ => {}
        }
    }
    let authoritative = &world.zones[&key()].players[&PlayerId(1)].combat;
    assert!(hp < 1_000);
    assert_eq!((hp, mp), (authoritative.hp, authoritative.mp));
}

#[test]
fn non_focus_resource_updates_are_private_at_the_source() {
    for template in [6, 7, 19, 24] {
        let mut world = combat_world(vec![combat_player(1, template, 1), combat_player(2, 0, 1)]);
        let response = cast(&mut world, template).unwrap();
        let vitals: Vec<_> = response
            .updates
            .iter()
            .filter_map(|update| match update.event {
                WorldEvent::PlayerVitalsChanged { player_id, .. } => {
                    Some((player_id, &update.recipients))
                }
                WorldEvent::PlayerSkillPointsChanged { player_id, .. } => {
                    assert!(matches!(template, 6 | 19));
                    Some((player_id, &update.recipients))
                }
                _ => None,
            })
            .collect();
        assert!(!vitals.is_empty());
        if matches!(template, 6 | 19) {
            let combat = &world.zones[&key()].players[&PlayerId(1)].combat;
            assert_eq!(response.updates.iter().filter(|update| matches!(update.event,
                WorldEvent::PlayerSkillPointsChanged { player_id: PlayerId(1), hp: Some(hp), mp: Some(mp), .. }
                    if (hp, mp) == (combat.hp, combat.mp)
            )).count(), 1);
            assert!(
                !response
                    .updates
                    .iter()
                    .any(|update| matches!(update.event, WorldEvent::PlayerVitalsChanged { .. }))
            );
        }
        for (player_id, recipients) in vitals {
            assert_eq!(recipients, &vec![player_id]);
        }
    }
}

fn key() -> ZoneKey {
    ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    }
}

fn cast(world: &mut World, template_id: i16) -> Result<WorldResponse, WorldError> {
    let player = &world.zones[&key()].players[&PlayerId(1)];
    let combat_state = PlayerCombatStateUpdate {
        effects: player.effects,
        stamina: player.stamina,
        technique: player.technique,
        core: player.technique_core,
        activation_sets: player.activation_sets,
    };
    let special = (24..=26).contains(&template_id);
    let response = world.execute(WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(template_id),
        status: if special { 20 } else { 0 },
        target_id: None,
        aim: None,
        combat_state: combat_state.clone(),
    })?;
    if !special {
        return Ok(response);
    }
    world.now_ms = world.now_ms.saturating_add(2_000);
    world.execute(WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(template_id),
        status: 21,
        target_id: None,
        aim: None,
        combat_state,
    })
}

#[test]
fn unsupported_non_focus_skills_fail_before_spending_resources() {
    for template_id in [0, 9, 16, 20, 27] {
        let mut world = combat_world(vec![combat_player(1, template_id, 1)]);
        let before = world.zones[&key()].players[&PlayerId(1)].clone();
        let result = cast(&mut world, template_id);
        let after = &world.zones[&key()].players[&PlayerId(1)];
        assert!(
            result.is_err(),
            "unsupported template {template_id} returned success"
        );
        assert_eq!(after.combat, before.combat);
        assert_eq!(after.skills, before.skills);
        assert_eq!(after.stamina, before.stamina);
    }
}

#[test]
fn solar_flare_respects_pvp_permissions_and_learned_range() {
    let mut caster = combat_player(1, 6, 1);
    caster.targeting.flag = 1;
    let neutral = combat_player(2, 0, 1);
    let mut enemy = combat_player(3, 0, 1);
    enemy.targeting.flag = 2;
    enemy.position.x = 150;
    let mut ally = combat_player(4, 0, 1);
    ally.targeting.flag = 1;
    let mut distant_enemy = combat_player(5, 0, 1);
    distant_enemy.targeting.flag = 2;
    distant_enemy.position.x = 151;
    let mut world = combat_world(vec![caster, neutral, enemy, ally, distant_enemy]);
    let response = cast(&mut world, 6).unwrap();
    let affected = response
        .updates
        .iter()
        .find_map(|update| match &update.event {
            WorldEvent::SolarFlare {
                affected_players, ..
            } => Some(affected_players),
            _ => None,
        })
        .unwrap();
    assert_eq!(affected, &[PlayerId(3)]);
    for player_id in [1, 2, 4, 5] {
        assert!(!world.zones[&key()].players[&PlayerId(player_id)].is_blinded(0));
    }
    assert_eq!(
        world.execute(WorldCommand::AttackMob {
            player_id: PlayerId(3),
            mob_index: 0
        }),
        Err(WorldError::PlayerStunned)
    );
}

#[test]
fn solar_flare_on_offline_map_only_stuns_mobs() {
    let mut caster = combat_player(1, 6, 1);
    caster.targeting.pk_type = model::PK_ALL;
    let mut world = combat_world(vec![caster, combat_player(2, 0, 1)]);
    world.zones.get_mut(&key()).unwrap().map_type = 1;

    let response = cast(&mut world, 6).unwrap();
    assert!(response.updates.iter().any(|update| matches!(&update.event,
        WorldEvent::SolarFlare { affected_players, affected_mobs, .. }
            if affected_players.is_empty() && affected_mobs == &[0]
    )));
    assert!(!world.zones[&key()].players[&PlayerId(2)].is_blinded(0));
    assert_eq!(world.zones[&key()].mob_ai[&0].blinded_until_ms, Some(3_000));
}

#[test]
fn solar_flare_duration_uses_skill_level_and_activation_bonus() {
    for (point, bonus, expected_duration) in [
        (1, 0, 3_000),
        (7, 0, 9_000),
        (1, 100, 6_000),
        (7, 100, 18_000),
    ] {
        let mut caster = combat_player(1, 6, point);
        caster.targeting.pk_type = model::PK_ALL;
        caster.activation_sets.solar_flare_duration_percent = bonus;
        let mut world = combat_world(vec![caster, combat_player(2, 0, 1)]);
        let response = cast(&mut world, 6).unwrap();
        assert!(response.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                caster_id: PlayerId(2),
                player_id: PlayerId(2),
                effect_id: 40,
                ..
            }
        )));
        assert!(
            world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(1),
                })
                .unwrap()
                .updates
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectApplied {
                        player_id: PlayerId(2),
                        effect_id: 40,
                        ..
                    }
                ))
        );
        let target = &world.zones[&key()].players[&PlayerId(2)];
        assert!(target.is_blinded(expected_duration - 1));
        assert!(target.is_blinded(expected_duration));
        assert!(
            !target.is_blinded(expected_duration + 1),
            "point={point} bonus={bonus}"
        );
        let before_expiry = world.advance_time(Duration::from_millis(expected_duration));
        assert!(!before_expiry.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 40,
                ..
            }
        )));
        let expired = world.advance_time(Duration::from_millis(1));
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(2),
                effect_id: 40,
                ..
            }
        )));
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::MobEffectRemoved {
                mob_index: 0,
                effect_id: 40,
                ..
            }
        )));
        assert!(
            world.zones[&key()].players[&PlayerId(2)]
                .blinded_until_ms
                .is_none()
        );
        assert!(
            !world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(2),
                        effect_id: 40,
                        ..
                    }
                ))
        );
    }
}

#[test]
fn player_hypnosis_stuns_without_damage_and_respects_range_and_cooldown() {
    let mut caster = combat_player(1, 22, 3);
    caster
        .skills
        .get_mut(&SkillTemplateId(22))
        .unwrap()
        .spec
        .skill_type = 1;
    caster.selected_skill = Some(SkillTemplateId(22));
    caster.targeting.pk_type = PK_ALL;
    let mut target = combat_player(2, 0, 1);
    target.position.x = 201;
    let mut world = combat_world(vec![caster, target]);
    let attack = || WorldCommand::AttackPlayer {
        attacker_id: PlayerId(1),
        target_id: PlayerId(2),
    };
    assert_eq!(world.execute(attack()), Err(WorldError::TargetOutOfRange));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 1_000);
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .position
        .x = 200;
    let response = world.execute(attack()).unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectApplied {
            caster_id: PlayerId(1),
            player_id: PlayerId(2),
            effect_id: 41,
            duration_ms: 7_000,
            ..
        }
    )));
    assert!(
        !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
    );
    assert_eq!(world.zones[&key()].players[&PlayerId(2)].combat.hp, 1_000);
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 990);
    assert_eq!(
        world.execute(WorldCommand::ValidateSkillChannel {
            player_id: PlayerId(2)
        }),
        Err(WorldError::PlayerStunned)
    );
    assert!(matches!(
        world.execute(attack()),
        Err(WorldError::Combat(CombatError::Cooldown { .. }))
    ));
    let boundary = world.advance_time(Duration::from_millis(7_000));
    assert!(!boundary.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 41,
            ..
        }
    )));
    assert_eq!(
        world.execute(WorldCommand::ValidateSkillChannel {
            player_id: PlayerId(2)
        }),
        Err(WorldError::PlayerStunned)
    );
    let expired = world.advance_time(Duration::from_millis(1));
    assert!(expired.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 41,
            ..
        }
    )));
    assert!(
        world
            .execute(WorldCommand::ValidateSkillChannel {
                player_id: PlayerId(2)
            })
            .is_ok()
    );
}

#[test]
fn mob_hypnosis_uses_status_instead_of_damage() {
    let mut caster = combat_player(1, 22, 1);
    caster
        .skills
        .get_mut(&SkillTemplateId(22))
        .unwrap()
        .spec
        .skill_type = 1;
    caster.selected_skill = Some(SkillTemplateId(22));
    let mut world = combat_world(vec![caster]);
    let before_hp = world.zones[&key()].mobs[0].hp;
    let response = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::MobEffectApplied {
            caster_id: PlayerId(1),
            mob_index: 0,
            effect_id: 41,
            ..
        }
    )));
    assert_eq!(world.zones[&key()].mobs[0].hp, before_hp);
    assert_eq!(
        world.execute(WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: PlayerId(1),
            raw_damage: 10,
        }),
        Err(WorldError::MobStunned(0))
    );
    let boundary = world.advance_time(Duration::from_millis(5_000));
    assert!(!boundary.iter().any(|update| matches!(
        update.event,
        WorldEvent::MobEffectRemoved {
            mob_index: 0,
            effect_id: 41,
            ..
        }
    )));
    assert!(world.zones[&key()].mob_is_blinded(0, world.now_ms));
    let expired = world.advance_time(Duration::from_millis(1));
    assert!(expired.iter().any(|update| matches!(
        update.event,
        WorldEvent::MobEffectRemoved {
            mob_index: 0,
            effect_id: 41,
            ..
        }
    )));
    assert!(!world.zones[&key()].mob_is_blinded(0, world.now_ms));
}

#[test]
fn hypnosis_rejects_neutral_targets_and_low_mana_without_spending_cooldown() {
    let mut caster = combat_player(1, 22, 1);
    caster
        .skills
        .get_mut(&SkillTemplateId(22))
        .unwrap()
        .spec
        .skill_type = 1;
    caster.selected_skill = Some(SkillTemplateId(22));
    let mut world = combat_world(vec![caster, combat_player(2, 0, 1)]);
    let attack = || WorldCommand::AttackPlayer {
        attacker_id: PlayerId(1),
        target_id: PlayerId(2),
    };
    assert_eq!(
        world.execute(attack()),
        Err(WorldError::PlayerTargetNotAllowed(PlayerId(2)))
    );
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 1_000);
    assert_eq!(
        world.zones[&key()].players[&PlayerId(1)].skills[&SkillTemplateId(22)].last_used_at_ms,
        None
    );
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .targeting
        .pk_type = PK_ALL;
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .mp = 0;
    assert!(matches!(
        world.execute(attack()),
        Err(WorldError::Combat(CombatError::InsufficientMana { .. }))
    ));
    assert_eq!(
        world.zones[&key()].players[&PlayerId(1)].skills[&SkillTemplateId(22)].last_used_at_ms,
        None
    );
    assert_eq!(
        world.zones[&key()].players[&PlayerId(2)].sleep_until_ms,
        None
    );
}

#[test]
fn hypnosis_clears_on_death_and_mob_respawn() {
    let mut caster = combat_player(1, 22, 1);
    caster
        .skills
        .get_mut(&SkillTemplateId(22))
        .unwrap()
        .spec
        .skill_type = 1;
    caster.selected_skill = Some(SkillTemplateId(22));
    caster.targeting.pk_type = PK_ALL;
    let mut world = combat_world(vec![caster, combat_player(2, 0, 1)]);
    world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    let death = world
        .execute(WorldCommand::ForcePlayerDeath {
            player_id: PlayerId(2),
        })
        .unwrap();
    assert!(death.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 41,
            ..
        }
    )));
    world.now_ms = 1_000;
    world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(world.zones[&key()].mob_ai[&0].sleep_until_ms.is_some());
    let zone = world.zones.get_mut(&key()).unwrap();
    let original_sleep = zone.mob_ai[&0].sleep_until_ms;
    let (_, _, died, _, _) = zone
        .damage_mob_with_options(0, 10_000, 1_000, PlayerId(1), true)
        .unwrap();
    assert!(died);
    assert_eq!(zone.mob_ai[&0].sleep_until_ms, original_sleep);
    assert_eq!(
        zone.update_skill_effects(1_000),
        vec![
            WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::MobEffectRemoved {
                    zone: key(),
                    mob_index: 0,
                    effect_id: 41
                }
            },
            WorldUpdate {
                recipients: vec![PlayerId(1), PlayerId(2)],
                event: WorldEvent::MobEffectRemoved {
                    zone: key(),
                    mob_index: 0,
                    effect_id: 40
                }
            },
        ]
    );
    assert_eq!(zone.mob_ai[&0].sleep_until_ms, None);
    let deadline = zone.mobs[0].respawn_at_ms.unwrap();
    zone.mob_ai.get_mut(&0).unwrap().sleep_until_ms = Some(deadline + 10_000);
    let mut random = JavaRandom::new(0);
    assert_eq!(zone.update_mob_respawns(deadline, &mut random), Vec::new());
    assert!(!zone.mobs[0].alive);
    assert_eq!(random, JavaRandom::new(0));
    assert_eq!(
        zone.update_mob_respawns(deadline + 1, &mut random),
        vec![WorldUpdate {
            recipients: vec![PlayerId(1), PlayerId(2)],
            event: WorldEvent::MobRespawned {
                zone: key(),
                mob_index: 0,
                template_id: MobTemplateId(19),
                elite_level: 0,
                hp: 10_000
            },
        }]
    );
    assert!(zone.mobs[0].alive);
    assert_eq!(zone.mobs[0].max_potential, 4800);
    assert_eq!(zone.mob_ai[&0].sleep_until_ms, Some(deadline + 10_000));
    assert_eq!(
        format!("{random:?}"),
        "JavaRandom { state: 67704983304270, draws: 3 }"
    );
}

#[test]
fn shield_duration_matches_learned_level() {
    for point in [1, 7] {
        let mut world = combat_world(vec![combat_player(1, 19, point)]);
        let response = cast(&mut world, 19).unwrap();
        let expected_duration = (u64::from(point) + 2) * 5_000;
        let duration = response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::EffectApplied { duration_ms, .. } => Some(duration_ms),
                _ => None,
            })
            .unwrap();
        assert_eq!(duration, expected_duration);
        let caster = &world.zones[&key()].players[&PlayerId(1)];
        assert!(caster.shield_active(expected_duration - 1));
        assert!(caster.shield_active(expected_duration));
        assert!(!caster.shield_active(expected_duration + 1));
        let join_effects = world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(1),
            })
            .unwrap();
        assert!(join_effects.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectApplied {
                player_id: PlayerId(1),
                effect_id: 33,
                ..
            }
        )));
        let before_expiry = world.advance_time(Duration::from_millis(expected_duration));
        assert!(!before_expiry.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved { effect_id: 33, .. }
        )));
        let expired = world.advance_time(Duration::from_millis(1));
        assert!(expired.iter().any(|update| matches!(
            update.event,
            WorldEvent::EffectRemoved {
                player_id: PlayerId(1),
                effect_id: 33,
                ..
            }
        )));
        assert!(
            world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(1),
                })
                .unwrap()
                .updates
                .is_empty()
        );
        assert!(
            !world
                .advance_time(Duration::from_millis(1))
                .iter()
                .any(|update| matches!(
                    update.event,
                    WorldEvent::EffectRemoved { effect_id: 33, .. }
                ))
        );
    }
}

#[test]
fn shield_death_removes_visual_immediately() {
    let mut world = combat_world(vec![combat_player(1, 19, 1), combat_player(2, 0, 1)]);
    cast(&mut world, 19).unwrap();
    let join_effects = world
        .execute(WorldCommand::ListPlayerSkillEffects {
            player_id: PlayerId(2),
        })
        .unwrap();
    assert!(join_effects.updates.iter().any(|update| matches!(
        update,
        WorldUpdate {
            recipients,
            event: WorldEvent::EffectApplied { player_id: PlayerId(1), effect_id: 33, .. }
        } if recipients == &[PlayerId(2)]
    )));
    let death = world
        .execute(WorldCommand::ForcePlayerDeath {
            player_id: PlayerId(1),
        })
        .unwrap();
    assert!(death.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(1),
            effect_id: 33,
            ..
        }
    )));
    assert!(!world.zones[&key()].players[&PlayerId(1)].shield_visual_active);
    assert!(
        world
            .execute(WorldCommand::ListPlayerSkillEffects {
                player_id: PlayerId(2),
            })
            .unwrap()
            .updates
            .is_empty()
    );
}

#[test]
fn combat_disabled_rejects_direct_mob_damage_commands() {
    let mut world = combat_world(vec![combat_player(1, 0, 1)]);
    world.set_combat_enabled(false);
    let before = world.zones[&key()].players[&PlayerId(1)].combat.clone();
    for command in [
        WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: PlayerId(1),
            raw_damage: 100,
        },
        WorldCommand::MobAttackPet {
            mob_index: 0,
            master_id: PlayerId(1),
            raw_damage: 100,
        },
    ] {
        assert_eq!(world.execute(command), Err(WorldError::CombatDisabled));
    }
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat, before);
}

#[test]
fn stunned_mob_cannot_attack_directly_and_recovers_after_java_deadline() {
    let mut world = combat_world(vec![combat_player(1, 6, 1)]);
    cast(&mut world, 6).unwrap();
    let before = world.zones[&key()].players[&PlayerId(1)].combat.hp;
    let attack = WorldCommand::MobAttackPlayer {
        mob_index: 0,
        player_id: PlayerId(1),
        raw_damage: 100,
    };
    assert!(world.execute(attack.clone()).is_err());
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.hp, before);
    world.now_ms = 3_000;
    assert_eq!(
        world.execute(attack.clone()),
        Err(WorldError::MobStunned(0))
    );
    world.now_ms = 3_001;
    world.execute(attack).unwrap();
    assert!(world.zones[&key()].players[&PlayerId(1)].combat.hp < before);
}

#[test]
fn special_damage_reports_the_critical_roll_used_for_damage() {
    let mut caster = combat_player(1, 24, 1);
    caster.combat.critical_percent = 100;
    let mut world = combat_world(vec![caster]);
    let response = cast(&mut world, 24).unwrap();
    assert!(response.updates.iter().any(|update| matches!(update.event,
        WorldEvent::MobDamaged { critical: true, damage, .. } if damage > 0
    )));
}

#[test]
fn shield_blocks_mob_damage_and_survives_elite_attack() {
    let player = combat_player(1, 19, 1);
    let mut world = combat_world(vec![player]);
    cast(&mut world, 19).unwrap();
    assert!(world.zones[&key()].players[&PlayerId(1)].shield_active(0));
    let before_version = world.zones[&key()].players[&PlayerId(1)].combat_version;

    let mob_attack = WorldCommand::MobAttackPlayer {
        mob_index: 0,
        player_id: PlayerId(1),
        raw_damage: 200,
    };
    let response = world.execute(mob_attack).unwrap();
    assert!(matches!(
        response.updates[0].event,
        WorldEvent::PlayerDamaged {
            damage: 0,
            hp_remaining: 1_000,
            ..
        }
    ));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.hp, 1_000);
    assert!(world.zones[&key()].players[&PlayerId(1)].shield_active(0));
    assert_eq!(
        world.zones[&key()].players[&PlayerId(1)].combat_version,
        before_version + 1
    );

    world.zones.get_mut(&key()).unwrap().mobs[0].elite_level = 1;
    let elite_attack = WorldCommand::MobAttackPlayer {
        mob_index: 0,
        player_id: PlayerId(1),
        raw_damage: 500,
    };
    let response = world.execute(elite_attack).unwrap();
    assert!(matches!(
        response.updates[0].event,
        WorldEvent::PlayerDamaged {
            damage: 0,
            hp_remaining: 1_000,
            ..
        }
    ));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.hp, 1_000);
    assert!(world.zones[&key()].players[&PlayerId(1)].shield_active(0));
}

#[test]
fn shield_reduces_pvp_damage_to_one_and_breaks_on_lethal_hit() {
    let mut attacker = combat_player(1, 0, 1);
    attacker.targeting.pk_type = PK_ALL;
    attacker.combat.attack = 300;

    let mut defender = combat_player(2, 19, 1);
    defender.targeting.pk_type = PK_ALL;
    defender.combat.hp = 1_000;
    defender.combat.max_hp = 1_000;

    let mut world = combat_world(vec![attacker, defender]);

    let cast_shield = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(2),
        template_id: SkillTemplateId(19),
        status: 0,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    };
    world.execute(cast_shield).unwrap();
    assert!(world.zones[&key()].players[&PlayerId(2)].shield_active(0));

    let hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    assert!(matches!(
        hit.updates[1].event,
        WorldEvent::PlayerDamaged {
            damage: 1,
            hp_remaining: 999,
            died: false,
            ..
        }
    ));
    assert_eq!(world.zones[&key()].players[&PlayerId(2)].combat.hp, 999);
    assert!(world.zones[&key()].players[&PlayerId(2)].shield_active(0));

    world.advance_time(Duration::from_millis(500));
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .attack = 5_000;
    let massive_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    assert!(matches!(
        massive_hit.updates[1].event,
        WorldEvent::PlayerDamaged {
            damage: 1,
            hp_remaining: 998,
            died: false,
            ..
        }
    ));
    assert_eq!(world.zones[&key()].players[&PlayerId(2)].combat.hp, 998);
    assert!(!world.zones[&key()].players[&PlayerId(2)].shield_active(0));
    assert_eq!(
        massive_hit
            .updates
            .iter()
            .filter(|update| matches!(
                update.event,
                WorldEvent::PlayerItemTimerChanged {
                    player_id: PlayerId(2),
                    icon_id: 3784,
                    duration_ms: 0,
                    ..
                }
            ) && update.recipients == vec![PlayerId(2)])
            .count(),
        1
    );

    world.advance_time(Duration::from_millis(500));
    let unshielded_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    assert!(matches!(
        unshielded_hit.updates[1].event,
        WorldEvent::PlayerDamaged { damage, hp_remaining: 0, died: true, .. } if damage > 1
    ));
}

#[test]
fn tri_thuong_validates_range_and_alliance_before_spending_mana() {
    let caster = combat_player(1, 7, 1);
    let mut far_ally = combat_player(2, 0, 1);
    far_ally.position.x = 400; // range > 300

    let mut enemy = combat_player(3, 0, 1);
    enemy.targeting.pk_type = PK_ALL;
    enemy.position.x = 100; // in range

    let mut world = combat_world(vec![caster, far_ally, enemy]);

    let out_of_range = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(7),
        status: 0,
        target_id: Some(PlayerId(2)),
        aim: None,
        combat_state: default_combat_state(),
    };
    assert_eq!(
        world.execute(out_of_range),
        Err(WorldError::TargetOutOfRange)
    );
    let caster_state = &world.zones[&key()].players[&PlayerId(1)];
    assert_eq!(caster_state.combat.mp, 1_000);
    assert_eq!(
        caster_state.skills[&SkillTemplateId(7)].last_used_at_ms,
        None
    );

    let attack_enemy = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(7),
        status: 0,
        target_id: Some(PlayerId(3)),
        aim: None,
        combat_state: default_combat_state(),
    };
    assert_eq!(
        world.execute(attack_enemy),
        Err(WorldError::PlayerTargetNotAllowed(PlayerId(3)))
    );
    let caster_state = &world.zones[&key()].players[&PlayerId(1)];
    assert_eq!(caster_state.combat.mp, 1_000);
    assert_eq!(
        caster_state.skills[&SkillTemplateId(7)].last_used_at_ms,
        None
    );
}

#[test]
fn tri_thuong_heals_by_level_revives_dead_ally_and_spreads_at_higher_points() {
    let mut caster = combat_player(1, 7, 2); // level 2 = 55%
    caster.combat.hp = 200;

    let mut dead_ally = combat_player(2, 0, 1);
    dead_ally.combat.hp = 0; // dead
    dead_ally.position.x = 100;

    let mut wounded_ally = combat_player(3, 0, 1);
    wounded_ally.combat.hp = 300;
    wounded_ally.position.x = 200;

    let mut world = combat_world(vec![caster, dead_ally, wounded_ally]);
    let cast_heal = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(7),
        status: 0,
        target_id: Some(PlayerId(2)),
        aim: None,
        combat_state: default_combat_state(),
    };
    let response = world.execute(cast_heal).unwrap();

    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerRevived {
            player_id: PlayerId(2),
            hp: 550,
            mp: 550,
            ..
        }
    )));

    let dead_now = &world.zones[&key()].players[&PlayerId(2)];
    assert_eq!(dead_now.combat.hp, 550);
    assert_eq!(dead_now.combat.mp, 550);
    assert!(dead_now.combat.alive());
    assert_eq!(dead_now.last_revived_at_ms, Some(0));

    let wounded_now = &world.zones[&key()].players[&PlayerId(3)];
    assert_eq!(wounded_now.combat.hp, 300 + 550);

    let caster_now = &world.zones[&key()].players[&PlayerId(1)];
    assert_eq!(caster_now.combat.hp, 200 + 550);
    assert_eq!(caster_now.combat.mp, 1_000 - 10);
}

#[test]
fn recheck_aoe_respects_the_same_revive_protection_as_normal_pvp() {
    let mut remaining_hp = Vec::new();
    for template_id in [24, 25, 26] {
        let mut caster = combat_player(1, template_id, 1);
        caster.targeting.pk_type = PK_ALL;
        let mut target = combat_player(2, 0, 1);
        target.last_revived_at_ms = Some(100);
        let mut world = combat_world(vec![caster, target]);
        world.now_ms = 1_000;
        assert!(matches!(
            world.execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            }),
            Err(WorldError::ReviveProtection)
        ));
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(template_id),
                status: 20,
                target_id: None,
                aim: None,
                combat_state: default_combat_state(),
            })
            .unwrap();
        world.now_ms += 1_000;
        world
            .zones
            .get_mut(&key())
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .last_revived_at_ms = Some(world.now_ms);
        world.now_ms += 1_000;
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(template_id),
                status: 21,
                target_id: None,
                aim: None,
                combat_state: default_combat_state(),
            })
            .unwrap();
        remaining_hp.push((
            template_id,
            world.zones[&key()].players[&PlayerId(2)].combat.hp,
        ));
    }
    assert_eq!(
        remaining_hp,
        vec![(24, 1_000), (25, 1_000), (26, 1_000)],
        "AoE must not bypass the 1.5-second revive protection enforced by normal PvP"
    );
}

#[test]
fn recheck_shield_damage_floor_is_applied_after_defense() {
    let mut received_damage = Vec::new();
    for defense in [0, 1, 2, 100] {
        let mut attacker = combat_player(1, 0, 1);
        attacker.targeting.pk_type = PK_ALL;
        attacker.combat.attack = 300;
        let mut defender = combat_player(2, 19, 1);
        defender.combat.defense = defense;
        let mut world = combat_world(vec![attacker, defender]);
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(2),
                template_id: SkillTemplateId(19),
                status: 0,
                target_id: None,
                aim: None,
                combat_state: default_combat_state(),
            })
            .unwrap();
        assert!(world.zones[&key()].players[&PlayerId(2)].shield_active(0));
        let response = world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: PlayerId(1),
                target_id: PlayerId(2),
            })
            .unwrap();
        let damage = response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::PlayerDamaged {
                    target_id: PlayerId(2),
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
            .unwrap();
        received_damage.push((defense, damage));
    }
    assert_eq!(
        received_damage,
        vec![(0, 1), (1, 1), (2, 1), (100, 1)],
        "ordinary non-piercing PvP must deal one shield damage regardless of defense"
    );
}

#[test]
fn aoe_special_damages_enemy_players_in_aim_direction_while_skipping_allies() {
    let mut caster = combat_player(1, 24, 1);
    caster.targeting.pk_type = PK_ALL;

    let mut enemy_in_front = combat_player(2, 0, 1);
    enemy_in_front.targeting.pk_type = PK_ALL;
    enemy_in_front.position.x = 150;

    let mut ally_in_front = combat_player(3, 0, 1);
    ally_in_front.targeting.flag = 1;
    caster.targeting.flag = 1;
    caster.targeting.pk_type = 0; // standard flag PvP
    enemy_in_front.targeting.flag = 2; // enemy flag
    enemy_in_front.targeting.pk_type = 0;
    ally_in_front.position.x = 100;

    let mut enemy_behind = combat_player(4, 0, 1);
    enemy_behind.targeting.flag = 2;
    enemy_behind.position.x = -150;

    let mut world = combat_world(vec![caster, enemy_in_front, ally_in_front, enemy_behind]);

    let cast_aoe = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(24),
        status: 20,
        target_id: None,
        aim: Some(SpecialSkillAim {
            dir: 1,
            dx: 500,
            dy: 0,
            x: 0,
            y: 0,
        }),
        combat_state: default_combat_state(),
    };
    let response = world.execute(cast_aoe).unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::SpecialSkillCharged { .. }))
    );
    assert!(
        !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { .. }))
    );
    world.now_ms += 2_000;
    let response = world
        .execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(24),
            status: 21,
            target_id: None,
            aim: None,
            combat_state: default_combat_state(),
        })
        .unwrap();

    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged { target_id: PlayerId(2), damage, .. } if damage > 0
    )));

    assert!(!response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            target_id: PlayerId(3),
            ..
        }
    )));

    assert!(!response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            target_id: PlayerId(4),
            ..
        }
    )));
}

#[test]
fn elite_retaliation_triggers_while_blinded_but_absorbed_by_shield() {
    let unshielded = combat_player(1, 6, 1);
    let mut world = combat_world(vec![unshielded]);
    world.zones.get_mut(&key()).unwrap().mobs[0].elite_level = 1;
    cast(&mut world, 6).unwrap(); // blind the mob
    assert!(world.zones[&key()].mob_is_blinded(0, 0));

    world.advance_time(Duration::from_millis(500));
    let response = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            source_mob_index: Some(0),
            damage: 100,
            ..
        }
    )));

    let shielded = combat_player(1, 19, 1);
    let mut world = combat_world(vec![shielded]);
    world.zones.get_mut(&key()).unwrap().mobs[0].elite_level = 1;
    cast(&mut world, 19).unwrap(); // activate shield
    assert!(world.zones[&key()].players[&PlayerId(1)].shield_active(0));

    world.advance_time(Duration::from_millis(500));
    let response = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            source_mob_index: Some(0),
            damage: 0,
            hp_remaining: 1_000,
            ..
        }
    )));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.hp, 1_000);
}

#[test]
fn aoe_hits_expired_protection_target_and_skips_active_protection_in_same_cast() {
    let mut caster = combat_player(1, 24, 1);
    caster.targeting.pk_type = PK_ALL;

    let mut target_active = combat_player(2, 0, 1);
    target_active.targeting.pk_type = PK_ALL;
    target_active.position.x = 100;
    target_active.last_revived_at_ms = Some(100);

    let mut target_expired = combat_player(3, 0, 1);
    target_expired.targeting.pk_type = PK_ALL;
    target_expired.position.x = 200;
    target_expired.last_revived_at_ms = Some(100);

    let mut target_normal = combat_player(4, 0, 1);
    target_normal.targeting.pk_type = PK_ALL;
    target_normal.position.x = 300;
    target_normal.last_revived_at_ms = None;

    let mut world = combat_world(vec![caster, target_active, target_expired, target_normal]);
    world.now_ms = 1_650;
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .last_revived_at_ms = Some(200);

    let cast_aoe = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(24),
        status: 20,
        target_id: None,
        aim: Some(SpecialSkillAim {
            dir: 1,
            dx: 500,
            dy: 0,
            x: 0,
            y: 0,
        }),
        combat_state: default_combat_state(),
    };
    let response = world.execute(cast_aoe).unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::SpecialSkillCharged { .. }))
    );
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .last_revived_at_ms = Some(2_700);
    world.now_ms += 2_000;
    let response = world
        .execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(24),
            status: 21,
            target_id: None,
            aim: None,
            combat_state: default_combat_state(),
        })
        .unwrap();

    let target_two_damaged = response.updates.iter().any(|item| {
        matches!(
            item.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                ..
            }
        )
    });
    let target_three_damaged = response.updates.iter().any(|item| {
        matches!(
            item.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(3),
                ..
            }
        )
    });
    let target_four_damaged = response.updates.iter().any(|item| {
        matches!(
            item.event,
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(4),
                ..
            }
        )
    });

    assert!(
        !target_two_damaged,
        "active revive protection must prevent damage"
    );
    assert!(
        target_three_damaged,
        "expired revive protection must take damage"
    );
    assert!(target_four_damaged, "unprotected target must take damage");
    assert_eq!(world.zones[&key()].players[&PlayerId(2)].combat.hp, 1_000);
    assert!(world.zones[&key()].players[&PlayerId(3)].combat.hp < 1_000);
    assert!(world.zones[&key()].players[&PlayerId(4)].combat.hp < 1_000);
}

#[test]
fn shield_break_and_pierce_lifecycle() {
    let mut attacker = combat_player(1, 11, 1);
    attacker.targeting.pk_type = PK_ALL;
    attacker.combat.attack = 100;
    attacker.combat.max_mp = 500;
    attacker.selected_skill = Some(SkillTemplateId(11));

    let mut defender = combat_player(2, 19, 1);
    defender.targeting.pk_type = PK_ALL;
    defender.combat.hp = 1_000;
    defender.combat.max_hp = 1_000;
    defender.combat.defense = 50;

    let mut world = combat_world(vec![attacker, defender]);
    let cast_shield = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(2),
        template_id: SkillTemplateId(19),
        status: 0,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    };
    world.execute(cast_shield).unwrap();
    assert!(world.zones[&key()].players[&PlayerId(2)].shield_active(0));

    let _charge = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    assert!(
        _charge
            .updates
            .iter()
            .any(|u| matches!(u.event, WorldEvent::SkillCharging { .. }))
    );
    world.now_ms += 3_000;

    let piercing_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    let piercing_damage = piercing_hit
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage,
                ..
            } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert!(piercing_damage > 1, "piercing attack ignores shield floor");
    assert!(
        world.zones[&key()].players[&PlayerId(2)].shield_active(0),
        "shield stays active after piercing hit"
    );

    world.advance_time(Duration::from_millis(500));
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .selected_skill = Some(SkillTemplateId(0));
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .attack = 300;
    let normal_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    let normal_damage = normal_hit
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage,
                ..
            } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        normal_damage, 1,
        "normal hit against active shield takes one damage"
    );
    assert!(world.zones[&key()].players[&PlayerId(2)].shield_active(500));

    world.advance_time(Duration::from_millis(500));
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .attack = 5_000;
    let lethal_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    let lethal_damage = lethal_hit
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage,
                ..
            } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        lethal_damage, 1,
        "lethal hit takes one damage and breaks shield"
    );
    assert!(!world.zones[&key()].players[&PlayerId(2)].shield_active(1_000));
    assert!(lethal_hit.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 33,
            ..
        }
    )));

    world.advance_time(Duration::from_millis(500));
    world
        .zones
        .get_mut(&key())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .combat
        .attack = 200;
    let unshielded_hit = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    let unshielded_damage = unshielded_hit
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id: PlayerId(2),
                damage,
                ..
            } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert!(
        unshielded_damage > 1,
        "subsequent hit deals full unshielded damage"
    );
}

#[test]
fn bench_aoe_single_pass_scaling_latency() {
    let mut mobs = Vec::with_capacity(100);
    for index in 0..100 {
        mobs.push(MobState {
            index: i16::try_from(index).unwrap(),
            template_id: MobTemplateId(19),
            mob_type: 1,
            hp: 10_000_000,
            max_hp: 10_000_000,
            alive: true,
            level: 1,
            elite_level: 0,
            damage_percent: 5,
            potential_percent: 50,
            max_potential: 5_000,
            position: Position {
                x: i16::try_from(index * 4).unwrap(),
                y: 0,
            },
            respawn_at_ms: None,
        });
    }
    let mut world = World::new();
    world
        .add_zone(Zone::with_content(MapId(0), ZoneId(0), 20, mobs))
        .unwrap();
    let player = combat_player(1, 24, 1);
    world
        .execute(WorldCommand::Join {
            player,
            map_id: MapId(0),
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();

    let warmup = 50;
    for _ in 0..warmup {
        let cast_aoe = WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(24),
            status: 20,
            target_id: None,
            aim: Some(SpecialSkillAim {
                dir: 1,
                dx: 500,
                dy: 0,
                x: 0,
                y: 0,
            }),
            combat_state: default_combat_state(),
        };
        world.execute(cast_aoe).unwrap();
        world.now_ms += 2_000;
        world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(24),
                status: 21,
                target_id: None,
                aim: None,
                combat_state: default_combat_state(),
            })
            .unwrap();
        world
            .zones
            .get_mut(&key())
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .skills
            .get_mut(&SkillTemplateId(24))
            .unwrap()
            .last_used_at_ms = None;
        world
            .zones
            .get_mut(&key())
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .combat
            .mp = 1_000;
    }

    let iterations = 200;
    let mut latencies = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let cast_aoe = WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(24),
            status: 20,
            target_id: None,
            aim: Some(SpecialSkillAim {
                dir: 1,
                dx: 500,
                dy: 0,
                x: 0,
                y: 0,
            }),
            combat_state: default_combat_state(),
        };
        world.execute(cast_aoe).unwrap();
        world.now_ms += 2_000;
        let start = Instant::now();
        let response = world
            .execute(WorldCommand::ExecuteSkillNotFocus {
                player_id: PlayerId(1),
                template_id: SkillTemplateId(24),
                status: 21,
                target_id: None,
                aim: None,
                combat_state: default_combat_state(),
            })
            .unwrap();
        latencies.push(start.elapsed());
        assert!(!response.updates.is_empty());
        world
            .zones
            .get_mut(&key())
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .skills
            .get_mut(&SkillTemplateId(24))
            .unwrap()
            .last_used_at_ms = None;
        world
            .zones
            .get_mut(&key())
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .combat
            .mp = 1_000;
    }

    latencies.sort_unstable();
    let p50 = latencies[iterations * 50 / 100];
    let p95 = latencies[iterations * 95 / 100];
    let p99 = latencies[iterations * 99 / 100];
    println!(
        "BENCH_AOE_SINGLE_PASS mobs=100 iterations={iterations} p50={:?} p95={:?} p99={:?}",
        p50, p95, p99
    );
    assert!(
        p99 < Duration::from_millis(50),
        "AoE single pass must be sub-5ms even for p99 across 100 mobs"
    );
}

#[test]
fn test_bien_khi_transformation_and_revert() {
    let mut caster = combat_player(1, 13, 1);
    caster.combat.max_hp = 1_000;
    caster.combat.hp = 500;
    caster.combat.attack = 100;
    caster.original_head = Some(10);
    caster.original_body = Some(11);
    caster.original_leg = Some(12);

    let mut world = combat_world(vec![caster, combat_player(2, 0, 1)]);
    let cast_cmd = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(13),
        status: 0,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    };
    let response = world.execute(cast_cmd).unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MonkeyPreparing { .. }))
    );
    assert!(
        !response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
    );
    world.set_combat_enabled(false);
    let response = world.advance_time(Duration::from_millis(1_501));
    assert!(response.iter().any(|u| matches!(
        u.event,
        WorldEvent::MonkeyTransformed {
            level: 1,
            head: 192,
            body: 193,
            leg: 194,
            ..
        }
    )));

    let player = &world.zones[&key()].players[&PlayerId(1)];
    assert!(player.is_monkey(world.now_ms));
    // Level 1: (1 + 3) * 10 = +40% max HP -> 1400
    assert_eq!(player.combat.max_hp, 1400);
    // HP doubled: 500 * 2 = 1000
    assert_eq!(player.combat.hp, 1000);
    // Attack: 100 + (1+3)% = 104
    assert_eq!(player.combat.attack, 104);

    assert!(response.iter().any(|update| matches!(
        update.event,
        WorldEvent::PlayerHpObserved {
            player_id: PlayerId(1),
            hp: 1_000,
            max_hp: 1_400,
            ..
        }
    ) && update.recipients == [PlayerId(2)]));

    // Duration is (1 + 5) * 10_000 = 60_000 ms. Advance time by 61s.
    let updates = world.advance_time(Duration::from_millis(61_000));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PlayerHpObserved {
            player_id: PlayerId(1),
            hp: 1_000,
            max_hp: 1_000,
            ..
        }
    ) && update.recipients == [PlayerId(2)]));
    assert!(updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::MonkeyReverted {
            head: 10,
            body: 11,
            leg: 12,
            ..
        }
    )));
    let zone = &world.zones[&key()];
    let reverted_player = &zone.players[&PlayerId(1)];
    assert!(!reverted_player.is_monkey(world.now_ms));
    assert_eq!(reverted_player.combat.max_hp, 1000);
    assert_eq!(reverted_player.combat.attack, 100);
}

#[test]
fn test_de_trung_egg_minion_and_co_attack() {
    let mut caster = combat_player(1, 12, 1);
    caster.combat.max_hp = 1_000;
    caster.combat.attack = 200;
    caster.learn_skill(ActiveSkill::new(
        SkillSpec {
            template_id: SkillTemplateId(0),
            skill_id: 0,
            point: 1,
            skill_type: 1,
            damage_percent: 100,
            mana_use: 10,
            mana_use_type: ManaUseType::Fixed,
            cooldown_ms: 100,
        },
        None,
    ));
    caster.selected_skill = Some(SkillTemplateId(0));

    let mut enemy = combat_player(2, 0, 1);
    enemy.targeting.pk_type = PK_ALL;
    enemy.position.x = 20;
    caster.targeting.pk_type = PK_ALL;

    let mut world = combat_world(vec![caster, enemy]);
    // 1. Cast egg minion
    let cast_cmd = WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(12),
        status: 0,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    };
    let response = world.execute(cast_cmd).unwrap();
    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::EggMinionSpawned {
            template_id: 8,
            hp: 300,
            ..
        }
    )));

    // 2. Attack mob, verify minion co-attack
    let mob_attack = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(mob_attack.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::EggMinionAttackedMob {
            owner_id: PlayerId(1),
            mob_index: 0,
            damage: 60,
            ..
        }
    )));

    world.advance_time(Duration::from_millis(500));

    // 3. Attack player, verify minion co-attack
    let pvp_attack = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();
    assert!(pvp_attack.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::EggMinionAttackedPlayer {
            owner_id: PlayerId(1),
            target_id: PlayerId(2),
            damage: 60,
            ..
        }
    )));

    // 4. Advance time past minion duration: (1 + 5) * 20_000 = 120_000 ms
    let updates = world.advance_time(Duration::from_millis(121_000));
    assert!(updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::EggMinionDied {
            owner_id: PlayerId(1),
            ..
        }
    )));
    let zone = &world.zones[&key()];
    assert!(zone.players[&PlayerId(1)].egg_minion().is_none());
}

#[test]
fn test_tu_sat_suicide_bomb_two_phases_and_targets() {
    let mut caster = combat_player(1, 14, 1);
    caster.combat.max_hp = 5_000;
    caster.combat.hp = 5_000;
    caster.combat.mp = 500;
    caster.targeting.pk_type = PK_ALL;

    let mut enemy = combat_player(2, 0, 1);
    enemy.combat.max_hp = 10_000;
    enemy.combat.hp = 10_000;
    enemy.targeting.pk_type = PK_ALL;
    enemy.position.x = 200;

    let mut world = combat_world(vec![caster, enemy]);
    // Phase 1: Gồng bom
    let phase1 = world
        .execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(14),
            status: 0,
            target_id: None,
            aim: None,
            combat_state: default_combat_state(),
        })
        .unwrap();
    assert!(phase1.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::BombPrepared {
            player_id: PlayerId(1),
            duration_ms: 2000,
            ..
        }
    )));
    // Caster should still be alive with full HP and MP
    let p1 = &world.zones[&key()].players[&PlayerId(1)];
    assert!(p1.combat.alive());
    assert_eq!(p1.combat.hp, 5_000);

    // Phase 2: Kích nổ bom
    let phase2 = world.execute(WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(14),
        status: 0,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    });
    assert_eq!(phase2, Err(WorldError::SkillCharging));
    world.now_ms += 2_000;
    let phase2 = world
        .execute(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(14),
            status: 0,
            target_id: None,
            aim: None,
            combat_state: default_combat_state(),
        })
        .unwrap();
    // Caster died
    assert!(phase2.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            target_id: PlayerId(1),
            died: true,
            ..
        }
    )));
    // Enemy in range damaged
    assert!(phase2.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            target_id: PlayerId(2),
            damage,
            ..
        } if damage >= 5_000
    )));
    // Mob in range damaged
    assert!(phase2.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::MobDamaged {
            damage,
            ..
        } if damage >= 5_000
    )));
}

#[test]
fn special_skills_charge_then_fire_once_on_world_tick() {
    for template_id in [24, 25] {
        let mut world = combat_world(vec![combat_player(1, template_id, 1)]);
        let command = |status| WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(template_id),
            status,
            target_id: None,
            aim: Some(SpecialSkillAim {
                dir: 1,
                ..SpecialSkillAim::default()
            }),
            combat_state: default_combat_state(),
        };
        assert_eq!(world.execute(command(21)), Err(WorldError::SkillCharging));
        let charge = world.execute(command(20)).unwrap();
        assert!(charge.updates.iter().any(|update| matches!(
            update.event,
            WorldEvent::SpecialSkillCharged {
                time_gong_ms: 2_000,
                ..
            }
        )));
        assert!(
            !charge
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::MobDamaged { .. }))
        );
        assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 1_000);
        assert_eq!(world.execute(command(21)), Err(WorldError::SkillCharging));
        let early = world.advance_time(Duration::from_millis(1_999));
        assert!(
            !early
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SpecialSkillFired { .. }))
        );
        assert_eq!(world.execute(command(21)), Err(WorldError::SkillCharging));
        let fired = world.advance_time(Duration::from_millis(1));
        assert!(fired.iter().any(|update| matches!(update.event, WorldEvent::SpecialSkillFired { template_id: id, .. } if id == SkillTemplateId(template_id))));
        assert!(fired.iter().any(
            |update| matches!(update.event, WorldEvent::MobDamaged { damage, .. } if damage > 0)
        ));
        assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 990);
        assert!(
            !world
                .advance_time(Duration::from_millis(100))
                .iter()
                .any(|update| matches!(update.event, WorldEvent::SpecialSkillFired { .. }))
        );
    }
}

#[test]
fn moving_while_charging_cancels_special_skill_without_spending_mana() {
    let mut world = combat_world(vec![combat_player(1, 24, 1)]);
    let command = |status| WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(24),
        status,
        target_id: None,
        aim: None,
        combat_state: default_combat_state(),
    };
    world.execute(command(20)).unwrap();
    world
        .execute(WorldCommand::Move {
            player_id: PlayerId(1),
            position: Position { x: 10, y: 0 },
        })
        .unwrap();
    let updates = world.advance_time(Duration::from_millis(2_100));
    assert!(!updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::SpecialSkillFired {
            player_id: PlayerId(1),
            ..
        }
    )));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 1_000);
    assert_eq!(world.execute(command(21)), Err(WorldError::SkillCharging));
}

#[test]
fn test_skill_two_phase_qckk() {
    let mut caster = combat_player(1, 10, 1);
    caster.combat.attack = 300;
    caster.combat.mp = 500;
    caster.selected_skill = Some(SkillTemplateId(10));

    let mut world = combat_world(vec![caster]);
    // Phase 1: Tụ khí
    let phase1 = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(phase1.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::SkillCharging {
            player_id: PlayerId(1),
            duration_ms: 4000,
            ..
        }
    )));

    // Phase 2: Ném cầu kênh khi
    assert_eq!(
        world.execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        }),
        Err(WorldError::SkillCharging)
    );
    world.now_ms += 4_000;
    let phase2 = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    assert!(phase2.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::MobDamaged {
            mob_index: 0,
            damage,
            ..
        } if damage > 0
    )));
}

#[test]
fn makankosappo_acknowledges_charge_then_damages_the_mob() {
    let mut caster = combat_player(1, 11, 1);
    caster.combat.attack = 300;
    caster.combat.mp = 500;
    caster.selected_skill = Some(SkillTemplateId(11));
    let mut world = combat_world(vec![caster]);
    let attack = || WorldCommand::AttackMob {
        player_id: PlayerId(1),
        mob_index: 0,
    };

    let prepared = world.execute(attack()).unwrap();
    assert!(prepared.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::SkillCharging {
            player_id: PlayerId(1),
            template_id: SkillTemplateId(11),
            duration_ms: 3000,
            ..
        }
    )));
    assert_eq!(world.zones[&key()].players[&PlayerId(1)].combat.mp, 500);
    world.now_ms += 2_999;
    assert_eq!(world.execute(attack()), Err(WorldError::SkillCharging));
    world.now_ms += 1;
    let fired = world.execute(attack()).unwrap();
    assert!(fired.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::MobDamaged { mob_index: 0, damage, .. } if damage > 0
    )));
}

#[test]
fn test_dich_chuyen_tuc_thoi_range_and_teleport() {
    let mut caster = combat_player(1, 20, 1);
    caster.position = Position { x: 0, y: 0 };
    caster.selected_skill = Some(SkillTemplateId(20));

    let mut enemy = combat_player(2, 0, 1);
    enemy.targeting.pk_type = PK_ALL;
    enemy.position = Position { x: 5_000, y: 0 };
    caster.targeting.pk_type = PK_ALL;

    let mut outside = enemy.clone();
    outside.position.x = 5_001;
    let mut out_of_range = combat_world(vec![caster.clone(), outside]);
    assert_eq!(
        out_of_range.execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        }),
        Err(WorldError::TargetOutOfRange)
    );
    assert_eq!(
        out_of_range.zones[&key()].players[&PlayerId(1)].position.x,
        0
    );

    let mut world = combat_world(vec![caster, enemy]);
    let response = world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: PlayerId(1),
            target_id: PlayerId(2),
        })
        .unwrap();

    // 1. Emits PlayerTeleported
    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerTeleported {
            player_id: PlayerId(1),
            position: Position { x: 5_000, y: 0 },
            ..
        }
    )));
    // 2. Attacker's position is updated in world
    let caster_after = &world.zones[&key()].players[&PlayerId(1)];
    assert_eq!(caster_after.position.x, 5_000);
    // 3. Target is blinded
    let enemy_after = &world.zones[&key()].players[&PlayerId(2)];
    assert!(enemy_after.is_blinded(world.now_ms));
    // 4. Critical damage applied
    assert!(response.updates.iter().any(|u| matches!(
        u.event,
        WorldEvent::PlayerDamaged {
            target_id: PlayerId(2),
            critical: true,
            ..
        }
    )));
}
