use nro_persistence::{AccountRepository, MongoDbConfig, MongoDbRepository, PlayerRepository};
use nro_protocol::Command;
use nro_services::{
    encode_client_ready_with_items, encode_login_bootstrap_with, encode_login_player_state,
};

#[test]
#[ignore = "requires the configured live MongoDB account and local binary assets"]
fn inspect_login_packets() {
    let config = nro_server::AppConfig::from_env().expect("configuration");
    assert!(config.persistence.use_mongodb);
    let data_dir = config.data_directory.clone();
    let catalog = config.load_catalog().expect("native MongoDB catalog");
    let mongo = MongoDbRepository::connect(MongoDbConfig {
        connection_uri: config.mongodb_uri,
        database_name: config.mongodb_database,
        use_change_journal: false,
    })
    .expect("native MongoDB repository");

    let account = mongo
        .find_by_username("rongvip10")
        .expect("query account")
        .expect("account exists");
    assert!(!account.banned, "reported account is banned");
    let player = mongo
        .load_by_account(account.id)
        .expect("query player")
        .expect("player exists");

    println!(
        "Found account: {:?}, player: {}, map_id: {}",
        account.id, player.name, player.map_id.0
    );

    let versions = config.game_versions;
    let bootstrap = encode_login_bootstrap_with(&catalog, &data_dir, versions).expect("bootstrap");
    for (i, msg) in bootstrap.iter().enumerate() {
        let frame_len = Command(msg.command).server_frame_length();
        println!(
            "Bootstrap msg {}: cmd={}, len={}, frame_type={:?}",
            i,
            msg.command,
            msg.payload.len(),
            frame_len
        );
    }

    let state_msgs = encode_login_player_state(&player);
    for (i, msg) in state_msgs.iter().enumerate() {
        let frame_len = Command(msg.command).server_frame_length();
        println!(
            "Player state msg {}: cmd={}, len={}, frame_type={:?}",
            i,
            msg.command,
            msg.payload.len(),
            frame_len
        );
    }

    let ready_msgs = encode_client_ready_with_items(&catalog, &data_dir, &player, 237, &[])
        .expect("client ready");
    for (i, msg) in ready_msgs.iter().enumerate() {
        let frame_len = Command(msg.command).server_frame_length();
        println!(
            "Client ready msg {}: cmd={}, len={}, frame_type={:?}",
            i,
            msg.command,
            msg.payload.len(),
            frame_len
        );
    }
}
