use super::*;

#[path = "deep_check.rs"]
mod deep_check;

fn real_player_mob_attack(
    harness: &TestServerHarness,
    player: &PlayerSnapshot,
) -> nro_world::WorldResponse {
    let (catalog, _) = get_test_catalog();
    let mob_index = catalog.maps[&player.map_id]
        .mob_spawns
        .iter()
        .position(|mob| mob.position == player.position)
        .expect("fixture must stand next to a training dummy");
    let response = harness
        .world_handle
        .execute(WorldCommand::AttackMob {
            player_id: player.id,
            mob_index: i16::try_from(mob_index).unwrap(),
        })
        .expect("World must execute the actual player attack");
    assert!(response.updates.iter().any(|update| {
        matches!(update.event, WorldEvent::MobDamaged { player_id, damage, .. }
            if player_id == player.id && damage > 0)
    }));
    response
}

fn full_vitals_in_response(
    response: &nro_world::WorldResponse,
    player_id: PlayerId,
) -> (i64, i64, u64) {
    response
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerVitalsChanged {
                player_id: affected,
                hp: Some(hp),
                mp: Some(mp),
                combat_version,
                ..
            } if affected == player_id => Some((hp, mp, combat_version)),
            _ => None,
        })
        .expect("the held attack must contain World-generated full vitals")
}

#[test]
fn test_post_fix_old_session_vitals_cannot_overwrite_reconnected_player() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6130, "vitaepoch", "secret123", "vitaepoch");
    let initial = harness.prepare_combat_player(6130, &[0]);
    let mut old_client = TestClient::login(&harness, 6130, "vitaepoch", "secret123");
    old_client.collect_until_chat("old vitals session ready");
    let old_hit = real_mob_hit(&harness, initial.id, 700);
    let (injured_hp, _) = damaged_vitals(&old_hit, initial.id);
    let delayed = real_player_mob_attack(&harness, &initial);
    let (old_hp, old_mp, old_version) = full_vitals_in_response(&delayed, initial.id);
    assert_eq!(old_hp, injured_hp);
    assert!(old_hp > 0 && old_mp < initial.mp);
    old_client.stream.shutdown(Shutdown::Both).unwrap();
    drop(old_client);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let absent = matches!(
            harness
                .world_handle
                .execute(WorldCommand::InspectPlayerTargeting {
                    player_id: initial.id
                }),
            Err(nro_world::WorldError::PlayerNotFound)
        );
        if absent && harness.handler.live_metrics().active_players == 0 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "old connection must fully leave World and runtime before reconnect"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let mut client = TestClient::login(&harness, 6130, "vitaepoch", "secret123");
    client.collect_until_chat("new vitals session ready");
    let current = real_mob_hit(&harness, initial.id, 50);
    let (expected_hp, current_version) = damaged_vitals(&current, initial.id);
    assert!(expected_hp > old_hp && current_version < old_version);
    harness.handler.dispatch_world_updates(current.updates);
    client.collect_until_chat("new vitals session hit committed");
    harness.handler.dispatch_world_updates(delayed.updates);
    let received =
        received_player_vitals(&client.collect_until_chat("old full vitals response delivered"));
    drop(client);
    let saved = saved_after_restart(harness, 6130);
    println!(
        "POST_FIX_RECONNECT_VITALS old=({old_hp},{old_mp},v{old_version}) current=({expected_hp},{},v{current_version}) saved=({},{}) packets={received:?}",
        initial.mp, saved.hp, saved.mp
    );
    assert_eq!(
        (saved.hp, saved.mp),
        (expected_hp, initial.mp),
        "full vitals produced by the previous session must not overwrite a new session"
    );
    assert!(!received.contains(&(5, i32::try_from(old_hp).unwrap())));
    assert!(!received.contains(&(6, i32::try_from(old_mp).unwrap())));
}

#[test]
fn test_post_fix_newer_hp_only_update_preserves_earlier_mana_spend() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6131, "partialki", "secret123", "partialki");
    let initial = harness.prepare_combat_player(6131, &[0]);
    let mut client = TestClient::login(&harness, 6131, "partialki", "secret123");
    client.collect_until_chat("partial vitals ready");
    let delayed = real_player_mob_attack(&harness, &initial);
    let (earlier_hp, expected_mp, earlier_version) = full_vitals_in_response(&delayed, initial.id);
    let current = real_mob_hit(&harness, initial.id, 50);
    let (expected_hp, current_version) = damaged_vitals(&current, initial.id);
    assert!(expected_mp < initial.mp && expected_mp > 0);
    assert!(current_version > earlier_version && expected_hp < earlier_hp);
    harness.handler.dispatch_world_updates(current.updates);
    client.collect_until_chat("newer hp only event committed");
    harness.handler.dispatch_world_updates(delayed.updates);
    let received = received_player_vitals(
        &client.collect_until_chat("earlier legitimate mana spend delivered"),
    );
    drop(client);
    let saved = saved_after_restart(harness, 6131);
    println!(
        "POST_FIX_PARTIAL_VITALS earlier=({earlier_hp},{expected_mp},v{earlier_version}) newer_hp=({expected_hp},v{current_version}) saved=({},{}) packets={received:?}",
        saved.hp, saved.mp
    );
    assert_eq!(
        (saved.hp, saved.mp),
        (expected_hp, expected_mp),
        "a newer HP-only update must not discard an earlier uncommitted mana spend"
    );
    assert!(!received.contains(&(5, i32::try_from(earlier_hp).unwrap())));
}

#[test]
fn test_post_fix_self_destruct_persists_actual_mana_cost() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6132, "bombcost", "secret123", "bombcost");
    let mut fixture = harness.prepare_combat_player(6132, &[14]);
    fixture.gender = Gender::Saiyan;
    harness
        .repo
        .save(&fixture, fixture.version)
        .expect("save isolated Saiyan skill fixture");
    let initial = harness.player(6132);
    let (catalog, _) = get_test_catalog();
    let template = &catalog.skills[&(2, SkillTemplateId(14))];
    let mana_cost = match nro_domain::ManaUseType::try_from(template.mana_use_type).unwrap() {
        nro_domain::ManaUseType::Fixed => template.levels[0].mana_use,
        nro_domain::ManaUseType::PercentMax => initial.max_mp * template.levels[0].mana_use / 100,
        nro_domain::ManaUseType::All => initial.mp,
    };
    assert!(mana_cost > 0 && mana_cost <= initial.mp);
    let expected_mp = initial.mp - mana_cost;
    let mut client = TestClient::login(&harness, 6132, "bombcost", "secret123");
    client.collect_until_chat("self destruct ready");
    client.send(&select_skill(14));
    client.send(&use_non_focus(14));
    let charging = client.collect_until_chat("self destruct charging");
    assert!(!charging.iter().any(|message| message.command == -17));
    thread::sleep(Duration::from_millis(2_200));
    client.send(&use_non_focus(14));
    let messages = client.collect_until_chat("self destruct executed");
    let received = received_player_vitals(&messages);
    let commands = messages
        .iter()
        .map(|message| message.command)
        .collect::<Vec<_>>();
    drop(client);
    let saved = saved_after_restart(harness, 6132);
    println!(
        "POST_FIX_SELF_DESTRUCT cost={mana_cost} expected_mp={expected_mp} saved=({},{}) packets={received:?} commands={commands:?}",
        saved.hp, saved.mp
    );
    assert_eq!(saved.hp, 0, "the actual TCP skill must kill the caster");
    assert!(
        commands.contains(&-17) && commands.contains(&-60),
        "the caster must receive the self-death and player-attack packets"
    );
    assert_eq!(
        saved.mp, expected_mp,
        "self destruct must save the mana consumed by World, even without delayed delivery"
    );
}

#[test]
fn test_post_fix_zero_version_cannot_replace_committed_positive_vitals() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6133, "zeroreplace", "secret123", "zerostate");
    let initial = harness.prepare_combat_player(6133, &[0]);
    let mut client = TestClient::login(&harness, 6133, "zeroreplace", "secret123");
    client.collect_until_chat("legacy overwrite ready");
    let zone = ZoneKey {
        map_id: initial.map_id,
        zone_id: initial.zone_id,
    };
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 5, 850, 920)]);
    let committed = received_player_vitals(&client.collect_until_chat("positive state committed"));
    assert!(committed.contains(&(5, 850)) && committed.contains(&(6, 920)));
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 0, 123, 456)]);
    let received =
        received_player_vitals(&client.collect_until_chat("conflicting legacy delivered"));
    drop(client);
    let saved = saved_after_restart(harness, 6133);
    println!(
        "POST_FIX_ZERO_OVERWRITE expected=(850,920) saved=({},{}) packets={received:?}",
        saved.hp, saved.mp
    );
    assert_eq!(
        (saved.hp, saved.mp),
        (850, 920),
        "an unversioned legacy event must not overwrite already-versioned committed vitals"
    );
    assert!(!received.contains(&(5, 123)) && !received.contains(&(6, 456)));
}
