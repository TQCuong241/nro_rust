use crate::{
    DatabaseError, MongoConfig, MongoDatabase,
    bson::{Document, doc},
};
use std::{io, path::Path, sync::OnceLock};
static DATABASE: OnceLock<MongoDatabase> = OnceLock::new();
fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
pub fn configure(config: &MongoConfig) -> io::Result<()> {
    if DATABASE.get().is_some() {
        return Ok(());
    }
    let database = MongoDatabase::connect(config).map_err(io_error)?;
    database.require_transactions().map_err(io_error)?;
    for name in [
        "_nro_state",
        "_nro_backups",
        "_nro_repository",
        "_nro_admin_commands",
    ] {
        database.ensure_collection(name).map_err(io_error)?;
    }
    database
        .collection("_nro_repository")
        .update_one(
            doc! {"_id":"state"},
            doc! {"$setOnInsert":{"revision":0_i64}},
        )
        .upsert(true)
        .run()
        .map_err(io_error)?;
    DATABASE
        .set(database)
        .map_err(|_| io::Error::other("MongoDB storage already configured"))
}
pub fn database() -> Option<&'static MongoDatabase> {
    DATABASE.get()
}
pub fn enabled() -> bool {
    DATABASE.get().is_some()
}
fn collection_path(path: &Path) -> Option<String> {
    let parent = path.parent()?.file_name()?.to_str()?;
    if parent != "mongodb" {
        return None;
    }
    let name = path.file_name()?.to_str()?.strip_suffix(".json")?;
    crate::validate_collection_name(name).ok()?;
    Some(name.to_owned())
}
fn state_key(path: &Path) -> String {
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    format!("{parent}/{filename}")
}
pub fn read(path: &Path) -> io::Result<String> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    if let Some(name) = collection_path(path) {
        if !database
            .collection_names()
            .map_err(io_error)?
            .contains(&name)
        {
            return Err(io::ErrorKind::NotFound.into());
        }
        return database
            .read_collection(&name)
            .map_err(io_error)?
            .iter()
            .map(crate::legacy_json)
            .collect::<crate::Result<Vec<_>>>()
            .map(|rows| rows.join("\n"))
            .map_err(io_error);
    }
    let document = database
        .collection("_nro_state")
        .find_one(doc! {"_id":state_key(path)})
        .run()
        .map_err(io_error)?
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    document
        .get_str("body")
        .map(str::to_owned)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
}
pub fn write(path: &Path, body: &str) -> io::Result<()> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    if let Some(name) = collection_path(path) {
        return replace_collection(
            &name,
            &body
                .lines()
                .filter(|row| !row.trim().is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        );
    }
    database
        .collection("_nro_state")
        .update_one(
            doc! {"_id":state_key(path)},
            doc! {"$set":{"body":body,"updated_at":crate::bson::DateTime::now()}},
        )
        .upsert(true)
        .run()
        .map_err(io_error)?;
    Ok(())
}
pub fn remove(path: &Path) -> io::Result<()> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    database
        .collection("_nro_state")
        .delete_one(doc! {"_id":state_key(path)})
        .run()
        .map_err(io_error)?;
    Ok(())
}
pub fn collection_lines(name: &str) -> io::Result<Vec<String>> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    crate::validate_collection_name(name).map_err(io_error)?;
    database
        .read_collection(name)
        .map_err(io_error)?
        .iter()
        .map(crate::legacy_json)
        .collect::<crate::Result<Vec<_>>>()
        .map_err(io_error)
}
pub fn replace_collection(name: &str, lines: &[String]) -> io::Result<()> {
    replace_collection_checked(name, lines, None, None).map(|_| ())
}
pub fn replace_collection_checked(
    name: &str,
    lines: &[String],
    expected: Option<&[String]>,
    backup_action: Option<&str>,
) -> io::Result<Option<String>> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    crate::validate_collection_name(name).map_err(io_error)?;
    if name.starts_with('_') {
        return Err(io::Error::other("Reserved collection"));
    }
    let documents = lines
        .iter()
        .enumerate()
        .map(|(order, line)| {
            let fields: serde_json::Map<String, serde_json::Value> = serde_json::from_str(line)
                .map_err(|error| DatabaseError::InvalidData(error.to_string()))?;
            let document = Document::try_from(fields)
                .map_err(|error| DatabaseError::InvalidData(error.to_string()))?;
            let mut document = crate::prepare_document(name, order, document)?;
            if name == "accounts" {
                document.insert(
                    "_nro_username_key",
                    document.get_str("username").unwrap_or("").to_lowercase(),
                );
            }
            if name == "players" {
                document.insert(
                    "_nro_name_key",
                    document.get_str("name").unwrap_or("").trim().to_lowercase(),
                );
            }
            Ok(document)
        })
        .collect::<crate::Result<Vec<_>>>()
        .map_err(io_error)?;
    database.ensure_collection(name).map_err(io_error)?;
    let backup_id = backup_action.map(|action| {
        format!(
            "{name}-{}-{action}",
            crate::bson::oid::ObjectId::new().to_hex()
        )
    });
    database.transaction(|session| {
        database.collection("_nro_repository").update_one(doc!{"_id":"state"},doc!{"$inc":{"revision":1_i64}}).session(&mut *session).run()?;
        let mut cursor = database.collection(name).find(doc!{}).sort(doc!{"_nro_import.order":1,"_id":1}).session(&mut *session).run()?;
        let mut current = Vec::new();
        while cursor.advance(&mut *session)? { current.push(crate::legacy_json(&cursor.deserialize_current()?)?); }
        if expected.is_some_and(|expected| expected != current.as_slice()) {
            return Err(DatabaseError::InvalidData("Collection changed concurrently; reload before editing".into()));
        }
        if let Some(id) = &backup_id {
            database.collection("_nro_backups").insert_one(doc!{"_id":id,"collection":name,"action":backup_action.unwrap_or("update"),"lines":&current,"created_at":crate::bson::DateTime::now()}).session(&mut *session).run()?;
        }
        database.collection(name).delete_many(doc!{}).session(&mut *session).run()?;
        if !documents.is_empty() { database.collection(name).insert_many(documents.clone()).session(&mut *session).run()?; }
        Ok(backup_id.clone())
    }).map_err(io_error)
}
pub fn save_backup(name: &str, lines: &[String], action: &str) -> io::Result<String> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    let id = format!(
        "{name}-{}-{action}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    database.collection("_nro_backups").insert_one(doc!{"_id":&id,"collection":name,"action":action,"lines":lines,"created_at":crate::bson::DateTime::now()}).run().map_err(io_error)?;
    Ok(id)
}

pub fn exists(path: &Path) -> io::Result<bool> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    if let Some(name) = collection_path(path) {
        return Ok(database
            .collection_names()
            .map_err(io_error)?
            .contains(&name));
    }
    Ok(database
        .collection("_nro_state")
        .find_one(doc! {"_id":state_key(path)})
        .run()
        .map_err(io_error)?
        .is_some())
}
pub fn append_json(collection: &str, body: &str) -> io::Result<()> {
    let database = DATABASE
        .get()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))?;
    crate::validate_collection_name(collection).map_err(io_error)?;
    if collection.starts_with('_') {
        return Err(io::Error::other("Reserved collection"));
    }
    let fields: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(body).map_err(io_error)?;
    let document = Document::try_from(fields).map_err(io_error)?;
    database
        .collection(collection)
        .insert_one(document)
        .run()
        .map_err(io_error)?;
    Ok(())
}
