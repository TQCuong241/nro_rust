#[test]
fn resource_cache_version_query_is_complete_before_login_and_on_reconnect() {
    let (handler, active_session, running, worker) =
        active_test_runtime(AccountId(90_801), "cacheversion", |_| {});
    let mut replies = Vec::new();
    for session_offset in [1, 1, 2] {
        let session = SessionContext {
            id: active_session.id + session_offset,
            peer_addr: active_session.peer_addr,
        };
        assert!(!handler.has_active_player(session.id));
        replies.push(handler.handle(session, Message::new(-74, vec![0])));
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();

    let expected = encode_resource_version_with(handler.game_versions.resource_version);
    for reply in replies {
        assert_eq!(reply, vec![expected.clone()]);
        let mut reader = reply[0].reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(
            reader.read_i32().unwrap(),
            handler.game_versions.resource_version
        );
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn resource_cache_version_query_uses_configured_version_without_starting_download() {
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(90_802), "customcache", |_| {});
    handler.game_versions.resource_version = 9_876_543;
    let reply = handler.handle(session, Message::new(-74, vec![0]));
    running.store(false, Ordering::Release);
    worker.join().unwrap();

    assert_eq!(reply, vec![encode_resource_version_with(9_876_543)]);
    assert!(handler.outbound.read().unwrap().is_empty());
}
