use crate::mongodb_repo::{decode_clan_members, encode_clan_members};
use crate::{
    AccountRecord, AccountRepository, AdminAccountMutation, AdminAccountMutationResult,
    ConsignmentRecord, ConsignmentRepository, MariaDbConfig, NewPlayer, PersistenceError,
    PlayerRepository, decode_player_row, encode_black_ball_rewards, encode_charms,
    encode_intrinsic, encode_inventory, encode_item_time, encode_items_bag, encode_items_body,
    encode_items_box, encode_location, encode_mabu_egg, encode_magic_tree, encode_main_task,
    encode_pet, encode_points, encode_skill_shortcuts, encode_skills, encode_social_contacts,
};
use nro_domain::{
    AccountId, ClanId, ItemOption, ItemTemplateId, PlayerId, PlayerSnapshot,
    cap_equipment_star_options, equipment_star_param_within_limit,
};
use std::{
    fmt::Write as _,
    io::Write,
    process::{Command, Stdio},
};

const PLAYER_CREATE_LOCK: &str = "nro-rust-player-create";
const CLAN_WRITE_LOCK: &str = "nro-rust-clan-write";
const CLAN_DUPLICATE_PREFLIGHT_SQL: &str =
    "SELECT id, COUNT(*) FROM clan GROUP BY id HAVING COUNT(*) > 1 ORDER BY id LIMIT 1;";
const CLAN_UNIQUE_INDEX_SQL: &str =
    "ALTER TABLE clan ADD UNIQUE INDEX IF NOT EXISTS rust_clan_id_unique (id);";

#[derive(Clone, Debug)]
pub struct MariaDbCliRepository {
    config: MariaDbConfig,
}

impl MariaDbCliRepository {
    #[must_use]
    pub fn new(config: MariaDbConfig) -> Self {
        Self { config }
    }

    pub fn ping(&self) -> Result<(), PersistenceError> {
        let rows = self.query("SELECT 1;")?;
        if rows == [vec!["1".to_owned()]] {
            Ok(())
        } else {
            Err(invalid("MariaDB ping returned an unexpected result"))
        }
    }

    pub fn apply_compatibility_migrations(&self) -> Result<(), PersistenceError> {
        ensure_no_duplicate_clan_ids(&self.query(CLAN_DUPLICATE_PREFLIGHT_SQL)?)?;
        self.query(CLAN_UNIQUE_INDEX_SQL)?;
        self.query(
            "CREATE TABLE IF NOT EXISTS rust_player_versions (\
             player_id INT NOT NULL PRIMARY KEY,\
             version BIGINT UNSIGNED NOT NULL DEFAULT 0,\
             updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,\
             CONSTRAINT rust_player_versions_player_fk FOREIGN KEY (player_id) REFERENCES player(id) ON DELETE CASCADE\
             ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        )?;
        self.query(
            "CREATE TABLE IF NOT EXISTS shop_ky_gui (\
             id INT NOT NULL PRIMARY KEY,\
             player_id INT NOT NULL,\
             player_name TEXT NOT NULL,\
             tab TINYINT NOT NULL,\
             item_id SMALLINT NOT NULL,\
             gold BIGINT NOT NULL,\
             gem BIGINT NOT NULL,\
             quantity INT NOT NULL,\
             itemOption VARCHAR(10000) NOT NULL DEFAULT '[]',\
             lastTime BIGINT NOT NULL,\
             isBuy TINYINT NOT NULL\
             ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        )?;
        self.query("ALTER TABLE shop_ky_gui MODIFY COLUMN gold BIGINT NOT NULL, MODIFY COLUMN gem BIGINT NOT NULL;")?;
        Ok(())
    }

    fn account_query(
        &self,
        username: &str,
    ) -> Result<Option<(AccountRecord, String)>, PersistenceError> {
        let sql = format!(
            "SELECT id, HEX(username), HEX(password), ban, active, is_admin, vip \
             FROM account WHERE username = {} LIMIT 1;",
            sql_text(username)
        );
        let rows = self.query(&sql)?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        if row.len() != 7 {
            return Err(invalid("account query returned an unexpected column count"));
        }
        let record = AccountRecord {
            id: AccountId(parse(&row[0], "account.id")?),
            username: decode_hex(&row[1])?,
            banned: parse_flag(&row[3], "account.ban")?,
            active: parse_flag(&row[4], "account.active")?,
            is_admin: parse_flag(&row[5], "account.is_admin")?,
            vip_level: parse(&row[6], "account.vip")?,
        };
        let stored_password = decode_hex(&row[2])?;
        Ok(Some((record, stored_password)))
    }

    fn current_version(&self, player_id: PlayerId) -> Result<u64, PersistenceError> {
        let rows = self.query(&format!(
            "SELECT version FROM rust_player_versions WHERE player_id = {};",
            player_id.0
        ))?;
        rows.first()
            .and_then(|row| row.first())
            .map_or(Ok(0), |value| parse(value, "player.version"))
    }

    fn player_query(&self, predicate: &str) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        let sql = format!(
            "SELECT p.id, p.account_id, HEX(p.name), p.gender, p.head, HEX(p.data_inventory), \
             HEX(p.data_location), HEX(p.data_point), HEX(p.items_body), HEX(p.items_bag), HEX(p.items_box), HEX(p.data_task), HEX(p.skills), HEX(p.data_mabu_egg), p.have_tennis_space_ship, COALESCE(v.version, 0), HEX(p.data_magic_tree), HEX(p.data_charm), HEX(p.pet), HEX(p.data_intrinsic), HEX(p.data_item_time), HEX(p.skills_shortcut), p.clan_id, p.phaobong, p.lixi, HEX(p.friends), HEX(p.enemies), HEX(p.baovetaikhoan), HEX(p.data_black_ball), p.event_point_boss, p.hp_point_fusion, p.mp_point_fusion, p.dame_point_fusion, HEX(COALESCE(p.data_card, '[]')) \
             FROM player p LEFT JOIN rust_player_versions v ON v.player_id = p.id \
             WHERE {predicate} LIMIT 1;"
        );
        let rows = self.query(&sql)?;
        rows.first().map(|row| decode_player_row(row)).transpose()
    }

    fn query(&self, sql: &str) -> Result<Vec<Vec<String>>, PersistenceError> {
        let mut command = Command::new(&self.config.executable);
        command
            .arg("--protocol=tcp")
            .arg(format!("--host={}", self.config.host))
            .arg(format!("--port={}", self.config.port))
            .arg(format!("--user={}", self.config.username))
            .arg(format!("--database={}", self.config.database))
            .arg("--default-character-set=utf8mb4")
            .arg("--connect-timeout=5")
            .arg("--batch")
            .arg("--raw")
            .arg("--skip-column-names")
            .env("MYSQL_PWD", self.config.password())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|error| unavailable(format!("cannot start MariaDB CLI: {error}")))?;
        child
            .stdin
            .take()
            .ok_or_else(|| unavailable("MariaDB CLI stdin is unavailable"))?
            .write_all(sql.as_bytes())
            .map_err(|error| unavailable(format!("cannot send query to MariaDB CLI: {error}")))?;
        let output = child
            .wait_with_output()
            .map_err(|error| unavailable(format!("cannot wait for MariaDB CLI: {error}")))?;
        if !output.status.success() {
            return Err(unavailable(format!(
                "MariaDB CLI exited with status {}",
                output.status
            )));
        }
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| invalid("MariaDB CLI output is not UTF-8"))?;
        Ok(stdout
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| line.split('\t').map(str::to_owned).collect())
            .collect())
    }
}

impl AccountRepository for MariaDbCliRepository {
    fn find_by_username(&self, username: &str) -> Result<Option<AccountRecord>, PersistenceError> {
        Ok(self.account_query(username)?.map(|(record, _)| record))
    }

    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<AccountRecord>, PersistenceError> {
        match self.authenticate_detailed(username, password)? {
            crate::AuthOutcome::Success(record) => Ok(Some(record)),
            _ => Ok(None),
        }
    }

    fn authenticate_detailed(
        &self,
        username: &str,
        password: &str,
    ) -> Result<crate::AuthOutcome, PersistenceError> {
        use argon2::{Argon2, PasswordHash, PasswordVerifier};
        let Some((record, stored_password)) = self.account_query(username)? else {
            return Ok(crate::AuthOutcome::AccountNotFound);
        };

        let matches = if stored_password.starts_with("$argon2") {
            static WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let current = WORKERS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            struct WorkerGuard;
            impl Drop for WorkerGuard {
                fn drop(&mut self) {
                    WORKERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _guard = WorkerGuard;
            if current >= 8 {
                return Err(unavailable("password verification capacity is busy"));
            }
            PasswordHash::new(&stored_password).is_ok_and(|hash| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &hash)
                    .is_ok()
            })
        } else {
            crate::mongodb_repo::constant_time_password_eq(
                stored_password.as_bytes(),
                password.as_bytes(),
            )
        };

        if matches {
            if !stored_password.starts_with("$argon2")
                && let Ok(new_hash) = crate::mongodb_repo::hash_account_password(password)
            {
                let update_sql = format!(
                    "UPDATE account SET password = {} WHERE id = {};",
                    sql_text(&new_hash),
                    record.id.0
                );
                let _ = self.query(&update_sql);
            }
            Ok(crate::AuthOutcome::Success(record))
        } else {
            Ok(crate::AuthOutcome::PasswordMismatch)
        }
    }

    fn admin_mutate_account(
        &self,
        username: Option<&str>,
        mutation: &AdminAccountMutation,
    ) -> Result<AdminAccountMutationResult, PersistenceError> {
        let username = username.map(str::trim).filter(|value| !value.is_empty());
        let predicate = username.map_or_else(
            || "1=1".to_owned(),
            |value| format!("username = {}", sql_text(value)),
        );
        let sql = match mutation {
            AdminAccountMutation::SetBan(banned) => format!(
                "UPDATE account SET ban = {} WHERE {predicate} AND COALESCE(isFounder, 0) = 0; SELECT ROW_COUNT();",
                i32::from(*banned)
            ),
            AdminAccountMutation::SetActive(active) => format!(
                "UPDATE account SET active = {} WHERE {predicate}; SELECT ROW_COUNT();",
                i32::from(*active)
            ),
            AdminAccountMutation::AdjustBalance { amount } => format!(
                "UPDATE account SET cash = GREATEST(0, cash + {amount}), danap = IF({amount} > 0, GREATEST(0, danap + {amount}), danap) WHERE {predicate}; SELECT ROW_COUNT();"
            ),
            AdminAccountMutation::BanIp { ip } => format!(
                "UPDATE account SET ban = 1 WHERE ip_address = {} AND COALESCE(isFounder, 0) = 0; SELECT ROW_COUNT();",
                sql_text(ip)
            ),
            AdminAccountMutation::BanCloneIps { threshold } => format!(
                "UPDATE account a JOIN (SELECT ip_address FROM account WHERE ip_address IS NOT NULL AND ip_address <> '' GROUP BY ip_address HAVING COUNT(*) > {threshold}) c ON c.ip_address = a.ip_address SET a.ban = 1 WHERE COALESCE(a.isFounder, 0) = 0; SELECT ROW_COUNT();"
            ),
        };
        let rows = self.query(&sql)?;
        let affected = rows
            .last()
            .and_then(|row| row.first())
            .ok_or_else(|| invalid("account mutation did not return ROW_COUNT"))
            .and_then(|value| parse::<u64>(value, "account mutation row count"))?;
        let affected = usize::try_from(affected)
            .map_err(|_| invalid("account mutation row count exceeds platform limits"))?;
        let (cash, danap) = if let Some(username) = username {
            let rows = self.query(&format!(
                "SELECT cash, danap FROM account WHERE username = {} LIMIT 1;",
                sql_text(username)
            ))?;
            rows.first().map_or((None, None), |row| {
                (
                    row.first().and_then(|value| value.parse::<i64>().ok()),
                    row.get(1).and_then(|value| value.parse::<i64>().ok()),
                )
            })
        } else {
            (None, None)
        };
        Ok(AdminAccountMutationResult {
            affected,
            username: username.map(str::to_owned),
            cash,
            danap,
        })
    }
}

impl PlayerRepository for MariaDbCliRepository {
    fn load_by_account(
        &self,
        account_id: AccountId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        self.player_query(&format!("p.account_id = {}", account_id.0))
    }

    fn load_by_id(&self, player_id: PlayerId) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        self.player_query(&format!("p.id = {}", player_id.0))
    }

    fn load_by_name(&self, name: &str) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        self.player_query(&format!(
            "BINARY p.name = BINARY {}",
            sql_text(&crate::player_name_key(name))
        ))
    }

    fn save(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
    ) -> Result<u64, PersistenceError> {
        player
            .validate()
            .map_err(|error| invalid(error.to_string()))?;
        let new_version = next_player_version(expected_version)?;
        let sql = format!(
            "START TRANSACTION; {} SELECT ROW_COUNT(); COMMIT;",
            player_update_sql(player, expected_version)
        );
        let rows = self.query(&sql)?;
        let updated: u64 = rows
            .last()
            .and_then(|row| row.first())
            .ok_or_else(|| invalid("save did not return ROW_COUNT"))
            .and_then(|value| parse(value, "save row count"))?;
        // MariaDB counts the player row and version row separately for this joined update.
        if updated > 0 {
            Ok(new_version)
        } else {
            Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: self.current_version(player.id)?,
            })
        }
    }

    fn save_batch(&self, players: &[(&PlayerSnapshot, u64)]) -> Vec<Result<u64, PersistenceError>> {
        if players.is_empty() {
            return Vec::new();
        }
        if let Some(reason) = players.iter().find_map(|(player, expected_version)| {
            player
                .validate()
                .err()
                .map(|error| error.to_string())
                .or_else(|| {
                    (*expected_version == u64::MAX).then(|| "player version overflow".to_owned())
                })
        }) {
            return (0..players.len())
                .map(|_| Err(PersistenceError::InvalidData(reason.clone())))
                .collect();
        }

        let mut sql = String::from("START TRANSACTION;");
        for (index, (player, expected_version)) in players.iter().enumerate() {
            let _ = write!(
                sql,
                " {} SET @rust_save_{index} = ROW_COUNT();",
                player_update_sql(player, *expected_version)
            );
        }
        sql.push_str(" SELECT ");
        for index in 0..players.len() {
            if index > 0 {
                sql.push(',');
            }
            let _ = write!(sql, "@rust_save_{index}");
        }
        sql.push_str("; COMMIT;");

        let rows = match self.query(&sql) {
            Ok(rows) => rows,
            Err(error) => {
                let message = error.to_string();
                return (0..players.len())
                    .map(|_| Err(PersistenceError::Unavailable(message.clone())))
                    .collect();
            }
        };
        let Some(result_row) = rows.last() else {
            return (0..players.len())
                .map(|_| Err(invalid("batch save did not return ROW_COUNT values")))
                .collect();
        };

        players
            .iter()
            .enumerate()
            .map(|(index, (player, expected_version))| {
                let updated: u64 = result_row
                    .get(index)
                    .ok_or_else(|| invalid("batch save returned an unexpected column count"))
                    .and_then(|value| parse(value, "batch save row count"))?;
                if updated > 0 {
                    next_player_version(*expected_version)
                } else {
                    let actual = self.current_version(player.id)?;
                    Err(PersistenceError::Conflict {
                        player_id: player.id,
                        expected: *expected_version,
                        actual,
                    })
                }
            })
            .collect()
    }

    fn create(&self, player: &NewPlayer) -> Result<PlayerId, PersistenceError> {
        player.validate()?;
        let rows = self.query(&player_create_sql(player))?;
        let row = rows
            .last()
            .ok_or_else(|| invalid("create player did not return a result"))?;
        if row.len() != 5 {
            return Err(invalid("create player returned an unexpected column count"));
        }

        let lock_acquired = parse_flag(&row[0], "create player lock")?;
        let duplicate_name = parse_flag(&row[1], "create player duplicate name")?;
        let duplicate_account = parse_flag(&row[2], "create player duplicate account")?;
        let created = parse_flag(&row[3], "create player row count")?;
        if !lock_acquired {
            return Err(unavailable("timed out waiting for the player create lock"));
        }
        if duplicate_name {
            return Err(PersistenceError::DuplicateName);
        }
        if duplicate_account {
            return Err(invalid("player already exists"));
        }
        if !created {
            return Err(invalid("create player did not insert a row"));
        }
        parse(&row[4], "new player id").map(PlayerId)
    }
}

impl ConsignmentRepository for MariaDbCliRepository {
    fn load_consignment(&self) -> Result<Vec<ConsignmentRecord>, PersistenceError> {
        let rows = self.query(
            "SELECT id, player_id, tab, item_id, gold, gem, quantity, HEX(itemOption), lastTime, isBuy \
             FROM shop_ky_gui ORDER BY id;",
        )?;
        rows.iter().map(|row| decode_consignment_row(row)).collect()
    }

    fn save_consignment(&self, records: &[ConsignmentRecord]) -> Result<(), PersistenceError> {
        let mut sql = String::from("START TRANSACTION;");
        append_consignment_replace_sql(&mut sql, records, None)?;
        sql.push_str(" COMMIT;");
        self.query(&sql)?;
        Ok(())
    }

    fn save_player_and_consignment(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        records: &[ConsignmentRecord],
    ) -> Result<u64, PersistenceError> {
        player
            .validate()
            .map_err(|error| invalid(error.to_string()))?;
        let new_version = next_player_version(expected_version)?;
        let mut sql = format!(
            "START TRANSACTION; {} SET @rust_consignment_saved = ROW_COUNT();",
            player_update_sql(player, expected_version)
        );
        append_consignment_replace_sql(&mut sql, records, Some("@rust_consignment_saved > 0"))?;
        sql.push_str(" SELECT @rust_consignment_saved; COMMIT;");
        let rows = self.query(&sql)?;
        let updated: u64 = rows
            .last()
            .and_then(|row| row.first())
            .ok_or_else(|| invalid("consignment save did not return ROW_COUNT"))
            .and_then(|value| parse(value, "consignment save row count"))?;
        if updated > 0 {
            Ok(new_version)
        } else {
            Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: self.current_version(player.id)?,
            })
        }
    }
}

fn player_update_sql(player: &PlayerSnapshot, expected_version: u64) -> String {
    let clan_id_sql = player.clan_id.map_or(-1, |clan_id| clan_id.0).to_string();
    player_update_sql_with_clan_expr(player, expected_version, &clan_id_sql, None)
}

fn player_update_sql_with_clan_expr(
    player: &PlayerSnapshot,
    expected_version: u64,
    clan_id_sql: &str,
    extra_condition: Option<&str>,
) -> String {
    let where_clause = match extra_condition {
        Some(cond) => format!(
            "WHERE p.id = {} AND p.account_id = {} AND BINARY p.name = BINARY {} AND v.version = {} AND {cond};",
            player.id.0,
            player.account_id.0,
            sql_text(&player.name),
            expected_version
        ),
        None => format!(
            "WHERE p.id = {} AND p.account_id = {} AND BINARY p.name = BINARY {} AND v.version = {};",
            player.id.0,
            player.account_id.0,
            sql_text(&player.name),
            expected_version
        ),
    };
    format!(
        "INSERT IGNORE INTO rust_player_versions (player_id, version) VALUES ({}, 0); \
         UPDATE player p JOIN rust_player_versions v ON v.player_id = p.id \
         SET p.head = {}, p.data_inventory = {}, p.data_location = {}, p.data_point = {}, p.data_magic_tree = {}, p.data_charm = {}, p.data_intrinsic = {}, p.data_item_time = {}, p.items_body = {}, p.items_bag = {}, p.items_box = {}, p.data_task = {}, p.skills = {}, p.skills_shortcut = {}, p.data_mabu_egg = {}, p.pet = {}, p.have_tennis_space_ship = {}, p.clan_id = {}, p.phaobong = {}, p.lixi = {}, p.friends = {}, p.enemies = {}, p.data_black_ball = {}, p.event_point_boss = {}, p.hp_point_fusion = {}, p.mp_point_fusion = {}, p.dame_point_fusion = {}, p.data_card = {}, v.version = v.version + 1 \
         {where_clause}",
        player.id.0,
        player.head,
        sql_text(&encode_inventory(player)),
        sql_text(&encode_location(player)),
        sql_text(&encode_points(player)),
        sql_text(&encode_magic_tree(player)),
        sql_text(&encode_charms(player)),
        sql_text(&encode_intrinsic(player)),
        sql_text(&encode_item_time(player)),
        sql_text(&encode_items_body(player)),
        sql_text(&encode_items_bag(player)),
        sql_text(&encode_items_box(player)),
        sql_text(&encode_main_task(player)),
        sql_text(&encode_skills(player)),
        sql_text(&encode_skill_shortcuts(player)),
        sql_text(&encode_mabu_egg(player)),
        sql_text(&encode_pet(player)),
        u8::from(player.has_tennis_spaceship),
        clan_id_sql,
        player.event_points.fireworks,
        player.event_points.lucky_money,
        sql_text(&encode_social_contacts(&player.friends)),
        sql_text(&encode_social_contacts(&player.enemies)),
        sql_text(&encode_black_ball_rewards(player)),
        player.event_points.boss_hunt,
        player.fusion_points.hp,
        player.fusion_points.mp,
        player.fusion_points.damage,
        sql_text(&crate::encode_radar_cards(player)),
    )
}

fn player_create_sql(player: &NewPlayer) -> String {
    let defaults = NewPlayerDefaults::new(player);
    let player_name = sql_text(&player.name);
    format!(
        "SELECT GET_LOCK('{PLAYER_CREATE_LOCK}', 5) INTO @rust_create_lock; \
         START TRANSACTION; \
         SET @rust_duplicate_name = EXISTS(SELECT 1 FROM player WHERE name = {player_name} LIMIT 1); \
         SET @rust_duplicate_account = EXISTS(SELECT 1 FROM player WHERE account_id = {} LIMIT 1); \
         INSERT INTO player (account_id, name, head, gender, have_tennis_space_ship, clan_id, \
         data_inventory, data_location, data_point, data_magic_tree, items_body, items_bag, \
         items_box, items_box_lucky_round, item_mails_box, items_daban, friends, enemies, \
         data_intrinsic, data_item_time, data_task, data_mabu_egg, data_charm, skills, \
         skills_shortcut, pet, data_black_ball, data_side_task, dailyGift, Achievement, \
         Achievement_SucManh, phaobong, lixi, event_point_boss, data_card) \
         SELECT {}, {player_name}, {}, {}, 0, -1, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, \
         {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, 0, 0, 0, '[]' FROM DUAL \
         WHERE COALESCE(@rust_create_lock, 0) = 1 \
         AND @rust_duplicate_name = 0 AND @rust_duplicate_account = 0; \
         SET @rust_created = ROW_COUNT(); \
         SET @rust_player_id = IF(@rust_created = 1, LAST_INSERT_ID(), 0); \
         INSERT INTO rust_player_versions (player_id, version) \
         SELECT @rust_player_id, 0 FROM DUAL WHERE @rust_created = 1; \
         COMMIT; \
         SELECT COALESCE(@rust_create_lock, 0), @rust_duplicate_name, @rust_duplicate_account, \
         @rust_created, @rust_player_id; \
         DO RELEASE_LOCK('{PLAYER_CREATE_LOCK}');",
        player.account_id.0,
        player.account_id.0,
        player.head,
        defaults.gender,
        sql_text(&defaults.inventory),
        sql_text(&defaults.location),
        sql_text(&defaults.points),
        sql_text(&defaults.magic_tree),
        sql_text(&defaults.items_body),
        sql_text(&defaults.items_bag),
        sql_text(&defaults.items_box),
        sql_text(&defaults.large_empty_items),
        sql_text(&defaults.large_empty_items),
        sql_text(&defaults.large_empty_items),
        sql_text("[]"),
        sql_text("[]"),
        sql_text(&defaults.intrinsic),
        sql_text(&defaults.item_time),
        sql_text("[21,0,0]"),
        sql_text("[]"),
        sql_text(&defaults.charms),
        sql_text(&defaults.skills),
        sql_text(&defaults.skill_shortcuts),
        sql_text("[]"),
        sql_text(&defaults.black_ball),
        sql_text("[-1,0,0,0,20,0]"),
        sql_text("[]"),
        sql_text("[]"),
        sql_text("[]"),
    )
}

fn append_consignment_replace_sql(
    sql: &mut String,
    records: &[ConsignmentRecord],
    guard: Option<&str>,
) -> Result<(), PersistenceError> {
    for record in records {
        validate_consignment_record(record)?;
    }
    if let Some(guard) = guard {
        write!(sql, " DELETE FROM shop_ky_gui WHERE {guard};")
            .map_err(|_| invalid("cannot build consignment delete query"))?;
    } else {
        sql.push_str(" DELETE FROM shop_ky_gui;");
    }
    for record in records {
        let options = encode_consignment_options(&record.options);
        if let Some(guard) = guard {
            write!(
                sql,
                " INSERT INTO shop_ky_gui (id, player_id, player_name, tab, item_id, gold, gem, quantity, itemOption, lastTime, isBuy) \
                 SELECT {}, {}, '', {}, {}, {}, {}, {}, {}, {}, {} WHERE {guard};",
                record.id,
                record.player_id.0,
                record.tab,
                record.item_id.0,
                record.gold_price,
                record.ruby_price,
                record.quantity,
                sql_text(&options),
                record.listed_at_ms,
                u8::from(record.sold),
            )
            .map_err(|_| invalid("cannot build consignment save query"))?;
        } else {
            write!(
                sql,
                " INSERT INTO shop_ky_gui (id, player_id, player_name, tab, item_id, gold, gem, quantity, itemOption, lastTime, isBuy) \
                 VALUES ({}, {}, '', {}, {}, {}, {}, {}, {}, {}, {});",
                record.id,
                record.player_id.0,
                record.tab,
                record.item_id.0,
                record.gold_price,
                record.ruby_price,
                record.quantity,
                sql_text(&options),
                record.listed_at_ms,
                u8::from(record.sold),
            )
            .map_err(|_| invalid("cannot build consignment save query"))?;
        }
    }
    Ok(())
}

fn decode_consignment_row(row: &[String]) -> Result<ConsignmentRecord, PersistenceError> {
    if row.len() != 10 {
        return Err(invalid(
            "consignment query returned an unexpected column count",
        ));
    }
    let options_json = decode_hex(&row[7])?;
    let record = ConsignmentRecord {
        id: parse(&row[0], "shop_ky_gui.id")?,
        player_id: PlayerId(parse(&row[1], "shop_ky_gui.player_id")?),
        tab: parse(&row[2], "shop_ky_gui.tab")?,
        item_id: ItemTemplateId(parse(&row[3], "shop_ky_gui.item_id")?),
        gold_price: parse(&row[4], "shop_ky_gui.gold")?,
        ruby_price: parse(&row[5], "shop_ky_gui.gem")?,
        quantity: parse(&row[6], "shop_ky_gui.quantity")?,
        options: decode_consignment_options(&options_json)?,
        listed_at_ms: parse(&row[8], "shop_ky_gui.lastTime")?,
        sold: parse_flag(&row[9], "shop_ky_gui.isBuy")?,
    };
    validate_consignment_record(&record)?;
    Ok(record)
}

fn validate_consignment_record(record: &ConsignmentRecord) -> Result<(), PersistenceError> {
    if record.id <= 0
        || record.id > i32::from(i16::MAX)
        || record.player_id.0 <= 0
        || record.player_id.0 > i64::from(i32::MAX)
        || record.tab >= 4
        || record.item_id.0 < 0
        || record.quantity <= 0
        || record.quantity > nro_domain::DEFAULT_ITEM_STACK_LIMIT
        || record.gold_price > nro_domain::MAX_GAME_VALUE
        || record.ruby_price > nro_domain::MAX_GAME_VALUE
        || (record.gold_price <= 0) == (record.ruby_price <= 0)
        || record.options.len() > usize::from(u8::MAX)
        || record
            .options
            .iter()
            .any(|option| option.option_id < 0 || option.option_id > i16::from(u8::MAX))
        || !record.options.iter().all(equipment_star_param_within_limit)
    {
        return Err(invalid("invalid shop_ky_gui listing"));
    }
    Ok(())
}

fn encode_consignment_options(options: &[ItemOption]) -> String {
    let entries = options
        .iter()
        .map(|option| format!(r#"{{"id":{},"param":{}}}"#, option.option_id, option.param))
        .collect::<Vec<_>>();
    format!("[{}]", entries.join(","))
}

fn decode_consignment_options(value: &str) -> Result<Vec<ItemOption>, PersistenceError> {
    let value = value.trim();
    if value == "[]" {
        return Ok(Vec::new());
    }
    if !value.starts_with('[') || !value.ends_with(']') {
        return Err(invalid("shop_ky_gui.itemOption is not an array"));
    }
    let inner = &value[1..value.len() - 1];
    let mut options = Vec::new();
    for raw_entry in split_json_objects(inner)? {
        let object = raw_entry.trim();
        if !object.starts_with('{') || !object.ends_with('}') {
            return Err(invalid("shop_ky_gui.itemOption contains an invalid object"));
        }
        let mut id = None;
        let mut param = None;
        for field in object[1..object.len() - 1].split(',') {
            let (key, raw_value) = field
                .split_once(':')
                .ok_or_else(|| invalid("shop_ky_gui.itemOption contains an invalid field"))?;
            let key = key.trim().trim_matches('"');
            let raw_value = raw_value.trim();
            match key {
                "id" => id = Some(parse(raw_value, "shop_ky_gui.itemOption.id")?),
                "param" => param = Some(parse(raw_value, "shop_ky_gui.itemOption.param")?),
                _ => {}
            }
        }
        options.push(ItemOption {
            option_id: id.ok_or_else(|| invalid("shop_ky_gui.itemOption.id is missing"))?,
            param: param.ok_or_else(|| invalid("shop_ky_gui.itemOption.param is missing"))?,
        });
    }
    cap_equipment_star_options(&mut options);
    Ok(options)
}

fn split_json_objects(value: &str) -> Result<Vec<&str>, PersistenceError> {
    let mut entries = Vec::new();
    let mut start = None;
    let mut depth = 0_u8;
    for (index, byte) in value.bytes().enumerate() {
        match byte {
            b'{' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth = depth
                    .checked_add(1)
                    .ok_or_else(|| invalid("shop_ky_gui.itemOption nesting is too deep"))?;
            }
            b'}' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid("shop_ky_gui.itemOption has an unmatched brace"))?;
                if depth == 0 {
                    entries.push(
                        start
                            .take()
                            .and_then(|begin| value.get(begin..=index))
                            .ok_or_else(|| invalid("shop_ky_gui.itemOption object is invalid"))?,
                    );
                }
            }
            b',' if depth == 0 && !value[..index].trim().is_empty() => {}
            byte if depth == 0 && !byte.is_ascii_whitespace() => {
                return Err(invalid("shop_ky_gui.itemOption contains unexpected data"));
            }
            _ => {}
        }
    }
    if depth != 0 || start.is_some() {
        return Err(invalid("shop_ky_gui.itemOption has an unmatched brace"));
    }
    Ok(entries)
}

#[derive(Debug)]
struct NewPlayerDefaults {
    gender: i8,
    inventory: String,
    location: String,
    points: String,
    magic_tree: String,
    items_body: String,
    items_bag: String,
    items_box: String,
    large_empty_items: String,
    intrinsic: String,
    item_time: String,
    charms: String,
    skills: String,
    skill_shortcuts: String,
    black_ball: String,
}

impl NewPlayerDefaults {
    fn new(player: &NewPlayer) -> Self {
        let gender = gender_code(player);
        let now = unix_time_millis();
        let base_health = if gender == 0 { 200 } else { 100 };
        let base_energy = if gender == 1 { 200 } else { 100 };
        let body_armor = match gender {
            0 => 0,
            1 => 1,
            _ => 2,
        };
        let body_pants = match gender {
            0 => 6,
            1 => 7,
            _ => 8,
        };
        let defense = if gender == 2 { 3 } else { 2 };
        let pants_hp = if gender == 0 { 30 } else { 20 };

        let mut body = Vec::with_capacity(11);
        body.push(item_json(body_armor, 1, &[(47, defense)], now));
        body.push(item_json(body_pants, 1, &[(6, pants_hp)], now));
        body.extend((2..11).map(|_| item_json(-1, 0, &[], now)));

        let mut bag = Vec::with_capacity(20);
        bag.push(item_json(194, 1, &[(30, 1)], now));
        bag.extend((1..20).map(|_| item_json(-1, 0, &[], now)));

        let mut box_items = Vec::with_capacity(20);
        box_items.push(item_json(12, 1, &[(14, 1)], now));
        box_items.extend((1..20).map(|_| item_json(-1, 0, &[], now)));

        let large_empty_items = json_string_array(
            &(0..110)
                .map(|_| item_json(-1, 0, &[], now))
                .collect::<Vec<_>>(),
        );
        let skill_ids: &[i32] = match gender {
            0 => &[0, 1, 6, 9, 10, 20, 22, 19],
            1 => &[2, 3, 7, 11, 12, 17, 18, 19],
            _ => &[4, 5, 8, 13, 14, 21, 23, 19],
        };
        let skills: Vec<_> = skill_ids
            .iter()
            .enumerate()
            .map(|(index, id)| format!("[{id},{},0]", usize::from(index == 0)))
            .collect();
        let first_shortcut = match gender {
            0 => 0,
            1 => 2,
            _ => 4,
        };

        Self {
            gender,
            inventory: "[2000000000,100000000,100000000,0,0]".to_owned(),
            location: format!("[{},100,384]", 39 + i32::from(gender)),
            points: format!(
                "[0,2000,2000,1000,1000,{base_health},{base_energy},{},0,0,0,{base_health},{base_energy}]",
                if gender == 2 { 15 } else { 10 }
            ),
            magic_tree: format!("[1,5,0,{now},{now}]"),
            items_body: json_string_array(&body),
            items_bag: json_string_array(&bag),
            items_box: json_string_array(&box_items),
            large_empty_items,
            intrinsic: "[0,0,0,0,0,0,0,0]".to_owned(),
            item_time: numeric_array(std::iter::repeat_n(0, 33)),
            charms: numeric_array(std::iter::repeat_n(now, 10)),
            skills: json_string_array(&skills),
            skill_shortcuts: format!("[{first_shortcut},-1,-1,-1,-1,-1,-1,-1,-1,-1]"),
            black_ball: json_string_array(&vec!["[0,0,0]".to_owned(); 7]),
        }
    }
}

fn gender_code(player: &NewPlayer) -> i8 {
    match player.gender {
        nro_domain::Gender::Earth => 0,
        nro_domain::Gender::Namek => 1,
        nro_domain::Gender::Saiyan => 2,
    }
}

fn item_json(template_id: i32, quantity: i32, options: &[(i32, i32)], now: u128) -> String {
    let options: Vec<_> = options
        .iter()
        .map(|(id, value)| format!("[{id},{value}]"))
        .collect();
    format!(
        "[{template_id},{quantity},{},{now}]",
        json_string(&json_string_array(&options))
    )
}

fn json_string_array(values: &[String]) -> String {
    let encoded: Vec<_> = values.iter().map(|value| json_string(value)).collect();
    format!("[{}]", encoded.join(","))
}

fn json_string(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len() + 2);
    encoded.push('"');
    for character in value.chars() {
        match character {
            '"' => encoded.push_str("\\\""),
            '\\' => encoded.push_str("\\\\"),
            '\n' => encoded.push_str("\\n"),
            '\r' => encoded.push_str("\\r"),
            '\t' => encoded.push_str("\\t"),
            other => encoded.push(other),
        }
    }
    encoded.push('"');
    encoded
}

fn numeric_array<T>(values: impl Iterator<Item = T>) -> String
where
    T: ToString,
{
    let values: Vec<_> = values.map(|value| value.to_string()).collect();
    format!("[{}]", values.join(","))
}

fn unix_time_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn sql_text(value: &str) -> String {
    format!(
        "CONVERT(UNHEX('{}') USING utf8mb4)",
        encode_hex(value.as_bytes())
    )
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0F)]));
    }
    encoded
}

fn decode_hex(value: &str) -> Result<String, PersistenceError> {
    if !value.len().is_multiple_of(2) {
        return Err(invalid("hex field has odd length"));
    }
    let mut bytes = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().chunks_exact(2) {
        let text = std::str::from_utf8(pair).map_err(|_| invalid("hex field is not ASCII"))?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|_| invalid("invalid hex field"))?);
    }
    String::from_utf8(bytes).map_err(|_| invalid("hex field is not UTF-8"))
}

fn parse<T>(value: &str, field: &str) -> Result<T, PersistenceError>
where
    T: std::str::FromStr,
{
    value
        .parse()
        .map_err(|_| invalid(format!("invalid {field} value")))
}

fn parse_flag(value: &str, field: &str) -> Result<bool, PersistenceError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(invalid(format!("invalid {field} flag"))),
    }
}

fn next_player_version(expected_version: u64) -> Result<u64, PersistenceError> {
    expected_version
        .checked_add(1)
        .ok_or_else(|| invalid("player version overflow"))
}

fn ensure_no_duplicate_clan_ids(rows: &[Vec<String>]) -> Result<(), PersistenceError> {
    let Some(row) = rows.first() else {
        return Ok(());
    };
    if row.len() != 2 {
        return Err(invalid(
            "clan duplicate preflight returned an unexpected column count",
        ));
    }
    let clan_id: i64 = parse(&row[0], "duplicate clan.id")?;
    let duplicate_count: u64 = parse(&row[1], "duplicate clan count")?;
    Err(invalid(format!(
        "clan table contains {duplicate_count} rows with id {clan_id}; remove duplicates before migration"
    )))
}

fn invalid(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::InvalidData(reason.into())
}

fn unavailable(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::Unavailable(reason.into())
}

impl crate::ClanRepository for MariaDbCliRepository {
    fn load_clans(&self) -> Result<Vec<crate::ClanRecord>, PersistenceError> {
        let rows = self.query(
            "SELECT id, HEX(NAME), HEX(NAME_2), HEX(slogan), img_id, power_point, \
             max_member, clan_point, LEVEL, HEX(members), HEX(tops), \
             UNIX_TIMESTAMP(create_time) FROM clan ORDER BY id;",
        )?;
        let mut ids = std::collections::HashSet::with_capacity(rows.len());
        let mut clans = Vec::with_capacity(rows.len());
        for row in &rows {
            let clan = decode_clan_row(row)?;
            if clan.id.0 < 0 {
                return Err(invalid("clan table contains a negative id"));
            }
            if !ids.insert(clan.id) {
                return Err(invalid(format!(
                    "clan table contains duplicate id {}",
                    clan.id.0
                )));
            }
            clans.push(clan);
        }
        Ok(clans)
    }

    fn save_clan(&self, clan: &crate::ClanRecord) -> Result<ClanId, PersistenceError> {
        let rows = self.query(&clan_save_sql(clan)?)?;
        let row = rows
            .last()
            .ok_or_else(|| invalid("save clan did not return a result"))?;
        if row.len() != 4 {
            return Err(invalid("save clan returned an unexpected column count"));
        }

        if !parse_flag(&row[0], "save clan lock")? {
            return Err(unavailable("timed out waiting for the clan write lock"));
        }
        let clan_id = ClanId(parse(&row[1], "saved clan id")?);
        let existed = parse_flag(&row[2], "save clan existing row")?;
        let inserted = parse_flag(&row[3], "save clan inserted row")?;
        if !existed && !inserted {
            return Err(invalid("save clan did not update or insert a row"));
        }
        Ok(clan_id)
    }

    fn delete_clan(&self, clan_id: ClanId) -> Result<(), PersistenceError> {
        let rows = self.query(&clan_delete_sql(clan_id)?)?;
        let row = rows
            .last()
            .ok_or_else(|| invalid("delete clan did not return a result"))?;
        if row.len() != 1 {
            return Err(invalid("delete clan returned an unexpected column count"));
        }
        if !parse_flag(&row[0], "delete clan lock")? {
            return Err(unavailable("timed out waiting for the clan write lock"));
        }
        Ok(())
    }

    fn save_player_and_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan: &crate::ClanRecord,
    ) -> Result<(u64, ClanId), PersistenceError> {
        player
            .validate()
            .map_err(|error| invalid(error.to_string()))?;
        let new_version = next_player_version(expected_version)?;
        let rows = self.query(&player_and_clan_save_sql(player, expected_version, clan)?)?;
        let row = rows
            .last()
            .ok_or_else(|| invalid("save player and clan did not return a result"))?;
        if row.len() != 5 {
            return Err(invalid(
                "save player and clan returned an unexpected column count",
            ));
        }
        if !parse_flag(&row[0], "save clan lock")? {
            return Err(unavailable("timed out waiting for the clan write lock"));
        }
        let updated: u64 = parse(&row[4], "player save row count")?;
        if updated == 0 {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: self.current_version(player.id)?,
            });
        }
        let clan_id = ClanId(parse(&row[1], "saved clan id")?);
        let existed = parse_flag(&row[2], "save clan existing row")?;
        let inserted = parse_flag(&row[3], "save clan inserted row")?;
        if !existed && !inserted {
            return Err(invalid("save clan did not update or insert a row"));
        }
        Ok((new_version, clan_id))
    }

    fn save_player_and_delete_clan(
        &self,
        player: &PlayerSnapshot,
        expected_version: u64,
        clan_id: ClanId,
    ) -> Result<u64, PersistenceError> {
        player
            .validate()
            .map_err(|error| invalid(error.to_string()))?;
        let new_version = next_player_version(expected_version)?;
        let rows = self.query(&player_and_clan_delete_sql(
            player,
            expected_version,
            clan_id,
        )?)?;
        let row = rows
            .last()
            .ok_or_else(|| invalid("save player and delete clan did not return a result"))?;
        if row.len() != 2 {
            return Err(invalid(
                "save player and delete clan returned an unexpected column count",
            ));
        }
        if !parse_flag(&row[0], "delete clan lock")? {
            return Err(unavailable("timed out waiting for the clan write lock"));
        }
        let updated: u64 = parse(&row[1], "player save row count")?;
        if updated == 0 {
            return Err(PersistenceError::Conflict {
                player_id: player.id,
                expected: expected_version,
                actual: self.current_version(player.id)?,
            });
        }
        Ok(new_version)
    }
}

fn decode_clan_row(row: &[String]) -> Result<crate::ClanRecord, PersistenceError> {
    if row.len() != 12 {
        return Err(invalid("clan query returned an unexpected column count"));
    }
    let members_json = decode_hex(&row[9])?;
    let members = decode_clan_members(&members_json)
        .ok_or_else(|| invalid("clan.members is not a valid legacy member array"))?;
    let _tops = decode_hex(&row[10])?;
    let id: i32 = parse(&row[0], "clan.id")?;
    if id < 0 {
        return Err(invalid("clan table contains a negative id"));
    }

    Ok(crate::ClanRecord {
        id: ClanId(i64::from(id)),
        name: decode_hex(&row[1])?,
        name2: decode_hex(&row[2])?,
        slogan: decode_hex(&row[3])?,
        img_id: parse(&row[4], "clan.img_id")?,
        power_point: parse(&row[5], "clan.power_point")?,
        max_member: parse(&row[6], "clan.max_member")?,
        clan_point: parse(&row[7], "clan.clan_point")?,
        level: parse(&row[8], "clan.level")?,
        members,
        create_time: parse(&row[11], "clan.create_time")?,
    })
}

fn clan_save_sql(clan: &crate::ClanRecord) -> Result<String, PersistenceError> {
    if clan.id.0 < -1 {
        return Err(invalid("clan creation sentinel must be -1"));
    }
    if clan.id.0 > i64::from(i32::MAX) {
        return Err(invalid("clan.id exceeds the legacy INT range"));
    }

    let name = sql_text(&clan.name);
    let name2 = sql_text(&clan.name2);
    let slogan = sql_text(&clan.slogan);
    let members = sql_text(&encode_clan_members(&clan.members));
    let tops = sql_text("cc");
    Ok(format!(
        "SELECT GET_LOCK('{CLAN_WRITE_LOCK}', 5) INTO @rust_clan_lock; \
         START TRANSACTION; \
         SET @rust_clan_id = IF(COALESCE(@rust_clan_lock, 0) = 1, \
             IF({} < 0, (SELECT next_id FROM (SELECT COALESCE(MAX(id), -1) + 1 AS next_id \
             FROM clan) AS rust_clan_ids), {}), NULL); \
         UPDATE clan SET NAME = {name}, NAME_2 = {name2}, slogan = {slogan}, img_id = {}, \
             power_point = {}, max_member = {}, clan_point = {}, LEVEL = {}, \
             members = {members}, tops = {tops}, create_time = FROM_UNIXTIME({}) \
         WHERE COALESCE(@rust_clan_lock, 0) = 1 AND id = @rust_clan_id; \
         SET @rust_clan_exists = EXISTS(SELECT 1 FROM clan WHERE id = @rust_clan_id LIMIT 1); \
         INSERT INTO clan (id, NAME, NAME_2, slogan, img_id, power_point, max_member, clan_point, \
             LEVEL, members, tops, create_time) \
         SELECT @rust_clan_id, {name}, {name2}, {slogan}, {}, {}, {}, {}, {}, {members}, {tops}, \
             FROM_UNIXTIME({}) FROM DUAL \
         WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_clan_exists = 0; \
         SET @rust_clan_inserted = ROW_COUNT(); \
         COMMIT; \
         SELECT COALESCE(@rust_clan_lock, 0), @rust_clan_id, @rust_clan_exists, \
             @rust_clan_inserted; \
         DO RELEASE_LOCK('{CLAN_WRITE_LOCK}');",
        clan.id.0,
        clan.id.0,
        clan.img_id,
        clan.power_point,
        clan.max_member,
        clan.clan_point,
        clan.level,
        clan.create_time,
        clan.img_id,
        clan.power_point,
        clan.max_member,
        clan.clan_point,
        clan.level,
        clan.create_time,
    ))
}

fn clan_delete_sql(clan_id: ClanId) -> Result<String, PersistenceError> {
    let clan_id =
        i32::try_from(clan_id.0).map_err(|_| invalid("clan.id is outside the legacy INT range"))?;
    if clan_id < 0 {
        return Err(invalid("cannot delete a negative clan id"));
    }
    Ok(format!(
        "SELECT GET_LOCK('{CLAN_WRITE_LOCK}', 5) INTO @rust_clan_lock; \
         START TRANSACTION; \
         DELETE FROM clan WHERE COALESCE(@rust_clan_lock, 0) = 1 AND id = {clan_id}; \
         COMMIT; \
         SELECT COALESCE(@rust_clan_lock, 0); \
         DO RELEASE_LOCK('{CLAN_WRITE_LOCK}');"
    ))
}

fn player_and_clan_save_sql(
    player: &PlayerSnapshot,
    expected_version: u64,
    clan: &crate::ClanRecord,
) -> Result<String, PersistenceError> {
    if clan.id.0 < -1 {
        return Err(invalid("clan creation sentinel must be -1"));
    }
    if clan.id.0 > i64::from(i32::MAX) {
        return Err(invalid("clan.id exceeds the legacy INT range"));
    }
    if clan.id.0 >= 0 {
        if let Some(player_clan_id) = player.clan_id {
            if player_clan_id != clan.id {
                return Err(invalid(
                    "player.clan_id does not match the clan being saved",
                ));
            }
        }
    }

    let name = sql_text(&clan.name);
    let name2 = sql_text(&clan.name2);
    let slogan = sql_text(&clan.slogan);
    let members = sql_text(&encode_clan_members(&clan.members));
    let tops = sql_text("cc");

    let clan_id_expr = if clan.id.0 < 0 {
        "@rust_clan_id".to_owned()
    } else {
        player
            .clan_id
            .map_or("-1".to_owned(), |id| id.0.to_string())
    };

    let player_update = player_update_sql_with_clan_expr(
        player,
        expected_version,
        &clan_id_expr,
        Some("COALESCE(@rust_clan_lock, 0) = 1"),
    );

    Ok(format!(
        "SELECT GET_LOCK('{CLAN_WRITE_LOCK}', 5) INTO @rust_clan_lock; \
         START TRANSACTION; \
         SET @rust_clan_id = IF(COALESCE(@rust_clan_lock, 0) = 1, \
             IF({} < 0, (SELECT next_id FROM (SELECT COALESCE(MAX(id), -1) + 1 AS next_id \
             FROM clan) AS rust_clan_ids), {}), NULL); \
         {} \
         SET @rust_player_saved = ROW_COUNT(); \
         UPDATE clan SET NAME = {name}, NAME_2 = {name2}, slogan = {slogan}, img_id = {}, \
             power_point = {}, max_member = {}, clan_point = {}, LEVEL = {}, \
             members = {members}, tops = {tops}, create_time = FROM_UNIXTIME({}) \
         WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND id = @rust_clan_id; \
         SET @rust_clan_exists = EXISTS(SELECT 1 FROM clan WHERE id = @rust_clan_id LIMIT 1); \
         INSERT INTO clan (id, NAME, NAME_2, slogan, img_id, power_point, max_member, clan_point, \
             LEVEL, members, tops, create_time) \
         SELECT @rust_clan_id, {name}, {name2}, {slogan}, {}, {}, {}, {}, {}, {members}, {tops}, \
             FROM_UNIXTIME({}) FROM DUAL \
         WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND @rust_clan_exists = 0; \
         SET @rust_clan_inserted = ROW_COUNT(); \
         COMMIT; \
         SELECT COALESCE(@rust_clan_lock, 0), @rust_clan_id, @rust_clan_exists, \
             @rust_clan_inserted, @rust_player_saved; \
         DO RELEASE_LOCK('{CLAN_WRITE_LOCK}');",
        clan.id.0,
        clan.id.0,
        player_update,
        clan.img_id,
        clan.power_point,
        clan.max_member,
        clan.clan_point,
        clan.level,
        clan.create_time,
        clan.img_id,
        clan.power_point,
        clan.max_member,
        clan.clan_point,
        clan.level,
        clan.create_time,
    ))
}

fn player_and_clan_delete_sql(
    player: &PlayerSnapshot,
    expected_version: u64,
    clan_id: ClanId,
) -> Result<String, PersistenceError> {
    let clan_id_i32 =
        i32::try_from(clan_id.0).map_err(|_| invalid("clan.id is outside the legacy INT range"))?;
    if clan_id_i32 < 0 {
        return Err(invalid("cannot delete a negative clan id"));
    }

    let player_update = player_update_sql_with_clan_expr(
        player,
        expected_version,
        "-1",
        Some("COALESCE(@rust_clan_lock, 0) = 1"),
    );

    Ok(format!(
        "SELECT GET_LOCK('{CLAN_WRITE_LOCK}', 5) INTO @rust_clan_lock; \
         START TRANSACTION; \
         {} \
         SET @rust_player_saved = ROW_COUNT(); \
         DELETE FROM clan WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND id = {clan_id_i32}; \
         COMMIT; \
         SELECT COALESCE(@rust_clan_lock, 0), @rust_player_saved; \
         DO RELEASE_LOCK('{CLAN_WRITE_LOCK}');",
        player_update
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fusion_points_sql_save_preserves_all_signed_java_coefficients() {
        let mut player = crate::new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_907),
                name: "FusionSave".to_owned(),
                gender: nro_domain::Gender::Earth,
                head: 0,
            },
            PlayerId(907),
        );
        for value in [i32::MIN, -53, 0, 13, i32::MAX] {
            player.fusion_points = nro_domain::FusionPointBonuses {
                hp: value,
                mp: value.wrapping_neg(),
                damage: value.wrapping_add(1),
            };
            let sql = player_update_sql(&player, 7);
            assert!(sql.contains(&format!("p.hp_point_fusion = {}", player.fusion_points.hp)));
            assert!(sql.contains(&format!("p.mp_point_fusion = {}", player.fusion_points.mp)));
            assert!(sql.contains(&format!(
                "p.dame_point_fusion = {}",
                player.fusion_points.damage
            )));
            assert!(sql.contains("v.version = 7"));
            assert!(sql.contains("v.version = v.version + 1"));
        }
    }

    #[test]
    fn boss_hunt_sql_saves_the_separate_counter_not_inventory_currency() {
        let mut player = crate::new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_848),
                name: "bhmbind848".to_owned(),
                gender: nro_domain::Gender::Earth,
                head: 0,
            },
            PlayerId(848),
        );
        player.event_currency = 400;
        player.event_points.boss_hunt = i32::MIN;
        let sql = player_update_sql(&player, 0);
        assert!(sql.contains("p.event_point_boss = -2147483648"));
        assert!(sql.contains(&format!(
            "p.data_inventory = {}",
            sql_text(&encode_inventory(&player))
        )));
        assert!(
            player_create_sql(&NewPlayer {
                account_id: AccountId(1_848),
                name: "bhmbind848".to_owned(),
                gender: nro_domain::Gender::Earth,
                head: 0
            })
            .contains("event_point_boss")
        );
    }

    #[test]
    fn text_literals_cannot_inject_sql() {
        assert_eq!(
            sql_text("a' OR 1=1 --"),
            "CONVERT(UNHEX('6127204F5220313D31202D2D') USING utf8mb4)"
        );
    }

    #[test]
    fn config_debug_redacts_password() {
        let config = MariaDbConfig {
            host: "127.0.0.1".to_owned(),
            port: 3306,
            database: "nrochill".to_owned(),
            username: "root".to_owned(),
            executable: "mariadb".into(),
            password: "secret".to_owned(),
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains("secret"));
        assert!(debug.contains("<redacted>"));
    }

    #[test]
    fn clan_index_migration_preflights_duplicate_ids() {
        assert!(ensure_no_duplicate_clan_ids(&[]).is_ok());
        let error =
            ensure_no_duplicate_clan_ids(&[vec!["7".to_owned(), "2".to_owned()]]).unwrap_err();
        assert!(error.to_string().contains("2 rows with id 7"));
        assert!(CLAN_DUPLICATE_PREFLIGHT_SQL.contains("HAVING COUNT(*) > 1"));
        assert!(CLAN_UNIQUE_INDEX_SQL.contains("UNIQUE INDEX IF NOT EXISTS"));
        assert!(CLAN_UNIQUE_INDEX_SQL.contains("(id)"));
    }

    #[test]
    fn player_version_overflow_is_rejected_before_sql_generation() {
        assert_eq!(next_player_version(41).unwrap(), 42);
        assert!(next_player_version(u64::MAX).is_err());
    }

    fn test_clan(id: i64) -> crate::ClanRecord {
        crate::ClanRecord {
            id: ClanId(id),
            name: "Capsule ' Corp".to_owned(),
            name2: "CC".to_owned(),
            slogan: "Build \\ \"the future\" – xây dựng".to_owned(),
            img_id: 12,
            power_point: 9_876_543,
            max_member: 15,
            clan_point: 321,
            level: 4,
            members: vec![crate::ClanMemberRecord {
                id: PlayerId(45),
                name: "Bulma \\ \"Brief\"".to_owned(),
                head: 101,
                body: 102,
                leg: 103,
                role: 0,
                power: 4_567_890,
                donate: 17,
                receive_donate: 8,
                clan_point: 44,
                member_point: 55,
                join_time: 1_700_000_000,
                ask_pea_time: 1_700_000_123_456,
            }],
            create_time: 1_699_999_999,
        }
    }

    #[test]
    fn legacy_clan_member_codec_round_trips_all_fields() {
        let clan = test_clan(0);
        let encoded = encode_clan_members(&clan.members);

        assert!(encoded.contains(r#""ask_pea_time":1700000123456"#));
        assert_eq!(decode_clan_members(&encoded), Some(clan.members));
        let trailing_comma = format!("{},]", &encoded[..encoded.len() - 1]);
        assert!(decode_clan_members(&trailing_comma).is_none());
        assert!(decode_clan_members(r#"[{"id":1}]"#).is_none());
        assert!(decode_clan_members(&encoded[..encoded.len() - 1]).is_none());
    }

    #[test]
    fn clan_row_decodes_hex_legacy_strings_and_members() {
        let clan = test_clan(0);
        let row = vec![
            clan.id.0.to_string(),
            encode_hex(clan.name.as_bytes()),
            encode_hex(clan.name2.as_bytes()),
            encode_hex(clan.slogan.as_bytes()),
            clan.img_id.to_string(),
            clan.power_point.to_string(),
            clan.max_member.to_string(),
            clan.clan_point.to_string(),
            clan.level.to_string(),
            encode_hex(encode_clan_members(&clan.members).as_bytes()),
            encode_hex(b"cc"),
            clan.create_time.to_string(),
        ];

        assert_eq!(decode_clan_row(&row).unwrap(), clan);

        let mut negative_id = row;
        negative_id[0] = "-1".to_owned();
        assert!(decode_clan_row(&negative_id).is_err());
    }

    #[test]
    fn clan_save_sql_uses_named_lock_update_then_insert_and_negative_sentinel() {
        let legacy_zero = test_clan(0);
        let zero_sql = clan_save_sql(&legacy_zero).unwrap();
        assert!(zero_sql.contains(&format!("GET_LOCK('{CLAN_WRITE_LOCK}', 5)")));
        assert!(zero_sql.contains("IF(0 < 0"));
        assert!(zero_sql.contains(&sql_text(&legacy_zero.name)));
        assert!(zero_sql.contains(&sql_text(&legacy_zero.slogan)));
        assert!(zero_sql.contains(&sql_text(&encode_clan_members(&legacy_zero.members))));
        assert!(zero_sql.contains("create_time = FROM_UNIXTIME(1699999999)"));
        assert!(!zero_sql.contains("ON DUPLICATE KEY"));
        assert!(
            zero_sql.find("UPDATE clan SET").unwrap() < zero_sql.find("INSERT INTO clan").unwrap()
        );

        let new_sql = clan_save_sql(&test_clan(-1)).unwrap();
        assert!(new_sql.contains("IF(-1 < 0"));
        assert!(new_sql.contains("COALESCE(MAX(id), -1) + 1"));
        assert!(clan_save_sql(&test_clan(-2)).is_err());
    }

    #[test]
    fn clan_delete_accepts_legacy_zero_but_rejects_sentinel() {
        assert!(clan_delete_sql(ClanId(0)).unwrap().contains("id = 0"));
        assert!(clan_delete_sql(ClanId(-1)).is_err());
    }

    #[test]
    fn player_update_sql_persists_head_clan_membership_and_social_contacts() {
        let mut player = crate::new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(7),
                name: "broly".to_owned(),
                gender: nro_domain::Gender::Saiyan,
                head: 6,
            },
            PlayerId(11),
        );
        player.clan_id = Some(ClanId(0));
        player.friends = vec![nro_domain::SocialContact {
            id: PlayerId(45),
            name: "Bulma \"Brief\" \\ VIP".to_owned(),
            head: 101,
            body: 102,
            leg: 103,
            bag: 4,
            power: 4_567_890,
        }];
        player.enemies = vec![nro_domain::SocialContact {
            id: PlayerId(46),
            name: "Tấm 😀".to_owned(),
            head: 201,
            body: 202,
            leg: 203,
            bag: -1,
            power: 9_876_543_210,
        }];
        let sql = player_update_sql(&player, 3);
        assert!(sql.contains("p.head = 6"));
        assert!(sql.contains("p.clan_id = 0"));
        assert!(sql.contains(&format!(
            "p.friends = {}",
            sql_text(&encode_social_contacts(&player.friends))
        )));
        assert!(sql.contains(&format!(
            "p.enemies = {}",
            sql_text(&encode_social_contacts(&player.enemies))
        )));
        assert!(sql.contains(
            "WHERE p.id = 11 AND p.account_id = 7 AND BINARY p.name = BINARY CONVERT(UNHEX('62726F6C79') USING utf8mb4) AND v.version = 3"
        ));

        player.clan_id = None;
        assert!(player_update_sql(&player, 3).contains("p.clan_id = -1"));
    }

    #[test]
    fn player_create_sql_serializes_and_guards_duplicate_checks() {
        let player = NewPlayer {
            account_id: AccountId(7),
            name: "broly".to_owned(),
            gender: nro_domain::Gender::Saiyan,
            head: 6,
        };
        let sql = player_create_sql(&player);

        assert!(sql.contains(&format!("GET_LOCK('{PLAYER_CREATE_LOCK}', 5)")));
        assert!(sql.contains("WHERE name = CONVERT(UNHEX('62726F6C79') USING utf8mb4)"));
        assert!(sql.contains("WHERE account_id = 7"));
        assert!(sql.contains("WHERE COALESCE(@rust_create_lock, 0) = 1"));
        assert!(sql.contains("AND @rust_duplicate_name = 0 AND @rust_duplicate_account = 0"));
        assert!(sql.contains("WHERE @rust_created = 1"));
        assert!(sql.contains(&format!("RELEASE_LOCK('{PLAYER_CREATE_LOCK}')")));
    }

    #[test]
    fn consignment_options_round_trip_legacy_json() {
        let options = vec![
            ItemOption {
                option_id: 86,
                param: 1,
            },
            ItemOption {
                option_id: 235,
                param: -7,
            },
        ];
        let encoded = encode_consignment_options(&options);
        assert_eq!(encoded, r#"[{"id":86,"param":1},{"id":235,"param":-7}]"#);
        assert_eq!(decode_consignment_options(&encoded).unwrap(), options);
        assert_eq!(
            decode_consignment_options(r#"[ { "param": 3, "id": 87 } ]"#).unwrap(),
            vec![ItemOption {
                option_id: 87,
                param: 3,
            }]
        );
    }

    #[test]
    fn consignment_decode_caps_equipment_stars_at_eight() {
        let options = decode_consignment_options(
            r#"[{"id":107,"param":12},{"id":102,"param":15},{"id":50,"param":99}]"#,
        )
        .unwrap();

        assert_eq!(options[0].param, nro_domain::MAX_EQUIPMENT_STARS);
        assert_eq!(options[1].param, nro_domain::MAX_EQUIPMENT_STARS);
        assert_eq!(options[2].param, 99);
    }

    #[test]
    fn consignment_stack_limit_round_trips_9999_and_rejects_overflow() {
        let mut row = vec![
            "1".to_owned(),
            "2".to_owned(),
            "3".to_owned(),
            "14".to_owned(),
            "100".to_owned(),
            "-1".to_owned(),
            "9999".to_owned(),
            encode_hex(b"[]"),
            "123".to_owned(),
            "0".to_owned(),
        ];
        let record = decode_consignment_row(&row).unwrap();
        assert_eq!(record.quantity, 9_999);
        let mut sql = String::new();
        append_consignment_replace_sql(&mut sql, &[record], None).unwrap();
        assert!(sql.contains("9999"));
        row[6] = "10000".to_owned();
        assert!(decode_consignment_row(&row).is_err());
    }

    #[test]
    fn consignment_row_rejects_invalid_currency_shape() {
        let row = vec![
            "1".to_owned(),
            "2".to_owned(),
            "0".to_owned(),
            "14".to_owned(),
            "100".to_owned(),
            "100".to_owned(),
            "1".to_owned(),
            encode_hex(b"[]"),
            "123".to_owned(),
            "0".to_owned(),
        ];
        assert!(decode_consignment_row(&row).is_err());
    }

    #[test]
    fn guarded_consignment_sql_only_replaces_market_after_player_save() {
        let record = ConsignmentRecord {
            id: 1,
            player_id: PlayerId(2),
            tab: 3,
            item_id: ItemTemplateId(14),
            gold_price: 100,
            ruby_price: -1,
            quantity: 1,
            options: Vec::new(),
            listed_at_ms: 123,
            sold: false,
        };
        let mut sql = String::new();
        append_consignment_replace_sql(&mut sql, &[record], Some("@saved > 0")).unwrap();
        assert!(sql.contains("DELETE FROM shop_ky_gui WHERE @saved > 0"));
        assert!(sql.contains("SELECT 1, 2, '', 3, 14, 100, -1, 1"));
        assert!(sql.contains("WHERE @saved > 0"));
    }

    #[test]
    fn new_player_defaults_match_java_shapes() {
        let player = NewPlayer {
            account_id: AccountId(1),
            name: "broly".to_owned(),
            gender: nro_domain::Gender::Saiyan,
            head: 6,
        };
        let defaults = NewPlayerDefaults::new(&player);
        assert_eq!(defaults.location, "[41,100,384]");
        assert_eq!(defaults.points.split(',').count(), 13);
        assert!(defaults.items_body.starts_with("[\"[2,1,"));
        assert_eq!(defaults.item_time.split(',').count(), 33);
        assert_eq!(defaults.skill_shortcuts, "[4,-1,-1,-1,-1,-1,-1,-1,-1,-1]");
    }

    #[test]
    fn player_and_clan_save_sql_is_single_atomic_tx_with_named_lock_and_version_guard() {
        let mut player = crate::new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1),
                name: "goku".to_owned(),
                gender: nro_domain::Gender::Earth,
                head: 0,
            },
            PlayerId(10),
        );
        // 1. New clan creation with sentinel -1
        let new_clan = test_clan(-1);
        let sql = player_and_clan_save_sql(&player, 5, &new_clan).unwrap();
        assert_eq!(sql.matches("START TRANSACTION;").count(), 1);
        assert_eq!(sql.matches("COMMIT;").count(), 1);
        assert!(sql.contains(&format!("GET_LOCK('{CLAN_WRITE_LOCK}', 5)")));
        assert!(sql.contains(&format!("RELEASE_LOCK('{CLAN_WRITE_LOCK}')")));
        assert!(sql.contains("p.clan_id = @rust_clan_id"));
        assert!(sql.contains("UPDATE clan SET"));
        assert!(sql.contains("WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND id = @rust_clan_id"));
        assert!(sql.contains("INSERT INTO clan"));
        assert!(sql.contains("WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND @rust_clan_exists = 0"));
        assert!(sql.contains("SELECT COALESCE(@rust_clan_lock, 0), @rust_clan_id, @rust_clan_exists, @rust_clan_inserted, @rust_player_saved;"));

        // 2. Member leaving clan: player.clan_id is None, clan.id >= 0
        let existing_clan = test_clan(7);
        player.clan_id = None;
        let leave_sql = player_and_clan_save_sql(&player, 5, &existing_clan).unwrap();
        assert!(leave_sql.contains("p.clan_id = -1"));
        assert!(leave_sql.contains("AND id = @rust_clan_id"));

        // 3. Member remaining in clan: player.clan_id is Some(ClanId(7))
        player.clan_id = Some(ClanId(7));
        let member_sql = player_and_clan_save_sql(&player, 5, &existing_clan).unwrap();
        assert!(member_sql.contains("p.clan_id = 7"));

        // 4. Mismatch between player.clan_id and clan.id rejected
        player.clan_id = Some(ClanId(99));
        assert!(player_and_clan_save_sql(&player, 5, &existing_clan).is_err());

        // 5. Invalid sentinel < -1 rejected
        let invalid_sentinel = test_clan(-2);
        assert!(player_and_clan_save_sql(&player, 5, &invalid_sentinel).is_err());
    }

    #[test]
    fn player_and_clan_delete_sql_is_single_atomic_tx_with_named_lock_and_version_guard() {
        let player = crate::new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1),
                name: "vegeta".to_owned(),
                gender: nro_domain::Gender::Saiyan,
                head: 1,
            },
            PlayerId(20),
        );
        let sql = player_and_clan_delete_sql(&player, 2, ClanId(42)).unwrap();
        assert_eq!(sql.matches("START TRANSACTION;").count(), 1);
        assert_eq!(sql.matches("COMMIT;").count(), 1);
        assert!(sql.contains(&format!("GET_LOCK('{CLAN_WRITE_LOCK}', 5)")));
        assert!(sql.contains(&format!("RELEASE_LOCK('{CLAN_WRITE_LOCK}')")));
        assert!(sql.contains("p.clan_id = -1"));
        assert!(sql.contains("SET @rust_player_saved = ROW_COUNT();"));
        assert!(sql.contains("DELETE FROM clan WHERE COALESCE(@rust_clan_lock, 0) = 1 AND @rust_player_saved > 0 AND id = 42;"));
        assert!(sql.contains("SELECT COALESCE(@rust_clan_lock, 0), @rust_player_saved;"));

        // Negative clan_id rejected
        assert!(player_and_clan_delete_sql(&player, 2, ClanId(-1)).is_err());
    }
}
