#[test]
fn fusion_appearance_runtime_sends_correct_outfit_to_owner_and_observer() {
    for (case, (fusion_type, gender, expected_parts)) in [
        (4, Gender::Earth, (380, 381, 382)),
        (4, Gender::Namek, (391, 392, 393)),
        (4, Gender::Saiyan, (380, 381, 382)),
        (6, Gender::Earth, (383, 384, 385)),
        (6, Gender::Namek, (391, 392, 393)),
        (6, Gender::Saiyan, (383, 384, 385)),
        (8, Gender::Earth, (870, 871, 872)),
        (8, Gender::Namek, (873, 874, 875)),
        (8, Gender::Saiyan, (867, 868, 869)),
    ]
    .into_iter()
    .enumerate()
    {
        let account_id = 91_000 + i64::try_from(case).unwrap();
        let (handler, session, running, worker) =
            active_test_runtime(AccountId(account_id), "fusionlook", |player| {
                player.gender = gender;
                player.map_id = MapId(0);
                player.power = 2_000_000;
                player.pet = Some(basic_pet_snapshot(i8::from(PetStatus::Follow)));
                player.equipment.push(ItemStack {
                    slot: 5,
                    template_id: ItemTemplateId(1371),
                    quantity: 1,
                    options: Vec::new(),
                    created_at_ms: 0,
                });
                if fusion_type != 4 {
                    player.inventory.push(ItemStack {
                        slot: 0,
                        template_id: ItemTemplateId(if fusion_type == 6 { 454 } else { 921 }),
                        quantity: 1,
                        options: Vec::new(),
                        created_at_ms: 0,
                    });
                }
            });
        let _runtime = PetProgressionRuntimeGuard {
            running,
            worker: Some(worker),
        };
        let observer = add_active_test_player(
            &handler,
            session,
            AccountId(account_id + 100),
            "fusionpeer",
            |player| player.pet = None,
        );
        let (_network, mut clients) = open_packet_clients(&handler, &[observer.id]);
        let request = if fusion_type == 4 {
            Message::new(-108, vec![4])
        } else {
            Message::new(-43, vec![0, 1, 0])
        };
        let responses = handler.handle(session, request);
        let player = handler.active_player(session.id).unwrap();
        assert_eq!(player.pet.as_ref().unwrap().fusion_type, fusion_type);
        let effect = nro_services::encode_fusion_effect(fusion_type, player.id);
        assert_eq!(
            responses
                .iter()
                .filter(|message| message.command == 125)
                .collect::<Vec<_>>(),
            vec![&effect]
        );

        let mut writer = MessageWriter::new();
        writer.write_u8(1);
        writer.write_i32(i32::try_from(player.id.0).unwrap());
        writer.write_i16(expected_parts.0);
        writer.write_i16(expected_parts.1);
        writer.write_i16(expected_parts.2);
        writer.write_u8(0);
        let expected = writer.into_message(-90);
        let owner_appearance = responses
            .iter()
            .find(|message| message.command == -90)
            .unwrap();
        assert_eq!(
            owner_appearance, &expected,
            "fusion={fusion_type} gender={gender:?}"
        );

        let mut observer_appearance = None;
        let mut observer_effects = Vec::new();
        let (stream, cipher) = &mut clients[0];
        for _ in 0..16 {
            let message = read_message(stream, cipher);
            if message.command == 125 {
                observer_effects.push(message.clone());
            }
            if message.command == -90 {
                observer_appearance = Some(message);
                break;
            }
        }
        assert_eq!(observer_appearance, Some(expected));
        assert_eq!(observer_effects, vec![effect]);
        assert_eq!(
            player
                .equipment
                .iter()
                .find(|item| item.slot == 5)
                .unwrap()
                .template_id,
            ItemTemplateId(1371)
        );
    }
}
