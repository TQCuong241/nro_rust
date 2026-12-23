include!("owner_linked_mob_death_packet_tests_v1.rs");

#[test]
fn linked_rope_phase_capture_encodes_every_separate_callback_delivery() {
    use std::{fmt::Write as _, fs};
    let Ok(directory) = std::env::var("NRO_OWNER_LINKED_MOB_ROPE_CAPTURE_DIR") else { return; };
    let directory = std::path::Path::new(&directory);
    let source = fs::read_to_string(directory.join("native-linked-phases.tsv")).unwrap();
    let mut capture = String::from("case\tphase\treplay_ms\towner_packets\tpeer_packets\toutside_packets\n");
    let mut observed = 0;
    for line in source.lines().skip(1) {
        let fields = line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 29);
        let mut updates = Vec::new();
        if !fields[28].is_empty() {
            for token in fields[28].split('|') {
                let (event, recipients) = token.split_once('@').unwrap();
                let values = event.split(',').collect::<Vec<_>>();
                assert_eq!(values.len(), 5);
                let zone = ZoneKey { map_id: MapId(values[1].parse().unwrap()), zone_id: ZoneId(values[2].parse().unwrap()) };
                let event = match values[0] {
                    "mob-remove" => WorldEvent::MobEffectRemoved { zone, mob_index: values[3].parse().unwrap(), effect_id: values[4].parse().unwrap() },
                    "player-remove" => WorldEvent::EffectRemoved { zone, player_id: PlayerId(values[3].parse().unwrap()), effect_id: values[4].parse().unwrap() },
                    other => panic!("Unencoded separate native callback event {other}"),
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
                let index = match recipient.0 { 101 => 0, 102 => 1, 103 => 2, other => panic!("Unexpected native callback recipient {other}") };
                streams[index].push(raw.clone());
            }
        }
        writeln!(&mut capture, "{}\t{}\t{}\t{}\t{}\t{}", fields[0], fields[1], fields[4], streams[0].join(","), streams[1].join(","), streams[2].join(",")).unwrap();
        observed += 1;
    }
    fs::write(directory.join("native-linked-phase-packets.tsv"), capture).unwrap();
    assert_eq!(observed, 128);
}
