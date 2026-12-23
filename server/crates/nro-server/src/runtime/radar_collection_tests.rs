fn reserve_radar_wish(handler: &RuntimeHandler, session: SessionContext, player_id: PlayerId) {
    handler.scheduled.lock().unwrap().shenron.active.insert(
        player_id,
        crate::runtime::ActiveShenron {
            session_id: session.id,
            player_id,
            star: 1,
            map_id: MapId(0),
            zone_id: ZoneId(0),
            expires_at_ms: unix_time_millis() + 300_000,
        },
    );
}

fn install_radar_test_drops(handler: &RuntimeHandler) {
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
}

#[test]
fn inventory_radar_namec_fragment_uses_the_book_without_consuming_the_pet() {
    let (handler, session, running, worker) = radar_feature_runtime(97_001);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut catalog = handler.catalog().as_ref().clone();
    catalog.radars.get_mut(&1142).unwrap().max = 2;
    *handler.catalog_store.write().unwrap() = Arc::new(catalog);
    handler.with_active_player_mut(session.id, |player| {
        player.inventory[0].template_id = ItemTemplateId(1800);
        player.inventory.push(ItemStack {
            slot: 1,
            template_id: ItemTemplateId(1142),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });
    });
    for _ in 0..4 {
        let messages = handler.handle_bag_item_use(session, 0, None, false);
        assert!(messages.iter().any(|message| message.command == 127));
    }
    let collected = handler.active_player(session.id).unwrap();
    assert_eq!(collected.radar_cards[0].template_id, ItemTemplateId(1142));
    assert_eq!(collected.radar_cards[0].level, 2);
    assert_eq!(collected.inventory.len(), 1);
    assert_eq!(collected.inventory[0].template_id, ItemTemplateId(1142));
    let toggled = handler.handle(session, Message::new(127, vec![1, 4, 118]));
    let active = handler.active_player(session.id).unwrap();
    assert!(active.radar_cards[0].active);
    let aura = nro_services::encode_player_aura(&handler.catalog(), &active);
    assert!(toggled.contains(&aura));
    let mut reader = aura.reader();
    assert_eq!(reader.read_u8().unwrap(), 4);
    assert_eq!(reader.read_i32().unwrap(), active.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), 1);
}

#[test]
fn inventory_radar_shenron_wish_awards_one_fragment_and_replay_cannot_duplicate_it() {
    let (handler, session, running, worker) = radar_feature_runtime(97_002);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.with_active_player_mut(session.id, |player| {
        player.gold = 0;
        player.inventory.clear();
    });
    let before = handler.active_player(session.id).unwrap();
    reserve_radar_wish(&handler, session, before.id);
    let messages = handler.handle_shenron_confirmation(session, &before, 1, 0, 0, 0);
    let rewarded = handler.active_player(session.id).unwrap();
    assert_eq!(rewarded.gold, 2_000_000_000);
    assert_eq!(rewarded.inventory.len(), 1);
    assert_eq!(rewarded.inventory[0].template_id, ItemTemplateId(1800));
    assert_eq!(rewarded.inventory[0].quantity, 1);
    assert!(messages.iter().any(|message| {
        message.command == -25
            && message
                .reader()
                .read_utf()
                .unwrap()
                .contains("Mảnh Rồng Thần Namec")
    }));
    assert!(handler.scheduled.lock().unwrap().shenron.active.is_empty());
    handler.handle_shenron_confirmation(session, &rewarded, 1, 0, 0, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), rewarded);
}

#[test]
fn inventory_radar_full_bag_keeps_the_wish_pending_and_retry_grants_it_once() {
    let (handler, session, running, worker) = radar_feature_runtime(97_003);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.with_active_player_mut(session.id, |player| {
        player.gold = 0;
        player.inventory_capacity = 1;
        player.inventory_slot_created_at_ms.resize(1, 0);
    });
    let before = handler.active_player(session.id).unwrap();
    reserve_radar_wish(&handler, session, before.id);
    let rejected = handler.handle_shenron_confirmation(session, &before, 1, 0, 0, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .shenron
            .active
            .contains_key(&before.id)
    );
    assert!(rejected.iter().any(|message| {
        message.command == -25 && message.reader().read_utf().unwrap().contains("đầy")
    }));
    handler.with_active_player_mut(session.id, |player| player.inventory.clear());
    let retried = handler.active_player(session.id).unwrap();
    handler.handle_shenron_confirmation(session, &retried, 1, 0, 0, 0);
    let rewarded = handler.active_player(session.id).unwrap();
    assert_eq!(rewarded.gold, 2_000_000_000);
    assert_eq!(rewarded.inventory[0].template_id, ItemTemplateId(1800));
    assert_eq!(rewarded.inventory[0].quantity, 1);
    assert!(handler.scheduled.lock().unwrap().shenron.active.is_empty());
}

#[test]
fn inventory_radar_cancelled_or_invalid_wishes_do_not_award_fragments() {
    let (handler, session, running, worker) = radar_feature_runtime(97_004);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let before = handler.active_player(session.id).unwrap();
    reserve_radar_wish(&handler, session, before.id);
    handler.handle_shenron_confirmation(session, &before, 1, 0, 0, 1);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    handler.handle_shenron_confirmation(session, &before, 1, 0, 99, 0);
    assert_eq!(handler.active_player(session.id).unwrap(), before);
}

#[test]
fn inventory_radar_boss_fragments_match_their_canonical_id_and_dungeon_map() {
    let (handler, _session, running, worker) = radar_feature_runtime(97_005);
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    install_radar_test_drops(&handler);
    for (card_id, boss_id, map_id) in [(840, -4, 59), (841, -7, 54), (842, -6, 62)] {
        let drops = handler.roll_live_drops_with_luck(
            crate::live_ops::LiveDropSource::Boss,
            boss_id,
            MapId(map_id),
            0,
            true,
            false,
            0,
            0,
        );
        let matching = drops
            .iter()
            .filter(|drop| drop.template_id == ItemTemplateId(card_id))
            .collect::<Vec<_>>();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].quantity, 1);
        assert!(!matching[0].public);
        for (source, source_id, source_map) in [
            (crate::live_ops::LiveDropSource::Boss, boss_id, MapId(0)),
            (crate::live_ops::LiveDropSource::Boss, -999, MapId(map_id)),
            (crate::live_ops::LiveDropSource::Mob, boss_id, MapId(map_id)),
        ] {
            assert!(
                handler
                    .roll_live_drops_with_luck(source, source_id, source_map, 0, true, false, 0, 0,)
                    .iter()
                    .all(|drop| drop.template_id != ItemTemplateId(card_id))
            );
        }
    }
}

#[test]
fn inventory_radar_real_instanced_boss_kill_drops_a_collectible_fragment() {
    let clan_id = ClanId(97_007);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_007), "radarbosshunt", |player| {
            player.map_id = MapId(59);
            player.clan_id = Some(clan_id);
            player.main_task.id = 19;
            player.main_task.index = 1;
            player.base_hp = 1_000_000;
            player.hp = 1_000_000;
            player.base_damage = 1_000_000;
            player.pet = None;
            player.inventory.clear();
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    install_radar_test_drops(&handler);
    let rule = r#"{"_id":97007,"enabled":true,"source":"boss","source_id":-4,"map_id":59,"is_global":false,"min_level":null,"max_level":null,"template_id":840,"quantity_min":1,"quantity_max":1,"chance_per_million":1000000,"public":false,"account_active_required":null,"required_option":null,"revision":1,"options":[],"option_profile":null,"description":"Trung úy Trắng test"}"#;
    let fragment_rule =
        crate::drop_rules::parse_drop_rules_ndjson(rule, Some(&handler.catalog())).unwrap();
    handler.live_ops.mutate(|state| {
        state.drop_rules.extend(fragment_rule);
        Ok(())
    }).unwrap();
    let runtime_id = -97_007;
    let player = handler.active_player(session.id).unwrap();
    let teammates = [
        (PlayerId(97_008), clan_id, MapId(58)),
        (PlayerId(97_009), ClanId(97_009), MapId(59)),
    ].map(|(id, clan, map)| {
        let mut other = player.clone();
        other.id = id;
        other.account_id = AccountId(id.0);
        other.name = format!("ribbontest{}", id.0);
        other.clan_id = Some(clan);
        other.map_id = map;
        let other_session = SessionContext { id: id.0 as u64, peer_addr: session.peer_addr };
        assert!(handler.activate_player(other_session, other));
        handler.with_active_player_mut(other_session.id, |active| active.clan_id = Some(clan));
        other_session
    });
    let boss = crate::runtime::PreparedInstanceBoss {
        runtime_id,
        canonical_id: -4,
        map_id: player.map_id,
        name: "Trung úy Trắng".to_owned(),
        head: 141,
        body: 142,
        leg: 143,
        attack: 0,
        max_hp: 1,
        position: player.position,
    };
    handler
        .spawn_prepared_instance_bosses(player.zone_id, &[boss])
        .unwrap();
    handler
        .scheduled
        .lock()
        .unwrap()
        .clan_instances
        .bosses
        .insert(
            runtime_id,
            crate::runtime::InstanceBossRegistration {
                canonical_id: -4,
                clan_id,
                zone_id: player.zone_id,
                kind: crate::runtime::ClanInstanceKind::RedRibbon,
            },
        );
    let joined = handler.world.execute(WorldCommand::InspectBosses).unwrap();
    let position = joined
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::BossJoined {
                boss_id, position, ..
            } if boss_id == runtime_id => Some(position),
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
    handler.with_active_player_mut(session.id, |player| player.position = position);
    let mut response = handler
        .world
        .execute(WorldCommand::AttackPlayer {
            attacker_id: player_id,
            target_id: PlayerId(i64::from(runtime_id)),
        })
        .unwrap();
    assert!(
        response
            .updates
            .iter()
            .any(|update| { matches!(update.event, WorldEvent::BossDamaged { died: true, .. }) })
    );
    handler.attach_boss_drops(&mut response);
    assert_eq!(handler.active_player(session.id).unwrap().main_task.index, 2);
    assert_eq!(handler.active_player(teammates[0].id).unwrap().main_task.index, 2);
    assert_eq!(handler.active_player(teammates[1].id).unwrap().main_task.index, 1);
    let drops = handler
        .world
        .execute(WorldCommand::ListMapItems { player_id })
        .unwrap()
        .map_items;
    let fragment = drops
        .iter()
        .find(|item| item.template_id == ItemTemplateId(840))
        .unwrap();
    assert_eq!(fragment.quantity, 1);
    assert_eq!(fragment.owner, Some(player_id));
    handler.pick_map_item(session, i16::try_from(fragment.id).unwrap(), false);
    let before = handler.active_player(session.id).unwrap();
    let slot = before
        .inventory
        .iter()
        .find(|item| item.template_id == ItemTemplateId(840))
        .unwrap()
        .slot;
    handler.handle_bag_item_use(session, i8::try_from(slot).unwrap(), None, false);
    let collected = handler.active_player(session.id).unwrap();
    assert_eq!(collected.radar_cards.len(), 1);
    assert_eq!(collected.radar_cards[0].template_id, ItemTemplateId(840));
    assert_eq!(collected.radar_cards[0].amount, 1);
    assert!(
        collected
            .inventory
            .iter()
            .all(|item| item.template_id != ItemTemplateId(840))
    );
}

#[test]
fn inventory_radar_cyclops_treasure_contains_both_rare_cards_without_repeating() {
    let clan_id = ClanId(97_006);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_006), "radartreasure", |player| {
            player.clan_id = Some(clan_id);
            player.map_id = MapId(62);
            player.zone_id = ZoneId(0);
        });
    let _runtime = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    handler
        .scheduled
        .lock()
        .unwrap()
        .clan_instances
        .red_ribbon
        .insert(
            clan_id,
            crate::runtime::RedRibbonInstance {
                zone_id: player.zone_id,
                expires_at_ms: unix_time_millis() + 300_000,
                pickup_expires_at_ms: None,
                remaining_mobs: HashSet::new(),
                alive_bosses: HashSet::new(),
                boss_ids: Vec::new(),
                won: false,
                ready: true,
            },
        );
    handler.handle_red_ribbon_cyclops_selection(session, &player, 0);
    assert!(
        handler
            .world
            .execute(WorldCommand::ListMapItems {
                player_id: player.id
            })
            .unwrap()
            .map_items
            .is_empty()
    );
    handler
        .scheduled
        .lock()
        .unwrap()
        .clan_instances
        .red_ribbon
        .get_mut(&clan_id)
        .unwrap()
        .won = true;
    handler.handle_red_ribbon_cyclops_selection(session, &player, 0);
    let earned = handler
        .world
        .execute(WorldCommand::ListMapItems {
            player_id: player.id,
        })
        .unwrap()
        .map_items;
    for card_id in [859, 956] {
        let matching = earned
            .iter()
            .filter(|item| item.template_id == ItemTemplateId(card_id))
            .collect::<Vec<_>>();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].quantity, 1);
    }
    handler.handle_red_ribbon_cyclops_selection(session, &player, 0);
    let repeated = handler
        .world
        .execute(WorldCommand::ListMapItems {
            player_id: player.id,
        })
        .unwrap()
        .map_items;
    assert_eq!(repeated.len(), earned.len());
}

#[test]
fn shenron_personal_cooldown_survives_relogin_and_ends_at_exactly_ten_minutes() {
    use crate::runtime::{ActiveShenron, SHENRON_PUMPKIN_STAR, ShenronRuntimeState};
    let mut dragons = ShenronRuntimeState::default();
    let first = ActiveShenron {
        session_id: 51,
        player_id: PlayerId(1001),
        star: 1,
        map_id: MapId(0),
        zone_id: ZoneId(0),
        expires_at_ms: 301_000,
    };
    let other = ActiveShenron {
        session_id: 52,
        player_id: PlayerId(1002),
        ..first
    };
    dragons.reserve(first, 1000).unwrap();
    assert!(dragons.depart(first, 2000));
    assert!(!dragons.depart(first, 3000));
    dragons.reserve(other, 2001).unwrap();
    let relogged = ActiveShenron {
        session_id: 99,
        star: SHENRON_PUMPKIN_STAR,
        expires_at_ms: 902_000,
        ..first
    };
    assert!(
        dragons
            .reserve(relogged, 2001)
            .unwrap_err()
            .contains("600 giây")
    );
    assert_eq!(dragons.expire(302_000), vec![other]);
    assert_eq!(dragons.cooldown_until[&other.player_id], 901_000);
    assert!(
        dragons
            .reserve(relogged, 601_999)
            .unwrap_err()
            .contains(" 1 giây")
    );
    dragons.reserve(relogged, 602_000).unwrap();
    assert!(!dragons.depart(first, 602_001));
    assert_eq!(dragons.active.get(&first.player_id), Some(&relogged));
}

#[test]
fn shenron_same_zone_players_can_summon_and_wish_independently() {
    let (handler, a, running, worker) =
        active_test_runtime(AccountId(97_091), "wish_a", |player| {
            player.map_id = MapId(0);
            player.zone_id = ZoneId(0);
            player.gold = 0;
            player.inventory_slot_created_at_ms.fill(0);
            player.inventory = (14..=20)
                .map(|id| ItemStack {
                    slot: (id - 14) as u16,
                    template_id: ItemTemplateId(id),
                    quantity: 3,
                    options: vec![],
                    created_at_ms: 0,
                })
                .collect();
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let b = add_active_test_player(&handler, a, AccountId(97_092), "wishb", |_| {});
    let observer = add_active_test_player(&handler, a, AccountId(97_094), "wishobs", |_| {});
    let summon = |session: SessionContext| {
        let player = handler.active_player(session.id).unwrap();
        handler.handle_shenron_summon_selection(
            session,
            &player,
            nro_services::BagItemSelection::Template(ItemTemplateId(14)),
            1,
            1,
        )
    };
    let wish = |session: SessionContext| {
        let player = handler.active_player(session.id).unwrap();
        handler.handle_shenron_confirmation(session, &player, 1, 0, 0, 0)
    };
    let appeared = |packets: &[Message]| {
        packets
            .iter()
            .any(|m| m.command == -83 && m.payload.first() == Some(&0))
    };
    assert!(appeared(&summon(a)));
    let before = handler.active_player(a.id).unwrap();
    assert!(!appeared(&summon(a)));
    assert_eq!(handler.active_player(a.id).unwrap(), before);
    assert!(appeared(&summon(b)));
    assert_eq!(handler.scheduled.lock().unwrap().shenron.active.len(), 2);
    let pending = handler.active_player(b.id).unwrap();
    assert_eq!(pending.inventory[0].quantity, 2);
    handler.handle_shenron_confirmation(a, &pending, 1, 0, 0, 0);
    assert_eq!(handler.active_player(b.id).unwrap(), pending);
    let (network, mut clients) = open_packet_clients(&handler, &[b.id, observer.id]);
    wish(a);
    // A's departure cannot dismiss B's wish. The observer should still see B.
    assert_no_message(&mut clients[0]);
    let (stream, cipher) = &mut clients[1];
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_call_dragon_appear(&pending, 0)
    );
    let rewarded = handler.active_player(a.id).unwrap();
    assert_eq!(rewarded.gold, 2_000_000_000);
    assert!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .shenron
            .active
            .contains_key(&pending.id)
    );
    let denied = summon(a);
    assert!(denied[0].reader().read_utf().unwrap().contains("giây"));
    assert_eq!(handler.active_player(a.id).unwrap(), rewarded);
    wish(b);
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_call_dragon_depart()
    );
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    assert_eq!(handler.active_player(b.id).unwrap().gold, 2_000_000_000);
    assert_eq!(
        handler
            .scheduled
            .lock()
            .unwrap()
            .shenron
            .cooldown_until
            .len(),
        2
    );
    assert!(!appeared(&summon(b)));
}

#[test]
fn shenron_disconnect_and_concurrent_expiry_only_clear_their_owners() {
    use crate::runtime::{ActiveShenron, ScheduledRuntimeState};
    let mut scheduler = ScheduledRuntimeState::default();
    let start = unix_time_millis();
    for id in 1..=4 {
        let active = ActiveShenron {
            session_id: id,
            player_id: PlayerId(id as i64),
            star: 2,
            map_id: MapId(7),
            zone_id: ZoneId(1),
            expires_at_ms: start + if id == 4 { 300_000 } else { 30_000 },
        };
        scheduler.shenron.reserve(active, start).unwrap();
    }
    let first = scheduler.remove_session(1).unwrap();
    assert!(scheduler.remove_session(1).is_none());
    assert!(
        scheduler
            .shenron
            .reserve(
                ActiveShenron {
                    session_id: 11,
                    ..first
                },
                start + 5000
            )
            .is_err()
    );
    let expired = scheduler.shenron.expire(start + 30_000);
    assert_eq!(expired.len(), 2);
    assert!(scheduler.shenron.active.contains_key(&PlayerId(4)));
    assert_eq!(scheduler.shenron.cooldown_until.len(), 3);
}

#[test]
fn shenron_failed_bag_debit_spends_nothing_and_does_not_start_a_cooldown() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_093), "wish_c", |player| {
            player.map_id = MapId(0);
            player.zone_id = ZoneId(0);
            player.inventory_slot_created_at_ms.fill(0);
            player.inventory = (14..=20)
                .map(|id| ItemStack {
                    slot: (id - 14) as u16,
                    template_id: ItemTemplateId(id),
                    quantity: 1,
                    options: vec![],
                    created_at_ms: 0,
                })
                .collect();
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let original = handler.active_player(session.id).unwrap();
    handler.with_active_player_mut(session.id, |active| {
        active.inventory.pop();
    });
    let before = handler.active_player(session.id).unwrap();
    let attempt = || {
        handler.handle_shenron_summon_selection(
            session,
            &original,
            nro_services::BagItemSelection::Template(ItemTemplateId(14)),
            1,
            1,
        )
    };
    assert!(
        attempt()[0]
            .reader()
            .read_utf()
            .unwrap()
            .contains("Không thể dùng bộ Ngọc Rồng")
    );
    assert_eq!(handler.active_player(session.id).unwrap(), before);
    {
        let scheduled = handler.scheduled.lock().unwrap();
        assert!(scheduled.shenron.active.is_empty());
        assert!(scheduled.shenron.cooldown_until.is_empty());
    }
    handler.with_active_player_mut(session.id, |active| {
        active.inventory.clone_from(&original.inventory);
    });
    assert!(attempt().iter().any(|m| m.command == -83));
    assert!(
        handler
            .active_player(session.id)
            .unwrap()
            .inventory
            .is_empty()
    );
}
