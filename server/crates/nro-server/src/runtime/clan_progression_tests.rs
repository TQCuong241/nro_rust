fn read_clan_panel_progress(message: &Message) -> (i32, u8) {
    assert_eq!(message.command, -53);
    let mut reader = message.reader();
    reader.read_i32().unwrap();
    reader.read_utf().unwrap();
    reader.read_utf().unwrap();
    reader.read_u8().unwrap();
    reader.read_utf().unwrap();
    reader.read_utf().unwrap();
    reader.read_u8().unwrap();
    reader.read_u8().unwrap();
    reader.read_u8().unwrap();
    (reader.read_i32().unwrap(), reader.read_u8().unwrap())
}

fn read_clan_panel_target(message: &Message) -> i32 {
    let start = message.payload.len() - 4;
    i32::from_be_bytes(message.payload[start..].try_into().unwrap())
}

fn clan_hunt_manifest(
    handler: &RuntimeHandler,
    boss_id: i32,
) -> &'static nro_content::LegacyBossManifest {
    nro_content::LegacyBossCatalog::from_catalog(&handler.catalog())
        .manifests()
        .iter()
        .copied()
        .find(|manifest| manifest.legacy_id == boss_id)
        .unwrap()
}

fn clan_mob_xp_death(
    player: &PlayerSnapshot,
    pet: bool,
    died: bool,
    prefilled: bool,
) -> WorldResponse {
    let zone = ZoneKey {
        map_id: player.map_id,
        zone_id: player.zone_id,
    };
    let drops = if prefilled {
        vec![nro_world::MapItem {
            id: 1,
            template_id: ItemTemplateId(18),
            template_name: "test gold".to_owned(),
            item_type: 9,
            quantity: 1,
            position: player.position,
            owner: Some(player.id),
            clan_id: player.clan_id,
            options: Vec::new(),
            created_at_ms: 0,
        }]
    } else {
        Vec::new()
    };
    let event = if pet {
        WorldEvent::PetMobDamaged {
            master_id: player.id,
            pet_id: PlayerId(-player.id.0),
            skill_template_id: SkillTemplateId(0),
            skill_index: 0,
            skill_id: 0,
            used_at_ms: 1_000,
            zone,
            mob_index: 0,
            mob_template_id: nro_domain::MobTemplateId(1),
            mob_position: player.position,
            mob_level: 1,
            mob_max_hp: 100,
            mob_max_potential: 100,
            damage: 100,
            hp_remaining: i64::from(!died),
            pet_mp: 100,
            critical: false,
            died,
            drops,
        }
    } else {
        WorldEvent::MobDamaged {
            player_id: player.id,
            skill_id: 0,
            zone,
            mob_index: 0,
            mob_template_id: nro_domain::MobTemplateId(1),
            mob_position: player.position,
            mob_level: 1,
            mob_max_hp: 100,
            mob_max_potential: 100,
            damage: 100,
            hp_remaining: i64::from(!died),
            attacker_mp: player.mp,
            critical: false,
            satellite_intelligent: false,
            died,
            drops,
        }
    };
    WorldResponse {
        updates: vec![WorldUpdate {
            recipients: vec![player.id],
            event,
        }],
        ..WorldResponse::default()
    }
}

#[test]
fn runtime_clan_mob_xp_members_have_independent_counters_and_refresh_the_clan_level() {
    let clan_id = ClanId(91_001);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(91_001), "mobxpowner", |player| {
            player.clan_id = Some(clan_id)
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let member_session =
        add_active_test_player(&handler, session, AccountId(91_002), "mobxpmember", |_| {});
    let owner = handler.active_player(session.id).unwrap();
    let member = handler.active_player(member_session.id).unwrap();
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        clan.clan_point = 9;
        let mut record = clan.members[0].clone();
        record.id = member.id;
        record.name = member.name.clone();
        record.role = 2;
        clan.members.push(record);
        handler.clan_config.update_clan(clan);
    }
    handler.with_active_player_mut(member_session.id, |player| player.clan_id = Some(clan_id));
    for _ in 0..900 {
        handler.record_clan_mob_kill(owner.id);
    }
    for _ in 0..200 {
        handler.record_clan_mob_kill(member.id);
    }
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].clan_point, 9);
    for _ in 0..100 {
        handler.record_clan_mob_kill(owner.id);
    }
    let clan = handler.clans.lock().unwrap()[&clan_id].clone();
    assert_eq!((clan.clan_point, clan.level, clan.max_member), (10, 1, 11));
    assert_eq!(clan.members[0].clan_point, 1);
    assert_eq!(clan.members[1].clan_point, 0);
    assert_eq!(
        handler
            .live_ops
            .read()
            .clan_progression
            .mob_kill_remainder(&clan, owner.id.0),
        0
    );
    assert_eq!(
        handler
            .live_ops
            .read()
            .clan_progression
            .mob_kill_remainder(&clan, member.id.0),
        200
    );
    let panel = handler.handle_my_clan(session);
    assert_eq!(read_clan_panel_progress(&panel[1]), (10, 1));
    assert_eq!(read_clan_panel_target(&panel[1]), 20);
    for session_id in [session.id, member_session.id] {
        assert_eq!(
            handler
                .active_player(session_id)
                .unwrap()
                .clan_bonuses()
                .attack_percent,
            5
        );
    }
    for _ in 0..800 {
        handler.record_clan_mob_kill(member.id);
    }
    let clan = handler.clans.lock().unwrap()[&clan_id].clone();
    assert_eq!(clan.clan_point, 11);
    assert_eq!(clan.members[1].clan_point, 1);
    assert!(handler.live_ops.read().clan_progression.weeks.is_empty());
}

#[test]
fn runtime_clan_mob_xp_counts_owner_and_pet_deaths_even_with_prefilled_drops() {
    let clan_id = ClanId(91_003);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(91_003), "mobxpevents", |player| {
            player.clan_id = Some(clan_id)
        });
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    for _ in 0..998 {
        handler.record_clan_mob_kill(player.id);
    }
    for pet in [false, true] {
        handler.attach_mob_drops(&mut clan_mob_xp_death(&player, pet, false, true));
    }
    let clan = handler.clans.lock().unwrap()[&clan_id].clone();
    assert_eq!(
        handler
            .live_ops
            .read()
            .clan_progression
            .mob_kill_remainder(&clan, player.id.0),
        998
    );
    handler.attach_mob_drops(&mut clan_mob_xp_death(&player, false, true, true));
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].clan_point, 0);
    handler.attach_mob_drops(&mut clan_mob_xp_death(&player, true, true, true));
    let clan = handler.clans.lock().unwrap()[&clan_id].clone();
    assert_eq!(clan.clan_point, 1);
    assert_eq!(clan.members[0].clan_point, 1);
    assert_eq!(
        handler
            .live_ops
            .read()
            .clan_progression
            .mob_kill_remainder(&clan, player.id.0),
        0
    );
    assert!(handler.live_ops.read().clan_progression.weeks.is_empty());
}

#[test]
fn runtime_clan_mob_xp_ignores_nonmembers_and_disabled_clans() {
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(91_004), "mobxpoutside", |_| {});
    let _guard = QuestFarmRuntimeGuard {
        running,
        worker: Some(worker),
    };
    let player = handler.active_player(session.id).unwrap();
    for _ in 0..1_000 {
        handler.record_clan_mob_kill(player.id);
    }
    assert!(handler.live_ops.read().clan_progression.lifetime.is_empty());
    let clan_id = ClanId(91_004);
    let mut clan = nro_persistence::ClanRecord {
        id: clan_id,
        name: "disabled".to_owned(),
        name2: String::new(),
        slogan: String::new(),
        img_id: 0,
        power_point: 0,
        max_member: 10,
        clan_point: 0,
        level: 0,
        create_time: 0,
        members: Vec::new(),
    };
    handler.clans.lock().unwrap().insert(clan_id, clan.clone());
    handler.record_clan_mob_kill(player.id);
    assert!(handler.live_ops.read().clan_progression.lifetime.is_empty());
    clan.members.push(ClanMemberRecord {
        id: player.id,
        name: player.name,
        head: 0,
        body: 0,
        leg: 0,
        role: 0,
        power: 0,
        donate: 0,
        receive_donate: 0,
        clan_point: 0,
        member_point: 0,
        join_time: 0,
        ask_pea_time: 0,
    });
    handler.clans.lock().unwrap().insert(clan_id, clan);
    handler.clan_config.enabled = false;
    for _ in 0..1_000 {
        handler.record_clan_mob_kill(player.id);
    }
    assert!(handler.live_ops.read().clan_progression.lifetime.is_empty());
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].clan_point, 0);
}

#[test]
fn runtime_clan_mob_xp_partial_progress_survives_autosave_and_graceful_shutdown() {
    for (offset, shutdown) in [(0, false), (1, true)] {
        let account_id = 91_005 + offset;
        let clan_id = ClanId(account_id);
        let (mut handler, session, running, worker) = active_test_runtime(
            AccountId(account_id),
            &format!("mobxpsave{offset}"),
            |player| player.clan_id = Some(clan_id),
        );
        let _guard = QuestFarmRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let base = std::env::temp_dir().join(format!(
            "nro-clan-mob-xp-runtime-{account_id}-{}-{}",
            std::process::id(),
            unix_time_millis()
        ));
        let runtime = base.join("runtime");
        handler.live_ops = LiveOpsStore::load(&runtime, 1).unwrap();
        let player_id = handler.active_player(session.id).unwrap().id;
        for _ in 0..999 {
            handler.record_clan_mob_kill(player_id);
        }
        let batch = if shutdown {
            handler.shutdown_save_players()
        } else {
            handler.autosave_active_players()
        };
        assert_eq!(batch.failed, 0);
        let clan = handler.clans.lock().unwrap()[&clan_id].clone();
        let config = handler.clan_config.clone();
        drop(handler);
        let restarted = LiveOpsStore::load(&runtime, 1).unwrap();
        assert_eq!(
            restarted
                .read()
                .clan_progression
                .mob_kill_remainder(&clan, player_id.0),
            999
        );
        let updated = restarted
            .record_clan_mob_kill(&config, &clan, player_id.0)
            .unwrap()
            .unwrap();
        assert_eq!(updated.clan_point, 1);
        assert_eq!(
            restarted
                .read()
                .clan_progression
                .mob_kill_remainder(&updated, player_id.0),
            0
        );
        drop(restarted);
        fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn runtime_clan_progress_display_reports_saved_level_and_total_experience() {
    let clan_id = ClanId(90_014);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_014), "clanprogress", |player| {
            player.clan_id = Some(clan_id);
        });
    for (points, level, target, experience) in [
        (0, 0, 10, "Kinh nghiệm: 0/10 EXP | Còn 10 EXP để lên cấp 1"),
        (5, 0, 10, "Kinh nghiệm: 5/10 EXP | Còn 5 EXP để lên cấp 1"),
        (9, 0, 10, "Kinh nghiệm: 9/10 EXP | Còn 1 EXP để lên cấp 1"),
        (
            10,
            1,
            20,
            "Kinh nghiệm: 10/20 EXP | Còn 10 EXP để lên cấp 2",
        ),
        (15, 1, 20, "Kinh nghiệm: 15/20 EXP | Còn 5 EXP để lên cấp 2"),
        (
            20,
            2,
            40,
            "Kinh nghiệm: 20/40 EXP | Còn 20 EXP để lên cấp 3",
        ),
        (
            1_280,
            8,
            2_560,
            "Kinh nghiệm: 1280/2560 EXP | Còn 1280 EXP để lên cấp 9",
        ),
        (2_560, 9, 0, "Kinh nghiệm: 2560 EXP | Đã đạt cấp tối đa"),
        (3_000, 9, 0, "Kinh nghiệm: 3000 EXP | Đã đạt cấp tối đa"),
    ] {
        let before = {
            let mut clans = handler.clans.lock().unwrap();
            let clan = clans.get_mut(&clan_id).unwrap();
            clan.clan_point = points;
            clan.slogan = "Khẩu hiệu gốc".to_owned();
            handler.clan_config.update_clan(clan);
            clan.clone()
        };
        let player_before = handler.active_player(session.id).unwrap();
        let messages = handler.handle_my_clan(session);
        assert_eq!(
            messages
                .iter()
                .map(|message| message.command)
                .collect::<Vec<_>>(),
            [-61, -53, -25]
        );
        assert_eq!(
            messages[1],
            nro_services::encode_my_clan_with_progress(
                Some(&before),
                player_before.id,
                &[],
                handler
                    .clan_config
                    .point_thresholds
                    .get(usize::from(level))
                    .copied(),
            )
        );
        assert_eq!(read_clan_panel_progress(&messages[1]), (points, level));
        assert_eq!(read_clan_panel_target(&messages[1]), target);
        assert_eq!(
            messages[2].reader().read_utf().unwrap(),
            format!("Bang {} | Cấp {level}/9 | {experience}", before.name)
        );
        assert_eq!(handler.clans.lock().unwrap()[&clan_id], before);
        assert_eq!(handler.active_player(session.id).unwrap(), player_before);
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_progress_display_uses_configured_experience_thresholds() {
    let clan_id = ClanId(90_015);
    let (mut handler, session, running, worker) =
        active_test_runtime(AccountId(90_015), "clanthreshold", |player| {
            player.clan_id = Some(clan_id);
        });
    handler.clan_config.point_thresholds =
        [100, 200, 400, 800, 1_600, 3_200, 6_400, 12_800, 25_600];
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        clan.clan_point = 150;
        handler.clan_config.update_clan(clan);
    }
    let messages = handler.handle_my_clan(session);
    assert_eq!(read_clan_panel_progress(&messages[1]), (150, 1));
    assert_eq!(read_clan_panel_target(&messages[1]), 200);
    assert!(
        messages[2]
            .reader()
            .read_utf()
            .unwrap()
            .contains("Cấp 1/9 | Kinh nghiệm: 150/200 EXP | Còn 50 EXP để lên cấp 2")
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_level_command_shows_the_same_experience_as_the_clan_panel() {
    let clan_id = ClanId(90_016);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_016), "claninfocmd", |player| {
            player.clan_id = Some(clan_id);
        });
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        clan.clan_point = 15;
        handler.clan_config.update_clan(clan);
    }
    let panel_messages = handler.handle_my_clan(session);
    let summary = panel_messages[2].reader().read_utf().unwrap();
    for command in ["/banghoi", "banghoi"] {
        let messages = handler.handle_zone_chat(session, command);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].command, -25);
        let details = messages[0].reader().read_utf().unwrap();
        assert_eq!(details.lines().next(), Some(summary.as_str()));
        assert!(details.contains("Thành viên: 1/11"));
        assert!(details.contains("SĐ +5%, HP +0%, KI +0%"));
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_progress_display_does_not_invent_a_clan_for_non_members() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_017), "noclaninfo", |player| {
            player.clan_id = None;
        });
    let messages = handler.handle_my_clan(session);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].command, -61);
    assert_eq!(messages[1].command, -53);
    assert_eq!(messages[1].reader().read_i32().unwrap(), -1);
    let details = handler.handle_zone_chat(session, "/banghoi");
    assert_eq!(
        details[0].reader().read_utf().unwrap(),
        "Bạn chưa có bang hội"
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_progress_display_refreshes_after_an_eligible_boss_kill() {
    let clan_id = ClanId(90_018);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_018), "clanexpkill", |player| {
            player.clan_id = Some(clan_id);
        });
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        clan.clan_point = 9;
        handler.clan_config.update_clan(clan);
    }
    let before = handler.handle_my_clan(session);
    assert_eq!(read_clan_panel_progress(&before[1]), (9, 0));
    assert_eq!(read_clan_panel_target(&before[1]), 10);
    assert!(
        before[2]
            .reader()
            .read_utf()
            .unwrap()
            .contains("Cấp 0/9 | Kinh nghiệm: 9/10 EXP")
    );
    let player_id = handler.active_player(session.id).unwrap().id;
    let manifest = clan_hunt_manifest(&handler, -100);
    handler.record_clan_boss_kill(
        player_id,
        manifest,
        manifest.phases.len() - 1,
        unix_time_millis(),
    );
    let after = handler.handle_my_clan(session);
    assert_eq!(read_clan_panel_progress(&after[1]), (10, 1));
    assert_eq!(read_clan_panel_target(&after[1]), 20);
    assert!(
        after[2]
            .reader()
            .read_utf()
            .unwrap()
            .contains("Cấp 1/9 | Kinh nghiệm: 10/20 EXP")
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_boss_points_level_up_and_apply_whole_clan_buffs() {
    let clan_id = ClanId(90_001);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_001), "clanhunt", |player| {
            player.clan_id = Some(clan_id);
            player.base_damage = 1_000;
        });
    let member_session =
        add_active_test_player(&handler, session, AccountId(90_002), "huntmember", |_| {});
    let member = handler.active_player(member_session.id).unwrap();
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        let mut record = clan.members[0].clone();
        record.id = member.id;
        record.name = member.name;
        record.role = 2;
        clan.members.push(record);
    }
    handler.with_active_player_mut(member_session.id, |player| player.clan_id = Some(clan_id));
    let player_id = handler.active_player(session.id).unwrap().id;
    let manifest = clan_hunt_manifest(&handler, -100);
    let now_ms = unix_time_millis();
    for _ in 0..10 {
        handler.record_clan_boss_kill(player_id, manifest, manifest.phases.len() - 1, now_ms);
    }
    let clan = handler.clans.lock().unwrap()[&clan_id].clone();
    assert_eq!(clan.clan_point, 10);
    assert_eq!(clan.level, 1);
    assert_eq!(clan.max_member, 11);
    for session_id in [session.id, member_session.id] {
        let player = handler.active_player(session_id).unwrap();
        assert_eq!(player.clan_bonuses().attack_percent, 5);
        assert_eq!(player.clan_bonuses().hp_percent, 0);
        let mut unbuffed = player.clone();
        unbuffed.clan_id = None;
        assert_eq!(
            player.derived_stats().attack,
            unbuffed.derived_stats().attack * 105 / 100
        );
    }
    let state = handler.live_ops.read();
    assert_eq!(
        state
            .clan_progression
            .ranking(crate::clan_progression::week_id(now_ms), &[clan])[0]
            .kills,
        10
    );
    drop(state);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_points_exclude_weak_bosses_and_intermediate_forms() {
    let clan_id = ClanId(90_003);
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_003), "clanfilter", |player| {
            player.clan_id = Some(clan_id)
        });
    let player_id = handler.active_player(session.id).unwrap().id;
    let weak = clan_hunt_manifest(&handler, -28);
    handler.record_clan_boss_kill(player_id, weak, weak.phases.len() - 1, unix_time_millis());
    let cell = clan_hunt_manifest(&handler, -100);
    assert!(cell.phases.len() > 1);
    handler.record_clan_boss_kill(player_id, cell, 0, unix_time_millis());
    handler.record_clan_boss_kill(
        PlayerId(-999),
        cell,
        cell.phases.len() - 1,
        unix_time_millis(),
    );
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].clan_point, 0);
    assert!(handler.live_ops.read().clan_progression.weeks.is_empty());
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_gold_multiplies_existing_bonus_and_buff_survives_point_reset() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_004), "clanbuff", |player| {
            player.clan_id = Some(ClanId(90_004))
        });
    let mut player = handler.active_player(session.id).unwrap();
    player.inventory.clear();
    player.equipment.clear();
    player.intrinsic = IntrinsicState::default();
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(457),
        quantity: 900,
        options: Vec::new(),
        created_at_ms: 0,
    });
    player.set_clan_bonuses(handler.clan_config.bonuses(7));
    assert_eq!(
        nro_services::mob_farm::boosted_mob_gold_quantity(&player, 1_000, 0),
        20_000
    );
    player.set_clan_bonuses(handler.clan_config.bonuses(9));
    player.reset_point_calculation_state();
    assert_eq!(player.clan_bonuses().attack_percent, 35);
    assert_eq!(
        nro_services::mob_farm::boosted_mob_gold_quantity(&player, 1_000, 0),
        30_000
    );
    assert_eq!(
        player
            .combat_technique_bonuses_at(0)
            .critical_damage_percent,
        350
    );
    assert_eq!(player.combat_technique_bonuses_at(0).hp_leech_percent, 50);
    player.clan_id = None;
    assert_eq!(player.clan_bonuses(), nro_domain::ClanBonuses::default());
    assert_eq!(
        nro_services::mob_farm::boosted_mob_gold_quantity(&player, 1_000, 0),
        10_000
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_invitation_must_exist_and_acceptance_applies_buff() {
    let clan_id = ClanId(90_005);
    let (handler, leader_session, running, worker) =
        active_test_runtime(AccountId(90_005), "clanleader", |player| {
            player.clan_id = Some(clan_id)
        });
    let applicant_session = add_active_test_player(
        &handler,
        leader_session,
        AccountId(90_006),
        "clanapp",
        |_| {},
    );
    let applicant_id = handler.active_player(applicant_session.id).unwrap().id;
    handler.handle_clan_accept_invite(applicant_session, clan_id.0 as i32);
    assert!(
        handler
            .active_player(applicant_session.id)
            .unwrap()
            .clan_id
            .is_none()
    );
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        clan.clan_point = 2_560;
        handler.clan_config.update_clan(clan);
    }
    handler.handle_clan_invite_player(leader_session, applicant_id.0 as i32);
    let response = handler.handle_clan_accept_invite(applicant_session, clan_id.0 as i32);
    assert!(response.iter().any(|message| message.command == -53));
    let applicant = handler.active_player(applicant_session.id).unwrap();
    assert_eq!(applicant.clan_id, Some(clan_id));
    assert_eq!(applicant.clan_bonuses().attack_percent, 35);
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].members.len(), 2);
    handler.handle_leave_clan(applicant_session);
    let applicant = handler.active_player(applicant_session.id).unwrap();
    assert_eq!(applicant.clan_id, None);
    assert_eq!(applicant.clan_bonuses(), nro_domain::ClanBonuses::default());
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_join_approval_adds_member_and_rejects_duplicate() {
    let clan_id = ClanId(90_007);
    let (handler, leader_session, running, worker) =
        active_test_runtime(AccountId(90_007), "approvelead", |player| {
            player.clan_id = Some(clan_id)
        });
    let applicant_session = add_active_test_player(
        &handler,
        leader_session,
        AccountId(90_008),
        "approveapp",
        |_| {},
    );
    handler.handle_clan_ask_for_join(applicant_session, clan_id.0 as i32);
    let message_id = handler
        .interactions
        .lock()
        .unwrap()
        .clan_messages
        .messages_for(clan_id)[0]
        .id;
    handler.handle_clan_join_decision(leader_session, message_id, 0);
    assert_eq!(
        handler.active_player(applicant_session.id).unwrap().clan_id,
        Some(clan_id)
    );
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].members.len(), 2);
    handler.handle_clan_join_decision(leader_session, message_id, 0);
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].members.len(), 2);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_weekly_ruby_reward_is_currency_and_delivered_once() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(90_009), "rubyreward", |_| {});
    let mut player = handler.active_player(session.id).unwrap();
    let initial_ruby = player.ruby;
    let initial_items = player.inventory.clone();
    let reward = StoredAdminReward {
        id: "clan-week-test-ruby".to_owned(),
        template_id: ItemTemplateId(861),
        quantity: 500,
        options: Vec::new(),
        message: "weekly".to_owned(),
    };
    let marker = admin_reward_delivery_marker(&reward.id);
    let changes = apply_pending_admin_reward(&mut player, &reward, marker, false).unwrap();
    assert!(changes.currency);
    assert!(!changes.bag);
    apply_pending_admin_reward(&mut player, &reward, marker, false).unwrap();
    assert_eq!(player.ruby, initial_ruby + 500);
    assert_eq!(player.inventory, initial_items);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

fn clan_test_sync_repository_version(handler: &RuntimeHandler, session_id: u64) {
    let player = handler.active_player(session_id).unwrap();
    let saved = handler
        .repository
        .as_ref()
        .unwrap()
        .load_by_account(player.account_id)
        .unwrap()
        .unwrap();
    handler.with_active_player_mut(session_id, |player| player.version = saved.version);
}

#[test]
fn runtime_clan_bean_transfer_is_atomic_on_conflict_and_can_deliver_offline() {
    let repository = Arc::new(nro_persistence::MemoryGameRepository::new());
    let game_repository = Arc::new(GameRepository::Memory(Arc::clone(&repository)));
    let clan_id = ClanId(90_010);
    let (handler, receiver_session, running, worker) = active_test_runtime_with_repo(
        AccountId(90_010),
        "beanreceiver",
        Some(Arc::clone(&game_repository)),
        |player| player.clan_id = Some(clan_id),
    );
    let giver_session = add_active_test_player(
        &handler,
        receiver_session,
        AccountId(90_011),
        "beangiver",
        |player| {
            player.box_items = vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(64),
                quantity: 2,
                options: Vec::new(),
                created_at_ms: 42,
            }];
            player.box_slot_created_at_ms[0] = 42;
        },
    );
    let giver_id = handler.active_player(giver_session.id).unwrap().id;
    {
        let mut clans = handler.clans.lock().unwrap();
        let clan = clans.get_mut(&clan_id).unwrap();
        let mut member = clan.members[0].clone();
        member.id = giver_id;
        member.name = "beangiver".to_owned();
        member.role = 2;
        clan.members.push(member);
    }
    handler.with_active_player_mut(giver_session.id, |player| player.clan_id = Some(clan_id));
    clan_test_sync_repository_version(&handler, giver_session.id);
    clan_test_sync_repository_version(&handler, receiver_session.id);
    let receiver = handler.active_player(receiver_session.id).unwrap();
    handler.handle_clan_ask_for_pea(receiver_session);
    let request_id = handler
        .interactions
        .lock()
        .unwrap()
        .clan_messages
        .messages_for(clan_id)[0]
        .id;
    let saved = repository
        .players
        .load_by_account(receiver.account_id)
        .unwrap()
        .unwrap();
    repository.players.save(&saved, saved.version).unwrap();
    handler.handle_clan_donate(giver_session, request_id);
    assert_eq!(
        handler.active_player(giver_session.id).unwrap().box_items[0].quantity,
        2
    );
    assert_eq!(
        repository
            .players
            .load_by_id(giver_id)
            .unwrap()
            .unwrap()
            .box_items[0]
            .quantity,
        2
    );
    assert_eq!(
        handler
            .interactions
            .lock()
            .unwrap()
            .clan_messages
            .messages_for(clan_id)[0]
            .receive_donate,
        0
    );
    clan_test_sync_repository_version(&handler, receiver_session.id);
    handler.handle_clan_donate(giver_session, request_id);
    assert_eq!(
        repository
            .players
            .load_by_id(receiver.id)
            .unwrap()
            .unwrap()
            .inventory[0]
            .quantity,
        1
    );
    assert_eq!(
        repository
            .players
            .load_by_id(giver_id)
            .unwrap()
            .unwrap()
            .box_items[0]
            .quantity,
        1
    );
    handler.sessions.lock().unwrap().remove(receiver_session.id);
    handler.handle_clan_donate(giver_session, request_id);
    assert_eq!(
        repository
            .players
            .load_by_id(receiver.id)
            .unwrap()
            .unwrap()
            .inventory[0]
            .quantity,
        2
    );
    assert!(
        repository
            .players
            .load_by_id(giver_id)
            .unwrap()
            .unwrap()
            .box_items
            .is_empty()
    );
    assert_eq!(
        handler
            .interactions
            .lock()
            .unwrap()
            .clan_messages
            .messages_for(clan_id)[0]
            .receive_donate,
        2
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn runtime_clan_join_save_conflict_retains_request_and_roster() {
    let repository = Arc::new(nro_persistence::MemoryGameRepository::new());
    let game_repository = Arc::new(GameRepository::Memory(Arc::clone(&repository)));
    let clan_id = ClanId(90_012);
    let (handler, leader_session, running, worker) = active_test_runtime_with_repo(
        AccountId(90_012),
        "saveleader",
        Some(game_repository),
        |player| player.clan_id = Some(clan_id),
    );
    let applicant_session = add_active_test_player(
        &handler,
        leader_session,
        AccountId(90_013),
        "saveapp",
        |_| {},
    );
    handler.handle_clan_ask_for_join(applicant_session, clan_id.0 as i32);
    let request_id = handler
        .interactions
        .lock()
        .unwrap()
        .clan_messages
        .messages_for(clan_id)[0]
        .id;
    handler.handle_clan_join_decision(leader_session, request_id, 0);
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].members.len(), 1);
    assert!(
        handler
            .active_player(applicant_session.id)
            .unwrap()
            .clan_id
            .is_none()
    );
    assert_eq!(
        handler
            .interactions
            .lock()
            .unwrap()
            .clan_messages
            .messages_for(clan_id)[0]
            .id,
        request_id
    );
    clan_test_sync_repository_version(&handler, applicant_session.id);
    handler.handle_clan_join_decision(leader_session, request_id, 0);
    let applicant = handler.active_player(applicant_session.id).unwrap();
    assert_eq!(applicant.clan_id, Some(clan_id));
    assert_eq!(
        repository
            .players
            .load_by_account(applicant.account_id)
            .unwrap()
            .unwrap()
            .clan_id,
        Some(clan_id)
    );
    assert_eq!(handler.clans.lock().unwrap()[&clan_id].members.len(), 2);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
