#[test]
fn mob_attack_boundary_capture_encodes_every_complete_native_candidate_delivery() {
    use std::{fmt::Write as _, fs};
    let Ok(directory) = std::env::var("NRO_MOB_ATTACK_CAPTURE_DIR") else { return; };
    let directory = std::path::Path::new(&directory);
    let source = fs::read_to_string(directory.join("native-attack-boundary.tsv")).unwrap();
    let columns = source.lines().next().unwrap().split('\t').enumerate()
        .map(|(index, name)| (name, index)).collect::<std::collections::HashMap<_, _>>();
    assert_eq!(columns.len(), 57);
    let mut capture = String::from("case\treplay_ms\towner_packets\tpeer_packets\toutside_packets\n");
    let mut observed = 0;
    for line in source.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), columns.len());
        let mut updates = Vec::new();
        if !fields[columns["events"]].is_empty() {
            for token in fields[columns["events"]].split('|') {
                let (event, recipients) = token.split_once('@').unwrap();
                let values = event.split(',').collect::<Vec<_>>();
                assert_eq!(values.len(), 14);
                assert_eq!(values[0], "player-damage");
                let event = WorldEvent::PlayerDamaged {
                    zone: ZoneKey { map_id: MapId(values[1].parse().unwrap()), zone_id: ZoneId(values[2].parse().unwrap()) },
                    source_mob_index: if values[3] == "none" { None } else { Some(values[3].parse().unwrap()) },
                    target_id: PlayerId(values[4].parse().unwrap()), damage: values[5].parse().unwrap(), hp_remaining: values[6].parse().unwrap(),
                    critical: values[7].parse().unwrap(), died: values[8].parse().unwrap(), combat_version: values[9].parse().unwrap(), session_id: values[10].parse().unwrap(),
                    attacker_id: if values[11] == "none" { None } else { Some(PlayerId(values[11].parse().unwrap())) },
                    skill_id: if values[12] == "none" { None } else { Some(values[12].parse().unwrap()) },
                    attacker_mp: if values[13] == "none" { None } else { Some(values[13].parse().unwrap()) },
                };
                updates.push(WorldUpdate { event, recipients: recipients.split(',').map(|id| PlayerId(id.parse().unwrap())).collect() });
            }
        }
        let packets = encode_targeted_world_response(&WorldResponse { updates, ..WorldResponse::default() }).unwrap();
        let mut streams = [Vec::new(), Vec::new(), Vec::new()];
        for packet in packets {
            let mut raw = format!("{}:", packet.message.command);
            for byte in packet.message.payload.iter() { write!(&mut raw, "{byte:02x}").unwrap(); }
            for recipient in packet.recipients {
                let index = match recipient.0 { 101 => 0, 102 => 1, 103 => 2, other => panic!("Unexpected complete boundary recipient {other}") };
                streams[index].push(raw.clone());
            }
        }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}", fields[columns["case"]], fields[columns["replay_ms"]],
            streams[0].join(","), streams[1].join(","), streams[2].join(",")).unwrap();
        observed += 1;
    }
    fs::write(directory.join("native-attack-boundary-packets.tsv"), capture).unwrap();
    assert_eq!(observed, 74);
}
