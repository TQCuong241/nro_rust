mod mob_death_status_packet_fixture_v2 {
    use nro_domain::{CombatStats, MapId, MobTemplateId, PlayerId, Position, SkillTemplateId, ZoneId};
    use nro_world::{MobState, World, WorldCommand, WorldPlayer, Zone, ZoneKey};
    include!("../../nro-world/testdata/mob_death_status_fixture_v2.rs");

    pub(super) fn build(first: &[&str], columns: &std::collections::HashMap<&str, usize>) -> (World, String) {
        death_status_v2_world_from_original(first, columns)
    }
}

#[test]
fn mob_death_status_v2_callbacks_encode_every_original_death_and_damage_delivery() {
    use std::{fmt::Write as _, fs, time::Duration};
    let source = include_str!("../../nro-world/testdata/mob_death_status_v2_java.tsv");
    let columns = source.lines().next().unwrap().split('\t').enumerate()
        .map(|(index, name)| (name, index)).collect::<std::collections::HashMap<_, _>>();
    let rows = source.lines().skip(1).map(|line| line.split('\t').collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(columns.len(), 248);
    assert_eq!(rows.len(), 3072);
    assert!(rows.iter().all(|row| row.len() == 248));
    let mut capture = String::from("case\tphase\treplay_ms\towner_packets\tpeer_packets\toutside_packets\tupdates\n");
    let mut observations = String::new();
    let mut errors = Vec::new();
    let mut observed = 0;
    for identity in 0..1024 {
        let first = &rows[identity * 3 + 1];
        let (mut world, setup) = mob_death_status_packet_fixture_v2::build(first, &columns);
        writeln!(&mut observations, "case {identity} complete setup:\n{setup}").unwrap();
        let mut previous_ms = 0;
        for phase_offset in 1..=2 {
            let row = &rows[identity * 3 + phase_offset];
            let phase = row[columns["phase"]];
            let replay_ms = row[columns[if row[columns["before_last_attack_ms"]] != row[columns["after_last_attack_ms"]] { "after_last_attack_ms" } else { "completed_ms" }]].parse::<u64>().unwrap();
            let updates = world.advance_time(Duration::from_millis(replay_ms - previous_ms));
            previous_ms = replay_ms;
            let response = WorldResponse { updates, ..WorldResponse::default() };
            let packets = encode_targeted_world_response(&response).unwrap();
            let mut streams = [Vec::new(), Vec::new(), Vec::new()];
            for packet in &packets {
                let mut raw = format!("{}:", packet.message.command);
                for byte in packet.message.payload.iter() { write!(&mut raw, "{byte:02x}").unwrap(); }
                for recipient in &packet.recipients {
                    let index = match recipient.0 { 101 => 0, 102 => 1, 103 => 2, other => panic!("Unexpected complete callback recipient {other}") };
                    streams[index].push(raw.clone());
                }
            }
            let streams = streams.map(|stream| stream.join(","));
            for (index, field) in ["owner_packets", "peer_packets", "outside_packets"].iter().enumerate() {
                if streams[index] != row[columns[field]] {
                    errors.push(format!("case {identity} {phase} {field}: actual={} original={}", streams[index], row[columns[field]]));
                }
            }
            writeln!(&mut capture, "{identity}\t{phase}\t{replay_ms}\t{}\t{}\t{}\t{:?}", streams[0], streams[1], streams[2], response.updates).unwrap();
            writeln!(&mut observations, "case {identity} {phase} complete callback: {response:#?}\ncomplete targeted packets: {packets:#?}").unwrap();
            observed += 1;
        }
    }
    if let Ok(directory) = std::env::var("NRO_MOB_DEATH_STATUS_CAPTURE_DIR") {
        let directory = std::path::Path::new(&directory); fs::create_dir_all(directory).unwrap();
        fs::write(directory.join("native-packets.tsv"), capture).unwrap();
        fs::write(directory.join("full-native-packet-observations.txt"), observations).unwrap();
        fs::write(directory.join("native-packet-errors.txt"), errors.join("\n")).unwrap();
    }
    assert_eq!(observed, 2048);
    assert!(errors.is_empty(), "{} complete recipient streams differ; first: {:?}", errors.len(), errors.first());
}
