struct PetProgressionRuntimeGuard {
    running: Arc<AtomicBool>,
    worker: Option<WorldWorker>,
}

impl Drop for PetProgressionRuntimeGuard {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn training_pet(power: i64, potential: i64) -> PetSnapshot {
    let mut pet = basic_pet_snapshot(i8::from(PetStatus::Protect));
    pet.power = power;
    pet.potential = potential;
    pet.skills = vec![LearnedSkill {
        template_id: SkillTemplateId(0),
        point: 1,
        last_used_at_ms: 0,
        current_level: 0,
    }];
    pet.skills.resize_with(4, || LearnedSkill {
        template_id: SkillTemplateId(-1),
        point: 0,
        last_used_at_ms: 0,
        current_level: 0,
    });
    pet
}

#[test]
fn pet_progression_runtime_only_admin_first_slot_waives_resource_costs() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = GameCatalog::from_nosql_dir(&root.join("data")).unwrap();
    let repository = MemoryPlayerRepository::new();
    let account_id = AccountId(26_499);
    repository
        .create(&NewPlayer {
            account_id,
            name: "adminfirstskill".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(account_id).unwrap().unwrap();
    for type_pet in [0, 1, 9, 11] {
        for template_id in [0, 2, 4, 9, 17] {
            let mut pet = training_pet(15_000_000, 0);
            pet.type_pet = type_pet;
            pet.hp = 1;
            pet.mp = 0;
            pet.skills = [template_id, 1, 9, 13]
                .into_iter()
                .map(|template_id| LearnedSkill {
                    template_id: SkillTemplateId(template_id),
                    point: 1,
                    last_used_at_ms: 1_000,
                    current_level: 0,
                })
                .collect();
            player.pet = Some(pet);
            let world_pet = RuntimeHandler::build_world_pet_with_catalog(
                &catalog,
                &player,
                PetStatus::Attack,
                false,
            )
            .unwrap();
            for (slot, skill) in world_pet.skills.iter().enumerate() {
                let skill = skill.as_ref().unwrap();
                let free = type_pet == 11 && slot == 0;
                assert_eq!(
                    skill.is_resource_cost_exempt(),
                    free,
                    "type={type_pet} slot={slot}"
                );
                assert!(matches!(
                    skill.ensure_ready(&world_pet.combat, 1_000),
                    Err(nro_domain::CombatError::Cooldown { .. })
                ));
                if free {
                    assert_eq!(skill.ensure_ready(&world_pet.combat, 60_000), Ok(0));
                } else {
                    let ordinary = RuntimeHandler::active_pet_skill_with_catalog(
                        &catalog,
                        &player.pet.as_ref().unwrap().skills[slot],
                        slot,
                    )
                    .unwrap();
                    assert_eq!(skill, &ordinary);
                    assert_eq!(
                        skill.ensure_ready(&world_pet.combat, u64::MAX),
                        ordinary.ensure_ready(&world_pet.combat, u64::MAX)
                    );
                }
            }
        }
    }
}

#[test]
fn pet_progression_runtime_updates_stats_and_missing_skills_on_the_client_without_reopening_ui() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_401), "pettrainwire", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(20_000_000_000, 1_000_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let (_network, mut clients) = open_packet_clients(&handler, &[session.id]);
    let before = handler.active_player(session.id).unwrap().pet.unwrap();
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    let player = handler.active_player(session.id).unwrap();
    let pet = player.pet.as_ref().unwrap();
    assert!(pet.potential < before.potential);
    assert!(pet.base_hp > before.base_hp);
    assert!(pet.base_mp > before.base_mp);
    assert!(pet.base_damage > before.base_damage);
    assert_eq!(pet.base_defense, before.base_defense);
    assert_eq!(pet.derived_stats().max_hp, pet.base_hp);
    assert_eq!(pet.derived_stats().attack, pet.base_damage);
    assert!(pet.skills.iter().take(4).all(|skill| skill.point > 0));
    assert_eq!(
        handler
            .active_pet_skill(&pet.skills[1], 1)
            .unwrap()
            .spec
            .cooldown_ms,
        1_000
    );
    let (stream, cipher) = &mut clients[0];
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_pet_base_stats(pet)
    );
    assert_eq!(
        read_message(stream, cipher),
        nro_services::encode_pet_detail(
            &handler.catalog(),
            pet,
            handler.client_version(session.id)
        )
        .unwrap()
    );
    assert_no_message(&mut clients[0]);
}

#[test]
fn pet_progression_runtime_catches_up_old_power_thresholds_once_even_without_potential() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_402), "petunlockwire", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(20_000_000_000, 0));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let (_network, mut clients) = open_packet_clients(&handler, &[session.id]);
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    let first = handler.active_player(session.id).unwrap();
    assert!(
        first
            .pet
            .as_ref()
            .unwrap()
            .skills
            .iter()
            .all(|skill| skill.point > 0)
    );
    let (stream, cipher) = &mut clients[0];
    assert_eq!(read_message(stream, cipher).command, -107);
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    assert_eq!(handler.active_player(session.id).unwrap().pet, first.pet);
    assert_no_message(&mut clients[0]);
}

#[test]
fn pet_progression_runtime_spends_potential_received_from_monsters() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_403), "petrewardtrain", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 0));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let response = WorldResponse {
        location: Some(zone),
        map_items: Vec::new(),
        updates: vec![WorldUpdate {
            recipients: vec![player.id],
            event: WorldEvent::PetMobDamaged {
                master_id: player.id,
                pet_id: PlayerId(player.id.0.saturating_neg()),
                skill_template_id: SkillTemplateId(0),
                skill_index: 0,
                skill_id: 4,
                used_at_ms: 1_000,
                zone,
                mob_index: 0,
                mob_template_id: nro_domain::MobTemplateId(0),
                mob_position: player.position,
                mob_level: 1,
                mob_max_hp: 1_000,
                mob_max_potential: 1_000_000,
                damage: 100,
                hp_remaining: 900,
                pet_mp: 100,
                critical: false,
                died: false,
                drops: Vec::new(),
            },
        }],
    };
    handler.apply_pet_mob_progression_gain(&response);
    let earned = handler.active_player(session.id).unwrap().pet.unwrap();
    assert!(earned.potential > 0);
    assert!(earned.power > 2_000);
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    let trained = handler.active_player(session.id).unwrap().pet.unwrap();
    assert!(trained.potential < earned.potential);
    assert!(
        trained.base_hp > earned.base_hp
            || trained.base_mp > earned.base_mp
            || trained.base_damage > earned.base_damage
    );
    assert_eq!(trained.base_defense, earned.base_defense);
    assert_eq!(trained.power, earned.power);
}

#[test]
fn pet_progression_runtime_sync_observes_live_death_instead_of_resurrecting_from_stale_hp() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_404), "pettrainhp", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 1_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    let death = handler
        .world
        .execute(WorldCommand::MobAttackPet {
            mob_index: 0,
            master_id: player.id,
            raw_damage: 10_000,
        })
        .unwrap();
    assert!(
        death
            .updates
            .iter()
            .any(|update| matches!(update.event, WorldEvent::PetDamaged { died: true, .. }))
    );
    assert_eq!(
        handler
            .active_player(session.id)
            .unwrap()
            .pet
            .as_ref()
            .unwrap()
            .hp,
        100
    );
    handler.update_owner_pet_progression(session.id, unix_time_millis());
    let pet = handler.active_player(session.id).unwrap().pet.unwrap();
    assert_eq!((pet.hp, pet.mp), (0, 0));
    assert!(pet.potential < 1_000_000);
    handler.dispatch_world_response(&death);
    let pet = handler.active_player(session.id).unwrap().pet.unwrap();
    assert_eq!((pet.hp, pet.mp), (0, 0));
}

#[test]
fn pet_progression_runtime_mob_damage_reaches_client_and_persisted_pet_hp() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_405), "petmobwire", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 0));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let (_network, mut clients) = open_packet_clients(&handler, &[session.id]);
    let master_id = handler.active_player(session.id).unwrap().id;
    for (raw_damage, expected_hp) in [(30, 70), (1_000, 0)] {
        let hit = handler
            .world
            .execute(WorldCommand::MobAttackPet {
                mob_index: 0,
                master_id,
                raw_damage,
            })
            .unwrap();
        handler.dispatch_world_response(&hit);
        let (stream, cipher) = &mut clients[0];
        let message = read_message(stream, cipher);
        assert_eq!(message.command, -10);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(
            i64::from(reader.read_i32().unwrap()),
            master_id.0.saturating_neg()
        );
        assert_eq!(reader.read_i32().unwrap(), expected_hp);
        let pet = handler.active_player(session.id).unwrap().pet.unwrap();
        assert_eq!(pet.hp, i64::from(expected_hp));
        if expected_hp == 0 {
            assert_eq!(pet.mp, 0);
        }
    }
}

#[test]
fn pet_progression_runtime_uses_existing_owner_cadence_instead_of_speeding_up_ai() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_406), "pettrainclock", |player| {
            player.map_id = MapId(0);
            player.position = Position { x: 30_000, y: 0 };
            player.pet = Some(training_pet(2_000, 1_000_000_000));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.start_owner_updates(session.id);
    let now_ms = unix_time_millis();
    {
        let mut sessions = handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
            panic!("missing owner");
        };
        active.owner_next_update_at_ms = now_ms;
    }
    handler.tick_owner_updates(now_ms);
    let first = handler.active_player(session.id).unwrap().pet.unwrap();
    assert!(first.potential < 1_000_000_000);
    handler.tick_owner_updates(now_ms + 999);
    assert_eq!(
        handler.active_player(session.id).unwrap().pet.unwrap(),
        first
    );
    handler.tick_owner_updates(now_ms + 1_000);
    let second = handler.active_player(session.id).unwrap().pet.unwrap();
    assert!(second.potential < first.potential);
    assert_eq!(second.base_defense, first.base_defense);
}

#[test]
fn pet_progression_runtime_catches_up_missing_skills_while_the_owner_is_at_home() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(26_407), "pettrainhome", |player| {
            player.map_id = MapId(21);
            player.pet = Some(training_pet(20_000_000_000, 0));
        });
    let _runtime = PetProgressionRuntimeGuard {
        running,
        worker: Some(worker),
    };
    handler.start_owner_updates(session.id);
    handler.tick_owner_updates(unix_time_millis() + 5_000);
    let pet = handler.active_player(session.id).unwrap().pet.unwrap();
    assert!(pet.skills.iter().take(4).all(|skill| skill.point > 0));
    assert_eq!(pet.potential, 0);
    assert_eq!(pet.base_defense, 0);
}
