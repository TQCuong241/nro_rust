#[test]
fn roaming_egg_bosses_stay_in_their_zones_until_defeated() {
    let catalog = active_test_catalog();
    let ids = [crate::roaming_mabu::BOSS_ID, crate::world_bosses::SUPER_ADMIN_BOSS_ID];
    let mut world = World::from_catalog(&catalog).unwrap();
    let report = crate::world_bosses::bootstrap_world_bosses(&mut world, &catalog, &ids);
    assert_eq!(report.spawned, ids.len(), "{:?}", report.warnings);
    let original_zones = ids.map(|id| world.boss_location_of(id).unwrap());

    let updates = world.advance_time(Duration::from_secs(3 * 60 * 60));
    assert!(!updates.iter().any(|update| {
        matches!(update.event, WorldEvent::BossLeft { boss_id, .. } if ids.contains(&boss_id))
    }));

    let status = world.execute(WorldCommand::InspectBosses).unwrap();
    for (id, original_zone) in ids.into_iter().zip(original_zones) {
        assert!(status.updates.iter().any(|update| {
            matches!(update.event, WorldEvent::BossJoined { boss_id, zone, hp, .. }
                if boss_id == id && zone == original_zone && hp > 0)
        }));
    }
}

#[test]
fn roaming_mabu_runtime_respawns_once_on_another_eligible_map_after_five_minutes() {
    let (mut handler, _, running, worker) =
        active_test_runtime(AccountId(96_023), "maburoam", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let id = crate::roaming_mabu::BOSS_ID;
    handler.managed_boss_ids.push(id);
    let catalog = handler.catalog();
    let definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&catalog, id, id).unwrap();
    assert_eq!(definition.phases[0].skills.len(), 2);
    let initial_map = definition.phases[0].map_id;
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: id,
            map_id: initial_map,
            preferred_zone: Some(ZoneId(2)),
            position: None,
        })
        .unwrap();
    handler.tick_roaming_mabu(1_000);
    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: id })
        .unwrap();
    handler.tick_roaming_mabu(2_000);
    handler.tick_roaming_mabu(301_000);
    let inspect = || {
        handler
            .world
            .execute(WorldCommand::InspectBosses)
            .unwrap()
            .updates
            .into_iter()
            .filter_map(|update| match update.event {
                WorldEvent::BossJoined {
                    boss_id,
                    zone,
                    max_hp,
                    head,
                    body,
                    leg,
                    ..
                } if boss_id == id => {
                    assert_eq!(max_hp, 1_000_000_000);
                    assert_eq!((head, body, leg), (421, 422, 423));
                    Some(zone)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(inspect().is_empty());
    handler.tick_roaming_mabu(302_000);
    handler.tick_roaming_mabu(302_000);
    let first = inspect();
    assert_eq!(first.len(), 1);
    assert_ne!(first[0].map_id, initial_map);
    assert!(crate::roaming_mabu::candidate_maps(&catalog).contains(&first[0].map_id));
    assert!(first[0].zone_id.0 >= 2);

    handler
        .world
        .execute(WorldCommand::DespawnBoss { boss_id: id })
        .unwrap();
    handler.tick_roaming_mabu(303_000);
    handler.tick_roaming_mabu(603_000);
    let second = inspect();
    assert_eq!(second.len(), 1);
    assert_ne!(second[0].map_id, first[0].map_id);
}

#[test]
fn roaming_mabu_disabled_roster_does_not_spawn_boss() {
    let (handler, _, running, worker) = active_test_runtime(AccountId(96_024), "mabuoff", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.tick_roaming_mabu(1_000);
    handler.tick_roaming_mabu(1_000_000);
    assert!(
        handler
            .world
            .execute(WorldCommand::InspectBosses)
            .unwrap()
            .updates
            .iter()
            .all(
                |update| !matches!(update.event, WorldEvent::BossJoined { boss_id, .. }
            if boss_id == crate::roaming_mabu::BOSS_ID)
            )
    );
}

#[test]
fn roaming_mabu_catalog_outfits_have_real_animation_assets_and_child_costume_equips() {
    let catalog = active_test_catalog();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    for part_id in [421, 422, 423, 1482, 1483, 1484] {
        let part = &catalog.parts[&part_id];
        let frames: Vec<Vec<i32>> = serde_json::from_str(&part.data).unwrap();
        if part_id == 421 {
            assert_eq!(frames[0][0], 4197);
        }
        for frame in frames {
            if frame[0] > 0 {
                assert!(
                    root.join(format!("icon/x4/{}.png", frame[0])).is_file(),
                    "missing part {part_id} image {}",
                    frame[0]
                );
            }
        }
    }
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(96_026), "mabuskin", |player| {
            player.equipment = vec![ItemStack {
                slot: 5,
                template_id: ItemTemplateId(1601),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            }];
            player.pet = None;
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(
        nro_services::player_appearance_parts(&catalog, &player),
        (1482, 1483, 1484)
    );
}

#[test]
fn roaming_mabu_runtime_owner_pet_and_minion_kills_award_the_correct_items_once() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(96_025), "mabuloot", |player| {
            player.equipment.clear();
            player.pet = None;
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules.clear();
            state.item_drop_rate_percent = 100;
            Ok(())
        })
        .unwrap();
    let catalog = handler.catalog();
    assert_eq!(
        (
            catalog.items[&ItemTemplateId(1601)].head,
            catalog.items[&ItemTemplateId(1601)].body,
            catalog.items[&ItemTemplateId(1601)].leg
        ),
        (1482, 1483, 1484)
    );
    let player = handler.active_player(session.id).unwrap();
    let boss_id = crate::roaming_mabu::BOSS_ID;
    let seed = (0..10_000)
        .find(|seed| {
            crate::roaming_mabu::roll_rewards(&catalog, 0, *seed, 100)
                .drops
                .len()
                == 4
        })
        .unwrap();
    let entropy = seed
        ^ u64::from_le_bytes(player.id.0.to_le_bytes())
        ^ u64::from(boss_id.unsigned_abs()).rotate_left(21);
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let deaths = [
        WorldEvent::BossDamaged {
            player_id: player.id,
            boss_id,
            boss_name: "Mabư".to_owned(),
            skill_id: 0,
            zone,
            boss_position: player.position,
            phase_index: 0,
            boss_max_hp: 1_000_000_000,
            damage: 1,
            hp_remaining: 0,
            attacker_mp: player.mp,
            critical: false,
            died: true,
        },
        WorldEvent::PetBossDamaged {
            master_id: player.id,
            pet_id: PlayerId(-player.id.0),
            skill_template_id: SkillTemplateId(0),
            skill_index: 0,
            skill_id: 0,
            used_at_ms: 1,
            zone,
            boss_position: player.position,
            boss_id,
            boss_name: "Mabư".to_owned(),
            phase_index: 0,
            boss_max_hp: 1_000_000_000,
            damage: 1,
            hp_remaining: 0,
            pet_mp: 100,
            critical: false,
            died: true,
        },
        WorldEvent::EggMinionKilledBoss {
            owner_id: player.id,
            boss_id,
            boss_name: "Mabư".to_owned(),
            phase_index: 0,
            boss_position: player.position,
            zone,
        },
    ];
    for event in deaths {
        let update = WorldUpdate {
            recipients: vec![player.id],
            event,
        };
        let mut response = WorldResponse {
            updates: vec![update.clone(), update],
            ..WorldResponse::default()
        };
        handler.attach_boss_drops_with_entropy(&mut response, || entropy);
        assert_eq!(response.map_items.len(), 4);
        for template_id in [457, 568, 1601, 1705] {
            let drop = response
                .map_items
                .iter()
                .find(|drop| drop.template_id == ItemTemplateId(template_id))
                .unwrap();
            assert_eq!(drop.owner, Some(player.id));
            if template_id == 1705 {
                assert!((10..=20).contains(&drop.quantity));
            } else {
                assert_eq!(drop.quantity, 1);
            }
        }
    }
}
