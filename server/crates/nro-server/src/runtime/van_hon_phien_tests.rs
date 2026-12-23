#[test]
fn runtime_van_hon_phien_progress_counts_regular_kills_for_the_wearer() {
    use nro_domain::{ItemOption, van_hon_phien};

    let pair = || {
        vec![
            ItemStack {
                slot: 5,
                template_id: van_hon_phien::COSTUME_TEMPLATE_ID,
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            },
            ItemStack {
                slot: 8,
                template_id: van_hon_phien::BANNER_TEMPLATE_ID,
                quantity: 1,
                options: vec![ItemOption {
                    option_id: van_hon_phien::KILL_COUNT_OPTION_ID,
                    param: 999,
                }],
                created_at_ms: 0,
            },
        ]
    };
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(99_814), "vhsoulcount", |player| {
            player.map_id = MapId(1);
            player.base_damage = 100_000;
            player.base_mp = 10_000;
            player.mp = 10_000;
            player.equipment = pair();
            player.equipment_capacity = player.equipment_capacity.max(9);
            let mut pet = basic_pet_snapshot(PetStatus::Follow as i8);
            pet.equipment = pair();
            pet.equipment_capacity = pet.equipment_capacity.max(9);
            player.pet = Some(pet);
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let mut before = handler.active_player(session.id).unwrap();
    let mob_index = handler.catalog().maps[&MapId(1)]
        .mob_spawns
        .iter()
        .position(|spawn| nro_world::is_regular_mob_template(spawn.template_id))
        .unwrap();
    let mob_position = handler.catalog().maps[&MapId(1)].mob_spawns[mob_index].position;
    handler.handle_move(session, mob_position.x, Some(mob_position.y));
    before.refresh_derived_vitals();
    let read_counts = || {
        let current = handler.active_player(session.id).unwrap();
        let player_count = van_hon_phien::kill_count(&current.equipment[1]);
        let pet_count = van_hon_phien::kill_count(&current.pet.unwrap().equipment[1]);
        (player_count, pet_count)
    };

    let unsealed = clan_mob_xp_death(&before, false, true, true);
    assert!(handler.apply_van_hon_phien_progress(&unsealed).is_empty());
    assert_eq!(read_counts(), (999, 999));

    let attack = || {
        handler.world.execute(WorldCommand::AttackMob {
            player_id: before.id,
            mob_index: i16::try_from(mob_index).unwrap(),
        })
    };
    let first_hit = attack().unwrap();
    assert!(handler.apply_van_hon_phien_progress(&first_hit).is_empty());
    let deadline = Instant::now() + Duration::from_secs(3);
    let response = loop {
        if let Ok(response) = attack() {
            break response;
        }
        assert!(
            Instant::now() < deadline,
            "mob attack did not finish cooldown"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let milestone = handler.apply_van_hon_phien_progress(&response);
    assert_eq!(milestone.len(), 1, "{response:?}");
    assert_eq!(milestone[0].0, session.id);
    assert!(
        milestone[0].1.iter().any(|message| message.command == -37),
        "expected live equipment update packet (-37) for Vạn Hồn Phiên progress"
    );
    assert!(
        milestone[0].1.iter().any(|message| message.command == -90),
        "expected player appearance sync packet (-90) alongside -37"
    );
    assert!(milestone[0].1.iter().any(|message| {
        message.command == -25
            && message.reader().read_utf().unwrap() == "Vạn Hồn Phiên của bạn đã đạt bậc 1."
    }));
    let after = handler.active_player(session.id).unwrap();
    assert_eq!(
        after.derived_stats().critical,
        before.derived_stats().critical + 1
    );
    assert_eq!(read_counts(), (1_000, 999));

    assert!(handler.apply_van_hon_phien_progress(&response).is_empty());
    assert_eq!(read_counts(), (1_000, 999));
}
