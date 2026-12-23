use crate::{DatabaseError, MongoDatabase, Result, validate_collection_name};
use mongodb::bson::{Bson, DateTime, Document, doc};
use serde::{
    Deserialize,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fmt, fs, path::Path};

const IMPORT_FIELD: &str = "_nro_import";
const MANIFEST_COLLECTION: &str = "_nro_migrations";
const MANIFEST_ID: &str = "ndjson-v1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollectionImport {
    pub name: String,
    pub documents: usize,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportReport {
    pub collections: Vec<CollectionImport>,
    pub documents: usize,
    pub fingerprint: String,
}

struct PlannedCollection {
    report: CollectionImport,
    documents: Vec<Document>,
}

pub struct ImportPlan {
    collections: Vec<PlannedCollection>,
    report: ImportReport,
}

impl ImportPlan {
    #[allow(clippy::case_sensitive_file_extension_comparisons)]
    pub fn from_directory(source: &Path) -> Result<Self> {
        let directory = if source.join("mongodb").is_dir() {
            source.join("mongodb")
        } else {
            source.to_path_buf()
        };
        let mut paths = fs::read_dir(&directory)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        for path in &paths {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if path.is_file()
                && (name.ends_with(".transaction")
                    || name.ends_with(".prepared")
                    || name.ends_with(".tmp")
                    || (name == "players.journal" && path.metadata()?.len() > 0))
            {
                return Err(invalid(format!(
                    "Pending legacy persistence state in {name}; recover and compact an offline backup before importing"
                )));
            }
        }
        paths.retain(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension == "json")
        });
        paths.sort();
        if paths.is_empty() {
            return Err(DatabaseError::InvalidData(
                "No NDJSON collections found in import source".to_owned(),
            ));
        }
        let mut collections = Vec::new();
        for path in paths {
            let name = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or_else(|| invalid("Invalid UTF-8 collection filename"))?;
            validate_collection_name(name)?;
            if name.starts_with("_nro_") {
                return Err(invalid(
                    "Import filenames cannot use the internal _nro_ namespace",
                ));
            }
            let content = fs::read_to_string(&path)?;
            let mut documents = Vec::new();
            let mut ids = HashSet::new();
            for (line_index, line) in content.trim_start_matches('\u{feff}').lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let document = parse_document(name, line_index + 1, line)?;
                let document = prepare_document(name, documents.len(), document)?;
                let identity = serde_json::to_string(
                    &document
                        .get("_id")
                        .expect("prepared ID")
                        .clone()
                        .into_relaxed_extjson(),
                )
                .map_err(|error| invalid(error.to_string()))?;
                if !ids.insert(identity) {
                    return Err(invalid(format!(
                        "{name}: duplicate MongoDB identity at document {}",
                        documents.len() + 1
                    )));
                }
                if mongodb::bson::to_vec(&document)
                    .map_err(|error| invalid(error.to_string()))?
                    .len()
                    > 16 * 1024 * 1024
                {
                    return Err(invalid(format!(
                        "{name}: document exceeds MongoDB's 16 MiB limit"
                    )));
                }
                documents.push(document);
            }
            let report = CollectionImport {
                name: name.to_owned(),
                documents: documents.len(),
                sha256: fingerprint(&documents)?,
            };
            collections.push(PlannedCollection { report, documents });
        }
        let mut hasher = Sha256::new();
        let mut document_count = 0;
        for collection in &collections {
            hasher.update(collection.report.name.as_bytes());
            hasher.update([0]);
            hasher.update((collection.report.documents as u64).to_le_bytes());
            hasher.update(collection.report.sha256.as_bytes());
            document_count += collection.documents.len();
        }
        let report = ImportReport {
            collections: collections
                .iter()
                .map(|collection| collection.report.clone())
                .collect(),
            documents: document_count,
            fingerprint: format!("{:x}", hasher.finalize()),
        };
        Ok(Self {
            collections,
            report,
        })
    }

    #[must_use]
    pub fn report(&self) -> &ImportReport {
        &self.report
    }

    pub fn verify(&self, database: &MongoDatabase) -> Result<ImportReport> {
        let names = database.collection_names()?;
        for collection in &self.collections {
            if !names.contains(&collection.report.name) {
                return Err(invalid(format!(
                    "MongoDB collection {} is missing",
                    collection.report.name
                )));
            }
            let documents = database.read_collection(&collection.report.name)?;
            verify_documents(&collection.report, &documents)?;
        }
        Ok(self.report.clone())
    }

    pub fn import(&self, database: &MongoDatabase) -> Result<ImportReport> {
        for collection in &self.collections {
            database.ensure_collection(&collection.report.name)?;
        }
        database.ensure_collection(MANIFEST_COLLECTION)?;
        let manifests = database.collection(MANIFEST_COLLECTION);
        let has_tx = database.require_transactions().is_ok();
        if has_tx {
            let result = database.transaction(|session| {
                if let Some(manifest) = manifests.find_one(doc! { "_id": MANIFEST_ID }).session(&mut *session).run()? {
                    if manifest.get_str("fingerprint").ok() != Some(self.report.fingerprint.as_str()) {
                        return Err(invalid("This database has already imported a different data set; refusing to overwrite it"));
                    }
                }
                for planned in &self.collections {
                    let collection = database.collection(&planned.report.name);
                    let existing = {
                        let mut cursor = collection.find(doc! {}).sort(doc! { "_nro_import.order": 1, "_id": 1 })
                            .session(&mut *session).run()?;
                        cursor.iter(&mut *session).collect::<mongodb::error::Result<Vec<_>>>()?
                    };
                    if existing.is_empty() && !planned.documents.is_empty() {
                        collection.insert_many(planned.documents.clone()).session(&mut *session).run()?;
                    } else {
                        verify_documents(&planned.report, &existing)?;
                    }
                }
                let collections: Vec<_> = self.report.collections.iter().map(|collection| doc! {
                    "name": &collection.name,
                    "documents": i64::try_from(collection.documents).expect("collection count fits i64"),
                    "sha256": &collection.sha256,
                }).collect();
                let manifest = doc! {
                    "_id": MANIFEST_ID,
                    "schema_version": 1,
                    "state": "complete",
                    "fingerprint": &self.report.fingerprint,
                    "collections": collections,
                    "verified_at": DateTime::now(),
                };
                manifests.replace_one(doc! { "_id": MANIFEST_ID }, manifest).upsert(true).session(&mut *session).run()?;
                Ok(())
            });
            match result {
                Ok(()) => self.verify(database),
                Err(DatabaseError::CommitUncertain(error)) => {
                    let manifest = manifests.find_one(doc! { "_id": MANIFEST_ID }).run()?;
                    if manifest
                        .as_ref()
                        .and_then(|value| value.get_str("fingerprint").ok())
                        == Some(self.report.fingerprint.as_str())
                    {
                        self.verify(database)
                    } else {
                        Err(DatabaseError::CommitUncertain(error))
                    }
                }
                Err(error) => Err(error),
            }
        } else {
            // Direct collection import for standalone MongoDB
            if let Some(manifest) = manifests.find_one(doc! { "_id": MANIFEST_ID }).run()? {
                if manifest.get_str("fingerprint").ok() != Some(self.report.fingerprint.as_str()) {
                    return Err(invalid(
                        "This database has already imported a different data set; refusing to overwrite it",
                    ));
                }
            }
            for planned in &self.collections {
                let collection = database.collection(&planned.report.name);
                let existing = {
                    let cursor = collection
                        .find(doc! {})
                        .sort(doc! { "_nro_import.order": 1, "_id": 1 })
                        .run()?;
                    cursor.collect::<mongodb::error::Result<Vec<_>>>()?
                };
                if existing.is_empty() && !planned.documents.is_empty() {
                    collection.insert_many(planned.documents.clone()).run()?;
                } else {
                    verify_documents(&planned.report, &existing)?;
                }
            }
            let collections: Vec<_> = self.report.collections.iter().map(|collection| doc! {
                "name": &collection.name,
                "documents": i64::try_from(collection.documents).expect("collection count fits i64"),
                "sha256": &collection.sha256,
            }).collect();
            let manifest = doc! {
                "_id": MANIFEST_ID,
                "schema_version": 1,
                "state": "complete",
                "fingerprint": &self.report.fingerprint,
                "collections": collections,
                "verified_at": DateTime::now(),
            };
            manifests
                .replace_one(doc! { "_id": MANIFEST_ID }, manifest)
                .upsert(true)
                .run()?;
            self.verify(database)
        }
    }
}

pub fn legacy_document(document: &Document) -> Result<Document> {
    let mut legacy = document.clone();
    legacy.remove("_nro_username_key");
    legacy.remove("_nro_name_key");
    if let Some(metadata) = legacy.remove(IMPORT_FIELD) {
        let metadata = metadata
            .as_document()
            .ok_or_else(|| invalid("Invalid MongoDB import metadata"))?;
        if metadata
            .get_bool("had_id")
            .map_err(|_| invalid("Invalid original ID metadata"))?
        {
            let identity = metadata
                .get("original_id")
                .ok_or_else(|| invalid("Missing original ID metadata"))?;
            legacy.insert("_id", identity.clone());
        } else {
            legacy.remove("_id");
        }
    }
    Ok(legacy)
}

pub fn legacy_json(document: &Document) -> Result<String> {
    let mut value = Bson::Document(legacy_document(document)?).into_relaxed_extjson();
    value.sort_all_objects();
    serde_json::to_string(&value).map_err(|error| invalid(error.to_string()))
}

fn verify_documents(expected: &CollectionImport, documents: &[Document]) -> Result<()> {
    if documents.len() != expected.documents || fingerprint(documents)? != expected.sha256 {
        return Err(invalid(format!(
            "{}: MongoDB documents differ from the source; no existing data will be overwritten",
            expected.name
        )));
    }
    Ok(())
}

fn fingerprint(documents: &[Document]) -> Result<String> {
    let mut hasher = Sha256::new();
    for document in documents {
        let canonical = legacy_json(document)?;
        hasher.update((canonical.len() as u64).to_le_bytes());
        hasher.update(canonical.as_bytes());
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn prepare_document(
    collection: &str,
    order: usize,
    mut document: Document,
) -> Result<Document> {
    if document.contains_key(IMPORT_FIELD) {
        return Err(invalid(format!(
            "{collection}: source uses reserved field {IMPORT_FIELD}"
        )));
    }
    let original_id = document.get("_id").cloned();
    let identity = if collection == "skill_template" {
        Bson::Document(doc! {
            "nclass_id": document.get("nclass_id").cloned().ok_or_else(|| invalid("skill_template requires nclass_id"))?,
            "skill_id": original_id.clone().ok_or_else(|| invalid("skill_template requires _id"))?,
        })
    } else if let Some(identity) = &original_id {
        identity.clone()
    } else if collection == "head_avatar" {
        document
            .get("head_id")
            .cloned()
            .ok_or_else(|| invalid("head_avatar requires head_id"))?
    } else if collection == "adminpanel" {
        Bson::String("default".to_owned())
    } else {
        Bson::String(format!("legacy-row-{order}"))
    };
    if matches!(
        identity,
        Bson::Array(_) | Bson::Double(_) | Bson::RegularExpression(_) | Bson::Undefined
    ) {
        return Err(invalid(format!(
            "{collection}: unsupported or ambiguous document identity"
        )));
    }
    document.insert("_id", identity);
    document.insert(
        IMPORT_FIELD,
        doc! {
            "order": i64::try_from(order).map_err(|_| invalid("Import document order overflow"))?,
            "had_id": original_id.is_some(),
            "original_id": original_id.unwrap_or(Bson::Null),
        },
    );
    Ok(document)
}

fn parse_document(collection: &str, line: usize, json: &str) -> Result<Document> {
    let mut parser = serde_json::Deserializer::from_str(json);
    let StrictValue(value) = StrictValue::deserialize(&mut parser)
        .map_err(|error| invalid(format!("{collection}:{line}: {error}")))?;
    parser
        .end()
        .map_err(|error| invalid(format!("{collection}:{line}: {error}")))?;
    let Value::Object(fields) = value else {
        return Err(invalid(format!(
            "{collection}:{line}: each row must be a JSON object"
        )));
    };
    Document::try_from(fields).map_err(|error| invalid(format!("{collection}:{line}: {error}")))
}

fn invalid(reason: impl Into<String>) -> DatabaseError {
    DatabaseError::InvalidData(reason.into())
}

struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<Deserializer: de::Deserializer<'de>>(
        deserializer: Deserializer,
    ) -> std::result::Result<Self, Deserializer::Error> {
        struct StrictVisitor;
        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictValue;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("JSON without duplicate keys")
            }
            fn visit_bool<Error: de::Error>(
                self,
                value: bool,
            ) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::Bool(value)))
            }
            fn visit_i64<Error: de::Error>(
                self,
                value: i64,
            ) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::Number(value.into())))
            }
            fn visit_u64<Error: de::Error>(
                self,
                value: u64,
            ) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::Number(value.into())))
            }
            fn visit_f64<Error: de::Error>(
                self,
                value: f64,
            ) -> std::result::Result<Self::Value, Error> {
                Number::from_f64(value)
                    .map(|value| StrictValue(Value::Number(value)))
                    .ok_or_else(|| Error::custom("non-finite number"))
            }
            fn visit_str<Error: de::Error>(
                self,
                value: &str,
            ) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::String(value.to_owned())))
            }
            fn visit_string<Error: de::Error>(
                self,
                value: String,
            ) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::String(value)))
            }
            fn visit_unit<Error: de::Error>(self) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::Null))
            }
            fn visit_none<Error: de::Error>(self) -> std::result::Result<Self::Value, Error> {
                Ok(StrictValue(Value::Null))
            }
            fn visit_seq<Sequence: SeqAccess<'de>>(
                self,
                mut sequence: Sequence,
            ) -> std::result::Result<Self::Value, Sequence::Error> {
                let mut values = Vec::new();
                while let Some(StrictValue(value)) = sequence.next_element()? {
                    values.push(value);
                }
                Ok(StrictValue(Value::Array(values)))
            }
            fn visit_map<Mapping: MapAccess<'de>>(
                self,
                mut mapping: Mapping,
            ) -> std::result::Result<Self::Value, Mapping::Error> {
                let mut values = Map::new();
                while let Some(key) = mapping.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(de::Error::custom(format!("duplicate JSON field {key}")));
                    }
                    let StrictValue(value) = mapping.next_value()?;
                    values.insert(key, value);
                }
                Ok(StrictValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(StrictVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_duplicate_keys_in_objects_and_nested_arrays() {
        for source in [
            r#"{"_id":1,"_id":2}"#,
            r#"{"_id":1,"nested":[{"gold":1,"gold":2}]}"#,
            r#"{"_id":1} garbage"#,
            "[]",
        ] {
            assert!(parse_document("players", 1, source).is_err());
        }
    }

    #[test]
    fn preserves_large_currency_values_and_nested_fields() {
        let source = r#"{"_id":1,"gold":9223372036854775807,"extras":{"value":[1,2,null]}}"#;
        let original = parse_document("players", 1, source).unwrap();
        let stored = prepare_document("players", 0, original.clone()).unwrap();
        assert_eq!(legacy_document(&stored).unwrap(), original);
        assert_eq!(stored.get_i64("gold").unwrap(), i64::MAX);
    }

    #[test]
    fn fingerprints_ignore_mongodb_field_reordering_but_preserve_array_order() {
        let first = doc! { "class_id": 0, "_id": 1, "nested": { "second": 2, "first": 1 }, "steps": [1, 2] };
        let reordered = doc! { "_id": 1, "nested": { "first": 1, "second": 2 }, "class_id": 0, "steps": [1, 2] };
        let different = doc! { "_id": 1, "nested": { "first": 1, "second": 2 }, "class_id": 0, "steps": [2, 1] };
        assert_eq!(
            fingerprint(std::slice::from_ref(&first)).unwrap(),
            fingerprint(&[reordered]).unwrap()
        );
        assert_ne!(
            fingerprint(&[first]).unwrap(),
            fingerprint(&[different]).unwrap()
        );
    }

    #[test]
    fn skill_ids_include_class_and_legacy_roundtrip_retains_original_id() {
        let earth = parse_document("skill_template", 1, r#"{"nclass_id":0,"_id":1}"#).unwrap();
        let namek = parse_document("skill_template", 2, r#"{"nclass_id":1,"_id":1}"#).unwrap();
        let earth_stored = prepare_document("skill_template", 0, earth.clone()).unwrap();
        let namek_stored = prepare_document("skill_template", 1, namek.clone()).unwrap();
        assert_ne!(earth_stored.get("_id"), namek_stored.get("_id"));
        assert_eq!(legacy_document(&earth_stored).unwrap(), earth);
        assert_eq!(legacy_document(&namek_stored).unwrap(), namek);
    }

    #[test]
    fn synthetic_ids_do_not_leak_into_legacy_records() {
        for collection in ["task_sub_template", "adminpanel"] {
            let original = doc! { "name": "first step" };
            let stored = prepare_document(collection, 17, original.clone()).unwrap();
            assert!(stored.contains_key("_id"));
            assert_eq!(legacy_document(&stored).unwrap(), original);
        }
    }

    #[test]
    fn current_game_data_passes_complete_import_preflight() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb");
        let plan = ImportPlan::from_directory(&root).unwrap();
        assert_eq!(plan.report.collections.len(), 43);
        assert!(plan.report.documents > 8_000);
        assert_eq!(plan.report.fingerprint.len(), 64);
        assert_eq!(
            plan.report
                .collections
                .iter()
                .find(|collection| collection.name == "skill_template")
                .unwrap()
                .documents,
            27
        );
        assert_eq!(
            plan.report
                .collections
                .iter()
                .find(|collection| collection.name == "consignment_market")
                .unwrap()
                .documents,
            0
        );
    }
}
