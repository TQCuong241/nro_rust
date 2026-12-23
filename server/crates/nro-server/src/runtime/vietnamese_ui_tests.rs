#[test]
fn vietnamese_runtime_unauthenticated_notices_keep_request_behavior() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_601), "vietnotice", |_| {});
    let unauthenticated = SessionContext {
        id: session.id + 100,
        peer_addr: session.peer_addr,
    };
    let cases = [
        (
            handler.handle_buy_shop_item(unauthenticated, 0, 0),
            "Bạn cần đăng nhập trước khi mua vật phẩm",
        ),
        (
            handler.handle_sell_item(unauthenticated, 0, 0, 0),
            "Bạn cần đăng nhập trước khi bán vật phẩm",
        ),
        (
            handler.handle_clan_list(unauthenticated, ""),
            "Bạn cần đăng nhập để xem danh sách bang hội",
        ),
        (
            handler.handle_zone_chat(unauthenticated, "xin chào"),
            "Bạn cần đăng nhập trước khi trò chuyện",
        ),
        (
            handler.handle_pet_fusion(unauthenticated),
            "Bạn cần đăng nhập trước khi hợp thể với đệ tử",
        ),
        (
            select_npc(&handler, unauthenticated, OSIN_NPC_ID, 0),
            "Bạn cần đăng nhập trước khi chọn chức năng NPC",
        ),
    ];
    let player = handler.active_player(session.id).unwrap();
    running.store(false, Ordering::Release);
    worker.join().unwrap();

    assert_eq!(player.name, "vietnotice");
    assert!(handler.active_player(unauthenticated.id).is_none());
    for (messages, expected) in cases {
        assert_eq!(messages.len(), 1, "{expected}");
        assert_eq!(messages[0].command, -25);
        let mut reader = messages[0].reader();
        assert_eq!(reader.read_utf().unwrap(), expected);
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn vietnamese_runtime_invalid_menu_and_chat_notices() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_602), "vietmenu", |_| {});
    let before = handler.active_player(session.id).unwrap();
    let cases = [
        (
            handler.handle_buy_shop_item(session, 0, 0),
            "Hãy mở cửa hàng trước khi mua vật phẩm",
        ),
        (
            handler.handle_sell_item(session, 0, 0, 0),
            "Hãy mở cửa hàng trước khi bán vật phẩm",
        ),
        (
            select_npc(&handler, session, OSIN_NPC_ID, 0),
            "Hãy mở bảng lựa chọn của NPC trước khi chọn chức năng",
        ),
        (
            handler.handle_global_chat(session, ""),
            "Nội dung chat thế giới phải có từ 1 đến 512 ký tự",
        ),
        (
            handler.handle_zone_chat(session, ""),
            "Nội dung trò chuyện phải có từ 1 đến 256 ký tự",
        ),
    ];
    let after = handler.active_player(session.id).unwrap();
    running.store(false, Ordering::Release);
    worker.join().unwrap();

    assert_eq!(before.gold, after.gold);
    assert_eq!(before.gems, after.gems);
    assert_eq!(before.ruby, after.ruby);
    assert_eq!(before.map_id, after.map_id);
    for (messages, expected) in cases {
        assert_eq!(messages.len(), 1, "{expected}");
        assert_eq!(messages[0].command, -25);
        assert_eq!(messages[0].reader().read_utf().unwrap(), expected);
    }
}
