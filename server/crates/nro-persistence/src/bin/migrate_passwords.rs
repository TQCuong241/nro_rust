use argon2::{
    Argon2,
    password_hash::{PasswordHasher, SaltString},
};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct MigrationStats {
    pub total: usize,
    pub already_argon2: usize,
    pub migrated: usize,
}

pub fn hash_password(password: &str) -> io::Result<String> {
    let mut salt_bytes = [0_u8; 16];
    getrandom::fill(&mut salt_bytes).map_err(|e| io::Error::other(format!("RNG failed: {e}")))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| io::Error::other(format!("Salt encoding failed: {e}")))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| io::Error::other(format!("Argon2 failed: {e}")))
}

#[must_use]
pub fn extract_json_str(line: &str, key: &str) -> Option<String> {
    let idx = line.find(key)?;
    let rest = &line[idx + key.len()..];
    let start_quote = rest.find('"')?;
    let after_start = &rest[start_quote + 1..];
    let end_quote = after_start.find('"')?;
    Some(after_start[..end_quote].to_owned())
}

#[must_use]
pub fn replace_password_field(line: &str, new_hash: &str) -> Option<String> {
    let key = "\"password\":";
    let key_idx = line.find(key)?;
    let prefix = &line[..key_idx + key.len()];
    let rest = &line[key_idx + key.len()..];
    let start_quote = rest.find('"')?;
    let after_start = &rest[start_quote + 1..];
    let end_quote = after_start.find('"')?;
    let suffix = &after_start[end_quote + 1..];
    Some(format!("{prefix}\"{new_hash}\"{suffix}"))
}

pub fn migrate_accounts_file(path: &Path, dry_run: bool) -> io::Result<MigrationStats> {
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("File not found: {}", path.display()),
        ));
    }
    let content = fs::read_to_string(path)?;
    let mut total = 0;
    let mut already_argon2 = 0;
    let mut migrated = 0;
    let mut updated_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        total += 1;
        if let Some(pass) = extract_json_str(trimmed, "\"password\":") {
            if pass.starts_with("$argon2") {
                already_argon2 += 1;
                updated_lines.push(trimmed.to_owned());
            } else {
                migrated += 1;
                if dry_run {
                    updated_lines.push(trimmed.to_owned());
                } else {
                    let new_hash = hash_password(&pass)?;
                    let new_line = replace_password_field(trimmed, &new_hash)
                        .unwrap_or_else(|| trimmed.to_owned());
                    updated_lines.push(new_line);
                }
            }
        } else {
            updated_lines.push(trimmed.to_owned());
        }
    }

    if !dry_run && migrated > 0 {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let temp_file = parent.join(".accounts.migration.tmp");
        let backup_file = parent.join(".accounts.migration.bak");

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temp_file)?;
        for l in &updated_lines {
            writeln!(file, "{l}")?;
        }
        file.sync_all()?;
        drop(file);

        fs::copy(path, &backup_file)?;
        fs::rename(&temp_file, path)?;
        let _ = fs::remove_file(&backup_file);
    }

    Ok(MigrationStats {
        total,
        already_argon2,
        migrated,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let mut dry_run = false;
    let mut data_dir = PathBuf::from("data/mongodb");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => dry_run = true,
            "--data-dir" => {
                if i + 1 < args.len() {
                    data_dir = PathBuf::from(&args[i + 1]);
                    i += 1;
                }
            }
            "--help" | "-h" => {
                println!("Usage: migrate_passwords [--dry-run] [--data-dir <path>]");
                println!("Safely migrates legacy plaintext accounts to Argon2id hashes.");
                return Ok(());
            }
            _ => {}
        }
        i += 1;
    }

    let accounts_path = if data_dir.is_file() {
        data_dir
    } else {
        data_dir.join("accounts.json")
    };

    println!("==========================================================");
    println!("   Ngoc Rong Chill - Account Password Migration Tool");
    println!("   Target file: {}", accounts_path.display());
    println!(
        "   Mode: {}",
        if dry_run {
            "DRY-RUN (Simulated, no disk writes)"
        } else {
            "LIVE MIGRATION"
        }
    );
    println!("==========================================================");

    let stats = migrate_accounts_file(&accounts_path, dry_run)?;
    println!("Summary:");
    println!("  Total accounts processed : {}", stats.total);
    println!("  Already using Argon2id   : {}", stats.already_argon2);
    println!(
        "  Legacy passwords {}  : {}",
        if dry_run { "to migrate" } else { "migrated  " },
        stats.migrated
    );

    if dry_run {
        println!("\n[DRY-RUN] No changes were written to disk. Re-run without --dry-run to apply.");
    } else {
        println!("\n[SUCCESS] All accounts successfully upgraded to Argon2id!");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_does_not_mutate_file() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_pwd_mig_dry_{}", std::process::id()));
        fs::create_dir_all(&temp_dir).unwrap();
        let file_path = temp_dir.join("accounts.json");
        let sample = "{\"_id\":1,\"username\":\"user1\",\"password\":\"plain123\"}\n{\"_id\":2,\"username\":\"user2\",\"password\":\"$argon2id$v=19$m=19456,t=2,p=1$fakehash$hash\"}\n";
        fs::write(&file_path, sample).unwrap();

        let stats = migrate_accounts_file(&file_path, true).unwrap();
        assert_eq!(stats.total, 2);
        assert_eq!(stats.already_argon2, 1);
        assert_eq!(stats.migrated, 1);

        let after = fs::read_to_string(&file_path).unwrap();
        assert_eq!(after, sample, "Dry run must NOT mutate file on disk");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn live_migration_upgrades_plaintext_to_argon2id() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_pwd_mig_live_{}", std::process::id()));
        fs::create_dir_all(&temp_dir).unwrap();
        let file_path = temp_dir.join("accounts.json");
        let sample = "{\"_id\":1,\"username\":\"user1\",\"password\":\"plain123\"}\n";
        fs::write(&file_path, sample).unwrap();

        let stats = migrate_accounts_file(&file_path, false).unwrap();
        assert_eq!(stats.total, 1);
        assert_eq!(stats.already_argon2, 0);
        assert_eq!(stats.migrated, 1);

        let after = fs::read_to_string(&file_path).unwrap();
        assert!(after.contains("\"password\":\"$argon2id"));
        assert!(!after.contains("plain123"));

        // Running again should see 0 migrated
        let stats_second = migrate_accounts_file(&file_path, false).unwrap();
        assert_eq!(stats_second.total, 1);
        assert_eq!(stats_second.already_argon2, 1);
        assert_eq!(stats_second.migrated, 0);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
