use crate::logging::{self, Level};
use nro_data::GameCatalog;
use nro_world::{WorldCommand, WorldEvent, WorldHandle, WorldResponse};
use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const ADMIN_BOSS_STATUS_INTERVAL: Duration = Duration::from_secs(2);

pub(crate) struct AdminBossSnapshot {
    pub id: i32,
    pub name: String,
    pub icon_id: Option<i32>,
    pub map_id: i16,
    pub map_name: String,
    pub zone_id: i16,
    pub x: i16,
    pub y: i16,
    pub phase: usize,
    pub hp: i64,
    pub max_hp: i64,
}

pub(crate) fn spawn_admin_boss_status_runtime(
    world: WorldHandle,
    catalog: Arc<GameCatalog>,
    data_directory: PathBuf,
    registered_bosses: usize,
    running: Arc<AtomicBool>,
) -> Result<thread::JoinHandle<()>, io::Error> {
    thread::Builder::new()
        .name("nro-admin-boss-status".to_owned())
        .spawn(move || {
            let runtime_directory = data_directory.join("runtime");
            let icon_directory = data_directory.join("icon").join("x1");
            let status_path = runtime_directory.join("bosses.json");
            let mut icon_cache: std::collections::HashMap<(i16, String), Option<i32>> =
                std::collections::HashMap::new();
            while running.load(Ordering::Acquire) {
                match world.execute(WorldCommand::InspectBosses) {
                    Ok(response) => {
                        let bosses = admin_boss_snapshots_cached(
                            &catalog,
                            &icon_directory,
                            &response,
                            &mut icon_cache,
                        );
                        let body = encode_admin_boss_status(
                            true,
                            super::unix_time_millis(),
                            registered_bosses,
                            &bosses,
                        );
                        if let Err(error) = write_admin_boss_status(&status_path, &body) {
                            logging::event(
                                Level::Warn,
                                "admin",
                                "boss_status_write_failed",
                                &[("error", error.to_string())],
                            );
                        }
                    }
                    Err(error) => logging::event(
                        Level::Warn,
                        "admin",
                        "boss_status_query_failed",
                        &[("error", error.to_string())],
                    ),
                }
                thread::sleep(ADMIN_BOSS_STATUS_INTERVAL);
            }

            let offline =
                encode_admin_boss_status(false, super::unix_time_millis(), registered_bosses, &[]);
            let _ = write_admin_boss_status(&status_path, &offline);
        })
}

fn admin_boss_snapshots_cached(
    catalog: &GameCatalog,
    icon_directory: &Path,
    response: &WorldResponse,
    icon_cache: &mut std::collections::HashMap<(i16, String), Option<i32>>,
) -> Vec<AdminBossSnapshot> {
    let mut bosses = response
        .updates
        .iter()
        .filter_map(|update| match &update.event {
            WorldEvent::BossJoined {
                boss_id,
                zone,
                position,
                name,
                head,
                phase_index,
                hp,
                max_hp,
                ..
            } => {
                let cache_key = (*head, name.clone());
                let icon_id = *icon_cache
                    .entry(cache_key)
                    .or_insert_with(|| resolve_boss_icon_id(catalog, icon_directory, *head, name));
                Some(AdminBossSnapshot {
                    id: *boss_id,
                    name: name.clone(),
                    icon_id,
                    map_id: zone.map_id.0,
                    map_name: catalog.maps.get(&zone.map_id).map_or_else(
                        || format!("Bản đồ {}", zone.map_id.0),
                        |map| map.name.clone(),
                    ),
                    zone_id: zone.zone_id.0,
                    x: position.x,
                    y: position.y,
                    phase: phase_index.saturating_add(1),
                    hp: *hp,
                    max_hp: *max_hp,
                })
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    bosses.sort_unstable_by(|left, right| {
        (left.map_id, left.zone_id, left.id).cmp(&(right.map_id, right.zone_id, right.id))
    });
    bosses
}

pub(super) fn resolve_boss_icon_id(
    catalog: &GameCatalog,
    icon_directory: &Path,
    head: i16,
    name: &str,
) -> Option<i32> {
    let head_id = i32::from(head);
    let has_icon_file = |icon_id: i32| {
        if icon_id <= 0 {
            return false;
        }
        let file = format!("{icon_id}.png");
        icon_directory
            .parent()
            .is_some_and(|parent| parent.join("x4").join(&file).is_file())
            || icon_directory.join(&file).is_file()
    };
    if let Some(override_icon) = crate::farm_info::boss_avatar_override(head_id, name)
        && has_icon_file(override_icon)
    {
        return Some(override_icon);
    }
    if head_id < 0 {
        return None;
    }
    if let Some(id) = catalog
        .head_avatars
        .get(&head_id)
        .copied()
        .filter(|&id| has_icon_file(id))
    {
        return Some(id);
    }
    let normalized_name = name.trim().to_lowercase();
    let costume_icon = catalog
        .items
        .values()
        .filter(|item| i32::from(item.head) == head_id)
        .filter(|item| {
            normalized_name.is_empty()
                || item.name.to_lowercase().contains(&normalized_name)
                || item.description.to_lowercase().contains(&normalized_name)
        })
        .map(|item| i32::from(item.icon_id))
        .min();
    let npc_avatar = catalog
        .npcs
        .values()
        .filter(|npc| i32::from(npc.head) == head_id && npc.avatar > 0)
        .map(|npc| i32::from(npc.avatar))
        .min();
    let part_icon = catalog
        .parts
        .get(&head_id)
        .and_then(|part| first_part_image_id(&part.data));

    let detector = catalog
        .items
        .get(&nro_domain::ItemTemplateId(1765))
        .map(|item| i32::from(item.icon_id));
    [costume_icon, npc_avatar, part_icon, detector]
        .into_iter()
        .flatten()
        .find(|icon_id| has_icon_file(*icon_id))
}

fn first_part_image_id(data: &str) -> Option<i32> {
    let value = data
        .trim_start_matches(|character: char| character == '[' || character.is_ascii_whitespace());
    let end = value
        .find(|character: char| !character.is_ascii_digit() && character != '-')
        .unwrap_or(value.len());
    value.get(..end)?.parse().ok()
}

fn encode_admin_boss_status(
    online: bool,
    updated_at_ms: u64,
    registered_bosses: usize,
    bosses: &[AdminBossSnapshot],
) -> String {
    let mut body = format!(
        r#"{{"success":true,"online":{online},"updated_at_ms":{updated_at_ms},"registered_bosses":{registered_bosses},"bosses":["#
    );
    for (index, boss) in bosses.iter().enumerate() {
        if index > 0 {
            body.push(',');
        }
        let icon_id = boss
            .icon_id
            .map_or_else(|| "null".to_owned(), |icon_id| icon_id.to_string());
        let _ = write!(
            body,
            r#"{{"id":{},"name":"{}","icon_id":{},"map_id":{},"map_name":"{}","zone_id":{},"x":{},"y":{},"phase":{},"hp":{},"max_hp":{}}}"#,
            boss.id,
            super::json_escape_runtime(&boss.name),
            icon_id,
            boss.map_id,
            super::json_escape_runtime(&boss.map_name),
            boss.zone_id,
            boss.x,
            boss.y,
            boss.phase,
            boss.hp,
            boss.max_hp,
        );
    }
    body.push_str("]}");
    body
}

pub(crate) fn write_admin_boss_status(path: &Path, body: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_a_real_boss_portrait_from_the_game_catalog() {
        let data_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data_directory).unwrap();
        let icon_directory = data_directory.join("icon").join("x1");

        assert_eq!(
            resolve_boss_icon_id(&catalog, &icon_directory, 326, "Siêu Bojack"),
            Some(3372)
        );
    }

    #[test]
    fn boss_radar_portraits_are_backed_by_the_game_catalog() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        for (head, name, icon) in [
            (550, "Black Goku", 6102),
            (553, "Super Black Goku", 6101),
            (180, "Tiểu đội trưởng", 3777),
            (168, "Số 4", 3775),
            (189, "Fide đại ca 3", 3007),
            (234, "Xên Hoàn Thiện", 4426),
            (162, "Rambo", 2120),
            (237, "Pic", 1361),
            (317, "Cooler", 3145),
            (320, "Cooler 2", 3177),
            (1704, "Rồng Nhí", 14777),
            (1725, "Sơn Tinh", 3115),
            (1728, "Thủy Tinh", 3116),
        ] {
            assert_eq!(
                resolve_boss_icon_id(&catalog, &data.join("icon/x1"), head, name),
                Some(icon),
                "{name}"
            );
        }
    }

    #[test]
    fn resolves_broly_super_broly_and_cumber_overrides_against_real_x4_icons() {
        let data_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let icon_directory = data_directory.join("icon").join("x1");
        let catalog = GameCatalog::default();

        assert_eq!(
            resolve_boss_icon_id(&catalog, &icon_directory, 291, "Broly"),
            Some(2893)
        );
        assert_eq!(
            resolve_boss_icon_id(&catalog, &icon_directory, 294, "Super Broly"),
            Some(2924)
        );
        assert_eq!(
            resolve_boss_icon_id(&catalog, &icon_directory, 1311, "Cumber"),
            Some(11529)
        );
        assert_eq!(
            resolve_boss_icon_id(&catalog, &icon_directory, 1314, "Super Cumber"),
            Some(11530)
        );
    }

    #[test]
    fn boss_status_json_includes_icon_map_name_and_zone() {
        let body = encode_admin_boss_status(
            true,
            123,
            1,
            &[AdminBossSnapshot {
                id: -321,
                name: "Siêu Bojack".to_owned(),
                icon_id: Some(3372),
                map_id: 3,
                map_name: "Rừng nấm".to_owned(),
                zone_id: 2,
                x: 372,
                y: 408,
                phase: 1,
                hp: 220_000_000,
                max_hp: 220_000_000,
            }],
        );

        assert!(body.contains(r#""icon_id":3372"#));
        assert!(body.contains(r#""map_name":"Rừng nấm""#));
        assert!(body.contains(r#""zone_id":2"#));
    }
}
