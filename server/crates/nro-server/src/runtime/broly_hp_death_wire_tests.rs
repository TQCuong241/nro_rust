struct BrolyHpRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for BrolyHpRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

#[test]
fn broly_hp_wire_corrects_display_drift_and_sends_death_after_the_lethal_animation() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_301), "brolyhpwire", |player| {
            player.id = PlayerId(10_000);
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.base_hp = 1_150_659;
            player.max_hp = 1_150_659;
            player.hp = 1_150_659;
        });
    let _runtime = BrolyHpRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let observer =
        add_active_test_player(&handler, session, AccountId(26_302), "brolyhppeer", |_| {});
    let target = handler.active_player(session.id).unwrap();
    let peer = handler.active_player(observer.id).unwrap();
    let zone = ZoneKey {
        map_id: target.map_id,
        zone_id: target.zone_id,
    };
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    for (combat_version, hp_remaining) in [(10_001, target.max_hp / 2), (10_002, 0)] {
        let died = hp_remaining == 0;
        let response = WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![target.id, peer.id],
                event: WorldEvent::BossPlayerDamaged {
                    boss_id: -1,
                    skill_id: 4,
                    target_id: target.id,
                    zone,
                    damage: 100_000,
                    hp_remaining,
                    critical: false,
                    died,
                    combat_version,
                    session_id: session.id,
                },
            }],
            location: Some(zone),
            map_items: Vec::new(),
        };
        handler.dispatch_world_response(&response);
        let (stream, cipher) = &mut clients[0];
        assert_eq!(read_message(stream, cipher).command, -60);
        let hp_packet = read_message(stream, cipher);
        assert_eq!(hp_packet.command, -30);
        let mut hp = hp_packet.reader();
        assert_eq!(hp.read_u8().unwrap(), 5);
        assert_eq!(i64::from(hp.read_i32().unwrap()), hp_remaining);
        assert_eq!(hp.remaining(), 0);
        if died {
            let death = read_message(stream, cipher);
            assert_eq!(death.command, -17);
            let mut reader = death.reader();
            assert_eq!(reader.read_i8().unwrap(), 10_000_i64 as i8);
            assert_eq!(reader.read_i16().unwrap(), target.position.x);
            assert_eq!(reader.read_i16().unwrap(), target.position.y);
            assert_eq!(reader.remaining(), 0);
        }
        let (stream, cipher) = &mut clients[1];
        assert_eq!(read_message(stream, cipher).command, -60);
        if died {
            assert_eq!(read_message(stream, cipher).command, -8);
        }
        assert_eq!(handler.active_player(session.id).unwrap().hp, hp_remaining);
        for client in &mut clients {
            assert_no_message(client);
        }
        handler.dispatch_world_response(&response);
        for client in &mut clients {
            assert_no_message(client);
        }
    }
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn broly_hp_wire_mob_death_callback_does_not_suppress_the_death_packet() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_303), "mobdeathwire", |player| {
            player.id = PlayerId(10_000);
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.hp = 1;
            player.mp = 27;
        });
    let _runtime = BrolyHpRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let observer =
        add_active_test_player(&handler, session, AccountId(26_304), "mobdeathpeer", |_| {});
    let target = handler.active_player(session.id).unwrap();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    let response = handler
        .world
        .execute(WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: target.id,
            raw_damage: target.max_hp * 2,
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event, WorldEvent::PlayerDied { player_id, .. } if player_id == target.id
    )));
    handler.dispatch_world_response(&response);
    for (index, expected) in [(0, vec![-11, -30, -17]), (1, vec![-10, -8])] {
        let (stream, cipher) = &mut clients[index];
        for command in expected {
            assert_eq!(read_message(stream, cipher).command, command);
        }
    }
    let dead = handler.active_player(session.id).unwrap();
    assert_eq!((dead.hp, dead.mp), (0, 0));
    handler.dispatch_world_response(&response);
    for client in &mut clients {
        assert_no_message(client);
    }
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn broly_hp_wire_dead_character_restores_the_death_screen_after_map_load() {
    for dead in [false, true] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(26_305), "deadmapload", |player| {
                player.id = PlayerId(10_000);
                player.position = Position { x: 30_000, y: 0 };
                player.hp = if dead { 0 } else { player.max_hp };
            });
        let _runtime = BrolyHpRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = handler.handle_finish_load_map(session);
        assert_eq!(messages.iter().any(|message| message.command == -17), dead);
        if dead {
            let hp_packet = &messages[messages.len() - 2];
            assert_eq!(hp_packet.command, -30);
            let mut reader = hp_packet.reader();
            assert_eq!(reader.read_u8().unwrap(), 5);
            assert_eq!(reader.read_i32().unwrap(), 0);
            assert_eq!(messages.last().unwrap().command, -17);
        }
    }
}
