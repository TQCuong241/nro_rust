use crate::{
    AppConfig,
    logging::{self, Level},
};
use mongodb::{
    bson::{Bson, Document, doc},
    options::ClientOptions,
    sync::{Client, Collection},
};
use nro_domain::MapId;
use nro_services::mob_farm::{ChillCoinTier, GoldTier, MobFarmRules};
use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, RwLock},
    thread,
    time::Duration,
};

const COLLECTION: &str = "mob_farm_rules";
const RULE_ID: &str = "default";
const RELOAD_INTERVAL: Duration = Duration::from_secs(2);
const DATABASE_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) struct MobFarmRuleStore {
    rules: Arc<RwLock<Arc<MobFarmRules>>>,
}

impl Default for MobFarmRuleStore {
    fn default() -> Self {
        Self {
            rules: Arc::new(RwLock::new(Arc::new(MobFarmRules::default()))),
        }
    }
}

impl MobFarmRuleStore {
    pub(crate) fn from_config(config: &AppConfig) -> io::Result<Self> {
        if !config.mob_farm_mongodb {
            return Ok(Self::default());
        }
        let mut options = ClientOptions::parse(&config.mongodb_uri)
            .run()
            .map_err(database_error)?;
        options.server_selection_timeout = Some(DATABASE_TIMEOUT);
        options.connect_timeout = Some(DATABASE_TIMEOUT);
        options.max_pool_size = Some(2);
        options.read_concern = Some(mongodb::options::ReadConcern::majority());
        options.write_concern = Some(
            mongodb::options::WriteConcern::builder()
                .w(mongodb::options::Acknowledgment::Majority)
                .journal(true)
                .w_timeout(DATABASE_TIMEOUT)
                .build(),
        );
        let client = Client::with_options(options).map_err(database_error)?;
        let collection = client
            .database(&config.mongodb_database)
            .collection(COLLECTION);
        let initial_sync =
            initialize_collection(&collection).and_then(|()| read_document(&collection));
        let store = Self::default();
        store.apply_document(&initial_sync?)?;
        logging::event(Level::Info, "mob_farm", "mongodb_rules_loaded", &[]);
        let initial_error: Option<String> = None;
        let initially_loaded = true;
        let weak_rules = Arc::downgrade(&store.rules);
        thread::Builder::new()
            .name("mob-farm-mongodb".to_owned())
            .spawn(move || {
                let mut previous_error = initial_error;
                let mut initialized = initially_loaded;
                loop {
                    thread::sleep(RELOAD_INTERVAL);
                    let Some(rules) = weak_rules.upgrade() else {
                        break;
                    };
                    let cache = Self { rules };
                    let reload_res = if !initialized {
                        initialize_collection(&collection)
                            .and_then(|()| read_document(&collection))
                            .and_then(|doc| {
                                cache.apply_document(&doc)?;
                                initialized = true;
                                Ok(true)
                            })
                    } else {
                        read_document(&collection).and_then(|doc| cache.apply_document(&doc))
                    };
                    match reload_res {
                        Ok(changed) => {
                            let recovered = previous_error.take().is_some();
                            if changed || recovered {
                                logging::event(
                                    Level::Info,
                                    "mob_farm",
                                    "mongodb_rules_loaded",
                                    &[],
                                );
                            }
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if previous_error.as_ref() != Some(&message) {
                                logging::event(
                                    Level::Warn,
                                    "mob_farm",
                                    "mongodb_reload_rejected",
                                    &[("error", message.clone())],
                                );
                            }
                            previous_error = Some(message);
                        }
                    }
                }
            })?;
        Ok(store)
    }

    pub(crate) fn snapshot(&self) -> Arc<MobFarmRules> {
        Arc::clone(&self.rules.read().expect("mob farm rules lock poisoned"))
    }

    fn apply_document(&self, document: &Document) -> io::Result<bool> {
        let rules = parse_document(document)?;
        let mut current = self.rules.write().expect("mob farm rules lock poisoned");
        if **current == rules {
            return Ok(false);
        }
        *current = Arc::new(rules);
        Ok(true)
    }
}

fn initialize_collection(collection: &Collection<Document>) -> io::Result<()> {
    collection
        .update_one(
            doc! { "_id": RULE_ID },
            doc! { "$setOnInsert": seed_document() },
        )
        .upsert(true)
        .run()
        .map_err(database_error)?;
    Ok(())
}

fn read_document(collection: &Collection<Document>) -> io::Result<Document> {
    collection
        .find_one(doc! { "_id": RULE_ID })
        .max_time(DATABASE_TIMEOUT)
        .run()
        .map_err(database_error)?
        .ok_or_else(|| {
            invalid_data("mob_farm_rules/default is missing; retaining last valid rules")
        })
}

fn seed_document() -> Document {
    let rules = MobFarmRules::default();
    let gold_tiers: Vec<_> = rules
        .gold_tiers
        .iter()
        .map(|tier| {
            doc! { "maximum_hp": tier.maximum_hp, "minimum": tier.minimum, "maximum": tier.maximum }
        })
        .collect();
    let coin_tiers: Vec<_> = rules
        .chill_coin_tiers
        .iter()
        .map(|tier| {
            doc! { "maximum_hp": tier.maximum_hp, "quantity": tier.quantity }
        })
        .collect();
    let maps: Vec<_> = rules
        .map_gold_ranges
        .iter()
        .map(|(map_id, (minimum, maximum))| {
            doc! { "map_id": i32::from(map_id.0), "minimum": *minimum, "maximum": *maximum }
        })
        .collect();
    doc! {
        "_id": RULE_ID,
        "schema_version": 1,
        "gold_tiers": gold_tiers,
        "chill_coin_tiers": coin_tiers,
        "map_gold_ranges": maps,
    }
}

fn parse_document(document: &Document) -> io::Result<MobFarmRules> {
    if document.get_str("_id") != Ok(RULE_ID) || integer(document, "schema_version")? != 1 {
        return Err(invalid_data(
            "Unsupported mob farm rules ID or schema_version",
        ));
    }
    let mut rules = MobFarmRules {
        gold_tiers: documents(document, "gold_tiers")?
            .into_iter()
            .map(|tier| {
                Ok(GoldTier {
                    maximum_hp: integer(tier, "maximum_hp")?,
                    minimum: integer_i32(tier, "minimum")?,
                    maximum: integer_i32(tier, "maximum")?,
                })
            })
            .collect::<io::Result<_>>()?,
        chill_coin_tiers: documents(document, "chill_coin_tiers")?
            .into_iter()
            .map(|tier| {
                Ok(ChillCoinTier {
                    maximum_hp: integer(tier, "maximum_hp")?,
                    quantity: integer_i32(tier, "quantity")?,
                })
            })
            .collect::<io::Result<_>>()?,
        map_gold_ranges: BTreeMap::new(),
    };
    for range in documents(document, "map_gold_ranges")? {
        let map_id = MapId(
            i16::try_from(integer(range, "map_id")?)
                .map_err(|_| invalid_data("map_id is out of range"))?,
        );
        let value = (
            integer_i32(range, "minimum")?,
            integer_i32(range, "maximum")?,
        );
        if rules.map_gold_ranges.insert(map_id, value).is_some() {
            return Err(invalid_data(format!(
                "Duplicate gold range for map {map_id}"
            )));
        }
    }
    rules.validate().map_err(invalid_data)?;
    Ok(rules)
}

fn documents<'document>(
    document: &'document Document,
    key: &str,
) -> io::Result<Vec<&'document Document>> {
    document
        .get_array(key)
        .map_err(|_| invalid_data(format!("{key} must be an array")))?
        .iter()
        .map(|value| {
            value
                .as_document()
                .ok_or_else(|| invalid_data(format!("{key} must contain documents")))
        })
        .collect()
}

fn integer(document: &Document, key: &str) -> io::Result<i64> {
    match document.get(key) {
        Some(Bson::Int32(value)) => Ok(i64::from(*value)),
        Some(Bson::Int64(value)) => Ok(*value),
        _ => Err(invalid_data(format!("{key} must be a BSON integer"))),
    }
}

fn integer_i32(document: &Document, key: &str) -> io::Result<i32> {
    i32::try_from(integer(document, key)?)
        .map_err(|_| invalid_data(format!("{key} is out of range")))
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn database_error(error: mongodb::error::Error) -> io::Error {
    io::Error::other(format!("MongoDB mob farm rules: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_matches_requested_map_ranges_and_coin_cap() {
        let rules = parse_document(&seed_document()).unwrap();
        let defaults = MobFarmRules::default();
        assert_eq!(rules.gold_tiers, defaults.gold_tiers);
        assert_eq!(rules.chill_coin_tiers, defaults.chill_coin_tiers);
        assert_eq!(
            rules.map_gold_ranges,
            [
                (MapId(1), (1_000, 5_000)),
                (MapId(2), (1_500, 7_500)),
                (MapId(3), (2_000, 10_000)),
                (MapId(4), (3_000, 15_000)),
                (MapId(63), (25_000, 125_000)),
            ]
            .into_iter()
            .chain(
                nro_services::mob_farm::DEFAULT_POST_FUTURE_MAP_GOLD_RANGES
                    .into_iter()
                    .map(|(map_id, minimum, maximum)| (MapId(map_id), (minimum, maximum)))
            )
            .collect()
        );
        assert_eq!(rules.chill_coin_tiers.last().unwrap().quantity, 15);
    }

    #[test]
    fn invalid_reload_keeps_last_valid_snapshot() {
        let store = MobFarmRuleStore::default();
        let mut document = seed_document();
        let _ = store.apply_document(&document);
        assert!(!store.apply_document(&document).unwrap());
        let previous = store.snapshot();
        document
            .get_array_mut("chill_coin_tiers")
            .unwrap()
            .last_mut()
            .unwrap()
            .as_document_mut()
            .unwrap()
            .insert("quantity", 16);
        assert!(store.apply_document(&document).is_err());
        assert!(Arc::ptr_eq(&previous, &store.snapshot()));
    }

    #[test]
    fn reload_updates_amounts_without_mutating_in_flight_snapshot() {
        let store = MobFarmRuleStore::default();
        let mut document = seed_document();
        store.apply_document(&document).unwrap();
        let previous = store.snapshot();
        let range = document.get_array_mut("map_gold_ranges").unwrap()[0]
            .as_document_mut()
            .unwrap();
        range.insert("minimum", 2_000);
        range.insert("maximum", 10_000);
        assert!(store.apply_document(&document).unwrap());
        assert_eq!(previous.map_gold_ranges[&MapId(1)], (1_000, 5_000));
        assert_eq!(store.snapshot().map_gold_ranges[&MapId(1)], (2_000, 10_000));
    }

    #[test]
    fn reload_accepts_post_future_gold_without_changing_other_rewards() {
        let store = MobFarmRuleStore::default();
        let mut before = seed_document();
        let old_maps: Vec<_> = nro_services::mob_farm::DEFAULT_MAP_GOLD_RANGES
            .into_iter()
            .map(|(map_id, minimum, maximum)| {
                doc! { "map_id": i32::from(map_id), "minimum": minimum, "maximum": maximum }
            })
            .collect();
        before.insert("map_gold_ranges", old_maps);
        store.apply_document(&before).unwrap();
        let previous = store.snapshot();
        assert_eq!(previous.map_gold_ranges[&MapId(155)], (100_000, 500_000));
        assert!(store.apply_document(&seed_document()).unwrap());
        let updated = store.snapshot();
        for map_id in [1, 2, 3, 4, 63] {
            assert_eq!(
                updated.map_gold_ranges[&MapId(map_id)],
                previous.map_gold_ranges[&MapId(map_id)]
            );
        }
        assert_eq!(updated.map_gold_ranges[&MapId(92)], (25_000, 125_000));
        assert_eq!(updated.map_gold_ranges[&MapId(183)], (1_000_000, 5_000_000));
        assert_eq!(updated.gold_tiers, previous.gold_tiers);
        assert_eq!(updated.chill_coin_tiers, previous.chill_coin_tiers);
        assert_eq!(previous.map_gold_ranges[&MapId(155)], (100_000, 500_000));
    }

    #[test]
    fn malformed_documents_are_rejected() {
        for field in [
            "schema_version",
            "gold_tiers",
            "chill_coin_tiers",
            "map_gold_ranges",
        ] {
            let mut document = seed_document();
            document.remove(field);
            assert!(parse_document(&document).is_err(), "{field}");
        }
        let mut document = seed_document();
        document.get_array_mut("map_gold_ranges").unwrap().push(
            doc! {
                "map_id": 1, "minimum": 1, "maximum": 5
            }
            .into(),
        );
        assert!(parse_document(&document).is_err());
        let mut document = seed_document();
        document.get_array_mut("gold_tiers").unwrap()[0]
            .as_document_mut()
            .unwrap()
            .insert("minimum", 1.5);
        assert!(parse_document(&document).is_err());
    }

    #[test]
    #[ignore = "requires MongoDB; optionally set NRO_TEST_MONGODB_URI"]
    fn mongodb_seeding_restart_and_live_reload() {
        let uri = std::env::var("NRO_TEST_MONGODB_URI")
            .unwrap_or_else(|_| "mongodb://127.0.0.1:27017".to_owned());
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("nro_farm_test_{}_{stamp}", std::process::id());
        let client = Client::with_uri_str(&uri).unwrap();
        let database = client.database(&name);
        let collection = database.collection::<Document>(COLLECTION);
        let mut config = AppConfig::from_env().unwrap();
        config.mongodb_uri = uri;
        config.mongodb_database = name;
        config.mob_farm_mongodb = true;
        let store = MobFarmRuleStore::from_config(&config).unwrap();
        assert_eq!(store.snapshot().map_gold_ranges[&MapId(1)], (1_000, 5_000));
        collection.update_one(doc! { "_id": RULE_ID }, doc! {
            "$set": { "map_gold_ranges.0.minimum": 2_000, "map_gold_ranges.0.maximum": 10_000 }
        }).run().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while store.snapshot().map_gold_ranges[&MapId(1)] != (2_000, 10_000) {
            assert!(
                std::time::Instant::now() < deadline,
                "MongoDB rules were not reloaded"
            );
            thread::sleep(Duration::from_millis(50));
        }
        let restarted = MobFarmRuleStore::from_config(&config).unwrap();
        assert_eq!(
            restarted.snapshot().map_gold_ranges[&MapId(1)],
            (2_000, 10_000)
        );
        collection
            .update_one(
                doc! { "_id": RULE_ID },
                doc! {
                    "$set": { "chill_coin_tiers.14.quantity": 16 }
                },
            )
            .run()
            .unwrap();
        thread::sleep(RELOAD_INTERVAL + Duration::from_millis(500));
        assert_eq!(
            store.snapshot().chill_coin_tiers.last().unwrap().quantity,
            15
        );
        assert!(MobFarmRuleStore::from_config(&config).is_err());
        drop(store);
        drop(restarted);
        database.drop().run().unwrap();
    }
}
