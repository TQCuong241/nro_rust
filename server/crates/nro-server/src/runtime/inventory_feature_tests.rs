include!("radar_collection_tests.rs");

#[test]
fn pet_training_armor_transfer_sends_seven_body_slots_and_full_crystal_stats() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_020), "pettrainarmor", |player| {
            player.map_id = MapId(52);
            player.power = 200_000_000;
            player.inventory = vec![ItemStack {
                slot: 5,
                template_id: ItemTemplateId(1799),
                quantity: 1,
                options: vec![
                    ItemOption {
                        option_id: 9,
                        param: 999,
                    },
                    ItemOption {
                        option_id: 107,
                        param: 3,
                    },
                    ItemOption {
                        option_id: 102,
                        param: 3,
                    },
                    ItemOption {
                        option_id: 50,
                        param: 3,
                    },
                    ItemOption {
                        option_id: 77,
                        param: 5,
                    },
                    ItemOption {
                        option_id: 103,
                        param: 5,
                    },
                ],
                created_at_ms: 123,
            }];
            player.inventory_slot_created_at_ms.fill(0);
            player.inventory_slot_created_at_ms[5] = 123;
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
            pet.power = 200_000_000;
            pet.base_hp = 1_000;
            pet.base_mp = 1_000;
            pet.base_damage = 1_000;
            pet.equipment.clear();
            pet.equipment_capacity = 6;
            pet.equipment_slot_created_at_ms = vec![0; 6];
            pet.refresh_derived_vitals();
            player.pet = Some(pet);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    let original = before.pet.as_ref().unwrap().derived_stats();
    let messages = handler.handle(session, Message::new(-40, vec![6, 5]));
    let equipped = handler.active_player(session.id).unwrap();
    let pet = equipped.pet.as_ref().unwrap();
    assert_eq!(pet.equipment_capacity, 7);
    assert_eq!(pet.equipment[0].slot, 6);
    assert_eq!(pet.equipment[0].template_id, ItemTemplateId(1799));
    assert_eq!(pet.derived_stats().attack, original.attack * 103 / 100);
    assert_eq!(pet.derived_stats().max_hp, original.max_hp * 105 / 100);
    assert_eq!(pet.derived_stats().max_mp, original.max_mp * 105 / 100);
    assert!(messages.contains(
        &encode_pet_detail(&handler.catalog(), pet, handler.client_version(session.id)).unwrap()
    ));
    let detail = messages
        .iter()
        .find(|message| message.command == -107)
        .unwrap();
    let mut reader = detail.reader();
    assert_eq!(reader.read_u8().unwrap(), 2);
    reader.read_i16().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 7);
    for _ in 0..6 {
        assert_eq!(reader.read_i16().unwrap(), -1);
    }
    assert_eq!(reader.read_i16().unwrap(), 1799);
    let removed = handler.handle(session, Message::new(-40, vec![7, 6]));
    let after = handler.active_player(session.id).unwrap();
    assert!(after.pet.as_ref().unwrap().equipment.is_empty());
    assert_eq!(after.pet.as_ref().unwrap().derived_stats(), original);
    assert!(
        after
            .inventory
            .iter()
            .any(|item| item.template_id == ItemTemplateId(1799)
                && item.options == before.inventory[0].options)
    );
    assert!(
        removed.contains(
            &encode_pet_detail(
                &handler.catalog(),
                after.pet.as_ref().unwrap(),
                handler.client_version(session.id)
            )
            .unwrap()
        )
    );
}

const CUSTOM_AURA_RUNTIME_CASES: [(i16, i16); 24] = [
    (1762, 37),
    (1764, 90),
    (1766, 87),
    (1767, 37),
    (1768, 10),
    (1769, 80),
    (1770, 89),
    (1771, 31),
    (1772, 5),
    (1773, 12),
    (1774, 20),
    (1775, 2),
    (1776, 22),
    (1777, 22),
    (1778, 16),
    (1779, 16),
    (1783, 77),
    (1787, 13),
    (1788, 60),
    (1789, 5),
    (1795, 16),
    (1796, 24),
    (1797, 14),
    (1798, 95),
];

fn run_custom_costume_aura_equipment_flow(for_pet: bool) {
    let account = 97_001 + i64::from(for_pet);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(account), "gokugod", |player| {
            player.map_id = MapId(52);
            player.power = 2_000_000;
            player.equipment.clear();
            player.radar_cards.clear();
            player.inventory_capacity = CUSTOM_AURA_RUNTIME_CASES.len();
            player.inventory_slot_created_at_ms = vec![0; player.inventory_capacity];
            player.inventory = CUSTOM_AURA_RUNTIME_CASES
                .into_iter()
                .enumerate()
                .map(|(slot, (template_id, _))| ItemStack {
                    slot: u16::try_from(slot).unwrap(),
                    template_id: ItemTemplateId(template_id),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 0,
                })
                .collect();
            player.pet = for_pet.then(|| {
                let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
                pet.power = 2_000_000;
                pet.equipment.clear();
                pet.equipment_capacity = 6;
                pet.equipment_slot_created_at_ms = vec![0; 6];
                pet
            });
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let peer = add_active_test_player(
        &handler,
        session,
        AccountId(account + 100),
        "godpeer",
        |player| player.pet = None,
    );
    let (network, mut clients) = open_packet_clients(&handler, &[peer.id]);
    let changes = CUSTOM_AURA_RUNTIME_CASES
        .into_iter()
        .flat_map(|(template_id, aura)| [(Some(template_id), aura), (None, -1)])
        .chain([
            (Some(1787), 13),
            (Some(1788), 60),
            (Some(1787), 13),
            (None, -1),
        ]);
    for (template_id, expected_aura) in changes {
        let before = handler.active_player(session.id).unwrap();
        let (action, slot) = match template_id {
            Some(template_id) => (
                if for_pet { 6 } else { 4 },
                u8::try_from(
                    before
                        .inventory
                        .iter()
                        .find(|item| item.template_id == ItemTemplateId(template_id))
                        .unwrap()
                        .slot,
                )
                .unwrap(),
            ),
            None => (if for_pet { 7 } else { 5 }, 5),
        };
        let responses = handler.handle(session, Message::new(-40, vec![action, slot]));
        let current = handler.active_player(session.id).unwrap();
        let equipment = if for_pet {
            &current.pet.as_ref().unwrap().equipment
        } else {
            &current.equipment
        };
        assert_eq!(
            equipment
                .iter()
                .find(|item| item.slot == 5)
                .map(|item| item.template_id.0),
            template_id,
            "pet={for_pet}: {responses:?}",
        );
        let mut writer = nro_protocol::MessageWriter::new();
        writer.write_u8(4);
        let character_id = i32::try_from(current.id.0).unwrap();
        writer.write_i32(if for_pet { -character_id } else { character_id });
        writer.write_i16(expected_aura);
        writer.write_i8(-1);
        let aura = writer.into_message(127);
        assert!(
            responses.contains(&aura),
            "pet={for_pet} item={template_id:?}: {responses:?}"
        );
        let packets =
            hair_peer_packets(&handler, peer, &mut clients[0], "custom-costume-aura", 231);
        let expected_packet = mabu_fight_packet_text(&[aura]);
        assert!(packets.split(';').any(|packet| packet == expected_packet));
    }
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn custom_costume_aura_runtime_owner_wear_swap_and_unequip_reach_self_and_peer() {
    run_custom_costume_aura_equipment_flow(false);
}

#[test]
fn custom_costume_aura_runtime_disciple_wear_swap_and_unequip_reach_self_and_peer() {
    run_custom_costume_aura_equipment_flow(true);
}

#[test]
fn custom_costume_aura_runtime_saved_disciple_costumes_reach_spawn_and_rejoin_packets() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_200), "aurapet", |player| {
            player.map_id = MapId(52);
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
            pet.power = 2_000_000;
            pet.equipment.clear();
            pet.equipment_capacity = 6;
            pet.equipment_slot_created_at_ms = vec![0; 6];
            player.pet = Some(pet);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut player = handler.active_player(session.id).unwrap();
    for (template_id, expected_aura) in CUSTOM_AURA_RUNTIME_CASES {
        player.pet.as_mut().unwrap().equipment = vec![ItemStack {
            slot: 5,
            template_id: ItemTemplateId(template_id),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        }];
        let actor = handler.world_pet(&player).unwrap();
        let presence = nro_services::encode_pet_presence(&actor).unwrap();
        let [high, low] = expected_aura.to_be_bytes();
        assert!(
            presence.payload.ends_with(&[high, low, 255, 255, 255]),
            "saved disciple costume {template_id} has no aura in its spawn packet",
        );
        handler
            .world
            .execute(WorldCommand::RemovePet { master_id: player.id })
            .unwrap();
        let joined = handler
            .world
            .execute(WorldCommand::RegisterPet { pet: actor })
            .unwrap();
        let packets = nro_services::encode_targeted_world_response(&joined).unwrap();
        assert!(
            packets.iter().any(|packet| packet.message == presence),
            "disciple costume {template_id} lost its aura when rejoining the map",
        );
    }
}

fn radar_feature_runtime(
    account: i64,
) -> (RuntimeHandler, SessionContext, Arc<AtomicBool>, WorldWorker) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(account), "radarfeature", |player| {
            player.map_id = MapId(52);
            player.power = 1_000;
            player.base_hp = 100;
            player.equipment.clear();
            player.pet = None;
            player.inventory = vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(828),
                quantity: 4,
                options: Vec::new(),
                created_at_ms: 0,
            }];
        });
    let mut catalog = handler.catalog().as_ref().clone();
    catalog.radars.get_mut(&828).unwrap().max = 2;
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
    (handler, session, running, worker)
}

#[test]
fn inventory_radar_full_collection_toggles_aura_for_self_and_visible_peer_only() {
    let (handler, session, running, worker) = radar_feature_runtime(96_001);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    for _ in 0..4 {
        let messages = handler.handle_bag_item_use(session, 0, None, false);
        assert_eq!(
            messages
                .iter()
                .filter(|message| message.command == 127)
                .count(),
            4
        );
    }
    let collected = handler.active_player(session.id).unwrap();
    assert_eq!(collected.radar_cards[0].level, 2);
    assert!(collected.inventory.is_empty());
    assert!(!collected.radar_cards[0].active);
    let peer = add_active_test_player(
        &handler,
        session,
        AccountId(96_002),
        "radarpeer",
        |player| {
            player.radar_cards.clear();
        },
    );
    let outside = add_active_test_player(
        &handler,
        session,
        AccountId(96_003),
        "radaroutside",
        |player| {
            player.radar_cards.clear();
            player.map_id = MapId(21);
        },
    );
    let (network, mut clients) = open_packet_clients(&handler, &[peer.id, outside.id]);
    for active in [true, false] {
        let messages = handler.handle(session, Message::new(127, vec![1, 3, 60]));
        let current = handler.active_player(session.id).unwrap();
        assert_eq!(current.radar_cards[0].active, active);
        assert_eq!(
            current.max_hp,
            collected.max_hp + if active { 3_000 } else { 0 }
        );
        let aura = nro_services::encode_player_aura(&handler.catalog(), &current);
        assert!(messages.contains(&aura));
        let (stream, cipher) = &mut clients[0];
        assert_eq!(read_message(stream, cipher), aura);
        assert_eq!(
            read_message(stream, cipher),
            nro_services::encode_player_hp_observer(&current)
        );
        assert_no_message(&mut clients[1]);
    }
    assert!(
        handler
            .active_player(peer.id)
            .unwrap()
            .radar_cards
            .is_empty()
    );
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
}

#[test]
fn inventory_radar_stale_selection_and_stopped_world_do_not_consume_cards() {
    let (handler, session, running, worker) = radar_feature_runtime(96_004);
    let expected = handler.active_player(session.id).unwrap();
    let owner = handler
        .sessions
        .lock()
        .unwrap()
        .current_owner_for_session(session.id)
        .unwrap();
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(current)) = sessions.get_mut(&session.id) else {
            unreachable!()
        };
        current.gems += 1;
    }
    let before = handler.active_player(session.id).unwrap();
    assert!(
        handler
            .handle_radar_card_use(
                session,
                &owner,
                &expected,
                nro_services::BagItemSelection::Slot(0)
            )
            .is_empty()
    );
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    let messages = handler.handle_radar_card_use(
        session,
        &owner,
        &before,
        nro_services::BagItemSelection::Slot(0),
    );
    assert!(messages.iter().any(|message| message.command == -25));
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

fn nightly_mabu_feature_time(hour: u64, minute: u64) -> u64 {
    (20_747 * 86_400 + hour * 3_600 + minute * 60 - 7 * 3_600) * 1_000
}

fn nightly_mabu_feature_seed(egg_drops: bool) -> u64 {
    (0..1_000)
        .find(|seed| crate::runtime::nightly_mabu::egg_drop_wins(*seed, 100) == egg_drops)
        .unwrap()
}

fn nightly_mabu_feature_entropy(player_id: PlayerId, egg_drops: bool) -> u64 {
    nightly_mabu_feature_seed(egg_drops)
        ^ u64::from_le_bytes(player_id.0.to_le_bytes())
        ^ u64::from(crate::runtime::nightly_mabu::BOSS_ID.unsigned_abs()).rotate_left(21)
}

fn inventory_feature_defeat_boss(
    handler: &RuntimeHandler,
    session: SessionContext,
    boss_id: i32,
) -> WorldResponse {
    handler
        .world
        .execute(WorldCommand::ConfigureBoss {
            boss_id,
            max_hp: Some(1),
            attack: Some(0),
            respawn_delay_ms: None,
        })
        .unwrap();
    let position = handler
        .world
        .execute(WorldCommand::InspectBosses)
        .unwrap()
        .updates
        .into_iter()
        .find_map(|update| match update.event {
            WorldEvent::BossJoined {
                boss_id: joined_id,
                position,
                ..
            } if joined_id == boss_id => Some(position),
            _ => None,
        })
        .unwrap();
    let player_id = handler.active_player(session.id).unwrap().id;
    handler
        .world
        .execute(WorldCommand::Move {
            player_id,
            position,
        })
        .unwrap();
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            unreachable!()
        };
        player.position = position;
    }
    handler
        .world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: player_id,
            target_id: PlayerId(i64::from(boss_id)),
        })
        .unwrap()
}

fn nightly_mabu_feature_bosses(handler: &RuntimeHandler) -> Vec<WorldEvent> {
    handler
        .world
        .execute(WorldCommand::InspectBosses)
        .unwrap()
        .updates
        .into_iter()
        .filter_map(|update| match update.event {
            event @ WorldEvent::BossJoined { boss_id, .. }
                if boss_id == crate::runtime::nightly_mabu::BOSS_ID =>
            {
                Some(event)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn disabled_boss_events_prevent_nightly_mabu_and_mabu_war_entry() {
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(96_105), "mabudisabled", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.boss_events_enabled = false;
    handler.mabu_battle_enabled = false;
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 0));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());

    let mut player = handler.active_player(session.id).unwrap();
    player.map_id = MapId(52);
    assert_eq!(
        handler.handle_open_mabu_menu(session, &player, NpcTemplateId(OSIN_NPC_ID)),
        RuntimeHandler::notice("Đại chiến Mabư đang tạm tắt"),
    );
    assert_eq!(
        handler.join_mabu_event(session, &player),
        RuntimeHandler::notice("Đại chiến Mabư đang tạm tắt"),
    );
    assert!(handler.scheduled.lock().unwrap().mabu.zones.is_empty());
}

#[test]
fn inventory_nightly_mabu_spawns_once_in_vegeta_at_22h_and_closes_at_23h() {
    let (handler, _, running, worker) =
        active_test_runtime(AccountId(96_005), "mabuwindow", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.tick_nightly_mabu(nightly_mabu_feature_time(21, 59));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());
    for minute in [0, 1, 30, 59] {
        handler.tick_nightly_mabu(nightly_mabu_feature_time(22, minute));
        let bosses = nightly_mabu_feature_bosses(&handler);
        assert_eq!(bosses.len(), 1);
        assert!(matches!(
            bosses[0],
            WorldEvent::BossJoined {
                zone: ZoneKey {
                    map_id: MapId(19),
                    zone_id: ZoneId(0)
                },
                ..
            }
        ));
    }
    handler.tick_nightly_mabu(nightly_mabu_feature_time(23, 0));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());
    assert_eq!(
        handler.scheduled.lock().unwrap().nightly_mabu.active_day,
        None
    );
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 0) + 86_400_000);
    assert_eq!(nightly_mabu_feature_bosses(&handler).len(), 1);
}

#[test]
fn inventory_nightly_mabu_real_boss_kill_drops_one_egg_and_pick_starts_24h_incubation() {
    assert_nightly_mabu_hunt(true);
}

#[test]
fn inventory_nightly_mabu_real_boss_miss_is_final_even_after_replay_and_schedule_reset() {
    assert_nightly_mabu_hunt(false);
}

#[test]
fn inventory_nightly_mabu_egg_roll_is_fifty_percent() {
    let wins = (0..10_000)
        .filter(|seed| crate::runtime::nightly_mabu::egg_drop_wins(*seed, 100))
        .count();
    assert!((4_800..=5_200).contains(&wins), "wins={wins}");
}

#[test]
fn inventory_nightly_mabu_egg_drop_applies_equipment_luck() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(96_107), "mabuluck", |player| {
            player.map_id = MapId(19);
            player.base_hp = 1_000_000;
            player.hp = 1_000_000;
            player.base_damage = 1_000_000;
            player.pet = None;
            player.equipment.push(ItemStack {
                slot: 0,
                template_id: ItemTemplateId(1),
                quantity: 1,
                created_at_ms: 0,
                options: vec![ItemOption {
                    option_id: 236,
                    param: 100,
                }],
            });
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 0));
    let player = handler.active_player(session.id).unwrap();
    let entropy = nightly_mabu_feature_entropy(player.id, false);
    let mut response = inventory_feature_defeat_boss(
        &handler,
        session,
        crate::runtime::nightly_mabu::BOSS_ID,
    );
    handler.attach_boss_drops_with_entropy(&mut response, || entropy);
    let eggs: Vec<_> = response
        .map_items
        .iter()
        .filter(|item| item.template_id == ItemTemplateId(568))
        .collect();
    assert_eq!(eggs.len(), 1);
    assert_eq!(eggs[0].quantity, 1);
    assert_eq!(eggs[0].owner, Some(player.id));
}

fn assert_nightly_mabu_hunt(egg_drops: bool) {
    let account_id = if egg_drops { 96_006 } else { 96_106 };
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(account_id), "mabufullhunt", |player| {
            player.map_id = MapId(19);
            player.base_hp = 1_000_000;
            player.hp = 1_000_000;
            player.base_damage = 1_000_000;
            player.pet = None;
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 0));
    let player_id = handler.active_player(session.id).unwrap().id;
    let mut response = inventory_feature_defeat_boss(
        &handler,
        session,
        crate::runtime::nightly_mabu::BOSS_ID,
    );
    assert!(
        response
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::BossDamaged { died: true, .. }))
    );
    handler.attach_boss_drops_with_entropy(&mut response, || {
        nightly_mabu_feature_entropy(player_id, egg_drops)
    });
    let items = handler
        .world
        .execute(WorldCommand::ListMapItems { player_id })
        .unwrap()
        .map_items;
    let eggs = items
        .iter()
        .filter(|item| item.template_id == ItemTemplateId(568))
        .collect::<Vec<_>>();
    assert_eq!(eggs.len(), usize::from(egg_drops));
    if let Some(egg) = eggs.first() {
        assert_eq!(egg.quantity, 1);
        assert_eq!(egg.owner, Some(player_id));
    }
    handler.attach_boss_drops_with_entropy(&mut response, || {
        nightly_mabu_feature_entropy(player_id, !egg_drops)
    });
    assert_eq!(
        handler
            .world
            .execute(WorldCommand::ListMapItems { player_id })
            .unwrap()
            .map_items
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(568))
            .count(),
        usize::from(egg_drops)
    );
    if let Some(egg) = eggs.first() {
        let picked = handler.pick_map_item(session, i16::try_from(egg.id).unwrap(), false);
        assert!(picked.iter().any(|message| message.command == -20));
    }
    let player = handler.active_player(session.id).unwrap();
    assert_eq!(
        player.mabu_egg.map(|egg| egg.incubation_ms),
        egg_drops.then_some(86_400_000)
    );
    assert!(
        player
            .inventory
            .iter()
            .all(|item| item.template_id != ItemTemplateId(568))
    );
    assert_eq!(
        handler.live_ops.read().nightly_mabu_completed_day,
        Some(20_747)
    );
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 30));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());
    let _ = handler.world.execute(WorldCommand::RemoveBoss {
        boss_id: crate::runtime::nightly_mabu::BOSS_ID,
    });
    handler.scheduled.lock().unwrap().nightly_mabu = Default::default();
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 30));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());
}

#[test]
fn inventory_nightly_mabu_completed_day_and_wrong_reward_origin_are_rejected() {
    let (handler, _, running, worker) = active_test_runtime(AccountId(96_007), "mabuonce", |_| {});
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let boss_id = crate::runtime::nightly_mabu::BOSS_ID;
    let zone = ZoneKey {
        map_id: MapId(19),
        zone_id: ZoneId(0),
    };
    let seed = nightly_mabu_feature_seed(true);
    assert!(
        handler
            .nightly_mabu_rewards(boss_id, zone, 0, seed, 100)
            .drops
            .is_empty()
    );
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 0));
    for (id, source, phase) in [
        (-236, zone, 0),
        (
            boss_id,
            ZoneKey {
                map_id: MapId(120),
                ..zone
            },
            0,
        ),
        (
            boss_id,
            ZoneKey {
                zone_id: ZoneId(1),
                ..zone
            },
            0,
        ),
        (boss_id, zone, 1),
    ] {
        assert!(
            handler
                .nightly_mabu_rewards(id, source, phase, seed, 100)
                .drops
                .is_empty()
        );
    }
    assert_eq!(handler.live_ops.read().nightly_mabu_completed_day, None);
    assert_eq!(
        handler
            .nightly_mabu_rewards(boss_id, zone, 0, seed, 100)
            .drops
            .len(),
        1
    );
    assert!(
        handler
            .nightly_mabu_rewards(boss_id, zone, 0, seed, 100)
            .drops
            .is_empty()
    );
    handler
        .world
        .execute(WorldCommand::RemoveBoss { boss_id })
        .unwrap();
    handler.scheduled.lock().unwrap().nightly_mabu = Default::default();
    handler.tick_nightly_mabu(nightly_mabu_feature_time(22, 30));
    assert!(nightly_mabu_feature_bosses(&handler).is_empty());
}

#[test]
fn inventory_admin_egg_real_broly_vip_kill_drops_a_pickable_egg_not_an_automatic_disciple() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(96_107), "adminegghunt", |player| {
            player.map_id = MapId(20);
            player.base_hp = 1_000_000;
            player.hp = 1_000_000;
            player.base_damage = 1_000_000;
            player.pet = None;
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler
        .live_ops
        .mutate(|state| {
            state.item_drop_rate_percent = 10_000;
            Ok(())
        })
        .unwrap();
    let mut definition = crate::world_bosses::duplicate_legacy_boss_definition(
        &handler.catalog(),
        -241003,
        -241003,
    )
    .unwrap();
    definition.zone_01_spawn_disabled = false;
    for phase in &mut definition.phases {
        phase.map_id = MapId(20);
        phase.candidate_map_ids = vec![MapId(20)];
    }
    handler
        .world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    handler
        .world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -241003,
            map_id: MapId(20),
            preferred_zone: Some(ZoneId(0)),
            position: None,
        })
        .unwrap();
    let mut response = inventory_feature_defeat_boss(&handler, session, -241003);
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::BossDamaged { died: true, .. }
    )));
    handler.attach_boss_drops(&mut response);
    let before_pick = handler.active_player(session.id).unwrap();
    assert!(before_pick.pet.is_none());
    let items = handler
        .world
        .execute(WorldCommand::ListMapItems {
            player_id: before_pick.id,
        })
        .unwrap()
        .map_items;
    let eggs: Vec<_> = items
        .iter()
        .filter(|item| item.template_id == ItemTemplateId(2026))
        .collect();
    assert_eq!(eggs.len(), 1);
    assert_eq!(eggs[0].quantity, 1);
    assert_eq!(eggs[0].owner, Some(before_pick.id));
    let picked = handler.pick_map_item(session, i16::try_from(eggs[0].id).unwrap(), false);
    assert!(picked.iter().any(|message| message.command == -20));
    let after_pick = handler.active_player(session.id).unwrap();
    assert!(after_pick.pet.is_none());
    assert!(after_pick.mabu_egg.is_none());
    assert_eq!(
        after_pick
            .inventory
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(2026))
            .map(|item| item.quantity)
            .sum::<i64>(),
        1
    );
}

#[test]
fn inventory_training_armor_four_runtime_sweep_charges_once_per_minute() {
    let now_ms = unix_time_millis();
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(96_008), "armor4tick", |player| {
            player.map_id = MapId(52);
            player.power = 150_000_000;
            player.equipment.clear();
            player.equipment.push(ItemStack {
                slot: 6,
                template_id: nro_domain::TRAINING_ARMOR_4_TEMPLATE_ID,
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 9,
                    param: 0,
                }],
                created_at_ms: 0,
            });
            player.skills = vec![LearnedSkill {
                template_id: SkillTemplateId(0),
                point: 1,
                last_used_at_ms: now_ms - 1_000,
                current_level: 0,
            }];
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.start_owner_updates(session.id);
    handler.update_owner_training_armor_with_clock(session.id, || now_ms);
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        after
            .equipment
            .iter()
            .find(|item| item.slot == 6)
            .unwrap()
            .options[0]
            .param,
        1
    );
    handler.update_owner_training_armor_with_clock(session.id, || now_ms + 60_000);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
    handler.update_owner_training_armor_with_clock(session.id, || now_ms + 60_001);
    assert_eq!(handler.active_player(session.id).unwrap(), after);
}

#[test]
fn inventory_pet_title_fate_and_technique_book_equip_and_change_real_combat_damage() {
    for (offset, template_id, equipment_slot) in
        [(0, 1039, 7), (1, 1288, 11), (2, 1733, 12), (3, 1044, 10)]
    {
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(96_020 + offset), "equipfeature", |player| {
                player.map_id = MapId(52);
                player.base_damage = 100;
                player.base_critical = 0;
                player.equipment.clear();
                player.pet = None;
                player.inventory = vec![ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(template_id),
                    quantity: 1,
                    options: vec![ItemOption {
                        option_id: 0,
                        param: 10_000,
                    }],
                    created_at_ms: 0,
                }];
            });
        let _runtime = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let messages = item_action_request(&handler, session, 0, 1, 0);
        let current = handler.active_player(session.id).unwrap();
        assert!(current.inventory.is_empty(), "template={template_id}");
        assert!(
            current
                .equipment
                .iter()
                .any(|item| item.slot == equipment_slot
                    && item.template_id == ItemTemplateId(template_id))
        );
        assert!(messages.iter().any(|message| message.command == -37));
        assert_eq!(current.derived_stats().attack, 10_100);
        if matches!(equipment_slot, 11 | 12) {
            assert!(messages.contains(&nro_services::encode_player_effect(
                current.id,
                handler.catalog().items[&ItemTemplateId(template_id)].part,
                if equipment_slot == 11 { 1 } else { 0 },
            )));
        }
        let boss_id = -96_020;
        spawn_boss_radar_fixture(
            &handler,
            boss_id,
            -2,
            "Equipment target",
            current.map_id,
            current.zone_id,
        );
        let position = handler
            .world
            .execute(WorldCommand::InspectBosses)
            .unwrap()
            .updates
            .into_iter()
            .find_map(|update| match update.event {
                WorldEvent::BossJoined {
                    boss_id: id,
                    position,
                    ..
                } if id == boss_id => Some(position),
                _ => None,
            })
            .unwrap();
        handler
            .world
            .execute(WorldCommand::Move {
                player_id: current.id,
                position,
            })
            .unwrap();
        let response = handler
            .world
            .execute(WorldCommand::AttackPlayer {
                attacker_id: current.id,
                target_id: PlayerId(i64::from(boss_id)),
            })
            .unwrap();
        let damage = response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::BossDamaged { damage, .. } => Some(damage),
                _ => None,
            })
            .unwrap();
        assert!(damage > 5_000, "template={template_id} damage={damage}");
    }
}

#[test]
fn inventory_radar_default_drops_match_the_card_mob_and_can_be_earned() {
    let (handler, _, running, worker) = radar_feature_runtime(96_030);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let catalog = handler.catalog();
    let contents =
        fs::read_to_string(handler.data_directory.join("mongodb/drop_rules.json")).unwrap();
    let rules = crate::drop_rules::parse_drop_rules_ndjson(&contents, Some(&catalog)).unwrap();
    handler
        .live_ops
        .mutate(|state| {
            state.drop_rules = rules;
            Ok(())
        })
        .unwrap();
    for card in catalog.radars.values().filter(|card| card.radar_type == 0) {
        let rule = handler
            .live_ops
            .read()
            .drop_rules
            .values()
            .find(|rule| {
                i32::from(rule.template_id.0) == card.id
                    && rule.source == crate::live_ops::LiveDropSource::Mob
                    && rule.source_id == Some(card.mob_id)
            })
            .unwrap()
            .clone();
        assert!(rule.enabled && rule.is_global && !rule.public);
        assert_eq!(
            (
                rule.chance_per_million,
                rule.quantity_min,
                rule.quantity_max
            ),
            (10_000, 1, 1)
        );
        let earned = (0..2_000).any(|seed| {
            handler
                .roll_live_drops_with_luck(
                    crate::live_ops::LiveDropSource::Mob,
                    card.mob_id,
                    MapId(0),
                    1,
                    true,
                    false,
                    seed,
                    0,
                )
                .iter()
                .any(|drop| drop.template_id == rule.template_id)
        });
        assert!(earned, "card={}", card.id);
        assert!(
            handler
                .roll_live_drops_with_luck(
                    crate::live_ops::LiveDropSource::Mob,
                    -1,
                    MapId(0),
                    1,
                    true,
                    false,
                    0,
                    0,
                )
                .iter()
                .all(|drop| drop.template_id != rule.template_id)
        );
    }
}
