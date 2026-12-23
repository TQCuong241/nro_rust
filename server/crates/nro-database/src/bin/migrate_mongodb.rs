fn init_replica_set_if_needed(uri: &str) {
    let direct_uri = if uri.contains('?') {
        format!("{uri}&directConnection=true")
    } else {
        format!("{uri}/?directConnection=true")
    };
    if let Ok(mut options) = mongodb::options::ClientOptions::parse(&direct_uri).run() {
        options.server_selection_timeout = Some(std::time::Duration::from_secs(3));
        if let Ok(client) = mongodb::sync::Client::with_options(options) {
            let admin = client.database("admin");
            let _ = admin
                .run_command(mongodb::bson::doc! { "replSetInitiate": {} })
                .run();
            for _ in 0..10 {
                if let Ok(hello) = admin.run_command(mongodb::bson::doc! { "hello": 1 }).run() {
                    if hello.get_bool("isWritablePrimary").unwrap_or(false)
                        || hello.get_bool("ismaster").unwrap_or(false)
                    {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

use nro_database::{ImportPlan, MongoConfig, MongoDatabase};
use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Migration failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut source = PathBuf::from("data/mongodb");
    let mut config = MongoConfig {
        uri: env::var("NRO_MONGODB_URI").unwrap_or_else(|_| MongoConfig::default().uri),
        database: env::var("NRO_MONGODB_DATABASE")
            .unwrap_or_else(|_| MongoConfig::default().database),
        ..MongoConfig::default()
    };
    let mut action = "check";
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--source" => source = args.next().ok_or("--source requires a path")?.into(),
            "--database" => config.database = args.next().ok_or("--database requires a name")?,
            "--uri" => config.uri = args.next().ok_or("--uri requires a connection string")?,
            "--check" => action = "check",
            "--import" => action = "import",
            "--verify" => action = "verify",
            "--reset" | "--force" => action = "reset",
            "--help" | "-h" => {
                println!(
                    "migrate_mongodb [--source data/mongodb] [--database nrochill] [--uri mongodb://...] [--check | --import | --verify]"
                );
                println!(
                    "Default: offline preflight only. Set NRO_MONGODB_URI for a replica set; --import never overwrites different existing records."
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {argument}").into()),
        }
    }
    let plan = ImportPlan::from_directory(&source)?;
    if action == "reset" {
        init_replica_set_if_needed(&config.uri);
        let database = MongoDatabase::connect(&config)?;
        let collection_names = database.collection_names()?;
        for name in collection_names {
            let _ = database.collection(&name).drop().run();
        }
        println!(
            "Database {} reset: all collections dropped.",
            config.database
        );
        action = "import";
    }
    if action == "import" || action == "verify" {
        init_replica_set_if_needed(&config.uri);
    }
    let report = match action {
        "import" => plan.import(&MongoDatabase::connect(&config)?)?,
        "verify" => plan.verify(&MongoDatabase::connect(&config)?)?,
        _ => plan.report().clone(),
    };
    for collection in &report.collections {
        println!(
            "{}: {} documents, sha256={}",
            collection.name, collection.documents, collection.sha256
        );
    }
    println!(
        "{action}: {} collections, {} documents, fingerprint={}",
        report.collections.len(),
        report.documents,
        report.fingerprint
    );
    Ok(())
}
