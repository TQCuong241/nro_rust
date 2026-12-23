use crate::{
    AdvertisedAddress, AppConfig, GAME_AUTHOR,
    gift_codes::{GiftCodeClaim, prepare_gift_code_claim},
    live_ops::{LiveOpsStore, LiveShopOfferOverride, StoredAdminReward},
    logging::{self, Level},
    world_bosses::duplicate_legacy_boss_definition,
};
use nro_content::{MenuAction, NpcMenuRegistry};
use nro_data::{GameCatalog, ShopItemOption, ShopOfferTemplate, ShopTemplate};
use nro_domain::{
    AccountId, ActiveSkill, BlackBallBlessing, CRYSTAL_STAR_COUNT_OPTION_ID, CombatStats, Currency,
    EQUIPMENT_STAR_COUNT_OPTION_ID, EconomyError, Gender, InventoryItem, ItemOption, ItemStack,
    ItemTemplateId, LearnedSkill, LegacyItemTimeEffect, MAX_EQUIPMENT_STARS, MabuEggState,
    ManaUseType, MapId, NpcTemplateId, PetStatus, PlayerId, PlayerSnapshot, Position, SkillSpec,
    SkillTemplateId, TechniqueCore, Wallet, ZoneId, cap_equipment_star_options,
};
use nro_network::{NetworkError, SessionContext, SessionHandler, SessionSender, TcpGameServer};
use nro_persistence::{
    AccountRepository, ClanRecord, ClanRepository, ConsignmentRepository, GameRepository,
    MariaDbCliRepository, MariaDbConfig, MongoDbConfig, MongoDbRepository, PersistenceError,
    PlayerRepository,
};
use nro_protocol::{Command, Message};
#[cfg(test)]
use nro_services::encode_pet_detail;
use nro_services::{
    AchievementEntry, BagItemSelection, COMBAT_FLAG_COUNT, ClanMessagePacket, ClientProfile,
    ClientRequest, ConsignmentMarket, EconomyService, EnergyRechargeSession,
    FRAGMENT_LOCK_GEM_COST, FRAGMENT_REROLL_GEM_COST, FRAGMENT_REROLL_GOLD_COST,
    FragmentRerollMode, FragmentSlot, GameVersions, INTRINSIC_MENU_NPC_ID, InputFieldKind,
    IntrinsicError, IntrinsicPayment, ItemTransferError, ItemTransferKind, MAGIC_TREE_NPC_ID,
    MabuHatchError, MagicTreeMenu, MapGeometryCache, PET_FUSION_TYPE, PET_PORATA_FUSION_TYPE,
    PET_PORATA2_FUSION_TYPE, PET_UNFUSION_COOLDOWN_MS, ServiceError, TECHNIQUE_CORE_GOLD_COST,
    TECHNIQUE_CORES, TUTORIAL_NPC_CON_MEO, TargetedMessage, TaskProgressUpdate, TechniqueError,
    TimedItemStateKey, TopEntry, TradeOffer, UnavailableClientFeature, active_timed_item_states,
    advance_join_clan_task, advance_magic_tree_confirm_task, advance_talk_npc_task,
    cancel_magic_tree_upgrade, encode_achievement_list, encode_auto_training_status,
    encode_captions, encode_clear_map, encode_client_ready_with_items, encode_combat_flag_icon,
    encode_combat_flag_menu, encode_combine_fail, encode_combine_info, encode_combine_success,
    encode_companion_presence, encode_currency, encode_data_update_with, encode_effect_template,
    encode_flag_bag, encode_flag_bag_value, encode_fusion_item_time, encode_game_versions_with,
    encode_icon_template, encode_icon_template_hd, encode_image_by_name, encode_image_by_name_hd,
    encode_input_form, encode_intrinsic_info,
    encode_intrinsic_list, encode_item_background_template, encode_item_bag_update,
    encode_item_body_update, encode_item_box_update, encode_item_time, encode_item_updates_with,
    encode_login_bootstrap_with, encode_login_failed, encode_mabu_battle_percent,
    encode_mabu_battle_points, encode_mabu_egg_removed, encode_mabu_egg_status,
    encode_magic_tree_harvest, encode_magic_tree_menu, encode_magic_tree_state, encode_main_task,
    encode_map_info_with_items_and_transport, encode_map_template, encode_map_update_with,
    encode_mob_template, encode_monkey_presence, encode_no_clan, encode_notice, encode_npc_menu,
    encode_ok_notice,
    encode_open_item_box, encode_open_tab_combine, encode_pet_ate_bean,
    encode_pet_follow, encode_pet_information, encode_pet_presence_messages,
    encode_player_appearance, encode_player_ate_bean, encode_player_aura, encode_player_data,
    encode_player_effect, encode_player_hp, encode_player_mp,
    encode_player_presence_with_targeting, encode_player_presence_with_targeting_and_transport,
    encode_player_stats, encode_remove_player_effect, encode_resource_data_retry,
    encode_resource_size, encode_resource_version_with, encode_sell_confirmation,
    encode_server_list, encode_shop, encode_skill_book_result, encode_skill_shortcuts,
    encode_skill_update_with, encode_spaceship_arrival, encode_supported_item_times,
    encode_targeted_world_response, encode_technique_list, encode_top_list, encode_tutorial,
    encode_zone_chat, equipped_pet_follow, equipped_player_effects, equipped_player_parts,
    fast_respawn_magic_tree, fast_upgrade_magic_tree, finish_pet_fusion,
    fragment_affix_description, fragment_slot_name, harvest_magic_tree,
    increase_player_point, intrinsic_gold_cost, intrinsic_name, magic_tree_menu,
    player_appearance_parts, refresh_magic_tree, replace_pet_with_mabu, reroll_intrinsic,
    reroll_technique_fragment, select_technique_core, start_magic_tree_upgrade,
    stream_resource_data_with, technique_bonuses_description, technique_core_description,
    technique_core_name, toggle_fragment_lock, unequip_fragment_item, upgrade_pet_skill_with_gems,
    upgrade_player_skill_with_gems, validate_mabu_hatch_pet,
};
use nro_world::{
    PlayerCombatEffects, TickMetrics, WorldBossAppearType, WorldBossDefinition, WorldBossPhase,
    WorldCommand, WorldCompanion, WorldError, WorldEvent, WorldHandle, WorldMobConfiguration,
    WorldPet, WorldPetSync, WorldPlayer, WorldResponse, ZoneKey, spawn_world,
};
use std::sync::atomic::AtomicU64;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fmt,
    fmt::Write as _,
    io::{self, BufRead},
    path::PathBuf,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_ADMIN_REWARD_RECEIPTS: usize = 128;
const ADMIN_REWARD_RECEIPT_PREFIX: &str = "__AR__";
const ADMIN_REWARD_RECEIPT_LENGTH: usize = 38;
pub mod admin;
pub mod admin_boss_status;
pub mod anti_cheat;
pub mod assets;
pub mod auth;
pub mod bootstrap;
mod boss_radar;
mod calick;
pub mod clan;
mod clan_membership;
mod clan_progression;
pub mod combat;
pub mod consignment;
pub mod energy_recharge;
pub mod error;
pub mod events;
mod noel;
pub mod inventory;
pub mod item_recall;
mod item_time;
pub mod json;
mod mabu_home;
pub mod karin_practice;
mod martial_arts;
mod daily_tasks;
pub mod map;
mod nightly_mabu;
pub mod online;
mod owner_pet_progression;
mod owner_point_recovery;
mod owner_training_armor;
pub mod pet;
mod pet_publication;
mod player_publication;
mod player_update;
mod radar;
mod rebirth;
mod roaming_mabu;
mod session_owner;
mod skill_use_points;
use calick::PendingCalickTransport;
use mabu_home::{MabuHomeCountdown, SpaceshipArrival};
mod boss_hunt_shop;
mod charm_shop;
mod expansion_shop;
mod follow_use;
mod hair_shop;
mod mabu_progress;
mod ordinary_shop;
mod owner_equipment_use;
mod crystal_batch;
mod pet_equipment_use;
mod santa_shop;
mod shop_inventory;
mod shop_session;
mod title_use;
use session_owner::SessionPlayerOwner;
use shop_session::{OpenedShopSnapshot, visible_shop_snapshot};
pub mod social;
pub mod test_game;
pub mod trade_history;
pub mod workers;
pub mod world_events;

#[cfg(test)]
#[cfg(test)]
pub(crate) use admin::parse_admin_item_options;
pub(crate) use admin::{spawn_admin_control_runtime, update_live_ranking_stats};
pub(crate) use admin_boss_status::spawn_admin_boss_status_runtime;
#[cfg(test)]
pub(crate) use assets::MAX_TRACKED_RATE_LIMIT_IPS;
pub(crate) use assets::{
    ASSET_REQUEST_WINDOW, ASSET_REQUESTS_PER_IP, AssetCacheKey, AssetPacketCache,
    AssetRequestLimiter, EffectWireVariant, IpWindowLimiter, ResourceDownloadDecision,
    ResourceDownloadLimiter, SessionRequestGates, StaticPacketCache,
};
pub use bootstrap::{CheckReport, run_check};
pub(crate) use bootstrap::{ServerBootstrap, bootstrap_server, validate_runtime_data_files};
pub(crate) use consignment::consignment_listing_from_record;
pub use error::RuntimeError;
pub(crate) use json::{json_escape_runtime, unix_time_millis, unix_time_nanos};
#[cfg(test)]
pub(crate) use nro_services::{
    GOLD_BAR_TEMPLATE_ID, KRAI_CAPSULE_TEMPLATE_ID, MYSTERIOUS_CAPSULE_TEMPLATE_ID,
    PET_FUSION_DURATION_MS,
};
#[cfg(test)]
pub(crate) use nro_services::{TradeRequest, encode_enemy_wait_closed, task_direction_hint};
#[cfg(test)]
pub(crate) use online::ADMIN_REPLACEMENT_MARKERS;
pub(crate) use online::{AdminOnlineMarker, wait_for_admin_mutation};
pub use workers::AutosaveMetrics;
pub(crate) use workers::{
    AutosaveBatch, join_background_workers, log_world_boss_bootstrap, remember_shutdown_error,
    spawn_autosave_runtime, spawn_content_runtime, spawn_global_chat_runtime,
};
#[allow(clippy::too_many_lines)]
pub fn run_server(config: &AppConfig, run_for: Option<Duration>) -> Result<(), RuntimeError> {
    config.validate()?;
    if !config.persistence.use_mongodb {
        return Err(RuntimeError::RepositoryRequired(
            "Production requires MongoDB; file and ephemeral persistence are disabled",
        ));
    }
    nro_database::storage::configure(&config.mongo_config())?;
    if config.persistence.use_mongodb {
        wait_for_admin_mutation(&config.data_directory)?;
    }
    let _admin_online_marker = AdminOnlineMarker::create(&config.data_directory)?;
    let ServerBootstrap {
        report,
        catalog,
        world,
        boss_report,
        live_ops,
    } = bootstrap_server(config)?;
    validate_runtime_data_files(config, &catalog)?;
    let repository = load_repository(config)?;
    logging::event(
        Level::Info,
        "bootstrap",
        "validated",
        &[
            ("server", config.server_name.clone()),
            ("author", GAME_AUTHOR.to_owned()),
            ("bind", config.bind_addr.to_string()),
            ("advertised", config.advertised_addr.to_string()),
            ("data_files", report.data.files.to_string()),
            ("item_templates", report.catalog.items.to_string()),
            ("skill_levels", report.catalog.skill_levels.to_string()),
            ("map_templates", report.catalog.maps.to_string()),
            ("task_templates", report.catalog.tasks.to_string()),
            ("task_sub_templates", report.catalog.task_subs.to_string()),
            ("world_zones", report.world_zones.to_string()),
            ("world_mobs", report.world_mobs.to_string()),
            (
                "world_boss_definitions",
                report.world_boss_definitions.to_string(),
            ),
            (
                "world_bosses_spawned",
                report.world_bosses_spawned.to_string(),
            ),
            (
                "content_npc_templates",
                report.content.npc_templates.to_string(),
            ),
            ("content_npc_menus", report.content.npc_menus.to_string()),
            ("content_bosses", report.content.bosses.to_string()),
            (
                "content_event_schedules",
                report.content.event_schedules.to_string(),
            ),
            ("static_rows", report.catalog.static_rows.to_string()),
            (
                "extended_typed_groups",
                report.catalog.extended_typed_groups.to_string(),
            ),
            (
                "extended_typed_rows",
                report.catalog.extended_typed_rows.to_string(),
            ),
            (
                "catalog_fnv1a64",
                format!("{:016X}", report.catalog.fnv1a64),
            ),
            ("nosql_storage_active", "true".to_string()),
            ("exp_rate", config.exp_rate.to_string()),
        ],
    );

    let running = Arc::new(AtomicBool::new(true));
    log_world_boss_bootstrap(&boss_report);
    let world_boss_instance_map = boss_report.instance_canonical_map.clone();
    let mut world_worker = spawn_world(
        world,
        Arc::clone(&running),
        config.world_tick,
        config.world_queue_capacity,
    )?;
    let world_handle = world_worker.handle();
    let world_updates = world_worker
        .take_updates()
        .expect("new world worker owns its update receiver");

    let content_thread = spawn_content_runtime(&catalog, config, &running)?;

    let listener_running = Arc::clone(&running);
    let network_config = config.network_config();
    let catalog = Arc::new(catalog);
    let admin_boss_status_thread = spawn_admin_boss_status_runtime(
        world_handle.clone(),
        Arc::clone(&catalog),
        config.data_directory.clone(),
        report.world_boss_definitions,
        Arc::clone(&running),
    )?;
    let handler = Arc::new(RuntimeHandler::from_config_with_repository_and_live_ops(
        config,
        world_handle,
        catalog,
        repository,
        live_ops,
        &config.data_directory.join("runtime"),
    )?);
    handler.register_world_boss_instances(world_boss_instance_map);
    handler.attach_shutdown_signal(Arc::clone(&running));
    let admin_control_thread = spawn_admin_control_runtime(
        Arc::clone(&handler),
        config.data_directory.clone(),
        Arc::clone(&running),
    )?;
    let shutdown_handler = Arc::clone(&handler);
    let global_chat_thread = spawn_global_chat_runtime(Arc::clone(&handler), Arc::clone(&running))?;
    let autosave_thread = spawn_autosave_runtime(
        Arc::clone(&handler),
        Arc::clone(&running),
        config.autosave_interval,
    )?;
    let update_handler = Arc::clone(&handler);
    let world_update_thread = thread::Builder::new()
        .name("nro-world-outbound".to_owned())
        .spawn(move || {
            while let Ok(updates) = world_updates.recv() {
                update_handler.dispatch_world_updates(updates);
            }
        })?;
    let server = TcpGameServer::new_shared(network_config, Arc::clone(&handler));
    handler.attach_network_metrics(server.metrics_handle());
    let listener_thread = thread::Builder::new()
        .name("nro-listener".to_owned())
        .spawn(move || {
            let result = server.run(&listener_running);
            if result.is_err() {
                listener_running.store(false, Ordering::Release);
            }
            result
        })?;

    register_os_shutdown_signal(Arc::clone(&running));
    let shutdown_request = wait_for_shutdown(run_for, running.as_ref(), &shutdown_handler);
    shutdown_handler.begin_shutdown();
    running.store(false, Ordering::Release);
    logging::event(Level::Info, "shutdown", "draining", &[]);

    // Always drain every worker and attempt the final persistence pass. Returning
    // early from any join would skip the only shutdown retry for active players.
    let mut shutdown_error = shutdown_request.err();
    match listener_thread.join() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => remember_shutdown_error(&mut shutdown_error, error.into()),
        Err(_) => {
            remember_shutdown_error(&mut shutdown_error, RuntimeError::WorkerPanic("listener"));
        }
    }
    if admin_boss_status_thread.join().is_err() {
        remember_shutdown_error(
            &mut shutdown_error,
            RuntimeError::WorkerPanic("admin boss status"),
        );
    }
    if admin_control_thread.join().is_err() {
        remember_shutdown_error(
            &mut shutdown_error,
            RuntimeError::WorkerPanic("admin control"),
        );
    }
    match world_worker.join() {
        Ok(metrics) => log_tick_metrics(&metrics),
        Err(error) => remember_shutdown_error(&mut shutdown_error, error.into()),
    }
    if world_update_thread.join().is_err() {
        remember_shutdown_error(
            &mut shutdown_error,
            RuntimeError::WorkerPanic("world outbound"),
        );
    }
    if let Err(error) = join_background_workers(content_thread, global_chat_thread, autosave_thread)
    {
        remember_shutdown_error(&mut shutdown_error, error);
    }
    let final_save = shutdown_handler.shutdown_save_players();
    logging::event(
        if final_save.failed == 0 {
            Level::Info
        } else {
            Level::Error
        },
        "persistence",
        "shutdown_save",
        &[
            ("attempted", final_save.attempted.to_string()),
            ("saved", final_save.saved.to_string()),
            ("failed", final_save.failed.to_string()),
        ],
    );
    if final_save.failed != 0 {
        return Err(RuntimeError::ShutdownSaveFailed {
            attempted: final_save.attempted,
            failed: final_save.failed,
        });
    }
    if let Some(error) = shutdown_error {
        return Err(error);
    }
    logging::event(Level::Info, "shutdown", "complete", &[]);
    let _ = logging::flush();
    Ok(())
}

#[allow(unsafe_code)]
fn register_os_shutdown_signal(running: Arc<AtomicBool>) {
    #[cfg(windows)]
    {
        static RUNNING_FLAG: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
        let _ = RUNNING_FLAG.set(running);

        unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> i32 {
            if let Some(flag) = RUNNING_FLAG.get() {
                flag.store(false, Ordering::Release);
            }
            1
        }

        unsafe extern "system" {
            fn SetConsoleCtrlHandler(
                handler: Option<unsafe extern "system" fn(ctrl_type: u32) -> i32>,
                add: i32,
            ) -> i32;
        }

        let res = unsafe { SetConsoleCtrlHandler(Some(console_ctrl_handler), 1) };
        if res == 0 {
            logging::event(
                Level::Warn,
                "runtime",
                "set_console_ctrl_handler_failed",
                &[],
            );
        }
    }
    #[cfg(unix)]
    {
        static RUNNING_FLAG: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
        let _ = RUNNING_FLAG.set(running);

        extern "C" fn unix_signal_handler(_sig: i32) {
            if let Some(flag) = RUNNING_FLAG.get() {
                flag.store(false, Ordering::Release);
            }
        }

        unsafe extern "C" {
            fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        }

        const SIGINT: i32 = 2;
        const SIGTERM: i32 = 15;
        unsafe {
            signal(SIGINT, unix_signal_handler);
            signal(SIGTERM, unix_signal_handler);
        }
    }
}

fn wait_for_shutdown(
    run_for: Option<Duration>,
    running: &AtomicBool,
    handler: &Arc<RuntimeHandler>,
) -> Result<(), RuntimeError> {
    if let Some(duration) = run_for {
        let deadline = Instant::now() + duration;
        while running.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
        return Ok(());
    }

    logging::event(
        Level::Info,
        "console",
        "ready",
        &[(
            "command",
            "status | reload | maintenance <secs> | cancel | stop".to_owned(),
        )],
    );

    let (sender, receiver) = mpsc::sync_channel(1);
    let console_handler = Arc::clone(handler);
    let _console_thread = thread::Builder::new()
        .name("nro-console".to_owned())
        .spawn(move || {
            for line in io::stdin().lock().lines() {
                match line {
                    Ok(text) => {
                        let trimmed = text.trim();
                        if trimmed.eq_ignore_ascii_case("stop")
                            || trimmed.eq_ignore_ascii_case("exit")
                            || trimmed.eq_ignore_ascii_case("quit")
                        {
                            let _ = sender.send(());
                            break;
                        } else if trimmed.eq_ignore_ascii_case("status") {
                            let m = console_handler.live_metrics();
                            println!(
                                "[STATUS] online={} sessions={} tick_p99={}us queue={} autosave={}/{} net_flood={} net_banned={} anticheat_alerts={} kicks={} mt_countdown={:?}",
                                m.active_players,
                                m.active_sessions,
                                m.world_tick_p99_upper_bound.as_micros(),
                                m.world_queue_depth,
                                m.autosave_saved,
                                m.autosave_failed,
                                m.net_flood_disconnects,
                                m.net_banned_rejects,
                                m.anticheat_alerts,
                                m.anticheat_kicks,
                                m.maintenance_countdown_secs,
                            );
                        } else if trimmed.eq_ignore_ascii_case("reload") {
                            match console_handler.hot_reload_runtime_configs() {
                                Ok((msg, _)) => println!("[RELOAD] {msg}"),
                                Err(err) => eprintln!("[RELOAD ERROR] {err}"),
                            }
                        } else if trimmed.eq_ignore_ascii_case("cancel") {
                            console_handler.cancel_maintenance_countdown();
                            println!("[MAINTENANCE] Đã hủy đếm ngược bảo trì.");
                        } else if let Some(rest) = trimmed
                            .strip_prefix("maintenance ")
                            .or_else(|| trimmed.strip_prefix("mt "))
                        {
                            let mut parts = rest.trim().splitn(2, char::is_whitespace);
                            if let Some(secs) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                                let msg = parts.next().map(str::trim).filter(|s| !s.is_empty());
                                console_handler.start_maintenance_countdown(secs, msg);
                                println!(
                                    "[MAINTENANCE] Bắt đầu đếm ngược bảo trì {secs}s (gõ 'cancel' để hủy)."
                                );
                            } else {
                                println!("[MAINTENANCE] Cú pháp: maintenance <giây> [thông báo]");
                            }
                        }
                    }
                    Err(_) => break, // Stdin EOF: do NOT shut down server
                }
            }
        });

    while running.load(Ordering::Acquire) {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(()) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {}
        }
    }
    Ok(())
}

fn log_tick_metrics(metrics: &TickMetrics) {
    logging::event(
        Level::Info,
        "world",
        "stopped",
        &[
            ("ticks", metrics.ticks.to_string()),
            ("overruns", metrics.overruns.to_string()),
            ("max_tick_us", metrics.maximum_tick.as_micros().to_string()),
            (
                "tick_p95_upper_us",
                metrics
                    .tick_latency
                    .percentile_upper_bound(95)
                    .as_micros()
                    .to_string(),
            ),
            (
                "tick_p99_upper_us",
                metrics
                    .tick_latency
                    .percentile_upper_bound(99)
                    .as_micros()
                    .to_string(),
            ),
            (
                "queue_p99_upper_us",
                metrics
                    .queue_wait
                    .percentile_upper_bound(99)
                    .as_micros()
                    .to_string(),
            ),
            (
                "command_p99_upper_us",
                metrics
                    .command_latency
                    .percentile_upper_bound(99)
                    .as_micros()
                    .to_string(),
            ),
            ("cancelled_commands", metrics.cancelled_commands.to_string()),
            ("rejected_commands", metrics.rejected_commands.to_string()),
            ("commands", metrics.commands.to_string()),
            ("update_batches", metrics.update_batches.to_string()),
            (
                "dropped_update_batches",
                metrics.dropped_update_batches.to_string(),
            ),
            ("max_queue", metrics.maximum_queue_depth.to_string()),
        ],
    );
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ServerLiveMetrics {
    pub world_ticks: u64,
    pub world_tick_overruns: u64,
    pub world_commands: u64,
    pub world_queue_depth: usize,
    pub world_maximum_queue_depth: usize,
    pub world_maximum_tick: Duration,
    pub world_tick_p95_upper_bound: Duration,
    pub world_tick_p99_upper_bound: Duration,
    pub world_queue_p99_upper_bound: Duration,
    pub world_command_p99_upper_bound: Duration,
    pub world_cancelled_commands: u64,
    pub world_rejected_commands: u64,
    pub world_update_batches: u64,
    pub world_dropped_update_batches: u64,
    pub world_coalesced_updates: u64,
    pub world_retried_update_batches: u64,
    pub autosave_runs: u64,
    pub autosave_attempted: u64,
    pub autosave_saved: u64,
    pub autosave_failed: u64,
    pub autosave_maximum_run: Duration,
    pub autosave_snapshot_duration: Duration,
    pub autosave_snapshot_lock_maximum: Duration,
    pub autosave_save_duration: Duration,
    pub autosave_lock_wait_duration: Duration,
    pub active_sessions: usize,
    pub active_players: usize,
    pub pending_dirty_players: usize,
    pub pending_saves_oldest_age_secs: u64,
    pub dropped_logs: u64,
    pub net_flood_disconnects: u64,
    pub net_rate_limit_rejects: u64,
    pub net_banned_rejects: u64,
    pub net_slow_clients_closed: u64,
    pub net_coalesced_batches: u64,
    pub net_outbound_queue_full: u64,
    pub anticheat_alerts: u64,
    pub anticheat_kicks: u64,
    pub anticheat_dropped_moves: u64,
    pub anticheat_dropped_attacks: u64,
    pub anticheat_strict_mode: bool,
    pub maintenance_countdown_secs: Option<u64>,
}

pub(crate) const MAX_PENDING_SAVES: usize = 10_000;

#[derive(Clone, Debug)]
pub(crate) struct PendingSaveEntry {
    pub snapshot: PlayerSnapshot,
    pub attempts: u32,
    pub next_retry_at: Instant,
    #[allow(dead_code)]
    pub enqueued_at: Instant,
}

pub struct RuntimeHandler {
    repository: Option<Arc<GameRepository>>,
    pub(crate) catalog_store: RwLock<Arc<GameCatalog>>,
    pub(crate) catalog_revision: AtomicU64,
    #[cfg(test)]
    shop_test_time_ms: AtomicU64,
    pub(crate) npc_menus: RwLock<Arc<NpcMenuRegistry>>,
    world: WorldHandle,
    server_name: String,
    advertised_addr: AdvertisedAddress,
    data_directory: PathBuf,
    pub(crate) game_versions: GameVersions,
    map_geometries: MapGeometryCache,
    pub(crate) login_bootstrap: RwLock<Vec<Message>>,
    pub(crate) static_packets: RwLock<StaticPacketCache>,
    asset_packets: Mutex<AssetPacketCache>,
    asset_requests: Mutex<AssetRequestLimiter>,
    resource_downloads: Arc<Mutex<ResourceDownloadLimiter>>,
    login_attempts: Mutex<IpWindowLimiter>,
    autosave_metrics: Arc<Mutex<AutosaveMetrics>>,
    enable_combat: bool,
    live_ops: LiveOpsStore,
    managed_boss_ids: Vec<i32>,
    boss_events_enabled: bool,
    mabu_battle_enabled: bool,
    started_at: Instant,
    maintenance: AtomicBool,
    maintenance_message: RwLock<String>,
    shutting_down: AtomicBool,
    request_gate: RwLock<()>,
    session_request_gates: SessionRequestGates,
    persistence_lock: Mutex<()>,
    last_zone_changes: Mutex<HashMap<u64, Instant>>,
    open_npc_menus: Mutex<HashMap<u64, OpenNpcMenu>>,
    pending_inputs: Mutex<HashMap<u64, PendingInput>>,
    global_chat: Mutex<GlobalChatState>,
    consignment: Mutex<ConsignmentMarket>,
    clans: Mutex<HashMap<nro_domain::ClanId, ClanRecord>>,
    clan_config: crate::clan_progression::ClanConfig,
    next_clan_week_check_ms: AtomicU64,
    interactions: Mutex<InteractionRegistry>,
    scheduled: Mutex<ScheduledRuntimeState>,
    last_private_chats: Mutex<HashMap<u64, Instant>>,
    last_pea_uses: Mutex<HashMap<u64, Instant>>,
    last_item_picks: Mutex<HashMap<u64, Instant>>,
    vip_levels: Mutex<HashMap<u64, i32>>,
    active_accounts: Mutex<HashSet<u64>>,
    sessions: Arc<Mutex<SessionRegistry>>,
    pending_saves: Mutex<HashMap<PlayerId, PendingSaveEntry>>,
    client_profiles: Mutex<HashMap<u64, ClientProfile>>,
    outbound: Arc<RwLock<HashMap<u64, SessionSender>>>,
    drop_secret: u64,
    drop_counter: AtomicU64,
    pub(crate) combine_config: Arc<RwLock<crate::combine_config::CombineConfig>>,
    pub(crate) trade_history: crate::runtime::trade_history::TradeHistoryStore,
    pub(crate) noel: noel::Noel,
    pub(crate) events: Arc<RwLock<nro_content::EventScheduler>>,
    pub(crate) test_game: nro_services::test_game::TestGameConfig,
    pub(crate) chill_coin_drop_percent: u8,
    pub(crate) anti_cheat: anti_cheat::AntiCheatTracker,
    network_metrics: RwLock<Option<nro_network::NetworkMetricsHandle>>,
    maintenance_countdown_deadline: RwLock<Option<Instant>>,
    maintenance_last_announced_secs: AtomicU64,
    shutdown_signal: RwLock<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AdminPlayerChanges {
    bag: bool,
    currency: bool,
    stats: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RolledLiveDrop {
    template_id: ItemTemplateId,
    quantity: i32,
    options: Vec<ItemOption>,
    public: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PetActorState {
    pub(crate) identity: nro_world::ActorIdentity,
    pub(crate) retirement: Option<Arc<pet_publication::PetRetirementReceipt>>,
    pub(crate) presence_sequence: u64,
    pub(crate) presence_event_sequence: u64,
    pub(crate) hp_sequence: u64,
    pub(crate) mp_sequence: u64,
    pub(crate) status_sequence: u64,
    pub(crate) zone: Option<ZoneKey>,
}

impl PetActorState {
    fn new(identity: nro_world::ActorIdentity) -> Self {
        Self {
            identity,
            retirement: None,
            presence_sequence: 0,
            presence_event_sequence: 0,
            hp_sequence: 0,
            mp_sequence: 0,
            status_sequence: 0,
            zone: None,
        }
    }

    fn observe_presence(&mut self, actor: &nro_world::PetActorContext) {
        if actor.presence.sequence > self.presence_sequence {
            self.presence_sequence = actor.presence.sequence;
            self.zone = actor.presence.zone;
        }
    }

    fn observe_presence_event(&mut self, actor: &nro_world::PetActorContext) {
        self.observe_presence(actor);
        self.presence_event_sequence = self.presence_event_sequence.max(actor.sequence);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ActivePlayerSession {
    pub(crate) player: Box<PlayerSnapshot>,
    pub(crate) dirty_generation: u64,
    pub(crate) saved_generation: u64,
    pub(crate) hp_combat_version: u64,
    pub(crate) mp_combat_version: u64,
    pub(crate) pet_combat_version: u64,
    pub(crate) pet_fusion_generation: u64,
    pub(crate) pet_actor: Option<PetActorState>,
    pub(crate) player_publication: Box<player_publication::PlayerPublicationState>,
    pub(crate) session_id: u64,
    pub(crate) monkey_form: Option<i16>,
    pub(crate) egg_minion: Option<(i16, i64)>,
    pub(crate) opened_shop: Option<Arc<OpenedShopSnapshot>>,
    pub(crate) energy_recharge_count: u32,
    pub(crate) owner_next_update_at_ms: u64,
    pub(crate) owner_train_armor_sweep_at_ms: u64,
    pub(crate) owner_point_recovery_at_ms: u64,
    pub(crate) owner_stamina_recovery_at_ms: u64,
}

impl ActivePlayerSession {
    fn new(player: Box<PlayerSnapshot>) -> Self {
        let pet_actor = player
            .pet
            .as_ref()
            .map(|_| PetActorState::new(nro_world::ActorIdentity::default()));
        let pet_fusion_generation =
            u64::from(player.pet.as_ref().is_some_and(|pet| pet.fusion_type != 0));
        Self {
            player,
            dirty_generation: 0,
            saved_generation: 0,
            hp_combat_version: 0,
            mp_combat_version: 0,
            pet_combat_version: 0,
            pet_fusion_generation,
            pet_actor,
            player_publication: Box::default(),
            session_id: 0,
            monkey_form: None,
            egg_minion: None,
            opened_shop: None,
            energy_recharge_count: 0,
            owner_next_update_at_ms: u64::MAX,
            owner_train_armor_sweep_at_ms: 0,
            owner_point_recovery_at_ms: 0,
            owner_stamina_recovery_at_ms: 0,
        }
    }

    fn new_dirty(player: Box<PlayerSnapshot>) -> Self {
        let pet_actor = player
            .pet
            .as_ref()
            .map(|_| PetActorState::new(nro_world::ActorIdentity::default()));
        let pet_fusion_generation =
            u64::from(player.pet.as_ref().is_some_and(|pet| pet.fusion_type != 0));
        Self {
            player,
            dirty_generation: 1,
            saved_generation: 0,
            hp_combat_version: 0,
            mp_combat_version: 0,
            pet_combat_version: 0,
            pet_fusion_generation,
            pet_actor,
            player_publication: Box::default(),
            session_id: 0,
            monkey_form: None,
            egg_minion: None,
            opened_shop: None,
            energy_recharge_count: 0,
            owner_next_update_at_ms: u64::MAX,
            owner_train_armor_sweep_at_ms: 0,
            owner_point_recovery_at_ms: 0,
            owner_stamina_recovery_at_ms: 0,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn combat_version(&self) -> u64 {
        self.hp_combat_version.max(self.mp_combat_version)
    }

    fn with_session_id(mut self, session_id: u64) -> Self {
        self.session_id = session_id;
        self
    }

    fn bind_pet_actor(&mut self, identity: nro_world::ActorIdentity, response: &WorldResponse) {
        if self
            .pet_actor
            .as_ref()
            .is_none_or(|actor| actor.identity != identity)
        {
            let retirement =
                pet_publication::PetRetirementReceipt::from_replacement(self, &identity, response)
                    .map(Arc::new);
            let mut actor = PetActorState::new(identity);
            actor.retirement = retirement;
            self.pet_actor = Some(actor);
            self.pet_combat_version = 0;
            self.pet_fusion_generation = self.pet_fusion_generation.wrapping_add(1);
        }
    }

    fn preserve_pet_actor(&self, mut pet: WorldPet) -> WorldPet {
        match self
            .pet_actor
            .as_ref()
            .filter(|_| self.player.pet.is_some())
        {
            Some(actor) => {
                pet.combat_version = pet.combat_version.max(self.pet_combat_version);
                pet.with_actor_identity(actor.identity.clone())
            }
            None => pet,
        }
    }

    fn owns_pet_event(
        &self,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: &nro_world::PetActorContext,
    ) -> bool {
        self.player.id == master_id
            && pet_id == PlayerId(master_id.0.saturating_neg())
            && self.player.pet.is_some()
            && actor.zone == zone
            && actor.session_id == self.session_id
            && actor.sequence != 0
            && actor.presence.sequence <= actor.sequence
            && (actor.presence.sequence != 0 || actor.presence.zone.is_none())
            && self
                .pet_actor
                .as_ref()
                .is_some_and(|owned| owned.identity == actor.identity)
    }

    fn observe_pet_state(&mut self, event: &WorldEvent) -> bool {
        let (WorldEvent::PetStateObserved {
            master_id,
            zone,
            actor,
            hp,
            mp,
            status,
            combat_version,
        }
        | WorldEvent::PetPointsRecovered {
            master_id,
            zone,
            actor,
            hp,
            mp,
            status,
            combat_version,
            ..
        }
        | WorldEvent::PetRevived {
            master_id,
            zone,
            actor,
            hp,
            mp,
            status,
            combat_version,
            ..
        }) = event
        else {
            return false;
        };
        if let WorldEvent::PetPointsRecovered {
            pet_id, session_id, ..
        }
        | WorldEvent::PetRevived {
            pet_id, session_id, ..
        } = event
            && (*session_id != self.session_id || *pet_id != PlayerId(master_id.0.saturating_neg()))
        {
            return false;
        }
        if !self.owns_pet_event(
            *master_id,
            PlayerId(master_id.0.saturating_neg()),
            *zone,
            actor,
        ) {
            return false;
        }
        let owned = self.pet_actor.as_mut().expect("owned pet actor exists");
        owned.observe_presence(actor);
        if actor.sequence <= owned.hp_sequence
            && actor.sequence <= owned.mp_sequence
            && actor.sequence <= owned.status_sequence
        {
            return false;
        }
        let pet = self.player.pet.as_mut().expect("owned pet snapshot exists");
        if actor.sequence > owned.hp_sequence {
            owned.hp_sequence = actor.sequence;
            pet.hp = *hp;
        }
        if actor.sequence > owned.mp_sequence {
            owned.mp_sequence = actor.sequence;
            pet.mp = *mp;
        }
        if actor.sequence > owned.status_sequence {
            owned.status_sequence = actor.sequence;
            pet.status = i8::from(*status);
        }
        self.pet_combat_version = self.pet_combat_version.max(*combat_version);
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
        true
    }

    fn capture_pet_world_response(
        &mut self,
        response: &WorldResponse,
        candidate: &mut PlayerSnapshot,
    ) {
        let mut observed = false;
        for update in &response.updates {
            observed |= self.observe_pet_state(&update.event);
        }
        if observed
            && let (Some(current), Some(next)) = (self.player.pet.as_ref(), candidate.pet.as_mut())
        {
            next.hp = current.hp;
            next.mp = current.mp;
            next.status = current.status;
        }
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
    }

    fn replace_dirty(&mut self, player: PlayerSnapshot) {
        if player.map_id != self.player.map_id || player.zone_id != self.player.zone_id {
            self.player_publication.pet_deliveries.clear();
        }
        if player.pet.is_none() {
            self.pet_actor = None;
            self.pet_combat_version = 0;
        }
        *self.player = player;
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
    }

    fn replace_persisted(&mut self, player: PlayerSnapshot) {
        if player.map_id != self.player.map_id || player.zone_id != self.player.zone_id {
            self.player_publication.pet_deliveries.clear();
        }
        if player.pet.is_none() {
            self.pet_actor = None;
            self.pet_combat_version = 0;
        }
        *self.player = player;
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
        self.saved_generation = self.dirty_generation;
    }

    fn record_autosave(
        &mut self,
        snapshot: &PlayerSnapshot,
        saved_generation: u64,
        next_version: u64,
    ) {
        if self.player.id != snapshot.id || self.player.version != snapshot.version {
            return;
        }
        self.player.version = next_version;
        if self.dirty_generation == saved_generation {
            self.saved_generation = saved_generation;
        }
    }

    fn record_pending_save(&mut self, snapshot: &PlayerSnapshot, next_version: u64) {
        if self.player.id != snapshot.id || self.player.version != snapshot.version {
            return;
        }
        let saved_current_state = self.player.as_ref() == snapshot;
        self.player.version = next_version;
        if saved_current_state {
            self.saved_generation = self.dirty_generation;
        }
    }

    fn is_dirty(&self) -> bool {
        self.dirty_generation != self.saved_generation
    }

    fn refresh_magic_tree_at(&mut self, now_ms: u64) {
        let previous = self.player.magic_tree;
        refresh_magic_tree(&mut self.player.magic_tree, now_ms);
        if self.player.magic_tree != previous {
            self.dirty_generation = self.dirty_generation.wrapping_add(1);
        }
    }

    fn player_mut(&mut self) -> &mut PlayerSnapshot {
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
        &mut self.player
    }
}

impl From<Box<PlayerSnapshot>> for ActivePlayerSession {
    fn from(player: Box<PlayerSnapshot>) -> Self {
        Self::new(player)
    }
}

impl From<PlayerSnapshot> for ActivePlayerSession {
    fn from(player: PlayerSnapshot) -> Self {
        Self::new(Box::new(player))
    }
}

impl std::ops::Deref for ActivePlayerSession {
    type Target = PlayerSnapshot;

    fn deref(&self) -> &Self::Target {
        &self.player
    }
}

impl std::ops::DerefMut for ActivePlayerSession {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
        &mut self.player
    }
}

impl AsRef<PlayerSnapshot> for ActivePlayerSession {
    fn as_ref(&self) -> &PlayerSnapshot {
        &self.player
    }
}

impl AsMut<PlayerSnapshot> for ActivePlayerSession {
    fn as_mut(&mut self) -> &mut PlayerSnapshot {
        self.dirty_generation = self.dirty_generation.wrapping_add(1);
        &mut self.player
    }
}

#[derive(Clone, Debug)]
pub(crate) enum SessionState {
    NeedsCharacter(AccountId),
    Active(ActivePlayerSession),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PendingInput {
    GiftCode,
    TreasureLevel,
    SnakeWayLevel,
    PetRename,
    PlayerRename,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SessionRegistry {
    states: HashMap<u64, SessionState>,
    index_keys: HashMap<u64, SessionIndexKeys>,
    by_account: HashMap<AccountId, HashSet<u64>>,
    by_player: HashMap<PlayerId, u64>,
    by_zone: HashMap<ZoneKey, HashSet<u64>>,
}

#[derive(Clone, Copy, Debug)]
struct SessionIndexKeys {
    account_id: AccountId,
    player: Option<(PlayerId, ZoneKey)>,
}

#[derive(Debug, Default)]
struct InteractionRegistry {
    trades: TradeRegistry,
    clan_messages: ClanMessageRegistry,
    clan_invites: HashMap<(nro_domain::ClanId, PlayerId), Instant>,
}

#[derive(Debug, Default)]
struct TradeRegistry {
    pending_by_inviter: HashMap<PlayerId, PendingTradeInvite>,
    active: HashMap<u64, ActiveTrade>,
    by_player: HashMap<PlayerId, u64>,
    by_session: HashMap<u64, u64>,
    last_invite_at: HashMap<u64, (SessionPlayerOwner, Instant)>,
    next_id: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingTradeInvite {
    recipient: PlayerId,
    owners: [SessionPlayerOwner; 2],
    sent_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TradeParticipant {
    offer: TradeOffer,
    locked: bool,
    accepted: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ActiveTrade {
    players: [PlayerId; 2],
    owners: [SessionPlayerOwner; 2],
    participants: [TradeParticipant; 2],
    started_at: Instant,
    pub(crate) committing: bool,
}

impl ActiveTrade {
    fn owns(&self, owner: &SessionPlayerOwner) -> bool {
        self.owners.contains(owner)
    }

    fn participant_index(&self, player_id: PlayerId) -> Option<usize> {
        self.players
            .iter()
            .position(|candidate| *candidate == player_id)
    }
}

impl TradeRegistry {
    fn prune_pending(&mut self, now: Instant) {
        self.pending_by_inviter.retain(|_, invite| {
            now.saturating_duration_since(invite.sent_at) < TRADE_INVITE_COOLDOWN
        });
        self.last_invite_at.retain(|_, (_, invited_at)| {
            now.saturating_duration_since(*invited_at) < TRADE_INVITE_COOLDOWN
        });
    }

    fn record_cooldown(&mut self, owner: &SessionPlayerOwner, now: Instant) {
        self.last_invite_at
            .insert(owner.session_id, (owner.clone(), now));
    }

    fn cooldown_remaining(&self, owner: &SessionPlayerOwner, now: Instant) -> Duration {
        self.last_invite_at
            .get(&owner.session_id)
            .filter(|(recorded, _)| recorded == owner)
            .map_or(Duration::ZERO, |(_, last)| {
                TRADE_INVITE_COOLDOWN.saturating_sub(now.saturating_duration_since(*last))
            })
    }

    fn create_trade(&mut self, owners: [SessionPlayerOwner; 2], now: Instant) -> u64 {
        let [inviter, recipient] = owners.each_ref().map(|owner| owner.player_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let trade_id = self.next_id;
        self.pending_by_inviter
            .retain(|_, invite| !invite.owners.iter().any(|owner| owners.contains(owner)));
        self.active.insert(
            trade_id,
            ActiveTrade {
                players: [inviter, recipient],
                owners: owners.clone(),
                participants: std::array::from_fn(|_| TradeParticipant::default()),
                started_at: now,
                committing: false,
            },
        );
        self.by_player.insert(inviter, trade_id);
        self.by_player.insert(recipient, trade_id);
        for owner in owners {
            self.by_session.insert(owner.session_id, trade_id);
        }
        trade_id
    }

    fn remove_trade(&mut self, trade_id: u64) -> Option<ActiveTrade> {
        let trade = self.active.remove(&trade_id)?;
        for player_id in trade.players {
            if self.by_player.get(&player_id) == Some(&trade_id) {
                self.by_player.remove(&player_id);
            }
        }
        for owner in &trade.owners {
            if self.by_session.get(&owner.session_id) == Some(&trade_id) {
                self.by_session.remove(&owner.session_id);
            }
        }
        Some(trade)
    }

    fn trade_for_owner(&self, owner: &SessionPlayerOwner) -> Option<u64> {
        let trade_id = *self.by_session.get(&owner.session_id)?;
        self.active.get(&trade_id)?.owns(owner).then_some(trade_id)
    }

    fn remove_for_owner(&mut self, owner: &SessionPlayerOwner) -> Option<ActiveTrade> {
        let trade_id = self.trade_for_owner(owner)?;
        if self
            .active
            .get(&trade_id)
            .is_some_and(|trade| trade.committing)
        {
            return None;
        }
        self.remove_trade(trade_id)
    }

    fn remove_pending_for_owner(&mut self, owner: &SessionPlayerOwner) {
        self.pending_by_inviter
            .retain(|_, invite| !invite.owners.contains(owner));
    }

    fn take_expired(&mut self, now: Instant) -> Vec<ActiveTrade> {
        let expired = self
            .active
            .iter()
            .filter_map(|(trade_id, trade)| {
                (!trade.committing
                    && now.saturating_duration_since(trade.started_at) > TRADE_SESSION_TIMEOUT)
                    .then_some(*trade_id)
            })
            .collect::<Vec<_>>();
        expired
            .into_iter()
            .filter_map(|trade_id| self.remove_trade(trade_id))
            .collect()
    }
}

#[derive(Debug, Default)]
struct ClanMessageRegistry {
    messages: HashMap<nro_domain::ClanId, VecDeque<ClanMessagePacket>>,
    next_ids: HashMap<nro_domain::ClanId, i32>,
}

impl ClanMessageRegistry {
    fn add_pea_request(
        &mut self,
        clan_id: nro_domain::ClanId,
        player_id: PlayerId,
        player_name: String,
        role: u8,
        now_ms: u64,
    ) -> ClanMessagePacket {
        let next_id = self.next_ids.entry(clan_id).or_default();
        let id = *next_id;
        *next_id = next_id.saturating_add(1);
        let message = ClanMessagePacket {
            id,
            message_type: 1,
            player_id,
            player_name,
            role,
            time: i32::try_from(now_ms / 1_000)
                .unwrap_or(i32::MAX)
                .saturating_sub(1_000_000_000),
            receive_donate: 0,
            max_donate: CLAN_PEA_MAX_DONATIONS,
            is_new: 1,
            ..Default::default()
        };
        let messages = self.messages.entry(clan_id).or_default();
        messages.push_front(message.clone());
        messages.truncate(CLAN_MESSAGE_LIMIT);
        message
    }

    fn add_chat_message(
        &mut self,
        clan_id: nro_domain::ClanId,
        player_id: PlayerId,
        player_name: String,
        role: u8,
        text: String,
        now_ms: u64,
    ) -> ClanMessagePacket {
        let next_id = self.next_ids.entry(clan_id).or_default();
        let id = *next_id;
        *next_id = next_id.saturating_add(1);
        let message = ClanMessagePacket {
            id,
            message_type: 0,
            player_id,
            player_name,
            role,
            time: i32::try_from(now_ms / 1_000)
                .unwrap_or(i32::MAX)
                .saturating_sub(1_000_000_000),
            text,
            color: 0,
            ..Default::default()
        };
        let messages = self.messages.entry(clan_id).or_default();
        messages.push_front(message.clone());
        messages.truncate(CLAN_MESSAGE_LIMIT);
        message
    }

    fn messages_for(&self, clan_id: nro_domain::ClanId) -> Vec<ClanMessagePacket> {
        self.messages
            .get(&clan_id)
            .map_or_else(Vec::new, |messages| messages.iter().cloned().collect())
    }

    fn message_mut(
        &mut self,
        clan_id: nro_domain::ClanId,
        message_id: i32,
    ) -> Option<&mut ClanMessagePacket> {
        self.messages
            .get_mut(&clan_id)?
            .iter_mut()
            .find(|message| message.id == message_id)
    }

    fn add_join_request(
        &mut self,
        clan_id: nro_domain::ClanId,
        player_id: PlayerId,
        player_name: String,
        power: i64,
        now_ms: u64,
    ) -> Option<ClanMessagePacket> {
        let messages = self.messages.entry(clan_id).or_default();
        if messages
            .iter()
            .any(|m| m.message_type == 2 && m.player_id == player_id)
        {
            return None;
        }
        let next_id = self.next_ids.entry(clan_id).or_default();
        let id = *next_id;
        *next_id = next_id.saturating_add(1);
        let message = ClanMessagePacket {
            id,
            message_type: 2,
            player_id,
            player_name: format!("{player_name} ({})", nro_services::format_clan_power(power)),
            role: 255,
            time: i32::try_from(now_ms / 1_000)
                .unwrap_or(i32::MAX)
                .saturating_sub(1_000_000_000),
            ..Default::default()
        };
        messages.push_front(message.clone());
        messages.truncate(CLAN_MESSAGE_LIMIT);
        Some(message)
    }

    fn remove_message(
        &mut self,
        clan_id: nro_domain::ClanId,
        message_id: i32,
    ) -> Option<ClanMessagePacket> {
        let messages = self.messages.get_mut(&clan_id)?;
        if let Some(pos) = messages.iter().position(|m| m.id == message_id) {
            return Some(messages.remove(pos).unwrap());
        }
        None
    }

    fn remove_player(&mut self, clan_id: nro_domain::ClanId, player_id: PlayerId) {
        if let Some(messages) = self.messages.get_mut(&clan_id) {
            messages.retain(|message| message.player_id != player_id);
            if messages.is_empty() {
                self.messages.remove(&clan_id);
            }
        }
    }

    fn remove_clan(&mut self, clan_id: nro_domain::ClanId) {
        self.messages.remove(&clan_id);
        self.next_ids.remove(&clan_id);
    }
}

impl SessionRegistry {
    pub(crate) fn active_players(&self) -> Vec<&PlayerSnapshot> {
        self.states
            .values()
            .filter_map(|state| match state {
                SessionState::Active(active) => Some(active.as_ref()),
                SessionState::NeedsCharacter(_) => None,
            })
            .collect()
    }

    fn insert(&mut self, session_id: u64, state: SessionState) -> Option<SessionState> {
        let previous = self.remove(session_id);
        self.index(session_id, &state);
        if let SessionState::Active(player) = &state {
            self.by_player.insert(player.id, session_id);
        }
        self.states.insert(session_id, state);
        previous
    }

    fn remove(&mut self, session_id: u64) -> Option<SessionState> {
        let state = self.states.remove(&session_id)?;
        self.unindex(session_id);
        Some(state)
    }

    pub(crate) fn player_name_exists(&self, name: &str) -> bool {
        self.states.values().any(|state| match state {
            SessionState::Active(player) => player.name.eq_ignore_ascii_case(name),
            SessionState::NeedsCharacter(_) => false,
        })
    }

    fn session_for_player(&self, player_id: PlayerId) -> Option<u64> {
        self.by_player.get(&player_id).copied()
    }

    fn authorizes_pet_retirement(
        &self,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: &nro_world::PetActorContext,
    ) -> bool {
        self.session_for_player(master_id)
            .and_then(|session_id| self.get(&session_id))
            .is_some_and(|state| {
                let SessionState::Active(active) = state else {
                    return false;
                };
                active.player.pet.is_some()
                    && active.session_id == actor.session_id
                    && active.pet_actor.as_ref().is_some_and(|owned| {
                        owned.retirement.as_ref().is_some_and(|receipt| {
                            receipt.is_bound_to(&owned.identity, active.session_id)
                                && receipt.authorizes(master_id, pet_id, zone, actor)
                        })
                    })
            })
    }

    fn authorizes_terminal_pet_departure(
        &self,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: &nro_world::PetActorContext,
    ) -> bool {
        if pet_id != PlayerId(master_id.0.saturating_neg())
            || !actor.departure.as_ref().is_some_and(|authorization| {
                authorization.authorizes(master_id, pet_id, zone, actor)
            })
        {
            return false;
        }
        match self
            .session_for_player(master_id)
            .and_then(|session_id| self.get(&session_id))
        {
            None => true,
            Some(SessionState::Active(active)) => {
                active.session_id == actor.session_id
                    && active.player.pet.is_none()
                    && active.pet_actor.is_none()
            }
            Some(SessionState::NeedsCharacter(_)) => false,
        }
    }

    fn commit_pet_deliveries(
        &mut self,
        session_id: u64,
        deliveries: HashMap<PlayerId, pet_publication::PetDeliveryState>,
    ) {
        let owners = &self.by_player;
        if let Some(SessionState::Active(active)) = self.states.get_mut(&session_id) {
            active
                .player_publication
                .pet_deliveries
                .retain(|master_id, _| owners.contains_key(master_id));
            active.player_publication.pet_deliveries.extend(deliveries);
        }
    }

    fn commit_player_deliveries(
        &mut self,
        session_id: u64,
        deliveries: HashMap<PlayerId, player_publication::PlayerDeliveryState>,
    ) {
        if let Some(SessionState::Active(active)) = self.states.get_mut(&session_id) {
            active
                .player_publication
                .deliveries
                .retain(|_, delivery| delivery.is_live());
            active.player_publication.deliveries.extend(deliveries);
        }
    }

    fn sessions_for_account(&self, account_id: AccountId) -> Vec<u64> {
        self.by_account
            .get(&account_id)
            .map_or_else(Vec::new, |sessions| sessions.iter().copied().collect())
    }

    fn active_sessions_in_zone(
        &self,
        zone: ZoneKey,
    ) -> impl Iterator<Item = (u64, &PlayerSnapshot)> {
        self.by_zone
            .get(&zone)
            .into_iter()
            .flatten()
            .filter_map(|session_id| match self.states.get(session_id) {
                Some(SessionState::Active(player)) => Some((*session_id, player.as_ref())),
                Some(SessionState::NeedsCharacter(_)) | None => None,
            })
    }

    fn zone_populations(&self, map_id: MapId) -> HashMap<ZoneId, usize> {
        self.by_zone
            .iter()
            .filter_map(|(zone, sessions)| {
                (zone.map_id == map_id).then_some((zone.zone_id, sessions.len()))
            })
            .collect()
    }

    fn set_location(
        &mut self,
        session_id: u64,
        map_id: MapId,
        zone_id: ZoneId,
        position: Option<Position>,
    ) -> bool {
        let Some(SessionState::Active(player)) = self.states.get_mut(&session_id) else {
            return false;
        };
        let Some(keys) = self.index_keys.get_mut(&session_id) else {
            return false;
        };
        let Some((_, indexed_zone)) = &mut keys.player else {
            return false;
        };
        let previous_zone = *indexed_zone;
        let next_zone = ZoneKey { map_id, zone_id };
        *indexed_zone = next_zone;
        player.map_id = map_id;
        player.zone_id = zone_id;
        if let Some(position) = position {
            player.position = position;
        }
        if previous_zone != next_zone {
            remove_index_value(&mut self.by_zone, previous_zone, session_id);
            self.by_zone
                .entry(next_zone)
                .or_default()
                .insert(session_id);
        }
        true
    }

    fn reindex(&mut self, session_id: u64) {
        let Some(state) = self.states.remove(&session_id) else {
            return;
        };
        self.unindex(session_id);
        self.index(session_id, &state);
        self.states.insert(session_id, state);
    }

    fn index(&mut self, session_id: u64, state: &SessionState) {
        let keys = match state {
            SessionState::NeedsCharacter(account_id) => SessionIndexKeys {
                account_id: *account_id,
                player: None,
            },
            SessionState::Active(player) => SessionIndexKeys {
                account_id: player.account_id,
                player: Some((
                    player.id,
                    ZoneKey {
                        map_id: player.map_id,
                        zone_id: player.zone_id,
                    },
                )),
            },
        };
        if let Some((player_id, zone)) = keys.player {
            self.by_player.entry(player_id).or_insert(session_id);
            self.by_zone.entry(zone).or_default().insert(session_id);
        }
        self.by_account
            .entry(keys.account_id)
            .or_default()
            .insert(session_id);
        self.index_keys.insert(session_id, keys);
    }

    fn unindex(&mut self, session_id: u64) {
        let Some(keys) = self.index_keys.remove(&session_id) else {
            return;
        };
        if let Some((player_id, zone)) = keys.player {
            if self.by_player.get(&player_id) == Some(&session_id) {
                self.by_player.remove(&player_id);
            }
            remove_index_value(&mut self.by_zone, zone, session_id);
        }
        remove_index_value(&mut self.by_account, keys.account_id, session_id);
    }
}

impl std::ops::Deref for SessionRegistry {
    type Target = HashMap<u64, SessionState>;

    fn deref(&self) -> &Self::Target {
        &self.states
    }
}

impl std::ops::DerefMut for SessionRegistry {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.states
    }
}

fn remove_index_value<K: Eq + std::hash::Hash + Copy>(
    index: &mut HashMap<K, HashSet<u64>>,
    key: K,
    session_id: u64,
) {
    if let Some(values) = index.get_mut(&key) {
        values.remove(&session_id);
        if values.is_empty() {
            index.remove(&key);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct OpenNpcMenu {
    pub(crate) map: MapId,
    pub(crate) npc: NpcTemplateId,
    pub(crate) context: OpenNpcMenuContext,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OpenNpcMenuContext {
    Noel(u8),
    NoelGear { selection: BagItemSelection, id:i16 },
    Registry(u8),
    RebirthConfirmation {
        expected_count: u8,
    },
    MabuEgg(MabuEggMenu),
    MagicTree(MagicTreeMenu),
    UronRoot,
    Intrinsic(IntrinsicMenu),
    BaHatMit(BaHatMitMenu),
    Combine(CombineOperation),
    NoiBanh(NoiBanhMenu),
    Tapion(TapionMenu),
    NgoKhong,
    SantaCheckin,
    SideTaskMenu,
    SideTaskDifficulty,
    MinigameKeoBuaBaoStake,
    MinigameKeoBuaBaoHand {
        stake: i64,
    },
    QuyLaoDoiPhieu,
    Shop(i16),
    Consignment(ConsignmentMenu),
    LeaveClanConfirmation,
    MakeFriend(PlayerId),
    Revenge(PlayerId),
    HomeElder(HomeElderMenu),
    GenderShop(GenderShopNpc),
    StarterElder,
    GoldBar(BagItemSelection),
    AdminEgg {
        slot: usize,
        created_at_ms: u64,
    },
    SuperDivineWaterItem(BagItemSelection),
    DivineSetBox(BagItemSelection),
    ActivationBoxPlanet {
        selection: BagItemSelection,
        box_template_id: i16,
    },
    ActivationBoxSet {
        selection: BagItemSelection,
        box_template_id: i16,
        planet: u8,
    },
    DivineSkhCapsulePlanet(BagItemSelection),
    DivineSkhCapsuleSlot {
        selection: BagItemSelection,
        planet: u8,
    },
    DivineSkhCapsuleSet {
        selection: BagItemSelection,
        planet: u8,
        slot_index: u8,
        page: u8,
    },
    ShenronSummon {
        selection: BagItemSelection,
        star: u8,
    },
    ShenronWishes {
        star: u8,
        page: u8,
    },
    ShenronConfirm {
        star: u8,
        page: u8,
        wish: u8,
    },
    BlackBallMaps,
    BossRadar(boss_radar::BossRadarMenu),
    BlackBallDragon(BlackBallDragonMenu),
    RedRibbonGuard,
    RedRibbonCyclops,
    MartialArts(martial_arts::MartialMenu),
    Treasure,
    Mabu(MabuMenu),
    TestGame(PlayerId, ZoneId),
    Karin(karin_practice::KarinMenu),
    ThuongDe(karin_practice::ThuongDeMenu),
    Kaio(karin_practice::KaioMenu),
    #[allow(dead_code)]
    SantaMenu,
}

/// Operation selected when Ba Hat Mit opens the combine tab.  The client
/// sends the same `-81` item-selection packet for every combine feature, so
/// retaining this small bit of context prevents an Ep Sao request from being
/// mistaken for Pha Le Hoa (the old fallback behavior).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) enum CombineOperation {
    CrystalInsert,
    Crystalize,
    DragonBallCombine,
    TaoDaHematite,
    NangCapSaoPhaLe,
    DanhBongSaoPhaLe,
    CuongHoaLoSaoPhaLe,
    UpgradeItem,
    ChanMenh,
    SkhNormal,
    SkhVip,
    AoHoa,
    AnTrangBi,
    BongTaiUpgrade,
    BongTaiStats,
    NhapDa,
    BookMenu,
    BookCraft,
    BookExchange,
    BookIdentify,
    BookPurify,
    BookUpgrade,
    BookRestore,
    BookDecompose,
    CheTaoTrangBiThienSu,
    Generic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BlackBallDragonMenu {
    Root,
    Blessings,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MabuMenu {
    Entry,
    Battle(MabuBattleMenu),
    Home,
    Descend,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MabuBattleMenu {
    can_remove_magic: bool,
    can_descend: bool,
    can_return_home: bool,
}

/// Which sub-screen is active in the home elder (QuyLaoKame/TruongLaoGuru/VuaVegeta) flow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HomeElderMenu {
    /// The root menu with "Nói chuyện", "Từ chối" etc.
    Base,
    /// The "talk" sub-menu: Nhiệm vụ, Học Kỹ năng, ...
    Talk,
    ConfirmDissolveClan,
}

/// Tracks which gender-restricted shop NPC opened the menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GenderShopNpc {
    /// Bulma — Earth shop (NPC id 7)
    Bulma,
    /// Dende — Namek shop (NPC id 8)
    Dende,
    /// Appule — Saiyan shop (NPC id 9)
    Appule,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum IntrinsicMenu {
    LegacyBase,
    ConfirmGold,
    ConfirmVip,
    Base,
    CoreSelect,
    FragmentSelect,
    FragmentActions {
        slot: FragmentSlot,
    },
    ConfirmFragmentReroll {
        slot: FragmentSlot,
        mode: FragmentRerollMode,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BaHatMitMenu {
    Base,
    PhaLe,
    PhaLeHoaMethod,
    NangCapTrangBi,
    CharmShop,
    BookMenu,
    EventCostumeAwakening,
    StartCombine {
        slot: usize,
    },
    StartCrystalInsert {
        equipment_slot: usize,
        crystal_slot: usize,
    },
    AutoCrystalTarget {
        equipment: (i8, i16),
        material: Option<(i8, i16)>,
        first_star: u8,
        last_star: u8,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NoiBanhMenu {
    Base,
    ChooseRecipe,
    Confirm(NoiBanhRecipe),
    Dismiss,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TapionMenu {
    Base,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NoiBanhRecipe {
    BanhTet,
    BanhChung,
}

impl NoiBanhRecipe {
    const fn requirements(self) -> &'static [(i16, i32)] {
        match self {
            Self::BanhTet => &BANH_TET_REQUIREMENTS,
            Self::BanhChung => &BANH_CHUNG_REQUIREMENTS,
        }
    }

    const fn reward_template_id(self) -> i16 {
        match self {
            Self::BanhTet => 752,
            Self::BanhChung => 753,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::BanhTet => "bánh tét",
            Self::BanhChung => "bánh chưng",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NoiBanhCookError {
    MissingRequirements,
    InventoryFull,
    InvalidState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConsignmentMenu {
    Base,
    Shop,
    ListCurrency {
        slot: i16,
        price: i64,
        quantity: i64,
        item_fingerprint: u64,
    },
    GoldBarBuy {
        listing_id: i16,
        price: i64,
        listed_at_ms: u64,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ShopSale {
    item_name: String,
    quantity: i64,
    unit_price: i64,
    total_price: i64,
}

#[derive(Clone, Debug)]
struct AppliedShopSale {
    player: PlayerSnapshot,
    sale: ShopSale,
    previous_effects: Vec<(i16, i8)>,
    previous_pet_follow: Option<i16>,
    previous_companion: Option<WorldCompanion>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ShopDelivery {
    Item {
        item: InventoryItem,
        stackable: bool,
    },
    ExpandBag {
        max_capacity: usize,
    },
    ExpandBox {
        max_capacity: usize,
    },
    Charm {
        template_id: nro_domain::ItemTemplateId,
        minutes: u64,
    },
    HairStyle {
        head: i16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MabuEggMenu {
    Incubating,
    Ready,
    ConfirmHatch,
    ConfirmDestroy,
}

#[derive(Clone, Copy, Debug)]
struct PendingMabuHatch {
    session: SessionContext,
    egg: MabuEggState,
    pet_gender: i8,
    completes_at: Instant,
}

#[derive(Clone, Copy, Debug)]
struct PendingPetChat {
    session: SessionContext,
    pet_id: PlayerId,
    sends_at: Instant,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingPetFusion {
    session: SessionContext,
    completes_at: Instant,
    generation: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingTimedItemExpiry {
    session: SessionContext,
    state_key: TimedItemStateKey,
    icon_id: i16,
    completes_at: Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CapsuleMapChoice {
    map_id: MapId,
    is_previous: bool,
}

#[derive(Debug, Default)]
struct ScheduledRuntimeState {
    server_notifications: VecDeque<Message>,
    last_server_notification_at: Option<Instant>,
    mabu_hatches: HashMap<u64, PendingMabuHatch>,
    pet_chats: Vec<PendingPetChat>,
    pet_fusions: HashMap<u64, PendingPetFusion>,
    timed_item_expiries: HashMap<(u64, TimedItemStateKey), PendingTimedItemExpiry>,
    last_pet_unfusions: HashMap<u64, Instant>,
    last_flag_changes: HashMap<u64, Instant>,
    pending_time_ring_transports: HashSet<u64>,
    pending_calick_transports: HashMap<u64, PendingCalickTransport>,
    pending_capsule_maps: HashMap<u64, Vec<CapsuleMapChoice>>,
    capsule_return_zones: HashMap<u64, ZoneKey>,
    /// Rewards saved to a player but not yet durably acknowledged in Live Ops.
    delivered_admin_rewards: HashSet<String>,
    shenron: ShenronRuntimeState,
    black_ball: BlackBallRuntimeState,
    clan_instances: ClanInstanceRuntimeState,
    martial_arts: Arc<Mutex<martial_arts::MartialArts>>,
    martial_knockouts: HashSet<(i32, PlayerId)>,
    mabu: MabuRuntimeState,
    nightly_mabu: nightly_mabu::NightlyMabuState,
    roaming_bosses: HashMap<i32, roaming_mabu::RoamingBossState>,
    pub(crate) energy_recharges: HashMap<u64, EnergyRechargeSession>,
    pub(crate) world_boss_instances: HashMap<i32, i32>,
    pub(crate) daily_checkins: HashMap<i64, (u32, u64)>,
    pub(crate) player_sold_items: HashMap<PlayerId, Vec<ItemStack>>,
    pub(crate) active_practices: HashMap<u64, karin_practice::ActivePracticeSession>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct MabuPlayerRuntime {
    owner: SessionPlayerOwner,
    identity: nro_world::ActorIdentity,
    flag: i8,
    points: i32,
    percent: i32,
    home: MabuHomeCountdown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MabuBossRegistration {
    canonical_id: i32,
    zone_id: ZoneId,
}

#[derive(Debug)]
struct MabuZoneRuntime {
    boss_ids: Vec<i32>,
    ready: bool,
}

#[derive(Debug, Default)]
struct MabuRuntimeState {
    players: HashMap<PlayerId, MabuPlayerRuntime>,
    zones: HashMap<ZoneId, MabuZoneRuntime>,
    bosses: HashMap<i32, MabuBossRegistration>,
    next_boss_serial: u32,
    closes_at_ms: Option<u64>,
    hit_consumer: nro_world::ActorIdentity,
    kill_consumer: nro_world::ActorIdentity,
    descend_menus: HashMap<u64, mabu_progress::MabuDescendMenu>,
}

impl MabuRuntimeState {
    fn allocate_boss_id(&mut self) -> i32 {
        self.next_boss_serial = self.next_boss_serial.wrapping_add(1).max(1);
        -3_000_000_i32.saturating_sub(i32::try_from(self.next_boss_serial).unwrap_or(i32::MAX))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ClanInstanceKind {
    RedRibbon,
    Treasure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct InstanceBossRegistration {
    canonical_id: i32,
    clan_id: nro_domain::ClanId,
    zone_id: ZoneId,
    kind: ClanInstanceKind,
}

#[derive(Clone, Debug)]
pub(crate) struct PreparedInstanceBoss {
    runtime_id: i32,
    canonical_id: i32,
    map_id: MapId,
    name: String,
    head: i16,
    body: i16,
    leg: i16,
    attack: i64,
    max_hp: i64,
    position: Position,
}

#[derive(Debug)]
struct RedRibbonInstance {
    zone_id: ZoneId,
    expires_at_ms: u64,
    pickup_expires_at_ms: Option<u64>,
    remaining_mobs: HashSet<(MapId, i16)>,
    alive_bosses: HashSet<i32>,
    boss_ids: Vec<i32>,
    won: bool,
    ready: bool,
}

#[derive(Debug)]
struct TreasureInstance {
    zone_id: ZoneId,
    level: u8,
    opened_at_ms: u64,
    expires_at_ms: u64,
    collapse_started_at_ms: Option<u64>,
    last_notice_at_ms: u64,
    remaining_mobs: HashSet<(MapId, i16)>,
    alive_bosses: HashSet<i32>,
    boss_ids: Vec<i32>,
    ready: bool,
}

#[derive(Debug, Default)]
struct ClanInstanceRuntimeState {
    red_ribbon: HashMap<nro_domain::ClanId, RedRibbonInstance>,
    closing_red_ribbon_zones: HashSet<ZoneId>,
    treasure: HashMap<nro_domain::ClanId, TreasureInstance>,
    bosses: HashMap<i32, InstanceBossRegistration>,
    next_boss_serial: u32,
}

impl ClanInstanceRuntimeState {
    fn allocate_boss_id(&mut self) -> i32 {
        self.next_boss_serial = self.next_boss_serial.wrapping_add(1).max(1);
        -2_000_000_i32.saturating_sub(i32::try_from(self.next_boss_serial).unwrap_or(i32::MAX))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BlackBallHolder {
    session_id: u64,
    player_id: PlayerId,
    clan_id: Option<nro_domain::ClanId>,
    template_id: ItemTemplateId,
    held_since_ms: u64,
    last_notice_ms: u64,
    position: Position,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct BlackBallZoneRuntime {
    holder: Option<BlackBallHolder>,
    last_drop_at_ms: u64,
    finished_day: Option<u64>,
}

#[derive(Debug, Default)]
struct BlackBallRuntimeState {
    zones: HashMap<ZoneKey, BlackBallZoneRuntime>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ActiveShenron {
    session_id: u64,
    player_id: PlayerId,
    star: u8,
    map_id: MapId,
    zone_id: ZoneId,
    expires_at_ms: u64,
}

#[derive(Debug, Default)]
struct ShenronRuntimeState {
    // Character IDs survive reconnects. Session IDs only authorize the current wish.
    active: HashMap<PlayerId, ActiveShenron>,
    cooldown_until: HashMap<PlayerId, u64>,
    next_cleanup_ms: u64,
}

impl ShenronRuntimeState {
    fn reserve(&mut self, summon: ActiveShenron, now_ms: u64) -> Result<(), String> {
        if self.active.contains_key(&summon.player_id) {
            return Err("Bạn đang có một lượt gọi Rồng Thần chưa hoàn tất".to_owned());
        }
        if let Some(&until) = self.cooldown_until.get(&summon.player_id) {
            let seconds = until.saturating_sub(now_ms).div_ceil(1_000);
            if seconds > 0 {
                return Err(format!(
                    "Bạn cần đợi {seconds} giây nữa để gọi lại Rồng Thần"
                ));
            }
            self.cooldown_until.remove(&summon.player_id);
        }
        self.active.insert(summon.player_id, summon);
        Ok(())
    }

    fn depart(&mut self, summon: ActiveShenron, now_ms: u64) -> bool {
        if self.active.get(&summon.player_id) != Some(&summon) {
            return false;
        }
        self.active.remove(&summon.player_id);
        let departed = now_ms.min(summon.expires_at_ms);
        self.cooldown_until.insert(
            summon.player_id,
            departed.saturating_add(SHENRON_RESUMMON_COOLDOWN_MS),
        );
        true
    }

    fn expire(&mut self, now_ms: u64) -> Vec<ActiveShenron> {
        // The scheduler polls frequently. Exact eligibility is checked in reserve.
        if now_ms >= self.next_cleanup_ms {
            self.cooldown_until.retain(|_, until| *until > now_ms);
            self.next_cleanup_ms = now_ms.saturating_add(60_000);
        }
        let expired: Vec<_> = self
            .active
            .values()
            .copied()
            .filter(|summon| summon.expires_at_ms <= now_ms)
            .collect();
        for &summon in &expired {
            self.depart(summon, now_ms);
        }
        expired
    }
}

impl ScheduledRuntimeState {
    fn mabu_hatch_pending(&self, session_id: u64) -> bool {
        self.mabu_hatches.contains_key(&session_id)
    }

    fn take_due(
        &mut self,
        now: Instant,
    ) -> (
        Vec<PendingMabuHatch>,
        Vec<PendingPetChat>,
        Vec<PendingTimedItemExpiry>,
    ) {
        let hatch_sessions = self
            .mabu_hatches
            .iter()
            .filter_map(|(session_id, pending)| {
                (pending.completes_at <= now).then_some(*session_id)
            })
            .collect::<Vec<_>>();
        let hatches = hatch_sessions
            .into_iter()
            .filter_map(|session_id| self.mabu_hatches.remove(&session_id))
            .collect();
        let (pet_chats, waiting) = self
            .pet_chats
            .drain(..)
            .partition(|pending| pending.sends_at <= now);
        self.pet_chats = waiting;
        let timed_item_keys = self
            .timed_item_expiries
            .iter()
            .filter_map(|(key, pending)| {
                (matches!(pending.state_key,TimedItemStateKey::HolyWater|TimedItemStateKey::Noel(_)) && pending.completes_at <= now)
                    .then_some(*key)
            })
            .collect::<Vec<_>>();
        let timed_items = timed_item_keys
            .into_iter()
            .filter_map(|key| self.timed_item_expiries.remove(&key))
            .collect();
        (hatches, pet_chats, timed_items)
    }

    fn remove_session(&mut self, session_id: u64) -> Option<ActiveShenron> {
        self.mabu_hatches.remove(&session_id);
        self.pet_fusions.remove(&session_id);
        self.timed_item_expiries
            .retain(|(pending_session, _), _| *pending_session != session_id);
        self.last_pet_unfusions.remove(&session_id);
        self.last_flag_changes.remove(&session_id);
        self.pending_time_ring_transports.remove(&session_id);
        self.pending_calick_transports.remove(&session_id);
        self.pending_capsule_maps.remove(&session_id);
        self.capsule_return_zones.remove(&session_id);
        self.active_practices.remove(&session_id);
        self.pet_chats
            .retain(|pending| pending.session.id != session_id);
        let summon = self
            .shenron
            .active
            .values()
            .find(|summon| summon.session_id == session_id)
            .copied()?;
        self.shenron.depart(summon, unix_time_millis());
        Some(summon)
    }

    fn fusion_cooldown_remaining(&self, session_id: u64, now: Instant) -> Duration {
        self.last_pet_unfusions
            .get(&session_id)
            .map_or(Duration::ZERO, |last| {
                (PET_UNFUSION_COOLDOWN + Duration::from_millis(1))
                    .saturating_sub(now.saturating_duration_since(*last))
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScheduledMessageKind {
    MabuHatch,
    PetChat,
    PetFusion,
    TimedItem,
}

#[derive(Debug)]
struct ScheduledMessageBatch {
    session: SessionContext,
    kind: ScheduledMessageKind,
    messages: Vec<Message>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ScheduledDispatchMetrics {
    mabu_hatches: u64,
    pet_chats: u64,
    pet_fusions: u64,
    timed_item_expiries: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct QueuedGlobalChat {
    text: String,
    message: Message,
}

#[derive(Clone, Debug)]
struct ActiveGlobalChat {
    text: String,
    expires_at: Instant,
}

#[derive(Debug, Default)]
struct GlobalChatState {
    waiting: VecDeque<QueuedGlobalChat>,
    active: VecDeque<ActiveGlobalChat>,
    last_by_session: HashMap<u64, Instant>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GlobalChatAvailability {
    Available,
    Duplicate,
    Full,
}

impl GlobalChatState {
    fn availability(&mut self, text: &str, now: Instant) -> GlobalChatAvailability {
        self.prune(now);
        if self.waiting.len() >= GLOBAL_CHAT_QUEUE_CAPACITY {
            return GlobalChatAvailability::Full;
        }
        if self.active.iter().any(|chat| chat.text == text) {
            return GlobalChatAvailability::Duplicate;
        }
        GlobalChatAvailability::Available
    }

    fn cooldown_active(&self, session_id: u64, now: Instant) -> bool {
        self.last_by_session
            .get(&session_id)
            .is_some_and(|last| now.saturating_duration_since(*last) < GLOBAL_CHAT_COOLDOWN)
    }

    fn enqueue(&mut self, session_id: u64, chat: QueuedGlobalChat, now: Instant) {
        self.last_by_session.insert(session_id, now);
        self.waiting.push_back(chat);
    }

    fn pop_next(&mut self, now: Instant) -> Option<QueuedGlobalChat> {
        self.prune(now);
        let chat = self.waiting.pop_front()?;
        self.active.push_back(ActiveGlobalChat {
            text: chat.text.clone(),
            expires_at: now + GLOBAL_CHAT_VISIBLE_DURATION,
        });
        Some(chat)
    }

    fn remove_session(&mut self, session_id: u64) {
        self.last_by_session.remove(&session_id);
    }

    fn prune(&mut self, now: Instant) {
        while self
            .active
            .front()
            .is_some_and(|chat| chat.expires_at <= now)
        {
            self.active.pop_front();
        }
    }
}

fn load_repository(config: &AppConfig) -> Result<Option<Arc<GameRepository>>, RuntimeError> {
    if config.persistence.use_mongodb {
        let mongo_config = MongoDbConfig {
            connection_uri: config.mongodb_uri.clone(),
            database_name: config.mongodb_database.clone(),
            use_change_journal: true,
        };
        let mongo_repo = MongoDbRepository::connect(mongo_config)?;
        return Ok(Some(Arc::new(GameRepository::MongoDb(Box::new(
            mongo_repo,
        )))));
    }

    if let Some(database_config) = MariaDbConfig::from_env()? {
        let repository = MariaDbCliRepository::new(database_config);
        repository.ping()?;
        if config.persistence.apply_migrations {
            repository.apply_compatibility_migrations()?;
        }
        return Ok(Some(Arc::new(GameRepository::MariaDb(repository))));
    }

    if config.persistence.allow_ephemeral {
        return Ok(None);
    }
    Err(RuntimeError::RepositoryRequired(
        "Cơ sở dữ liệu lưu trữ là bắt buộc (cần bật use_mongodb hoặc MariaDB). Không thể khởi động server ở chế độ không lưu trữ để tránh mất mát dữ liệu người chơi.",
    ))
}

pub(crate) fn filter_targeted_messages_for_player(
    messages: Vec<TargetedMessage>,
    excluded_player_id: Option<PlayerId>,
) -> Vec<TargetedMessage> {
    let Some(excluded_player_id) = excluded_player_id else {
        return messages;
    };
    messages
        .into_iter()
        .filter_map(|mut targeted| {
            targeted
                .recipients
                .retain(|recipient| *recipient != excluded_player_id);
            (!targeted.recipients.is_empty()).then_some(targeted)
        })
        .collect()
}

impl RuntimeHandler {
    pub(crate) fn next_drop_entropy(&self) -> u64 {
        self.drop_secret
            ^ unix_time_nanos()
            ^ self
                .drop_counter
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    #[cfg(test)]
    fn from_config(
        config: &AppConfig,
        world: WorldHandle,
        catalog: Arc<GameCatalog>,
    ) -> Result<Self, RuntimeError> {
        let repository = load_repository(config)?;
        Self::from_config_with_repository(config, world, catalog, repository)
    }

    pub fn from_config_with_repository(
        config: &AppConfig,
        world: WorldHandle,
        catalog: Arc<GameCatalog>,
        repository: Option<Arc<GameRepository>>,
    ) -> Result<Self, RuntimeError> {
        Self::from_config_with_repository_and_runtime_dir(
            config,
            world,
            catalog,
            repository,
            &config.data_directory.join("runtime"),
        )
    }

    pub fn from_config_with_repository_and_runtime_dir(
        config: &AppConfig,
        world: WorldHandle,
        catalog: Arc<GameCatalog>,
        repository: Option<Arc<GameRepository>>,
        runtime_directory: &std::path::Path,
    ) -> Result<Self, RuntimeError> {
        let live_ops = LiveOpsStore::load(runtime_directory, config.exp_rate)?;
        if let Err(error) = crate::gift_codes::recover_pending_gift_code_claims(
            &config.data_directory,
            repository.as_deref(),
        ) {
            logging::event(
                Level::Error,
                "gift_code",
                "gift_code_recovery_failed",
                &[("error", error.to_string())],
            );
        }
        Self::from_config_with_repository_and_live_ops(
            config,
            world,
            catalog,
            repository,
            live_ops,
            runtime_directory,
        )
    }

    pub fn spawn_autosave(
        self: &Arc<Self>,
        running: Arc<AtomicBool>,
        interval: Duration,
    ) -> Result<Option<thread::JoinHandle<AutosaveMetrics>>, std::io::Error> {
        spawn_autosave_runtime(Arc::clone(self), running, interval)
    }

    #[must_use]
    pub fn catalog(&self) -> Arc<GameCatalog> {
        self.catalog_store
            .read()
            .expect("catalog lock poisoned")
            .clone()
    }

    pub fn clear_zone_change_cooldowns(&self) {
        self.last_zone_changes
            .lock()
            .expect("zone change registry poisoned")
            .clear();
    }

    #[must_use]
    pub fn catalog_revision(&self) -> u64 {
        self.catalog_revision.load(Ordering::SeqCst)
    }

    #[must_use]
    pub(crate) fn npc_menus(&self) -> Arc<NpcMenuRegistry> {
        self.npc_menus
            .read()
            .expect("npc_menus lock poisoned")
            .clone()
    }

    #[must_use]
    pub(crate) fn login_bootstrap(&self) -> Vec<Message> {
        self.login_bootstrap
            .read()
            .expect("login_bootstrap lock poisoned")
            .clone()
    }

    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn static_packets(&self) -> StaticPacketCache {
        self.static_packets
            .read()
            .expect("static_packets lock poisoned")
            .clone()
    }

    #[must_use]
    pub(crate) fn static_data_packets(&self) -> Option<Vec<Message>> {
        let guard = self
            .static_packets
            .read()
            .expect("static_packets lock poisoned");
        if guard.data.is_empty() {
            None
        } else {
            Some(guard.data.to_vec())
        }
    }

    #[must_use]
    pub(crate) fn static_map_packets(&self) -> Option<Vec<Message>> {
        let guard = self
            .static_packets
            .read()
            .expect("static_packets lock poisoned");
        if guard.maps.is_empty() {
            None
        } else {
            Some(guard.maps.to_vec())
        }
    }

    #[must_use]
    pub(crate) fn static_skill_packets(&self) -> Option<Vec<Message>> {
        let guard = self
            .static_packets
            .read()
            .expect("static_packets lock poisoned");
        if guard.skills.is_empty() {
            None
        } else {
            Some(guard.skills.to_vec())
        }
    }

    #[must_use]
    pub(crate) fn static_item_packets(&self) -> Option<Vec<Message>> {
        let guard = self
            .static_packets
            .read()
            .expect("static_packets lock poisoned");
        if guard.items.is_empty() {
            None
        } else {
            Some(guard.items.to_vec())
        }
    }

    #[must_use]
    pub fn autosave_metrics(&self) -> AutosaveMetrics {
        self.autosave_metrics.lock().map(|m| *m).unwrap_or_default()
    }

    #[must_use]
    pub fn world_metrics(&self) -> nro_world::TickMetrics {
        self.world.metrics().unwrap_or_default()
    }

    #[must_use]
    pub fn live_metrics(&self) -> ServerLiveMetrics {
        let (active_sessions, active_players) = {
            let sessions = self.sessions.lock().expect("sessions poisoned");
            let players = sessions
                .values()
                .filter(|s| matches!(s, SessionState::Active(_)))
                .count();
            (sessions.len(), players)
        };
        let (dirty, oldest_age_secs) = self
            .pending_saves
            .lock()
            .map(|p| {
                let count = p.len();
                let oldest = p
                    .values()
                    .map(|e| e.enqueued_at.elapsed().as_secs())
                    .max()
                    .unwrap_or(0);
                (count, oldest)
            })
            .unwrap_or((0, 0));
        let wm = self.world_metrics();
        let am = self.autosave_metrics();
        let nm = self
            .network_metrics
            .read()
            .ok()
            .and_then(|guard| guard.as_ref().map(nro_network::NetworkMetricsHandle::snapshot))
            .unwrap_or_default();
        let ac = self.anti_cheat.snapshot();
        ServerLiveMetrics {
            world_ticks: wm.ticks,
            world_tick_overruns: wm.overruns,
            world_commands: wm.commands,
            world_queue_depth: self.world.queue_depth(),
            world_maximum_queue_depth: wm.maximum_queue_depth,
            world_maximum_tick: wm.maximum_tick,
            world_tick_p95_upper_bound: wm.tick_latency.percentile_upper_bound(95),
            world_tick_p99_upper_bound: wm.tick_latency.percentile_upper_bound(99),
            world_queue_p99_upper_bound: wm.queue_wait.percentile_upper_bound(99),
            world_command_p99_upper_bound: wm.command_latency.percentile_upper_bound(99),
            world_cancelled_commands: wm.cancelled_commands,
            world_rejected_commands: wm.rejected_commands,
            world_update_batches: wm.update_batches,
            world_dropped_update_batches: wm.dropped_update_batches,
            world_coalesced_updates: wm.coalesced_updates,
            world_retried_update_batches: wm.retried_update_batches,
            autosave_runs: am.runs,
            autosave_attempted: am.attempted,
            autosave_saved: am.saved,
            autosave_failed: am.failed,
            autosave_maximum_run: am.maximum_run,
            autosave_snapshot_duration: am.snapshot_duration,
            autosave_snapshot_lock_maximum: am.snapshot_lock_maximum,
            autosave_save_duration: am.save_duration,
            autosave_lock_wait_duration: am.lock_wait_duration,
            active_sessions,
            active_players,
            pending_dirty_players: dirty,
            pending_saves_oldest_age_secs: oldest_age_secs,
            dropped_logs: logging::dropped_logs_count(),
            net_flood_disconnects: nm.flood_disconnect_count,
            net_rate_limit_rejects: nm.rate_limit_reject_count,
            net_banned_rejects: nm.banned_reject_count,
            net_slow_clients_closed: nm.slow_client_closed_count,
            net_coalesced_batches: nm.coalesced_batches_count,
            net_outbound_queue_full: nm.outbound_queue_full_count,
            anticheat_alerts: ac.alerts,
            anticheat_kicks: ac.kicks,
            anticheat_dropped_moves: ac.dropped_moves,
            anticheat_dropped_attacks: ac.dropped_attacks,
            anticheat_strict_mode: ac.strict_mode,
            maintenance_countdown_secs: self.maintenance_countdown_remaining_secs(),
        }
    }

    pub fn attach_shutdown_signal(&self, running: Arc<AtomicBool>) {
        if let Ok(mut guard) = self.shutdown_signal.write() {
            *guard = Some(running);
        }
    }

    pub fn attach_network_metrics(&self, handle: nro_network::NetworkMetricsHandle) {
        if let Ok(mut guard) = self.network_metrics.write() {
            *guard = Some(handle);
        }
    }

    pub(crate) fn broadcast_system_notice(&self, text: &str) {
        let Ok(message) = encode_notice(text) else {
            return;
        };
        let senders: Vec<SessionSender> = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .values()
            .cloned()
            .collect();
        for sender in senders {
            let _ = sender.send(message.clone());
        }
    }

    pub(crate) fn kick_session(&self, session_id: u64, reason: &str) {
        let sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .cloned();
        if let Some(sender) = sender {
            if let Ok(msg) = encode_ok_notice(reason) {
                let _ = sender.send(msg);
            }
            let _ = sender.request_close();
        }
    }

    #[must_use]
    pub fn maintenance_countdown_remaining_secs(&self) -> Option<u64> {
        let deadline = (*self.maintenance_countdown_deadline.read().ok()?)?;
        let now = Instant::now();
        if now >= deadline {
            Some(0)
        } else {
            Some(deadline.saturating_duration_since(now).as_secs().saturating_add(1))
        }
    }

    pub fn start_maintenance_countdown(&self, seconds: u64, message: Option<&str>) {
        let clamped = seconds.clamp(1, 3_600);
        if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
            if let Ok(mut guard) = self.maintenance_message.write() {
                *guard = msg.to_owned();
            }
        }
        self.maintenance.store(true, Ordering::Release);
        if let Ok(mut guard) = self.maintenance_countdown_deadline.write() {
            *guard = Some(Instant::now() + Duration::from_secs(clamped));
        }
        self.maintenance_last_announced_secs
            .store(clamped, Ordering::Release);
        self.broadcast_system_notice(&format!(
            "[BẢO TRÌ] Máy chủ sẽ bảo trì sau {clamped} giây. Vui lòng ngừng giao dịch để bảo toàn vật phẩm!"
        ));
        logging::event(
            Level::Warn,
            "maintenance",
            "countdown_started",
            &[("seconds", clamped.to_string())],
        );
    }

    pub fn cancel_maintenance_countdown(&self) {
        if let Ok(mut guard) = self.maintenance_countdown_deadline.write() {
            *guard = None;
        }
        self.maintenance_last_announced_secs
            .store(u64::MAX, Ordering::Release);
        self.maintenance.store(false, Ordering::Release);
        self.broadcast_system_notice("[THÔNG BÁO] Lịch bảo trì máy chủ đã được hủy.");
        logging::event(Level::Info, "maintenance", "countdown_cancelled", &[]);
    }

    pub(crate) fn tick_maintenance_countdown(&self) {
        let Some(remaining) = self.maintenance_countdown_remaining_secs() else {
            return;
        };
        if remaining == 0 {
            if let Ok(mut guard) = self.maintenance_countdown_deadline.write() {
                *guard = None;
            }
            self.broadcast_system_notice(
                "[BẢO TRÌ] Máy chủ đang lưu dữ liệu và bảo trì. Hẹn gặp lại!",
            );
            logging::event(Level::Warn, "maintenance", "countdown_reached_zero", &[]);
            if let Ok(guard) = self.shutdown_signal.read()
                && let Some(running) = guard.as_ref()
            {
                running.store(false, Ordering::Release);
            }
            return;
        }
        let prev = self.maintenance_last_announced_secs.load(Ordering::Acquire);
        let should_announce = matches!(remaining, 1..=5 | 10 | 15 | 30 | 60 | 120 | 300)
            && remaining < prev;
        if should_announce {
            self.maintenance_last_announced_secs
                .store(remaining, Ordering::Release);
            self.broadcast_system_notice(&format!(
                "[BẢO TRÌ] Máy chủ sẽ bảo trì sau {remaining} giây!"
            ));
        }
    }

    pub fn hot_reload_runtime_configs(&self) -> Result<(String, String), String> {
        let runtime_dir = self.data_directory.join("runtime");
        let fresh_combine = crate::combine_config::CombineConfig::load_from_dir(&runtime_dir);
        if let Ok(mut guard) = self.combine_config.write() {
            *guard = fresh_combine;
        }
        self.admin_reload_catalog()
    }

    fn from_config_with_repository_and_live_ops(
        config: &AppConfig,
        world: WorldHandle,
        catalog: Arc<GameCatalog>,
        repository: Option<Arc<GameRepository>>,
        live_ops: LiveOpsStore,
        runtime_directory: &std::path::Path,
    ) -> Result<Self, RuntimeError> {
        let consignment = repository.as_ref().map_or_else(
            || Ok(ConsignmentMarket::default()),
            |repository| {
                let listings = repository
                    .load_consignment()?
                    .into_iter()
                    .map(consignment_listing_from_record)
                    .collect();
                ConsignmentMarket::from_listings(listings)
                    .map_err(|error| PersistenceError::InvalidData(error.to_string()))
            },
        )?;
        config
            .clan
            .validate_catalog(&catalog)
            .map_err(PersistenceError::InvalidData)?;
        let mut clan_records = repository
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), |repo| repo.load_clans())?;
        validate_clan_memberships(&clan_records)?;
        for clan in &mut clan_records {
            let previous = clan.clone();
            live_ops
                .read()
                .clan_progression
                .restore_clan(&config.clan, clan);
            if *clan != previous
                && let Some(repository) = &repository
            {
                repository.save_clan(clan)?;
            }
        }
        let clan_map: HashMap<nro_domain::ClanId, ClanRecord> =
            clan_records.into_iter().map(|c| (c.id, c)).collect();
        let npc_menus = Arc::new(NpcMenuRegistry::from_catalog(&catalog));
        let login_bootstrap =
            encode_login_bootstrap_with(&catalog, &config.data_directory, config.game_versions)?;
        let static_packets = StaticPacketCache {
            data: vec![encode_data_update_with(
                &config.data_directory,
                config.game_versions.data_version,
            )?]
            .into(),
            maps: vec![encode_map_update_with(
                &catalog,
                config.game_versions.map_version,
            )?]
            .into(),
            skills: vec![encode_skill_update_with(
                &catalog,
                config.game_versions.skill_version,
            )?]
            .into(),
            items: encode_item_updates_with(&catalog, config.game_versions.item_version)?.into(),
        };
        Ok(Self {
            repository,
            managed_boss_ids: crate::world_bosses::configured_world_boss_ids(&catalog, config),
            boss_events_enabled: config.features.content && config.boss_events_enabled,
            mabu_battle_enabled: config.features.content && config.mabu_battle_enabled,
            catalog_store: RwLock::new(catalog),
            catalog_revision: AtomicU64::new(1),
            #[cfg(test)]
            shop_test_time_ms: AtomicU64::new(0),
            npc_menus: RwLock::new(npc_menus),
            world,
            server_name: config.server_name.clone(),
            advertised_addr: config.advertised_addr.clone(),
            data_directory: config.data_directory.clone(),
            game_versions: config.game_versions,
            map_geometries: MapGeometryCache::new(config.data_directory.clone()),
            login_bootstrap: RwLock::new(login_bootstrap),
            static_packets: RwLock::new(static_packets),
            asset_packets: Mutex::new(AssetPacketCache::default()),
            asset_requests: Mutex::new(AssetRequestLimiter::default()),
            resource_downloads: Arc::new(Mutex::new(ResourceDownloadLimiter::default())),
            login_attempts: Mutex::new(IpWindowLimiter::default()),
            autosave_metrics: Arc::new(Mutex::new(AutosaveMetrics::default())),
            enable_combat: config.features.combat,
            live_ops,
            drop_secret: {
                let mut secret = [0u8; 8];
                getrandom::fill(&mut secret).expect("OS CSPRNG is required to seed drop entropy");
                u64::from_le_bytes(secret)
            },
            drop_counter: AtomicU64::new(1),
            started_at: Instant::now(),
            maintenance: AtomicBool::new(false),
            maintenance_message: RwLock::new(
                "Máy chủ đang bảo trì, vui lòng quay lại sau".to_owned(),
            ),
            shutting_down: AtomicBool::new(false),
            request_gate: RwLock::new(()),
            session_request_gates: SessionRequestGates::default(),
            persistence_lock: Mutex::new(()),
            last_zone_changes: Mutex::new(HashMap::new()),
            open_npc_menus: Mutex::new(HashMap::new()),
            pending_inputs: Mutex::new(HashMap::new()),
            global_chat: Mutex::new(GlobalChatState::default()),
            consignment: Mutex::new(consignment),
            clans: Mutex::new(clan_map),
            clan_config: config.clan.clone(),
            next_clan_week_check_ms: AtomicU64::new(0),
            interactions: Mutex::new(InteractionRegistry::default()),
            scheduled: Mutex::new(ScheduledRuntimeState::default()),
            last_private_chats: Mutex::new(HashMap::new()),
            last_pea_uses: Mutex::new(HashMap::new()),
            last_item_picks: Mutex::new(HashMap::new()),
            vip_levels: Mutex::new(HashMap::new()),
            active_accounts: Mutex::new(HashSet::new()),
            sessions: Arc::new(Mutex::new(SessionRegistry::default())),
            pending_saves: Mutex::new(HashMap::new()),
            client_profiles: Mutex::new(HashMap::new()),
            outbound: Arc::new(RwLock::new(HashMap::new())),
            combine_config: Arc::new(RwLock::new(
                crate::combine_config::CombineConfig::load_from_dir(runtime_directory),
            )),
            trade_history: crate::runtime::trade_history::TradeHistoryStore::load_from_dir(
                runtime_directory,
            ),
            noel: noel::Noel::new(runtime_directory),
            events: {
                let mut s = nro_content::EventScheduler::default();
                let _ = s.register_event(nro_content::GameEventDefinition {
                    id: "mabu_12h".to_owned(),
                    name: "Đại chiến Ma Bư 12h".to_owned(),
                    enabled: config.features.content && config.boss_events_enabled,
                    schedule: Some(nro_content::DailySchedule {
                        start_minute: 12 * 60,
                        duration_minutes: 60,
                        utc_offset_minutes: 7 * 60,
                    }),
                    exclusivity_group: None,
                    priority: 10,
                    maps: vec![
                        nro_domain::MapId(114),
                        nro_domain::MapId(115),
                        nro_domain::MapId(117),
                        nro_domain::MapId(118),
                        nro_domain::MapId(120),
                        nro_domain::MapId(128),
                    ],
                    boss_ids: vec![-52, -53, -54, -55],
                    reward_multiplier: 1,
                    description: "Sự kiện Ma Bư 12h hàng ngày".to_owned(),
                });
                let _ = s.register_event(nro_content::GameEventDefinition {
                    id: "black_ball_war".to_owned(),
                    name: "Ngọc Rồng Sao Đen".to_owned(),
                    enabled: true,
                    schedule: Some(nro_content::DailySchedule {
                        start_minute: 20 * 60,
                        duration_minutes: 60,
                        utc_offset_minutes: 7 * 60,
                    }),
                    exclusivity_group: None,
                    priority: 10,
                    maps: vec![
                        nro_domain::MapId(85),
                        nro_domain::MapId(86),
                        nro_domain::MapId(87),
                        nro_domain::MapId(88),
                        nro_domain::MapId(89),
                        nro_domain::MapId(90),
                        nro_domain::MapId(91),
                    ],
                    boss_ids: Vec::new(),
                    reward_multiplier: 1,
                    description: "Chiến trường Ngọc Rồng Sao Đen lúc 20h - 21h".to_owned(),
                });
                Arc::new(RwLock::new(s))
            },
            test_game: config.test_game.clone(),
            chill_coin_drop_percent: config.chill_coin_drop_percent,
            anti_cheat: anti_cheat::AntiCheatTracker::default(),
            network_metrics: RwLock::new(None),
            maintenance_countdown_deadline: RwLock::new(None),
            maintenance_last_announced_secs: AtomicU64::new(u64::MAX),
            shutdown_signal: RwLock::new(None),
        })
    }

    fn autosave_active_players(&self) -> AutosaveBatch {
        let clan_save_failed = !self.flush_clan_mob_progress();
        let Some(repository) = &self.repository else {
            return AutosaveBatch {
                failed: u64::from(clan_save_failed),
                ..AutosaveBatch::default()
            };
        };
        self.sync_pet_fusion_remaining(Instant::now());
        let lock_start = Instant::now();
        let _save_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");
        let lock_wait_duration = lock_start.elapsed();
        let mut batch = save_pending_players(
            repository.as_ref(),
            &self.pending_saves,
            &self.sessions,
            false,
        );
        batch.add(save_active_sessions(repository.as_ref(), &self.sessions));
        batch.lock_wait_duration = lock_wait_duration;
        batch.failed = batch.failed.saturating_add(u64::from(clan_save_failed));
        batch
    }

    pub fn shutdown_save_players(&self) -> AutosaveBatch {
        let clan_save_failed = !self.flush_clan_mob_progress();
        let Some(repository) = &self.repository else {
            return AutosaveBatch {
                failed: u64::from(clan_save_failed),
                ..AutosaveBatch::default()
            };
        };
        self.sync_pet_fusion_remaining(Instant::now());
        let _save_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");
        let mut batch = save_pending_players(
            repository.as_ref(),
            &self.pending_saves,
            &self.sessions,
            true,
        );
        batch.add(save_active_sessions(repository.as_ref(), &self.sessions));
        batch.failed = batch.failed.saturating_add(u64::from(clan_save_failed));
        let remaining_pending = self
            .pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .len();
        if remaining_pending > 0 {
            batch.failed = batch
                .failed
                .saturating_add(u64::try_from(remaining_pending).unwrap_or(u64::MAX));
        }
        if batch.failed == 0 {
            if let Err(error) = repository.compact_players() {
                logging::event(
                    Level::Warn,
                    "persistence",
                    "shutdown_compaction_failed",
                    &[("error", error.to_string())],
                );
            }
        }
        batch
    }

    pub fn compact_players(&self) -> Result<(), PersistenceError> {
        if let Some(repository) = &self.repository {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            repository.compact_players()
        } else {
            Ok(())
        }
    }

    fn retry_pending_player(
        &self,
        repository: &GameRepository,
        player_id: PlayerId,
    ) -> Result<Option<PlayerSnapshot>, PersistenceError> {
        let _save_guard = self
            .persistence_lock
            .lock()
            .expect("persistence lock poisoned");
        let entry = self
            .pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .get(&player_id)
            .cloned();
        let Some(entry) = entry else {
            return Ok(None);
        };
        let mut snapshot = entry.snapshot;
        snapshot.version = repository.save(&snapshot, snapshot.version)?;
        self.pending_saves
            .lock()
            .expect("pending save registry poisoned")
            .remove(&player_id);
        Ok(Some(snapshot))
    }

    pub(crate) fn queue_pending_save(&self, player: &PlayerSnapshot) {
        let mut pending = self
            .pending_saves
            .lock()
            .expect("pending save registry poisoned");
        if pending.len() >= MAX_PENDING_SAVES && !pending.contains_key(&player.id) {
            logging::event(
                Level::Error,
                "persistence",
                "pending_saves_capacity_exceeded",
                &[
                    ("capacity", MAX_PENDING_SAVES.to_string()),
                    ("player_id", player.id.to_string()),
                ],
            );
            return;
        }
        let now = Instant::now();
        let attempts = pending.get(&player.id).map_or(0, |e| e.attempts);
        pending.insert(
            player.id,
            PendingSaveEntry {
                snapshot: player.clone(),
                attempts,
                next_retry_at: now,
                enqueued_at: now,
            },
        );
    }

    fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        let _request_guard = self
            .request_gate
            .write()
            .expect("request gate poisoned during shutdown");
    }

    #[allow(clippy::too_many_lines)]
    fn activate_player(&self, session: SessionContext, mut player: Box<PlayerSnapshot>) -> bool {
        let loaded_player = player.as_ref().clone();
        if let Err(error) = nro_services::merge_good_child_ticket_stacks(&mut player) {
            logging::event(
                Level::Warn,
                "inventory",
                "ticket_stacks_rejected",
                &[("error", error.to_string())],
            );
            return false;
        }
        if let Err(error) =
            nro_services::radar::refresh_radar_templates(&self.catalog(), &mut player)
        {
            logging::event(
                Level::Warn,
                "radar",
                "radar_login_rejected",
                &[("error", error)],
            );
            return false;
        }
        self.repair_unusable_player_skills(session, &mut player);
        if self.reconcile_player_clan_membership(&mut player) {
            logging::event(
                Level::Warn,
                "persistence",
                "player_clan_membership_reconciled",
                &[
                    ("session_id", session.id.to_string()),
                    ("player_id", player.id.to_string()),
                    (
                        "clan_id",
                        player
                            .clan_id
                            .map_or_else(|| "none".to_owned(), |id| id.to_string()),
                    ),
                ],
            );
        }
        // Java checks the clan task from the player update loop. Apply the same
        // idempotent transition before the first client-ready task packet.
        if player.clan_id.is_some()
            && let Err(error) =
                advance_join_clan_task(&self.catalog(), &mut player, unix_time_millis())
        {
            logging::event(
                Level::Warn,
                "task",
                "join_clan_task_progress_rejected",
                &[
                    ("session_id", session.id.to_string()),
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if player.main_task.index == 0
            && let Err(error) = nro_services::advance_power_task(&self.catalog(), &mut player, unix_time_millis())
        {
            logging::event(Level::Warn, "task", "power_task_login_rejected", &[("error", error.to_string())]);
        }
        if let Some(pet) = player.pet.as_mut()
            && matches!(
                pet.fusion_type,
                PET_PORATA_FUSION_TYPE | PET_PORATA2_FUSION_TYPE
            )
        {
            pet.fusion_remaining_ms = 0;
        }
        let fusion_remaining_ms = player
            .pet
            .as_ref()
            .filter(|pet| pet.fusion_type == PET_FUSION_TYPE)
            .map(|pet| pet.fusion_remaining_ms);
        if fusion_remaining_ms == Some(0) {
            if let Err(error) = finish_pet_fusion(&mut player) {
                logging::event(
                    Level::Warn,
                    "pet",
                    "expired_fusion_restore_rejected",
                    &[
                        ("session_id", session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        } else if fusion_remaining_ms.is_some()
            && let Some(pet) = player.pet.as_mut()
        {
            pet.status = i8::from(PetStatus::Fusion);
        }
        let activated_at = Instant::now();
        let activated_at_ms = unix_time_millis();
        player
            .item_time
            .clear_expired_legacy_effects(activated_at_ms);
        player.reset_point_calculation_state();
        player.bind_point_item_types(
            self.catalog()
                .items
                .values()
                .map(|template| (template.id, template.item_type)),
        );
        player.setup_clothes();
        self.apply_player_clan_bonuses(&mut player);
        if let Some(pet) = &mut player.pet {
            pet.setup_clothes();
        }
        player.refresh_derived_vitals_at(activated_at_ms);
        let world_player = self.world_player(&player, session.id);
        let mut world_pet = self.world_pet(&player);
        let world_companion = self.world_companion(&player);
        let fusion_deadline = fusion_remaining_ms
            .filter(|remaining| *remaining > 0)
            .map(|remaining| activated_at + Duration::from_millis(remaining));
        let timed_item_deadlines = active_timed_item_states(&player, activated_at_ms)
            .into_iter()
            .map(|state| PendingTimedItemExpiry {
                session,
                state_key: state.state_key,
                icon_id: state.icon_id,
                completes_at: activated_at + Duration::from_millis(state.remaining_ms),
            })
            .collect::<Vec<_>>();
        let selected_skill = world_player.selected_skill;
        match self.world.execute(WorldCommand::Join {
            player: world_player,
            map_id: player.map_id,
            preferred_zone: Some(player.zone_id),
        }) {
            Ok(response) => {
                if let Some(location) = response.location {
                    player.map_id = location.map_id;
                    player.zone_id = location.zone_id;
                }
                player.selected_skill = selected_skill;
                let player_id = player.id;
                let mut scheduled = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned");
                let mut active = if player.as_ref() == &loaded_player {
                    ActivePlayerSession::new(player).with_session_id(session.id)
                } else {
                    ActivePlayerSession::new_dirty(player).with_session_id(session.id)
                };
                active.bind_player_actor(&response);
                let fusion_generation = active.pet_fusion_generation;
                world_pet = world_pet.map(|pet| active.preserve_pet_actor(pet));
                self.sessions
                    .lock()
                    .expect("session state poisoned")
                    .insert(session.id, SessionState::Active(active));
                if let Some(completes_at) = fusion_deadline {
                    scheduled.pet_fusions.insert(
                        session.id,
                        PendingPetFusion {
                            session,
                            completes_at,
                            generation: fusion_generation,
                        },
                    );
                }
                for pending in timed_item_deadlines {
                    scheduled
                        .timed_item_expiries
                        .insert((session.id, pending.state_key), pending);
                }
                drop(scheduled);
                let active_after_join = self.active_player(session.id);
                if let Some(active) = active_after_join.as_ref() {
                    self.update_player_ranking_snapshot(active);
                }
                if let Some(pet) = world_pet {
                    match self.world.execute(WorldCommand::RegisterPet { pet }) {
                        Ok(pet_response) => self.dispatch_world_response(&pet_response),
                        Err(error) => logging::event(
                            Level::Warn,
                            "pet",
                            "pet_join_failed",
                            &[
                                ("session_id", session.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        ),
                    }
                }
                if let Some(companion) = world_companion {
                    self.register_world_companion_after_join(session, companion);
                }
                logging::event(
                    Level::Info,
                    "world",
                    "player_joined",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", player_id.to_string()),
                        (
                            "map_id",
                            active_after_join.as_ref().map_or_else(
                                || "unknown".to_owned(),
                                |active| active.map_id.to_string(),
                            ),
                        ),
                        (
                            "zone_id",
                            active_after_join.as_ref().map_or_else(
                                || "unknown".to_owned(),
                                |active| active.zone_id.to_string(),
                            ),
                        ),
                        (
                            "position",
                            active_after_join.as_ref().map_or_else(
                                || "unknown".to_owned(),
                                |active| format!("{},{}", active.position.x, active.position.y),
                            ),
                        ),
                        (
                            "version",
                            active_after_join.as_ref().map_or_else(
                                || "unknown".to_owned(),
                                |active| active.version.to_string(),
                            ),
                        ),
                    ],
                );
                true
            }
            Err(error) => {
                logging::event(
                    Level::Error,
                    "world",
                    "join_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("account_id", player.account_id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("player_name", player.name.clone()),
                        ("map_id", player.map_id.to_string()),
                        ("zone_id", player.zone_id.to_string()),
                        (
                            "position",
                            format!("{},{}", player.position.x, player.position.y),
                        ),
                        ("version", player.version.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        }
    }

    fn repair_unusable_player_skills(&self, session: SessionContext, player: &mut PlayerSnapshot) {
        let has_usable_skill = player
            .skills
            .iter()
            .filter(|skill| skill.point > 0)
            .any(|skill| self.active_skill(player, skill.template_id).is_some());
        if has_usable_skill {
            return;
        }

        let template_id = basic_attack_skill_template(player.gender);
        if let Some(skill) = player
            .skills
            .iter_mut()
            .find(|skill| skill.template_id == template_id)
        {
            skill.point = 1;
            skill.last_used_at_ms = 0;
            skill.current_level = 0;
        } else {
            player.skills.push(LearnedSkill {
                template_id,
                point: 1,
                last_used_at_ms: 0,
                current_level: 0,
            });
        }
        player.selected_skill = Some(template_id);
        logging::event(
            Level::Warn,
            "combat",
            "player_skills_repaired",
            &[
                ("session_id", session.id.to_string()),
                ("player_id", player.id.to_string()),
                ("skill_id", template_id.to_string()),
            ],
        );
    }

    fn world_player(&self, player: &PlayerSnapshot, session_id: u64) -> WorldPlayer {
        let mut world_player =
            WorldPlayer::new(player.id, player.position, Self::combat_stats(player));
        world_player.name = player.name.clone();
        world_player.gender = player.gender;
        world_player.session_id = session_id;
        let (head, body, leg) = player_appearance_parts(&self.catalog(), player);
        world_player.original_head = Some(head);
        world_player.original_body = Some(body);
        world_player.original_leg = Some(leg);
        world_player.clan_id = player.clan_id;
        world_player.effects = Self::combat_effects(player, unix_time_millis());
        world_player.stamina = player.stamina;
        world_player.technique = player.combat_technique_bonuses_at(unix_time_millis());
        world_player.technique_core = player.intrinsic.technique.core;
        world_player.activation_sets = player.activation_set_bonuses();
        for learned in player.skills.iter().filter(|skill| skill.point > 0) {
            if let Some(skill) = self.active_skill(player, learned.template_id) {
                world_player.learn_skill(skill);
            }
        }
        world_player.selected_skill = player
            .selected_skill
            .filter(|selected| world_player.skills.contains_key(selected))
            .or_else(|| world_player.skills.keys().copied().min());
        world_player
    }

    fn world_pet(&self, player: &PlayerSnapshot) -> Option<WorldPet> {
        let status = PetStatus::try_from(player.pet.as_ref()?.status).ok()?;
        self.world_pet_with_status(player, status)
    }

    /// Build the cosmetic `NewPet` entity from Java body slot 7.
    fn world_companion(&self, player: &PlayerSnapshot) -> Option<WorldCompanion> {
        let catalog = self.catalog();
        let item = player.equipment.iter().find(|item| item.slot == 7)?;
        let template = catalog.items.get(&item.template_id)?;
        if template.item_type != 21 {
            return None;
        }
        let companion_id = cosmetic_companion_id(player.id);
        WorldCompanion::new(
            companion_id,
            player.id,
            player.position,
            gender_code(player.gender),
            template.head,
            template.body,
            template.leg,
        )
        .ok()
    }

    fn sync_companion_transition(
        &self,
        previous: Option<WorldCompanion>,
        current: Option<WorldCompanion>,
    ) {
        match (previous, current) {
            (None, None) => {}
            (None, Some(companion)) => {
                let response = self.world.execute(WorldCommand::RegisterCompanion {
                    companion: companion.clone(),
                });
                match response {
                    Ok(response) => self.dispatch_world_response(&response),
                    Err(WorldError::AlreadyPresent) => {
                        self.sync_companion_after_register_race(companion);
                    }
                    Err(error) => {
                        Self::log_companion_sync_error("companion_register_failed", &error);
                    }
                }
            }
            (Some(previous), None) => match self.world.execute(WorldCommand::RemoveCompanion {
                master_id: previous.master_id,
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(WorldError::CompanionNotFound(_)) => {}
                Err(error) => Self::log_companion_sync_error("companion_remove_failed", &error),
            },
            (Some(previous), Some(current)) => {
                if previous.head == current.head
                    && previous.body == current.body
                    && previous.leg == current.leg
                {
                    return;
                }
                let response = self.world.execute(WorldCommand::SyncCompanion {
                    companion: current.clone(),
                });
                match response {
                    Ok(response) => self.dispatch_world_response(&response),
                    Err(WorldError::CompanionNotFound(_)) => {
                        self.sync_companion_after_register_race(current);
                    }
                    Err(error) => Self::log_companion_sync_error("companion_sync_failed", &error),
                }
            }
        }
    }

    fn sync_companion_after_register_race(&self, companion: WorldCompanion) {
        match self
            .world
            .execute(WorldCommand::SyncCompanion { companion })
        {
            Ok(response) => self.dispatch_world_response(&response),
            Err(WorldError::CompanionNotFound(_)) => {}
            Err(error) => Self::log_companion_sync_error("companion_race_sync_failed", &error),
        }
    }

    fn register_world_companion_after_join(
        &self,
        session: SessionContext,
        companion: WorldCompanion,
    ) {
        match self
            .world
            .execute(WorldCommand::RegisterCompanion { companion })
        {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => logging::event(
                Level::Warn,
                "companion",
                "companion_join_failed",
                &[
                    ("session_id", session.id.to_string()),
                    ("error", error.to_string()),
                ],
            ),
        }
    }

    fn log_companion_sync_error(event: &'static str, error: &WorldError) {
        logging::event(
            Level::Warn,
            "companion",
            event,
            &[("error", error.to_string())],
        );
    }

    fn world_pet_with_status(
        &self,
        player: &PlayerSnapshot,
        status: PetStatus,
    ) -> Option<WorldPet> {
        self.build_world_pet(player, status, false)
    }

    fn world_pet_for_restore(
        &self,
        player: &PlayerSnapshot,
        status: PetStatus,
    ) -> Option<WorldPet> {
        self.build_world_pet(player, status, true)
    }

    fn build_world_pet(
        &self,
        player: &PlayerSnapshot,
        status: PetStatus,
        allow_dead: bool,
    ) -> Option<WorldPet> {
        Self::build_world_pet_with_catalog(&self.catalog(), player, status, allow_dead)
    }

    fn build_world_pet_with_catalog(
        catalog: &GameCatalog,
        player: &PlayerSnapshot,
        status: PetStatus,
        allow_dead: bool,
    ) -> Option<WorldPet> {
        let pet = player.pet.as_ref()?;
        if !status.is_world_present() || (!allow_dead && pet.hp <= 0) {
            return None;
        }
        let derived = player.pet_derived_stats_at(unix_time_millis())?;
        let combat = CombatStats {
            hp: pet.hp.clamp(0, derived.max_hp),
            max_hp: derived.max_hp,
            mp: pet.mp.clamp(0, derived.max_mp),
            max_mp: derived.max_mp,
            attack: derived.attack,
            defense: derived.defense,
            critical_percent: u8::try_from(derived.critical.clamp(0, 100)).unwrap_or(0),
        };
        let (head, body, leg) = pet_appearance_parts(catalog, pet);
        let skills = pet
            .skills
            .iter()
            .enumerate()
            .map(|(skill_index, learned)| {
                let skill = Self::active_pet_skill_with_catalog(catalog, learned, skill_index)?;
                Some(if nro_domain::is_admin_pet_type(pet.type_pet) && skill_index == 0 {
                    skill.without_resource_cost()
                } else {
                    skill
                })
            })
            .collect();
        let position = Position {
            x: player.position.x.saturating_sub(50),
            y: player.position.y,
        };
        let mut world_pet = WorldPet::new(
            player.id,
            MapId(match player.gender {
                Gender::Earth => 21,
                Gender::Namek => 22,
                Gender::Saiyan => 23,
            }),
            position,
            status,
            WorldPetSync {
                combat,
                name: pet.name.clone(),
                gender: pet.gender,
                head,
                body,
                leg,
                level: pet_caption_level(catalog, pet.power),
                aura: nro_services::pet_aura(pet),
                skills,
                selected_skill: None,
                disciple_charm_active: player
                    .charms
                    .active_at(ItemTemplateId(522), unix_time_millis()),
                wearing_invisibility: nro_domain::equipment_wears_invisibility(&pet.equipment),
                activation_sets: pet.activation_set_bonuses(),
            },
        )
        .ok()?;
        world_pet.equipment_effects = pet_equipment_effects(catalog, pet);
        Some(world_pet)
    }

    pub(crate) fn pet_equipment_effects_for(
        &self,
        pet: &nro_domain::PetSnapshot,
    ) -> nro_world::PetEquipmentEffects {
        pet_equipment_effects(&self.catalog(), pet)
    }

    #[cfg(test)]
    fn active_pet_skill(&self, learned: &LearnedSkill, skill_index: usize) -> Option<ActiveSkill> {
        Self::active_pet_skill_with_catalog(&self.catalog(), learned, skill_index)
    }

    fn active_pet_skill_with_catalog(
        catalog: &GameCatalog,
        learned: &LearnedSkill,
        skill_index: usize,
    ) -> Option<ActiveSkill> {
        if learned.point == 0 {
            return None;
        }
        let (template, level) =
            catalog.skill_level_any_class(learned.template_id, learned.point)?;
        let mana_use_type = ManaUseType::try_from(template.mana_use_type).ok()?;
        let cooldown_ms = if skill_index == 1 {
            1_000
        } else {
            level.cooldown_ms
        };
        Some(ActiveSkill::new(
            SkillSpec {
                template_id: learned.template_id,
                skill_id: level.skill_id,
                skill_type: template.skill_type,
                point: learned.point,
                damage_percent: level.damage,
                mana_use: level.mana_use,
                mana_use_type,
                cooldown_ms,
            },
            (learned.last_used_at_ms > 0).then_some(learned.last_used_at_ms),
        ))
    }

    fn active_skill(
        &self,
        player: &PlayerSnapshot,
        template_id: SkillTemplateId,
    ) -> Option<ActiveSkill> {
        let (skill_index, learned) = player
            .skills
            .iter()
            .enumerate()
            .find(|(_, skill)| skill.template_id == template_id && skill.point > 0)?;
        let _ = skill_index;
        let catalog = self.catalog();
        let (template, level) =
            catalog.skill_level(gender_code(player.gender), template_id, learned.point)?;
        let mana_use_type = ManaUseType::try_from(template.mana_use_type).ok()?;
        Some(ActiveSkill::new(
            SkillSpec {
                template_id,
                skill_id: level.skill_id,
                skill_type: template.skill_type,
                point: learned.point,
                damage_percent: level.damage,
                mana_use: level.mana_use,
                mana_use_type,
                cooldown_ms: level.cooldown_ms,
            },
            (learned.last_used_at_ms > 0).then_some(learned.last_used_at_ms),
        ))
    }

    fn combat_stats(player: &PlayerSnapshot) -> CombatStats {
        let derived = player.derived_stats();
        CombatStats {
            hp: player.hp.min(derived.max_hp),
            max_hp: derived.max_hp,
            mp: player.mp.min(derived.max_mp),
            max_mp: derived.max_mp,
            attack: derived.attack,
            defense: derived.defense,
            critical_percent: u8::try_from(derived.critical.clamp(0, 100)).unwrap_or(0),
        }
    }

    fn combat_effects(player: &PlayerSnapshot, now_ms: u64) -> PlayerCombatEffects {
        let item_time = &player.item_time;
        PlayerCombatEffects::default()
            .with_wearing_invisibility(nro_domain::equipment_wears_invisibility(&player.equipment))
            .with_strength(player.charms.active_at(ItemTemplateId(214), now_ms))
            .with_aura(
                player
                    .charms
                    .active_at(nro_domain::AURA_CHARM_ITEM_ID, now_ms),
            )
            .with_armor(player.charms.active_at(ItemTemplateId(215), now_ms))
            .with_heroic(player.charms.active_at(ItemTemplateId(216), now_ms))
            .with_immortality(player.charms.active_at(ItemTemplateId(217), now_ms))
            .with_endurance(
                player.charms.active_at(ItemTemplateId(218), now_ms)
                    || player.item_time.auto_training_active(now_ms),
            )
            .with_cell_armor(
                item_time.legacy_effect_active(LegacyItemTimeEffect::CellArmor, now_ms),
                item_time.legacy_effect_active(LegacyItemTimeEffect::SuperCellArmor, now_ms),
            )
            .with_commeson(item_time.legacy_effect_active(LegacyItemTimeEffect::Commeson, now_ms))
            .with_mask(item_time.legacy_effect_active(LegacyItemTimeEffect::Mask, now_ms))
            .with_rice_cooker(
                item_time.legacy_effect_active(LegacyItemTimeEffect::RiceCooker, now_ms),
            )
            .with_critical_meal(
                item_time.legacy_effect_active(LegacyItemTimeEffect::Meal2, now_ms)
                    && item_time.legacy_effect_icon(LegacyItemTimeEffect::Meal2) == Some(8_061),
            )
    }

    pub(crate) fn with_active_player<R>(
        &self,
        session_id: u64,
        f: impl FnOnce(&PlayerSnapshot) -> R,
    ) -> Option<R> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get_mut(&session_id) {
            Some(SessionState::Active(player)) => {
                player.refresh_magic_tree_at(unix_time_millis());
                Some(f(player.as_ref()))
            }
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn with_active_player_mut<R>(
        &self,
        session_id: u64,
        f: impl FnOnce(&mut PlayerSnapshot) -> R,
    ) -> Option<R> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get_mut(&session_id) {
            Some(SessionState::Active(player)) => {
                player.refresh_magic_tree_at(unix_time_millis());
                Some(f(player.as_mut()))
            }
            _ => None,
        }
    }

    pub(crate) fn active_player_location(
        &self,
        session_id: u64,
    ) -> Option<(PlayerId, MapId, ZoneId, Position)> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get(&session_id) {
            Some(SessionState::Active(player)) => {
                Some((player.id, player.map_id, player.zone_id, player.position))
            }
            _ => None,
        }
    }

    pub(crate) fn active_player_identity(
        &self,
        session_id: u64,
    ) -> Option<(PlayerId, String, Option<nro_domain::ClanId>)> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get(&session_id) {
            Some(SessionState::Active(player)) => {
                Some((player.id, player.name.clone(), player.clan_id))
            }
            _ => None,
        }
    }

    pub(crate) fn active_player_zone_identity(
        &self,
        session_id: u64,
    ) -> Option<(PlayerId, MapId, ZoneId, Option<nro_domain::ClanId>)> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        match sessions.get(&session_id) {
            Some(SessionState::Active(player)) => {
                Some((player.id, player.map_id, player.zone_id, player.clan_id))
            }
            _ => None,
        }
    }

    pub(crate) fn active_player(&self, session_id: u64) -> Option<Box<PlayerSnapshot>> {
        match self
            .sessions
            .lock()
            .expect("session state poisoned")
            .get_mut(&session_id)
        {
            Some(SessionState::Active(player)) => {
                player.refresh_magic_tree_at(unix_time_millis());
                Some(player.player.clone())
            }
            _ => None,
        }
    }

    fn account_protection_blocks_request(&self, session_id: u64, request: &ClientRequest) -> bool {
        if !is_account_protected_request(request) {
            return false;
        }
        matches!(
            self.sessions
                .lock()
                .expect("session state poisoned")
                .get(&session_id),
            Some(SessionState::Active(player)) if player.account_protection_enabled
        )
    }

    fn ensure_map_52_personal_drop(&self, player: &PlayerSnapshot) -> Option<WorldResponse> {
        const PERSONAL_DROP_MAP: MapId = MapId(52);
        const PERSONAL_DROP_ITEM: i16 = 726;
        if player.map_id != PERSONAL_DROP_MAP
            || player.inventory.len() >= player.inventory_capacity
            || player
                .inventory
                .iter()
                .any(|item| item.template_id.0 == PERSONAL_DROP_ITEM)
        {
            return None;
        }
        let catalog = self.catalog();
        let map = catalog.maps.get(&PERSONAL_DROP_MAP)?;
        let geometry = match self.map_geometries.load(map.id, map.tile_id) {
            Ok(geometry) => geometry,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "content",
                    "personal_drop_geometry_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("map_id", map.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return None;
            }
        };
        let maximum_x = geometry.width_pixels().checked_sub(100)?;
        let seed = unix_time_millis() ^ u64::from_le_bytes(player.id.0.to_le_bytes());
        let position = match geometry.random_ground_position(100, maximum_x, 100, seed) {
            Ok(position) => position,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "content",
                    "personal_drop_position_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("map_id", map.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return None;
            }
        };
        match self.world.execute(WorldCommand::EnsureOwnedMapItem {
            player_id: player.id,
            map_id: PERSONAL_DROP_MAP,
            template_id: nro_domain::ItemTemplateId(PERSONAL_DROP_ITEM),
            quantity: 1,
            position,
            options: vec![
                ItemOption {
                    option_id: 30,
                    param: 0,
                },
                ItemOption {
                    option_id: 93,
                    param: 1,
                },
            ],
        }) {
            Ok(response) if !response.updates.is_empty() => Some(response),
            Ok(_) => None,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "personal_drop_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("map_id", map.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                None
            }
        }
    }

    fn personal_drop_update_messages(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let Some(response) = self.ensure_map_52_personal_drop(player) else {
            return Vec::new();
        };
        match encode_targeted_world_response(&response) {
            Ok(messages) => messages
                .into_iter()
                .filter(|targeted| targeted.recipients.contains(&player.id))
                .map(|targeted| targeted.message)
                .collect(),
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "protocol",
                    "personal_drop_response_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Vec::new()
            }
        }
    }

    fn visible_map_items(&self, player: &PlayerSnapshot) -> Vec<nro_world::MapItem> {
        self.world
            .execute(WorldCommand::ListMapItems {
                player_id: player.id,
            })
            .map_or_else(
                |error| {
                    logging::event(
                        Level::Warn,
                        "world",
                        "map_item_list_failed",
                        &[
                            ("player_id", player.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    Vec::new()
                },
                |response| {
                    response
                        .map_items
                        .into_iter()
                        .filter(|item| java_map_item_visible_to_player(player, item))
                        .collect()
                },
            )
    }

    fn visible_players(&self, player: &PlayerSnapshot) -> Vec<PlayerSnapshot> {
        if nro_domain::is_home_map(player.map_id) {
            return Vec::new();
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        sessions
            .active_sessions_in_zone(ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            })
            .filter_map(|(_, other)| (other.id != player.id).then(|| other.clone()))
            .collect()
    }

    pub(crate) fn visible_player_ids_in_zone(
        &self,
        player_id: PlayerId,
        zone: ZoneKey,
    ) -> Vec<PlayerId> {
        if nro_domain::is_home_map(zone.map_id) {
            return Vec::new();
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        sessions
            .active_sessions_in_zone(zone)
            .filter_map(|(_, other)| (other.id != player_id).then_some(other.id))
            .collect()
    }

    pub(crate) fn player_monkey_form(&self, player_id: PlayerId) -> Option<i16> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let session_id = sessions.session_for_player(player_id)?;
        match sessions.get(&session_id) {
            Some(SessionState::Active(active)) => active.monkey_form,
            _ => None,
        }
    }

    fn visible_player_ids(&self, player: &PlayerSnapshot) -> Vec<PlayerId> {
        self.visible_player_ids_in_zone(
            player.id,
            ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            },
        )
    }

    fn visible_player_senders(&self, player: &PlayerSnapshot) -> Vec<(u64, SessionSender)> {
        if nro_domain::is_home_map(player.map_id) {
            return Vec::new();
        }
        let session_ids = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions
                .active_sessions_in_zone(ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                })
                .filter_map(|(session_id, other)| (other.id != player.id).then_some(session_id))
                .collect::<Vec<_>>()
        };
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        session_ids
            .into_iter()
            .filter_map(|session_id| {
                outbound
                    .get(&session_id)
                    .cloned()
                    .map(|sender| (session_id, sender))
            })
            .collect()
    }

    fn visible_boss_messages(&self, player: &PlayerSnapshot) -> Vec<Message> {
        let response = match self.world.execute(WorldCommand::ListBosses {
            player_id: player.id,
        }) {
            Ok(response) => response,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "list_visible_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Vec::new();
            }
        };
        match encode_targeted_world_response(&response) {
            Ok(messages) => messages
                .into_iter()
                .filter(|targeted| targeted.recipients.contains(&player.id))
                .map(|targeted| targeted.message)
                .collect(),
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "visible_packet_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Vec::new()
            }
        }
    }

    fn world_pk_state(&self, player_id: PlayerId) -> (i8, i8) {
        self.world
            .execute(WorldCommand::InspectPlayerTargeting { player_id })
            .ok()
            .and_then(|response| {
                response
                    .updates
                    .into_iter()
                    .find_map(|update| match update.event {
                        WorldEvent::PlayerPkChanged { pk_type, flag, .. } => Some((pk_type, flag)),
                        _ => None,
                    })
            })
            .unwrap_or((0, 0))
    }

    fn handle_open_combat_flag_menu(&self, session: SessionContext) -> Vec<Message> {
        if self.active_player_id(session.id).is_none() {
            return Self::notice("Bạn cần đăng nhập trước khi chọn cờ");
        }
        vec![encode_combat_flag_menu()]
    }

    fn handle_choose_combat_flag(&self, session: SessionContext, flag: i8) -> Vec<Message> {
        if !(0..COMBAT_FLAG_COUNT).contains(&flag) {
            return Self::notice("Cờ đã chọn không hợp lệ");
        }
        let Some((player_id, map_id, _, _)) = self.active_player_location(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi chọn cờ");
        };
        if combat_flag_change_is_restricted(map_id) {
            return Self::notice("Không được đổi cờ lúc này");
        }

        let now = Instant::now();
        let remaining = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .last_flag_changes
            .get(&session.id)
            .map_or(Duration::ZERO, |last| {
                COMBAT_FLAG_COOLDOWN.saturating_sub(now.saturating_duration_since(*last))
            });
        if flag != 0 && !remaining.is_zero() {
            let seconds = remaining
                .as_secs()
                .saturating_add(u64::from(remaining.subsec_nanos() > 0));
            return Self::notice(&format!("Chỉ được đổi cờ sau {seconds} giây nữa"));
        }

        match self
            .world
            .execute(WorldCommand::UpdatePlayerFlag { player_id, flag })
        {
            Ok(response) => {
                if flag != 0 {
                    self.scheduled
                        .lock()
                        .expect("scheduled runtime state poisoned")
                        .last_flag_changes
                        .insert(session.id, now);
                }
                self.dispatch_world_response(&response);
                Vec::new()
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "combat_flag_change_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("flag", flag.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Không thể đổi cờ lúc này")
            }
        }
    }

    fn session_vip_active(&self, session_id: u64) -> bool {
        self.vip_levels
            .lock()
            .expect("VIP registry poisoned")
            .get(&session_id)
            .is_some_and(|level| *level > 0)
    }

    fn update_session_vip(&self, session_id: u64, level: Option<i32>) {
        let mut levels = self.vip_levels.lock().expect("VIP registry poisoned");
        if let Some(level) = level {
            levels.insert(session_id, level);
        } else {
            levels.remove(&session_id);
        }
    }

    fn session_account_active(&self, session_id: u64) -> bool {
        self.active_accounts
            .lock()
            .expect("account activation registry poisoned")
            .contains(&session_id)
    }

    pub(crate) fn update_session_account_active(&self, session_id: u64, active: bool) {
        let mut accounts = self
            .active_accounts
            .lock()
            .expect("account activation registry poisoned");
        if active {
            accounts.insert(session_id);
        } else {
            accounts.remove(&session_id);
        }
    }

    fn append_visible_players(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        responses: &mut Vec<Message>,
    ) {
        let client_version = self.client_version(session.id);
        for other in self.visible_players(player) {
            let (pk_type, flag) = self.world_pk_state(other.id);
            match encode_player_presence_with_targeting(
                &self.catalog(),
                &other,
                client_version,
                pk_type,
                flag,
            ) {
                Ok(message) => {
                    responses.push(message);
                    if flag > 0
                        && let Ok(message) = encode_combat_flag_icon(flag)
                    {
                        responses.push(message);
                    }
                    if let Some(mut pet) = self.world_pet(&other) {
                        pet.targeting.pk_type = pk_type;
                        pet.targeting.flag = flag;
                        if let Ok(messages) = encode_pet_presence_messages(&pet) {
                            responses.extend(messages);
                        }
                    }
                    if let Some(companion) = self.world_companion(&other)
                        && let Ok(message) = encode_companion_presence(&companion)
                    {
                        responses.push(message);
                    }
                    if let Some(small_id) = equipped_pet_follow(&self.catalog(), &other) {
                        responses.push(encode_pet_follow(other.id, Some(small_id)));
                    }
                    if let Some(head) = self.player_monkey_form(other.id) {
                        responses.push(encode_monkey_presence(other.id, head));
                    }
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "protocol",
                    "player_presence_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", other.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        responses.extend(self.visible_boss_messages(player));
    }

    fn append_zone_player_effects(&self, player: &PlayerSnapshot, responses: &mut Vec<Message>) {
        if let Ok(response) = self.world.execute(WorldCommand::ListPlayerSkillEffects {
            player_id: player.id,
        }) && let Ok(messages) = encode_targeted_world_response(&response)
        {
            responses.extend(
                messages
                    .into_iter()
                    .filter(|targeted| targeted.recipients.contains(&player.id))
                    .map(|targeted| targeted.message),
            );
        }
        for other in self.visible_players(player) {
            responses.extend(
                equipped_player_effects(&self.catalog(), &other)
                    .into_iter()
                    .map(|(effect_id, layer)| encode_player_effect(other.id, effect_id, layer)),
            );
        }
        responses.extend(
            equipped_player_effects(&self.catalog(), player)
                .into_iter()
                .map(|(effect_id, layer)| encode_player_effect(player.id, effect_id, layer)),
        );
    }

    fn broadcast_player_presence(&self, session: SessionContext, player: &PlayerSnapshot) {
        self.broadcast_player_presence_with_transport(session, player, 0);
    }

    fn broadcast_player_presence_with_transport(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        spaceship_model: i8,
    ) {
        if nro_domain::is_home_map(player.map_id) {
            return;
        }
        let (pk_type, flag) = self.world_pk_state(player.id);
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(actor) =
            player_publication::player_initializer_context(&sessions, session.id, player)
        else {
            return;
        };
        let authorization = actor
            .publication
            .as_ref()
            .expect("authorized player initializer exists");
        let recipients = sessions
            .active_sessions_in_zone(actor.zone)
            .filter_map(|(recipient_session, other)| {
                (other.id != player.id).then_some(recipient_session)
            })
            .collect::<Vec<_>>();
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        let senders = recipients
            .into_iter()
            .filter_map(|recipient_session| {
                outbound
                    .get(&recipient_session)
                    .cloned()
                    .map(|sender| (recipient_session, sender))
            })
            .collect::<Vec<_>>();
        for (recipient_session, sender) in senders {
            let Some(SessionState::Active(recipient)) = sessions.get(&recipient_session) else {
                continue;
            };
            let Some(recipient_actor) = recipient.player_publication.actor.as_ref() else {
                continue;
            };
            let Some(recipient_authorization) = recipient_actor.publication.as_ref() else {
                continue;
            };
            if !recipient_authorization.authorizes(
                recipient.id,
                recipient_actor.zone,
                recipient_actor,
            ) {
                continue;
            }
            let guards = [authorization.clone(), recipient_authorization.clone()];
            let Some(delivery) = player_publication::next_player_delivery(
                recipient.player_publication.deliveries.get(&player.id),
                &actor,
                true,
            ) else {
                continue;
            };
            let message = match encode_player_presence_with_targeting_and_transport(
                &self.catalog(),
                player,
                self.client_version(recipient_session),
                pk_type,
                flag,
                spaceship_model,
            ) {
                Ok(message) => message,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "protocol",
                        "player_presence_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("recipient_session_id", recipient_session.to_string()),
                            ("player_id", player.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    continue;
                }
            };
            let mut messages = vec![message];
            if flag > 0
                && let Ok(message) = encode_combat_flag_icon(flag)
            {
                messages.push(message);
            }
            if let Some(mut pet) = self.world_pet(player) {
                pet.targeting.pk_type = pk_type;
                pet.targeting.flag = flag;
                if let Ok(pet_messages) = encode_pet_presence_messages(&pet) {
                    messages.extend(pet_messages);
                }
            }
            if let Some(companion) = self.world_companion(player)
                && let Ok(message) = encode_companion_presence(&companion)
            {
                messages.push(message);
            }
            let Some(result) = player_publication::publish_player_batch(&guards, || {
                sender.send_all_reliable(messages)
            }) else {
                continue;
            };
            match result {
                Ok(()) => sessions.commit_player_deliveries(
                    recipient_session,
                    HashMap::from([(player.id, delivery)]),
                ),
                Err(error) => logging::event(
                    Level::Warn,
                    "network",
                    "presence_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
    }

    fn broadcast_player_ate_bean(&self, player: &PlayerSnapshot) {
        self.broadcast_bean_effect(player, &encode_player_ate_bean(player), player.id);
    }

    fn broadcast_pet_ate_bean(&self, player: &PlayerSnapshot) {
        let Some(pet) = player.pet.as_ref() else {
            return;
        };
        self.broadcast_bean_effect(
            player,
            &encode_pet_ate_bean(player.id, pet),
            PlayerId(player.id.0.saturating_neg()),
        );
    }

    fn broadcast_bean_effect(
        &self,
        player: &PlayerSnapshot,
        message: &Message,
        entity_id: PlayerId,
    ) {
        let senders = self.visible_player_senders(player);
        if senders.is_empty() {
            return;
        }
        for (recipient_session, sender) in senders {
            if let Err(error) = sender.send(message.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "bean_effect_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", entity_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn broadcast_player_flag_bag(&self, player: &PlayerSnapshot, client_version: u16) {
        let senders = self.visible_player_senders(player);
        if senders.is_empty() {
            return;
        }
        let message = encode_flag_bag(&self.catalog(), player, client_version);
        for (recipient_session, sender) in senders {
            if let Err(error) = sender.send(message.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "flag_bag_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn broadcast_pet_follow_state(&self, player: &PlayerSnapshot, small_id: Option<i16>) {
        let senders = self.visible_player_senders(player);
        if senders.is_empty() {
            return;
        }
        let message = encode_pet_follow(player.id, small_id);
        for (recipient_session, sender) in senders {
            if let Err(error) = sender.send(message.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "pet_follow_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn broadcast_player_appearance(&self, player: &PlayerSnapshot) {
        let senders = self.visible_player_senders(player);
        if senders.is_empty() {
            return;
        }
        let catalog = self.catalog();
        let mut messages = vec![encode_player_aura(&catalog, player)];
        if catalog
            .maps
            .get(&player.map_id)
            .is_none_or(|map| map.map_type != 1)
        {
            messages.push(encode_player_appearance(&catalog, player));
        }
        for (recipient_session, sender) in senders {
            if let Err(error) = sender.send_all(messages.clone()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "appearance_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn broadcast_player_effect_messages(&self, player: &PlayerSnapshot, messages: &[Message]) {
        if messages.is_empty() {
            return;
        }
        for (recipient_session, sender) in self.visible_player_senders(player) {
            if let Err(error) = sender.send_all_reliable(messages.to_vec()) {
                logging::event(
                    Level::Warn,
                    "network",
                    "player_effect_broadcast_rejected",
                    &[
                        ("session_id", recipient_session.to_string()),
                        ("player_id", player.id.to_string()),
                        ("messages", messages.len().to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }

    fn map_arrival_messages(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        self.map_arrival_messages_with_transport(session, player, 0)
    }

    fn append_own_pet_presence(&self, player: &PlayerSnapshot, responses: &mut Vec<Message>) {
        let (pk_type, flag) = self.world_pk_state(player.id);
        if let Some(mut pet) = self.world_pet(player) {
            pet.targeting.pk_type = pk_type;
            pet.targeting.flag = flag;
            if let Ok(messages) = encode_pet_presence_messages(&pet) {
                responses.extend(messages);
            }
        }
        if flag > 0 {
            responses.push(nro_services::encode_combat_flag_entity(player.id, flag));
            if let Ok(icon) = encode_combat_flag_icon(flag) {
                responses.push(icon);
            }
        }
    }

    fn map_arrival_messages_with_transport(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        spaceship_model: i8,
    ) -> Vec<Message> {
        let _ = self.ensure_map_52_personal_drop(player);
        let map_items = self.visible_map_items(player);
        let map_info = match encode_map_info_with_items_and_transport(
            &self.catalog(),
            &self.data_directory,
            player,
            &map_items,
            spaceship_model,
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "map_info", &error),
        };
        let mut responses = vec![encode_clear_map(), map_info];
        self.append_visible_players(session, player, &mut responses);
        self.append_own_pet_presence(player, &mut responses);
        if let Some(companion) = self.world_companion(player)
            && let Ok(message) = encode_companion_presence(&companion)
        {
            responses.push(message);
        }
        self.broadcast_player_presence_with_transport(session, player, spaceship_model);
        if let Some(small_id) = equipped_pet_follow(&self.catalog(), player) {
            self.broadcast_pet_follow_state(player, Some(small_id));
        }
        self.append_zone_player_effects(player, &mut responses);
        let own_effects: Vec<_> = equipped_player_effects(&self.catalog(), player)
            .into_iter()
            .map(|(effect_id, layer)| encode_player_effect(player.id, effect_id, layer))
            .collect();
        self.broadcast_player_effect_messages(player, &own_effects);
        if let Some(pet) = player
            .pet
            .as_ref()
            .filter(|pet| pet.fusion_type == PET_FUSION_TYPE)
        {
            let remaining =
                self.pet_fusion_remaining_ms(session.id, pet.fusion_remaining_ms, Instant::now());
            responses.push(encode_fusion_item_time(player.gender, remaining));
        }
        responses.push(encode_player_appearance(&self.catalog(), player));
        responses.push(encode_flag_bag(
            &self.catalog(),
            player,
            self.client_version(session.id),
        ));
        Self::append_mabu_egg_status(player, &mut responses);
        if is_black_ball_map(player.map_id) {
            self.assign_black_ball_entry_flag(player);
            let zone = ZoneKey {
                map_id: player.map_id,
                zone_id: player.zone_id,
            };
            if let Some(holder) = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .black_ball
                .zones
                .get(&zone)
                .and_then(|state| state.holder)
            {
                responses.push(encode_flag_bag_value(holder.player_id, 31));
            }
        }
        if is_mabu_map(player.map_id)
            && let Some(progress) = self.mabu_progress_for_session(session.id)
        {
            responses.push(encode_mabu_battle_points(
                progress.points as i16,
                MABU_POINTS_REQUIRED,
            ));
            responses.push(encode_mabu_battle_percent(
                progress.percent as i16,
                MABU_POINTS_REQUIRED.saturating_mul(2),
            ));
            if progress.points >= i32::from(MABU_POINTS_REQUIRED)
                && player.map_id.0 != MABU_LAST_MAP
            {
                responses.extend(Self::notice(
                    "Bạn đã đủ 10 điểm, hãy tìm NPC cùng phe để xuống tầng dưới",
                ));
            }
        }
        responses
    }

    fn append_mabu_egg_status(player: &PlayerSnapshot, responses: &mut Vec<Message>) {
        if is_mabu_egg_home_map(player)
            && let Some(egg) = player.mabu_egg
        {
            responses.push(encode_mabu_egg_status(egg, unix_time_millis()));
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_open_npc_menu(&self, session: SessionContext, npc_id: i16) -> Vec<Message> {
        self.open_npc_menu_inner(session,npc_id,true)
    }
    fn open_npc_menu_inner(&self,session:SessionContext,npc_id:i16,noel_menu:bool)->Vec<Message>{
        let Some((_, map_id, _, _)) = self.active_player_location(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi nói chuyện với NPC.");
        };
        let catalog = self.catalog();
        let npc_id = NpcTemplateId(npc_id);
        let Some(map) = catalog.maps.get(&map_id) else {
            return Self::notice("Bản đồ hiện tại không khả dụng.");
        };
        let Some(current_player) = self.active_player(session.id) else {
            return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
        };
        if !nro_services::java_npc_visible_to_player(&current_player, npc_id)
            || !map
                .npc_spawns
                .iter()
                .any(|spawn| spawn.template_id == npc_id)
        {
            return Self::notice("NPC này không có trên bản đồ hiện tại.");
        }
        let (player, task_update, completed_task, gained) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let completed_task = active.main_task;
            let before = active.power;
            let now_ms = unix_time_millis();
            let update =
                match advance_talk_npc_task(&catalog, active, npc_id, now_ms) {
                    Ok(update) => update,
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "task",
                            "talk_npc_progress_rejected",
                            &[
                                ("player_id", active.id.to_string()),
                                ("npc_id", npc_id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        let mut responses = vec![nro_services::encode_hide_wait_dialog()];
                        let text = match error {
                            nro_services::ServiceError::InvalidState(reason) => reason,
                            _ => "Không thể nhận nhiệm vụ lúc này, hãy thử lại.",
                        };
                        responses.extend(Self::notice(text));
                        return responses;
                    }
                };
            if update == TaskProgressUpdate::NextMainTask && (active.main_task.id, active.main_task.index) == (12, 0)
                && active.clan_id.is_some()
            {
                let _ = advance_join_clan_task(&catalog, active, now_ms);
            }
            let power_update = if active.main_task.index == 0 {
                nro_services::advance_power_task(&catalog, active, now_ms).unwrap_or_default()
            } else {
                TaskProgressUpdate::NoChange
            };
            let packet_update = if update == TaskProgressUpdate::NoChange {
                power_update
            } else {
                update
            };
            (active.as_ref().clone(), packet_update, completed_task, active.power - before)
        };
        let mut responses =
            self.task_progress_messages(session, &player, task_update, "talk_npc_task_progress");
        if gained > 0 {
            responses.push(nro_services::encode_power_potential_gain(gained));
        }
        if task_update != TaskProgressUpdate::NoChange && npc_id.0 != OSIN_NPC_ID {
            self.open_npc_menus
                .lock()
                .expect("NPC menu registry poisoned")
                .remove(&session.id);
            responses.insert(0, nro_services::encode_hide_wait_dialog());
            if nro_services::task_delivery(completed_task, npc_id).is_some() {
                match encode_item_bag_update(&catalog, &player) {
                    Ok(message) => responses.push(message),
                    Err(error) => {
                        return Self::protocol_failure(session, "task_delivery_bag", &error);
                    }
                }
                if completed_task.id == 3 {
                    let version = self.client_version(session.id);
                    responses.push(encode_flag_bag(&catalog, &player, version));
                    self.broadcast_player_flag_bag(&player, version);
                }
            }
            let dialogue = nro_services::talk_npc_task_dialogue(&catalog, &player, completed_task);
            let avatar = catalog.npcs.get(&npc_id).map(|npc| npc.avatar);
            match encode_tutorial(TUTORIAL_NPC_CON_MEO, &dialogue, avatar) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "task_npc_dialogue", &error),
            }
            if completed_task.id == 9 && completed_task.index == 0 && npc_id.0 == 17 {
                self.ensure_karin_quest_boss_spawned(
                    &player,
                    crate::world_bosses::TAU_PAY_PAY_BOSS_ID,
                );
            }
            return responses;
        }
        if noel_menu && npc_id.0==21 && self.noel.ended(unix_time_millis())
            && (player.item_time.noel.scores!=[0;3]||player.item_time.noel.stars>0 ||player.item_time.noel.costume_mask!=0 ||player.item_time.noel.dup_points>0 ||player.inventory.iter().any(|i|i.template_id.0==1690)){
            responses.extend(self.noel_prize_menu(session,&player,6));
            return responses;
        }
        if noel_menu && (npc_id.0==noel::CHI || (matches!(npc_id.0,13|21|39)&&self.noel.active(unix_time_millis()))) {
            responses.extend(self.noel_menu(session,&player,npc_id,0));
            return responses;
        }
        if npc_id.0 == 17
            && player.map_id == MapId(47)
            && matches!((player.main_task.id, player.main_task.index), (9, 1) | (10, 1))
        {
            self.ensure_karin_quest_boss_spawned(&player, crate::world_bosses::TAU_PAY_PAY_BOSS_ID);
            let hint = if player.main_task.id == 9 {
                "Tàu Pảy Pảy đang ở ngay Rừng Karin! Hãy ra đụng độ hắn rồi mau bay lên Tháp Karin gặp Thần Mèo!"
            } else {
                "Tàu Pảy Pảy đang ở ngay Rừng Karin! Hãy tiêu diệt hắn rồi quay lại gặp ta!"
            };
            let avatar = catalog.npcs.get(&npc_id).map(|npc| npc.avatar);
            if let Ok(message) = encode_tutorial(TUTORIAL_NPC_CON_MEO, hint, avatar) {
                responses.push(message);
                return responses;
            }
        }
        if is_black_ball_dragon_npc(player.map_id, npc_id) {
            responses.extend(self.handle_open_black_ball_dragon_menu(session, &player, npc_id));
            return responses;
        }
        if player.map_id == MapId(27) && npc_id == NpcTemplateId(25) {
            responses.extend(self.handle_open_red_ribbon_guard_menu(session, &player));
            return responses;
        }
        if player.map_id == MapId(57) && npc_id == NpcTemplateId(26) {
            responses.extend(self.handle_open_red_ribbon_cyclops_menu(session, &player));
            return responses;
        }
        if let Some(menu) = self.open_martial_menu(session, &player, npc_id) {
            responses.extend(menu);
            return responses;
        }
        if (player.map_id == MapId(52) && npc_id.0 == OSIN_NPC_ID)
            || (is_mabu_map(player.map_id) && matches!(npc_id.0, 44..=46))
        {
            responses.extend(self.handle_open_mabu_menu(session, &player, npc_id));
            return responses;
        }
        if npc_id.0 == 3 || npc_id.0 == RUONG_DO_NPC_ID {
            let (task_player, task_update) = {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
                };
                let update = self.apply_get_item_box_task(active, ItemTransferKind::BagToBox);
                (active.as_ref().clone(), update)
            };
            let mut responses = self.task_progress_messages(
                session,
                &task_player,
                task_update,
                "get_item_box_task_progress",
            );
            match encode_item_box_update(&self.catalog(), &task_player) {
                Ok(message) => responses.push(message),
                Err(error) => return Self::protocol_failure(session, "item_box_update", &error),
            }
            responses.push(encode_open_item_box());
            return responses;
        }
        if npc_id.0 == 39 {
            responses.extend(self.handle_open_santa_menu(session, &player));
            return responses;
        }
        if matches!(npc_id.0, 0..=2) {
            responses.extend(self.handle_open_starter_elder_menu(session, &player, npc_id.0));
            return responses;
        }
        if npc_id.0 == 48 && player.map_id == MapId(122) {
            responses.extend(self.handle_open_ngo_khong_menu(session, &player));
            return responses;
        }
        if npc_id.0 == MABU_EGG_NPC_ID {
            responses.extend(self.handle_open_mabu_egg_menu(session, &player));
            return responses;
        }
        if npc_id == MAGIC_TREE_NPC_ID {
            responses.extend(self.handle_open_magic_tree_menu(session));
            return responses;
        }
        if npc_id.0 == BA_HAT_MIT_NPC_ID && is_ba_hat_mit_shop_map(player.map_id.0) {
            responses.extend(self.handle_open_ba_hat_mit_menu(session, &player));
            return responses;
        }
        if npc_id.0 == NOI_BANH_NPC_ID && is_noi_banh_map(player.map_id.0) {
            responses.extend(self.handle_open_noi_banh_menu(session, &player));
            return responses;
        }
        if npc_id.0 == TAPION_NPC_ID && is_tapion_map(player.map_id.0) {
            responses.extend(self.handle_open_tapion_menu(session, &player));
            return responses;
        }
        if npc_id.0 == CONSIGNMENT_NPC_ID {
            responses.extend(self.handle_open_consignment_menu(session, &player));
            return responses;
        }
        if matches!(npc_id.0, BULMA_NPC_ID | DENDE_NPC_ID | APPULE_NPC_ID) {
            responses.extend(self.handle_open_gender_shop_npc(session, &player, npc_id.0));
            return responses;
        }
        if npc_id.0 == URON_NPC_ID {
            responses.extend(self.handle_open_uron_menu(session, &player));
            return responses;
        }
        if matches!(
            npc_id.0,
            QUY_LAO_KAME_NPC_ID | TRUONG_LAO_GURU_NPC_ID | VUA_VEGETA_NPC_ID
        ) {
            responses.extend(self.handle_open_home_elder_menu(session, &player, npc_id.0));
            return responses;
        }
        if npc_id.0 == 18 && player.map_id == MapId(46) {
            responses.extend(self.handle_open_karin_menu(session, &player));
            return responses;
        }
        if npc_id.0 == 19 && matches!(player.map_id.0, 45 | 141) {
            responses.extend(self.handle_open_thuong_de_menu(session, &player));
            return responses;
        }
        if npc_id.0 == 20 && player.map_id == MapId(48) {
            responses.extend(self.handle_open_kaio_menu(session, &player));
            return responses;
        }
        let context_variant = if npc_id.0 == 12
            && player.map_id == MapId(19)
            && player.main_task.id == 21
            && player.main_task.index <= 2
        {
            3_u8.saturating_add(player.main_task.index)
        } else {
            u8::try_from(gender_code(player.gender)).unwrap_or_default()
        };
        let npc_menus = self.npc_menus();
        let catalog = self.catalog();
        let Some(menu) = npc_menus.resolve(player.map_id, npc_id, context_variant) else {
            let npc_name = catalog
                .npcs
                .get(&npc_id)
                .map_or("NPC", |npc| npc.name.as_str());
            responses.extend(Self::notice(&format!(
                "NPC {npc_name} chưa có chức năng tương tác đã được chuyển sang Rust"
            )));
            return responses;
        };
        let fide_title = (player.map_id == MapId(5) && npc_id == NpcTemplateId(74)).then(|| {
            format!(
                "|0| Ta chỉ bán đồ cho người giàu, người có tiền không đó ???\n|6|Số điểm săn boss hiện có: {} điểm.",
                player.event_points.boss_hunt
            )
        });
        let rebirth_title = (player.map_id == MapId(43) && npc_id == NpcTemplateId(42))
            .then(|| rebirth::king_menu_title(&catalog, &player, &menu.title));
        let message = match encode_npc_menu(
            menu.npc_id,
            fide_title
                .as_deref()
                .or(rebirth_title.as_deref())
                .unwrap_or(&menu.title),
            menu.options.iter().map(|option| option.label.as_str()),
        ) {
            Ok(message) => message,
            Err(error) => {
                responses.extend(Self::protocol_failure(session, "npc_menu", &error));
                return responses;
            }
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: menu.map_id,
                    npc: menu.npc_id,
                    context: OpenNpcMenuContext::Registry(menu.context_id),
                },
            );
        responses.push(message);
        responses
    }

    #[allow(clippy::too_many_lines)]
    fn handle_confirm_npc_menu(
        &self,
        session: SessionContext,
        npc_id: i16,
        selection: i8,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi chọn chức năng NPC");
        };
        let pending = self
            .open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .remove(&session.id);
        let Some(pending) = pending else {
            return Self::notice("Hãy mở bảng lựa chọn của NPC trước khi chọn chức năng");
        };
        if pending.npc != NpcTemplateId(npc_id) || pending.map != player.map_id {
            return Self::notice("Bảng lựa chọn của NPC đã hết hiệu lực, vui lòng mở lại");
        }
        if !nro_services::java_npc_visible_to_player(&player, pending.npc) {
            return Self::notice("NPC này không có trên bản đồ hiện tại.");
        }
        let Ok(selection) = usize::try_from(selection) else {
            return Self::notice("Chức năng NPC đã chọn không hợp lệ");
        };
        let context = match pending.context {
            OpenNpcMenuContext::NoelGear{selection:item,id}=>return self.noel_open_gear(session,item,id,selection),
            OpenNpcMenuContext::Noel(page)=>return self.noel_select(session,&player,pending.npc,page,selection),
            OpenNpcMenuContext::Registry(context) => context,
            OpenNpcMenuContext::RebirthConfirmation { expected_count } => {
                return self.handle_rebirth_confirmation(
                    session,
                    &player,
                    expected_count,
                    selection,
                );
            }
            OpenNpcMenuContext::MabuEgg(menu) => {
                return self.handle_mabu_egg_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::MagicTree(menu) => {
                return self.handle_magic_tree_menu_selection(session, menu, selection);
            }
            OpenNpcMenuContext::UronRoot => {
                return self.handle_uron_menu_selection(session, &player, selection);
            }
            OpenNpcMenuContext::Intrinsic(menu) => {
                return self.handle_intrinsic_menu_selection(session, menu, selection);
            }
            OpenNpcMenuContext::BaHatMit(menu) => {
                return self
                    .handle_ba_hat_mit_menu_selection(session, &player, pending, menu, selection);
            }
            OpenNpcMenuContext::Combine(_) => {
                return Self::notice("Tab kết hợp đã hết hiệu lực");
            }
            OpenNpcMenuContext::NoiBanh(menu) => {
                return self.handle_noi_banh_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::Tapion(menu) => {
                return self.handle_tapion_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::NgoKhong => {
                return self.handle_ngo_khong_menu_selection(session, &player, selection);
            }
            OpenNpcMenuContext::SantaCheckin => {
                return if selection == 0 {
                    self.handle_santa_checkin_confirm(session)
                } else {
                    Vec::new()
                };
            }
            OpenNpcMenuContext::SideTaskMenu => {
                return self.handle_side_task_menu_selection(session, selection);
            }
            OpenNpcMenuContext::SideTaskDifficulty => {
                return self.handle_side_task_difficulty_selection(session, selection);
            }
            OpenNpcMenuContext::MinigameKeoBuaBaoStake => {
                return self.handle_keo_bua_bao_stake_selection(
                    session,
                    &player,
                    pending.npc,
                    selection,
                );
            }
            OpenNpcMenuContext::MinigameKeoBuaBaoHand { stake } => {
                return self.handle_keo_bua_bao_play(session, stake, selection);
            }
            OpenNpcMenuContext::QuyLaoDoiPhieu => {
                return self.handle_quy_lao_doi_phieu_selection(session, selection);
            }
            OpenNpcMenuContext::Consignment(menu) => {
                return self
                    .handle_consignment_menu_selection(session, &player, pending, menu, selection);
            }
            OpenNpcMenuContext::LeaveClanConfirmation => {
                return match selection {
                    0 => self.handle_leave_clan(session),
                    1 => Vec::new(),
                    _ => Self::notice("Chức năng bang hội đã chọn không hợp lệ"),
                };
            }
            OpenNpcMenuContext::MakeFriend(target_id) => {
                return self
                    .handle_make_friend_confirmation(session, &player, target_id, selection);
            }
            OpenNpcMenuContext::Revenge(target_id) => {
                return self.handle_revenge_confirmation(session, &player, target_id, selection);
            }
            OpenNpcMenuContext::Shop(_) => {
                return Self::notice("Hãy mở lại bảng lựa chọn của NPC trước khi chọn chức năng");
            }
            OpenNpcMenuContext::StarterElder => {
                return self.handle_starter_elder_menu_selection(session, &player, selection);
            }
            OpenNpcMenuContext::HomeElder(menu) => {
                return self
                    .handle_home_elder_menu_selection(session, &player, pending, menu, selection);
            }
            OpenNpcMenuContext::Karin(menu) => {
                return self.handle_karin_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::ThuongDe(menu) => {
                return self.handle_thuong_de_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::Kaio(menu) => {
                return self.handle_kaio_menu_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::GenderShop(npc) => {
                return self
                    .handle_gender_shop_npc_selection(session, &player, pending, npc, selection);
            }
            OpenNpcMenuContext::GoldBar(item_selection) => {
                return self.handle_gold_bar_selection(session, item_selection, selection);
            }
            OpenNpcMenuContext::AdminEgg {
                slot,
                created_at_ms,
            } => {
                return match selection {
                    0 => self.handle_admin_egg_use(
                        session,
                        BagItemSelection::Slot(slot),
                        Some(created_at_ms),
                    ),
                    1 => Vec::new(),
                    _ => Self::notice("Lựa chọn đổi đệ tử Admin không hợp lệ"),
                };
            }
            OpenNpcMenuContext::SuperDivineWaterItem(_item_selection) => {
                return match selection {
                    0 => Self::notice(
                        "Phụ bản Siêu Thần Thủy cần khu riêng và boss Pôcôlô theo chỉ số người chơi; phần này chưa thể mở bằng bản đồ tĩnh",
                    ),
                    1 => Vec::new(),
                    _ => Self::notice("Lựa chọn Siêu Thần Thủy không hợp lệ"),
                };
            }
            OpenNpcMenuContext::DivineSetBox(item_selection) => {
                return self.handle_divine_set_box_selection(session, item_selection, selection);
            }
            OpenNpcMenuContext::ActivationBoxPlanet {
                selection: item_selection,
                box_template_id,
            } => {
                return self.handle_activation_box_planet_selection(
                    session,
                    &player,
                    item_selection,
                    box_template_id,
                    selection,
                );
            }
            OpenNpcMenuContext::ActivationBoxSet {
                selection: item_selection,
                box_template_id,
                planet,
            } => {
                return self.handle_activation_box_set_selection(
                    session,
                    item_selection,
                    box_template_id,
                    planet,
                    selection,
                );
            }
            OpenNpcMenuContext::DivineSkhCapsulePlanet(item_selection) => {
                return self.handle_divine_skh_capsule_planet_selection(
                    session,
                    &player,
                    item_selection,
                    selection,
                );
            }
            OpenNpcMenuContext::DivineSkhCapsuleSlot {
                selection: item_selection,
                planet,
            } => {
                return self.handle_divine_skh_capsule_slot_selection(
                    session,
                    &player,
                    item_selection,
                    planet,
                    selection,
                );
            }
            OpenNpcMenuContext::DivineSkhCapsuleSet {
                selection: item_selection,
                planet,
                slot_index,
                page,
            } => {
                return self.handle_divine_skh_capsule_set_selection(
                    session,
                    &player,
                    item_selection,
                    planet,
                    slot_index,
                    page,
                    selection,
                );
            }
            OpenNpcMenuContext::ShenronSummon {
                selection: item_selection,
                star,
            } => {
                return self.handle_shenron_summon_selection(
                    session,
                    &player,
                    item_selection,
                    star,
                    selection,
                );
            }
            OpenNpcMenuContext::ShenronWishes { star, page } => {
                return self.handle_shenron_wish_selection(session, &player, star, page, selection);
            }
            OpenNpcMenuContext::ShenronConfirm { star, page, wish } => {
                return self
                    .handle_shenron_confirmation(session, &player, star, page, wish, selection);
            }
            OpenNpcMenuContext::BlackBallMaps => {
                return self.handle_black_ball_map_selection(session, &player, selection);
            }
            OpenNpcMenuContext::BlackBallDragon(menu) => {
                return self.handle_black_ball_dragon_selection(
                    session,
                    &player,
                    pending.npc,
                    menu,
                    selection,
                );
            }
            OpenNpcMenuContext::RedRibbonGuard => {
                return self.handle_red_ribbon_guard_selection(session, &player, selection);
            }
            OpenNpcMenuContext::RedRibbonCyclops => {
                return self.handle_red_ribbon_cyclops_selection(session, &player, selection);
            }
            OpenNpcMenuContext::MartialArts(menu) => {
                return self.confirm_martial_menu(session, &player, menu, selection);
            }
            OpenNpcMenuContext::Treasure => {
                return self.handle_treasure_menu_selection(session, &player, selection);
            }
            OpenNpcMenuContext::Mabu(menu) => {
                return self.handle_mabu_menu_selection(
                    session,
                    &player,
                    pending.npc,
                    menu,
                    selection,
                );
            }
            OpenNpcMenuContext::TestGame(opened_player_id, opened_zone_id) => {
                return self.handle_test_game_menu_selection(
                    session,
                    &player,
                    opened_player_id,
                    opened_zone_id,
                    selection,
                );
            }
            OpenNpcMenuContext::BossRadar(menu) => {
                return self.handle_boss_radar_selection(session, &player, menu, selection);
            }
            OpenNpcMenuContext::SantaMenu => {
                return self.handle_santa_menu_selection(session, &player, selection);
            }
        };
        let action = match self
            .npc_menus()
            .select(pending.map, pending.npc, context, selection)
        {
            Ok(action) => action.clone(),
            Err(_) => return Self::notice("Chức năng NPC đã chọn không hợp lệ"),
        };
        self.execute_npc_menu_action(session, &player, pending, action)
    }

    fn execute_npc_menu_action(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        action: MenuAction,
    ) -> Vec<Message> {
        match action {
            MenuAction::ChangeMap(map_id) => self.handle_npc_map_change(session, player, map_id),
            MenuAction::Custom(action) if action == "close" => Vec::new(),
            MenuAction::Custom(action) if action == "osin_prison" => {
                if player.power < OSIN_PRISON_POWER_REQUIRED {
                    Self::notice(&format!(
                        "Cần ít nhất {} tỷ sức mạnh để vào Hành tinh ngục tù",
                        OSIN_PRISON_POWER_REQUIRED / 1_000_000_000
                    ))
                } else {
                    self.handle_npc_map_change(session, player, MapId(155))
                }
            }
            MenuAction::Custom(action) if action == "return_home" => {
                let home_map = MapId(21 + i16::from(gender_code(player.gender)));
                self.handle_spaceship_map_change(session, player, home_map, Some(ZoneId(0)))
            }
            MenuAction::Custom(action) if action == "calick_story" => {
                self.calick_story_messages(session, pending.npc)
            }
            MenuAction::Custom(action) if action == "calick_future" => {
                self.handle_calick_future(session, player)
            }
            MenuAction::Custom(action) if action == "calick_past" => {
                self.handle_npc_map_change(session, player, MapId(24))
            }
            MenuAction::Custom(action) if action == "goku_ssj2_yardrat" => {
                self.handle_goku_ssj2_yardrat_reward(session)
            }
            MenuAction::Custom(action) if action == "duong_tang_unseal" => {
                self.handle_duong_tang_unseal_reward(session)
            }
            MenuAction::Custom(action) if action == "power_limit_self" => {
                self.handle_power_limit_upgrade(session, false)
            }
            MenuAction::Custom(action) if action == "rebirth" => {
                self.open_rebirth_confirmation(session, player)
            }
            MenuAction::Custom(action) if action == "power_limit_pet" => {
                self.handle_power_limit_upgrade(session, true)
            }
            MenuAction::Custom(action) if action == "whis_special_skill" => {
                self.handle_whis_special_skill_training(session)
            }
            MenuAction::Custom(action) if action == "gift_code" => {
                self.open_gift_code_input(session)
            }
            MenuAction::Custom(action) if action == "black_ball_info" => {
                self.black_ball_information(player)
            }
            MenuAction::Custom(action) if action == "black_ball_dependency" => {
                self.open_black_ball_map_menu(session, player, pending.npc)
            }
            MenuAction::Custom(action) if action == "cui_boss_finder_dependency" => {
                self.handle_cui_boss_finder(session, player)
            }
            MenuAction::Custom(action) if action == "fide_accessory_shop" => {
                self.handle_open_delegated_shop(session, player, 25)
            }
            MenuAction::Custom(action) if action == "fide_upgrade_shop" => {
                self.handle_open_delegated_shop(session, player, 31)
            }
            MenuAction::Custom(action) if action == "fide_boss_shop" => {
                self.handle_open_delegated_shop(session, player, 29)
            }
            MenuAction::Custom(action) if action == "daily_checkin_dependency" => {
                self.handle_open_santa_checkin(session, player, pending.npc)
            }
            MenuAction::Custom(action) if action == "buyback_dependency" => {
                self.handle_open_buyback(session, player)
            }
            MenuAction::Custom(action) if action == "side_task_dependency" => {
                self.handle_open_side_task(session, player, pending.npc)
            }
            MenuAction::Custom(action) if action == "achievement_dependency" => {
                self.handle_open_achievement(session, player)
            }
            MenuAction::Custom(action) if action == "angel_crafting_dependency" => self
                .open_combine_tab(
                    session,
                    player,
                    pending.npc,
                    ("Chế tạo trang bị Thiên Sứ", "Chế tạo trang bị Thiên Sứ"),
                    CombineOperation::CheTaoTrangBiThienSu,
                    "angel_craft_combine",
                ),
            MenuAction::Custom(action) if action == "commeson_clone_dependency" => {
                self.handle_commeson_challenge(session, player)
            }
            MenuAction::Custom(action) if action == "training_dependency" => {
                self.handle_training_action(session, player)
            }
            MenuAction::Custom(action) if action == "super_divine_water_dependency" => {
                self.handle_super_divine_water_reward_guarded(session)
            }
            MenuAction::Custom(action)
                if matches!(
                    action.as_str(),
                    "top_power_dependency"
                        | "top_recharge_dependency"
                        | "top_task_dependency"
                        | "whis_rank_dependency"
                ) =>
            {
                let client_ver = self.client_version(session.id);
                let (body, leg) = equipped_player_parts(&self.catalog(), player);
                let title = match action.as_str() {
                    "top_recharge_dependency" => "Xếp hạng Nạp Thẻ",
                    "top_task_dependency" => "Xếp hạng Nhiệm Vụ",
                    "whis_rank_dependency" => "Xếp hạng Whis",
                    _ => "Xếp hạng Sức Mạnh",
                };
                let entries = vec![TopEntry {
                    rank: 1,
                    player_id: player.id.0 as i32,
                    head: player.head,
                    body,
                    leg,
                    name: player.name.clone(),
                    info1: format!("{} sức mạnh", player.power),
                    info2: format!("Nhiệm vụ: {}", player.main_task.id),
                }];
                match encode_top_list(title, &entries, client_ver) {
                    Ok(msg) => vec![msg],
                    Err(err) => Self::protocol_failure(session, "top_list", &err),
                }
            }
            MenuAction::Custom(action) if action == "snake_way_dependency" => {
                self.handle_open_kaio_menu(session, player)
            }
            MenuAction::Custom(action) if action == "snake_way_return_dependency" => {
                self.handle_open_thuong_de_menu(session, player)
            }
            MenuAction::Custom(action) if action == "fide_pet_shop_dependency" => Self::notice(
                "Thông tin Cửa hàng Đệ tử:\n- Fide nhí: 20% chỉ số khi hợp thể\n- Cell nhí: 25% chỉ số khi hợp thể\n- Beerus nhí: 30% chỉ số khi hợp thể\n- Goku Blue: 50% chỉ số khi hợp thể",
            ),
            MenuAction::Custom(action) if action == "doi_phieu_be_ngoan" => {
                let message = match encode_npc_menu(
                    pending.npc,
                    "Đổi phiếu bé ngoan lấy quà tặng:",
                    ["30 Phiếu: Mèo mun", "50 Phiếu: Xí muội", "Từ chối"],
                ) {
                    Ok(msg) => msg,
                    Err(e) => return Self::protocol_failure(session, "doi_phieu_menu", &e),
                };
                self.open_npc_menus
                    .lock()
                    .expect("open menus lock poisoned")
                    .insert(
                        session.id,
                        OpenNpcMenu {
                            map: pending.map,
                            npc: pending.npc,
                            context: OpenNpcMenuContext::QuyLaoDoiPhieu,
                        },
                    );
                vec![message]
            }
            MenuAction::Custom(action) if action == "lucky_round_dependency" => {
                self.handle_lucky_spin_request(session, 0, 0)
            }
            MenuAction::Custom(action) if action == "namek_ball_war_dependency" => Self::notice(
                "Đại chiến Ngọc Rồng Namek: Hãy thu thập ngọc rồng trên bản đồ để tích điểm cho phe của bạn!",
            ),
            MenuAction::Custom(action) if action == "join_khi_gas" => {
                if player.clan_id.is_some() {
                    self.handle_spaceship_map_change(session, player, MapId(148), Some(ZoneId(0)))
                } else {
                    Self::notice("Cần tham gia bang hội để vào Destron Gas!")
                }
            }
            MenuAction::Custom(action) if action == "clan_dungeon_rank_dependency" => Self::notice(
                "Xếp hạng Phụ bản Bang hội: Bang hội của bạn đang nằm trong nhóm hoạt động tích cực!",
            ),
            MenuAction::OpenShop(shop_id) => {
                self.handle_open_shop(session, player, pending, shop_id)
            }
            MenuAction::StartQuest(quest_id) => Self::notice(&format!(
                "Nhiệm vụ #{quest_id} cần bộ trạng thái nhiệm vụ tương ứng trước khi có thể nhận"
            )),
            MenuAction::OpenMinigame(name) if name == "Kéo Búa Bao" => {
                self.handle_open_keo_bua_bao_stake(session, player, pending.npc)
            }
            MenuAction::OpenMinigame(name) => {
                Self::notice(&format!("Trò chơi {name} đã ghi nhận yêu cầu tham gia."))
            }
            MenuAction::Custom(action) => Self::execute_custom_npc_action(&action),
        }
    }

    fn execute_custom_npc_action(action: &str) -> Vec<Message> {
        let notice = match action {
            "gift_code" => "Vui lòng nhập mã quà tặng tại bảng hệ thống",
            "join_doanh_trai" | "join_kho_bau" | "join_ran_doc" | "join_khi_gas" => {
                "Khu vực bang hội này tạm khóa cho tới khi cơ chế phụ bản được hoàn tất"
            }
            "training_dependency" => {
                "Chức năng luyện tập cần trạng thái cấp luyện tập và boss huấn luyện"
            }
            "lucky_round_dependency" => {
                "Vòng quay may mắn cần rương phụ và trạng thái vòng quay phía server"
            }
            "snake_way_dependency" | "snake_way_return_dependency" => {
                "Con đường rắn độc cần trạng thái phụ bản bang hội đang hoạt động"
            }
            "destron_gas_info" => {
                "Destron Gas là phụ bản bang hội 5 người, có cấp phụ bản, thời gian mở và khu riêng"
            }
            "clan_dungeon_rank_dependency" => {
                "Xếp hạng và thành tích phụ bản cần dữ liệu lần mở của từng bang hội"
            }
            "super_divine_water_dependency" => {
                "Phần thưởng Siêu Thần Thủy cần trạng thái thắng Pôcôlô và zone phụ bản của người chơi"
            }
            "side_task_dependency" => {
                "Nhiệm vụ hàng ngày cần dữ liệu nhiệm vụ phụ, số lượt và mốc làm mới theo ngày"
            }
            "achievement_dependency" => {
                "Nhiệm vụ thành tích cần tiến độ và mốc thưởng thành tích được lưu theo nhân vật"
            }
            "top_power_dependency" | "top_recharge_dependency" | "top_task_dependency" => {
                "Bảng xếp hạng sự kiện cần dữ liệu mùa giải và bảng điểm toàn máy chủ"
            }
            "buyback_dependency" => {
                "Mua lại vật phẩm cần lịch sử các món vừa bán được lưu theo nhân vật"
            }
            "daily_checkin_dependency" => {
                "Điểm danh cần số ngày và ngày điểm danh gần nhất được lưu ở tài khoản"
            }
            "fide_pet_shop_dependency" => {
                "Cửa hàng đệ tử dùng số dư VND của tài khoản và bảng giá máy chủ; chưa trừ tiền hay thay đệ tử"
            }
            "black_ball_info" => {
                "Đại chiến ngọc sao đen mở theo khung giờ; phần thưởng phụ thuộc viên ngọc bang hội giữ được"
            }
            "black_ball_dependency" => {
                "Đại chiến ngọc sao đen cần lịch mở, trạng thái nhặt ngọc và hạn thưởng theo từng sao"
            }
            "martial_tournament_dependency" | "martial_tournament_23_dependency" => {
                "Đại hội võ thuật cần lịch thi đấu, hàng chờ, đối thủ và rương thưởng của giải"
            }
            "super_rank_dependency" => {
                "Siêu Hạng cần bảng xếp hạng, vé đấu và hàng chờ ghép đối thủ toàn máy chủ"
            }
            "commeson_info" => {
                "Commeson tạo một bản sao theo chỉ số người chơi; người chơi có 5 phút để hạ bản sao"
            }
            "commeson_clone_dependency" => {
                "Khiêu chiến Commeson cần boss bản sao riêng, giới hạn một lượt mỗi ngày và đồng hồ trận đấu"
            }
            "namek_ball_war_dependency" => {
                "Tranh ngọc Namek cần phe đỏ/xanh, ngọc đang cầm, điểm khu và thời gian trả ngọc"
            }
            "angel_crafting_dependency" => {
                "Chế tạo trang bị Thiên Sứ cần công thức ghép và phiên combine riêng của Whis"
            }
            "whis_rank_dependency" => "Xếp hạng luyện tập Whis cần dữ liệu luyện tập toàn máy chủ",
            "mabu_event_dependency" => {
                "Sự kiện Mabư cần phe, điểm fightMabu, tầng hiện tại và phiên phụ bản đang chạy"
            }
            "tori_shop_dependency" => "Cửa hàng của Tori Bot hiện chưa có dữ liệu",
            _ => "Chức năng NPC này chưa được chuyển; không có thay đổi nào được thực hiện",
        };
        Self::notice(notice)
    }

    fn black_ball_information(&self, player: &PlayerSnapshot) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let clock = black_ball_clock(now_ms);
        let schedule = match clock.phase {
            BlackBallPhase::Closed => format!(
                "Đại chiến mở lúc 20:00. Còn {} phút nữa đến lượt tiếp theo.",
                black_ball_seconds_until(BLACK_BALL_OPEN_SECOND, clock).div_ceil(60)
            ),
            BlackBallPhase::WaitingForPickup => format!(
                "Đại chiến đã mở. Có thể nhặt ngọc sau {} giây.",
                black_ball_seconds_until(BLACK_BALL_PICK_SECOND, clock)
            ),
            BlackBallPhase::Active => format!(
                "Đang có thể nhặt ngọc. Sự kiện đóng sau {} phút.",
                black_ball_seconds_until(BLACK_BALL_CLOSE_SECOND, clock).div_ceil(60)
            ),
        };
        let effects = [
            "1 sao: +21% sức đánh",
            "2 sao: +35% HP",
            "3 sao: hút 35% HP theo sát thương",
            "4 sao: phản 35% sát thương PvP",
            "5 sao: +35% sát thương chí mạng",
            "6 sao: +40% KI",
            "7 sao: +14% né đòn",
        ];
        let active = effects
            .iter()
            .enumerate()
            .filter_map(|(index, effect)| {
                let star = u8::try_from(index + 1).ok()?;
                let expires_at = player.black_ball_rewards.expires_at_ms[index];
                player.black_ball_rewards.is_active(star, now_ms).then(|| {
                    format!(
                        "{} (còn {} phút)",
                        effect,
                        expires_at.saturating_sub(now_ms).div_ceil(60_000)
                    )
                })
            })
            .collect::<Vec<_>>();
        let reward_text = if active.is_empty() {
            "Hiện bạn chưa có hiệu ứng Ngọc Rồng Sao Đen.".to_owned()
        } else {
            format!("Hiệu ứng đang có:\n{}", active.join("\n"))
        };
        Self::notice(&format!(
            "{schedule}\n\nTừ 20:30, giữ viên ngọc liên tục 5 phút để thắng cho cả bang. Ngọc rơi khi chết, rời bản đồ hoặc mất kết nối; phải chờ 5 giây mới nhặt lại. Hiệu ứng tăng chỉ số tồn tại 22 giờ.\n\n{}\n\n{reward_text}",
            effects.join("\n")
        ))
    }

    fn player_holds_black_ball(&self, player: &PlayerSnapshot) -> bool {
        let zone = ZoneKey {
            map_id: player.map_id,
            zone_id: player.zone_id,
        };
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .black_ball
            .zones
            .get(&zone)
            .and_then(|state| state.holder)
            .is_some_and(|holder| holder.player_id == player.id)
    }

    fn handle_open_black_ball_dragon_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let options = if self.player_holds_black_ball(player) {
            ["Phù hộ", "Từ chối"]
        } else {
            ["Về nhà", "Từ chối"]
        };
        let message = match encode_npc_menu(npc, "Ta có thể giúp gì cho ngươi?", options) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "black_ball_dragon_menu", &error);
            }
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BlackBallDragon(BlackBallDragonMenu::Root),
                },
            );
        vec![message]
    }

    fn open_black_ball_blessing_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let labels = [
            "x3 HP/KI\n100.000.000 vàng",
            "x5 HP/KI\n300.000.000 vàng",
            "x7 HP/KI\n500.000.000 vàng",
            "x3 Sức đánh\n100.000.000 vàng",
            "x5 Sức đánh\n300.000.000 vàng",
            "Từ chối",
        ];
        let message =
            match encode_npc_menu(npc, "Ta sẽ phù hộ trong 30 phút. Ngươi chọn đi.", labels)
            {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "black_ball_blessing_menu", &error);
                }
            };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BlackBallDragon(BlackBallDragonMenu::Blessings),
                },
            );
        vec![message]
    }

    fn handle_black_ball_dragon_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        menu: BlackBallDragonMenu,
        selection: usize,
    ) -> Vec<Message> {
        match menu {
            BlackBallDragonMenu::Root => match selection {
                0 if self.player_holds_black_ball(player) => {
                    self.open_black_ball_blessing_menu(session, player, npc)
                }
                0 => {
                    let home_map = MapId(21 + i16::from(gender_code(player.gender)));
                    self.handle_spaceship_map_change(session, player, home_map, Some(ZoneId(0)))
                }
                1 => Vec::new(),
                _ => Self::notice("Lựa chọn của Rồng Sao Đen không hợp lệ"),
            },
            BlackBallDragonMenu::Blessings => {
                if selection == 5 {
                    return Vec::new();
                }
                let (blessing, cost, name) = match selection {
                    0 => (BlackBallBlessing::HpMpX3, BLACK_BALL_COST_X3, "x3 HP/KI"),
                    1 => (BlackBallBlessing::HpMpX5, BLACK_BALL_COST_X5, "x5 HP/KI"),
                    2 => (BlackBallBlessing::HpMpX7, BLACK_BALL_COST_X7, "x7 HP/KI"),
                    3 => (
                        BlackBallBlessing::DamageX3,
                        BLACK_BALL_COST_X3,
                        "x3 sức đánh",
                    ),
                    4 => (
                        BlackBallBlessing::DamageX5,
                        BLACK_BALL_COST_X5,
                        "x5 sức đánh",
                    ),
                    _ => return Self::notice("Lựa chọn phù hộ không hợp lệ"),
                };
                if !self.player_holds_black_ball(player) {
                    return Self::notice("Bạn không còn giữ Ngọc Rồng Sao Đen");
                }
                let now_ms = unix_time_millis();
                let updated = {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                        return Self::notice("Phiên người chơi không còn hoạt động");
                    };
                    if active.item_time.black_ball_blessing_at(now_ms).is_some() {
                        let minutes = active
                            .item_time
                            .black_ball_blessing_until_ms()
                            .saturating_sub(now_ms)
                            .div_ceil(60_000);
                        return Self::notice(&format!(
                            "Bạn đã được phù hộ rồi, còn khoảng {minutes} phút"
                        ));
                    }
                    if active.gold < cost {
                        return Self::notice(&format!(
                            "Không đủ vàng, còn thiếu {} vàng",
                            cost.saturating_sub(active.gold)
                        ));
                    }
                    let previous_hp = active.hp;
                    let previous_mp = active.mp;
                    active.gold -= cost;
                    if active
                        .item_time
                        .activate_black_ball_blessing(blessing, now_ms)
                        .is_err()
                    {
                        active.gold = active.gold.saturating_add(cost);
                        return Self::notice("Không thể nhận phù hộ lúc này");
                    }
                    active.refresh_derived_vitals_at(now_ms);
                    let multiplier = i64::from(blessing.hp_mp_multiplier());
                    if multiplier > 1 {
                        active.hp = previous_hp.saturating_mul(multiplier).min(active.max_hp);
                        active.mp = previous_mp.saturating_mul(multiplier).min(active.max_mp);
                    }
                    active.as_ref().clone()
                };
                if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
                    player_id: updated.id,
                    combat: Self::combat_stats(&updated),
                }) {
                    logging::event(
                        Level::Warn,
                        "black_ball",
                        "dragon_blessing_combat_sync_failed",
                        &[
                            ("player_id", updated.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                }
                vec![
                    encode_currency(&updated, self.client_version(session.id)),
                    encode_player_stats(&updated),
                    encode_player_hp(&updated),
                    encode_player_mp(&updated),
                ]
                .into_iter()
                .chain(Self::notice(&format!(
                    "Đã nhận phù hộ {name} trong 30 phút. Rời khu Sao Đen sẽ mất hiệu lực."
                )))
                .collect()
            }
        }
    }

    fn handle_cui_boss_finder(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let boss_id = match (player.main_task.id, player.main_task.index) {
            (21, 0) => -20,
            (21, 1) => -21,
            (21, 2) => -22,
            _ => return Self::notice("Bạn không có nhiệm vụ tìm đội quân Fide lúc này"),
        };
        let response = match self.world.execute(WorldCommand::InspectBosses) {
            Ok(response) => response,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "cui_finder_inspect_failed",
                    &[("error", error.to_string())],
                );
                return Self::notice("Cùi chưa dò được tín hiệu của boss, hãy thử lại");
            }
        };
        let target = response.updates.into_iter().find_map(|update| {
            let WorldEvent::BossJoined {
                boss_id: found_id,
                zone,
                position,
                name,
                ..
            } = update.event
            else {
                return None;
            };
            (found_id == boss_id).then_some((zone, position, name))
        });
        let Some((zone, position, boss_name)) = target else {
            return Self::notice("Boss nhiệm vụ đã bị hạ hoặc chưa xuất hiện, hãy thử lại sau");
        };
        if player.gold < CUI_BOSS_FINDER_COST {
            return Self::notice(&format!(
                "Không đủ vàng, còn thiếu {} vàng",
                CUI_BOSS_FINDER_COST.saturating_sub(player.gold)
            ));
        }

        match self.world.execute(WorldCommand::ChangeMap {
            player_id: player.id,
            map_id: zone.map_id,
            position,
            preferred_zone: Some(zone.zone_id),
        }) {
            Ok(response) => {
                let updated = {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                        return Self::notice("Phiên người chơi không còn hoạt động");
                    };
                    if active.id != player.id || active.gold < CUI_BOSS_FINDER_COST {
                        return Self::notice("Số vàng đã thay đổi, vui lòng thử lại");
                    }
                    active.gold -= CUI_BOSS_FINDER_COST;
                    active.map_id = zone.map_id;
                    active.zone_id = zone.zone_id;
                    active.position = position;
                    active.as_ref().clone()
                };
                self.dispatch_world_updates_except_player(response.updates, player.id);
                let mut messages = self.map_arrival_messages(session, &updated);
                messages.push(encode_currency(&updated, self.client_version(session.id)));
                messages.extend(Self::notice(&format!(
                    "Cùi đã đưa bạn đến chỗ {boss_name}, phí 50.000.000 vàng"
                )));
                messages
            }
            Err(WorldError::ZoneFull(_)) => Self::notice("Khu vực của boss đang đầy"),
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "boss",
                    "cui_finder_travel_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("boss_id", boss_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Không thể đến chỗ boss lúc này, bạn chưa bị trừ vàng")
            }
        }
    }

    fn open_black_ball_map_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let clock = black_ball_clock(unix_time_millis());
        if clock.phase == BlackBallPhase::Closed {
            return Self::notice(&format!(
                "Đại chiến Sao Đen chưa mở. Hãy quay lại lúc 20:00 (còn khoảng {} phút).",
                black_ball_seconds_until(BLACK_BALL_OPEN_SECOND, clock).div_ceil(60)
            ));
        }
        let mut labels = (BLACK_BALL_FIRST_MAP..=BLACK_BALL_LAST_MAP)
            .map(|map_id| {
                self.catalog().maps.get(&MapId(map_id)).map_or_else(
                    || format!("Ngọc {} sao", map_id - BLACK_BALL_FIRST_MAP + 1),
                    |map| map.name.clone(),
                )
            })
            .collect::<Vec<_>>();
        labels.push("Từ chối".to_owned());
        let message = match encode_npc_menu(
            npc,
            "Chọn hành tinh có viên Ngọc Rồng Sao Đen muốn tranh đoạt",
            labels.iter().map(String::as_str),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "black_ball_map_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BlackBallMaps,
                },
            );
        vec![message]
    }

    fn handle_black_ball_map_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        if selection == 7 {
            return Vec::new();
        }
        if selection > 6 {
            return Self::notice("Lựa chọn hành tinh Sao Đen không hợp lệ");
        }
        if black_ball_clock(unix_time_millis()).phase == BlackBallPhase::Closed {
            return Self::notice("Đại chiến Sao Đen đã đóng, hẹn gặp lại lúc 20:00");
        }
        let map_id = MapId(BLACK_BALL_FIRST_MAP + i16::try_from(selection).unwrap_or_default());
        let messages = self.handle_npc_map_change(session, player, map_id);
        if let Some((player_id, curr_map_id, zone_id, clan_id)) =
            self.active_player_zone_identity(session.id)
            && curr_map_id == map_id
        {
            self.assign_black_ball_entry_flag_for(player_id, curr_map_id, zone_id, clan_id);
        }
        messages
    }

    fn handle_goku_ssj2_yardrat_reward(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi nhận võ phục Yardrat");
            };
            let mut candidate = active.as_ref().clone();
            if let Err(available) =
                consume_incremental_option_points(&mut candidate, ItemTemplateId(590), 31, 9_999)
            {
                return Self::notice(&format!("Cần đủ 9.999 bí kíp Yardrat, hiện có {available}"));
            }
            let reward_id = ItemTemplateId(592 + i16::from(gender_code(candidate.gender)));
            if !self.catalog().items.contains_key(&reward_id) {
                return Self::notice("Dữ liệu võ phục Yardrat theo hành tinh bị thiếu");
            }
            if let Err(error) = insert_inventory_reward(
                &self.catalog(),
                &mut candidate,
                reward_id,
                1,
                vec![
                    ItemOption {
                        option_id: 47,
                        param: 400,
                    },
                    ItemOption {
                        option_id: 97,
                        param: 10,
                    },
                    ItemOption {
                        option_id: 14,
                        param: 15,
                    },
                    ItemOption {
                        option_id: 147,
                        param: 30,
                    },
                    ItemOption {
                        option_id: 108,
                        param: 10,
                    },
                ],
                now_ms,
            ) {
                return Self::notice(error);
            }
            if let Err(error) = candidate.validate() {
                return Self::notice(&format!("Không thể nhận võ phục Yardrat: {error}"));
            }
            **active = candidate.clone();
            candidate
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "yardrat_reward_bag", &error),
        };
        let mut messages = vec![bag];
        messages.extend(Self::notice("Bạn nhận được võ phục của người Yardrat"));
        messages
    }

    fn handle_duong_tang_unseal_reward(&self, session: SessionContext) -> Vec<Message> {
        const SEAL_ITEMS: [ItemTemplateId; 4] = [
            ItemTemplateId(537),
            ItemTemplateId(538),
            ItemTemplateId(539),
            ItemTemplateId(540),
        ];

        let now_ms = unix_time_millis();
        let (player, reward_name) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi giải phong ấn");
            };
            let mut candidate = active.as_ref().clone();
            let missing = SEAL_ITEMS
                .iter()
                .filter_map(|template_id| {
                    let available = inventory_template_quantity(&candidate, *template_id);
                    (available < 10).then_some((template_id.0, 10 - available))
                })
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                let detail = missing
                    .iter()
                    .map(|(template_id, amount)| format!("#{template_id} thiếu {amount}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Self::notice(&format!("Cần đủ 10 cái mỗi loại chữ: {detail}"));
            }
            for template_id in SEAL_ITEMS {
                consume_inventory_template(&mut candidate, template_id, 10);
            }

            let catalog = self.catalog();
            let reward_id = ItemTemplateId(544 + i16::from(gender_code(candidate.gender)));
            let Some(reward_template) = catalog.items.get(&reward_id) else {
                return Self::notice("Dữ liệu cải trang Tôn Ngộ Không theo hành tinh bị thiếu");
            };
            let reward_name = reward_template.name.clone();
            let mut seed = unix_time_nanos()
                ^ session.id.rotate_left(17)
                ^ candidate.id.0.unsigned_abs().rotate_left(39);
            let options = vec![
                ItemOption {
                    option_id: 50,
                    param: seeded_range_i32(&mut seed, 20, 35),
                },
                ItemOption {
                    option_id: 94,
                    param: seeded_range_i32(&mut seed, 10, 20),
                },
                ItemOption {
                    option_id: 77,
                    param: seeded_range_i32(&mut seed, 20, 35),
                },
                ItemOption {
                    option_id: 103,
                    param: seeded_range_i32(&mut seed, 20, 35),
                },
                ItemOption {
                    option_id: 101,
                    param: seeded_range_i32(&mut seed, 50, 100),
                },
                ItemOption {
                    option_id: 114,
                    param: seeded_range_i32(&mut seed, 50, 100),
                },
                ItemOption {
                    option_id: 106,
                    param: 0,
                },
                ItemOption {
                    option_id: 93,
                    param: 3,
                },
                ItemOption {
                    option_id: 174,
                    param: 2_025,
                },
            ];
            if let Err(error) = insert_inventory_reward(
                &self.catalog(),
                &mut candidate,
                reward_id,
                1,
                options,
                now_ms,
            ) {
                return Self::notice(error);
            }
            if let Err(error) = candidate.validate() {
                return Self::notice(&format!("Không thể nhận quà giải phong ấn: {error}"));
            }
            **active = candidate.clone();
            (candidate, reward_name)
        };

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => {
                return Self::protocol_failure(session, "duong_tang_reward_bag", &error);
            }
        };
        let mut messages = vec![bag];
        messages.extend(Self::notice(&format!("Bạn nhận được: {reward_name}")));
        messages
    }

    fn handle_power_limit_upgrade(
        &self,
        session: SessionContext,
        upgrade_pet: bool,
    ) -> Vec<Message> {
        const COST: i64 = 500_000_000;

        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi nâng giới hạn sức mạnh");
            };
            let mut candidate = active.as_ref().clone();
            let current_limit = if upgrade_pet {
                let Some(pet) = candidate.pet.as_ref() else {
                    return Self::notice("Bạn chưa có đệ tử");
                };
                pet.limit_power
            } else {
                candidate.limit_power
            };
            let Ok(current_index) = usize::try_from(current_limit) else {
                return Self::notice("Giới hạn sức mạnh hiện tại không hợp lệ");
            };
            if current_index.saturating_add(1) >= self.catalog().power_limits.len() {
                return Self::notice(if upgrade_pet {
                    "Giới hạn sức mạnh của đệ tử đã đạt tối đa"
                } else {
                    "Giới hạn sức mạnh của bạn đã đạt tối đa"
                });
            }
            if candidate.gold < COST {
                return Self::notice(&format!(
                    "Bạn còn thiếu {} vàng để nâng giới hạn sức mạnh",
                    COST.saturating_sub(candidate.gold)
                ));
            }

            candidate.gold -= COST;
            if upgrade_pet {
                if let Some(pet) = candidate.pet.as_mut() {
                    pet.limit_power = pet.limit_power.saturating_add(1);
                }
            } else {
                candidate.limit_power = candidate.limit_power.saturating_add(1);
            }
            if let Err(error) = candidate.validate() {
                return Self::notice(&format!("Không thể nâng giới hạn sức mạnh: {error}"));
            }
            **active = candidate.clone();
            candidate
        };

        let mut messages = vec![encode_currency(&player, self.client_version(session.id))];
        if upgrade_pet {
            match encode_pet_information(&self.catalog(), &player, self.client_version(session.id))
            {
                Ok(pet_messages) => messages.extend(pet_messages),
                Err(error) => {
                    return Self::protocol_failure(session, "power_limit_pet_info", &error);
                }
            }
            messages.extend(Self::notice(
                "Giới hạn sức mạnh của đệ tử đã được tăng lên 1 bậc",
            ));
        } else {
            messages.push(encode_player_stats(&player));
            messages.extend(Self::notice(
                "Giới hạn sức mạnh của bạn đã được tăng lên 1 bậc",
            ));
        }
        messages
    }

    #[allow(clippy::too_many_lines)]
    fn handle_whis_special_skill_training(&self, session: SessionContext) -> Vec<Message> {
        const BOOK: ItemTemplateId = ItemTemplateId(1_229);
        const GOLD_COST: i64 = 10_000_000;
        const GEM_COST: i64 = 99;
        const POWER_REQUIRED: i64 = 60_000_000_000;

        let (player, skill_template_id, skill_id, success, learned_new, consumed_books) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Cần đăng nhập trước khi học tuyệt kỹ với Whis");
            };
            let mut candidate = active.as_ref().clone();
            if candidate.power < POWER_REQUIRED {
                return Self::notice("Cần ít nhất 60 tỷ sức mạnh để học tuyệt kỹ");
            }
            if candidate.gold < GOLD_COST {
                return Self::notice("Cần 10.000.000 vàng để học tuyệt kỹ");
            }
            if candidate.gems < GEM_COST {
                return Self::notice("Cần 99 ngọc xanh để học tuyệt kỹ");
            }

            let skill_template_id = match candidate.gender {
                Gender::Earth => SkillTemplateId(24),
                Gender::Namek => SkillTemplateId(26),
                Gender::Saiyan => SkillTemplateId(25),
            };
            let existing_index = candidate
                .skills
                .iter()
                .position(|skill| skill.template_id == skill_template_id);
            let learned_new = existing_index
                .and_then(|index| candidate.skills.get(index))
                .is_none_or(|skill| skill.point == 0);
            if let Some(skill) = existing_index.and_then(|index| candidate.skills.get(index))
                && skill.point > 0
            {
                if skill.current_level < 1_000 {
                    return Self::notice("Tuyệt kỹ chưa đạt 1.000 điểm thành thạo để nâng cấp");
                }
                if skill.point >= 9 {
                    return Self::notice("Tuyệt kỹ đã đạt cấp tối đa");
                }
            }

            let required_books = if learned_new { 9_999 } else { 999 };
            let available_books = inventory_template_quantity(&candidate, BOOK);
            if available_books < required_books {
                return Self::notice(&format!(
                    "Còn thiếu {} Bí kíp tuyệt kỹ",
                    required_books - available_books
                ));
            }
            let target_point = if learned_new {
                1
            } else {
                existing_index
                    .and_then(|index| candidate.skills.get(index))
                    .map_or(1, |skill| skill.point.saturating_add(1))
            };
            let catalog = self.catalog();
            let Some((_, skill_level)) = catalog.skill_level(
                gender_code(candidate.gender),
                skill_template_id,
                target_point,
            ) else {
                return Self::notice("Dữ liệu cấp tuyệt kỹ của hành tinh này bị thiếu");
            };
            let skill_id = skill_level.skill_id;
            let mut seed = unix_time_nanos()
                ^ session.id.rotate_left(23)
                ^ candidate.id.0.unsigned_abs().rotate_left(43);
            let success_denominator = if learned_new { 15 } else { 30 };
            let success = seeded_range_i32(&mut seed, 1, success_denominator) == 1;
            let consumed_books = if success { required_books } else { 99 };

            consume_inventory_template(&mut candidate, BOOK, consumed_books);
            candidate.gold -= GOLD_COST;
            candidate.gems -= GEM_COST;
            if success {
                if let Some(index) = existing_index {
                    if let Some(skill) = candidate.skills.get_mut(index) {
                        skill.point = target_point;
                        skill.current_level = 0;
                    }
                } else {
                    candidate.skills.push(LearnedSkill {
                        template_id: skill_template_id,
                        point: target_point,
                        last_used_at_ms: 0,
                        current_level: 0,
                    });
                }
            }
            if let Err(error) = candidate.validate() {
                return Self::notice(&format!("Không thể học tuyệt kỹ: {error}"));
            }
            **active = candidate.clone();
            (
                candidate,
                skill_template_id,
                skill_id,
                success,
                learned_new,
                consumed_books,
            )
        };

        if success
            && let Some(skill) = self.active_skill(&player, skill_template_id)
            && let Err(error) = self.world.execute(WorldCommand::LearnSkill {
                player_id: player.id,
                skill,
            })
        {
            logging::event(
                Level::Warn,
                "world",
                "whis_skill_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }

        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "whis_skill_bag", &error),
        };
        let mut messages = vec![encode_currency(&player, self.client_version(session.id))];
        if success {
            messages.push(encode_skill_book_result(skill_id, learned_new));
            messages.extend(Self::notice(if learned_new {
                "Học tuyệt kỹ thành công!"
            } else {
                "Nâng tuyệt kỹ thành công!"
            }));
        } else {
            messages.extend(Self::notice(&format!(
                "Tư chất kém! Đã tiêu hao {consumed_books} Bí kíp tuyệt kỹ"
            )));
        }
        messages.push(bag);
        messages.extend(self.personal_drop_update_messages(session, &player));
        messages
    }

    fn handle_open_santa_checkin(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let streak = {
            let scheduled = self.scheduled.lock().expect("scheduled lock poisoned");
            scheduled
                .daily_checkins
                .get(&player.account_id.0)
                .map_or(0, |(st, _)| *st)
        };
        let text = format!(
            "|7| [Điểm danh hàng ngày để nhận về những phần quà vô cùng hấp dẫn]\n|0| Bạn đã điểm danh được: {streak} ngày"
        );
        let message = match encode_npc_menu(npc, &text, ["Đồng ý", "Không"]) {
            Ok(msg) => msg,
            Err(e) => return Self::protocol_failure(session, "santa_checkin_menu", &e),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::SantaCheckin,
                },
            );
        vec![message]
    }

    fn handle_santa_checkin_confirm(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let day = black_ball_clock(now_ms).day;
        let Some(player) = self.active_player(session.id) else {
            return Vec::new();
        };

        {
            let mut scheduled = self.scheduled.lock().expect("scheduled lock poisoned");
            if let Some((_, last_day)) = scheduled.daily_checkins.get(&player.account_id.0) {
                if *last_day == day {
                    return Self::notice("Bạn đã điểm danh hôm nay rồi");
                }
            }

            let next_streak = scheduled
                .daily_checkins
                .get(&player.account_id.0)
                .map_or(1, |(st, _)| st + 1);
            scheduled
                .daily_checkins
                .insert(player.account_id.0, (next_streak, day));
        }

        let (gold_reward, gem_reward) = (200_000, 5);
        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            active.gold = active
                .gold
                .saturating_add(gold_reward)
                .min(nro_domain::MAX_GAME_VALUE);
            active.gems = active
                .gems
                .saturating_add(gem_reward)
                .min(nro_domain::MAX_GAME_VALUE);
            active.as_ref().clone()
        };

        let mut responses = Vec::new();
        responses.push(encode_currency(&updated, self.client_version(session.id)));
        responses.extend(Self::notice(&format!(
            "Điểm danh thành công! Bạn nhận được {gold_reward} vàng và {gem_reward} ngọc."
        )));
        responses
    }

    fn handle_open_buyback(
        &self,
        _session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let scheduled = self.scheduled.lock().expect("scheduled lock poisoned");
        let count = scheduled
            .player_sold_items
            .get(&player.id)
            .map_or(0, Vec::len);
        if count == 0 {
            return Self::notice("Bạn chưa có vật phẩm nào đã bán để mua lại.");
        }
        Self::notice(&format!(
            "Bạn hiện có {count} vật phẩm trong danh sách mua lại."
        ))
    }

    fn handle_open_achievement(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let entries = vec![
            AchievementEntry {
                info1: "Gia nhập Vệ Binh".to_owned(),
                info2: format!("Đạt cấp Vệ Binh ({}/340000)", player.power.min(340_000)),
                money: 1,
                is_finish: player.power >= 340_000,
                is_receive: false,
            },
            AchievementEntry {
                info1: "Sức mạnh siêu cấp".to_owned(),
                info2: format!("Đạt cấp 1.5M ({}/1500000)", player.power.min(1_500_000)),
                money: 50,
                is_finish: player.power >= 1_500_000,
                is_receive: false,
            },
            AchievementEntry {
                info1: "Nông dân chăm chỉ".to_owned(),
                info2: format!(
                    "Cây đậu thần đạt cấp 5 ({}/5)",
                    player.magic_tree.level.min(5)
                ),
                money: 20,
                is_finish: player.magic_tree.level >= 5,
                is_receive: false,
            },
            AchievementEntry {
                info1: "Trăm trận trăm thắng".to_owned(),
                info2: "Thắng 100 người khác nhau (0/100)".to_owned(),
                money: 20,
                is_finish: false,
                is_receive: false,
            },
            AchievementEntry {
                info1: "Nội công cao cường".to_owned(),
                info2: "Chưởng 2.000 phát (0/2000)".to_owned(),
                money: 10,
                is_finish: false,
                is_receive: false,
            },
        ];
        match encode_achievement_list(&entries) {
            Ok(msg) => vec![msg],
            Err(err) => Self::protocol_failure(session, "open_achievement", &err),
        }
    }

    fn handle_commeson_challenge(
        &self,
        _session: SessionContext,
        _player: &PlayerSnapshot,
    ) -> Vec<Message> {
        Self::notice("Khiêu chiến Commeson đã sẵn sàng! Hãy tiến vào khu vực chiến đấu.")
    }

    fn handle_bong_tai_upgrade_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(_) = player.inventory.iter().find(|it| it.template_id.0 == 454) else {
            return Self::notice("Cần 1 bông tai Porata cấp 1 (item 454)");
        };
        let available_shards: i32 = player
            .inventory
            .iter()
            .filter(|it| it.template_id.0 == 933)
            .map(|it| {
                it.options.iter().find(|opt| opt.option_id == 31).map_or(
                    i32::try_from(it.quantity.max(0)).unwrap_or(i32::MAX),
                    |opt| {
                        opt.param
                            .max(0)
                            .saturating_mul(i32::try_from(it.quantity.max(1)).unwrap_or(i32::MAX))
                    },
                )
            })
            .fold(0, i32::saturating_add);

        if available_shards == 0 {
            return Self::notice("Cần 9999 Mảnh vỡ bông tai (item 933)");
        }
        if available_shards < 9999 {
            return Self::notice(&format!(
                "Còn thiếu {} Mảnh vỡ bông tai",
                9999 - available_shards
            ));
        }
        if player.gold < 5_000_000 || player.gems < 20 {
            return Self::notice("Cần 5.000.000 vàng và 20 ngọc để nâng cấp");
        }

        let now_ms = unix_time_millis();
        let mut seed = unix_time_nanos() ^ session.id.rotate_left(19);
        let success = seeded_range_i32(&mut seed, 0, 100) < 50;

        let res = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold -= 5_000_000;
            candidate.gems -= 20;
            if success {
                let _ = consume_incremental_option_or_quantity(
                    &mut candidate,
                    ItemTemplateId(933),
                    31,
                    9999,
                );
                consume_inventory_template(&mut candidate, ItemTemplateId(454), 1);
                if let Err(err) = insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    ItemTemplateId(921),
                    1,
                    Vec::new(),
                    now_ms,
                ) {
                    return Self::notice(err);
                }
            } else {
                let _ = consume_incremental_option_or_quantity(
                    &mut candidate,
                    ItemTemplateId(933),
                    31,
                    99,
                );
            }
            active.replace_dirty(candidate.clone());
            success
        };

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "bong_tai_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        if res {
            responses.extend(Self::notice(
                "Chúc mừng bạn đã nâng cấp thành công Bông tai Porata cấp 2!",
            ));
        } else {
            responses.extend(Self::notice(
                "Nâng cấp thất bại! Bạn bị mất 99 mảnh vỡ bông tai.",
            ));
        }
        responses
    }

    fn handle_bong_tai_stats_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(_) = player.inventory.iter().find(|it| it.template_id.0 == 921) else {
            return Self::notice("Cần 1 bông tai Porata cấp 2 (item 921)");
        };
        let Some(manh_hon) = player.inventory.iter().find(|it| it.template_id.0 == 934) else {
            return Self::notice("Cần 99 Mảnh hồn porata (item 934)");
        };
        let Some(_) = player.inventory.iter().find(|it| it.template_id.0 == 935) else {
            return Self::notice("Cần 1 Đá xanh lam (item 935)");
        };
        if manh_hon.quantity < 99 {
            return Self::notice(&format!(
                "Còn thiếu {} Mảnh hồn porata",
                99 - manh_hon.quantity
            ));
        }
        if player.gems < 250 {
            return Self::notice("Cần 250 ngọc để mở chỉ số bông tai");
        }

        let mut seed = unix_time_nanos() ^ session.id.rotate_left(29);
        let success = seeded_range_i32(&mut seed, 0, 100) < 50;

        let res = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            let mut candidate = active.as_ref().clone();
            candidate.gems -= 250;
            consume_inventory_template(&mut candidate, ItemTemplateId(934), 99);
            consume_inventory_template(&mut candidate, ItemTemplateId(935), 1);
            if success {
                if let Some(bt) = candidate
                    .inventory
                    .iter_mut()
                    .find(|it| it.template_id.0 == 921)
                {
                    let opt_id = match seeded_range_i32(&mut seed, 0, 3) {
                        0 => 50,
                        1 => 77,
                        2 => 103,
                        _ => 93,
                    };
                    bt.options.push(ItemOption {
                        option_id: opt_id,
                        param: 5,
                    });
                }
            }
            active.replace_dirty(candidate.clone());
            success
        };

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "bong_tai_stats_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        if res {
            responses.extend(Self::notice("Mở chỉ số Bông tai Porata cấp 2 thành công!"));
        } else {
            responses.extend(Self::notice("Nâng cấp thất bại!"));
        }
        responses
    }

    fn handle_che_tao_thien_su_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(manh_ts) = player
            .inventory
            .iter()
            .find(|it| (1066..=1070).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 999 Mảnh Thiên Sứ (items 1066..=1070)");
        };
        if manh_ts.quantity < 999 {
            return Self::notice(&format!(
                "Còn thiếu {} Mảnh Thiên Sứ",
                999 - manh_ts.quantity
            ));
        }
        if player.gold < 200_000_000 {
            return Self::notice("Phí nâng cấp: 200 triệu vàng");
        }

        let now_ms = unix_time_millis();
        let target_ts_id = ItemTemplateId(1048 + i16::from(gender_code(player.gender)));
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold -= 200_000_000;
            consume_inventory_template(&mut candidate, manh_ts.template_id, 999);
            let options = vec![
                ItemOption {
                    option_id: 50,
                    param: 25,
                },
                ItemOption {
                    option_id: 77,
                    param: 25,
                },
                ItemOption {
                    option_id: 103,
                    param: 25,
                },
            ];
            if let Err(err) = insert_inventory_reward(
                &self.catalog(),
                &mut candidate,
                target_ts_id,
                1,
                options,
                now_ms,
            ) {
                return Self::notice(err);
            }
            active.replace_dirty(candidate.clone());
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "thien_su_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        responses.extend(Self::notice(
            "Chúc mừng bạn đã chế tạo thành công trang bị Thiên Sứ!",
        ));
        responses
    }

    fn handle_training_action(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if player.map_id == MapId(46) && (player.main_task.id, player.main_task.index) == (10, 0) {
            if self.ensure_karin_quest_boss_spawned(
                player,
                crate::world_bosses::THAN_MEO_KARIN_BOSS_ID,
            ) {
                let avatar = self
                    .catalog()
                    .npcs
                    .get(&NpcTemplateId(18))
                    .map(|npc| npc.avatar);
                let mut responses = Vec::new();
                if let Ok(tutorial) = encode_tutorial(
                    TUTORIAL_NPC_CON_MEO,
                    "Ta sẽ đánh hết sức! Hãy đánh thắng ta để chứng minh thực lực rồi xuống Rừng Karin tiêu diệt Tàu Pảy Pảy!",
                    avatar,
                ) {
                    responses.push(tutorial);
                }
                return responses;
            }
            return Self::notice("Không thể gọi Thần Mèo Karin lúc này, hãy thử lại!");
        }
        let now_ms = unix_time_millis();
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            active.item_time.activate_auto_training(1_440, now_ms);
            active.practice_mut().auto_train_registered = true;
            active.practice_mut().auto_train_map_id = active.map_id.0;
        }

        let mut responses = vec![encode_auto_training_status(true)];
        if let Ok(tutorial) = encode_tutorial(
            TUTORIAL_NPC_CON_MEO,
            "Từ giờ, sau hơn 30 phút ngoại tuyến con sẽ được tự động luyện tập",
            None,
        ) {
            responses.push(tutorial);
        }
        responses
    }

    fn handle_open_keo_bua_bao_stake(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            npc,
            "Hãy chọn mức cược Kéo Búa Bao:",
            ["1 Tr vàng", "5 Tr vàng", "10 Tr vàng", "Từ chối"],
        ) {
            Ok(msg) => msg,
            Err(e) => return Self::protocol_failure(session, "kbb_stake_menu", &e),
        };
        self.open_npc_menus
            .lock()
            .expect("open menus lock poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::MinigameKeoBuaBaoStake,
                },
            );
        vec![message]
    }

    fn handle_keo_bua_bao_stake_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        selection: usize,
    ) -> Vec<Message> {
        let stake = match selection {
            0 => 1_000_000,
            1 => 5_000_000,
            2 => 10_000_000,
            _ => return Vec::new(),
        };

        if player.gold < stake {
            return Self::notice("Bạn không đủ vàng để đặt cược mức này!");
        }

        let message = match encode_npc_menu(
            npc,
            &format!("Mức cược: {} vàng. Hãy chọn Kéo, Búa hoặc Bao:", stake),
            ["Kéo", "Búa", "Bao", "Từ chối"],
        ) {
            Ok(msg) => msg,
            Err(e) => return Self::protocol_failure(session, "kbb_hand_menu", &e),
        };
        self.open_npc_menus
            .lock()
            .expect("open menus lock poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::MinigameKeoBuaBaoHand { stake },
                },
            );
        vec![message]
    }

    fn handle_keo_bua_bao_play(
        &self,
        session: SessionContext,
        stake: i64,
        selection: usize,
    ) -> Vec<Message> {
        if selection > 2 {
            return Vec::new();
        }
        let Some(player) = self.active_player(session.id) else {
            return Vec::new();
        };
        if player.gold < stake {
            return Self::notice("Bạn không đủ vàng để đặt cược!");
        }

        let mut seed = unix_time_nanos() ^ session.id.rotate_left(11);
        let server_hand = seeded_range_i32(&mut seed, 0, 2) as usize;
        let server_hand_name = match server_hand {
            0 => "Kéo",
            1 => "Búa",
            _ => "Bao",
        };

        let outcome = if selection == server_hand {
            0 // Tie
        } else if (selection == 0 && server_hand == 2)
            || (selection == 1 && server_hand == 0)
            || (selection == 2 && server_hand == 1)
        {
            1 // Win
        } else {
            -1 // Lose
        };

        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            if outcome == 1 {
                active.gold = active.gold.saturating_add(stake);
            } else if outcome == -1 {
                active.gold = active.gold.saturating_sub(stake);
            }
            active.as_ref().clone()
        };

        let mut responses = Vec::new();
        responses.push(encode_currency(&updated, self.client_version(session.id)));
        let notice = match outcome {
            1 => format!("Thắng rồi! Đối thủ ra {server_hand_name}. Bạn nhận được {stake} vàng!"),
            0 => format!("Hòa nhau! Đối thủ cũng ra {server_hand_name}. Bạn nhận lại tiền cược."),
            _ => format!("Thua rồi! Đối thủ ra {server_hand_name}. Bạn mất {stake} vàng."),
        };
        responses.extend(Self::notice(&notice));
        responses
    }

    fn handle_quy_lao_doi_phieu_selection(
        &self,
        session: SessionContext,
        selection: usize,
    ) -> Vec<Message> {
        let req_amount = match selection {
            0 => 30,
            1 => 50,
            _ => return Vec::new(),
        };

        let now_ms = unix_time_millis();
        let phieu_id = ItemTemplateId(1194);
        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let available = inventory_template_quantity(active.as_ref(), phieu_id);
            if available < req_amount {
                return Self::notice(&format!(
                    "Cần ít nhất {req_amount} Phiếu Bé Ngoan để đổi quà!"
                ));
            }
            let mut candidate = active.as_ref().clone();
            consume_inventory_template(&mut candidate, phieu_id, req_amount);
            if selection == 0 {
                let options = vec![
                    ItemOption {
                        option_id: 50,
                        param: 10,
                    },
                    ItemOption {
                        option_id: 77,
                        param: 10,
                    },
                    ItemOption {
                        option_id: 103,
                        param: 10,
                    },
                    ItemOption {
                        option_id: 93,
                        param: 15,
                    },
                ];
                if let Err(err) = insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    ItemTemplateId(1140),
                    1,
                    options,
                    now_ms,
                ) {
                    return Self::notice(err);
                }
            } else {
                let options = vec![ItemOption {
                    option_id: 174,
                    param: 2025,
                }];
                if let Err(err) = insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    ItemTemplateId(1195),
                    1,
                    options.clone(),
                    now_ms,
                ) {
                    return Self::notice(err);
                }
                if let Err(err) = insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    ItemTemplateId(1196),
                    1,
                    options,
                    now_ms,
                ) {
                    return Self::notice(err);
                }
            }
            active.replace_dirty(candidate.clone());
            candidate
        };

        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &updated) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "doi_phieu_bag", &err),
        }
        responses.extend(Self::notice(
            "Đổi thành công! Bạn đã nhận được quà bé ngoan.",
        ));
        responses
    }

    fn handle_skh_normal_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(huy_diet) = player
            .inventory
            .iter()
            .find(|it| (650..=662).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 1 trang bị Hủy Diệt (item 650..=662)");
        };
        let Some(_) = player.inventory.iter().find(|it| it.template_id.0 == 1742) else {
            return Self::notice("Cần 1 viên Đá Kích Hoạt (item 1742)");
        };
        if player.gold < 500_000_000 {
            return Self::notice("Cần 500.000.000 vàng để cường hóa kích hoạt");
        }

        let target_slot = huy_diet.slot;
        let opt_id = match player.gender {
            Gender::Earth => 129,
            Gender::Namek => 131,
            Gender::Saiyan => 135,
        };

        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold -= 500_000_000;
            consume_inventory_template(&mut candidate, ItemTemplateId(1742), 1);
            if let Some(item) = candidate
                .inventory
                .iter_mut()
                .find(|it| it.slot == target_slot)
            {
                item.options.push(ItemOption {
                    option_id: opt_id,
                    param: 0,
                });
            }
            active.replace_dirty(candidate);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "skh_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        responses.extend(Self::notice(
            "Chúc mừng bạn đã cường hóa thành công trang bị Kích Hoạt!",
        ));
        responses
    }

    fn handle_chan_menh_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(chan_menh) = player
            .inventory
            .iter()
            .find(|it| (1733..=1740).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 1 Chân Mệnh cấp 1-8 (item 1733..=1740)");
        };
        let Some(da_ngu_sac) = player.inventory.iter().find(|it| it.template_id.0 == 674) else {
            return Self::notice("Cần 99 Đá Ngũ Sắc (item 674)");
        };
        let Some(xu) = player.inventory.iter().find(|it| it.template_id.0 == 1705) else {
            return Self::notice("Cần 5 Xu (item 1705)");
        };
        if da_ngu_sac.quantity < 99 || xu.quantity < 5 {
            return Self::notice("Không đủ nguyên liệu nâng cấp Chân Mệnh!");
        }

        let mut seed = unix_time_nanos() ^ session.id.rotate_left(13);
        let success = seeded_range_i32(&mut seed, 0, 100) < 40;
        let target_slot = chan_menh.slot;
        let next_id = chan_menh.template_id.0 + 1;

        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let mut candidate = active.as_ref().clone();
            consume_inventory_template(&mut candidate, ItemTemplateId(674), 99);
            consume_inventory_template(&mut candidate, ItemTemplateId(1705), 5);
            if success {
                if let Some(item) = candidate
                    .inventory
                    .iter_mut()
                    .find(|it| it.slot == target_slot)
                {
                    item.template_id = ItemTemplateId(next_id);
                }
            }
            active.replace_dirty(candidate);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "chan_menh_bag", &err),
        }
        if success {
            responses.extend(Self::notice("Nâng cấp Chân Mệnh thành công!"));
        } else {
            responses.extend(Self::notice("Nâng cấp Chân Mệnh thất bại!"));
        }
        responses
    }

    fn handle_tinh_an_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(huy_diet) = player
            .inventory
            .iter()
            .find(|it| (650..=662).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 1 trang bị Hủy Diệt (item 650..=662)");
        };
        let Some(da_an) = player
            .inventory
            .iter()
            .find(|it| (1724..=1726).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 99 Đá Ngũ Sắc / Đá Ấn (item 1724..=1726)");
        };
        if da_an.quantity < 99 {
            return Self::notice(&format!("Còn thiếu {} Đá Ấn để đục", 99 - da_an.quantity));
        }

        let target_slot = huy_diet.slot;
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let mut candidate = active.as_ref().clone();
            consume_inventory_template(&mut candidate, da_an.template_id, 99);
            if let Some(item) = candidate
                .inventory
                .iter_mut()
                .find(|it| it.slot == target_slot)
            {
                item.options.push(ItemOption {
                    option_id: 34,
                    param: 5,
                });
            }
            active.replace_dirty(candidate);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "tinh_an_bag", &err),
        }
        responses.extend(Self::notice("Chúc mừng bạn đã đục ấn trang bị thành công!"));
        responses
    }

    fn handle_cuong_hoa_lo_sao_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(trang_bi) = player.inventory.iter().find(|it| {
            it.options
                .iter()
                .any(|opt| opt.option_id == EQUIPMENT_STAR_COUNT_OPTION_ID && opt.param >= 8)
        }) else {
            return Self::notice("Cần 1 trang bị có ô Sao Pha Lê thứ 8 trở lên chưa cường hóa");
        };
        let Some(hematite) = player
            .inventory
            .iter()
            .find(|it| it.template_id.0 == 1423 || it.template_id.0 == 1441)
        else {
            return Self::notice("Cần 1 Đá Hematite (item 1423 hoặc 1441)");
        };
        let Some(_) = player.inventory.iter().find(|it| it.template_id.0 == 1438) else {
            return Self::notice("Cần 1 Dùi đục (item 1438)");
        };
        if player.gems < 50 {
            return Self::notice("Cần 50 ngọc để cường hóa lỗ sao pha lê");
        }

        let target_slot = trang_bi.slot;
        let mut seed = unix_time_nanos() ^ session.id.rotate_left(17);
        let success = seeded_range_i32(&mut seed, 0, 100) < 50;

        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let mut candidate = active.as_ref().clone();
            candidate.gems -= 50;
            consume_inventory_template(&mut candidate, hematite.template_id, 1);
            if success {
                if let Some(item) = candidate
                    .inventory
                    .iter_mut()
                    .find(|it| it.slot == target_slot)
                {
                    if let Some(opt) = item.options.iter_mut().find(|o| o.option_id == 228) {
                        opt.param = opt.param.saturating_add(1);
                    } else {
                        item.options.push(ItemOption {
                            option_id: 228,
                            param: 8,
                        });
                    }
                }
            }
            active.replace_dirty(candidate);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "cuong_hoa_lo_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        if success {
            responses.extend(Self::notice("Cường hóa lỗ Sao Pha Lê thành công!"));
        } else {
            responses.extend(Self::notice("Cường hóa thất bại!"));
        }
        responses
    }

    fn handle_danh_bong_sao_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(c2) = player
            .inventory
            .iter()
            .find(|it| (1416..=1422).contains(&it.template_id.0))
        else {
            return Self::notice("Cần 2 viên Sao Pha Lê cấp 2 cùng màu");
        };
        if c2.quantity < 2 {
            return Self::notice("Cần ít nhất 2 viên Sao Pha Lê cấp 2 cùng màu");
        }
        let Some(da_mai) = player.inventory.iter().find(|it| it.template_id.0 == 1439) else {
            return Self::notice("Cần 1 Đá mài (item 1439)");
        };
        if player.gold < 100_000_000 {
            return Self::notice("Cần 100.000.000 vàng để đánh bóng sao pha lê");
        }

        let now_ms = unix_time_millis();
        let mut seed = unix_time_nanos() ^ session.id.rotate_left(23);
        let success = seeded_range_i32(&mut seed, 0, 100) < 30;
        let polished_id = ItemTemplateId(c2.template_id.0 + 10);

        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold -= 100_000_000;
            consume_inventory_template(&mut candidate, c2.template_id, 2);
            consume_inventory_template(&mut candidate, da_mai.template_id, 1);
            if success {
                if let Err(err) = insert_inventory_reward(
                    &self.catalog(),
                    &mut candidate,
                    polished_id,
                    1,
                    Vec::new(),
                    now_ms,
                ) {
                    return Self::notice(err);
                }
            }
            active.replace_dirty(candidate);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "danh_bong_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        if success {
            responses.extend(Self::notice(
                "Đánh bóng Sao Pha Lê thành công! Bạn nhận được Sao Pha Lê Lấp Lánh.",
            ));
        } else {
            responses.extend(Self::notice("Đánh bóng thất bại! Bạn bị mất nguyên liệu."));
        }
        responses
    }

    fn handle_upgrade_item_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        item_indices: &[i8],
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let mut eq_opt = None;
        let mut stone_opt = None;

        for &idx in item_indices {
            if let Ok(slot) = usize::try_from(idx) {
                if let Some(it) = player
                    .inventory
                    .iter()
                    .find(|i| usize::from(i.slot) == slot)
                {
                    if let Some(tmpl) = catalog.items.get(&it.template_id) {
                        if tmpl.item_type < 5 && eq_opt.is_none() {
                            eq_opt = Some(it.clone());
                        } else if tmpl.item_type == 14
                            && (220..=224).contains(&it.template_id.0)
                            && stone_opt.is_none()
                        {
                            stone_opt = Some(it.clone());
                        }
                    }
                }
            }
        }

        let (eq, stone) = match (eq_opt, stone_opt) {
            (Some(e), Some(s)) => (e, s),
            _ => return Self::notice("Cần 1 trang bị và đúng loại đá nâng cấp"),
        };

        let eq_type = catalog.items.get(&eq.template_id).unwrap().item_type;
        let expected_stone_id = match eq_type {
            0 => 223,
            1 => 222,
            2 => 224,
            3 => 221,
            4 => 220,
            _ => return Self::notice("Trang bị không thể nâng cấp"),
        };

        if stone.template_id.0 != expected_stone_id {
            return Self::notice("Đá nâng cấp không phù hợp với trang bị này");
        }

        let level = eq
            .options
            .iter()
            .find(|o| o.option_id == 72)
            .map_or(0, |o| o.param);
        if level >= 8 {
            return Self::notice("Vật phẩm đã đạt cấp độ tối đa (+8), không thể nâng cấp nữa");
        }

        let da_needed = level + 1;
        if stone.quantity < i64::from(da_needed) {
            return Self::notice(&format!("Cần {da_needed} viên đá nâng cấp"));
        }

        let gold_cost = (level as i64 + 1) * 10_000;
        if player.gold < gold_cost {
            return Self::notice("Không đủ vàng để nâng cấp");
        }

        let ratios = [80, 50, 20, 10, 7, 5, 3, 1];
        let ratio = ratios[(level as usize).min(ratios.len() - 1)];

        let mut seed = unix_time_nanos()
            ^ session.id.rotate_left(17)
            ^ player.id.0.unsigned_abs().rotate_left(31)
            ^ (level as u64).rotate_left(43);
        let roll = seeded_range_i32(&mut seed, 1, 100);
        let success = roll <= ratio;

        let eq_slot = eq.slot;
        let stone_template = stone.template_id;

        let (updated, msg) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold = candidate.gold.saturating_sub(gold_cost);
            consume_inventory_template(&mut candidate, stone_template, i64::from(da_needed));

            let msg = if success {
                if let Some(target) = candidate.inventory.iter_mut().find(|it| it.slot == eq_slot) {
                    for opt in &mut target.options {
                        if matches!(opt.option_id, 0 | 6 | 7 | 14 | 22 | 23 | 27 | 28 | 47) {
                            opt.param = opt.param.saturating_add((opt.param * 10 / 100).max(1));
                        }
                    }
                    if let Some(opt72) = target.options.iter_mut().find(|o| o.option_id == 72) {
                        opt72.param += 1;
                    } else {
                        target.options.push(ItemOption {
                            option_id: 72,
                            param: 1,
                        });
                    }
                }
                encode_combine_success()
            } else {
                if matches!(level, 2 | 4 | 6 | 7) {
                    if let Some(target) =
                        candidate.inventory.iter_mut().find(|it| it.slot == eq_slot)
                    {
                        for opt in &mut target.options {
                            if matches!(opt.option_id, 0 | 6 | 7 | 14 | 22 | 23 | 27 | 28 | 47) {
                                opt.param = opt.param.saturating_sub(opt.param * 11 / 100);
                            }
                        }
                        if let Some(opt72) = target.options.iter_mut().find(|o| o.option_id == 72) {
                            opt72.param = opt72.param.saturating_sub(1);
                        }
                    }
                }
                encode_combine_fail()
            };

            active.replace_dirty(candidate.clone());
            (candidate, msg)
        };

        let mut responses = vec![msg];
        if let Ok(bag_msg) = encode_item_bag_update(&self.catalog(), &updated) {
            responses.push(bag_msg);
        }
        responses.push(encode_currency(&updated, self.client_version(session.id)));
        responses
    }

    fn handle_nhap_da_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        _item_indices: &[i8],
    ) -> Vec<Message> {
        let has_nuoc_phep = player
            .inventory
            .iter()
            .any(|it| it.template_id.0 == 226 && it.quantity >= 1);
        if !has_nuoc_phep {
            return Self::notice(
                "Cần có bình nước phép (item 226, mua tại Uron ở trạm tàu vũ trụ)",
            );
        }
        let manh_da_count = inventory_template_quantity(player, ItemTemplateId(225));
        if manh_da_count < 10 {
            return Self::notice("Cần ít nhất 10 Mảnh đá vụn (item 225)");
        }

        let now_ms = unix_time_millis();
        let mut seed = unix_time_nanos()
            ^ session.id.rotate_left(29)
            ^ player.id.0.unsigned_abs().rotate_left(13);
        let reward_stone_id = ItemTemplateId(220 + (seeded_range_i32(&mut seed, 0, 4) as i16));

        let (updated, stone_name) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let mut candidate = active.as_ref().clone();
            consume_inventory_template(&mut candidate, ItemTemplateId(225), 10);
            consume_inventory_template(&mut candidate, ItemTemplateId(226), 1);
            if let Err(err) = add_inventory_item_stack(
                &self.catalog(),
                &mut candidate,
                reward_stone_id,
                1,
                now_ms,
            ) {
                return Self::notice(err);
            }
            active.replace_dirty(candidate.clone());
            let name = self
                .catalog()
                .items
                .get(&reward_stone_id)
                .map_or("Đá nâng cấp", |t| t.name.as_str())
                .to_string();
            (candidate, name)
        };

        let mut responses = vec![encode_combine_success()];
        if let Ok(bag_msg) = encode_item_bag_update(&self.catalog(), &updated) {
            responses.push(bag_msg);
        }
        responses.extend(Self::notice(&format!(
            "Làm phép thành công! Bạn nhận được 1 {stone_name}."
        )));
        responses
    }

    fn handle_open_ngo_khong_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            NpcTemplateId(48),
            "|0|Chu mi nga\n",
            ["Tặng quả\nhồng đào", "Tặng quả\nhồng đào\nchín", "Từ chối"],
        ) {
            Ok(msg) => msg,
            Err(err) => return Self::protocol_failure(session, "ngo_khong_menu", &err),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(48),
                    context: OpenNpcMenuContext::NgoKhong,
                },
            );
        vec![message]
    }

    fn handle_ngo_khong_menu_selection(
        &self,
        session: SessionContext,
        _player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        let req_template_id = match selection {
            0 => ItemTemplateId(541),
            1 => ItemTemplateId(542),
            _ => return Vec::new(),
        };

        let now_ms = unix_time_millis();
        let (updated_player, reward_name) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let mut candidate = active.as_ref().clone();
            let available = inventory_template_quantity(&candidate, req_template_id);
            if available < 1 {
                return Self::notice("cần 1 quả hồng đào!");
            }
            consume_inventory_template(&mut candidate, req_template_id, 1);

            let mut seed = unix_time_nanos()
                ^ session.id.rotate_left(23)
                ^ candidate.id.0.unsigned_abs().rotate_left(41);
            let seal_id = ItemTemplateId(537 + (seeded_range_i32(&mut seed, 0, 3) as i16));
            if let Err(err) =
                add_inventory_item_stack(&self.catalog(), &mut candidate, seal_id, 1, now_ms)
            {
                return Self::notice(err);
            }

            let catalog = self.catalog();
            let reward_name = catalog
                .items
                .get(&seal_id)
                .map_or("Chữ Giải Phong Ấn", |t| t.name.as_str())
                .to_string();

            active.replace_dirty(candidate.clone());
            (candidate, reward_name)
        };

        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &updated_player) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "ngo_khong_reward_bag", &err),
        }
        responses.extend(Self::notice(&format!("Bạn nhận được: {reward_name}")));
        responses
    }

    fn handle_dragon_ball_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(&first_index) = item_indices.first() else {
            return Self::notice("Cần đặt 7 viên Ngọc Rồng vào ô kết hợp");
        };
        let Ok(slot_idx) = usize::try_from(first_index) else {
            return Self::notice("Vị trí vật phẩm không hợp lệ");
        };
        let Some(item) = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == slot_idx)
        else {
            return Self::notice("Ngọc Rồng không còn trong hành trang");
        };

        let ball_id = item.template_id.0;
        if !(15..=20).contains(&ball_id) {
            return Self::notice("Chỉ có thể nhập Ngọc Rồng từ 2 sao đến 7 sao");
        }
        if item.quantity < 7 {
            return Self::notice("Cần ít nhất 7 viên Ngọc Rồng cùng loại để hợp nhất");
        }

        let target_ball_id = ItemTemplateId(ball_id - 1);
        let now_ms = unix_time_millis();
        let target_name = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let mut candidate = active.as_ref().clone();
            consume_inventory_template(&mut candidate, item.template_id, 7);
            if let Err(err) =
                add_inventory_item_stack(&self.catalog(), &mut candidate, target_ball_id, 1, now_ms)
            {
                return Self::notice(err);
            }
            active.replace_dirty(candidate.clone());
            self.catalog()
                .items
                .get(&target_ball_id)
                .map_or("Ngọc Rồng", |t| t.name.as_str())
                .to_string()
        };

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "dragon_ball_bag", &err),
        }
        responses.extend(Self::notice(&format!("Bạn nhận được 1 viên {target_name}")));
        responses
    }

    fn handle_tao_da_hematite_combine_request(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        item_indices: &[i8],
    ) -> Vec<Message> {
        let Some(&first_index) = item_indices.first() else {
            return Self::notice("Cần 5 viên Sao Pha Lê cấp 2 cùng màu");
        };
        let Ok(slot_idx) = usize::try_from(first_index) else {
            return Self::notice("Vị trí vật phẩm không hợp lệ");
        };
        let Some(item) = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == slot_idx)
        else {
            return Self::notice("Sao Pha Lê không còn trong hành trang");
        };

        let is_c2 = (441..=447).contains(&item.template_id.0)
            || (1416..=1422).contains(&item.template_id.0);
        if !is_c2 {
            return Self::notice("Cần 5 viên Sao Pha Lê cấp 2 cùng màu");
        }
        if item.quantity < 5 {
            return Self::notice("Cần ít nhất 5 viên Sao Pha Lê cấp 2 cùng màu");
        }
        if player.gold < 1_000_000 {
            return Self::notice("Cần 1.000.000 vàng để tạo đá Hematite");
        }

        let now_ms = unix_time_millis();
        let hematite_id = ItemTemplateId(1423);
        let err_opt = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let mut candidate = active.as_ref().clone();
            candidate.gold -= 1_000_000;
            consume_inventory_template(&mut candidate, item.template_id, 5);
            let options = vec![
                ItemOption {
                    option_id: 30,
                    param: 0,
                },
                ItemOption {
                    option_id: 87,
                    param: 0,
                },
            ];
            if let Err(err) = insert_inventory_reward(
                &self.catalog(),
                &mut candidate,
                hematite_id,
                1,
                options,
                now_ms,
            ) {
                Some(err)
            } else {
                active.replace_dirty(candidate.clone());
                None
            }
        };

        if let Some(err_msg) = err_opt {
            return Self::notice(err_msg);
        }

        let active_p = self.active_player(session.id).unwrap();
        let mut responses = Vec::new();
        match encode_item_bag_update(&self.catalog(), &active_p) {
            Ok(msg) => responses.push(msg),
            Err(err) => return Self::protocol_failure(session, "hematite_bag", &err),
        }
        responses.push(encode_currency(&active_p, self.client_version(session.id)));
        responses.extend(Self::notice("Bạn nhận được Đá Hematite"));
        responses
    }

    fn handle_combine_request(
        &self,
        session: SessionContext,
        _action: i8,
        item_indices: &[i8],
    ) -> Vec<Message> {
        if item_indices.is_empty() {
            return Self::notice("Trang bị không phù hợp");
        }
        let mut unique_indices = Vec::with_capacity(item_indices.len());
        for &idx in item_indices {
            if !unique_indices.contains(&idx) {
                unique_indices.push(idx);
            }
        }
        let item_indices = &unique_indices[..];
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi nâng cấp vật phẩm");
        };
        let mut responses = Vec::new();
        match encode_combine_info(item_indices) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "combine_info", &error),
        }

        let operation = self.combine_operation_for(session.id, &player, item_indices);
        match operation {
            CombineOperation::CrystalInsert => {
                let Some((equipment_slot, crystal_slot)) =
                    self.crystal_insert_slots(&player, item_indices)
                else {
                    let reason = if item_indices.len() == 1 {
                        "Ép sao cần 2 vật phẩm: 1 trang bị có lỗ sao và 1 Sao Pha Lê hoặc Ngọc Rồng từ 1 đến 7 sao. Muốn tạo thêm lỗ sao chỉ với 1 trang bị, hãy chọn 'Pha lê hoá trang bị'."
                    } else {
                        "Cần đúng 1 trang bị có lỗ Sao Pha Lê và 1 Sao Pha Lê hoặc Ngọc Rồng từ 1 đến 7 sao"
                    };
                    responses.extend(Self::notice(reason));
                    return responses;
                };
                let Some(equipment) = player
                    .inventory
                    .iter()
                    .find(|item| usize::from(item.slot) == equipment_slot)
                else {
                    responses.extend(Self::notice("Trang bị không còn trong hành trang"));
                    return responses;
                };
                let Some(crystal) = player
                    .inventory
                    .iter()
                    .find(|item| usize::from(item.slot) == crystal_slot)
                else {
                    responses.extend(Self::notice("Sao Pha Lê không còn trong hành trang"));
                    return responses;
                };
                let Some((crystal_option, is_new_crystal)) = self.crystal_option_for_item(crystal)
                else {
                    responses.extend(Self::notice("Sao Pha Lê này chưa có chỉ số hợp lệ"));
                    return responses;
                };
                let (star, empty_holes) = Self::crystal_star_state(equipment);
                let max_stars = self
                    .combine_config
                    .read()
                    .expect("combine config poisoned")
                    .star_limit();
                if star >= max_stars {
                    responses.extend(Self::notice(&format!(
                        "Trang bị đã đạt tối đa {max_stars} sao"
                    )));
                    return responses;
                }
                if star >= empty_holes {
                    responses.extend(Self::notice("Trang bị đã đầy lỗ Sao Pha Lê"));
                    return responses;
                }
                if star < 7 && is_new_crystal {
                    responses.extend(Self::notice(
                        "Sao Pha Lê cấp 2, lấp lánh hoặc Ngọc Rồng VIP chỉ dùng cho ô thứ 8",
                    ));
                    return responses;
                }
                if star >= 7 && !is_new_crystal {
                    responses.extend(Self::notice(
                        "Ô Sao Pha Lê thứ 8 cần Sao Pha Lê cấp 2, lấp lánh hoặc Ngọc Rồng VIP",
                    ));
                    return responses;
                }
                let catalog = self.catalog();
                let gem = self.ep_sao_gem_cost(star);
                let equipment_name = catalog
                    .items
                    .get(&equipment.template_id)
                    .map_or("Trang bị", |template| template.name.as_str());
                let crystal_name = catalog
                    .items
                    .get(&crystal.template_id)
                    .map_or("Sao Pha Lê", |template| template.name.as_str());
                let text = format!(
                    "{equipment_name}\nÔ Sao Pha Lê thứ {}\n{}\n{} (cần {gem} ngọc)",
                    star + 1,
                    Self::crystal_option_description(crystal_option),
                    crystal_name
                );
                let insert_label = format!("Nạm sao\n{gem} ngọc");
                let menu_msg = match encode_npc_menu(
                    NpcTemplateId(BA_HAT_MIT_NPC_ID),
                    &text,
                    [insert_label.as_str(), "Từ chối"].into_iter().chain(
                        self.supports_auto_crystal_menu(session.id).then_some("Auto ép\nsao pha lê"),
                    ),
                ) {
                    Ok(message) => message,
                    Err(error) => {
                        return Self::protocol_failure(session, "crystal_insert_menu", &error);
                    }
                };
                responses.push(menu_msg);
                self.open_npc_menus
                    .lock()
                    .expect("NPC menu registry poisoned")
                    .insert(
                        session.id,
                        OpenNpcMenu {
                            map: player.map_id,
                            npc: NpcTemplateId(BA_HAT_MIT_NPC_ID),
                            context: OpenNpcMenuContext::BaHatMit(
                                BaHatMitMenu::StartCrystalInsert {
                                    equipment_slot,
                                    crystal_slot,
                                },
                            ),
                        },
                    );
                responses
            }
            CombineOperation::Crystalize => {
                let Some(&first_index) = item_indices.first() else {
                    return responses;
                };
                let Ok(slot_idx) = usize::try_from(first_index) else {
                    responses.extend(Self::notice("Vị trí trang bị không hợp lệ"));
                    return responses;
                };
                let Some(item) = player
                    .inventory
                    .iter()
                    .find(|item| usize::from(item.slot) == slot_idx)
                else {
                    responses.extend(Self::notice("Trang bị không còn trong hành trang"));
                    return responses;
                };

                if !self.is_crystalizable_equipment(item) {
                    responses.extend(Self::notice("Trang bị không thể pha lê hóa"));
                    return responses;
                }

                let catalog = self.catalog();
                let template_name = catalog
                    .items
                    .get(&item.template_id)
                    .map_or("Trang bị", |t| t.name.as_str());
                let star = item
                    .options
                    .iter()
                    .find(|opt| opt.option_id == EQUIPMENT_STAR_COUNT_OPTION_ID)
                    .map_or(0, |opt| opt.param.clamp(0, MAX_EQUIPMENT_STARS));
                let max_stars = self
                    .combine_config
                    .read()
                    .expect("combine config poisoned")
                    .star_limit();
                if star >= max_stars {
                    responses.extend(Self::notice(&format!(
                        "Trang bị đã đạt tối đa {max_stars} sao"
                    )));
                    return responses;
                }
                let (ratio, gold, gem) = self.pha_le_hoa_cost(star);
                let opt_100 = format!("Nâng cấp\n{gem} ngọc\nx100 lần");
                let opt_10 = format!("Nâng cấp\n{gem} ngọc\nx10 lần");
                let opt_1 = format!("Nâng cấp\n{gem} ngọc");
                let text = format!(
                    "{template_name}\n{} ô Sao Pha Lê\nTỉ lệ thành công: {ratio}%\nCần {gold} vàng",
                    star + 1
                );
                if let Ok(menu_msg) = encode_npc_menu(
                    NpcTemplateId(BA_HAT_MIT_NPC_ID),
                    &text,
                    [opt_100.as_str(), opt_10.as_str(), opt_1.as_str(), "Từ chối"].into_iter().chain(
                        self.supports_auto_crystal_menu(session.id).then_some("Auto\nđập đồ"),
                    ),
                ) {
                    responses.push(menu_msg);
                    self.open_npc_menus
                        .lock()
                        .expect("NPC menu registry poisoned")
                        .insert(
                            session.id,
                            OpenNpcMenu {
                                map: player.map_id,
                                npc: NpcTemplateId(BA_HAT_MIT_NPC_ID),
                                context: OpenNpcMenuContext::BaHatMit(BaHatMitMenu::StartCombine {
                                    slot: slot_idx,
                                }),
                            },
                        );
                }
                responses
            }
            CombineOperation::DragonBallCombine => {
                responses.extend(self.handle_dragon_ball_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::TaoDaHematite => {
                responses.extend(self.handle_tao_da_hematite_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::BongTaiUpgrade => {
                responses.extend(self.handle_bong_tai_upgrade_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::BongTaiStats => {
                responses.extend(self.handle_bong_tai_stats_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::CheTaoTrangBiThienSu => {
                responses.extend(self.handle_che_tao_thien_su_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::SkhNormal => {
                responses.extend(self.handle_skh_normal_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::ChanMenh => {
                responses.extend(self.handle_chan_menh_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::AnTrangBi => {
                responses.extend(self.handle_tinh_an_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::CuongHoaLoSaoPhaLe => {
                responses.extend(self.handle_cuong_hoa_lo_sao_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::DanhBongSaoPhaLe => {
                responses.extend(self.handle_danh_bong_sao_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::UpgradeItem => {
                responses.extend(self.handle_upgrade_item_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            CombineOperation::NhapDa => {
                responses.extend(self.handle_nhap_da_combine_request(
                    session,
                    &player,
                    item_indices,
                ));
                responses
            }
            _ => {
                responses.extend(Self::notice(
                    "Tính năng kết hợp này đang trong tiến trình hoàn thiện và được bảo vệ",
                ));
                responses
            }
        }
    }

    fn combine_operation_for(
        &self,
        session_id: u64,
        player: &PlayerSnapshot,
        item_indices: &[i8],
    ) -> CombineOperation {
        if let Some(operation) = self
            .open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .get(&session_id)
            .and_then(|pending| match pending.context {
                OpenNpcMenuContext::Combine(operation) => Some(operation),
                _ => None,
            })
        {
            return operation;
        }
        if self.crystal_insert_slots(player, item_indices).is_some() {
            CombineOperation::CrystalInsert
        } else {
            CombineOperation::Crystalize
        }
    }

    fn crystal_insert_slots(
        &self,
        player: &PlayerSnapshot,
        item_indices: &[i8],
    ) -> Option<(usize, usize)> {
        if item_indices.len() != 2 || item_indices[0] == item_indices[1] {
            return None;
        }
        let first = usize::try_from(item_indices[0]).ok()?;
        let second = usize::try_from(item_indices[1]).ok()?;
        let first_item = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == first)?;
        let second_item = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == second)?;
        let first_equipment = self.is_crystalizable_equipment(first_item);
        let second_equipment = self.is_crystalizable_equipment(second_item);
        let first_crystal = self.is_crystal_item(first_item);
        let second_crystal = self.is_crystal_item(second_item);
        match (
            first_equipment && second_crystal,
            second_equipment && first_crystal,
        ) {
            (true, false) => Some((first, second)),
            (false, true) => Some((second, first)),
            _ => None,
        }
    }

    fn is_crystalizable_equipment(&self, item: &ItemStack) -> bool {
        if item.options.iter().any(|option| option.option_id == 93) {
            return false;
        }
        self.catalog()
            .items
            .get(&item.template_id)
            .is_some_and(|template| {
                (0..=5).contains(&template.item_type) || template.item_type == 32
            })
    }

    fn is_crystal_item(&self, item: &ItemStack) -> bool {
        self.catalog()
            .items
            .get(&item.template_id)
            .is_some_and(|template| template.item_type == 30 || (14..=20).contains(&template.id.0))
    }

    const fn is_new_crystal_template(template_id: i16) -> bool {
        matches!(template_id, 964 | 965 | 1416..=1422 | 1426..=1434)
            || nro_domain::world_boss_rewards::is_vip_dragon_ball(template_id)
    }

    const fn crystal_template_option(template_id: i16) -> Option<ItemOption> {
        if let Some(vip_option) =
            nro_domain::world_boss_rewards::vip_dragon_ball_option(template_id)
        {
            return Some(vip_option);
        }
        let (option_id, param) = match template_id {
            14 => (108, 2),
            15 => (94, 2),
            16 => (50, 3),
            17 => (81, 5),
            18 => (80, 5),
            19 => (103, 5),
            20 => (77, 5),
            441 | 1416 | 1426 => (95, 5),
            442 | 1417 | 1427 => (96, 5),
            443 | 1418 | 1428 => (97, 5),
            444 | 1419 | 1429 => (98, 3),
            445 | 1420 | 1430 => (99, 3),
            446 | 1421 | 1431 => (100, 5),
            447 | 1422 | 1432 => (101, 5),
            // The black/white variants use the same stats as their
            // corresponding glittering variants in the legacy server.
            964 | 1433 => (153, 5),
            965 | 1434 => (160, 5),
            1790 => (6, 2_000),
            1791 => (7, 2_000),
            1792 => (0, 500),
            _ => return None,
        };
        Some(ItemOption { option_id, param })
    }

    fn crystal_option_is_metadata(option_id: i16) -> bool {
        matches!(
            option_id,
            30 | 72 | 73 | 76 | 87 | 93 | 102 | 107 | 218 | 228
        )
    }

    /// Resolve the stat carried by a crystal.  Some shop rows only persist a
    /// marker option (`30`), so retain the Java template-id fallback too.
    fn crystal_option_for_item(&self, item: &ItemStack) -> Option<(ItemOption, bool)> {
        if !self.is_crystal_item(item) {
            return None;
        }
        let is_new = Self::is_new_crystal_template(item.template_id.0);
        if (14..=20).contains(&item.template_id.0) {
            return Self::crystal_template_option(item.template_id.0).map(|option| (option, false));
        }
        if let Some(option) = item
            .options
            .iter()
            .find(|option| option.param > 0 && !Self::crystal_option_is_metadata(option.option_id))
        {
            return Some((option.clone(), is_new));
        }
        Self::crystal_template_option(item.template_id.0).map(|option| (option, is_new))
    }

    fn apply_crystal_insert(
        &self,
        candidate: &mut PlayerSnapshot,
        equipment_slot: usize,
        crystal_slot: usize,
        config: &crate::combine_config::CombineConfig,
    ) -> Result<ItemOption, String> {
        let Some(equipment_pos) = candidate
            .inventory
            .iter()
            .position(|item| usize::from(item.slot) == equipment_slot)
        else {
            return Err("Trang bị không còn trong hành trang".to_owned());
        };
        let Some(crystal_pos) = candidate
            .inventory
            .iter()
            .position(|item| usize::from(item.slot) == crystal_slot)
        else {
            return Err("Sao Pha Lê không còn trong hành trang".to_owned());
        };
        if equipment_pos == crystal_pos {
            return Err("Vật phẩm ép Sao Pha Lê không hợp lệ".to_owned());
        }
        if !self.is_crystalizable_equipment(&candidate.inventory[equipment_pos]) {
            return Err("Trang bị không phù hợp để nạm Sao Pha Lê".to_owned());
        }
        let Some((crystal_option, is_new_crystal)) =
            self.crystal_option_for_item(&candidate.inventory[crystal_pos])
        else {
            return Err("Sao Pha Lê chưa có chỉ số hợp lệ".to_owned());
        };
        let (star, empty_holes) = Self::crystal_star_state(&candidate.inventory[equipment_pos]);
        let max_stars = config.star_limit();
        if star >= max_stars {
            return Err(format!("Trang bị đã đạt tối đa {max_stars} sao"));
        }
        if star >= empty_holes {
            return Err("Trang bị đã đầy lỗ Sao Pha Lê".to_owned());
        }
        if star < 7 && is_new_crystal {
            return Err(
                "Sao Pha Lê cấp 2, lấp lánh hoặc Ngọc Rồng VIP chỉ dùng cho ô thứ 8".to_owned(),
            );
        }
        if star >= 7 && !is_new_crystal {
            return Err(
                "Ô Sao Pha Lê thứ 8 cần Sao Pha Lê cấp 2, lấp lánh hoặc Ngọc Rồng VIP".to_owned(),
            );
        }
        let enhanced_holes = candidate.inventory[equipment_pos]
            .options
            .iter()
            .find(|option| option.option_id == 228)
            .map(|option| option.param);
        if config.require_option_228_for_high_star_upgrade {
            match enhanced_holes {
                None => return Err("Cần cường hóa ô Sao Pha Lê này trước".to_owned()),
                Some(holes) if star == 7 && holes <= 0 => {
                    return Err("Cần cường hóa ô Sao Pha Lê này trước".to_owned());
                }
                Some(holes) if star >= 8 && holes < star.saturating_add(1) => {
                    return Err("Cần cường hóa ô Sao Pha Lê này trước".to_owned());
                }
                _ => {}
            }
        }

        let gem_cost = config.ep_sao_gem_cost(star);
        if candidate.gems.saturating_add(candidate.ruby) < gem_cost {
            return Err(format!("Bạn không đủ ngọc, cần {gem_cost} ngọc"));
        }
        Self::debit_gems_and_ruby(candidate, gem_cost);

        let next_star = star.saturating_add(1).min(max_stars);
        if let Some(option) = candidate.inventory[equipment_pos]
            .options
            .iter_mut()
            .find(|option| option.option_id == CRYSTAL_STAR_COUNT_OPTION_ID)
        {
            option.param = next_star;
        } else {
            candidate.inventory[equipment_pos].options.push(ItemOption {
                option_id: CRYSTAL_STAR_COUNT_OPTION_ID,
                param: next_star,
            });
        }

        if star >= 7 {
            if star == 7
                && !candidate.inventory[equipment_pos]
                    .options
                    .iter()
                    .any(|option| option.option_id == 218)
            {
                candidate.inventory[equipment_pos].options.push(ItemOption {
                    option_id: 218,
                    param: 0,
                });
            }
            candidate.inventory[equipment_pos]
                .options
                .push(crystal_option.clone());
        } else if let Some(option) = candidate.inventory[equipment_pos]
            .options
            .iter_mut()
            .find(|option| option.option_id == crystal_option.option_id)
        {
            option.param = option.param.saturating_add(crystal_option.param);
        } else {
            candidate.inventory[equipment_pos]
                .options
                .push(crystal_option.clone());
        }

        let crystal_removed = {
            let crystal = &mut candidate.inventory[crystal_pos];
            crystal.quantity = crystal.quantity.saturating_sub(1);
            crystal.quantity <= 0
        };
        if crystal_removed {
            if let Some(slot_created_at_ms) =
                candidate.inventory_slot_created_at_ms.get_mut(crystal_slot)
            {
                *slot_created_at_ms = 0;
            }
            candidate.inventory.remove(crystal_pos);
        }
        if next_star == crate::combine_config::MAX_UPGRADE_STARS && self.noel.active(unix_time_millis()) {
            let progress=&mut candidate.item_time.noel;
            progress.stars=progress.stars.saturating_add(1).min(7);
        }
        Ok(crystal_option)
    }

    fn handle_ep_sao_combine(
        &self,
        session: SessionContext,
        equipment_slot: usize,
        crystal_slot: usize,
    ) -> Vec<Message> {
        let config = self
            .combine_config
            .read()
            .expect("combine config poisoned")
            .clone();
        let outcome = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            let mut candidate = active.as_ref().clone();
            let crystal_option = match self.apply_crystal_insert(
                &mut candidate,
                equipment_slot,
                crystal_slot,
                &config,
            ) {
                Ok(option) => option,
                Err(reason) => return Self::notice(&reason),
            };
            let equipment_name = candidate
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == equipment_slot)
                .and_then(|item| {
                    self.catalog()
                        .items
                        .get(&item.template_id)
                        .map(|template| template.name.clone())
                })
                .unwrap_or_else(|| "Trang bị".to_owned());
            candidate.refresh_derived_vitals();
            if let Err(error) = candidate.validate() {
                return Self::notice(&format!("Không thể nạm Sao Pha Lê: {error}"));
            }
            **active = candidate.clone();
            (candidate, equipment_name, crystal_option)
        };

        let (updated, equipment_name, crystal_option) = outcome;
        let _ = self.sync_technique_player(&updated);
        let bag = match encode_item_bag_update(&self.catalog(), &updated) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "crystal_insert_bag", &error),
        };
        let mut responses = vec![
            encode_combine_success(),
            bag,
            encode_currency(&updated, self.client_version(session.id)),
            encode_player_stats(&updated),
            encode_player_hp(&updated),
            encode_player_mp(&updated),
        ];
        responses.extend(Self::notice(&format!(
            "Đã nạm {} vào {equipment_name}; chỉ số được cộng ngay",
            Self::crystal_option_description(crystal_option)
        )));
        responses
    }

    fn handle_open_intrinsic_menu(&self, session: SessionContext) -> Vec<Message> {
        self.with_active_player(session.id, |player| {
            self.open_intrinsic_options(
                session, player, IntrinsicMenu::LegacyBase,
                "Nội tại là một kỹ năng bị động hỗ trợ đặc biệt\nBạn có muốn mở hoặc thay đổi nội tại không?",
                &["Xem\ntất cả\nNội Tại".to_owned(), "Mở\nNội Tại".to_owned(),
                  "Mở VIP".to_owned(), "Từ chối".to_owned()],
            )
        }).unwrap_or_else(|| Self::notice("Bạn cần đăng nhập để mở Nội Tại"))
    }

    fn handle_open_technique_menu(&self, session: SessionContext) -> Vec<Message> {
        self.with_active_player(session.id, |player| {
            let core = player.intrinsic.technique.core;
            let message = match encode_npc_menu(
                INTRINSIC_MENU_NPC_ID,
                &format!(
                    "Lõi Trung Tâm & 4 Mảnh Ghép\nĐang dùng: {}\n{}",
                    technique_core_name(core),
                    technique_core_description(core)
                ),
                [
                    "Xem\n4 mảnh",
                    "Tổng\nchỉ số",
                    "Đổi Lõi\nChiêu Thức",
                    "Tẩy/Khóa\n4 mảnh",
                    "Từ chối",
                ],
            ) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "technique_menu", &error),
            };
            self.remember_intrinsic_menu(session.id, player, IntrinsicMenu::Base);
            vec![message]
        })
        .unwrap_or_else(|| Self::notice("Bạn cần đăng nhập để mở Lõi Chiêu Thức"))
    }

    fn handle_intrinsic_menu_selection(
        &self,
        session: SessionContext,
        menu: IntrinsicMenu,
        selection: usize,
    ) -> Vec<Message> {
        match (menu, selection) {
            (IntrinsicMenu::LegacyBase, 0) => self.with_active_player(session.id, |player| {
                encode_intrinsic_list(&self.catalog(), player).map_or_else(
                    |error| Self::protocol_failure(session, "intrinsic_list", &error),
                    |message| vec![message],
                )
            }).unwrap_or_else(|| Self::notice("Bảng Nội Tại đã hết hiệu lực")),
            (IntrinsicMenu::LegacyBase, selected @ 1..=2) => {
                self.with_active_player(session.id, |player| {
                    let (menu, title, option) = if selected == 1 {
                        (IntrinsicMenu::ConfirmGold,
                         format!("Bạn muốn đổi Nội Tại khác\nvới giá là {} Tr vàng ?", intrinsic_gold_cost(player.intrinsic.count_open) / 1_000_000),
                         "Mở\nNội Tại")
                    } else {
                        (IntrinsicMenu::ConfirmVip,
                         "Bạn có muốn mở Nội Tại\nvới giá là 100 ngọc và\ntái lập giá vàng quay lại ban đầu không?".to_owned(),
                         "Mở\nNội VIP")
                    };
                    self.open_intrinsic_options(session, player, menu, &title, &[option.to_owned(), "Từ chối".to_owned()])
                }).unwrap_or_else(|| Self::notice("Bảng Nội Tại đã hết hiệu lực"))
            }
            (IntrinsicMenu::LegacyBase, 3) | (IntrinsicMenu::ConfirmGold | IntrinsicMenu::ConfirmVip, 1) => Vec::new(),
            (IntrinsicMenu::ConfirmGold, 0) => self.handle_intrinsic_roll(session, IntrinsicPayment::Gold),
            (IntrinsicMenu::ConfirmVip, 0) => self.handle_intrinsic_roll(session, IntrinsicPayment::Vip),
            (IntrinsicMenu::Base, 0) => self
                .with_active_player(session.id, |player| {
                    encode_technique_list(&self.catalog(), player).map_or_else(
                        |error| Self::protocol_failure(session, "technique_list", &error),
                        |message| vec![message],
                    )
                })
                .unwrap_or_else(|| Self::notice("Bảng nội tại đã hết hiệu lực, vui lòng mở lại")),
            (IntrinsicMenu::Base, 1) => self
                .with_active_player(session.id, |player| {
                    Self::notice(&technique_bonuses_description(
                        player.intrinsic.technique_bonuses(),
                    ))
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chỉ Số đã hết hiệu lực")),
            (IntrinsicMenu::Base, 2) => self
                .with_active_player(session.id, |player| {
                    self.open_technique_core_menu(session, player)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chiêu Thức đã hết hiệu lực")),
            (IntrinsicMenu::Base, 3) => self
                .with_active_player(session.id, |player| {
                    self.open_fragment_select_menu(session, player)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chiêu Thức đã hết hiệu lực")),
            (IntrinsicMenu::Base, 4) => Vec::new(),
            (IntrinsicMenu::CoreSelect, selected) if selected < TECHNIQUE_CORES.len() => {
                self.handle_technique_core_select(session, TECHNIQUE_CORES[selected])
            }
            (IntrinsicMenu::CoreSelect, selected) if selected == TECHNIQUE_CORES.len() => {
                self.handle_open_technique_menu(session)
            }
            (IntrinsicMenu::FragmentSelect, selected) if selected < 4 => {
                let Ok(slot) = FragmentSlot::try_from(selected) else {
                    return Self::notice("Lõi chỉ số không hợp lệ");
                };
                self.with_active_player(session.id, |player| {
                    self.open_fragment_actions(session, player, slot)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chỉ Số đã hết hiệu lực"))
            }
            (IntrinsicMenu::FragmentSelect, 4) => self.handle_open_technique_menu(session),
            (IntrinsicMenu::FragmentActions { slot }, selected @ 0..=1) => {
                let mode = if selected == 0 {
                    FragmentRerollMode::Normal
                } else {
                    FragmentRerollMode::Vip
                };
                self.with_active_player(session.id, |player| {
                    self.open_fragment_reroll_confirmation(session, player, slot, mode)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chỉ Số đã hết hiệu lực"))
            }
            (IntrinsicMenu::FragmentActions { slot }, selected @ 2..=4) => {
                self.handle_fragment_lock_toggle(session, slot, selected - 2)
            }
            (IntrinsicMenu::FragmentActions { slot }, 5) => {
                self.handle_fragment_unequip(session, slot)
            }
            (IntrinsicMenu::FragmentActions { .. }, 6) => self
                .with_active_player(session.id, |player| {
                    self.open_fragment_select_menu(session, player)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chỉ Số đã hết hiệu lực")),
            (IntrinsicMenu::ConfirmFragmentReroll { slot, mode }, 0) => {
                self.handle_fragment_reroll(session, slot, mode)
            }
            (IntrinsicMenu::ConfirmFragmentReroll { slot, .. }, 1) => self
                .with_active_player(session.id, |player| {
                    self.open_fragment_actions(session, player, slot)
                })
                .unwrap_or_else(|| Self::notice("Bảng Lõi Chỉ Số đã hết hiệu lực")),
            _ => Self::notice("Lựa chọn không hợp lệ"),
        }
    }

    fn handle_intrinsic_roll(
        &self,
        session: SessionContext,
        payment: IntrinsicPayment,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để mở Nội Tại");
            };
            let mut next = player.as_ref().clone();
            let result = reroll_intrinsic(&catalog, &mut next, payment, self.next_drop_entropy());
            if result.is_ok() {
                **player = next.clone();
            }
            (next, result)
        };
        let (player, result) = result;
        if let Err(error) = result {
            return Self::notice(&match error {
                IntrinsicError::InsufficientPower { .. } => {
                    "Yêu cầu sức mạnh tối thiểu 10 tỷ".to_owned()
                }
                IntrinsicError::InsufficientGold {
                    required,
                    available,
                } => format!(
                    "Bạn không đủ vàng, còn thiếu {} vàng nữa",
                    format_java_money(required.saturating_sub(available))
                ),
                IntrinsicError::InsufficientGems {
                    required,
                    available,
                } => format!(
                    "Bạn không có đủ ngọc, còn thiếu {} ngọc nữa",
                    required.saturating_sub(available)
                ),
                IntrinsicError::NoTemplates | IntrinsicError::InvalidTemplate => {
                    "Dữ liệu Nội Tại không hợp lệ".to_owned()
                }
            });
        }
        let mut responses = vec![encode_currency(&player, self.client_version(session.id))];
        if !self.sync_technique_player(&player) {
            responses.extend(Self::notice(
                "Đã mở Nội Tại, hãy vào lại bản đồ để đồng bộ chiến đấu",
            ));
        }
        if let Some(template) = catalog.intrinsics.get(&i32::from(player.intrinsic.id)) {
            let name = intrinsic_name(template, player.intrinsic);
            responses.extend(Self::notice(&format!(
                "Bạn nhận được Nội tại:\n{}",
                name.split(" [").next().unwrap_or(&name)
            )));
        }
        match encode_intrinsic_info(&catalog, &player) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "intrinsic_info", &error),
        }
        responses
    }

    fn open_intrinsic_options(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: IntrinsicMenu,
        title: &str,
        options: &[String],
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            INTRINSIC_MENU_NPC_ID,
            title,
            options.iter().map(String::as_str),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "technique_options", &error),
        };
        self.remember_intrinsic_menu(session.id, player, menu);
        vec![message]
    }

    fn open_technique_core_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let mut options = TECHNIQUE_CORES
            .iter()
            .map(|core| technique_core_name(*core).to_owned())
            .collect::<Vec<_>>();
        options.push("Quay lại".to_owned());
        self.open_intrinsic_options(
            session,
            player,
            IntrinsicMenu::CoreSelect,
            &format!(
                "Chọn Lõi Trung Tâm\nMỗi lần đổi tốn {} vàng\nLõi hiện tại: {}",
                format_java_money(TECHNIQUE_CORE_GOLD_COST),
                technique_core_name(player.intrinsic.technique.core)
            ),
            &options,
        )
    }

    fn open_fragment_select_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let mut options = (0..4)
            .filter_map(|index| FragmentSlot::try_from(index).ok())
            .map(|slot| fragment_slot_name(slot).to_owned())
            .collect::<Vec<_>>();
        options.push("Quay lại".to_owned());
        self.open_intrinsic_options(
            session,
            player,
            IntrinsicMenu::FragmentSelect,
            "Chọn Mảnh Ghép muốn tẩy luyện, khóa dòng hoặc tháo ra",
            &options,
        )
    }

    fn open_fragment_actions(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        slot: FragmentSlot,
    ) -> Vec<Message> {
        let fragment = player.intrinsic.technique.fragments[usize::from(slot)];
        let lines = fragment
            .affixes
            .iter()
            .copied()
            .enumerate()
            .map(|(index, affix)| format!("{}. {}", index + 1, fragment_affix_description(affix)))
            .collect::<Vec<_>>()
            .join("\n");
        let mut options = vec!["Tẩy thường".to_owned(), "Tẩy VIP".to_owned()];
        options.extend(fragment.affixes.iter().enumerate().map(|(index, affix)| {
            format!(
                "{} dòng {}",
                if affix.locked { "Mở khóa" } else { "Khóa" },
                index + 1
            )
        }));
        options.push("Tháo mảnh".to_owned());
        options.push("Quay lại".to_owned());
        self.open_intrinsic_options(
            session,
            player,
            IntrinsicMenu::FragmentActions { slot },
            &format!("{}\n{lines}", fragment_slot_name(slot)),
            &options,
        )
    }

    fn open_fragment_reroll_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        slot: FragmentSlot,
        mode: FragmentRerollMode,
    ) -> Vec<Message> {
        let locked = player.intrinsic.technique.fragments[usize::from(slot)]
            .affixes
            .iter()
            .filter(|affix| affix.locked)
            .count();
        let gem_cost =
            FRAGMENT_REROLL_GEM_COST.saturating_add(if matches!(mode, FragmentRerollMode::Vip) {
                i64::try_from(locked)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(FRAGMENT_LOCK_GEM_COST)
            } else {
                0
            });
        let (mode_name, cost, lock_note) = match mode {
            FragmentRerollMode::Normal => (
                "Tẩy thường",
                format!("{gem_cost} ngọc"),
                "Tẩy lại toàn bộ 3 dòng; các khóa hiện tại sẽ bị bỏ.",
            ),
            FragmentRerollMode::Vip => (
                "Tẩy VIP",
                format!(
                    "{} vàng + {gem_cost} ngọc",
                    format_java_money(FRAGMENT_REROLL_GOLD_COST)
                ),
                "Các dòng đã khóa sẽ được giữ lại.",
            ),
        };
        self.open_intrinsic_options(
            session,
            player,
            IntrinsicMenu::ConfirmFragmentReroll { slot, mode },
            &format!(
                "{mode_name} {}\nTốn {cost}\n{lock_note}",
                fragment_slot_name(slot),
            ),
            &["Tẩy ngay".to_owned(), "Quay lại".to_owned()],
        )
    }

    fn remember_intrinsic_menu(
        &self,
        session_id: u64,
        player: &PlayerSnapshot,
        menu: IntrinsicMenu,
    ) {
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session_id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: INTRINSIC_MENU_NPC_ID,
                    context: OpenNpcMenuContext::Intrinsic(menu),
                },
            );
    }

    fn handle_technique_core_select(
        &self,
        session: SessionContext,
        core: TechniqueCore,
    ) -> Vec<Message> {
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để đổi Lõi Chiêu Thức");
            };
            let mut next = player.as_ref().clone();
            let outcome = select_technique_core(&mut next, core);
            if outcome.is_ok() {
                next.refresh_derived_vitals();
                if let Err(error) = next.validate() {
                    return Self::notice(&format!("Đổi Lõi thất bại: {error}"));
                }
                **player = next.clone();
            }
            (next, outcome)
        };
        let (player, outcome) = result;
        let gold_spent = match outcome {
            Ok(gold_spent) => gold_spent,
            Err(error) => return Self::technique_error_notice(error),
        };
        if !self.sync_technique_player(&player) {
            return Self::notice("Đã đổi Lõi nhưng đồng bộ chiến đấu thất bại, hãy vào lại bản đồ");
        }
        let mut responses = vec![
            encode_currency(&player, self.client_version(session.id)),
            encode_player_stats(&player),
            encode_player_hp(&player),
            encode_player_mp(&player),
        ];
        responses.extend(Self::notice(&if gold_spent == 0 {
            format!("Bạn đang sử dụng {}", technique_core_name(core))
        } else {
            format!("Đã kích hoạt {}", technique_core_name(core))
        }));
        match encode_intrinsic_info(&self.catalog(), &player) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "technique_info", &error),
        }
        responses
    }

    fn handle_fragment_lock_toggle(
        &self,
        session: SessionContext,
        slot: FragmentSlot,
        affix_index: usize,
    ) -> Vec<Message> {
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để khóa dòng Lõi Chỉ Số");
            };
            let mut next = player.as_ref().clone();
            let outcome = toggle_fragment_lock(&mut next, slot, affix_index);
            if outcome.is_ok() {
                **player = next.clone();
            }
            (next, outcome)
        };
        let (player, outcome) = result;
        match outcome {
            Ok(locked) => {
                let mut responses = Self::notice(if locked {
                    "Đã khóa dòng. Tẩy VIP giữ dòng này và tốn thêm 25 ngọc"
                } else {
                    "Đã mở khóa dòng"
                });
                responses.extend(self.open_fragment_actions(session, &player, slot));
                responses
            }
            Err(error) => Self::technique_error_notice(error),
        }
    }

    fn handle_fragment_reroll(
        &self,
        session: SessionContext,
        slot: FragmentSlot,
        mode: FragmentRerollMode,
    ) -> Vec<Message> {
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để tẩy Lõi Chỉ Số");
            };
            let seed = unix_time_nanos()
                ^ session.id.rotate_left(17)
                ^ player.id.0.unsigned_abs().rotate_left(37)
                ^ u64::from(slot as u8).rotate_left(9)
                ^ u64::from(player.intrinsic.technique.fragments[usize::from(slot)].reroll_count);
            let mut next = player.as_ref().clone();
            let outcome = reroll_technique_fragment(&mut next, slot, mode, seed);
            if outcome.is_ok() {
                next.refresh_derived_vitals();
                if let Err(error) = next.validate() {
                    return Self::notice(&format!("Tẩy Lõi Chỉ Số thất bại: {error}"));
                }
                **player = next.clone();
            }
            (next, outcome)
        };
        let (player, outcome) = result;
        if let Err(error) = outcome {
            return Self::technique_error_notice(error);
        }
        if !self.sync_technique_player(&player) {
            return Self::notice(
                "Đã tẩy Lõi Chỉ Số nhưng đồng bộ chỉ số thất bại, hãy vào lại bản đồ",
            );
        }
        let mut responses = vec![
            encode_currency(&player, self.client_version(session.id)),
            encode_player_stats(&player),
            encode_player_hp(&player),
            encode_player_mp(&player),
        ];
        responses.extend(Self::notice(&format!(
            "Đã {} {}",
            if matches!(mode, FragmentRerollMode::Vip) {
                "tẩy VIP"
            } else {
                "tẩy thường"
            },
            fragment_slot_name(slot)
        )));
        if let Ok(message) = encode_intrinsic_info(&self.catalog(), &player) {
            responses.push(message);
        }
        responses.extend(self.open_fragment_actions(session, &player, slot));
        responses
    }

    fn handle_fragment_unequip(&self, session: SessionContext, slot: FragmentSlot) -> Vec<Message> {
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để tháo Mảnh Ghép");
            };
            let mut next = player.as_ref().clone();
            let outcome = unequip_fragment_item(&mut next, slot, unix_time_millis());
            if outcome.is_ok() {
                **player = next.clone();
            }
            (next, outcome)
        };
        let (player, outcome) = result;
        if let Err(error) = outcome {
            return Self::technique_error_notice(error);
        }
        if !self.sync_technique_player(&player) {
            return Self::notice(
                "Đã tháo Mảnh Ghép nhưng đồng bộ chiến đấu thất bại, hãy vào lại bản đồ",
            );
        }
        let bag = match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "fragment_unequip_bag", &error),
        };
        let mut responses = vec![
            bag,
            encode_player_stats(&player),
            encode_player_hp(&player),
            encode_player_mp(&player),
        ];
        responses.extend(Self::notice(&format!(
            "Đã tháo {} về hành trang",
            fragment_slot_name(slot)
        )));
        responses.extend(self.open_fragment_select_menu(session, &player));
        responses
    }

    fn sync_technique_player(&self, player: &PlayerSnapshot) -> bool {
        let combat = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(player),
        });
        let technique = self.world.execute(WorldCommand::UpdatePlayerTechnique {
            player_id: player.id,
            technique: player.combat_technique_bonuses_at(unix_time_millis()),
            core: player.intrinsic.technique.core,
            activation_sets: player.activation_set_bonuses(),
        });
        combat.is_ok() && technique.is_ok()
    }

    fn technique_error_notice(error: TechniqueError) -> Vec<Message> {
        match error {
            TechniqueError::InsufficientPower { .. } => {
                Self::notice("Yêu cầu sức mạnh tối thiểu 10 tỷ")
            }
            TechniqueError::InsufficientGold {
                required,
                available,
            } => Self::notice(&format!(
                "Bạn không đủ vàng, còn thiếu {} vàng nữa",
                format_java_money(required.saturating_sub(available))
            )),
            TechniqueError::InsufficientGems {
                required,
                available,
            } => Self::notice(&format!(
                "Bạn không có đủ ngọc, còn thiếu {} ngọc nữa",
                required.saturating_sub(available)
            )),
            TechniqueError::InvalidCore => Self::notice("Lõi Chiêu Thức không hợp lệ"),
            TechniqueError::InvalidFragment => Self::notice("Lõi chỉ số không hợp lệ"),
            TechniqueError::EmptyAffix => Self::notice("Hãy tẩy luyện lõi này trước khi khóa dòng"),
            TechniqueError::EmptyFragment => Self::notice("Vị trí này chưa gắn Mảnh Ghép"),
            TechniqueError::InvalidFragmentItem => Self::notice("Dữ liệu Mảnh Ghép không hợp lệ"),
            TechniqueError::InventoryFull => Self::notice("Hành trang đã đầy"),
            TechniqueError::TooManyLocks => Self::notice("Mỗi lõi chỉ được khóa tối đa 2 dòng"),
        }
    }

    fn handle_open_ba_hat_mit_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let (title, options) = if player.map_id.0 == 5 {
            (
                "Ngươi tìm ta có việc gì?",
                vec![
                    "Chức năng\nPha lê",
                    "Nâng cấp\nTrang bị",
                    "Võ đài\nSinh Tử",
                    "Nâng cấp Chân mệnh",
                    "Thức tỉnh\nCT sự kiện",
                    "Từ chối",
                ],
            )
        } else {
            (
                "Ngươi tìm ta có việc gì?",
                vec![
                    "S\u{00e1}ch\nTuy\u{1ec7}t K\u{1ef9}",
                    "Cửa hàng\nBùa",
                    "N\u{00e2}ng c\u{1ea5}p\nV\u{1ead}t ph\u{1ea9}m",
                    "Làm phép\nNhập đá",
                    "Nhập\nNgọc Rồng",
                    "Từ chối",
                ],
            )
        };

        let message = match encode_npc_menu(
            NpcTemplateId(BA_HAT_MIT_NPC_ID),
            title,
            options.iter().copied(),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "ba_hat_mit_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(BA_HAT_MIT_NPC_ID),
                    context: OpenNpcMenuContext::BaHatMit(BaHatMitMenu::Base),
                },
            );
        vec![message]
    }

    fn handle_ba_hat_mit_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        menu: BaHatMitMenu,
        selection: usize,
    ) -> Vec<Message> {
        match menu {
            BaHatMitMenu::Base => {
                self.handle_ba_hat_mit_base_selection(session, player, pending, selection)
            }
            BaHatMitMenu::PhaLe => {
                self.handle_ba_hat_mit_crystal_selection(session, player, pending, selection)
            }
            BaHatMitMenu::PhaLeHoaMethod => {
                if selection == 0 {
                    self.open_combine_tab(
                        session,
                        player,
                        pending.npc,
                        (
                            "Vào hành trang\nChọn trang bị\n(Áo, quần, găng, giày hoặc rađa)\nSau đó chọn 'Nâng cấp'",
                            "Ta sẽ phù phép\ncho trang bị của ngươi\ntrở thành trang bị pha lê",
                        ),
                        CombineOperation::Crystalize,
                        "phale_combine",
                    )
                } else {
                    Vec::new()
                }
            }
            BaHatMitMenu::NangCapTrangBi => {
                self.handle_ba_hat_mit_upgrade_selection(session, player, pending.npc, selection)
            }
            BaHatMitMenu::EventCostumeAwakening => {
                self.handle_event_costume_awakening_selection(session, player, selection)
            }
            BaHatMitMenu::StartCombine { slot } => {
                let attempts = match selection {
                    0 => 100,
                    1 => 10,
                    2 => 1,
                    3 => return Vec::new(),
                    4 if self.supports_auto_crystal_menu(session.id) => {
                        return self.open_auto_crystal_target_menu(session, player, slot, None);
                    }
                    _ => return Self::notice("Lựa chọn pha lê hóa không hợp lệ"),
                };
                self.handle_pha_le_hoa_combine(session, player, slot, attempts)
            }
            BaHatMitMenu::StartCrystalInsert {
                equipment_slot,
                crystal_slot,
            } => match selection {
                0 => self.handle_ep_sao_combine(session, equipment_slot, crystal_slot),
                1 => Vec::new(),
                2 if self.supports_auto_crystal_menu(session.id) => self
                    .open_auto_crystal_target_menu(
                        session,
                        player,
                        equipment_slot,
                        Some(crystal_slot),
                    ),
                _ => Self::notice("Lựa chọn ép Sao Pha Lê không hợp lệ"),
            },
            BaHatMitMenu::AutoCrystalTarget {
                equipment,
                material,
                first_star,
                last_star,
            } => {
                let Ok(index) = u8::try_from(selection) else {
                    return Vec::new();
                };
                let Some(target) = first_star
                    .checked_add(index)
                    .filter(|star| *star <= last_star)
                else {
                    return Vec::new();
                };
                if let Some(material) = material {
                    self.run_auto_crystal_combine(
                        session,
                        CombineOperation::CrystalInsert,
                        target,
                        &[equipment, material],
                    )
                } else {
                    self.run_auto_crystal_combine(
                        session,
                        CombineOperation::Crystalize,
                        target,
                        &[equipment],
                    )
                }
            }
            BaHatMitMenu::CharmShop => {
                let Some(shop_id) = selection
                    .checked_add(6)
                    .and_then(|id| i16::try_from(id).ok())
                    .filter(|shop_id| *shop_id <= 8)
                else {
                    return if selection == 3 {
                        Vec::new()
                    } else {
                        Self::notice("Cửa hàng bùa đã chọn không hợp lệ")
                    };
                };
                self.handle_open_shop(
                    session,
                    player,
                    OpenNpcMenu {
                        map: pending.map,
                        npc: pending.npc,
                        context: OpenNpcMenuContext::BaHatMit(BaHatMitMenu::CharmShop),
                    },
                    shop_id,
                )
            }
            BaHatMitMenu::BookMenu => {
                let op = match selection {
                    0 => CombineOperation::BookCraft,
                    1 => CombineOperation::BookExchange,
                    2 => CombineOperation::BookIdentify,
                    3 => CombineOperation::BookPurify,
                    4 => CombineOperation::BookUpgrade,
                    5 => CombineOperation::BookRestore,
                    6 => CombineOperation::BookDecompose,
                    _ => return Vec::new(),
                };
                self.open_combine_tab(
                    session,
                    player,
                    pending.npc,
                    ("Sách Tuyệt Kỹ", "Sách Tuyệt Kỹ"),
                    op,
                    "book_combine",
                )
            }
        }
    }

    fn open_ba_hat_mit_submenu<const N: usize>(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        content: (&str, [&str; N]),
        menu: BaHatMitMenu,
        operation: &'static str,
    ) -> Vec<Message> {
        let (title, options) = content;
        let message = match encode_npc_menu(npc, title, options) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, operation, &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BaHatMit(menu),
                },
            );
        vec![message]
    }

    fn open_combine_tab(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        content: (&str, &str),
        operation: CombineOperation,
        operation_name: &'static str,
    ) -> Vec<Message> {
        let (instructions, title) = content;
        let message = match encode_open_tab_combine(instructions, title, npc) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, operation_name, &error),
        };
        let pending = OpenNpcMenu {
            map: player.map_id,
            npc,
            context: OpenNpcMenuContext::Combine(operation),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(session.id, pending);
        let mut messages = vec![message];
        if !self.supports_auto_crystal_menu(session.id) {
            messages.extend(self.auto_crystal_options(pending));
        }
        messages
    }

    fn handle_ba_hat_mit_base_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        selection: usize,
    ) -> Vec<Message> {
        if player.map_id.0 != 5 {
            return match selection {
                0 => self.open_ba_hat_mit_submenu(
                    session,
                    player,
                    pending.npc,
                    (
                        "Ta có thể giúp gì cho ngươi ?",
                        [
                            "Đóng thành\nSách cũ",
                            "Đổi Sách\nTuyệt kỹ",
                            "Giám định\nSách",
                            "Tẩy\nSách",
                            "Nâng cấp\nSách\nTuyệt kỹ",
                            "Hồi phục\nSách",
                            "Phân rã\nSách",
                            "Từ chối",
                        ],
                    ),
                    BaHatMitMenu::BookMenu,
                    "ba_hat_mit_book_menu",
                ),
                1 => self.open_ba_hat_mit_submenu(
                    session,
                    player,
                    pending.npc,
                    (
                        "Bùa của ta rất lợi hại, mua không ta bán cho?",
                        ["Bùa\n1 giờ", "Bùa\n8 giờ", "Bùa\n1 tháng", "Đóng"],
                    ),
                    BaHatMitMenu::CharmShop,
                    "ba_hat_mit_shop_menu",
                ),
                2 => self.open_combine_tab(
                    session,
                    player,
                    pending.npc,
                    (
                        "Đặt trang bị và nguyên liệu vào ô kết hợp",
                        "Nâng cấp vật phẩm",
                    ),
                    CombineOperation::UpgradeItem,
                    "upgrade_combine",
                ),
                3 => self.open_combine_tab(
                    session,
                    player,
                    pending.npc,
                    (
                        "Đặt các loại đá vào ô kết hợp để làm phép",
                        "Làm phép nhập đá",
                    ),
                    CombineOperation::NhapDa,
                    "nhap_da_combine",
                ),
                4 => self.open_combine_tab(
                    session,
                    player,
                    pending.npc,
                    (
                        "Đặt 7 viên Ngọc Rồng cùng loại để làm phép hợp nhất",
                        "Nhập Ngọc Rồng",
                    ),
                    CombineOperation::DragonBallCombine,
                    "dragon_ball_combine",
                ),
                _ => Vec::new(),
            };
        }
        match selection {
            0 => self.open_ba_hat_mit_submenu(
                session,
                player,
                pending.npc,
                (
                    "Ta có thể giúp gì cho ngươi ?",
                    [
                        "Ép sao\ntrang bị",
                        "Pha lê\nhoá\ntrang bị",
                        "Nâng cấp\nSao pha lê",
                        "Đánh bóng\nSao pha lê",
                        "Cường hoá\nLỗ sao\npha lê",
                        "Tạo đá Hematite",
                        "Từ chối",
                    ],
                ),
                BaHatMitMenu::PhaLe,
                "ba_hat_mit_phale_menu",
            ),
            1 => self.open_ba_hat_mit_submenu(
                session,
                player,
                pending.npc,
                (
                    "Ta sẽ nâng trang bị hủy diệt của ngươi\nlên một tầm cao mới hoàn toàn khác",
                    [
                        "Nâng cấp\nSKH thường",
                        "Nâng cấp\nSKH VIP",
                        "Đập đồ\nẢo hóa",
                        "Đập ấn\nTrang bị",
                        "Từ chối",
                    ],
                ),
                BaHatMitMenu::NangCapTrangBi,
                "ba_hat_mit_upgrade_menu",
            ),
            2 => self.handle_npc_map_change(session, player, MapId(112)),
            3 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                ("Nâng cấp Chân mệnh", "Nâng cấp Chân mệnh"),
                CombineOperation::ChanMenh,
                "chan_menh_combine",
            ),
            4 => self.open_event_costume_awakening_menu(session, player),
            _ => Vec::new(),
        }
    }

    fn handle_ba_hat_mit_crystal_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                (
                    "Vào hành trang\nChọn 1 trang bị có lỗ Sao Pha Lê\nChọn thêm 1 Sao Pha Lê hoặc Ngọc Rồng từ 1 đến 7 sao\n(Ngọc Rồng 3 sao: +3% sức đánh)\nSau đó chọn 'Nâng cấp'\nMuốn tạo thêm lỗ sao: chọn 'Pha lê hoá trang bị'",
                    "Ta sẽ phù phép\ncho trang bị của ngươi\ntrở nên mạnh mẽ",
                ),
                CombineOperation::CrystalInsert,
                "phale_combine",
            ),
            1 => self.open_ba_hat_mit_submenu(
                session,
                player,
                pending.npc,
                (
                    "Ngươi muốn pha lê hoá trang bị bằng cách nào?",
                    ["Bằng ngọc", "Từ chối"],
                ),
                BaHatMitMenu::PhaLeHoaMethod,
                "phale_method_menu",
            ),
            2 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                ("Nâng cấp sao pha lê", "Nâng cấp sao pha lê"),
                CombineOperation::NangCapSaoPhaLe,
                "phale_combine",
            ),
            3 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                ("Đánh bóng sao pha lê", "Đánh bóng sao pha lê"),
                CombineOperation::DanhBongSaoPhaLe,
                "phale_combine",
            ),
            4 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                ("Cường hóa lỗ sao pha lê", "Cường hóa lỗ sao"),
                CombineOperation::CuongHoaLoSaoPhaLe,
                "phale_combine",
            ),
            5 => self.open_combine_tab(
                session,
                player,
                pending.npc,
                ("Tạo đá Hematite", "Tạo đá Hematite"),
                CombineOperation::TaoDaHematite,
                "phale_combine",
            ),
            _ => Vec::new(),
        }
    }

    fn handle_ba_hat_mit_upgrade_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        selection: usize,
    ) -> Vec<Message> {
        let (instructions, title, op) = match selection {
            0 => (
                "Nâng cấp SKH thường",
                "Nâng cấp SKH",
                CombineOperation::SkhNormal,
            ),
            1 => (
                "Nâng cấp SKH VIP",
                "Nâng cấp SKH VIP",
                CombineOperation::SkhVip,
            ),
            2 => ("Đập đồ Ảo hóa", "Đập đồ Ảo hóa", CombineOperation::AoHoa),
            3 => (
                "Đập ấn Trang bị",
                "Đập ấn Trang bị",
                CombineOperation::AnTrangBi,
            ),
            _ => return Vec::new(),
        };
        self.open_combine_tab(
            session,
            player,
            npc,
            (instructions, title),
            op,
            "upgrade_combine",
        )
    }

    fn handle_pha_le_hoa_combine(
        &self,
        session: SessionContext,
        _player: &PlayerSnapshot,
        slot: usize,
        attempts: usize,
    ) -> Vec<Message> {
        let (updated_player, success, count, final_star, item_name) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            let player_mut = active.player_mut();
            let Some(item) = player_mut
                .inventory
                .iter_mut()
                .find(|item| usize::from(item.slot) == slot)
            else {
                return Self::notice("Trang bị không còn trong hành trang");
            };
            let item_name = self
                .catalog()
                .items
                .get(&item.template_id)
                .map_or_else(|| "Trang bị".to_string(), |t| t.name.clone());

            if !self.is_crystalizable_equipment(item) {
                return Self::notice("Trang bị không thể pha lê hóa");
            }

            cap_equipment_star_options(&mut item.options);
            let star = item
                .options
                .iter()
                .find(|opt| opt.option_id == EQUIPMENT_STAR_COUNT_OPTION_ID)
                .map_or(0, |opt| opt.param);
            let max_stars = self
                .combine_config
                .read()
                .expect("combine config poisoned")
                .star_limit();
            if star >= max_stars {
                return Self::notice(&format!("Trang bị đã đạt tối đa {max_stars} sao"));
            }
            let (ratio, gold, gem) = self.pha_le_hoa_cost(star);

            if player_mut.gold < gold {
                return Self::notice("Bạn không đủ vàng để thực hiện");
            }
            if player_mut.gems < gem {
                return Self::notice("Bạn không đủ ngọc để thực hiện");
            }

            let Ok(first_success) = crystal_batch::roll_attempts_to_success(ratio) else {
                return Self::notice("Không thể gieo tỉ lệ. Hãy thử lại");
            };
            let count = first_success
                .min(i64::try_from(attempts).unwrap_or(i64::MAX))
                .min(crystal_batch::affordable_attempts(player_mut.gold, gold))
                .min(crystal_batch::affordable_attempts(player_mut.gems, gem));
            player_mut.gold -= gold * count;
            player_mut.gems -= gem * count;
            let success = count == first_success;

            let mut final_star = star;
            if success {
                final_star = star.saturating_add(1).min(max_stars);
                crystal_batch::set_star_holes(item, final_star);
            }
            (player_mut.clone(), success, count, final_star, item_name)
        };

        let mut responses = Vec::new();
        if success {
            responses.push(encode_combine_success());
            responses.extend(Self::notice(&format!(
                "Chúc mừng bạn vừa pha lê hóa thành công {item_name} lên {final_star} sao pha lê sau {count} lần thử!"
            )));
        } else {
            responses.push(encode_combine_fail());
            responses.extend(Self::notice(&format!(
                "Pha lê hóa thất bại sau {count} lần thử!"
            )));
        }

        if let Ok(bag_msg) = encode_item_bag_update(&self.catalog(), &updated_player) {
            responses.push(bag_msg);
        }
        responses.push(encode_currency(
            &updated_player,
            self.client_version(session.id),
        ));
        responses.push(encode_player_stats(&updated_player));
        responses
    }

    fn crystal_star_state(item: &ItemStack) -> (i32, i32) {
        let star = item
            .options
            .iter()
            .find(|option| option.option_id == CRYSTAL_STAR_COUNT_OPTION_ID)
            .map_or(0, |option| option.param.clamp(0, MAX_EQUIPMENT_STARS));
        let empty_holes = item
            .options
            .iter()
            .find(|option| option.option_id == EQUIPMENT_STAR_COUNT_OPTION_ID)
            .map_or(0, |option| option.param.clamp(0, MAX_EQUIPMENT_STARS));
        (star, empty_holes)
    }

    fn ep_sao_gem_cost(&self, star: i32) -> i64 {
        self.combine_config
            .read()
            .expect("combine config poisoned")
            .ep_sao_gem_cost(star)
    }

    fn debit_gems_and_ruby(player: &mut PlayerSnapshot, amount: i64) {
        let from_ruby = player.ruby.max(0).min(amount.max(0));
        player.ruby = player.ruby.saturating_sub(from_ruby);
        let remaining = amount.saturating_sub(from_ruby);
        player.gems = player.gems.saturating_sub(remaining);
    }

    fn crystal_option_description(option: ItemOption) -> String {
        let name = match option.option_id {
            5 => "sát thương chí mạng",
            0 | 50 => "sức đánh",
            6 | 77 => "HP",
            80 => "hồi HP",
            81 => "hồi KI",
            94 => "giáp",
            95 => "hút HP",
            96 => "hút KI",
            97 => "phản sát thương",
            98 => "xuyên giáp chưởng",
            99 => "xuyên giáp cận chiến",
            100 => "vàng rơi",
            101 => "tiềm năng/sức mạnh",
            7 | 103 => "KI",
            108 => "né đòn",
            109 => "giảm HP",
            153 => "phát nổ",
            160 => "tiềm năng đệ tử",
            _ => "chỉ số",
        };
        let unit = if matches!(option.option_id, 0 | 6 | 7) {
            ""
        } else {
            "%"
        };
        format!("+{}{unit} {name}", option.param)
    }

    fn pha_le_hoa_cost(&self, star: i32) -> (f32, i64, i64) {
        self.combine_config
            .read()
            .expect("combine config poisoned")
            .pha_le_hoa_cost(star)
    }

    fn handle_open_noi_banh_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let title = format!(
            "Xin chào {}\nTôi là nồi nấu bánh\nTôi có thể giúp gì cho bạn",
            player.name
        );
        self.open_noi_banh_menu(
            session,
            player,
            NoiBanhMenu::Base,
            &title,
            &["Tự nấu\nbánh", "Từ chối"],
        )
    }

    fn handle_noi_banh_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: NoiBanhMenu,
        selection: usize,
    ) -> Vec<Message> {
        match (menu, selection) {
            (NoiBanhMenu::Base, 0) => self.open_noi_banh_menu(
                session,
                player,
                NoiBanhMenu::ChooseRecipe,
                "|0|Hãy tìm đủ nguyên liệu và chọn bánh muốn nấu\n",
                &["Nấu bánh\ntét", "Nấu bánh\nchưng", "Từ chối"],
            ),
            (NoiBanhMenu::Base, 1 | 2)
            | (NoiBanhMenu::ChooseRecipe, 2)
            | (NoiBanhMenu::Confirm(_), 1)
            | (NoiBanhMenu::Dismiss, 0) => Vec::new(),
            (NoiBanhMenu::ChooseRecipe, 0 | 1) => {
                let recipe = if selection == 0 {
                    NoiBanhRecipe::BanhTet
                } else {
                    NoiBanhRecipe::BanhChung
                };
                let available = noi_banh_has_requirements(player, recipe);
                let title = noi_banh_recipe_title(player, recipe, available);
                let option = match recipe {
                    NoiBanhRecipe::BanhTet => "Nấu bánh\ntét",
                    NoiBanhRecipe::BanhChung => "Nấu bánh\nchưng",
                };
                let context = if available {
                    NoiBanhMenu::Confirm(recipe)
                } else {
                    NoiBanhMenu::Dismiss
                };
                let options: &[&str] = if available {
                    &[option, "Từ chối"]
                } else {
                    &["Từ chối"]
                };
                self.open_noi_banh_menu(session, player, context, &title, options)
            }
            (NoiBanhMenu::Confirm(recipe), 0) => self.handle_cook_noi_banh(session, recipe),
            _ => Self::notice("Mục nấu bánh đã chọn không hợp lệ"),
        }
    }

    fn open_noi_banh_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        context: NoiBanhMenu,
        title: &str,
        options: &[&str],
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            NpcTemplateId(NOI_BANH_NPC_ID),
            title,
            options.iter().copied(),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "noi_banh_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(NOI_BANH_NPC_ID),
                    context: OpenNpcMenuContext::NoiBanh(context),
                },
            );
        vec![message]
    }

    fn handle_cook_noi_banh(&self, session: SessionContext, recipe: NoiBanhRecipe) -> Vec<Message> {
        let cooked = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nấu bánh sự kiện");
            };
            let mut next = player.as_ref().clone();
            let ingredients = noi_banh_ingredient_plan(&next, recipe.requirements())
                .ok_or(NoiBanhCookError::MissingRequirements);
            let result = ingredients.and_then(|ingredients| {
                if next.gold < NOI_BANH_GOLD_COST {
                    return Err(NoiBanhCookError::MissingRequirements);
                }
                EconomyService::debit_currency(&mut next, Currency::Gold, NOI_BANH_GOLD_COST)
                    .map_err(|error| map_noi_banh_economy_error(&error))?;
                let catalog = self.catalog();
                let template_id = nro_domain::ItemTemplateId(recipe.reward_template_id());
                let template = catalog
                    .items
                    .get(&template_id)
                    .ok_or(NoiBanhCookError::InvalidState)?;
                EconomyService::combine(
                    &mut next,
                    &ingredients,
                    InventoryItem {
                        template_id,
                        quantity: 1,
                        options: Vec::new(),
                        created_at_ms: unix_time_millis(),
                    },
                    template.is_up_to_up,
                    SHOP_STACK_LIMIT,
                )
                .map_err(|error| map_noi_banh_economy_error(&error))?;
                next.validate()
                    .map_err(|_| NoiBanhCookError::InvalidState)?;
                Ok(())
            });
            if let Err(error) = result {
                return match error {
                    NoiBanhCookError::MissingRequirements => Self::notice(&format!(
                        "Bạn không đủ nguyên liệu hoặc vàng để nấu {}!",
                        recipe.name()
                    )),
                    NoiBanhCookError::InventoryFull => {
                        Self::notice("Hành trang đã đầy, không thể nhận bánh")
                    }
                    NoiBanhCookError::InvalidState => Self::notice("Không thể nấu bánh lúc này"),
                };
            }
            **player = next;
            player.as_ref().clone()
        };

        let bag = match encode_item_bag_update(&self.catalog(), &cooked) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "noi_banh_bag_update", &error),
        };
        let mut responses = vec![
            bag,
            encode_currency(&cooked, self.client_version(session.id)),
        ];
        responses.extend(Self::notice(&format!(
            "Bạn đã nấu thành công {}!",
            recipe.name()
        )));
        responses
    }

    fn handle_open_tapion_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let (title, options): (&str, &[&str]) = match player.map_id.0 {
            TAPION_EVENT_MAP => (
                "Ác quỷ truyền thuyết Hirudegarn\nđã thoát khỏi phong ấn ngàn năm\nHãy giúp tôi chế ngự nó",
                &["Đồng ý", "Từ chối"],
            ),
            TAPION_EVENT_DUNGEON_MAP => ("Tôi sẽ đưa bạn về", &["Đồng ý", "Từ chối"]),
            _ => return Self::notice("Tapion không có việc gì ở bản đồ này"),
        };
        let message =
            match encode_npc_menu(NpcTemplateId(TAPION_NPC_ID), title, options.iter().copied()) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "tapion_menu", &error),
            };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(TAPION_NPC_ID),
                    context: OpenNpcMenuContext::Tapion(TapionMenu::Base),
                },
            );
        vec![message]
    }

    fn handle_tapion_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: TapionMenu,
        selection: usize,
    ) -> Vec<Message> {
        self.handle_tapion_menu_selection_at(session, player, menu, selection, unix_time_millis())
    }

    fn handle_tapion_menu_selection_at(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: TapionMenu,
        selection: usize,
        now_ms: u64,
    ) -> Vec<Message> {
        if menu != TapionMenu::Base || selection != 0 {
            return Vec::new();
        }
        match player.map_id.0 {
            TAPION_EVENT_MAP => {
                if !(22..=23).contains(&bangkok_hour_at(now_ms)) {
                    return Self::notice("Vui lòng quay lại vào lúc 22h");
                }
                self.handle_non_spaceship_map_change(
                    session,
                    player,
                    MapId(TAPION_EVENT_DUNGEON_MAP),
                    Position { x: 200, y: 360 },
                )
            }
            TAPION_EVENT_DUNGEON_MAP => self.handle_non_spaceship_map_change(
                session,
                player,
                MapId(TAPION_EVENT_MAP),
                Position { x: 1_000, y: 360 },
            ),
            _ => Self::notice("Tapion không có việc gì ở bản đồ này"),
        }
    }

    fn handle_non_spaceship_map_change(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
        position: Position,
    ) -> Vec<Message> {
        match self.world.execute(WorldCommand::ChangeMap {
            player_id: player.id,
            map_id,
            position,
            preferred_zone: None,
        }) {
            Ok(response) => {
                if let Some(location) = response.location {
                    self.sessions
                        .lock()
                        .expect("session state poisoned")
                        .set_location(
                            session.id,
                            location.map_id,
                            location.zone_id,
                            Some(position),
                        );
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                self.active_player(session.id).map_or_else(
                    || Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại"),
                    |active| self.map_arrival_messages(session, &active),
                )
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "content",
                    "tapion_map_change_rejected",
                    &[
                        ("player_id", player.id.to_string()),
                        ("target_map", map_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Khu vực Hirudegarn hiện không sẵn sàng")
            }
        }
    }

    fn handle_clan_instance_map_change(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
        zone_id: ZoneId,
        position: Position,
    ) -> (bool, Vec<Message>) {
        match self.world.execute(WorldCommand::ChangeMapInZone {
            player_id: player.id,
            zone: ZoneKey { map_id, zone_id },
            position,
        }) {
            Ok(response) => {
                if let Some(location) = response.location {
                    self.sessions
                        .lock()
                        .expect("session state poisoned")
                        .set_location(
                            session.id,
                            location.map_id,
                            location.zone_id,
                            Some(position),
                        );
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                (
                    true,
                    self.active_player(session.id).map_or_else(
                        || Self::notice("Phiên người chơi không còn hoạt động"),
                        |active| self.map_arrival_messages(session, &active),
                    ),
                )
            }
            Err(WorldError::ZoneFull(_)) => (false, Self::notice("Khu phụ bản đang đầy")),
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "instance",
                    "clan_instance_map_change_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("target_map", map_id.to_string()),
                        ("zone_id", zone_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                (false, Self::notice("Không thể vào phụ bản lúc này"))
            }
        }
    }

    // ────────────────────────────────────────────────────────────────────────────
    // Gender-restricted shop NPCs: Bulma (Earth, id 7), Dende (Namek, id 8),
    //                               Appule (Saiyan, id 9)
    // Java: Bulma.java, Dende.java, Appule.java
    // ────────────────────────────────────────────────────────────────────────────

    fn handle_open_gender_shop_npc(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc_id: i16,
    ) -> Vec<Message> {
        let (npc, required_gender, rejection_msg, greeting) = match npc_id {
            BULMA_NPC_ID => (
                GenderShopNpc::Bulma,
                Gender::Earth,
                "Xin lỗi cưng, chị chỉ bán đồ cho người Trái Đất",
                "Cậu cần trang bị gì cứ đến chỗ tôi nhé",
            ),
            DENDE_NPC_ID => (
                GenderShopNpc::Dende,
                Gender::Namek,
                "Xin lỗi anh, em chỉ bán đồ cho dân tộc Namếc",
                "Anh cần trang bị gì cứ đến chỗ em nhé",
            ),
            APPULE_NPC_ID => (
                GenderShopNpc::Appule,
                Gender::Saiyan,
                "Về hành tinh hạ đẳng của ngươi mà mua đồ cùi nhé. Tại đây ta chỉ bán đồ cho người Xayda thôi",
                "Ngươi cần trang bị gì cứ đến chỗ ta nhé",
            ),
            _ => return Self::notice("NPC không xác định"),
        };

        if player.gender != required_gender {
            let message = match encode_npc_menu(NpcTemplateId(npc_id), rejection_msg, ["Đóng"]) {
                Ok(msg) => msg,
                Err(e) => return Self::protocol_failure(session, "gender_shop_rejection", &e),
            };
            self.open_npc_menus
                .lock()
                .expect("NPC menu registry poisoned")
                .insert(
                    session.id,
                    OpenNpcMenu {
                        map: player.map_id,
                        npc: NpcTemplateId(npc_id),
                        context: OpenNpcMenuContext::GenderShop(npc),
                    },
                );
            return vec![message];
        }

        // Correct gender — show shop button
        let message =
            match encode_npc_menu(NpcTemplateId(npc_id), greeting, ["Cửa\nhàng", "Từ chối"])
            {
                Ok(msg) => msg,
                Err(e) => return Self::protocol_failure(session, "gender_shop_menu", &e),
            };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(npc_id),
                    context: OpenNpcMenuContext::GenderShop(npc),
                },
            );
        vec![message]
    }

    fn handle_gender_shop_npc_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        npc: GenderShopNpc,
        selection: usize,
    ) -> Vec<Message> {
        let (npc_id, required_gender, _rejection_msg) = match npc {
            GenderShopNpc::Bulma => (
                BULMA_NPC_ID,
                Gender::Earth,
                "Xin lỗi cưng, chị chỉ bán đồ cho người Trái Đất",
            ),
            GenderShopNpc::Dende => (
                DENDE_NPC_ID,
                Gender::Namek,
                "Xin lỗi anh, em chỉ bán đồ cho dân tộc Namếc",
            ),
            GenderShopNpc::Appule => (
                APPULE_NPC_ID,
                Gender::Saiyan,
                "Về hành tinh hạ đẳng của ngươi mà mua đồ cùi nhé",
            ),
        };

        if player.gender != required_gender {
            return Vec::new();
        }

        match selection {
            0 => {
                // Open shop: find the shop linked to this NPC
                let shop_id = self
                    .catalog()
                    .shops
                    .values()
                    .find(|s| s.npc_id == NpcTemplateId(npc_id))
                    .map(|s| s.id);
                match shop_id {
                    Some(id) => self.handle_open_shop(session, player, pending, id),
                    None => Self::notice("Cửa hàng chưa có sẵn"),
                }
            }
            _ => Vec::new(), // "Từ chối" or dismiss
        }
    }

    // ────────────────────────────────────────────────────────────────────────────
    // Home elder NPCs: QuyLaoKame (Earth, id 13), TruongLaoGuru (Namek, id 14),
    //                  VuaVegeta (Saiyan, id 15)
    // Java: QuyLaoKame.java, TruongLaoGuru.java, VuaVegeta.java
    //
    // These NPCs are each restricted to their planet's race and show:
    //  - Root: "Nói chuyện" | "Từ chối"
    //  - Talk sub-menu: "Nhiệm vụ" | "Học Kỹ năng" (clan features skipped)
    // ────────────────────────────────────────────────────────────────────────────

    fn handle_open_home_elder_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc_id: i16,
    ) -> Vec<Message> {
        let (required_gender, rejection_msg, greeting) = match npc_id {
            QUY_LAO_KAME_NPC_ID => (
                None,
                "Con hãy về hành tinh của mình mà thể hiện",
                "Con muốn hỏi gì nào?",
            ),
            TRUONG_LAO_GURU_NPC_ID => (
                Some(Gender::Namek),
                "Con hãy về hành tinh của mình mà thể hiện",
                "Chào con, ta rất vui khi gặp con\nCon muốn làm gì nào ?",
            ),
            VUA_VEGETA_NPC_ID => (
                Some(Gender::Saiyan),
                "Con hãy về hành tinh của mình mà thể hiện",
                "Chào con, ta rất vui khi gặp được con\nCon muốn làm gì nào ?",
            ),
            _ => return Self::notice("NPC không xác định"),
        };

        if let Some(req_gender) = required_gender
            && player.gender != req_gender
        {
            let message = match encode_npc_menu(NpcTemplateId(npc_id), rejection_msg, ["Đóng"]) {
                Ok(msg) => msg,
                Err(e) => return Self::protocol_failure(session, "home_elder_menu", &e),
            };
            return vec![message];
        }

        let base_options: &[&str] = if npc_id == QUY_LAO_KAME_NPC_ID {
            &["Nói\nchuyện", "Cửa hàng\nSự Kiện", "Từ chối"]
        } else {
            &["Nói\nchuyện", "Từ chối"]
        };
        let message = match encode_npc_menu(
            NpcTemplateId(npc_id),
            greeting,
            base_options.iter().copied(),
        ) {
            Ok(msg) => msg,
            Err(e) => return Self::protocol_failure(session, "home_elder_menu", &e),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(npc_id),
                    context: OpenNpcMenuContext::HomeElder(HomeElderMenu::Base),
                },
            );
        vec![message]
    }

    fn handle_home_elder_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        menu: HomeElderMenu,
        selection: usize,
    ) -> Vec<Message> {
        // Resolve current task name from catalog
        let task_name: String = self.catalog().tasks.get(&player.main_task.id).map_or_else(
            || "Không có nhiệm vụ".to_string(),
            |t| {
                let sub = t.sub_tasks.get(usize::from(player.main_task.index));
                sub.map_or_else(|| t.name.clone(), |s| s.name.clone())
            },
        );

        match menu {
            HomeElderMenu::Base => match selection {
                1 if pending.npc.0 == QUY_LAO_KAME_NPC_ID => {
                    return self.handle_open_delegated_shop(session, player, 30);
                }
                0 => {
                    let mut options = vec!["Nhiệm vụ", "Học\nKỹ năng"];
                    if pending.npc.0 == QUY_LAO_KAME_NPC_ID {
                        options.push("Bản đồ\nkho báu");
                    }
                    if player.clan_id.is_some() {
                        options.push("Về khu\nvực bang");
                    }
                    let is_leader = {
                        if let Some(cid) = player.clan_id {
                            let clans = self.clans.lock().expect("clans lock poisoned");
                            clans.get(&cid).is_some_and(|c| {
                                c.members.iter().any(|m| m.id == player.id && m.role == 0)
                            })
                        } else {
                            false
                        }
                    };
                    if is_leader {
                        options.push("Giải tán\nBang hội");
                    }
                    let message = match encode_npc_menu(
                        pending.npc,
                        "Chào con, ta rất vui khi gặp con\nCon muốn làm gì nào ?",
                        options,
                    ) {
                        Ok(msg) => msg,
                        Err(e) => return Self::protocol_failure(session, "home_elder_talk", &e),
                    };
                    self.open_npc_menus
                        .lock()
                        .expect("NPC menu registry poisoned")
                        .insert(
                            session.id,
                            OpenNpcMenu {
                                map: pending.map,
                                npc: pending.npc,
                                context: OpenNpcMenuContext::HomeElder(HomeElderMenu::Talk),
                            },
                        );
                    let mut out = vec![message];
                    out.extend(Self::notice(&task_name));
                    out
                }
                _ => Vec::new(),
            },
            HomeElderMenu::Talk => {
                let has_treasure = pending.npc.0 == QUY_LAO_KAME_NPC_ID;
                let has_clan = player.clan_id.is_some();
                let is_leader = {
                    if let Some(cid) = player.clan_id {
                        let clans = self.clans.lock().expect("clans lock poisoned");
                        clans.get(&cid).is_some_and(|c| {
                            c.members.iter().any(|m| m.id == player.id && m.role == 0)
                        })
                    } else {
                        false
                    }
                };

                let mut current_idx = 0;
                if selection == current_idx {
                    return Self::notice(&task_name);
                }
                current_idx += 1;
                if selection == current_idx {
                    return Self::notice("Bạn đã học hết các kỹ năng");
                }
                current_idx += 1;
                if has_treasure {
                    if selection == current_idx {
                        return self.handle_open_treasure_menu(session, player, pending.npc);
                    }
                    current_idx += 1;
                    if selection == current_idx {
                        let message = match encode_npc_menu(
                            pending.npc,
                            "Đổi phiếu bé ngoan lấy quà tặng:",
                            ["30 Phiếu: Mèo mun", "50 Phiếu: Xí muội", "Từ chối"],
                        ) {
                            Ok(msg) => msg,
                            Err(e) => return Self::protocol_failure(session, "doi_phieu_menu", &e),
                        };
                        self.open_npc_menus
                            .lock()
                            .expect("open menus lock poisoned")
                            .insert(
                                session.id,
                                OpenNpcMenu {
                                    map: pending.map,
                                    npc: pending.npc,
                                    context: OpenNpcMenuContext::QuyLaoDoiPhieu,
                                },
                            );
                        return vec![message];
                    }
                    current_idx += 1;
                }
                if has_clan {
                    if selection == current_idx {
                        return self.handle_spaceship_map_change(
                            session,
                            player,
                            MapId(153),
                            Some(ZoneId(0)),
                        );
                    }
                    current_idx += 1;
                }
                if is_leader && selection == current_idx {
                    let message = match encode_npc_menu(
                        pending.npc,
                        "Con có chắc muốn giải tán bang hội không?",
                        ["Đồng ý", "Từ chối"],
                    ) {
                        Ok(msg) => msg,
                        Err(e) => {
                            return Self::protocol_failure(session, "confirm_dissolve_clan", &e);
                        }
                    };
                    self.open_npc_menus
                        .lock()
                        .expect("NPC menu registry poisoned")
                        .insert(
                            session.id,
                            OpenNpcMenu {
                                map: pending.map,
                                npc: pending.npc,
                                context: OpenNpcMenuContext::HomeElder(
                                    HomeElderMenu::ConfirmDissolveClan,
                                ),
                            },
                        );
                    return vec![message];
                }
                Vec::new()
            }
            HomeElderMenu::ConfirmDissolveClan => match selection {
                0 => self.handle_dissolve_clan(session),
                _ => Vec::new(),
            },
        }
    }

    fn handle_open_red_ribbon_guard_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Lính canh chỉ tiếp thành viên bang hội");
        };
        let now_ms = unix_time_millis();
        let day = black_ball_clock(now_ms).day;
        let opened_today = self
            .live_ops
            .read()
            .red_ribbon_last_day
            .get(&clan_id.0)
            .copied()
            == Some(day);
        let (title, available) = {
            let scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            if let Some(instance) = scheduled.clan_instances.red_ribbon.get(&clan_id) {
                let minutes = instance
                    .pickup_expires_at_ms
                    .unwrap_or(instance.expires_at_ms)
                    .saturating_sub(now_ms)
                    .div_ceil(60_000);
                (
                    format!(
                        "Bang hội đang đánh Trại Độc Nhãn. Còn khoảng {minutes} phút, ngươi có muốn tham gia không?"
                    ),
                    instance.ready && minutes > 0,
                )
            } else if opened_today {
                (
                    "Bang hội đã tham gia Doanh trại hôm nay, hãy quay lại vào ngày mai".to_owned(),
                    false,
                )
            } else {
                (
                    "Hôm nay bang hội chưa vào Trại Độc Nhãn. Ngươi có muốn mở phụ bản miễn phí không?"
                        .to_owned(),
                    true,
                )
            }
        };
        let mut options = vec![
            if available { "Tham gia" } else { "Đóng" },
            "Từ chối",
            "Hướng dẫn",
        ];
        if (player.main_task.id, player.main_task.index) == (19, 1) {
            options.push("Bỏ qua\nNhiệm vụ");
        }
        let message = match encode_npc_menu(NpcTemplateId(25), &title, options) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "red_ribbon_guard", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(25),
                    context: OpenNpcMenuContext::RedRibbonGuard,
                },
            );
        vec![message]
    }

    fn handle_red_ribbon_guard_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.join_or_open_red_ribbon(session, player),
            2 => Self::notice(
                "Vừa gia nhập bang hội là có thể vào Doanh trại ngay, không cần chờ 2 ngày. Mỗi bang được mở 1 lần mỗi ngày, kéo dài 30 phút. Quái và boss mạnh theo tổng chỉ số thành viên trực tuyến; hạ hết rồi tìm Độc Nhãn để có 5 phút nhặt ngọc.",
            ),
            3 if (player.main_task.id, player.main_task.index) == (19, 1) => {
                self.advance_red_ribbon_task(session)
            }
            _ => Vec::new(),
        }
    }

    fn handle_open_red_ribbon_cyclops_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Bạn không thuộc bang hội của phụ bản này");
        };
        let now_ms = unix_time_millis();
        let title = {
            let scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let Some(instance) = scheduled.clan_instances.red_ribbon.get(&clan_id) else {
                return Self::notice("Doanh trại của bang hội không còn hoạt động");
            };
            if instance.zone_id != player.zone_id {
                return Self::notice("Bạn không thuộc khu Doanh trại này");
            }
            if let Some(deadline) = instance.pickup_expires_at_ms {
                format!(
                    "Ngọc đã được giấu khắp Doanh trại. Còn {} giây để tìm!",
                    deadline.saturating_sub(now_ms).div_ceil(1_000)
                )
            } else if instance.won {
                "Ta chịu thua! Ta đã giấu ngọc khắp doanh trại, các ngươi chỉ có 5 phút để tìm."
                    .to_owned()
            } else {
                "Muốn lấy kho báu thì hãy tiêu diệt toàn bộ quái và boss trong doanh trại trước!"
                    .to_owned()
            }
        };
        let message = match encode_npc_menu(NpcTemplateId(26), &title, ["Tìm ngọc", "Từ chối"])
        {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "red_ribbon_cyclops", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(26),
                    context: OpenNpcMenuContext::RedRibbonCyclops,
                },
            );
        vec![message]
    }

    fn handle_red_ribbon_cyclops_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        if selection != 0 {
            return Vec::new();
        }
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Bạn không thuộc bang hội của phụ bản này");
        };
        let now_ms = unix_time_millis();
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let Some(instance) = scheduled.clan_instances.red_ribbon.get_mut(&clan_id) else {
            return Self::notice("Doanh trại đã kết thúc");
        };
        let zone_id = instance.zone_id;
        if instance.zone_id != player.zone_id {
            return Self::notice("Bạn không thuộc khu Doanh trại này");
        }
        if !instance.won {
            return Self::notice("Hãy tiêu diệt toàn bộ quái và boss trước");
        }
        if let Some(deadline) = instance.pickup_expires_at_ms {
            return Self::notice(&format!(
                "Kho báu đã xuất hiện, còn {} giây",
                deadline.saturating_sub(now_ms).div_ceil(1_000)
            ));
        }
        if now_ms >= instance.expires_at_ms {
            return Self::notice("Doanh trại đã hết giờ");
        }
        let mut drops = Vec::new();
        let catalog = self.catalog();
        for map_id in RED_RIBBON_FIRST_MAP..=RED_RIBBON_LAST_MAP {
            let Some(map) = catalog.maps.get(&MapId(map_id)) else {
                continue;
            };
            let geometry = self.map_geometries.load(map.id, map.tile_id).ok();
            let width = geometry
                .as_ref()
                .map_or(1_200_i16, |value| value.width_pixels());
            let reward_count = if map_id == RED_RIBBON_LAST_MAP {
                5_i16
            } else {
                3
            };
            for index in 0..reward_count {
                let seed = unix_time_nanos()
                    ^ u64::from(map_id.unsigned_abs()).rotate_left(17)
                    ^ u64::from(index.unsigned_abs()).rotate_left(39);
                let span = i32::from(width.saturating_sub(200)).max(1);
                let x = 100_i16.saturating_add(
                    i16::try_from(seed % u64::try_from(span).unwrap_or(1)).unwrap_or(0),
                );
                let template_id = match index {
                    3 => ItemTemplateId(859),
                    4 => ItemTemplateId(956),
                    _ => ItemTemplateId(16 + i16::try_from(seed % 4).unwrap_or(0)),
                };
                let y = geometry
                    .as_ref()
                    .map_or(100, |value| value.y_physic_in_top(x, 100));
                drops.push((
                    ZoneKey {
                        map_id: MapId(map_id),
                        zone_id,
                    },
                    template_id,
                    Position { x, y },
                ));
            }
        }
        let response = match self
            .world
            .execute(WorldCommand::DropUnownedMapItems { items: drops })
        {
            Ok(response) => response,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "instance",
                    "red_ribbon_treasure_drop_failed",
                    &[("error", error.to_string())],
                );
                return Self::notice("Chưa thể rải kho báu. Hãy thử lại.");
            }
        };
        instance.pickup_expires_at_ms =
            Some(unix_time_millis().saturating_add(RED_RIBBON_PICKUP_MS));
        drop(scheduled);
        self.dispatch_world_response(&response);
        let dropped = response.map_items.len();
        let mut messages = Self::notice(&format!(
            "Độc Nhãn đã giấu {dropped} vật phẩm, gồm ngọc rồng và mảnh thẻ Độc Nhãn, Đội trưởng Vàng. Bạn có 5 phút để tìm!"
        ));
        let clients = self.red_ribbon_sessions(clan_id, zone_id);
        for session_id in clients {
            if session_id != session.id {
                self.send_session_messages(
                    session_id,
                    vec![encode_item_time(101, RED_RIBBON_PICKUP_MS)],
                    "red_ribbon_timer",
                );
            }
        }
        messages.push(encode_item_time(101, RED_RIBBON_PICKUP_MS));
        messages
    }

    fn handle_open_treasure_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Hãy tham gia bang hội trước");
        };
        let active = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .treasure
            .get(&clan_id)
            .map(|instance| (instance.level, instance.ready));
        let (title, action) = active.map_or_else(
            || (
                "Đây là bản đồ kho báu hải tặc tí hon. Hãy chọn cấp độ từ 1 đến 110 vừa sức bang hội."
                    .to_owned(),
                "Chọn cấp độ",
            ),
            |(level, ready)| {
                (
                    format!(
                        "Bang hội đang ở Hang kho báu cấp {level}. {}",
                        if ready {
                            "Con có muốn tham gia không?"
                        } else {
                            "Phụ bản đang được chuẩn bị..."
                        }
                    ),
                    if ready { "Tham gia" } else { "Đợi một chút" },
                )
            },
        );
        let message = match encode_npc_menu(npc, &title, [action, "Từ chối"]) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "treasure_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::Treasure,
                },
            );
        vec![message]
    }

    fn handle_treasure_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        if selection != 0 {
            return Vec::new();
        }
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Hãy tham gia bang hội trước");
        };
        if self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .treasure
            .contains_key(&clan_id)
        {
            return self.join_treasure_instance(session, player);
        }
        let form = match encode_input_form(
            "Chọn cấp Hang kho báu",
            [("Cấp độ 1-110", InputFieldKind::Numeric)],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "treasure_level_form", &error),
        };
        self.pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .insert(session.id, PendingInput::TreasureLevel);
        vec![form]
    }

    fn handle_treasure_level_submission(
        &self,
        session: SessionContext,
        values: &[String],
    ) -> Vec<Message> {
        let [level] = values else {
            return Self::notice("Biểu mẫu cấp độ không hợp lệ");
        };
        let Ok(level) = level.trim().parse::<u8>() else {
            return Self::notice("Cấp độ phải là số từ 1 đến 110");
        };
        if !(1..=110).contains(&level) {
            return Self::notice("Cấp Hang kho báu chỉ từ 1 đến 110");
        }
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước");
        };
        self.open_treasure_instance(session, &player, level)
    }

    fn clan_instance_zone_capacity(&self, first_map: i16, last_map: i16) -> i16 {
        (first_map..=last_map)
            .filter_map(|map_id| self.catalog().maps.get(&MapId(map_id)).map(|map| map.zones))
            .min()
            .unwrap_or(0)
            .max(0)
    }

    fn clan_online_combat_totals(&self, clan_id: nro_domain::ClanId) -> (i64, i64) {
        self.sessions
            .lock()
            .expect("session state poisoned")
            .values()
            .filter_map(|state| match state {
                SessionState::Active(player) if player.clan_id == Some(clan_id) => {
                    let stats = player.derived_stats();
                    Some((stats.max_hp, stats.attack))
                }
                _ => None,
            })
            .fold(
                (0_i64, 0_i64),
                |(hp, attack), (member_hp, member_attack)| {
                    (
                        hp.saturating_add(member_hp),
                        attack.saturating_add(member_attack),
                    )
                },
            )
    }

    fn instance_remaining_mobs(&self, first_map: i16, last_map: i16) -> HashSet<(MapId, i16)> {
        let catalog = self.catalog();
        (first_map..=last_map)
            .filter_map(|map_id| catalog.maps.get(&MapId(map_id)))
            .flat_map(|map| {
                map.mob_spawns
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, _)| {
                        i16::try_from(index).ok().map(|index| (map.id, index))
                    })
            })
            .collect()
    }

    fn configure_red_ribbon_mobs(
        &self,
        zone_id: ZoneId,
        total_hp: i64,
        total_attack: i64,
    ) -> Result<(), String> {
        let total_hp = total_hp.max(1);
        let total_attack = total_attack.max(1);
        let catalog = self.catalog();
        for map_id in RED_RIBBON_FIRST_MAP..=RED_RIBBON_LAST_MAP {
            let Some(map) = catalog.maps.get(&MapId(map_id)) else {
                continue;
            };
            if map.mob_spawns.is_empty() {
                continue;
            }
            let configurations = map
                .mob_spawns
                .iter()
                .enumerate()
                .filter_map(|(index, spawn)| {
                    let index = i16::try_from(index).ok()?;
                    let factor = i64::from(spawn.template_id.0.max(1));
                    let max_hp = total_attack.saturating_mul(factor).max(1);
                    let attack = total_hp.saturating_div(factor).max(1);
                    let damage_percent = attack
                        .saturating_mul(100)
                        .saturating_add(max_hp.saturating_sub(1))
                        .saturating_div(max_hp)
                        .clamp(1, i64::from(i16::MAX));
                    let template = catalog.mobs.get(&spawn.template_id)?;
                    Some(WorldMobConfiguration {
                        index,
                        max_hp,
                        level: spawn.level,
                        elite_level: 0,
                        damage_percent: i16::try_from(damage_percent).unwrap_or(i16::MAX),
                        potential_percent: template.potential_percent.max(0),
                    })
                })
                .collect::<Vec<_>>();
            let response = self
                .world
                .execute(WorldCommand::ConfigureZoneMobs {
                    zone: ZoneKey {
                        map_id: MapId(map_id),
                        zone_id,
                    },
                    configurations,
                })
                .map_err(|error| error.to_string())?;
            self.dispatch_world_response(&response);
        }
        Ok(())
    }

    fn configure_treasure_mobs(&self, zone_id: ZoneId, level: u8) -> Result<(), String> {
        let level = i64::from(level);
        let catalog = self.catalog();
        for map_id in TREASURE_FIRST_MAP..=TREASURE_LAST_MAP {
            let Some(map) = catalog.maps.get(&MapId(map_id)) else {
                continue;
            };
            if map.mob_spawns.is_empty() {
                continue;
            }
            let configurations = map
                .mob_spawns
                .iter()
                .enumerate()
                .filter_map(|(index, spawn)| {
                    let index_i16 = i16::try_from(index).ok()?;
                    let elite = (map_id == 135 && matches!(index, 5 | 10))
                        || (matches!(map_id, 136 | 137) && index == 5);
                    let factor = i64::from(spawn.template_id.0.max(1));
                    let elite_multiplier = if elite { 10_i64 } else { 1_i64 };
                    let max_hp = level
                        .saturating_mul(3_107)
                        .saturating_mul(50)
                        .saturating_mul(factor)
                        .saturating_mul(elite_multiplier)
                        .max(1);
                    let attack = level
                        .saturating_mul(31)
                        .saturating_mul(50)
                        .saturating_mul(factor)
                        .saturating_mul(elite_multiplier)
                        .max(1);
                    let damage_percent = attack
                        .saturating_mul(100)
                        .saturating_add(max_hp.saturating_sub(1))
                        .saturating_div(max_hp)
                        .clamp(1, i64::from(i16::MAX));
                    let template = catalog.mobs.get(&spawn.template_id)?;
                    Some(WorldMobConfiguration {
                        index: index_i16,
                        max_hp,
                        level: spawn.level,
                        elite_level: i8::from(elite),
                        damage_percent: i16::try_from(damage_percent).unwrap_or(i16::MAX),
                        potential_percent: template.potential_percent.max(0),
                    })
                })
                .collect::<Vec<_>>();
            let response = self
                .world
                .execute(WorldCommand::ConfigureZoneMobs {
                    zone: ZoneKey {
                        map_id: MapId(map_id),
                        zone_id,
                    },
                    configurations,
                })
                .map_err(|error| error.to_string())?;
            self.dispatch_world_response(&response);
        }
        Ok(())
    }

    fn spawn_prepared_instance_bosses(
        &self,
        zone_id: ZoneId,
        bosses: &[PreparedInstanceBoss],
    ) -> Result<(), String> {
        let mut registered = Vec::new();
        for boss in bosses {
            let definition = instance_boss_definition(&self.catalog(), boss);
            if let Err(error) = self
                .world
                .execute(WorldCommand::RegisterBoss { definition })
            {
                for boss_id in registered {
                    let _ = self.world.execute(WorldCommand::RemoveBoss { boss_id });
                }
                return Err(error.to_string());
            }
            registered.push(boss.runtime_id);
            match self.world.execute(WorldCommand::SpawnBoss {
                boss_id: boss.runtime_id,
                map_id: boss.map_id,
                preferred_zone: Some(zone_id),
                position: Some(boss.position),
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => {
                    for boss_id in registered {
                        let _ = self.world.execute(WorldCommand::RemoveBoss { boss_id });
                    }
                    return Err(error.to_string());
                }
            }
        }
        Ok(())
    }

    fn abort_clan_instance_setup(
        &self,
        kind: ClanInstanceKind,
        clan_id: nro_domain::ClanId,
        bosses: &[PreparedInstanceBoss],
    ) {
        let closing_red_zone = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let closing_red_zone = match kind {
                ClanInstanceKind::RedRibbon => {
                    let zone = scheduled
                        .clan_instances
                        .red_ribbon
                        .remove(&clan_id)
                        .map(|instance| instance.zone_id);
                    scheduled
                        .clan_instances
                        .closing_red_ribbon_zones
                        .extend(zone);
                    zone
                }
                ClanInstanceKind::Treasure => {
                    scheduled.clan_instances.treasure.remove(&clan_id);
                    None
                }
            };
            for boss in bosses {
                scheduled.clan_instances.bosses.remove(&boss.runtime_id);
            }
            closing_red_zone
        };
        for boss in bosses {
            let _ = self.world.execute(WorldCommand::RemoveBoss {
                boss_id: boss.runtime_id,
            });
        }
        if let Some(zone_id) = closing_red_zone {
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .clan_instances
                .closing_red_ribbon_zones
                .remove(&zone_id);
        }
    }

    fn join_or_open_red_ribbon(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Hãy tham gia bang hội trước");
        };
        let existing = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .red_ribbon
            .get(&clan_id)
            .map(|instance| {
                (
                    instance.zone_id,
                    instance.ready,
                    instance
                        .pickup_expires_at_ms
                        .unwrap_or(instance.expires_at_ms),
                )
            });
        if let Some((zone_id, ready, deadline)) = existing {
            if deadline <= unix_time_millis() {
                return Self::notice("Doanh trại đã hết giờ");
            }
            if !ready {
                return Self::notice("Doanh trại đang được chuẩn bị, hãy thử lại sau vài giây");
            }
            let (entered, mut messages) = self.handle_clan_instance_map_change(
                session,
                player,
                MapId(RED_RIBBON_FIRST_MAP),
                zone_id,
                Position { x: 60, y: 432 },
            );
            if entered {
                messages.push(encode_item_time(
                    101,
                    deadline.saturating_sub(unix_time_millis()),
                ));
            }
            return messages;
        }

        let now_ms = unix_time_millis();
        let day = black_ball_clock(now_ms).day;
        let capacity = self.clan_instance_zone_capacity(RED_RIBBON_FIRST_MAP, RED_RIBBON_LAST_MAP);
        if capacity <= 0 {
            return Self::notice("Dữ liệu bản đồ Doanh trại chưa sẵn sàng");
        }
        let (total_hp, total_attack) = self.clan_online_combat_totals(clan_id);
        let remaining_mobs =
            self.instance_remaining_mobs(RED_RIBBON_FIRST_MAP, RED_RIBBON_LAST_MAP);
        if self
            .live_ops
            .read()
            .red_ribbon_last_day
            .get(&clan_id.0)
            .copied()
            == Some(day)
        {
            return Self::notice("Bang hội đã tham gia Doanh trại hôm nay");
        }
        let (zone_id, bosses) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            if scheduled.clan_instances.red_ribbon.contains_key(&clan_id) {
                return Self::notice("Doanh trại đang được mở, hãy thử lại sau vài giây");
            }
            let mut used = scheduled.clan_instances.closing_red_ribbon_zones.clone();
            used.extend(
                scheduled
                    .clan_instances
                    .red_ribbon
                    .values()
                    .map(|instance| instance.zone_id),
            );
            let Some(zone_id) = (0..capacity).map(ZoneId).find(|zone| !used.contains(zone)) else {
                return Self::notice("Doanh trại đã đầy, hãy quay lại sau");
            };
            let base_attack = total_hp.saturating_div(20).max(1);
            let base_hp = total_attack.saturating_mul(50).max(1);
            let definitions = [
                (-7, 54, "Ninja Áo Tím", 123, 124, 125, 120_i64, 190, 312),
                (-5, 55, "Trung úy Thép", 129, 130, 131, 115, 884, 312),
                (-8, 57, "Rôbốt Vệ Sĩ 00", 138, 139, 140, 130, 300, 312),
                (-9, 57, "Rôbốt Vệ Sĩ 01", 138, 139, 140, 130, 540, 312),
                (-10, 57, "Rôbốt Vệ Sĩ 02", 138, 139, 140, 130, 780, 312),
                (-11, 57, "Rôbốt Vệ Sĩ 03", 138, 139, 140, 130, 1_020, 312),
                (-4, 59, "Trung úy Trắng", 141, 142, 143, 100, 198, 456),
                (-6, 62, "Trung úy Xanh Lơ", 135, 136, 137, 110, 1_210, 384),
            ];
            let bosses = definitions
                .into_iter()
                .map(
                    |(canonical_id, map_id, name, head, body, leg, percent, x, y)| {
                        PreparedInstanceBoss {
                            runtime_id: scheduled.clan_instances.allocate_boss_id(),
                            canonical_id,
                            map_id: MapId(map_id),
                            name: name.to_owned(),
                            head,
                            body,
                            leg,
                            attack: base_attack
                                .saturating_mul(percent)
                                .saturating_div(100)
                                .max(1),
                            max_hp: base_hp.saturating_mul(percent).saturating_div(100).max(1),
                            position: Position { x, y },
                        }
                    },
                )
                .collect::<Vec<_>>();
            scheduled.clan_instances.red_ribbon.insert(
                clan_id,
                RedRibbonInstance {
                    zone_id,
                    expires_at_ms: now_ms.saturating_add(RED_RIBBON_DURATION_MS),
                    pickup_expires_at_ms: None,
                    remaining_mobs,
                    alive_bosses: bosses.iter().map(|boss| boss.runtime_id).collect(),
                    boss_ids: bosses.iter().map(|boss| boss.runtime_id).collect(),
                    won: false,
                    ready: false,
                },
            );
            (zone_id, bosses)
        };

        if let Err(error) = self
            .configure_red_ribbon_mobs(zone_id, total_hp, total_attack)
            .and_then(|()| self.spawn_prepared_instance_bosses(zone_id, &bosses))
        {
            self.abort_clan_instance_setup(ClanInstanceKind::RedRibbon, clan_id, &bosses);
            return Self::notice(&format!("Không thể mở Doanh trại: {error}"));
        }
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            for boss in &bosses {
                scheduled.clan_instances.bosses.insert(
                    boss.runtime_id,
                    InstanceBossRegistration {
                        canonical_id: boss.canonical_id,
                        clan_id,
                        zone_id,
                        kind: ClanInstanceKind::RedRibbon,
                    },
                );
            }
        }
        if let Err(error) = self.live_ops.mutate(|state| {
            state.red_ribbon_last_day.insert(clan_id.0, day);
            Ok(())
        }) {
            self.abort_clan_instance_setup(ClanInstanceKind::RedRibbon, clan_id, &bosses);
            return Self::notice(&format!(
                "Không thể lưu lượt Doanh trại, phụ bản đã được hủy: {error}"
            ));
        }
        if let Some(instance) = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .red_ribbon
            .get_mut(&clan_id)
        {
            instance.ready = true;
        }
        let mut messages = Self::notice(
            "Doanh trại đã mở trong 30 phút. Sức mạnh quái và boss được tính theo thành viên bang đang trực tuyến.",
        );
        let (entered, arrival) = self.handle_clan_instance_map_change(
            session,
            player,
            MapId(RED_RIBBON_FIRST_MAP),
            zone_id,
            Position { x: 60, y: 432 },
        );
        messages.extend(arrival);
        if entered {
            messages.push(encode_item_time(101, RED_RIBBON_DURATION_MS));
        }
        messages
    }

    fn advance_red_ribbon_task(&self, session: SessionContext) -> Vec<Message> {
        let catalog = self.catalog();
        let result = (|| {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Ok(None);
            };
            if (active.main_task.id, active.main_task.index) != (19, 1) {
                return Ok(None);
            }
            let update =
                nro_services::advance_kill_boss_task(&catalog, active, -4, 0, unix_time_millis())?;
            active.mark_dirty();
            Ok::<_, ServiceError>(Some((active.as_ref().clone(), update)))
        })();
        match result {
            Ok(Some((player, update))) => {
                self.task_progress_messages(session, &player, update, "red_ribbon_task")
            }
            Err(error) => Self::notice(&error.to_string()),
            _ => Vec::new(),
        }
    }

    fn red_ribbon_zone_is_active(&self, player: &PlayerSnapshot, now_ms: u64) -> bool {
        let Some(clan_id) = player.clan_id else {
            return false;
        };
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .red_ribbon
            .get(&clan_id)
            .is_some_and(|instance| {
                instance.ready
                    && instance.zone_id == player.zone_id
                    && now_ms
                        < instance
                            .pickup_expires_at_ms
                            .unwrap_or(instance.expires_at_ms)
            })
    }

    fn red_ribbon_sessions(&self, clan_id: nro_domain::ClanId, zone_id: ZoneId) -> Vec<u64> {
        self.sessions
            .lock()
            .expect("session state poisoned")
            .iter()
            .filter_map(|(id, state)| match state {
                SessionState::Active(player)
                    if player.clan_id == Some(clan_id)
                        && player.zone_id == zone_id
                        && (RED_RIBBON_FIRST_MAP..=RED_RIBBON_LAST_MAP)
                            .contains(&player.map_id.0) =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .collect()
    }

    fn credit_red_ribbon_clan_task(&self, clan_id: nro_domain::ClanId, zone_id: ZoneId) {
        for id in self.red_ribbon_sessions(clan_id, zone_id) {
            let session = SessionContext {
                id,
                peer_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            };
            let messages = self.advance_red_ribbon_task(session);
            self.send_session_messages(id, messages, "red_ribbon_task_send_rejected");
        }
    }

    fn treasure_visit_allowed(&self, player_id: PlayerId, day: u64, opened_at_ms: u64) -> bool {
        match self
            .live_ops
            .read()
            .treasure_visits
            .get(&player_id.0)
            .copied()
        {
            Some((saved_day, count, last_open)) if saved_day == day => {
                last_open == opened_at_ms || count < TREASURE_DAILY_VISITS
            }
            _ => true,
        }
    }

    fn record_treasure_visit(
        &self,
        player_id: PlayerId,
        day: u64,
        opened_at_ms: u64,
    ) -> Result<(), String> {
        self.live_ops.mutate(|state| {
            let entry = state
                .treasure_visits
                .entry(player_id.0)
                .or_insert((day, 0, 0));
            if entry.0 != day {
                *entry = (day, 0, 0);
            }
            if entry.2 != opened_at_ms {
                entry.1 = entry.1.saturating_add(1);
                entry.2 = opened_at_ms;
            }
            Ok(())
        })
    }

    fn join_treasure_instance(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if player.power < TREASURE_MIN_POWER {
            return Self::notice("Cần ít nhất 2 tỷ sức mạnh để vào Hang kho báu");
        }
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Hãy tham gia bang hội trước");
        };
        let now_ms = unix_time_millis();
        let day = black_ball_clock(now_ms).day;
        let (zone_id, opened_at_ms, ready) = {
            let scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let Some(instance) = scheduled.clan_instances.treasure.get(&clan_id) else {
                return Self::notice("Hang kho báu của bang hội đã kết thúc");
            };
            (instance.zone_id, instance.opened_at_ms, instance.ready)
        };
        if !ready {
            return Self::notice("Hang kho báu đang được chuẩn bị");
        }
        if !self.treasure_visit_allowed(player.id, day, opened_at_ms) {
            return Self::notice("Bạn đã vào Hang kho báu 3 lần hôm nay");
        }
        let (entered, mut messages) = self.handle_clan_instance_map_change(
            session,
            player,
            MapId(TREASURE_FIRST_MAP),
            zone_id,
            Position { x: 60, y: 336 },
        );
        if entered && let Err(error) = self.record_treasure_visit(player.id, day, opened_at_ms) {
            logging::event(
                Level::Error,
                "instance",
                "treasure_visit_persist_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.clone()),
                ],
            );
            messages.extend(Self::notice(&format!(
                "Đã vào Hang kho báu nhưng chưa thể lưu lượt: {error}"
            )));
        }
        messages
    }

    fn open_treasure_instance(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        level: u8,
    ) -> Vec<Message> {
        if player.power < TREASURE_MIN_POWER {
            return Self::notice("Cần ít nhất 2 tỷ sức mạnh để mở Hang kho báu");
        }
        let Some(clan_id) = player.clan_id else {
            return Self::notice("Hãy tham gia bang hội trước");
        };
        if inventory_template_quantity(player, ItemTemplateId(TREASURE_MAP_ITEM_ID)) < 1 {
            return Self::notice("Không tìm thấy Bản đồ kho báu trong hành trang");
        }
        if self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .treasure
            .contains_key(&clan_id)
        {
            return self.join_treasure_instance(session, player);
        }
        let capacity = self.clan_instance_zone_capacity(TREASURE_FIRST_MAP, TREASURE_LAST_MAP);
        if capacity <= 0 {
            return Self::notice("Dữ liệu bản đồ Hang kho báu chưa sẵn sàng");
        }
        let now_ms = unix_time_millis();
        let day = black_ball_clock(now_ms).day;
        let remaining_mobs = self.instance_remaining_mobs(TREASURE_FIRST_MAP, TREASURE_LAST_MAP);
        if !self.treasure_visit_allowed(player.id, day, now_ms) {
            return Self::notice("Bạn đã vào Hang kho báu 3 lần hôm nay");
        }
        let (zone_id, bosses) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let used = scheduled
                .clan_instances
                .treasure
                .values()
                .map(|instance| instance.zone_id)
                .collect::<HashSet<_>>();
            let Some(zone_id) = (0..capacity).map(ZoneId).find(|zone| !used.contains(zone)) else {
                return Self::notice("Hang kho báu đã đầy, hãy quay lại sau");
            };
            let boss = PreparedInstanceBoss {
                runtime_id: scheduled.clan_instances.allocate_boss_id(),
                canonical_id: -6,
                map_id: MapId(137),
                name: "Trung úy Xanh Lơ".to_owned(),
                head: 135,
                body: 136,
                leg: 137,
                attack: 200_000_i64.saturating_mul(i64::from(level)).max(1),
                max_hp: 200_000_000_i64.saturating_mul(i64::from(level)).max(1),
                position: Position { x: 198, y: 456 },
            };
            let bosses = vec![boss];
            scheduled.clan_instances.treasure.insert(
                clan_id,
                TreasureInstance {
                    zone_id,
                    level,
                    opened_at_ms: now_ms,
                    expires_at_ms: now_ms.saturating_add(TREASURE_DURATION_MS),
                    collapse_started_at_ms: None,
                    last_notice_at_ms: 0,
                    remaining_mobs,
                    alive_bosses: bosses.iter().map(|boss| boss.runtime_id).collect(),
                    boss_ids: bosses.iter().map(|boss| boss.runtime_id).collect(),
                    ready: false,
                },
            );
            (zone_id, bosses)
        };
        if let Err(error) = self
            .configure_treasure_mobs(zone_id, level)
            .and_then(|()| self.spawn_prepared_instance_bosses(zone_id, &bosses))
        {
            self.abort_clan_instance_setup(ClanInstanceKind::Treasure, clan_id, &bosses);
            return Self::notice(&format!("Không thể mở Hang kho báu: {error}"));
        }

        let update_result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            (|| -> Result<PlayerSnapshot, &'static str> {
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    return Err("Phiên người chơi không còn hoạt động");
                };
                if active.clan_id != Some(clan_id)
                    || inventory_template_quantity(active, ItemTemplateId(TREASURE_MAP_ITEM_ID)) < 1
                {
                    return Err("Bản đồ kho báu hoặc bang hội đã thay đổi");
                }
                consume_inventory_template(active, ItemTemplateId(TREASURE_MAP_ITEM_ID), 1);
                Ok(active.as_ref().clone())
            })()
        };
        let updated = match update_result {
            Ok(updated) => updated,
            Err(message) => {
                self.abort_clan_instance_setup(ClanInstanceKind::Treasure, clan_id, &bosses);
                return Self::notice(message);
            }
        };
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            for boss in &bosses {
                scheduled.clan_instances.bosses.insert(
                    boss.runtime_id,
                    InstanceBossRegistration {
                        canonical_id: boss.canonical_id,
                        clan_id,
                        zone_id,
                        kind: ClanInstanceKind::Treasure,
                    },
                );
            }
            if let Some(instance) = scheduled.clan_instances.treasure.get_mut(&clan_id) {
                instance.ready = true;
            }
        }
        let mut messages = match encode_item_bag_update(&self.catalog(), &updated) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "treasure_bag", &error),
        };
        messages.extend(Self::notice(&format!(
            "Đã mở Hang kho báu cấp {level} trong 30 phút"
        )));
        let (entered, arrival) = self.handle_clan_instance_map_change(
            session,
            &updated,
            MapId(TREASURE_FIRST_MAP),
            zone_id,
            Position { x: 60, y: 336 },
        );
        messages.extend(arrival);
        if entered && let Err(error) = self.record_treasure_visit(updated.id, day, now_ms) {
            logging::event(
                Level::Error,
                "instance",
                "treasure_visit_persist_failed",
                &[
                    ("player_id", updated.id.to_string()),
                    ("error", error.clone()),
                ],
            );
            messages.extend(Self::notice(&format!(
                "Đã vào Hang kho báu nhưng chưa thể lưu lượt: {error}"
            )));
        }
        messages
    }

    pub(crate) fn canonical_instance_boss_id(&self, boss_id: i32) -> i32 {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        scheduled
            .world_boss_instances
            .get(&boss_id)
            .copied()
            .or_else(|| {
                scheduled
                    .clan_instances
                    .bosses
                    .get(&boss_id)
                    .map(|registration| registration.canonical_id)
            })
            .or_else(|| {
                scheduled
                    .mabu
                    .bosses
                    .get(&boss_id)
                    .map(|registration| registration.canonical_id)
            })
            .unwrap_or(boss_id)
    }

    pub(crate) fn register_world_boss_instances(&self, map: HashMap<i32, i32>) {
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        scheduled.world_boss_instances.extend(map);
    }

    fn instance_boss_registration(&self, boss_id: i32) -> Option<InstanceBossRegistration> {
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .bosses
            .get(&boss_id)
            .copied()
    }

    fn mabu_boss_registration(&self, boss_id: i32) -> Option<MabuBossRegistration> {
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .mabu
            .bosses
            .get(&boss_id)
            .copied()
    }

    fn handle_open_mabu_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let (title, options, context) = if player.map_id == MapId(52) && npc.0 == OSIN_NPC_ID {
            if !self.mabu_battle_enabled {
                return Self::notice("Đại chiến Mabư đang tạm tắt");
            }
            let open = mabu_event_open(unix_time_millis());
            let title = if open {
                "Bây giờ tôi sẽ bí mật đuổi theo hai tên đồ tể. Ai muốn đi cùng thì mau chuẩn bị!"
                    .to_owned()
            } else {
                "Đại chiến Mabư mở từ 12:00-13:00 (thứ Hai đến thứ Năm), 18:00-19:00 thứ Sáu và cả ngày cuối tuần."
                    .to_owned()
            };
            (
                title,
                vec!["Đồng ý".to_owned(), "Từ chối".to_owned()],
                MabuMenu::Entry,
            )
        } else if is_mabu_map(player.map_id) {
            let progress = {
                let scheduled = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned");
                if !scheduled
                    .mabu
                    .zones
                    .get(&player.zone_id)
                    .is_some_and(|zone| zone.ready)
                {
                    return Self::notice("Khu đại chiến Mabư này không còn hoạt động");
                }
                drop(scheduled);
                self.mabu_progress_for_session(session.id)
            };
            let Some(progress) = progress else {
                return Self::notice("Bạn không thuộc phiên đại chiến Mabư này");
            };
            match npc.0 {
                45 if player.map_id == MapId(114) => {
                    if progress.flag != 9 {
                        return Self::notice("Ngươi hãy về phe của mình mà thể hiện");
                    }
                    (
                        "Ta có thể giúp gì cho ngươi?".to_owned(),
                        vec!["Về nhà".to_owned(), "Từ chối".to_owned()],
                        MabuMenu::Home,
                    )
                }
                OSIN_NPC_ID if progress.flag == 9 => {
                    let can_remove_magic = !player.item_time.legacy_effect_active(
                        LegacyItemTimeEffect::MabuBattleProtection,
                        unix_time_millis(),
                    );
                    let can_descend = progress.points >= i32::from(MABU_POINTS_REQUIRED)
                        && player.map_id.0 != MABU_LAST_MAP;
                    let mut options = vec!["Hướng\ndẫn\nthêm".to_owned()];
                    if can_remove_magic {
                        options.push("Giải trừ\nphép thuật\n1 ngọc".to_owned());
                    }
                    if can_descend {
                        options.push("Xuống\nTầng dưới".to_owned());
                    }
                    (
                        "Đừng vội xem thường Babiđây; hãy tích đủ điểm để xuống tầng tiếp theo."
                            .to_owned(),
                        options,
                        MabuMenu::Battle(MabuBattleMenu {
                            can_remove_magic,
                            can_descend,
                            can_return_home: false,
                        }),
                    )
                }
                46 if progress.flag == 10 => {
                    let can_remove_magic = !player.item_time.legacy_effect_active(
                        LegacyItemTimeEffect::MabuBattleProtection,
                        unix_time_millis(),
                    );
                    let can_descend = progress.points >= i32::from(MABU_POINTS_REQUIRED)
                        && player.map_id.0 != MABU_LAST_MAP;
                    let mut options = vec!["Hướng\ndẫn\nthêm".to_owned()];
                    if can_remove_magic {
                        options.push("Giải trừ\nphép thuật\n1 ngọc".to_owned());
                    }
                    if can_descend {
                        options.push("Xuống\nTầng dưới".to_owned());
                    }
                    options.push("Về nhà".to_owned());
                    (
                        "Bọn Kaiô đã có mặt tại đây. Hãy chuẩn bị tiếp khách!".to_owned(),
                        options,
                        MabuMenu::Battle(MabuBattleMenu {
                            can_remove_magic,
                            can_descend,
                            can_return_home: true,
                        }),
                    )
                }
                OSIN_NPC_ID | 46 => {
                    return Self::notice("Ngươi hãy về phe của mình mà thể hiện");
                }
                _ => return Self::notice("NPC này không phụ trách đại chiến Mabư"),
            }
        } else {
            return Self::notice("Đại chiến Mabư không hoạt động tại bản đồ này");
        };

        let message = match encode_npc_menu(npc, &title, options.iter().map(String::as_str)) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "mabu_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::Mabu(context),
                },
            );
        vec![message]
    }

    fn handle_mabu_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        menu: MabuMenu,
        selection: usize,
    ) -> Vec<Message> {
        match menu {
            MabuMenu::Descend => self.handle_mabu_descend_selection(session, player, selection),
            MabuMenu::Entry => match selection {
                0 => self.join_mabu_event(session, player),
                1 => Vec::new(),
                _ => Self::notice("Lựa chọn đại chiến Mabư không hợp lệ"),
            },
            MabuMenu::Home => match selection {
                0 => self.return_mabu_player_home(session, player, "Bạn đã rời đại chiến Mabư"),
                1 => Vec::new(),
                _ => Self::notice("Lựa chọn trở về không hợp lệ"),
            },
            MabuMenu::Battle(state) => {
                let mut option = 0_usize;
                if selection == option {
                    return Self::notice(
                        "Hạ boss được 10 điểm, Drabura 3 được 20 điểm, Mabư được 25 điểm; hạ người chơi được 5 điểm. Đủ 10 điểm có thể xuống tầng dưới.",
                    );
                }
                option = option.saturating_add(1);
                if state.can_remove_magic {
                    if selection == option {
                        return self.remove_mabu_magic(session, player);
                    }
                    option = option.saturating_add(1);
                }
                if state.can_descend {
                    if selection == option {
                        return self.descend_mabu_floor(session, player, npc);
                    }
                    option = option.saturating_add(1);
                }
                if state.can_return_home && selection == option {
                    return self.return_mabu_player_home(
                        session,
                        player,
                        "Bạn đã rời đại chiến Mabư",
                    );
                }
                Self::notice("Lựa chọn đại chiến Mabư không còn hợp lệ")
            }
        }
    }

    fn mabu_entry_zone(&self) -> Result<ZoneId, String> {
        let max_players = self
            .catalog()
            .maps
            .get(&MapId(MABU_FIRST_MAP))
            .and_then(|map| usize::try_from(map.max_players_per_zone).ok())
            .unwrap_or(1)
            .max(1);
        let mut occupancy = HashMap::<ZoneId, usize>::new();
        for state in self
            .sessions
            .lock()
            .expect("session state poisoned")
            .values()
        {
            if let SessionState::Active(player) = state
                && player.map_id == MapId(MABU_FIRST_MAP)
            {
                *occupancy.entry(player.zone_id).or_default() += 1;
            }
        }
        let mut ready = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .mabu
            .zones
            .iter()
            .filter_map(|(zone_id, zone)| zone.ready.then_some(*zone_id))
            .collect::<Vec<_>>();
        ready.sort_unstable_by_key(|zone_id| zone_id.0);
        if let Some(zone_id) = ready
            .into_iter()
            .find(|zone_id| occupancy.get(zone_id).copied().unwrap_or(0) < max_players)
        {
            return Ok(zone_id);
        }
        self.prepare_mabu_zone()
    }

    fn prepare_mabu_zone(&self) -> Result<ZoneId, String> {
        let capacity = self.clan_instance_zone_capacity(MABU_FIRST_MAP, MABU_LAST_MAP);
        if capacity <= 0 {
            return Err("Dữ liệu bản đồ đại chiến Mabư chưa sẵn sàng".to_owned());
        }
        let (zone_id, registrations) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let used = scheduled.mabu.zones.keys().copied().collect::<HashSet<_>>();
            let zone_id = (0..capacity)
                .map(ZoneId)
                .find(|zone_id| !used.contains(zone_id))
                .ok_or_else(|| "Tất cả khu đại chiến Mabư đều đang được sử dụng".to_owned())?;
            let mut registrations = Vec::with_capacity(MABU_BOSS_SPECS.len());
            for (map_id, canonical_id) in MABU_BOSS_SPECS {
                registrations.push((map_id, canonical_id, scheduled.mabu.allocate_boss_id()));
            }
            scheduled.mabu.zones.insert(
                zone_id,
                MabuZoneRuntime {
                    boss_ids: registrations
                        .iter()
                        .map(|(_, _, runtime_id)| *runtime_id)
                        .collect(),
                    ready: false,
                },
            );
            (zone_id, registrations)
        };

        for (map_id, canonical_id, runtime_id) in &registrations {
            let mut definition =
                duplicate_legacy_boss_definition(&self.catalog(), *canonical_id, *runtime_id)?;
            definition.zone_01_spawn_disabled = false;
            for phase in &mut definition.phases {
                phase.map_id = MapId(*map_id);
            }
            if let Err(error) = self
                .world
                .execute(WorldCommand::RegisterBoss { definition })
            {
                self.abort_mabu_zone_setup(zone_id, &registrations);
                return Err(format!("Không thể đăng ký boss {canonical_id}: {error}"));
            }
            match self.world.execute(WorldCommand::SpawnBoss {
                boss_id: *runtime_id,
                map_id: MapId(*map_id),
                preferred_zone: Some(zone_id),
                position: None,
            }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(error) => {
                    self.abort_mabu_zone_setup(zone_id, &registrations);
                    return Err(format!("Không thể gọi boss {canonical_id}: {error}"));
                }
            }
        }

        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        for (_, canonical_id, runtime_id) in &registrations {
            scheduled.mabu.bosses.insert(
                *runtime_id,
                MabuBossRegistration {
                    canonical_id: *canonical_id,
                    zone_id,
                },
            );
        }
        if let Some(zone) = scheduled.mabu.zones.get_mut(&zone_id) {
            zone.ready = true;
        }
        Ok(zone_id)
    }

    fn abort_mabu_zone_setup(&self, zone_id: ZoneId, registrations: &[(i16, i32, i32)]) {
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled.mabu.zones.remove(&zone_id);
            for (_, _, runtime_id) in registrations {
                scheduled.mabu.bosses.remove(runtime_id);
            }
        }
        for (_, _, runtime_id) in registrations {
            if let Ok(response) = self.world.execute(WorldCommand::RemoveBoss {
                boss_id: *runtime_id,
            }) {
                self.dispatch_world_response(&response);
            }
        }
    }

    fn join_mabu_event(&self, session: SessionContext, player: &PlayerSnapshot) -> Vec<Message> {
        if !self.mabu_battle_enabled {
            return Self::notice("Đại chiến Mabư đang tạm tắt");
        }
        let now_ms = unix_time_millis();
        if !mabu_event_open(now_ms) {
            return Self::notice("Đại chiến Mabư hiện chưa mở");
        }
        let zone_id = match self.mabu_entry_zone() {
            Ok(zone_id) => zone_id,
            Err(error) => return Self::notice(&error),
        };
        let seed = unix_time_nanos()
            ^ session.id.rotate_left(17)
            ^ player.id.0.unsigned_abs().rotate_left(39);
        let flag = if seed & 1 == 0 { 9 } else { 10 };
        let owner = match self.begin_mabu_player_run(session.id, player.id, flag) {
            Ok(owner) => owner,
            Err(_) => return Self::notice("Phiên đại chiến Mabư không còn hoạt động"),
        };
        match self.execute_player_action(
            &owner,
            WorldCommand::UpdatePlayerFlag {
                player_id: player.id,
                flag,
            },
        ) {
            Ok(response) => self.dispatch_world_response(&response),
            Err(error) => {
                self.remove_mabu_for_owner(&owner);
                return Self::notice(&format!("Không thể chia phe đại chiến Mabư: {error}"));
            }
        }

        let x = 100_i16.saturating_add(i16::try_from(seed % 401).unwrap_or(0));
        let position = Position { x, y: 336 };
        match self.execute_player_action(
            &owner,
            WorldCommand::ChangeMap {
                player_id: player.id,
                map_id: MapId(MABU_FIRST_MAP),
                position,
                preferred_zone: Some(zone_id),
            },
        ) {
            Ok(response) => {
                if let Some(location) = response.location {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    if sessions.owner_for_session(session.id).as_ref() != Some(&owner) {
                        return Vec::new();
                    }
                    sessions.set_location(
                        session.id,
                        location.map_id,
                        location.zone_id,
                        Some(position),
                    );
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                let Some(active) = self.active_player(session.id) else {
                    return Self::notice("Phiên người chơi không còn hoạt động");
                };
                let side = if flag == 9 { "Ôsin" } else { "Babiđây" };
                let mut messages = Self::notice(&format!(
                    "Bạn đã vào đại chiến Mabư, thuộc phe {side} tại khu {}",
                    zone_id.0
                ));
                messages.extend(self.map_arrival_messages(session, &active));
                messages
            }
            Err(error) => {
                self.remove_mabu_for_owner(&owner);
                if let Ok(response) = self.execute_player_action(
                    &owner,
                    WorldCommand::UpdatePlayerFlag {
                        player_id: player.id,
                        flag: 0,
                    },
                ) {
                    self.dispatch_world_response(&response);
                }
                logging::event(
                    Level::Warn,
                    "mabu",
                    "entry_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("zone_id", zone_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Không thể vào khu đại chiến Mabư lúc này")
            }
        }
    }

    fn remove_mabu_magic(&self, session: SessionContext, player: &PlayerSnapshot) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            if active.id != player.id || !is_mabu_map(active.map_id) {
                return Self::notice("Bạn không còn ở đại chiến Mabư");
            }
            if active
                .item_time
                .legacy_effect_active(LegacyItemTimeEffect::MabuBattleProtection, now_ms)
            {
                return Self::notice("Phép thuật đã được giải trừ trước đó");
            }
            if active.gems.saturating_add(active.ruby) < 1 {
                return Self::notice("Bạn không có đủ 1 ngọc");
            }
            if active.ruby > 0 {
                active.ruby -= 1;
            } else {
                active.gems -= 1;
            }
            active.item_time.activate_legacy_effect(
                LegacyItemTimeEffect::MabuBattleProtection,
                MABU_MAGIC_DURATION_MS,
                now_ms,
            );
            active.as_ref().clone()
        };
        let mut messages = vec![encode_currency(&updated, self.client_version(session.id))];
        messages.extend(encode_supported_item_times(&updated, now_ms));
        messages.extend(Self::notice(
            "Phép thuật đã được giải trừ trong 10 phút; sức đánh của bạn tăng theo điểm tích lũy",
        ));
        messages
    }

    fn descend_mabu_floor(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let Some(progress) = self.mabu_progress_for_session(session.id) else {
            return Self::notice("Phiên đại chiến Mabư không còn hoạt động");
        };
        self.descend_mabu_floor_for_run(session, player, npc, progress)
    }

    fn descend_mabu_floor_for_run(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc: NpcTemplateId,
        progress: MabuPlayerRuntime,
    ) -> Vec<Message> {
        if !self.mabu_player_for_run(&progress).is_some_and(|active| {
            active.id == player.id
                && active.map_id == player.map_id
                && active.zone_id == player.zone_id
        }) {
            return Vec::new();
        }
        let Some(target_map) = mabu_next_map(player.map_id) else {
            return Self::notice("Bạn đang ở tầng cuối của đại chiến Mabư");
        };
        let Some(reward_minutes) = mabu_floor_reward_minutes(target_map) else {
            return Self::notice("Phần thưởng tầng Mabư chưa được cấu hình");
        };
        if progress.points < i32::from(MABU_POINTS_REQUIRED) {
            return Self::notice("Bạn chưa đủ 10 điểm để xuống tầng dưới");
        }
        let now_ms = unix_time_millis();
        let mut candidate = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            if active.id != player.id
                || active.map_id != player.map_id
                || active.zone_id != player.zone_id
            {
                return Self::notice("Vị trí người chơi đã thay đổi");
            }
            active.as_ref().clone()
        };
        if let Err(error) =
            add_mabu_training_minutes(&self.catalog(), &mut candidate, reward_minutes, now_ms)
        {
            return Self::notice(error);
        }
        let position = self
            .catalog()
            .maps
            .get(&target_map)
            .and_then(|map| {
                map.npc_spawns
                    .iter()
                    .find(|spawn| spawn.template_id == npc)
                    .or_else(|| map.npc_spawns.first())
            })
            .map_or(Position { x: 100, y: 336 }, |spawn| spawn.position);
        match self.execute_player_action(
            &progress.owner,
            WorldCommand::ChangeMap {
                player_id: player.id,
                map_id: target_map,
                position,
                preferred_zone: Some(player.zone_id),
            },
        ) {
            Ok(response) => {
                if let Some(location) = response.location {
                    candidate.map_id = location.map_id;
                    candidate.zone_id = location.zone_id;
                    candidate.position = position;
                }
                {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                        return Self::notice("Phiên người chơi không còn hoạt động");
                    };
                    if !progress.owner.matches(active) {
                        return Vec::new();
                    }
                    **active = candidate.clone();
                    sessions.set_location(session.id, candidate.map_id, candidate.zone_id, Some(position));
                }
                if let Some(state) = self
                    .scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .mabu
                    .players
                    .get_mut(&player.id)
                    .filter(|state| {
                        state.identity == progress.identity && state.owner == progress.owner
                    })
                {
                    state.clear_points();
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                let mut messages = match encode_item_bag_update(&self.catalog(), &candidate) {
                    Ok(message) => vec![message],
                    Err(error) => {
                        return Self::protocol_failure(session, "mabu_floor_reward", &error);
                    }
                };
                messages.extend(Self::notice(&format!(
                    "Bạn nhận được {reward_minutes} phút Tự động luyện tập"
                )));
                messages.extend(self.map_arrival_messages(session, &candidate));
                messages
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "mabu",
                    "floor_change_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("target_map", target_map.to_string()),
                        ("zone_id", player.zone_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Không thể xuống tầng Mabư lúc này")
            }
        }
    }

    fn return_mabu_player_home(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        notice: &str,
    ) -> Vec<Message> {
        let Some(progress) = self.mabu_progress_for_session(session.id) else {
            return Vec::new();
        };
        if progress.owner.player_id != player.id {
            return Vec::new();
        }
        self.return_mabu_run_home(&progress, Some(notice))
    }

    fn return_mabu_run_home(
        &self,
        progress: &MabuPlayerRuntime,
        notice: Option<&str>,
    ) -> Vec<Message> {
        let Some(player) = self.mabu_player_for_run(progress) else {
            return Vec::new();
        };
        let session = SessionContext {
            id: progress.owner.session_id,
            peer_addr: "127.0.0.1:0".parse().expect("static local address"),
        };
        let mut messages = notice.map_or_else(Vec::new, Self::notice);
        messages.extend(self.handle_spaceship_map_change_with_options(
            session,
            &player,
            MapId(21 + i16::from(gender_code(player.gender))),
            None,
            SpaceshipArrival {
                animate: true,
                landing_x: Some(250),
                owner: Some(progress.owner.clone()),
            },
        ));
        if self
            .active_player(session.id)
            .is_some_and(|active| !is_mabu_map(active.map_id))
        {
            self.remove_mabu_run(progress);
            if let Ok(response) = self.execute_player_action(
                &progress.owner,
                WorldCommand::UpdatePlayerFlag {
                    player_id: player.id,
                    flag: 0,
                },
            ) {
                self.dispatch_world_response(&response);
            }
        }
        self.current_owner_reply(&progress.owner, messages)
    }

    fn send_clan_instance_notice(
        &self,
        zone_id: ZoneId,
        first_map: i16,
        last_map: i16,
        text: &str,
    ) {
        let session_ids = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .iter()
            .filter_map(|(session_id, state)| match state {
                SessionState::Active(player)
                    if player.zone_id == zone_id
                        && (first_map..=last_map).contains(&player.map_id.0) =>
                {
                    Some(*session_id)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        for session_id in session_ids {
            self.send_session_messages(
                session_id,
                Self::notice(text),
                "clan_instance_notice_rejected",
            );
        }
    }

    fn record_clan_instance_mob_death(&self, zone: ZoneKey, mob_index: i16) {
        let now_ms = unix_time_millis();
        let completion = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            if (RED_RIBBON_FIRST_MAP..=RED_RIBBON_LAST_MAP).contains(&zone.map_id.0) {
                scheduled
                    .clan_instances
                    .red_ribbon
                    .values_mut()
                    .find(|instance| instance.zone_id == zone.zone_id)
                    .and_then(|instance| {
                        instance.remaining_mobs.remove(&(zone.map_id, mob_index));
                        if !instance.won
                            && instance.remaining_mobs.is_empty()
                            && instance.alive_bosses.is_empty()
                        {
                            instance.won = true;
                            Some((ClanInstanceKind::RedRibbon, instance.zone_id))
                        } else {
                            None
                        }
                    })
            } else if (TREASURE_FIRST_MAP..=TREASURE_LAST_MAP).contains(&zone.map_id.0) {
                scheduled
                    .clan_instances
                    .treasure
                    .values_mut()
                    .find(|instance| instance.zone_id == zone.zone_id)
                    .and_then(|instance| {
                        instance.remaining_mobs.remove(&(zone.map_id, mob_index));
                        if instance.remaining_mobs.is_empty()
                            && instance.alive_bosses.is_empty()
                            && instance.collapse_started_at_ms.is_none()
                        {
                            instance.collapse_started_at_ms = Some(now_ms);
                            instance.last_notice_at_ms = now_ms;
                            Some((ClanInstanceKind::Treasure, instance.zone_id))
                        } else {
                            None
                        }
                    })
            } else {
                None
            }
        };
        match completion {
            Some((ClanInstanceKind::RedRibbon, zone_id)) => self.send_clan_instance_notice(
                zone_id,
                RED_RIBBON_FIRST_MAP,
                RED_RIBBON_LAST_MAP,
                "Đã tiêu diệt toàn bộ kẻ địch. Mau đến Tầng 4 tìm Độc Nhãn!",
            ),
            Some((ClanInstanceKind::Treasure, zone_id)) => self.send_clan_instance_notice(
                zone_id,
                TREASURE_FIRST_MAP,
                TREASURE_LAST_MAP,
                "Đã dọn sạch Hang kho báu. Hang sẽ sập sau 60 giây!",
            ),
            None => {}
        }
    }

    fn record_red_ribbon_bulon_respawn(&self, zone: ZoneKey, mob_index: i16) {
        if let Some(instance) = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .clan_instances
            .red_ribbon
            .values_mut()
            .find(|instance| instance.zone_id == zone.zone_id)
            && instance.ready
            && instance.pickup_expires_at_ms.is_none()
        {
            instance.remaining_mobs.insert((zone.map_id, mob_index));
            instance.won = false;
        }
    }

    fn record_clan_instance_boss_death(&self, runtime_boss_id: i32) {
        let now_ms = unix_time_millis();
        let completion = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let registration = scheduled
                .clan_instances
                .bosses
                .get(&runtime_boss_id)
                .copied();
            let Some(registration) = registration else {
                return;
            };
            match registration.kind {
                ClanInstanceKind::RedRibbon => scheduled
                    .clan_instances
                    .red_ribbon
                    .get_mut(&registration.clan_id)
                    .and_then(|instance| {
                        instance.alive_bosses.remove(&runtime_boss_id);
                        if !instance.won
                            && instance.remaining_mobs.is_empty()
                            && instance.alive_bosses.is_empty()
                        {
                            instance.won = true;
                            Some((ClanInstanceKind::RedRibbon, registration.zone_id))
                        } else {
                            None
                        }
                    }),
                ClanInstanceKind::Treasure => scheduled
                    .clan_instances
                    .treasure
                    .get_mut(&registration.clan_id)
                    .and_then(|instance| {
                        instance.alive_bosses.remove(&runtime_boss_id);
                        if instance.remaining_mobs.is_empty()
                            && instance.alive_bosses.is_empty()
                            && instance.collapse_started_at_ms.is_none()
                        {
                            instance.collapse_started_at_ms = Some(now_ms);
                            instance.last_notice_at_ms = now_ms;
                            Some((ClanInstanceKind::Treasure, registration.zone_id))
                        } else {
                            None
                        }
                    }),
            }
        };
        match completion {
            Some((ClanInstanceKind::RedRibbon, zone_id)) => self.send_clan_instance_notice(
                zone_id,
                RED_RIBBON_FIRST_MAP,
                RED_RIBBON_LAST_MAP,
                "Đã tiêu diệt toàn bộ kẻ địch. Mau đến Tầng 4 tìm Độc Nhãn!",
            ),
            Some((ClanInstanceKind::Treasure, zone_id)) => self.send_clan_instance_notice(
                zone_id,
                TREASURE_FIRST_MAP,
                TREASURE_LAST_MAP,
                "Đã dọn sạch Hang kho báu. Hang sẽ sập sau 60 giây!",
            ),
            None => {}
        }
    }

    pub(crate) fn handle_open_santa_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if !nro_services::java_npc_visible_to_player(player, NpcTemplateId(39)) {
            return Self::notice(
                "Con hãy đến gặp Santa tại ba làng, Đảo Kamê, Đảo Guru hoặc Vách núi đen.",
            );
        }
        let message = match encode_npc_menu(
            nro_domain::NpcTemplateId(39),
            "Xin chào, ta có bán Hộp Cải Trang VIP, Cỏ 4 Lá, cải trang và phụ kiện. Con muốn xem gì?",
            [
                "Cửa hàng Santa\n[Hộp CT, Cỏ 4 Lá]",
                "Cải trang\nPhụ kiện",
                "Tiệm\nHớt tóc",
                "Từ chối",
            ],
        ) {
            Ok(msg) => msg,
            Err(e) => return Self::protocol_failure(session, "santa_menu", &e),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: nro_domain::NpcTemplateId(39),
                    context: OpenNpcMenuContext::SantaMenu,
                },
            );
        vec![message]
    }

    pub(crate) fn handle_santa_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.handle_open_delegated_shop(session, player, 9),
            1 => self.handle_open_delegated_shop(session, player, 25),
            2 => self.handle_open_delegated_shop(session, player, 5),
            _ => Vec::new(),
        }
    }

    fn handle_open_starter_elder_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        npc_id: i16,
    ) -> Vec<Message> {
        let greeting = match npc_id {
            1 => "Chào con, ta có thể giúp gì cho con?",
            2 => "Chào con, ta rất vui khi gặp con! Con muốn làm gì nào?",
            _ => "Con cần ta giúp gì?",
        };
        let options = [
            "Mã quà tặng",
            "Nhận\nĐệ tử\n[Miễn phí]",
            "Nhận 1 triệu\nNgọc xanh\n[Miễn phí]",
            "Nhận 1 triệu\nNgọc hồng\n[Miễn phí]",
            "Hỗ trợ\nNhiệm vụ",
            "Cửa hàng\nSự Kiện",
            "Từ chối",
        ];
        let message =
            match encode_npc_menu(NpcTemplateId(npc_id), greeting, options.iter().copied()) {
                Ok(msg) => msg,
                Err(e) => return Self::protocol_failure(session, "starter_elder_menu", &e),
            };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(npc_id),
                    context: OpenNpcMenuContext::StarterElder,
                },
            );
        vec![message]
    }

    fn handle_starter_elder_menu_selection(
        &self,
        session: SessionContext,
        _player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.open_gift_code_input(session),
            1 => Self::notice("Chỉ có làm thì mới có ăn nha con"),
            2 => {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                    return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
                };
                if active.gems >= 1_000_000 {
                    return Self::notice("Hãy dùng bớt ngọc xanh!");
                }
                active.gems = active.gems.saturating_add(1_000_000);
                let mut responses = vec![encode_currency(active, self.client_version(session.id))];
                responses.extend(Self::notice(
                    "Con đã nhận được 1.000.000 Ngọc xanh miễn phí!",
                ));
                responses
            }
            3 => {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                let Some(SessionState::Active(player_mut)) = sessions.get_mut(&session.id) else {
                    return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
                };
                if player_mut.ruby >= 1_000_000 {
                    return Self::notice("Hãy dùng bớt ngọc hồng!");
                }
                player_mut.ruby = player_mut.ruby.saturating_add(1_000_000);
                let mut responses =
                    vec![encode_currency(player_mut, self.client_version(session.id))];
                responses.extend(Self::notice(
                    "Con đã nhận được 1.000.000 Ngọc hồng miễn phí!",
                ));
                responses
            }
            4 => self.handle_starter_task_support(session),
            5 => self.handle_open_delegated_shop(session, _player, 30),
            _ => Vec::new(),
        }
    }

    fn handle_starter_task_support(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let updated = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên người chơi không còn hoạt động");
            };
            let target_task = match player.main_task.id {
                9 | 10 => 11,
                16 => 18,
                18 | 19 => 20,
                _ => {
                    return Self::notice(
                        "Chỉ hỗ trợ nhiệm vụ Tàu Pảy Pảy, Đại hội võ thuật và Trung úy Trắng",
                    );
                }
            };
            if !self.catalog().tasks.contains_key(&target_task) {
                return Self::notice("Dữ liệu nhiệm vụ hỗ trợ chưa sẵn sàng");
            }
            player.main_task.id = target_task;
            player.main_task.index = 0;
            player.main_task.count = 0;
            player.main_task.last_updated_at_ms = now_ms;
            player.as_ref().clone()
        };
        self.update_player_ranking_snapshot(&updated);
        let mut messages = match encode_main_task(&self.catalog(), &updated) {
            Ok(message) => vec![message],
            Err(error) => return Self::protocol_failure(session, "starter_task_support", &error),
        };
        messages.extend(Self::notice("Bạn đã được hỗ trợ nhiệm vụ thành công"));
        messages
    }

    fn open_gift_code_input(&self, session: SessionContext) -> Vec<Message> {
        let form = match encode_input_form("Mã quà tặng", [("Mã quà tặng", InputFieldKind::Any)])
        {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "gift_code_form", &error),
        };
        self.pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .insert(session.id, PendingInput::GiftCode);
        vec![form]
    }

    fn handle_typed_input_submission(
        &self,
        session: SessionContext,
        values: &[String],
    ) -> Vec<Message> {
        let pending = self
            .pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .remove(&session.id);
        match pending {
            Some(PendingInput::GiftCode) => self.handle_gift_code_submission(session, values),
            Some(PendingInput::TreasureLevel) => {
                self.handle_treasure_level_submission(session, values)
            }
            Some(PendingInput::SnakeWayLevel) => {
                self.handle_snake_way_level_submission(session, values)
            }
            Some(PendingInput::PetRename) => {
                let name = values.first().map(|s| s.as_str()).unwrap_or("");
                self.handle_pet_rename_chat(session, name)
            }
            Some(PendingInput::PlayerRename) => {
                let name = values.first().map(|s| s.as_str()).unwrap_or("");
                self.handle_player_rename_submission(session, name)
            }
            None => Self::notice("Không có biểu mẫu nhập liệu nào đang chờ"),
        }
    }

    fn handle_gift_code_submission(
        &self,
        session: SessionContext,
        values: &[String],
    ) -> Vec<Message> {
        let [entered_code] = values else {
            return Self::notice("Biểu mẫu mã quà tặng không hợp lệ, vui lòng mở lại tại NPC");
        };
        let member_active = self.session_account_active(session.id);
        let Some(active) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi sử dụng mã quà tặng");
        };
        let mut claim = match prepare_gift_code_claim(
            &self.data_directory,
            &self.catalog(),
            &active,
            entered_code,
            member_active,
            unix_time_millis(),
        ) {
            Ok(claim) => claim,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "giftcode",
                    "claim_rejected",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", active.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return Self::notice(error.user_message());
            }
        };

        if let Err(err) = claim.commit_claim() {
            logging::event(
                Level::Error,
                "giftcode",
                "gift_code_decrement_commit_failed",
                &[
                    ("session_id", session.id.to_string()),
                    ("player_id", active.id.to_string()),
                    ("error", err.to_string()),
                ],
            );
            return Self::notice("Lỗi ghi nhận mã quà tặng, vui lòng thử lại sau.");
        }

        let saved_immediately = if let Some(repository) = &self.repository {
            match repository.save(&claim.player, claim.player.version) {
                Ok(next_version) => {
                    claim.player.version = next_version;
                    let _ = claim.finish_claim();
                    true
                }
                Err(error) => match claim.rollback_claim() {
                    Ok(()) => {
                        logging::event(
                            Level::Error,
                            "persistence",
                            "gift_code_player_save_failed_rolled_back",
                            &[
                                ("session_id", session.id.to_string()),
                                ("player_id", claim.player.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        return Self::notice(
                            "Lỗi lưu trữ dữ liệu người chơi, mã quà tặng đã được hoàn lại an toàn.",
                        );
                    }
                    Err(rollback_err) => {
                        logging::event(
                            Level::Error,
                            "persistence",
                            "gift_code_rollback_failed",
                            &[
                                ("session_id", session.id.to_string()),
                                ("player_id", claim.player.id.to_string()),
                                ("error", error.to_string()),
                                ("rollback_error", rollback_err.to_string()),
                            ],
                        );
                        return Self::notice(
                            "Lỗi lưu trữ dữ liệu người chơi và không thể hoàn lại mã quà tặng, vui lòng báo quản trị viên.",
                        );
                    }
                },
            }
        } else {
            let _ = claim.finish_claim();
            false
        };

        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::Active(current)) = sessions.get_mut(&session.id) {
                if current.id == claim.player.id {
                    if saved_immediately {
                        current.replace_persisted(claim.player.clone());
                    } else {
                        current.replace_dirty(claim.player.clone());
                    }
                }
            }
        }

        if saved_immediately {
            self.pending_saves
                .lock()
                .expect("pending save registry poisoned")
                .remove(&claim.player.id);
        }

        self.gift_code_claim_messages(session, claim)
    }

    fn gift_code_claim_messages(
        &self,
        session: SessionContext,
        claim: GiftCodeClaim,
    ) -> Vec<Message> {
        let mut responses = Vec::new();
        if claim.inventory_changed {
            match encode_item_bag_update(&self.catalog(), &claim.player) {
                Ok(message) => responses.push(message),
                Err(error) => logging::event(
                    Level::Warn,
                    "protocol",
                    "gift_code_bag_update_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", claim.player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        if claim.currency_changed {
            responses.push(encode_currency(
                &claim.player,
                self.client_version(session.id),
            ));
        }

        let mut notice = format!("Nhận quà từ mã {} thành công!", claim.code);
        for reward in claim.rewards {
            let _ = write!(
                notice,
                "\n- {} {}",
                format_java_money(reward.quantity),
                reward.name
            );
        }
        responses.extend(Self::notice(&notice));
        responses
    }

    pub(crate) fn open_pet_rename_input(&self, session: SessionContext) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi đặt tên đệ tử");
        };
        if player.pet.is_none() {
            return Self::notice("Bạn chưa có đệ tử");
        }
        let form = match encode_input_form(
            "Đặt tên đệ tử",
            [("Nhập tên mới (tối đa 10 ký tự)", InputFieldKind::Any)],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "pet_rename_form", &error),
        };
        self.pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .insert(session.id, PendingInput::PetRename);
        vec![form]
    }

    pub(crate) fn open_player_rename_input(&self, session: SessionContext) -> Vec<Message> {
        let form = match encode_input_form(
            "Đổi tên nhân vật",
            [("Nhập tên mới (4-12 ký tự)", InputFieldKind::Any)],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "player_rename_form", &error),
        };
        self.pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .insert(session.id, PendingInput::PlayerRename);
        vec![form]
    }

    fn handle_player_rename_submission(
        &self,
        session: SessionContext,
        name_raw: &str,
    ) -> Vec<Message> {
        let name = name_raw.trim();
        if name.len() < 4 || name.len() > 12 {
            return Self::notice("Tên nhân vật phải từ 4 đến 12 ký tự");
        }
        if !name.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Self::notice("Tên nhân vật không được chứa ký tự đặc biệt");
        }
        let exists_in_memory = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            sessions.player_name_exists(name)
        };
        if exists_in_memory {
            return Self::notice("Tên nhân vật đã tồn tại");
        }
        if let Some(repo) = &self.repository {
            if repo.load_by_name(name).ok().flatten().is_some() {
                return Self::notice("Tên nhân vật đã tồn tại");
            }
        }
        let (updated_player, previous_name) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi đổi tên nhân vật");
            };
            let item_pos = active
                .inventory
                .iter()
                .position(|item| item.template_id.0 == 2006);
            let Some(pos) = item_pos else {
                return Self::notice("Bạn cần Thẻ đổi tên trong hành trang");
            };
            let mut candidate = active.as_ref().clone();
            let slot = usize::from(candidate.inventory[pos].slot);
            if candidate.inventory[pos].quantity > 1 {
                candidate.inventory[pos].quantity -= 1;
            } else {
                candidate.inventory.remove(pos);
                if let Some(created_at) = candidate.inventory_slot_created_at_ms.get_mut(slot) {
                    *created_at = 0;
                }
            }
            let previous_name = candidate.name.clone();
            candidate.name = name.to_string();
            if let Err(error) = candidate.validate() {
                return Self::notice(&error.to_string());
            }
            active.replace_dirty(candidate.clone());
            (candidate, previous_name)
        };
        if let Some(clan_id) = updated_player.clan_id {
            let mut clans = self.clans.lock().expect("clans lock poisoned");
            if let Some(clan) = clans.get_mut(&clan_id) {
                if let Some(member) = clan.members.iter_mut().find(|m| m.id == updated_player.id) {
                    member.name = name.to_string();
                }
            }
        }
        let bag = match encode_item_bag_update(&self.catalog(), &updated_player) {
            Ok(msg) => msg,
            Err(error) => return Self::protocol_failure(session, "player_rename_bag", &error),
        };
        let mut responses = vec![bag];
        responses.push(encode_player_appearance(&self.catalog(), &updated_player));
        self.broadcast_player_appearance(&updated_player);
        responses.extend(Self::notice(&format!("Đã đổi tên nhân vật thành {name}")));
        logging::event(
            Level::Info,
            "player",
            "renamed",
            &[
                ("player_id", updated_player.id.to_string()),
                ("previous_name", previous_name),
                ("new_name", name.to_string()),
            ],
        );
        responses
    }

    fn shop_time_millis(&self) -> u64 {
        #[cfg(test)]
        {
            let fixed = self.shop_test_time_ms.load(Ordering::Relaxed);
            if fixed != 0 {
                return fixed;
            }
        }
        unix_time_millis()
    }

    fn handle_open_shop(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        pending: OpenNpcMenu,
        shop_id: i16,
    ) -> Vec<Message> {
        let Some((owner, current)) = self.capture_shop_open_player(session, player) else {
            return Vec::new();
        };
        let catalog = self.catalog();
        let Some(shop) = catalog.shops.get(&shop_id) else {
            return Self::notice("Cửa hàng này hiện không khả dụng");
        };
        if shop.npc_id != pending.npc {
            return Self::notice("Cửa hàng này không thuộc NPC đã chọn");
        }
        if !nro_services::java_npc_visible_to_player(&current, shop.npc_id) {
            return Self::notice(
                "Con hãy đến gặp Santa tại ba làng, Đảo Kamê, Đảo Guru hoặc Vách núi đen.",
            );
        }
        if !matches!(shop.shop_type, 0..=3) {
            return Self::notice("Loại cửa hàng này hiện chưa được hỗ trợ");
        }
        let Some(live_shop) = self.live_shop_template(shop_id) else {
            return Self::notice("Cửa hàng này hiện không khả dụng");
        };
        let resolved_shop = resolve_shop_for_player(&live_shop, &current, self.shop_time_millis());
        let resolved_shop = visible_shop_snapshot(&catalog, &resolved_shop, current.gender, false);
        let message = match encode_shop(&catalog, &resolved_shop, current.gender, false) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "shop", &error),
        };
        if !self.record_opened_shop(
            session,
            &owner,
            OpenNpcMenu {
                map: current.map_id,
                npc: pending.npc,
                context: OpenNpcMenuContext::Shop(shop_id),
            },
            resolved_shop,
        ) {
            return Vec::new();
        }
        vec![message]
    }

    fn handle_open_delegated_shop(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        shop_id: i16,
    ) -> Vec<Message> {
        let Some((owner, current)) = self.capture_shop_open_player(session, player) else {
            return Vec::new();
        };
        let catalog = self.catalog();
        let Some(shop) = catalog.shops.get(&shop_id) else {
            return Self::notice("Cửa hàng này hiện không khả dụng");
        };
        if !nro_services::java_npc_visible_to_player(&current, shop.npc_id) {
            return Self::notice(
                "Con hãy đến gặp Santa tại ba làng, Đảo Kamê, Đảo Guru hoặc Vách núi đen.",
            );
        }
        if !matches!(shop.shop_type, 0..=3) {
            return Self::notice("Loại cửa hàng này hiện chưa được hỗ trợ");
        }
        let Some(live_shop) = self.live_shop_template(shop_id) else {
            return Self::notice("Cửa hàng này hiện không khả dụng");
        };
        let resolved_shop = resolve_shop_for_player(&live_shop, &current, self.shop_time_millis());
        let resolved_shop = visible_shop_snapshot(&catalog, &resolved_shop, current.gender, false);
        let message = match encode_shop(&catalog, &resolved_shop, current.gender, false) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "delegated_shop", &error),
        };
        if !self.record_opened_shop(
            session,
            &owner,
            OpenNpcMenu {
                map: current.map_id,
                npc: shop.npc_id,
                context: OpenNpcMenuContext::Shop(shop_id),
            },
            resolved_shop,
        ) {
            return Vec::new();
        }
        vec![message]
    }

    fn live_shop_template(&self, shop_id: i16) -> Option<ShopTemplate> {
        let catalog = self.catalog();
        let shop = catalog.shops.get(&shop_id)?.clone();
        let overrides = self
            .live_ops
            .read()
            .shop_overrides
            .values()
            .filter(|value| value.shop_id == shop_id)
            .cloned()
            .collect::<Vec<_>>();
        Some(apply_live_shop_overrides(&catalog, shop, &overrides))
    }

    fn handle_open_uron_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        let message = match encode_npc_menu(
            NpcTemplateId(URON_NPC_ID),
            "Ta quản lý cửa hàng và Lõi Chiêu Thức. Ngươi muốn làm gì?",
            ["Cửa\nhàng", "Lõi &\nChỉ Số", "Từ chối"],
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "uron_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(URON_NPC_ID),
                    context: OpenNpcMenuContext::UronRoot,
                },
            );
        vec![message]
    }

    fn handle_uron_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        selection: usize,
    ) -> Vec<Message> {
        match selection {
            0 => self.handle_open_uron_shop(session, player),
            1 => self.handle_open_technique_menu(session),
            2 => Vec::new(),
            _ => Self::notice("Lựa chọn của Uron không hợp lệ"),
        }
    }

    fn handle_open_uron_shop(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        self.handle_open_shop(
            session,
            player,
            OpenNpcMenu {
                map: player.map_id,
                npc: NpcTemplateId(URON_NPC_ID),
                context: OpenNpcMenuContext::Registry(0),
            },
            URON_SHOP_ID,
        )
    }

    fn opened_shop_id(&self, session_id: u64, player: &PlayerSnapshot) -> Option<i16> {
        let pending = self
            .open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .get(&session_id)
            .copied()?;
        let OpenNpcMenuContext::Shop(shop_id) = pending.context else {
            return None;
        };
        if pending.map != player.map_id {
            return None;
        }
        let catalog = self.catalog();
        let shop = catalog.shops.get(&shop_id)?;
        (shop.npc_id == pending.npc).then_some(shop_id)
    }

    fn handle_buy_shop_item(
        &self,
        session: SessionContext,
        _purchase_type: i8,
        template_id: i16,
    ) -> Vec<Message> {
        let (current, owner, opened) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi mua vật phẩm");
            };
            (
                player.as_ref().clone(),
                sessions.current_owner_for_session(session.id),
                player.opened_shop.clone(),
            )
        };
        let Some(owner) = owner else {
            return Vec::new();
        };
        let Some(opened) = opened else {
            return Self::notice("Hãy mở cửa hàng trước khi mua vật phẩm");
        };
        if opened.owner != owner || opened.map != current.map_id {
            return Vec::new();
        }
        let Some(shop_id) = self.opened_shop_purchase_id(session.id, &current, &opened) else {
            return Self::notice("Hãy mở cửa hàng trước khi mua vật phẩm");
        };
        let shop = &opened.shop;
        if matches!(
            shop.tag_name.as_str(),
            "NOEL_CHICHI" | "NOEL_SANTA" | "NOEL_POINTS"
        ) && !self.noel.active(unix_time_millis())
        {
            return Self::notice("Sự kiện Noel đang đóng.");
        }
        if !nro_services::java_npc_visible_to_player(&current, shop.npc_id) {
            return Self::notice(
                "Con hãy đến gặp Santa tại ba làng, Đảo Kamê, Đảo Guru hoặc Vách núi đen.",
            );
        }
        let item_id = nro_domain::ItemTemplateId(template_id);
        if !santa_shop::item_allowed(shop.npc_id, item_id) {
            return Self::notice("Vật phẩm này chỉ được bán tại Santa.");
        }
        let catalog = self.catalog();
        let offer = find_shop_offer(shop, item_id);
        if offer.is_some_and(|offer| {
            santa_shop::is_one_gem_costume(&catalog, shop.shop_type, &shop.tag_name, offer)
        }) {
            return Self::notice("Cải trang này đã ngừng bán với giá 1 ngọc.");
        }
        if shop.tag_name == "SHOP_DIEMSANBOSS" {
            return self.handle_boss_hunt_gateway_purchase(
                session,
                &owner,
                &opened,
                ItemTemplateId(template_id),
            );
        }
        if shop_uses_unmigrated_purchase_state(&shop.tag_name) {
            return Self::notice(
                "Cửa hàng này tạm đóng vì chưa hỗ trợ thanh toán bằng điểm tài khoản",
            );
        }
        if shop.tag_name == "SANTA_HEAD" {
            return self.handle_hair_shop_purchase(session, &owner, &opened, item_id);
        }
        if charm_shop_minutes(&shop.tag_name).is_some() {
            return self.handle_charm_shop_purchase(session, &owner, &opened, item_id);
        }
        if expansion_shop::uses_expansion_purchase(shop, item_id) {
            return self.handle_expansion_purchase(session, &owner, &opened, item_id);
        }
        if ordinary_shop::uses_ordinary_bag_purchase(&catalog, shop, item_id) {
            return self.handle_ordinary_bag_purchase(session, &owner, &opened, item_id);
        }
        let Some(offer) = offer else {
            return Self::notice("Vật phẩm này không có trong cửa hàng đang mở");
        };
        if !offer.is_sell {
            return Self::notice("Vật phẩm này không được bán");
        }
        if !shop_offer_is_available_for_player(&shop, &current, item_id) {
            return Self::notice("Vật phẩm này không phù hợp với cấp cây đậu hiện tại");
        }
        let Some(template) = catalog.items.get(&item_id) else {
            return Self::notice("Dữ liệu vật phẩm này hiện không khả dụng");
        };
        if template.gender <= 2 && template.gender != gender_code(current.gender) {
            return Self::notice("Vật phẩm này không phù hợp với hành tinh của nhân vật");
        }

        let now_ms = self.shop_time_millis();
        let (player, refresh_shop, appearance_changed) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if sessions.current_owner_for_session(session.id).as_ref() != Some(&owner) {
                return Vec::new();
            }
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại");
            };
            if player
                .opened_shop
                .as_ref()
                .is_none_or(|active| !Arc::ptr_eq(active, &opened))
            {
                return Vec::new();
            }
            if self.opened_shop_purchase_id(session.id, player, &opened) != Some(shop_id) {
                return Self::notice("Cửa hàng đang mở đã hết hiệu lực, vui lòng mở lại");
            }
            if !shop_offer_is_available_for_player(&shop, player, item_id) {
                return Self::notice("Vật phẩm này không phù hợp với cấp cây đậu hiện tại");
            }
            let delivery = match shop_delivery(&self.catalog(), player, &shop, offer, now_ms) {
                Ok(delivery) => delivery,
                Err(error) => return Self::notice(&error),
            };
            let appearance_changed = matches!(&delivery, ShopDelivery::HairStyle { .. });
            let cost = offer.cost;
            if cost > i64::from(i32::MAX) && !self.client_wide_economy(session.id) {
                return Self::notice(
                    "Can cap nhat client economy64 de mua vat pham co gia tren 2.147.483.647",
                );
            }
            let mut next = player.as_ref().clone();
            if let Err(error) = debit_shop_payment(&mut next, &shop, offer, cost) {
                return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
            }
            let refresh_shop = match apply_shop_delivery(&mut next, delivery, now_ms) {
                Ok(refresh_shop) => refresh_shop,
                Err(error) => return Self::notice(&format!("Mua vật phẩm thất bại: {error}")),
            };
            if let Err(error) = next.validate() {
                return Self::notice(&format!("Mua vật phẩm thất bại: {error}"));
            }
            **player = next;
            (player.as_ref().clone(), refresh_shop, appearance_changed)
        };

        if item_id.0 == 522 {
            self.sync_pet_combat_state(&player);
        }
        let mut responses = if appearance_changed {
            self.broadcast_player_appearance(&player);
            vec![encode_player_appearance(&self.catalog(), &player)]
        } else {
            let bag = match encode_item_bag_update(&self.catalog(), &player) {
                Ok(message) => message,
                Err(error) => return Self::protocol_failure(session, "shop_bag_update", &error),
            };
            vec![bag]
        };
        if refresh_shop {
            let Some(live_shop) = self.live_shop_template(shop_id) else {
                return Self::notice("Cửa hàng này hiện không khả dụng");
            };
            let resolved_shop = resolve_shop_for_player(&live_shop, &player, now_ms);
            let resolved_shop =
                visible_shop_snapshot(&self.catalog(), &resolved_shop, player.gender, true);
            match encode_shop(&self.catalog(), &resolved_shop, player.gender, true) {
                Ok(message) => {
                    if !self.record_opened_shop(
                        session,
                        &owner,
                        OpenNpcMenu {
                            map: player.map_id,
                            npc: resolved_shop.npc_id,
                            context: OpenNpcMenuContext::Shop(shop_id),
                        },
                        resolved_shop,
                    ) {
                        return Vec::new();
                    }
                    responses.push(message);
                }
                Err(error) => return Self::protocol_failure(session, "shop_refresh", &error),
            }
        }
        responses.extend(Self::notice(&format!("Purchased {}", template.name)));
        responses.push(encode_currency(&player, self.client_version(session.id)));
        responses
    }

    fn handle_sell_item(
        &self,
        session: SessionContext,
        action: i8,
        container: i8,
        slot: i16,
    ) -> Vec<Message> {
        let Some(current) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi bán vật phẩm");
        };
        if self.opened_shop_id(session.id, &current).is_none() {
            return Self::notice("Hãy mở cửa hàng trước khi bán vật phẩm");
        }
        let Ok(slot_index) = usize::try_from(slot) else {
            return Self::notice("Ô vật phẩm đã chọn không hợp lệ");
        };
        let sale = match self.shop_sale(&current, container, slot_index) {
            Ok(sale) => sale,
            Err(error) => return Self::notice(&error),
        };
        if action == 0 {
            let text = format!(
                "Bạn muốn bán\nx{} {}\nvới giá {} vàng?",
                sale.quantity, sale.item_name, sale.total_price
            );
            return encode_sell_confirmation(container, slot, &text).map_or_else(
                |error| Self::protocol_failure(session, "sell_confirmation", &error),
                |message| vec![message],
            );
        }

        match self.apply_shop_sale(session, container, slot_index) {
            Ok(applied) => self.shop_sale_messages(session, container, applied),
            Err(error) => Self::notice(&error),
        }
    }

    fn apply_shop_sale(
        &self,
        session: SessionContext,
        container: i8,
        slot: usize,
    ) -> Result<AppliedShopSale, String> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Err("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại".to_owned());
        };
        if self.opened_shop_id(session.id, player).is_none() {
            return Err("Cửa hàng đang mở đã hết hiệu lực, vui lòng mở lại".to_owned());
        }
        let sale = self.shop_sale(player, container, slot)?;
        let next_gold = player
            .gold
            .checked_add(sale.total_price)
            .ok_or_else(|| "Số vàng sau giao dịch không hợp lệ".to_owned())?;
        if next_gold > Wallet::GOLD_LIMIT {
            return Err("Số vàng sau khi bán sẽ vượt quá giới hạn".to_owned());
        }

        let previous_effects = equipped_player_effects(&self.catalog(), player);
        let previous_pet_follow = equipped_pet_follow(&self.catalog(), player);
        let previous_companion = self.world_companion(player);
        if container == 1 {
            EconomyService::sell(player, slot, sale.quantity, Currency::Gold, sale.unit_price)
                .map_err(|error| format!("Bán vật phẩm thất bại: {error}"))?;
        } else {
            let mut next = player.as_ref().clone();
            let position = next
                .equipment
                .iter()
                .position(|item| usize::from(item.slot) == slot)
                .ok_or_else(|| "Ô trang bị đã chọn đang trống".to_owned())?;
            if next.equipment[position].quantity == sale.quantity {
                next.equipment.remove(position);
                if let Some(created_at_ms) = next.equipment_slot_created_at_ms.get_mut(slot) {
                    *created_at_ms = 0;
                }
            } else {
                next.equipment[position].quantity -= sale.quantity;
            }
            next.gold = next_gold;
            next.refresh_derived_vitals();
            next.validate()
                .map_err(|_| "Dữ liệu trang bị không hợp lệ".to_owned())?;
            **player = next;
        }
        Ok(AppliedShopSale {
            player: player.as_ref().clone(),
            sale,
            previous_effects,
            previous_pet_follow,
            previous_companion,
        })
    }

    fn shop_sale_messages(
        &self,
        session: SessionContext,
        container: i8,
        applied: AppliedShopSale,
    ) -> Vec<Message> {
        let player = applied.player;
        let current_companion = self.world_companion(&player);
        self.sync_companion_transition(applied.previous_companion, current_companion);
        let mut responses = vec![encode_currency(&player, self.client_version(session.id))];
        responses.extend(Self::notice(&format!(
            "Sold {} for {} gold",
            applied.sale.item_name, applied.sale.total_price
        )));
        if container == 1 {
            match encode_item_bag_update(&self.catalog(), &player) {
                Ok(message) => responses.push(message),
                Err(error) => {
                    return Self::protocol_failure(session, "sell_bag_update", &error);
                }
            }
            return responses;
        }

        if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(&player),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "sell_equipment_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        let current_effects = equipped_player_effects(&self.catalog(), &player);
        let removed_effects: Vec<_> = applied
            .previous_effects
            .iter()
            .filter(|effect| !current_effects.contains(effect))
            .map(|(effect_id, _)| encode_remove_player_effect(player.id, *effect_id))
            .collect();
        self.broadcast_player_effect_messages(&player, &removed_effects);
        responses.extend(removed_effects);
        let current_pet_follow = equipped_pet_follow(&self.catalog(), &player);
        if applied.previous_pet_follow != current_pet_follow && current_pet_follow.is_none() {
            self.broadcast_pet_follow_state(&player, None);
            responses.push(encode_pet_follow(player.id, None));
        }
        match encode_item_body_update(&self.catalog(), &player) {
            Ok(message) => responses.push(message),
            Err(error) => return Self::protocol_failure(session, "sell_body_update", &error),
        }
        responses.push(encode_player_stats(&player));
        responses.push(encode_player_appearance(&self.catalog(), &player));
        self.broadcast_player_appearance(&player);
        let client_version = self.client_version(session.id);
        responses.push(encode_flag_bag(&self.catalog(), &player, client_version));
        self.broadcast_player_flag_bag(&player, client_version);
        responses
    }

    fn shop_sale(
        &self,
        player: &PlayerSnapshot,
        container: i8,
        slot: usize,
    ) -> Result<ShopSale, String> {
        let (items, capacity) = match container {
            0 => (&player.equipment, player.equipment_capacity),
            1 => (&player.inventory, player.inventory_capacity),
            _ => return Err("Ngăn chứa vật phẩm đã chọn không hợp lệ".to_owned()),
        };
        if slot >= capacity {
            return Err("Ô vật phẩm đã chọn không hợp lệ".to_owned());
        }
        let item = items
            .iter()
            .find(|item| usize::from(item.slot) == slot)
            .ok_or_else(|| "Ô vật phẩm đã chọn đang trống".to_owned())?;
        if item.template_id.0 == 570 {
            return Err("Vật phẩm này không thể bán".to_owned());
        }
        if item
            .options
            .iter()
            .any(|option| option.option_id == 93 && option.param > 0)
        {
            return Err("Không thể bán vật phẩm có thời hạn sử dụng".to_owned());
        }
        let catalog = self.catalog();
        let template = catalog
            .items
            .get(&item.template_id)
            .ok_or_else(|| "Không tìm thấy dữ liệu của vật phẩm đã chọn".to_owned())?;
        let quantity = if item.template_id.0 == 457 {
            1
        } else {
            item.quantity
        };
        let unit_price = if item.template_id.0 == 457 {
            template.gold.max(1)
        } else {
            (template.gold / 4).max(1)
        };
        let total_price = unit_price
            .checked_mul(i64::from(quantity))
            .ok_or_else(|| "Giá bán vượt quá giới hạn cho phép".to_owned())?;
        Ok(ShopSale {
            item_name: template.name.clone(),
            quantity,
            unit_price,
            total_price,
        })
    }

    fn handle_open_mabu_egg_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if self.mabu_hatch_pending(session.id) {
            return Self::notice("Trứng Mabư đang nở");
        }
        if !is_mabu_egg_home_map(player) {
            return Self::notice("Bạn chỉ có thể dùng trứng Mabu tại nhà của mình");
        }
        let Some(egg) = player.mabu_egg else {
            return Self::notice("Bạn chưa có trứng Mabu");
        };
        let menu = if mabu_egg_remaining_seconds(egg, unix_time_millis()) == 0 {
            MabuEggMenu::Ready
        } else {
            MabuEggMenu::Incubating
        };
        let mut responses = vec![encode_mabu_egg_status(egg, unix_time_millis())];
        responses.extend(self.open_mabu_egg_menu(session, player, menu));
        responses
    }

    fn handle_magic_tree_request(&self, session: SessionContext, action: i8) -> Vec<Message> {
        match action {
            2 => self.handle_load_magic_tree(session),
            _ => self.handle_open_magic_tree_menu(session),
        }
    }

    fn handle_load_magic_tree(&self, session: SessionContext) -> Vec<Message> {
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để xem cây đậu thần");
            };
            player.refresh_magic_tree_at(unix_time_millis());
            player.as_ref().clone()
        };
        match encode_magic_tree_state(&player, unix_time_millis()) {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(session, "magic_tree_state", &error),
        }
    }

    fn handle_open_magic_tree_menu(&self, session: SessionContext) -> Vec<Message> {
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập để mở cây đậu thần");
            };
            player.refresh_magic_tree_at(unix_time_millis());
            player.as_ref().clone()
        };
        let menu = magic_tree_menu(player.magic_tree);
        let message = match encode_magic_tree_menu(player.magic_tree) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "magic_tree_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: MAGIC_TREE_NPC_ID,
                    context: OpenNpcMenuContext::MagicTree(menu),
                },
            );
        vec![message]
    }

    fn handle_magic_tree_menu_selection(
        &self,
        session: SessionContext,
        menu: MagicTreeMenu,
        selection: usize,
    ) -> Vec<Message> {
        match (menu, selection) {
            (MagicTreeMenu::NonUpgradeLeftPea | MagicTreeMenu::NonUpgradeFullPea, 0) => {
                self.harvest_magic_tree(session, menu)
            }
            (MagicTreeMenu::NonUpgradeLeftPea, 1) => {
                let Some(player) = self.active_player(session.id) else {
                    return Self::notice("Bảng cây đậu thần đã hết hiệu lực, vui lòng mở lại");
                };
                if player.magic_tree.level == nro_domain::MagicTreeState::MAX_LEVEL {
                    self.fast_respawn_magic_tree(session)
                } else {
                    self.open_magic_tree_confirmation(
                        session,
                        MagicTreeMenu::ConfirmUpgrade,
                        "Bạn có chắc chắn nâng cấp cây đậu?",
                    )
                }
            }
            (MagicTreeMenu::NonUpgradeLeftPea, 2) => self.fast_respawn_magic_tree(session),
            (MagicTreeMenu::NonUpgradeFullPea, 1) => self.open_magic_tree_confirmation(
                session,
                MagicTreeMenu::ConfirmUpgrade,
                "Bạn có chắc chắn nâng cấp cây đậu?",
            ),
            (MagicTreeMenu::ConfirmUpgrade, 0) => self.start_magic_tree_upgrade(session),
            (MagicTreeMenu::Upgrade, 0) => self.fast_upgrade_magic_tree(session),
            (MagicTreeMenu::Upgrade, 1) => self.open_magic_tree_confirmation(
                session,
                MagicTreeMenu::ConfirmCancelUpgrade,
                "Bạn có chắc chắn hủy nâng cấp cây đậu?",
            ),
            (MagicTreeMenu::ConfirmCancelUpgrade, 0) => self.cancel_magic_tree_upgrade(session),
            (MagicTreeMenu::ConfirmUpgrade | MagicTreeMenu::ConfirmCancelUpgrade, 1) => Vec::new(),
            _ => Self::notice("Chức năng cây đậu thần đã chọn không hợp lệ"),
        }
    }

    fn open_magic_tree_confirmation(
        &self,
        session: SessionContext,
        menu: MagicTreeMenu,
        title: &str,
    ) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bảng cây đậu thần đã hết hiệu lực, vui lòng mở lại");
        };
        let message = match encode_npc_menu(MAGIC_TREE_NPC_ID, title, ["Đồng ý", "Từ chối"])
        {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "magic_tree_confirm", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: MAGIC_TREE_NPC_ID,
                    context: OpenNpcMenuContext::MagicTree(menu),
                },
            );
        vec![message]
    }

    fn harvest_magic_tree(&self, session: SessionContext, menu: MagicTreeMenu) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let (player, task_update, outcome) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi thu hoạch đậu thần");
            };
            let task_update = match advance_magic_tree_confirm_task(
                &self.catalog(),
                player,
                MAGIC_TREE_NPC_ID,
                menu.java_context(),
                0,
                now_ms,
            ) {
                Ok(update) => update,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "task",
                        "magic_tree_progress_rejected",
                        &[
                            ("player_id", player.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    TaskProgressUpdate::NoChange
                }
            };
            let outcome = harvest_magic_tree(&self.catalog(), player, now_ms);
            (player.as_ref().clone(), task_update, outcome)
        };
        let mut responses =
            self.task_progress_messages(session, &player, task_update, "magic_tree_task_progress");
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                responses.extend(Self::notice(&error.to_string()));
                return responses;
            }
        };
        if outcome.delivered == 0 {
            if player.magic_tree.current_peas == 0 {
                responses.extend(Self::notice("Cây đậu chưa có hạt nào để thu hoạch"));
            } else {
                responses.extend(Self::notice("Hành trang đã đầy"));
            }
            return responses;
        }
        if let Some(template) = self.catalog().items.get(&outcome.template_id) {
            responses.extend(Self::notice(&format!(
                "Bạn vừa thu hoạch được {} hạt {}",
                outcome.delivered, template.name
            )));
        }
        match encode_item_bag_update(&self.catalog(), &player) {
            Ok(message) => responses.push(message),
            Err(error) => {
                return Self::protocol_failure(session, "magic_tree_bag_update", &error);
            }
        }
        responses.push(encode_magic_tree_harvest(player.magic_tree, now_ms));
        responses
    }

    fn start_magic_tree_upgrade(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nâng cấp cây đậu thần");
            };
            let player = active.player_mut();
            let result = start_magic_tree_upgrade(&mut player.magic_tree, &mut player.gold, now_ms);
            (player.clone(), result)
        };
        let (player, operation) = result;
        self.magic_tree_currency_result(session, &player, operation, now_ms)
    }

    fn cancel_magic_tree_upgrade(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi hủy nâng cấp cây đậu thần");
            };
            let player = active.player_mut();
            let result =
                cancel_magic_tree_upgrade(&mut player.magic_tree, &mut player.gold, now_ms);
            (player.clone(), result)
        };
        let (player, operation) = result;
        self.magic_tree_currency_result(session, &player, operation, now_ms)
    }

    fn magic_tree_currency_result(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        result: Result<(), impl fmt::Display>,
        now_ms: u64,
    ) -> Vec<Message> {
        if let Err(error) = result {
            return Self::notice(&error.to_string());
        }
        let state = match encode_magic_tree_state(player, now_ms) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "magic_tree_state", &error),
        };
        vec![
            encode_currency(player, self.client_version(session.id)),
            state,
        ]
    }

    fn fast_respawn_magic_tree(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi tăng tốc cây đậu thần");
            };
            let player = active.player_mut();
            let result = fast_respawn_magic_tree(&mut player.magic_tree, &mut player.gems, now_ms);
            (player.clone(), result)
        };
        let (player, operation) = result;
        self.magic_tree_currency_result(session, &player, operation, now_ms)
    }

    fn fast_upgrade_magic_tree(&self, session: SessionContext) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let result = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi tăng tốc nâng cấp cây đậu thần");
            };
            let player = active.player_mut();
            let result = fast_upgrade_magic_tree(&mut player.magic_tree, &mut player.gems, now_ms);
            (player.clone(), result)
        };
        let (player, operation) = result;
        self.magic_tree_currency_result(session, &player, operation, now_ms)
    }

    fn open_mabu_egg_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: MabuEggMenu,
    ) -> Vec<Message> {
        let (title, options): (&str, &[&str]) = match menu {
            MabuEggMenu::Incubating => (
                "Bư bư bư...",
                &["Hủy bỏ\ntrứng", "Ấp nhanh\n1 Tỷ vàng", "Đóng"],
            ),
            MabuEggMenu::Ready => ("Bư bư bư...", &["Nở", "Hủy bỏ\ntrứng", "Đóng"]),
            MabuEggMenu::ConfirmHatch => (
                "Bạn có chắc chắn cho trứng nở?\nYêu cầu đệ tử đạt ít nhất 40 tỷ sức mạnh.\nĐệ tử của bạn sẽ được thay thế bằng đệ Mabư",
                &[
                    "Đệ mabư\nTrái Đất",
                    "Đệ mabư\nNamếc",
                    "Đệ mabư\nXayda",
                    "Từ chối",
                ],
            ),
            MabuEggMenu::ConfirmDestroy => (
                "Bạn có chắc chắn muốn hủy bỏ trứng Mabư?",
                &["Đồng ý", "Từ chối"],
            ),
        };
        let message = match encode_npc_menu(
            NpcTemplateId(MABU_EGG_NPC_ID),
            title,
            options.iter().copied(),
        ) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "mabu_egg_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(MABU_EGG_NPC_ID),
                    context: OpenNpcMenuContext::MabuEgg(menu),
                },
            );
        vec![message]
    }

    fn handle_mabu_egg_menu_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: MabuEggMenu,
        selection: usize,
    ) -> Vec<Message> {
        if !is_mabu_egg_home_map(player) || player.mabu_egg.is_none() {
            return Self::notice("Bảng trứng Mabu đã hết hiệu lực, vui lòng mở lại");
        }
        match (menu, selection) {
            (MabuEggMenu::Incubating, 0) | (MabuEggMenu::Ready, 1) => {
                self.open_mabu_egg_menu(session, player, MabuEggMenu::ConfirmDestroy)
            }
            (MabuEggMenu::Incubating, 1) => self.accelerate_mabu_egg(session),
            (MabuEggMenu::Ready, 0) => {
                self.open_mabu_egg_menu(session, player, MabuEggMenu::ConfirmHatch)
            }
            (MabuEggMenu::ConfirmDestroy, 0) => self.destroy_mabu_egg(session),
            (MabuEggMenu::ConfirmHatch, pet_gender @ 0..=2) => {
                self.begin_mabu_hatch(session, i8::try_from(pet_gender).unwrap_or_default())
            }
            (MabuEggMenu::Incubating | MabuEggMenu::Ready, 2)
            | (MabuEggMenu::ConfirmDestroy, 1)
            | (MabuEggMenu::ConfirmHatch, 3) => Vec::new(),
            _ => Self::notice("Chức năng NPC đã chọn không hợp lệ"),
        }
    }

    fn accelerate_mabu_egg(&self, session: SessionContext) -> Vec<Message> {
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi ấp trứng Mabu");
            };
            if !is_mabu_egg_home_map(player) || player.mabu_egg.is_none() {
                return Self::notice("Bảng trứng Mabu đã hết hiệu lực, vui lòng mở lại");
            }
            if player.gold < MABU_EGG_FAST_HATCH_GOLD {
                let missing = MABU_EGG_FAST_HATCH_GOLD.saturating_sub(player.gold);
                return Self::notice(&format!(
                    "Bạn không đủ vàng để thực hiện, còn thiếu {} vàng",
                    format_java_money(missing)
                ));
            }
            player.gold -= MABU_EGG_FAST_HATCH_GOLD;
            if let Some(egg) = player.mabu_egg.as_mut() {
                egg.incubation_ms = 0;
            }
            player.as_ref().clone()
        };
        vec![
            encode_currency(&player, self.client_version(session.id)),
            encode_mabu_egg_status(
                player
                    .mabu_egg
                    .expect("validated Mabu egg must remain present"),
                unix_time_millis(),
            ),
        ]
    }

    fn destroy_mabu_egg(&self, session: SessionContext) -> Vec<Message> {
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi hủy trứng Mabu");
        };
        if !is_mabu_egg_home_map(player) || player.mabu_egg.take().is_none() {
            return Self::notice("Bảng trứng Mabu đã hết hiệu lực, vui lòng mở lại");
        }
        vec![encode_mabu_egg_removed()]
    }

    fn mabu_hatch_pending(&self, session_id: u64) -> bool {
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .mabu_hatch_pending(session_id)
    }

    fn begin_mabu_hatch(&self, session: SessionContext, pet_gender: i8) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi cho trứng Mabu nở");
        };
        if !is_mabu_egg_home_map(&player) {
            return Self::notice("Bạn chỉ có thể dùng trứng Mabu tại nhà của mình");
        }
        let Some(egg) = player.mabu_egg else {
            return Self::notice("Bạn chưa có trứng Mabu");
        };
        if mabu_egg_remaining_seconds(egg, unix_time_millis()) != 0 {
            return Self::notice("Trứng Mabư chưa thể nở");
        }
        if let Err(error) = validate_mabu_hatch_pet(&player) {
            return Self::notice(&error.to_string());
        }

        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if scheduled.mabu_hatch_pending(session.id) {
            return Self::notice("Trứng Mabư đang nở");
        }
        scheduled.mabu_hatches.insert(
            session.id,
            PendingMabuHatch {
                session,
                egg,
                pet_gender,
                completes_at: Instant::now() + MABU_HATCH_DELAY,
            },
        );
        vec![encode_mabu_egg_removed()]
    }

    fn prepare_mabu_hatch_candidate(
        &self,
        player: &PlayerSnapshot,
        pending: PendingMabuHatch,
        now_ms: u64,
    ) -> Result<(PlayerSnapshot, MapId, Position, WorldPet), String> {
        if player.mabu_egg != Some(pending.egg) {
            return Err("Trứng Mabư không còn hợp lệ".to_owned());
        }
        let mut candidate = player.clone();
        let seed = now_ms
            ^ u64::from_le_bytes(player.id.0.to_le_bytes())
            ^ u64::try_from(pending.pet_gender)
                .unwrap_or_default()
                .rotate_left(11);
        replace_pet_with_mabu(&mut candidate, pending.pet_gender, now_ms, seed).map_err(
            |error| match error {
                MabuHatchError::MissingPet => "Yêu cầu phải có đệ tử".to_owned(),
                _ => error.to_string(),
            },
        )?;

        let catalog = self.catalog();
        let destination_map = MapId(i16::from(gender_code(candidate.gender)).saturating_mul(7));
        let map = catalog
            .maps
            .get(&destination_map)
            .ok_or_else(|| "Bản đồ để trứng Mabu nở hiện không khả dụng".to_owned())?;
        let geometry = self
            .map_geometries
            .load(destination_map, map.tile_id)
            .map_err(|error| error.to_string())?;
        let destination = geometry
            .random_ground_position(300, 500, 100, seed.rotate_left(29))
            .map_err(|error| error.to_string())?;
        let world_pet = self
            .world_pet(&candidate)
            .ok_or_else(|| "Đệ tử Mabu mới hiện không khả dụng".to_owned())?;
        Ok((candidate, destination_map, destination, world_pet))
    }

    fn complete_mabu_hatch(
        &self,
        pending: PendingMabuHatch,
        completed_at: Instant,
    ) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let outcome: Result<(PlayerSnapshot, WorldResponse), (PlayerSnapshot, String)> = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&pending.session.id) else {
                return Vec::new();
            };
            match self.prepare_mabu_hatch_candidate(active, pending, now_ms) {
                Ok((mut candidate, destination_map, destination, world_pet)) => {
                    let actor_identity = world_pet.actor_identity();
                    match self.world.execute(WorldCommand::ReplacePetAndChangeMap {
                        pet: world_pet,
                        map_id: destination_map,
                        position: destination,
                        preferred_zone: None,
                    }) {
                        Ok(response) => {
                            let location = response
                                .location
                                .expect("pet replacement map change returns a location");
                            candidate.map_id = location.map_id;
                            candidate.zone_id = location.zone_id;
                            candidate.position = destination;
                            active.bind_pet_actor(actor_identity, &response);
                            **active = candidate.clone();
                            sessions.reindex(pending.session.id);
                            Ok((candidate, response))
                        }
                        Err(error) => Err((
                            active.as_ref().clone(),
                            format!("Không thể nở Trứng Mabư; trứng đã được giữ an toàn ({error})"),
                        )),
                    }
                }
                Err(error) => Err((active.as_ref().clone(), error)),
            }
        };

        let (player, response) = match outcome {
            Ok(outcome) => outcome,
            Err((player, error)) => {
                logging::event(
                    Level::Warn,
                    "mabu_egg",
                    "hatch_failed",
                    &[
                        ("session_id", pending.session.id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.clone()),
                    ],
                );
                let mut messages = Vec::new();
                if is_mabu_egg_home_map(&player)
                    && let Some(egg) = player.mabu_egg
                {
                    messages.push(encode_mabu_egg_status(egg, now_ms));
                }
                messages.extend(Self::notice(&error));
                return messages;
            }
        };

        self.dispatch_world_response(&response);
        self.scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pet_chats
            .push(PendingPetChat {
                session: pending.session,
                pet_id: PlayerId(player.id.0.saturating_neg()),
                sends_at: completed_at + MABU_PET_CHAT_DELAY,
            });
        logging::event(
            Level::Info,
            "mabu_egg",
            "hatched",
            &[
                ("session_id", pending.session.id.to_string()),
                ("player_id", player.id.to_string()),
                ("pet_gender", pending.pet_gender.to_string()),
                ("map_id", player.map_id.to_string()),
                ("zone_id", player.zone_id.to_string()),
            ],
        );
        self.map_arrival_messages(pending.session, &player)
    }

    fn complete_pet_chat(&self, pending: PendingPetChat) -> Vec<Message> {
        let Some(player) = self.active_player(pending.session.id) else {
            return Vec::new();
        };
        if player.id.0.saturating_neg() != pending.pet_id.0
            || player.pet.as_ref().is_none_or(|pet| pet.type_pet != 1)
        {
            return Vec::new();
        }
        match encode_zone_chat(pending.pet_id, "Oa oa oa...") {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(pending.session, "mabu_pet_chat", &error),
        }
    }

    fn complete_timed_item_expiry(&self, pending: PendingTimedItemExpiry) -> Vec<Message> {
        let now_ms = unix_time_millis();
        let refresh_points = match pending.state_key {
            TimedItemStateKey::HolyWater | TimedItemStateKey::Noel(_) => true,
            TimedItemStateKey::Legacy(effect) => item_time::legacy_item_refreshes_points(effect),
        };
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&pending.session.id) else {
                return Vec::new();
            };
            match pending.state_key {
                TimedItemStateKey::Noel(i)=>{
                    let n=&mut player.item_time.noel;
                    let end=if i==4{&mut n.detector_until}else{&mut n.buffs[usize::from(i)]};
                    if *end>now_ms{return Vec::new()}
                    *end=0;
                }
                TimedItemStateKey::HolyWater => player.item_time.clear_holy_water(),
                TimedItemStateKey::Legacy(effect) => {
                    player.item_time.clear_legacy_effect(effect, now_ms);
                }
            }
            if refresh_points {
                player.refresh_derived_vitals_at(now_ms);
            }
            player.as_ref().clone()
        };
        if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(&player),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_expiry_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Err(error) = self.world.execute(WorldCommand::UpdatePlayerCombatState {
            player_id: player.id,
            effects: Self::combat_effects(&player, now_ms),
            stamina: player.stamina,
        }) {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_effect_expiry_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        if let Some(world_pet) = self.world_pet(&player)
            && let Err(error) = self.world.execute(WorldCommand::SyncPet {
                master_id: player.id,
                sync: world_pet.sync_state(),
            })
            && !matches!(&error, WorldError::PetNotFound(_))
        {
            logging::event(
                Level::Warn,
                "world",
                "timed_item_pet_expiry_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        match pending.state_key {
            TimedItemStateKey::HolyWater | TimedItemStateKey::Noel(_) => vec![
                encode_player_stats(&player),
                encode_item_time(pending.icon_id, 0),
            ],
            TimedItemStateKey::Legacy(_) if refresh_points => {
                if self
                    .catalog()
                    .maps
                    .get(&player.map_id)
                    .is_some_and(|map| map.map_type != 1)
                {
                    let message = nro_services::encode_player_hp_observer(&player);
                    for (_, sender) in self.visible_player_senders(&player) {
                        let _ = sender.send(message.clone());
                    }
                }
                vec![encode_player_stats(&player)]
            }
            TimedItemStateKey::Legacy(_) => Vec::new(),
        }
    }

    fn complete_due_runtime_actions(&self, now: Instant) -> Vec<ScheduledMessageBatch> {
        let (hatches, pet_chats, timed_items) = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .take_due(now);
        let mut batches = Vec::with_capacity(
            hatches
                .len()
                .saturating_add(pet_chats.len())
                .saturating_add(timed_items.len()),
        );
        for pending in hatches {
            let messages = self.complete_mabu_hatch(pending, now);
            if !messages.is_empty() {
                batches.push(ScheduledMessageBatch {
                    session: pending.session,
                    kind: ScheduledMessageKind::MabuHatch,
                    messages,
                });
            }
        }
        for pending in pet_chats {
            let messages = self.complete_pet_chat(pending);
            if !messages.is_empty() {
                batches.push(ScheduledMessageBatch {
                    session: pending.session,
                    kind: ScheduledMessageKind::PetChat,
                    messages,
                });
            }
        }
        for pending in timed_items {
            let messages = self.complete_timed_item_expiry(pending);
            if !messages.is_empty() {
                batches.push(ScheduledMessageBatch {
                    session: pending.session,
                    kind: ScheduledMessageKind::TimedItem,
                    messages,
                });
            }
        }
        batches
    }

    fn dispatch_due_runtime_actions(&self, now: Instant) -> ScheduledDispatchMetrics {
        // Keep global expiry work on the scheduler thread. Running this scan from every
        // session request makes unrelated players contend on the interaction registry.
        self.expire_trade_sessions(now);
        let now_ms = unix_time_millis();
        self.expire_shenron_timeout(now_ms);
        self.expire_black_ball_dragon_blessings(now_ms);
        self.tick_black_ball_event(now_ms);
        self.tick_mabu_event(now_ms);
        self.tick_nightly_mabu(now_ms);
        self.tick_noel(now_ms);
        self.tick_roaming_mabu(now_ms);
        self.tick_super_admin(now_ms);
        self.tick_clan_instances(now_ms);
        self.tick_martial_arts(now_ms);
        self.tick_clan_weekly_rewards(now_ms);
        self.tick_calick_transports(now);
        self.tick_active_practices(now_ms);
        self.dispatch_server_notifications(now);
        let owner_metrics = self.tick_owner_updates(now_ms);
        let batches = self.complete_due_runtime_actions(now);
        let mut metrics = self.dispatch_scheduled_batches(batches);
        metrics.timed_item_expiries = metrics
            .timed_item_expiries
            .saturating_add(owner_metrics.timed_item_expiries);
        metrics.pet_fusions = metrics
            .pet_fusions
            .saturating_add(owner_metrics.pet_fusions);
        metrics
    }

    fn dispatch_scheduled_batches(
        &self,
        batches: Vec<ScheduledMessageBatch>,
    ) -> ScheduledDispatchMetrics {
        let mut metrics = ScheduledDispatchMetrics::default();
        for batch in batches {
            match batch.kind {
                ScheduledMessageKind::MabuHatch => {
                    metrics.mabu_hatches = metrics.mabu_hatches.saturating_add(1);
                }
                ScheduledMessageKind::PetChat => {
                    metrics.pet_chats = metrics.pet_chats.saturating_add(1);
                }
                ScheduledMessageKind::PetFusion => {
                    metrics.pet_fusions = metrics.pet_fusions.saturating_add(1);
                }
                ScheduledMessageKind::TimedItem => {
                    metrics.timed_item_expiries = metrics.timed_item_expiries.saturating_add(1);
                }
            }
            let sender = self
                .outbound
                .read()
                .expect("outbound registry poisoned")
                .get(&batch.session.id)
                .cloned();
            if let Some(sender) = sender
                && let Err(error) = sender.send_all_reliable(batch.messages)
            {
                logging::event(
                    Level::Warn,
                    "network",
                    "scheduled_send_rejected",
                    &[
                        ("session_id", batch.session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
        metrics
    }

    fn handle_npc_map_change(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
    ) -> Vec<Message> {
        self.handle_spaceship_map_change(session, player, map_id, None)
    }

    fn handle_return_home(&self, session: SessionContext) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi về nhà");
        };
        let map_id = if (114..=120).contains(&player.map_id.0) {
            MapId(114)
        } else {
            MapId(21 + i16::from(gender_code(player.gender)))
        };
        self.handle_spaceship_map_change(session, &player, map_id, Some(ZoneId(0)))
    }

    fn handle_complete_time_ring_transport(&self, session: SessionContext) -> Vec<Message> {
        let reserved = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pending_time_ring_transports
            .remove(&session.id);
        if !reserved {
            return Self::notice("Không có chuyến dịch chuyển bằng nhẫn thời gian nào đang chờ");
        }
        let Some((player_id, map_id, _, _)) = self.active_player_location(session.id) else {
            return Self::notice("Bạn cần đăng nhập để hoàn tất dịch chuyển");
        };
        let target_map = if TIME_RING_PLANET_MAPS.contains(&map_id.0) {
            MapId(TIME_RING_RETURN_MAP)
        } else {
            MapId(TIME_RING_PLANET_ENTRY_MAP)
        };
        let position = match self.time_ring_arrival_position(target_map, session.id, player_id) {
            Ok(position) => position,
            Err(error) => {
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .pending_time_ring_transports
                    .insert(session.id);
                return Self::notice(&error);
            }
        };
        match self.world.execute(WorldCommand::ChangeMap {
            player_id,
            map_id: target_map,
            position,
            preferred_zone: None,
        }) {
            Ok(response) => {
                let mut task_update = TaskProgressUpdate::NoChange;
                let mut recovered = false;
                if let Some(location) = response.location {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    sessions.set_location(session.id, location.map_id, location.zone_id, Some(position));
                    if location.map_id == MapId(TIME_RING_PLANET_ENTRY_MAP)
                        && let Some(SessionState::Active(active)) = sessions.get_mut(&session.id)
                        && active.id == player_id
                        && active.main_task.id == 31
                        && active.main_task.index <= 1
                    {
                        let catalog = self.catalog();
                        let ring = ItemTemplateId(TIME_RING_TEMPLATE_ID);
                        let now = unix_time_millis();
                        let mut candidate = active.as_ref().clone();
                        let result = (|| {
                            if candidate.main_task.index == 0 {
                                if !candidate.inventory.iter().any(|item| item.template_id == ring && item.quantity > 0) {
                                    return Ok(TaskProgressUpdate::NoChange);
                                }
                                recovered = nro_services::advance_pick_item_task(&catalog, &mut candidate, ring, now)?
                                    == TaskProgressUpdate::NextSubTask;
                            }
                            nro_services::advance_use_item_task(&catalog, &mut candidate, ring, now)
                        })();
                        match result {
                            Ok(update) if update != TaskProgressUpdate::NoChange => {
                                active.main_task = candidate.main_task;
                                active.mark_dirty();
                                task_update = update;
                            }
                            Ok(_) => {}
                            Err(error) => logging::event(
                                Level::Warn, "task", "time_ring_task_progress_rejected",
                                &[("player_id", player_id.to_string()), ("error", error.to_string())],
                            ),
                        }
                    }
                }
                self.dispatch_world_updates_except_player(response.updates, player_id);
                self.active_player(session.id).map_or_else(
                    || Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại"),
                    |active| {
                        let mut messages = self.map_arrival_messages(session, &active);
                        if recovered && task_update != TaskProgressUpdate::NoChange {
                            task_update = TaskProgressUpdate::NextMainTask;
                        }
                        messages.extend(self.task_progress_messages(session, &active, task_update, "time_ring_task_progress"));
                        messages
                    },
                )
            }
            Err(error) => {
                self.scheduled
                    .lock()
                    .expect("scheduled runtime state poisoned")
                    .pending_time_ring_transports
                    .insert(session.id);
                logging::event(
                    Level::Warn,
                    "world",
                    "time_ring_transport_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("target_map", target_map.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Nơi đến của nhẫn thời gian không khả dụng hoặc đã đầy")
            }
        }
    }

    fn time_ring_arrival_position(
        &self,
        map_id: MapId,
        session_id: u64,
        player_id: PlayerId,
    ) -> Result<Position, String> {
        let catalog = self.catalog();
        let map = catalog
            .maps
            .get(&map_id)
            .ok_or_else(|| "Bản đồ đích của nhẫn thời gian hiện không khả dụng".to_owned())?;
        let geometry = self
            .map_geometries
            .load(map.id, map.tile_id)
            .map_err(|error| {
                format!("Không thể tải địa hình nơi đến của nhẫn thời gian: {error}")
            })?;
        let maximum_x = geometry.width_pixels().saturating_sub(100);
        let x = if maximum_x > 100 {
            let span = u64::try_from(i32::from(maximum_x) - 99).unwrap_or(1);
            let seed = unix_time_nanos()
                ^ session_id.rotate_left(19)
                ^ player_id.0.unsigned_abs().rotate_left(41);
            let offset = i16::try_from(seed % span).unwrap_or(0);
            100_i16.saturating_add(offset)
        } else {
            100
        };
        Ok(Position { x, y: 5 })
    }

    #[allow(clippy::too_many_lines)]
    fn handle_spaceship_map_change(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
    ) -> Vec<Message> {
        self.handle_spaceship_map_change_with_animation(
            session,
            player,
            map_id,
            preferred_zone,
            true,
        )
    }

    fn handle_spaceship_map_change_with_animation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        animate_for_traveler: bool,
    ) -> Vec<Message> {
        self.handle_spaceship_map_change_with_options(
            session,
            player,
            map_id,
            preferred_zone,
            SpaceshipArrival {
                animate: animate_for_traveler,
                landing_x: None,
                owner: None,
            },
        )
    }

    #[allow(clippy::too_many_lines)]
    fn handle_spaceship_map_change_with_options(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        options: SpaceshipArrival,
    ) -> Vec<Message> {
        let (owner, authorization) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            if owner.player_id != player.id
                || options
                    .owner
                    .as_ref()
                    .is_some_and(|expected| expected != &owner)
            {
                return Vec::new();
            }
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            if active.map_id != player.map_id || active.zone_id != player.zone_id {
                return Vec::new();
            }
            let Some(authorization) = active
                .player_publication
                .actor
                .as_ref()
                .and_then(|actor| actor.publication.clone())
            else {
                return Vec::new();
            };
            (owner, authorization)
        };
        let Some(mut ground_position) = self.npc_landing_position(map_id) else {
            return Self::notice("Bản đồ đến không có điểm hạ cánh an toàn");
        };
        if let Some(landing_x) = options.landing_x {
            ground_position.x = landing_x;
        }
        let animate_for_traveler = options.animate;
        // The client only completes a spaceship arrival when map-info starts it at y <= 10.
        // AWN keeps that animation for Capsule destinations except map 0, where it deliberately
        // lands directly on the safe ground point to avoid leaving the camera suspended.
        let position = if animate_for_traveler {
            Position {
                x: ground_position.x,
                y: 5,
            }
        } else {
            ground_position
        };
        let spaceship_model = if player.has_tennis_spaceship {
            3_i8
        } else {
            1_i8
        };
        let traveler_transport_model = if animate_for_traveler {
            spaceship_model
        } else {
            0
        };

        // Validate static destination data before mutating world/session state. Otherwise an
        // encoding error would leave the server in the new map while the client never receives
        // clear-map/map-info and remains stuck on the departure screen.
        let mut preview = player.clone();
        preview.map_id = map_id;
        preview.zone_id = preferred_zone.unwrap_or(ZoneId(0));
        preview.position = position;
        if let Err(error) = encode_map_info_with_items_and_transport(
            &self.catalog(),
            &self.data_directory,
            &preview,
            &[],
            traveler_transport_model,
        ) {
            logging::event(
                Level::Error,
                "content",
                "spaceship_transport_preflight_failed",
                &[
                    ("session_id", session.id.to_string()),
                    ("player_id", player.id.to_string()),
                    ("source_map", player.map_id.to_string()),
                    ("source_zone", player.zone_id.to_string()),
                    ("target_map", map_id.to_string()),
                    (
                        "preferred_zone",
                        preferred_zone.map_or_else(|| "auto".to_owned(), |zone| zone.to_string()),
                    ),
                    ("position", format!("{},{}", position.x, position.y)),
                    ("self_animation", animate_for_traveler.to_string()),
                    ("error", error.to_string()),
                ],
            );
            return Self::notice("Dữ liệu bản đồ đích không hợp lệ, đã hủy dịch chuyển");
        }

        logging::event(
            Level::Info,
            "content",
            "spaceship_transport_started",
            &[
                ("session_id", session.id.to_string()),
                ("player_id", player.id.to_string()),
                ("source_map", player.map_id.to_string()),
                ("source_zone", player.zone_id.to_string()),
                ("target_map", map_id.to_string()),
                ("position", format!("{},{}", position.x, position.y)),
                ("spaceship_model", traveler_transport_model.to_string()),
                ("self_animation", animate_for_traveler.to_string()),
            ],
        );
        let spaceship = encode_spaceship_arrival(player.id, player.has_tennis_spaceship);
        match self.world.execute(WorldCommand::PlayerAction {
            authorization,
            command: Box::new(WorldCommand::ChangeMap {
                player_id: player.id,
                map_id,
                position,
                preferred_zone,
            }),
        }) {
            Ok(response) => {
                let previous_recipients = self.visible_player_ids(player);
                // Publish the destination before applying any delayed combat event from the old
                // zone. The event filter below uses this location to discard stale damage.
                if let Some(location) = response.location {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    if sessions.owner_for_session(session.id).as_ref() != Some(&owner) {
                        return Vec::new();
                    }
                    sessions.set_location(
                        session.id,
                        location.map_id,
                        location.zone_id,
                        Some(position),
                    );
                }
                self.apply_world_response(&response);
                let revival = match self.execute_player_action(
                    &owner,
                    WorldCommand::RevivePlayerIfDead {
                        player_id: player.id,
                        full_vitals: player.has_tennis_spaceship,
                    },
                ) {
                    Ok(response) => {
                        let revived_vitals = response.updates.iter().find_map(|update| {
                            let WorldEvent::PlayerRevived {
                                player_id: revived_id,
                                hp,
                                mp,
                                ..
                            } = &update.event
                            else {
                                return None;
                            };
                            (*revived_id == player.id).then_some((*hp, *mp))
                        });
                        Some((response, revived_vitals))
                    }
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "world",
                            "spaceship_revival_failed",
                            &[
                                ("player_id", player.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        None
                    }
                };
                let revived_vitals = revival.as_ref().and_then(|(_, vitals)| *vitals);
                let revival_succeeded = revived_vitals.is_some();
                let active = {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                        return Self::notice(
                            "Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại",
                        );
                    };
                    if !owner.matches(active) {
                        return Vec::new();
                    }
                    if let Some((hp, mp)) = revived_vitals {
                        active.refresh_derived_vitals();
                        active.hp = hp.min(active.max_hp);
                        active.mp = mp.min(active.max_mp);
                    } else if active.has_tennis_spaceship {
                        active.refresh_derived_vitals();
                        active.hp = active.max_hp;
                        active.mp = active.max_mp;
                    }
                    active.as_ref().clone()
                };
                if !revival_succeeded
                    && active.has_tennis_spaceship
                    && let Err(error) = self.execute_player_action(
                        &owner,
                        WorldCommand::UpdateCombat {
                            player_id: active.id,
                            combat: Self::combat_stats(&active),
                        },
                    )
                {
                    logging::event(
                        Level::Warn,
                        "world",
                        "tennis_spaceship_vitals_update_failed",
                        &[
                            ("player_id", active.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                }
                if animate_for_traveler && !previous_recipients.is_empty() {
                    self.dispatch_targeted(vec![TargetedMessage {
                        recipients: previous_recipients,
                        message: spaceship.clone(),
                    }]);
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                if let Some((revival, _)) = revival {
                    self.dispatch_world_updates_except_player(revival.updates, player.id);
                }
                let mut messages = Vec::new();
                if revival_succeeded {
                    messages.push(Message::new(-16, Vec::new()));
                    messages.push(encode_currency(&active, self.client_version(session.id)));
                    messages.push(encode_player_hp(&active));
                    messages.push(encode_player_mp(&active));
                } else if active.has_tennis_spaceship {
                    messages.push(encode_player_hp(&active));
                    messages.push(encode_player_mp(&active));
                }
                if animate_for_traveler {
                    messages.push(spaceship);
                }
                messages.extend(self.map_arrival_messages_with_transport(
                    session,
                    &active,
                    traveler_transport_model,
                ));
                logging::event(
                    Level::Info,
                    "content",
                    "spaceship_transport_completed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", active.id.to_string()),
                        ("source_map", player.map_id.to_string()),
                        ("target_map", active.map_id.to_string()),
                        ("target_zone", active.zone_id.to_string()),
                        (
                            "position",
                            format!("{},{}", active.position.x, active.position.y),
                        ),
                        ("spaceship_model", traveler_transport_model.to_string()),
                        ("self_animation", animate_for_traveler.to_string()),
                        ("revived", revival_succeeded.to_string()),
                        ("hp_after", active.hp.to_string()),
                        ("mp_after", active.mp.to_string()),
                        ("response_packets", messages.len().to_string()),
                    ],
                );
                self.current_owner_reply(&owner, messages)
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "content",
                    "npc_map_change_rejected",
                    &[
                        ("player_id", player.id.to_string()),
                        ("target_map", map_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Bản đồ đến hiện không khả dụng hoặc đã đầy")
            }
        }
    }

    fn npc_landing_position(&self, map_id: MapId) -> Option<Position> {
        const TRANSPORT_NPCS: [NpcTemplateId; 3] =
            [NpcTemplateId(10), NpcTemplateId(11), NpcTemplateId(12)];
        let catalog = self.catalog();
        let map = catalog.maps.get(&map_id)?;
        if let Some(spawn) = map
            .npc_spawns
            .iter()
            .find(|spawn| TRANSPORT_NPCS.contains(&spawn.template_id))
            .or_else(|| map.npc_spawns.first())
        {
            return Some(Position {
                x: spawn.position.x.saturating_sub(60).max(0),
                y: spawn.position.y,
            });
        }
        if let Some(wp) = map.waypoints.first() {
            return Some(Position {
                x: i32::midpoint(i32::from(wp.min_x), i32::from(wp.max_x)) as i16,
                y: wp.max_y,
            });
        }
        None
    }

    fn client_version(&self, session_id: u64) -> u16 {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .map_or(0, ClientProfile::version_code)
    }

    fn client_wide_economy(&self, session_id: u64) -> bool {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .is_some_and(ClientProfile::supports_wide_economy)
    }

    fn client_zoom(&self, session_id: u64) -> u8 {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .map_or(1, ClientProfile::asset_zoom_level)
    }

    fn client_hd_icons(&self, session_id: u64) -> bool {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .is_some_and(|profile| profile.supports_hd_icons() && profile.asset_zoom_level() >= 2)
    }

    fn notice(text: &str) -> Vec<Message> {
        encode_notice(text).map_or_else(|_| Vec::new(), |message| vec![message])
    }

    fn login_failure_messages(notice: &str) -> Vec<Message> {
        let mut messages = Self::notice(notice);
        messages.push(encode_login_failed());
        messages
    }

    fn protocol_failure(
        session: SessionContext,
        operation: &'static str,
        error: &dyn fmt::Display,
    ) -> Vec<Message> {
        logging::event(
            Level::Warn,
            "protocol",
            "response_encode_failed",
            &[
                ("session_id", session.id.to_string()),
                ("operation", operation.to_owned()),
                ("error", error.to_string()),
            ],
        );
        Self::notice("Dữ liệu trò chơi được yêu cầu hiện không khả dụng")
    }

    #[allow(clippy::too_many_lines)]
    fn handle_bootstrap_request(
        &self,
        session: SessionContext,
        request: ClientRequest,
    ) -> Result<Vec<Message>, ClientRequest> {
        let request = match self.handle_dynamic_asset_request(session, request) {
            Ok(responses) => return Ok(responses),
            Err(request) => request,
        };
        let responses = match request {
            ClientRequest::ClientProfile(profile) => self.handle_client_profile(session, profile),
            ClientRequest::DataUpdate => {
                if let Some(cached) = self.static_data_packets() {
                    cached
                } else {
                    encode_data_update_with(&self.data_directory, self.game_versions.data_version)
                        .map_or_else(
                            |error| Self::protocol_failure(session, "data_update", &error),
                            |response| vec![response],
                        )
                }
            }
            ClientRequest::MapUpdate => {
                if let Some(cached) = self.static_map_packets() {
                    cached
                } else {
                    encode_map_update_with(&self.catalog(), self.game_versions.map_version)
                        .map_or_else(
                            |error| Self::protocol_failure(session, "map_update", &error),
                            |response| vec![response],
                        )
                }
            }
            ClientRequest::SkillUpdate => {
                if let Some(cached) = self.static_skill_packets() {
                    cached
                } else {
                    encode_skill_update_with(&self.catalog(), self.game_versions.skill_version)
                        .map_or_else(
                            |error| Self::protocol_failure(session, "skill_update", &error),
                            |response| vec![response],
                        )
                }
            }
            ClientRequest::ItemUpdate => {
                if let Some(cached) = self.static_item_packets() {
                    cached
                } else {
                    encode_item_updates_with(&self.catalog(), self.game_versions.item_version)
                        .unwrap_or_else(|error| {
                            Self::protocol_failure(session, "item_update", &error)
                        })
                }
            }
            ClientRequest::Captions { gender } => encode_captions(&self.catalog(), gender)
                .map_or_else(
                    |error| Self::protocol_failure(session, "captions", &error),
                    |response| vec![response],
                ),
            ClientRequest::MapTemplate { map_id } => self
                .cached_asset(AssetCacheKey::Map(map_id), || {
                    encode_map_template(&self.data_directory, map_id).map(|message| vec![message])
                })
                .unwrap_or_else(|error| Self::protocol_failure(session, "map_template", &error)),
            ClientRequest::MobTemplate { mob_id } => {
                let zoom = self.client_zoom(session.id);
                self.cached_asset(AssetCacheKey::Mob(zoom, mob_id), || {
                    encode_mob_template(&self.data_directory, zoom, mob_id)
                        .map(|message| vec![message])
                })
                .unwrap_or_else(|error| Self::protocol_failure(session, "mob_template", &error))
            }
            ClientRequest::Login2 => {
                vec![Message::new(42, vec![0])]
            }
            ClientRequest::ResourceVersion => {
                vec![encode_resource_version_with(
                    self.game_versions.resource_version,
                )]
            }
            ClientRequest::ResourceDataComplete => Vec::new(),
            ClientRequest::ClientReady => {
                let Some(player) = self.active_player(session.id) else {
                    return Ok(Self::notice("Bạn cần đăng nhập trước khi vào trò chơi"));
                };
                let _ = self.ensure_map_52_personal_drop(&player);
                let map_items = self.visible_map_items(&player);
                let mut responses = match encode_client_ready_with_items(
                    &self.catalog(),
                    &self.data_directory,
                    &player,
                    self.client_version(session.id),
                    &map_items,
                ) {
                    Ok(responses) => responses,
                    Err(error) => {
                        return Ok(Self::protocol_failure(session, "client_ready", &error));
                    }
                };
                let task = match encode_main_task(&self.catalog(), &player) {
                    Ok(message) => message,
                    Err(error) => {
                        return Ok(Self::protocol_failure(session, "main_task", &error));
                    }
                };
                let clear_map_index = responses
                    .iter()
                    .position(|message| message.command == -22)
                    .unwrap_or(responses.len());
                responses.insert(clear_map_index, task);
                if player.clan_id.is_none() {
                    let no_clan_index = responses
                        .iter()
                        .position(|message| message.command == -22)
                        .map_or(responses.len(), |index| index + 1);
                    responses.insert(no_clan_index, encode_no_clan());
                }
                match encode_intrinsic_info(&self.catalog(), &player) {
                    Ok(intrinsic) => responses.push(intrinsic),
                    Err(error) => logging::event(
                        Level::Warn,
                        "protocol",
                        "client_ready_intrinsic_encode_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", player.id.to_string()),
                            ("map_id", player.map_id.to_string()),
                            ("zone_id", player.zone_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
                match encode_skill_shortcuts(&player) {
                    Ok(shortcuts) => responses.extend(shortcuts),
                    Err(error) => {
                        return Ok(Self::protocol_failure(session, "skill_shortcuts", &error));
                    }
                }
                responses.extend(self.egg_cooldown_at_login(&player, unix_time_millis()));
                self.append_visible_players(session, &player, &mut responses);
                self.append_own_pet_presence(&player, &mut responses);
                self.broadcast_player_presence(session, &player);
                if let Some(small_id) = equipped_pet_follow(&self.catalog(), &player) {
                    self.broadcast_pet_follow_state(&player, Some(small_id));
                }
                self.append_zone_player_effects(&player, &mut responses);
                let own_effects: Vec<_> = equipped_player_effects(&self.catalog(), &player)
                    .into_iter()
                    .map(|(effect_id, layer)| encode_player_effect(player.id, effect_id, layer))
                    .collect();
                self.broadcast_player_effect_messages(&player, &own_effects);
                if let Some(pet) = player
                    .pet
                    .as_ref()
                    .filter(|pet| pet.fusion_type == PET_FUSION_TYPE)
                {
                    let remaining = self.pet_fusion_remaining_ms(
                        session.id,
                        pet.fusion_remaining_ms,
                        Instant::now(),
                    );
                    responses.push(encode_fusion_item_time(player.gender, remaining));
                }
                responses.push(encode_player_appearance(&self.catalog(), &player));
                responses.push(encode_flag_bag(
                    &self.catalog(),
                    &player,
                    self.client_version(session.id),
                ));
                let now_ms = unix_time_millis();
                responses.push(encode_auto_training_status(
                    player.item_time.auto_training_active(now_ms),
                ));
                responses.extend(encode_supported_item_times(&player, now_ms));
                responses.extend(self.apply_offline_practice_reward_on_login(session, now_ms));
                Self::append_mabu_egg_status(&player, &mut responses);
                logging::event(
                    Level::Info,
                    "world",
                    "client_ready_completed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("map_id", player.map_id.to_string()),
                        ("zone_id", player.zone_id.to_string()),
                        (
                            "position",
                            format!("{},{}", player.position.x, player.position.y),
                        ),
                        ("response_packets", responses.len().to_string()),
                    ],
                );
                responses
            }
            other => return Err(other),
        };
        Ok(responses)
    }

    fn handle_interaction_request(
        &self,
        session: SessionContext,
        request: ClientRequest,
    ) -> Result<Vec<Message>, ClientRequest> {
        match request {
            ClientRequest::ReturnHome => Ok(self.handle_return_home(session)),
            ClientRequest::CompleteTransport => Ok(self.handle_complete_transport(session)),
            ClientRequest::OpenIntrinsicMenu => Ok(self.handle_open_intrinsic_menu(session)),
            ClientRequest::OpenCombatFlagMenu => Ok(self.handle_open_combat_flag_menu(session)),
            ClientRequest::ChooseCombatFlag { flag } => {
                Ok(self.handle_choose_combat_flag(session, flag))
            }
            ClientRequest::ClanList { search } => Ok(self.handle_clan_list(session, &search)),
            ClientRequest::CreateClanFlags => Ok(vec![nro_services::encode_create_clan_flags(
                &self.catalog(),
            )]),
            ClientRequest::IconFlagChoose { flag_id } => Ok(self.handle_icon_flag_choose(flag_id)),
            ClientRequest::IconEffectFlag { flag_id } => Ok(self.handle_icon_effect_flag(flag_id)),
            ClientRequest::CreateClanAccept { img_id, name } => {
                Ok(self.handle_create_clan(session, img_id, &name))
            }
            ClientRequest::ClanMemberList { clan_id } => {
                Ok(self.handle_clan_member_list(session, clan_id))
            }
            ClientRequest::MyClan => Ok(self.handle_my_clan(session)),
            ClientRequest::ClanChat { text } => Ok(self.handle_clan_chat(session, &text)),
            ClientRequest::ClanJoinDecision { message_id, action } => {
                Ok(self.handle_clan_join_decision(session, message_id, action))
            }
            ClientRequest::ClanAskForJoin { clan_id } => {
                Ok(self.handle_clan_ask_for_join(session, clan_id))
            }
            ClientRequest::ClanInvitePlayer { player_id } => {
                Ok(self.handle_clan_invite_player(session, player_id))
            }
            ClientRequest::ClanAcceptInvite { clan_id } => {
                Ok(self.handle_clan_accept_invite(session, clan_id))
            }
            ClientRequest::LeaveClan => Ok(self.handle_open_leave_clan_confirmation(session)),
            ClientRequest::PlayerMenu { player_id } => {
                Ok(self.handle_player_menu(session, player_id))
            }
            ClientRequest::Friend(request) => Ok(self.handle_friend_request(session, request)),
            ClientRequest::Enemy(request) => Ok(self.handle_enemy_request(session, request)),
            ClientRequest::Trade(request) => Ok(self.handle_trade_request(session, request)),
            ClientRequest::ClanAskForPea => Ok(self.handle_clan_ask_for_pea(session)),
            ClientRequest::ClanDonate { message_id } => {
                Ok(self.handle_clan_donate(session, message_id))
            }
            ClientRequest::PlayerSubMenu { .. } => {
                Ok(Self::notice("Thao tác này hiện chưa được hỗ trợ"))
            }
            ClientRequest::ConsignmentList {
                slot,
                money_type,
                price,
                quantity,
            } => Ok(self.handle_consignment_list(session, slot, money_type, price, quantity)),
            ClientRequest::ConsignmentClaim { action, listing_id } => {
                Ok(self.handle_consignment_claim(session, action, listing_id))
            }
            ClientRequest::ConsignmentBuy { listing_id } => {
                Ok(self.handle_consignment_buy(session, listing_id))
            }
            ClientRequest::ConsignmentPage { tab, page } => {
                Ok(self.handle_consignment_page(session, tab, page))
            }
            ClientRequest::ConsignmentBump { listing_id } => {
                Ok(self.handle_consignment_bump(session, listing_id))
            }
            ClientRequest::OpenNpcMenu { npc_id } => Ok(self.handle_open_npc_menu(session, npc_id)),
            ClientRequest::ConfirmNpcMenu { npc_id, selection } => {
                Ok(self.handle_confirm_npc_menu(session, npc_id, selection))
            }
            ClientRequest::Combine {
                action,
                item_indices,
            } => Ok(self.handle_combine_request(session, action, &item_indices)),
            ClientRequest::AutoCrystalCombine { target_stars, items } => {
                Ok(self.handle_auto_crystal_combine(session, target_stars, &items))
            }
            ClientRequest::MagicTree { action } => {
                Ok(self.handle_magic_tree_request(session, action))
            }
            ClientRequest::BuyShopItem {
                purchase_type,
                template_id,
            } => Ok(self.handle_buy_shop_item(session, purchase_type, template_id)),
            ClientRequest::SellItem {
                action,
                container,
                slot,
            } => Ok(self.handle_sell_item(session, action, container, slot)),
            other => Err(other),
        }
    }

    fn handle_client_profile(
        &self,
        session: SessionContext,
        profile: ClientProfile,
    ) -> Vec<Message> {
        logging::event(
            Level::Info,
            "protocol",
            "client_profile",
            &[
                ("session_id", session.id.to_string()),
                ("platform", profile.platform.clone()),
                ("zoom", profile.zoom_level.to_string()),
            ],
        );
        if let Some(sender) = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session.id)
        {
            sender.set_wide_stats(profile.supports_wide_stats());
            sender.set_wide_economy(profile.supports_wide_economy());
            sender.set_extended_item_options(profile.supports_extended_item_options());
        }
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .insert(session.id, profile);
        encode_server_list(
            &self.server_name,
            self.advertised_addr.host(),
            self.advertised_addr.port(),
        )
        .map_or_else(
            |error| Self::protocol_failure(session, "server_list", &error),
            |response| vec![response],
        )
    }

    fn handle_dynamic_asset_request(
        &self,
        session: SessionContext,
        request: ClientRequest,
    ) -> Result<Vec<Message>, ClientRequest> {
        let operation = match &request {
            ClientRequest::ResourceSize => "resource_size",
            ClientRequest::ResourceData => "resource_data",
            ClientRequest::IconTemplate { .. } => "icon_template",
            ClientRequest::ImageByName { .. } => "image_by_name",
            ClientRequest::EffectTemplate { .. } => "effect_template",
            ClientRequest::ItemBackgroundTemplate { .. } => "item_background_template",
            _ => return Err(request),
        };
        if !self
            .asset_requests
            .lock()
            .expect("asset request limiter poisoned")
            .allow(
                session.peer_addr.ip(),
                Instant::now(),
                ASSET_REQUESTS_PER_IP,
                ASSET_REQUEST_WINDOW,
            )
        {
            // Debug level avoids turning a request flood into a log flood. Operators can
            // enable it while diagnosing a client that repeatedly exceeds the generous cap.
            if logging::enabled(Level::Debug) {
                logging::event(
                    Level::Debug,
                    "assets",
                    "asset_request_rate_limited",
                    &[
                        ("session_id", session.id.to_string()),
                        ("peer", session.peer_addr.ip().to_string()),
                        ("operation", operation.to_owned()),
                    ],
                );
            }
            return Ok(Vec::new());
        }

        let responses = match request {
            ClientRequest::ResourceSize => {
                let zoom = self.client_zoom(session.id);
                self.cached_asset(AssetCacheKey::ResourceSize(zoom), || {
                    encode_resource_size(&self.data_directory, zoom).map(|message| vec![message])
                })
                .unwrap_or_else(|error| Self::protocol_failure(session, "resource_size", &error))
            }
            ClientRequest::ResourceData => self.handle_resource_data(session),
            ClientRequest::IconTemplate { id } => {
                if self.client_hd_icons(session.id) {
                    self.cached_asset(AssetCacheKey::HdIcon(id), || {
                        encode_icon_template_hd(&self.data_directory, id)
                            .map(|message| vec![message])
                    })
                } else {
                    let zoom = self.client_zoom(session.id);
                    self.cached_asset(AssetCacheKey::Icon(zoom, id), || {
                        encode_icon_template(&self.data_directory, zoom, id)
                            .map(|message| vec![message])
                    })
                }
                .unwrap_or_else(|error| Self::protocol_failure(session, "icon_template", &error))
            }
            ClientRequest::ImageByName { name } => {
                let frame_count = self
                    .catalog()
                    .image_frame_counts
                    .get(&name)
                    .copied()
                    .unwrap_or_default();
                if self.client_hd_icons(session.id) {
                    self.cached_asset(AssetCacheKey::HdImage(name.clone()), || {
                        encode_image_by_name_hd(&self.data_directory, &name, frame_count)
                            .map(|message| vec![message])
                    })
                } else {
                    let zoom = self.client_zoom(session.id);
                    self.cached_asset(AssetCacheKey::Image(zoom, name.clone()), || {
                        encode_image_by_name(&self.data_directory, zoom, &name, frame_count)
                            .map(|message| vec![message])
                    })
                }
                .unwrap_or_else(|error| Self::protocol_failure(session, "image_by_name", &error))
            }
            ClientRequest::EffectTemplate { id } => {
                if id < 0 {
                    if logging::enabled(Level::Debug) {
                        logging::event(
                            Level::Debug,
                            "assets",
                            "effect_template_invalid",
                            &[
                                ("session_id", session.id.to_string()),
                                ("effect_id", id.to_string()),
                            ],
                        );
                    }
                    return Ok(Vec::new());
                }
                let zoom = self.client_zoom(session.id);
                let client_version = self.client_version(session.id);
                let wire_variant = EffectWireVariant::from_client_version(client_version);
                self.cached_asset(AssetCacheKey::Effect(zoom, id, wire_variant), || {
                    match encode_effect_template(
                        &self.data_directory,
                        zoom,
                        id,
                        id,
                        wire_variant.representative_version(),
                    ) {
                        Ok(message) => Ok(vec![message]),
                        Err(ServiceError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                            logging::event(
                                Level::Warn,
                                "assets",
                                "effect_template_missing",
                                &[
                                    ("session_id", session.id.to_string()),
                                    ("effect_id", id.to_string()),
                                    ("zoom", zoom.to_string()),
                                    ("client_version", client_version.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                            // Java leaves a missing decorative effect unanswered. Cache the
                            // empty result so a bad asset cannot spam logs or interrupt play.
                            Ok(Vec::new())
                        }
                        Err(error) => Err(error),
                    }
                })
                .unwrap_or_else(|error| Self::protocol_failure(session, "effect_template", &error))
            }
            ClientRequest::ItemBackgroundTemplate { id } => {
                let zoom = self.client_zoom(session.id);
                self.cached_asset(AssetCacheKey::ItemBackground(zoom, id), || {
                    encode_item_background_template(&self.data_directory, zoom, id)
                        .map(|message| vec![message])
                })
                .unwrap_or_else(|error| {
                    Self::protocol_failure(session, "item_background_template", &error)
                })
            }
            _ => return Err(request),
        };
        Ok(responses)
    }

    fn handle_resource_data(&self, session: SessionContext) -> Vec<Message> {
        let limiter = Arc::clone(&self.resource_downloads);
        let decision = limiter
            .lock()
            .expect("resource download limiter poisoned")
            .begin(session, Instant::now());
        if decision == ResourceDownloadDecision::AlreadyInFlight {
            return Vec::new();
        }
        if decision == ResourceDownloadDecision::Limited {
            logging::event(
                Level::Warn,
                "network",
                "resource_download_rate_limited",
                &[
                    ("session_id", session.id.to_string()),
                    ("peer", session.peer_addr.ip().to_string()),
                ],
            );
            return vec![encode_resource_data_retry()];
        }
        let zoom = self.client_zoom(session.id);
        let Some(sender) = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session.id)
            .cloned()
        else {
            limiter
                .lock()
                .expect("resource download limiter poisoned")
                .finish(session.id);
            return vec![encode_resource_data_retry()];
        };
        let data_directory = self.data_directory.clone();
        let resource_version = self.game_versions.resource_version;
        let stream_limiter = Arc::clone(&limiter);
        match thread::Builder::new()
            .name(format!("nro-resource-{}", session.id))
            .spawn(move || {
                let result =
                    stream_resource_data_with(&data_directory, zoom, resource_version, |message| {
                        sender
                            .send_wait(message)
                            .map_err(|_| ServiceError::InvalidState("resource client disconnected"))
                    });
                if let Err(error) = result {
                    let _ = sender.send_wait(encode_resource_data_retry());
                    logging::event(
                        Level::Warn,
                        "network",
                        "resource_download_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                }
                stream_limiter
                    .lock()
                    .expect("resource download limiter poisoned")
                    .finish(session.id);
            }) {
            Ok(_) => Vec::new(),
            Err(error) => {
                limiter
                    .lock()
                    .expect("resource download limiter poisoned")
                    .finish(session.id);
                logging::event(
                    Level::Warn,
                    "network",
                    "resource_stream_spawn_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                vec![encode_resource_data_retry()]
            }
        }
    }

    fn cached_asset(
        &self,
        key: AssetCacheKey,
        load: impl FnOnce() -> Result<Vec<Message>, ServiceError>,
    ) -> Result<Vec<Message>, ServiceError> {
        {
            let mut cache = self
                .asset_packets
                .lock()
                .expect("asset packet cache poisoned");
            if let Some(messages) = cache.get(&key) {
                return Ok(messages);
            }
        }
        // Perform disk I/O and encoding outside the global asset cache lock so
        // concurrent players hitting cached or different assets never stall.
        let messages = load()?;
        let mut cache = self
            .asset_packets
            .lock()
            .expect("asset packet cache poisoned");
        cache.insert(key, messages.clone());
        Ok(messages)
    }

    fn active_player_id(&self, session_id: u64) -> Option<PlayerId> {
        match self
            .sessions
            .lock()
            .expect("session state poisoned")
            .get(&session_id)
        {
            Some(SessionState::Active(player)) => Some(player.id),
            _ => None,
        }
    }

    fn has_active_player(&self, session_id: u64) -> bool {
        matches!(
            self.sessions
                .lock()
                .expect("session state poisoned")
                .get(&session_id),
            Some(SessionState::Active(_))
        )
    }

    #[allow(clippy::needless_pass_by_value)]
    fn handle_revive(&self, session: SessionContext) -> Vec<Message> {
        let Some((player_id, hp, map_id, gold, gems)) =
            self.with_active_player(session.id, |p| (p.id, p.hp, p.map_id, p.gold, p.gems))
        else {
            return Self::notice("Bạn cần đăng nhập trước khi hồi sinh");
        };
        if hp > 0 {
            return Vec::new();
        }
        let payment = match revive_payment(map_id) {
            RevivePayment::Forbidden => {
                return Self::notice("Không thể hồi sinh tại bản đồ này");
            }
            RevivePayment::Gem if gems < 1 => {
                return Self::notice("Bạn cần ít nhất 1 ngọc để hồi sinh tại đây");
            }
            RevivePayment::Gold if gold < BLACK_BALL_REVIVE_GOLD => {
                return Self::notice("Bạn cần 20.000.000 vàng để hồi sinh tại bản đồ này");
            }
            payment => payment,
        };
        match self.world.execute(WorldCommand::RevivePlayer { player_id }) {
            Ok(response) => {
                self.dispatch_world_updates(response.updates);
                let client_version = self.client_version(session.id);
                let currency_msg = {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
                        match payment {
                            RevivePayment::Gem => active.gems = active.gems.saturating_sub(1),
                            RevivePayment::Gold => {
                                active.gold = active.gold.saturating_sub(BLACK_BALL_REVIVE_GOLD);
                            }
                            RevivePayment::Forbidden => {
                                unreachable!("forbidden revive returned early")
                            }
                        }
                        Some(encode_currency(active, client_version))
                    } else {
                        None
                    }
                };
                currency_msg.map_or_else(Vec::new, |curr| vec![Message::new(-16, Vec::new()), curr])
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "combat",
                    "revive_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Hiện tại bạn chưa thể hồi sinh")
            }
        }
    }

    fn handle_select_skill(&self, session: SessionContext, template_id: i16) {
        if let Some(context) = self.capture_combat_context(session.id) {
            self.select_skill_for_context(session, &context, SkillTemplateId(template_id));
        }
    }

    fn select_skill_for_context(
        &self,
        session: SessionContext,
        context: &combat::CapturedCombatContext,
        template_id: SkillTemplateId,
    ) -> bool {
        let owner =
            SessionPlayerOwner::from_authorization(context.authorization.source_authorization());
        if owner.session_id != session.id
            || self
                .sessions
                .lock()
                .expect("session state poisoned")
                .current_owner_for_session(session.id)
                .as_ref()
                != Some(&owner)
        {
            return false;
        }
        let player_id = owner.player_id;
        let Some(action) = context.authorization.authorize(WorldCommand::SelectSkill {
            player_id,
            template_id,
        }) else {
            return false;
        };
        match self
            .world
            .execute(WorldCommand::PlayerCombatAction { action })
        {
            Ok(_) => {
                let mut sessions = self.sessions.lock().expect("session state poisoned");
                if sessions.current_owner_for_session(session.id).as_ref() != Some(&owner) {
                    return false;
                }
                let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                    return false;
                };
                nro_world::PlayerPublicationAuthorization::publish_if_current(
                    std::slice::from_ref(context.authorization.source_authorization()),
                    || {
                        player.selected_skill = Some(template_id);
                    },
                )
                .is_some()
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "combat",
                    "select_skill_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("skill_id", template_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                false
            }
        }
    }

    fn handle_skill_shortcuts(&self, session: SessionContext, values: [i8; 10]) -> Vec<Message> {
        let player = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi đổi phím tắt kỹ năng");
            };
            player.skill_shortcuts = values;
            player.as_ref().clone()
        };
        encode_skill_shortcuts(&player)
            .unwrap_or_else(|error| Self::protocol_failure(session, "skill_shortcuts", &error))
    }

    fn handle_increase_point(
        &self,
        session: SessionContext,
        stat_type: i8,
        point: i16,
    ) -> Vec<Message> {
        let (player, task_update) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi cộng chỉ số");
            };
            let outcome = match increase_player_point(
                &self.catalog(),
                player,
                stat_type,
                point,
                unix_time_millis(),
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            (player.as_ref().clone(), outcome.task_update)
        };
        if let Err(error) = self.world.execute(WorldCommand::UpdateCombat {
            player_id: player.id,
            combat: Self::combat_stats(&player),
        }) {
            logging::event(
                Level::Warn,
                "world",
                "stat_upgrade_update_failed",
                &[
                    ("player_id", player.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        let mut responses = self.task_progress_messages(
            session,
            &player,
            task_update,
            "use_potential_task_progress",
        );
        responses.push(encode_player_stats(&player));
        responses
    }

    fn handle_upgrade_skill(
        &self,
        session: SessionContext,
        skill_slot: i8,
        quoted_cost: i16,
    ) -> Vec<Message> {
        let Ok(skill_slot) = usize::try_from(skill_slot) else {
            return Self::notice("Kỹ năng không hợp lệ");
        };
        let client_version = self.client_version(session.id);
        let (player, player_data, candidate, skill) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nâng cấp kỹ năng");
            };
            let mut candidate = active.as_ref().clone();
            let outcome = match upgrade_player_skill_with_gems(
                &self.catalog(),
                &mut candidate,
                skill_slot,
                quoted_cost,
            ) {
                Ok(outcome) => outcome,
                Err(error) => return Self::notice(&error.to_string()),
            };
            let Some(mut skill) = self.active_skill(&candidate, outcome.skill_template_id) else {
                return Self::notice("Dữ liệu kỹ năng nâng cấp không hợp lệ");
            };
            skill.spec.cooldown_ms = outcome.cooldown_ms;
            let player_data = match encode_player_data(&self.catalog(), &candidate, client_version)
            {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "skill_upgrade_player", &error);
                }
            };
            (candidate.clone(), player_data, candidate, skill)
        };
        if let Err(error) = self.world.execute(WorldCommand::LearnSkill {
            player_id: candidate.id,
            skill,
        }) {
            return Self::notice(&error.to_string());
        }
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
                if active.id == candidate.id {
                    **active = candidate;
                }
            }
        }
        vec![encode_currency(&player, client_version), player_data]
    }

    fn handle_upgrade_pet_skill(
        &self,
        session: SessionContext,
        skill_slot: i8,
        quoted_cost: i16,
    ) -> Vec<Message> {
        let Ok(skill_slot) = usize::try_from(skill_slot) else {
            return Self::notice("Kỹ năng đệ tử không hợp lệ");
        };
        let client_version = self.client_version(session.id);
        let (player, pet_information, candidate, world_pet_opt) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Bạn cần đăng nhập trước khi nâng cấp kỹ năng đệ tử");
            };
            let mut candidate = active.as_ref().clone();
            if let Err(error) = upgrade_pet_skill_with_gems(
                &self.catalog(),
                &mut candidate,
                skill_slot,
                quoted_cost,
            ) {
                return Self::notice(&error.to_string());
            }
            let pet_information =
                match encode_pet_information(&self.catalog(), &candidate, client_version) {
                    Ok(messages) => messages,
                    Err(error) => {
                        return Self::protocol_failure(session, "pet_skill_upgrade_info", &error);
                    }
                };
            let world_pet = self.world_pet(&candidate);
            (candidate.clone(), pet_information, candidate, world_pet)
        };
        if let Some(world_pet) = world_pet_opt {
            match self.world.execute(WorldCommand::SyncPet {
                master_id: candidate.id,
                sync: world_pet.sync_state(),
            }) {
                Ok(_) => {}
                Err(WorldError::PetNotFound(_)) => {
                    return Self::notice("Đệ tử hiện chưa có mặt trong trò chơi");
                }
                Err(error) => return Self::notice(&error.to_string()),
            }
        }
        {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
                if active.id == candidate.id {
                    **active = candidate;
                }
            }
        }

        let mut responses = vec![encode_currency(&player, client_version)];
        responses.extend(pet_information);
        responses
    }
}
fn inventory_template_quantity(player: &PlayerSnapshot, template_id: ItemTemplateId) -> i64 {
    player
        .inventory
        .iter()
        .filter(|item| item.template_id == template_id)
        .fold(0_i64, |total, item| total.saturating_add(item.quantity))
}

fn consume_inventory_template(
    player: &mut PlayerSnapshot,
    template_id: ItemTemplateId,
    quantity: i64,
) {
    let mut remaining = quantity.max(0);
    let mut emptied_slots = Vec::new();
    for item in player
        .inventory
        .iter_mut()
        .filter(|item| item.template_id == template_id)
    {
        if remaining == 0 {
            break;
        }
        let consumed = remaining.min(item.quantity);
        item.quantity -= i64::from(consumed);
        remaining -= consumed;
        if item.quantity == 0 {
            emptied_slots.push(usize::from(item.slot));
        }
    }
    player.inventory.retain(|item| item.quantity > 0);
    for slot in emptied_slots {
        if let Some(created_at) = player.inventory_slot_created_at_ms.get_mut(slot) {
            *created_at = 0;
        }
    }
}

fn consume_incremental_option_or_quantity(
    player: &mut PlayerSnapshot,
    template_id: ItemTemplateId,
    option_id: i16,
    required: i32,
) -> Result<(), i32> {
    let available = player
        .inventory
        .iter()
        .filter(|item| item.template_id == template_id)
        .map(|item| {
            item.options
                .iter()
                .find(|option| option.option_id == option_id)
                .map_or(
                    i32::try_from(item.quantity.max(0)).unwrap_or(i32::MAX),
                    |option| {
                        option
                            .param
                            .max(0)
                            .saturating_mul(i32::try_from(item.quantity.max(1)).unwrap_or(i32::MAX))
                    },
                )
        })
        .fold(0_i32, i32::saturating_add);
    if available < required {
        return Err(available);
    }

    let mut remaining_to_deduct = required;
    let mut emptied_slots = Vec::new();
    for item in player
        .inventory
        .iter_mut()
        .filter(|item| item.template_id == template_id)
    {
        if remaining_to_deduct <= 0 {
            break;
        }
        if let Some(option) = item
            .options
            .iter_mut()
            .find(|option| option.option_id == option_id)
        {
            let available_here = option.param.max(0);
            if available_here <= remaining_to_deduct {
                remaining_to_deduct -= available_here;
                item.quantity = 0;
                emptied_slots.push(usize::from(item.slot));
            } else {
                option.param -= remaining_to_deduct;
                remaining_to_deduct = 0;
            }
        } else {
            let consumed =
                remaining_to_deduct.min(i32::try_from(item.quantity).unwrap_or(i32::MAX));
            item.quantity -= i64::from(consumed);
            remaining_to_deduct -= consumed;
            if item.quantity == 0 {
                emptied_slots.push(usize::from(item.slot));
            }
        }
    }
    player.inventory.retain(|item| item.quantity > 0);
    for slot in emptied_slots {
        if let Some(created_at) = player.inventory_slot_created_at_ms.get_mut(slot) {
            *created_at = 0;
        }
    }
    Ok(())
}

fn consume_incremental_option_points(
    player: &mut PlayerSnapshot,
    template_id: ItemTemplateId,
    option_id: i16,
    required: i32,
) -> Result<(), i32> {
    let available = player
        .inventory
        .iter()
        .filter(|item| item.template_id == template_id)
        .filter_map(|item| {
            item.options
                .iter()
                .find(|option| option.option_id == option_id)
                .map(|option| {
                    option
                        .param
                        .max(0)
                        .saturating_mul(i32::try_from(item.quantity.max(1)).unwrap_or(i32::MAX))
                })
        })
        .fold(0_i32, i32::saturating_add);
    if available < required {
        return Err(available);
    }

    let remaining = available.saturating_sub(required);
    let mut retained = false;
    let mut emptied_slots = Vec::new();
    for item in player
        .inventory
        .iter_mut()
        .filter(|item| item.template_id == template_id)
    {
        let Some(option) = item
            .options
            .iter_mut()
            .find(|option| option.option_id == option_id)
        else {
            continue;
        };
        if remaining > 0 && !retained {
            item.quantity = 1;
            option.param = remaining;
            retained = true;
        } else {
            item.quantity = 0;
            emptied_slots.push(usize::from(item.slot));
        }
    }
    player.inventory.retain(|item| item.quantity > 0);
    for slot in emptied_slots {
        if let Some(created_at) = player.inventory_slot_created_at_ms.get_mut(slot) {
            *created_at = 0;
        }
    }
    Ok(())
}

fn add_inventory_item_stack(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    template_id: ItemTemplateId,
    quantity: i64,
    now_ms: u64,
) -> Result<(), &'static str> {
    insert_inventory_reward(catalog, player, template_id, quantity, Vec::new(), now_ms)
}

fn insert_inventory_reward(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    template_id: ItemTemplateId,
    quantity: i64,
    mut options: Vec<ItemOption>,
    now_ms: u64,
) -> Result<(), &'static str> {
    if options.is_empty() {
        options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }
    let item = ItemStack {
        slot: 0,
        template_id,
        quantity: quantity.max(1),
        options,
        created_at_ms: now_ms,
    };
    nro_services::add_item(
        catalog,
        &mut player.inventory,
        player.inventory_capacity,
        &mut player.inventory_slot_created_at_ms,
        item,
    )
    .map_err(|error| match error {
        ItemTransferError::InventoryFull => "Hành trang đã đầy",
        ItemTransferError::BoxFull => "Rương đồ đã đầy",
        _ => "Không thể thêm vật phẩm vào hành trang",
    })
}

fn add_mabu_training_minutes(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    minutes: i32,
    now_ms: u64,
) -> Result<(), &'static str> {
    if minutes <= 0 {
        return Err("Thời lượng phần thưởng Mabư không hợp lệ");
    }
    insert_inventory_reward(
        catalog,
        player,
        ItemTemplateId(521),
        1,
        vec![ItemOption {
            option_id: 1,
            param: minutes,
        }],
        now_ms,
    )
}

pub(crate) fn shenron_wish_label(star: u8, page: u8, selection: usize) -> Option<&'static str> {
    match (star, page) {
        (1, 0) => SHENRON_ONE_STAR_WISHES_FIRST.get(selection).copied(),
        (1, 1) => SHENRON_ONE_STAR_WISHES_SECOND.get(selection).copied(),
        (2, 0) => SHENRON_TWO_STAR_WISHES.get(selection).copied(),
        (3, 0) => SHENRON_THREE_STAR_WISHES.get(selection).copied(),
        (noel::ICE,_)=>noel::wish_page(page).get(selection).copied(),
        (SHENRON_PUMPKIN_STAR, 0) => SHENRON_PUMPKIN_WISHES.get(selection).copied(),
        _ => None,
    }
}

pub(crate) fn upgrade_shenron_glove(equipment: &mut [ItemStack]) -> Result<(), String> {
    let glove = equipment
        .iter_mut()
        .find(|item| item.slot == 2)
        .ok_or_else(|| "Hiện tại chưa đeo găng".to_owned())?;
    let current_level = glove
        .options
        .iter()
        .find(|option| option.option_id == 72)
        .map_or(0, |option| option.param);
    if current_level >= 7 {
        return Err("Găng đã đạt cấp tối đa".to_owned());
    }
    if let Some(level) = glove
        .options
        .iter_mut()
        .find(|option| option.option_id == 72)
    {
        level.param = level.param.saturating_add(1);
    } else {
        glove.options.push(ItemOption {
            option_id: 72,
            param: 1,
        });
    }
    if let Some(attack) = glove
        .options
        .iter_mut()
        .find(|option| option.option_id == 0)
    {
        attack.param = attack
            .param
            .saturating_add(attack.param.saturating_mul(10) / 100);
    }
    Ok(())
}

pub(crate) fn add_shenron_power(player: &mut PlayerSnapshot, amount: i64) {
    player.power = player.power.saturating_add(amount);
    player.potential = player.potential.saturating_add(amount);
}

pub(crate) fn reroll_shenron_pet_skills(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<(), String> {
    let pet = player
        .pet
        .as_mut()
        .ok_or_else(|| "Bạn chưa có đệ tử".to_owned())?;
    if pet.skills.get(1).is_none_or(|skill| skill.point == 0) {
        return Err("Đệ tử phải mở chiêu 2 trước".to_owned());
    }
    let mut seed = now_ms
        ^ u64::from_le_bytes(player.id.0.to_le_bytes()).rotate_left(17)
        ^ u64::try_from(pet.power).unwrap_or_default().rotate_left(31);
    let second_roll = seeded_range_i32(&mut seed, 1, 100);
    let second = if second_roll <= 40 {
        1
    } else if second_roll <= 70 {
        3
    } else {
        5
    };
    if catalog
        .skill_level_any_class(SkillTemplateId(second), 1)
        .is_none()
    {
        return Err("Thiếu dữ liệu chiêu 2 của đệ tử".to_owned());
    }
    pet.skills[1] = LearnedSkill {
        template_id: SkillTemplateId(second),
        point: 1,
        last_used_at_ms: 0,
        current_level: 0,
    };

    if pet.skills.get(2).is_some_and(|skill| skill.point > 0) {
        let third_roll = seeded_range_i32(&mut seed, 1, 100);
        let third = if third_roll <= 30 {
            6
        } else if third_roll <= 60 {
            8
        } else {
            9
        };
        if catalog
            .skill_level_any_class(SkillTemplateId(third), 1)
            .is_none()
        {
            return Err("Thiếu dữ liệu chiêu 3 của đệ tử".to_owned());
        }
        pet.skills[2] = LearnedSkill {
            template_id: SkillTemplateId(third),
            point: 1,
            last_used_at_ms: 0,
            current_level: 0,
        };
    }
    Ok(())
}

pub(crate) fn seeded_range_i32(seed: &mut u64, minimum: i32, maximum: i32) -> i32 {
    *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *seed;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^= value >> 31;
    let span = i64::from(maximum) - i64::from(minimum) + 1;
    minimum + i32::try_from(value % u64::try_from(span).unwrap_or(1)).unwrap_or_default()
}

pub(crate) fn combat_event_zone(event: &WorldEvent) -> Option<ZoneKey> {
    match event {
        WorldEvent::PlayerVitalsChanged { zone, .. }
        | WorldEvent::PlayerSkillPointsChanged { zone, .. }
        | WorldEvent::PlayerHealAnimation { zone, .. }
        | WorldEvent::PlayerHpObserved { zone, .. }
        | WorldEvent::MobDamaged { zone, .. }
        | WorldEvent::MobDamageReflected { zone, .. }
        | WorldEvent::BossDamageReflected { zone, .. }
        | WorldEvent::PetMobDamaged { zone, .. }
        | WorldEvent::PetPlayerDamaged { zone, .. }
        | WorldEvent::PlayerPetDamaged { zone, .. }
        | WorldEvent::BossDamaged { zone, .. }
        | WorldEvent::EggMinionKilledBoss { zone, .. }
        | WorldEvent::PetBossDamaged { zone, .. }
        | WorldEvent::BossPlayerDamaged { zone, .. }
        | WorldEvent::BossPetDamaged { zone, .. }
        | WorldEvent::PlayerDamaged { zone, .. }
        | WorldEvent::PetDamaged { zone, .. }
        | WorldEvent::PlayerRevived { zone, .. }
        | WorldEvent::CharacterAppearanceChanged { zone, .. }
        | WorldEvent::MobBodyChanged { zone, .. }
        | WorldEvent::EffectApplied {
            effect_id: 33,
            zone,
            ..
        }
        | WorldEvent::EffectRemoved {
            effect_id: 33,
            zone,
            ..
        }
        | WorldEvent::PlayerItemTimerChanged { zone, .. }
        | WorldEvent::WhistleStatsChanged { zone, .. }
        | WorldEvent::PetVitalsChanged { zone, .. }
        | WorldEvent::PetPointsRecovered { zone, .. }
        | WorldEvent::PetRevived { zone, .. }
        | WorldEvent::PetRevivalChat { zone, .. }
        | WorldEvent::PetSkillUsed { zone, .. }
        | WorldEvent::PetRechargeStarted { zone, .. }
        | WorldEvent::PetRechargeStopped { zone, .. }
        | WorldEvent::PetRecharged { zone, .. }
        | WorldEvent::PetChat { zone, .. }
        | WorldEvent::ActorChat { zone, .. }
        | WorldEvent::MonkeyPreparing { zone, .. }
        | WorldEvent::MonkeyCastStarted { zone, .. }
        | WorldEvent::MonkeyPreparationFinished { zone, .. }
        | WorldEvent::MonkeyTransformed { zone, .. }
        | WorldEvent::MonkeyReverted { zone, .. }
        | WorldEvent::MonkeyAppearanceObserved { zone, .. }
        | WorldEvent::SatelliteVitalsRestored { zone, .. } => Some(*zone),
        _ => None,
    }
}

pub(crate) fn update_active_session(
    sessions: &mut SessionRegistry,
    player_id: PlayerId,
    update: impl FnOnce(&mut ActivePlayerSession),
) {
    let Some(session_id) = sessions.session_for_player(player_id) else {
        return;
    };
    if let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) {
        update(active);
    }
}

fn update_player(
    sessions: &mut SessionRegistry,
    player_id: PlayerId,
    update: impl FnOnce(&mut PlayerSnapshot),
) {
    let Some(session_id) = sessions.session_for_player(player_id) else {
        return;
    };
    if let Some(SessionState::Active(player)) = sessions.get_mut(&session_id) {
        update(player);
    }
}

pub(crate) fn update_player_hp(
    sessions: &mut SessionRegistry,
    player_id: PlayerId,
    hp: i64,
    combat_version: u64,
    session_id: u64,
) {
    let Some(sid) = sessions.session_for_player(player_id) else {
        return;
    };
    if let Some(SessionState::Active(active)) = sessions.get_mut(&sid) {
        if session_id != 0 && session_id < active.session_id {
            return;
        }
        if combat_version != 0 {
            if combat_version > active.hp_combat_version {
                active.hp_combat_version = combat_version;
                active.player.hp = hp;
                active.dirty_generation = active.dirty_generation.wrapping_add(1);
            }
        } else if combat_version == 0 && active.hp_combat_version == 0 {
            active.player.hp = hp;
            active.dirty_generation = active.dirty_generation.wrapping_add(1);
        }
    }
}

pub(crate) fn update_player_mp(
    sessions: &mut SessionRegistry,
    player_id: PlayerId,
    mp: i64,
    combat_version: u64,
    session_id: u64,
) {
    let Some(sid) = sessions.session_for_player(player_id) else {
        return;
    };
    if let Some(SessionState::Active(active)) = sessions.get_mut(&sid) {
        if session_id != 0 && session_id < active.session_id {
            return;
        }
        if combat_version != 0 {
            if combat_version > active.mp_combat_version {
                active.mp_combat_version = combat_version;
                active.player.mp = mp;
                active.dirty_generation = active.dirty_generation.wrapping_add(1);
            }
        } else if combat_version == 0 && active.mp_combat_version == 0 {
            active.player.mp = mp;
            active.dirty_generation = active.dirty_generation.wrapping_add(1);
        }
    }
}

pub(crate) fn update_player_vitals(
    sessions: &mut SessionRegistry,
    player_id: PlayerId,
    hp: Option<i64>,
    mp: Option<i64>,
    combat_version: u64,
    session_id: u64,
) {
    let Some(sid) = sessions.session_for_player(player_id) else {
        return;
    };
    if let Some(SessionState::Active(active)) = sessions.get_mut(&sid) {
        if session_id != 0 && session_id < active.session_id {
            return;
        }
        if combat_version != 0 {
            let mut changed = false;
            if let Some(new_hp) = hp {
                if combat_version > active.hp_combat_version {
                    active.hp_combat_version = combat_version;
                    active.player.hp = new_hp;
                    changed = true;
                }
            }
            if let Some(new_mp) = mp {
                if combat_version > active.mp_combat_version {
                    active.mp_combat_version = combat_version;
                    active.player.mp = new_mp;
                    changed = true;
                }
            }
            if changed {
                active.dirty_generation = active.dirty_generation.wrapping_add(1);
            }
        } else if combat_version == 0 {
            if active.hp_combat_version == 0 && active.mp_combat_version == 0 {
                if let Some(new_hp) = hp {
                    active.player.hp = new_hp;
                }
                if let Some(new_mp) = mp {
                    active.player.mp = new_mp;
                }
                active.dirty_generation = active.dirty_generation.wrapping_add(1);
            }
        }
    }
}

pub(crate) fn update_pet_hp(
    sessions: &mut SessionRegistry,
    master_id: PlayerId,
    hp: i64,
    combat_version: u64,
) {
    let Some(sid) = sessions.session_for_player(master_id) else {
        return;
    };
    if let Some(SessionState::Active(active)) = sessions.get_mut(&sid) {
        if combat_version != 0 {
            if combat_version > active.pet_combat_version {
                active.pet_combat_version = combat_version;
                if let Some(pet) = active.player.pet.as_mut() {
                    pet.hp = hp;
                    if hp == 0 {
                        pet.mp = 0;
                    }
                }
                active.dirty_generation = active.dirty_generation.wrapping_add(1);
            }
        } else if combat_version == 0 && active.pet_combat_version == 0 {
            if let Some(pet) = active.player.pet.as_mut() {
                pet.hp = hp;
                if hp == 0 {
                    pet.mp = 0;
                }
            }
            active.dirty_generation = active.dirty_generation.wrapping_add(1);
        }
    }
}

fn validate_clan_memberships(clans: &[ClanRecord]) -> Result<(), PersistenceError> {
    let mut clan_ids = HashSet::with_capacity(clans.len());
    let mut memberships = HashMap::new();
    for clan in clans {
        if !clan_ids.insert(clan.id) {
            return Err(PersistenceError::InvalidData(format!(
                "duplicate clan id {}",
                clan.id
            )));
        }
        for member in &clan.members {
            if let Some(existing) = memberships.insert(member.id, clan.id) {
                return Err(PersistenceError::InvalidData(format!(
                    "player {} is listed in both clan {} and clan {}",
                    member.id, existing, clan.id
                )));
            }
        }
    }
    Ok(())
}

fn save_pending_players<R: PlayerRepository>(
    repository: &R,
    pending_saves: &Mutex<HashMap<PlayerId, PendingSaveEntry>>,
    sessions: &Mutex<SessionRegistry>,
    force_all: bool,
) -> AutosaveBatch {
    let now = Instant::now();
    let candidates: Vec<PendingSaveEntry> = {
        let pending = pending_saves
            .lock()
            .expect("pending save registry poisoned");
        pending
            .values()
            .filter(|e| force_all || now >= e.next_retry_at)
            .cloned()
            .collect()
    };
    let mut batch = AutosaveBatch {
        attempted: u64::try_from(candidates.len()).unwrap_or(u64::MAX),
        ..AutosaveBatch::default()
    };
    if candidates.is_empty() {
        return batch;
    }
    let requests: Vec<_> = candidates
        .iter()
        .map(|entry| (&entry.snapshot, entry.snapshot.version))
        .collect();
    let results = repository.save_batch(&requests);
    drop(requests);

    for (entry, result) in candidates.into_iter().zip(results) {
        let snapshot = entry.snapshot;
        match result {
            Ok(next_version) => {
                let mut pending = pending_saves
                    .lock()
                    .expect("pending save registry poisoned");
                if pending
                    .get(&snapshot.id)
                    .is_some_and(|e| e.snapshot.version == snapshot.version)
                {
                    pending.remove(&snapshot.id);
                }
                drop(pending);

                let mut sessions = sessions.lock().expect("session state poisoned");
                if let Some(session_id) = sessions.session_for_player(snapshot.id)
                    && let Some(SessionState::Active(current)) = sessions.get_mut(&session_id)
                {
                    current.record_pending_save(&snapshot, next_version);
                }
                batch.saved = batch.saved.saturating_add(1);
            }
            Err(error) => {
                batch.failed = batch.failed.saturating_add(1);
                let next_attempts = entry.attempts.saturating_add(1);
                let backoff_secs = 2_u64.saturating_pow(next_attempts.min(8)).clamp(2, 300);
                let next_retry = now + Duration::from_secs(backoff_secs);
                {
                    let mut pending = pending_saves
                        .lock()
                        .expect("pending save registry poisoned");
                    if let Some(e) = pending.get_mut(&snapshot.id) {
                        e.attempts = next_attempts;
                        e.next_retry_at = next_retry;
                    }
                }
                logging::event(
                    Level::Error,
                    "persistence",
                    "pending_player_save_failed_with_backoff",
                    &[
                        ("player_id", snapshot.id.to_string()),
                        ("attempts", next_attempts.to_string()),
                        ("backoff_secs", backoff_secs.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }
    batch
}

fn save_active_sessions<R: PlayerRepository>(
    repository: &R,
    sessions: &Mutex<SessionRegistry>,
) -> AutosaveBatch {
    let snapshot_start = Instant::now();
    let session_ids: Vec<_> = {
        let sessions = sessions.lock().expect("session state poisoned");
        sessions
            .iter()
            .filter_map(|(session_id, state)| match state {
                SessionState::Active(player) if player.is_dirty() => Some(*session_id),
                SessionState::Active(_) | SessionState::NeedsCharacter(_) => None,
            })
            .collect()
    };
    let mut snapshots = Vec::with_capacity(session_ids.len());
    let mut snapshot_lock_maximum = Duration::ZERO;
    for chunk in session_ids.chunks(16) {
        let sessions = sessions.lock().expect("session state poisoned");
        let held_at = Instant::now();
        for session_id in chunk {
            if let Some(SessionState::Active(player)) = sessions.get(session_id)
                && player.is_dirty()
            {
                snapshots.push((
                    *session_id,
                    player.as_ref().clone(),
                    player.dirty_generation,
                    SessionPlayerOwner::from_active(player),
                ));
            }
        }
        snapshot_lock_maximum = snapshot_lock_maximum.max(held_at.elapsed());
        drop(sessions);
        std::thread::yield_now();
    }
    let snapshot_duration = snapshot_start.elapsed();
    let mut batch = AutosaveBatch {
        attempted: u64::try_from(snapshots.len()).unwrap_or(u64::MAX),
        snapshot_duration,
        snapshot_lock_maximum,
        ..AutosaveBatch::default()
    };
    if snapshots.is_empty() {
        return batch;
    }
    let requests: Vec<_> = snapshots
        .iter()
        .map(|(_, snapshot, _, _)| (snapshot, snapshot.version))
        .collect();
    let save_start = Instant::now();
    let results = repository.save_batch(&requests);
    batch.save_duration = save_start.elapsed();
    drop(requests);
    for ((session_id, snapshot, saved_dirty_gen, saved_owner), result) in
        snapshots.into_iter().zip(results)
    {
        match result {
            Ok(next_version) => {
                let mut sessions = sessions.lock().expect("session state poisoned");
                if let Some(SessionState::Active(current)) = sessions.get_mut(&session_id)
                    && SessionPlayerOwner::from_active(current) == saved_owner
                {
                    current.record_autosave(&snapshot, saved_dirty_gen, next_version);
                }
                batch.saved = batch.saved.saturating_add(1);
            }
            Err(error) => {
                batch.failed = batch.failed.saturating_add(1);
                logging::event(
                    Level::Error,
                    "persistence",
                    "autosave_player_failed",
                    &[
                        ("session_id", session_id.to_string()),
                        ("player_id", snapshot.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }
    batch
}

pub(crate) fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn basic_attack_skill_template(gender: Gender) -> SkillTemplateId {
    SkillTemplateId(match gender {
        Gender::Earth => 0,
        Gender::Namek => 2,
        Gender::Saiyan => 4,
    })
}

fn cosmetic_companion_id(master_id: PlayerId) -> PlayerId {
    // Keep NewPet ids in Java's dedicated negative-id range and stable across reconnects.
    PlayerId(-310_720_020i64.saturating_sub(master_id.0.saturating_abs()))
}

fn pet_caption_level(catalog: &GameCatalog, power: i64) -> u8 {
    catalog
        .caption_powers
        .iter()
        .rposition(|required| power >= *required)
        .and_then(|level| u8::try_from(level).ok())
        .unwrap_or(0)
}

fn pet_equipment_effects(
    catalog: &GameCatalog,
    pet: &nro_domain::PetSnapshot,
) -> nro_world::PetEquipmentEffects {
    let mut effects = nro_world::PetEquipmentEffects::from_equipment(&pet.equipment);
    effects.flag_bag = pet
        .equipment
        .iter()
        .find(|item| item.slot == 8)
        .and_then(|item| catalog.items.get(&item.template_id))
        .filter(|template| template.item_type == 11 && template.part >= 0)
        .map(|template| template.part);
    effects.mount_id = pet
        .equipment
        .iter()
        .find(|item| item.slot == 9)
        .and_then(|item| catalog.items.get(&item.template_id))
        .and_then(|template| match template.item_type {
            24 => {
                if template.gender < 3 && template.gender != pet.gender {
                    None
                } else {
                    Some(template.id.0)
                }
            }
            23 if template.id.0 < 500 => Some(template.id.0),
            23 if template.part >= 0 => template.part.checked_add(30_000),
            _ => None,
        });
    effects
}

fn pet_appearance_parts(catalog: &GameCatalog, pet: &nro_domain::PetSnapshot) -> (i16, i16, i16) {
    // Admin Disciple Form 1 (type_pet == 11): always displays its signature Broly Chibi form,
    // even when wearing a costume in slot 5 for stats/combos. Toggling transform switches to
    // type_pet == 12 (normal form) where equipped costume / normal armor is shown instead.
    if pet.type_pet == 11 {
        return (2_355, 2_356, 2_357);
    }
    let equipped_template = |slot: u16| {
        pet.equipment
            .iter()
            .find(|item| item.slot == slot)
            .and_then(|item| catalog.items.get(&item.template_id))
    };
    let costume = equipped_template(5);
    let costume_head = costume.map(|t| t.head).filter(|p| *p >= 0);
    let costume_body = costume.map(|t| t.body).filter(|p| *p >= 0);
    let costume_leg = costume.map(|t| t.leg).filter(|p| *p >= 0);

    let fixed = match pet.type_pet {
        1 => Some((297, 298, 299)),
        2 => Some((508, 509, 510)),
        3 => Some((237, 238, 239)),
        4 => Some((550, 880, 881)),
        5 => Some((1_476, 1_477, 1_478)),
        6 => Some((1_479, 1_480, 1_481)),
        7 => Some((1_482, 1_483, 1_484)),
        8 => Some((1_422, 1_423, 1_424)),
        9 => Some((1_485, 1_486, 1_487)),
        10 => Some((1_458, 1_459, 1_460)),
        _ => None,
    };

    let base = fixed.unwrap_or_else(|| {
        let default_low = match pet.gender {
            1 => (288, 289, 290),
            2 => (282, 283, 284),
            _ => (285, 286, 287),
        };
        let default_high = match pet.gender {
            1 => (305, 59, 60),
            2 => (303, 57, 58),
            _ => (304, 57, 58),
        };
        let head = if pet.power < 1_500_000 {
            default_low.0
        } else {
            default_high.0
        };
        let body = equipped_template(0)
            .map(|template| template.part)
            .filter(|part| *part >= 0)
            .unwrap_or(if pet.power < 1_500_000 {
                default_low.1
            } else {
                default_high.1
            });
        let leg = equipped_template(1)
            .map(|template| template.part)
            .filter(|part| *part >= 0)
            .unwrap_or(if pet.power < 1_500_000 {
                default_low.2
            } else {
                default_high.2
            });
        (head, body, leg)
    });

    (
        costume_head.unwrap_or(base.0),
        costume_body.unwrap_or(base.1),
        costume_leg.unwrap_or(base.2),
    )
}

pub(crate) fn pet_status_text(type_pet: i8, status: PetStatus) -> &'static str {
    if type_pet == 4 {
        return match status {
            PetStatus::Follow => "Lũ con người không đủ tư cách để nói chuyện với ta",
            PetStatus::Protect => "Ta sẽ cho ngươi biết sức mạnh của một vị thần là như thế nào !",
            PetStatus::Attack => "Ta sẽ thống trị vũ trụ",
            PetStatus::GoHome => "Không lí nào ta lại run sợ bọn con người sao",
            PetStatus::Htvv => "Lũ các ngươi làm ta thấy đau rồi ấy haha",
            PetStatus::Fusion => "Sức mạnh của ta là không có giới hạn",
        };
    }
    match status {
        PetStatus::Follow => "Ok con theo sư phụ",
        PetStatus::Protect => "Ok con sẽ bảo vệ sư phụ",
        PetStatus::Attack => "Ok sư phụ để con lo cho",
        PetStatus::GoHome => "OK con về, bibi sư phụ",
        PetStatus::Htvv => "Dm sư phụ",
        PetStatus::Fusion => "Sư phụ ơi con lên cấp rồi",
    }
}

fn find_shop_offer(
    shop: &ShopTemplate,
    item_id: nro_domain::ItemTemplateId,
) -> Option<&ShopOfferTemplate> {
    shop.tabs
        .iter()
        .flat_map(|tab| &tab.offers)
        .find(|offer| offer.item_id == item_id)
}

pub(crate) fn find_shop_offer_with_tab(
    shop: &ShopTemplate,
    item_id: ItemTemplateId,
) -> Option<(i16, &ShopOfferTemplate)> {
    shop.tabs.iter().find_map(|tab| {
        tab.offers
            .iter()
            .find(|offer| offer.item_id == item_id)
            .map(|offer| (tab.id, offer))
    })
}

fn apply_live_shop_overrides(
    catalog: &GameCatalog,
    mut shop: ShopTemplate,
    overrides: &[LiveShopOfferOverride],
) -> ShopTemplate {
    for value in overrides {
        for tab in &mut shop.tabs {
            tab.offers.retain(|offer| offer.item_id != value.item_id);
        }
        if value.removed {
            continue;
        }
        let Some(tab) = shop.tabs.iter_mut().find(|tab| tab.id == value.tab_id) else {
            continue;
        };
        tab.offers.push(shop_offer_from_override(value));
    }
    santa_shop::filter_shop(catalog, shop)
}

fn shop_offer_from_override(value: &LiveShopOfferOverride) -> ShopOfferTemplate {
    ShopOfferTemplate {
        item_id: value.item_id,
        icon_item_id: value.icon_item_id,
        currency_type: value.currency_type,
        cost: value.cost,
        is_new: value.is_new,
        is_sell: value.is_sell,
        options: value
            .options
            .iter()
            .map(|option| ShopItemOption {
                option_id: option.option_id,
                param: option.param,
            })
            .collect(),
    }
}

fn resolve_shop_for_player(
    shop: &ShopTemplate,
    player: &PlayerSnapshot,
    now_ms: u64,
) -> ShopTemplate {
    let mut resolved = shop.clone();
    if shop.tag_name == "URON" {
        let allowed_bean = uron_magic_bean_offer(player.magic_tree.level);
        for tab in &mut resolved.tabs {
            tab.offers.retain(|offer| {
                !is_uron_magic_bean_offer(offer.item_id.0) || allowed_bean == Some(offer.item_id.0)
            });
        }
    }
    for offer in resolved.tabs.iter_mut().flat_map(|tab| &mut tab.offers) {
        offer.cost = effective_shop_offer_cost(player, offer);
        if charm_shop_minutes(&shop.tag_name).is_some()
            && let Some(deadline) = player.charms.deadline(offer.item_id)
        {
            let minutes = deadline.wrapping_sub(i64::from_ne_bytes(now_ms.to_ne_bytes())) / 60_000;
            if minutes > 0 {
                offer.options.clear();
                let bytes = minutes.to_le_bytes();
                let display_minutes = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                let (option_id, param) = if minutes >= 1_440 {
                    (63, display_minutes / 1_440)
                } else if minutes >= 60 {
                    (64, display_minutes / 60)
                } else {
                    (65, display_minutes)
                };
                offer
                    .options
                    .push(nro_data::ShopItemOption { option_id, param });
            }
        }
    }

    resolved
}

fn shop_offer_is_available_for_player(
    shop: &ShopTemplate,
    player: &PlayerSnapshot,
    item_id: nro_domain::ItemTemplateId,
) -> bool {
    shop.tag_name != "URON"
        || !is_uron_magic_bean_offer(item_id.0)
        || uron_magic_bean_offer(player.magic_tree.level) == Some(item_id.0)
}

pub(crate) fn shop_uses_unmigrated_purchase_state(tag_name: &str) -> bool {
    matches!(tag_name, "BILL" | "SHOP_VND" | "SHOP_NHS" | "DIEM_DANH")
}

fn effective_shop_offer_cost(player: &PlayerSnapshot, offer: &ShopOfferTemplate) -> i64 {
    if offer.item_id.0 != 1627 {
        return offer.cost;
    }
    if player.inventory_capacity < 35 {
        1
    } else {
        i64::try_from(player.inventory_capacity - 35 + 1)
            .unwrap_or(i64::MAX)
            .saturating_mul(2)
    }
}

fn shop_delivery(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    shop: &ShopTemplate,
    offer: &ShopOfferTemplate,
    now_ms: u64,
) -> Result<ShopDelivery, String> {
    if shop.tag_name == "SANTA_HEAD" {
        let template = catalog
            .items
            .get(&offer.item_id)
            .ok_or_else(|| "Không tìm thấy dữ liệu kiểu tóc".to_owned())?;
        if template.item_type != 5 || template.head < 0 {
            return Err("Dữ liệu kiểu tóc không hợp lệ".to_owned());
        }
        return Ok(ShopDelivery::HairStyle {
            head: template.head,
        });
    }
    if let Some(minutes) = charm_shop_minutes(&shop.tag_name) {
        let template = catalog
            .items
            .get(&offer.item_id)
            .ok_or_else(|| "Không tìm thấy dữ liệu bùa".to_owned())?;
        if template.item_type != 13 || player.charms.deadline(offer.item_id).is_none() {
            return Ok(ShopDelivery::Charm {
                template_id: offer.item_id,
                minutes,
            });
        }
        return Ok(ShopDelivery::Charm {
            template_id: offer.item_id,
            minutes,
        });
    }
    match offer.item_id.0 {
        517 => return Ok(ShopDelivery::ExpandBag { max_capacity: 100 }),
        518 => return Ok(ShopDelivery::ExpandBox { max_capacity: 100 }),
        1627 => return Ok(ShopDelivery::ExpandBag { max_capacity: 150 }),
        _ => {}
    }

    let mut template_id = offer.item_id;
    let mut quantity = 1;
    let mut options: Vec<_> = offer
        .options
        .iter()
        .map(|option| ItemOption {
            option_id: option.option_id,
            param: option.param,
        })
        .collect();
    if let Some(bean_template_id) = shop_magic_bean_template(offer.item_id.0) {
        template_id = nro_domain::ItemTemplateId(bean_template_id);
        quantity = 30;
        let level_index = usize::from(player.magic_tree.level.saturating_sub(1));
        let param = SHOP_MAGIC_BEAN_PARAMS
            .get(level_index)
            .copied()
            .ok_or_else(|| "Cấp cây đậu thần không hợp lệ".to_owned())?;
        options = vec![ItemOption {
            option_id: if player.magic_tree.level > 2 { 2 } else { 48 },
            param,
        }];
    } else if matches!(offer.item_id.0, 1523 | 1524) {
        template_id = nro_domain::ItemTemplateId(521);
    } else if options.is_empty() {
        options.push(ItemOption {
            option_id: 73,
            param: 0,
        });
    }

    let template = catalog
        .items
        .get(&template_id)
        .ok_or_else(|| "Không tìm thấy dữ liệu vật phẩm được nhận".to_owned())?;
    Ok(ShopDelivery::Item {
        item: InventoryItem {
            template_id,
            quantity,
            options,
            created_at_ms: now_ms,
        },
        stackable: template.is_up_to_up,
    })
}

fn apply_shop_delivery(
    player: &mut PlayerSnapshot,
    delivery: ShopDelivery,
    now_ms: u64,
) -> Result<bool, String> {
    match delivery {
        ShopDelivery::Item { item, stackable } => {
            let max_stack = nro_domain::item_stack_limit(item.template_id);
            EconomyService::deliver_item(player, item, stackable, max_stack)
                .map_err(|error| error.to_string())?;
            Ok(false)
        }
        ShopDelivery::ExpandBag { max_capacity } => {
            if player.inventory_capacity >= max_capacity {
                return Err("Hành trang đã đạt số ô tối đa".to_owned());
            }
            player.inventory_capacity += 1;
            player.inventory_slot_created_at_ms.push(now_ms);
            Ok(true)
        }
        ShopDelivery::ExpandBox { max_capacity } => {
            if player.box_capacity >= max_capacity {
                return Err("Rương đồ đã đạt số ô tối đa".to_owned());
            }
            player.box_capacity += 1;
            player.box_slot_created_at_ms.push(now_ms);
            Ok(true)
        }
        ShopDelivery::Charm {
            template_id,
            minutes,
        } => {
            player
                .charms
                .add_minutes(template_id, minutes, now_ms)
                .map_err(|error| error.to_string())?;
            Ok(true)
        }
        ShopDelivery::HairStyle { head } => {
            player.head = head;
            Ok(false)
        }
    }
}

const fn charm_shop_minutes(tag_name: &str) -> Option<u64> {
    match tag_name.as_bytes() {
        b"BUA_1H" => Some(60),
        b"BUA_8H" => Some(60 * 8),
        b"BUA_1M" => Some(60 * 24 * 30),
        _ => None,
    }
}

fn shop_magic_bean_template(shop_template_id: i16) -> Option<i16> {
    SHOP_MAGIC_BEAN_TEMPLATES
        .iter()
        .find_map(|(source, target)| (*source == shop_template_id).then_some(*target))
}

fn is_uron_magic_bean_offer(template_id: i16) -> bool {
    URON_MAGIC_BEAN_OFFERS.contains(&template_id)
}

fn uron_magic_bean_offer(tree_level: u8) -> Option<i16> {
    let index = usize::from(tree_level.checked_sub(1)?);
    URON_MAGIC_BEAN_OFFERS.get(index).copied()
}

fn debit_shop_payment(
    player: &mut PlayerSnapshot,
    shop: &ShopTemplate,
    offer: &ShopOfferTemplate,
    cost: i64,
) -> Result<(), String> {
    if shop.tag_name == "NOEL_POINTS" {
        let price = u32::try_from(cost)
            .map_err(|_| "Giá điểm săn boss Noel không hợp lệ".to_owned())?;
        let next_points = player
            .item_time
            .noel
            .boss_points
            .checked_sub(price)
            .ok_or_else(|| "Chưa đủ điểm săn boss Noel.".to_owned())?;
        player.item_time.noel.boss_points = next_points;
        return Ok(());
    }
    match shop.shop_type {
        0 => {
            let currency = shop_currency(offer.currency_type)
                .ok_or_else(|| "Loại tiền thanh toán này hiện chưa được hỗ trợ".to_owned())?;
            EconomyService::debit_currency(player, currency, cost)
                .map_err(|error| error.to_string())
        }
        3 => match offer.icon_item_id.0 {
            76 | 188 | 189 | 190 => EconomyService::debit_currency(player, Currency::Gold, cost)
                .map_err(|error| error.to_string()),
            77 => EconomyService::debit_currency(player, Currency::Gems, cost)
                .map_err(|error| error.to_string()),
            861 => EconomyService::debit_currency(player, Currency::Ruby, cost)
                .map_err(|error| error.to_string()),
            0 => {
                if let Some(currency) = shop_currency(offer.currency_type) {
                    EconomyService::debit_currency(player, currency, cost)
                        .map_err(|error| error.to_string())
                } else {
                    Err("Phương thức thanh toán đặc biệt này hiện không khả dụng".to_owned())
                }
            }
            _ => {
                let quantity = i64::try_from(cost)
                    .map_err(|_| "Giá trong cửa hàng đặc biệt này không hợp lệ".to_owned())?;
                EconomyService::debit_item(player, offer.icon_item_id, quantity)
                    .map_err(|error| error.to_string())
            }
        },
        _ => Err("Loại cửa hàng này hiện chưa được hỗ trợ".to_owned()),
    }
}

pub(crate) const fn shop_currency(currency_type: i8) -> Option<Currency> {
    match currency_type {
        0 => Some(Currency::Gold),
        1 => Some(Currency::Gems),
        3 => Some(Currency::Ruby),
        4 => Some(Currency::Coupon),
        _ => None,
    }
}

pub(crate) fn is_mabu_egg_home_map(player: &PlayerSnapshot) -> bool {
    player.map_id.0 == 21 + i16::from(gender_code(player.gender))
}

fn mabu_egg_remaining_seconds(egg: MabuEggState, now_ms: u64) -> u64 {
    egg.created_at_ms
        .saturating_add(egg.incubation_ms)
        .saturating_sub(now_ms)
        / 1_000
}

pub(crate) fn format_java_money(value: i64) -> String {
    for (unit, label) in [(1_000_000_000, "Tỷ"), (1_000_000, "Tr"), (1_000, "k")] {
        if value >= unit && value % unit == 0 {
            return format!("{} {label}", value / unit);
        }
    }
    value.to_string()
}

fn admin_reward_delivery_marker(reward_id: &str) -> u64 {
    // Real Unix millisecond timestamps will not reach bit 62. Reserving it gives queued
    // admin items a stable inventory marker so a restart in the save-before-ack window can
    // recognize the already persisted item instead of granting it twice, while remaining in
    // the signed 64-bit range used by legacy/Mongo representations.
    (reward_id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
        & ((1_u64 << 62) - 1))
        | (1_u64 << 62)
}

fn admin_reward_receipt(reward_id: &str) -> String {
    let (left, right) = reward_id.bytes().fold(
        (0xcbf2_9ce4_8422_2325_u64, 0x8422_2325_cbf2_9ce4_u64),
        |(left, right), byte| {
            (
                (left ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3),
                (right ^ u64::from(byte)).wrapping_mul(0x9e37_79b1_85eb_ca87),
            )
        },
    );
    format!("{ADMIN_REWARD_RECEIPT_PREFIX}{left:016X}{right:016X}")
}

pub(crate) fn apply_pending_admin_reward(
    player: &mut PlayerSnapshot,
    reward: &StoredAdminReward,
    delivery_marker: u64,
    stackable: bool,
) -> Result<AdminPlayerChanges, String> {
    let receipt = admin_reward_receipt(&reward.id);
    if player.used_gift_codes.iter().any(|code| code == &receipt) {
        return Ok(AdminPlayerChanges::default());
    }
    let legacy_marker_found = player.inventory.iter().any(|item| {
        item.created_at_ms == delivery_marker
            && item.template_id == reward.template_id
            && item.options == reward.options
    });
    if reward.template_id.0 == 861 {
        let next_ruby = player
            .ruby
            .checked_add(i64::from(reward.quantity))
            .ok_or_else(|| "Hồng ngọc vượt giới hạn".to_owned())?;
        if next_ruby > nro_domain::MAX_GAME_VALUE || reward.quantity <= 0 {
            return Err("Hồng ngọc vượt giới hạn".to_owned());
        }
        player.ruby = next_ruby;
    } else if !legacy_marker_found {
        let max_stack = nro_domain::item_stack_limit(reward.template_id);
        let mut opts = reward.options.clone();
        if opts.is_empty() {
            opts.push(ItemOption {
                option_id: 73,
                param: 0,
            });
        }
        EconomyService::deliver_item(
            player,
            InventoryItem {
                template_id: reward.template_id,
                quantity: reward.quantity,
                options: opts,
                created_at_ms: delivery_marker,
            },
            stackable,
            max_stack,
        )
        .map_err(|error| error.to_string())?;
    }
    player.used_gift_codes.push(receipt);
    let mut admin_receipts = player
        .used_gift_codes
        .iter()
        .filter(|code| {
            code.starts_with(ADMIN_REWARD_RECEIPT_PREFIX)
                && code.len() == ADMIN_REWARD_RECEIPT_LENGTH
        })
        .count();
    while admin_receipts > MAX_ADMIN_REWARD_RECEIPTS {
        let Some(index) = player.used_gift_codes.iter().position(|code| {
            code.starts_with(ADMIN_REWARD_RECEIPT_PREFIX)
                && code.len() == ADMIN_REWARD_RECEIPT_LENGTH
        }) else {
            break;
        };
        player.used_gift_codes.remove(index);
        admin_receipts = admin_receipts.saturating_sub(1);
    }
    Ok(AdminPlayerChanges {
        bag: reward.template_id.0 != 861 && !legacy_marker_found,
        currency: reward.template_id.0 == 861,
        ..AdminPlayerChanges::default()
    })
}

impl SessionHandler for RuntimeHandler {
    fn connected(&self, session: SessionContext) {
        logging::event(
            Level::Info,
            "network",
            "connected",
            &[
                ("session_id", session.id.to_string()),
                ("peer", session.peer_addr.to_string()),
            ],
        );
    }

    #[allow(clippy::too_many_lines)]
    fn handle(&self, session: SessionContext, message: Message) -> Vec<Message> {
        let is_login_attempt = message.command == Command::LOGIN.0
            && message
                .payload
                .first()
                .is_none_or(|subcommand| *subcommand == 0);
        if logging::enabled(Level::Debug) {
            logging::event(
                Level::Debug,
                "protocol",
                "packet_received",
                &[
                    ("session_id", session.id.to_string()),
                    ("command", message.command.to_string()),
                    ("payload_bytes", message.payload.len().to_string()),
                ],
            );
        }
        let session_request_gate = self.session_request_gate(session.id);
        let _session_request_guard = session_request_gate
            .lock()
            .expect("session request gate poisoned while handling a request");
        if self.session_is_closing(session.id) {
            return Vec::new();
        }
        let _request_guard = self
            .request_gate
            .read()
            .expect("request gate poisoned while handling a request");
        if self.shutting_down.load(Ordering::Acquire) {
            return if is_login_attempt {
                Self::login_failure_messages("Máy chủ đang tắt. Vui lòng kết nối lại sau.")
            } else {
                Self::notice("Máy chủ đang tắt, vui lòng đăng nhập lại sau")
            };
        }
        let wide_economy = self
            .client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session.id)
            .is_some_and(ClientProfile::supports_wide_economy);
        let request = match nro_services::decode_request_with_economy(message, wide_economy) {
            Ok(request) => request,
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "protocol",
                    "request_rejected",
                    &[
                        ("session_id", session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                return if is_login_attempt {
                    Self::login_failure_messages("Gói đăng nhập không hợp lệ. Vui lòng thử lại.")
                } else {
                    Vec::new()
                };
            }
        };
        if self.account_protection_blocks_request(session.id, &request) {
            logging::event(
                Level::Warn,
                "security",
                "account_protection_blocked_request",
                &[
                    ("session_id", session.id.to_string()),
                    ("request", format!("{request:?}")),
                ],
            );
            return Self::notice(ACCOUNT_PROTECTION_NOTICE);
        }
        if self.active_trade_blocks_request(session.id, &request) {
            if matches!(request, ClientRequest::AutoCrystalCombine { .. }) {
                return Self::auto_crystal_result("Hãy hoàn tất hoặc hủy giao dịch trước", "");
            }
            return Self::notice(
                "Hãy hoàn tất hoặc hủy giao dịch trước khi thực hiện thao tác này",
            );
        }
        let request = match self.handle_bootstrap_request(session, request) {
            Ok(responses) => return responses,
            Err(request) => request,
        };
        let request = match self.handle_interaction_request(session, request) {
            Ok(responses) => return responses,
            Err(request) => request,
        };
        match request {
            ClientRequest::Handshake => {
                return encode_game_versions_with(&self.catalog(), self.game_versions).map_or_else(
                    |error| Self::protocol_failure(session, "game_versions", &error),
                    |response| vec![response],
                );
            }
            ClientRequest::Login { username, password } => {
                return self.handle_login(session, &username, &password);
            }
            ClientRequest::CreateCharacter { name, gender, hair } => {
                return self.handle_create_character(session, &name, gender, hair);
            }
            ClientRequest::Move { x, y, .. } => return self.handle_move(session, x, y),
            ClientRequest::FinishLoadMap => return self.handle_finish_load_map(session),
            ClientRequest::PickMapItem { item_id } => {
                return self.handle_pick_map_item(session, item_id);
            }
            ClientRequest::OpenZoneList => return self.handle_open_zone_list(session),
            ClientRequest::ChangeZone { zone } => {
                return self.handle_change_zone(session, zone);
            }
            ClientRequest::ChooseCapsuleMap { index } => {
                return self.handle_choose_capsule_map(session, index);
            }
            ClientRequest::ChangeMapWaypoint => {
                return self.handle_change_map_waypoint(session);
            }
            ClientRequest::Revive => return self.handle_revive(session),
            ClientRequest::DetailedStats { pet } => {
                return self
                    .with_active_player(session.id, |player| {
                        nro_services::encode_detailed_stats(player, pet, unix_time_millis())
                            .map_or_else(
                                |error| Self::protocol_failure(session, "detailed_stats", &error),
                                |message| vec![message],
                            )
                    })
                    .unwrap_or_default();
            }
            ClientRequest::PetInfo => return self.handle_pet_information(session),
            ClientRequest::Radar { card_id } => return self.handle_radar_request(session, card_id),
            ClientRequest::BossRadarRefresh => {
                return self.refresh_boss_radar(session);
            }
            ClientRequest::LuckySpin { mode, count } => {
                return self.handle_lucky_spin_request(session, mode, count);
            }
            ClientRequest::PetStatus { status } => return self.handle_pet_status(session, status),
            ClientRequest::SkillShortcuts { values } => {
                return self.handle_skill_shortcuts(session, values);
            }
            ClientRequest::SkillNotFocus {
                status,
                skill_id,
                dx,
                dy,
                dir,
                x,
                y,
            } => {
                return self.handle_skill_not_focus(session, status, skill_id, dx, dy, dir, x, y);
            }
            ClientRequest::SelectSkill { template_id } => {
                self.handle_select_skill(session, template_id);
            }
            ClientRequest::IncreasePoint { stat_type, point } => {
                return self.handle_increase_point(session, stat_type, point);
            }
            ClientRequest::IncreasePetPoint { .. } => {
                return Self::notice("Đệ tử tự dùng tiềm năng để tăng chỉ số.");
            }
            ClientRequest::UpgradeSkill {
                skill_slot,
                quoted_cost,
            } => {
                return self.handle_upgrade_skill(session, skill_slot, quoted_cost);
            }
            ClientRequest::UpgradePetSkill {
                skill_slot,
                quoted_cost,
            } => {
                return self.handle_upgrade_pet_skill(session, skill_slot, quoted_cost);
            }
            ClientRequest::ManageAccountProtection => {
                if !self.has_active_player(session.id) {
                    return Self::notice("Bạn cần đăng nhập để quản lý bảo vệ tài khoản");
                }
                return Self::notice(
                    "Chức năng quản lý bảo vệ tài khoản hiện chưa được hỗ trợ; thiết lập bảo vệ hiện tại vẫn được giữ nguyên",
                );
            }
            ClientRequest::TypedInput(submission) => {
                return self.handle_typed_input_submission(session, submission.values());
            }
            ClientRequest::UnavailableFeature(feature) => {
                return Self::notice(unavailable_client_feature_notice(feature));
            }
            ClientRequest::ZoneChat { text } => return self.handle_zone_chat(session, &text),
            ClientRequest::GlobalChat { text } => return self.handle_global_chat(session, &text),
            ClientRequest::PrivateChat { player_id, text } => {
                return self.handle_private_chat(session, player_id, &text);
            }
            ClientRequest::TransferItem {
                transfer_type,
                slot,
            } => return self.handle_item_transfer(session, transfer_type, slot),
            ClientRequest::UseBagItem {
                action,
                container,
                slot,
                template_id,
            } => return self.handle_item_action(session, action, container, slot, template_id),
            ClientRequest::AttackMob {
                mob_index,
                master_id,
            } => {
                if !self.enable_combat {
                    return Self::notice("Chức năng chiến đấu đang tạm tắt trên máy chủ này");
                }
                if let Some(master_id) = master_id {
                    logging::event(
                        Level::Warn,
                        "combat",
                        "summoned_mob_attack_not_supported",
                        &[
                            ("session_id", session.id.to_string()),
                            ("mob_id", master_id.to_string()),
                        ],
                    );
                    return Self::notice("Hiện chưa hỗ trợ tấn công quái được triệu hồi");
                }
                self.interrupt_energy_recharge(session.id, "attack");
                return self.handle_attack_mob(session, mob_index);
            }
            ClientRequest::AttackPlayer { player_id } => {
                if !self.enable_combat {
                    return Self::notice("Chức năng chiến đấu đang tạm tắt trên máy chủ này");
                }
                self.interrupt_energy_recharge(session.id, "attack");
                return self.handle_attack_player(session, player_id);
            }
            ClientRequest::Unknown(message) => logging::event(
                Level::Info,
                "protocol",
                "unknown_request",
                &[
                    ("session_id", session.id.to_string()),
                    ("command", message.command.to_string()),
                    ("payload_len", message.payload.len().to_string()),
                ],
            ),
            request => logging::event(
                Level::Info,
                "protocol",
                "request_received",
                &[
                    ("session_id", session.id.to_string()),
                    ("request", format!("{request:?}")),
                ],
            ),
        }
        Vec::new()
    }

    fn ready(&self, session: SessionContext, sender: SessionSender) {
        let resource_sender = sender.clone();
        self.outbound
            .write()
            .expect("outbound registry poisoned")
            .insert(session.id, sender);
        if let Err(error) = resource_sender.send(encode_resource_version_with(
            self.game_versions.resource_version,
        )) {
            logging::event(
                Level::Warn,
                "network",
                "resource_version_rejected",
                &[
                    ("session_id", session.id.to_string()),
                    ("error", error.to_string()),
                ],
            );
        }
        logging::event(
            Level::Info,
            "network",
            "handshake_ready",
            &[("session_id", session.id.to_string())],
        );
    }

    #[allow(clippy::too_many_lines)]
    fn disconnected(&self, session: SessionContext) {
        let session_request_gate = self.session_request_gate(session.id);
        let session_request_guard = session_request_gate
            .lock()
            .expect("session request gate poisoned while disconnecting");
        self.sync_pet_fusion_remaining_for_session(session.id, Instant::now());
        self.cancel_trade_for_disconnected_session(session.id);
        self.clear_session_runtime_state(session.id);
        self.anti_cheat.on_disconnect(session.id);
        self.outbound
            .write()
            .expect("outbound registry poisoned")
            .remove(&session.id);
        let state = {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            let shutting_down = self.shutting_down.load(Ordering::Acquire);
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) {
                active.practice_mut().last_logout_ms = unix_time_millis();
            }
            let state = if shutting_down {
                // Keep a stable snapshot in the registry until the coordinated final-save.
                // This prevents a disconnect racing shutdown from dropping the only retryable
                // copy of a player whose logout write fails.
                sessions.get(&session.id).cloned()
            } else {
                sessions.remove(session.id)
            };
            // File-backed persistence rewrites and syncs the complete player file. The
            // disconnected session has already been detached, so retaining the global
            // registry lock during that I/O only stalls every other player's request and
            // the world-update dispatcher.
            drop(sessions);
            if !shutting_down
                && let (Some(repository), Some(SessionState::Active(player))) =
                    (&self.repository, &state)
            {
                match repository.save(player, player.version) {
                    Ok(_) => {
                        self.pending_saves
                            .lock()
                            .expect("pending save registry poisoned")
                            .remove(&player.id);
                    }
                    Err(error) => {
                        self.queue_pending_save(player);
                        logging::event(
                            Level::Error,
                            "persistence",
                            "logout_save_failed",
                            &[
                                ("session_id", session.id.to_string()),
                                ("player_id", player.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                    }
                }
            }
            state
        };
        let account_to_offline = match &state {
            Some(SessionState::Active(player)) => Some(player.account_id),
            Some(SessionState::NeedsCharacter(account_id)) => Some(*account_id),
            None => None,
        };
        if let (Some(repository), Some(account_id)) = (&self.repository, account_to_offline) {
            let _ = repository.update_login_metadata(account_id, -1, None, None);
        }
        if let Some(SessionState::Active(player)) = &state {
            if let Some(owner) = SessionPlayerOwner::from_active(player) {
                self.remove_mabu_for_owner(&owner);
            }
            match self.world.execute(WorldCommand::LeaveSession {
                player_id: player.id,
                session_id: session.id,
            }) {
                Ok(response) => self.dispatch_world_updates(response.updates),
                Err(error) => logging::event(
                    Level::Warn,
                    "world",
                    "player_leave_failed",
                    &[
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        logging::event(
            Level::Info,
            "network",
            "disconnected",
            &[("session_id", session.id.to_string())],
        );
        drop(session_request_guard);
        self.session_request_gates.remove(session.id);
    }

    fn failed(&self, session: SessionContext, error: &NetworkError) {
        let event = match error {
            NetworkError::FloodDetected { .. } => "flood_detected",
            NetworkError::RateLimitExceeded => "rate_limit_exceeded",
            _ => "session_failed",
        };
        let ip_str = session.peer_addr.ip().to_string();
        logging::event(
            Level::Warn,
            "network",
            event,
            &[
                ("session_id", session.id.to_string()),
                ("ip", ip_str.clone()),
                ("peer", ip_str),
                ("error", error.to_string()),
            ],
        );
    }
}

const ZONE_CHANGE_COOLDOWN: Duration = Duration::from_secs(5);
const COMBAT_FLAG_COOLDOWN: Duration = Duration::from_mins(1);
const TRADE_INVITE_COOLDOWN: Duration = Duration::from_secs(30);
const TRADE_SESSION_TIMEOUT: Duration = Duration::from_mins(3);
pub(crate) const CLAN_PEA_REQUEST_COOLDOWN: Duration = Duration::from_mins(5);
const CLAN_MESSAGE_LIMIT: usize = 20;
pub(crate) const CLAN_PEA_MAX_DONATIONS: u8 = 5;
const BLACK_BALL_REVIVE_GOLD: i64 = 20_000_000;
const BLACK_BALL_COST_X3: i64 = 100_000_000;
const BLACK_BALL_COST_X5: i64 = 300_000_000;
const BLACK_BALL_COST_X7: i64 = 500_000_000;
const CUI_BOSS_FINDER_COST: i64 = 50_000_000;
pub(crate) const BLACK_BALL_FIRST_MAP: i16 = 85;
pub(crate) const BLACK_BALL_LAST_MAP: i16 = 91;
pub(crate) const BLACK_BALL_FIRST_ITEM: i16 = 372;
pub(crate) const BLACK_BALL_LAST_ITEM: i16 = 378;
pub(crate) const BLACK_BALL_OPEN_SECOND: u64 = 20 * 60 * 60;
pub(crate) const BLACK_BALL_PICK_SECOND: u64 = 20 * 60 * 60 + 30 * 60;
pub(crate) const BLACK_BALL_CLOSE_SECOND: u64 = 21 * 60 * 60;
pub(crate) const BLACK_BALL_HOLD_MS: u64 = 5 * 60 * 1_000;
pub(crate) const BLACK_BALL_REPICK_DELAY_MS: u64 = 5_000;
pub(crate) const RED_RIBBON_FIRST_MAP: i16 = 53;
pub(crate) const RED_RIBBON_LAST_MAP: i16 = 62;
pub(crate) const RED_RIBBON_DURATION_MS: u64 = 30 * 60 * 1_000;
pub(crate) const RED_RIBBON_PICKUP_MS: u64 = 5 * 60 * 1_000;
pub(crate) const TREASURE_FIRST_MAP: i16 = 135;
pub(crate) const TREASURE_LAST_MAP: i16 = 138;
pub(crate) const TREASURE_DURATION_MS: u64 = 30 * 60 * 1_000;
pub(crate) const TREASURE_COLLAPSE_MS: u64 = 60 * 1_000;
const TREASURE_MIN_POWER: i64 = 2_000_000_000;
pub(crate) const TREASURE_MAP_ITEM_ID: i16 = 611;
const TREASURE_DAILY_VISITS: u8 = 3;
pub(crate) const MABU_FIRST_MAP: i16 = 114;
pub(crate) const MABU_LAST_MAP: i16 = 120;
pub(crate) const MABU_POINTS_REQUIRED: i16 = 10;
pub(crate) const MABU_MAGIC_DURATION_MS: u64 = 10 * 60 * 1_000;
pub(crate) const MABU_CLOSE_COUNTDOWN_MS: u64 = 30 * 1_000;
pub(crate) const MABU_BOSS_SPECS: [(i16, i32); 7] = [
    (114, -233),
    (115, -234),
    (117, -238),
    (118, -235),
    (119, -237),
    (120, -236),
    (120, -343),
];
const VIETNAM_UTC_OFFSET_SECONDS: u64 = 7 * 60 * 60;
const MAX_ZONE_CHAT_CHARS: usize = 256;
const MAX_GLOBAL_CHAT_CHARS: usize = 512;
const MAX_PRIVATE_CHAT_CHARS: usize = 256;
const MAX_CLAN_SEARCH_CHARS: usize = 64;
pub(crate) const GLOBAL_CHAT_COST: i64 = 5;
pub(crate) const GLOBAL_CHAT_MIN_POWER: i64 = 2_000_000_000;
const GLOBAL_CHAT_QUEUE_CAPACITY: usize = 100;
const GLOBAL_CHAT_COOLDOWN: Duration = Duration::from_secs(30);
pub(crate) const GLOBAL_CHAT_VISIBLE_DURATION: Duration = Duration::from_secs(1);
pub(crate) const PRIVATE_CHAT_COOLDOWN: Duration = Duration::from_secs(5);
const PEA_USE_COOLDOWN: Duration = Duration::from_secs(10);
pub(crate) const MAP_ITEM_PICK_COOLDOWN: Duration = Duration::from_secs(1);
const PET_UNFUSION_COOLDOWN: Duration = Duration::from_millis(PET_UNFUSION_COOLDOWN_MS);
pub(crate) const PET_FUSION_RETRY_DELAY: Duration = Duration::from_secs(1);
const OSIN_NPC_ID: i16 = 44;
const OSIN_PRISON_POWER_REQUIRED: i64 = 60_000_000_000;
const RUONG_DO_NPC_ID: i16 = 3;
const BA_HAT_MIT_NPC_ID: i16 = 21;
const NOI_BANH_NPC_ID: i16 = 66;
const NOI_BANH_GOLD_COST: i64 = 5_000_000;
const BANH_TET_REQUIREMENTS: [(i16, i32); 4] = [(748, 10), (749, 10), (750, 10), (751, 10)];
const BANH_CHUNG_REQUIREMENTS: [(i16, i32); 5] =
    [(748, 10), (749, 10), (750, 10), (751, 10), (886, 1)];
const CONSIGNMENT_NPC_ID: i16 = 28;
const TAPION_NPC_ID: i16 = 53;
const TAPION_EVENT_MAP: i16 = 19;
const TAPION_EVENT_DUNGEON_MAP: i16 = 126;
const MABU_EGG_NPC_ID: i16 = 50;
pub(crate) const SOCIAL_MENU_NPC_ID: i16 = 5;
// Gender-specific shop NPCs: Bulma (Earth), Dende (Namek), Appule (Saiyan)
const BULMA_NPC_ID: i16 = 7;
const DENDE_NPC_ID: i16 = 8;
const APPULE_NPC_ID: i16 = 9;
const URON_NPC_ID: i16 = 16;
const URON_SHOP_ID: i16 = 4;
// Home elder NPCs: QuyLaoKame (Earth), TruongLaoGuru (Namek), VuaVegeta (Saiyan)
const QUY_LAO_KAME_NPC_ID: i16 = 13;
const TRUONG_LAO_GURU_NPC_ID: i16 = 14;
const VUA_VEGETA_NPC_ID: i16 = 15;
const MABU_EGG_FAST_HATCH_GOLD: i64 = 1_000_000_000;
const MABU_HATCH_DELAY: Duration = Duration::from_secs(4);
const MABU_PET_CHAT_DELAY: Duration = Duration::from_secs(1);
pub(crate) const SHENRON_WISH_TIMEOUT_MS: u64 = 5 * 60 * 1_000;
pub(crate) const SHENRON_RESUMMON_COOLDOWN_MS: u64 = 5 * 60 * 1_000;
pub(crate) const SHENRON_TUTORIAL: &str = "Chỉ Ngọc Rồng 1, 2 hoặc 3 sao mới gọi được Rồng Thần.\nGọi từ viên nào thì cần đủ các viên từ sao đó đến 7 sao.\nNgọc sẽ mất ngay khi gọi và bạn có 5 phút để chọn một điều ước.\nMỗi nhân vật được gọi lại sau 5 phút kể từ khi rồng rời đi.";
pub(crate) const SHENRON_ONE_STAR_WISHES_FIRST: [&str; 5] = [
    "Nhận 2 tỷ vàng",
    "Nâng găng đang đeo 1 cấp",
    "Chí mạng gốc +2%",
    "Đổi chiêu 2 và 3 đệ tử",
    "Điều ước khác",
];
pub(crate) const SHENRON_ONE_STAR_WISHES_SECOND: [&str; 5] = [
    "Nhận cải trang VIP",
    "Nhận 10.000 ngọc",
    "Nhận 200 triệu sức mạnh và tiềm năng",
    "Nâng găng đệ tử 1 cấp",
    "Quay lại",
];
pub(crate) const SHENRON_TWO_STAR_WISHES: [&str; 3] = [
    "Nhận 2.000 ngọc",
    "Nhận 20 triệu sức mạnh và tiềm năng",
    "Nhận 200 triệu vàng",
];
pub(crate) const SHENRON_THREE_STAR_WISHES: [&str; 3] = [
    "Nhận 200 ngọc",
    "Nhận 2 triệu sức mạnh và tiềm năng",
    "Nhận 20 triệu vàng",
];
pub(crate) const SHENRON_PUMPKIN_STAR: u8 = 4;
pub(crate) const SHENRON_PUMPKIN_WISHES: [&str; 5] = [
    "Nhận 5 tỷ vàng",
    "Nhận 20.000 ngọc",
    "Nhận 500 triệu sức mạnh và tiềm năng",
    "Chí mạng gốc +2%",
    "Nâng găng đang đeo 1 cấp",
];
pub(crate) const CAPSULE_BUNDLE_TEMPLATE_ID: i16 = 193;
pub(crate) const CAPSULE_SPECIAL_TEMPLATE_ID: i16 = 194;
pub(crate) const TIME_RING_TEMPLATE_ID: i16 = 992;
pub(crate) const TIME_RING_TRANSPORT_SECONDS: i16 = 5;
pub(crate) const TIME_RING_TRANSPORT_TYPE: i8 = 2;
pub(crate) const TIME_RING_RETURN_MAP: i16 = 80;
pub(crate) const TIME_RING_PLANET_ENTRY_MAP: i16 = 160;
pub(crate) const TIME_RING_PLANET_MAPS: std::ops::RangeInclusive<i16> = 160..=163;
const SHOP_STACK_LIMIT: i64 = nro_domain::DEFAULT_ITEM_STACK_LIMIT;
const SHOP_MAGIC_BEAN_TEMPLATES: [(i16, i16); 9] = [
    (293, 13),
    (294, 60),
    (295, 61),
    (296, 62),
    (297, 63),
    (298, 64),
    (299, 65),
    (596, 352),
    (597, 523),
];
const URON_MAGIC_BEAN_OFFERS: [i16; 10] = [293, 294, 295, 296, 297, 298, 299, 596, 597, 598];
const SHOP_MAGIC_BEAN_PARAMS: [i32; 10] = [100, 500, 2, 4, 8, 16, 32, 64, 128, 256];
const ACCOUNT_PROTECTION_NOTICE: &str = "Chức năng bảo vệ đã được bật. Bạn vui lòng kiểm tra lại";

fn unavailable_client_feature_notice(feature: UnavailableClientFeature) -> &'static str {
    match feature {
        UnavailableClientFeature::Registration => {
            "Đăng ký tài khoản chưa được hỗ trợ trên máy chủ này"
        }
        UnavailableClientFeature::Radar => "Radar chưa được hỗ trợ trên máy chủ này",
        UnavailableClientFeature::LuckySpin => {
            "Vòng quay may mắn chưa được hỗ trợ trên máy chủ này"
        }
        UnavailableClientFeature::Achievement => "Thành tựu chưa được hỗ trợ trên máy chủ này",
        UnavailableClientFeature::SuperRank => "Siêu hạng chưa được hỗ trợ trên máy chủ này",
    }
}

fn is_account_protected_request(request: &ClientRequest) -> bool {
    matches!(
        request,
        ClientRequest::ConsignmentList { .. }
            | ClientRequest::ConsignmentClaim { .. }
            | ClientRequest::ConsignmentBuy { .. }
            | ClientRequest::ConsignmentPage { .. }
            | ClientRequest::ConsignmentBump { .. }
            | ClientRequest::BuyShopItem { .. }
            | ClientRequest::SellItem { .. }
            | ClientRequest::UseBagItem { .. }
            | ClientRequest::Trade(_)
            | ClientRequest::PlayerSubMenu { menu_id: 0 | 1, .. }
    )
}

pub(crate) fn is_trade_blocked_request(request: &ClientRequest) -> bool {
    matches!(
        request,
        ClientRequest::PickMapItem { .. }
            | ClientRequest::IncreasePoint { .. }
            | ClientRequest::IncreasePetPoint { .. }
            | ClientRequest::UpgradeSkill { .. }
            | ClientRequest::UpgradePetSkill { .. }
            | ClientRequest::PetStatus { .. }
            | ClientRequest::ConsignmentList { .. }
            | ClientRequest::ConsignmentClaim { .. }
            | ClientRequest::ConsignmentBuy { .. }
            | ClientRequest::ConsignmentBump { .. }
            | ClientRequest::BuyShopItem { .. }
            | ClientRequest::SellItem { .. }
            | ClientRequest::TransferItem { .. }
            | ClientRequest::UseBagItem { .. }
            | ClientRequest::Combine { .. }
            | ClientRequest::AutoCrystalCombine { .. }
            | ClientRequest::MagicTree { .. }
            | ClientRequest::ConfirmNpcMenu { .. }
            | ClientRequest::TypedInput(_)
            | ClientRequest::CreateClanAccept { .. }
            | ClientRequest::LeaveClan
            | ClientRequest::ClanJoinDecision { .. }
            | ClientRequest::GlobalChat { .. }
            | ClientRequest::ChooseCombatFlag { .. }
            | ClientRequest::ClanDonate { .. }
            | ClientRequest::ClanAskForJoin { .. }
            | ClientRequest::ClanInvitePlayer { .. }
            | ClientRequest::ClanAcceptInvite { .. }
            | ClientRequest::ChangeZone { .. }
            | ClientRequest::OpenZoneList
            | ClientRequest::BossRadarRefresh
            | ClientRequest::LuckySpin { .. }
            | ClientRequest::ChooseCapsuleMap { .. }
            | ClientRequest::ChangeMapWaypoint
            | ClientRequest::Revive
            | ClientRequest::ReturnHome
            | ClientRequest::AttackMob { .. }
            | ClientRequest::AttackPlayer { .. }
            | ClientRequest::SkillNotFocus { .. }
    )
}

pub(crate) fn capsule_return_is_allowed(map_id: MapId) -> bool {
    !matches!(map_id.0, 21..=23 | 92..=94 | 96..=100 | 102 | 103)
}

pub(crate) fn capsule_destination_is_restricted(map_id: MapId) -> bool {
    matches!(
        map_id.0,
        53..=62 | 114..=120 | 135..=138 | 141..=144 | 147..=152 | 169..=171
    )
}

fn is_ba_hat_mit_shop_map(map_id: i16) -> bool {
    matches!(map_id, 5 | 42 | 43 | 44 | 84 | 112 | 174 | 181)
}

fn is_noi_banh_map(map_id: i16) -> bool {
    matches!(map_id, 0 | 7 | 14 | 148 | 149 | 151 | 152)
}

fn is_tapion_map(map_id: i16) -> bool {
    matches!(map_id, TAPION_EVENT_MAP | TAPION_EVENT_DUNGEON_MAP)
}

fn bangkok_hour_at(unix_time_ms: u64) -> u8 {
    let local_seconds = (unix_time_ms / 1_000)
        .saturating_add(7 * 60 * 60)
        .rem_euclid(24 * 60 * 60);
    u8::try_from(local_seconds / (60 * 60)).unwrap_or_default()
}

fn noi_banh_item_quantity(player: &PlayerSnapshot, template_id: i16) -> i64 {
    player
        .inventory
        .iter()
        .filter(|item| item.template_id.0 == template_id)
        .fold(0_i64, |total, item| total.saturating_add(item.quantity))
}

fn noi_banh_has_requirements(player: &PlayerSnapshot, recipe: NoiBanhRecipe) -> bool {
    player.gold >= NOI_BANH_GOLD_COST
        && recipe.requirements().iter().all(|(template_id, quantity)| {
            noi_banh_item_quantity(player, *template_id) >= i64::from(*quantity)
        })
}

fn noi_banh_recipe_title(
    player: &PlayerSnapshot,
    recipe: NoiBanhRecipe,
    available: bool,
) -> String {
    let heading = if available {
        format!("|0|Bạn muốn nấu {}?", recipe.name())
    } else {
        format!(
            "|0|Bạn không đủ nguyên liệu hoặc vàng để nấu {}!",
            recipe.name()
        )
    };
    let mut title = format!(
        "{heading}\nThịt heo: {}/10\nThúng nếp: {}/10\nThúng đậu xanh: {}/10\nLá dong: {}/10",
        noi_banh_item_quantity(player, 748),
        noi_banh_item_quantity(player, 749),
        noi_banh_item_quantity(player, 750),
        noi_banh_item_quantity(player, 751),
    );
    if recipe == NoiBanhRecipe::BanhChung {
        let _ = write!(
            title,
            "\nTrứng vịt muối: {}/1",
            noi_banh_item_quantity(player, 886)
        );
    }
    let _ = write!(title, "\nGold: {}/5,000,000", player.gold);
    title
}

fn noi_banh_ingredient_plan(
    player: &PlayerSnapshot,
    requirements: &[(i16, i32)],
) -> Option<Vec<(usize, i64)>> {
    let mut plan = Vec::new();
    for &(template_id, required) in requirements {
        let mut remaining = i64::from(required);
        let mut stacks: Vec<_> = player
            .inventory
            .iter()
            .filter(|item| item.template_id.0 == template_id)
            .collect();
        stacks.sort_unstable_by_key(|item| item.slot);
        for stack in stacks {
            let consumed = remaining.min(stack.quantity);
            if consumed > 0 {
                plan.push((usize::from(stack.slot), consumed));
                remaining -= consumed;
            }
            if remaining == 0 {
                break;
            }
        }
        if remaining != 0 {
            return None;
        }
    }
    Some(plan)
}

fn map_noi_banh_economy_error(error: &ServiceError) -> NoiBanhCookError {
    match error {
        ServiceError::Economy(
            EconomyError::InsufficientFunds | EconomyError::InsufficientQuantity,
        ) => NoiBanhCookError::MissingRequirements,
        ServiceError::Economy(EconomyError::InventoryFull | EconomyError::StackLimit) => {
            NoiBanhCookError::InventoryFull
        }
        _ => NoiBanhCookError::InvalidState,
    }
}

fn combat_flag_change_is_restricted(map_id: MapId) -> bool {
    (85..=91).contains(&map_id.0) || (114..=120).contains(&map_id.0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BlackBallPhase {
    Closed,
    WaitingForPickup,
    Active,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BlackBallClock {
    day: u64,
    second_of_day: u64,
    phase: BlackBallPhase,
}

pub(crate) fn black_ball_clock(now_ms: u64) -> BlackBallClock {
    let local_seconds = (now_ms / 1_000).saturating_add(VIETNAM_UTC_OFFSET_SECONDS);
    let day = local_seconds / 86_400;
    let second_of_day = local_seconds % 86_400;
    let phase = if (BLACK_BALL_OPEN_SECOND..BLACK_BALL_PICK_SECOND).contains(&second_of_day) {
        BlackBallPhase::WaitingForPickup
    } else if (BLACK_BALL_PICK_SECOND..BLACK_BALL_CLOSE_SECOND).contains(&second_of_day) {
        BlackBallPhase::Active
    } else {
        BlackBallPhase::Closed
    };
    BlackBallClock {
        day,
        second_of_day,
        phase,
    }
}

pub(crate) fn black_ball_seconds_until(target_second: u64, clock: BlackBallClock) -> u64 {
    if clock.second_of_day <= target_second {
        target_second - clock.second_of_day
    } else {
        86_400 - clock.second_of_day + target_second
    }
}

pub(crate) fn is_black_ball_map(map_id: MapId) -> bool {
    (BLACK_BALL_FIRST_MAP..=BLACK_BALL_LAST_MAP).contains(&map_id.0)
}

pub(crate) fn is_mabu_map(map_id: MapId) -> bool {
    (MABU_FIRST_MAP..=MABU_LAST_MAP).contains(&map_id.0)
}

pub(crate) fn mabu_event_open(now_ms: u64) -> bool {
    let clock = black_ball_clock(now_ms);
    // Unix day zero was Thursday. Sunday=0, Friday=5, Saturday=6.
    let weekday = (clock.day.saturating_add(4)) % 7;
    match weekday {
        0 | 6 => true,
        5 => (18 * 60 * 60..19 * 60 * 60).contains(&clock.second_of_day),
        _ => (12 * 60 * 60..13 * 60 * 60).contains(&clock.second_of_day),
    }
}

fn mabu_next_map(map_id: MapId) -> Option<MapId> {
    match map_id.0 {
        114 => Some(MapId(115)),
        115 => Some(MapId(117)),
        117 => Some(MapId(118)),
        118 => Some(MapId(119)),
        119 => Some(MapId(120)),
        _ => None,
    }
}

fn mabu_floor_reward_minutes(map_id: MapId) -> Option<i32> {
    match map_id.0 {
        115 => Some(5),
        117 => Some(10),
        118 => Some(15),
        119 => Some(20),
        120 => Some(25),
        _ => None,
    }
}

fn is_black_ball_dragon_npc(map_id: MapId, npc_id: NpcTemplateId) -> bool {
    match map_id.0 {
        85 => npc_id.0 == 36,
        86..=91 => npc_id.0 == map_id.0 - 56,
        _ => false,
    }
}

pub(crate) fn same_clan_instance_family(source: MapId, target: MapId) -> bool {
    matches!(
        (source.0, target.0),
        (53..=62, 53..=62) | (114..=120, 114..=120) | (135..=138, 135..=138)
    )
}

pub(crate) fn instance_boss_definition(
    catalog: &GameCatalog,
    boss: &PreparedInstanceBoss,
) -> WorldBossDefinition {
    let legacy = nro_content::LegacyBossCatalog::from_catalog(catalog);
    let phase = legacy
        .manifest_for_id(boss.canonical_id)
        .and_then(|manifest| manifest.phases.first());
    let base = crate::world_bosses::project_base_stats(boss.attack, boss.max_hp);
    let skills = phase
        .map(|phase| crate::world_bosses::project_all_skills(catalog, phase))
        .unwrap_or_default();
    let (skill_id, attack_cooldown_ms) = skills
        .first()
        .map_or((1, 1_000), |skill| (skill.skill_id, skill.cooldown_ms));
    WorldBossDefinition {
        id: boss.runtime_id,
        canonical_id: Some(boss.canonical_id),
        notify_disabled: true,
        zone_01_spawn_disabled: false,
        phases: vec![WorldBossPhase {
            name: boss.name.clone(),
            gender: phase.map_or(0, |phase| phase.gender.clamp(0, 3) as i8),
            head: boss.head,
            body: boss.body,
            leg: boss.leg,
            flag_bag: -1,
            aura: -1,
            effect_front: -1,
            flag: 0,
            attack: base.attack,
            max_hp: base.max_hp,
            max_mp: base.max_mp,
            defense: 0,
            map_id: boss.map_id,
            candidate_map_ids: vec![boss.map_id],
            lifetime_ms: None,
            skills,
            respawn_delay_ms: 24 * 60 * 60 * 1_000,
            skill_id,
            attack_cooldown_ms,
            start_chat: Vec::new(),
            middle_chat: Vec::new(),
            end_chat: Vec::new(),
            appear_type: WorldBossAppearType::Default,
            companion_ids: Vec::new(),
        }],
    }
}

pub(crate) fn is_black_ball_item(template_id: ItemTemplateId) -> bool {
    (BLACK_BALL_FIRST_ITEM..=BLACK_BALL_LAST_ITEM).contains(&template_id.0)
}

pub(crate) fn black_ball_default_flag(player_id: PlayerId) -> i8 {
    let value = player_id.0.unsigned_abs() % 7;
    i8::try_from(value + 1).unwrap_or(1)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RevivePayment {
    Forbidden,
    Gem,
    Gold,
}

pub(crate) fn reserve_zone_change_wait(
    changes: &mut HashMap<u64, Instant>,
    session_id: u64,
    now: Instant,
) -> Option<Duration> {
    if let Some(last_change) = changes.get(&session_id) {
        let elapsed = now.saturating_duration_since(*last_change);
        if elapsed < ZONE_CHANGE_COOLDOWN {
            return Some(ZONE_CHANGE_COOLDOWN.saturating_sub(elapsed));
        }
    }
    changes.insert(session_id, now);
    None
}

#[cfg(test)]
pub(crate) fn reserve_zone_change(
    changes: &mut HashMap<u64, Instant>,
    session_id: u64,
    now: Instant,
) -> bool {
    reserve_zone_change_wait(changes, session_id, now).is_none()
}

pub(crate) fn reserve_private_chat(
    chats: &mut HashMap<u64, Instant>,
    session_id: u64,
    now: Instant,
) -> bool {
    if chats
        .get(&session_id)
        .is_some_and(|last_chat| now.saturating_duration_since(*last_chat) < PRIVATE_CHAT_COOLDOWN)
    {
        return false;
    }
    chats.insert(session_id, now);
    true
}

pub(crate) fn pea_cooldown_active(
    uses: &HashMap<u64, Instant>,
    session_id: u64,
    now: Instant,
) -> bool {
    uses.get(&session_id)
        .is_some_and(|last_use| now.saturating_duration_since(*last_use) < PEA_USE_COOLDOWN)
}

pub(crate) fn reserve_item_pick(
    picks: &mut HashMap<u64, Instant>,
    session_id: u64,
    now: Instant,
) -> bool {
    if picks
        .get(&session_id)
        .is_some_and(|last_pick| now.saturating_duration_since(*last_pick) < MAP_ITEM_PICK_COOLDOWN)
    {
        return false;
    }
    picks.insert(session_id, now);
    true
}

fn java_map_item_visible_to_player(player: &PlayerSnapshot, item: &nro_world::MapItem) -> bool {
    match item.template_id.0 {
        74 => player
            .main_task
            .java_code()
            .is_some_and(|task| task >= 6_144),
        78 => player.main_task.java_code() == Some(6_146),
        _ => true,
    }
}

pub(crate) fn zone_change_is_restricted(map_id: MapId, map_type: i8) -> bool {
    let raw_map_id = map_id.0;
    map_type == 1
        || nro_domain::is_home_map(map_id)
        || raw_map_id == 153
        || matches!(raw_map_id, 113 | 129)
        || (53..=62).contains(&raw_map_id)
        || (114..=120).contains(&raw_map_id)
        || matches!(raw_map_id, 127 | 128)
        || (135..=138).contains(&raw_map_id)
        || (141..=144).contains(&raw_map_id)
        || ((147..=152).contains(&raw_map_id) && raw_map_id != 150)
}

pub(crate) fn discard_is_restricted_map(map_id: MapId) -> bool {
    matches!(map_id.0, 21..=23)
}

fn revive_payment(map_id: MapId) -> RevivePayment {
    match map_id.0 {
        51 => RevivePayment::Forbidden,
        85..=91 => RevivePayment::Gold,
        _ => RevivePayment::Gem,
    }
}

pub(crate) fn zone_chat_is_valid(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.contains('\0')
        && text.chars().take(MAX_ZONE_CHAT_CHARS + 1).count() <= MAX_ZONE_CHAT_CHARS
}

pub(crate) fn global_chat_is_valid(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.contains('\0')
        && text.chars().take(MAX_GLOBAL_CHAT_CHARS + 1).count() <= MAX_GLOBAL_CHAT_CHARS
}

pub(crate) fn private_chat_is_valid(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.contains('\0')
        && text.chars().take(MAX_PRIVATE_CHAT_CHARS + 1).count() <= MAX_PRIVATE_CHAT_CHARS
}

pub(crate) fn clan_search_is_valid(text: &str) -> bool {
    !text.contains('\0')
        && text.chars().take(MAX_CLAN_SEARCH_CHARS + 1).count() <= MAX_CLAN_SEARCH_CHARS
}

pub fn run_compact(config: &AppConfig) -> Result<(), RuntimeError> {
    if config.persistence.use_mongodb {
        let repo = MongoDbRepository::connect(MongoDbConfig {
            connection_uri: config.mongodb_uri.clone(),
            database_name: config.mongodb_database.clone(),
            use_change_journal: true,
        })?;
        repo.compact_players()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
