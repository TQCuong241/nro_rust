fn death_status_v2_world_from_original(
    first: &[&str],
    columns: &std::collections::HashMap<&str, usize>,
) -> (World, String) {
    let integer = |name: &str| first[columns[name]].parse::<i64>().unwrap();
    let boolean = |name: &str| first[columns[name]] == "true";
    let mut world = World::with_random_seed(integer("seed"));
    world.add_zone(Zone::with_content(MapId(0), ZoneId(0), 10, vec![MobState {
        index: 0, template_id: MobTemplateId(19), mob_type: 0,
        hp: integer("before_hp"), max_hp: integer("before_max_hp"), alive: true,
        level: integer("level") as i8, elite_level: 0, damage_percent: integer("damage_percent") as i16,
        potential_percent: 50, max_potential: integer("before_potential"),
        position: Position { x: 0, y: 0 }, respawn_at_ms: None,
    }])).unwrap();
    world.add_zone(Zone::new(MapId(0), ZoneId(1))).unwrap();
    let mut setup = String::new();
    let mask = integer("mask");
    let started = integer("effect_started_ms") as u64;
    for (player_id, zone_id, prefix) in [(102, 0, "peer"), (101, 0, "owner"), (103, 1, "owner")] {
        let mut player = WorldPlayer::new(PlayerId(player_id), Position {
            x: integer(&format!("{prefix}_before_x")) as i16,
            y: integer(&format!("{prefix}_before_y")) as i16,
        }, CombatStats {
            hp: integer(&format!("{prefix}_before_hp")), max_hp: integer(&format!("{prefix}_before_max_hp")),
            mp: integer(&format!("{prefix}_before_mp")), max_mp: integer(&format!("{prefix}_before_max_mp")),
            attack: 0, defense: integer(&format!("{prefix}_before_defense")), critical_percent: 0,
        });
        player.technique.reflect_damage_percent = (integer(&format!("{prefix}_before_reflect")) * 10) as i16;
        player.effects = player.effects.with_cell_armor(boolean(&format!("{prefix}_before_cell_armor")),
            boolean(&format!("{prefix}_before_cell_armor2")))
            .with_immortality(integer(&format!("{prefix}_before_immortal_charm")) > 0);
        if player_id == 101 {
            let stun = if (mask & 1) != 0 { Some(started + 9000) } else { None };
            let sleep = if (mask & 2) != 0 { Some(started + 11000) } else { None };
            let sleep_caster = if (mask & 2) != 0 { Some(PlayerId(101)) } else { None };
            player = player.with_status_effects(stun, sleep, sleep_caster)
                .with_teleport_blind(((mask & 4) != 0).then_some(started + 4000));
            player.learn_skill(nro_domain::ActiveSkill::new(nro_domain::SkillSpec {
                template_id: SkillTemplateId(26), skill_id: integer("skill_id") as i16,
                point: integer("point") as u8, skill_type: 1, damage_percent: 0, mana_use: 0,
                mana_use_type: nro_domain::ManaUseType::Fixed, cooldown_ms: 0,
            }, None));
            player.selected_skill = Some(SkillTemplateId(26));
        }
        let joined = world.execute(WorldCommand::Join {
            player, map_id: MapId(0), preferred_zone: Some(ZoneId(zone_id)),
        }).unwrap();
        setup.push_str(&format!("complete join {player_id}: {joined:#?}\n"));
    }
    world.set_mob_fixed_damage(ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) }, 0, integer("fixed_damage")).unwrap();
    (world, setup)
}
