struct MobLethalRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for MobLethalRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() { worker.join().unwrap(); }
    }
}

fn mob_lethal_test_runtime() -> (RuntimeHandler, SessionContext, MobLethalRuntimeGuard) {
    let (handler, session, running, worker) = active_test_runtime(AccountId(9_960), "lethalsync", |player| {
        player.map_id = MapId(0);
        player.position = Position { x: 30_000, y: 0 };
        player.hp = 1;
        player.mp = 27;
    });
    (handler, session, MobLethalRuntimeGuard { running, worker: Some(worker) })
}

fn actual_mob_lethal_response(handler: &RuntimeHandler, session: SessionContext) -> WorldResponse {
    let player = handler.active_player(session.id).unwrap();
    handler.world.execute(WorldCommand::MobAttackPlayer {
        mob_index: 0, player_id: player.id, raw_damage: player.max_hp * 2,
    }).unwrap()
}

#[test]
fn mob_lethal_runtime_commits_zero_mp_and_rejects_duplicate_lifecycle() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let before = handler.active_player(session.id).unwrap();
    assert_eq!((before.hp, before.mp), (1, 27));
    let original = actual_mob_lethal_response(&handler, session);
    assert!(matches!(original.updates[0].event, WorldEvent::PlayerDied { .. }));
    let mut response = original.clone();
    handler.filter_stale_combat_updates(&mut response);
    assert!(response.updates.iter().all(|update| !update.recipients.is_empty()));
    handler.apply_world_response(&response);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!((after.hp, after.mp), (0, 0));
    let mut duplicate = original;
    handler.filter_stale_combat_updates(&mut duplicate);
    assert!(duplicate.updates.iter().all(|update| update.recipients.is_empty()));
    assert!(handler.player_death_messages(&duplicate).is_empty());
    handler.apply_world_response(&duplicate);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
}

#[test]
fn mob_lethal_runtime_does_not_duplicate_encoded_java_death_packets() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let owner = handler.active_player(session.id).unwrap();
    let peer_session = add_active_test_player(&handler, session, AccountId(9_961), "lethalpeer", |_| {});
    let peer = handler.active_player(peer_session.id).unwrap();
    let outside_session = add_active_test_player(&handler, session, AccountId(9_962), "lethalout", |player| player.map_id = MapId(21));
    let outside = handler.active_player(outside_session.id).unwrap();
    let mut response = actual_mob_lethal_response(&handler, session);
    handler.filter_stale_combat_updates(&mut response);
    assert!(handler.player_death_messages(&response).is_empty());
    let packets = nro_services::encode_targeted_world_response(&response).unwrap();
    for (id, expected) in [(owner.id, vec![-17, -11]), (peer.id, vec![-8, -30, -10]), (outside.id, vec![])] {
        let commands = packets.iter().filter(|packet| packet.recipients.contains(&id))
            .map(|packet| packet.message.command).collect::<Vec<_>>();
        assert_eq!(commands, expected);
    }
}

#[test]
fn mob_lethal_runtime_rejects_old_session_zone_hp_or_mp_as_one_lifecycle() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let player = handler.active_player(session.id).unwrap();
    let zone = ZoneKey { map_id: player.map_id, zone_id: player.zone_id };
    for (hp_version, mp_version, source_session, source_zone, accepted) in [
        (10, 10, 100, zone, true),
        (10, 10, 99, zone, false),
        (10, 10, 100, ZoneKey { map_id: zone.map_id, zone_id: ZoneId(1) }, false),
        (21, 10, 100, zone, false),
        (10, 21, 100, zone, false),
        (22, 22, 100, zone, false),
    ] {
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else { panic!("active session absent"); };
            active.hp_combat_version = hp_version;
            active.mp_combat_version = mp_version;
            active.session_id = 100;
        }
        let mut response = WorldResponse { updates: vec![
            WorldUpdate { recipients: vec![player.id], event: WorldEvent::PlayerDied {
                player_id: player.id, zone: source_zone, position: player.position, max_hp: player.max_hp,
                combat_version: 21, session_id: source_session,
            } },
            WorldUpdate { recipients: vec![player.id], event: WorldEvent::PlayerDamaged {
                attacker_id: None, skill_id: None, source_mob_index: Some(0), target_id: player.id, zone: source_zone,
                damage: 1000, hp_remaining: 0, attacker_mp: None, critical: false, died: true,
                combat_version: 21, session_id: source_session,
            } },
        ], ..WorldResponse::default() };
        handler.filter_stale_combat_updates(&mut response);
        assert!(response.updates.iter().all(|update| update.recipients.is_empty() != accepted),
            "HP version {hp_version}, MP version {mp_version}, source session {source_session}, zone {source_zone:?}");
        assert!(handler.player_death_messages(&response).is_empty());
        if !accepted {
            handler.apply_world_response(&response);
            assert_eq!(handler.active_player(session.id).unwrap(), player);
            assert!(nro_services::encode_targeted_world_response(&response).unwrap().is_empty());
        }
    }
}

#[test]
fn mob_lethal_runtime_delayed_death_cannot_undo_a_newer_revival() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let mut delayed = actual_mob_lethal_response(&handler, session);
    let version = match delayed.updates[0].event {
        WorldEvent::PlayerDied { combat_version, .. } => combat_version,
        ref other => panic!("missing original-ordered death event: {other:?}"),
    };
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else { panic!("active session absent"); };
        active.player.hp = 1;
        active.player.mp = 1;
        active.hp_combat_version = version + 1;
        active.mp_combat_version = version + 1;
    }
    let revived = handler.active_player(session.id).unwrap();
    handler.filter_stale_combat_updates(&mut delayed);
    assert!(delayed.updates.iter().all(|update| update.recipients.is_empty()));
    assert!(handler.player_death_messages(&delayed).is_empty());
    handler.apply_world_response(&delayed);
    assert_eq!(handler.active_player(session.id).unwrap(), revived);
    assert!(nro_services::encode_targeted_world_response(&delayed).unwrap().is_empty());
}
