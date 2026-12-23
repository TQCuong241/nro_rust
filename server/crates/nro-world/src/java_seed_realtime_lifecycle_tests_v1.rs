use super::World;
use std::{
    fmt::Write as _,
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn java_seed_realtime_explicit_states_match_actual_original_use_rng() {
    let original = include_str!("../testdata/owner_solar_flare_target_java_points.tsv");
    assert_eq!(original.lines().count(), 49);
    let mut capture = String::from(
        "case\tscenario\tpoint\tseed\tphase\tsource_draw_indices\tsource_expected_random\tactual_before_random\tactual_after_random\tbefore_clock_ms\tafter_clock_ms\tclock_initialized\tspecified_state_preserved\n",
    );
    let mut cases = 0;
    let mut before_matches = 0;
    let mut initialized_clocks = 0;
    let mut state_errors = 0;
    let mut source_draws = 0;
    let mut source_draw_errors = 0;
    for line in original.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 27);
        let seed = fields[3].parse::<i64>().unwrap();
        let draws = if fields[13].is_empty() {
            Vec::new()
        } else {
            fields[13]
                .split(',')
                .map(|value| value.parse::<i32>().unwrap())
                .collect::<Vec<_>>()
        };
        for after_source_use in [false, true] {
            let mut world = World::with_random_seed(seed);
            if after_source_use {
                for expected in &draws {
                    let actual = world.random.next_int(4);
                    source_draw_errors += usize::from(actual != Some(*expected));
                    source_draws += 1;
                }
            }
            let phase = if after_source_use {
                "after-source-use"
            } else {
                "before-source-use"
            };
            let source_state = fields[if after_source_use { 15 } else { 14 }]
                .parse::<u64>()
                .unwrap();
            let expected_draws = if after_source_use { draws.len() } else { 0 };
            let expected =
                format!("JavaRandom {{ state: {source_state}, draws: {expected_draws} }}");
            let before = format!("{:?}", world.random);
            let before_clock = world.now_ms;
            before_matches += usize::from(before == expected);
            world.enable_realtime_clock();
            let after = format!("{:?}", world.random);
            let initialized = world.realtime_clock.is_some() && world.now_ms > before_clock;
            let preserved = after == expected;
            initialized_clocks += usize::from(initialized);
            state_errors += usize::from(!preserved);
            writeln!(&mut capture, "{}\t{}\t{}\t{}\t{phase}\t{}\t{expected}\t{before}\t{after}\t{before_clock}\t{}\t{initialized}\t{preserved}", fields[0], fields[1], fields[2], fields[3], fields[13], world.now_ms).unwrap();
            cases += 1;
        }
    }
    if let Ok(path) = std::env::var("NRO_JAVA_RANDOM_REALTIME_CAPTURE") {
        fs::write(path, capture).unwrap();
    }
    eprintln!(
        "JAVA_RANDOM_REALTIME_REFERENCE source_cases=48 cases={cases} before_matches={before_matches} initialized_clocks={initialized_clocks} state_errors={state_errors} source_draws={source_draws} source_draw_errors={source_draw_errors}"
    );
    assert_eq!(cases, 96);
    assert_eq!(before_matches, 96);
    assert_eq!(initialized_clocks, 96);
    assert_eq!(source_draws, 64);
    assert_eq!(source_draw_errors, 0);
    assert_eq!(
        state_errors, 0,
        "explicit actual-Java RNG states were discarded by realtime initialization"
    );
}

#[test]
fn java_seed_realtime_default_clock_keeps_wall_seed_initialization() {
    let mut world = World::new();
    let before = format!("{:?}", world.random);
    let entered = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    world.enable_realtime_clock();
    let completed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let after = format!("{:?}", world.random);
    let state = after
        .strip_prefix("JavaRandom { state: ")
        .unwrap()
        .split_once(',')
        .unwrap()
        .0
        .parse::<u64>()
        .unwrap();
    let mask = (1_u64 << 48) - 1;
    let seed_low = state ^ 0x5_deec_e66d;
    let entered_low = entered as u64 & mask;
    let completed_low = completed as u64 & mask;
    let seed_in_call = if entered_low <= completed_low {
        (entered_low..=completed_low).contains(&seed_low)
    } else {
        seed_low >= entered_low || seed_low <= completed_low
    };
    let clock_in_call =
        (entered / 1_000_000..=completed / 1_000_000).contains(&u128::from(world.now_ms));
    let initialized = world.realtime_clock.is_some();
    if let Ok(path) = std::env::var("NRO_JAVA_RANDOM_REALTIME_DEFAULT_CAPTURE") {
        fs::write(path, format!("entered_ns\tcompleted_ns\tbefore_random\tafter_random\tafter_clock_ms\tactual_seed_low_48\tseed_inside_call\tclock_inside_call\tclock_initialized\n{entered}\t{completed}\t{before}\t{after}\t{}\t{seed_low}\t{seed_in_call}\t{clock_in_call}\t{initialized}\n", world.now_ms)).unwrap();
    }
    eprintln!(
        "JAVA_RANDOM_REALTIME_DEFAULT seed_inside_call={seed_in_call} clock_inside_call={clock_in_call} initialized={initialized}"
    );
    assert!(completed >= entered && completed - entered < (1_u128 << 48));
    assert!(seed_in_call);
    assert!(clock_in_call);
    assert!(initialized);
}
