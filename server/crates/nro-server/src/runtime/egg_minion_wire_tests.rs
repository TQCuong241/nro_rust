#[test]
fn runtime_egg_minion_client_cast_broadcasts_spawn_and_respects_intrinsic_cooldown() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(1_907), "eggcast907", |player| {
            player.gender = Gender::Namek;
            player.base_mp = 10_000;
            player.mp = 10_000;
            player.max_mp = 10_000;
            player.pet = None;
            player.intrinsic.id = 12;
            player.intrinsic.param1 = 25;
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(12),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }];
            player.selected_skill = Some(SkillTemplateId(12));
        });
    let observer =
        add_active_test_player(&handler, session, AccountId(1_908), "eggpeer908", |_| {});
    let player = handler.active_player(session.id).unwrap();
    let skill = handler.active_skill(&player, SkillTemplateId(12)).unwrap();
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);

    let replies = handler.handle(session, Message::new(-45, vec![0]));
    let cooldown = replies
        .iter()
        .find(|message| message.command == -94)
        .expect("egg intrinsic cooldown reply missing");
    let mut cooldown_reader = cooldown.reader();
    assert_eq!(cooldown_reader.read_i16().unwrap(), skill.spec.skill_id);
    assert_eq!(
        u64::try_from(cooldown_reader.read_i32().unwrap()).unwrap(),
        skill.spec.cooldown_ms - skill.spec.cooldown_ms / 4
    );
    assert_eq!(cooldown_reader.remaining(), 0);

    let (stream, cipher) = &mut clients[0];
    let spawn = read_message(stream, cipher);
    assert_eq!(spawn.command, -95);
    let mut reader = spawn.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i32().unwrap(), player.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), 8);
    assert!(reader.read_i32().unwrap() > 0);
    assert_eq!(reader.remaining(), 0);

    let (stream, cipher) = &mut clients[1];
    let animation = read_message(stream, cipher);
    assert_eq!(animation.command, -45);
    let mut reader = animation.reader();
    assert_eq!(reader.read_u8().unwrap(), 8);
    assert_eq!(reader.read_i32().unwrap(), player.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), skill.spec.skill_id);
    assert_eq!(reader.remaining(), 0);
    assert_eq!(read_message(stream, cipher), spawn);

    let after_cast = handler.active_player(session.id).unwrap();
    assert!(after_cast.mp < player.mp);
    assert!(after_cast.skills[0].last_used_at_ms > 0);
    assert!(
        handler
            .handle(session, Message::new(-45, vec![0]))
            .is_empty()
    );
    let after_rejected = handler.active_player(session.id).unwrap();
    assert_eq!(after_rejected.mp, after_cast.mp);
    assert_eq!(after_rejected.skills, after_cast.skills);
    for client in &mut clients {
        assert_no_message(client);
    }

    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_rank_seven_egg_restores_cooldown_and_casts_when_ready() {
    let last_used = crate::runtime::unix_time_millis() - 180_000;
    let configure = |player: &mut PlayerSnapshot, last_used_at_ms| {
        player.gender = Gender::Namek;
        player.base_mp = 10_000;
        player.mp = 10_000;
        player.max_mp = 10_000;
        player.pet = None;
        player.skills = vec![LearnedSkill {
            template_id: SkillTemplateId(12),
            point: 7,
            last_used_at_ms,
            current_level: 0,
        }];
    };
    let (handler, cooling, running, worker) =
        active_test_runtime(AccountId(1_909), "eggcooling", |player| configure(player, last_used));
    let ready = add_active_test_player(
        &handler,
        cooling,
        AccountId(1_910),
        "eggready",
        |player| configure(player, 0),
    );
    let cooling_before = handler.active_player(cooling.id).unwrap();
    let skill = handler.active_skill(&cooling_before, SkillTemplateId(12)).unwrap();
    let parse_cooldown = |message: &Message| {
        let mut reader = message.reader();
        assert_eq!(reader.read_i16().unwrap(), skill.spec.skill_id);
        let remaining = u64::try_from(reader.read_i32().unwrap()).unwrap();
        assert_eq!(reader.remaining(), 0);
        remaining
    };
    let login = handler.handle(cooling, Message::new(-28, vec![13]));
    let cooldown_index = login
        .iter()
        .position(|message| message.command == -94)
        .unwrap();
    let skills_index = login
        .iter()
        .position(|message| message.command == -30 && message.reader().read_u8().ok() == Some(0))
        .unwrap();
    assert!(skills_index < cooldown_index);
    let restored = parse_cooldown(&login[cooldown_index]);
    assert!(restored > 0 && restored <= skill.spec.cooldown_ms - 180_000);
    assert!(
        handler
            .handle(ready, Message::new(-28, vec![13]))
            .iter()
            .all(|message| message.command != -94)
    );

    let (network, mut clients) = open_packet_clients(&handler, &[cooling.id, ready.id]);
    let cast = Message::new(-45, vec![8, 0, 12]);
    let rejected = handler.handle(cooling, cast.clone());
    assert_eq!(rejected[0].command, -94);
    let remaining = parse_cooldown(&rejected[0]);
    assert!(remaining > 0 && remaining <= restored);
    assert_eq!(rejected[1], encode_player_mp(&cooling_before));
    let cooling_after = handler.active_player(cooling.id).unwrap();
    assert_eq!(cooling_after.skills, cooling_before.skills);
    assert_eq!(cooling_after.mp, cooling_before.mp);
    for client in &mut clients {
        assert_no_message(client);
    }

    let ready_before = handler.active_player(ready.id).unwrap();
    assert!(handler.handle(ready, cast).is_empty());
    let (stream, cipher) = &mut clients[1];
    let spawn = read_message(stream, cipher);
    assert_eq!(spawn.command, -95);
    let mut reader = spawn.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i32().unwrap(), ready_before.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), 50);
    assert!(reader.read_i32().unwrap() > 0);
    let ready_after = handler.active_player(ready.id).unwrap();
    let mana_cost = handler
        .active_skill(&ready_before, SkillTemplateId(12))
        .unwrap()
        .ensure_ready(&RuntimeHandler::combat_stats(&ready_before), last_used)
        .unwrap();
    assert_eq!(ready_after.mp, ready_before.mp - mana_cost);
    assert!(ready_after.skills[0].last_used_at_ms > 0);

    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
