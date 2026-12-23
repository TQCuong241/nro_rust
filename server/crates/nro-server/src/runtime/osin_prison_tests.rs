fn assert_osin_prison_power_gate(power: i64, expected_map: MapId) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(98_155), "prisonpower", |player| {
            player.map_id = MapId(154);
            player.power = power;
        });
    open_npc(&handler, session, OSIN_NPC_ID);
    let messages = select_npc(&handler, session, OSIN_NPC_ID, 1);
    let player = handler.active_player(session.id).unwrap();
    running.store(false, Ordering::Release);
    worker.join().unwrap();

    assert_eq!(player.map_id, expected_map);
    assert_eq!(player.power, power);
    assert!(!messages.is_empty());
    if expected_map == MapId(154) {
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].command, -25);
        assert!(messages[0].reader().read_utf().unwrap().contains("60"));
    }
}

#[test]
fn runtime_osin_prison_rejects_power_just_below_sixty_billion() {
    assert_osin_prison_power_gate(59_999_999_999, MapId(154));
}

#[test]
fn runtime_osin_prison_accepts_exactly_sixty_billion_power() {
    assert_osin_prison_power_gate(60_000_000_000, MapId(155));
}

#[test]
fn runtime_osin_prison_accepts_power_just_above_sixty_billion() {
    assert_osin_prison_power_gate(60_000_000_001, MapId(155));
}
