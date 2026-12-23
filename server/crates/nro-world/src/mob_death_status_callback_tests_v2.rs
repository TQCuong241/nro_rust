use super::*;
use std::{fmt::Write as _, fs};

include!("../testdata/mob_death_status_fixture_v2.rs");

fn death_status_actor_values(player: &WorldPlayer) -> Vec<String> {
    vec![
        player.combat.hp.to_string(),
        player.combat.max_hp.to_string(),
        player.combat.mp.to_string(),
        player.combat.max_mp.to_string(),
        player.combat.defense.to_string(),
        (player.technique.reflect_damage_percent / 10).to_string(),
        player.effects.immortality().to_string(),
        player.blinded_until_ms.is_some().to_string(),
        player.sleep_until_ms.is_some().to_string(),
        player.id.0.to_string(),
        player.position.x.to_string(),
        player.position.y.to_string(),
        player.combat_version.to_string(),
        player.targeting.pk_type.to_string(),
        player.teleport_blinded_until_ms.is_some().to_string(),
        player.blinded_until_ms.unwrap_or(0).to_string(),
        player.sleep_until_ms.unwrap_or(0).to_string(),
        player.teleport_blinded_until_ms.unwrap_or(0).to_string(),
        player.sleep_caster_id.map_or(0, |id| id.0).to_string(),
        player.prepare_qckk_at_ms.is_some().to_string(),
        player.prepare_laser_at_ms.is_some().to_string(),
        player.prepare_bomb_at_ms.is_some().to_string(),
    ]
}

fn death_status_original_updates(row: &[&str], columns: &HashMap<&str, usize>) -> String {
    if row[columns["phase"]] != "first" {
        return "[]".to_owned();
    }
    let integer = |name: &str| row[columns[name]].parse::<i64>().unwrap();
    let damage_packet = row[columns["owner_packets"]]
        .split(',')
        .find(|packet| packet.starts_with("-11:"))
        .unwrap();
    let damage = i64::from(u32::from_str_radix(&damage_packet[6..], 16).unwrap());
    let hp = integer("owner_after_hp");
    let died = hp == 0;
    let version = 1 + u64::from(damage > 0 || died);
    let mut events = Vec::new();
    let zone = "ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) }";
    if died {
        let mask = integer("mask");
        if (mask & 1) != 0 {
            events.push(format!("PlayerDeathEffectRemoved {{ player_id: PlayerId(101), zone: {zone}, effect_id: 40, combat_version: {version}, session_id: 0 }}"));
        }
        if (mask & 2) != 0 {
            events.push(format!("PlayerDeathEffectRemoved {{ player_id: PlayerId(101), zone: {zone}, effect_id: 41, combat_version: {version}, session_id: 0 }}"));
        }
        if (mask & 4) != 0 {
            events.push(format!("PlayerDeathEffectRemoved {{ player_id: PlayerId(101), zone: {zone}, effect_id: 40, combat_version: {version}, session_id: 0 }}"));
        }
        events.push(format!("PlayerDied {{ player_id: PlayerId(101), zone: {zone}, position: Position {{ x: 10, y: 0 }}, max_hp: 1003, combat_version: {version}, session_id: 0 }}"));
    }
    events.push(format!("PlayerDamaged {{ attacker_id: None, skill_id: None, source_mob_index: Some(0), target_id: PlayerId(101), zone: {zone}, damage: {damage}, hp_remaining: {hp}, attacker_mp: None, critical: false, died: {died}, combat_version: {version}, session_id: 0 }}"));
    if integer("owner_before_reflect") != 0 {
        let reflected = integer("before_hp") - integer("after_hp");
        let mob_hp = integer("after_hp");
        events.push(format!("MobInjured {{ zone: {zone}, mob_index: 0, damage: {reflected}, hp_remaining: {mob_hp} }}"));
        events.push(format!("MobDamageReflected {{ zone: {zone}, mob_index: 0, damage: {reflected}, hp_remaining: {mob_hp} }}"));
    }
    format!(
        "[{}]",
        events
            .into_iter()
            .map(|event| format!(
                "WorldUpdate {{ recipients: [PlayerId(101), PlayerId(102)], event: {event} }}"
            ))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[test]
fn full_native_mob_death_status_callbacks_match_original_states_rng_and_events() {
    let source = include_str!("../testdata/mob_death_status_v2_java.tsv");
    let columns = source
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .enumerate()
        .map(|(index, name)| (name, index))
        .collect::<HashMap<_, _>>();
    let rows = source
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(columns.len(), 248);
    assert_eq!(rows.len(), 3072);
    assert!(rows.iter().all(|row| row.len() == 248));
    let mut header = [
        "case",
        "phase",
        "entered_ms",
        "completed_ms",
        "replay_ms",
        "random_before",
        "random_after",
        "mob_hp_before",
        "mob_hp_after",
        "mob_max_hp",
        "attack_before",
        "attack_after",
        "mafuba_tick_before",
        "mafuba_tick_after",
        "fixed_damage",
        "events",
    ]
    .map(str::to_owned)
    .to_vec();
    for prefix in ["owner_before", "owner_after", "peer_before", "peer_after"] {
        header.extend(
            [
                "hp",
                "max_hp",
                "mp",
                "max_mp",
                "defense",
                "reflect",
                "immortal",
                "stun",
                "sleep",
                "id",
                "x",
                "y",
                "version",
                "pk",
                "teleport",
                "stun_until_ms",
                "sleep_until_ms",
                "teleport_until_ms",
                "sleep_caster",
                "prepare_qckk",
                "prepare_laser",
                "prepare_bomb",
            ]
            .map(|field| format!("{prefix}_{field}")),
        );
    }
    assert_eq!(header.len(), 104);
    let mut capture = header.join("\t") + "\n";
    let mut observations = String::new();
    let mut errors = Vec::new();
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for identity in 0..1024 {
        let first = &rows[identity * 3 + 1];
        assert_eq!(first[columns["case"]], identity.to_string());
        let (mut world, setup) = death_status_v2_world_from_original(first, &columns);
        writeln!(
            &mut observations,
            "case {identity} complete setup:\n{setup}"
        )
        .unwrap();
        let draws = if first[columns["owner_after_hp"]] == "0" {
            7
        } else {
            4
        };
        for phase_offset in 1..=2 {
            let row = &rows[identity * 3 + phase_offset];
            let integer = |name: &str| row[columns[name]].parse::<i64>().unwrap();
            let clock = |name: &str| row[columns[name]].parse::<u64>().unwrap();
            let phase = row[columns["phase"]];
            let before_mob = world.zones[&key].mobs[0];
            let before_ai = world.zones[&key].mob_ai[&0].clone();
            let before_owner = world.zones[&key].players[&PlayerId(101)].clone();
            let before_peer = world.zones[&key].players[&PlayerId(102)].clone();
            let random_before = format!("{:?}", world.random);
            let replay_ms = clock(
                if row[columns["before_last_attack_ms"]] != row[columns["after_last_attack_ms"]] {
                    "after_last_attack_ms"
                } else {
                    "completed_ms"
                },
            );
            world.now_ms = replay_ms;
            let updates = world.advance_time(Duration::ZERO);
            let after_mob = world.zones[&key].mobs[0];
            let after_ai = &world.zones[&key].mob_ai[&0];
            let after_owner = &world.zones[&key].players[&PlayerId(101)];
            let after_peer = &world.zones[&key].players[&PlayerId(102)];
            let random_after = format!("{:?}", world.random);
            let events = format!("{updates:?}");
            let draws_before = if phase_offset == 1 { 0 } else { draws };
            let mut matched = events == death_status_original_updates(row, &columns)
                && before_mob.hp == integer("before_hp")
                && after_mob.hp == integer("after_hp")
                && after_mob.max_hp == integer("after_max_hp")
                && before_mob.alive
                && after_mob.alive
                && before_ai.last_attack_at_ms.unwrap_or(0) == clock("before_last_attack_ms")
                && after_ai.last_attack_at_ms.unwrap_or(0) == clock("after_last_attack_ms")
                && before_ai.mafuba_last_tick_ms == 0
                && after_ai.mafuba_last_tick_ms == 0
                && after_ai.fixed_attack_damage == integer("fixed_damage")
                && random_before
                    == format!(
                        "JavaRandom {{ state: {}, draws: {draws_before} }}",
                        row[columns["random_before"]]
                    )
                && random_after
                    == format!(
                        "JavaRandom {{ state: {}, draws: {draws} }}",
                        row[columns["random_after"]]
                    );
            for (player, prefix) in [
                (&before_owner, "owner_before"),
                (after_owner, "owner_after"),
                (&before_peer, "peer_before"),
                (after_peer, "peer_after"),
            ] {
                let mut expected = ["hp", "max_hp", "mp", "max_mp", "defense"]
                    .map(|field| row[columns[&*format!("{prefix}_{field}")]].to_owned())
                    .to_vec();
                expected.push(row[columns[&*format!("{prefix}_reflect")]].to_owned());
                expected.push((integer(&format!("{prefix}_immortal_charm")) > 0).to_string());
                let effect_prefix = format!(
                    "{}_effect_{}_",
                    if prefix.starts_with("owner") {
                        "owner"
                    } else {
                        "peer"
                    },
                    if prefix.ends_with("before") {
                        "before"
                    } else {
                        "after"
                    }
                );
                expected.push(row[columns[&*format!("{effect_prefix}stun")]].to_owned());
                expected.push(row[columns[&*format!("{effect_prefix}sleep")]].to_owned());
                expected.extend(
                    ["id", "x", "y"]
                        .map(|field| row[columns[&*format!("{prefix}_{field}")]].to_owned()),
                );
                let owner = prefix.starts_with("owner");
                let damaged = first[columns["owner_before_hp"]] != first[columns["owner_after_hp"]];
                expected.push(
                    (1 + u64::from(
                        owner && damaged && (phase_offset == 2 || prefix.ends_with("after")),
                    ))
                    .to_string(),
                );
                expected.push(row[columns[&*format!("{effect_prefix}pk")]].to_owned());
                expected.push(row[columns[&*format!("{effect_prefix}teleport")]].to_owned());
                for effect in ["stun", "sleep", "teleport"] {
                    let until = if row[columns[&*format!("{effect_prefix}{effect}")]] == "true" {
                        clock(&format!("{effect_prefix}{effect}_started_ms"))
                            + clock(&format!("{effect_prefix}{effect}_duration_ms"))
                    } else {
                        0
                    };
                    expected.push(until.to_string());
                }
                expected.push(
                    if row[columns[&*format!("{effect_prefix}sleep")]] == "true" {
                        "101"
                    } else {
                        "0"
                    }
                    .to_owned(),
                );
                expected.extend(
                    ["prepare_qckk", "prepare_laser", "prepare_bomb"]
                        .map(|field| row[columns[&*format!("{effect_prefix}{field}")]].to_owned()),
                );
                matched &= death_status_actor_values(player) == expected;
            }
            if !matched {
                errors.push(format!(
                    "case {identity} phase {phase}: complete native state/RNG/event stream differs"
                ));
            }
            let mut values = vec![
                identity.to_string(),
                phase.to_owned(),
                clock("entered_ms").to_string(),
                clock("completed_ms").to_string(),
                replay_ms.to_string(),
                random_before,
                random_after,
                before_mob.hp.to_string(),
                after_mob.hp.to_string(),
                after_mob.max_hp.to_string(),
                before_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                after_ai.last_attack_at_ms.unwrap_or(0).to_string(),
                before_ai.mafuba_last_tick_ms.to_string(),
                after_ai.mafuba_last_tick_ms.to_string(),
                after_ai.fixed_attack_damage.to_string(),
                events,
            ];
            values.extend(death_status_actor_values(&before_owner));
            values.extend(death_status_actor_values(after_owner));
            values.extend(death_status_actor_values(&before_peer));
            values.extend(death_status_actor_values(after_peer));
            assert_eq!(values.len(), header.len());
            writeln!(&mut capture, "{}", values.join("\t")).unwrap();
            writeln!(&mut observations, "case {identity} {phase} replay {replay_ms}\ncomplete callback: {updates:#?}\nbefore mob/AI: {before_mob:#?} {before_ai:#?}\nafter mob/AI: {after_mob:#?} {after_ai:#?}\nbefore owner: {before_owner:#?}\nafter owner: {after_owner:#?}\nbefore peer: {before_peer:#?}\nafter peer: {after_peer:#?}").unwrap();
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_DEATH_STATUS_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory);
        fs::create_dir_all(directory).unwrap();
        fs::write(directory.join("native-world.tsv"), capture).unwrap();
        fs::write(directory.join("full-native-observations.txt"), observations).unwrap();
        fs::write(directory.join("native-errors.txt"), errors.join("\n")).unwrap();
    }
    assert!(
        errors.is_empty(),
        "{} complete native death status callbacks differ; first: {:?}",
        errors.len(),
        errors.first()
    );
}
