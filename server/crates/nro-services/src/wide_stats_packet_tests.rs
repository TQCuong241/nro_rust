#[test]
fn wide_stats_player_packet_preserves_all_large_base_and_derived_stats() {
    let mut player = player();
    player.equipment.clear();
    player.base_hp = 5_000_000_000;
    player.base_mp = 6_000_000_000;
    player.base_damage = 3_000_000_000;
    player.base_defense = 3_000_000_000;
    player.hp = 4_000_000_000;
    player.mp = 5_000_000_000;
    player.potential = 8_000_000_000;
    let stats = player.derived_stats();
    let legacy = encode_player_stats(&player);
    assert_eq!(legacy.payload.len(), 56);
    assert_eq!(legacy.reader().read_i32().unwrap(), i32::MAX);
    let wide = legacy.with_wide_stats();
    assert_eq!(wide.payload.len(), 96);
    let mut reader = wide.reader();
    for expected in [
        player.base_hp,
        player.base_mp,
        player.base_damage,
        stats.max_hp,
        stats.max_mp,
        player.hp,
        player.mp,
    ] {
        assert_eq!(reader.read_i64().unwrap(), expected);
    }
    for expected in [5, 20, 20, 1] {
        assert_eq!(reader.read_u8().unwrap(), expected);
    }
    assert_eq!(reader.read_i64().unwrap(), stats.attack);
    assert_eq!(reader.read_i64().unwrap(), stats.defense);
    reader.read_i8().unwrap();
    assert_eq!(reader.read_i64().unwrap(), player.potential);
    assert_eq!(reader.read_i16().unwrap(), 100);
    assert_eq!(reader.read_i64().unwrap(), player.base_defense);
    reader.read_i8().unwrap();
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn wide_stats_player_vital_updates_and_presence_keep_full_hp_ki() {
    let mut player = player();
    player.hp = 5_000_000_000;
    player.max_hp = 6_000_000_000;
    player.mp = 7_000_000_000;
    for (message, subcommand, expected) in [
        (encode_player_hp(&player), 5, player.hp),
        (encode_player_mp(&player), 6, player.mp),
    ] {
        let wide = message.with_wide_stats();
        let mut reader = wide.reader();
        assert_eq!(reader.read_u8().unwrap(), subcommand);
        assert_eq!(reader.read_i64().unwrap(), expected);
        assert_eq!(reader.remaining(), 0);
    }
    let presence = encode_player_presence(&GameCatalog::default(), &player, 248)
        .unwrap()
        .with_wide_stats();
    let mut reader = presence.reader();
    assert_eq!(reader.read_i32().unwrap(), 45);
    reader.read_i32().unwrap();
    for _ in 0..5 {
        reader.read_u8().unwrap();
    }
    reader.read_i16().unwrap();
    assert_eq!(reader.read_utf().unwrap(), player.name);
    assert_eq!(reader.read_i64().unwrap(), player.hp);
    assert_eq!(reader.read_i64().unwrap(), player.max_hp);
}

#[test]
fn wide_stats_pet_base_and_detail_packets_preserve_hp_ki_attack_and_defense() {
    let mut pet = packet_pet();
    pet.equipment.clear();
    pet.skills.clear();
    pet.equipment_capacity = 0;
    pet.base_hp = 5_000_000_000;
    pet.base_mp = 6_000_000_000;
    pet.base_damage = 3_000_000_000;
    pet.base_defense = 4_000_000_000;
    pet.hp = 4_000_000_000;
    pet.mp = 5_000_000_000;
    pet.power = 9_000_000_000;
    pet.potential = 8_000_000_000;
    let stats = pet.derived_stats();
    let base = encode_pet_base_stats(&pet).with_wide_stats();
    let mut reader = base.reader();
    for expected in [pet.base_hp, pet.base_mp, pet.base_damage, pet.base_defense] {
        assert_eq!(reader.read_i64().unwrap(), expected);
    }
    assert_eq!(reader.read_i32().unwrap(), pet.base_critical);
    assert_eq!(reader.remaining(), 0);
    let detail = encode_pet_detail(&GameCatalog::default(), &pet, 248)
        .unwrap()
        .with_wide_stats();
    let mut reader = detail.reader();
    assert_eq!(reader.read_u8().unwrap(), 2);
    reader.read_i16().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 0);
    for expected in [pet.hp, stats.max_hp, pet.mp, stats.max_mp, stats.attack] {
        assert_eq!(reader.read_i64().unwrap(), expected);
    }
    reader.read_utf().unwrap();
    reader.read_utf().unwrap();
    assert_eq!(reader.read_i64().unwrap(), pet.power);
    assert_eq!(reader.read_i64().unwrap(), pet.potential);
    reader.read_i8().unwrap();
    reader.read_i16().unwrap();
    reader.read_i16().unwrap();
    reader.read_i8().unwrap();
    assert_eq!(reader.read_i64().unwrap(), stats.defense);
    assert_eq!(reader.read_u8().unwrap(), 4);
}

#[test]
fn wide_stats_mob_damage_packets_keep_signed_64_bit_values() {
    use nro_world::{WorldEvent, WorldUpdate, ZoneKey};
    let zone = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    for event in [
        WorldEvent::MobDamageReflected {
            zone,
            mob_index: 1,
            damage: 4_000_000_000,
            hp_remaining: 5_000_000_000,
        },
        WorldEvent::MobDamageReflected {
            zone,
            mob_index: 1,
            hp_remaining: 5_000_000_000,
            damage: -4_000_000_000,
        },
    ] {
        let packets = crate::world_packets::encode_targeted_world_update(&WorldUpdate {
            recipients: vec![PlayerId(45)],
            event,
        })
        .unwrap();
        let message = packets[0].message.clone().with_wide_stats();
        assert_eq!(message.command, -9);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i64().unwrap(), 5_000_000_000);
        assert_eq!(reader.read_i64().unwrap().abs(), 4_000_000_000);
        reader.read_bool().unwrap();
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn wide_stats_capability_is_explicit_not_guessed_from_client_version() {
    let mut profile = crate::ClientProfile {
        client_type: 4,
        zoom_level: 4,
        is_gprs: false,
        width: 800,
        height: 600,
        is_qwerty: true,
        is_touch: false,
        platform: "desktop|2.4.8".to_owned(),
    };
    assert!(!profile.supports_wide_stats());
    profile.platform.push_str("|stats64");
    assert!(profile.supports_wide_stats());
    assert_eq!(profile.version_code(), 248);
    for platform in [
        "stats64|2.4.8",
        "desktop|stats64",
        "desktop|2.4.8|not-stats64",
        "desktop|2.4.8|stats640",
    ] {
        profile.platform = platform.to_owned();
        assert!(!profile.supports_wide_stats());
    }
}
