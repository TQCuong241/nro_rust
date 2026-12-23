fn charging_runtime_player(scene: &str, vitals: &str, level: i32) -> nro_domain::PlayerSnapshot {
    use nro_domain::{
        AccountId, BlackBallRewardState, CharmState, EventPointState, FusionPointBonuses, Gender,
        IntrinsicState, ItemTimeState, LearnedSkill, MagicTreeState, MainTaskProgress, MapId,
        PetSnapshot, PlayerSnapshot, PointCalculationState, Position, SkillTemplateId, ZoneId,
    };

    let mut owner = PlayerSnapshot {
        id: PlayerId(101),
        account_id: AccountId(101),
        clan_id: None,
        name: "phase-owner".to_owned(),
        gender: Gender::Saiyan,
        head: 0,
        has_tennis_spaceship: false,
        account_protection_enabled: false,
        rebirth_count: 0,
        magic_tree: MagicTreeState::default(),
        charms: CharmState::default(),
        fusion_points: FusionPointBonuses {
            hp: 7,
            mp: 11,
            damage: 13,
        },
        intrinsic: IntrinsicState::default(),
        item_time: ItemTimeState::default(),
        map_id: MapId(0),
        zone_id: ZoneId(0),
        position: Position { x: 500, y: 300 },
        hp: 650,
        max_hp: 0,
        mp: 700,
        max_mp: 0,
        limit_power: 0,
        power: 2_000_000,
        potential: 0,
        stamina: 0,
        max_stamina: 0,
        base_hp: 1003,
        base_mp: 1207,
        base_damage: 79,
        base_defense: 7,
        base_critical: 3,
        point_state: PointCalculationState::default(),
        activity_points: 0,
        gold: 0,
        gems: 0,
        ruby: 0,
        coupon: 0,
        event_currency: 0,
        event_points: EventPointState::default(),
        black_ball_rewards: BlackBallRewardState::default(),
        used_gift_codes: Vec::new(),
        radar_cards: Vec::new(),
        friends: Vec::new(),
        enemies: Vec::new(),
        equipment: Vec::new(),
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        inventory: Vec::new(),
        inventory_capacity: 1,
        inventory_slot_created_at_ms: vec![0],
        box_items: Vec::new(),
        box_capacity: 0,
        box_slot_created_at_ms: Vec::new(),
        main_task: MainTaskProgress::default(),
        mabu_egg: None,
        pet: Some(PetSnapshot {
            type_pet: 0,
            gender: 2,
            name: "phase-disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 4,
            limit_power: 0,
            power: 2_000_000,
            potential: 0,
            stamina: 0,
            max_stamina: 0,
            base_hp: 337,
            base_mp: 779,
            base_damage: 43,
            base_defense: 3,
            base_critical: 2,
            point_state: PointCalculationState::default(),
            hp: 300,
            mp: 700,
            equipment: Vec::new(),
            equipment_capacity: 13,
            equipment_slot_created_at_ms: vec![0; 13],
            skills: Vec::new(),
        }),
        skills: vec![LearnedSkill {
            template_id: SkillTemplateId(8),
            point: u8::try_from(level).unwrap(),
            last_used_at_ms: 0,
            current_level: 0,
        }],
        skill_shortcuts: [-1; 10],
        selected_skill: Some(SkillTemplateId(8)),
        version: 0,
    };
    owner.setup_clothes();
    owner.pet.as_mut().unwrap().setup_clothes();
    owner.refresh_derived_vitals_at(0);
    owner.pet.as_mut().unwrap().refresh_derived_vitals();
    owner.pet.as_mut().unwrap().fusion_type = match scene {
        "visible" => 0,
        "hidden" => 2,
        _ => panic!("Unknown charging input scene"),
    };
    owner.refresh_derived_vitals_at(0);
    let stats = owner.derived_stats_at(0);
    (owner.hp, owner.mp) = match vitals {
        "low" => (1, 1),
        "middle" => (650, 700),
        "near-full" => (stats.max_hp - 1, stats.max_mp - 1),
        "full" => (stats.max_hp, stats.max_mp),
        _ => panic!("Unknown charging vital input"),
    };
    owner
}

struct ChargingWorldGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for ChargingWorldGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn charging_source_publication(packets: &str) -> String {
    packets
        .split(',')
        .filter(|packet| !packet.is_empty())
        .filter(|packet| {
            let (command, payload) = packet.split_once(':').unwrap();
            match command.parse::<i8>().unwrap() {
                -30 => {
                    assert!(
                        payload.starts_with("05")
                            || payload.starts_with("06")
                            || payload.starts_with("0e")
                    );
                    true
                }
                44 | -45 => true,
                43 => false,
                command => {
                    panic!("Unknown original updater packet in charge publication scope: {command}")
                }
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn charging_wire_packets(
    handler: &RuntimeHandler,
    session_id: u64,
    client: &mut (TcpStream, CipherState),
    case: i32,
) -> String {
    use std::fmt::Write as _;

    let marker = Message::new(0, case.to_be_bytes().to_vec());
    handler.outbound.read().unwrap()[&session_id]
        .send(marker.clone())
        .unwrap();
    let mut packets = Vec::new();
    loop {
        let message = read_message(&mut client.0, &mut client.1);
        if message == marker {
            break;
        }
        assert!(
            packets.len() < 32,
            "Charge publication did not reach its outbound barrier"
        );
        let mut packet = format!("{}:", message.command);
        for value in message.payload.iter() {
            write!(&mut packet, "{value:02x}").unwrap();
        }
        packets.push(packet);
    }
    packets.join(",")
}

#[test]
fn charging_runtime_encrypted_publication_matches_original_active_and_count_nine() {
    use std::fmt::Write as _;

    let fixture = include_str!("../../../nro-services/testdata/charging_sequence_java.tsv");
    let packets_fixture =
        include_str!("../../../nro-services/testdata/charging_sequence_packets_java.tsv");
    let (handler, owner_session, running, worker) =
        active_test_runtime(AccountId(101), "chargewire", |player| {
            *player = charging_runtime_player("visible", "low", 1);
        });
    let world_guard = ChargingWorldGuard {
        running,
        worker: Some(worker),
    };
    let peer_session = add_active_test_player(
        &handler,
        owner_session,
        AccountId(102),
        "phase-peer",
        |player| {
            player.id = PlayerId(102);
            player.pet = None;
        },
    );
    let outside_session = add_active_test_player(
        &handler,
        owner_session,
        AccountId(103),
        "phase-outside",
        |player| {
            player.id = PlayerId(103);
            player.zone_id = ZoneId(1);
            player.pet = None;
        },
    );
    let recipients = [owner_session.id, peer_session.id, outside_session.id];
    let (network, mut clients) = open_packet_clients(&handler, &recipients);
    let compared_names = [
        "max_hp",
        "max_mp",
        "hp",
        "mp",
        "charging",
        "owner_packets",
        "peer_packets",
        "outside_packets",
    ];
    let mut capture = format!("case\tscenario\tstep\t{}\n", compared_names.join("\t"));
    let mut mismatches = 0;
    let mut samples = Vec::new();
    let mut scenarios = 0;
    let mut rows = 0;
    let mut updates = 0;
    let mut runtime_steps = 0;
    let mut deliveries = 0;
    let mut excluded_original_updater_packets = 0;
    assert_eq!(fixture.lines().count(), 4033);
    assert_eq!(packets_fixture.lines().count(), 4033);
    for (state_line, packet_line) in fixture.lines().skip(1).zip(packets_fixture.lines().skip(1)) {
        let fields = state_line.split('\t').collect::<Vec<_>>();
        let source_packets = packet_line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 34);
        assert_eq!(source_packets.len(), 5);
        assert_eq!(fields[..3], source_packets[..3]);
        let mode = fields[8];
        if !matches!(mode, "active" | "count-nine") {
            continue;
        }
        let step = fields[2].parse::<u64>().unwrap();
        if step == 0 {
            let level = fields[3].parse::<i32>().unwrap();
            let owner = charging_runtime_player(fields[6], fields[7], level);
            let skill = handler
                .active_skill(&owner, nro_domain::SkillTemplateId(8))
                .unwrap();
            assert_eq!(i32::from(skill.spec.point), level);
            assert_eq!(skill.spec.skill_id, fields[4].parse::<i16>().unwrap());
            handler
                .world
                .execute(WorldCommand::LearnSkill {
                    player_id: owner.id,
                    skill,
                })
                .unwrap();
            handler
                .world
                .execute(WorldCommand::SelectSkill {
                    player_id: owner.id,
                    template_id: nro_domain::SkillTemplateId(8),
                })
                .unwrap();
            handler
                .world
                .execute(WorldCommand::UpdateCombat {
                    player_id: owner.id,
                    combat: RuntimeHandler::combat_stats(&owner),
                })
                .unwrap();
            let mut recharge = nro_services::EnergyRechargeSession::new(
                owner_session.id,
                owner.id,
                level,
                fields[4].parse().unwrap(),
                0,
            );
            if mode == "count-nine" {
                recharge.ticks_completed = 9;
            }
            {
                let mut sessions = handler.sessions.lock().unwrap();
                let Some(SessionState::Active(player)) = sessions.get_mut(&owner_session.id) else {
                    panic!("Charging owner session is no longer active");
                };
                **player = owner;
            }
            handler
                .scheduled
                .lock()
                .unwrap()
                .energy_recharges
                .insert(owner_session.id, recharge);
            scenarios += 1;
        } else {
            updates += 1;
            if handler
                .scheduled
                .lock()
                .unwrap()
                .energy_recharges
                .contains_key(&owner_session.id)
            {
                runtime_steps += 1;
            }
            handler.tick_energy_recharges(step * 1000);
        }
        let owner = handler.active_player(owner_session.id).unwrap();
        let stats = owner.derived_stats();
        let active = handler
            .scheduled
            .lock()
            .unwrap()
            .energy_recharges
            .contains_key(&owner_session.id);
        let mut delivered = Vec::new();
        for (session_id, client) in recipients.iter().zip(clients.iter_mut()) {
            let packets =
                charging_wire_packets(&handler, *session_id, client, fields[0].parse().unwrap());
            deliveries += packets
                .split(',')
                .filter(|packet| !packet.is_empty())
                .count();
            delivered.push(packets);
        }
        let expected_owner = charging_source_publication(source_packets[3]);
        let expected_peer = charging_source_publication(source_packets[4]);
        excluded_original_updater_packets += source_packets[3..]
            .iter()
            .flat_map(|packets| packets.split(','))
            .filter(|packet| packet.starts_with("43:"))
            .count();
        let actual = [
            stats.max_hp.to_string(),
            stats.max_mp.to_string(),
            owner.hp.to_string(),
            owner.mp.to_string(),
            active.to_string(),
            delivered[0].clone(),
            delivered[1].clone(),
            delivered[2].clone(),
        ];
        let expected = [
            fields[13],
            fields[14],
            fields[15],
            fields[16],
            fields[18],
            &expected_owner,
            &expected_peer,
            "",
        ];
        for (index, original) in expected.iter().enumerate() {
            if actual[index] != *original {
                mismatches += 1;
                if samples.len() < 24 {
                    samples.push(format!(
                        "case={} scene={} vitals={} mode={} step={} field={} native={} original={}",
                        fields[0],
                        fields[6],
                        fields[7],
                        mode,
                        step,
                        compared_names[index],
                        actual[index],
                        original,
                    ));
                }
            }
        }
        writeln!(
            &mut capture,
            "{}\t{}\t{}\t{}",
            fields[0],
            fields[1],
            step,
            actual.join("\t")
        )
        .unwrap();
        rows += 1;
    }
    if let Ok(path) = std::env::var("NRO_CHARGING_RUNTIME_CAPTURE") {
        std::fs::write(path, &capture).unwrap();
    }
    drop(network);
    drop(world_guard);
    assert_eq!(scenarios, 112);
    assert_eq!(rows, 1344);
    assert_eq!(updates, 1232);
    eprintln!(
        "CHARGING_RUNTIME_NATIVE scenarios={scenarios} rows={rows} updates={updates} runtime_steps={runtime_steps} recipients=3 compared_fields=8 deliveries={deliveries} excluded_original_updater_packets={excluded_original_updater_packets} mismatches={mismatches}"
    );
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
