use crate::{ConsignmentRecord, PersistenceError};
use super::transaction::FileFingerprint;
use nro_domain::{cap_equipment_star_options, equipment_star_param_within_limit};
use std::{
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn invalid(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::InvalidData(reason.into())
}

pub(crate) fn unix_time_millis() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

pub(crate) fn unavailable(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::Unavailable(reason.into())
}

pub(crate) fn file_fingerprint(path: &Path) -> io::Result<Option<FileFingerprint>> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(Some(FileFingerprint {
            length: metadata.len(),
            modified: metadata.modified()?,
            created: metadata.created().ok(),
        })),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn cached_file_is_current(
    path: &Path,
    cached: Option<FileFingerprint>,
) -> io::Result<bool> {
    Ok(cached.is_some() && cached == file_fingerprint(path)?)
}

pub(crate) fn account_is_founder(line: &str) -> bool {
    super::json_cursor::extract_json_bool(line, r#""is_admin":"#).unwrap_or(false)
        || super::json_cursor::extract_json_str(line, r#""username":"#)
            .is_some_and(|username| username.eq_ignore_ascii_case("admin"))
}

pub(crate) fn validate_consignment_star_limits(records: &[ConsignmentRecord]) -> Result<(), PersistenceError> {
    for record in records {
        for option in &record.options {
            if !equipment_star_param_within_limit(option.id, option.param) {
                return Err(invalid(format!(
                    "consignment item {} has invalid star option {}:{} exceeds max {}",
                    record.item_template_id.0,
                    option.id,
                    option.param,
                    cap_equipment_star_options(option.id, option.param)
                )));
            }
        }
    }
    Ok(())
}