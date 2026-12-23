#[test]
fn runtime_energy_shield_client_cast_sends_status_and_owner_timer() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(1_911), "shieldcast911", |player| {
            player.gender = Gender::Earth;
            player.base_mp = 10_000;
            player.mp = 10_000;
            player.max_mp = 10_000;
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(19),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }];
        });
    let observer =
        add_active_test_player(&handler, session, AccountId(1_912), "shieldpeer912", |_| {});
    let player = handler.active_player(session.id).unwrap();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    let mut selection = MessageWriter::new();
    selection.write_i16(19);
    assert!(handler.handle(session, selection.into_message(34)).is_empty());
    assert!(handler.handle(session, Message::new(-45, vec![9])).is_empty());

    let mut effect = MessageWriter::new();
    effect.write_u8(1);
    effect.write_u8(0);
    effect.write_u8(33);
    effect.write_i32(player.id.0 as i32);
    effect.write_i32(player.id.0 as i32);
    let effect = effect.into_message(-124);
    let (stream, cipher) = &mut clients[0];
    assert_eq!(read_message(stream, cipher), effect);
    assert_eq!(
        read_message(stream, cipher),
        Message::new(-106, vec![0x0e, 0xc8, 0, 15])
    );
    let vitals = read_message(stream, cipher);
    assert_eq!(vitals.command, -30);
    assert_eq!(vitals.reader().read_u8().unwrap(), 4);
    assert!(handler.active_player(session.id).unwrap().mp < player.mp);

    let (stream, cipher) = &mut clients[1];
    assert_eq!(read_message(stream, cipher), effect);
    assert_no_message(&mut clients[1]);

    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
