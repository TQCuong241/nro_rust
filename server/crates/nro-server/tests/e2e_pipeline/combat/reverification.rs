use super::*;
use nro_world::WorldCommand;

#[path = "post_fix_audit.rs"]
mod post_fix_audit;

fn vitals_update(
    player_id: PlayerId,
    zone: ZoneKey,
    combat_version: u64,
    hp: i64,
    mp: i64,
) -> WorldUpdate {
    WorldUpdate {
        recipients: vec![player_id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id,
            zone,
            hp: Some(hp),
            mp: Some(mp),
            combat_version,
            session_id: 0,
        },
    }
}

#[test]
fn test_reverification_delayed_attack_does_not_refund_spent_mana() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6123, "manacheck", "secret123", "manahero");
    let initial = harness.prepare_combat_player(6123, &[0, 6]);
    let mut client = TestClient::login(&harness, 6123, "manacheck", "secret123");
    client.collect_until_chat("mana initial ready");
    let (catalog, _) = get_test_catalog();
    let mob_index = catalog.maps[&initial.map_id]
        .mob_spawns
        .iter()
        .position(|mob| mob.position == initial.position)
        .unwrap();
    let delayed = harness
        .world_handle
        .execute(WorldCommand::AttackMob {
            player_id: initial.id,
            mob_index: i16::try_from(mob_index).unwrap(),
        })
        .expect("execute actual first skill in World");
    let earlier_mp = delayed
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::MobDamaged {
                player_id,
                attacker_mp,
                damage,
                ..
            } if player_id == initial.id && damage > 0 => Some(attacker_mp),
            _ => None,
        })
        .expect("the held response must contain an actual mob hit");
    client.send(&select_skill(6));
    client.send(&use_non_focus(6));
    let newer_messages = client.collect_until_chat("mana second skill complete");
    let mana_cost =
        initial.max_mp * catalog.skills[&(0, SkillTemplateId(6))].levels[0].mana_use / 100;
    let expected_mp = earlier_mp - mana_cost;
    assert!(mana_cost > 0 && expected_mp >= 0);
    assert_mp_packet(&newer_messages, expected_mp);
    harness.handler.dispatch_world_updates(delayed.updates);
    let received =
        received_player_vitals(&client.collect_until_chat("mana held response delivered"));
    drop(client);
    let saved = saved_after_restart(harness, 6123);
    println!(
        "DELAYED_MANA earlier={earlier_mp} expected={expected_mp} saved={} packets={received:?}",
        saved.mp
    );
    assert_eq!(
        saved.mp, expected_mp,
        "an older mob attack response must not refund mana consumed by a newer TCP skill"
    );
    assert!(!received.contains(&(6, i32::try_from(earlier_mp).unwrap())));
}

#[test]
fn test_reverification_stale_damage_is_not_broadcast_to_observer() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6124, "seencheck", "secret123", "seenhero");
    harness.add_test_user(6125, "seenhealer", "secret123", "seenheal");
    let initial = harness.prepare_combat_player(6124, &[0]);
    let healer = harness.prepare_combat_player(6125, &[7]);
    let mut client = TestClient::login(&harness, 6124, "seencheck", "secret123");
    let mut observer = TestClient::login(&harness, 6125, "seenhealer", "secret123");
    client.collect_until_chat("observer target ready");
    observer.collect_until_chat("observer healer ready");
    let delayed = real_mob_hit(&harness, initial.id, 700);
    let (injured_hp, _) = damaged_vitals(&delayed, initial.id);
    assert!(injured_hp > 0 && injured_hp < initial.max_hp);
    assert!(delayed.updates.iter().any(|update| {
        matches!(update.event, WorldEvent::PlayerDamaged { target_id, .. } if target_id == initial.id)
            && update.recipients.contains(&healer.id)
    }));
    observer.send(&select_skill(7));
    let mut target = MessageWriter::new();
    target.write_i32(i32::try_from(initial.id.0).unwrap());
    observer.send(&target.into_message(Command::ATTACK_PLAYER.0));
    observer.collect_until_chat("observer healing complete");
    let expected_hp = (injured_hp + initial.max_hp / 2).min(initial.max_hp);
    assert!(
        received_player_vitals(&client.collect_until_chat("observer target healed"))
            .contains(&(5, i32::try_from(expected_hp).unwrap()))
    );
    harness.handler.dispatch_world_updates(delayed.updates);
    let messages = observer.collect_until_chat("observer delayed damage delivered");
    let observed_hp = messages
        .iter()
        .filter_map(|message| {
            if message.command != -10 {
                return None;
            }
            let mut reader = message.reader();
            reader.read_u8().ok()?;
            let target_id = i64::from(reader.read_i32().ok()?);
            let hp = i64::from(reader.read_i32().ok()?);
            (target_id == initial.id.0).then_some(hp)
        })
        .collect::<Vec<_>>();
    client.collect_until_chat("observer target final barrier");
    drop(client);
    drop(observer);
    let saved = saved_after_restart(harness, 6124);
    println!(
        "STALE_OBSERVER injured={injured_hp} healed={expected_hp} saved={} observer_hp={observed_hp:?}",
        saved.hp
    );
    assert_eq!(
        saved.hp, expected_hp,
        "the target-side guard must still preserve the heal"
    );
    assert!(
        !observed_hp.contains(&injured_hp),
        "the observer must not receive pre-heal HP after the target has healed: {observed_hp:?}"
    );
}

#[test]
fn test_reverification_previous_connection_hit_cannot_overwrite_new_session() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6126, "epochcheck", "secret123", "epochhero");
    let initial = harness.prepare_combat_player(6126, &[0]);
    let mut old_client = TestClient::login(&harness, 6126, "epochcheck", "secret123");
    old_client.collect_until_chat("epoch first connection ready");
    let first = real_mob_hit(&harness, initial.id, 100);
    damaged_vitals(&first, initial.id);
    let delayed = real_mob_hit(&harness, initial.id, 600);
    let (old_hp, old_version) = damaged_vitals(&delayed, initial.id);
    assert!(old_hp > 0);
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
            "old connection must finish logout and leave World before reconnect"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let mut client = TestClient::login(&harness, 6126, "epochcheck", "secret123");
    client.collect_until_chat("epoch reconnected ready");
    let current = real_mob_hit(&harness, initial.id, 50);
    let (expected_hp, current_version) = damaged_vitals(&current, initial.id);
    assert!(expected_hp > old_hp && current_version < old_version);
    harness.handler.dispatch_world_updates(current.updates);
    client.collect_until_chat("epoch current damage complete");
    harness.handler.dispatch_world_updates(delayed.updates);
    let messages = client.collect_until_chat("epoch previous connection response delivered");
    let stale_damage_packets = messages
        .iter()
        .filter(|message| message.command == -11)
        .count();
    drop(client);
    let saved = saved_after_restart(harness, 6126);
    println!(
        "RECONNECT old_hp={old_hp} old_revision={old_version} current_hp={expected_hp} current_revision={current_version} saved={} stale_packets={stale_damage_packets}",
        saved.hp
    );
    assert_eq!(
        saved.hp, expected_hp,
        "a World response from the previous connection must not overwrite this connection's state"
    );
    assert_eq!(
        stale_damage_packets, 0,
        "a previous-session hit must not be sent to the reconnected client"
    );
}

fn saved_after_restart(mut harness: TestServerHarness, account_id: i64) -> PlayerSnapshot {
    assert!(harness.stop());
    let harness = harness.restart();
    let saved = harness.player(account_id);
    harness.shutdown();
    saved
}

fn real_mob_hit(
    harness: &TestServerHarness,
    player_id: PlayerId,
    damage: i64,
) -> nro_world::WorldResponse {
    harness
        .world_handle
        .execute(WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id,
            raw_damage: damage,
        })
        .expect("World must execute the actual hit")
}

fn damaged_vitals(response: &nro_world::WorldResponse, player_id: PlayerId) -> (i64, u64) {
    response
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id,
                hp_remaining,
                damage,
                combat_version,
                ..
            } if target_id == player_id && damage > 0 => Some((hp_remaining, combat_version)),
            _ => None,
        })
        .expect("the fixture must produce actual nonzero damage")
}

#[test]
fn test_reverification_wrong_zone_event_does_not_poison_same_batch() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6120, "batchcheck", "secret123", "batchhero");
    let initial = harness.prepare_combat_player(6120, &[0]);
    let mut client = TestClient::login(&harness, 6120, "batchcheck", "secret123");
    client.collect_until_chat("batch initial ready");
    let mut change_zone = MessageWriter::new();
    change_zone.write_i8(1);
    client.send(&change_zone.into_message(Command::CHANGE_ZONE.0));
    client.collect_until_chat("batch new zone ready");
    let previous_zone = ZoneKey {
        map_id: initial.map_id,
        zone_id: initial.zone_id,
    };
    let current_zone = ZoneKey {
        map_id: initial.map_id,
        zone_id: ZoneId(1),
    };
    assert_eq!(
        harness
            .world_handle
            .execute(WorldCommand::InspectPlayerTargeting {
                player_id: initial.id
            })
            .unwrap()
            .location,
        Some(current_zone)
    );
    harness.handler.dispatch_world_updates(vec![
        vitals_update(initial.id, previous_zone, 10, 111, 222),
        vitals_update(initial.id, current_zone, 2, 850, 920),
    ]);
    let received = received_player_vitals(&client.collect_until_chat("batch processed"));
    drop(client);
    let saved = saved_after_restart(harness, 6120);
    println!(
        "WRONG_ZONE_BATCH saved=({}, {}) packets={received:?}",
        saved.hp, saved.mp
    );
    assert_eq!(saved.zone_id, ZoneId(1));
    assert_eq!(
        (saved.hp, saved.mp),
        (850, 920),
        "a rejected wrong-zone update must not suppress a valid update in the same batch"
    );
    assert!(received.contains(&(5, 850)) && received.contains(&(6, 920)));
    assert!(!received.contains(&(5, 111)) && !received.contains(&(6, 222)));
}

#[test]
fn test_reverification_conflicting_equal_version_is_not_applied_twice() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6121, "equalcheck", "secret123", "equalhero");
    let initial = harness.prepare_combat_player(6121, &[0]);
    let mut client = TestClient::login(&harness, 6121, "equalcheck", "secret123");
    client.collect_until_chat("equal version ready");
    let zone = ZoneKey {
        map_id: initial.map_id,
        zone_id: initial.zone_id,
    };
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 5, 850, 920)]);
    assert!(
        received_player_vitals(&client.collect_until_chat("equal first accepted"))
            .contains(&(5, 850))
    );
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 5, 200, 300)]);
    let received = received_player_vitals(&client.collect_until_chat("equal duplicate processed"));
    drop(client);
    let saved = saved_after_restart(harness, 6121);
    println!(
        "EQUAL_VERSION saved=({}, {}) packets={received:?}",
        saved.hp, saved.mp
    );
    assert_eq!(
        (saved.hp, saved.mp),
        (850, 920),
        "the same revision with a conflicting payload must not replace committed vitals"
    );
    assert!(!received.contains(&(5, 200)) && !received.contains(&(6, 300)));
}

#[test]
fn test_reverification_zero_version_does_not_reset_stale_guard() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6122, "zerocheck", "secret123", "zerohero");
    let initial = harness.prepare_combat_player(6122, &[0]);
    let mut client = TestClient::login(&harness, 6122, "zerocheck", "secret123");
    client.collect_until_chat("zero version ready");
    let zone = ZoneKey {
        map_id: initial.map_id,
        zone_id: initial.zone_id,
    };
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 5, 850, 920)]);
    assert!(
        received_player_vitals(&client.collect_until_chat("zero first accepted"))
            .contains(&(5, 850))
    );
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 0, 850, 920)]);
    client.collect_until_chat("zero legacy processed");
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(initial.id, zone, 2, 200, 300)]);
    let received = received_player_vitals(&client.collect_until_chat("zero stale processed"));
    drop(client);
    let saved = saved_after_restart(harness, 6122);
    println!(
        "ZERO_VERSION saved=({}, {}) packets={received:?}",
        saved.hp, saved.mp
    );
    assert_eq!(
        (saved.hp, saved.mp),
        (850, 920),
        "even if legacy revision zero is supported, it must not lower the last accepted revision"
    );
    assert!(!received.contains(&(5, 200)) && !received.contains(&(6, 300)));
}
