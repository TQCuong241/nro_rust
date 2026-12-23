fn actual_mob_death_status_response(handler: &RuntimeHandler, session: SessionContext) -> WorldResponse {
    let player = handler.active_player(session.id).unwrap();
    let (version, source_session) = {
        let sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&session.id) else { panic!("active session absent"); };
        (active.hp_combat_version.max(active.mp_combat_version) + 1, active.session_id)
    };
    let mut owner = nro_world::WorldPlayer::new(player.id, player.position, nro_domain::CombatStats {
        hp: 1, max_hp: player.max_hp, mp: 27, max_mp: player.max_mp,
        attack: 0, defense: 0, critical_percent: 0,
    }).with_status_effects(Some(u64::MAX), Some(u64::MAX), Some(player.id))
        .with_teleport_blind(Some(u64::MAX));
    owner.combat_version = version;
    owner.session_id = source_session;
    handler.world.execute(WorldCommand::Leave { player_id: player.id }).unwrap();
    handler.world.execute(WorldCommand::Join {
        player: owner, map_id: player.map_id, preferred_zone: Some(player.zone_id),
    }).unwrap();
    actual_mob_lethal_response(handler, session)
}

#[test]
fn mob_death_status_runtime_commits_once_and_rejects_duplicate_effect_cleanup() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let original = actual_mob_death_status_response(&handler, session);
    let mut response = original.clone();
    handler.filter_stale_combat_updates(&mut response);
    assert!(response.updates.iter().all(|update| !update.recipients.is_empty()));
    let packets = nro_services::encode_targeted_world_response(&response).unwrap();
    assert_eq!(packets.iter().map(|packet| packet.message.command).collect::<Vec<_>>(), [-124, -124, -124, -17, -11]);
    let effect_ids = packets.iter().filter(|packet| packet.message.command == -124)
        .map(|packet| packet.message.payload[2]).collect::<Vec<_>>();
    assert_eq!(effect_ids, [40, 41, 40]);
    handler.apply_world_response(&response);
    let dead = handler.active_player(session.id).unwrap();
    assert_eq!((dead.hp, dead.mp), (0, 0));
    let mut duplicate = original;
    handler.filter_stale_combat_updates(&mut duplicate);
    assert!(duplicate.updates.iter().all(|update| update.recipients.is_empty()));
    assert!(nro_services::encode_targeted_world_response(&duplicate).unwrap().is_empty());
    handler.apply_world_response(&duplicate);
    assert_eq!(handler.active_player(session.id).unwrap(), dead);
}

#[test]
fn mob_death_status_runtime_rejects_stale_session_zone_hp_and_mp_with_effects() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let original = actual_mob_death_status_response(&handler, session);
    let version = original.updates.iter().find_map(|update| match update.event {
        WorldEvent::PlayerDied { combat_version, .. } => Some(combat_version), _ => None,
    }).unwrap();
    let player = handler.active_player(session.id).unwrap();
    let source_session = {
        let sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&session.id) else { panic!("active session absent"); };
        active.session_id
    };
    for (hp_version, mp_version, newer_session, other_zone) in [
        (version - 1, version - 1, true, false),
        (version - 1, version - 1, false, true),
        (version, version - 1, false, false),
        (version - 1, version, false, false),
        (version + 1, version + 1, false, false),
    ] {
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else { panic!("active session absent"); };
            active.player = player.clone();
            active.player.zone_id = if other_zone { ZoneId(player.zone_id.0 + 1) } else { player.zone_id };
            active.hp_combat_version = hp_version;
            active.mp_combat_version = mp_version;
            active.session_id = source_session + u64::from(newer_session);
        }
        let before = handler.active_player(session.id).unwrap();
        let mut stale = original.clone();
        handler.filter_stale_combat_updates(&mut stale);
        assert!(stale.updates.iter().all(|update| update.recipients.is_empty()),
            "stale cleanup leaked for HP={hp_version}, MP={mp_version}, new session={newer_session}, other zone={other_zone}: {stale:?}");
        assert!(nro_services::encode_targeted_world_response(&stale).unwrap().is_empty());
        handler.apply_world_response(&stale);
        assert_eq!(handler.active_player(session.id).unwrap(), before);
    }
}

#[test]
fn mob_death_status_runtime_delayed_cleanup_cannot_clear_a_revived_player() {
    let (handler, session, _guard) = mob_lethal_test_runtime();
    let mut delayed = actual_mob_death_status_response(&handler, session);
    let version = delayed.updates.iter().find_map(|update| match update.event {
        WorldEvent::PlayerDied { combat_version, .. } => Some(combat_version), _ => None,
    }).unwrap();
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
    assert!(nro_services::encode_targeted_world_response(&delayed).unwrap().is_empty());
    handler.apply_world_response(&delayed);
    assert_eq!(handler.active_player(session.id).unwrap(), revived);
}
