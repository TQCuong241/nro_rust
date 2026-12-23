use super::*;

fn charging_component_player(scene: &str, vitals: &str, level: i32) -> nro_domain::PlayerSnapshot {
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

#[test]
fn charging_component_matches_full_source_active_and_count_nine_observations() {
    use std::fmt::Write as _;

    let fixture = include_str!("../testdata/charging_sequence_java.tsv");
    let header = fixture
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .collect::<Vec<_>>();
    let compared_names = [
        "max_hp",
        "max_mp",
        "hp",
        "mp",
        "charging",
        "owner_chats",
        "owner_chat",
        "owner_stops",
        "peer_chats",
        "peer_chat",
        "peer_stops",
    ];
    let columns =
        compared_names.map(|name| header.iter().position(|column| *column == name).unwrap());
    assert_eq!(header.len(), 34);
    let mut owner = charging_component_player("visible", "low", 1);
    let mut session = None;
    let mut rows = 0;
    let mut scenarios = 0;
    let mut orchestrated_updates = 0;
    let mut component_calls = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    let mut capture = format!("case\tscenario\tstep\t{}\n", compared_names.join("\t"));
    for line in fixture.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 34);
        let mode = fields[8];
        if !matches!(mode, "active" | "count-nine") {
            continue;
        }
        let step = fields[2].parse::<u64>().unwrap();
        if step == 0 {
            let level = fields[3].parse::<i32>().unwrap();
            owner = charging_component_player(fields[6], fields[7], level);
            let mut new_session =
                EnergyRechargeSession::new(101, owner.id, level, fields[4].parse().unwrap(), 0);
            if mode == "count-nine" {
                new_session.ticks_completed = 9;
            }
            session = Some(new_session);
            scenarios += 1;
        }
        let mut chat = None;
        let mut stops = 0;
        if step != 0 {
            orchestrated_updates += 1;
            if let Some(active) = session.as_mut() {
                let stats = owner.derived_stats_at(0);
                component_calls += 1;
                match active.step(owner.hp, stats.max_hp, owner.mp, stats.max_mp, step * 1000) {
                    RechargeStepResult::Healed {
                        new_hp,
                        new_mp,
                        chat: emitted,
                        is_final_tick,
                        ..
                    } => {
                        owner.hp = new_hp;
                        owner.mp = new_mp;
                        chat = emitted;
                        if is_final_tick {
                            session = None;
                            stops = 1;
                        }
                    }
                    RechargeStepResult::VitalsAlreadyFull | RechargeStepResult::MaxTicksReached => {
                        session = None;
                        stops = 1;
                    }
                }
            }
        }
        let stats = owner.derived_stats_at(0);
        let chat_count = usize::from(chat.is_some());
        let chat_text = chat.unwrap_or_default();
        let actual = [
            stats.max_hp.to_string(),
            stats.max_mp.to_string(),
            owner.hp.to_string(),
            owner.mp.to_string(),
            session.is_some().to_string(),
            chat_count.to_string(),
            chat_text.clone(),
            stops.to_string(),
            chat_count.to_string(),
            chat_text,
            stops.to_string(),
        ];
        for (index, column) in columns.iter().enumerate() {
            if actual[index] != fields[*column] {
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
                        fields[*column]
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
    if let Ok(path) = std::env::var("NRO_CHARGING_COMPONENT_CAPTURE") {
        std::fs::write(path, &capture).unwrap();
    }
    assert_eq!(scenarios, 112);
    assert_eq!(rows, 1344);
    assert_eq!(orchestrated_updates, 1232);
    eprintln!(
        "CHARGING_COMPONENT_NATIVE scenarios={scenarios} rows={rows} orchestrated_updates={orchestrated_updates} component_calls={component_calls} compared_fields=11 mismatches={mismatches}"
    );
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
