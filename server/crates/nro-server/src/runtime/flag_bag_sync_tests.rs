fn flag_bag_sync_case(
    client_ready: bool,
    accessory_id: Option<i16>,
    platform: &str,
) -> (PlayerSnapshot, Vec<Message>) {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(97_001), "flagsync", |player| {
            player.clan_id = None;
            player.map_id = MapId(0);
            player.pet = None;
            player.equipment.retain(|item| item.slot != 8);
            if let Some(template_id) = accessory_id {
                player.equipment.push(ItemStack {
                    slot: 8,
                    template_id: ItemTemplateId(template_id),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 0,
                });
            }
        });
    handler.client_profiles.lock().unwrap().insert(
        session.id,
        ClientProfile {
            client_type: 4,
            zoom_level: 1,
            is_gprs: false,
            width: 1280,
            height: 720,
            is_qwerty: true,
            is_touch: false,
            platform: platform.to_owned(),
        },
    );
    let player = handler.active_player(session.id).unwrap();
    let messages = if client_ready {
        handler.handle(session, Message::new(-28, vec![13]))
    } else {
        handler.map_arrival_messages(session, &player)
    };
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    (*player, messages)
}

fn assert_flag_bag_sync(player: &PlayerSnapshot, messages: &[Message], part: i16) {
    assert_eq!(player.clan_id, None);
    let expected = encode_flag_bag_value(player.id, part);
    let flags = messages
        .iter()
        .filter(|message| message.command == -64)
        .collect::<Vec<_>>();
    assert_eq!(flags, [&expected]);
    let appearance_index = messages
        .iter()
        .position(|message| message.command == -90)
        .unwrap();
    let flag_index = messages
        .iter()
        .position(|message| message == &expected)
        .unwrap();
    assert!(appearance_index < flag_index);
}

#[test]
fn flag_bag_sync_client_ready_clears_stale_flag_without_clan_or_accessory() {
    let (player, messages) = flag_bag_sync_case(true, None, "PC|2.3.1");
    assert!(player.equipment.iter().all(|item| item.slot != 8));
    assert!(messages.contains(&nro_services::encode_no_clan()));
    assert_flag_bag_sync(&player, &messages, -1);
}

#[test]
fn flag_bag_sync_client_ready_preserves_accessories_without_a_clan() {
    for (platform, part) in [("PC|2.2.7", 83), ("PC|2.2.8", 205), ("PC|2.3.1", 205)] {
        let (player, messages) = flag_bag_sync_case(true, Some(1109), platform);
        assert!(player.equipment.iter().any(|item| item.slot == 8));
        assert_flag_bag_sync(&player, &messages, part);
    }
}

#[test]
fn flag_bag_sync_map_arrival_clears_stale_flag_without_clan_or_accessory() {
    let (player, messages) = flag_bag_sync_case(false, None, "PC|2.3.1");
    assert_flag_bag_sync(&player, &messages, -1);
}

#[test]
fn flag_bag_sync_map_arrival_preserves_accessories_without_a_clan() {
    for (platform, part) in [("PC|2.2.7", 83), ("PC|2.2.8", 205), ("PC|2.3.1", 205)] {
        let (player, messages) = flag_bag_sync_case(false, Some(1109), platform);
        assert_flag_bag_sync(&player, &messages, part);
    }
}
