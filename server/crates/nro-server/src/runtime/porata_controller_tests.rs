fn porata_controller_seed(player: &mut PlayerSnapshot) {
    player.id = PlayerId(101);
    player.name = "poratamaster".to_owned();
    player.gender = Gender::Earth;
    player.head = 0;
    player.map_id = MapId(0);
    player.zone_id = ZoneId(0);
    player.position = Position { x: 500, y: 300 };
    player.base_hp = 1_003;
    player.base_mp = 1_207;
    player.base_damage = 79;
    player.base_defense = 7;
    player.base_critical = 3;
    player.hp = 650;
    player.mp = 700;
    player.power = 2_000_000;
    player.potential = 0;
    player.gold = 0;
    player.gems = 0;
    player.ruby = 0;
    player.fusion_points = nro_domain::FusionPointBonuses {
        hp: 7,
        mp: 11,
        damage: 13,
    };
    player.equipment.clear();
    player.equipment_capacity = 13;
    player.equipment_slot_created_at_ms = vec![0; 13];
    player.inventory.clear();
    player.inventory_capacity = 8;
    player.inventory_slot_created_at_ms = vec![0; 8];
    player.pet = None;
    player.main_task = nro_domain::MainTaskProgress::default();
    player.reset_point_calculation_state();
}

#[test]
fn porata_bag_order_matches_executed_original_java_hole_filling() {
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1_783),
            name: "bagporata".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let seed = repository
        .load_by_account(AccountId(1_783))
        .unwrap()
        .unwrap();
    let mut checked = 0;
    let mut mismatches = 0;
    for row in include_str!("../../testdata/porata_bag_order_java.tsv")
        .lines()
        .skip(1)
    {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        let mut player = seed.clone();
        player.inventory_capacity = fields[1].parse().unwrap();
        player.inventory_slot_created_at_ms = (0..player.inventory_capacity)
            .map(|slot| 100 + u64::try_from(slot).unwrap())
            .collect();
        player.inventory = if fields[2].is_empty() {
            Vec::new()
        } else {
            fields[2]
                .split(';')
                .map(|entry| {
                    let parts = entry.split(':').collect::<Vec<_>>();
                    let slot = parts[0].parse().unwrap();
                    ItemStack {
                        slot,
                        template_id: ItemTemplateId(parts[1].parse().unwrap()),
                        quantity: 1,
                        created_at_ms: 100 + u64::from(slot),
                        options: parts[2]
                            .split(',')
                            .map(|option| {
                                let (option_id, param) = option.split_once('=').unwrap();
                                ItemOption {
                                    option_id: option_id.parse().unwrap(),
                                    param: param.parse().unwrap(),
                                }
                            })
                            .collect(),
                    }
                })
                .collect()
        };
        if checked % 2 == 1 {
            player.inventory.reverse();
        }
        crate::runtime::inventory::compact_porata_bag(&mut player).unwrap();
        let actual = player
            .inventory
            .iter()
            .map(|item| {
                assert_eq!(
                    player.inventory_slot_created_at_ms[usize::from(item.slot)],
                    item.created_at_ms
                );
                let options = item
                    .options
                    .iter()
                    .map(|option| format!("{}={}", option.option_id, option.param))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{}:{}:{options}", item.slot, item.template_id.0)
            })
            .collect::<Vec<_>>()
            .join(";");
        if actual != fields[3] {
            mismatches += 1;
            println!("bag_case={checked} expected={} actual={actual}", fields[3]);
        }
        checked += 1;
    }
    println!(
        "PORATA_BAG_ORDER_JAVA cases={checked} packets=0 stochastic_x_fields=0 mismatches={mismatches}"
    );
    assert_eq!(checked, 16);
    assert_eq!(mismatches, 0);
}

fn porata_controller_stats(player: &PlayerSnapshot) -> String {
    let stats = player.derived_stats();
    [
        stats.max_hp,
        stats.max_mp,
        stats.attack,
        stats.defense,
        stats.critical,
        i64::from(player.movement_speed()),
        player.hp,
        player.mp,
    ]
    .map(|value| value.to_string())
    .join(",")
}

fn porata_controller_inventory(value: &str) -> Vec<ItemStack> {
    value
        .split(';')
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let parts = entry.split(':').collect::<Vec<_>>();
            assert_eq!(parts.len(), 3);
            ItemStack {
                slot: parts[0].parse().unwrap(),
                template_id: ItemTemplateId(parts[1].parse().unwrap()),
                quantity: 1,
                created_at_ms: 0,
                options: parts[2]
                    .split(',')
                    .filter(|option| !option.is_empty())
                    .map(|option| {
                        let (identity, parameter) = option.split_once('=').unwrap();
                        ItemOption {
                            option_id: identity.parse().unwrap(),
                            param: parameter.parse().unwrap(),
                        }
                    })
                    .collect(),
            }
        })
        .collect()
}

fn porata_controller_items(player: &PlayerSnapshot) -> String {
    let mut items = player.inventory.iter().collect::<Vec<_>>();
    items.sort_by_key(|item| item.slot);
    items
        .into_iter()
        .map(|item| {
            let options = item
                .options
                .iter()
                .map(|option| format!("{}={}", option.option_id, option.param))
                .collect::<Vec<_>>()
                .join(",");
            format!("{}:{}:{options}", item.slot, item.template_id.0)
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn porata_controller_pet_stats(player: &PlayerSnapshot, pet: &PetSnapshot) -> String {
    let stats = pet.derived_stats();
    let mut movement = player.clone();
    movement.pet = None;
    movement.equipment = pet.equipment.clone();
    movement.reset_point_calculation_state();
    [
        stats.max_hp,
        stats.max_mp,
        stats.attack,
        stats.defense,
        stats.critical,
        i64::from(movement.movement_speed()),
        pet.hp,
        pet.mp,
    ]
    .map(|value| value.to_string())
    .join(",")
}

fn porata_controller_packets(
    messages: &[Message],
    mask_spawn_position: bool,
) -> (String, usize, bool) {
    let mut stochastic_positions = 0;
    let mut positions_in_range = true;
    let packets = messages
        .iter()
        .map(|message| {
            let mut payload = message.payload.to_vec();
            if mask_spawn_position && message.command == -5 {
                let name_length =
                    usize::from(u16::from_be_bytes(payload[15..17].try_into().unwrap()));
                let position_offset = name_length + 31;
                let position = i16::from_be_bytes(
                    payload[position_offset..position_offset + 2]
                        .try_into()
                        .unwrap(),
                );
                positions_in_range &= (490..=510).contains(&position);
                payload[position_offset..position_offset + 2].fill(0);
                stochastic_positions += 1;
            }
            format!(
                "{}:{}",
                message.command,
                payload.iter().fold(
                    String::with_capacity(payload.len() * 2),
                    |mut output, value| {
                        std::fmt::Write::write_fmt(&mut output, format_args!("{value:02x}"))
                            .unwrap();
                        output
                    }
                )
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    (packets, stochastic_positions, positions_in_range)
}

fn porata_controller_decode(encoded: &str) -> Vec<Message> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded
        .split(',')
        .map(|packet| {
            let (command, payload) = packet.split_once(':').unwrap();
            let bytes = payload
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();
            Message::new(command.parse().unwrap(), bytes)
        })
        .collect()
}

fn porata_controller_drain(
    client: &mut (TcpStream, CipherState),
    sender: &SessionSender,
    marker: &Message,
) -> Vec<Message> {
    sender.send(marker.clone()).unwrap();
    let mut messages = Vec::new();
    loop {
        let message = read_message(&mut client.0, &mut client.1);
        if message == *marker {
            return messages;
        }
        messages.push(message);
        assert!(messages.len() < 64, "unbounded controller packet sequence");
    }
}

#[test]
fn porata_controller_matches_executed_original_java_state_and_wire_sequences() {
    check_porata_controller_reference(
        include_str!("../../testdata/porata_controller_java.tsv"),
        576,
        288,
        "NRO_PORATA_CONTROLLER_CAPTURE",
    );
}

#[test]
fn porata_guards_match_executed_original_java_state_and_wire_sequences() {
    check_porata_controller_reference(
        include_str!("../../testdata/porata_guards_java.tsv"),
        144,
        48,
        "NRO_PORATA_GUARDS_CAPTURE",
    );
}

#[test]
fn porata_sparse_bags_match_executed_original_java_state_and_wire_sequences() {
    check_porata_controller_reference(
        include_str!("../../testdata/porata_sparse_java.tsv"),
        384,
        384,
        "NRO_PORATA_SPARSE_CAPTURE",
    );
}

fn check_porata_controller_reference(
    reference: &str,
    expected_cases: usize,
    expected_positions: usize,
    capture_variable: &str,
) {
    check_pet_controller_reference(
        reference,
        expected_cases,
        expected_positions,
        capture_variable,
        PetControllerOperation::Earrings,
    );
}

#[test]
fn ordinary_fusion_matches_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/ordinary_fusion_java.tsv"),
        288,
        0,
        "NRO_ORDINARY_FUSION_CAPTURE",
        PetControllerOperation::OrdinaryFusion,
    );
}

#[test]
fn ordinary_fusion_guards_match_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/ordinary_fusion_guards_java.tsv"),
        324,
        0,
        "NRO_ORDINARY_FUSION_GUARDS_CAPTURE",
        PetControllerOperation::OrdinaryFusion,
    );
}

#[test]
fn ordinary_fusion_cooldown_repeat_matches_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/ordinary_fusion_cooldown_sequence_java.tsv"),
        36,
        0,
        "NRO_ORDINARY_FUSION_SEQUENCE_CAPTURE",
        PetControllerOperation::OrdinaryFusion,
    );
}

#[test]
fn fusion_timer_matches_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/fusion_timer_java.tsv"),
        576,
        72,
        "NRO_FUSION_TIMER_CAPTURE",
        PetControllerOperation::FusionTimer,
    );
}

#[test]
fn fusion_timer_boundary_matches_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/fusion_timer_boundary_java.tsv"),
        144,
        72,
        "NRO_FUSION_TIMER_BOUNDARY_CAPTURE",
        PetControllerOperation::FusionTimer,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PetControllerOperation {
    Earrings,
    OrdinaryFusion,
    FusionTimer,
    WaitingThenEarrings,
}

#[test]
fn porata_waiting_sequence_matches_executed_original_java_state_and_wire_sequences() {
    check_pet_controller_reference(
        include_str!("../../testdata/porata_waiting_sequence_java.tsv"),
        288,
        0,
        "NRO_PORATA_WAITING_SEQUENCE_CAPTURE",
        PetControllerOperation::WaitingThenEarrings,
    );
}

#[test]
fn porata_waiting_retry_rejects_hidden_child_without_mutating_snapshot_or_timer() {
    for selected_template in [454, 921] {
        let (handler, session, running, worker) = active_test_runtime(
            AccountId(1_790 + i64::from(selected_template)),
            "poratasafe",
            |player| {
                player.map_id = MapId(21);
                player.power = 2_000_000;
                player.pet = Some(basic_pet_snapshot(i8::from(PetStatus::Follow)));
                player.inventory.push(ItemStack {
                    slot: 0,
                    template_id: ItemTemplateId(selected_template),
                    quantity: 1,
                    created_at_ms: 0,
                    options: Vec::new(),
                });
            },
        );
        handler.scheduled.lock().unwrap().last_pet_unfusions.insert(
            session.id,
            Instant::now()
                .checked_sub(Duration::from_millis(4_500))
                .unwrap(),
        );
        let rejected = handler.handle(session, Message::new(-108, vec![4]));
        assert!(!rejected.iter().any(|message| message.command == 125));
        let waiting = handler.active_player(session.id).unwrap();
        assert_eq!(
            (
                waiting.pet.as_ref().unwrap().fusion_type,
                waiting.pet.as_ref().unwrap().status
            ),
            (0, 4)
        );
        let world_pet = handler
            .world_pet_for_restore(&waiting, PetStatus::Follow)
            .unwrap();
        let world_pet = {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                unreachable!()
            };
            assert!(active.pet_actor.as_ref().unwrap().zone.is_some());
            active.preserve_pet_actor(world_pet)
        };
        let detached = handler
            .world
            .execute(WorldCommand::FusePetAndUpdateCombat {
                pet: world_pet,
                combat: RuntimeHandler::combat_stats(&waiting),
            })
            .unwrap();
        handler.apply_world_response(&detached);
        let before = handler.active_player(session.id).unwrap();
        let (identity, generation) = {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                unreachable!()
            };
            assert!(active.pet_actor.as_ref().unwrap().zone.is_none());
            (
                active.pet_actor.as_ref().unwrap().identity.clone(),
                active.pet_fusion_generation,
            )
        };
        handler
            .scheduled
            .lock()
            .unwrap()
            .last_pet_unfusions
            .remove(&session.id);
        let messages = handler.handle(session, Message::new(-43, vec![0, 1, 0]));
        assert_eq!(
            messages
                .iter()
                .map(|message| message.command)
                .collect::<Vec<_>>(),
            vec![-25]
        );
        assert_eq!(handler.active_player(session.id).unwrap(), before);
        assert!(
            !handler
                .scheduled
                .lock()
                .unwrap()
                .pet_fusions
                .contains_key(&session.id)
        );
        {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                unreachable!()
            };
            assert_eq!(active.pet_actor.as_ref().unwrap().identity, identity);
            assert!(active.pet_actor.as_ref().unwrap().zone.is_none());
            assert_eq!(active.pet_fusion_generation, generation);
        }
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
}

fn check_pet_controller_reference(
    reference: &str,
    expected_cases: usize,
    expected_positions: usize,
    capture_variable: &str,
    operation: PetControllerOperation,
) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(1_781), "porata781", porata_controller_seed);
    let observer = add_active_test_player(
        &handler,
        session,
        AccountId(1_782),
        "poratapeer",
        |player| {
            player.id = PlayerId(102);
            player.pet = None;
        },
    );
    let (network, mut clients) = open_packet_clients(&handler, &[session.id, observer.id]);
    let (owner_sender, peer_sender) = {
        let outbound = handler.outbound.read().unwrap();
        (
            outbound[&session.id].clone(),
            outbound[&observer.id].clone(),
        )
    };
    let seed = handler.active_player(session.id).unwrap();
    let mut capture = reference.lines().next().unwrap().to_owned() + "\n";
    let mut checked = 0;
    let mut mismatches = std::collections::BTreeMap::<&str, usize>::new();
    let mut samples = Vec::new();
    let mut stochastic_positions = 0;
    let mut packet_count = 0;
    let rows = reference.lines().skip(1).collect::<Vec<_>>();
    let mut rejected_clock_windows = 0;
    let mut case_clock_retries = 0;
    let mut equality_clock_windows = 0;
    let mut first_equality_clock_windows = 0;
    let mut after_boundary_clock_windows = 0;
    let mut missing_pet_cases = 0;
    while checked < rows.len() {
        let row = rows[checked];
        let fields = row.split('\t').collect::<Vec<_>>();
        assert!(matches!(fields.len(), 15 | 19 | 20 | 21 | 22 | 24));
        assert_eq!(
            matches!(fields.len(), 20 | 24),
            matches!(
                operation,
                PetControllerOperation::OrdinaryFusion
                    | PetControllerOperation::WaitingThenEarrings
            )
        );
        assert_eq!(
            operation == PetControllerOperation::WaitingThenEarrings,
            fields.len() == 24 && fields[15] == "ordinary-wait-porata-repeat"
        );
        assert_eq!(
            fields.len() == 21,
            operation == PetControllerOperation::FusionTimer
        );
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        handler.outbound.write().unwrap().clear();
        handler.disconnected(session);
        let mut candidate = seed.as_ref().clone();
        porata_controller_seed(&mut candidate);
        candidate.gender = match fields[1] {
            "0" => Gender::Earth,
            "1" => Gender::Namek,
            "2" => Gender::Saiyan,
            _ => unreachable!(),
        };
        candidate.inventory.push(ItemStack {
            slot: 0,
            template_id: ItemTemplateId(fields[3].parse().unwrap()),
            quantity: 1,
            created_at_ms: 0,
            options: vec![
                ItemOption {
                    option_id: 77,
                    param: 13,
                },
                ItemOption {
                    option_id: 103,
                    param: 17,
                },
                ItemOption {
                    option_id: 50,
                    param: 23,
                },
                ItemOption {
                    option_id: 72,
                    param: 4,
                },
            ],
        });
        let mut pet = basic_pet_snapshot(if fields[4] == "0" { 0 } else { 4 });
        pet.type_pet = fields[2].parse().unwrap();
        pet.gender = fields[1].parse().unwrap();
        pet.name = "poratadisciple".to_owned();
        pet.power = 2_000_000;
        pet.base_hp = 337;
        pet.base_mp = 779;
        pet.base_damage = 43;
        pet.base_defense = 3;
        pet.base_critical = 2;
        pet.hp = if fields[5] == "true" { 0 } else { 300 };
        pet.mp = 700;
        pet.equipment_capacity = 13;
        pet.equipment_slot_created_at_ms = vec![0; 13];
        pet.fusion_type = fields[4].parse().unwrap();
        pet.fusion_remaining_ms = if pet.fusion_type == 4 { 600_000 } else { 0 };
        pet.setup_clothes();
        candidate.pet = Some(pet);
        if fields.len() >= 19 {
            candidate.power = fields[17].parse().unwrap();
            if fields[15] == "missing" {
                candidate.pet = None;
            }
            if fields[15] == "empty-bag" {
                candidate.inventory.clear();
            }
        }
        if fields.len() == 22 {
            candidate.inventory = porata_controller_inventory(fields[20]);
            if checked % 2 == 1 {
                candidate.inventory.reverse();
            }
        }
        if !matches!(
            operation,
            PetControllerOperation::Earrings | PetControllerOperation::WaitingThenEarrings
        ) {
            candidate.inventory.clear();
        }
        candidate.setup_clothes();
        candidate.refresh_derived_vitals_at(0);
        assert!(handler.activate_player(session, Box::new(candidate.clone())));
        {
            let mut sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                unreachable!()
            };
            **active = candidate.clone();
        }
        if let Some(mut world_pet) = handler.world_pet_for_restore(&candidate, PetStatus::Follow) {
            world_pet.position = Position { x: 540, y: 300 };
            {
                let sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                    unreachable!()
                };
                world_pet = active.preserve_pet_actor(world_pet);
            }
            let initial_identity = world_pet.actor_identity();
            let initial_response = match handler.world.execute(WorldCommand::SyncPet {
                master_id: candidate.id,
                sync: world_pet.sync_state(),
            }) {
                Ok(response) => response,
                Err(WorldError::PetNotFound(_)) if fields[4] == "0" => handler
                    .world
                    .execute(WorldCommand::RegisterPet { pet: world_pet })
                    .unwrap(),
                Err(WorldError::PetNotFound(_)) if fields[5] == "false" => handler
                    .world
                    .execute(WorldCommand::FusePetAndUpdateCombat {
                        pet: world_pet,
                        combat: RuntimeHandler::combat_stats(&candidate),
                    })
                    .unwrap(),
                Err(WorldError::PetNotFound(_)) => {
                    world_pet.status = PetStatus::Fusion;
                    handler
                        .world
                        .execute(WorldCommand::AttachPetAndUpdateCombat {
                            pet: world_pet,
                            combat: RuntimeHandler::combat_stats(&candidate),
                        })
                        .unwrap()
                }
                Err(error) => panic!("source initial actor setup failed: {error}"),
            };
            {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    unreachable!()
                };
                active.bind_pet_actor(initial_identity, &initial_response);
            }
            handler.apply_world_response(&initial_response);
            {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    unreachable!()
                };
                active.capture_pet_world_response(&initial_response, &mut candidate);
                **active = candidate.clone();
            }
        }
        let mut previous_unfusion;
        {
            let mut scheduled = handler.scheduled.lock().unwrap();
            scheduled.pet_fusions.remove(&session.id);
            scheduled.last_pet_unfusions.remove(&session.id);
            if fields.len() >= 19 && fields[18] != "0" {
                let elapsed_ms = if fields.len() == 24 {
                    4_500
                } else {
                    fields[18].parse().unwrap()
                };
                scheduled.last_pet_unfusions.insert(
                    session.id,
                    Instant::now()
                        .checked_sub(Duration::from_millis(elapsed_ms))
                        .unwrap(),
                );
            }
            previous_unfusion = scheduled.last_pet_unfusions.get(&session.id).copied();
        }
        {
            let mut outbound = handler.outbound.write().unwrap();
            outbound.insert(session.id, owner_sender.clone());
            outbound.insert(observer.id, peer_sender.clone());
        }
        let request = if fields.len() >= 19 && fields[15] == "negative-slot" {
            vec![0, 1, 254]
        } else if fields.len() >= 19 && fields[16] == "1" {
            let selected: i16 = fields[3].parse().unwrap();
            let [higher, lower] = selected.to_be_bytes();
            vec![0, 1, 255, higher, lower]
        } else if fields.len() == 22 {
            vec![0, 1, fields[19].parse().unwrap()]
        } else {
            vec![0, 1, 0]
        };
        let mut first_trace = None;
        let mut first_packet_count = 0;
        if fields.len() == 24 {
            let first_last_unfusion = previous_unfusion.unwrap();
            let before = Instant::now();
            let returned = handler.handle(session, Message::new(-108, vec![4]));
            let after = Instant::now();
            owner_sender.send_all(returned).unwrap();
            let mut payload = checked.to_be_bytes().to_vec();
            payload.push(1);
            let marker = Message::new(99, payload);
            let first_owner = porata_controller_drain(&mut clients[0], &owner_sender, &marker);
            let first_peer = porata_controller_drain(&mut clients[1], &peer_sender, &marker);
            if before
                .saturating_duration_since(first_last_unfusion)
                .as_millis()
                != 4_500
                || after
                    .saturating_duration_since(first_last_unfusion)
                    .as_millis()
                    != 4_500
            {
                rejected_clock_windows += 1;
                case_clock_retries += 1;
                assert!(
                    case_clock_retries < 128,
                    "unable to witness real native first rejection clock window for case {checked}"
                );
                continue;
            }
            let first_player = handler.active_player(session.id).unwrap();
            let first_zone = {
                let sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                    unreachable!()
                };
                active.pet_actor.as_ref().is_some_and(|actor| {
                    actor.zone
                        == Some(ZoneKey {
                            map_id: MapId(0),
                            zone_id: ZoneId(0),
                        })
                })
            };
            first_trace = Some([
                porata_controller_packets(&first_owner, false).0,
                porata_controller_packets(&first_peer, false).0,
                first_player.pet.as_ref().unwrap().status.to_string(),
                first_zone.to_string(),
            ]);
            first_packet_count = first_owner.len() + first_peer.len();
            let last_unfusion = Instant::now()
                .checked_sub(Duration::from_millis(fields[18].parse().unwrap()))
                .unwrap();
            handler
                .scheduled
                .lock()
                .unwrap()
                .last_pet_unfusions
                .insert(session.id, last_unfusion);
            previous_unfusion = Some(last_unfusion);
        }
        let mut cooldown_clock_valid = true;
        let scheduled_expirations = match operation {
            PetControllerOperation::OrdinaryFusion => {
                let before = Instant::now();
                let returned = handler.handle(session, Message::new(-108, vec![4]));
                let after = Instant::now();
                if matches!(fields[15], "ordinary-cooldown" | "ordinary-cooldown-repeat") {
                    let last_unfusion = previous_unfusion.unwrap();
                    let elapsed_ms: u128 = fields[18].parse().unwrap();
                    let before_elapsed =
                        before.saturating_duration_since(last_unfusion).as_millis();
                    let after_elapsed = after.saturating_duration_since(last_unfusion).as_millis();
                    cooldown_clock_valid = if elapsed_ms <= 5_000 {
                        before_elapsed == elapsed_ms && after_elapsed == elapsed_ms
                    } else {
                        before_elapsed >= elapsed_ms && after_elapsed >= before_elapsed
                    };
                }
                owner_sender.send_all(returned).unwrap();
                0
            }
            PetControllerOperation::Earrings | PetControllerOperation::WaitingThenEarrings => {
                let before = Instant::now();
                let returned = handler.handle(session, Message::new(-43, request));
                let after = Instant::now();
                if operation == PetControllerOperation::WaitingThenEarrings {
                    let last_unfusion = previous_unfusion.unwrap();
                    let elapsed_ms: u128 = fields[18].parse().unwrap();
                    let before_elapsed =
                        before.saturating_duration_since(last_unfusion).as_millis();
                    let after_elapsed = after.saturating_duration_since(last_unfusion).as_millis();
                    cooldown_clock_valid = if elapsed_ms <= 5_000 {
                        before_elapsed == elapsed_ms && after_elapsed == elapsed_ms
                    } else {
                        before_elapsed >= elapsed_ms && after_elapsed >= before_elapsed
                    };
                }
                owner_sender.send_all(returned).unwrap();
                0
            }
            PetControllerOperation::FusionTimer => {
                let now = Instant::now();
                if fields[4] == "4" {
                    let elapsed_ms: u64 = fields[19].parse().unwrap();
                    let completes_at = if elapsed_ms <= 600_000 {
                        now + Duration::from_millis(600_000 - elapsed_ms)
                    } else {
                        now.checked_sub(Duration::from_millis(elapsed_ms - 600_000))
                            .unwrap()
                    };
                    let generation = {
                        let sessions = handler.sessions.lock().unwrap();
                        let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                            unreachable!()
                        };
                        active.pet_fusion_generation
                    };
                    handler.scheduled.lock().unwrap().pet_fusions.insert(
                        session.id,
                        PendingPetFusion {
                            session,
                            completes_at,
                            generation,
                        },
                    );
                }
                handler.dispatch_scheduled_batches(handler.complete_due_owner_fusion_actions(session.id, now)).pet_fusions
            }
        };
        let marker = Message::new(99, checked.to_be_bytes().to_vec());
        let owner_packets = porata_controller_drain(&mut clients[0], &owner_sender, &marker);
        let peer_packets = porata_controller_drain(&mut clients[1], &peer_sender, &marker);
        if !cooldown_clock_valid {
            rejected_clock_windows += 1;
            case_clock_retries += 1;
            assert!(
                case_clock_retries < 128,
                "unable to witness real native cooldown clock window for case {checked}"
            );
            continue;
        }
        if operation == PetControllerOperation::WaitingThenEarrings {
            first_equality_clock_windows += 1;
            if fields[18].parse::<u64>().unwrap() <= 5_000 {
                equality_clock_windows += 1;
            } else {
                after_boundary_clock_windows += 1;
            }
        } else if fields.len() == 20 && expected_cases == 324 {
            if fields[15] == "missing" {
                missing_pet_cases += 1;
            } else if fields[18].parse::<u64>().unwrap() <= 5_000 {
                equality_clock_windows += 1;
            } else {
                after_boundary_clock_windows += 1;
            }
        } else if fields.len() == 24 {
            equality_clock_windows += 1;
            after_boundary_clock_windows += 1;
        }
        packet_count += first_packet_count + owner_packets.len() + peer_packets.len();
        let observed = handler.active_player(session.id).unwrap();
        let observed_pet = observed.pet.as_ref();
        let pet_zone = {
            let sessions = handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                unreachable!()
            };
            active.pet_actor.as_ref().is_some_and(|actor| {
                actor.zone
                    == Some(ZoneKey {
                        map_id: MapId(0),
                        zone_id: ZoneId(0),
                    })
            })
        };
        let changed = handler
            .scheduled
            .lock()
            .unwrap()
            .last_pet_unfusions
            .get(&session.id)
            .copied()
            != previous_unfusion;
        let actual = [
            observed_pet.map_or(0, |pet| pet.fusion_type).to_string(),
            observed_pet.map_or(-1, |pet| pet.status).to_string(),
            porata_controller_stats(&observed),
            observed_pet.map_or_else(
                || "-".to_owned(),
                |pet| porata_controller_pet_stats(&observed, pet),
            ),
            pet_zone.to_string(),
            porata_controller_packets(&owner_packets, false).0,
            porata_controller_packets(&peer_packets, false).0,
            observed
                .inventory
                .first()
                .map_or(-1, |item| item.template_id.0)
                .to_string(),
            changed.to_string(),
        ];
        capture.push_str(&(fields[..6].join("\t") + "\t" + &actual.join("\t")));
        if matches!(
            operation,
            PetControllerOperation::OrdinaryFusion | PetControllerOperation::WaitingThenEarrings
        ) {
            let timer_started = handler
                .scheduled
                .lock()
                .unwrap()
                .pet_fusions
                .contains_key(&session.id)
                .to_string();
            capture
                .push_str(&("\t".to_owned() + &fields[15..19].join("\t") + "\t" + &timer_started));
            if timer_started != fields[19] {
                *mismatches.entry("fusion_timer_started").or_default() += 1;
                if samples.len() < 20 {
                    samples.push(format!(
                        "case={} field=fusion_timer_started expected={} actual={timer_started}",
                        fields[0], fields[19]
                    ));
                }
            }
            if let Some(first_trace) = first_trace {
                capture.push_str(&("\t".to_owned() + &first_trace.join("\t")));
                for (index, name) in [
                    "first_owner_packets",
                    "first_peer_packets",
                    "first_status",
                    "first_zone",
                ]
                .into_iter()
                .enumerate()
                {
                    if first_trace[index] != fields[index + 20] {
                        *mismatches.entry(name).or_default() += 1;
                        if samples.len() < 20 {
                            samples.push(format!(
                                "case={} field={name} expected={} actual={}",
                                fields[0],
                                fields[index + 20],
                                first_trace[index]
                            ));
                        }
                    }
                }
            }
        } else if operation == PetControllerOperation::FusionTimer {
            let timer_active = handler
                .scheduled
                .lock()
                .unwrap()
                .pet_fusions
                .contains_key(&session.id)
                .to_string();
            capture
                .push_str(&("\t".to_owned() + &fields[15..20].join("\t") + "\t" + &timer_active));
            for (name, expected, measured) in [
                ("timed_fusion_active", fields[20].to_owned(), timer_active),
                (
                    "scheduled_expirations",
                    usize::from(fields[4] == "4" && fields[20] == "false").to_string(),
                    scheduled_expirations.to_string(),
                ),
            ] {
                if expected != measured {
                    *mismatches.entry(name).or_default() += 1;
                    if samples.len() < 20 {
                        samples.push(format!(
                            "case={} field={name} expected={expected} actual={measured}",
                            fields[0]
                        ));
                    }
                }
            }
        } else if fields.len() == 22 {
            let final_bag = porata_controller_items(&observed);
            capture.push_str(&("\t".to_owned() + &fields[15..21].join("\t") + "\t" + &final_bag));
            if final_bag != fields[21] {
                *mismatches.entry("final_bag").or_default() += 1;
                if samples.len() < 20 {
                    samples.push(format!(
                        "case={} field=final_bag expected={} actual={final_bag}",
                        fields[0], fields[21]
                    ));
                }
            }
        } else if fields.len() == 19 {
            capture.push_str(&("\t".to_owned() + &fields[15..].join("\t")));
        }
        capture.push('\n');
        for (index, name) in [
            "fusion",
            "status",
            "owner_stats",
            "pet_stats",
            "pet_zone",
            "owner_packets",
            "peer_packets",
            "bag",
            "unfusion_timestamp",
        ]
        .into_iter()
        .enumerate()
        {
            let (matches, position_count) = if matches!(index, 5 | 6) {
                let source =
                    porata_controller_packets(&porata_controller_decode(fields[index + 6]), true);
                let measured = porata_controller_packets(
                    if index == 5 {
                        &owner_packets
                    } else {
                        &peer_packets
                    },
                    true,
                );
                (
                    measured.0 == source.0 && measured.2 && source.2 && measured.1 == source.1,
                    source.1,
                )
            } else {
                (actual[index] == fields[index + 6], 0)
            };
            stochastic_positions += position_count;
            if !matches {
                *mismatches.entry(name).or_default() += 1;
                if samples.len() < 20 {
                    samples.push(format!(
                        "case={} field={name} expected={} actual={}",
                        fields[0],
                        fields[index + 6],
                        actual[index]
                    ));
                }
            }
        }
        checked += 1;
        case_clock_retries = 0;
    }
    handler.outbound.write().unwrap().clear();
    drop(clients);
    drop(network);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    if let Ok(path) = std::env::var(capture_variable) {
        std::fs::write(path, capture).unwrap();
    }
    let mismatch_count = mismatches.values().sum::<usize>();
    let label = match (operation, expected_cases) {
        (PetControllerOperation::Earrings, 576) => "PORATA_CONTROLLER_JAVA",
        (PetControllerOperation::Earrings, 144) => "PORATA_GUARDS_JAVA",
        (PetControllerOperation::Earrings, 384) => "PORATA_SPARSE_JAVA",
        (PetControllerOperation::OrdinaryFusion, 288) => "ORDINARY_FUSION_JAVA",
        (PetControllerOperation::OrdinaryFusion, 324) => "ORDINARY_FUSION_GUARDS_JAVA",
        (PetControllerOperation::OrdinaryFusion, 36) => "ORDINARY_FUSION_SEQUENCE_JAVA",
        (PetControllerOperation::FusionTimer, 576) => "FUSION_TIMER_JAVA",
        (PetControllerOperation::FusionTimer, 144) => "FUSION_TIMER_BOUNDARY_JAVA",
        (PetControllerOperation::WaitingThenEarrings, 288) => "PORATA_WAITING_SEQUENCE_JAVA",
        _ => unreachable!(),
    };
    println!(
        "{label} cases={checked} packets={packet_count} stochastic_x_fields={stochastic_positions} mismatches={mismatch_count} fields={mismatches:?}"
    );
    for sample in samples {
        println!("{sample}");
    }
    if operation == PetControllerOperation::WaitingThenEarrings {
        println!(
            "PORATA_WAITING_SEQUENCE_CLOCK first_equality_windows={first_equality_clock_windows} second_equality_windows={equality_clock_windows} after_boundary_windows={after_boundary_clock_windows} rejected_clock_windows={rejected_clock_windows}"
        );
        assert_eq!(first_equality_clock_windows, 288);
        assert_eq!(equality_clock_windows, 216);
        assert_eq!(after_boundary_clock_windows, 72);
        assert_eq!(missing_pet_cases, 0);
    } else if expected_cases == 324 {
        println!(
            "ORDINARY_FUSION_GUARDS_CLOCK equality_windows={equality_clock_windows} after_boundary_windows={after_boundary_clock_windows} missing_pet_cases={missing_pet_cases} rejected_clock_windows={rejected_clock_windows}"
        );
        assert_eq!(equality_clock_windows, 216);
        assert_eq!(after_boundary_clock_windows, 72);
        assert_eq!(missing_pet_cases, 36);
    } else if expected_cases == 36 {
        println!(
            "ORDINARY_FUSION_SEQUENCE_CLOCK equality_windows={equality_clock_windows} after_boundary_windows={after_boundary_clock_windows} missing_pet_cases={missing_pet_cases} rejected_clock_windows={rejected_clock_windows}"
        );
        assert_eq!(equality_clock_windows, 36);
        assert_eq!(after_boundary_clock_windows, 36);
        assert_eq!(missing_pet_cases, 0);
    }
    assert_eq!(checked, expected_cases);
    assert_eq!(stochastic_positions, expected_positions);
    assert_eq!(mismatch_count, 0);
}
