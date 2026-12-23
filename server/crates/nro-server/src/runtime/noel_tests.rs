#[test]
fn noel_boss_capsule_once_and_daily_limits() {
    use nro_data::noel::{CANDY, CAPSULE, FIRST};
    let mut count = 0;
    for seed in 0..1000 {
        let mut drops = Vec::new();
        noel::boss_drops(-163, seed, &mut drops);
        let n = drops.iter().filter(|d| d.template_id.0 == CAPSULE).count();
        assert!(n <= 1);
        count += n;
    }
    assert_eq!(count, 200);
    let (h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9217), "Noeltest", None, |_| {});
    let mut p = h.active_player(s.id).unwrap();
    let now = 1797426000000;
    noel::pickup(&mut p, FIRST, 50, now).unwrap();
    assert!(noel::pickup(&mut p, FIRST, 1, now).is_err());
    noel::pickup(&mut p, FIRST + 1, 1, now).unwrap();
    noel::pickup(&mut p, CANDY, 999, now).unwrap();
    assert!(noel::pickup(&mut p, CANDY, 1, now).is_err());
    for n in 1..=6 {
        assert_eq!(
            noel::hard_task(&h.catalog(), &mut p, now).unwrap(),
            n % 3 == 0
        );
    }
    assert_eq!(
        p.inventory
            .iter()
            .filter(|i| i.template_id.0 == CAPSULE)
            .map(|i| i.quantity)
            .sum::<i64>(),
        2
    );
    noel::pickup(&mut p, FIRST, 1, now + 86400000).unwrap();
    assert_eq!(p.item_time.noel.balls, [1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(p.item_time.noel.hard_today, 0);
    assert_eq!(p.item_time.noel.hard_total, 6);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
#[test]
fn noel_full_set_wish_and_exchange() {
    use nro_data::noel::*;
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9218), "Noelgift", None, |_| {});
    h.noel = noel::Noel::for_testing();
    h.noel_change(s, |c, p, now| {
        p.inventory.clear();
        for (id, q) in [
            (CAPSULE, 1),
            (1170, 1),
            (1462, 3),
            (CANDY, 99),
            (CARD, 1),
            (BAG, 1),
        ] {
            noel::give(c, p, id, q, vec![], now)?;
        }
        Ok("test".into())
    });
    h.noel_item(s, CAPSULE);
    let get = || h.active_player(s.id).unwrap();
    let p = get();
    for i in FIRST..=931 {
        assert!(
            p.inventory.iter().any(|x| x.template_id.0 == i),
            "missing {i}: {:?}",
            p.inventory
        );
    }
    h.noel_change(s, |c, p, now| noel::ice_wish(c, p, 0, 3, now, 123));
    assert_eq!(get().inventory, p.inventory);
    h.noel_change(s, |c, p, now| noel::ice_wish(c, p, 4, 1, now, 123));
    assert!(get().inventory.iter().any(|x| {
        x.template_id.0 == 1432
            && x.options
                .iter()
                .any(|o| o.option_id == 101 && o.param == 10)
    }));
    assert!(
        !get()
            .inventory
            .iter()
            .any(|x| (FIRST..=931).contains(&x.template_id.0))
    );
    h.noel_select(s, &get(), NpcTemplateId(21), 0, 1);
    h.noel_select(s, &get(), NpcTemplateId(21), 0, 2);
    h.noel_select(s, &get(), NpcTemplateId(79), 0, 1);
    h.noel_item(s, BAG);
    assert_eq!(get().item_time.noel.scores, [10, 1, 1]);
    h.noel_item(s, BAG);
    assert_eq!(get().item_time.noel.scores, [10, 1, 1]);
    assert!(get().inventory.iter().any(|i| i.template_id.0 == 648));
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn noel_capsule_planet_and_full_bag_rollback() {
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9219), "Noelgear", None, |p| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
        });
    h.noel = noel::Noel::for_testing();
    h.noel_change(s, |c, p, now| {
        noel::give(c, p, 1559, 1, vec![], now)?;
        Ok("OK".into())
    });
    let sel = BagItemSelection::Template(ItemTemplateId(1559));
    h.noel_open_gear(s, sel, 1559, 1);
    assert_eq!(
        h.active_player(s.id).unwrap().inventory[0].template_id.0,
        1559
    );
    h.noel_open_gear(s, sel, 1559, 0);
    let p = h.active_player(s.id).unwrap();
    let i = &p.inventory[0];
    assert!(matches!(
        i.template_id.0,
        555 | 556 | 562 | 563 | 561 | 650 | 651 | 657 | 658 | 656
    ));
    assert!(i.options.iter().any(|o| matches!(o.option_id, 127..=129)));
    h.noel_change(s, |c, p, now| {
        noel::give(c, p, nro_data::noel::CAPSULE, 1, vec![], now)?;
        while p.inventory.len() < p.inventory_capacity {
            noel::give(c, p, 0, 1, vec![], now)?;
        }
        Ok("OK".into())
    });
    let full = h.active_player(s.id).unwrap();
    assert_eq!(full.inventory.len(), full.inventory_capacity);
    h.noel_item(s, nro_data::noel::CAPSULE);
    assert_eq!(h.active_player(s.id).unwrap().inventory, full.inventory);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
#[test]
fn noel_eighth_star_milestones_do_not_unlock_collection_ring() {
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9220), "Noelstar", None, |p| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            p.gems = 1000;
            p.item_time.noel.stars = 6;
        });
    assert_eq!(h.combine_config.read().unwrap().star_limit(), 8);
    h.noel = noel::Noel::for_testing();
    assert_eq!(h.combine_config.read().unwrap().star_limit(), 8);
    h.noel_change(s, |c, p, now| {
        noel::give(
            c,
            p,
            0,
            1,
            vec![
                ItemOption {
                    option_id: 107,
                    param: 8,
                },
                ItemOption {
                    option_id: 102,
                    param: 7,
                },
                ItemOption {
                    option_id: 228,
                    param: 8,
                },
            ],
            now,
        )?;
        noel::give(
            c,
            p,
            1431,
            1,
            vec![ItemOption {
                option_id: 100,
                param: 10,
            }],
            now,
        )?;
        Ok("OK".into())
    });
    let get = || h.active_player(s.id).unwrap();
    h.handle_ep_sao_combine(s, 0, 1);
    assert_eq!(get().item_time.noel.stars, 7);
    h.noel_select(s, &get(), NpcTemplateId(21), 6, 1);
    let first = get();
    assert_eq!(first.item_time.noel.milestones, 31);
    assert!(!first.item_time.noel.has_ice_ring());
    assert_eq!(first.item_time.noel.blue_boxes, 3);
    h.noel_select(s, &get(), NpcTemplateId(21), 6, 1);
    assert_eq!(get().inventory, first.inventory);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn noel_real_summon_consumes_one_complete_set_only_once() {
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9221), "Noelwish", None, |p| {
            p.map_id = MapId(0);
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
        });
    h.noel = noel::Noel::for_testing();
    let get = || h.active_player(s.id).unwrap();
    h.noel_change(s, |c, p, now| {
        for i in 925..=931 {
            noel::give(c, p, i, 2, vec![], now)?;
        }
        Ok("OK".into())
    });
    h.handle_shenron_summon_selection(
        s,
        &get(),
        BagItemSelection::Template(ItemTemplateId(925)),
        noel::ICE,
        1,
    );
    assert_eq!(get().inventory.iter().map(|i| i.quantity).sum::<i64>(), 14);
    h.handle_shenron_confirmation(s, &get(), noel::ICE, 4, 0, 0);
    let after = get();
    assert!(after.inventory.iter().any(|i| {
        i.template_id.0 == 1431
            && i.options
                .iter()
                .any(|o| o.option_id == 100 && o.param == 10)
    }));
    assert_eq!(
        after
            .inventory
            .iter()
            .filter(|i| (925..=931).contains(&i.template_id.0) && i.quantity == 1)
            .count(),
        7
    );
    h.handle_shenron_confirmation(s, &get(), noel::ICE, 4, 0, 0);
    assert_eq!(get().inventory, after.inventory);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
#[test]
fn noel_map_toggle_is_idempotent() {
    let catalog = active_test_catalog();
    let mut world = World::from_catalog(&catalog).unwrap();
    let before = world.mob_count();
    let spawns = nro_data::noel::SNOW_MAPS
        .into_iter()
        .filter_map(|id| {
            let map = catalog.maps.get(&MapId(id))?;
            let snow = nro_data::noel::snow_spawn(map)?;
            Some((
                map.id,
                map.mob_spawns.len() as i16,
                snow.position,
                snow.max_hp,
                snow.level,
            ))
        })
        .collect::<Vec<_>>();
    assert!(!spawns.is_empty());
    world
        .execute(WorldCommand::NoelMobs {
            spawns: spawns.clone(),
            active: true,
        })
        .unwrap();
    let after = world.mob_count();
    assert!(after > before);
    world
        .execute(WorldCommand::NoelMobs {
            spawns: spawns.clone(),
            active: true,
        })
        .unwrap();
    assert_eq!(world.mob_count(), after);
    world
        .execute(WorldCommand::NoelMobs {
            spawns: spawns.clone(),
            active: false,
        })
        .unwrap();
    world
        .execute(WorldCommand::NoelMobs {
            spawns,
            active: false,
        })
        .unwrap();
    assert_eq!(world.mob_count(), before);
}
#[test]
fn noel_payout_top_once_after_close_both_destruct_choices() {
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9222), "Noelwin", None, |p| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            p.item_time.noel.scores = [1, 21000, 41250];
        });
    let dir = std::env::temp_dir().join(format!("nro-noel-payout-{}", unix_time_nanos()));
    h.noel = noel::Noel::new(&dir);
    h.noel
        .update(
            &[
                ("start_sec".into(), "1577836800".into()),
                ("end_sec".into(), "1577836860".into()),
            ]
            .into(),
            true,
        )
        .unwrap();
    let get = || h.active_player(s.id).unwrap();
    h.update_player_ranking_snapshot(&get());
    for board in 0..3 {
        h.noel_select(s, &get(), NpcTemplateId(21), 7, board);
        let first = get();
        assert_ne!(first.item_time.noel.claimed & (1 << board), 0);
        h.noel_select(s, &get(), NpcTemplateId(21), 7, board);
        assert_eq!(first.inventory, get().inventory);
    }
    assert_eq!(get().item_time.noel.destruction, 2);
    assert_eq!(
        get()
            .inventory
            .iter()
            .filter(|i| i.template_id.0 == 1283)
            .map(|i| i.quantity)
            .sum::<i64>(),
        420
    );
    assert_eq!(
        get()
            .inventory
            .iter()
            .filter(|i| i.template_id.0 == nro_data::noel::ARMOR)
            .count(),
        2
    );
    for choice in [0, 2, 3] {
        h.noel_select(s, &get(), NpcTemplateId(21), 8, choice);
    }
    assert_eq!(get().item_time.noel.destruction, 0);
    assert!(get().inventory.iter().any(|i| i.template_id.0 == 650));
    assert!(get().inventory.iter().any(|i| i.template_id.0 == 657));
    assert!(!get().inventory.iter().any(|i| i.template_id.0 == 658));
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    std::fs::remove_file(dir.join("noel-2026-top100.json")).unwrap();
    std::fs::remove_file(dir.join("noel-2026.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn noel_gift_boxes_ten_percent_all_costumes_equip_with_stats() {
    use nro_data::noel::*;
    use nro_services::{ItemTransferKind, transfer_item};
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9223), "Noelbox", None, |p| {
            p.equipment.clear();
            p.base_damage = 100;
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    h.noel = noel::Noel::for_testing();
    let c = h.catalog();
    for source in [GIFT_BOX, CHEST] {
        let mut counts = [0; 7];
        let mut permanent = 0;
        let mut old = [0; 3];
        for seed in 0..700u64 {
            h.noel_change(s, |c, p, now| {
                p.inventory.clear();
                p.inventory_slot_created_at_ms.fill(0);
                noel::give(c, p, source, 1, vec![], now)?;
                Ok("test".into())
            });
            h.noel_item_with_seed(s, source, seed);
            let mut p = h.active_player(s.id).unwrap();
            let reward_slot = if source == GIFT_BOX {
                assert_eq!(p.inventory.len(), 2);
                assert_eq!(p.inventory[0].template_id.0, 457);
                assert_eq!(p.inventory[0].quantity, GIFT_BOX_GOLD_BARS);
                1usize
            } else {
                assert_eq!(p.inventory.len(), 1);
                0usize
            };
            let item = &p.inventory[reward_slot];
            let id = item.template_id.0;
            assert_ne!(id, source);
            assert_eq!(item.quantity, 1);
            assert_eq!(p.item_time.noel.scores, [0; 3]);
            match id {
                922 => old[0] += 1,
                923 => old[1] += 1,
                745 => old[2] += 1,
                1166..=1169 => (),
                FIRST_COSTUME..=LAST_COSTUME => {
                    let index = (id - FIRST_COSTUME) as usize;
                    counts[index] += 1;
                    let template = &c.items[&item.template_id];
                    assert_eq!(template.name, COSTUME_NAMES[index]);
                    assert_eq!(template.icon_id, 31740 + index as i16 * 34);
                    assert!(!template.is_up_to_up);
                    assert_eq!(template.gender, 3);
                    for option_id in [50, 77, 103] {
                        assert!(
                            item.options
                                .iter()
                                .any(|o| o.option_id == option_id && o.param == 30)
                        );
                    }
                    let lines = item
                        .options
                        .iter()
                        .filter(|o| !matches!(o.option_id, 50 | 77 | 103 | 93))
                        .map(|o| o.option_id)
                        .collect::<std::collections::BTreeSet<_>>();
                    assert_eq!(lines.len(), 5);
                    if let Some(days) = item.options.iter().find(|o| o.option_id == 93) {
                        assert!(matches!(days.param, 7 | 14 | 21 | 30));
                    } else {
                        permanent += 1;
                    }
                    let now = unix_time_millis();
                    let before = p.derived_stats_at(now);
                    let options = item.options.clone();
                    transfer_item(&c, &mut p, ItemTransferKind::BagToBody, reward_slot, now).unwrap();
                    let costume = p.equipment.iter().find(|i| i.slot == 5).unwrap();
                    assert_eq!(costume.options, options);
                    assert_eq!(
                        nro_services::equipped_player_parts(&c, &p),
                        (template.body, template.leg)
                    );
                    let after = p.derived_stats_at(now);
                    assert!(
                        after.attack > before.attack
                            && after.max_hp > before.max_hp
                            && after.max_mp > before.max_mp,
                        "{id}: {before:?} -> {after:?}"
                    );
                }
                _ => panic!("unexpected reward {id}"),
            }
        }
        let expected_each = if source == GIFT_BOX { 50 } else { 10 };
        assert_eq!(counts, [expected_each; 7]);
        assert!(permanent > 0 && permanent < expected_each * 7);
        assert_eq!(
            old,
            if source == GIFT_BOX {
                [105, 0, 70]
            } else {
                [0, 70, 0]
            }
        );
        h.noel_change(s, |c, p, now| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            noel::give(c, p, source, 2, vec![], now)?;
            while p.inventory.len() < p.inventory_capacity {
                noel::give(c, p, 0, 1, vec![], now)?;
            }
            Ok("test".into())
        });
        let full = h.active_player(s.id).unwrap();
        assert_eq!(full.inventory.len(), full.inventory_capacity);
        h.noel_item_with_seed(s, source, 0);
        assert_eq!(h.active_player(s.id).unwrap().inventory, full.inventory);
    }
}

#[test]
fn noel_boss_map_drops_replace_pumpkins_on_last_phase_only() {
    use crate::custom_world_bosses::{LUFFY_BOSS_ID, LY_MO_UYEN_BOSS_ID, VUONG_LAM_BOSS_ID};
    use nro_data::noel::CAPSULE;
    use nro_domain::santa_consumables::PUMPKIN_CAPSULE_TEMPLATE_ID as PUMPKIN;
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9224), "Noelboss", None, |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let p = h.active_player(s.id).unwrap();
    let zone = ZoneKey {
        map_id: p.map_id,
        zone_id: p.zone_id,
    };
    let kill = |h: &RuntimeHandler, boss_id: i32, phase_index: usize, seed: u64| {
        let canonical = h.canonical_instance_boss_id(boss_id);
        let event = WorldEvent::EggMinionKilledBoss {
            owner_id: p.id,
            boss_id,
            boss_name: "Noel".to_owned(),
            phase_index,
            boss_position: p.position,
            zone,
        };
        let mut response = WorldResponse {
            updates: vec![
                WorldUpdate {
                    recipients: vec![p.id],
                    event
                };
                2
            ],
            ..WorldResponse::default()
        };
        let mut rolls = 0;
        h.attach_boss_drops_with_entropy(&mut response, || {
            rolls += 1;
            seed ^ u64::from_le_bytes(p.id.0.to_le_bytes())
                ^ u64::from(canonical.unsigned_abs()).rotate_left(21)
        });
        assert_eq!(rolls, 1);
        let mut pumpkin = 0;
        let mut ice = 0;
        for item in &response.map_items {
            if item.template_id == PUMPKIN {
                pumpkin += 1;
            }
            if item.template_id.0 == CAPSULE {
                assert_eq!(item.owner, Some(p.id));
                assert_eq!(item.quantity, 1);
                ice += 1;
            }
        }
        (pumpkin, ice)
    };
    for boss in [VUONG_LAM_BOSS_ID, LY_MO_UYEN_BOSS_ID, LUFFY_BOSS_ID] {
        let seed = (0..1000)
            .find(|&n| {
                n % 5 == 0
                    && crate::custom_world_bosses::roll_rewards(
                        &h.catalog(),
                        boss,
                        0,
                        n,
                        100,
                        true,
                        nro_domain::Gender::Earth,
                    )
                        .drops
                        .iter()
                        .any(|d| d.template_id == PUMPKIN)
            })
            .unwrap();
        h.noel = noel::Noel::default();
        assert_eq!(kill(&h, boss, 0, seed), (1, 0));
        h.noel = noel::Noel::for_testing();
        assert_eq!(kill(&h, boss, 0, seed), (0, 1));
        assert_eq!(kill(&h, boss, 0, seed + 1), (0, 0));
    }
    for boss in [-163, -157, -158] {
        for n in 0..5 {
            assert_eq!(
                kill(&h, boss, 0, n),
                (0, usize::from(n == 0)),
                "{boss} roll {n}"
            );
        }
    }
    let legacy = nro_content::LegacyBossCatalog::from_catalog(&h.catalog());
    let multi = legacy
        .manifests()
        .iter()
        .copied()
        .find(|m| {
            m.phases.len() > 1 && !crate::world_bosses::is_karin_or_training_boss(m.legacy_id)
        })
        .unwrap();
    assert_eq!(kill(&h, multi.legacy_id, 0, 5), (0, 0));
    assert_eq!(kill(&h, multi.legacy_id, multi.phases.len() - 1, 5), (0, 1));
    assert_eq!(
        kill(&h, crate::world_bosses::THAN_MEO_KARIN_BOSS_ID, 0, 5),
        (0, 0)
    );
    h.scheduled.lock().unwrap().clan_instances.bosses.insert(
        -909091,
        InstanceBossRegistration {
            canonical_id: -4,
            clan_id: nro_domain::ClanId(12),
            zone_id: p.zone_id,
            kind: ClanInstanceKind::RedRibbon,
        },
    );
    assert_eq!(kill(&h, -909091, 0, 5), (0, 1));
}

#[test]
fn noel_reindeer_ten_separate_zones_relocate_and_leave_on_disable() {
    let (mut h, _, running, worker) =
        active_test_runtime_with_repo(AccountId(9225), "Noelzone", None, |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let dir = std::env::temp_dir().join(format!(
        "nro-noel-zones-{}-{}",
        std::process::id(),
        unix_time_millis()
    ));
    h.noel = noel::Noel::new(&dir);
    let roster = || {
        h.world
            .execute(WorldCommand::InspectBosses)
            .unwrap()
            .updates
            .into_iter()
            .filter_map(|update| match update.event {
                WorldEvent::BossJoined { boss_id, zone, .. }
                    if h.canonical_instance_boss_id(boss_id) == -163 =>
                {
                    Some((boss_id, zone))
                }
                _ => None,
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let now = 1797426000000;
    h.tick_noel(now);
    let first = roster();
    assert_eq!(first.len(), 10, "{first:?}");
    assert_eq!(
        first
            .values()
            .copied()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        10
    );
    let (&id, &zone) = first.iter().next().unwrap();
    assert_ne!(id, -163);
    h.noel.mark_reindeer_death(id, zone, now);
    h.tick_noel(now + 59_000);
    assert_eq!(first, roster());
    h.tick_noel(now + 60_000);
    let second = roster();
    assert_eq!(second.len(), 10);
    assert_ne!(second[&id], zone);
    h.noel
        .update(
            &[("enabled".into(), "false".into())].into_iter().collect(),
            false,
        )
        .unwrap();
    h.tick_noel(now + 61_000);
    assert!(roster().is_empty());
    assert_eq!(h.canonical_instance_boss_id(id), id);
    h.noel
        .update(
            &[("enabled".into(), "true".into())].into_iter().collect(),
            false,
        )
        .unwrap();
    h.tick_noel(now + 62_000);
    assert_eq!(roster().len(), 10);
    std::fs::remove_file(dir.join("noel-2026.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn noel_clan_points_for_all_new_bosses_and_each_reindeer() {
    let clan_id = ClanId(9226);
    let (h, s, running, worker) =
        active_test_runtime(AccountId(9226), "Noelclan", |p| p.clan_id = Some(clan_id));
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let id = h.active_player(s.id).unwrap().id;
    let mut count = 0;
    let mut all = vec![
        clan_hunt_manifest(&h, -157),
        clan_hunt_manifest(&h, -158),
        &crate::roaming_mabu::MANIFEST,
    ];
    all.extend(crate::custom_world_bosses::ALL_MANIFESTS);
    all.extend(std::iter::repeat_n(clan_hunt_manifest(&h, -163), 10));
    for boss in all {
        h.record_clan_boss_kill(id, boss, boss.phases.len() - 1, unix_time_millis());
        count += 1;
        let clan = h.clans.lock().unwrap()[&clan_id].clone();
        assert_eq!(clan.clan_point, count, "{}", boss.source);
        assert_eq!(clan.members[0].clan_point, count);
    }
}

#[test]
fn noel_collection_unique_across_boxes_unlocks_ring_and_redeems_once() {
    use nro_data::noel::{FIRST_COSTUME, GIFT_BOX, CHEST};
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9290), "Noelalbum", None, |p| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
        });
    let _runtime = QuestFarmRuntimeGuard { running, worker: Some(worker) };
    h.noel = noel::Noel::for_testing();
    let get = || h.active_player(s.id).unwrap();
    let npc = NpcTemplateId(21);
    let open = |index: u64, source: i16| {
        h.noel_change(s, |c,p,now| {
            noel::give(c,p,source,1,vec![],now)?;
            Ok("OK".into())
        });
        h.noel_item_with_seed(s,source,index*100)
    };
    open(0, CHEST);
    open(0, GIFT_BOX);
    assert_eq!(get().item_time.noel.costume_mask, 1);
    assert_eq!(get().item_time.noel.dup_points, 1);
    let menu = h.noel_select(s,&get(),npc,0,5);
    let (_, text, _) = decode_npc_menu(&menu[0]);
    assert!(text.contains("1/7") && text.contains("Shinobu") && !text.contains("Rengoku"));
    let before = get();
    h.noel_select(s,&before,npc,10,0);
    assert_eq!(before, get());
    for i in 1..6 {
        open(i, if i%2==0 {CHEST} else {GIFT_BOX});
    }
    assert!(!get().item_time.noel.has_ice_ring());
    let replies = open(6, GIFT_BOX);
    let p = get();
    assert!(p.item_time.noel.has_ice_ring());
    assert_eq!(p.item_time.noel.costume_mask, 127);
    assert!(replies.iter().any(|m| m.command==127 && m.payload.last()==Some(&9)));
    assert_eq!(nro_services::encode_player_aura(&h.catalog(),&p).payload.last(),Some(&9));
    let menu = h.noel_select(s, &p, npc, 0, 5);
    let (_, text, options) = decode_npc_menu(&menu[0]);
    assert!(text.contains("7/7"));
    assert_eq!(options.len(),8);
    assert_eq!(options[3],"Giyu");
    let confirm = h.noel_select(s, &p, npc, 9, 3);
    assert!(decode_npc_menu(&confirm[0]).1.contains("Giyu"));
    h.noel_select(s,&p,npc,13,1);
    assert_eq!(get(),p);
    h.noel_select(s,&p,npc,13,0);
    let after = get();
    assert_eq!(after.item_time.noel.chosen_costume,4);
    assert_eq!(after.inventory.len(),p.inventory.len()+1);
    let reward = after.inventory.last().unwrap();
    assert_eq!(reward.template_id.0,FIRST_COSTUME+3);
    assert_eq!(reward.options.len(),8);
    assert!(!reward.options.iter().any(|o|o.option_id==93));
    for id in [50,77,103] {
        assert!(reward.options.iter().any(|o|o.option_id==id && (35..=40).contains(&o.param)));
    }
    // Even a stale confirmation for a different costume must be harmless.
    h.noel_select(s,&p,npc,10,0);
    assert_eq!(get(),after);
    let mut next = after;
    noel::daily(&mut next,unix_time_millis()+86_400_000);
    assert!(next.item_time.noel.collection_complete());
    assert_eq!(next.item_time.noel.chosen_costume,4);
}

#[test]
fn noel_collection_full_bag_rollback_then_claim_every_choice() {
    use nro_data::noel::{FIRST_COSTUME, GIFT_BOX};
    let (mut h,s,running,worker)=active_test_runtime_with_repo(AccountId(9291),"Noelbag",None,|p|{
        p.inventory.clear();
        p.inventory_slot_created_at_ms.fill(0);
    });
    let _runtime=QuestFarmRuntimeGuard{running,worker:Some(worker)};
    h.noel=noel::Noel::for_testing();
    let get=||h.active_player(s.id).unwrap();
    h.noel_change(s,|c,p,now|{
        p.item_time.noel.costume_mask=63;
        noel::give(c,p,GIFT_BOX,2,vec![],now)?;
        while p.inventory.len()<p.inventory_capacity{noel::give(c,p,0,1,vec![],now)?;}
        Ok("test".into())
    });
    let before=get();
    h.noel_item_with_seed(s,GIFT_BOX,600);
    assert_eq!(get(),before);
    h.noel_change(s,|_,p,_|{
        p.item_time.noel.costume_mask=127;
        Ok("test".into())
    });
    let full=get();
    h.noel_select(s,&full,NpcTemplateId(21),16,0);
    assert_eq!(get(),full);
    for i in 0..7 {
        h.noel_change(s,|_,p,_|{
            p.item_time.noel.chosen_costume=0;
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            Ok("test".into())
        });
        h.noel_select(s,&get(),NpcTemplateId(21),10+i,0);
        let p=get();
        assert_eq!(p.item_time.noel.chosen_costume,i+1);
        assert_eq!(p.inventory[0].template_id.0,FIRST_COSTUME+i16::from(i));
        assert!(!p.inventory[0].options.iter().any(|o|o.option_id==93));
    }
}

#[test]
fn noel_drill_reaches_eight_and_refuses_nine_without_charging() {
    let (mut h,s,running,worker)=active_test_runtime_with_repo(AccountId(9292),"Noelcap",None,|p|{
        flat_crystal_fixture(p,16,6);
        p.map_id=MapId(5);
        p.gems=1000;
        p.gold=1_000_000_000;
    });
    let _runtime=QuestFarmRuntimeGuard{running,worker:Some(worker)};
    h.noel=noel::Noel::for_testing();
    h.combine_config.write().unwrap().pha_le_hoa_ratios=[100.0;8];
    let get=||h.active_player(s.id).unwrap();
    open_npc(&h,s,BA_HAT_MIT_NPC_ID);
    select_npc(&h,s,BA_HAT_MIT_NPC_ID,0);
    select_npc(&h,s,BA_HAT_MIT_NPC_ID,0);
    select_npc(&h,s,BA_HAT_MIT_NPC_ID,1);
    let opened=select_npc(&h,s,BA_HAT_MIT_NPC_ID,0);
    assert!(opened.contains(&Message::new(-81,vec![10,1,8])));
    let (_,summary,_)=request_auto_crystal(&h,s,8,&[(0,0)]);
    assert!(summary.contains("8/8"),"{summary}");
    let full=get();
    assert_eq!(RuntimeHandler::crystal_star_state(&full.inventory[0]),(0,8));
    assert_eq!(full.item_time.noel.stars,0);
    assert_eq!(full.gold,710_000_000);
    let (_,summary,_)=request_auto_crystal(&h,s,9,&[(0,0)]);
    assert!(summary.contains("không hợp lệ"),"{summary}");
    assert_eq!(full,get());
    h.handle_pha_le_hoa_combine(s,&full,0,1);
    assert_eq!(full,get());
}

#[test]
fn noel_collection_passives_vip_and_tinh_hoa_workshop() {
    use nro_data::noel::FIRST_COSTUME;
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9293), "Noelvip", None, |p| {
            p.equipment.clear();
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            p.base_hp = 10_000;
            p.base_mp = 10_000;
            p.base_damage = 1_000;
        });
    let _runtime = QuestFarmRuntimeGuard { running, worker: Some(worker) };
    h.noel = noel::Noel::for_testing();
    let get = || h.active_player(s.id).unwrap();
    let npc = NpcTemplateId(21);

    // 1. Passive stats scale at 3/7 (+3%), 5/7 (+6%), 7/7 (+10% HP/KI/SĐ + 5% STCM) even unequipped.
    let now = unix_time_millis();
    let base_stats = get().derived_stats_at(now);
    let base_tech = get().combat_technique_bonuses_at(now);
    for (mask, expected_pct, expected_stcm) in [
        (0b000_0111u8, 3i64, 0i16),
        (0b001_1111u8, 6i64, 0i16),
        (0b111_1111u8, 10i64, 50i16),
    ] {
        h.noel_change(s, |_, p, _| {
            p.item_time.noel.costume_mask = mask;
            Ok("ok".into())
        });
        let p = get();
        let st = p.derived_stats_at(now);
        let tech = p.combat_technique_bonuses_at(now);
        assert_eq!(st.max_hp, base_stats.max_hp + base_stats.max_hp * expected_pct / 100);
        assert_eq!(st.max_mp, base_stats.max_mp + base_stats.max_mp * expected_pct / 100);
        assert_eq!(st.attack, base_stats.attack + base_stats.attack * expected_pct / 100);
        assert_eq!(tech.critical_damage_percent, base_tech.critical_damage_percent + expected_stcm);
    }

    // 2. Claim 7/7 VIP Trụ Cột and equip a timed copy first -> workshop must refuse without spending Tinh Hoa.
    h.noel_change(s, |_, p, _| {
        p.item_time.noel.dup_points = 20;
        p.equipment.push(nro_domain::ItemStack {
            slot: 5,
            template_id: ItemTemplateId(FIRST_COSTUME),
            quantity: 1,
            created_at_ms: 0,
            options: vec![
                ItemOption { option_id: 50, param: 30 },
                ItemOption { option_id: 77, param: 30 },
                ItemOption { option_id: 103, param: 30 },
                ItemOption { option_id: 93, param: 7 },
            ],
        });
        Ok("ok".into())
    });
    let before_timed = get();
    h.noel_select(s, &before_timed, npc, 17, 0);
    h.noel_select(s, &before_timed, npc, 17, 1);
    assert_eq!(get().item_time.noel.dup_points, 20);

    // 3. Equip the permanent VIP Trụ Cột claimed from 7/7.
    h.noel_select(s, &get(), npc, 10, 0);
    let claimed = get().inventory.last().unwrap().clone();
    let base_sd = claimed.options.iter().find(|o| o.option_id == 50).unwrap().param;
    let base_hp = claimed.options.iter().find(|o| o.option_id == 77).unwrap().param;
    let base_ki = claimed.options.iter().find(|o| o.option_id == 103).unwrap().param;
    assert!((35..=40).contains(&base_sd));
    assert!((35..=40).contains(&base_hp));
    assert!((35..=40).contains(&base_ki));
    h.noel_change(s, |_, p, _| {
        let mut eq = claimed.clone();
        eq.slot = 5;
        p.equipment.retain(|i| i.slot != 5);
        p.equipment.push(eq);
        Ok("ok".into())
    });

    // 4. Reroll 5 VIP lines (2 Tinh Hoa) -> keeps 50/77/103, 5 distinct high-tier options.
    let before_reroll = get();
    h.noel_select(s, &before_reroll, npc, 17, 0);
    let after_reroll = get();
    assert_eq!(after_reroll.item_time.noel.dup_points, 18);
    let eq = after_reroll.equipment.iter().find(|i| i.slot == 5).unwrap();
    assert_eq!(eq.options.iter().find(|o| o.option_id == 50).unwrap().param, base_sd);
    assert_eq!(eq.options.iter().find(|o| o.option_id == 77).unwrap().param, base_hp);
    assert_eq!(eq.options.iter().find(|o| o.option_id == 103).unwrap().param, base_ki);
    let bonus_opts: Vec<_> = eq
        .options
        .iter()
        .filter(|o| crate::custom_world_bosses::SPECIAL_COSTUME_BONUS_OPTION_IDS.contains(&o.option_id))
        .collect();
    assert_eq!(bonus_opts.len(), 5);
    for opt in &bonus_opts {
        let min_expected = match opt.option_id {
            14 => 6,
            94 => 12,
            101 => 20,
            _ => 10,
        };
        assert!(opt.param >= min_expected, "low VIP option: {opt:?}");
    }

    // 5. Upgrade 5 times (3 Tinh Hoa each = 15 Tinh Hoa -> 3 left), 6th attempt refused at cap without charging.
    for lvl in 1..=5 {
        let cur = get();
        h.noel_select(s, &cur, npc, 17, 1);
        let next = get();
        assert_eq!(next.item_time.noel.dup_points, 18 - (lvl as u16) * 3);
        let eq = next.equipment.iter().find(|i| i.slot == 5).unwrap();
        assert_eq!(eq.options.iter().find(|o| o.option_id == 72).unwrap().param, lvl);
        assert_eq!(eq.options.iter().find(|o| o.option_id == 50).unwrap().param, base_sd + lvl);
        assert_eq!(eq.options.iter().find(|o| o.option_id == 77).unwrap().param, base_hp + lvl);
        assert_eq!(eq.options.iter().find(|o| o.option_id == 103).unwrap().param, base_ki + lvl);
    }
    let at_cap = get();
    assert_eq!(at_cap.item_time.noel.dup_points, 3);
    h.noel_select(s, &at_cap, npc, 17, 1);
    assert_eq!(get(), at_cap);
}

#[test]
fn noel_ice_wish_pet_skill_1_respects_pet_type_including_admin_forms() {
    use nro_data::noel::FIRST;
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9294), "Noelpetsk", None, |p| {
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
            let mut pet = basic_pet_snapshot(1);
            pet.skills = vec![
                LearnedSkill { template_id: SkillTemplateId(0), point: 1, last_used_at_ms: 0, current_level: 0 },
                LearnedSkill { template_id: SkillTemplateId(1), point: 1, last_used_at_ms: 0, current_level: 0 },
                LearnedSkill { template_id: SkillTemplateId(6), point: 1, last_used_at_ms: 0, current_level: 0 },
                LearnedSkill { template_id: SkillTemplateId(13), point: 1, last_used_at_ms: 0, current_level: 0 },
            ];
            p.pet = Some(pet);
        });
    let _runtime = QuestFarmRuntimeGuard { running, worker: Some(worker) };
    h.noel = noel::Noel::for_testing();
    let get = || h.active_player(s.id).unwrap();

    // Non-admin pets (0 normal, 1 Mabu, 9 Adr): slot 0 only rolls [0, 2, 4], never 17 (Liên Hoàn) or 9 (Kaioken).
    for type_pet in [0i8, 1, 9] {
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0u64..12 {
            h.noel_change(s, |c, p, now| {
                p.pet.as_mut().unwrap().type_pet = type_pet;
                p.pet.as_mut().unwrap().skills[0].template_id = SkillTemplateId(0);
                for id in FIRST..=931 {
                    noel::give(c, p, id, 1, vec![], now)?;
                }
                noel::ice_wish(c, p, 3, 0, now, seed)
            });
            let got = get().pet.unwrap().skills[0].template_id.0;
            assert!(matches!(got, 2 | 4), "type_pet={type_pet} got unexpected skill 1: {got}");
            seen.insert(got);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![2, 4]);
    }

    // Admin pets (11 Broly form & 12 transformed form): slot 0 rolls [2, 4, 17, 9] when starting from 0,
    // and excludes 9 if slot 2 already has Kaioken (9).
    for type_pet in [11i8, 12] {
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0u64..12 {
            h.noel_change(s, |c, p, now| {
                p.pet.as_mut().unwrap().type_pet = type_pet;
                p.pet.as_mut().unwrap().skills[0].template_id = SkillTemplateId(0);
                p.pet.as_mut().unwrap().skills[2].template_id = SkillTemplateId(6);
                for id in FIRST..=931 {
                    noel::give(c, p, id, 1, vec![], now)?;
                }
                noel::ice_wish(c, p, 3, 0, now, seed)
            });
            seen.insert(get().pet.unwrap().skills[0].template_id.0);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![2, 4, 9, 17], "type_pet={type_pet}");

        // With Kaioken (9) already in slot 2, slot 0 must not duplicate 9 (still rolls 17 Liên Hoàn).
        let mut seen_no_dup = std::collections::BTreeSet::new();
        for seed in 0u64..12 {
            h.noel_change(s, |c, p, now| {
                p.pet.as_mut().unwrap().type_pet = type_pet;
                p.pet.as_mut().unwrap().skills[0].template_id = SkillTemplateId(0);
                p.pet.as_mut().unwrap().skills[2].template_id = SkillTemplateId(9);
                for id in FIRST..=931 {
                    noel::give(c, p, id, 1, vec![], now)?;
                }
                noel::ice_wish(c, p, 3, 0, now, seed)
            });
            seen_no_dup.insert(get().pet.unwrap().skills[0].template_id.0);
        }
        assert_eq!(seen_no_dup.into_iter().collect::<Vec<_>>(), vec![2, 4, 17], "type_pet={type_pet}");
    }
}

#[test]
fn noel_event_costume_stones_awakening_reforge_consignment_and_combat_math() {
    use nro_data::noel::FIRST_COSTUME;
    use nro_domain::costume_awakening::{
        AWAKENING_STONE_ICON_ID, AWAKENING_STONE_TEMPLATE_ID, REFORGE_STONE_ICON_ID,
        REFORGE_STONE_TEMPLATE_ID, current_special_option, is_special_awakening_option,
    };
    let (mut h, s, running, worker) =
        active_test_runtime_with_repo(AccountId(9295), "AwakenSaiyan", None, |p| {
            p.gender = Gender::Saiyan;
            p.map_id = MapId(5);
            p.equipment.clear();
            p.inventory.clear();
            p.inventory_slot_created_at_ms.fill(0);
        });
    let _runtime = QuestFarmRuntimeGuard { running, worker: Some(worker) };
    h.noel = noel::Noel::for_testing();
    let get = || h.active_player(s.id).unwrap();

    // 1. Verify catalog registration for stones (1840/1841), icons (31978/31979), options (278..=293), and Santa shop offers.
    {
        let c = h.catalog();
        let r = c.items.get(&REFORGE_STONE_TEMPLATE_ID).expect("1840 registered");
        let a = c.items.get(&AWAKENING_STONE_TEMPLATE_ID).expect("1841 registered");
        assert_eq!(r.icon_id, REFORGE_STONE_ICON_ID);
        assert_eq!(a.icon_id, AWAKENING_STONE_ICON_ID);
        assert!(r.is_up_to_up && a.is_up_to_up);
        for opt_id in 278..=293 {
            assert!(c.item_options.iter().any(|o| o.id == opt_id && !o.name.is_empty()));
        }
        let noel_santa = c.shops.get(&nro_data::noel::NOEL_SANTA_SHOP_ID).unwrap();
        assert!(noel_santa.tabs[0].offers.iter().any(|o| o.item_id == REFORGE_STONE_TEMPLATE_ID && o.cost == 5 && o.icon_item_id.0 == 457));
        assert!(noel_santa.tabs[0].offers.iter().any(|o| o.item_id == AWAKENING_STONE_TEMPLATE_ID && o.cost == 10 && o.icon_item_id.0 == 457));
    }

    // 2. Give stones & verify consignment eligibility.
    h.noel_change(s, |c, p, now| {
        noel::give(c, p, REFORGE_STONE_TEMPLATE_ID.0, 5, vec![], now)?;
        noel::give(c, p, AWAKENING_STONE_TEMPLATE_ID.0, 15, vec![], now)?;
        // Equip a TIMED Trụ Cột first -> must be rejected without spending stones.
        p.equipment.push(nro_domain::ItemStack {
            slot: 5,
            template_id: ItemTemplateId(FIRST_COSTUME),
            quantity: 1,
            created_at_ms: 0,
            options: vec![
                ItemOption { option_id: 50, param: 30 },
                ItemOption { option_id: 77, param: 30 },
                ItemOption { option_id: 103, param: 30 },
                ItemOption { option_id: 93, param: 7 },
            ],
        });
        Ok("ok".into())
    });
    let before_timed = get();
    h.handle_event_costume_awakening_selection(s, &before_timed, 0);
    h.handle_event_costume_awakening_selection(s, &before_timed, 1);
    assert_eq!(get().inventory, before_timed.inventory);

    // 3. Equip a PERMANENT Trụ Cột and awaken 10 times as Saiyan -> ONLY Saiyan (286..=290) or Shared (291..=293)!
    h.noel_change(s, |_, p, _| {
        p.equipment[0].options.retain(|o| o.option_id != 93);
        p.equipment[0].options.push(ItemOption { option_id: 5, param: 12 });
        Ok("ok".into())
    });
    for step in 0..10 {
        let cur = get();
        h.handle_event_costume_awakening_selection(s, &cur, 1);
        let after = get();
        let eq = after.equipment.iter().find(|i| i.slot == 5).unwrap();
        let special = current_special_option(eq).expect("special option rolled");
        assert!(
            (286..=293).contains(&special.option_id),
            "step={step} Saiyan rolled non-Saiyan/non-Shared option: {special:?}"
        );
        // Only 1 special option should exist on the costume at any time.
        assert_eq!(
            eq.options.iter().filter(|o| is_special_awakening_option(o.option_id)).count(),
            1
        );
    }
    let after_awaken = get();
    let kept_special = current_special_option(after_awaken.equipment.iter().find(|i| i.slot == 5).unwrap()).unwrap();

    // 4. Reforge 5 normal lines with Đá Tẩy Dòng Ẩn -> preserves 50/77/103 AND preserves the Special Awakening option!
    h.handle_event_costume_awakening_selection(s, &after_awaken, 0);
    let after_reforge = get();
    let eq = after_reforge.equipment.iter().find(|i| i.slot == 5).unwrap();
    assert_eq!(current_special_option(eq), Some(kept_special));
    assert_eq!(eq.options.iter().find(|o| o.option_id == 50).unwrap().param, 30);
    let normal_bonus_count = eq
        .options
        .iter()
        .filter(|o| crate::custom_world_bosses::SPECIAL_COSTUME_BONUS_OPTION_IDS.contains(&o.option_id))
        .count();
    assert_eq!(normal_bonus_count, 5);

    // 5. Verify real combat math hooks for special options (Liên Hoàn 282, Giảm ST 289, Đấm +% HP 290, Boss 291, CD 292, STCM 293).
    let mut probe = after_reforge;
    probe.equipment = vec![nro_domain::ItemStack {
        slot: 5,
        template_id: ItemTemplateId(FIRST_COSTUME),
        quantity: 1,
        created_at_ms: 0,
        options: vec![
            ItemOption { option_id: 282, param: 80 },
            ItemOption { option_id: 289, param: 25 },
            ItemOption { option_id: 290, param: 4 },
            ItemOption { option_id: 291, param: 40 },
            ItemOption { option_id: 292, param: 25 },
            ItemOption { option_id: 293, param: 35 },
        ],
    }];
    let sets = probe.activation_set_bonuses();
    let tech = probe.combat_technique_bonuses_at(unix_time_millis());
    assert_eq!(sets.skill_damage_percent(SkillTemplateId(17)), 80);
    assert_eq!(sets.punch_max_hp_percent, 4);
    assert_eq!(sets.cooldown_reduction_percent(SkillTemplateId(17)), 25);
    assert_eq!(tech.damage_reduction_percent, 250);
    assert_eq!(tech.boss_damage_percent, 400);
    assert_eq!(tech.critical_damage_percent, 350);
}
