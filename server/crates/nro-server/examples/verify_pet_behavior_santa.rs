use nro_database::{MongoConfig, MongoDatabase};
use nro_domain::{AccountId, MapId, NpcTemplateId};
use nro_persistence::{MongoDbConfig, MongoDbRepository, PlayerRepository};
use nro_services::{
    MobProgressionModifiers, MobProgressionSource, apply_pet_mob_progression, encode_map_info,
    java_npc_visible_to_player,
};
use nro_world::PetEquipmentEffects;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database_name = "nro_test_pet_behavior_20261024";
    let uri = "mongodb://127.0.0.1:27018/?replicaSet=nro-rs";
    let database = MongoDatabase::connect(&MongoConfig {
        uri: uri.to_owned(),
        database: database_name.to_owned(),
        ..MongoConfig::default()
    })?;
    let catalog = nro_data::GameCatalog::from_mongodb(&database)?;
    let repository_config = MongoDbConfig {
        connection_uri: uri.to_owned(),
        database_name: database_name.to_owned(),
        use_change_journal: false,
    };
    let repository = MongoDbRepository::connect(repository_config.clone())?;
    let original = repository
        .load_by_account(AccountId(692))?
        .ok_or("copied player is missing")?;
    let original_pet = original.pet.as_ref().ok_or("copied disciple is missing")?;
    let original_equipment = original_pet.equipment.clone();
    let original_skills = original_pet.skills.clone();
    let effects = PetEquipmentEffects::from_equipment(&original_equipment);
    assert_eq!(effects.hp_leech_percent, 20);
    assert_eq!(effects.mp_leech_percent, 16);
    assert!(
        original_equipment
            .iter()
            .flat_map(|item| &item.options)
            .any(|option| option.option_id == 101 && option.param == 116)
    );

    let mut santa_packets = Vec::new();
    for map_id in [0, 5, 7, 13, 14, 20] {
        let mut player = original.clone();
        player.map_id = MapId(map_id);
        let map = &catalog.maps[&player.map_id];
        assert_eq!(
            map.npc_spawns
                .iter()
                .filter(|spawn| spawn.template_id == NpcTemplateId(39))
                .count(),
            1
        );
        assert!(java_npc_visible_to_player(&player, NpcTemplateId(39)));
        let packet = encode_map_info(&catalog, Path::new("data"), &player)?;
        assert_eq!(packet.command, -24);
        santa_packets.push((map_id, packet.payload.len()));
    }
    for shop_id in [5, 9, 25] {
        assert_eq!(catalog.shops[&shop_id].npc_id, NpcTemplateId(39));
    }

    let mut baseline = original.clone();
    let pet = baseline.pet.as_mut().unwrap();
    pet.power = 40_000_000_000;
    pet.potential = 0;
    pet.equipment
        .iter_mut()
        .for_each(|item| item.options.retain(|option| option.option_id != 101));
    let mut equipped = original.clone();
    let pet = equipped.pet.as_mut().unwrap();
    pet.power = 40_000_000_000;
    pet.potential = 0;
    let source = MobProgressionSource {
        map_id: MapId(20),
        map_type: 0,
        mob_level: 7,
        mob_max_hp: 100_000,
        mob_max_potential: 100_000,
        damage: 10_000,
        modifiers: MobProgressionModifiers::default().with_server_rate(5),
    };
    let baseline_gain = apply_pet_mob_progression(&catalog, &mut baseline, source, 1)?
        .ok_or("baseline gained no potential")?;
    let gain = apply_pet_mob_progression(&catalog, &mut equipped, source, 1)?
        .ok_or("equipped disciple gained no potential")?;
    assert!(gain.pet_amount > baseline_gain.pet_amount * 2);
    assert_eq!(equipped.pet.as_ref().unwrap().potential, gain.pet_amount);
    repository.save(&equipped, equipped.version)?;
    drop(repository);
    let reloaded_repository = MongoDbRepository::connect(repository_config)?;
    let reloaded = reloaded_repository
        .load_by_account(AccountId(692))?
        .ok_or("saved copied player is missing")?;
    let reloaded_pet = reloaded.pet.as_ref().unwrap();
    assert_eq!(reloaded_pet.equipment, original_equipment);
    assert_eq!(reloaded_pet.skills, original_skills);
    assert_eq!(reloaded_pet.power, 40_000_000_000 + gain.pet_amount);
    assert_eq!(reloaded_pet.potential, gain.pet_amount);
    assert_eq!(
        PetEquipmentEffects::from_equipment(&reloaded_pet.equipment),
        effects
    );
    println!(
        "{}",
        serde_json::json!({
            "passed": true, "database": database_name, "production_written": false,
            "hp_leech_percent": effects.hp_leech_percent, "mp_leech_percent": effects.mp_leech_percent,
            "tnsm_percent": 116, "baseline_pet_gain": baseline_gain.pet_amount, "equipped_pet_gain": gain.pet_amount,
            "santa_map_packets": santa_packets, "santa_shop_ids": [5, 9, 25], "skills_retained": original_skills.len(),
            "native_mongodb_reconnect_verified": true
        })
    );
    Ok(())
}
