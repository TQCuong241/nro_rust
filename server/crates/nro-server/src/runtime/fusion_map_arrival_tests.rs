const FUSION_MAP_CASES: [(i8, Gender); 9] = [
    (4, Gender::Earth),
    (4, Gender::Namek),
    (4, Gender::Saiyan),
    (6, Gender::Earth),
    (6, Gender::Namek),
    (6, Gender::Saiyan),
    (8, Gender::Earth),
    (8, Gender::Namek),
    (8, Gender::Saiyan),
];

fn seed_fusion_map_player(player: &mut PlayerSnapshot, fusion_type: i8, gender: Gender) {
    player.gender = gender;
    player.map_id = MapId(0);
    player.power = 2_000_000;
    player.equipment.push(ItemStack {
        slot: 5,
        template_id: ItemTemplateId(1590),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 0,
    });
    let mut pet = basic_pet_snapshot(i8::from(PetStatus::Fusion));
    pet.fusion_type = fusion_type;
    pet.fusion_remaining_ms = if fusion_type == 4 { 600_000 } else { 0 };
    pet.equipment.push(ItemStack {
        slot: 5,
        template_id: ItemTemplateId(1693),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 0,
    });
    player.pet = Some(pet);
}

fn assert_fusion_map_sync(
    handler: &RuntimeHandler,
    session: SessionContext,
    messages: &[Message],
    original: &PlayerSnapshot,
    deadline: Option<Instant>,
) {
    let player = handler.active_player(session.id).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert!(!messages.iter().any(|message| message.command == 125));
    assert!(messages.contains(&encode_player_appearance(&handler.catalog(), &player)));
    assert_eq!(
        nro_services::player_appearance_parts(&handler.catalog(), &player),
        (1578, 1581, 1582)
    );
    assert_eq!(pet.fusion_type, original.pet.as_ref().unwrap().fusion_type);
    assert_eq!(pet.status, i8::from(PetStatus::Fusion));
    assert_eq!(player.equipment, original.equipment);
    assert_eq!(pet.equipment, original.pet.as_ref().unwrap().equipment);
    assert_eq!(player.derived_stats(), original.derived_stats());
    assert!(handler.world_pet(&player).is_none());
    assert_eq!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .pet_fusions
            .get(&session.id)
            .map(|pending| pending.completes_at),
        deadline
    );
    let timer = messages.iter().find(|message| message.command == -106);
    if pet.fusion_type == 4 {
        let mut reader = timer.unwrap().reader();
        assert_eq!(
            reader.read_i16().unwrap(),
            nro_services::fusion_item_icon(player.gender)
        );
        assert!((1..=600).contains(&reader.read_i16().unwrap()));
    } else {
        assert!(timer.is_none());
    }
}

#[test]
fn fusion_map_arrival_transfers_keep_fusion_without_replaying_animation() {
    for (case, (fusion_type, gender)) in FUSION_MAP_CASES.into_iter().enumerate() {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(92_000 + i64::try_from(case).unwrap()),
            "fusionmap",
            |player| seed_fusion_map_player(player, fusion_type, gender),
        );
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let original = handler.active_player(session.id).unwrap();
        let deadline = handler
            .scheduled
            .lock()
            .unwrap()
            .pet_fusions
            .get(&session.id)
            .map(|pending| pending.completes_at);

        let messages = handler.handle_non_spaceship_map_change(
            session,
            &original,
            MapId(1),
            Position { x: 60, y: 384 },
        );
        assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(1));
        assert_fusion_map_sync(&handler, session, &messages, &original, deadline);

        let messages = handler.handle_change_zone(session, 1);
        assert_eq!(
            handler.active_player(session.id).unwrap().zone_id,
            ZoneId(1)
        );
        assert_fusion_map_sync(&handler, session, &messages, &original, deadline);

        let current = handler.active_player(session.id).unwrap();
        let messages =
            handler.handle_spaceship_map_change(session, &current, MapId(7), Some(ZoneId(0)));
        assert_eq!(handler.active_player(session.id).unwrap().map_id, MapId(7));
        assert_fusion_map_sync(&handler, session, &messages, &original, deadline);
    }
}

#[test]
fn fusion_map_arrival_client_ready_restores_fusion_without_animation() {
    for (case, (fusion_type, gender)) in FUSION_MAP_CASES.into_iter().enumerate() {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(92_100 + i64::try_from(case).unwrap()),
            "fusionready",
            |player| seed_fusion_map_player(player, fusion_type, gender),
        );
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let original = handler.active_player(session.id).unwrap();
        let deadline = handler
            .scheduled
            .lock()
            .unwrap()
            .pet_fusions
            .get(&session.id)
            .map(|pending| pending.completes_at);
        let messages = handler.handle(session, Message::new(-28, vec![13]));
        assert_fusion_map_sync(&handler, session, &messages, &original, deadline);
        assert!(
            messages.contains(
                &encode_player_data(
                    &handler.catalog(),
                    &original,
                    handler.client_version(session.id)
                )
                .unwrap()
            )
        );
    }
}

#[test]
fn fusion_map_arrival_visible_players_do_not_replay_animation() {
    for fusion_type in [4, 6, 8] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(92_200 + i64::from(fusion_type)),
            "fusionview",
            |player| seed_fusion_map_player(player, fusion_type, Gender::Saiyan),
        );
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let observer = add_active_test_player(
            &handler,
            session,
            AccountId(92_300 + i64::from(fusion_type)),
            "fusionviewer",
            |player| player.pet = None,
        );
        let player = handler.active_player(session.id).unwrap();
        let viewer = handler.active_player(observer.id).unwrap();
        let mut messages = Vec::new();
        handler.append_visible_players(observer, &viewer, &mut messages);
        assert!(!messages.iter().any(|message| message.command == 125));
        assert!(
            messages.contains(
                &encode_player_presence_with_targeting(
                    &handler.catalog(),
                    &player,
                    handler.client_version(observer.id),
                    0,
                    0
                )
                .unwrap()
            )
        );
    }
}

#[test]
fn fusion_map_arrival_presence_broadcast_does_not_replay_animation() {
    for fusion_type in [4, 6, 8] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(92_400 + i64::from(fusion_type)),
            "fusionenter",
            |player| seed_fusion_map_player(player, fusion_type, Gender::Saiyan),
        );
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let observer = add_active_test_player(
            &handler,
            session,
            AccountId(92_500 + i64::from(fusion_type)),
            "fusionwatch",
            |player| player.pet = None,
        );
        let (_network, mut clients) = open_packet_clients(&handler, &[observer.id]);
        let player = handler.active_player(session.id).unwrap();
        handler.broadcast_player_presence(session, &player);
        let sentinel = Message::new(-99, vec![0x5a]);
        handler.outbound.read().unwrap()[&observer.id]
            .send_all_reliable(vec![sentinel.clone()])
            .unwrap();
        let (stream, cipher) = &mut clients[0];
        let mut messages = Vec::new();
        for _ in 0..16 {
            let message = read_message(stream, cipher);
            if message == sentinel {
                break;
            }
            messages.push(message);
        }
        assert!(!messages.iter().any(|message| message.command == 125));
        assert!(
            messages.contains(
                &encode_player_presence_with_targeting(
                    &handler.catalog(),
                    &player,
                    handler.client_version(observer.id),
                    0,
                    0
                )
                .unwrap()
            )
        );
    }
}
