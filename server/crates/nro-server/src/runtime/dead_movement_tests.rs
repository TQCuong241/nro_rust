fn assert_dead_movement_reply(messages: &[Message], player: &PlayerSnapshot) {
    assert_eq!(
        messages,
        [
            nro_services::encode_player_hp(player),
            nro_services::encode_player_death(player.id, player.position),
        ]
    );
}

#[test]
fn dead_movement_zero_hp_resends_death_without_changing_position_or_task() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_500), "deadmove", |player| {
            player.map_id = MapId(39);
            player.position = Position { x: 350, y: 360 };
            player.hp = 0;
            player.main_task.id = 0;
            player.main_task.index = 0;
            player.main_task.count = 0;
            player.main_task.last_updated_at_ms = 7;
        });
    let before = handler.active_player(session.id).unwrap();
    for (x, y) in [(362, None), (400, Some(300)), (i16::MAX, Some(i16::MIN))] {
        let messages = handler.handle_move(session, x, y);
        assert_dead_movement_reply(&messages, &before);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        assert_eq!(
            handler.world.execute(WorldCommand::Move {
                player_id: before.id,
                position: Position { x, y: 360 },
            }),
            Err(WorldError::PlayerDead(before.id))
        );
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn dead_movement_session_zero_hp_blocks_even_if_world_vitals_lag() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_501), "deadlag", |player| {
            player.map_id = MapId(39);
            player.position = Position { x: 350, y: 360 };
            player.main_task.id = 0;
            player.main_task.index = 0;
            player.main_task.count = 0;
            player.main_task.last_updated_at_ms = 7;
        });
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("Missing active player");
        };
        active.player.hp = 0;
    }
    let before = handler.active_player(session.id).unwrap();
    let messages = handler.handle_move(session, 362, None);
    assert_dead_movement_reply(&messages, &before);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn dead_movement_actual_lethal_damage_stays_blocked_and_resends_owner_death() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_502), "deadmob", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 200, y: 336 };
            player.hp = 1;
        });
    let before = handler.active_player(session.id).unwrap();
    let lethal = handler
        .world
        .execute(WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: before.id,
            raw_damage: before.max_hp.saturating_mul(2),
        })
        .unwrap();
    assert!(
        lethal
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PlayerDamaged { died: true, .. }))
    );
    handler.dispatch_world_response(&lethal);
    let dead = handler.active_player(session.id).unwrap();
    assert_eq!(dead.hp, 0);
    let messages = handler.handle_move(session, 300, Some(300));
    assert_dead_movement_reply(&messages, &dead);
    assert_eq!(handler.active_player(session.id).unwrap(), dead);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn dead_movement_return_home_revival_allows_normal_movement_again() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_503), "deadhome", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 200, y: 336 };
            player.hp = 0;
            player.mp = 0;
        });
    let dead = handler.active_player(session.id).unwrap();
    assert_dead_movement_reply(&handler.handle_move(session, 250, None), &dead);
    let revival = handler.handle(session, Message::new(-15, Vec::new()));
    assert!(revival.iter().any(|message| message.command == -16));
    let revived = handler.active_player(session.id).unwrap();
    assert!(revived.hp > 0);
    assert_eq!(revived.map_id, MapId(21));
    let messages = handler.handle_move(session, revived.position.x + 5, None);
    assert!(!messages.iter().any(|message| message.command == -17));
    let moved = handler.active_player(session.id).unwrap();
    assert_eq!(moved.position.x, revived.position.x + 5);
    assert_eq!(moved.position.y, revived.position.y);
    assert!(moved.hp > 0);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn dead_movement_missing_session_has_no_side_effects() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_504), "deadgone", |_| {});
    let before = handler.active_player(session.id).unwrap();
    let other = SessionContext {
        id: session.id + 100_000,
        peer_addr: session.peer_addr,
    };
    assert!(handler.handle_move(other, 400, Some(300)).is_empty());
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
