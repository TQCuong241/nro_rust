use super::*;
use crate::clan_progression::{ClanLifetimeProgress, ClanWeeklyScore};

fn clan_mob_xp_fixture() -> nro_persistence::ClanRecord {
    nro_persistence::ClanRecord {
        id: nro_domain::ClanId(1),
        name: "mob-xp".to_owned(),
        name2: String::new(),
        slogan: String::new(),
        img_id: 0,
        power_point: 1_000,
        max_member: 10,
        clan_point: 9,
        level: 0,
        create_time: 1,
        members: vec![nro_persistence::ClanMemberRecord {
            id: nro_domain::PlayerId(10),
            name: "member".to_owned(),
            head: 0,
            body: 0,
            leg: 0,
            role: 0,
            power: 1_000,
            donate: 0,
            receive_donate: 0,
            clan_point: 0,
            member_point: 0,
            join_time: 1,
            ask_pea_time: 0,
        }],
    }
}

#[test]
fn clan_mob_xp_loads_old_progress_without_a_mob_counter() {
    let body = "version\t1\nclan-progression\t{\"lifetime\":{\"1:1:mob-xp\":{\"points\":9,\"member_points\":{\"10\":2}}},\"weeks\":{},\"settlements\":{}}\n";
    let decoded = decode_state(body, 1).unwrap();
    let mut clan = clan_mob_xp_fixture();
    decoded
        .clan_progression
        .restore_clan(&crate::clan_progression::ClanConfig::default(), &mut clan);
    assert_eq!(clan.clan_point, 9);
    assert_eq!(clan.members[0].clan_point, 2);
    assert_eq!(decoded.clan_progression.mob_kill_remainder(&clan, 10), 0);
}

#[test]
fn clan_mob_xp_store_defers_partial_kills_and_persists_milestones_atomically() {
    let base = std::env::temp_dir().join(format!(
        "nro-clan-mob-xp-store-{}-{}",
        std::process::id(),
        crate::runtime::unix_time_millis()
    ));
    let runtime = base.join("runtime");
    let config = crate::clan_progression::ClanConfig::default();
    let clan = clan_mob_xp_fixture();
    let mut store = LiveOpsStore::load(&runtime, 1).unwrap();
    for _ in 0..999 {
        assert!(
            store
                .record_clan_mob_kill(&config, &clan, 10)
                .unwrap()
                .is_none()
        );
    }
    assert!(!runtime.join("live-ops.v1").exists());
    store.flush_clan_mob_kills().unwrap();
    let checkpoint = fs::read(runtime.join("live-ops.v1")).unwrap();
    let restored = LiveOpsStore::load(&runtime, 1).unwrap();
    assert_eq!(
        restored
            .read()
            .clan_progression
            .mob_kill_remainder(&clan, 10),
        999
    );
    drop(restored);
    let blocker = base.join("not-a-directory");
    fs::write(&blocker, b"block").unwrap();
    store.path = Some(blocker.join("live-ops.v1"));
    assert!(store.record_clan_mob_kill(&config, &clan, 10).is_err());
    assert_eq!(
        store.read().clan_progression.mob_kill_remainder(&clan, 10),
        999
    );
    assert_eq!(fs::read(runtime.join("live-ops.v1")).unwrap(), checkpoint);
    let mut unchanged = clan.clone();
    store
        .read()
        .clan_progression
        .restore_clan(&config, &mut unchanged);
    assert_eq!(unchanged.clan_point, 9);
    store.path = Some(runtime.join("live-ops.v1"));
    let updated = store
        .record_clan_mob_kill(&config, &clan, 10)
        .unwrap()
        .unwrap();
    assert_eq!((updated.clan_point, updated.level), (10, 1));
    drop(store);
    let restored = LiveOpsStore::load(&runtime, 1).unwrap();
    let state = restored.read();
    let mut loaded_clan = clan;
    state
        .clan_progression
        .restore_clan(&config, &mut loaded_clan);
    assert_eq!((loaded_clan.clan_point, loaded_clan.level), (10, 1));
    assert_eq!(
        state.clan_progression.mob_kill_remainder(&loaded_clan, 10),
        0
    );
    assert!(state.clan_progression.weeks.is_empty());
    drop(state);
    drop(restored);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn clan_mob_xp_failed_flush_keeps_partial_kills_for_retry() {
    let base = std::env::temp_dir().join(format!(
        "nro-clan-mob-xp-flush-{}-{}",
        std::process::id(),
        crate::runtime::unix_time_millis()
    ));
    fs::create_dir_all(&base).unwrap();
    let config = crate::clan_progression::ClanConfig::default();
    let clan = clan_mob_xp_fixture();
    let mut store = LiveOpsStore::ephemeral(1);
    store.record_clan_mob_kill(&config, &clan, 10).unwrap();
    let blocker = base.join("not-a-directory");
    fs::write(&blocker, b"block").unwrap();
    store.path = Some(blocker.join("live-ops.v1"));
    assert!(store.flush_clan_mob_kills().is_err());
    assert!(store.clan_mob_kills_dirty.load(Ordering::Acquire));
    assert_eq!(
        store.read().clan_progression.mob_kill_remainder(&clan, 10),
        1
    );
    store.path = Some(base.join("live-ops.v1"));
    store.flush_clan_mob_kills().unwrap();
    assert!(!store.clan_mob_kills_dirty.load(Ordering::Acquire));
    let decoded = decode_state(&fs::read_to_string(base.join("live-ops.v1")).unwrap(), 1).unwrap();
    assert_eq!(decoded.clan_progression.mob_kill_remainder(&clan, 10), 1);
    drop(store);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn clan_progression_round_trips_with_rewards_and_existing_rates() {
    let mut state = LiveOpsState::defaults(5);
    state.clan_progression.lifetime.insert(
        "1:2:bang".to_owned(),
        ClanLifetimeProgress {
            points: 40,
            member_points: BTreeMap::from([(7, 40)]),
            member_mob_kills: BTreeMap::from([(7, 999)]),
        },
    );
    state
        .clan_progression
        .weeks
        .entry(2_963)
        .or_default()
        .insert(
            "1:2:bang".to_owned(),
            ClanWeeklyScore {
                clan_id: 1,
                name: "Bang\tViệt\nNam".to_owned(),
                kills: 40,
            },
        );
    state
        .pending_rewards
        .entry(7)
        .or_default()
        .push_back(StoredAdminReward {
            id: "clan-week-roundtrip".to_owned(),
            template_id: ItemTemplateId(861),
            quantity: 500,
            options: Vec::new(),
            message: "weekly".to_owned(),
        });
    let decoded = decode_state(&encode_state(&state), 5).unwrap();
    assert_eq!(decoded, state);
}

#[test]
fn clan_progression_rejects_corrupt_or_duplicate_storage() {
    assert!(decode_state("version\t1\nclan-progression\tbroken\n", 1).is_err());
    let record = format!(
        "clan-progression\t{}\n",
        serde_json::to_string(&crate::clan_progression::ClanProgressionState::default()).unwrap()
    );
    assert!(decode_state(&format!("version\t1\n{record}{record}"), 1).is_err());
}
