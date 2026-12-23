use super::error::RuntimeError;
use crate::{
    AppConfig,
    live_ops::{LiveCustomBoss, LiveOpsStore},
    logging::{self, Level},
    world_bosses::{WorldBossBootstrapReport, bootstrap_world_bosses},
};
use nro_content::{ContentRuntime, ContentSummary};
use nro_data::{CatalogSummary, DataDirectorySummary, GameCatalog, summarize_data_directory};
use nro_domain::{MapId, MobTemplateId, Position, ZoneId};
use nro_persistence::{MariaDbConfig, MongoDbConfig, MongoDbRepository};
use nro_services::{encode_data_update_with, encode_login_bootstrap_with};
use nro_world::{World, WorldBossAppearType, WorldBossDefinition, WorldBossPhase, WorldCommand};
use std::time::Instant;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckReport {
    pub data: DataDirectorySummary,
    pub catalog: CatalogSummary,
    pub world_zones: usize,
    pub world_mobs: usize,
    pub world_boss_definitions: usize,
    pub world_bosses_spawned: usize,
    pub content: ContentSummary,
    pub maria_db_configured: bool,
}

pub(crate) struct ServerBootstrap {
    pub report: CheckReport,
    pub catalog: GameCatalog,
    pub world: World,
    pub boss_report: WorldBossBootstrapReport,
    pub live_ops: LiveOpsStore,
}

pub fn run_check(config: &AppConfig) -> Result<CheckReport, RuntimeError> {
    if config.persistence.use_mongodb {
        nro_database::storage::configure(&config.mongo_config())?;
    }
    let bootstrap = bootstrap_server(config)?;
    validate_runtime_data_files(config, &bootstrap.catalog)?;
    if config.persistence.use_mongodb {
        MongoDbRepository::connect(MongoDbConfig {
            connection_uri: config.mongodb_uri.clone(),
            database_name: config.mongodb_database.clone(),
            use_change_journal: true,
        })?;
    }
    Ok(bootstrap.report)
}

pub(crate) fn validate_runtime_data_files(
    config: &AppConfig,
    catalog: &GameCatalog,
) -> Result<(), RuntimeError> {
    // Exercise the same asset readers used during login and the first map update.
    encode_login_bootstrap_with(catalog, &config.data_directory, config.game_versions)?;
    encode_data_update_with(&config.data_directory, config.game_versions.data_version)?;
    Ok(())
}

pub(crate) fn bootstrap_server(config: &AppConfig) -> Result<ServerBootstrap, RuntimeError> {
    let started_at = Instant::now();
    logging::event(
        Level::Info,
        "bootstrap",
        "started",
        &[
            (
                "data_directory",
                config.data_directory.display().to_string(),
            ),
            (
                "mongodb_enabled",
                config.persistence.use_mongodb.to_string(),
            ),
        ],
    );
    config.validate()?;
    let data = summarize_data_directory(&config.data_directory)?;
    let mut catalog = config.load_catalog()?;
    nro_services::test_game::prepare_test_game_catalog(&mut catalog, config.test_game)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let mut world = World::from_catalog(&catalog)?;
    world.set_combat_enabled(config.features.combat);
    let mut boss_report = if config.features.content {
        let spawn_ids = crate::world_bosses::configured_world_boss_ids(&catalog, config);
        bootstrap_world_bosses(&mut world, &catalog, &spawn_ids)
    } else {
        WorldBossBootstrapReport::default()
    };
    let live_ops = LiveOpsStore::load_for_config(&config.data_directory.join("runtime"), config)?;
    apply_live_ops_world_bootstrap(&mut world, &live_ops, &mut boss_report);
    let content = ContentRuntime::from_catalog(&catalog).summary();
    let catalog_summary = catalog.summary();
    let maria_db_configured =
        config.persistence.use_mongodb || MariaDbConfig::from_env()?.is_some();
    logging::event(
        Level::Info,
        "bootstrap",
        "catalog_loaded",
        &[
            (
                "data_directory",
                config.data_directory.display().to_string(),
            ),
            ("data_files", data.files.to_string()),
            ("map_templates", catalog_summary.maps.to_string()),
            ("item_templates", catalog_summary.items.to_string()),
            ("world_zones", world.zone_count().to_string()),
            ("world_mobs", world.mob_count().to_string()),
            ("elapsed_ms", started_at.elapsed().as_millis().to_string()),
        ],
    );
    Ok(ServerBootstrap {
        report: CheckReport {
            data,
            catalog: catalog_summary,
            world_zones: world.zone_count(),
            world_mobs: world.mob_count(),
            world_boss_definitions: boss_report.registered,
            world_bosses_spawned: boss_report.spawned,
            content,
            maria_db_configured,
        },
        catalog,
        world,
        boss_report,
        live_ops,
    })
}

fn apply_live_ops_world_bootstrap(
    world: &mut World,
    live_ops: &LiveOpsStore,
    boss_report: &mut WorldBossBootstrapReport,
) {
    let (custom_bosses, boss_overrides, mob_overrides) = {
        let state = live_ops.read();
        (
            state.custom_bosses.values().cloned().collect::<Vec<_>>(),
            state.boss_overrides.values().cloned().collect::<Vec<_>>(),
            state.mob_overrides.values().cloned().collect::<Vec<_>>(),
        )
    };

    for boss in custom_bosses {
        let definition = live_custom_boss_definition(&boss);
        match world.execute(WorldCommand::RegisterBoss { definition }) {
            Ok(_) => {
                boss_report.registered = boss_report.registered.saturating_add(1);
                match world.execute(WorldCommand::SpawnBoss {
                    boss_id: boss.id,
                    map_id: MapId(boss.map_id),
                    preferred_zone: boss.zone_id.map(ZoneId),
                    position: Some(Position {
                        x: boss.x,
                        y: boss.y,
                    }),
                }) {
                    Ok(_) => boss_report.spawned = boss_report.spawned.saturating_add(1),
                    Err(error) => boss_report
                        .warnings
                        .push(format!("custom boss {} spawn failed: {error}", boss.id)),
                }
            }
            Err(error) => boss_report.warnings.push(format!(
                "custom boss {} registration failed: {error}",
                boss.id
            )),
        }
    }

    for value in boss_overrides {
        if let Err(error) = world.execute(WorldCommand::ConfigureBoss {
            boss_id: value.boss_id,
            max_hp: value.max_hp,
            attack: value.attack,
            respawn_delay_ms: value.respawn_delay_ms,
        }) {
            boss_report.warnings.push(format!(
                "live boss override {} could not be applied: {error}",
                value.boss_id
            ));
        }
    }

    for value in mob_overrides {
        if let Err(error) = world.execute(WorldCommand::ConfigureMobs {
            map_id: MapId(value.map_id),
            template_id: value.mob_template_id.map(MobTemplateId),
            max_hp: value.max_hp,
            damage_percent: value.damage_percent,
            potential_percent: value.potential_percent,
        }) {
            boss_report.warnings.push(format!(
                "live mob override map {} could not be applied: {error}",
                value.map_id
            ));
        }
    }
}

pub(crate) fn live_custom_boss_definition(boss: &LiveCustomBoss) -> WorldBossDefinition {
    WorldBossDefinition {
        id: boss.id,
        canonical_id: None,
        notify_disabled: false,
        zone_01_spawn_disabled: false,
        phases: vec![WorldBossPhase {
            name: boss.name.clone(),
            gender: boss.gender,
            head: boss.head,
            body: boss.body,
            leg: boss.leg,
            flag_bag: -1,
            aura: -1,
            effect_front: -1,
            flag: 0,
            attack: boss.attack,
            max_hp: boss.max_hp,
            max_mp: boss.max_hp / 10,
            defense: 0,
            map_id: MapId(boss.map_id),
            candidate_map_ids: vec![MapId(boss.map_id)],
            lifetime_ms: None,
            skills: Vec::new(),
            respawn_delay_ms: boss.respawn_delay_ms,
            skill_id: boss.skill_id,
            attack_cooldown_ms: boss.attack_cooldown_ms,
            start_chat: vec![format!("{} đã xuất hiện!", boss.name)],
            middle_chat: Vec::new(),
            end_chat: Vec::new(),
            appear_type: WorldBossAppearType::Default,
            companion_ids: Vec::new(),
        }],
    }
}
