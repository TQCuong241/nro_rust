mod migration;
pub mod storage;

pub use migration::{
    CollectionImport, ImportPlan, ImportReport, legacy_document, legacy_json, prepare_document,
};
pub use mongodb::{bson, error as driver_error, sync};

use mongodb::{
    bson::{Document, doc},
    error::Error as DriverError,
    options::{Acknowledgment, ClientOptions, ReadConcern, WriteConcern},
    sync::{Client, ClientSession, Collection, Database},
};
use std::{
    fmt, io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub type Result<Value> = std::result::Result<Value, DatabaseError>;

#[derive(Clone)]
pub struct MongoConfig {
    pub uri: String,
    pub database: String,
    pub timeout: Duration,
    pub application_name: String,
}

impl Default for MongoConfig {
    fn default() -> Self {
        Self {
            uri: "mongodb://127.0.0.1:27017".to_owned(),
            database: "nrochill".to_owned(),
            timeout: Duration::from_secs(5),
            application_name: "nro-server".to_owned(),
        }
    }
}

impl fmt::Debug for MongoConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MongoConfig")
            .field("uri", &"<redacted>")
            .field("database", &self.database)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum DatabaseError {
    Io(io::Error),
    Driver(DriverError),
    InvalidData(String),
    TransactionsRequired,
    CommitUncertain(DriverError),
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Driver(error) => write!(formatter, "MongoDB: {error}"),
            Self::InvalidData(reason) => formatter.write_str(reason),
            Self::TransactionsRequired => formatter.write_str(
                "MongoDB must be a writable replica set or mongos; standalone databases cannot safely save trades and multiple players atomically",
            ),
            Self::CommitUncertain(error) => write!(formatter, "MongoDB commit outcome is unknown; reconcile database state before retrying: {error}"),
        }
    }
}

impl std::error::Error for DatabaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Driver(error) | Self::CommitUncertain(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for DatabaseError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<DriverError> for DatabaseError {
    fn from(error: DriverError) -> Self {
        Self::Driver(error)
    }
}

impl DatabaseError {
    fn transient_transaction(&self) -> bool {
        matches!(self, Self::Driver(error) if error.contains_label("TransientTransactionError"))
    }
}

#[derive(Clone)]
pub struct MongoDatabase {
    client: Client,
    database: Database,
    timeout: Duration,
    transactions_verified: Arc<AtomicBool>,
}

impl fmt::Debug for MongoDatabase {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MongoDatabase")
            .field("database", &self.database.name())
            .finish_non_exhaustive()
    }
}

impl MongoDatabase {
    pub fn connect(config: &MongoConfig) -> Result<Self> {
        if config.database.is_empty()
            || config.database.len() > 63
            || config
                .database
                .chars()
                .any(|value| value.is_whitespace() || "/\\.\"$\0<>:|?*".contains(value))
            || config.timeout.is_zero()
        {
            return Err(DatabaseError::InvalidData(
                "Invalid MongoDB database name or timeout".to_owned(),
            ));
        }
        let mut options = ClientOptions::parse(&config.uri).run()?;
        options.server_selection_timeout = Some(config.timeout);
        options.connect_timeout = Some(config.timeout);
        options.min_pool_size = Some(4);
        options.max_pool_size = Some(64);
        options.app_name = Some(config.application_name.clone());
        options.read_concern = Some(ReadConcern::majority());
        options.write_concern = Some(durable_write_concern(config.timeout));
        let client = Client::with_options(options)?;
        let database = client.database(&config.database);
        database.run_command(doc! { "ping": 1 }).run()?;
        Ok(Self {
            client,
            database,
            timeout: config.timeout,
            transactions_verified: Arc::new(AtomicBool::new(false)),
        })
    }

    #[must_use]
    pub fn collection(&self, name: &str) -> Collection<Document> {
        self.database.collection(name)
    }

    #[must_use]
    pub fn database(&self) -> &Database {
        &self.database
    }

    #[must_use]
    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn collection_names(&self) -> Result<Vec<String>> {
        let mut names = self.database.list_collection_names().run()?;
        names.sort();
        Ok(names)
    }

    pub fn read_collection(&self, name: &str) -> Result<Vec<Document>> {
        self.collection(name)
            .find(doc! {})
            .sort(doc! { "_nro_import.order": 1, "_id": 1 })
            .max_time(self.timeout)
            .run()?
            .map(|document| document.map_err(DatabaseError::from))
            .collect()
    }

    pub fn require_transactions(&self) -> Result<()> {
        let hello = self.database.run_command(doc! { "hello": 1 }).run()?;
        if hello.get_str("msg").ok() == Some("isdbgrid")
            || (hello.get_str("setName").is_ok()
                && hello.get_bool("isWritablePrimary").unwrap_or(false))
        {
            self.transactions_verified.store(true, Ordering::Release);
            Ok(())
        } else {
            self.transactions_verified.store(false, Ordering::Release);
            Err(DatabaseError::TransactionsRequired)
        }
    }

    pub fn ensure_collection(&self, name: &str) -> Result<()> {
        validate_collection_name(name)?;
        if !self
            .collection_names()?
            .iter()
            .any(|existing| existing == name)
        {
            if let Err(error) = self.database.create_collection(name).run() {
                if !self
                    .collection_names()?
                    .iter()
                    .any(|existing| existing == name)
                {
                    return Err(error.into());
                }
            }
        }
        Ok(())
    }

    pub fn transaction<Value>(
        &self,
        mut operation: impl FnMut(&mut ClientSession) -> Result<Value>,
    ) -> Result<Value> {
        if !self.transactions_verified.load(Ordering::Acquire) {
            self.require_transactions()?;
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut session = self.client.start_session().run()?;
        let mut backoff_ms = 5_u64;
        'retry: loop {
            session
                .start_transaction()
                .read_concern(ReadConcern::snapshot())
                .write_concern(durable_write_concern(self.timeout))
                .max_commit_time(self.timeout)
                .run()?;
            let value = match operation(&mut session) {
                Ok(value) => value,
                Err(error) => {
                    let _ = session.abort_transaction().run();
                    if error.transient_transaction() && Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(backoff_ms));
                        backoff_ms = (backoff_ms * 2).min(50);
                        continue;
                    }
                    if matches!(error, DatabaseError::Driver(_)) {
                        self.transactions_verified.store(false, Ordering::Release);
                    }
                    return Err(error);
                }
            };
            loop {
                match session.commit_transaction().run() {
                    Ok(()) => return Ok(value),
                    Err(error) if error.contains_label("UnknownTransactionCommitResult") => {
                        if Instant::now() >= deadline {
                            return Err(DatabaseError::CommitUncertain(error));
                        }
                        std::thread::sleep(Duration::from_millis(backoff_ms));
                        backoff_ms = (backoff_ms * 2).min(50);
                    }
                    Err(error)
                        if error.contains_label("TransientTransactionError")
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(backoff_ms));
                        backoff_ms = (backoff_ms * 2).min(50);
                        continue 'retry;
                    }
                    Err(error) => {
                        self.transactions_verified.store(false, Ordering::Release);
                        return Err(error.into());
                    }
                }
            }
        }
    }
}

pub fn validate_collection_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 100
        || name.starts_with("system.")
        || name
            .chars()
            .any(|value| !(value.is_ascii_alphanumeric() || "_.-".contains(value)))
    {
        return Err(DatabaseError::InvalidData(
            "Invalid MongoDB collection name".to_owned(),
        ));
    }
    Ok(())
}

fn durable_write_concern(timeout: Duration) -> WriteConcern {
    WriteConcern::builder()
        .w(Acknowledgment::Majority)
        .journal(true)
        .w_timeout(timeout)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_debug_does_not_expose_credentials() {
        let config = MongoConfig {
            uri: "mongodb://alice:topsecret@localhost".to_owned(),
            ..MongoConfig::default()
        };
        assert!(!format!("{config:?}").contains("topsecret"));
    }

    #[test]
    fn rejects_invalid_names_without_contacting_mongodb() {
        for database in ["", "foo/bar", "foo.bar", "foo bar", "foo$bar"] {
            assert!(
                MongoDatabase::connect(&MongoConfig {
                    database: database.to_owned(),
                    ..MongoConfig::default()
                })
                .is_err()
            );
        }
        for collection in ["", "../players", "system.users", "$where"] {
            assert!(validate_collection_name(collection).is_err());
        }
        for collection in [
            "players",
            "skill_template",
            "drop_rules.default",
            "_nro_migrations",
        ] {
            validate_collection_name(collection).unwrap();
        }
    }
}
