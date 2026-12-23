use super::*;
use nro_database::{
    bson::{DateTime, doc},
    storage,
};
use std::sync::OnceLock;

fn owner() -> &'static str {
    static OWNER: OnceLock<String> = OnceLock::new();
    OWNER.get_or_init(|| {
        format!(
            "{}-{}",
            std::process::id(),
            nro_database::bson::oid::ObjectId::new().to_hex()
        )
    })
}
fn commands() -> nro_database::sync::Collection<nro_database::bson::Document> {
    storage::database()
        .expect("MongoDB configured")
        .collection("_nro_admin_commands")
}
fn failure(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) fn submit(
    action: &str,
    fields: &BTreeMap<String, String>,
    request_id: Option<&str>,
    timeout: Duration,
) -> io::Result<String> {
    let id = request_id
        .map(str::to_owned)
        .unwrap_or_else(next_command_id);
    validate_token("command id", &id)?;
    let command = AdminRuntimeCommand {
        id: id.clone(),
        action: action.to_owned(),
        fields: fields.clone(),
    };
    let body = encode_command(&command);
    if body.len() as u64 > MAX_COMMAND_BYTES {
        return Err(invalid("Admin command exceeds maximum size"));
    }
    if decode_command(&body)? != command {
        return Err(invalid("Invalid admin command"));
    }
    commands()
        .update_one(
            doc! {"_id":&id},
            doc! {"$setOnInsert":{"body":&body,"status":"queued","created_at":DateTime::now()}},
        )
        .upsert(true)
        .run()
        .map_err(failure)?;
    let deadline = Instant::now() + timeout;
    loop {
        let row = commands()
            .find_one(doc! {"_id":&id})
            .run()
            .map_err(failure)?
            .ok_or_else(|| invalid("Admin command disappeared"))?;
        if row.get_str("body").ok() != Some(&body) {
            return Err(invalid(
                "Request id already belongs to a different admin command",
            ));
        }
        if row.get_str("status").ok() == Some("completed") {
            return row.get_str("response").map(str::to_owned).map_err(failure);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("Admin command {id} remains queued; retry with the same request id"),
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

pub(super) fn claim() -> io::Result<Vec<PendingAdminRuntimeCommand>> {
    let cursor = commands()
        .find(doc! {"status":{"$in":["queued","claimed","started"]}})
        .sort(doc! {"created_at":1,"_id":1})
        .limit(100)
        .run()
        .map_err(failure)?;
    let mut result = Vec::new();
    for row in cursor {
        let row = row.map_err(failure)?;
        let id = row.get_str("_id").map_err(failure)?.to_owned();
        let status = row.get_str("status").map_err(failure)?.to_owned();
        let filter = doc! {"_id":&id,"status":&status,"owner":row.get("owner").cloned().unwrap_or(nro_database::bson::Bson::Null)};
        let claimed = commands().update_one(filter,doc!{"$set":{"owner":owner(),"status":if status == "started" {"started"} else {"claimed"},"claimed_at":DateTime::now()}}).run().map_err(failure)?;
        if claimed.matched_count == 0 {
            continue;
        }
        let parsed = row
            .get_str("body")
            .map_err(failure)
            .and_then(decode_command);
        match parsed {
            Ok(command) if command.id == id => {
                let claimed = ClaimedAdminRuntimeCommand {
                    command,
                    processing_path: PathBuf::new(),
                };
                result.push(if status == "started" {
                    PendingAdminRuntimeCommand::Interrupted(claimed)
                } else {
                    PendingAdminRuntimeCommand::Valid(claimed)
                });
            }
            _ => result.push(PendingAdminRuntimeCommand::Invalid(
                RejectedAdminRuntimeCommand {
                    id,
                    error: "Invalid MongoDB admin command".into(),
                    processing_path: PathBuf::new(),
                },
            )),
        }
    }
    Ok(result)
}
pub(super) fn start(command: &AdminRuntimeCommand) -> io::Result<()> {
    let result = commands().update_one(doc!{"_id":&command.id,"body":encode_command(command),"owner":owner(),"status":"claimed"},doc!{"$set":{"status":"started","started_at":DateTime::now()}}).run().map_err(failure)?;
    if result.matched_count != 1 {
        return Err(invalid("Admin command is no longer exclusively claimed"));
    }
    Ok(())
}
pub(super) fn complete(command: &AdminRuntimeCommand, response: &str) -> io::Result<()> {
    if response.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(invalid("Admin response exceeds maximum size"));
    }
    let result = commands().update_one(doc!{"_id":&command.id,"body":encode_command(command),"owner":owner(),"status":{"$in":["claimed","started"]}},doc!{"$set":{"status":"completed","response":response,"completed_at":DateTime::now()}}).run().map_err(failure)?;
    if result.matched_count == 0 {
        let row = commands().find_one(doc!{"_id":&command.id,"body":encode_command(command),"status":"completed","response":response}).run().map_err(failure)?;
        if row.is_none() {
            return Err(invalid(
                "Admin command completion conflicts with stored command",
            ));
        }
    }
    Ok(())
}
pub(super) fn reject(id: &str, response: &str) -> io::Result<()> {
    if response.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(invalid("Admin response exceeds maximum size"));
    }
    let result = commands()
        .update_one(
            doc! {"_id":id,"owner":owner(),"status":{"$ne":"completed"}},
            doc! {"$set":{"status":"completed","response":response,"completed_at":DateTime::now()}},
        )
        .run()
        .map_err(failure)?;
    if result.matched_count == 0 {
        return Err(invalid("Rejected command is not owned by this runtime"));
    }
    Ok(())
}
