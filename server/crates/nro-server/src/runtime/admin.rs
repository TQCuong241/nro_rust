fn optional_admin_u8(fields: &BTreeMap<String, String>, key: &str) -> Result<Option<u8>, String> {
    fields
        .get(key)
        .filter(|v| !v.trim().is_empty() && *v != "null")
        .map(|v| {
            v.trim()
                .parse::<u8>()
                .map_err(|_| format!("TrÆ°á»ng {key} pháº£i lÃ  sá»‘ nguyÃªn 8-bit"))
        })
        .transpose()
}
use super::{
    AdminPlayerChanges, RolledLiveDrop, RuntimeHandler, SessionRegistry, SessionState,
    admin_boss_status::write_admin_boss_status, admin_reward_delivery_marker,
    apply_pending_admin_reward, bootstrap::live_custom_boss_definition, find_shop_offer_with_tab,
    json_escape_runtime, santa_shop, seeded_range_i32, shop_currency, shop_offer_from_override,
    shop_uses_unmigrated_purchase_state, unix_time_millis,
};
use crate::{
    admin_runtime::{
        AdminRuntimeCommand, PendingAdminRuntimeCommand, claim_admin_runtime_commands,
        complete_admin_runtime_command, reject_admin_runtime_command, start_admin_runtime_command,
    },
    live_ops::{
        LiveBossOverride, LiveCustomBoss, LiveDropRule, LiveDropSource, LiveMapGoldOverride,
        LiveMobOverride, LiveRankingStats, LiveShopOfferOverride, StoredAdminReward,
    },
    logging::{self, Level},
};
use nro_domain::{
    Gender, InventoryItem, ItemOption, ItemTemplateId, MAX_EQUIPMENT_STARS, MapId, MobTemplateId,
    PlayerId, PlayerSnapshot, Position, Wallet, ZoneId, is_equipment_star_option,
};
use nro_persistence::{
    AccountRepository, AdminAccountMutation, PlayerRepository, player_names_equal,
};
use nro_services::{
    EconomyService, encode_currency, encode_item_bag_update, encode_player_hp, encode_player_mp,
    encode_player_stats,
};
use nro_world::{WorldCommand, WorldEvent};
use std::{
    collections::BTreeMap,
    fmt,
    fmt::Write as _,
    io,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const ADMIN_CONTROL_INTERVAL: Duration = Duration::from_millis(100);
const ADMIN_RUNTIME_STATUS_INTERVAL: Duration = Duration::from_secs(1);

fn admin_runtime_success_json(action: &str, message: &str, data: Option<&str>) -> String {
    format!(
        r#"{{"success":true,"action":"{}","message":"{}","data":{}}}"#,
        json_escape_runtime(action),
        json_escape_runtime(message),
        data.unwrap_or("null"),
    )
}

fn admin_runtime_error_json(message: &str) -> String {
    format!(
        r#"{{"success":false,"error":"{}"}}"#,
        json_escape_runtime(message)
    )
}

fn required_admin_field<'a>(
    fields: &'a BTreeMap<String, String>,
    key: &str,
) -> Result<&'a str, String> {
    fields
        .get(key)
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("Thiáº¿u trÆ°á»ng {key}"))
}

fn parse_admin_bool(value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err("GiÃ¡ trá»‹ báº­t/táº¯t khÃ´ng há»£p lá»‡".to_owned()),
    }
}

fn parse_admin_i64(value: &str, field: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| format!("{field} khÃ´ng pháº£i sá»‘ há»£p lá»‡"))
}

fn parse_admin_i32(value: &str, field: &str) -> Result<i32, String> {
    value
        .trim()
        .parse::<i32>()
        .map_err(|_| format!("{field} vÆ°á»£t giá»›i háº¡n sá»‘ nguyÃªn"))
}

fn parse_admin_i16(value: &str, field: &str) -> Result<i16, String> {
    value
        .trim()
        .parse::<i16>()
        .map_err(|_| format!("{field} vÆ°á»£t giá»›i háº¡n sá»‘ nguyÃªn ngáº¯n"))
}

fn parse_admin_i8(value: &str, field: &str) -> Result<i8, String> {
    value
        .trim()
        .parse::<i8>()
        .map_err(|_| format!("{field} vÆ°á»£t giá»›i háº¡n byte"))
}

fn parse_admin_u16(value: &str, field: &str) -> Result<u16, String> {
    value
        .trim()
        .parse::<u16>()
        .map_err(|_| format!("{field} pháº£i lÃ  sá»‘ nguyÃªn dÆ°Æ¡ng há»£p lá»‡"))
}

fn parse_admin_u32(value: &str, field: &str) -> Result<u32, String> {
    value
        .trim()
        .parse::<u32>()
        .map_err(|_| format!("{field} pháº£i lÃ  sá»‘ nguyÃªn dÆ°Æ¡ng há»£p lá»‡"))
}

fn parse_admin_u64(value: &str, field: &str) -> Result<u64, String> {
    value
        .trim()
        .parse::<u64>()
        .map_err(|_| format!("{field} pháº£i lÃ  sá»‘ nguyÃªn dÆ°Æ¡ng há»£p lá»‡"))
}

fn optional_admin_i16(fields: &BTreeMap<String, String>, key: &str) -> Result<Option<i16>, String> {
    fields
        .get(key)
        .filter(|value| {
            !value.trim().is_empty() && value.trim() != "null" && value.trim() != "undefined"
        })
        .map(|value| parse_admin_i16(value, key))
        .transpose()
}

fn optional_admin_i32(fields: &BTreeMap<String, String>, key: &str) -> Result<Option<i32>, String> {
    fields
        .get(key)
        .filter(|value| {
            !value.trim().is_empty() && value.trim() != "null" && value.trim() != "undefined"
        })
        .map(|value| parse_admin_i32(value, key))
        .transpose()
}

fn optional_admin_u64(fields: &BTreeMap<String, String>, key: &str) -> Result<Option<u64>, String> {
    fields
        .get(key)
        .filter(|value| !value.trim().is_empty())
        .map(|value| parse_admin_u64(value, key))
        .transpose()
}

fn optional_json_number<T: fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

fn optional_nonnegative_admin_i64(
    fields: &BTreeMap<String, String>,
    key: &str,
) -> Result<Option<i64>, String> {
    let Some(value) = fields.get(key).filter(|value| !value.trim().is_empty()) else {
        return Ok(None);
    };
    let value = parse_admin_i64(value, key)?;
    if value < 0 {
        return Err(format!("{key} khÃ´ng Ä‘Æ°á»£c Ã¢m"));
    }
    Ok(Some(value))
}

pub(crate) fn parse_admin_item_options(raw: Option<&str>) -> Result<Vec<ItemOption>, String> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(vec![ItemOption {
            option_id: 73,
            param: 0,
        }]);
    };
    let mut options = Vec::new();
    for part in raw
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let (option_id, param) = part
            .split_once(':')
            .ok_or_else(|| "Option pháº£i cÃ³ dáº¡ng ID:giÃ¡_trá»‹,ID:giÃ¡_trá»‹".to_owned())?;
        let option_id = parse_admin_i16(option_id, "option_id")?;
        let param = parse_admin_i32(param, "option_param")?;
        if is_equipment_star_option(option_id) && !(0..=MAX_EQUIPMENT_STARS).contains(&param) {
            return Err(format!(
                "Sá»‘ sao trang bá»‹ pháº£i tá»« 0 Ä‘áº¿n {MAX_EQUIPMENT_STARS}"
            ));
        }
        options.push(ItemOption { option_id, param });
        if options.len() > 32 {
            return Err("Má»™t váº­t pháº©m tá»‘i Ä‘a 32 option".to_owned());
        }
    }
    if options.is_empty() {
        return Err("Danh sÃ¡ch option khÃ´ng há»£p lá»‡".to_owned());
    }
    Ok(options)
}

fn parse_admin_item_options_optional(raw: Option<&str>) -> Result<Vec<ItemOption>, String> {
    if raw.is_none_or(|value| value.trim().is_empty()) {
        Ok(Vec::new())
    } else {
        parse_admin_item_options(raw)
    }
}

fn admin_options_text(options: &[ItemOption]) -> String {
    options
        .iter()
        .map(|option| format!("{}:{}", option.option_id, option.param))
        .collect::<Vec<_>>()
        .join(",")
}

fn encode_live_ranking_rows(
    rows: &[(i64, LiveRankingStats)],
    score: impl Fn(&LiveRankingStats) -> u64,
) -> String {
    rows.iter()
        .take(100)
        .map(|(player_id, stats)| {
            format!(
                r#"{{"player_id":{player_id},"name":"{}","score":{}}}"#,
                json_escape_runtime(&stats.player_name),
                score(stats),
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn encode_live_mission_ranking_rows(rows: &[(i64, LiveRankingStats)]) -> String {
    rows.iter()
        .take(100)
        .map(|(player_id, stats)| {
            format!(
                r#"{{"player_id":{player_id},"name":"{}","mission_id":{},"mission_index":{},"mission_count":{}}}"#,
                json_escape_runtime(&stats.player_name),
                stats.mission_id,
                stats.mission_index,
                stats.mission_count,
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn update_live_ranking_stats(stats: &mut LiveRankingStats, player: &PlayerSnapshot) {
    stats.player_name.clone_from(&player.name);
    stats.noel=player.item_time.noel.scores;
    stats.mission_id = u16::try_from(player.main_task.id).unwrap_or_default();
    stats.mission_index = player.main_task.index;
    stats.mission_count = i32::from(player.main_task.count);
    stats.master_power = u64::try_from(player.power).unwrap_or_default();
    stats.disciple_power = player
        .pet
        .as_ref()
        .and_then(|pet| u64::try_from(pet.power).ok())
        .unwrap_or_default();
}

fn apply_admin_i64_value(
    mode: &str,
    current: &mut i64,
    value: Option<i64>,
    minimum: i64,
    maximum: i64,
) {
    let Some(value) = value else {
        return;
    };
    let next = if mode == "set" {
        value
    } else {
        current.saturating_add(value)
    };
    *current = next.clamp(minimum, maximum);
}

fn find_admin_player_session(sessions: &SessionRegistry, target: &str) -> Option<u64> {
    if let Ok(player_id) = target.trim().parse::<i64>()
        && let Some(session_id) = sessions.session_for_player(PlayerId(player_id))
    {
        return Some(session_id);
    }
    sessions.iter().find_map(|(session_id, state)| match state {
        SessionState::Active(player) if player_names_equal(&player.name, target.trim()) => {
            Some(*session_id)
        }
        _ => None,
    })
}

fn encode_admin_player_json(
    player: &PlayerSnapshot,
    online: bool,
    session_id: Option<u64>,
) -> String {
    let gender = match player.gender {
        Gender::Earth => "TrÃ¡i Äáº¥t",
        Gender::Namek => "Namek",
        Gender::Saiyan => "Xayda",
    };
    let session_id = session_id.map_or_else(|| "null".to_owned(), |value| value.to_string());
    let inventory = player
        .inventory
        .iter()
        .map(|item| {
            format!(
                r#"{{"slot":{},"template_id":{},"quantity":{},"options":"{}"}}"#,
                item.slot,
                item.template_id.0,
                item.quantity,
                json_escape_runtime(&admin_options_text(&item.options)),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"id":{},"account_id":{},"session_id":{session_id},"online":{online},"name":"{}","gender":"{gender}","map_id":{},"zone_id":{},"hp":{},"max_hp":{},"mp":{},"max_mp":{},"power":{},"potential":{},"base_hp":{},"base_mp":{},"base_damage":{},"base_defense":{},"base_critical":{},"gold":{},"gems":{},"ruby":{},"inventory_used":{},"inventory_capacity":{},"inventory":[{inventory}]}}"#,
        player.id.0,
        player.account_id.0,
        json_escape_runtime(&player.name),
        player.map_id.0,
        player.zone_id.0,
        player.hp,
        player.max_hp,
        player.mp,
        player.max_mp,
        player.power,
        player.potential,
        player.base_hp,
        player.base_mp,
        player.base_damage,
        player.base_defense,
        player.base_critical,
        player.gold,
        player.gems,
        player.ruby,
        player.inventory.len(),
        player.inventory_capacity,
    )
}

impl RuntimeHandler {
    fn process_admin_runtime_commands(&self, runtime_directory: &Path) -> io::Result<()> {
        for pending in claim_admin_runtime_commands(runtime_directory)? {
            match pending {
                PendingAdminRuntimeCommand::Valid(claimed) => {
                    start_admin_runtime_command(runtime_directory, &claimed)?;
                    let response = self.execute_admin_runtime_command(&claimed.command);
                    complete_admin_runtime_command(runtime_directory, claimed, &response)?;
                }
                PendingAdminRuntimeCommand::Replay { command, response } => {
                    complete_admin_runtime_command(runtime_directory, command, &response)?;
                }
                PendingAdminRuntimeCommand::Interrupted(claimed) => {
                    let response = admin_runtime_error_json(&format!(
                        "Lá»‡nh admin {} bá»‹ giÃ¡n Ä‘oáº¡n khi server dá»«ng. Server khÃ´ng tá»± cháº¡y láº¡i Ä‘á»ƒ trÃ¡nh Ã¡p dá»¥ng quÃ  hoáº·c thay Ä‘á»•i hai láº§n; hÃ£y kiá»ƒm tra tráº¡ng thÃ¡i trÆ°á»›c khi táº¡o lá»‡nh má»›i.",
                        claimed.command.id
                    ));
                    complete_admin_runtime_command(runtime_directory, claimed, &response)?;
                }
                PendingAdminRuntimeCommand::Invalid(rejected) => {
                    let response = admin_runtime_error_json(&rejected.error);
                    reject_admin_runtime_command(runtime_directory, rejected, &response)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn execute_admin_runtime_command(&self, command: &AdminRuntimeCommand) -> String {
        let result = match command.action.as_str() {
            "status" => Ok((
                "ÄÃ£ Ä‘á»c tráº¡ng thÃ¡i runtime".to_owned(),
                self.admin_runtime_status_json(true),
            )),
            "maintenance.set" => self.admin_set_maintenance(&command.fields),
            "maintenance.countdown" => self.admin_start_maintenance_countdown(&command.fields),
            "maintenance.cancel" => {
                self.cancel_maintenance_countdown();
                Ok((
                    "ÄÃ£ há»§y Ä‘áº¿m ngÆ°á»£c báº£o trÃ¬ mÃ¡y chá»§".to_owned(),
                    self.admin_runtime_status_json(true),
                ))
            }
            "liveops.reload" => self.hot_reload_runtime_configs(),
            "anticheat.status" => Ok((
                "ÄÃ£ Ä‘á»c tráº¡ng thÃ¡i Anti-Cheat".to_owned(),
                self.admin_anticheat_status_json(),
            )),
            "anticheat.strict" => self.admin_set_anticheat_strict(&command.fields),
            "account.mutate" => self.admin_mutate_account(&command.fields),
            "player.inspect" => self.admin_inspect_player(&command.fields),
            "player.adjust" => self.admin_adjust_player(&command.fields),
            "player.item" => self.admin_give_player_item(&command.fields),
            "player.kick" => self.admin_kick_player(&command.fields),
            "player.kick_all" => self.admin_kick_all_players(&command.fields),
            "broadcast.announce" => self.admin_broadcast_announce(&command.fields),
            "broadcast.reward" => self.admin_broadcast_reward(&command.id, &command.fields),
            "boss.respawn" => self.admin_respawn_bosses(&command.fields),
            "boss.spawn" => self.admin_spawn_boss(&command.fields),

            "liveops.inspect" => Ok((
                "ÄÃ£ Ä‘á»c cáº¥u hÃ¬nh Live Ops".to_owned(),
                self.admin_live_ops_json(),
            )),
            "rates.set" => self.admin_set_server_rates(&command.fields),
            "drop.upsert" => self.admin_upsert_drop_rule(&command.fields),
            "drop.delete" => self.admin_delete_drop_rule(&command.fields),
            "drop.toggle" => self.admin_toggle_drop_rule(&command.fields),
            "shop.upsert" => self.admin_upsert_shop_offer(&command.fields),
            "shop.delete" => self.admin_delete_shop_offer(&command.fields),
            "shop.reset" => self.admin_reset_shop_offer(&command.fields),
            "map_gold.upsert" => self.admin_upsert_map_gold(&command.fields),
            "map_gold.delete" => self.admin_delete_map_gold(&command.fields),
            "mob.configure" => self.admin_configure_mobs(&command.fields),
            "mob.delete" => self.admin_delete_mob_override(&command.fields),
            "boss.configure" => self.admin_configure_boss(&command.fields),
            "boss.create" => self.admin_create_boss(&command.fields),
            "boss.delete" => self.admin_delete_custom_boss(&command.fields),
            "rankings.inspect" => Ok((
                "ÄÃ£ Ä‘á»c báº£ng xáº¿p háº¡ng Live Ops".to_owned(),
                self.admin_rankings_json(),
            )),
            "events.inspect" => self.admin_events_json(),
            "events.schedule" if command.fields.get("event_id").is_some_and(|id| id==super::noel::ID) => {
                self.noel.update(&command.fields,true).and_then(|_|self.admin_events_json())
            }
            "events.toggle" => self.admin_toggle_event(&command.fields),
            "combine.inspect" => self.admin_combine_config_json(),
            "combine.configure" => self.admin_configure_combine(&command.fields),
            "items.recall" => self.admin_recall_items(&command.fields),
            "trades.inspect" => self.admin_query_trades(&command.fields),
            "catalog.reload" => self.admin_reload_catalog(),
            "migration.stars.inspect" => self.admin_inspect_star_migration(),
            "migration.stars.apply" => self.admin_apply_star_migration(&command.fields),
            _ => Err(format!(
                "Lá»‡nh runtime khÃ´ng Ä‘Æ°á»£c há»— trá»£: {}",
                command.action
            )),
        };
        match result {
            Ok((message, data)) => {
                admin_runtime_success_json(&command.action, &message, Some(&data))
            }
            Err(error) => admin_runtime_error_json(&error),
        }
    }

    fn admin_runtime_status_json(&self, online: bool) -> String {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let online_players = sessions
            .values()
            .filter(|state| matches!(state, SessionState::Active(_)))
            .count();
        let connected_sessions = sessions.len();
        drop(sessions);
        let live_ops = self.live_ops.read();
        let pending_rewards = live_ops.pending_reward_count();
        let exp_rate = live_ops.exp_rate;
        let disciple_exp_rate = live_ops.disciple_exp_rate;
        let gold_rate_percent = live_ops.gold_rate_percent;
        let item_drop_rate_percent = live_ops.item_drop_rate_percent;
        let activation_drop_rate_percent = live_ops.activation_drop_rate_percent;
        let god_drop_rate_percent = live_ops.god_drop_rate_percent;
        let drop_rules = live_ops.drop_rules.len();
        let mob_overrides = live_ops.mob_overrides.len();
        let boss_overrides = live_ops.boss_overrides.len();
        let custom_bosses = live_ops.custom_bosses.len();
        let shop_overrides = live_ops.shop_overrides.len();
        let map_gold_overrides = live_ops.map_gold_overrides.len();
        drop(live_ops);
        let cpu_threads = thread::available_parallelism().map_or(1, usize::from);
        let metrics = self.live_metrics();
        let mt_countdown = metrics
            .maintenance_countdown_secs
            .map_or_else(|| "null".to_owned(), |s| s.to_string());
        format!(
            r#"{{"success":true,"online":{online},"updated_at_ms":{},"uptime_seconds":{},"online_players":{online_players},"connected_sessions":{connected_sessions},"cpu_threads":{cpu_threads},"runtime_workers":7,"maintenance":{},"maintenance_message":"{}","maintenance_countdown_secs":{mt_countdown},"pending_rewards":{pending_rewards},"exp_rate":{exp_rate},"disciple_exp_rate":{disciple_exp_rate},"gold_rate_percent":{gold_rate_percent},"item_drop_rate_percent":{item_drop_rate_percent},"activation_drop_rate_percent":{activation_drop_rate_percent},"god_drop_rate_percent":{god_drop_rate_percent},"drop_rules":{drop_rules},"mob_overrides":{mob_overrides},"boss_overrides":{boss_overrides},"custom_bosses":{custom_bosses},"shop_overrides":{shop_overrides},"map_gold_overrides":{map_gold_overrides},"world_ticks":{},"world_overruns":{},"world_commands":{},"world_queue_depth":{},"world_max_queue":{},"world_max_tick_us":{},"world_tick_p95_us":{},"world_tick_p99_us":{},"world_queue_p99_us":{},"world_command_p99_us":{},"world_dropped_batches":{},"world_coalesced_updates":{},"world_retried_batches":{},"autosave_runs":{},"autosave_saved":{},"autosave_failed":{},"autosave_max_run_ms":{},"pending_dirty_players":{},"dropped_logs":{},"net_flood_disconnects":{},"net_rate_limit_rejects":{},"net_banned_rejects":{},"net_slow_clients_closed":{},"net_coalesced_batches":{},"net_outbound_queue_full":{},"anticheat_alerts":{},"anticheat_kicks":{},"anticheat_dropped_moves":{},"anticheat_dropped_attacks":{},"anticheat_strict_mode":{}}}"#,
            unix_time_millis(),
            self.started_at.elapsed().as_secs(),
            self.maintenance.load(Ordering::Acquire),
            json_escape_runtime(
                &self
                    .maintenance_message
                    .read()
                    .expect("maintenance message poisoned")
            ),
            metrics.world_ticks,
            metrics.world_tick_overruns,
            metrics.world_commands,
            metrics.world_queue_depth,
            metrics.world_maximum_queue_depth,
            metrics.world_maximum_tick.as_micros(),
            metrics.world_tick_p95_upper_bound.as_micros(),
            metrics.world_tick_p99_upper_bound.as_micros(),
            metrics.world_queue_p99_upper_bound.as_micros(),
            metrics.world_command_p99_upper_bound.as_micros(),
            metrics.world_dropped_update_batches,
            metrics.world_coalesced_updates,
            metrics.world_retried_update_batches,
            metrics.autosave_runs,
            metrics.autosave_saved,
            metrics.autosave_failed,
            metrics.autosave_maximum_run.as_millis(),
            metrics.pending_dirty_players,
            metrics.dropped_logs,
            metrics.net_flood_disconnects,
            metrics.net_rate_limit_rejects,
            metrics.net_banned_rejects,
            metrics.net_slow_clients_closed,
            metrics.net_coalesced_batches,
            metrics.net_outbound_queue_full,
            metrics.anticheat_alerts,
            metrics.anticheat_kicks,
            metrics.anticheat_dropped_moves,
            metrics.anticheat_dropped_attacks,
            metrics.anticheat_strict_mode,
        )
    }

    fn admin_start_maintenance_countdown(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let seconds = parse_admin_u64(required_admin_field(fields, "seconds")?, "seconds")?;
        if seconds == 0 || seconds > 3_600 {
            return Err("Thá»i gian Ä‘áº¿m ngÆ°á»£c báº£o trÃ¬ pháº£i tá»« 1 Ä‘áº¿n 3600 giÃ¢y".to_owned());
        }
        let message = fields
            .get("message")
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty());
        self.start_maintenance_countdown(seconds, message);
        Ok((
            format!("ÄÃ£ báº¯t Ä‘áº§u Ä‘áº¿m ngÆ°á»£c báº£o trÃ¬ sau {seconds} giÃ¢y"),
            self.admin_runtime_status_json(true),
        ))
    }

    fn admin_anticheat_status_json(&self) -> String {
        let ac = self.anti_cheat.snapshot();
        format!(
            r#"{{"alerts":{},"kicks":{},"dropped_moves":{},"dropped_attacks":{},"strict_mode":{}}}"#,
            ac.alerts, ac.kicks, ac.dropped_moves, ac.dropped_attacks, ac.strict_mode
        )
    }

    fn admin_set_anticheat_strict(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let enabled = parse_admin_bool(required_admin_field(fields, "enabled")?)?;
        self.anti_cheat.set_strict_mode(enabled);
        Ok((
            if enabled {
                "ÄÃ£ báº­t cháº¿ Ä‘á»™ Anti-Cheat nghiÃªm ngáº·t".to_owned()
            } else {
                "ÄÃ£ chuyá»ƒn Anti-Cheat vá» cháº¿ Ä‘á»™ tiÃªu chuáº©n".to_owned()
            },
            self.admin_anticheat_status_json(),
        ))
    }

    fn admin_set_maintenance(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let enabled = parse_admin_bool(required_admin_field(fields, "enabled")?)?;
        if let Some(message) = fields.get("message").map(|value| value.trim())
            && !message.is_empty()
        {
            if message.chars().count() > 200 {
                return Err("Ná»™i dung báº£o trÃ¬ tá»‘i Ä‘a 200 kÃ½ tá»±".to_owned());
            }
            *self
                .maintenance_message
                .write()
                .expect("maintenance message poisoned") = message.to_owned();
        }
        self.maintenance.store(enabled, Ordering::Release);
        let message = if enabled {
            "ÄÃ£ báº­t cháº¿ Ä‘á»™ báº£o trÃ¬; Ä‘Äƒng nháº­p má»›i sáº½ bá»‹ cháº·n"
        } else {
            "ÄÃ£ táº¯t cháº¿ Ä‘á»™ báº£o trÃ¬"
        };
        Ok((message.to_owned(), self.admin_runtime_status_json(true)))
    }

    fn admin_mutate_account(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let repository = self
            .repository
            .as_ref()
            .ok_or_else(|| "Server chÆ°a cáº¥u hÃ¬nh repository tÃ i khoáº£n".to_owned())?;
        let operation = required_admin_field(fields, "operation")?;
        let username = fields
            .get("username")
            .map(String::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mutation = match operation {
            "ban" => AdminAccountMutation::SetBan(true),
            "unban" => AdminAccountMutation::SetBan(false),
            "activate" => AdminAccountMutation::SetActive(true),
            "deactivate" => AdminAccountMutation::SetActive(false),
            "balance" => {
                let amount = parse_admin_i64(required_admin_field(fields, "amount")?, "amount")?;
                if amount == 0 || amount.unsigned_abs() > 2_000_000_000 {
                    return Err(
                        "Sá»‘ tiá»n pháº£i náº±m trong khoáº£ng 1 Ä‘áº¿n 2 tá»· (cÃ³ thá»ƒ Ã¢m Ä‘á»ƒ trá»«)".to_owned(),
                    );
                }
                AdminAccountMutation::AdjustBalance { amount }
            }
            "ban_ip" => {
                let ip = required_admin_field(fields, "ip")?;
                ip.parse::<IpAddr>()
                    .map_err(|_| "Äá»‹a chá»‰ IP khÃ´ng há»£p lá»‡".to_owned())?;
                if ip.parse::<IpAddr>().is_ok_and(|value| value.is_loopback()) {
                    return Err("KhÃ´ng thá»ƒ khÃ³a IP loopback cá»§a mÃ¡y chá»§".to_owned());
                }
                AdminAccountMutation::BanIp { ip: ip.to_owned() }
            }
            "ban_clone_ips" => {
                let threshold = fields.get("threshold").map_or(Ok(5usize), |value| {
                    value
                        .parse::<usize>()
                        .map_err(|_| "NgÆ°á»¡ng clone khÃ´ng há»£p lá»‡".to_owned())
                })?;
                if !(2..=1000).contains(&threshold) {
                    return Err("NgÆ°á»¡ng clone pháº£i tá»« 2 Ä‘áº¿n 1000".to_owned());
                }
                AdminAccountMutation::BanCloneIps { threshold }
            }
            _ => return Err("Thao tÃ¡c tÃ i khoáº£n khÃ´ng Ä‘Æ°á»£c há»— trá»£".to_owned()),
        };
        if !matches!(
            &mutation,
            AdminAccountMutation::BanCloneIps { .. } | AdminAccountMutation::BanIp { .. }
        ) && username.is_none()
        {
            return Err("Thiáº¿u username tÃ i khoáº£n".to_owned());
        }
        let result = repository
            .admin_mutate_account(username, &mutation)
            .map_err(|error| error.to_string())?;
        if result.affected == 0 {
            return Err("KhÃ´ng cÃ³ tÃ i khoáº£n phÃ¹ há»£p hoáº·c dá»¯ liá»‡u Ä‘Ã£ á»Ÿ tráº¡ng thÃ¡i Ä‘Ã³".to_owned());
        }
        if let AdminAccountMutation::SetActive(active) = mutation {
            let target_user = username.or(result.username.as_deref());
            if let Some(target_user) = target_user {
                if let Ok(Some(account)) = repository.find_by_username(target_user) {
                    let session_ids = self
                        .sessions
                        .lock()
                        .expect("session state poisoned")
                        .sessions_for_account(account.id);
                    for session_id in session_ids {
                        self.update_session_account_active(session_id, active);
                    }
                }
            }
        }
        let data = format!(
            r#"{{"affected":{},"username":{},"cash":{},"danap":{}}}"#,
            result.affected,
            result.username.as_deref().map_or_else(
                || "null".to_owned(),
                |value| format!(r#""{}""#, json_escape_runtime(value))
            ),
            result
                .cash
                .map_or_else(|| "null".to_owned(), |value| value.to_string()),
            result
                .danap
                .map_or_else(|| "null".to_owned(), |value| value.to_string()),
        );
        let message = match operation {
            "ban_clone_ips" => format!("ÄÃ£ khÃ³a {} tÃ i khoáº£n tá»« nhÃ³m IP clone", result.affected),
            "balance" => format!("ÄÃ£ cáº­p nháº­t sá»‘ dÆ° cho {} tÃ i khoáº£n", result.affected),
            _ => format!("ÄÃ£ cáº­p nháº­t {} tÃ i khoáº£n", result.affected),
        };
        Ok((message, data))
    }

    fn admin_inspect_player(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let target = required_admin_field(fields, "target")?;
        let (session_id, player) = match self.admin_active_player(target) {
            Ok((session_id, player)) => (Some(session_id), player),
            Err(_) => (None, self.admin_load_persisted_player(target)?),
        };
        Ok((
            format!(
                "ÄÃ£ Ä‘á»c ngÆ°á»i chÆ¡i {} ({})",
                player.name,
                if session_id.is_some() {
                    "online"
                } else {
                    "offline"
                }
            ),
            encode_admin_player_json(&player, session_id.is_some(), session_id),
        ))
    }

    fn admin_adjust_player(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let target = required_admin_field(fields, "target")?.to_owned();
        let mode = fields.get("mode").map_or("add", String::as_str);
        if !matches!(mode, "add" | "set") {
            return Err("Mode chá»‰ nháº­n add hoáº·c set".to_owned());
        }
        let mut values = BTreeMap::new();
        for key in [
            "gold",
            "gems",
            "ruby",
            "power",
            "potential",
            "base_hp",
            "base_mp",
            "base_damage",
            "base_defense",
            "base_critical",
            "hp",
            "mp",
        ] {
            if let Some(raw) = fields.get(key) {
                values.insert(key, parse_admin_i64(raw, key)?);
            }
        }
        if values.is_empty() {
            return Err("ChÆ°a nháº­p chá»‰ sá»‘ cáº§n chá»‰nh".to_owned());
        }
        let currency_changed = values
            .keys()
            .any(|key| matches!(*key, "gold" | "gems" | "ruby"));
        let stats_changed = values
            .keys()
            .any(|key| !matches!(*key, "gold" | "gems" | "ruby"));
        let (session_id, player) = self.admin_mutate_player(&target, |player| {
            apply_admin_i64_value(
                mode,
                &mut player.gold,
                values.get("gold").copied(),
                0,
                Wallet::GOLD_LIMIT,
            );
            apply_admin_i64_value(
                mode,
                &mut player.gems,
                values.get("gems").copied(),
                0,
                nro_domain::MAX_GAME_VALUE,
            );
            apply_admin_i64_value(
                mode,
                &mut player.ruby,
                values.get("ruby").copied(),
                0,
                nro_domain::MAX_GAME_VALUE,
            );
            apply_admin_i64_value(
                mode,
                &mut player.power,
                values.get("power").copied(),
                0,
                i64::MAX,
            );
            apply_admin_i64_value(
                mode,
                &mut player.potential,
                values.get("potential").copied(),
                0,
                i64::MAX,
            );
            apply_admin_i64_value(
                mode,
                &mut player.base_hp,
                values.get("base_hp").copied(),
                1,
                i64::MAX,
            );
            apply_admin_i64_value(
                mode,
                &mut player.base_mp,
                values.get("base_mp").copied(),
                1,
                i64::MAX,
            );
            apply_admin_i64_value(
                mode,
                &mut player.base_damage,
                values.get("base_damage").copied(),
                0,
                i64::MAX,
            );
            if let Some(value) = values.get("base_defense").copied() {
                apply_admin_i64_value(mode, &mut player.base_defense, Some(value), 0, i64::MAX);
            }
            if let Some(value) = values.get("base_critical").copied() {
                let mut current = i64::from(player.base_critical);
                apply_admin_i64_value(mode, &mut current, Some(value), 0, 100);
                player.base_critical = i32::try_from(current).unwrap_or(100);
            }
            player.refresh_derived_vitals();
            let max_hp = player.max_hp;
            apply_admin_i64_value(mode, &mut player.hp, values.get("hp").copied(), 0, max_hp);
            let max_mp = player.max_mp;
            apply_admin_i64_value(mode, &mut player.mp, values.get("mp").copied(), 0, max_mp);
            Ok(AdminPlayerChanges {
                currency: currency_changed,
                stats: stats_changed,
                ..AdminPlayerChanges::default()
            })
        })?;
        Ok((
            format!("ÄÃ£ cáº­p nháº­t vÃ  lÆ°u ngay ngÆ°á»i chÆ¡i {}", player.name),
            encode_admin_player_json(&player, session_id.is_some(), session_id),
        ))
    }

    fn admin_give_player_item(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let target = required_admin_field(fields, "target")?.to_owned();
        let template_id =
            parse_admin_i16(required_admin_field(fields, "template_id")?, "template_id")?;
        let quantity = parse_admin_i64(required_admin_field(fields, "quantity")?, "quantity")?;
        if quantity <= 0 {
            return Err("Sá»‘ lÆ°á»£ng váº­t pháº©m pháº£i lá»›n hÆ¡n 0".to_owned());
        }
        let catalog = self.catalog();
        let item_id = ItemTemplateId(template_id);
        let template = catalog
            .items
            .get(&item_id)
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y váº­t pháº©m ID {template_id}"))?;
        let options = parse_admin_item_options(fields.get("options").map(String::as_str))?;
        let item_name = template.name.clone();
        let stackable = template.is_up_to_up;
        let (session_id, player) = self.admin_mutate_player(&target, |player| {
            let max_stack = nro_domain::item_stack_limit(item_id);
            let mut opts = options.clone();
            if opts.is_empty() {
                opts.push(ItemOption {
                    option_id: 73,
                    param: 0,
                });
            }
            EconomyService::deliver_item(
                player,
                InventoryItem {
                    template_id: item_id,
                    quantity,
                    options: opts,
                    created_at_ms: unix_time_millis(),
                },
                stackable,
                max_stack,
            )
            .map_err(|error| format!("KhÃ´ng thá»ƒ thÃªm váº­t pháº©m: {error}"))?;
            Ok(AdminPlayerChanges {
                bag: true,
                ..AdminPlayerChanges::default()
            })
        })?;
        Ok((
            format!("ÄÃ£ thÃªm {quantity} {item_name} cho {}", player.name),
            encode_admin_player_json(&player, session_id.is_some(), session_id),
        ))
    }

    fn admin_broadcast_announce(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let message = required_admin_field(fields, "message")?.trim();
        if message.is_empty() {
            return Err("Ná»™i dung thÃ´ng bÃ¡o khÃ´ng Ä‘Æ°á»£c trá»‘ng".to_owned());
        }
        if message.chars().count() > 300 {
            return Err("Ná»™i dung thÃ´ng bÃ¡o tá»‘i Ä‘a 300 kÃ½ tá»±".to_owned());
        }
        let recipients = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .len();
        self.broadcast_system_notice(message);
        Ok((
            format!("ÄÃ£ phÃ¡t thÃ´ng bÃ¡o tá»›i {recipients} káº¿t ná»‘i Ä‘ang hoáº¡t Ä‘á»™ng"),
            format!(
                r#"{{"recipients":{recipients},"message":"{}"}}"#,
                json_escape_runtime(message)
            ),
        ))
    }

    fn admin_kick_player(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let target = required_admin_field(fields, "target")?.trim();
        let reason = fields
            .get("reason")
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("Báº¡n Ä‘Ã£ bá»‹ ngáº¯t káº¿t ná»‘i bá»Ÿi quáº£n trá»‹ viÃªn.");
        let (session_id, player) = self.admin_active_player(target)?;
        if let Some(repository) = &self.repository {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            let _ = repository.save(&player, player.version);
        }
        self.kick_session(session_id, reason);
        Ok((
            format!("ÄÃ£ lÆ°u vÃ  ngáº¯t káº¿t ná»‘i ngÆ°á»i chÆ¡i {}", player.name),
            format!(
                r#"{{"kicked":true,"player_id":{},"name":"{}","session_id":{session_id}}}"#,
                player.id.0,
                json_escape_runtime(&player.name)
            ),
        ))
    }

    fn admin_kick_all_players(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let reason = fields
            .get("reason")
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("MÃ¡y chá»§ ngáº¯t káº¿t ná»‘i toÃ n bá»™ ngÆ°á»i chÆ¡i Ä‘á»ƒ báº£o trÃ¬.");
        let targets: Vec<(u64, Option<PlayerSnapshot>)> = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter()
                .map(|(sid, state)| match state {
                    SessionState::Active(player) => (*sid, Some(player.as_ref().clone())),
                    SessionState::NeedsCharacter(_) => (*sid, None),
                })
                .collect()
        };
        if let Some(repository) = &self.repository {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            for (_, player) in &targets {
                if let Some(p) = player {
                    let _ = repository.save(p, p.version);
                }
            }
        }
        let kicked = targets.len();
        for (sid, _) in targets {
            self.kick_session(sid, reason);
        }
        Ok((
            format!("ÄÃ£ lÆ°u dá»¯ liá»‡u vÃ  ngáº¯t káº¿t ná»‘i {kicked} phiÃªn ngÆ°á»i chÆ¡i"),
            format!(r#"{{"kicked":{kicked}}}"#),
        ))
    }

    fn admin_broadcast_reward(
        &self,
        command_id: &str,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let gold = optional_nonnegative_admin_i64(fields, "gold")?.unwrap_or(0);
        let gems = optional_nonnegative_admin_i64(fields, "gems")?.unwrap_or(0);
        let ruby = optional_nonnegative_admin_i64(fields, "ruby")?.unwrap_or(0);
        let item = match fields.get("template_id") {
            Some(raw) if !raw.trim().is_empty() => {
                let template_id = parse_admin_i16(raw, "template_id")?;
                let quantity = parse_admin_i64(
                    fields.get("quantity").map_or("1", String::as_str),
                    "quantity",
                )?;
                if quantity <= 0 {
                    return Err("Sá»‘ lÆ°á»£ng váº­t pháº©m pháº£i lá»›n hÆ¡n 0".to_owned());
                }
                let item_id = ItemTemplateId(template_id);
                self.catalog()
                    .items
                    .get(&item_id)
                    .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y váº­t pháº©m ID {template_id}"))?;
                Some(StoredAdminReward {
                    id: command_id.to_owned(),
                    template_id: item_id,
                    quantity,
                    options: parse_admin_item_options(fields.get("options").map(String::as_str))?,
                    message: fields
                        .get("message")
                        .filter(|message| !message.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| "Báº¡n vá»«a nháº­n Ä‘Æ°á»£c quÃ  tá»« quáº£n trá»‹ viÃªn".to_owned()),
                })
            }
            _ => None,
        };
        if gold == 0 && gems == 0 && ruby == 0 && item.is_none() {
            return Err("GÃ³i quÃ  Ä‘ang trá»‘ng".to_owned());
        }
        let recipients = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .iter()
                .filter_map(|(session_id, state)| {
                    let SessionState::Active(player) = state else {
                        return None;
                    };
                    Some((*session_id, player.id))
                })
                .collect::<Vec<_>>()
        };

        // Queue every item before saving any currency/player mutation. This closes the old crash
        // window where a full-bag player's currency was saved and the process died before its
        // item reached Live Ops. One atomic Live Ops write covers the whole recipient snapshot.
        let queued = if let Some(reward) = &item {
            let player_ids = recipients
                .iter()
                .map(|(_, player_id)| player_id.0)
                .collect::<Vec<_>>();
            self.live_ops
                .queue_admin_reward_for_players(&player_ids, reward)?;
            recipients.len()
        } else {
            0
        };

        let mut currency_updated = 0_usize;
        let mut failed = 0_usize;
        for (session_id, player_id) in &recipients {
            if gold == 0 && gems == 0 && ruby == 0 {
                continue;
            }
            let mutation = self.admin_mutate_session_player(*session_id, |player| {
                if player.id != *player_id {
                    return Err("NgÆ°á»i chÆ¡i trong phiÃªn Ä‘Ã£ thay Ä‘á»•i khi Ä‘ang phÃ¡t quÃ ".to_owned());
                }
                let before = (player.gold, player.gems, player.ruby);
                player.gold = player.gold.saturating_add(gold).min(Wallet::GOLD_LIMIT);
                player.gems = player
                    .gems
                    .saturating_add(gems)
                    .min(nro_domain::MAX_GAME_VALUE);
                player.ruby = player
                    .ruby
                    .saturating_add(ruby)
                    .min(nro_domain::MAX_GAME_VALUE);
                Ok(AdminPlayerChanges {
                    bag: false,
                    currency: before != (player.gold, player.gems, player.ruby),
                    stats: false,
                })
            });
            match mutation {
                Ok(_) => {
                    currency_updated = currency_updated.saturating_add(1);
                    if item.is_none() {
                        let notice = fields
                            .get("message")
                            .filter(|message| !message.trim().is_empty())
                            .cloned()
                            .unwrap_or_else(|| "Báº¡n vá»«a nháº­n Ä‘Æ°á»£c quÃ  tá»« quáº£n trá»‹ viÃªn".to_owned());
                        self.send_session_messages(
                            *session_id,
                            Self::notice(&notice),
                            "admin_reward_notice_failed",
                        );
                    }
                }
                Err(error) => {
                    failed = failed.saturating_add(1);
                    logging::event(
                        Level::Warn,
                        "admin",
                        "broadcast_reward_failed",
                        &[("player_id", player_id.to_string()), ("error", error)],
                    );
                }
            }
        }
        let delivered = if item.is_none() { currency_updated } else { 0 };
        let data = format!(
            r#"{{"recipients":{},"delivered":{delivered},"queued":{queued},"currency_updated":{currency_updated},"failed":{failed}}}"#,
            recipients.len()
        );
        Ok((
            format!("ÄÃ£ lÆ°u gÃ³i quÃ  cho {} ngÆ°á»i chÆ¡i online", recipients.len()),
            data,
        ))
    }

    fn admin_respawn_bosses(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let requested = fields.get("boss_id").map_or("all", String::as_str);
        let mut ids =
            if requested.eq_ignore_ascii_case("all") {
                let mut ids = self.managed_boss_ids.clone();
                if let Ok(response) = self.world.execute(WorldCommand::InspectBosses) {
                    ids.extend(response.updates.into_iter().filter_map(
                        |update| match update.event {
                            WorldEvent::BossJoined { boss_id, .. } => Some(boss_id),
                            _ => None,
                        },
                    ));
                }
                ids.sort_unstable();
                ids.dedup();
                ids
            } else {
                vec![parse_admin_i32(requested, "boss_id")?]
            };
        if ids.is_empty() {
            return Err("KhÃ´ng cÃ³ boss nÃ o trong danh sÃ¡ch quáº£n lÃ½".to_owned());
        }
        let mut respawned = 0_usize;
        let mut errors = Vec::new();
        for boss_id in ids.drain(..) {
            match self.world.execute(WorldCommand::RespawnBoss { boss_id }) {
                Ok(response) => {
                    self.dispatch_world_response(&response);
                    respawned = respawned.saturating_add(1);
                }
                Err(error) => errors.push(format!("{boss_id}: {error}")),
            }
        }
        if respawned == 0 {
            return Err(format!("KhÃ´ng há»“i sinh Ä‘Æ°á»£c boss: {}", errors.join("; ")));
        }
        Ok((
            format!("ÄÃ£ há»“i sinh {respawned} boss"),
            format!(
                r#"{{"respawned":{respawned},"errors":[{}]}}"#,
                errors
                    .iter()
                    .map(|error| format!("\"{}\"", json_escape_runtime(error)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        ))
    }

    fn admin_spawn_boss(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let boss_id = parse_admin_i32(required_admin_field(fields, "boss_id")?, "boss_id")?;
        let map_id = parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?;
        let zone_id = fields
            .get("zone_id")
            .filter(|v| !v.trim().is_empty())
            .map(|v| parse_admin_i8(v, "zone_id"))
            .transpose()?
            .map(|v| ZoneId(i16::from(v)));
        let x = fields
            .get("x")
            .filter(|v| !v.trim().is_empty())
            .map(|v| parse_admin_i16(v, "x"))
            .transpose()?
            .unwrap_or(100);
        let y = fields
            .get("y")
            .filter(|v| !v.trim().is_empty())
            .map(|v| parse_admin_i16(v, "y"))
            .transpose()?
            .unwrap_or(384);
        let position = Some(nro_domain::Position { x, y });
        match self.world.execute(WorldCommand::SpawnBoss {
            boss_id,
            map_id: nro_domain::MapId(map_id),
            preferred_zone: zone_id,
            position,
        }) {
            Ok(response) => {
                self.dispatch_world_response(&response);
                Ok((
                    format!("ÄÃ£ gá»i boss ID {boss_id} táº¡i map {map_id}"),
                    format!(r#"{{"spawned":true,"boss_id":{boss_id},"map_id":{map_id}}}"#),
                ))
            }
            Err(error) => Err(format!("Gá»i boss tháº¥t báº¡i: {error}")),
        }
    }

    fn admin_live_ops_json(&self) -> String {
        let state = self.live_ops.read();
        let mut body = format!(
            r#"{{"exp_rate":{},"disciple_exp_rate":{},"gold_rate_percent":{},"item_drop_rate_percent":{},"activation_drop_rate_percent":{},"god_drop_rate_percent":{},"pending_rewards":{},"drop_rules":["#,
            state.exp_rate,
            state.disciple_exp_rate,
            state.gold_rate_percent,
            state.item_drop_rate_percent,
            state.activation_drop_rate_percent,
            state.god_drop_rate_percent,
            state.pending_reward_count(),
        );
        for (index, rule) in state.drop_rules.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let profile_str = match rule.option_profile {
                Some(p) => format!("\"{}\"", p.as_str()),
                None => "null".to_owned(),
            };
            let _ = write!(
                body,
                r#"{{"id":{},"enabled":{},"source":"{}","source_id":{},"map_id":{},"template_id":{},"quantity_min":{},"quantity_max":{},"chance_per_million":{},"public":{},"options":"{}","option_profile":{},"description":"{}"}}"#,
                rule.id,
                rule.enabled,
                rule.source.as_str(),
                optional_json_number(rule.source_id),
                optional_json_number(rule.map_id),
                rule.template_id.0,
                rule.quantity_min,
                rule.quantity_max,
                rule.chance_per_million,
                rule.public,
                json_escape_runtime(&admin_options_text(&rule.options)),
                profile_str,
                json_escape_runtime(&rule.description),
            );
        }
        body.push_str("],\"mob_overrides\":[");
        for (index, value) in state.mob_overrides.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let _ = write!(
                body,
                r#"{{"map_id":{},"mob_template_id":{},"max_hp":{},"damage_percent":{},"potential_percent":{},"reward_rate_percent":{}}}"#,
                value.map_id,
                optional_json_number(value.mob_template_id),
                optional_json_number(value.max_hp),
                optional_json_number(value.damage_percent),
                optional_json_number(value.potential_percent),
                value.reward_rate_percent,
            );
        }
        body.push_str("],\"boss_overrides\":[");
        for (index, value) in state.boss_overrides.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let _ = write!(
                body,
                r#"{{"boss_id":{},"max_hp":{},"attack":{},"respawn_delay_ms":{}}}"#,
                value.boss_id,
                optional_json_number(value.max_hp),
                optional_json_number(value.attack),
                optional_json_number(value.respawn_delay_ms),
            );
        }
        body.push_str("],\"custom_bosses\":[");
        for (index, value) in state.custom_bosses.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let _ = write!(
                body,
                r#"{{"id":{},"name":"{}","gender":{},"head":{},"body":{},"leg":{},"map_id":{},"zone_id":{},"x":{},"y":{},"max_hp":{},"attack":{},"respawn_delay_ms":{},"skill_id":{},"attack_cooldown_ms":{}}}"#,
                value.id,
                json_escape_runtime(&value.name),
                value.gender,
                value.head,
                value.body,
                value.leg,
                value.map_id,
                optional_json_number(value.zone_id),
                value.x,
                value.y,
                value.max_hp,
                value.attack,
                value.respawn_delay_ms,
                value.skill_id,
                value.attack_cooldown_ms,
            );
        }
        let catalog = self.catalog();
        body.push_str("],\"shop_overrides\":[");
        for (index, value) in state.shop_overrides.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let withdrawn = catalog.shops.get(&value.shop_id).is_some_and(|shop| {
                santa_shop::is_one_gem_costume(
                    &catalog,
                    shop.shop_type,
                    &shop.tag_name,
                    &shop_offer_from_override(value),
                )
            });
            let _ = write!(
                body,
                r#"{{"shop_id":{},"tab_id":{},"item_id":{},"icon_item_id":{},"currency_type":{},"cost":{},"is_new":{},"is_sell":{},"options":"{}","removed":{}}}"#,
                value.shop_id,
                value.tab_id,
                value.item_id.0,
                value.icon_item_id.0,
                value.currency_type,
                value.cost,
                value.is_new,
                value.is_sell,
                json_escape_runtime(&admin_options_text(&value.options)),
                value.removed || withdrawn,
            );
        }
        body.push_str("],\"shops\":[");
        let mut shops = catalog.shops.values().collect::<Vec<_>>();
        shops.sort_unstable_by_key(|shop| shop.id);
        for (shop_index, shop) in shops.into_iter().enumerate() {
            if shop_index > 0 {
                body.push(',');
            }
            let npc_name = catalog
                .npcs
                .get(&shop.npc_id)
                .map_or("NPC", |npc| npc.name.as_str());
            let _ = write!(
                body,
                r#"{{"id":{},"npc_id":{},"npc_name":"{}","tag_name":"{}","shop_type":{},"tabs":["#,
                shop.id,
                shop.npc_id.0,
                json_escape_runtime(npc_name),
                json_escape_runtime(&shop.tag_name),
                shop.shop_type,
            );
            for (tab_index, tab) in shop.tabs.iter().enumerate() {
                if tab_index > 0 {
                    body.push(',');
                }
                let _ = write!(
                    body,
                    r#"{{"id":{},"name":"{}","index":{},"offers":["#,
                    tab.id,
                    json_escape_runtime(&tab.name),
                    tab.index,
                );
                let offers = tab.offers.iter().filter(|offer| {
                    !santa_shop::is_one_gem_costume(&catalog, shop.shop_type, &shop.tag_name, offer)
                });
                for (offer_index, offer) in offers.enumerate() {
                    if offer_index > 0 {
                        body.push(',');
                    }
                    let options = offer
                        .options
                        .iter()
                        .map(|option| format!("{}:{}", option.option_id, option.param))
                        .collect::<Vec<_>>()
                        .join(",");
                    let _ = write!(
                        body,
                        r#"{{"item_id":{},"icon_item_id":{},"currency_type":{},"cost":{},"is_new":{},"is_sell":{},"options":"{}"}}"#,
                        offer.item_id.0,
                        offer.icon_item_id.0,
                        offer.currency_type,
                        offer.cost,
                        offer.is_new,
                        offer.is_sell,
                        json_escape_runtime(&options),
                    );
                }
                body.push_str("]}");
            }
            body.push_str("]}");
        }
        body.push_str("],\"map_gold_overrides\":[");
        for (index, value) in state.map_gold_overrides.values().enumerate() {
            if index > 0 {
                body.push(',');
            }
            let _ = write!(
                body,
                r#"{{"map_id":{},"gold_min":{},"gold_max":{},"drop_chance_percent":{}}}"#,
                value.map_id, value.gold_min, value.gold_max, value.drop_chance_percent,
            );
        }
        body.push_str("],\"default_map_gold_ranges\":{");
        let farm_rules = self.live_ops.mob_farm_rules();
        let mut first_gold_map = true;
        let mut sorted_maps = catalog.maps.values().collect::<Vec<_>>();
        sorted_maps.sort_unstable_by_key(|m| m.id.0);
        for map in sorted_maps {
            let range = farm_rules.map_gold_ranges.get(&map.id).copied().or_else(|| {
                map.mob_spawns
                    .iter()
                    .find(|spawn| spawn.template_id.0 != 0)
                    .and_then(|spawn| farm_rules.gold_range(&catalog, map.id, spawn.template_id))
            });
            if let Some((min, max)) = range {
                if !first_gold_map {
                    body.push(',');
                }
                first_gold_map = false;
                let _ = write!(body, r#""{}":{{"min":{},"max":{}}}"#, map.id.0, min, max);
            }
        }
        body.push_str("}}");
        body
    }

    pub(crate) fn update_player_ranking_snapshot(&self, player: &PlayerSnapshot) {
        self.live_ops
            .record_ranking_snapshot_deferred(player.id.0, |stats| {
                update_live_ranking_stats(stats, player);
            });
    }

    fn refresh_online_ranking_snapshots(&self) {
        let players = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .values()
            .filter_map(|state| match state {
                SessionState::Active(player) => Some(player.as_ref().clone()),
                SessionState::NeedsCharacter(_) => None,
            })
            .collect::<Vec<_>>();
        if players.is_empty() {
            return;
        }
        self.live_ops.record_ranking_snapshots_deferred(
            players.iter().map(|player| (player.id.0, player)),
            |stats, player| update_live_ranking_stats(stats, player),
        );
    }

    fn admin_rankings_json(&self) -> String {
        self.refresh_online_ranking_snapshots();
        let state = self.live_ops.read();
        let rows = state
            .ranking_stats
            .iter()
            .map(|(player_id, stats)| (*player_id, stats.clone()))
            .collect::<Vec<_>>();
        let mut missions = rows.clone();
        let mut master_power = rows.clone();
        let mut disciple_power = rows.clone();
        let mut gold = rows.clone();
        let mut bosses = rows;
        missions.sort_unstable_by(|left, right| {
            right
                .1
                .mission_id
                .cmp(&left.1.mission_id)
                .then_with(|| right.1.mission_count.cmp(&left.1.mission_count))
                .then_with(|| right.1.mission_index.cmp(&left.1.mission_index))
                .then_with(|| left.0.cmp(&right.0))
        });
        master_power.sort_unstable_by(|left, right| {
            right
                .1
                .master_power
                .cmp(&left.1.master_power)
                .then_with(|| left.0.cmp(&right.0))
        });
        disciple_power.sort_unstable_by(|left, right| {
            right
                .1
                .disciple_power
                .cmp(&left.1.disciple_power)
                .then_with(|| left.0.cmp(&right.0))
        });
        gold.sort_unstable_by(|left, right| {
            right
                .1
                .gold_bars_spent
                .cmp(&left.1.gold_bars_spent)
                .then_with(|| left.0.cmp(&right.0))
        });
        bosses.sort_unstable_by(|left, right| {
            right
                .1
                .boss_kills
                .cmp(&left.1.boss_kills)
                .then_with(|| left.0.cmp(&right.0))
        });
        format!(
            r#"{{"missions":[{}],"master_power":[{}],"disciple_power":[{}],"gold_bars":[{}],"boss_kills":[{}]}}"#,
            encode_live_mission_ranking_rows(&missions),
            encode_live_ranking_rows(&master_power, |stats| stats.master_power),
            encode_live_ranking_rows(&disciple_power, |stats| stats.disciple_power),
            encode_live_ranking_rows(&gold, |stats| stats.gold_bars_spent),
            encode_live_ranking_rows(&bosses, |stats| stats.boss_kills),
        )
    }

    fn admin_set_server_rates(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let exp_rate = fields
            .get("exp_rate")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "exp_rate"))
            .transpose()?;
        let disciple_exp_rate = fields
            .get("disciple_exp_rate")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "disciple_exp_rate"))
            .transpose()?;
        let gold_rate_percent = fields
            .get("gold_rate_percent")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "gold_rate_percent"))
            .transpose()?;
        let item_drop_rate_percent = fields
            .get("item_drop_rate_percent")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "item_drop_rate_percent"))
            .transpose()?;
        let activation_drop_rate_percent = fields
            .get("activation_drop_rate_percent")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "activation_drop_rate_percent"))
            .transpose()?;
        let god_drop_rate_percent = fields
            .get("god_drop_rate_percent")
            .filter(|value| !value.trim().is_empty())
            .map(|value| parse_admin_u16(value, "god_drop_rate_percent"))
            .transpose()?;
        if exp_rate.is_none()
            && disciple_exp_rate.is_none()
            && gold_rate_percent.is_none()
            && item_drop_rate_percent.is_none()
            && activation_drop_rate_percent.is_none()
            && god_drop_rate_percent.is_none()
        {
            return Err("ChÆ°a nháº­p rate cáº§n thay Ä‘á»•i".to_owned());
        }
        if exp_rate == Some(0)
            || disciple_exp_rate == Some(0)
            || gold_rate_percent.is_some_and(|value| value == 0 || value > 10_000)
            || item_drop_rate_percent.is_some_and(|value| value == 0 || value > 10_000)
            || activation_drop_rate_percent.is_some_and(|value| value > 10_000)
            || god_drop_rate_percent.is_some_and(|value| value > 10_000)
        {
            return Err("Rate pháº£i lá»›n hÆ¡n 0; rate vÃ ng vÃ  rÆ¡i Ä‘á»“ tá»‘i Ä‘a 10.000%".to_owned());
        }
        self.live_ops.mutate(|state| {
            if let Some(value) = exp_rate {
                state.exp_rate = value;
            }
            if let Some(value) = disciple_exp_rate {
                state.disciple_exp_rate = value;
            }
            if let Some(value) = gold_rate_percent {
                state.gold_rate_percent = value;
            }
            if let Some(value) = item_drop_rate_percent {
                state.item_drop_rate_percent = value;
            }
            if let Some(value) = activation_drop_rate_percent {
                state.activation_drop_rate_percent = value;
            }
            if let Some(value) = god_drop_rate_percent {
                state.god_drop_rate_percent = value;
            }
            Ok(())
        })?;
        Ok((
            "ÄÃ£ cáº­p nháº­t tá»· lá»‡ server trá»±c tiáº¿p (Ã¡p dá»¥ng ngay láº­p tá»©c)".to_owned(),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_upsert_drop_rule(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let source = match required_admin_field(fields, "source")?
            .to_ascii_lowercase()
            .as_str()
        {
            "mob" => LiveDropSource::Mob,
            "boss" => LiveDropSource::Boss,
            _ => return Err("Nguá»“n rÆ¡i chá»‰ nháº­n mob hoáº·c boss".to_owned()),
        };
        let source_id = optional_admin_i32(fields, "source_id")?;
        let map_id = optional_admin_i16(fields, "map_id")?;
        let template_id = ItemTemplateId(parse_admin_i16(
            required_admin_field(fields, "template_id")?,
            "template_id",
        )?);
        if !self.catalog().items.contains_key(&template_id) {
            return Err(format!("KhÃ´ng tÃ¬m tháº¥y váº­t pháº©m ID {}", template_id.0));
        }
        if let Some(map_id) = map_id
            && !self.catalog().maps.contains_key(&MapId(map_id))
        {
            return Err(format!("KhÃ´ng tÃ¬m tháº¥y map ID {map_id}"));
        }
        let quantity_min = fields
            .get("quantity_min")
            .map_or(Ok(1), |value| parse_admin_i32(value, "quantity_min"))?;
        let quantity_max = fields
            .get("quantity_max")
            .map_or(Ok(quantity_min), |value| {
                parse_admin_i32(value, "quantity_max")
            })?;
        let chance_per_million = parse_admin_u32(
            required_admin_field(fields, "chance_per_million")?,
            "chance_per_million",
        )?;
        let public = fields
            .get("public")
            .map_or(Ok(false), |value| parse_admin_bool(value))?;
        let enabled = fields
            .get("enabled")
            .map_or(Ok(true), |value| parse_admin_bool(value))?;
        let is_global = fields
            .get("is_global")
            .map(|v| parse_admin_bool(v))
            .transpose()?
            .unwrap_or(source == LiveDropSource::Boss);
        let min_level = optional_admin_u8(fields, "min_level")?;
        let max_level = optional_admin_u8(fields, "max_level")?;
        let account_active_required = fields
            .get("account_active_required")
            .map(|v| parse_admin_bool(v))
            .transpose()?;
        let required_option = optional_admin_i16(fields, "required_option")?;
        let option_profile = fields
            .get("option_profile")
            .filter(|s| !s.trim().is_empty() && *s != "null")
            .map(|s| crate::drop_rules::DropOptionProfile::parse(s))
            .transpose()?;
        let description = fields.get("description").cloned().unwrap_or_default();
        let options = parse_admin_item_options_optional(fields.get("options").map(String::as_str))?;
        let requested_id = optional_admin_u64(fields, "id")?;
        let path = self.data_directory.join("mongodb/drop_rules.json");
        let (id, prev_rule, rules_snapshot) = self.live_ops.mutate(|state| {
            let id = requested_id.unwrap_or(state.next_drop_rule_id.max(1));
            let prev = state.drop_rules.get(&id).cloned();
            let next_rev = prev.as_ref().map_or(1, |r| r.revision.saturating_add(1));
            let rule = LiveDropRule {
                id,
                enabled,
                source,
                source_id,
                map_id,
                is_global,
                min_level,
                max_level,
                template_id,
                quantity_min,
                quantity_max,
                chance_per_million,
                public,
                options: options.clone(),
                option_profile,
                description,
                account_active_required,
                required_option,
                revision: next_rev,
            };
            rule.validate(Some(&self.catalog()))?;
            state.next_drop_rule_id = state.next_drop_rule_id.max(id.saturating_add(1));
            state.drop_rules.insert(id, rule);
            Ok((id, prev, state.drop_rules.clone()))
        })?;
        if let Err(err) = crate::drop_rules::save_drop_rules_atomic(&path, &rules_snapshot) {
            let _ = self.live_ops.mutate(|state| {
                if let Some(old) = prev_rule {
                    state.drop_rules.insert(id, old);
                } else {
                    state.drop_rules.remove(&id);
                }
                Ok(())
            });
            return Err(format!("Lá»—i lÆ°u drop_rules.json: {err}"));
        }
        Ok((
            format!("ÄÃ£ lÆ°u luáº­t rÆ¡i #{id}; lÆ°á»£t háº¡ quÃ¡i/boss tiáº¿p theo dÃ¹ng ngay"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_delete_drop_rule(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let id = parse_admin_u64(required_admin_field(fields, "id")?, "id")?;
        let path = self.data_directory.join("mongodb/drop_rules.json");
        let (removed_rule, rules_snapshot) = self.live_ops.mutate(|state| {
            let rule = state
                .drop_rules
                .remove(&id)
                .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y luáº­t rÆ¡i #{id}"))?;
            Ok((rule, state.drop_rules.clone()))
        })?;
        if let Err(err) = crate::drop_rules::save_drop_rules_atomic(&path, &rules_snapshot) {
            let _ = self.live_ops.mutate(|state| {
                state.drop_rules.insert(id, removed_rule);
                Ok(())
            });
            return Err(format!("KhÃ´ng thá»ƒ xÃ³a luáº­t rÆ¡i trÃªn Ä‘Ä©a: {err}"));
        }
        Ok((format!("ÄÃ£ xÃ³a luáº­t rÆ¡i #{id}"), self.admin_live_ops_json()))
    }

    fn admin_toggle_drop_rule(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let id = parse_admin_u64(required_admin_field(fields, "id")?, "id")?;
        let explicit = fields
            .get("enabled")
            .map(|v| parse_admin_bool(v))
            .transpose()?;
        let path = self.data_directory.join("mongodb/drop_rules.json");
        let (old_state, new_state, rules_snapshot) = self.live_ops.mutate(|state| {
            let rule = state
                .drop_rules
                .get_mut(&id)
                .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y luáº­t rÆ¡i #{id}"))?;
            let old = rule.enabled;
            let next_enabled = explicit.unwrap_or(!rule.enabled);
            rule.enabled = next_enabled;
            rule.revision = rule.revision.saturating_add(1);
            Ok((old, next_enabled, state.drop_rules.clone()))
        })?;
        if let Err(err) = crate::drop_rules::save_drop_rules_atomic(&path, &rules_snapshot) {
            let _ = self.live_ops.mutate(|state| {
                if let Some(rule) = state.drop_rules.get_mut(&id) {
                    rule.enabled = old_state;
                }
                Ok(())
            });
            return Err(format!("KhÃ´ng thá»ƒ lÆ°u tráº¡ng thÃ¡i luáº­t rÆ¡i trÃªn Ä‘Ä©a: {err}"));
        }
        let msg = if new_state {
            format!("ÄÃ£ báº­t luáº­t rÆ¡i #{id}")
        } else {
            format!("ÄÃ£ táº¯t luáº­t rÆ¡i #{id}")
        };
        Ok((msg, self.admin_live_ops_json()))
    }

    fn admin_upsert_shop_offer(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let shop_id = parse_admin_i16(required_admin_field(fields, "shop_id")?, "shop_id")?;
        let tab_id = parse_admin_i16(required_admin_field(fields, "tab_id")?, "tab_id")?;
        let item_id = ItemTemplateId(parse_admin_i16(
            required_admin_field(fields, "item_id")?,
            "item_id",
        )?);
        let icon_item_id = ItemTemplateId(
            fields
                .get("icon_item_id")
                .filter(|value| !value.trim().is_empty())
                .map_or(Ok(item_id.0), |value| {
                    parse_admin_i16(value, "icon_item_id")
                })?,
        );
        let currency_type = fields
            .get("currency_type")
            .map_or(Ok(0), |value| parse_admin_i8(value, "currency_type"))?;
        let cost = parse_admin_i64(required_admin_field(fields, "cost")?, "cost")?;
        let is_new = fields
            .get("is_new")
            .map_or(Ok(false), |value| parse_admin_bool(value))?;
        let is_sell = fields
            .get("is_sell")
            .map_or(Ok(true), |value| parse_admin_bool(value))?;
        let options = parse_admin_item_options_optional(fields.get("options").map(String::as_str))?;

        let catalog = self.catalog();
        let shop = catalog
            .shops
            .get(&shop_id)
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y shop ID {shop_id}"))?;
        if !shop.tabs.iter().any(|tab| tab.id == tab_id) {
            return Err(format!("Shop {shop_id} khÃ´ng cÃ³ tab ID {tab_id}"));
        }
        if shop_uses_unmigrated_purchase_state(&shop.tag_name) {
            return Err("Shop nÃ y dÃ¹ng loáº¡i Ä‘iá»ƒm tÃ i khoáº£n chÆ°a Ä‘Æ°á»£c chuyá»ƒn sang Rust".to_owned());
        }
        match shop.shop_type {
            0 if shop_currency(currency_type).is_none() => {
                return Err(
                    "Loáº¡i tiá»n shop chá»‰ nháº­n 0=vÃ ng, 1=ngá»c, 3=há»“ng ngá»c, 4=coupon".to_owned(),
                );
            }
            0 => {}
            3 if icon_item_id.0 == 0 => {
                return Err("Shop Ä‘á»•i váº­t pháº©m pháº£i cÃ³ Icon/Item thanh toÃ¡n".to_owned());
            }
            3 => {}
            _ => return Err("Loáº¡i shop nÃ y chÆ°a há»— trá»£ mua váº­t pháº©m trá»±c tiáº¿p".to_owned()),
        }
        if !self.catalog().items.contains_key(&item_id) {
            return Err(format!("KhÃ´ng tÃ¬m tháº¥y váº­t pháº©m ID {}", item_id.0));
        }
        if shop.shop_type == 3
            && !matches!(icon_item_id.0, 76 | 188 | 189 | 190 | 861)
            && !self.catalog().items.contains_key(&icon_item_id)
        {
            return Err(format!(
                "KhÃ´ng tÃ¬m tháº¥y váº­t pháº©m thanh toÃ¡n ID {}",
                icon_item_id.0
            ));
        }

        let value = LiveShopOfferOverride {
            shop_id,
            tab_id,
            item_id,
            icon_item_id,
            currency_type,
            cost,
            is_new,
            is_sell,
            options,
            removed: false,
        };
        value.validate()?;
        if santa_shop::is_one_gem_costume(
            &catalog,
            shop.shop_type,
            &shop.tag_name,
            &shop_offer_from_override(&value),
        ) {
            return Err("Không thể bán cải trang với giá 1 ngọc.".to_owned());
        }
        self.live_ops.mutate(|state| {
            state
                .shop_overrides
                .insert((shop_id, item_id.0), value.clone());
            Ok(())
        })?;
        let catalog = self.catalog();
        let item_name = catalog
            .items
            .get(&item_id)
            .map_or("váº­t pháº©m", |item| item.name.as_str());
        Ok((
            format!("ÄÃ£ cáº­p nháº­t {item_name} trong shop {shop_id}; láº§n má»Ÿ/mua tiáº¿p theo dÃ¹ng ngay"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_delete_shop_offer(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let shop_id = parse_admin_i16(required_admin_field(fields, "shop_id")?, "shop_id")?;
        let item_id = ItemTemplateId(parse_admin_i16(
            required_admin_field(fields, "item_id")?,
            "item_id",
        )?);
        let shop = self
            .live_shop_template(shop_id)
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y shop ID {shop_id}"))?;
        let (tab_id, offer) = find_shop_offer_with_tab(&shop, item_id)
            .ok_or_else(|| "Váº­t pháº©m hiá»‡n khÃ´ng cÃ³ trong shop".to_owned())?;
        let removed = LiveShopOfferOverride {
            shop_id,
            tab_id,
            item_id,
            icon_item_id: offer.icon_item_id,
            currency_type: offer.currency_type,
            cost: offer.cost,
            is_new: offer.is_new,
            is_sell: offer.is_sell,
            options: offer
                .options
                .iter()
                .map(|option| ItemOption {
                    option_id: option.option_id,
                    param: option.param,
                })
                .collect(),
            removed: true,
        };
        self.live_ops.mutate(|state| {
            state.shop_overrides.insert((shop_id, item_id.0), removed);
            Ok(())
        })?;
        Ok((
            format!("ÄÃ£ áº©n váº­t pháº©m {} khá»i shop {shop_id}", item_id.0),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_reset_shop_offer(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let shop_id = parse_admin_i16(required_admin_field(fields, "shop_id")?, "shop_id")?;
        let item_id = parse_admin_i16(required_admin_field(fields, "item_id")?, "item_id")?;
        self.live_ops.mutate(|state| {
            state
                .shop_overrides
                .remove(&(shop_id, item_id))
                .ok_or_else(|| "Váº­t pháº©m nÃ y chÆ°a cÃ³ cáº¥u hÃ¬nh shop tÃ¹y chá»‰nh".to_owned())?;
            Ok(())
        })?;
        Ok((
            format!("ÄÃ£ tráº£ váº­t pháº©m {item_id} trong shop {shop_id} vá» dá»¯ liá»‡u gá»‘c"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_upsert_map_gold(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let map_id = parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?;
        if !self.catalog().maps.contains_key(&MapId(map_id)) {
            return Err(format!("Không tìm thấy map ID {map_id}"));
        }
        let gold_min = parse_admin_i32(required_admin_field(fields, "gold_min")?, "gold_min")?;
        let gold_max = parse_admin_i32(required_admin_field(fields, "gold_max")?, "gold_max")?;
        let drop_chance_percent = optional_admin_u8(fields, "drop_chance_percent")?.unwrap_or(20);
        let value = LiveMapGoldOverride {
            map_id,
            gold_min,
            gold_max,
            drop_chance_percent,
        };
        value.validate()?;
        self.live_ops.mutate(|state| {
            state.map_gold_overrides.insert(map_id, value.clone());
            Ok(())
        })?;
        Ok((
            format!(
                "Đã cập nhật vàng rơi Map #{map_id}: {gold_min} - {gold_max} vàng (tỷ lệ {drop_chance_percent}%/quái)"
            ),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_delete_map_gold(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let map_id = parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?;
        self.live_ops.mutate(|state| {
            state
                .map_gold_overrides
                .remove(&map_id)
                .ok_or_else(|| format!("Map #{map_id} chưa có cấu hình vàng rơi tùy chỉnh"))?;
            Ok(())
        })?;
        Ok((
            format!("Đã trả vàng rơi Map #{map_id} về mặc định gốc"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_configure_mobs(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let catalog = self.catalog();
        let map_id = parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?;
        let map = catalog
            .maps
            .get(&MapId(map_id))
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y map ID {map_id}"))?;
        let mob_template_id = optional_admin_i16(fields, "mob_template_id")?;
        if let Some(template_id) = mob_template_id
            && !map
                .mob_spawns
                .iter()
                .any(|spawn| spawn.template_id == MobTemplateId(template_id))
        {
            return Err(format!("Map {map_id} khÃ´ng cÃ³ quÃ¡i template {template_id}"));
        }
        let current = self
            .live_ops
            .read()
            .mob_overrides
            .get(&(map_id, mob_template_id))
            .cloned();
        let value = LiveMobOverride {
            map_id,
            mob_template_id,
            max_hp: optional_nonnegative_admin_i64(fields, "max_hp")?
                .or_else(|| current.as_ref().and_then(|value| value.max_hp)),
            damage_percent: optional_admin_i16(fields, "damage_percent")?
                .or_else(|| current.as_ref().and_then(|value| value.damage_percent)),
            potential_percent: optional_admin_i16(fields, "potential_percent")?
                .or_else(|| current.as_ref().and_then(|value| value.potential_percent)),
            reward_rate_percent: fields
                .get("reward_rate_percent")
                .filter(|value| !value.trim().is_empty())
                .map_or_else(
                    || {
                        Ok(current
                            .as_ref()
                            .map_or(100, |value| value.reward_rate_percent))
                    },
                    |value| parse_admin_u16(value, "reward_rate_percent"),
                )?,
        };
        value.validate()?;
        self.live_ops.mutate(|state| {
            state
                .mob_overrides
                .insert((value.map_id, value.mob_template_id), value.clone());
            Ok(())
        })?;
        match self.world.execute(WorldCommand::ConfigureMobs {
            map_id: MapId(value.map_id),
            template_id: value.mob_template_id.map(MobTemplateId),
            max_hp: value.max_hp,
            damage_percent: value.damage_percent,
            potential_percent: value.potential_percent,
        }) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                let _ = self.live_ops.mutate(|state| {
                    if let Some(previous) = current.clone() {
                        state
                            .mob_overrides
                            .insert((previous.map_id, previous.mob_template_id), previous);
                    } else {
                        state.mob_overrides.remove(&(map_id, mob_template_id));
                    }
                    Ok(())
                });
                return Err(format!("KhÃ´ng thá»ƒ Ã¡p dá»¥ng cáº¥u hÃ¬nh quÃ¡i: {error}"));
            }
        }
        Ok((
            format!("ÄÃ£ Ã¡p dá»¥ng cáº¥u hÃ¬nh quÃ¡i táº¡i map {map_id}"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_delete_mob_override(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let map_id = parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?;
        let mob_template_id = optional_admin_i16(fields, "mob_template_id")?;
        let removed = self.live_ops.mutate(|state| {
            state
                .mob_overrides
                .remove(&(map_id, mob_template_id))
                .ok_or_else(|| "KhÃ´ng tÃ¬m tháº¥y cáº¥u hÃ¬nh quÃ¡i cáº§n xÃ³a".to_owned())
        })?;
        if let Err(error) = self.restore_catalog_mobs(map_id, mob_template_id) {
            let _ = self.live_ops.mutate(|state| {
                state
                    .mob_overrides
                    .insert((removed.map_id, removed.mob_template_id), removed.clone());
                Ok(())
            });
            return Err(error);
        }
        Ok((
            format!("ÄÃ£ tráº£ quÃ¡i map {map_id} vá» cáº¥u hÃ¬nh gá»‘c"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_configure_boss(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let boss_id = parse_admin_i32(required_admin_field(fields, "boss_id")?, "boss_id")?;
        let previous = self.live_ops.read().boss_overrides.get(&boss_id).cloned();
        let value = LiveBossOverride {
            boss_id,
            max_hp: optional_nonnegative_admin_i64(fields, "max_hp")?
                .or_else(|| previous.as_ref().and_then(|value| value.max_hp)),
            attack: optional_nonnegative_admin_i64(fields, "attack")?
                .or_else(|| previous.as_ref().and_then(|value| value.attack)),
            respawn_delay_ms: optional_admin_u64(fields, "respawn_delay_ms")?
                .or_else(|| previous.as_ref().and_then(|value| value.respawn_delay_ms)),
        };
        value.validate()?;
        if value.max_hp.is_none() && value.attack.is_none() && value.respawn_delay_ms.is_none() {
            return Err("ChÆ°a nháº­p chá»‰ sá»‘ boss cáº§n chá»‰nh".to_owned());
        }
        self.live_ops.mutate(|state| {
            state.boss_overrides.insert(boss_id, value.clone());
            Ok(())
        })?;
        match self.world.execute(WorldCommand::ConfigureBoss {
            boss_id,
            max_hp: value.max_hp,
            attack: value.attack,
            respawn_delay_ms: value.respawn_delay_ms,
        }) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                let _ = self.live_ops.mutate(|state| {
                    if let Some(previous) = previous.clone() {
                        state.boss_overrides.insert(boss_id, previous);
                    } else {
                        state.boss_overrides.remove(&boss_id);
                    }
                    Ok(())
                });
                return Err(format!("KhÃ´ng thá»ƒ Ã¡p dá»¥ng cáº¥u hÃ¬nh boss: {error}"));
            }
        }
        Ok((
            format!("ÄÃ£ chá»‰nh vÃ  há»“i sinh boss {boss_id} vá»›i chá»‰ sá»‘ má»›i"),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_create_boss(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let boss = LiveCustomBoss {
            id: parse_admin_i32(required_admin_field(fields, "id")?, "id")?,
            name: required_admin_field(fields, "name")?.to_owned(),
            gender: parse_admin_i8(required_admin_field(fields, "gender")?, "gender")?,
            head: parse_admin_i16(required_admin_field(fields, "head")?, "head")?,
            body: parse_admin_i16(required_admin_field(fields, "body")?, "body")?,
            leg: parse_admin_i16(required_admin_field(fields, "leg")?, "leg")?,
            map_id: parse_admin_i16(required_admin_field(fields, "map_id")?, "map_id")?,
            zone_id: optional_admin_i16(fields, "zone_id")?,
            x: fields
                .get("x")
                .map_or(Ok(100), |value| parse_admin_i16(value, "x"))?,
            y: fields
                .get("y")
                .map_or(Ok(336), |value| parse_admin_i16(value, "y"))?,
            max_hp: parse_admin_i64(required_admin_field(fields, "max_hp")?, "max_hp")?,
            attack: parse_admin_i64(required_admin_field(fields, "attack")?, "attack")?,
            respawn_delay_ms: fields
                .get("respawn_delay_ms")
                .map_or(Ok(300_000), |value| {
                    parse_admin_u64(value, "respawn_delay_ms")
                })?,
            skill_id: fields
                .get("skill_id")
                .map_or(Ok(-1), |value| parse_admin_i16(value, "skill_id"))?,
            attack_cooldown_ms: fields
                .get("attack_cooldown_ms")
                .map_or(Ok(1_000), |value| {
                    parse_admin_u64(value, "attack_cooldown_ms")
                })?,
        };
        boss.validate()?;
        if !self.catalog().maps.contains_key(&MapId(boss.map_id)) {
            return Err(format!("KhÃ´ng tÃ¬m tháº¥y map ID {}", boss.map_id));
        }
        if boss.zone_id.is_some_and(|zone| {
            self.catalog()
                .maps
                .get(&MapId(boss.map_id))
                .is_none_or(|map| zone < 0 || zone >= map.zones)
        }) {
            return Err("Khu boss khÃ´ng tá»“n táº¡i trong map".to_owned());
        }
        self.live_ops.mutate(|state| {
            if state.custom_bosses.contains_key(&boss.id) {
                return Err(format!("Boss tÃ¹y chá»‰nh {} Ä‘Ã£ tá»“n táº¡i", boss.id));
            }
            state.custom_bosses.insert(boss.id, boss.clone());
            Ok(())
        })?;
        let definition = live_custom_boss_definition(&boss);
        let registered = self
            .world
            .execute(WorldCommand::RegisterBoss { definition });
        if let Err(error) = registered {
            let _ = self.live_ops.mutate(|state| {
                state.custom_bosses.remove(&boss.id);
                Ok(())
            });
            return Err(format!("KhÃ´ng thá»ƒ Ä‘Äƒng kÃ½ boss tÃ¹y chá»‰nh: {error}"));
        }
        match self.world.execute(WorldCommand::SpawnBoss {
            boss_id: boss.id,
            map_id: MapId(boss.map_id),
            preferred_zone: boss.zone_id.map(ZoneId),
            position: Some(Position {
                x: boss.x,
                y: boss.y,
            }),
        }) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                let _ = self
                    .world
                    .execute(WorldCommand::RemoveBoss { boss_id: boss.id });
                let _ = self.live_ops.mutate(|state| {
                    state.custom_bosses.remove(&boss.id);
                    Ok(())
                });
                return Err(format!("KhÃ´ng thá»ƒ spawn boss tÃ¹y chá»‰nh: {error}"));
            }
        }
        Ok((
            format!("ÄÃ£ táº¡o vÃ  spawn boss {} ({})", boss.name, boss.id),
            self.admin_live_ops_json(),
        ))
    }

    fn admin_delete_custom_boss(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let boss_id = parse_admin_i32(required_admin_field(fields, "boss_id")?, "boss_id")?;
        let boss = self
            .live_ops
            .read()
            .custom_bosses
            .get(&boss_id)
            .cloned()
            .ok_or_else(|| format!("Boss {boss_id} khÃ´ng pháº£i boss tÃ¹y chá»‰nh"))?;
        let (boss_override, boss_drop_rules) = {
            let state = self.live_ops.read();
            let boss_override = state.boss_overrides.get(&boss_id).cloned();
            let boss_drop_rules = state
                .drop_rules
                .iter()
                .filter(|(_, rule)| {
                    rule.source == LiveDropSource::Boss && rule.source_id == Some(boss_id)
                })
                .map(|(id, rule)| (*id, rule.clone()))
                .collect::<Vec<_>>();
            (boss_override, boss_drop_rules)
        };
        self.live_ops.mutate(|state| {
            state.custom_bosses.remove(&boss_id);
            state.boss_overrides.remove(&boss_id);
            state.drop_rules.retain(|_, rule| {
                !(rule.source == LiveDropSource::Boss && rule.source_id == Some(boss_id))
            });
            Ok(())
        })?;
        match self.world.execute(WorldCommand::RemoveBoss { boss_id }) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                let _ = self.live_ops.mutate(|state| {
                    state.custom_bosses.insert(boss_id, boss.clone());
                    if let Some(value) = boss_override.clone() {
                        state.boss_overrides.insert(boss_id, value);
                    }
                    for (id, rule) in &boss_drop_rules {
                        state.drop_rules.insert(*id, rule.clone());
                    }
                    Ok(())
                });
                return Err(format!("KhÃ´ng thá»ƒ gá»¡ boss khá»i world: {error}"));
            }
        }
        Ok((
            format!("ÄÃ£ xÃ³a boss tÃ¹y chá»‰nh {} ({boss_id})", boss.name),
            self.admin_live_ops_json(),
        ))
    }

    fn restore_catalog_mobs(&self, map_id: i16, template_id: Option<i16>) -> Result<(), String> {
        let catalog = self.catalog();
        let map = catalog
            .maps
            .get(&MapId(map_id))
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y map ID {map_id}"))?;
        let mut templates = map
            .mob_spawns
            .iter()
            .filter(|spawn| template_id.is_none_or(|id| spawn.template_id.0 == id))
            .map(|spawn| (spawn.template_id, spawn.max_hp))
            .collect::<Vec<_>>();
        templates.sort_unstable_by_key(|(template_id, _)| *template_id);
        templates.dedup_by_key(|(template_id, _)| *template_id);
        if templates.is_empty() {
            return Err("KhÃ´ng tÃ¬m tháº¥y quÃ¡i gá»‘c Ä‘á»ƒ khÃ´i phá»¥c".to_owned());
        }
        for (mob_template_id, max_hp) in templates {
            let template = catalog
                .mobs
                .get(&mob_template_id)
                .ok_or_else(|| format!("Thiáº¿u mob template {mob_template_id}"))?;
            let response = self
                .world
                .execute(WorldCommand::ConfigureMobs {
                    map_id: MapId(map_id),
                    template_id: Some(mob_template_id),
                    max_hp: Some(max_hp),
                    damage_percent: Some(template.damage_percent),
                    potential_percent: Some(template.potential_percent),
                })
                .map_err(|error| format!("KhÃ´ng thá»ƒ khÃ´i phá»¥c quÃ¡i gá»‘c: {error}"))?;
            self.dispatch_world_response(&response);
        }
        let remaining = self
            .live_ops
            .read()
            .mob_overrides
            .values()
            .filter(|value| value.map_id == map_id)
            .cloned()
            .collect::<Vec<_>>();
        for value in remaining {
            let response = self
                .world
                .execute(WorldCommand::ConfigureMobs {
                    map_id: MapId(value.map_id),
                    template_id: value.mob_template_id.map(MobTemplateId),
                    max_hp: value.max_hp,
                    damage_percent: value.damage_percent,
                    potential_percent: value.potential_percent,
                })
                .map_err(|error| format!("KhÃ´ng thá»ƒ Ã¡p dá»¥ng láº¡i override quÃ¡i: {error}"))?;
            self.dispatch_world_response(&response);
        }
        Ok(())
    }

    pub(crate) fn live_mob_server_rate(
        &self,
        map_id: MapId,
        mob_template_id: MobTemplateId,
    ) -> u16 {
        self.live_mob_rate(map_id, mob_template_id, false)
    }

    pub(crate) fn live_disciple_mob_server_rate(
        &self,
        map_id: MapId,
        mob_template_id: MobTemplateId,
    ) -> u16 {
        self.live_mob_rate(map_id, mob_template_id, true)
    }

    fn live_mob_rate(&self, map_id: MapId, mob_template_id: MobTemplateId, disciple: bool) -> u16 {
        let state = self.live_ops.read();
        let reward_percent = state
            .mob_overrides
            .get(&(map_id.0, Some(mob_template_id.0)))
            .or_else(|| state.mob_overrides.get(&(map_id.0, None)))
            .map_or(100, |value| value.reward_rate_percent);
        let base = if disciple {
            state.disciple_exp_rate
        } else {
            state.exp_rate
        };
        let rate = u32::from(base)
            .saturating_mul(u32::from(reward_percent))
            .saturating_add(99)
            / 100;
        u16::try_from(rate.max(1)).unwrap_or(u16::MAX)
    }

    #[cfg(test)]
    pub(crate) fn roll_live_drops(
        &self,
        source: LiveDropSource,
        source_id: i32,
        map_id: MapId,
        mob_level: u8,
        account_active: bool,
        has_option_110: bool,
        seed: u64,
    ) -> Vec<RolledLiveDrop> {
        self.roll_live_drops_with_luck(
            source,
            source_id,
            map_id,
            mob_level,
            account_active,
            has_option_110,
            seed,
            0,
        )
    }

    pub(crate) fn roll_live_drops_with_luck(
        &self,
        source: LiveDropSource,
        source_id: i32,
        map_id: MapId,
        mob_level: u8,
        account_active: bool,
        has_option_110: bool,
        seed: u64,
        luck_percent: u16,
    ) -> Vec<RolledLiveDrop> {
        self.roll_live_drops_with_equipment_ticket(
            source,
            source_id,
            map_id,
            mob_level,
            account_active,
            has_option_110,
            seed,
            luck_percent,
            false,
        )
    }

    pub(crate) fn roll_live_drops_with_equipment_ticket(
        &self,
        source: LiveDropSource,
        source_id: i32,
        map_id: MapId,
        mob_level: u8,
        account_active: bool,
        has_option_110: bool,
        seed: u64,
        luck_percent: u16,
        ticket_active: bool,
    ) -> Vec<RolledLiveDrop> {
        let state = self.live_ops.read();
        let catalog = self.catalog();
        let mut rolled = Vec::new();
        for rule in state.drop_rules.values().filter(|rule| {
            if !rule.enabled || rule.source != source {
                return false;
            }
            if let Some(sid) = rule.source_id {
                if sid != source_id {
                    return false;
                }
            }
            if let Some(mid) = rule.map_id {
                if mid != map_id.0 {
                    return false;
                }
            } else if !rule.is_global && rule.source == LiveDropSource::Mob {
                return false;
            }
            if let Some(min_lvl) = rule.min_level {
                if mob_level < min_lvl {
                    return false;
                }
            }
            if let Some(max_lvl) = rule.max_level {
                if mob_level > max_lvl {
                    return false;
                }
            }
            if let Some(active_req) = rule.account_active_required {
                if active_req != account_active {
                    return false;
                }
            }
            if let Some(req_opt) = rule.required_option {
                if req_opt == 110 && !has_option_110 {
                    return false;
                }
            }
            true
        }) {
            let Some(template) = catalog.items.get(&rule.template_id) else {
                continue;
            };
            let mut rule_seed = seed
                ^ rule.id.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ u64::from(rule.template_id.0.unsigned_abs()).rotate_left(27);
            let chance_roll =
                u32::try_from(seeded_range_i32(&mut rule_seed, 0, 999_999)).unwrap_or(u32::MAX);
            let is_gold = template.item_type == 9;
            let chance = if is_gold {
                u64::from(rule.chance_per_million)
            } else {
                u64::from(rule.chance_per_million)
                    * u64::from(state.item_drop_rate_percent)
                    * (100 + u64::from(luck_percent))
                    / 10_000
            }
            .min(1_000_000);
            if u64::from(chance_roll) >= chance
                || (source == LiveDropSource::Mob
                    && nro_services::map_equipment_drops::is_wearable_mob_drop(template)
                    && !nro_services::map_equipment_drops::passes_equipment_drop_rate(
                        ticket_active,
                        rule_seed,
                    ))
            {
                continue;
            }
            let mut quantity =
                seeded_range_i32(&mut rule_seed, rule.quantity_min, rule.quantity_max);
            if is_gold {
                let mob_rate = if source == LiveDropSource::Mob {
                    i16::try_from(source_id)
                        .ok()
                        .map_or(100, |mob_template_id| {
                            state
                                .mob_overrides
                                .get(&(map_id.0, Some(mob_template_id)))
                                .or_else(|| state.mob_overrides.get(&(map_id.0, None)))
                                .map_or(100, |value| value.reward_rate_percent)
                        })
                } else {
                    100
                };
                let scaled = i64::from(quantity)
                    .saturating_mul(i64::from(state.gold_rate_percent))
                    .saturating_mul(i64::from(mob_rate))
                    / 10_000;
                quantity = i32::try_from(scaled.max(1)).unwrap_or(i32::MAX);
            }
            let options = match rule.option_profile {
                Some(crate::drop_rules::DropOptionProfile::RaitiDoc12) => {
                    vec![ItemOption {
                        option_id: 30,
                        param: 0,
                    }]
                }
                Some(crate::drop_rules::DropOptionProfile::Heavenly) => {
                    vec![ItemOption {
                        option_id: 107,
                        param: 1,
                    }]
                }
                Some(crate::drop_rules::DropOptionProfile::RandomStar) => {
                    let mut opts = rule.options.clone();
                    let star_count = (rule_seed % 3 + 1) as i32;
                    opts.push(ItemOption {
                        option_id: 107,
                        param: star_count,
                    });
                    opts
                }
                Some(crate::drop_rules::DropOptionProfile::RandomGear) => {
                    let mut opts = rule.options.clone();
                    if let Some(template) = self.catalog().items.get(&rule.template_id) {
                        let level_factor = (template.level as i32).max(1);
                        let bonus = ((rule_seed % 10) as i32) + 1;
                        match template.item_type {
                            0 => {
                                // Ão: GiÃ¡p (opt 47)
                                opts.push(ItemOption {
                                    option_id: 47,
                                    param: level_factor * 15 + bonus * 3,
                                });
                            }
                            1 => {
                                // Quáº§n: HP (opt 6)
                                opts.push(ItemOption {
                                    option_id: 6,
                                    param: level_factor * 200 + bonus * 50,
                                });
                            }
                            2 => {
                                // GÄƒng: Táº¥n cÃ´ng (opt 0)
                                opts.push(ItemOption {
                                    option_id: 0,
                                    param: level_factor * 25 + bonus * 5,
                                });
                            }
                            3 => {
                                // GiÃ y: KI (opt 7)
                                opts.push(ItemOption {
                                    option_id: 7,
                                    param: level_factor * 150 + bonus * 40,
                                });
                            }
                            4 => {
                                // Rada: ChÃ­ máº¡ng (opt 14)
                                opts.push(ItemOption {
                                    option_id: 14,
                                    param: (level_factor.min(5)) + ((rule_seed % 3) as i32),
                                });
                            }
                            _ => {}
                        }
                    }
                    opts
                }
                None => rule.options.clone(),
            };
            rolled.push(RolledLiveDrop {
                template_id: rule.template_id,
                quantity,
                options,
                public: rule.public,
            });
        }
        rolled
    }

    pub(crate) fn roll_default_mob_gold(
        &self,
        map_id: MapId,
        mob_template_id: MobTemplateId,
        mut seed: u64,
    ) -> Option<RolledLiveDrop> {
        if mob_template_id.0 == 0 {
            return None;
        }
        let state = self.live_ops.read();
        let (minimum, maximum) = if let Some(ov) = state.map_gold_overrides.get(&map_id.0) {
            if ov.drop_chance_percent == 0 {
                return None;
            }
            if ov.drop_chance_percent < 100
                && seeded_range_i32(&mut seed, 1, 100) > i32::from(ov.drop_chance_percent)
            {
                return None;
            }
            (ov.gold_min, ov.gold_max)
        } else {
            if seeded_range_i32(&mut seed, 1, 5) != 1 {
                return None;
            }
            self.live_ops
                .mob_farm_rules()
                .gold_range(&self.catalog(), map_id, mob_template_id)?
        };
        let template_id = match minimum {
            ..=4_999 => 76,
            5_000..=9_999 => 188,
            10_000..=19_999 => 189,
            _ => 190,
        };
        let base = i64::from(seeded_range_i32(&mut seed, minimum, maximum));
        let mob_rate = state
            .mob_overrides
            .get(&(map_id.0, Some(mob_template_id.0)))
            .or_else(|| state.mob_overrides.get(&(map_id.0, None)))
            .map_or(100, |value| value.reward_rate_percent);
        let quantity = base
            .saturating_mul(i64::from(state.gold_rate_percent))
            .saturating_mul(i64::from(mob_rate))
            / 10_000;
        Some(RolledLiveDrop {
            template_id: ItemTemplateId(template_id),
            quantity: i32::try_from(quantity.max(1)).unwrap_or(i32::MAX),
            options: Vec::new(),
            public: false,
        })
    }

    fn admin_active_player(&self, target: &str) -> Result<(u64, PlayerSnapshot), String> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let session_id = find_admin_player_session(&sessions, target)
            .ok_or_else(|| format!("NgÆ°á»i chÆ¡i {target} hiá»‡n khÃ´ng online"))?;
        let Some(SessionState::Active(player)) = sessions.get(&session_id) else {
            return Err(format!("NgÆ°á»i chÆ¡i {target} hiá»‡n khÃ´ng online"));
        };
        Ok((session_id, player.as_ref().clone()))
    }

    fn admin_load_persisted_player(&self, target: &str) -> Result<PlayerSnapshot, String> {
        let repository = self
            .repository
            .as_ref()
            .ok_or_else(|| "Server chÆ°a cáº¥u hÃ¬nh repository ngÆ°á»i chÆ¡i".to_owned())?;
        let by_id = target
            .trim()
            .parse::<i64>()
            .ok()
            .map(PlayerId)
            .map(|player_id| repository.load_by_id(player_id))
            .transpose()
            .map_err(|error| format!("KhÃ´ng thá»ƒ Ä‘á»c ngÆ°á»i chÆ¡i: {error}"))?
            .flatten();
        by_id
            .map_or_else(
                || repository.load_by_name(target.trim()),
                |player| Ok(Some(player)),
            )
            .map_err(|error| format!("KhÃ´ng thá»ƒ Ä‘á»c ngÆ°á»i chÆ¡i: {error}"))?
            .ok_or_else(|| format!("KhÃ´ng tÃ¬m tháº¥y ngÆ°á»i chÆ¡i {target}"))
    }

    fn admin_mutate_player<F>(
        &self,
        target: &str,
        mutation: F,
    ) -> Result<(Option<u64>, PlayerSnapshot), String>
    where
        F: FnOnce(&mut PlayerSnapshot) -> Result<AdminPlayerChanges, String>,
    {
        let active_session = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            find_admin_player_session(&sessions, target)
        };
        if let Some(session_id) = active_session {
            return self
                .admin_mutate_session_player(session_id, mutation)
                .map(|(_, player)| (Some(session_id), player));
        }

        let mut player = self.admin_load_persisted_player(target)?;
        let changes = mutation(&mut player)?;
        player
            .validate()
            .map_err(|error| format!("Dá»¯ liá»‡u sau khi chá»‰nh khÃ´ng há»£p lá»‡: {error}"))?;
        let repository = self
            .repository
            .as_ref()
            .ok_or_else(|| "Server chÆ°a cáº¥u hÃ¬nh repository ngÆ°á»i chÆ¡i".to_owned())?;
        let _save_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");
        player.version = repository
            .save(&player, player.version)
            .map_err(|error| format!("KhÃ´ng thá»ƒ lÆ°u ngÆ°á»i chÆ¡i: {error}"))?;
        if changes.bag || changes.currency || changes.stats {
            logging::event(
                Level::Info,
                "admin",
                "offline_player_updated",
                &[
                    ("player_id", player.id.to_string()),
                    ("player", player.name.clone()),
                ],
            );
        }
        Ok((None, player))
    }

    fn admin_mutate_session_player<F>(
        &self,
        session_id: u64,
        mutation: F,
    ) -> Result<(AdminPlayerChanges, PlayerSnapshot), String>
    where
        F: FnOnce(&mut PlayerSnapshot) -> Result<AdminPlayerChanges, String>,
    {
        let session_request_gate = self.session_request_gate(session_id);
        let _session_request_guard = session_request_gate
            .lock()
            .expect("session request gate poisoned while applying an admin mutation");
        let _save_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");
        let (changes, next) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                return Err("PhiÃªn ngÆ°á»i chÆ¡i Ä‘Ã£ ngáº¯t káº¿t ná»‘i".to_owned());
            };
            let mut next = active.as_ref().clone();
            let changes = mutation(&mut next)?;
            next.validate()
                .map_err(|error| format!("Dá»¯ liá»‡u sau khi chá»‰nh khÃ´ng há»£p lá»‡: {error}"))?;
            let saved_immediately = if let Some(repository) = &self.repository {
                next.version = repository
                    .save(&next, next.version)
                    .map_err(|error| format!("KhÃ´ng thá»ƒ lÆ°u ngÆ°á»i chÆ¡i: {error}"))?;
                true
            } else {
                false
            };
            if saved_immediately {
                active.replace_persisted(next.clone());
            } else {
                active.replace_dirty(next.clone());
            }
            (changes, next)
        };
        self.pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .remove(&next.id);
        if changes.stats {
            let _ = self.sync_technique_player(&next);
        }
        self.send_admin_player_updates(session_id, &next, changes);
        Ok((changes, next))
    }

    fn send_admin_player_updates(
        &self,
        session_id: u64,
        player: &PlayerSnapshot,
        changes: AdminPlayerChanges,
    ) {
        let mut messages = Vec::new();
        if changes.bag
            && let Ok(message) = encode_item_bag_update(&self.catalog(), player)
        {
            messages.push(message);
        }
        if changes.currency {
            messages.push(encode_currency(player, self.client_version(session_id)));
        }
        if changes.stats {
            messages.push(encode_player_stats(player));
            messages.push(encode_player_hp(player));
            messages.push(encode_player_mp(player));
        }
        self.send_session_messages(session_id, messages, "admin_player_update_failed");
    }

    fn flush_pending_admin_items(&self) {
        let player_ids = {
            let live_ops = self.live_ops.read();
            if live_ops.pending_rewards.is_empty() {
                return;
            }
            live_ops
                .pending_rewards
                .keys()
                .copied()
                .map(PlayerId)
                .collect::<Vec<_>>()
        };
        for player_id in player_ids {
            let Some(session_id) = self
                .sessions
                .lock()
                .expect("session state poisoned")
                .session_for_player(player_id)
            else {
                continue;
            };
            let reward = self
                .live_ops
                .read()
                .pending_rewards
                .get(&player_id.0)
                .and_then(|items| items.front().cloned());
            let Some(reward) = reward else {
                continue;
            };
            let already_saved = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .delivered_admin_rewards
                .contains(&reward.id);
            let mut newly_saved = false;
            if !already_saved {
                let delivery_marker = admin_reward_delivery_marker(&reward.id);
                let stackable = self
                    .catalog()
                    .items
                    .get(&reward.template_id)
                    .is_some_and(|template| template.is_up_to_up);
                let delivered = self.admin_mutate_session_player(session_id, |player| {
                    if player.id != player_id {
                        return Err("PhiÃªn ngÆ°á»i chÆ¡i Ä‘Ã£ thay Ä‘á»•i".to_owned());
                    }
                    apply_pending_admin_reward(player, &reward, delivery_marker, stackable)
                });
                if delivered.is_err() {
                    // Most commonly the bag is still full. The reward stays untouched on disk;
                    // unlike the old pop/restore flow this path performs no Live Ops writes.
                    continue;
                }
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .delivered_admin_rewards
                    .insert(reward.id.clone());
                newly_saved = true;
            }

            let acknowledged = self.live_ops.mutate(|state| {
                let items = state
                    .pending_rewards
                    .get_mut(&player_id.0)
                    .ok_or_else(|| "QuÃ  Ä‘ang chá» Ä‘Ã£ Ä‘Æ°á»£c xá»­ lÃ½".to_owned())?;
                if items.front().is_none_or(|current| current.id != reward.id) {
                    return Err("HÃ ng Ä‘á»£i quÃ  Ä‘Ã£ thay Ä‘á»•i, sáº½ thá»­ láº¡i".to_owned());
                }
                items.pop_front();
                if items.is_empty() {
                    state.pending_rewards.remove(&player_id.0);
                }
                Ok(())
            });
            if let Err(error) = acknowledged {
                if newly_saved {
                    logging::event(
                        Level::Error,
                        "admin",
                        "pending_reward_ack_failed",
                        &[
                            ("player_id", player_id.to_string()),
                            ("reward_id", reward.id.clone()),
                            ("error", error),
                        ],
                    );
                }
                continue;
            }
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .delivered_admin_rewards
                .remove(&reward.id);
            self.send_session_messages(
                session_id,
                Self::notice(&reward.message),
                "admin_pending_reward_notice_failed",
            );
        }
    }

    pub(crate) fn admin_events_json(&self) -> Result<(String, String), String> {
        let events = self.events.read().expect("events lock poisoned");
        let now_sec = (crate::runtime::unix_time_millis() / 1000) as i64;
        let mut rows = Vec::new();
        rows.push(self.noel.get().row(now_sec));
        for def in events.definitions() {
            let active = events.is_active(&def.id);
            let next_run = events.next_run_seconds(&def.id, now_sec).unwrap_or(0);
            let maps = def
                .maps
                .iter()
                .map(|m| m.0.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let bosses = def
                .boss_ids
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let row = format!(
                r#"{{"id":"{}","name":"{}","enabled":{},"active":{},"priority":{},"exclusivity_group":{},"next_run_seconds":{},"reward_multiplier":{},"maps":[{}],"boss_ids":[{}],"description":"{}"}}"#,
                def.id,
                json_escape_runtime(&def.name),
                def.enabled,
                active,
                def.priority,
                def.exclusivity_group
                    .as_ref()
                    .map_or("null".to_owned(), |g| format!(
                        r#""{}""#,
                        json_escape_runtime(g)
                    )),
                next_run,
                def.reward_multiplier,
                maps,
                bosses,
                json_escape_runtime(&def.description),
            );
            rows.push(row);
        }
        let json = format!("[{}]", rows.join(","));
        Ok(("Đã cập nhật danh sách sự kiện".to_owned(), json))
    }

    pub(crate) fn admin_toggle_event(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let id = fields.get("event_id").or_else(||fields.get("id")).ok_or("Thiếu mã sự kiện")?;
        let enabled = fields
            .get("enabled")
            .map_or(true, |v| v == "true" || v == "1");
        if id==super::noel::ID {
            self.noel.update(fields,false)?;
            return self.admin_events_json();
        }
        let mut events = self.events.write().expect("events lock poisoned");
        events
            .toggle_event(id, enabled)
            .map_err(|e| format!("Lá»—i toggle sá»± kiá»‡n: {e:?}"))?;
        drop(events);
        self.admin_events_json()
    }

    pub(crate) fn admin_combine_config_json(&self) -> Result<(String, String), String> {
        let cfg = self.combine_config.read().expect("combine config poisoned");
        let ratios = cfg
            .pha_le_hoa_ratios
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let golds = cfg
            .pha_le_hoa_golds
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let gems = cfg
            .pha_le_hoa_gems
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let costs = cfg
            .ep_sao_gem_costs
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"{{"max_stars":{},"require_option_228_for_high_star_upgrade":{},"pha_le_hoa_ratios":[{}],"pha_le_hoa_golds":[{}],"pha_le_hoa_gems":[{}],"ep_sao_gem_costs":[{}]}}"#,
            cfg.max_stars, cfg.require_option_228_for_high_star_upgrade, ratios, golds, gems, costs
        );
        Ok(("ÄÃ£ Ä‘á»c cáº¥u hÃ¬nh combine".to_owned(), json))
    }

    pub(crate) fn admin_configure_combine(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let mut cfg = self
            .combine_config
            .read()
            .expect("combine config poisoned")
            .clone();
        if let Some(v) = fields.get("require_option_228_for_high_star_upgrade") {
            cfg.require_option_228_for_high_star_upgrade = v == "true" || v == "1";
        }
        if let Some(v) = fields.get("max_stars") {
            if let Ok(ms) = v.parse::<i32>() {
                cfg.max_stars = ms;
            }
        }
        for star in 0..8 {
            if let Some(v) = fields.get(&format!("ratio_{star}")) {
                if let Ok(r) = v.parse::<f32>() {
                    cfg.pha_le_hoa_ratios[star] = r;
                }
            }
            if let Some(v) = fields.get(&format!("gold_{star}")) {
                if let Ok(g) = v.parse::<i64>() {
                    cfg.pha_le_hoa_golds[star] = g;
                }
            }
            if let Some(v) = fields.get(&format!("gem_{star}")) {
                if let Ok(g) = v.parse::<i64>() {
                    cfg.pha_le_hoa_gems[star] = g;
                }
            }
            if let Some(v) = fields.get(&format!("epgem_{star}")) {
                if let Ok(g) = v.parse::<i64>() {
                    cfg.ep_sao_gem_costs[star] = g;
                }
            }
        }
        if let Some(v) = fields.get("pha_le_hoa_ratios") {
            let nums: Vec<f32> = v
                .split(',')
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .collect();
            if nums.len() == 8 {
                cfg.pha_le_hoa_ratios.copy_from_slice(&nums);
            }
        }
        if let Some(v) = fields.get("pha_le_hoa_golds") {
            let nums: Vec<i64> = v
                .split(',')
                .filter_map(|s| s.trim().parse::<i64>().ok())
                .collect();
            if nums.len() == 8 {
                cfg.pha_le_hoa_golds.copy_from_slice(&nums);
            }
        }
        if let Some(v) = fields.get("pha_le_hoa_gems") {
            let nums: Vec<i64> = v
                .split(',')
                .filter_map(|s| s.trim().parse::<i64>().ok())
                .collect();
            if nums.len() == 8 {
                cfg.pha_le_hoa_gems.copy_from_slice(&nums);
            }
        }
        if let Some(v) = fields.get("ep_sao_gem_costs") {
            let nums: Vec<i64> = v
                .split(',')
                .filter_map(|s| s.trim().parse::<i64>().ok())
                .collect();
            if nums.len() == 8 {
                cfg.ep_sao_gem_costs.copy_from_slice(&nums);
            }
        }
        cfg.validate()
            .map_err(|e| format!("Cáº¥u hÃ¬nh combine khÃ´ng há»£p lá»‡: {e}"))?;
        cfg.save_to_dir(&self.data_directory.join("runtime"))
            .map_err(|e| format!("Lá»—i lÆ°u cáº¥u hÃ¬nh combine bá»n vá»¯ng: {e}"))?;
        *self
            .combine_config
            .write()
            .expect("combine config poisoned") = cfg;
        self.admin_combine_config_json()
    }

    pub(crate) fn admin_recall_items(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let parse_filter = |key: &str| -> Result<Option<i64>, String> {
            match fields
                .get(key)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty() && *v != "null" && *v != "undefined")
            {
                None => Ok(None),
                Some(v) => v
                    .parse::<i64>()
                    .map(Some)
                    .map_err(|_| format!("GiÃ¡ trá»‹ bá»™ lá»c '{key}' khÃ´ng há»£p lá»‡: '{v}'")),
            }
        };
        let player_id_filter = parse_filter("player_id")?;
        let template_id_filter = match parse_filter("template_id")? {
            Some(v) => {
                let val = i16::try_from(v).map_err(|_| {
                    format!("GiÃ¡ trá»‹ bá»™ lá»c 'template_id' vÆ°á»£t quÃ¡ giá»›i háº¡n i16: '{v}'")
                })?;
                Some(val)
            }
            None => None,
        };
        let slot_filter = match parse_filter("slot")? {
            Some(v) => {
                let val = u16::try_from(v)
                    .map_err(|_| format!("GiÃ¡ trá»‹ bá»™ lá»c 'slot' vÆ°á»£t quÃ¡ giá»›i háº¡n u16: '{v}'"))?;
                Some(val)
            }
            None => None,
        };
        let created_at_ms_filter = match parse_filter("created_at_ms")? {
            Some(v) => {
                let val = u64::try_from(v)
                    .map_err(|_| format!("GiÃ¡ trá»‹ bá»™ lá»c 'created_at_ms' khÃ´ng há»£p lá»‡: '{v}'"))?;
                Some(val)
            }
            None => None,
        };

        if player_id_filter.is_none()
            && template_id_filter.is_none()
            && slot_filter.is_none()
            && created_at_ms_filter.is_none()
        {
            return Err("Pháº£i cung cáº¥p Ã­t nháº¥t má»™t bá»™ lá»c (player_id, template_id, slot, created_at_ms) Ä‘á»ƒ thu há»“i váº­t pháº©m".to_owned());
        }
        let dry_run = fields
            .get("dry_run")
            .map_or(true, |v| v == "true" || v == "1");
        let reason = fields
            .get("reason")
            .cloned()
            .unwrap_or_else(|| "Thu há»“i váº­t pháº©m theo lá»‡nh admin".to_owned());

        let mut affected = Vec::new();
        let in_trade_players = {
            let interactions = self
                .interactions
                .lock()
                .expect("interactions lock poisoned");
            interactions
                .trades
                .by_player
                .keys()
                .copied()
                .collect::<std::collections::HashSet<_>>()
        };

        let matches_item = |item: &nro_domain::ItemStack| -> bool {
            template_id_filter.is_none_or(|tid| item.template_id.0 == tid)
                && slot_filter.is_none_or(|s| item.slot == s)
                && created_at_ms_filter.is_none_or(|cat| item.created_at_ms == cat)
        };

        let mut affected_sessions = Vec::new();
        {
            let sessions = self.sessions.lock().expect("sessions lock poisoned");
            for (session_id, state) in sessions.iter() {
                let SessionState::Active(active) = state else {
                    continue;
                };
                let pid = active.id;
                if in_trade_players.contains(&pid) {
                    continue; // Skip players in active trade to prevent race conditions or inventory corruption
                }
                if player_id_filter.is_some_and(|target_pid| pid.0 != target_pid) {
                    continue;
                }
                let mut found = false;
                for item in active.inventory.iter().filter(|item| matches_item(item)) {
                    found = true;
                    affected.push(crate::runtime::item_recall::RecalledItemDetail {
                        player_id: pid.0,
                        player_name: active.name.clone(),
                        location: "bag".to_owned(),
                        slot: item.slot,
                        template_id: item.template_id.0,
                        quantity: item.quantity,
                        created_at_ms: item.created_at_ms,
                    });
                }
                if found {
                    affected_sessions.push((*session_id, pid));
                }
            }
        }

        let mut removed_total = 0_usize;
        if !dry_run {
            // Remove through the regular admin mutation path so the change is saved to the
            // database immediately and the player's client receives a fresh bag update.
            for (session_id, pid) in affected_sessions {
                let result = self.admin_mutate_session_player(session_id, |player| {
                    if player.id != pid {
                        return Err("NgÆ°á»i chÆ¡i trong phiÃªn Ä‘Ã£ thay Ä‘á»•i khi thu há»“i".to_owned());
                    }
                    let before = player.inventory.len();
                    player.inventory.retain(|item| !matches_item(item));
                    removed_total = removed_total.saturating_add(before - player.inventory.len());
                    Ok(AdminPlayerChanges {
                        bag: true,
                        ..AdminPlayerChanges::default()
                    })
                });
                if let Err(error) = result {
                    logging::event(
                        Level::Warn,
                        "admin",
                        "item_recall_failed",
                        &[("player_id", pid.to_string()), ("error", error)],
                    );
                }
            }
        }

        let audit = crate::runtime::item_recall::ItemRecallAuditLog {
            timestamp_ms: crate::runtime::unix_time_millis(),
            target_player_id: player_id_filter,
            target_template_id: template_id_filter,
            target_slot: slot_filter,
            target_created_at_ms: created_at_ms_filter,
            dry_run,
            reason: reason.clone(),
            items_found: affected.len(),
            items_removed: if dry_run { 0 } else { removed_total },
            affected_items: affected,
        };

        audit.append_to_file(&self.data_directory.join("runtime"));
        let msg = if dry_run {
            format!(
                "Kiá»ƒm tra thu há»“i: tÃ¬m tháº¥y {} váº­t pháº©m phÃ¹ há»£p",
                audit.items_found
            )
        } else {
            format!("ÄÃ£ thu há»“i thÃ nh cÃ´ng {} váº­t pháº©m", audit.items_removed)
        };
        Ok((msg, audit.to_json()))
    }

    pub(crate) fn admin_query_trades(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let player_id = fields.get("player_id").and_then(|v| v.parse::<i64>().ok());
        let search = fields.get("search").map(String::as_str);
        let limit = fields
            .get("limit")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(100);
        let records = self.trade_history.query(player_id, search, limit);
        let json_rows = records
            .iter()
            .map(crate::runtime::trade_history::TradeHistoryRecord::to_json)
            .collect::<Vec<_>>()
            .join(",");
        let json = format!("[{}]", json_rows);
        Ok(("ÄÃ£ Ä‘á»c lá»‹ch sá»­ giao dá»‹ch".to_owned(), json))
    }

    pub(crate) fn admin_reload_catalog(&self) -> Result<(String, String), String> {
        use std::sync::atomic::Ordering;

        let Some(nro_persistence::GameRepository::MongoDb(repository)) = self.repository.as_deref()
        else {
            return Err("Catalog reload requires a configured MongoDB repository".to_owned());
        };
        let repository_config = repository.config();
        let database = nro_database::MongoDatabase::connect(&nro_database::MongoConfig {
            uri: repository_config.connection_uri.clone(),
            database: repository_config.database_name.clone(),
            ..nro_database::MongoConfig::default()
        })
        .map_err(|error| format!("MongoDB catalog connection failed: {error}"))?;
        let mut new_catalog = nro_data::GameCatalog::from_mongodb(&database).map_err(|e| {
            format!("Táº£i catalog má»›i tháº¥t báº¡i: {e}. Catalog hiá»‡n táº¡i váº«n Ä‘Æ°á»£c giá»¯ nguyÃªn.")
        })?;
        nro_services::test_game::prepare_test_game_catalog(&mut new_catalog, self.test_game)
            .map_err(|error| format!("Khong tai duoc catalog test: {error}"))?;

        // 1. Validate that unsupported structural changes require server restart
        let current_catalog = self.catalog();
        if new_catalog.maps.len() != current_catalog.maps.len()
            || new_catalog
                .maps
                .keys()
                .any(|k| !current_catalog.maps.contains_key(k))
        {
            return Err(
                "Thay Ä‘á»•i cáº¥u trÃºc báº£n Ä‘á»“ yÃªu cáº§u khá»Ÿi Ä‘á»™ng láº¡i mÃ¡y chá»§ Ä‘á»ƒ Ã¡p dá»¥ng an toÃ n"
                    .to_owned(),
            );
        }

        // 2. Pre-generate all derived structures outside locks
        let new_menus =
            std::sync::Arc::new(nro_content::NpcMenuRegistry::from_catalog(&new_catalog));
        let new_bootstrap = nro_services::encode_login_bootstrap_with(
            &new_catalog,
            &self.data_directory,
            self.game_versions,
        )
        .map_err(|e| format!("Táº¡o dá»¯ liá»‡u login bootstrap tháº¥t báº¡i: {e}"))?;
        let new_static = crate::runtime::StaticPacketCache {
            data: vec![
                nro_services::encode_data_update_with(
                    &self.data_directory,
                    self.game_versions.data_version,
                )
                .map_err(|e| format!("Táº¡o static data update tháº¥t báº¡i: {e}"))?,
            ]
            .into(),
            maps: vec![
                nro_services::encode_map_update_with(&new_catalog, self.game_versions.map_version)
                    .map_err(|e| format!("Táº¡o static map update tháº¥t báº¡i: {e}"))?,
            ]
            .into(),
            skills: vec![
                nro_services::encode_skill_update_with(
                    &new_catalog,
                    self.game_versions.skill_version,
                )
                .map_err(|e| format!("Táº¡o static skill update tháº¥t báº¡i: {e}"))?,
            ]
            .into(),
            items: nro_services::encode_item_updates_with(
                &new_catalog,
                self.game_versions.item_version,
            )
            .map_err(|e| format!("Táº¡o static item updates tháº¥t báº¡i: {e}"))?
            .into(),
        };

        // 3. Update world worker item templates
        let templates: Vec<_> = new_catalog.items.values().cloned().collect();
        let _ = self
            .world
            .execute(nro_world::WorldCommand::UpdateItemTemplates { templates });

        let items_count = new_catalog.items.len();
        let maps_count = new_catalog.maps.len();
        let npcs_count = new_catalog.npcs.len();
        let skills_count = new_catalog.skills.len();

        // 4. Atomically publish the new catalog and derived caches
        *self.catalog_store.write().expect("catalog lock poisoned") =
            std::sync::Arc::new(new_catalog);
        *self.npc_menus.write().expect("npc_menus lock poisoned") = new_menus;
        *self
            .login_bootstrap
            .write()
            .expect("login_bootstrap lock poisoned") = new_bootstrap;
        *self
            .static_packets
            .write()
            .expect("static_packets lock poisoned") = new_static;
        let revision = self.catalog_revision.fetch_add(1, Ordering::SeqCst) + 1;

        let json = format!(
            r#"{{"success":true,"revision":{},"items":{},"maps":{},"npcs":{},"skills":{}}}"#,
            revision, items_count, maps_count, npcs_count, skills_count
        );
        Ok(("ÄÃ£ táº£i láº¡i catalog thÃ nh cÃ´ng".to_owned(), json))
    }

    pub(crate) fn admin_inspect_star_migration(&self) -> Result<(String, String), String> {
        let sessions = self.sessions.lock().expect("sessions lock poisoned");
        let mut items_above_eight = 0;
        let mut players_affected = 0;

        for state in sessions.values() {
            let SessionState::Active(active) = state else {
                continue;
            };
            let count = active
                .inventory
                .iter()
                .filter(|it| {
                    it.options.iter().any(|opt| {
                        nro_domain::is_equipment_star_option(opt.option_id)
                            && opt.param > nro_domain::MAX_EQUIPMENT_STARS
                    })
                })
                .count();
            if count > 0 {
                players_affected += 1;
                items_above_eight += count;
            }
        }
        let json = format!(
            r#"{{"dry_run":true,"max_stars":{},"items_above_eight":{},"players_affected":{}}}"#,
            nro_domain::MAX_EQUIPMENT_STARS,
            items_above_eight,
            players_affected
        );
        Ok(("ÄÃ£ quÃ©t thá»‘ng kÃª váº­t pháº©m trÃªn 8 sao".to_owned(), json))
    }

    pub(crate) fn admin_apply_star_migration(
        &self,
        fields: &BTreeMap<String, String>,
    ) -> Result<(String, String), String> {
        let policy = fields.get("policy").map_or("clamp", String::as_str);
        let backup_dir = self.data_directory.join(format!(
            "backup_pre_star_migration_{}",
            crate::runtime::unix_time_millis()
        ));
        let _ = std::fs::create_dir_all(&backup_dir);

        let candidates = {
            let sessions = self.sessions.lock().expect("sessions lock poisoned");
            sessions
                .iter()
                .filter_map(|(session_id, state)| {
                    let SessionState::Active(active) = state else {
                        return None;
                    };
                    let needs = active.inventory.iter().any(|it| {
                        it.options.iter().any(|opt| {
                            nro_domain::is_equipment_star_option(opt.option_id)
                                && opt.param > nro_domain::MAX_EQUIPMENT_STARS
                        })
                    });
                    needs.then_some((*session_id, active.id))
                })
                .collect::<Vec<_>>()
        };
        let mut items_clamped = 0;
        let mut players_migrated = 0;

        if policy == "clamp" {
            for (session_id, pid) in candidates {
                let mut clamped_here = 0;
                let result = self.admin_mutate_session_player(session_id, |player| {
                    if player.id != pid {
                        return Err("NgÆ°á»i chÆ¡i trong phiÃªn Ä‘Ã£ thay Ä‘á»•i".to_owned());
                    }
                    for it in &mut player.inventory {
                        for opt in &mut it.options {
                            if nro_domain::is_equipment_star_option(opt.option_id)
                                && opt.param > nro_domain::MAX_EQUIPMENT_STARS
                            {
                                opt.param = nro_domain::MAX_EQUIPMENT_STARS;
                                clamped_here += 1;
                            }
                        }
                    }
                    Ok(AdminPlayerChanges {
                        bag: true,
                        ..AdminPlayerChanges::default()
                    })
                });
                if result.is_ok() && clamped_here > 0 {
                    items_clamped += clamped_here;
                    players_migrated += 1;
                }
            }
        }
        let json = format!(
            r#"{{"applied":true,"policy":"{}","backup_dir":"{}","items_clamped":{},"players_migrated":{}}}"#,
            policy,
            json_escape_runtime(&backup_dir.to_string_lossy()),
            items_clamped,
            players_migrated
        );
        Ok(("ÄÃ£ hoÃ n táº¥t chuyá»ƒn Ä‘á»•i 8 sao an toÃ n".to_owned(), json))
    }
}

pub(crate) fn spawn_admin_control_runtime(
    handler: Arc<RuntimeHandler>,
    data_directory: PathBuf,
    running: Arc<AtomicBool>,
) -> Result<thread::JoinHandle<()>, io::Error> {
    thread::Builder::new()
        .name("nro-admin-control".to_owned())
        .spawn(move || {
            let runtime_directory = data_directory.join("runtime");
            let status_path = runtime_directory.join("status.json");
            let mut next_status_write = Instant::now();
            while running.load(Ordering::Acquire) {
                if let Err(error) = handler.process_admin_runtime_commands(&runtime_directory) {
                    logging::event(
                        Level::Warn,
                        "admin",
                        "runtime_command_poll_failed",
                        &[("error", error.to_string())],
                    );
                }
                handler.flush_pending_admin_items();
                handler.tick_maintenance_countdown();
                let now = Instant::now();
                // Command latency stays at 100 ms, while the dashboard status (polled every
                // two seconds) does not need to rewrite and rescan all sessions that often.
                if now >= next_status_write {
                    let status = handler.admin_runtime_status_json(true);
                    if let Err(error) = write_admin_boss_status(&status_path, &status) {
                        logging::event(
                            Level::Warn,
                            "admin",
                            "runtime_status_write_failed",
                            &[("error", error.to_string())],
                        );
                    }
                    next_status_write = now + ADMIN_RUNTIME_STATUS_INTERVAL;
                }
                thread::sleep(ADMIN_CONTROL_INTERVAL);
            }
            let _ =
                write_admin_boss_status(&status_path, &handler.admin_runtime_status_json(false));
        })
}
