fn disciple_map_visibility_spawn(message: &Message, pet_id: i32) -> Option<(Position, i8, i16)> {
    if message.command != -5 {
        return None;
    }
    let mut reader = message.reader();
    if reader.read_i32().unwrap() != pet_id {
        return None;
    }
    assert_eq!(reader.read_i32().unwrap(), -1);
    reader.read_u8().unwrap();
    assert!(!reader.read_bool().unwrap());
    reader.read_i8().unwrap();
    reader.read_i8().unwrap();
    reader.read_i8().unwrap();
    reader.read_i16().unwrap();
    reader.read_utf().unwrap();
    reader.read_i32().unwrap();
    reader.read_i32().unwrap();
    reader.read_i16().unwrap();
    reader.read_i16().unwrap();
    reader.read_u8().unwrap();
    reader.read_i8().unwrap();
    let position = Position {
        x: reader.read_i16().unwrap(),
        y: reader.read_i16().unwrap(),
    };
    reader.read_i16().unwrap();
    reader.read_i16().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 0);
    let spaceship_model = reader.read_i8().unwrap();
    reader.read_u8().unwrap();
    reader.read_i16().unwrap();
    reader.read_i8().unwrap();
    reader.read_u8().unwrap();
    let aura = reader.read_i16().unwrap();
    reader.read_i8().unwrap();
    reader.read_i16().unwrap();
    assert_eq!(reader.remaining(), 0);
    Some((position, spaceship_model, aura))
}

fn disciple_map_visibility_pet(status: PetStatus) -> PetSnapshot {
    let mut pet = basic_pet_snapshot(i8::from(status));
    pet.equipment_capacity = 6;
    pet.equipment_slot_created_at_ms = vec![0; 6];
    pet.equipment.push(ItemStack {
        slot: 5,
        template_id: ItemTemplateId(1762),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 0,
    });
    pet
}

fn assert_disciple_map_visibility_spawn(
    handler: &RuntimeHandler,
    session: SessionContext,
    messages: &[Message],
) {
    let player = handler.active_player(session.id).unwrap();
    let pet_id = i32::try_from(-player.id.0).unwrap();
    let spawns = messages
        .iter()
        .filter_map(|message| disciple_map_visibility_spawn(message, pet_id))
        .collect::<Vec<_>>();
    assert_eq!(spawns.len(), 1, "missing or duplicate disciple spawn");
    assert_eq!(spawns[0].0.y, player.position.y);
    assert_eq!(
        spawns[0].1, 0,
        "disciple must not start an invalid spaceship"
    );
    assert_eq!(spawns[0].2, 37, "disciple costume aura was lost");
}

#[test]
fn disciple_map_visibility_spaceship_arrival_has_no_negative_transport_model() {
    for status in [PetStatus::Follow, PetStatus::Protect, PetStatus::Attack] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(98_100), "petmapship", |player| {
                player.map_id = MapId(0);
                player.pet = Some(disciple_map_visibility_pet(status));
            });
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let original = handler.active_player(session.id).unwrap();
        let messages =
            handler.handle_spaceship_map_change(session, &original, MapId(7), Some(ZoneId(0)));
        let player = handler.active_player(session.id).unwrap();
        assert_eq!(player.map_id, MapId(7));
        assert!(player.position.y <= 10);
        assert_disciple_map_visibility_spawn(&handler, session, &messages);
    }
}

#[test]
fn disciple_map_visibility_client_ready_spawns_after_character_list_reset() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_101), "petmapready", |player| {
            player.map_id = MapId(0);
            player.pet = Some(disciple_map_visibility_pet(PetStatus::Follow));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let pet_id = i32::try_from(-player.id.0).unwrap();
    let messages = handler.handle(session, Message::new(-28, vec![13]));
    let mut visible = false;
    for message in &messages {
        if message.command == -24 || (message.command == -30 && message.payload.first() == Some(&0))
        {
            visible = false;
        }
        if disciple_map_visibility_spawn(message, pet_id).is_some() {
            visible = true;
        }
    }
    assert!(
        visible,
        "client-ready cleared the disciple without restoring it"
    );
    assert_disciple_map_visibility_spawn(&handler, session, &messages);
}

#[test]
fn disciple_map_visibility_finish_load_restores_after_waypoint_zone_and_spaceship() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_102), "petmapload", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 1_224, y: 432 };
            player.pet = Some(disciple_map_visibility_pet(PetStatus::Attack));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for transition in 0..4 {
        let player = handler.active_player(session.id).unwrap();
        let arrival = match transition {
            0 => handler.handle_change_map_waypoint(session),
            1 => handler.handle_change_zone(session, 1),
            2 => handler.handle_spaceship_map_change(session, &player, MapId(7), Some(ZoneId(0))),
            _ => handler.handle_non_spaceship_map_change(
                session,
                &player,
                MapId(0),
                Position { x: 300, y: 384 },
            ),
        };
        assert!(arrival.iter().any(|message| message.command == -24));
        assert_disciple_map_visibility_spawn(&handler, session, &arrival);
        for _ in 0..2 {
            let loaded = handler.handle(session, Message::new(-39, Vec::new()));
            assert!(
                !loaded
                    .iter()
                    .any(|message| matches!(message.command, -22 | -24 | -6))
            );
            assert_disciple_map_visibility_spawn(&handler, session, &loaded);
        }
    }
}

#[test]
fn disciple_map_visibility_finish_load_reply_is_delivered_only_to_owner() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_103), "petmapwire", |player| {
            player.map_id = MapId(0);
            player.pet = Some(disciple_map_visibility_pet(PetStatus::Protect));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let observer = add_active_test_player(
        &handler,
        session,
        AccountId(98_104),
        "petmappeer",
        |player| {
            player.map_id = MapId(1);
            player.pet = None;
        },
    );
    let player = handler.active_player(session.id).unwrap();
    handler.handle_non_spaceship_map_change(
        session,
        &player,
        MapId(1),
        Position { x: 300, y: 384 },
    );
    assert_eq!(
        handler.active_player(session.id).unwrap().map_id,
        handler.active_player(observer.id).unwrap().map_id
    );
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    let messages = handler.handle(session, Message::new(-39, Vec::new()));
    assert_disciple_map_visibility_spawn(&handler, session, &messages);
    handler.outbound.read().unwrap()[&session.id]
        .send_all_reliable(messages.clone())
        .unwrap();
    let (stream, cipher) = &mut clients[0];
    for expected in messages {
        assert_eq!(read_message(stream, cipher), expected);
    }
    assert_no_message(&mut clients[0]);
    assert_no_message(&mut clients[1]);
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn disciple_map_visibility_does_not_restore_absent_dead_or_fused_disciples() {
    for case in 0..6 {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(98_105), "petmaphidden", |player| {
                player.map_id = MapId(0);
                player.pet = None;
                let mut pet = disciple_map_visibility_pet(PetStatus::Follow);
                match case {
                    0 => return,
                    1 => pet.hp = 0,
                    2 => pet.status = i8::from(PetStatus::GoHome),
                    3 => {
                        pet.status = i8::from(PetStatus::Fusion);
                        pet.fusion_type = PET_FUSION_TYPE;
                        pet.fusion_remaining_ms = 600_000;
                    }
                    4 => pet.status = i8::from(PetStatus::Htvv),
                    _ => pet.status = -1,
                }
                player.pet = Some(pet);
            });
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let player = handler.active_player(session.id).unwrap();
        let pet_id = i32::try_from(-player.id.0).unwrap();
        let ready = handler.handle(session, Message::new(-28, vec![13]));
        let loaded = handler.handle(session, Message::new(-39, Vec::new()));
        assert!(
            ready
                .iter()
                .chain(&loaded)
                .all(|message| { disciple_map_visibility_spawn(message, pet_id).is_none() }),
            "unexpected disciple spawn for hidden case {case}"
        );
    }
}
