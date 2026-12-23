fn drain_training_armor_setup(fixture: &mut LiveOwnerFixture) {
    for index in 0..3 {
        revival_wire_packets(&fixture.handler, fixture.recipients[index].id, &mut fixture.clients[index], -810 - i32::try_from(index).unwrap());
    }
}

#[test]
fn owner_training_armor_strict_clock_and_dead_owner_packets_match_original_first_phase() {
    let (mut fixture, _) = pet_revival_fixture();
    fixture.handler.start_owner_updates(fixture.owner.id);
    drain_training_armor_setup(&mut fixture);
    let before = {
        let sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
        assert_eq!(active.owner_train_armor_sweep_at_ms, 0);
        active.dirty_generation
    };
    let original = include_str!("../../testdata/pet_revival_natural_java_packets.tsv").lines().nth(1).unwrap().split('\t').collect::<Vec<_>>();
    let expected_owner = original[0].split(',').take(2).collect::<Vec<_>>().join(",");
    let expected_peer = original[1].split(',').next().unwrap();
    for (now_ms, expected_clock, due) in [(60_000, 0, false), (60_001, 60_001, true), (120_001, 60_001, false), (120_002, 120_002, true)] {
        fixture.handler.update_owner_training_armor_with_clock(fixture.owner.id, || now_ms);
        let owner = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -820);
        let peer = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -821);
        let outside = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -822);
        assert_eq!(owner, if due { expected_owner.as_str() } else { "" });
        assert_eq!(peer, if due { expected_peer } else { "" });
        assert!(outside.is_empty());
        let sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
        assert_eq!(active.owner_train_armor_sweep_at_ms, expected_clock);
        assert_eq!((active.hp, active.mp), (0, 173));
        if due { assert!(active.dirty_generation > before); }
    }
}

#[test]
fn owner_training_armor_home_wrong_session_and_departed_actor_do_not_consume_clock_or_publish() {
    let (mut fixture, _) = pet_revival_fixture();
    fixture.handler.start_owner_updates(fixture.owner.id);
    drain_training_armor_setup(&mut fixture);
    let now_ms = unix_time_millis();
    {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.player.map_id = MapId(21);
    }
    fixture.handler.update_owner_training_armor_with_clock(fixture.owner.id, || now_ms);
    {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        assert_eq!(active.owner_train_armor_sweep_at_ms, 0);
        active.player.map_id = MapId(0);
        active.player_publication.actor.as_mut().unwrap().session_id = fixture.owner.id + 1;
    }
    fixture.handler.update_owner_training_armor_with_clock(fixture.owner.id, || now_ms);
    {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        assert_eq!(active.owner_train_armor_sweep_at_ms, 0);
        active.player_publication.actor.as_mut().unwrap().session_id = fixture.owner.id;
    }
    fixture.handler.world.execute(WorldCommand::LeaveSession { player_id: PlayerId(101), session_id: fixture.owner.id }).unwrap();
    fixture.handler.update_owner_training_armor_with_clock(fixture.owner.id, || now_ms);
    let owner = revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -830);
    let peer = revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -831);
    let outside = revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -832);
    assert!(owner.is_empty() && peer.is_empty() && outside.is_empty());
    let sessions = fixture.handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
    assert_eq!(active.owner_train_armor_sweep_at_ms, 0);
}
