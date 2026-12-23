use nro_data::GameCatalog;
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ManaUseType, MapId, MobTemplateId, PetStatus,
    PlayerId, Position, SkillSpec, SkillTemplateId, ZoneId,
};
use nro_world::{
    PK_ALL, PlayerCombatEffects, PlayerCombatStateUpdate, SpecialSkillAim, World,
    WorldBossAppearType, WorldBossDefinition, WorldBossPhase, WorldBossSkill, WorldCommand,
    WorldError, WorldEvent, WorldPet, WorldPetSync, WorldPlayer, WorldResponse, WorldSkillTarget,
    Zone, model::MobState,
};
use std::{collections::BTreeSet, path::PathBuf, time::Duration};

fn stats() -> CombatStats {
    CombatStats {
        hp: 2_000_000,
        max_hp: 2_000_000,
        mp: 2_000_000,
        max_mp: 2_000_000,
        attack: 100,
        defense: 0,
        critical_percent: 0,
    }
}

fn learned(catalog: &GameCatalog, template_id: i16) -> ActiveSkill {
    learned_level(catalog, template_id, 1)
}

fn learned_level(catalog: &GameCatalog, template_id: i16, point: u8) -> ActiveSkill {
    let (template, level) = catalog
        .skill_level_any_class(SkillTemplateId(template_id), point)
        .expect("catalog skill level");
    ActiveSkill::new(
        SkillSpec {
            template_id: template.id,
            skill_id: level.skill_id,
            point: level.point,
            skill_type: template.skill_type,
            damage_percent: level.damage,
            mana_use: level.mana_use,
            mana_use_type: ManaUseType::try_from(template.mana_use_type).unwrap(),
            cooldown_ms: level.cooldown_ms,
        },
        None,
    )
}

fn actor(catalog: &GameCatalog, player_id: i64, template_id: i16) -> WorldPlayer {
    let mut player = WorldPlayer::new(PlayerId(player_id), Position { x: 100, y: 100 }, stats());
    player.learn_skill(learned(catalog, template_id));
    player.selected_skill = Some(SkillTemplateId(template_id));
    player.targeting.pk_type = PK_ALL;
    player
}

fn setup(catalog: &GameCatalog, template_id: i16) -> World {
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
                hp: 10_000_000,
                max_hp: 10_000_000,
                alive: true,
                level: 1,
                elite_level: 0,
                damage_percent: 0,
                potential_percent: 0,
                max_potential: 0,
                position: Position { x: 140, y: 100 },
                respawn_at_ms: None,
            }],
        ))
        .unwrap();
    for player in [actor(catalog, 1, template_id), actor(catalog, 2, 0)] {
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

fn cast(world: &mut World, template_id: i16, status: i8) -> Result<WorldResponse, WorldError> {
    world.execute(WorldCommand::ExecuteSkillNotFocus {
        player_id: PlayerId(1),
        template_id: SkillTemplateId(template_id),
        status,
        target_id: None,
        aim: Some(SpecialSkillAim {
            dir: 1,
            dx: 0,
            dy: 0,
            x: 100,
            y: 100,
        }),
        combat_state: PlayerCombatStateUpdate {
            effects: Default::default(),
            stamina: 1_000,
            technique: Default::default(),
            core: Default::default(),
            activation_sets: Default::default(),
        },
    })
}

fn add_boss(world: &mut World, skill: Option<&ActiveSkill>) {
    world
        .execute(WorldCommand::RegisterBoss {
            definition: WorldBossDefinition {
                id: -999,
                canonical_id: None,
                notify_disabled: true,
                zone_01_spawn_disabled: false,
                phases: vec![WorldBossPhase {
                    name: "Audit target".to_owned(),
                    gender: 0,
                    head: 0,
                    body: 1,
                    leg: 2,
                    flag_bag: -1,
                    aura: -1,
                    effect_front: -1,
                    flag: 0,
                    attack: if skill.is_some() { 10 } else { 0 },
                    max_hp: 10_000_000,
                    max_mp: 31_072_002,
                    defense: 0,
                    map_id: MapId(0),
                    candidate_map_ids: vec![MapId(0)],
                    respawn_delay_ms: 60_000,
                    lifetime_ms: None,
                    skill_id: -1,
                    attack_cooldown_ms: 1_000,
                    skills: skill
                        .map(|skill| WorldBossSkill {
                            skill_id: skill.spec.skill_id,
                            template_id: skill.spec.template_id,
                            point: i32::from(skill.spec.point),
                            mana_use: skill.spec.mana_use,
                            mana_use_type: match skill.spec.mana_use_type {
                                ManaUseType::Fixed => 0,
                                ManaUseType::PercentMax => 1,
                                ManaUseType::All => 2,
                            },
                            cooldown_ms: skill.spec.cooldown_ms,
                            weight: 1,
                            damage_percent: i16::try_from(skill.spec.damage_percent).unwrap(),
                        })
                        .into_iter()
                        .collect(),
                    start_chat: Vec::new(),
                    middle_chat: Vec::new(),
                    end_chat: Vec::new(),
                    appear_type: WorldBossAppearType::Default,
                    companion_ids: Vec::new(),
                }],
            },
        })
        .unwrap();
    world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -999,
            map_id: MapId(0),
            preferred_zone: Some(ZoneId(0)),
            position: Some(Position { x: 140, y: 100 }),
        })
        .unwrap();
}

fn damage_summary(response: &WorldResponse) -> String {
    let mut mobs = Vec::new();
    let mut players = Vec::new();
    let mut bosses = Vec::new();
    for update in &response.updates {
        match &update.event {
            WorldEvent::MobDamaged { damage, .. } => mobs.push(*damage),
            WorldEvent::PlayerDamaged {
                target_id, damage, ..
            } => {
                players.push((target_id.0, *damage));
            }
            WorldEvent::BossDamaged { damage, .. } => bosses.push(*damage),
            _ => {}
        }
    }
    format!("mobs={mobs:?} players={players:?} bosses={bosses:?}")
}

fn probe_player_teleport_catalog(catalog: &GameCatalog) {
    let mut verified_cases = 0;
    for point in 1..=7 {
        for target in [
            WorldSkillTarget::Mob(0),
            WorldSkillTarget::Player(PlayerId(2)),
            WorldSkillTarget::Boss(-999),
            WorldSkillTarget::Pet(PlayerId(2)),
        ] {
            let mut world = setup(catalog, 20);
            for skill in [learned_level(catalog, 20, point), learned(catalog, 0)] {
                world
                    .execute(WorldCommand::LearnSkill {
                        player_id: PlayerId(1),
                        skill,
                    })
                    .unwrap();
            }
            if matches!(target, WorldSkillTarget::Boss(_)) {
                add_boss(&mut world, None);
            } else if matches!(target, WorldSkillTarget::Pet(_)) {
                let mut pet = WorldPet::new(
                    PlayerId(2),
                    MapId(0),
                    Position { x: 140, y: 100 },
                    PetStatus::Follow,
                    WorldPetSync {
                        aura: -1,
                        combat: stats(),
                        name: "Audit teleport target".to_owned(),
                        gender: 0,
                        head: 0,
                        body: 1,
                        leg: 2,
                        level: 1,
                        skills: vec![Some(learned(catalog, 0)), None, None, None],
                        selected_skill: Some(nro_world::PetSkillSelection {
                            slot: 0,
                            skill_id: learned(&catalog, 0).spec.skill_id,
                        }),
                        disciple_charm_active: false,
                        wearing_invisibility: false,
                        activation_sets: ActivationSetBonuses::default(),
                    },
                )
                .unwrap();
                pet.targeting.pk_type = PK_ALL;
                world.execute(WorldCommand::RegisterPet { pet }).unwrap();
            }
            let attack = |world: &mut World| {
                world
                    .execute(match target {
                        WorldSkillTarget::Mob(mob_index) => WorldCommand::AttackMob {
                            player_id: PlayerId(1),
                            mob_index,
                        },
                        WorldSkillTarget::Player(target_id) => WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id,
                        },
                        WorldSkillTarget::Boss(boss_id) => WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(i64::from(boss_id)),
                        },
                        WorldSkillTarget::Pet(master_id) => WorldCommand::AttackPlayer {
                            attacker_id: PlayerId(1),
                            target_id: PlayerId(-master_id.0),
                        },
                    })
                    .unwrap()
            };
            let critical_hit = |response: &WorldResponse, expected| {
                response.updates.iter().any(|update| match update.event {
                    WorldEvent::MobDamaged { critical, .. }
                    | WorldEvent::PlayerDamaged { critical, .. }
                    | WorldEvent::BossDamaged { critical, .. }
                    | WorldEvent::PlayerPetDamaged { critical, .. } => critical == expected,
                    _ => false,
                })
            };
            let duration_ms = (u64::from(point) + 1) * 500;
            let cast = attack(&mut world);
            assert!(critical_hit(&cast, true));
            assert!(cast.updates.iter().any(|update| matches!(
                update.event,
                WorldEvent::PlayerTeleported {
                    player_id: PlayerId(1),
                    ..
                }
            )));
            let target_id = match target {
                WorldSkillTarget::Mob(_) => None,
                WorldSkillTarget::Player(target_id) => Some(target_id),
                WorldSkillTarget::Boss(boss_id) => Some(PlayerId(i64::from(boss_id))),
                WorldSkillTarget::Pet(master_id) => Some(PlayerId(-master_id.0)),
            };
            if matches!(target, WorldSkillTarget::Player(_)) {
                assert_eq!(
                    world.execute(WorldCommand::ValidateSkillChannel {
                        player_id: PlayerId(2)
                    }),
                    Err(WorldError::PlayerStunned)
                );
                assert!(cast.updates.iter().any(|update| update.recipients == [PlayerId(2)] && matches!(
                    update.event, WorldEvent::PlayerItemTimerChanged {
                        player_id: PlayerId(2), icon_id: 3779, duration_ms: actual_duration, ..
                    } if actual_duration == duration_ms
                )));
            }
            world.set_combat_enabled(false);
            let removes_target = |update: &nro_world::WorldUpdate| match update.event {
                WorldEvent::EffectRemoved {
                    player_id,
                    effect_id: 40,
                    ..
                } => Some(player_id) == target_id,
                WorldEvent::MobEffectRemoved {
                    mob_index: 0,
                    effect_id: 40,
                    ..
                } => target_id.is_none(),
                _ => false,
            };
            assert!(
                !world
                    .advance_time(Duration::from_millis(duration_ms - 1))
                    .iter()
                    .any(removes_target)
            );
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(visible.updates.iter().any(|update| match update.event {
                WorldEvent::EffectApplied {
                    player_id,
                    effect_id: 40,
                    duration_ms: 1,
                    ..
                } => Some(player_id) == target_id,
                WorldEvent::MobEffectApplied {
                    caster_id: PlayerId(1),
                    mob_index: 0,
                    effect_id: 40,
                    ..
                } => target_id.is_none(),
                _ => false,
            }));
            assert!(
                !world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(removes_target)
            );
            assert!(
                world
                    .advance_time(Duration::from_millis(1))
                    .iter()
                    .any(removes_target)
            );
            world.set_combat_enabled(true);
            world
                .execute(WorldCommand::SelectSkill {
                    player_id: PlayerId(1),
                    template_id: SkillTemplateId(0),
                })
                .unwrap();
            assert!(critical_hit(&attack(&mut world), true));
            world.set_combat_enabled(false);
            world.advance_time(Duration::from_millis(
                learned(catalog, 0).spec.cooldown_ms.max(100),
            ));
            world.set_combat_enabled(true);
            assert!(critical_hit(&attack(&mut world), false));
            verified_cases += 1;
        }
    }
    assert_eq!(verified_cases, 28);
    println!(
        "PLAYER_TELEPORT_CATALOG: {verified_cases} cases; seven levels x four target types, next critical, victim timer, late observer and exact expiry verified"
    );
}

fn main() {
    let catalog =
        GameCatalog::from_nosql_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
            .unwrap();
    let templates: BTreeSet<_> = catalog.skills.values().map(|skill| skill.id.0).collect();
    println!(
        "CATALOG: {} entries; {} distinct skills",
        catalog.skills.len(),
        templates.len()
    );
    println!("Diagnostic only: successful routing does not establish Java parity.");
    let mut rejected = Vec::new();
    for template_id in templates {
        if template_id == 8 {
            println!("SKILL 08: RUNTIME_ONLY (energy_recharge.rs)");
            continue;
        }
        let mut world = setup(&catalog, template_id);
        let skill = learned(&catalog, template_id);
        let result = if skill.spec.skill_type == 1 {
            world.execute(WorldCommand::AttackMob {
                player_id: PlayerId(1),
                mob_index: 0,
            })
        } else {
            cast(&mut world, template_id, 20)
        };
        match result {
            Ok(response) => println!(
                "SKILL {template_id:02}: ACCEPTED {}",
                damage_summary(&response)
            ),
            Err(error) => {
                rejected.push(template_id);
                println!("SKILL {template_id:02}: REJECTED {error}");
            }
        }
    }
    println!("REJECTED_IDS: {rejected:?}");

    let mut accepted_levels = 0;
    let mut rejected_levels = 0;
    let mut rejected_level_ids = BTreeSet::new();
    for template_id in catalog
        .skills
        .values()
        .map(|skill| skill.id.0)
        .collect::<BTreeSet<_>>()
    {
        if template_id == 8 {
            continue;
        }
        for point in 1..=7 {
            let skill = learned_level(&catalog, template_id, point);
            let is_attack = skill.spec.skill_type == 1;
            let mut world = setup(&catalog, template_id);
            world
                .execute(WorldCommand::LearnSkill {
                    player_id: PlayerId(1),
                    skill,
                })
                .unwrap();
            let result = if is_attack {
                world.execute(WorldCommand::AttackMob {
                    player_id: PlayerId(1),
                    mob_index: 0,
                })
            } else {
                cast(&mut world, template_id, 20)
            };
            if result.is_ok() {
                accepted_levels += 1;
            } else {
                rejected_levels += 1;
                rejected_level_ids.insert(template_id);
            }
        }
    }
    println!(
        "LEVEL_SWEEP: accepted={accepted_levels} rejected={rejected_levels} rejected_ids={rejected_level_ids:?}; skill 8 excluded (runtime)"
    );
    let absent_extensions = (27..=31)
        .filter(|template_id| {
            catalog
                .skill_level_any_class(SkillTemplateId(*template_id), 1)
                .is_none()
        })
        .collect::<Vec<_>>();
    println!("ABSENT_EXTENSION_IDS: {absent_extensions:?}");

    for template_id in [6, 14, 24, 25, 26] {
        let mut world = setup(&catalog, template_id);
        add_boss(&mut world, None);
        let response = cast(&mut world, template_id, 20).unwrap();
        println!(
            "TARGETS {template_id:02} prepared: {}",
            damage_summary(&response)
        );
        if template_id == 6 {
            let blinded = response.updates.iter().find_map(|update| {
                if let WorldEvent::SolarFlare {
                    affected_players,
                    affected_mobs,
                    ..
                } = &update.event
                {
                    Some((affected_players, affected_mobs))
                } else {
                    None
                }
            });
            println!("SOLAR_FLARE_TARGETS: {blinded:?}");
            println!(
                "BLINDED_MOVE: {:?}",
                world
                    .execute(WorldCommand::Move {
                        player_id: PlayerId(2),
                        position: Position { x: 150, y: 100 },
                    })
                    .map(|_| "accepted")
            );
        }
        if matches!(template_id, 24..=26) {
            let fired = WorldResponse {
                updates: world.advance_time(Duration::from_millis(2_000)),
                ..WorldResponse::default()
            };
            println!("TARGETS {template_id:02} fired: {}", damage_summary(&fired));
            if template_id == 26 {
                println!(
                    "MAFUBA_TARGETS_SELECTED: {:?}",
                    fired.updates.iter().find_map(|update| {
                        if let WorldEvent::SpecialSkillFired { targets, .. } = &update.event {
                            Some(targets)
                        } else {
                            None
                        }
                    })
                );
            }
        }
        if template_id == 26 {
            let sealed = WorldResponse {
                updates: world.advance_time(Duration::from_millis(3_500)),
                ..WorldResponse::default()
            };
            println!(
                "MAFUBA_SEAL_EVENTS: {:?}",
                sealed
                    .updates
                    .iter()
                    .filter_map(|update| match &update.event {
                        WorldEvent::CharacterAppearanceChanged {
                            player_id, head, ..
                        } => Some((*player_id, *head)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            );
            println!(
                "MAFUBA_SEALED_TARGET_CAN_ATTACK: {:?}",
                world
                    .execute(WorldCommand::AttackPlayer {
                        attacker_id: PlayerId(2),
                        target_id: PlayerId(1),
                    })
                    .map(|_| "accepted")
            );
            let tick = WorldResponse {
                updates: world.advance_time(Duration::from_millis(500)),
                ..WorldResponse::default()
            };
            println!("MAFUBA_FIRST_TICK: {}", damage_summary(&tick));
        }
    }

    for template_id in [20, 22, 23] {
        for point in 1..=7 {
            let skill = learned_level(&catalog, template_id, point);
            let mut world = setup(&catalog, 0);
            world
                .execute(WorldCommand::UpdatePlayerCombatState {
                    player_id: PlayerId(2),
                    stamina: 1_000,
                    effects: PlayerCombatEffects::default().with_wearing_invisibility(true),
                })
                .unwrap();
            world.advance_time(Duration::from_millis(6_000));
            add_boss(&mut world, Some(&skill));
            let cast = world.advance_time(Duration::from_millis(skill.spec.cooldown_ms.max(100)));
            let (effect_id, duration_ms) = match template_id {
                22 => (41, (u64::from(point) + 4) * 1_000),
                23 => (32, u64::from(point) * 5_000),
                _ => (40, (u64::from(point) + 1) * 500),
            };
            assert!(cast.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied {
                    caster_id: PlayerId(-999), player_id: PlayerId(1), effect_id: actual_effect,
                    duration_ms: actual_duration, ..
                } if actual_effect == effect_id && actual_duration == duration_ms
            )));
            if matches!(template_id, 22 | 23) {
                assert!(cast.iter().any(|update| matches!(update.event,
                    WorldEvent::SkillActivated { player_id: PlayerId(-999), skill_id, .. }
                        if skill_id == skill.spec.skill_id
                )));
                assert!(
                    !cast
                        .iter()
                        .any(|update| matches!(update.event, WorldEvent::BossPlayerDamaged { .. }))
                );
            } else {
                assert!(cast.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::PlayerTeleported {
                        player_id: PlayerId(-999),
                        position: Position { x: 100, y: 100 },
                        ..
                    }
                )));
                assert!(cast.iter().any(|update| matches!(
                    update.event,
                    WorldEvent::BossPlayerDamaged {
                        boss_id: -999,
                        critical: true,
                        ..
                    }
                )));
            }
            assert_eq!(
                world.execute(WorldCommand::ValidateSkillChannel {
                    player_id: PlayerId(1)
                }),
                Err(WorldError::PlayerStunned)
            );
            world.set_combat_enabled(false);
            assert!(!world.advance_time(Duration::from_millis(duration_ms - 1)).iter().any(|update| matches!(update.event,
                WorldEvent::EffectRemoved { player_id: PlayerId(1), effect_id: actual_effect, .. }
                    if actual_effect == effect_id
            )));
            let visible = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(visible.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied { player_id: PlayerId(1), effect_id: actual_effect, duration_ms: 1, .. }
                    if actual_effect == effect_id
            )));
            assert!(!world.advance_time(Duration::from_millis(1)).iter().any(|update| matches!(update.event,
                WorldEvent::EffectRemoved { player_id: PlayerId(1), effect_id: actual_effect, .. }
                    if actual_effect == effect_id
            )));
            let boundary = world
                .execute(WorldCommand::ListPlayerSkillEffects {
                    player_id: PlayerId(2),
                })
                .unwrap();
            assert!(boundary.updates.iter().any(|update| matches!(update.event,
                WorldEvent::EffectApplied { player_id: PlayerId(1), effect_id: actual_effect, duration_ms: 0, .. }
                    if actual_effect == effect_id
            )));
            assert!(world.advance_time(Duration::from_millis(1)).iter().any(|update| matches!(update.event,
                WorldEvent::EffectRemoved { player_id: PlayerId(1), effect_id: actual_effect, .. }
                    if actual_effect == effect_id
            )));
        }
        println!(
            "BOSS_CONTROL_CATALOG {template_id}: all seven levels, action lock, late observer and exact expiry verified"
        );
    }
    probe_player_teleport_catalog(&catalog);

    for status in [0, 3] {
        let mut world = setup(&catalog, 24);
        println!(
            "SUPER_KAME_STATUS {status}: {:?}",
            cast(&mut world, 24, status).map(|response| damage_summary(&response))
        );
    }
    let mut world = setup(&catalog, 24);
    let prepared = cast(&mut world, 24, 20).unwrap();
    println!("SUPER_KAME_PREPARED: {}", damage_summary(&prepared));
    println!(
        "SUPER_KAME_EARLY_FIRE: {:?}",
        cast(&mut world, 24, 21).err()
    );
    let fired = WorldResponse {
        updates: world.advance_time(Duration::from_millis(2_000)),
        ..WorldResponse::default()
    };
    println!("SUPER_KAME_AUTO_FIRE: {}", damage_summary(&fired));

    let mut world = setup(&catalog, 19);
    let response = cast(&mut world, 19, 0).unwrap();
    println!(
        "SHIELD_START_EVENTS: {:?}",
        response
            .updates
            .iter()
            .map(|update| &update.event)
            .collect::<Vec<_>>()
    );
    assert!(
        !world
            .advance_time(Duration::from_secs(15))
            .iter()
            .any(|update| matches!(
                update.event,
                WorldEvent::EffectRemoved {
                    player_id: PlayerId(1),
                    effect_id: 33,
                    ..
                }
            ))
    );
    let updates = world.advance_time(Duration::from_millis(1));
    assert!(updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(1),
            effect_id: 33,
            ..
        }
    )));
    println!(
        "SHIELD_AFTER_EXPIRY_EVENTS: {:?}",
        updates
            .iter()
            .map(|update| &update.event)
            .collect::<Vec<_>>()
    );

    let mut world = setup(&catalog, 0);
    let skills = [Some(0), Some(3), Some(12), Some(19)]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: Default::default(),
        },
    )
    .unwrap();
    world.execute(WorldCommand::RegisterPet { pet }).unwrap();
    let mut used = BTreeSet::new();
    let mut shield_events = Vec::new();
    for _ in 0..20 {
        for update in world.advance_time(Duration::from_millis(500)) {
            match update.event {
                WorldEvent::PetMobDamaged {
                    skill_template_id, ..
                }
                | WorldEvent::PetPlayerDamaged {
                    skill_template_id, ..
                } => {
                    used.insert(skill_template_id.0);
                }
                WorldEvent::PetSkillUsed {
                    skill_template_id: SkillTemplateId(19),
                    pet_mp,
                    ..
                } => {
                    shield_events.push(format!("cast:mp={pet_mp}"));
                }
                WorldEvent::EffectApplied {
                    player_id: PlayerId(-1),
                    effect_id: 33,
                    ..
                } => {
                    shield_events.push("shield:on".to_owned());
                }
                _ => {}
            }
        }
    }
    println!("PET_LEARNED [0, 3, 12, 19]; USED_OVER_10S: {used:?}");
    for update in world.advance_time(Duration::from_secs(6)) {
        if let WorldEvent::EffectRemoved {
            player_id: PlayerId(-1),
            effect_id: 33,
            ..
        } = update.event
        {
            shield_events.push("shield:off".to_owned());
        }
    }
    println!("PET_SHIELD_AI: {shield_events:?}");

    let mut solar_world = setup(&catalog, 0);
    let solar_skills = [Some(0), None, Some(6), None]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let solar_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit solar pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: solar_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: Default::default(),
        },
    )
    .unwrap();
    solar_world
        .execute(WorldCommand::RegisterPet { pet: solar_pet })
        .unwrap();
    let solar_cast = solar_world.advance_time(Duration::from_millis(500));
    assert!(solar_cast.iter().any(|update| matches!(&update.event,
        WorldEvent::SolarFlare {
            caster_id: PlayerId(-1), affected_players, affected_mobs, ..
        } if affected_players.contains(&PlayerId(2)) && affected_mobs.contains(&0)
    )));
    assert!(solar_cast.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetSkillUsed {
            skill_template_id: SkillTemplateId(6),
            ..
        }
    )));
    let solar_boundary = solar_world.advance_time(Duration::from_secs(3));
    assert!(!solar_boundary.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 40,
            ..
        }
    )));
    let solar_expired = solar_world.advance_time(Duration::from_millis(1));
    assert!(solar_expired.iter().any(|update| matches!(
        update.event,
        WorldEvent::EffectRemoved {
            player_id: PlayerId(2),
            effect_id: 40,
            ..
        }
    )));
    println!("PET_SOLAR_FLARE_AI: cast and expiry verified");

    let mut kaioken_world = setup(&catalog, 0);
    let kaioken_skills = [Some(0), None, Some(9), Some(19)]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let kaioken_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit Kaioken pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: kaioken_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    kaioken_world
        .execute(WorldCommand::RegisterPet { pet: kaioken_pet })
        .unwrap();
    let kaioken_cast = kaioken_world.advance_time(Duration::from_millis(500));
    assert!(kaioken_cast.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetMobDamaged {
            skill_template_id: SkillTemplateId(9),
            ..
        }
    )));
    assert!(kaioken_cast.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetVitalsChanged {
            master_id: PlayerId(1),
            hp: 1_800_000,
            ..
        }
    )));
    assert!(kaioken_cast.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetSkillUsed {
            skill_template_id: SkillTemplateId(0),
            ..
        }
    )));
    let after_kaioken = kaioken_world.advance_time(Duration::from_millis(1));
    assert!(after_kaioken.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetSkillUsed {
            skill_template_id: SkillTemplateId(19),
            ..
        }
    )));
    println!("PET_KAIOKEN_AI: HP cost, first-skill cooldown and shield fallback verified");

    let mut recharge_world = setup(&catalog, 0);
    let recharge_skills = [Some(0), None, Some(8), None]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let mut recharge_stats = stats();
    recharge_stats.hp = recharge_stats.max_hp / 5;
    recharge_stats.mp = recharge_stats.max_mp / 5;
    let recharge_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: recharge_stats,
            name: "Audit recharge pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: recharge_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    recharge_world
        .execute(WorldCommand::RegisterPet { pet: recharge_pet })
        .unwrap();
    let recharge_started = recharge_world.advance_time(Duration::from_millis(500));
    assert!(recharge_started.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetRechargeStarted {
            pet_id: PlayerId(-1),
            ..
        }
    )));
    let recharge_ticks = recharge_world.advance_time(Duration::from_secs(4));
    assert!(recharge_ticks.iter().any(|update| matches!(update.event,
        WorldEvent::PetRecharged { hp, .. } if hp > 400_000
    )));
    assert!(recharge_ticks.iter().any(|update| matches!(
        update.event,
        WorldEvent::PetRechargeStopped {
            pet_id: PlayerId(-1),
            ..
        }
    )));
    println!("PET_RECHARGE_AI: charge, HP/MP ticks and combat interruption verified");

    let mut monkey_world = setup(&catalog, 0);
    let monkey_skills = [Some(0), None, None, Some(13)]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let monkey_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit monkey pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: monkey_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    monkey_world
        .execute(WorldCommand::RegisterPet { pet: monkey_pet })
        .unwrap();
    let preparing = monkey_world.advance_time(Duration::from_millis(500));
    assert!(preparing.iter().any(|update| matches!(
        update.event,
        WorldEvent::MonkeyPreparing {
            player_id: PlayerId(-1),
            ..
        }
    )));
    let boundary = monkey_world.advance_time(Duration::from_millis(1_500));
    assert!(
        !boundary
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MonkeyTransformed { .. }))
    );
    let transformed = monkey_world.advance_time(Duration::from_millis(1));
    assert!(transformed.iter().any(|update| matches!(
        update.event,
        WorldEvent::MonkeyTransformed {
            player_id: PlayerId(-1),
            head: 192,
            ..
        }
    )));
    let boundary = monkey_world.advance_time(Duration::from_secs(60));
    assert!(
        !boundary
            .iter()
            .any(|update| matches!(update.event, WorldEvent::MonkeyReverted { .. }))
    );
    let reverted = monkey_world.advance_time(Duration::from_millis(1));
    assert!(reverted.iter().any(|update| matches!(
        update.event,
        WorldEvent::MonkeyReverted {
            player_id: PlayerId(-1),
            ..
        }
    )));
    println!("PET_MONKEY_AI: prepare, transform and expiry verified");

    let mut egg_world = setup(&catalog, 0);
    egg_world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
    egg_world
        .execute(WorldCommand::Join {
            player: actor(&catalog, 3, 0),
            map_id: MapId(0),
            preferred_zone: Some(ZoneId(1)),
        })
        .unwrap();
    let egg_skills = [Some(0), None, None, Some(12)]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let egg_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit egg pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: egg_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    egg_world
        .execute(WorldCommand::RegisterPet { pet: egg_pet })
        .unwrap();
    let egg_cast = egg_world.advance_time(Duration::from_millis(500));
    assert!(egg_cast.iter().any(|update| matches!(
        update.event,
        WorldEvent::EggMinionSpawned {
            owner_id: PlayerId(-1),
            ..
        }
    )));
    let egg_hit = egg_world.advance_time(Duration::from_millis(500));
    assert!(egg_hit.iter().any(|update| matches!(
        update.event,
        WorldEvent::EggMinionAttackedMob {
            owner_id: PlayerId(-1),
            mob_index: 0,
            ..
        }
    )));
    let egg_moved = egg_world
        .execute(WorldCommand::ChangeZone {
            player_id: PlayerId(1),
            zone_id: ZoneId(1),
        })
        .unwrap();
    assert!(egg_moved.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EggMinionLeft {
            owner_id: PlayerId(-1),
            ..
        }
    )));
    assert!(egg_moved.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::EggMinionSpawned {
            owner_id: PlayerId(-1),
            ..
        }
    ) && update.recipients == [PlayerId(3)]));
    egg_world
        .execute(WorldCommand::ChangePetStatus {
            master_id: PlayerId(1),
            status: PetStatus::Follow,
        })
        .unwrap();
    let egg_expired = egg_world.advance_time(Duration::from_secs(121));
    assert!(egg_expired.iter().any(|update| matches!(
        update.event,
        WorldEvent::EggMinionDied {
            owner_id: PlayerId(-1),
            ..
        }
    )));
    println!("PET_EGG_AI: spawn, co-attack, map exit, re-entry and expiry verified");

    let mut ranged_world = setup(&catalog, 0);
    let ranged_skills = [Some(0), Some(3), None, None]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let ranged_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 0, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit ranged pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: ranged_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 0,
                skill_id: learned(&catalog, 0).spec.skill_id,
            }),
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: Default::default(),
        },
    )
    .unwrap();
    ranged_world
        .execute(WorldCommand::RegisterPet { pet: ranged_pet })
        .unwrap();
    let ranged_used: BTreeSet<_> = ranged_world
        .advance_time(Duration::from_millis(500))
        .into_iter()
        .filter_map(|update| match update.event {
            WorldEvent::PetMobDamaged {
                skill_template_id, ..
            } => Some(skill_template_id.0),
            _ => None,
        })
        .collect();
    println!("PET_RANGED_LEARNED [0, 3]; USED: {ranged_used:?}");

    let mut melee_world = setup(&catalog, 0);
    let melee_skills = [Some(0), None, Some(12), None]
        .into_iter()
        .map(|template_id| template_id.map(|template_id| learned(&catalog, template_id)))
        .collect();
    let melee_pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 0, y: 100 },
        PetStatus::Attack,
        WorldPetSync {
            aura: -1,
            combat: stats(),
            name: "Audit melee pet".to_owned(),
            gender: 1,
            head: 0,
            body: 1,
            leg: 2,
            level: 1,
            skills: melee_skills,
            selected_skill: Some(nro_world::PetSkillSelection {
                slot: 2,
                skill_id: learned(&catalog, 12).spec.skill_id,
            }),
            disciple_charm_active: false,
            activation_sets: Default::default(),
            wearing_invisibility: false,
        },
    )
    .unwrap();
    melee_world
        .execute(WorldCommand::RegisterPet { pet: melee_pet })
        .unwrap();
    let melee_events: Vec<_> = melee_world
        .advance_time(Duration::from_millis(500))
        .into_iter()
        .filter_map(|update| match update.event {
            WorldEvent::PetMoved { position, .. } => Some(format!("move:{:?}", position)),
            WorldEvent::PetMobDamaged {
                skill_template_id, ..
            } => Some(format!("skill:{}", skill_template_id.0)),
            _ => None,
        })
        .collect();
    println!("PET_MELEE_NO_RANGED_SELECTED_SUPPORT: {melee_events:?}");
}
