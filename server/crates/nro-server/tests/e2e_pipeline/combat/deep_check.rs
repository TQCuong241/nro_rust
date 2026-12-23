use super::*;
use nro_domain::{PetSnapshot, PetStatus};

fn prepare_pet(harness: &TestServerHarness, account_id: i64) -> PlayerSnapshot {
    let mut player = harness.prepare_combat_player(account_id, &[0]);
    player.pet = Some(PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "AuditDisciple".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: i8::from(PetStatus::Follow),
        limit_power: 0,
        power: 1_500_000,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp: 2_000,
        base_mp: 1_000,
        base_damage: 10,
        base_defense: 0,
        base_critical: 0,
        point_state: nro_domain::PointCalculationState::default(),
        hp: 2_000,
        mp: 1_000,
        equipment: Vec::new(),
        equipment_capacity: 6,
        equipment_slot_created_at_ms: vec![0; 6],
        skills: player.skills.clone(),
    });
    harness.repo.save(&player, player.version).unwrap();
    harness.player(account_id)
}

fn real_pet_hit(
    harness: &TestServerHarness,
    master: &PlayerSnapshot,
    raw_damage: i64,
) -> (nro_world::WorldResponse, i64) {
    let (catalog, _) = get_test_catalog();
    let mob_index = catalog.maps[&master.map_id]
        .mob_spawns
        .iter()
        .position(|mob| mob.position == master.position)
        .unwrap();
    let response = harness
        .world_handle
        .execute(WorldCommand::MobAttackPet {
            mob_index: i16::try_from(mob_index).unwrap(),
            master_id: master.id,
            raw_damage,
        })
        .expect("the isolated World must damage the real registered pet");
    let hp = response
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PetDamaged {
                master_id,
                hp_remaining,
                damage,
                ..
            } if master_id == master.id && damage > 0 => Some(hp_remaining),
            _ => None,
        })
        .expect("actual nonzero pet damage");
    (response, hp)
}

fn received_mob_hit_hp(messages: &[Message], target: PlayerId) -> Vec<i32> {
    messages
        .iter()
        .filter_map(|message| {
            if message.command != -10 {
                return None;
            }
            let mut reader = message.reader();
            reader.read_i8().ok()?;
            let target_id = reader.read_i32().ok()?;
            let hp = reader.read_i32().ok()?;
            (i64::from(target_id) == target.0).then_some(hp)
        })
        .collect()
}

fn check_pet_damage_order(reverse: bool, account_id: i64) {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(account_id, "petorder", "secret123", "petorder");
    let master = prepare_pet(&harness, account_id);
    let mut client = TestClient::login(&harness, account_id, "petorder", "secret123");
    client.collect_until_chat("pet order ready");
    let (earlier, earlier_hp) = real_pet_hit(&harness, &master, 100);
    let (later, expected_hp) = real_pet_hit(&harness, &master, 150);
    assert!(expected_hp > 0 && expected_hp < earlier_hp);
    let (first, second) = if reverse {
        (later, earlier)
    } else {
        (earlier, later)
    };
    harness.handler.dispatch_world_updates(first.updates);
    client.collect_until_chat("first pet event committed");
    harness.handler.dispatch_world_updates(second.updates);
    let packets = received_mob_hit_hp(
        &client.collect_until_chat("second pet event committed"),
        PlayerId(-master.id.0),
    );
    drop(client);
    let saved = saved_after_restart(harness, account_id);
    let saved_hp = saved.pet.unwrap().hp;
    println!(
        "DEEP_PET_HP reverse={reverse} earlier={earlier_hp} expected={expected_hp} saved={saved_hp} packets={packets:?}"
    );
    assert_eq!(
        saved_hp, expected_hp,
        "older pet HP must never replace the newer hit"
    );
    if reverse {
        assert!(!packets.contains(&i32::try_from(earlier_hp).unwrap()));
    }
}

#[test]
fn test_deep_pet_damage_ordered_control() {
    check_pet_damage_order(false, 6200);
}

#[test]
fn test_deep_observer_only_stale_damage_is_not_sent() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6206, "observevictim", "secret123", "obvictim");
    harness.add_test_user(6207, "observeonly", "secret123", "obonly");
    let target = harness.prepare_combat_player(6206, &[0]);
    let observer = harness.prepare_combat_player(6207, &[0]);
    let mut target_client = TestClient::login(&harness, 6206, "observevictim", "secret123");
    let mut observer_client = TestClient::login(&harness, 6207, "observeonly", "secret123");
    target_client.collect_until_chat("observer only target ready");
    observer_client.collect_until_chat("observer only recipient ready");
    let mut delayed = real_mob_hit(&harness, target.id, 100);
    let (old_hp, old_version) = damaged_vitals(&delayed, target.id);
    let current = real_mob_hit(&harness, target.id, 100);
    let (expected_hp, current_version) = damaged_vitals(&current, target.id);
    assert!(current_version > old_version);
    harness.handler.dispatch_world_updates(current.updates);
    target_client.collect_until_chat("observer target newer hit committed");
    observer_client.collect_until_chat("observer newer hit committed");
    for update in &mut delayed.updates {
        update
            .recipients
            .retain(|recipient| *recipient == observer.id);
    }
    harness.handler.dispatch_world_updates(delayed.updates);
    let packets = received_mob_hit_hp(
        &observer_client.collect_until_chat("observer stale only delivered"),
        target.id,
    );
    drop(target_client);
    drop(observer_client);
    let saved = saved_after_restart(harness, 6206);
    println!(
        "DEEP_OBSERVER_ONLY old_hp={old_hp} expected_hp={expected_hp} saved_hp={} packets={packets:?}",
        saved.hp
    );
    assert_eq!(saved.hp, expected_hp);
    assert!(
        packets.is_empty(),
        "staleness must not depend on the target being a packet recipient"
    );
}

#[test]
fn test_deep_pet_damage_reordering_preserves_latest_hp() {
    check_pet_damage_order(true, 6201);
}

#[test]
fn test_deep_real_tcp_player_attack_pet_saves_mana() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6202, "petowner", "secret123", "petowner");
    harness.add_test_user(6203, "petattacker", "secret123", "petattack");
    let master = prepare_pet(&harness, 6202);
    let attacker = harness.prepare_combat_player(6203, &[0]);
    let mut owner_client = TestClient::login(&harness, 6202, "petowner", "secret123");
    let mut attacker_client = TestClient::login(&harness, 6203, "petattacker", "secret123");
    owner_client.collect_until_chat("pet owner ready");
    attacker_client.collect_until_chat("pet attacker ready");
    harness
        .world_handle
        .execute(WorldCommand::UpdatePlayerTargeting {
            player_id: attacker.id,
            pk_type: nro_world::PK_ALL,
            flag: 0,
            kill_target: None,
            pvp_opponents: Vec::new(),
        })
        .unwrap();
    let (catalog, _) = get_test_catalog();
    let mana_cost = catalog.skills[&(0, SkillTemplateId(0))].levels[0].mana_use;
    assert!(mana_cost > 0);
    let mut attack = MessageWriter::new();
    attack.write_i32(i32::try_from(-master.id.0).unwrap());
    attacker_client.send(&attack.into_message(Command::ATTACK_PLAYER.0));
    let messages = attacker_client.collect_until_chat("actual player pet attack complete");
    let packets = received_player_vitals(&messages);
    drop(attacker_client);
    drop(owner_client);
    let harness = harness.restart();
    let saved_attacker = harness.player(6203);
    let saved_pet = harness.player(6202).pet.unwrap();
    harness.shutdown();
    println!(
        "DEEP_REAL_PLAYER_PET mana_cost={mana_cost} expected_mp={} saved_mp={} saved_pet_hp={} packets={packets:?}",
        attacker.mp - mana_cost,
        saved_attacker.mp,
        saved_pet.hp
    );
    assert!(messages.iter().any(|message| message.command == -60));
    assert!(
        saved_pet.hp < master.pet.unwrap().hp,
        "the TCP attack must actually hit the pet"
    );
    assert_eq!(saved_attacker.mp, attacker.mp - mana_cost);
    assert!(packets.contains(&(6, i32::try_from(saved_attacker.mp).unwrap())));
}

#[test]
fn test_deep_rejected_target_update_preserves_independent_pet_cost() {
    let harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6204, "costowner", "secret123", "costowner");
    harness.add_test_user(6205, "costtarget", "secret123", "costtarget");
    let master = prepare_pet(&harness, 6204);
    let target = harness.prepare_combat_player(6205, &[0]);
    let mut owner_client = TestClient::login(&harness, 6204, "costowner", "secret123");
    let mut target_client = TestClient::login(&harness, 6205, "costtarget", "secret123");
    owner_client.collect_until_chat("independent pet cost ready");
    target_client.collect_until_chat("independent pet target ready");
    let zone = ZoneKey {
        map_id: target.map_id,
        zone_id: target.zone_id,
    };
    harness
        .handler
        .dispatch_world_updates(vec![vitals_update(target.id, zone, 5, 850, 920)]);
    target_client.collect_until_chat("newer target vitals committed");
    harness.handler.dispatch_world_updates(vec![WorldUpdate {
        recipients: vec![master.id, target.id],
        event: WorldEvent::PetPlayerDamaged {
            master_id: master.id,
            pet_id: PlayerId(-master.id.0),
            skill_template_id: SkillTemplateId(0),
            skill_index: 0,
            skill_id: 0,
            used_at_ms: 22_222,
            zone,
            target_id: target.id,
            damage: 100,
            hp_remaining: 700,
            pet_mp: 900,
            critical: false,
            died: false,
            combat_version: 4,
            session_id: 0,
        },
    }]);
    let messages = target_client.collect_until_chat("older target damage delivered");
    owner_client.collect_until_chat("independent pet cost delivered");
    drop(target_client);
    drop(owner_client);
    let harness = harness.restart();
    let saved_pet = harness.player(6204).pet.unwrap();
    let saved_target = harness.player(6205);
    harness.shutdown();
    println!(
        "DEEP_PET_INDEPENDENT_COST target=({},{}) pet_mp={} pet_cooldown={}",
        saved_target.hp, saved_target.mp, saved_pet.mp, saved_pet.skills[0].last_used_at_ms
    );
    assert_eq!((saved_target.hp, saved_target.mp), (850, 920));
    assert!(!messages.iter().any(|message| message.command == -60));
    assert_eq!(
        (saved_pet.mp, saved_pet.skills[0].last_used_at_ms),
        (900, 22_222),
        "reject stale target HP without discarding the independent pet mana and cooldown"
    );
}
