#[test]
fn charging_chat_and_stop_encoders_match_all_original_public_packet_payloads() {
    use std::fmt::Write as _;

    let states = include_str!("../testdata/charging_sequence_java.tsv");
    let packets = include_str!("../testdata/charging_sequence_packets_java.tsv");
    let names = states
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .collect::<Vec<_>>();
    let column = |name: &str| names.iter().position(|value| *value == name).unwrap();
    let owner_chat = column("owner_chat");
    let owner_chats = column("owner_chats");
    let owner_stops = column("owner_stops");
    let peer_chat = column("peer_chat");
    let peer_chats = column("peer_chats");
    let peer_stops = column("peer_stops");
    let wire = |message: nro_protocol::Message| {
        let mut bytes = String::new();
        for value in message.payload.iter() {
            write!(&mut bytes, "{value:02x}").unwrap();
        }
        format!("{}:{bytes}", message.command)
    };
    let mut checked = 0;
    let mut chat_deliveries = 0;
    let mut stop_deliveries = 0;
    let mut raw_deliveries = 0;
    let mut comparisons = 0;
    let mut mismatches = 0;
    let mut samples = Vec::new();
    for (state_line, packet_line) in states.lines().skip(1).zip(packets.lines().skip(1)) {
        let fields = state_line.split('\t').collect::<Vec<_>>();
        let raw = packet_line.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 34);
        assert_eq!(raw.len(), 5);
        assert_eq!(&fields[..3], &raw[..3]);
        assert_eq!(fields[0].parse::<usize>().unwrap(), checked);
        for (packet_column, chat_column, chats_column, stops_column) in [
            (3, owner_chat, owner_chats, owner_stops),
            (4, peer_chat, peer_chats, peer_stops),
        ] {
            let all_packets = raw[packet_column]
                .split(',')
                .filter(|packet| !packet.is_empty())
                .collect::<Vec<_>>();
            raw_deliveries += all_packets.len();
            let expected = all_packets
                .into_iter()
                .filter(|packet| packet.starts_with("44:") || *packet == "-45:0300000065ffff")
                .collect::<Vec<_>>();
            let mut actual = Vec::new();
            if !fields[chat_column].is_empty() {
                for text in fields[chat_column].split(';') {
                    actual.push(wire(
                        crate::encode_zone_chat(nro_domain::PlayerId(101), text).unwrap(),
                    ));
                    chat_deliveries += 1;
                }
            }
            assert_eq!(actual.len(), fields[chats_column].parse::<usize>().unwrap());
            let stop_count = fields[stops_column].parse::<usize>().unwrap();
            for _ in 0..stop_count {
                actual.push(wire(crate::encode_stop_charge(nro_domain::PlayerId(101))));
            }
            stop_deliveries += stop_count;
            comparisons += 1;
            if actual != expected {
                mismatches += 1;
                if samples.len() < 12 {
                    samples.push(format!(
                        "case={} recipient={} actual={actual:?} original={expected:?}",
                        fields[0],
                        packet_column - 3
                    ));
                }
            }
        }
        checked += 1;
    }
    assert_eq!(states.lines().skip(1).count(), checked);
    assert_eq!(packets.lines().skip(1).count(), checked);
    assert_eq!(checked, 4032);
    assert_eq!(comparisons, 8064);
    assert!(chat_deliveries > 0);
    assert!(stop_deliveries > 0);
    eprintln!(
        "CHARGING_PUBLIC_PACKET_NATIVE rows={checked} recipient_comparisons={comparisons} raw_deliveries={raw_deliveries} chat_deliveries={chat_deliveries} stop_deliveries={stop_deliveries} mismatches={mismatches}"
    );
    assert_eq!(mismatches, 0, "{}", samples.join("\n"));
}
