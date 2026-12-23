use super::*;
use std::collections::BTreeMap;

include!("npoint_fusion_phase_tests.rs");
include!("npoint_fusion_coefficients_tests.rs");
include!("npoint_porata2_tests.rs");
include!("npoint_porata2_tail_speed_tests.rs");
include!("npoint_recovery_tests.rs");
include!("npoint_recovery_gear_phase_tests.rs");
include!("npoint_fusion_cache_tests.rs");

fn phase_items(encoded: &str) -> Vec<ItemStack> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded
        .split(';')
        .map(|entry| {
            let fields = entry.split(':').collect::<Vec<_>>();
            assert_eq!(fields.len(), 3);
            ItemStack {
                slot: fields[0].parse().unwrap(),
                template_id: ItemTemplateId(fields[1].parse().unwrap()),
                quantity: 1,
                options: if fields[2].is_empty() {
                    Vec::new()
                } else {
                    fields[2]
                        .split(',')
                        .map(|option| {
                            let (option_id, param) = option.split_once('=').unwrap();
                            ItemOption {
                                option_id: option_id.parse().unwrap(),
                                param: param.parse().unwrap(),
                            }
                        })
                        .collect()
                },
                created_at_ms: 0,
            }
        })
        .collect()
}

fn phase_owner(fields: &[&str]) -> Result<PlayerSnapshot, &'static str> {
    let base_critical = fields[13].parse().map_err(|_| "owner-critical-input")?;
    let capacity = fields[4].parse().unwrap();
    Ok(PlayerSnapshot {
        id: PlayerId(1),
        account_id: AccountId(1),
        clan_id: None,
        name: "originalphase".to_owned(),
        gender: Gender::Earth,
        head: 0,
        has_tennis_spaceship: false,
        account_protection_enabled: false,
        rebirth_count: 0,
        magic_tree: MagicTreeState::default(),
        charms: CharmState::default(),
        fusion_points: FusionPointBonuses::default(),
        intrinsic: IntrinsicState::default(),
        item_time: ItemTimeState::default(),
        map_id: MapId(0),
        zone_id: ZoneId(0),
        position: Position { x: 0, y: 0 },
        hp: 650,
        max_hp: 0,
        mp: 700,
        max_mp: 0,
        limit_power: 0,
        power: 2_000_000,
        potential: 0,
        stamina: 0,
        max_stamina: 0,
        base_hp: fields[9].parse().unwrap(),
        base_mp: fields[10].parse().unwrap(),
        base_damage: fields[11].parse().unwrap(),
        base_defense: fields[12].parse().unwrap(),
        base_critical,
        point_state: crate::PointCalculationState::default(),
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
        equipment_capacity: capacity,
        equipment_slot_created_at_ms: vec![0; capacity],
        inventory: Vec::new(),
        inventory_capacity: 1,
        inventory_slot_created_at_ms: vec![0],
        box_items: Vec::new(),
        box_capacity: 0,
        box_slot_created_at_ms: Vec::new(),
        main_task: MainTaskProgress::default(),
        mabu_egg: None,
        pet: None,
        skills: Vec::new(),
        skill_shortcuts: [-1; 10],
        selected_skill: None,
        version: 0,
    })
}

fn phase_pet(fields: &[&str]) -> PetSnapshot {
    let capacity = fields[4].parse().unwrap();
    PetSnapshot {
        type_pet: 0,
        gender: 0,
        name: "originalphasepet".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 0,
        limit_power: 0,
        power: 2_000_000,
        potential: 0,
        stamina: 0,
        max_stamina: 0,
        base_hp: fields[9].parse().unwrap(),
        base_mp: fields[10].parse().unwrap(),
        base_damage: fields[11].parse().unwrap(),
        base_defense: fields[12].parse().unwrap(),
        base_critical: fields[13].parse().unwrap(),
        point_state: crate::PointCalculationState::default(),
        hp: 650,
        mp: 700,
        equipment: Vec::new(),
        equipment_capacity: capacity,
        equipment_slot_created_at_ms: vec![0; capacity],
        skills: Vec::new(),
    }
}

fn phase_observation(stats: DerivedPlayerStats, speed: u8, hp: i64, mp: i64) -> [i64; 8] {
    [
        stats.max_hp,
        stats.max_mp,
        stats.attack,
        stats.defense,
        stats.critical,
        i64::from(speed),
        hp,
        mp,
    ]
}

#[test]
fn npoint_clothes_phases_setup_is_explicit_and_stat_reads_do_not_advance_the_point() {
    let fields = include_str!("../testdata/npoint_clothes_phases_java.tsv")
        .lines()
        .nth(1)
        .unwrap()
        .split('\t')
        .collect::<Vec<_>>();
    let mut player = phase_owner(&fields).unwrap();
    player.equipment = phase_items("0:0:135=0;1:0:135=0;2:0:135=0;3:0:135=0;4:0:135=0");
    player.refresh_derived_vitals_at(0);
    assert_eq!(player.max_hp, 1000);
    assert_eq!(player.point_state.clothes_observation(), [0; 16]);
    assert_eq!(player.activation_set_bonuses().max_hp_percent, 0);
    player.setup_clothes();
    assert_eq!(player.derived_stats_at(0).max_hp, 1000);
    player.refresh_derived_vitals_at(0);
    assert_eq!(player.max_hp, 1800);
    let state = player.point_state.clone();
    assert_eq!(player.derived_stats_at(0), player.derived_stats_at(0));
    assert_eq!(player.point_state, state);
}

#[test]
fn npoint_clothes_phases_match_all_full_original_calculation_frames() {
    compare_clothes_frames(
        include_str!("../testdata/npoint_clothes_phases_java.tsv"),
        54_582,
        3_300,
    );
}

#[test]
fn npoint_clothes_controls_match_all_admitted_non_set_option_frames() {
    compare_clothes_frames(
        include_str!("../testdata/npoint_clothes_controls_java.tsv"),
        7_128,
        432,
    );
}

fn compare_clothes_frames(reference: &str, expected_rows: usize, expected_scenarios: usize) {
    let item_types = include_str!("../testdata/npoint_item_types_java.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let (template, item_type) = line.split_once('\t').unwrap();
            (
                ItemTemplateId(template.parse().unwrap()),
                item_type.parse().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(item_types.len(), 1764);
    let rows = reference
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let mut previous_scenario = None;
    let mut native: Result<PlayerSnapshot, &str> = Err("uninitialized-scenario");
    let mut checked = 0;
    let mut mismatches = 0;
    let mut rejected = 0;
    let mut exact = 0;
    let mut safety = 0;
    let mut scenarios = 0;
    let mut families = BTreeMap::new();
    let mut differences = BTreeMap::new();
    let mut samples = Vec::new();
    let mut cursor = 0;
    while cursor < rows.len() {
        let owner = &rows[cursor];
        assert_eq!(owner.len(), 20);
        assert_eq!(owner[8], "owner");
        let scenario = owner[1].parse::<usize>().unwrap();
        let companion = rows.get(cursor + 1).filter(|next| {
            next[1] == owner[1] && next[6] == owner[6] && next[7] == owner[7] && next[8] == "pet"
        });
        if previous_scenario != Some(scenario) {
            assert_eq!(scenario, scenarios);
            scenarios += 1;
            native = phase_owner(owner);
            if let Ok(player) = &mut native {
                player.pet = companion.map(|fields| phase_pet(fields));
                player.bind_point_item_types(item_types.iter().copied());
            }
            previous_scenario = Some(scenario);
        }
        if let Ok(player) = &mut native {
            player.equipment = phase_items(owner[14]);
            player.inventory = phase_items(owner[15]);
            if let Some(fields) = companion {
                let pet = player.pet.as_mut().unwrap();
                pet.equipment = phase_items(fields[14]);
            }
            if matches!(owner[7], "warm-1" | "public-calculation-probe") {
                player.setup_clothes();
                if let Some(pet) = &mut player.pet {
                    pet.setup_clothes();
                }
            }
            player.refresh_derived_vitals_at(0);
        }
        for fields in std::iter::once(owner).chain(companion) {
            assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
            let original = fields[16]
                .split(',')
                .map(|value| value.parse::<i64>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(original.len(), 8);
            let mut expected = original.clone();
            expected[0] = expected[0].max(1);
            expected[1] = expected[1].max(1);
            expected[2] = expected[2].max(0);
            expected[3] = expected[3].max(0);
            expected[4] = expected[4].max(0);
            if original == expected {
                exact += 1;
            } else {
                safety += 1;
            }
            let mut wrong = false;
            match &native {
                Err(reason) => {
                    rejected += 1;
                    wrong = true;
                    *differences.entry(*reason).or_insert(0) += 1;
                }
                Ok(player) => {
                    let state = if fields[8] == "owner" {
                        &player.point_state
                    } else {
                        &player.pet.as_ref().unwrap().point_state
                    };
                    let clothes = state
                        .clothes_observation()
                        .map(|count| count.to_string())
                        .join(",");
                    let flags = state.point_flags().map(|flag| flag.to_string()).join(",");
                    let armor = state
                        .train_armor_template()
                        .map_or(-1, |template| template.0)
                        .to_string();
                    for (name, actual_state, expected_state) in [
                        ("clothes_counts", clothes.as_str(), fields[17]),
                        ("point_flags", flags.as_str(), fields[18]),
                        ("train_armor_cache", armor.as_str(), fields[19]),
                    ] {
                        if actual_state != expected_state {
                            wrong = true;
                            *differences.entry(name).or_insert(0) += 1;
                            if samples.len() < 20 {
                                samples.push(format!("case={} field={name} expected={expected_state} actual={actual_state}", fields[0]));
                            }
                        }
                    }
                    let actual = if fields[8] == "owner" {
                        phase_observation(
                            player.derived_stats_at(0),
                            player.movement_speed(),
                            player.hp,
                            player.mp,
                        )
                    } else {
                        let pet = player.pet.as_ref().unwrap();
                        phase_observation(pet.derived_stats(), 5, pet.hp, pet.mp)
                    };
                    for (index, name) in [
                        "max_hp", "max_mp", "attack", "defense", "critical", "speed", "hp", "mp",
                    ]
                    .iter()
                    .enumerate()
                    {
                        if actual[index] != expected[index] {
                            wrong = true;
                            *differences.entry(*name).or_insert(0) += 1;
                        }
                    }
                    if wrong && samples.len() < 20 {
                        samples.push(format!("case={} scenario={scenario} family={} step={} phase={} actor={} source={original:?} expected={expected:?} actual={actual:?}", fields[0], fields[2], fields[6], fields[7], fields[8]));
                    }
                }
            }
            if wrong {
                mismatches += 1;
            }
            *families.entry(fields[2]).or_insert(0) += 1;
            checked += 1;
        }
        cursor += if companion.is_some() { 2 } else { 1 };
    }
    eprintln!(
        "NPOINT_CLOTHES_PHASES_JAVA checked={checked} scenarios={scenarios} exact={exact} native_safety={safety} input_rejections={rejected} mismatches={mismatches}"
    );
    eprintln!("NPOINT_CLOTHES_PHASES_FIELDS {differences:?}");
    eprintln!("NPOINT_CLOTHES_PHASES_FAMILIES {families:?}");
    for sample in samples {
        eprintln!("{sample}");
    }
    assert_eq!(checked, expected_rows);
    assert_eq!(scenarios, expected_scenarios);
    assert_eq!(mismatches, 0, "complete original point phase comparison");
}
