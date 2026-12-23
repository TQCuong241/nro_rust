#[test]
fn owner_update_deadlines_follow_activation_not_charging_start() {
    for map_id in [0, 21, 22, 23] {
        let (handler, owner, running, worker) = active_test_runtime(AccountId(101), "updphase", |player| {
            *player = charging_runtime_player("visible", "low", 1);
            player.map_id = MapId(map_id);
            player.main_task.index = 2;
        });
        let guard = ChargingWorldGuard { running, worker: Some(worker) };
        {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
                panic!("Owner update session is no longer active");
            };
            assert_eq!(active.owner_next_update_at_ms, u64::MAX);
        }
        handler.tick_owner_updates(unix_time_millis() + 1_000);
        assert_eq!(handler.energy_recharge_count(owner.id), 0);
        let before = unix_time_millis();
        handler.start_owner_updates(owner.id);
        let after = unix_time_millis();
        let deadline = {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
                panic!("Owner update session is no longer active");
            };
            active.owner_next_update_at_ms
        };
        assert!(deadline >= before + 500 && deadline <= after + 500);
        handler.start_owner_updates(owner.id);
        {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
                panic!("Owner update session is no longer active");
            };
            assert_eq!(active.owner_next_update_at_ms, deadline);
        }
        assert!(!handler.start_energy_recharge(owner, 8).is_empty());
        handler.tick_owner_updates(deadline - 1);
        assert_eq!(handler.energy_recharge_count(owner.id), 0);
        handler.tick_owner_updates(deadline);
        let expected = u32::from(map_id == 0);
        assert_eq!(handler.energy_recharge_count(owner.id), expected);
        handler.tick_owner_updates(deadline + 999);
        assert_eq!(handler.energy_recharge_count(owner.id), expected);
        handler.tick_owner_updates(deadline + 1_000);
        assert_eq!(handler.energy_recharge_count(owner.id), expected * 2);
        let sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get(&owner.id) else {
            panic!("Owner update session is no longer active");
        };
        assert_eq!(active.owner_next_update_at_ms, deadline + 2_000);
        drop(sessions);
        drop(guard);
    }
}
