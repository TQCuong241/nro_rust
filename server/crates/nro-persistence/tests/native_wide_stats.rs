use nro_database::{MongoConfig, MongoDatabase};
use nro_domain::{Gender, MAX_GAME_VALUE};
use nro_persistence::{
    AccountRegistrationOutcome, MongoDbConfig, MongoDbRepository, NewPlayer, PlayerRepository,
};

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn wide_stats_native_mongodb_reopen_preserves_exact_two_trillion_vitals() {
    let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("test MongoDB URI");
    let name = format!("nro_test_wide_stats_{}", std::process::id());
    let database = MongoDatabase::connect(&MongoConfig {
        uri: uri.clone(),
        database: name.clone(),
        ..MongoConfig::default()
    })
    .unwrap();
    assert!(database.collection_names().unwrap().is_empty());
    database.ensure_collection("accounts").unwrap();
    database.ensure_collection("players").unwrap();
    let config = MongoDbConfig {
        connection_uri: uri,
        database_name: name,
        use_change_journal: false,
    };
    let repository = MongoDbRepository::connect(config.clone()).unwrap();
    let AccountRegistrationOutcome::Created(account) = repository
        .register_account("wide_stats_test", "isolated_test_only")
        .unwrap()
    else {
        panic!("isolated account must be new");
    };
    repository
        .create(&NewPlayer {
            account_id: account.id,
            name: "WideStats".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let mut player = repository.load_by_account(account.id).unwrap().unwrap();
    player.equipment.clear();
    player.base_hp = MAX_GAME_VALUE;
    player.base_mp = MAX_GAME_VALUE;
    player.base_damage = MAX_GAME_VALUE;
    player.refresh_derived_vitals_at(0);
    player.hp = MAX_GAME_VALUE - 1;
    player.mp = MAX_GAME_VALUE - 2;
    repository.save(&player, player.version).unwrap();
    drop(repository);
    let reopened = MongoDbRepository::connect(config).unwrap();
    let loaded = reopened.load_by_account(account.id).unwrap().unwrap();
    assert_eq!(
        (loaded.base_hp, loaded.base_mp, loaded.base_damage),
        (MAX_GAME_VALUE, MAX_GAME_VALUE, MAX_GAME_VALUE)
    );
    assert_eq!(
        (loaded.hp, loaded.mp),
        (MAX_GAME_VALUE - 1, MAX_GAME_VALUE - 2)
    );
    let stats = loaded.derived_stats();
    assert_eq!(
        (stats.max_hp, stats.max_mp, stats.attack),
        (MAX_GAME_VALUE, MAX_GAME_VALUE, MAX_GAME_VALUE)
    );
    database.database().drop().run().unwrap();
}
