#[test]
fn runtime_monkey_client_cast_prepares_then_updates_the_caster_and_observers() {
    let (handler, session, running, mut worker) =
        active_test_runtime(AccountId(1_909), "monkeycast909", |player| {
            player.gender = Gender::Saiyan;
            player.base_hp = 1_000;
            player.hp = 500;
            player.max_hp = 1_000;
            player.base_mp = 10_000;
            player.mp = 10_000;
            player.max_mp = 10_000;
            player.base_damage = 100;
            player.pet = None;
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(13),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }];
            player.selected_skill = Some(SkillTemplateId(13));
        });
    let observer =
        add_active_test_player(&handler, session, AccountId(1_910), "monkeypeer910", |_| {});
    let player = handler.active_player(session.id).unwrap();
    let initial_stats = player.derived_stats();
    let skill = handler.active_skill(&player, SkillTemplateId(13)).unwrap();
    let updates = worker.take_updates().unwrap();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);

    assert!(
        handler
            .handle(session, Message::new(-45, vec![0]))
            .is_empty()
    );
    assert_eq!(handler.player_monkey_form(player.id), None);
    assert_eq!(
        handler.active_player(session.id).unwrap().derived_stats(),
        initial_stats
    );

    let (stream, cipher) = &mut clients[0];
    let preparation = read_message(stream, cipher);
    assert_eq!(preparation.command, -45);
    let mut reader = preparation.reader();
    assert_eq!(reader.read_u8().unwrap(), 6);
    assert_eq!(reader.read_i32().unwrap(), player.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), skill.spec.skill_id);
    assert_eq!(reader.remaining(), 0);
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_player_speed(player.id, 0)
    );
    let (stream, cipher) = &mut clients[1];
    assert_eq!(read_message(stream, cipher), preparation);

    let deadline = Instant::now() + Duration::from_secs(5);
    let transformed = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "monkey transformation never finished");
        let batch = updates.recv_timeout(remaining).unwrap();
        if batch.iter().any(|update| {
            matches!(update.event,
                WorldEvent::MonkeyTransformed { player_id, .. } if player_id == player.id
            )
        }) {
            break batch;
        }
    };
    handler.dispatch_world_response(&WorldResponse {
        updates: transformed,
        ..WorldResponse::default()
    });
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(handler.player_monkey_form(player.id), Some(192));
    assert_eq!(
        after.derived_stats().max_hp,
        initial_stats.max_hp * 140 / 100
    );
    assert_eq!(
        after.derived_stats().attack,
        initial_stats.attack * 104 / 100
    );
    assert_eq!(after.hp, (player.hp * 2).min(after.derived_stats().max_hp));

    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(player.id.0 as i32);
    for part in [192, 193, 194] {
        writer.write_i16(part);
    }
    writer.write_u8(1);
    let appearance = writer.into_message(-90);
    let (stream, cipher) = &mut clients[0];
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_player_speed(player.id, after.movement_speed())
    );
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_player_stats(&after)
    );
    assert_eq!(read_message(stream, cipher), preparation);
    assert_eq!(read_message(stream, cipher), appearance);

    let (stream, cipher) = &mut clients[1];
    assert_eq!(read_message(stream, cipher), preparation);
    assert_eq!(read_message(stream, cipher), appearance);
    let observed_hp = read_message(stream, cipher);
    assert_eq!(observed_hp.command, -30);
    let mut reader = observed_hp.reader();
    assert_eq!(reader.read_u8().unwrap(), 14);
    assert_eq!(reader.read_i32().unwrap(), player.id.0 as i32);
    assert_eq!(reader.read_i32().unwrap(), after.hp as i32);
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(
        reader.read_i32().unwrap(),
        after.derived_stats().max_hp as i32
    );
    assert_eq!(reader.remaining(), 0);

    let mut arrival = Vec::new();
    handler.append_zone_player_effects(&handler.active_player(observer.id).unwrap(), &mut arrival);
    assert_eq!(
        arrival
            .iter()
            .filter(|message| **message == appearance)
            .count(),
        1
    );
    assert!(!arrival.iter().any(|message| *message == preparation));
    for client in &mut clients {
        assert_no_message(client);
    }

    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
