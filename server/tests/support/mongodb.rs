use nro_database::{MongoConfig, MongoDatabase, bson::doc, sync::Client};
use std::{
    env,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct TestDatabase {
    pub database: MongoDatabase,
    name: String,
}

impl TestDatabase {
    pub fn new() -> Self {
        Self::with_application_name("nro-migration-test")
    }

    pub fn with_application_name(application_name: &str) -> Self {
        static INITIALIZED: OnceLock<()> = OnceLock::new();
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let uri = env::var("NRO_TEST_MONGODB_URI")
            .expect("Set NRO_TEST_MONGODB_URI to an isolated MongoDB replica set");
        INITIALIZED.get_or_init(|| {
            if env::var("NRO_TEST_INIT_REPLICA").as_deref() == Ok("1") {
                let host = env::var("NRO_TEST_MONGODB_HOST").expect("Owned test replica host must be provided");
                assert!(host.starts_with("127.0.0.1:"), "Automatic replica initialization is restricted to loopback tests");
                let client = Client::with_uri_str(&uri).unwrap();
                let admin = client.database("admin");
                let hello = admin.run_command(doc! { "hello": 1 }).run().unwrap();
                if hello.get_str("setName").is_err() {
                    admin.run_command(doc! {
                        "replSetInitiate": { "_id": "nrotest", "members": [{ "_id": 0, "host": host }] }
                    }).run().unwrap();
                }
                let deadline = Instant::now() + Duration::from_secs(30);
                loop {
                    let hello = admin.run_command(doc! { "hello": 1 }).run().unwrap();
                    if hello.get_bool("isWritablePrimary").unwrap_or(false) { break; }
                    assert!(Instant::now() < deadline, "Test replica primary election timed out");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!(
            "nro_migration_test_{}_{}_{}",
            std::process::id(),
            stamp,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let database = MongoDatabase::connect(&MongoConfig {
            uri,
            database: name.clone(),
            application_name: application_name.to_owned(),
            ..MongoConfig::default()
        })
        .unwrap();
        database.require_transactions().unwrap();
        Self { database, name }
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        assert!(
            self.name
                .starts_with(&format!("nro_migration_test_{}_", std::process::id()))
        );
        let _ = self.database.database().drop().run();
    }
}
