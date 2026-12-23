include!("owner_linked_mob_death_callback_tests_v6.rs");

fn holding_fields(holding: model::HoldingState) -> [String; 5] {
    let mob_id = match holding.target {
        Some(WorldSkillTarget::Mob(id)) => i64::from(id),
        _ => -1,
    };
    let player_id = match holding.target {
        Some(WorldSkillTarget::Player(id)) => id.0,
        Some(WorldSkillTarget::Pet(id)) => -id.0,
        Some(WorldSkillTarget::Boss(id)) => i64::from(id),
        _ => -1,
    };
    [
        holding.active.to_string(),
        holding.started_at_ms.to_string(),
        holding.duration_ms.to_string(),
        mob_id.to_string(),
        player_id.to_string(),
    ]
}

#[test]
fn actual_linked_rope_callbacks_retain_caster_until_expiry_in_both_orders() {
    let source = include_str!("../testdata/owner_linked_mob_rope_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    assert_eq!(columns.len(), 123);
    let rows = source
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 192);
    assert!(rows.iter().all(|row| row.len() == 123));
    let mut capture = String::from(
        "case\tphase\tpoint\tcallback_order\treplay_ms\trandom_before\trandom_after\thp_before\thp_after\tmax_hp\talive_before\talive_after\trope_until_before\trope_until_after\trope_caster_before\trope_caster_after\towner_mp_before\towner_mp_after\tholding_active_before\tholding_started_before\tholding_duration_before\tholding_mob_before\tholding_player_before\tholding_active_after\tholding_started_after\tholding_duration_after\tholding_mob_after\tholding_player_after\tevents\n",
    );
    let mut full_observation = String::new();
    let mut errors = Vec::new();
    let mut observed = 0;
    for phases in rows.chunks_exact(6) {
        let input = |row: &[&'static str], name: &str| -> &'static str { row[columns[name]] };
        let cast = &phases[0];
        let kill = &phases[1];
        assert_eq!(input(cast, "phase"), "cast");
        assert_eq!(input(kill, "phase"), "kill");
        assert!(
            phases
                .iter()
                .all(|row| input(row, "case") == input(cast, "case"))
        );
        let integer = |name: &str| input(cast, name).parse::<i64>().unwrap();
        let clock = |row: &[&'static str], name: &str| input(row, name).parse::<u64>().unwrap();
        let expected_holding = |row: &[&'static str], prefix: &str| {
            [
                "owner_use_rope",
                "owner_rope_started_ms",
                "owner_rope_duration_ms",
                "owner_rope_mob_id",
                "owner_rope_player_id",
            ]
            .map(|name| input(row, &format!("{prefix}_{name}")).to_owned())
        };
        let point = integer("point") as u8;
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::with_random_seed(integer("seed"));
        world
            .add_zone(Zone::with_content(
                MapId(0),
                ZoneId(0),
                10,
                vec![MobState {
                    index: 0,
                    template_id: MobTemplateId(0),
                    mob_type: 0,
                    hp: integer("before_hp"),
                    max_hp: integer("before_max_hp"),
                    alive: true,
                    level: 0,
                    elite_level: 0,
                    damage_percent: 0,
                    potential_percent: 50,
                    max_potential: integer("before_potential"),
                    position: Position { x: 10, y: 0 },
                    respawn_at_ms: None,
                }],
            ))
            .unwrap();
        world.add_zone(Zone::new(MapId(1), ZoneId(0))).unwrap();
        let mut owner = WorldPlayer::new(
            PlayerId(101),
            Position::default(),
            CombatStats {
                hp: integer("before_owner_hp"),
                max_hp: integer("before_owner_hp_max"),
                mp: integer("before_owner_mp"),
                max_mp: integer("before_owner_mp_max"),
                attack: 0,
                defense: 0,
                critical_percent: 0,
            },
        );
        owner.gender = Gender::Saiyan;
        owner.stamina = integer("before_owner_stamina") as i16;
        owner.learn_skill(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(23),
                skill_id: integer("before_selected_skill_id") as i16,
                point,
                skill_type: 1,
                damage_percent: 0,
                mana_use: integer("before_selected_mana_use"),
                mana_use_type: ManaUseType::try_from(integer("before_selected_mana_type") as i8)
                    .unwrap(),
                cooldown_ms: integer("before_selected_cooldown") as u64,
            },
            None,
        ));
        owner.selected_skill = Some(SkillTemplateId(23));
        for (participant, map_id) in [
            (owner, MapId(0)),
            (
                WorldPlayer::new(
                    PlayerId(102),
                    Position::default(),
                    CombatStats {
                        hp: 100,
                        max_hp: 100,
                        mp: 100,
                        max_mp: 100,
                        attack: 0,
                        defense: 0,
                        critical_percent: 0,
                    },
                ),
                MapId(0),
            ),
            (
                WorldPlayer::new(
                    PlayerId(103),
                    Position::default(),
                    CombatStats {
                        hp: 100,
                        max_hp: 100,
                        mp: 100,
                        max_mp: 100,
                        attack: 0,
                        defense: 0,
                        critical_percent: 0,
                    },
                ),
                MapId(1),
            ),
        ] {
            let joined = world
                .execute(WorldCommand::Join {
                    player: participant,
                    map_id,
                    preferred_zone: Some(ZoneId(0)),
                })
                .unwrap();
            writeln!(
                &mut full_observation,
                "case {} join: {joined:#?}",
                input(cast, "case")
            )
            .unwrap();
        }
        assert_eq!(
            holding_fields(world.zones[&key].players[&PlayerId(101)].holding),
            expected_holding(cast, "before")
        );
        world.now_ms = clock(cast, "after_owner_rope_started_ms");
        let cast_clock_reads = [
            clock(cast, "after_owner_rope_started_ms"),
            clock(cast, "after_rope_started_ms"),
        ];
        assert!(cast_clock_reads[0] <= cast_clock_reads[1]);
        assert!(world.skill_effect_clock.replay_samples.is_empty());
        world
            .skill_effect_clock
            .replay_samples
            .extend(cast_clock_reads);
        writeln!(
            &mut full_observation,
            "case {} actual replayed cast clock reads: {cast_clock_reads:?}",
            input(cast, "case")
        )
        .unwrap();
        let cast_response = world
            .execute(WorldCommand::AttackMob {
                player_id: PlayerId(101),
                mob_index: 0,
            })
            .unwrap();
        assert!(world.skill_effect_clock.replay_samples.is_empty());
        writeln!(
            &mut full_observation,
            "case {} actual cast: {cast_response:#?}",
            input(cast, "case")
        )
        .unwrap();
        if holding_fields(world.zones[&key].players[&PlayerId(101)].holding)
            != expected_holding(cast, "after")
        {
            errors.push(format!(
                "case {}: actual cast holding clock differs from original",
                input(cast, "case")
            ));
        }
        assert_eq!(
            world.zones[&key].players[&PlayerId(101)].combat.mp,
            input(cast, "after_owner_mp").parse::<i64>().unwrap()
        );
        let injury = world
            .zones
            .get_mut(&key)
            .unwrap()
            .damage_mob_with_options(
                0,
                1000,
                clock(kill, "after_last_death_ms"),
                PlayerId(101),
                true,
            )
            .unwrap();
        writeln!(
            &mut full_observation,
            "case {} actual injury: {injury:#?}",
            input(cast, "case")
        )
        .unwrap();
        assert_eq!(world.zones[&key].mobs[0].hp, 0);
        assert!(!world.zones[&key].mobs[0].alive);
        assert_eq!(
            holding_fields(world.zones[&key].players[&PlayerId(101)].holding),
            expected_holding(kill, "after")
        );
        for row in &phases[2..] {
            let phase = input(row, "phase");
            let now_ms = clock(row, "entered_ms");
            if phase == "owner-expired" {
                world
                    .zones
                    .get_mut(&key)
                    .unwrap()
                    .players
                    .get_mut(&PlayerId(101))
                    .unwrap()
                    .holding
                    .started_at_ms = clock(row, "before_owner_rope_started_ms");
            }
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let random_before = format!("{:?}", world.random);
            let zone = world.zones.get_mut(&key).unwrap();
            let updates = match phase {
                "mob-dead" | "mob-after-owner-expiry" => zone.update_mob_control_effects(now_ms),
                "owner-dead" | "owner-expired" => zone.update_holding_effects(now_ms),
                other => panic!("Unexpected original callback {other}"),
            };
            let after_mob = &world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let random_after = format!("{:?}", world.random);
            writeln!(&mut full_observation, "case {} phase {phase} before mob: {before_mob:#?}\nbefore AI: {before_ai:#?}\nbefore owner: {before_owner:#?}\nafter mob: {after_mob:#?}\nafter AI: {after_ai:#?}\nafter owner: {after_owner:#?}\ncomplete separate callback: {updates:#?}", input(cast, "case")).unwrap();
            let optional = |value: Option<u64>| {
                value.map_or_else(|| "-1".to_owned(), |value| value.to_string())
            };
            let identity = |value: Option<PlayerId>| {
                value.map_or_else(|| "-1".to_owned(), |value| value.0.to_string())
            };
            let mut fields = vec![
                input(cast, "case").to_owned(),
                phase.to_owned(),
                point.to_string(),
                input(cast, "callback_order").to_owned(),
                now_ms.to_string(),
                random_before.clone(),
                random_after.clone(),
                before_mob.hp.to_string(),
                after_mob.hp.to_string(),
                after_mob.max_hp.to_string(),
                before_mob.alive.to_string(),
                after_mob.alive.to_string(),
                optional(before_ai.held_until_ms),
                optional(after_ai.held_until_ms),
                identity(before_ai.held_by),
                identity(after_ai.held_by),
                before_owner.combat.mp.to_string(),
                after_owner.combat.mp.to_string(),
            ];
            fields.extend(holding_fields(before_owner.holding));
            fields.extend(holding_fields(after_owner.holding));
            fields.push(callback_events(&updates));
            assert_eq!(fields.len(), 29);
            writeln!(&mut capture, "{}", fields.join("\t")).unwrap();
            assert_eq!(input(row, "owner_packets"), input(row, "peer_packets"));
            assert_eq!(input(row, "outside_packets"), "");
            let expected = input(row, "owner_packets")
                .split(',')
                .filter(|raw| !raw.is_empty())
                .map(|raw| {
                    let (command, payload) = raw.split_once(':').unwrap();
                    assert_eq!(command, "-124");
                    let bytes = payload
                        .as_bytes()
                        .chunks_exact(2)
                        .map(|pair| {
                            u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()
                        })
                        .collect::<Vec<_>>();
                    let event = match bytes.as_slice() {
                        [0, 1, effect_id, mob_index] => WorldEvent::MobEffectRemoved {
                            zone: key,
                            mob_index: i16::from(*mob_index),
                            effect_id: *effect_id,
                        },
                        [0, 0, effect_id, target @ ..]
                            if target.len() == 8 && target[..4] == target[4..] =>
                        {
                            WorldEvent::EffectRemoved {
                                zone: key,
                                player_id: PlayerId(i64::from(i32::from_be_bytes(
                                    target[..4].try_into().unwrap(),
                                ))),
                                effect_id: *effect_id,
                            }
                        }
                        other => panic!("Unexpected original callback payload {other:?}"),
                    };
                    WorldUpdate {
                        recipients: vec![PlayerId(101), PlayerId(102)],
                        event,
                    }
                })
                .collect::<Vec<_>>();
            if updates != expected
                || holding_fields(before_owner.holding) != expected_holding(row, "before")
                || holding_fields(after_owner.holding) != expected_holding(row, "after")
                || random_before != random_after
                || after_mob.hp != 0
                || after_owner.combat.mp != before_owner.combat.mp
            {
                errors.push(format!("case {} phase {phase}: original callback/state differs\nactual: {updates:#?}\noriginal: {expected:#?}", input(cast, "case")));
            }
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_OWNER_LINKED_MOB_ROPE_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::write(directory.join("native-linked-phases.tsv"), capture).unwrap();
        fs::write(
            directory.join("native-linked-phases-full-observation.log"),
            full_observation,
        )
        .unwrap();
    }
    assert_eq!(observed, 128);
    assert!(
        errors.is_empty(),
        "{} of {observed} original separate rope callbacks differ:\n{}",
        errors.len(),
        errors.join("\n")
    );
}
