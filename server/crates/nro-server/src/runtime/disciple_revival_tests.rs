fn disciple_revival_observed_response(
    handler: &RuntimeHandler,
    session: SessionContext,
    recipients: &[PlayerId],
) -> WorldResponse {
    let mut death = observed_hit(handler, session, 0, recipients);
    handler.filter_stale_combat_updates(&mut death);
    handler.apply_world_response(&death);
    let player = handler.active_player(session.id).unwrap();
    let actor = handler
        .world_pet_for_restore(&player, PetStatus::Follow)
        .unwrap();
    let position = actor.position;
    let mut sync = actor.sync_state();
    sync.combat.revive_full();
    let max_hp = sync.combat.max_hp;
    let response = handler
        .world
        .execute(WorldCommand::SyncPet {
            master_id: player.id,
            sync,
        })
        .unwrap();
    let mut update = response
        .updates
        .into_iter()
        .find(|update| matches!(update.event, WorldEvent::PetStateObserved { .. }))
        .unwrap();
    let WorldEvent::PetStateObserved {
        master_id,
        zone,
        actor,
        hp,
        mp,
        status,
        combat_version,
    } = update.event
    else {
        unreachable!()
    };
    update.event = WorldEvent::PetRevived {
        master_id,
        pet_id: PlayerId(-master_id.0),
        zone,
        actor,
        session_id: session.id,
        hp,
        mp,
        max_hp,
        status,
        position,
        combat_version,
    };
    update.recipients = recipients.to_vec();
    WorldResponse {
        updates: vec![update],
        ..WorldResponse::default()
    }
}

fn disciple_revival_runtime(
    account_id: i64,
) -> (RuntimeHandler, SessionContext, PetProgressionRuntimeGuard) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(account_id), "petrevival", |player| {
            player.map_id = MapId(0);
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
            pet.base_hp = 337;
            pet.base_mp = 779;
            pet.hp = 137;
            pet.mp = 57;
            player.pet = Some(pet);
        });
    (
        handler,
        session,
        PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        },
    )
}

#[test]
fn disciple_revival_sends_visible_revival_and_full_hp_ki_detail_to_owner() {
    let (handler, session, _runtime) = disciple_revival_runtime(99_200);
    let observer = add_active_test_player(
        &handler,
        session,
        AccountId(99_201),
        "revivepeer",
        |player| player.pet = None,
    );
    let master_id = handler.active_player(session.id).unwrap().id;
    let peer_id = handler.active_player(observer.id).unwrap().id;
    let response = disciple_revival_observed_response(&handler, session, &[master_id, peer_id]);
    let messages = nro_services::encode_world_response(&response).unwrap();
    assert_eq!(
        messages.len(),
        1,
        "client receives no disciple revival animation"
    );
    let visible = messages[0].clone();
    assert_eq!(visible.command, -30);
    let mut reader = visible.reader();
    assert_eq!(reader.read_u8().unwrap(), 15);
    assert_eq!(
        reader.read_i32().unwrap(),
        i32::try_from(-master_id.0).unwrap()
    );
    assert_eq!(reader.read_i32().unwrap(), 337);
    assert_eq!(reader.read_i32().unwrap(), 337);
    reader.read_i16().unwrap();
    reader.read_i16().unwrap();
    assert_eq!(reader.remaining(), 0);
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    handler.dispatch_world_response(&response);
    let player = handler.active_player(session.id).unwrap();
    let derived = player.pet_derived_stats_at(unix_time_millis()).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert_eq!((pet.hp, pet.mp), (derived.max_hp, derived.max_mp));
    let detail =
        encode_pet_detail(&handler.catalog(), pet, handler.client_version(session.id)).unwrap();
    let (stream, cipher) = &mut clients[0];
    assert_eq!(read_message(stream, cipher), visible);
    assert_eq!(read_message(stream, cipher), detail);
    let (stream, cipher) = &mut clients[1];
    assert_eq!(read_message(stream, cipher), visible);
    for client in &mut clients {
        assert_no_message(client);
    }
    handler.dispatch_world_response(&response);
    for client in &mut clients {
        assert_no_message(client);
    }
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn disciple_revival_stale_packets_cannot_restore_a_pet_that_died_again() {
    let (handler, session, _runtime) = disciple_revival_runtime(99_202);
    let master_id = handler.active_player(session.id).unwrap().id;
    let revival = disciple_revival_observed_response(&handler, session, &[master_id]);
    let mut accepted = revival.clone();
    handler.filter_stale_combat_updates(&mut accepted);
    handler.apply_world_response(&accepted);
    let mut newer_death = observed_hit(&handler, session, 0, &[master_id]);
    handler.filter_stale_combat_updates(&mut newer_death);
    handler.apply_world_response(&newer_death);
    let (network, mut clients) = open_packet_clients(&handler, &[session.id]);
    handler.dispatch_world_response(&revival);
    assert_no_message(&mut clients[0]);
    let player = handler.active_player(session.id).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert_eq!((pet.hp, pet.mp), (0, 0));
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn dead_admin_disciple_loaded_at_login_revives_and_registers_on_owner_update() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_203), "deadadminpet", |player| {
            player.map_id = MapId(0);
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Protect));
            pet.type_pet = 11;
            pet.name = "$Admin".to_owned();
            pet.base_hp = 500_000;
            pet.base_mp = 500_000;
            pet.hp = 0;
            pet.mp = 0;
            player.pet = Some(pet);
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let _ = handler.handle(session, Message::new(-28, vec![13]));
    let _ = handler.handle(session, Message::new(-39, Vec::new()));
    assert_eq!(handler.active_player(session.id).unwrap().pet.as_ref().unwrap().hp, 0);
    handler.start_owner_updates(session.id);

    let deadline = {
        let sessions = handler.sessions.lock().unwrap();
        let SessionState::Active(active) = sessions.get(&session.id).unwrap() else {
            panic!("missing active session");
        };
        active.owner_next_update_at_ms
    };
    assert_ne!(deadline, u64::MAX);
    handler.tick_owner_updates(deadline);

    let revived = handler.active_player(session.id).unwrap();
    let derived = revived.pet_derived_stats_at(unix_time_millis()).unwrap();
    let pet = revived.pet.as_ref().unwrap();
    assert_eq!((pet.hp, pet.mp), (derived.max_hp, derived.max_mp));

    let follow_up = handler
        .world
        .execute(WorldCommand::ChangePetStatus {
            master_id: revived.id,
            status: PetStatus::Follow,
        });
    assert!(
        follow_up.is_ok(),
        "revived dead Admin disciple must be registered in World: {follow_up:?}"
    );
}
