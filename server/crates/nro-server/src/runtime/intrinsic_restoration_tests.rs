#[test]
fn runtime_command_112_restores_java_gold_and_vip_intrinsic_flow() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(902), "oldintrinsic", |player| {
            player.power = 10_000_000_000;
            player.gold = 40_000_000;
            player.gems = 100;
            player.intrinsic.id = 1;
            player.intrinsic.param1 = 15;
            player.intrinsic.technique.core = TechniqueCore::None;
        });
    assert_eq!(
        handler
            .active_player(session.id)
            .unwrap()
            .intrinsic
            .technique
            .core,
        TechniqueCore::None
    );
    let menu = handler.handle(session, Message::new(112, Vec::new()));
    let (npc_id, title, options) = decode_npc_menu(&menu[0]);
    assert_eq!(npc_id, INTRINSIC_MENU_NPC_ID.0);
    assert!(title.starts_with("Nội tại là một kỹ năng bị động"));
    assert_eq!(
        options,
        ["Xem\ntất cả\nNội Tại", "Mở\nNội Tại", "Mở VIP", "Từ chối"]
    );
    let list = select_npc(&handler, session, npc_id, 0);
    let mut reader = list[0].reader();
    assert_eq!(reader.read_i8().unwrap(), 1);
    assert_eq!(reader.read_i8().unwrap(), 1);
    assert_eq!(reader.read_utf().unwrap(), "Nội tại");

    for expected_cost in [10_000_000, 20_000_000] {
        handler.handle(session, Message::new(112, Vec::new()));
        let confirmation = select_npc(&handler, session, npc_id, 1);
        let (_, title, options) = decode_npc_menu(&confirmation[0]);
        assert!(title.contains(&format!("{} Tr vàng", expected_cost / 1_000_000)));
        assert_eq!(options, ["Mở\nNội Tại", "Từ chối"]);
        let before = handler.active_player(session.id).unwrap();
        let rolled = select_npc(&handler, session, npc_id, 0);
        assert!(rolled.iter().any(|message| message.command == 112));
        let after = handler.active_player(session.id).unwrap();
        assert_eq!(after.gold, before.gold - expected_cost);
        assert_eq!(after.intrinsic.count_open, before.intrinsic.count_open + 1);
        assert!(after.intrinsic.id > 0);
        assert_eq!(after.intrinsic.technique, before.intrinsic.technique);
    }

    handler.handle(session, Message::new(112, Vec::new()));
    let confirmation = select_npc(&handler, session, npc_id, 2);
    assert!(decode_npc_menu(&confirmation[0]).1.contains("100 ngọc"));
    select_npc(&handler, session, npc_id, 0);
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(player.gems, 0);
    assert_eq!(player.gold, 10_000_000);
    assert_eq!(player.intrinsic.count_open, 0);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_intrinsic_cooldown_updates_the_client_after_a_successful_skill_use() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(906), "coolintrinsic", |player| {
            player.gender = Gender::Earth;
            player.intrinsic.id = 3;
            player.intrinsic.param1 = 25;
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(6),
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            }];
            player.selected_skill = Some(SkillTemplateId(6));
        });
    let player = handler.active_player(session.id).unwrap();
    let skill = handler.active_skill(&player, SkillTemplateId(6)).unwrap();
    let replies = handler.handle(session, Message::new(-45, vec![0]));
    let cooldown = replies
        .iter()
        .find(|message| message.command == -94)
        .expect("intrinsic cooldown packet missing");
    let mut reader = cooldown.reader();
    assert_eq!(reader.read_i16().unwrap(), skill.spec.skill_id);
    assert_eq!(
        reader.read_i32().unwrap() as u64,
        skill.spec.cooldown_ms - skill.spec.cooldown_ms / 4
    );
    assert_eq!(reader.remaining(), 0);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_intrinsic_rejections_do_not_charge_or_replace_the_current_intrinsic() {
    for (account_id, power, gold, vip) in [
        (903, 9_999_999_999, 40_000_000, false),
        (904, 10_000_000_000, 9_999_999, false),
        (905, 10_000_000_000, 40_000_000, true),
    ] {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(account_id), "badintrinsic", |player| {
                player.power = power;
                player.gold = gold;
                player.gems = 99;
                player.intrinsic.id = 1;
                player.intrinsic.param1 = 15;
            });
        let before = handler.active_player(session.id).unwrap();
        handler.handle(session, Message::new(112, Vec::new()));
        select_npc(
            &handler,
            session,
            INTRINSIC_MENU_NPC_ID.0,
            if vip { 2 } else { 1 },
        );
        let messages = select_npc(&handler, session, INTRINSIC_MENU_NPC_ID.0, 0);
        assert!(messages.iter().all(|message| message.command == -25));
        let after = handler.active_player(session.id).unwrap();
        assert_eq!(
            (after.gold, after.gems, after.intrinsic),
            (before.gold, before.gems, before.intrinsic)
        );
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}
