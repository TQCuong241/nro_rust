fn broly_successor_test_update(boss_id: i32, max_hp: i64, zone: ZoneKey, pet: bool) -> WorldUpdate {
    let boss_position = Position { x: 100, y: 384 };
    let event = if pet {
        WorldEvent::PetBossDamaged {
            master_id: PlayerId(1),
            pet_id: PlayerId(-1_001),
            skill_template_id: SkillTemplateId(0),
            skill_index: 0,
            skill_id: 0,
            used_at_ms: 0,
            zone,
            boss_position,
            boss_id,
            boss_name: "Broly".to_owned(),
            phase_index: 0,
            boss_max_hp: max_hp,
            damage: 1,
            hp_remaining: 0,
            pet_mp: 100,
            critical: false,
            died: true,
        }
    } else {
        WorldEvent::BossDamaged {
            player_id: PlayerId(1),
            boss_id,
            boss_name: "Broly".to_owned(),
            skill_id: 0,
            zone,
            boss_position,
            phase_index: 0,
            boss_max_hp: max_hp,
            damage: 1,
            hp_remaining: 0,
            attacker_mp: 100,
            critical: false,
            died: true,
        }
    };
    WorldUpdate {
        recipients: vec![PlayerId(1)],
        event,
    }
}

#[test]
fn runtime_broly_successor_requires_a_kill_strictly_above_one_million_hp() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(26_101), "brolylimit", |player| {
            player.map_id = MapId(13);
        });
    let zone = ZoneKey {
        map_id: MapId(13),
        zone_id: ZoneId(0),
    };
    for (max_hp, died) in [(999_999, true), (1_000_000, true), (1_000_001, false)] {
        let mut update = broly_successor_test_update(-1, max_hp, zone, false);
        if let WorldEvent::BossDamaged { died: killed, .. } = &mut update.event {
            *killed = died;
        }
        handler.spawn_broly_successor(&WorldResponse {
            updates: vec![update],
            location: None,
            map_items: Vec::new(),
        });
        let bosses = handler.world.execute(WorldCommand::InspectBosses).unwrap();
        assert!(
            !bosses
                .updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -2, .. }))
        );
    }
    for _appearance in 0..3 {
        handler.spawn_broly_successor(&WorldResponse {
            updates: vec![broly_successor_test_update(-1, 1_000_001, zone, false)],
            location: None,
            map_items: Vec::new(),
        });
        let bosses = handler.world.execute(WorldCommand::InspectBosses).unwrap();
        assert!(bosses.updates.iter().any(|update| matches!(update.event,
            WorldEvent::BossJoined { boss_id: -2, zone: actual, hp, max_hp, .. }
                if actual == zone && hp == max_hp
                    && (1_000_000..=16_000_000).contains(&max_hp))));
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_broly_successors_keep_normal_and_pet_kills_in_their_own_zones() {
    let (handler, _session, running, worker) =
        active_test_runtime(AccountId(26_102), "brolyzones", |player| {
            player.map_id = MapId(13);
        });
    let first_zone = ZoneKey {
        map_id: MapId(13),
        zone_id: ZoneId(0),
    };
    let second_zone = ZoneKey {
        map_id: MapId(13),
        zone_id: ZoneId(1),
    };
    handler.spawn_broly_successor(&WorldResponse {
        updates: vec![
            broly_successor_test_update(-1, 1_000_001, first_zone, false),
            broly_successor_test_update(-100_001, 1_000_001, second_zone, true),
            broly_successor_test_update(-1, 1_000_001, first_zone, true),
        ],
        location: None,
        map_items: Vec::new(),
    });
    let bosses = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    for (boss_id, expected_zone) in [(-2, first_zone), (-100_002, second_zone)] {
        let matching = bosses
            .updates
            .iter()
            .filter(|update| {
                matches!(update.event,
            WorldEvent::BossJoined { boss_id: id, zone, position, hp, max_hp, .. }
                if id == boss_id && zone == expected_zone
                    && position == Position { x: 100, y: 384 }
                    && hp == max_hp && (1_000_000..=16_000_000).contains(&max_hp))
            })
            .count();
        assert_eq!(matching, 1, "boss {boss_id}");
        assert_eq!(handler.canonical_instance_boss_id(boss_id), -2);
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_broly_direct_player_kill_spawns_super_immediately() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_103), "brolydirect", |player| {
            player.map_id = MapId(13);
            player.gender = Gender::Namek;
            player.power = 1_000_000_000;
            player.base_damage = 20_000_000;
            player.base_mp = 10_000_000;
            player.max_mp = 10_000_000;
            player.mp = 10_000_000;
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(11),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }];
            player.selected_skill = Some(SkillTemplateId(11));
        });
    let player = handler.active_player(session.id).unwrap();
    let mut definition =
        crate::world_bosses::duplicate_legacy_boss_definition(&handler.catalog(), -1, -1).unwrap();
    let phase = &mut definition.phases[0];
    phase.map_id = player.map_id;
    phase.candidate_map_ids = vec![player.map_id];
    phase.max_hp = 1_000_001;
    phase.attack = 0;
    phase.skills.clear();
    phase.start_chat.clear();
    phase.middle_chat.clear();
    phase.end_chat.clear();
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -1,
            map_id: player.map_id,
            preferred_zone: Some(player.zone_id),
            position: Some(player.position),
        })
        .unwrap();
    assert!(handler.capture_combat_context(session.id).is_some());
    handler.handle_attack_player(session, -1);
    thread::sleep(Duration::from_millis(3_100));
    handler.handle_attack_player(session, -1);
    let bosses = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    assert!(
        bosses.updates.iter().any(|update| matches!(update.event,
        WorldEvent::BossJoined { boss_id: -2, zone, hp, max_hp, .. }
            if zone.map_id == player.map_id && zone.zone_id == player.zone_id
                && hp == max_hp && (1_000_000..=16_000_000).contains(&max_hp))),
        "{bosses:?}"
    );
    assert!(
        !bosses
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossJoined { boss_id: -1, .. }))
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
