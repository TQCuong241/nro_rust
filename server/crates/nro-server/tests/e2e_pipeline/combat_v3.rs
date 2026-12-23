use super::*;
use nro_domain::{LearnedSkill, MainTaskProgress, MapId, SkillTemplateId, ZoneId};
use nro_world::{WorldEvent, WorldUpdate, ZoneKey};

#[path = "combat/reverification.rs"]
mod reverification;

fn received_player_vitals(messages: &[Message]) -> Vec<(u8, i32)> {
    messages
        .iter()
        .filter_map(|message| {
            if message.command != -30 {
                return None;
            }
            let mut reader = message.reader();
            let subcommand = reader.read_u8().ok()?;
            if !matches!(subcommand, 5 | 6) {
                return None;
            }
            Some((subcommand, reader.read_i32().ok()?))
        })
        .collect()
}

impl TestClient {
    fn collect_until_chat(&mut self, text: &str) -> Vec<Message> {
        self.send(&encode_zone_chat(text));
        let player_id = self.player_id;
        let mut messages = Vec::new();
        self.wait_for("combat completion barrier", |message| {
            if message.command == Command::ZONE_CHAT.0 {
                let mut reader = message.reader();
                if reader
                    .read_i32()
                    .is_ok_and(|sender| i64::from(sender) == player_id.0)
                    && reader.read_utf().is_ok_and(|received| received == text)
                {
                    return true;
                }
            }
            messages.push(message.clone());
            false
        });
        messages
    }
}

impl TestServerHarness {
    fn prepare_combat_player(&self, account_id: i64, templates: &[i16]) -> PlayerSnapshot {
        let (catalog, _) = get_test_catalog();
        let mut player = self.player(account_id);
        player.map_id = MapId(0);
        player.zone_id = ZoneId(0);
        player.position = catalog.maps[&player.map_id]
            .mob_spawns
            .iter()
            .min_by_key(|mob| mob.position.x)
            .unwrap()
            .position;
        player.main_task = MainTaskProgress {
            id: 1,
            index: 0,
            count: 0,
            last_updated_at_ms: 0,
        };
        player.base_hp = 1_000;
        player.base_mp = 1_000;
        player.base_damage = 1_000;
        player.base_defense = 0;
        player.base_critical = 0;
        player.limit_power = i8::try_from(catalog.power_limits.len() - 1).unwrap();
        player.skills.clear();
        if templates.contains(&7) {
            player.gender = Gender::Namek;
        }
        for template in templates {
            let skill = &catalog
                .skills
                .values()
                .find(|s| s.id == SkillTemplateId(*template))
                .expect("template exists")
                .levels[0];
            player.power = player.power.max(skill.power_required);
            player.skills.push(LearnedSkill {
                template_id: SkillTemplateId(*template),
                point: skill.point,
                last_used_at_ms: 0,
                current_level: 0,
            });
        }
        player.selected_skill = Some(SkillTemplateId(templates[0]));
        let stats = player.derived_stats();
        player.hp = stats.max_hp;
        player.max_hp = stats.max_hp;
        player.mp = stats.max_mp;
        player.max_mp = stats.max_mp;
        self.repo
            .save(&player, player.version)
            .expect("save synthetic combat fixture");
        self.player(account_id)
    }

    fn wait_for_saved_combat(
        &self,
        account_id: i64,
        mp: i64,
        template: i16,
        version: u64,
        complete: impl Fn(&PlayerSnapshot) -> bool,
    ) -> PlayerSnapshot {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let saved = self.player(account_id);
            if saved.version > version
                && saved.mp == mp
                && saved.skills.iter().any(|skill| {
                    skill.template_id == SkillTemplateId(template) && skill.last_used_at_ms > 0
                })
                && self.handler.autosave_metrics().saved > 0
                && complete(&saved)
            {
                return saved;
            }
            assert!(
                Instant::now() < deadline,
                "combat autosave incomplete: mp={} expected={} version={} power={} potential={} task_count={}",
                saved.mp,
                mp,
                saved.version,
                saved.power,
                saved.potential,
                saved.main_task.count
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn test_e2e_combat_private_vitals_do_not_overwrite_bystander() {
    let harness = TestServerHarness::spawn(32, 64);
    harness.add_test_user(6103, "caster", "secret123", "casterhero");
    harness.add_test_user(6104, "bystander", "secret123", "spectator");
    let caster = harness.prepare_combat_player(6103, &[6]);
    let bystander = harness.prepare_combat_player(6104, &[0]);
    let mut caster_client = TestClient::login(&harness, 6103, "caster", "secret123");
    let mut bystander_client = TestClient::login(&harness, 6104, "bystander", "secret123");
    caster_client.collect_until_chat("caster ready");
    bystander_client.collect_until_chat("bystander ready");
    caster_client.send(&use_non_focus(6));
    let cast_messages = caster_client.collect_until_chat("private cast complete");
    let level = &get_test_catalog().0.skills[&(0, SkillTemplateId(6))].levels[0];
    let spent_mp = caster.mp - caster.max_mp * level.mana_use / 100;
    assert_mp_packet(&cast_messages, spent_mp);
    let bystander_messages = bystander_client.collect_until_chat("bystander checked");
    assert!(
        bystander_messages
            .iter()
            .any(|message| message.command == -45),
        "bystander still receives visible skill effect"
    );
    assert!(
        !bystander_messages.iter().any(|message| {
            message.command == -30 && matches!(message.payload.first(), Some(4..=6))
        }),
        "caster's self HP/MP packets must never be delivered to another character"
    );
    drop(caster_client);
    drop(bystander_client);
    harness.shutdown();
    println!(
        "E2E_COMBAT_PRIVACY caster_mp={spent_mp} bystander_mp={} public_effect=true private_vitals_leaked=false",
        bystander.mp
    );
}

fn select_skill(template: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(template);
    writer.into_message(Command::SELECT_SKILL.0)
}

fn use_non_focus(template: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(template);
    writer.into_message(-45)
}

fn power_gains(messages: &[Message]) -> Vec<i64> {
    messages
        .iter()
        .filter(|message| message.command == -3)
        .map(|message| {
            let mut reader = message.reader();
            assert_eq!(reader.read_i8().unwrap(), 2);
            let gain = i64::from(reader.read_i32().unwrap());
            assert!(gain > 0);
            assert_eq!(reader.remaining(), 0);
            gain
        })
        .collect()
}

fn assert_mp_packet(messages: &[Message], expected_mp: i64) {
    assert!(
        messages
            .iter()
            .filter_map(private_mp_value)
            .any(|mp| i64::from(mp) == expected_mp),
        "missing authoritative MP packet for {expected_mp}"
    );
}

fn private_mp_value(message: &Message) -> Option<i32> {
    if message.command != -30 || !matches!(message.payload.first(), Some(4 | 6)) {
        return None;
    }
    let mut reader = message.reader();
    let subcommand = reader.read_u8().unwrap();
    if subcommand == 4 {
        match message.payload.len() {
            21 => {
                reader.read_i32().unwrap();
            }
            25 => {
                reader.read_i64().unwrap();
            }
            length => panic!("invalid combined HP/MP/money payload length: {length}"),
        }
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
    } else {
        assert_eq!(message.payload.len(), 5, "invalid standalone MP payload");
    }
    let mp = reader.read_i32().unwrap();
    if subcommand == 4 {
        reader.read_i32().unwrap();
    }
    assert_eq!(reader.remaining(), 0);
    Some(mp)
}

#[test]
fn private_mp_decoder_matches_original_combined_and_legacy_envelopes() {
    let original = include_str!("../../testdata/owner_solar_flare_use_java_points.tsv");
    let mut decoded_original = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 26);
        if fields[11] == "false" {
            assert!(fields[23].is_empty());
            continue;
        }
        let packets = fields[23].split(',').collect::<Vec<_>>();
        assert_eq!(packets.len(), 2);
        assert!(packets[0].starts_with("-45:"));
        assert!(packets[1].starts_with("-30:04"));
        let hex = &packets[1][4..];
        assert_eq!(hex.len(), 50);
        let payload = (0..hex.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            private_mp_value(&Message::new(-30, payload)),
            Some(fields[17].parse().unwrap())
        );
        decoded_original += 1;
    }
    assert_eq!(decoded_original, 6);
    let mut legacy_combined = MessageWriter::new();
    legacy_combined.write_u8(4);
    for value in [123, 456, 300, 549, 789] {
        legacy_combined.write_i32(value);
    }
    assert_eq!(
        private_mp_value(&legacy_combined.into_message(-30)),
        Some(549)
    );
    assert_eq!(
        private_mp_value(&Message::new(-30, vec![6, 0, 0, 2, 37])),
        Some(549)
    );
    assert_eq!(
        private_mp_value(&Message::new(-30, vec![5, 0, 0, 2, 37])),
        None
    );
    assert_eq!(
        private_mp_value(&Message::new(-45, vec![6, 0, 0, 2, 37])),
        None
    );
    for invalid in [vec![4], vec![4; 24], vec![6, 0, 0, 2], vec![6; 6]] {
        assert!(
            std::panic::catch_unwind(|| private_mp_value(&Message::new(-30, invalid))).is_err()
        );
    }
}

#[test]
fn test_e2e_combat_damage_and_blind_persist_across_restart() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6101, "combatdisk", "secret123", "combathero");
    let initial = harness.prepare_combat_player(6101, &[0, 6]);
    let (catalog, _) = get_test_catalog();
    let map = &catalog.maps[&initial.map_id];
    let mob_index = map
        .mob_spawns
        .iter()
        .position(|mob| mob.position == initial.position)
        .unwrap();
    let mut client = TestClient::login(&harness, 6101, "combatdisk", "secret123");
    client.collect_until_chat("combat ready");
    client.send(&select_skill(0));
    let mut attack = MessageWriter::new();
    attack.write_i8(i8::try_from(mob_index).unwrap());
    client.send(&attack.into_message(Command::ATTACK_MOB.0));
    let messages = client.collect_until_chat("mob attack complete");
    let hit = messages
        .iter()
        .find(|message| {
            message.command == -9 && message.payload.first() == Some(&(mob_index as u8))
        })
        .expect("actual mob damage packet, not just a submitted attack");
    let mut reader = hit.reader();
    assert_eq!(usize::from(reader.read_u8().unwrap()), mob_index);
    let hp_remaining = i64::from(reader.read_i32().unwrap());
    let damage = i64::from(reader.read_i32().unwrap());
    assert!(damage > 0 && hp_remaining > 0);
    assert_eq!(damage + hp_remaining, map.mob_spawns[mob_index].max_hp);
    let attack_mp = initial.mp - catalog.skills[&(0, SkillTemplateId(0))].levels[0].mana_use;
    assert_mp_packet(&messages, attack_mp);
    let gains = power_gains(&messages);
    assert_eq!(gains.len(), 1);
    client.send(&select_skill(6));
    client.send(&use_non_focus(6));
    let messages = client.collect_until_chat("blind complete");
    let blind = messages
        .iter()
        .find(|message| message.command == -45)
        .expect("blind wire packet");
    let level = &catalog.skills[&(0, SkillTemplateId(6))].levels[0];
    let mut reader = blind.reader();
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(i64::from(reader.read_i32().unwrap()), initial.id.0);
    assert_eq!(reader.read_i16().unwrap(), level.skill_id);
    let count = reader.read_u8().unwrap();
    let mut affected = Vec::new();
    for _ in 0..count {
        affected.push(usize::from(reader.read_u8().unwrap()));
        assert_eq!(reader.read_u8().unwrap(), level.point + 2);
    }
    let range = 120 + i32::from(level.point) * 30;
    let expected: Vec<_> = map
        .mob_spawns
        .iter()
        .enumerate()
        .filter(|(_, mob)| {
            let dx = i32::from(mob.position.x) - i32::from(initial.position.x);
            let dy = i32::from(mob.position.y) - i32::from(initial.position.y);
            dx * dx + dy * dy <= range * range
        })
        .map(|(index, _)| index)
        .collect();
    assert_eq!(affected, expected);
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.remaining(), 0);
    let expected_mp = attack_mp - initial.max_mp * level.mana_use / 100;
    assert_mp_packet(&messages, expected_mp);
    let expected_gain = gains.iter().sum::<i64>();
    let saved = harness.wait_for_saved_combat(6101, expected_mp, 6, initial.version, |saved| {
        saved.power == initial.power + expected_gain
            && saved.potential == initial.potential + expected_gain
    });
    assert_eq!(saved.power - initial.power, gains.iter().sum::<i64>());
    assert_eq!(
        saved.potential - initial.potential,
        gains.iter().sum::<i64>()
    );
    assert!(saved.skills.iter().all(|skill| skill.last_used_at_ms > 0));
    assert_eq!(harness.handler.autosave_metrics().failed, 0);
    drop(client);
    assert!(harness.stop());
    let stopped = harness.player(6101);
    let harness = harness.restart();
    let restored = harness.player(6101);
    assert_eq!(restored.mp, expected_mp);
    assert_eq!(restored.power, stopped.power);
    assert_eq!(restored.skills, stopped.skills);
    let mut client = TestClient::login(&harness, 6101, "combatdisk", "secret123");
    client.collect_until_chat("combat reconnected");
    client.send(&use_non_focus(6));
    let rejected = client.collect_until_chat("cooldown checked");
    assert!(
        !rejected.iter().any(|message| message.command == -45),
        "reconnect must not reset skill cooldown"
    );
    drop(client);
    harness.shutdown();
    println!(
        "E2E_COMBAT_DISK damage={damage} hp_remaining={hp_remaining} mp={}=>{} power_gain={} blind_mobs={} cooldown_restored=true",
        initial.mp,
        restored.mp,
        gains.iter().sum::<i64>(),
        affected.len()
    );
}

#[test]
fn test_e2e_combat_aoe_credits_each_damaged_and_killed_mob() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6102, "aoedisk", "secret123", "aoehero");
    let initial = harness.prepare_combat_player(6102, &[24]);
    let (catalog, _) = get_test_catalog();
    let map = &catalog.maps[&initial.map_id];
    let expected_mobs: Vec<_> = map
        .mob_spawns
        .iter()
        .enumerate()
        .filter(|(_, mob)| {
            let dx = i32::from(mob.position.x) - i32::from(initial.position.x);
            let dy = i32::from(mob.position.y) - i32::from(initial.position.y);
            dx >= 0 && dx * dx + dy * dy <= 500 * 500
        })
        .map(|(index, _)| index)
        .collect();
    assert!(expected_mobs.len() >= 2 && expected_mobs.len() < 5);
    let mut client = TestClient::login(&harness, 6102, "aoedisk", "secret123");
    client.collect_until_chat("aoe ready");
    client.send(&select_skill(24));
    let mut writer = MessageWriter::new();
    writer.write_i8(20);
    writer.write_i8(24);
    writer.write_i16(500);
    writer.write_i16(0);
    writer.write_i8(1);
    writer.write_i16(initial.position.x);
    writer.write_i16(initial.position.y);
    client.send(&writer.into_message(-45));
    let charged = client.collect_until_chat("aoe charging");
    assert!(!charged.iter().any(|message| message.command == -12));
    thread::sleep(Duration::from_millis(2_200));
    let messages = client.collect_until_chat("aoe complete");
    let mut killed: Vec<_> = messages
        .iter()
        .filter(|message| message.command == -12)
        .map(|message| {
            let mut reader = message.reader();
            let index = usize::from(reader.read_u8().unwrap());
            assert_eq!(
                i64::from(reader.read_i32().unwrap()),
                map.mob_spawns[index].max_hp
            );
            index
        })
        .collect();
    killed.sort_unstable();
    assert_eq!(killed, expected_mobs);
    let gains = power_gains(&messages);
    let level = &catalog.skills[&(0, SkillTemplateId(24))].levels[0];
    let expected_mp = initial.mp - initial.max_mp * level.mana_use / 100;
    assert_mp_packet(&messages, expected_mp);
    let expected_gain = gains.iter().sum::<i64>();
    let saved = harness.wait_for_saved_combat(6102, expected_mp, 24, initial.version, |saved| {
        saved.power == initial.power + expected_gain
            && saved.potential == initial.potential + expected_gain
            && saved.main_task.count == i16::try_from(killed.len()).unwrap()
    });
    println!(
        "E2E_COMBAT_AOE killed={} reward_packets={} task_count={} mp={} power_gain={}",
        killed.len(),
        gains.len(),
        saved.main_task.count,
        saved.mp,
        saved.power - initial.power
    );
    assert_eq!(
        (gains.len(), saved.main_task.count),
        (killed.len(), i16::try_from(killed.len()).unwrap()),
        "every AoE target must grant its own progression and kill credit"
    );
    assert_eq!(saved.power - initial.power, gains.iter().sum::<i64>());
    assert_eq!(
        saved.potential - initial.potential,
        gains.iter().sum::<i64>()
    );
    assert_eq!(harness.handler.autosave_metrics().failed, 0);
    drop(client);
    assert!(harness.stop());
    let harness = harness.restart();
    let restored = harness.player(6102);
    assert_eq!(restored.main_task, saved.main_task);
    assert_eq!(restored.power, saved.power);
    assert_eq!(restored.potential, saved.potential);
    assert_eq!(restored.mp, expected_mp);
    harness.shutdown();
}

#[test]
fn test_e2e_combat_tri_thuong_via_tcp_heals_ally_and_persists() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6105, "healer", "secret123", "healerone");
    harness.add_test_user(6106, "patient", "secret123", "patientone");

    let healer_initial = harness.prepare_combat_player(6105, &[7]);
    let mut patient_initial = harness.prepare_combat_player(6106, &[0]);
    patient_initial.hp = 200;
    patient_initial.mp = 200;
    harness
        .repo
        .save(&patient_initial, patient_initial.version)
        .unwrap();

    let mut healer_client = TestClient::login(&harness, 6105, "healer", "secret123");
    let mut patient_client = TestClient::login(&harness, 6106, "patient", "secret123");

    healer_client.collect_until_chat("healer ready");
    patient_client.collect_until_chat("patient ready");

    healer_client.send(&select_skill(7));

    let mut attack_player = MessageWriter::new();
    attack_player.write_i32(i32::try_from(patient_initial.id.0).unwrap());
    healer_client.send(&attack_player.into_message(Command::ATTACK_PLAYER.0));

    let healer_msgs = healer_client.collect_until_chat("healer heal cast complete");
    let patient_msgs = patient_client.collect_until_chat("patient heal received");

    let (catalog, _) = get_test_catalog();
    let level = &catalog
        .skills
        .values()
        .find(|s| s.id == SkillTemplateId(7))
        .unwrap()
        .levels[0];
    let heal_percent = (i64::from(level.point) + 9) * 5; // 50%
    let expected_patient_hp = 200 + patient_initial.max_hp * heal_percent / 100;
    let expected_healer_mp = healer_initial.mp - healer_initial.max_mp * level.mana_use / 100;

    assert!(
        patient_msgs.iter().any(|m| {
            m.command == -30
                && m.payload.first() == Some(&5)
                && m.payload.get(1..5).is_some_and(|bytes| {
                    i64::from(i32::from_be_bytes(bytes.try_into().unwrap())) == expected_patient_hp
                })
        }),
        "patient must receive updated HP packet"
    );

    assert_mp_packet(&healer_msgs, expected_healer_mp);

    drop(healer_client);
    drop(patient_client);
    assert!(harness.stop());

    let harness = harness.restart();
    let restored_patient = harness.player(6106);
    let restored_healer = harness.player(6105);

    assert_eq!(restored_patient.hp, expected_patient_hp);
    assert_eq!(restored_healer.mp, expected_healer_mp);
    harness.shutdown();
}

#[test]
fn test_e2e_combat_stale_vitals_rejected_by_version() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6107, "vitalsver", "secret123", "vitalshero");
    let initial = harness.prepare_combat_player(6107, &[0]);

    let mut client = TestClient::login(&harness, 6107, "vitalsver", "secret123");
    client.collect_until_chat("vitals client ready");

    let newer_update = WorldUpdate {
        recipients: vec![initial.id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id: initial.id,
            zone: ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            },
            hp: Some(850),
            mp: Some(920),
            combat_version: 5,
            session_id: 0,
        },
    };
    harness.handler.dispatch_world_updates(vec![newer_update]);

    let stale_update = WorldUpdate {
        recipients: vec![initial.id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id: initial.id,
            zone: ZoneKey {
                map_id: MapId(0),
                zone_id: ZoneId(0),
            },
            hp: Some(200),
            mp: Some(200),
            combat_version: 2, // older version!
            session_id: 0,
        },
    };
    harness.handler.dispatch_world_updates(vec![stale_update]);

    let messages = client.collect_until_chat("vitals verified");
    let received_vitals = received_player_vitals(&messages);
    drop(client);
    assert!(harness.stop());

    let harness = harness.restart();
    let restored = harness.player(6107);
    assert_eq!(
        restored.hp, 850,
        "stale vitals with version 2 must not overwrite version 5"
    );
    assert_eq!(
        restored.mp, 920,
        "stale vitals with version 2 must not overwrite version 5"
    );
    harness.shutdown();
    assert!(received_vitals.contains(&(5, 850)));
    assert!(received_vitals.contains(&(6, 920)));
    assert!(
        !received_vitals.contains(&(5, 200)) && !received_vitals.contains(&(6, 200)),
        "stale vitals must not reach the TCP client: {received_vitals:?}"
    );
}

#[test]
fn test_e2e_recheck_old_zone_vitals_do_not_overwrite_after_tcp_zone_change() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6108, "zonevitals", "secret123", "zonehero");
    let initial = harness.prepare_combat_player(6108, &[0]);
    let mut client = TestClient::login(&harness, 6108, "zonevitals", "secret123");
    client.collect_until_chat("old zone ready");

    let mut change_zone = MessageWriter::new();
    change_zone.write_i8(1);
    client.send(&change_zone.into_message(Command::CHANGE_ZONE.0));
    client.collect_until_chat("new zone ready");

    harness.handler.dispatch_world_updates(vec![WorldUpdate {
        recipients: vec![initial.id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id: initial.id,
            zone: ZoneKey {
                map_id: initial.map_id,
                zone_id: initial.zone_id,
            },
            hp: Some(222),
            mp: Some(333),
            combat_version: 6,
            session_id: 0,
        },
    }]);
    let messages = client.collect_until_chat("old zone update processed");
    let received_vitals = received_player_vitals(&messages);
    drop(client);
    assert!(harness.stop());
    let harness = harness.restart();
    let restored = harness.player(6108);
    harness.shutdown();

    assert_eq!(restored.zone_id, ZoneId(1), "TCP zone change must succeed");
    assert_eq!(
        (restored.hp, restored.mp),
        (initial.hp, initial.mp),
        "a late update from zone 0 must not alter the zone 1 snapshot; packets: {received_vitals:?}"
    );
    assert!(
        !received_vitals.contains(&(5, 222)) && !received_vitals.contains(&(6, 333)),
        "a late update from zone 0 must not reach the zone 1 client: {received_vitals:?}"
    );
}

#[test]
fn test_e2e_recheck_delayed_world_damage_does_not_undo_newer_tcp_healing() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6109, "delayedhit", "secret123", "latehero");
    harness.add_test_user(6110, "newhealer", "secret123", "healhero");
    let initial = harness.prepare_combat_player(6109, &[0]);
    harness.prepare_combat_player(6110, &[7]);
    let mut client = TestClient::login(&harness, 6109, "delayedhit", "secret123");
    let mut healer_client = TestClient::login(&harness, 6110, "newhealer", "secret123");
    client.collect_until_chat("delayed damage ready");
    healer_client.collect_until_chat("newer healer ready");

    let delayed_damage = harness
        .world_handle
        .execute(nro_world::WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: initial.id,
            raw_damage: 700,
        })
        .unwrap();
    let injured_hp = delayed_damage
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::PlayerDamaged {
                target_id,
                hp_remaining,
                damage,
                ..
            } if target_id == initial.id && damage > 0 => Some(hp_remaining),
            _ => None,
        })
        .expect("the World must produce an actual damaging hit for the ordering test");
    assert!(
        injured_hp > 0 && injured_hp < initial.max_hp,
        "the ordering fixture must remain alive and injured: {delayed_damage:?}"
    );

    healer_client.send(&select_skill(7));
    let mut heal_target = MessageWriter::new();
    heal_target.write_i32(i32::try_from(initial.id.0).unwrap());
    healer_client.send(&heal_target.into_message(Command::ATTACK_PLAYER.0));
    healer_client.collect_until_chat("healing command complete");
    let healing_messages = client.collect_until_chat("newer healing complete");
    let expected_hp = (injured_hp + initial.max_hp / 2).min(initial.max_hp);
    assert!(
        received_player_vitals(&healing_messages)
            .contains(&(5, i32::try_from(expected_hp).unwrap()))
    );

    harness
        .handler
        .dispatch_world_updates(delayed_damage.updates);
    client.collect_until_chat("older damage delivered");
    drop(client);
    drop(healer_client);
    assert!(harness.stop());
    let harness = harness.restart();
    let restored = harness.player(6109);
    harness.shutdown();
    assert_eq!(
        restored.hp, expected_hp,
        "an older World-produced damage response must not undo healing already delivered over TCP"
    );
}

#[test]
fn test_e2e_recheck_return_to_original_zone_rejects_stale_event_from_first_presence() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(6111, "zonebounce", "secret123", "bouncehero");
    let initial = harness.prepare_combat_player(6111, &[0]);
    let mut client = TestClient::login(&harness, 6111, "zonebounce", "secret123");
    client.collect_until_chat("zone 0 first visit ready");

    let mut change_zone_to_1 = MessageWriter::new();
    change_zone_to_1.write_i8(1);
    client.send(&change_zone_to_1.into_message(Command::CHANGE_ZONE.0));
    client.collect_until_chat("zone 1 visit ready");

    harness.handler.clear_zone_change_cooldowns();
    let mut change_zone_to_0 = MessageWriter::new();
    change_zone_to_0.write_i8(0);
    client.send(&change_zone_to_0.into_message(Command::CHANGE_ZONE.0));
    client.collect_until_chat("zone 0 return ready");

    let valid_newer_update = WorldUpdate {
        recipients: vec![initial.id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id: initial.id,
            zone: ZoneKey {
                map_id: initial.map_id,
                zone_id: ZoneId(0),
            },
            hp: Some(950),
            mp: Some(960),
            combat_version: 10,
            session_id: 0,
        },
    };
    harness
        .handler
        .dispatch_world_updates(vec![valid_newer_update]);
    let newer_messages = client.collect_until_chat("newer update delivered");
    let newer_vitals = received_player_vitals(&newer_messages);
    assert!(newer_vitals.contains(&(5, 950)));
    assert!(newer_vitals.contains(&(6, 960)));

    let stale_first_visit_update = WorldUpdate {
        recipients: vec![initial.id],
        event: WorldEvent::PlayerVitalsChanged {
            player_id: initial.id,
            zone: ZoneKey {
                map_id: initial.map_id,
                zone_id: ZoneId(0),
            },
            hp: Some(300),
            mp: Some(300),
            combat_version: 2,
            session_id: 0,
        },
    };
    harness
        .handler
        .dispatch_world_updates(vec![stale_first_visit_update]);
    let stale_messages = client.collect_until_chat("stale update processed");
    let stale_vitals = received_player_vitals(&stale_messages);
    assert!(
        !stale_vitals.contains(&(5, 300)) && !stale_vitals.contains(&(6, 300)),
        "stale event from prior presence in zone 0 must not be delivered over TCP: {stale_vitals:?}"
    );

    drop(client);
    assert!(harness.stop());
    let harness = harness.restart();
    let restored = harness.player(6111);
    harness.shutdown();

    assert_eq!(restored.zone_id, ZoneId(0));
    assert_eq!(
        (restored.hp, restored.mp),
        (950, 960),
        "persisted snapshot must retain newer vitals after returning to original zone"
    );
}
