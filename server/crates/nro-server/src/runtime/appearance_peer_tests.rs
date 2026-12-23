#[test]
fn player_appearance_peer_broadcast_matches_original_21024_steps() {
    let references = [
        ("actual", include_str!("../../testdata/hair_shop_actual_java.tsv")),
        ("cached", include_str!("../../testdata/hair_shop_cached_java.tsv")),
        ("appearance", include_str!("../../testdata/hair_shop_appearance_java.tsv")),
        ("aura", include_str!("../../testdata/hair_shop_aura_java.tsv")),
    ];
    let mut checked = 0;
    let mut mismatch_count = 0;
    let mut mismatches = Vec::new();
    for map in [0, 21] {
        let account = AccountId(22_000 + i64::from(map));
        let (handler, session, running, worker) = active_test_runtime(account, "appparity", |player| {
            player.map_id = MapId(map);
            player.pet = None;
        });
        let original_player = handler.active_player(session.id).unwrap();
        let mut peer = original_player.clone();
        peer.id = PlayerId(2);
        peer.account_id = AccountId(account.0 + 10_000);
        peer.name = "apppeer".to_owned();
        let peer_session = SessionContext { id: session.id + 1, peer_addr: "127.0.0.1:41000".parse().unwrap() };
        assert!(handler.activate_player(peer_session, peer));
        let original_peer = handler.active_player(peer_session.id).unwrap();
        let (network, mut clients) = open_packet_clients(&handler, &[session.id, peer_session.id]);
        for (profile, reference) in references {
            for row in reference.lines().skip(1) {
                let fields = row.split('\t').collect::<Vec<_>>();
                assert_eq!(fields.len(), 37);
                assert_eq!(fields[2], profile);
                if fields[3].parse::<i16>().unwrap() != map {
                    continue;
                }
                let version = fields[0].parse::<u16>().unwrap();
                let mut player = original_player.clone();
                player.gender = match fields[4] {
                    "0" => Gender::Earth,
                    "1" => Gender::Namek,
                    "2" => Gender::Saiyan,
                    _ => unreachable!(),
                };
                player.head = fields[25].parse().unwrap();
                player.power = fields[12].parse().unwrap();
                player.equipment_capacity = 11;
                player.equipment = hair_fixture_items(fields[32]);
                player.equipment_slot_created_at_ms = hair_fixture_timestamps(&player.equipment, 11);
                let fusion = fields[13].parse::<i8>().unwrap();
                player.pet = if fusion != 0 || fields[14] != "-1" {
                    let mut pet = basic_pet_snapshot(0);
                    pet.fusion_type = fusion;
                    pet.fusion_remaining_ms = if fusion == 0 { 0 } else { 60_000 };
                    pet.equipment_capacity = 11;
                    pet.equipment = hair_fixture_items(fields[33]);
                    pet.equipment_slot_created_at_ms = hair_fixture_timestamps(&pet.equipment, 11);
                    Some(pet)
                } else {
                    None
                };
                let before = player.clone();
                handler.broadcast_player_appearance(&player);
                let case = format!("appearance-{profile}-{}-{}", fields[1], fields[8]);
                let actual = hair_peer_packets(&handler, peer_session, &mut clients[1], &case, version);
                assert_eq!(player, before);
                if actual != fields[36] {
                    mismatch_count += 1;
                    if mismatches.len() < 4 {
                        mismatches.push(format!("profile={profile} case={} version={version} map={map} packets={actual} expected={}", fields[1], fields[36]));
                    }
                }
                checked += 1;
            }
        }
        assert_eq!(handler.active_player(session.id).unwrap(), original_player);
        assert_eq!(handler.active_player(peer_session.id).unwrap(), original_peer);
        assert_no_message(&mut clients[0]);
        assert_no_message(&mut clients[1]);
        handler.outbound.write().unwrap().clear();
        drop(clients);
        drop(network);
        running.store(false, Ordering::Release);
        worker.join().unwrap();
    }
    assert_eq!(checked, 21024);
    assert_eq!(mismatch_count, 0, "checked={checked} mismatches={mismatch_count}\n{}", mismatches.join("\n"));
    println!("APPEARANCE_PEER_JAVA checked={checked} mismatches={mismatch_count}");
}
