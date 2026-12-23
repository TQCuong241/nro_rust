use super::*;
use nro_domain::{AccountId, Gender, ItemStack};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use std::path::Path;

fn fixture(quantity: i64) -> (GameCatalog, PlayerSnapshot) {
    let mut catalog = GameCatalog::from_nosql_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb"),
    )
    .unwrap();
    catalog.radars.get_mut(&828).unwrap().max = 2;
    let repository = MemoryPlayerRepository::new();
    repository
        .create(&NewPlayer {
            account_id: AccountId(1),
            name: "radartest".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(828),
        quantity,
        options: Vec::new(),
        created_at_ms: 0,
    });
    (catalog, player)
}

#[test]
fn radar_all_eighteen_cards_collect_upgrade_activate_and_persist() {
    let (catalog, original) = fixture(1);
    assert_eq!(catalog.radars.len(), 18);
    for template in catalog.radars.values() {
        let mut player = original.clone();
        let card_id = ItemTemplateId(template.id as i16);
        let fragment_id = radar_fragment_template_id(card_id);
        assert_eq!(catalog.items[&fragment_id].item_type, 33);
        let fragments = u8::try_from(template.max).unwrap();
        player.inventory[0].template_id = fragment_id;
        player.inventory[0].quantity = 2 * i64::from(fragments) + 1;
        for used in 1..=2 * u16::from(fragments) {
            assert_eq!(
                collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000)
                    .unwrap(),
                card_id,
            );
            let card = &player.radar_cards[0];
            assert_eq!(card.level, (used / u16::from(fragments)) as u8);
            assert_eq!(card.amount, (used % u16::from(fragments)) as u8);
        }
        let completed = player.clone();
        assert!(
            collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).is_err()
        );
        assert_eq!(player, completed);
        toggle_radar_card(&catalog, &mut player, card_id.0, 1_000).unwrap();
        assert!(player.radar_cards[0].active);
        assert_eq!(
            nro_persistence::decode_radar_cards(&nro_persistence::encode_radar_cards(&player))
                .unwrap(),
            player.radar_cards,
        );
        if template.aura_id >= 0 {
            assert_eq!(
                crate::player_packets::player_aura(&catalog, &player),
                template.aura_id
            );
        }
        toggle_radar_card(&catalog, &mut player, card_id.0, 1_000).unwrap();
        assert!(!player.radar_cards[0].active);
    }
}

#[test]
fn radar_namec_fragments_preserve_the_existing_pet_and_saved_card_identity() {
    let (catalog, mut player) = fixture(2);
    assert_eq!(catalog.items[&NAMEC_RADAR_CARD_ID].item_type, 11);
    player.inventory[0].template_id = NAMEC_RADAR_CARD_ID;
    let before = player.clone();
    assert!(collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).is_err());
    assert_eq!(player, before);
    player.inventory[0].template_id = NAMEC_RADAR_FRAGMENT_ID;
    assert_eq!(
        collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap(),
        NAMEC_RADAR_CARD_ID,
    );
    let mut restored = player.clone();
    restored.radar_cards =
        nro_persistence::decode_radar_cards(&nro_persistence::encode_radar_cards(&player)).unwrap();
    refresh_radar_templates(&catalog, &mut restored).unwrap();
    toggle_radar_card(&catalog, &mut restored, NAMEC_RADAR_CARD_ID.0, 1_000).unwrap();
    assert_eq!(restored.radar_cards[0].template_id, NAMEC_RADAR_CARD_ID);
    assert_eq!(restored.radar_cards[0].amount, 1);
    let packets = encode_radar_card_updates(&restored.radar_cards[0]);
    let mut reader = packets[0].reader();
    assert_eq!(reader.read_u8().unwrap(), 1);
    assert_eq!(reader.read_i16().unwrap(), NAMEC_RADAR_CARD_ID.0);
}

#[test]
fn radar_namec_reward_stacks_and_rejects_a_full_bag_without_changes() {
    let (catalog, mut player) = fixture(1);
    player.inventory_capacity = 1;
    player.inventory_slot_created_at_ms.resize(1, 0);
    let before = player.clone();
    assert!(grant_namec_radar_fragment(&catalog, &mut player, 1_000).is_err());
    assert_eq!(player, before);
    player.inventory.clear();
    grant_namec_radar_fragment(&catalog, &mut player, 1_000).unwrap();
    grant_namec_radar_fragment(&catalog, &mut player, 1_000).unwrap();
    assert_eq!(player.inventory.len(), 1);
    assert_eq!(player.inventory[0].template_id, NAMEC_RADAR_FRAGMENT_ID);
    assert_eq!(player.inventory[0].quantity, 2);
    assert!(player.radar_cards.is_empty());
}

#[test]
fn radar_collect_upgrade_and_max_level_rejection_are_atomic() {
    let (catalog, mut player) = fixture(5);
    for expected in [(0, 1), (1, 0), (1, 1), (2, 0)] {
        collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
        assert_eq!(
            (player.radar_cards[0].level, player.radar_cards[0].amount),
            expected
        );
    }
    assert_eq!(player.inventory[0].quantity, 1);
    let previous = player.clone();
    assert!(collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).is_err());
    assert_eq!(player, previous);
}

#[test]
fn radar_active_bonuses_recompute_upgrade_and_restore_without_stacking() {
    let (catalog, mut player) = fixture(4);
    player.base_hp = 100;
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    let baseline = player.derived_stats_at(1_000).max_hp;
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    assert_eq!(player.derived_stats_at(1_000).max_hp, baseline + 1_000);
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    assert_eq!(player.derived_stats_at(1_000).max_hp, baseline + 2_000);
    for _ in 0..3 {
        player.refresh_derived_vitals_at(1_000);
        assert_eq!(player.derived_stats_at(1_000).max_hp, baseline + 2_000);
    }
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    assert_eq!(player.derived_stats_at(1_000).max_hp, baseline);
}

#[test]
fn radar_requires_owned_card_and_only_one_active_card() {
    let (catalog, mut player) = fixture(1);
    assert!(toggle_radar_card(&catalog, &mut player, 828, 1_000).is_err());
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    player.inventory.push(ItemStack {
        slot: 0,
        template_id: ItemTemplateId(829),
        quantity: 1,
        options: Vec::new(),
        created_at_ms: 0,
    });
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    let previous = player.clone();
    assert!(toggle_radar_card(&catalog, &mut player, 829, 1_000).is_err());
    assert_eq!(player, previous);
}

#[test]
fn radar_completed_active_card_unlocks_aura_and_disable_restores_it() {
    let (catalog, mut player) = fixture(4);
    for _ in 0..4 {
        collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    }
    assert_eq!(crate::player_packets::player_aura(&catalog, &player), -1);
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    assert_eq!(crate::player_packets::player_aura(&catalog, &player), 1);
    let aura = crate::encode_player_aura(&catalog, &player);
    let mut reader = MessageReader::new(&aura.payload);
    assert_eq!(reader.read_u8().unwrap(), 4);
    assert_eq!(reader.read_i32().unwrap(), player.id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), 1);
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    assert_eq!(crate::player_packets::player_aura(&catalog, &player), -1);
}

#[test]
fn radar_packet_decoder_checks_action_id_and_payload_length() {
    assert_eq!(
        crate::decode_request(Message::new(127, vec![0])).unwrap(),
        ClientRequest::Radar { card_id: None }
    );
    assert_eq!(
        crate::decode_request(Message::new(127, vec![1, 3, 60])).unwrap(),
        ClientRequest::Radar { card_id: Some(828) }
    );
    for payload in [
        vec![],
        vec![1],
        vec![1, 255, 255],
        vec![2],
        vec![0, 1],
        vec![1, 3, 60, 0],
    ] {
        assert!(crate::decode_request(Message::new(127, payload)).is_err());
    }
}

#[test]
fn radar_collection_packet_has_every_template_in_stable_order() {
    let (catalog, player) = fixture(1);
    let message = encode_radar_collection(&catalog, &player).unwrap();
    let mut reader = MessageReader::new(&message.payload);
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i16().unwrap() as usize, catalog.radars.len());
    let mut previous = -1;
    for _ in 0..catalog.radars.len() {
        let id = reader.read_i16().unwrap();
        assert!(id > previous);
        previous = id;
        reader.read_i16().unwrap();
        reader.read_i8().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert!((1..=127).contains(&reader.read_u8().unwrap()));
        let kind = reader.read_u8().unwrap();
        for _ in 0..if kind == 0 { 1 } else { 4 } {
            reader.read_i16().unwrap();
        }
        reader.read_utf().unwrap();
        reader.read_utf().unwrap();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        let option_count = reader.read_u8().unwrap();
        for _ in 0..option_count {
            reader.read_u8().unwrap();
            reader.read_i16().unwrap();
            reader.read_u8().unwrap();
        }
    }
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn radar_json_roundtrip_preserves_levels_bonuses_and_activation() {
    let (catalog, mut player) = fixture(1);
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
    let encoded = nro_persistence::encode_radar_cards(&player);
    assert_eq!(
        nro_persistence::decode_radar_cards(&encoded).unwrap(),
        player.radar_cards
    );
    assert!(nro_persistence::encode_player_document(&player).contains("\"radar_cards\":"));
}

#[test]
fn radar_collection_survives_disk_and_journal_cold_reload() {
    use nro_persistence::{MongoDbConfig, MongoDbRepository};
    for journal in [false, true] {
        let directory = std::env::temp_dir().join(format!(
            "nro-radar-reload-{}-{}-{journal}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("accounts.json"),
            "{\"_id\":1,\"username\":\"radartest\",\"password\":\"test\"}\n",
        )
        .unwrap();
        std::fs::write(directory.join("players.json"), "").unwrap();
        let config = MongoDbConfig {
            use_change_journal: journal,
            ..MongoDbConfig::default()
        };
        let repository = MongoDbRepository::from_data_dir(&directory, config.clone()).unwrap();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "radartest".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let (catalog, _) = fixture(1);
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.inventory.push(ItemStack {
            slot: 0,
            template_id: ItemTemplateId(828),
            quantity: 4,
            options: Vec::new(),
            created_at_ms: 0,
        });
        for _ in 0..4 {
            collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
        }
        toggle_radar_card(&catalog, &mut player, 828, 1_000).unwrap();
        player.version = repository.save(&player, player.version).unwrap();
        drop(repository);
        let reopened = MongoDbRepository::from_data_dir(&directory, config).unwrap();
        let mut loaded = reopened.load_by_account(AccountId(1)).unwrap().unwrap();
        refresh_radar_templates(&catalog, &mut loaded).unwrap();
        loaded.refresh_derived_vitals_at(1_000);
        assert_eq!(loaded.radar_cards, player.radar_cards, "journal={journal}");
        assert!(
            loaded
                .inventory
                .iter()
                .all(|item| item.template_id != ItemTemplateId(828))
        );
        assert_eq!(
            loaded.derived_stats_at(1_000).max_hp,
            player.derived_stats_at(1_000).max_hp
        );
        assert_eq!(crate::player_packets::player_aura(&catalog, &loaded), 1);
        toggle_radar_card(&catalog, &mut loaded, 828, 1_000).unwrap();
        loaded.version = reopened.save(&loaded, loaded.version).unwrap();
        drop(reopened);
        let reopened =
            MongoDbRepository::from_data_dir(&directory, MongoDbConfig::default()).unwrap();
        assert!(
            !reopened
                .load_by_account(AccountId(1))
                .unwrap()
                .unwrap()
                .radar_cards[0]
                .active
        );
        drop(reopened);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}

#[test]
fn radar_template_refresh_rejects_invalid_collection_without_partial_changes() {
    let (catalog, mut player) = fixture(2);
    collect_radar_card(&catalog, &mut player, BagItemSelection::Slot(0), 1_000).unwrap();
    let mut duplicate = player.radar_cards[0].clone();
    duplicate.options.clear();
    player.radar_cards.push(duplicate);
    let before = player.clone();
    assert!(refresh_radar_templates(&catalog, &mut player).is_err());
    assert_eq!(player, before);
}
