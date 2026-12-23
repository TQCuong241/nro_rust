use super::*;
use nro_database::{
    DatabaseError, MongoConfig, MongoDatabase,
    bson::{Document, doc},
};

const COLLECTIONS: [&str; 4] = ["accounts", "players", "clan", "consignment_market"];

#[derive(Debug)]
pub(super) struct NativeStore {
    database: MongoDatabase,
    uncertain: AtomicBool,
}

fn database_error(error: DatabaseError) -> PersistenceError {
    unavailable(error.to_string())
}

fn domain_error(error: PersistenceError) -> DatabaseError {
    DatabaseError::InvalidData(error.to_string())
}

fn parse_json_to_doc(line: &str) -> nro_database::Result<Document> {
    let fields: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(line).map_err(|error| DatabaseError::InvalidData(error.to_string()))?;
    Document::try_from(fields).map_err(|error| DatabaseError::InvalidData(error.to_string()))
}

fn is_duplicate_key_error(error: &nro_database::driver_error::Error) -> bool {
    matches!(
        error.kind.as_ref(),
        nro_database::driver_error::ErrorKind::Write(
            nro_database::driver_error::WriteFailure::WriteError(write_error)
        ) if write_error.code == 11_000
    )
}

fn doc_id_as_i64(document: &Document) -> Option<i64> {
    document
        .get("_id")
        .and_then(|value| value.as_i64().or_else(|| value.as_i32().map(i64::from)))
}

impl NativeStore {
    pub(super) fn load_clans(&self) -> Result<Vec<crate::ClanRecord>, PersistenceError> {
        self.ensure_certain()?;
        self.database
            .read_collection("clan")
            .map_err(database_error)?
            .iter()
            .map(|document| {
                let line = nro_database::legacy_json(document).map_err(database_error)?;
                parse_clan_line(&line).ok_or_else(|| invalid("Invalid clan document"))
            })
            .collect()
    }

    pub(super) fn load_consignment(&self) -> Result<Vec<ConsignmentRecord>, PersistenceError> {
        self.ensure_certain()?;
        self.database
            .read_collection("consignment_market")
            .map_err(database_error)?
            .iter()
            .map(|document| {
                let line = nro_database::legacy_json(document).map_err(database_error)?;
                parse_consignment_line(&line).ok_or_else(|| invalid("Invalid consignment document"))
            })
            .collect()
    }

    pub(super) fn load_player(
        &self,
        filter: Document,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        self.ensure_certain()?;
        let Some(document) = self
            .database
            .collection("players")
            .find_one(filter)
            .run()
            .map_err(|error| unavailable(error.to_string()))?
        else {
            return Ok(None);
        };
        let line = nro_database::legacy_json(&document).map_err(database_error)?;
        let mut players =
            decode_player_documents(&[line], Path::new("MongoDB/players"), unix_time_millis())?;
        Ok(players.pop().map(|stored| stored.snapshot))
    }

    pub(super) fn find_account(
        &self,
        username: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError> {
        self.ensure_certain()?;
        let Some(document) = self
            .database
            .collection("accounts")
            .find_one(doc! {"_nro_username_key": username.to_lowercase()})
            .run()
            .map_err(|error| unavailable(error.to_string()))?
        else {
            return Ok(None);
        };
        let line = nro_database::legacy_json(&document).map_err(database_error)?;
        let (account, _) =
            parse_account_line(&line).ok_or_else(|| invalid("Invalid account document"))?;
        Ok(Some(account))
    }

    fn ensure_certain(&self) -> Result<(), PersistenceError> {
        if self.uncertain.load(Ordering::Acquire) {
            Err(unavailable(
                "A previous MongoDB commit is uncertain; restart and reconcile before accepting writes",
            ))
        } else {
            Ok(())
        }
    }

    /// Synchronizes monotonic ID counters in `_nro_repository` in O(1) using reverse `_id` index
    /// lookups (`limit(1)`), replacing the legacy full-4-collection startup scan.
    pub(super) fn sync_id_counters(&self) -> Result<(), PersistenceError> {
        self.ensure_certain()?;
        self.database
            .transaction(|session| {
                let max_id = |collection: &str, session: &mut nro_database::sync::ClientSession| -> nro_database::Result<Option<i64>> {
                    let mut cursor = self
                        .database
                        .collection(collection)
                        .find(doc! {})
                        .sort(doc! { "_id": -1 })
                        .limit(1)
                        .session(&mut *session)
                        .run()?;
                    if cursor.advance(&mut *session)? {
                        let row: Document = cursor.deserialize_current()?;
                        Ok(doc_id_as_i64(&row))
                    } else {
                        Ok(None)
                    }
                };
                let min_next_account = max_id("accounts", session)?
                    .map_or(Ok(1_i64), |id| {
                        id.checked_add(1)
                            .ok_or_else(|| DatabaseError::InvalidData("Account ID overflow".into()))
                    })?
                    .max(1);
                let min_next_player = max_id("players", session)?
                    .map_or(Ok(10_000_i64), |id| {
                        id.checked_add(1)
                            .ok_or_else(|| DatabaseError::InvalidData("Player ID overflow".into()))
                    })?
                    .max(10_000);
                let min_next_clan = max_id("clan", session)?
                    .map_or(Ok(0_i64), |id| {
                        id.checked_add(1)
                            .ok_or_else(|| DatabaseError::InvalidData("Clan ID overflow".into()))
                    })?
                    .max(0);
                self.database
                    .collection("_nro_repository")
                    .update_one(
                        doc! { "_id": "state" },
                        doc! {
                            "$max": {
                                "next_account_id": min_next_account,
                                "next_player_id": min_next_player,
                                "next_clan_id": min_next_clan,
                            }
                        },
                    )
                    .session(&mut *session)
                    .run()?;
                Ok(())
            })
            .map_err(database_error)
    }

    fn allocate_counter(
        &self,
        session: &mut nro_database::sync::ClientSession,
        field: &str,
        default_start: i64,
    ) -> nro_database::Result<i64> {
        let before = self
            .database
            .collection("_nro_repository")
            .find_one_and_update(doc! { "_id": "state" }, doc! { "$inc": { field: 1_i64 } })
            .session(&mut *session)
            .run()?
            .ok_or_else(|| DatabaseError::InvalidData("Repository state is missing".into()))?;
        let allocated = before.get_i64(field).unwrap_or(default_start);
        if allocated == i64::MAX {
            return Err(DatabaseError::InvalidData(format!("{field} overflow")));
        }
        Ok(allocated)
    }

    /// Atomically registers a new account using indexed single-document operations.
    /// Password hashing executes before opening the MongoDB transaction so Argon2id
    /// never holds a database lock.
    pub(super) fn register_account(
        &self,
        username: &str,
        password: &str,
        password_workers: &AtomicUsize,
    ) -> Result<AccountRegistrationOutcome, PersistenceError> {
        self.ensure_certain()?;
        validate_new_account_credentials(username, password)?;
        let encoded_password = {
            let _password_worker = acquire_password_worker(password_workers)
                .ok_or_else(|| unavailable("password hashing capacity is busy"))?;
            hash_account_password(password)?
        };
        let username_key = username.to_lowercase();
        let result = self.database.transaction(|session| {
            if self
                .database
                .collection("accounts")
                .find_one(doc! { "_nro_username_key": &username_key })
                .session(&mut *session)
                .run()?
                .is_some()
            {
                return Ok(Ok(AccountRegistrationOutcome::UsernameTaken));
            }
            let next_id = self.allocate_counter(session, "next_account_id", 1)?;
            let account = AccountRecord {
                id: AccountId(next_id),
                username: username.to_owned(),
                banned: false,
                active: false,
                is_admin: false,
                vip_level: 0,
            };
            let line = encode_registered_account(&account, &encoded_password);
            let mut document = parse_json_to_doc(&line)?;
            document.insert("_nro_username_key", &username_key);
            match self
                .database
                .collection("accounts")
                .insert_one(document)
                .session(&mut *session)
                .run()
            {
                Ok(_) => Ok(Ok(AccountRegistrationOutcome::Created(account))),
                Err(error) if is_duplicate_key_error(&error) => {
                    Ok(Ok(AccountRegistrationOutcome::UsernameTaken))
                }
                Err(error) => Err(error.into()),
            }
        });
        if matches!(&result, Err(DatabaseError::CommitUncertain(_))) {
            self.uncertain.store(true, Ordering::Release);
        }
        result.map_err(database_error)?
    }

    /// Atomically creates a single player document using indexed uniqueness checks
    /// (`accounts._id`, `players.account_id`, `players._nro_name_key`).
    pub(super) fn create_player(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError> {
        self.ensure_certain()?;
        player
            .validate()
            .map_err(|error| PersistenceError::InvalidData(error.to_string()))?;
        let name_key = crate::player_name_key(&player.name);
        let result = self.database.transaction(|session| {
            if self
                .database
                .collection("accounts")
                .find_one(doc! { "_id": player.account_id.0 })
                .session(&mut *session)
                .run()?
                .is_none()
            {
                return Ok(Err(invalid("Player references an unknown account")));
            }
            if self
                .database
                .collection("players")
                .find_one(doc! { "account_id": player.account_id.0 })
                .session(&mut *session)
                .run()?
                .is_some()
            {
                return Ok(Err(PersistenceError::InvalidData(
                    "player already exists".to_owned(),
                )));
            }
            if self
                .database
                .collection("players")
                .find_one(doc! { "_nro_name_key": &name_key })
                .session(&mut *session)
                .run()?
                .is_some()
            {
                return Ok(Err(PersistenceError::DuplicateName));
            }
            let id_value = self.allocate_counter(session, "next_player_id", 10_000)?;
            let id = PlayerId(id_value);
            let snapshot = new_player_snapshot(player, id);
            let empty_extras = HashMap::new();
            let line = encode_stored_player(&snapshot, &empty_extras);
            let mut document = parse_json_to_doc(&line)?;
            document.insert("_nro_name_key", &name_key);
            match self
                .database
                .collection("players")
                .insert_one(document)
                .session(&mut *session)
                .run()
            {
                Ok(_) => Ok(Ok(id)),
                Err(error) if is_duplicate_key_error(&error) => {
                    Ok(Err(PersistenceError::DuplicateName))
                }
                Err(error) => Err(error.into()),
            }
        });
        if matches!(&result, Err(DatabaseError::CommitUncertain(_))) {
            self.uncertain.store(true, Ordering::Release);
        }
        result.map_err(database_error)?
    }

    /// Atomically inserts or updates a single clan document in O(1) without loading
    /// unrelated collections or other clans.
    pub(super) fn save_clan(
        &self,
        clan: &crate::ClanRecord,
    ) -> Result<nro_domain::ClanId, PersistenceError> {
        self.ensure_certain()?;
        if clan.id.0 < -1 {
            return Err(invalid("clan creation sentinel must be -1"));
        }
        let result = self.database.transaction(|session| {
            let mut clan_to_save = clan.clone();
            let allocated = clan_to_save.id.0 == -1;
            if allocated {
                let next_id = self.allocate_counter(session, "next_clan_id", 0)?;
                clan_to_save.id = nro_domain::ClanId(next_id);
            }
            let line = encode_clan_document(&clan_to_save);
            let mut document = parse_json_to_doc(&line)?;
            if allocated {
                self.database
                    .collection("clan")
                    .insert_one(document)
                    .session(&mut *session)
                    .run()?;
            } else {
                let previous = self
                    .database
                    .collection("clan")
                    .find_one(doc! { "_id": clan_to_save.id.0 })
                    .session(&mut *session)
                    .run()?;
                if let Some(previous) = previous {
                    let mut merged = previous.clone();
                    merged.extend(document);
                    document = merged;
                    if previous != document {
                        let replaced = self
                            .database
                            .collection("clan")
                            .replace_one(doc! { "_id": clan_to_save.id.0 }, document)
                            .session(&mut *session)
                            .run()?;
                        if replaced.matched_count != 1 {
                            return Err(DatabaseError::InvalidData(
                                "Concurrent repository document change".into(),
                            ));
                        }
                    }
                } else {
                    let min_next = clan_to_save
                        .id
                        .0
                        .checked_add(1)
                        .ok_or_else(|| DatabaseError::InvalidData("Clan ID overflow".into()))?;
                    self.database
                        .collection("_nro_repository")
                        .update_one(
                            doc! { "_id": "state" },
                            doc! { "$max": { "next_clan_id": min_next } },
                        )
                        .session(&mut *session)
                        .run()?;
                    self.database
                        .collection("clan")
                        .insert_one(document)
                        .session(&mut *session)
                        .run()?;
                }
            }
            Ok(Ok(clan_to_save.id))
        });
        if matches!(&result, Err(DatabaseError::CommitUncertain(_))) {
            self.uncertain.store(true, Ordering::Release);
        }
        result.map_err(database_error)?
    }

    /// Atomically deletes a single clan document by `_id` in O(1).
    pub(super) fn delete_clan(
        &self,
        clan_id: nro_domain::ClanId,
    ) -> Result<(), PersistenceError> {
        self.ensure_certain()?;
        if clan_id.0 < 0 {
            return Err(invalid("cannot delete a negative clan id"));
        }
        let result = self.database.transaction(|session| {
            self.database
                .collection("clan")
                .delete_one(doc! { "_id": clan_id.0 })
                .session(&mut *session)
                .run()?;
            Ok(Ok(()))
        });
        if matches!(&result, Err(DatabaseError::CommitUncertain(_))) {
            self.uncertain.store(true, Ordering::Release);
        }
        result.map_err(database_error)?
    }

    pub(super) fn run_players<Value>(
        &self,
        config: &MongoDbConfig,
        accounts: impl IntoIterator<Item = AccountId>,
        operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        let ids: Vec<_> = accounts.into_iter().map(|account| account.0).collect();
        let scope = HashMap::from([
            ("accounts", doc! {"_id": {"$in": &ids}}),
            ("players", doc! {"account_id": {"$in": ids}}),
        ]);
        self.run_scoped(config, Some(&scope), false, operation)
    }

    pub(super) fn run_accounts<Value>(
        &self,
        config: &MongoDbConfig,
        filter: Document,
        operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        self.run_scoped(
            config,
            Some(&HashMap::from([("accounts", filter)])),
            false,
            operation,
        )
    }

    pub(super) fn run_consignment<Value>(
        &self,
        config: &MongoDbConfig,
        operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        self.run_scoped(
            config,
            Some(&HashMap::from([("consignment_market", doc! {})])),
            false,
            operation,
        )
    }

    pub(super) fn run_player_and_consignment<Value>(
        &self,
        config: &MongoDbConfig,
        account_id: AccountId,
        operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        let scope = HashMap::from([
            ("accounts", doc! { "_id": account_id.0 }),
            ("players", doc! { "account_id": account_id.0 }),
            ("consignment_market", doc! {}),
        ]);
        self.run_scoped(config, Some(&scope), false, operation)
    }

    pub(super) fn run_player_and_clan<Value>(
        &self,
        config: &MongoDbConfig,
        account_id: AccountId,
        clan_id: nro_domain::ClanId,
        operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        let allocate_clan_id = clan_id.0 == -1;
        let clan_filter = if clan_id.0 >= 0 {
            doc! { "_id": clan_id.0 }
        } else {
            // Sentinel filter that matches zero rows via `_id` index so creating a clan
            // never scans the `clan` collection.
            doc! { "_id": i64::MIN }
        };
        let scope = HashMap::from([
            ("accounts", doc! { "_id": account_id.0 }),
            ("players", doc! { "account_id": account_id.0 }),
            ("clan", clan_filter),
        ]);
        self.run_scoped(config, Some(&scope), allocate_clan_id, operation)
    }

    pub(super) fn connect(config: &MongoDbConfig) -> Result<Self, PersistenceError> {
        let database = MongoDatabase::connect(&MongoConfig {
            uri: config.connection_uri.clone(),
            database: config.database_name.clone(),
            ..MongoConfig::default()
        })
        .map_err(database_error)?;
        database.require_transactions().map_err(database_error)?;
        let names = database.collection_names().map_err(database_error)?;
        if !names.iter().any(|name| name == "accounts")
            || !names.iter().any(|name| name == "players")
        {
            return Err(invalid(
                "MongoDB has not been migrated; file fallback is disabled",
            ));
        }
        for name in COLLECTIONS {
            database.ensure_collection(name).map_err(database_error)?;
        }
        database
            .ensure_collection("_nro_repository")
            .map_err(database_error)?;
        database
            .collection("_nro_repository")
            .update_one(
                doc! {"_id":"state"},
                doc! {"$setOnInsert":{"revision":0_i64,"next_player_id":10000_i64,"next_clan_id":0_i64,"next_account_id":1_i64}},
            )
            .upsert(true)
            .run()
            .map_err(|error| unavailable(error.to_string()))?;
        for name in ["_nro_backups", "giftcode_claims"] {
            database.ensure_collection(name).map_err(database_error)?;
        }
        database
            .transaction(|session| {
                database
                    .collection("_nro_repository")
                    .update_one(doc! {"_id":"state"}, doc! {"$inc":{"revision":1_i64}})
                    .session(&mut *session)
                    .run()?;
                for (name, field, key, uppercase) in [
                    ("accounts", "username", "_nro_username_key", false),
                    ("players", "name", "_nro_name_key", false),
                    ("giftcode", "code", "_nro_code_key", true),
                ] {
                    if name == "giftcode" && !names.iter().any(|existing| existing == "giftcode") {
                        continue;
                    }
                    let mut cursor = database
                        .collection(name)
                        .find(doc! { key: { "$exists": false } })
                        .session(&mut *session)
                        .run()?;
                    while cursor.advance(&mut *session)? {
                        let row: Document = cursor.deserialize_current()?;
                        let Ok(raw_value) = row.get_str(field) else {
                            continue;
                        };
                        let value = if uppercase {
                            raw_value.trim().to_ascii_uppercase()
                        } else {
                            raw_value.to_lowercase()
                        };
                        if row.get_str(key).ok() != Some(&value) {
                            database
                                .collection(name)
                                .update_one(
                                    doc! {"_id":row.get("_id").cloned().unwrap()},
                                    doc! {"$set":{key:value}},
                                )
                                .session(&mut *session)
                                .run()?;
                        }
                    }
                }
                Ok(())
            })
            .map_err(database_error)?;
        for (name, key, index) in [
            ("accounts", "_nro_username_key", "unique_username"),
            ("players", "_nro_name_key", "unique_player_name"),
            ("players", "account_id", "unique_account_player"),
        ] {
            database
                .database()
                .run_command(doc! {"createIndexes":name,"indexes":[{"key":{key:1},"name":index,"unique":true,"partialFilterExpression":{key:{"$exists":true}}}]})
                .run()
                .map_err(|error| unavailable(error.to_string()))?;
        }
        // Secondary indexes to avoid collection scans & 32MB in-memory sorts.
        for name in COLLECTIONS {
            let _ = database
                .database()
                .run_command(doc! {
                    "createIndexes": name,
                    "indexes": [{
                        "key": { "_nro_import.order": 1, "_id": 1 },
                        "name": "nro_import_order",
                    }]
                })
                .run();
        }
        let _ = database
            .database()
            .run_command(doc! {
                "createIndexes": "accounts",
                "indexes": [{
                    "key": { "ip_address": 1 },
                    "name": "accounts_ip_idx",
                }]
            })
            .run();
        let _ = database
            .database()
            .run_command(doc! {
                "createIndexes": "giftcode",
                "indexes": [
                    { "key": { "code": 1 }, "name": "giftcode_code_idx" },
                    { "key": { "_nro_code_key": 1 }, "name": "giftcode_code_key_idx" },
                ]
            })
            .run();
        Ok(Self {
            database,
            uncertain: AtomicBool::new(false),
        })
    }

    fn run_scoped<Value>(
        &self,
        config: &MongoDbConfig,
        scope: Option<&HashMap<&str, Document>>,
        allocate_clan_id: bool,
        mut operation: impl FnMut(&MongoDbRepository) -> Result<Value, PersistenceError>,
    ) -> Result<Value, PersistenceError> {
        self.ensure_certain()?;
        let result = self.database.transaction(|session| {
            let allocated_clan_id = if allocate_clan_id {
                Some(self.allocate_counter(session, "next_clan_id", 0)?)
            } else {
                None
            };
            let state = if scope.is_some() {
                self.database
                    .collection("_nro_repository")
                    .find_one(doc! {"_id":"state"})
                    .session(&mut *session)
                    .run()?
            } else {
                self.database
                    .collection("_nro_repository")
                    .find_one_and_update(
                        doc! {"_id":"state"},
                        doc! {"$inc":{"revision":1_i64}},
                    )
                    .session(&mut *session)
                    .run()?
            }
            .ok_or_else(|| DatabaseError::InvalidData("Repository state is missing".into()))?;
            let mut original = HashMap::<&str, Vec<Document>>::new();
            let mut documents = HashMap::<&str, Vec<String>>::new();
            for name in COLLECTIONS {
                let mut rows = Vec::new();
                if let Some(filter) =
                    scope.map_or(Some(doc! {}), |filters| filters.get(name).cloned())
                {
                    let collection = self.database.collection(name);
                    let mut query = collection.find(filter);
                    if scope.is_none() || name == "consignment_market" {
                        query = query.sort(doc! {"_nro_import.order": 1, "_id": 1});
                    }
                    let mut cursor = query.session(&mut *session).run()?;
                    while cursor.advance(&mut *session)? {
                        rows.push(cursor.deserialize_current()?);
                    }
                    let lines = rows
                        .iter()
                        .map(nro_database::legacy_json)
                        .collect::<nro_database::Result<Vec<_>>>()?;
                    documents.insert(name, lines);
                    original.insert(name, rows);
                }
            }
            let mut repository = MongoDbRepository::new(config.clone());
            if let Some(account_lines) = documents.get("accounts") {
                repository.transaction_accounts = Some(RwLock::new(account_lines.clone()));
                *repository.accounts.write().unwrap() =
                    parse_account_documents(Path::new("MongoDB/accounts"), account_lines)
                        .map_err(domain_error)?;
            } else {
                repository.transaction_accounts = Some(RwLock::new(Vec::new()));
            }
            repository.native_next_account_id.store(
                state.get_i64("next_account_id").unwrap_or(1),
                Ordering::Relaxed,
            );
            let mut next_player_id = state.get_i64("next_player_id").unwrap_or(10000);
            if let Some(player_lines) = documents.get("players") {
                let account_ids: HashSet<_> = repository
                    .accounts
                    .read()
                    .unwrap()
                    .values()
                    .map(|(account, _)| account.id)
                    .collect();
                let stored_players = decode_player_documents(
                    player_lines,
                    Path::new("MongoDB/players"),
                    unix_time_millis(),
                )
                .map_err(domain_error)?;
                for stored in stored_players {
                    let player = stored.snapshot;
                    if !account_ids.contains(&player.account_id) {
                        return Err(DatabaseError::InvalidData(
                            "Player references an unknown account".into(),
                        ));
                    }
                    next_player_id = next_player_id.max(
                        player
                            .id
                            .0
                            .checked_add(1)
                            .ok_or_else(|| DatabaseError::InvalidData("Player ID overflow".into()))?,
                    );
                    repository
                        .versions
                        .write()
                        .unwrap()
                        .insert(player.account_id, player.version);
                    repository
                        .player_id_index
                        .write()
                        .unwrap()
                        .insert(player.id, player.account_id);
                    repository
                        .player_name_index
                        .write()
                        .unwrap()
                        .insert(crate::player_name_key(&player.name), player.account_id);
                    repository
                        .player_extras
                        .write()
                        .unwrap()
                        .insert(player.account_id, stored.extras);
                    repository
                        .players
                        .write()
                        .unwrap()
                        .insert(player.account_id, player);
                }
            }
            repository
                .next_player_id
                .store(next_player_id, Ordering::Relaxed);
            let mut next_clan_id = allocated_clan_id
                .unwrap_or_else(|| state.get_i64("next_clan_id").unwrap_or(0));
            if let Some(clan_lines) = documents.get("clan") {
                for line in clan_lines {
                    let clan = parse_clan_line(line)
                        .ok_or_else(|| DatabaseError::InvalidData("Invalid clan document".into()))?;
                    if allocated_clan_id.is_none() {
                        next_clan_id = next_clan_id.max(
                            clan.id
                                .0
                                .checked_add(1)
                                .ok_or_else(|| DatabaseError::InvalidData("Clan ID overflow".into()))?,
                        );
                    }
                    repository.clans.write().unwrap().insert(clan.id, clan);
                }
            }
            repository.next_clan_id.store(next_clan_id, Ordering::Relaxed);
            if let Some(consignment_lines) = documents.get("consignment_market") {
                for line in consignment_lines {
                    repository.consignment.write().unwrap().push(
                        parse_consignment_line(line).ok_or_else(|| {
                            DatabaseError::InvalidData("Invalid consignment document".into())
                        })?,
                    );
                }
            }
            let original_codes: HashMap<_, HashSet<_>> = repository
                .players
                .read()
                .unwrap()
                .iter()
                .map(|(account, player)| {
                    (
                        *account,
                        player
                            .used_gift_codes
                            .iter()
                            .map(|code| code.trim().to_ascii_uppercase())
                            .collect(),
                    )
                })
                .collect();
            let result = operation(&repository);
            if result.is_err() {
                return Ok(result);
            }
            for (account, player) in repository.players.read().unwrap().iter() {
                for code in &player.used_gift_codes {
                    let code = code.trim().to_ascii_uppercase();
                    if original_codes
                        .get(account)
                        .is_some_and(|codes| codes.contains(&code))
                    {
                        continue;
                    }
                    let mut found = self
                        .database
                        .collection("giftcode")
                        .find_one(doc! { "$or": [{ "_nro_code_key": &code }, { "code": &code }] })
                        .session(&mut *session)
                        .run()?;
                    if found.is_none() {
                        let mut cursor = self
                            .database
                            .collection("giftcode")
                            .find(doc! {})
                            .session(&mut *session)
                            .run()?;
                        while cursor.advance(&mut *session)? {
                            let row: Document = cursor.deserialize_current()?;
                            if row
                                .get_str("code")
                                .is_ok_and(|stored| stored.trim().eq_ignore_ascii_case(&code))
                            {
                                found = Some(row);
                                break;
                            }
                        }
                    }
                    let gift = found.ok_or_else(|| {
                        DatabaseError::InvalidData("Gift code no longer exists".into())
                    })?;
                    let count = gift
                        .get("count_left")
                        .and_then(|value| value.as_i64().or_else(|| value.as_i32().map(i64::from)))
                        .ok_or_else(|| DatabaseError::InvalidData("Invalid gift code count".into()))?;
                    if count == 0 {
                        return Err(DatabaseError::InvalidData(
                            "Gift code is exhausted".into(),
                        ));
                    }
                    if count > 0 {
                        self.database
                            .collection("giftcode")
                            .update_one(
                                doc! {"_id":gift.get("_id").cloned().unwrap()},
                                doc! {"$inc":{"count_left":-1_i64}},
                            )
                            .session(&mut *session)
                            .run()?;
                    }
                    self.database
                        .collection("giftcode_claims")
                        .insert_one(doc! {
                            "_id": format!("{}:{code}", player.id.0),
                            "player_id": player.id.0,
                            "account_id": account.0,
                            "code": code,
                            "created_at": nro_database::bson::DateTime::now()
                        })
                        .session(&mut *session)
                        .run()?;
                }
            }
            for name in COLLECTIONS {
                let Some(original_rows) = original.get(name) else {
                    continue;
                };
                let lines: Vec<String> = match name {
                    "accounts" => repository
                        .transaction_accounts
                        .as_ref()
                        .unwrap()
                        .read()
                        .unwrap()
                        .clone(),
                    "players" => repository
                        .players
                        .read()
                        .unwrap()
                        .values()
                        .map(|player| {
                            encode_stored_player(player, &repository.player_extras.read().unwrap())
                        })
                        .collect(),
                    "clan" => repository
                        .clans
                        .read()
                        .unwrap()
                        .values()
                        .map(encode_clan_document)
                        .collect(),
                    "consignment_market" => repository
                        .consignment
                        .read()
                        .unwrap()
                        .iter()
                        .map(encode_consignment_record)
                        .collect(),
                    _ => continue,
                };
                let indexed: HashMap<_, _> = original_rows
                    .iter()
                    .filter_map(|row| row.get("_id").map(|id| (id.to_string(), row)))
                    .collect();
                let mut retained = HashSet::new();
                for line in &lines {
                    let mut document = parse_json_to_doc(line)?;
                    let id = document
                        .get("_id")
                        .cloned()
                        .ok_or_else(|| DatabaseError::InvalidData("Document has no ID".into()))?;
                    retained.insert(id.to_string());
                    let previous = indexed.get(&id.to_string()).copied();
                    if let Some(previous) = previous {
                        let mut merged = previous.clone();
                        merged.extend(document);
                        document = merged;
                    }
                    if name == "accounts" {
                        document.insert(
                            "_nro_username_key",
                            document.get_str("username").unwrap_or("").to_lowercase(),
                        );
                    }
                    if name == "players" {
                        document.insert(
                            "_nro_name_key",
                            crate::player_name_key(document.get_str("name").unwrap_or("")),
                        );
                    }
                    let unchanged = previous == Some(&document);
                    if !unchanged {
                        if let Some(previous) = previous {
                            let mut filter = doc! {"_id": id};
                            if name == "players" {
                                filter.insert(
                                    "version",
                                    previous
                                        .get("version")
                                        .cloned()
                                        .unwrap_or_else(|| doc! {"$exists": false}.into()),
                                );
                            }
                            let replaced = self
                                .database
                                .collection(name)
                                .replace_one(filter, document)
                                .session(&mut *session)
                                .run()?;
                            if replaced.matched_count != 1 {
                                return Err(DatabaseError::InvalidData(
                                    "Concurrent repository document change".into(),
                                ));
                            }
                        } else {
                            self.database
                                .collection(name)
                                .insert_one(document)
                                .session(&mut *session)
                                .run()?;
                        }
                    }
                }
                let deleted: Vec<_> = original_rows
                    .iter()
                    .filter_map(|row| row.get("_id"))
                    .filter(|id| !retained.contains(&id.to_string()))
                    .cloned()
                    .collect();
                if !deleted.is_empty() {
                    self.database
                        .collection(name)
                        .delete_many(doc! {"_id":{"$in":deleted}})
                        .session(&mut *session)
                        .run()?;
                }
            }
            if scope.is_none() {
                let next_account_id = repository
                    .accounts
                    .read()
                    .unwrap()
                    .values()
                    .map(|(account, _)| account.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1)
                    .max(repository.native_next_account_id.load(Ordering::Relaxed));
                self.database
                    .collection("_nro_repository")
                    .update_one(
                        doc! {"_id":"state"},
                        doc! {
                            "$set": {
                                "next_player_id": repository.next_player_id.load(Ordering::Relaxed),
                                "next_clan_id": repository.next_clan_id.load(Ordering::Relaxed),
                                "next_account_id": next_account_id,
                            }
                        },
                    )
                    .session(&mut *session)
                    .run()?;
            }
            Ok(result)
        });
        if matches!(&result, Err(DatabaseError::CommitUncertain(_))) {
            self.uncertain.store(true, Ordering::Release);
        }
        result.map_err(database_error)?
    }

    pub(super) fn backup(&self, path: &Path, restore: bool) -> Result<(), PersistenceError> {
        let id = format!("repository:{}", path.display());
        self.database
            .transaction(|session| {
                self.database
                    .collection("_nro_repository")
                    .update_one(doc! {"_id":"state"}, doc! {"$inc":{"revision":1_i64}})
                    .session(&mut *session)
                    .run()?;
                if restore {
                    let backup = self
                        .database
                        .collection("_nro_backups")
                        .find_one(doc! {"_id":&id})
                        .session(&mut *session)
                        .run()?
                        .ok_or_else(|| {
                            DatabaseError::InvalidData(
                                "MongoDB repository backup does not exist".into(),
                            )
                        })?;
                    let collections = backup
                        .get_document("collections")
                        .map_err(|error| DatabaseError::InvalidData(error.to_string()))?;
                    for name in COLLECTIONS {
                        let rows = collections
                            .get_array(name)
                            .map_err(|error| DatabaseError::InvalidData(error.to_string()))?
                            .iter()
                            .map(|value| {
                                value.as_document().cloned().ok_or_else(|| {
                                    DatabaseError::InvalidData("Invalid backup document".into())
                                })
                            })
                            .collect::<nro_database::Result<Vec<_>>>()?;
                        self.database
                            .collection(name)
                            .delete_many(doc! {})
                            .session(&mut *session)
                            .run()?;
                        if !rows.is_empty() {
                            self.database
                                .collection(name)
                                .insert_many(rows)
                                .session(&mut *session)
                                .run()?;
                        }
                    }
                } else {
                    let mut collections = Document::new();
                    for name in COLLECTIONS {
                        let mut cursor = self
                            .database
                            .collection(name)
                            .find(doc! {})
                            .session(&mut *session)
                            .run()?;
                        let mut rows = Vec::<nro_database::bson::Bson>::new();
                        while cursor.advance(&mut *session)? {
                            rows.push(cursor.deserialize_current()?.into());
                        }
                        collections.insert(name, rows);
                    }
                    self.database
                        .collection("_nro_backups")
                        .replace_one(
                            doc! {"_id":&id},
                            doc! {"_id":&id,"collections":collections,"created_at":nro_database::bson::DateTime::now()},
                        )
                        .upsert(true)
                        .session(&mut *session)
                        .run()?;
                }
                Ok(())
            })
            .map_err(database_error)
    }
}
