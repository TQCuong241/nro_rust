fn passive_source_fields(scenario: &str) -> Vec<&'static str> {
    include_str!("../../testdata/owner_passive_points_java.tsv").lines().skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>()).find(|fields| fields[1] == scenario).unwrap()
}

fn passive_clock_state(fixture: &LiveOwnerFixture) -> (u64, u64, u64) {
    let sessions = fixture.handler.sessions.lock().unwrap();
    let Some(SessionState::Active(active)) = sessions.get(&fixture.owner.id) else { unreachable!() };
    (active.owner_point_recovery_at_ms, active.owner_stamina_recovery_at_ms, active.dirty_generation)
}

#[test]
fn owner_point_recovery_strict_30000_and_60000_boundaries_publish_only_due_components() {
    let mut fixture = passive_owner_fixture(&passive_source_fields("initial"));
    fixture.handler.start_owner_updates(fixture.owner.id);
    drain_training_armor_setup(&mut fixture);
    let mut prior = (0, 0);
    for (now_ms, hp, mp, stamina, expected_clocks) in [
        (30_000, 300, 700, 998, (0, 0)),
        (30_001, 310, 712, 998, (30_001, 0)),
        (60_000, 310, 712, 998, (30_001, 0)),
        (60_001, 310, 712, 999, (30_001, 60_001)),
        (60_002, 320, 724, 999, (60_002, 60_001)),
        (90_002, 320, 724, 999, (60_002, 60_001)),
        (120_001, 330, 736, 999, (120_001, 60_001)),
        (120_002, 330, 736, 1000, (120_001, 120_002)),
        (180_003, 340, 748, 1000, (180_003, 120_002)),
    ] {
        fixture.handler.update_owner_point_recovery_with_clock(fixture.owner.id, || now_ms);
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!((player.hp, player.mp, player.stamina), (hp, mp, stamina));
        let (recovery_clock, stamina_clock, _) = passive_clock_state(&fixture);
        assert_eq!((recovery_clock, stamina_clock), expected_clocks);
        let mut expected_owner = Vec::new();
        let mut expected_peer = String::new();
        if expected_clocks.0 != prior.0 {
            expected_owner.push(format!("-30:05{hp:08x}"));
            expected_owner.push(format!("-30:06{mp:08x}"));
            expected_peer = format!("-30:0e00000065{hp:08x}00000003eb");
        }
        if expected_clocks.1 != prior.1 { expected_owner.push(format!("-68:{stamina:04x}")); }
        assert_eq!(revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -911), expected_owner.join(","));
        assert_eq!(revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -912), expected_peer);
        assert!(revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -913).is_empty());
        prior = expected_clocks;
    }
}

#[test]
fn owner_point_recovery_dead_and_full_stamina_clocks_follow_original_update_rules() {
    let mut dead = passive_owner_fixture(&passive_source_fields("dead"));
    dead.handler.start_owner_updates(dead.owner.id);
    drain_training_armor_setup(&mut dead);
    for (now_ms, expected_clock, expected_stamina, expected_packets) in [
        (30_001, (30_001, 0), 998, ""),
        (60_001, (30_001, 60_001), 999, "-68:03e7"),
        (60_002, (60_002, 60_001), 999, ""),
    ] {
        dead.handler.update_owner_point_recovery_with_clock(dead.owner.id, || now_ms);
        let player = dead.handler.active_player(dead.owner.id).unwrap();
        assert_eq!((player.hp, player.mp, player.stamina), (0, 173, expected_stamina));
        let (recovery_clock, stamina_clock, _) = passive_clock_state(&dead);
        assert_eq!((recovery_clock, stamina_clock), expected_clock);
        assert_eq!(revival_wire_packets(&dead.handler, dead.owner.id, &mut dead.clients[0], -914), expected_packets);
        assert!(revival_wire_packets(&dead.handler, dead.recipients[1].id, &mut dead.clients[1], -915).is_empty());
        assert!(revival_wire_packets(&dead.handler, dead.recipients[2].id, &mut dead.clients[2], -916).is_empty());
    }
    drop(dead);
    let mut full = passive_owner_fixture(&passive_source_fields("full-stamina-first"));
    full.handler.start_owner_updates(full.owner.id);
    drain_training_armor_setup(&mut full);
    let initial = passive_clock_state(&full);
    full.handler.update_owner_point_recovery_with_clock(full.owner.id, || initial.0 + 1);
    assert_eq!(passive_clock_state(&full), initial);
    drain_training_armor_setup(&mut full);
    let player = {
        let mut sessions = full.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&full.owner.id) else { unreachable!() };
        active.stamina = 999;
        active.player.as_ref().clone()
    };
    let source = full.handler.world_player(&player, full.owner.id);
    full.handler.world.execute(WorldCommand::UpdatePlayerCombatState { player_id: player.id, effects: source.effects, stamina: 999 }).unwrap();
    full.handler.update_owner_point_recovery_with_clock(full.owner.id, || initial.0 + 2);
    let clocks = passive_clock_state(&full);
    assert_eq!((clocks.0, clocks.1), (initial.0, initial.0 + 2));
    assert_eq!(full.handler.active_player(full.owner.id).unwrap().stamina, 1000);
    assert_eq!(revival_wire_packets(&full.handler, full.owner.id, &mut full.clients[0], -917), "-68:03e8");
    assert!(revival_wire_packets(&full.handler, full.recipients[1].id, &mut full.clients[1], -918).is_empty());
    assert!(revival_wire_packets(&full.handler, full.recipients[2].id, &mut full.clients[2], -919).is_empty());
}

#[test]
fn owner_point_recovery_rejects_disabled_home_wrong_binding_and_departed_owner_without_clock_consumption() {
    for scenario in ["disabled", "home", "session", "identity", "departed"] {
        let mut fixture = passive_owner_fixture(&passive_source_fields("initial"));
        if scenario != "disabled" { fixture.handler.start_owner_updates(fixture.owner.id); }
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            match scenario {
                "home" => active.player.map_id = MapId(21),
                "session" => active.player_publication.actor.as_mut().unwrap().session_id += 1,
                "identity" => active.player_publication.actor.as_mut().unwrap().identity = nro_world::ActorIdentity::default(),
                _ => {}
            }
        }
        if scenario == "departed" {
            fixture.handler.world.execute(WorldCommand::Leave { player_id: PlayerId(101) }).unwrap();
        }
        drain_training_armor_setup(&mut fixture);
        let before = fixture.handler.active_player(fixture.owner.id).unwrap();
        let clocks_before = passive_clock_state(&fixture);
        fixture.handler.update_owner_point_recovery(fixture.owner.id);
        assert_eq!(fixture.handler.active_player(fixture.owner.id).unwrap(), before);
        assert_eq!(passive_clock_state(&fixture), clocks_before);
        assert!(revival_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -920).is_empty());
        assert!(revival_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -921).is_empty());
        assert!(revival_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -922).is_empty());
    }
}
