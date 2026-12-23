use crate::task_packets::transform_task_map;
use nro_data::{GameCatalog, Waypoint};
use nro_domain::{Gender, MainTaskProgress, MapId, PlayerSnapshot, Position};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::OnceLock;

const TILE_SIZE: i32 = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskDirectionContext {
    pub map_id: MapId,
    pub gender: Gender,
    pub main_task: MainTaskProgress,
}

impl From<&PlayerSnapshot> for TaskDirectionContext {
    fn from(player: &PlayerSnapshot) -> Self {
        Self {
            map_id: player.map_id,
            gender: player.gender,
            main_task: player.main_task,
        }
    }
}

const WAYPOINT_SEQUENCES: &[&[i16]] = &[
    &[21, 0],
    &[22, 7],
    &[23, 13],
    &[84, 24],
    &[84, 25],
    &[84, 26],
    &[19, 109],
    &[42, 0, 1, 2, 3, 4, 5, 6],
    &[3, 27, 28, 29, 30],
    &[2, 24],
    &[1, 47],
    &[5, 29],
    &[43, 7, 8, 9, 11, 12, 13, 10],
    &[11, 31, 32, 33, 34],
    &[9, 25],
    &[13, 33],
    &[52, 44, 14, 15, 16, 17, 18, 20, 19],
    &[17, 35, 36, 37, 38],
    &[16, 26],
    &[20, 37],
    &[
        68, 69, 70, 71, 72, 64, 65, 63, 66, 67, 73, 74, 75, 76, 77, 81, 82, 83, 79, 80, 105,
    ],
    &[102, 92, 93, 94, 96, 97, 98, 99, 100, 103],
    &[109, 108, 107, 110, 106],
    &[109, 105],
    &[109, 106],
    &[106, 107],
    &[108, 105],
    &[131, 132, 133],
    &[80, 105],
    &[47, 46, 45],
    &[160, 161, 162, 163],
];

const NPC_ROUTES: &[(i16, i16)] = &[
    (24, 25),
    (25, 24),
    (24, 26),
    (26, 24),
    (25, 26),
    (26, 25),
    (24, 84),
    (25, 84),
    (26, 84),
    (19, 68),
    (68, 19),
    (80, 131),
    (19, 109),
    (27, 102),
    (28, 102),
    (29, 102),
    (102, 24),
];

#[must_use]
pub fn task_direction_hint(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    data_directory: &Path,
) -> Position {
    task_direction_hint_with_map_width(catalog, player, |map_id| {
        map_width_pixels(data_directory, map_id)
    })
}

#[must_use]
pub fn task_direction_hint_with_map_width(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    map_width: impl FnOnce(MapId) -> Option<i32>,
) -> Position {
    TaskDirectionContext::from(player).hint_with_map_width(catalog, map_width)
}

impl TaskDirectionContext {
    #[must_use]
    pub fn hint_with_map_width(
        self,
        catalog: &GameCatalog,
        map_width: impl FnOnce(MapId) -> Option<i32>,
    ) -> Position {
        let Some(task) = catalog.tasks.get(&self.main_task.id) else {
            return Position { x: 0, y: 0 };
        };
        let Some(sub_task) = task.sub_tasks.get(usize::from(self.main_task.index)) else {
            return Position { x: 0, y: 0 };
        };
        let target_map = MapId(transform_task_map(sub_task.map_id, self.gender));
        let Some(next_map) = next_map_toward(self.map_id, target_map) else {
            return fallback_hint(self.map_id);
        };
        let Some(map) = catalog.maps.get(&self.map_id) else {
            return Position { x: 0, y: 0 };
        };
        let Some(waypoint) = map
            .waypoints
            .iter()
            .find(|waypoint| waypoint.target_map_id == next_map)
        else {
            return fallback_hint(self.map_id);
        };
        waypoint_hint(self.map_id, waypoint, map_width)
    }
}

fn next_map_toward(start: MapId, target: MapId) -> Option<MapId> {
    static ROUTES: OnceLock<HashMap<(i16, i16), i16>> = OnceLock::new();
    let routes = ROUTES.get_or_init(|| {
        let graph = direction_graph();
        let mut routes = HashMap::new();
        for &start in graph.keys() {
            let mut visited = HashSet::from([start]);
            let mut queue = VecDeque::new();
            for next in graph.get(&start).into_iter().flatten().copied() {
                if visited.insert(next) {
                    queue.push_back((next, next));
                }
            }
            while let Some((map_id, first_hop)) = queue.pop_front() {
                routes.insert((start, map_id), first_hop);
                for next in graph.get(&map_id).into_iter().flatten().copied() {
                    if visited.insert(next) {
                        queue.push_back((next, first_hop));
                    }
                }
            }
        }
        routes
    });
    routes.get(&(start.0, target.0)).copied().map(MapId)
}

fn direction_graph() -> HashMap<i16, Vec<i16>> {
    let mut graph = HashMap::<i16, Vec<i16>>::new();
    for sequence in WAYPOINT_SEQUENCES {
        for pair in sequence.windows(2) {
            add_edge(&mut graph, pair[0], pair[1]);
            add_edge(&mut graph, pair[1], pair[0]);
        }
    }
    for &(start, target) in NPC_ROUTES {
        add_edge(&mut graph, start, target);
    }
    graph
}

fn add_edge(graph: &mut HashMap<i16, Vec<i16>>, start: i16, target: i16) {
    let targets = graph.entry(start).or_default();
    if !targets.contains(&target) {
        targets.push(target);
    }
}

fn waypoint_hint(
    map_id: MapId,
    waypoint: &Waypoint,
    map_width: impl FnOnce(MapId) -> Option<i32>,
) -> Position {
    if matches!(map_id.0, 21..=23) {
        return Position { x: 0, y: 0 };
    }
    let Some(map_width) = map_width(map_id) else {
        return fallback_hint(map_id);
    };
    let half_width = map_width / 2;
    let x = if waypoint.is_enter {
        match i32::from(waypoint.max_x).cmp(&half_width) {
            Ordering::Equal => map_width - (i32::from(waypoint.min_x) + 60),
            Ordering::Less => map_width - (i32::from(waypoint.min_x) + 660),
            Ordering::Greater => map_width - 300,
        }
    } else if i32::from(waypoint.max_x) < half_width {
        60
    } else {
        map_width - 60
    };
    Position {
        x: clamp_i16(x),
        y: waypoint.max_y,
    }
}

fn map_width_pixels(data_directory: &Path, map_id: MapId) -> Option<i32> {
    let bytes = std::fs::read(
        data_directory
            .join("map")
            .join("tile_map_data")
            .join(map_id.0.to_string()),
    )
    .ok()?;
    bytes.first().map(|width| i32::from(*width) * TILE_SIZE)
}

fn fallback_hint(map_id: MapId) -> Position {
    if matches!(map_id.0, 45 | 46) {
        Position { x: 276, y: 528 }
    } else {
        Position { x: 0, y: 0 }
    }
}

fn clamp_i16(value: i32) -> i16 {
    let clamped = value.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
    i16::try_from(clamped).expect("clamped value always fits i16")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::{TaskMainTemplate, TaskSubTemplate};
    use nro_domain::{AccountId, Gender, MainTaskProgress};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::path::PathBuf;

    #[test]
    fn task_direction_context_copies_only_the_current_navigation_fields() {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "context".to_owned(),
                gender: Gender::Saiyan,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.map_id = MapId(46);
        player.main_task = MainTaskProgress {
            id: 99,
            index: 2,
            count: 17,
            last_updated_at_ms: 123,
        };
        let context = TaskDirectionContext::from(&player);
        assert_eq!(context.map_id, player.map_id);
        assert_eq!(context.gender, player.gender);
        assert_eq!(context.main_task, player.main_task);
        player.map_id = MapId(0);
        player.main_task.count = 999;
        assert_eq!(context.map_id, MapId(46));
        assert_eq!(context.main_task.count, 17);
        assert_eq!(
            context.hint_with_map_width(&GameCatalog::default(), |_| panic!(
                "missing task needs no IO"
            )),
            Position { x: 0, y: 0 }
        );
    }

    #[test]
    fn cached_routes_match_ordered_breadth_first_search_for_every_pair() {
        let graph = direction_graph();
        let mut nodes: HashSet<_> = graph.keys().copied().collect();
        nodes.extend(graph.values().flatten().copied());
        nodes.extend([-1, 30000]);
        for &start in &nodes {
            let mut expected = HashMap::new();
            let mut visited = HashSet::from([start]);
            let mut pending = VecDeque::new();
            for &next in graph.get(&start).into_iter().flatten() {
                if visited.insert(next) {
                    pending.push_back((next, next));
                }
            }
            while let Some((map_id, first_hop)) = pending.pop_front() {
                expected.insert(map_id, MapId(first_hop));
                for &next in graph.get(&map_id).into_iter().flatten() {
                    if visited.insert(next) {
                        pending.push_back((next, first_hop));
                    }
                }
            }
            for &target in &nodes {
                assert_eq!(
                    next_map_toward(MapId(start), MapId(target)),
                    expected.get(&target).copied(),
                    "{start}->{target}"
                );
            }
        }
    }

    #[test]
    fn cached_width_callback_keeps_waypoint_and_missing_asset_fallbacks() {
        let mut waypoint = Waypoint {
            name: String::new(),
            min_x: 0,
            min_y: 0,
            max_x: 24,
            max_y: 432,
            is_enter: false,
            is_offline: false,
            target_map_id: MapId(1),
            target_position: Position { x: 0, y: 0 },
        };
        assert_eq!(
            waypoint_hint(MapId(0), &waypoint, |_| Some(1_000)),
            Position { x: 60, y: 432 }
        );
        waypoint.max_x = 976;
        assert_eq!(
            waypoint_hint(MapId(0), &waypoint, |_| Some(1_000)),
            Position { x: 940, y: 432 }
        );
        assert_eq!(
            waypoint_hint(MapId(46), &waypoint, |_| None),
            fallback_hint(MapId(46))
        );
        assert_eq!(
            waypoint_hint(MapId(21), &waypoint, |_| panic!(
                "home maps do not need asset IO"
            )),
            Position { x: 0, y: 0 }
        );
    }

    #[test]
    #[ignore = "requires external binary asset pack"]
    fn java_task_direction_uses_the_next_waypoint_and_special_fallback() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        catalog.tasks.insert(
            99,
            TaskMainTemplate {
                id: 99,
                name: "Direction fixture".to_owned(),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: vec![TaskSubTemplate {
                    name: "Go to map 1".to_owned(),
                    max_count: 1,
                    notify: String::new(),
                    npc_id: -1,
                    map_id: 1,
                }],
            },
        );
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "direction".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.map_id = MapId(0);
        player.main_task = MainTaskProgress {
            id: 99,
            index: 0,
            count: 0,
            last_updated_at_ms: 0,
        };

        let hint = task_direction_hint(&catalog, &player, &data);
        assert_ne!(hint, Position { x: 0, y: 0 });

        catalog.tasks.get_mut(&99).unwrap().sub_tasks[0].map_id = 46;
        player.map_id = MapId(46);
        assert_eq!(
            task_direction_hint(&catalog, &player, &data),
            Position { x: 276, y: 528 }
        );
    }

    #[test]
    fn java_home_maps_and_npc_routes_keep_the_zero_hint() {
        assert_eq!(next_map_toward(MapId(24), MapId(26)), Some(MapId(26)));
        assert_eq!(fallback_hint(MapId(21)), Position { x: 0, y: 0 });
    }
}
