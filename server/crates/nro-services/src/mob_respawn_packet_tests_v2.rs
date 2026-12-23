#[test]
fn mob_respawn_capture_encodes_entire_native_recipient_streams() {
    use std::{fmt::Write as _, fs};
    let Ok(directory) = std::env::var("NRO_MOB_RESPAWN_CAPTURE_DIR") else { return; };
    let source = fs::read_to_string(std::path::Path::new(&directory).join("native-world.tsv")).unwrap();
    let mut capture = String::from("case\treplay_ms\towner_packets\tpeer_packets\toutside_packets\n");
    for line in source.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 9);
        let mut updates = Vec::new();
        if !fields[8].is_empty() {
            for token in fields[8].split('|') {
                let (event, recipients) = token.split_once('@').unwrap();
                let values = event.split(',').collect::<Vec<_>>();
                let zone = ZoneKey { map_id: MapId(values[1].parse().unwrap()), zone_id: ZoneId(values[2].parse().unwrap()) };
                let event = match values[0] {
                    "respawn" => { assert_eq!(values.len(), 7); WorldEvent::MobRespawned {
                        zone, mob_index: values[3].parse().unwrap(), template_id: MobTemplateId(values[4].parse().unwrap()),
                        elite_level: values[5].parse().unwrap(), hp: values[6].parse().unwrap(),
                    } },
                    "remove" => { assert_eq!(values.len(), 5); WorldEvent::MobEffectRemoved {
                        zone, mob_index: values[3].parse().unwrap(), effect_id: values[4].parse().unwrap(),
                    } },
                    other => panic!("Unexpected native event {other}"),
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
                let index = match recipient.0 { 101 => 0, 102 => 1, 103 => 2, other => panic!("Unexpected recipient {other}") };
                streams[index].push(raw.clone());
            }
        }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}", fields[0], fields[1], streams[0].join(","), streams[1].join(","), streams[2].join(",")).unwrap();
    }
    fs::write(std::path::Path::new(&directory).join("native-packets.tsv"), capture).unwrap();
}
