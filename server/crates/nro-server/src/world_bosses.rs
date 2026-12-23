use crate::logging::{self, Level};
use nro_content::{LegacyBossCatalog, LegacyBossManifest, LegacyBossPhase, LegacyBossSkill};
use nro_data::GameCatalog;
use nro_domain::{MapId, SkillTemplateId, ZoneId};
use nro_world::{World, WorldBossAppearType, WorldBossDefinition, WorldBossPhase, WorldCommand};
use std::collections::{BTreeSet, HashSet};

pub(crate) const SUPER_ADMIN_BOSS_ID: i32 = -241003;
pub(crate) const SUPER_ADMIN_RESPAWN_DELAY_MS: u64 = 900_000;
pub(crate) const TAU_PAY_PAY_BOSS_ID: i32 = -117;
pub(crate) const THAN_MEO_KARIN_BOSS_ID: i32 = -10024;
pub(crate) const YAJIRO_BOSS_ID: i32 = -10025;
pub(crate) const MR_POPO_BOSS_ID: i32 = -359;
pub(crate) const THUONG_DE_BOSS_ID: i32 = -360;
pub(crate) const KHI_BUBBLES_BOSS_ID: i32 = -361;
pub(crate) const THAN_VU_TRU_BOSS_ID: i32 = -362;
pub(crate) const TO_SU_KAIO_BOSS_ID: i32 = -363;

#[must_use]
pub(crate) const fn is_karin_or_training_boss(canonical_id: i32) -> bool {
    matches!(
        canonical_id,
        TAU_PAY_PAY_BOSS_ID
            | THAN_MEO_KARIN_BOSS_ID
            | YAJIRO_BOSS_ID
            | MR_POPO_BOSS_ID
            | THUONG_DE_BOSS_ID
            | KHI_BUBBLES_BOSS_ID
            | THAN_VU_TRU_BOSS_ID
            | TO_SU_KAIO_BOSS_ID
            | -357
            | -358
    )
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct WorldBossBootstrapReport {
    pub manifests: usize,
    pub registered: usize,
    pub requested_spawns: usize,
    pub spawned: usize,
    pub skipped_dynamic: usize,
    pub skipped_duplicate: usize,
    pub skipped_invalid: usize,
    pub warnings: Vec<String>,
    pub instance_canonical_map: std::collections::HashMap<i32, i32>,
}

#[must_use]
pub(crate) fn default_boss_instance_count(canonical_boss_id: i32) -> usize {
    match canonical_boss_id {
        -20 => 5, // Kuku
        -21 => 5, // Mập Đầu Đinh
        -22 => 5, // Rambo
        _ => 1,
    }
}

#[must_use]
pub(crate) fn runtime_boss_instance_id(canonical_id: i32, instance_index: usize) -> i32 {
    if instance_index == 0 {
        canonical_id
    } else {
        canonical_id.saturating_sub((instance_index as i32) * 100_000)
    }
}

pub(crate) fn random_spawn_location(
    catalog: &GameCatalog,
    mut maps: Vec<MapId>,
    previous_map: Option<MapId>,
    seed: u64,
) -> Option<(MapId, ZoneId)> {
    maps.retain(|map_id| catalog.maps.get(map_id).is_some_and(|map| map.zones > 0));
    if maps.len() > 1 {
        maps.retain(|map_id| Some(*map_id) != previous_map);
    }
    if maps.is_empty() {
        return None;
    }
    let map_id = maps[(seed % maps.len() as u64) as usize];
    let zones = catalog.maps.get(&map_id)?.zones;
    let first_zone = if zones > 2 { 2 } else { 0 };
    let zone_id = first_zone + (seed.rotate_left(29) % (zones - first_zone) as u64) as i16;
    Some((map_id, ZoneId(zone_id)))
}

pub(crate) fn super_admin_spawn_location(
    catalog: &GameCatalog,
    previous_map: Option<MapId>,
    seed: u64,
) -> Option<(MapId, ZoneId)> {
    let legacy = LegacyBossCatalog::from_catalog(catalog);
    let manifest = legacy.manifest_for_id(SUPER_ADMIN_BOSS_ID)?;
    let maps = manifest
        .phases
        .first()?
        .map_ids
        .iter()
        .filter_map(|map_id| i16::try_from(*map_id).ok())
        .map(MapId)
        .collect();
    random_spawn_location(catalog, maps, previous_map, seed)
}

pub(crate) fn configured_world_boss_ids(catalog: &GameCatalog, config: &crate::config::AppConfig) -> Vec<i32> {
    if !config.features.content {
        return Vec::new();
    }
    if !config.boss_spawn_all {
        return config.boss_spawn_ids.clone();
    }
    let legacy = LegacyBossCatalog::from_catalog(catalog);
    let ids: BTreeSet<_> = legacy
        .manifests()
        .iter()
        .copied()
        .chain([&crate::roaming_mabu::MANIFEST])
        .chain(crate::custom_world_bosses::ALL_MANIFESTS)
        .filter(|manifest| project_manifest(catalog, manifest).is_ok())
        .map(|manifest| manifest.legacy_id)
        .collect();
    ids.into_iter().collect()
}

pub(crate) fn bootstrap_world_bosses(
    world: &mut World,
    catalog: &GameCatalog,
    spawn_ids: &[i32],
) -> WorldBossBootstrapReport {
    let legacy = LegacyBossCatalog::from_catalog(catalog);
    let requested: BTreeSet<_> = spawn_ids.iter().copied().collect();
    let mut report = WorldBossBootstrapReport {
        manifests: legacy.len(),
        requested_spawns: requested.len(),
        ..WorldBossBootstrapReport::default()
    };
    let mut registered_ids = HashSet::new();
    let mut registered_manifests = Vec::new();

    for manifest in legacy
        .manifests()
        .iter()
        .copied()
        .chain([&crate::roaming_mabu::MANIFEST])
        .chain(crate::custom_world_bosses::ALL_MANIFESTS)
    {
        let definition = match project_manifest(catalog, manifest) {
            Ok(definition) => definition,
            Err(ProjectionError::Dynamic) => {
                report.skipped_dynamic = report.skipped_dynamic.saturating_add(1);
                continue;
            }
            Err(ProjectionError::Invalid(reason)) => {
                report.skipped_invalid = report.skipped_invalid.saturating_add(1);
                report
                    .warnings
                    .push(format!("boss {} skipped: {reason}", manifest.legacy_id));
                continue;
            }
        };
        if !registered_ids.insert(definition.id) {
            report.skipped_duplicate = report.skipped_duplicate.saturating_add(1);
            continue;
        }

        let boss_id = definition.id;
        let map_id = definition.phases[0].map_id;
        let _preferred_zone = preferred_spawn_zone(catalog, manifest, map_id);
        match world.execute(WorldCommand::RegisterBoss { definition }) {
            Ok(_) => report.registered = report.registered.saturating_add(1),
            Err(error) => {
                registered_ids.remove(&boss_id);
                report.skipped_invalid = report.skipped_invalid.saturating_add(1);
                report
                    .warnings
                    .push(format!("boss {boss_id} registration failed: {error}"));
                continue;
            }
        }

        registered_manifests.push((manifest, boss_id, map_id));
    }

    for (manifest, boss_id, map_id) in registered_manifests {
        if requested.contains(&boss_id) {
            let candidate_maps = if boss_id == crate::roaming_mabu::BOSS_ID
                || crate::custom_world_bosses::is_roaming_custom_boss(boss_id)
            {
                crate::roaming_mabu::candidate_maps(catalog)
            } else if manifest.phases[0].map_ids.is_empty() {
                vec![map_id]
            } else {
                manifest.phases[0]
                    .map_ids
                    .iter()
                    .filter_map(|raw| i16::try_from(*raw).ok())
                    .map(MapId)
                    .filter(|m| catalog.maps.contains_key(m))
                    .collect::<Vec<_>>()
            };
            let candidate_maps = if candidate_maps.is_empty() {
                vec![map_id]
            } else {
                candidate_maps
            };

            // For Broly (-1): spawn 4 instances per candidate map distributed across zones
            let instances_to_spawn: Vec<(MapId, Option<ZoneId>)> = if boss_id == -1 {
                let mut spawns = Vec::new();
                for &m in &candidate_maps {
                    let total_zones = catalog.maps.get(&m).map_or(1, |info| info.zones).max(1);
                    for k in 0..4 {
                        let zone_id = if total_zones > 1 {
                            let z = (k as i16 * 5 + 1) % total_zones;
                            Some(ZoneId(z))
                        } else {
                            Some(ZoneId(0))
                        };
                        spawns.push((m, zone_id));
                    }
                }
                spawns
            } else if matches!(
                boss_id,
                crate::roaming_mabu::BOSS_ID
                    | SUPER_ADMIN_BOSS_ID
                    | crate::custom_world_bosses::VUONG_LAM_BOSS_ID
                    | crate::custom_world_bosses::LUFFY_BOSS_ID
                    | crate::custom_world_bosses::WORLD_BOSS_100B_ID
            ) {
                let mut bytes = [0_u8; 8];
                getrandom::fill(&mut bytes).expect("OS CSPRNG is required to place roaming bosses");
                let seed = u64::from_le_bytes(bytes);
                let location = if boss_id == SUPER_ADMIN_BOSS_ID {
                    super_admin_spawn_location(catalog, None, seed)
                } else {
                    crate::roaming_mabu::spawn_location(catalog, None, seed)
                };
                location
                    .map(|(map_id, zone_id)| vec![(map_id, Some(zone_id))])
                    .unwrap_or_default()
            } else {
                let count = default_boss_instance_count(boss_id);
                (0..count)
                    .map(|i| {
                        let m = candidate_maps[i % candidate_maps.len()];
                        let z = preferred_spawn_zone_for_instance(catalog, manifest, m, i);
                        (m, z)
                    })
                    .collect()
            };

            for (instance_idx, (inst_map_id, inst_zone)) in
                instances_to_spawn.into_iter().enumerate()
            {
                let runtime_id = runtime_boss_instance_id(boss_id, instance_idx);
                report.instance_canonical_map.insert(runtime_id, boss_id);

                if instance_idx > 0 {
                    let mut inst_def =
                        match duplicate_legacy_boss_definition(catalog, boss_id, runtime_id) {
                            Ok(def) => def,
                            Err(err) => {
                                report.warnings.push(format!(
                                    "instance {runtime_id} definition failed: {err}"
                                ));
                                continue;
                            }
                        };
                    inst_def.phases[0].map_id = inst_map_id;
                    if let Err(error) = world.execute(WorldCommand::RegisterBoss {
                        definition: inst_def,
                    }) {
                        report.warnings.push(format!(
                            "instance {runtime_id} registration failed: {error}"
                        ));
                        continue;
                    }
                    report.registered = report.registered.saturating_add(1);
                }

                let boss_name = manifest.phases.first().map_or("Boss", |p| p.name);
                let map_name = catalog
                    .maps
                    .get(&inst_map_id)
                    .map_or("Bản đồ", |m| m.name.as_str());
                let zone_num = inst_zone.map_or(0, |z| z.0);

                match world.execute(WorldCommand::SpawnBoss {
                    boss_id: runtime_id,
                    map_id: inst_map_id,
                    preferred_zone: inst_zone,
                    position: None,
                }) {
                    Ok(_) => {
                        report.spawned = report.spawned.saturating_add(1);
                        logging::event(
                            Level::Info,
                            "boss",
                            "boss_appeared",
                            &[
                                ("boss", boss_name.to_string()),
                                ("map", map_name.to_string()),
                                ("zone", zone_num.to_string()),
                                ("id", runtime_id.to_string()),
                                ("canonical_id", boss_id.to_string()),
                            ],
                        );
                    }
                    Err(error) => report
                        .warnings
                        .push(format!("boss {runtime_id} spawn failed: {error}")),
                }
            }
        }
    }

    for missing in requested
        .iter()
        .filter(|boss_id| !registered_ids.contains(boss_id))
    {
        report.warnings.push(format!(
            "requested boss {missing} has no static world definition"
        ));
    }
    report
}

pub(crate) fn duplicate_legacy_boss_definition(
    catalog: &GameCatalog,
    legacy_id: i32,
    runtime_id: i32,
) -> Result<WorldBossDefinition, String> {
    let legacy = LegacyBossCatalog::from_catalog(catalog);
    let manifest = legacy
        .manifests()
        .iter()
        .copied()
        .chain([&crate::roaming_mabu::MANIFEST])
        .chain(crate::custom_world_bosses::ALL_MANIFESTS)
        .find(|manifest| manifest.legacy_id == legacy_id)
        .ok_or_else(|| format!("boss {legacy_id} has no legacy manifest"))?;
    let mut definition = project_manifest(catalog, manifest).map_err(|error| match error {
        ProjectionError::Dynamic => format!("boss {legacy_id} uses dynamic stats"),
        ProjectionError::Invalid(reason) => format!("boss {legacy_id} is invalid: {reason}"),
    })?;
    definition.id = runtime_id;
    if runtime_id != legacy_id {
        for phase in &mut definition.phases {
            // Event instances register each companion explicitly so all ids stay
            // scoped to the selected zone instead of resolving to global ids.
            phase.companion_ids.clear();
        }
    }
    Ok(definition)
}

fn preferred_spawn_zone_for_instance(
    catalog: &GameCatalog,
    manifest: &LegacyBossManifest,
    map_id: MapId,
    instance_idx: usize,
) -> Option<ZoneId> {
    if manifest.zone_01_spawn_disabled {
        if let Some(map) = catalog.maps.get(&map_id) {
            if map.zones > 2 {
                let available = usize::try_from(map.zones.saturating_sub(2)).unwrap_or(0);
                if available > 0 {
                    let offset = i16::try_from(instance_idx % available).unwrap_or(0);
                    return Some(ZoneId(2 + offset));
                }
            }
        }
    }
    None
}

fn preferred_spawn_zone(
    catalog: &GameCatalog,
    manifest: &LegacyBossManifest,
    map_id: MapId,
) -> Option<ZoneId> {
    preferred_spawn_zone_for_instance(catalog, manifest, map_id, 0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ProjectionError {
    #[allow(dead_code)]
    Dynamic,
    Invalid(&'static str),
}

pub(crate) struct LegacyBossBaseStats {
    pub(crate) attack: i64,
    pub(crate) max_hp: i64,
    pub(crate) max_mp: i64,
}

pub(crate) fn project_base_stats(attack: i64, max_hp: i64) -> LegacyBossBaseStats {
    LegacyBossBaseStats {
        attack,
        max_hp,
        max_mp: 31_072_002,
    }
}

fn project_manifest(
    catalog: &GameCatalog,
    manifest: &LegacyBossManifest,
) -> Result<WorldBossDefinition, ProjectionError> {
    if manifest.phases.is_empty() {
        return Err(ProjectionError::Invalid("manifest has no phases"));
    }
    let spawn_maps = if manifest.legacy_id == crate::roaming_mabu::BOSS_ID
        || crate::custom_world_bosses::is_custom_boss(manifest.legacy_id)
    {
        crate::roaming_mabu::candidate_maps(catalog)
    } else {
        manifest.phases[0]
            .map_ids
            .iter()
            .filter_map(|raw| i16::try_from(*raw).ok())
            .map(MapId)
            .filter(|map_id| catalog.maps.contains_key(map_id))
            .collect()
    };
    let spawn_map = spawn_maps
        .first()
        .copied()
        .ok_or(ProjectionError::Invalid("first phase has no valid map"))?;
    let rest_seconds = manifest.phases[0].rest_seconds.max(0);
    let phases = manifest
        .phases
        .iter()
        .enumerate()
        .map(|(index, phase)| {
            let mut projected = project_phase(
                catalog,
                phase,
                spawn_map,
                if index + 1 == manifest.phases.len() {
                    rest_seconds
                } else {
                    0
                },
            )?;
            if matches!(
                manifest.legacy_id,
                crate::roaming_mabu::BOSS_ID
                    | crate::custom_world_bosses::VUONG_LAM_BOSS_ID
                    | crate::custom_world_bosses::LUFFY_BOSS_ID
                    | crate::custom_world_bosses::WORLD_BOSS_100B_ID
                    | SUPER_ADMIN_BOSS_ID
                    | TAU_PAY_PAY_BOSS_ID
                    | THAN_MEO_KARIN_BOSS_ID
            ) {
                projected.candidate_map_ids.clone_from(&spawn_maps);
                projected.respawn_delay_ms = u64::MAX;
            }
            if matches!(
                manifest.legacy_id,
                crate::roaming_mabu::BOSS_ID
                    | crate::custom_world_bosses::VUONG_LAM_BOSS_ID
                    | crate::custom_world_bosses::LY_MO_UYEN_BOSS_ID
                    | crate::custom_world_bosses::LUFFY_BOSS_ID
                    | crate::custom_world_bosses::WORLD_BOSS_100B_ID
                    | SUPER_ADMIN_BOSS_ID
            ) {
                // These bosses remain available until defeated. Their roaming
                // scheduler starts the cooldown after the encounter ends.
                projected.lifetime_ms = None;
            }
            Ok(projected)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(WorldBossDefinition {
        id: manifest.legacy_id,
        canonical_id: Some(manifest.legacy_id),
        notify_disabled: manifest.notify_disabled
            || matches!(
                manifest.legacy_id,
                -1 | TAU_PAY_PAY_BOSS_ID | THAN_MEO_KARIN_BOSS_ID
            ),
        zone_01_spawn_disabled: manifest.zone_01_spawn_disabled,
        phases,
    })
}

fn project_phase(
    catalog: &GameCatalog,
    phase: &LegacyBossPhase,
    map_id: MapId,
    respawn_seconds: i64,
) -> Result<WorldBossPhase, ProjectionError> {
    let head = phase
        .outfit
        .first()
        .copied()
        .and_then(|value| i16::try_from(value).ok())
        .ok_or(ProjectionError::Invalid("phase head is missing"))?;
    let body = phase
        .outfit
        .get(1)
        .copied()
        .and_then(|value| i16::try_from(value).ok())
        .ok_or(ProjectionError::Invalid("phase body is missing"))?;
    let leg = phase
        .outfit
        .get(2)
        .copied()
        .and_then(|value| i16::try_from(value).ok())
        .ok_or(ProjectionError::Invalid("phase leg is missing"))?;
    let flag_bag = optional_i16(phase.outfit.get(3).copied(), -1)?;
    let aura = optional_i16(phase.outfit.get(4).copied(), -1)?;
    let effect_front = optional_i8(phase.outfit.get(5).copied(), -1)?;
    let raw_hp = phase
        .hp
        .first()
        .copied()
        .ok_or(ProjectionError::Invalid("phase HP is missing"))?;
    if raw_hp <= 0 || phase.attack < 0 {
        return Err(ProjectionError::Invalid(
            "phase base stats are not spawnable",
        ));
    }
    let max_hp = match phase.source_key {
        "DR_KORE" => 50_000_000,
        _ => raw_hp,
    };
    let base = project_base_stats(phase.attack, max_hp);
    let gender = i8::try_from(phase.gender.clamp(0, 3)).unwrap_or(0);
    let (skill_id, attack_cooldown_ms) = project_skill(catalog, phase).unwrap_or((1, 1_000));
    let respawn_delay_ms = u64::try_from(respawn_seconds)
        .unwrap_or(u64::MAX)
        .saturating_mul(1_000);

    let candidate_map_ids: Vec<MapId> = phase
        .map_ids
        .iter()
        .filter_map(|raw| i16::try_from(*raw).ok())
        .map(MapId)
        .filter(|m| catalog.maps.contains_key(m))
        .collect();
    let all_skills = project_all_skills(catalog, phase);

    Ok(WorldBossPhase {
        name: phase.name.to_owned(),
        gender,
        head,
        body,
        leg,
        flag_bag,
        aura,
        effect_front,
        flag: 0,
        attack: base.attack,
        max_hp: base.max_hp,
        max_mp: base.max_mp,
        defense: 0,
        map_id,
        candidate_map_ids,
        respawn_delay_ms,
        lifetime_ms: Some(900_000),
        skill_id,
        attack_cooldown_ms,
        skills: all_skills,
        start_chat: phase
            .start_chat
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
        middle_chat: phase
            .middle_chat
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
        end_chat: phase
            .end_chat
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
        appear_type: match phase.appear_type {
            nro_content::LegacyAppearType::Default => WorldBossAppearType::Default,
            nro_content::LegacyAppearType::AppearWithAnother => {
                WorldBossAppearType::AppearWithAnother
            }
            nro_content::LegacyAppearType::AnotherLevel => WorldBossAppearType::AnotherLevel,
            nro_content::LegacyAppearType::CallByAnother => WorldBossAppearType::CallByAnother,
        },
        companion_ids: phase.companions.to_vec(),
    })
}

fn project_skill_cooldown(skill: &LegacyBossSkill, level_cooldown_ms: u64) -> Option<u64> {
    if skill.cooldown_min_ms == LegacyBossSkill::USE_LEVEL_COOLDOWN_MS
        && skill.cooldown_max_ms == LegacyBossSkill::USE_LEVEL_COOLDOWN_MS
    {
        Some(level_cooldown_ms)
    } else {
        u64::try_from(skill.cooldown_min_ms).ok()
    }
}

pub(crate) fn project_all_skills(
    catalog: &GameCatalog,
    phase: &LegacyBossPhase,
) -> Vec<nro_world::WorldBossSkill> {
    phase
        .skills
        .iter()
        .filter_map(|skill| {
            let template_id = i16::try_from(skill.template_id).ok()?;
            let point = u8::try_from(skill.point).ok()?;
            let (template, level) =
                catalog.skill_level_any_class(SkillTemplateId(template_id), point)?;
            let cooldown = project_skill_cooldown(skill, level.cooldown_ms)?;
            Some(nro_world::WorldBossSkill {
                skill_id: level.skill_id,
                template_id: SkillTemplateId(template_id),
                point: skill.point,
                mana_use: level.mana_use,
                mana_use_type: template.mana_use_type,
                cooldown_ms: cooldown,
                weight: 10,
                damage_percent: i16::try_from(level.damage).unwrap_or(100),
            })
        })
        .collect()
}

fn project_skill(
    catalog: &GameCatalog,
    phase: &LegacyBossPhase,
) -> Result<(i16, u64), ProjectionError> {
    if phase.skills.is_empty() {
        return Ok((-1, 100));
    }
    phase
        .skills
        .iter()
        .find_map(|skill| {
            i16::try_from(skill.template_id)
                .ok()
                .zip(u8::try_from(skill.point).ok())
                .and_then(|(template_id, point)| {
                    catalog
                        .skill_level_any_class(SkillTemplateId(template_id), point)
                        .and_then(|(_, level)| {
                            project_skill_cooldown(skill, level.cooldown_ms)
                                .map(|cooldown| (level.skill_id, cooldown))
                        })
                })
        })
        .ok_or(ProjectionError::Invalid("phase skills do not resolve"))
}

fn optional_i16(value: Option<i32>, default: i16) -> Result<i16, ProjectionError> {
    value.map_or(Ok(default), |value| {
        i16::try_from(value)
            .map_err(|_| ProjectionError::Invalid("outfit value exceeds Java short"))
    })
}

fn optional_i8(value: Option<i32>, default: i8) -> Result<i8, ProjectionError> {
    value.map_or(Ok(default), |value| {
        i8::try_from(value).map_err(|_| ProjectionError::Invalid("outfit value exceeds Java byte"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn dr_kore_uses_fifty_million_hp_without_changing_android_19() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        for boss_id in [-31, -128] {
            let manifest = legacy.manifest_for_id(boss_id).unwrap();
            let definition = project_manifest(&catalog, manifest).unwrap();
            assert_eq!(definition.phases[0].max_hp, 50_000_000);
            assert_eq!(definition.phases[0].attack, 12_000);
            assert_eq!(definition.phases[0].max_mp, 31_072_002);
            let duplicate = duplicate_legacy_boss_definition(&catalog, boss_id, -25_000).unwrap();
            assert_eq!(duplicate.phases[0].max_hp, 50_000_000);
        }
        for boss_id in [-30, -127] {
            let manifest = legacy.manifest_for_id(boss_id).unwrap();
            let definition = project_manifest(&catalog, manifest).unwrap();
            assert_eq!(definition.phases[0].max_hp, 30_000_000);
        }
    }

    #[test]
    fn boss_base_vectors_preserve_64_bit_stats_and_legacy_validation() {
        static HP_VALUES: [i64; 11] = [
            0,
            1,
            2,
            3,
            100,
            500_000,
            2_147_483_646,
            2_147_483_647,
            2_147_483_648,
            9_000_000_000,
            i64::MAX,
        ];
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut phase = legacy
            .manifests()
            .iter()
            .find(|manifest| manifest.legacy_id == -15)
            .unwrap()
            .phases[0]
            .clone();
        let fixture = include_str!("../../nro-world/testdata/boss_base_java.tsv");
        let mut checked = 0;
        for row in fixture.lines().skip(1) {
            let fields = row
                .split('\t')
                .map(|field| field.parse::<i64>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(fields.len(), 12, "{row}");
            let index = HP_VALUES.iter().position(|hp| *hp == fields[0]).unwrap();
            phase.hp = &HP_VALUES[index..=index];
            phase.attack = fields[1];
            let projected = project_phase(&catalog, &phase, MapId(144), 60);
            if fields[4] == 0 {
                assert!(
                    matches!(projected, Err(ProjectionError::Invalid(_))),
                    "{row}"
                );
            } else {
                let projected = projected.unwrap();
                assert_eq!(
                    (projected.max_hp, projected.max_mp, projected.attack),
                    (fields[0], fields[6], fields[1]),
                    "{row}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 330);
        phase.hp = &[];
        assert!(matches!(
            project_phase(&catalog, &phase, MapId(144), 60),
            Err(ProjectionError::Invalid(_))
        ));
        phase.hp = &[0, 100];
        assert!(matches!(
            project_phase(&catalog, &phase, MapId(144), 60),
            Err(ProjectionError::Invalid(_))
        ));
    }

    #[test]
    fn boss_java_reference_zero_short_and_level_default_cooldowns() {
        static SKILLS: [LegacyBossSkill; 4] = [
            LegacyBossSkill {
                template_id: 13,
                point: 1,
                cooldown_min_ms: 0,
                cooldown_max_ms: 0,
            },
            LegacyBossSkill {
                template_id: 13,
                point: 1,
                cooldown_min_ms: 1,
                cooldown_max_ms: 1,
            },
            LegacyBossSkill {
                template_id: 13,
                point: 1,
                cooldown_min_ms: 49,
                cooldown_max_ms: 49,
            },
            LegacyBossSkill {
                template_id: 13,
                point: 1,
                cooldown_min_ms: -1,
                cooldown_max_ms: -1,
            },
        ];
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut phase = legacy.manifest_for_id(-15).unwrap().phases[0].clone();
        phase.skills = &SKILLS;
        let (_, level) = catalog
            .skill_level_any_class(SkillTemplateId(13), 1)
            .unwrap();
        let projected = project_all_skills(&catalog, &phase);
        assert_eq!(
            projected
                .iter()
                .map(|skill| skill.cooldown_ms)
                .collect::<Vec<_>>(),
            [0, 1, 49, level.cooldown_ms]
        );
        assert_eq!(
            project_skill(&catalog, &phase).unwrap(),
            (level.skill_id, 0)
        );
        phase.skills = &SKILLS[3..];
        assert_eq!(
            project_skill(&catalog, &phase).unwrap(),
            (level.skill_id, level.cooldown_ms)
        );
    }

    #[test]
    fn boss_java_reference_awn_clan_generated_skills_project_all_slots() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let fixture = include_str!("../../nro-world/testdata/awn_clan_skills_java.tsv");
        let mut checked = 0;
        for boss_id in [-182, -181, -180, -179, -178] {
            let phase = &legacy.manifest_for_id(boss_id).unwrap().phases[0];
            let projected = project_all_skills(&catalog, phase);
            assert_eq!(projected.len(), 42, "{boss_id}");
            for row in fixture.lines().skip(1) {
                let fields = row.split('\t').collect::<Vec<_>>();
                if fields[1].parse::<i32>().unwrap() != boss_id {
                    continue;
                }
                let slot = fields[2].parse::<usize>().unwrap();
                let template_id = fields[3].parse::<i16>().unwrap();
                let point = fields[4].parse::<u8>().unwrap();
                let (_, level) = catalog
                    .skill_level_any_class(SkillTemplateId(template_id), point)
                    .unwrap();
                let skill = projected[slot];
                assert_eq!(
                    (
                        skill.template_id.0,
                        skill.point,
                        skill.skill_id,
                        skill.cooldown_ms
                    ),
                    (
                        template_id,
                        i32::from(point),
                        level.skill_id,
                        fields[5].parse::<u64>().unwrap()
                    ),
                    "{row}"
                );
                checked += 1;
            }
            assert_eq!(
                project_skill(&catalog, phase).unwrap(),
                (projected[0].skill_id, projected[0].cooldown_ms)
            );
        }
        assert_eq!(checked, 210);
    }

    #[test]
    fn boss_java_reference_mana_catalog_projection() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut checked = 0;
        for manifest in legacy.manifests() {
            for phase in manifest.phases {
                for skill in project_all_skills(&catalog, &phase) {
                    let (template, level) = catalog
                        .skill_level_any_class(
                            skill.template_id,
                            u8::try_from(skill.point).unwrap(),
                        )
                        .unwrap();
                    assert_eq!(
                        (skill.mana_use, skill.mana_use_type),
                        (level.mana_use, template.mana_use_type),
                        "{}: {}: {}",
                        manifest.legacy_id,
                        phase.source_key,
                        skill.skill_id
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 658);
    }

    #[test]
    fn boss_java_reference_restored_static_skill_catalog_projection() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut checked_phases = 0;
        let mut checked_slots = 0;
        for manifest in legacy.manifests() {
            for phase in manifest.phases {
                if !phase
                    .skills
                    .iter()
                    .any(|skill| skill.cooldown_min_ms == LegacyBossSkill::USE_LEVEL_COOLDOWN_MS)
                {
                    continue;
                }
                let projected = project_all_skills(&catalog, phase);
                assert_eq!(
                    projected.len(),
                    phase.skills.len(),
                    "{}: {}",
                    manifest.legacy_id,
                    phase.source_key
                );
                for (source, skill) in phase.skills.iter().zip(&projected) {
                    if source.cooldown_min_ms != LegacyBossSkill::USE_LEVEL_COOLDOWN_MS {
                        continue;
                    }
                    let template_id = i16::try_from(source.template_id).unwrap();
                    let point = u8::try_from(source.point).unwrap();
                    let (_, level) = catalog
                        .skill_level_any_class(SkillTemplateId(template_id), point)
                        .unwrap();
                    assert_eq!(
                        (
                            skill.template_id.0,
                            skill.point,
                            skill.skill_id,
                            skill.cooldown_ms
                        ),
                        (template_id, source.point, level.skill_id, level.cooldown_ms)
                    );
                    checked_slots += 1;
                }
                assert_eq!(
                    project_skill(&catalog, phase).unwrap(),
                    (projected[0].skill_id, projected[0].cooldown_ms)
                );
                checked_phases += 1;
            }
        }
        assert_eq!((checked_phases, checked_slots), (47, 658));
    }

    #[test]
    fn ginyu_force_bootstrap_spawns_all_members_with_each_leader() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        for leader_id in [-27, -125, -148, -315] {
            let mut world = World::from_catalog(&catalog).unwrap();
            let report = bootstrap_world_bosses(&mut world, &catalog, &[leader_id]);
            assert_eq!(report.spawned, 1, "leader {leader_id}");
            assert_eq!(world.boss_count(), 5, "leader {leader_id}");
            let location = world.boss_location_of(leader_id).unwrap();
            assert!(location.zone_id.0 >= 2);
            let manifest = legacy.manifest_for_id(leader_id).unwrap();
            for &companion_id in manifest.phases[0].companions {
                assert_eq!(
                    world.boss_location_of(companion_id),
                    Some(location),
                    "leader {leader_id}, companion {companion_id}"
                );
            }
        }
    }

    #[test]
    fn ginyu_force_catalog_companions_follow_each_candidate_map() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        for leader_id in [-27, -125, -148, -315] {
            let mut world = World::from_catalog(&catalog).unwrap();
            bootstrap_world_bosses(&mut world, &catalog, &[leader_id]);
            let manifest = legacy.manifest_for_id(leader_id).unwrap();
            for &raw_map_id in manifest.phases[0].map_ids {
                let map_id = MapId(i16::try_from(raw_map_id).unwrap());
                if !catalog.maps.contains_key(&map_id) {
                    continue;
                }
                world
                    .execute(WorldCommand::DespawnBoss { boss_id: leader_id })
                    .unwrap();
                let response = world
                    .execute(WorldCommand::SpawnBoss {
                        boss_id: leader_id,
                        map_id,
                        preferred_zone: preferred_spawn_zone(&catalog, manifest, map_id),
                        position: None,
                    })
                    .unwrap();
                assert_eq!(
                    world.boss_count(),
                    5,
                    "leader {leader_id}, map {raw_map_id}"
                );
                for &companion_id in manifest.phases[0].companions {
                    assert_eq!(
                        world.boss_location_of(companion_id),
                        response.location,
                        "leader {leader_id}, map {raw_map_id}, companion {companion_id}"
                    );
                }
            }
        }
    }

    #[test]
    fn super_admin_auto_spawns_on_its_allowed_map_and_zone() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let boss_id = -241003;
        let manifest = legacy.manifest_for_id(boss_id).unwrap();
        let mut world = World::from_catalog(&catalog).unwrap();

        let report = bootstrap_world_bosses(&mut world, &catalog, &[boss_id]);

        assert_eq!(report.requested_spawns, 1);
        assert_eq!(report.spawned, 1, "{:?}", report.warnings);
        assert_eq!(world.boss_count(), 1);
        assert_eq!(report.instance_canonical_map.get(&boss_id), Some(&boss_id));
        let location = world.boss_location_of(boss_id).unwrap();
        assert!(
            manifest.phases[0]
                .map_ids
                .contains(&i32::from(location.map_id.0))
        );
        assert!(location.zone_id.0 >= 2);
        assert!(location.zone_id.0 < catalog.maps[&location.map_id].zones);
        let definition = duplicate_legacy_boss_definition(&catalog, boss_id, boss_id).unwrap();
        assert_eq!(definition.phases[0].respawn_delay_ms, u64::MAX);
        assert_eq!(
            manifest.phases[0].rest_seconds as u64 * 1_000,
            SUPER_ADMIN_RESPAWN_DELAY_MS
        );
    }

    #[test]
    fn super_admin_random_spawn_covers_its_maps_and_zones_without_repeating_the_last_map() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let allowed_maps: HashSet<_> = [5, 13, 20, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38]
            .into_iter()
            .map(MapId)
            .collect();
        for previous_map in [None, Some(MapId(5))] {
            let mut seen_maps = HashSet::new();
            let mut seen_locations = HashSet::new();
            for seed in 0..2_048_u64 {
                let (map_id, zone_id) = super_admin_spawn_location(
                    &catalog,
                    previous_map,
                    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15),
                )
                .unwrap();
                assert!(allowed_maps.contains(&map_id));
                assert_ne!(Some(map_id), previous_map);
                assert!((2..catalog.maps[&map_id].zones).contains(&zone_id.0));
                seen_maps.insert(map_id);
                seen_locations.insert((map_id, zone_id));
            }
            assert_eq!(
                seen_maps.len(),
                allowed_maps.len() - usize::from(previous_map.is_some())
            );
            assert!(seen_locations.len() > seen_maps.len());
        }
        catalog.maps.retain(|map_id, _| *map_id == MapId(5));
        catalog.maps.get_mut(&MapId(5)).unwrap().zones = 1;
        assert_eq!(
            super_admin_spawn_location(&catalog, Some(MapId(5)), 99),
            Some((MapId(5), ZoneId(0)))
        );
        catalog.maps.get_mut(&MapId(5)).unwrap().zones = 0;
        assert_eq!(super_admin_spawn_location(&catalog, None, 0), None);
        assert_eq!(
            super_admin_spawn_location(&GameCatalog::default(), None, 0),
            None
        );
    }

    #[test]
    fn real_catalog_registers_and_spawns_the_default_world_boss_roster() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut world = World::from_catalog(&catalog).unwrap();
        let spawn_ids = [
            -28, -31, -37, -20, -21, -22, -33, -29, -100, -101, -1, -2, -203, -502, -320, -321,
            -366,
        ];

        let report = bootstrap_world_bosses(&mut world, &catalog, &spawn_ids);

        assert_eq!(report.manifests, 337);
        assert!(report.registered >= 100);
        assert_eq!(report.requested_spawns, spawn_ids.len());
        assert_eq!(report.spawned, 84);
        assert!(world.boss_count() >= spawn_ids.len());
        assert_eq!(world.registered_boss_count(), report.registered);
    }

    #[test]
    fn nappa_fifteen_instances_have_unique_ids_and_valid_maps_and_zones() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut world = World::from_catalog(&catalog).unwrap();
        let nappa_ids = [-20, -21, -22];

        let report = bootstrap_world_bosses(&mut world, &catalog, &nappa_ids);

        assert_eq!(report.requested_spawns, 3);
        assert_eq!(report.spawned, 15); // 5 Kuku + 5 MapDauDinh + 5 Rambo
        assert_eq!(world.boss_count(), 15);

        let mut instance_ids = HashSet::new();
        let mut kuku_count = 0;
        let mut map_count = 0;
        let mut rambo_count = 0;

        let kuku_maps = [68, 69, 70, 71, 72];
        let map_dau_dinh_maps = [63, 64, 65, 66, 67];
        let rambo_maps = [74, 75, 76, 77];

        for (runtime_id, canonical_id) in &report.instance_canonical_map {
            assert!(
                instance_ids.insert(*runtime_id),
                "Duplicate instance ID {runtime_id}"
            );
            match *canonical_id {
                -20 => {
                    kuku_count += 1;
                }
                -21 => {
                    map_count += 1;
                }
                -22 => {
                    rambo_count += 1;
                }
                _ => panic!("Unexpected canonical ID {canonical_id}"),
            }
        }
        assert_eq!(kuku_count, 5);
        assert_eq!(map_count, 5);
        assert_eq!(rambo_count, 5);

        // Verify zones >= 2 and valid candidate maps for all 15 instances
        for (runtime_id, canonical_id) in &report.instance_canonical_map {
            let zone_key = world
                .boss_location_of(*runtime_id)
                .expect("Boss location missing");
            assert!(
                zone_key.zone_id.0 >= 2,
                "Boss spawned in disabled zone 0/1: zone {}",
                zone_key.zone_id.0
            );
            match *canonical_id {
                -20 => assert!(
                    kuku_maps.contains(&zone_key.map_id.0),
                    "Kuku on invalid map {}",
                    zone_key.map_id.0
                ),
                -21 => assert!(
                    map_dau_dinh_maps.contains(&zone_key.map_id.0),
                    "MapDauDinh on invalid map {}",
                    zone_key.map_id.0
                ),
                -22 => assert!(
                    rambo_maps.contains(&zone_key.map_id.0),
                    "Rambo on invalid map {}",
                    zone_key.map_id.0
                ),
                _ => {}
            }
        }
    }

    #[test]
    fn broly_four_instances_per_map_across_all_candidate_maps() {
        let dump = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut world = World::from_catalog(&catalog).unwrap();
        let broly_id = [-1];

        let report = bootstrap_world_bosses(&mut world, &catalog, &broly_id);

        assert_eq!(report.requested_spawns, 1);
        // 14 candidate maps * 4 instances per map = 56 instances
        assert_eq!(report.spawned, 56);
        assert_eq!(world.boss_count(), 56);

        let mut maps_counter = std::collections::HashMap::new();
        for (runtime_id, &canonical_id) in &report.instance_canonical_map {
            assert_eq!(canonical_id, -1);
            let loc = world
                .boss_location_of(*runtime_id)
                .expect("Broly location missing");
            *maps_counter.entry(loc.map_id.0).or_insert(0usize) += 1;
        }

        // Each candidate map must have exactly 4 Brolys
        assert_eq!(maps_counter.len(), 14);
        for (&map_id, &count) in &maps_counter {
            assert_eq!(count, 4, "Map {map_id} does not have exactly 4 Brolys");
        }
    }
}
