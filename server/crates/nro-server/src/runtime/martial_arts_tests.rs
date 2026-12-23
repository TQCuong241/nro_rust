#[test]
fn martial_arts_main_task_skip_requires_confirmation_and_keeps_player_in_hall() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_110), "tournamenttask", |player| {
            player.map_id = MapId(52);
            player.main_task.id = 18;
            player.main_task.index = 1;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    assert!(!handler.handle_open_npc_menu(session, 23).is_empty());
    assert!(!handler.handle_confirm_npc_menu(session, 23, 0).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(52));
    handler.handle_open_npc_menu(session, 23);
    handler.handle_confirm_npc_menu(session, 23, 4);
    assert_eq!(
        handler.active_player(session.id).unwrap().main_task.index,
        1
    );
    handler.handle_confirm_npc_menu(session, 23, 0);
    let player = handler.active_player(session.id).unwrap();
    assert_eq!((player.main_task.id, player.main_task.index), (18, 2));
    assert_eq!(player.map_id, MapId(52));
}

#[test]
fn martial_arts_congress_spawns_first_opponent_and_grants_chest_once() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_111), "tournamentchest", |player| {
            player.map_id = MapId(129);
            player.hp = 100_000;
            player.base_hp = 100_000;
            player.base_damage = 1_000_000_000;
            player.ruby = 10;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.handle_open_npc_menu(session, 23);
    assert!(!handler.handle_confirm_npc_menu(session, 23, 2).is_empty());
    let in_arena = handler.active_player(session.id).unwrap();
    assert!(in_arena.zone_id.0 > 0);
    assert_eq!(in_arena.ruby, 10);
    let started = unix_time_millis() + 11_000;
    handler.tick_martial_arts(started);
    assert_eq!(handler.active_player(session.id).unwrap().ruby, 9);
    let bosses = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    let boss_id = bosses
        .updates
        .iter()
        .find_map(|update| match &update.event {
            WorldEvent::BossJoined { boss_id, zone, .. }
                if crate::runtime::martial_arts::is_arena_boss(*boss_id)
                    && zone.map_id == MapId(129)
                    && zone.zone_id == in_arena.zone_id =>
            {
                Some(*boss_id)
            }
            _ => None,
        })
        .expect("first opponent in player's match");
    let _ = handler.handle_move(session, 482, Some(264));
    let _ = handler.handle_attack_player(session, boss_id);
    handler.tick_martial_arts(started + 400);
    assert_eq!(
        handler
            .active_player(session.id)
            .unwrap()
            .item_time
            .martial_arts
            .round,
        1
    );
    handler.tick_martial_arts(started + 200_000);
    assert_eq!(
        handler.active_player(session.id).unwrap().zone_id,
        ZoneId(0)
    );
    for _ in 0..2 {
        handler.handle_open_npc_menu(session, 23);
        handler.handle_confirm_npc_menu(session, 23, 3);
        handler.handle_confirm_npc_menu(session, 23, 0);
    }
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(inventory_template_quantity(&after, ItemTemplateId(570)), 1);
    assert!(after.item_time.martial_arts.chest_claimed);
}

#[test]
fn martial_arts_red_ribbon_skip_advances_only_the_white_lieutenant_step() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_112), "ribbontask", |player| {
            player.map_id = MapId(27);
            player.clan_id = Some(nro_domain::ClanId(97_112));
            player.main_task.id = 19;
            player.main_task.index = 1;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.handle_open_npc_menu(session, 25);
    handler.handle_confirm_npc_menu(session, 25, 3);
    let player = handler.active_player(session.id).unwrap();
    assert_eq!((player.main_task.id, player.main_task.index), (19, 2));
    assert_eq!(player.map_id, MapId(27));
}

#[test]
fn red_ribbon_exact_zone_stays_out_when_the_clan_room_is_full() {
    let mut catalog = (*active_test_catalog()).clone();
    catalog
        .maps
        .get_mut(&MapId(53))
        .unwrap()
        .max_players_per_zone = 1;
    let (handler, session, running, worker) = active_test_runtime_with_catalog(
        AccountId(97_113),
        "ribbonfull",
        None,
        Arc::new(catalog),
        |player| player.map_id = MapId(27),
    );
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let mut occupying = player.as_ref().clone();
    occupying.id = PlayerId(97_114);
    occupying.map_id = MapId(53);
    occupying.zone_id = ZoneId(0);
    handler
        .world
        .execute(WorldCommand::Join {
            player: handler.world_player(&occupying, 97_114),
            map_id: MapId(53),
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();
    assert!(
        !handler
            .handle_clan_instance_map_change(
                session,
                &player,
                MapId(53),
                ZoneId(0),
                Position { x: 60, y: 432 }
            )
            .0
    );
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(27));
    assert!(
        handler
            .handle_clan_instance_map_change(
                session,
                &player,
                MapId(53),
                ZoneId(1),
                Position { x: 60, y: 432 }
            )
            .0
    );
}

#[test]
fn martial_arts_scheduled_tournament_pairs_fighters_and_credits_the_second_round() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_115), "tournamentscheduled", |player| {
            player.map_id = MapId(52);
            player.power = 5_000_000;
            player.potential = 5_000_000;
            player.gold = 100;
            player.main_task.id = 18;
            player.main_task.index = 1;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let original = handler.active_player(session.id).unwrap();
    let mut sessions = vec![session];
    for index in 1..4 {
        let mut player = original.clone();
        player.id = PlayerId(97_115 + index as i64);
        player.account_id = AccountId(97_115 + index as i64);
        player.name = format!("tournament{index}");
        let next = SessionContext {
            id: session.id + index,
            peer_addr: session.peer_addr,
        };
        assert!(handler.activate_player(next, player));
        sessions.push(next);
    }
    // 08:00 Vietnam local time. Registration closes at 08:30.
    let registration_opens = 3_600_000_u64;
    let first_round = registration_opens + 1_800_000;
    for &sid in &sessions {
        let player = handler.active_player(sid.id).unwrap();
        handler.register_for_tournament(sid, &player, registration_opens);
        assert_eq!(handler.active_player(sid.id).unwrap().gold, 100);
    }
    handler.tick_martial_arts(first_round);
    let locations: Vec<_> = sessions
        .iter()
        .map(|sid| {
            let p = handler.active_player(sid.id).unwrap();
            assert_eq!(p.map_id, MapId(113));
            assert_eq!(p.gold, 98);
            p.zone_id
        })
        .collect();
    assert_eq!(locations[0], locations[1]);
    assert_eq!(locations[2], locations[3]);
    assert_ne!(locations[0], locations[2]);
    handler.handle_move(sessions[1], 700, Some(264));
    handler.handle_move(sessions[3], 700, Some(264));
    handler.tick_martial_arts(first_round + 400);
    handler.tick_martial_arts(first_round + 21_000);
    let winner = handler.active_player(sessions[0].id).unwrap();
    let other = handler.active_player(sessions[2].id).unwrap();
    assert_eq!(winner.map_id, MapId(113));
    assert_eq!(winner.zone_id, other.zone_id);
    handler.handle_move(sessions[2], 700, Some(264));
    handler.tick_martial_arts(first_round + 21_400);
    let finished = handler.active_player(sessions[0].id).unwrap();
    assert_eq!((finished.main_task.id, finished.main_task.index), (18, 2));
    assert_eq!(finished.map_id, MapId(52));
    assert_eq!(finished.gold, 98);
}

#[test]
fn martial_arts_super_rank_fights_a_clone_and_swaps_ranks_on_win() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_120), "ranksuper", |player| {
            player.map_id = MapId(113);
            player.hp = 100_000;
            player.base_hp = 100_000;
            player.base_damage = 1_000_000_000;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let current = handler.active_player(session.id).unwrap();
    let mut rival = current.clone();
    rival.id = PlayerId(97_121);
    let rival_id = rival.id;
    rival.account_id = AccountId(97_121);
    rival.name = "Higher rank".to_owned();
    rival.base_damage = 10;
    rival.base_hp = 10_000;
    rival.hp = 10_000;
    let rival_session = SessionContext {
        id: session.id + 1,
        peer_addr: session.peer_addr,
    };
    assert!(handler.activate_player(rival_session, rival));
    handler.handle_open_npc_menu(rival_session, 22);
    handler.handle_confirm_npc_menu(rival_session, 22, 0);

    handler.handle_open_npc_menu(session, 22);
    handler.handle_confirm_npc_menu(session, 22, 2);
    handler.handle_confirm_npc_menu(session, 22, 0);
    let now = unix_time_millis() + 11_000;
    handler.tick_martial_arts(now);
    let in_arena = handler.active_player(session.id).unwrap();
    let inspect = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    let clone_id = inspect
        .updates
        .iter()
        .find_map(|update| match &update.event {
            WorldEvent::BossJoined {
                boss_id,
                zone,
                name,
                ..
            } if zone.map_id == MapId(113)
                && zone.zone_id == in_arena.zone_id
                && name == "Higher rank" =>
            {
                Some(*boss_id)
            }
            _ => None,
        })
        .expect("ranked opponent clone in dedicated arena");
    handler.handle_move(session, 482, Some(264));
    handler.handle_attack_player(session, clone_id);
    handler.tick_martial_arts(now + 400);
    let done = handler.active_player(session.id).unwrap();
    assert_eq!(done.zone_id, ZoneId(0));
    assert_eq!(done.item_time.martial_arts.super_losses_today, 0);
    let stats = handler.live_ops.read();
    assert_eq!(stats.martial_ranks[&done.id.0], (1, 1, 0));
    assert_eq!(stats.martial_ranks[&rival_id.0], (2, 0, 1));
}

#[test]
fn martial_arts_universe_route_returns_to_the_hall() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_122), "universehall", |player| {
            player.map_id = MapId(52);
            player.main_task.id = 19;
        });
    let _worker = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.handle_open_npc_menu(session, 23);
    handler.handle_confirm_npc_menu(session, 23, 4);
    assert_eq!(
        handler.active_player(session.id).unwrap().map_id,
        MapId(130)
    );
    handler.handle_open_npc_menu(session, 22);
    handler.handle_confirm_npc_menu(session, 22, 0);
    assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(52));
}
