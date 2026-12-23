use crate::{
    clock::Instant,
    gameplay::teleport_to,
    network::NetworkSession,
    protocol::{build_confirm_npc, build_open_npc, build_return_home},
    state::{GameState, Waypoint},
};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

/// C# `XmapController.ShowXmapMenu` (`Game1/AssemblyCSharp.Mod.Xmap/XmapController.cs:120-136`).
pub struct MapGroupSpec {
    pub name: &'static str,
    pub maps: &'static [i32],
}

pub const XMAP_GROUPS: &[MapGroupSpec] = &[
    MapGroupSpec {
        name: "Trái đất",
        maps: &[42, 21, 0, 1, 2, 3, 4, 5, 6, 27, 28, 29, 30, 47, 24],
    },
    MapGroupSpec {
        name: "Namec",
        maps: &[43, 22, 7, 8, 9, 11, 12, 13, 10, 31, 32, 33, 34, 25],
    },
    MapGroupSpec {
        name: "Xayda",
        maps: &[
            44, 23, 14, 15, 16, 17, 18, 20, 19, 35, 36, 37, 38, 26, 52, 84,
        ],
    },
    MapGroupSpec {
        name: "Nappa",
        maps: &[
            68, 69, 70, 71, 72, 64, 65, 63, 66, 67, 73, 74, 75, 76, 77, 81, 82, 83, 79, 80, 131,
            132, 133,
        ],
    },
    MapGroupSpec {
        name: "Tương lai",
        maps: &[102, 92, 93, 94, 96, 97, 98, 99, 100, 103],
    },
    MapGroupSpec {
        name: "Cold",
        maps: &[109, 108, 107, 110, 106, 105],
    },
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MapHopKind {
    AutoWaypoint,
    NpcMenu { npc_id: i16, choices: Vec<i8> },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapEdge {
    pub to_map: i32,
    pub kind: MapHopKind,
}

/// Filters home maps (`21`, `22`, `23`) to match player race, exact C# `XmapData.RemoveMapsHomeInGroupMaps`.
#[must_use]
pub fn maps_for_group(group_index: usize, gender: i8) -> Vec<i32> {
    let Some(group) = XMAP_GROUPS.get(group_index) else {
        return Vec::new();
    };
    group
        .maps
        .iter()
        .copied()
        .filter(|&id| match gender {
            0 => id != 22 && id != 23,
            1 => id != 21 && id != 23,
            _ => id != 21 && id != 22,
        })
        .collect()
}

/// Exact port of `XmapData.LoadLinkMapBase` (`XmapData.cs:132-210`).
#[must_use]
pub fn build_map_graph(gender: i8, task_id: i16) -> HashMap<i32, Vec<MapEdge>> {
    let mut graph: HashMap<i32, Vec<MapEdge>> = HashMap::new();
    let mut add_edge = |from: i32, to: i32, kind: MapHopKind| {
        graph
            .entry(from)
            .or_default()
            .push(MapEdge { to_map: to, kind });
    };

    // NPC menu links (`linkMapsXmapContent` in `XmapData.cs:135-137`)
    const NPC_LINKS: &[(i32, i32, i16, &[i8])] = &[
        (24, 25, 10, &[0]),
        (25, 24, 11, &[0]),
        (24, 26, 10, &[1]),
        (26, 24, 12, &[0]),
        (25, 26, 11, &[1]),
        (26, 25, 12, &[1]),
        (24, 84, 10, &[2]),
        (25, 84, 11, &[2]),
        (26, 84, 12, &[2]),
        (19, 68, 12, &[1]),
        (68, 19, 12, &[0]),
        (80, 131, 60, &[0]),
        (102, 24, 38, &[1]),
    ];
    for &(from, to, npc_id, choices) in NPC_LINKS {
        add_edge(
            from,
            to,
            MapHopKind::NpcMenu {
                npc_id,
                choices: choices.to_vec(),
            },
        );
    }

    // Bidirectional AutoWaypoint chains (`autoLinkMapsWaypointContent` in `XmapData.cs:138-141`)
    const WAYPOINT_CHAINS: &[&[i32]] = &[
        &[42, 0, 1, 2, 3, 4, 5, 6],
        &[3, 27, 28, 29, 30],
        &[2, 24],
        &[1, 47],
        &[5, 29],
        &[43, 7, 8, 9, 11],
        &[12, 13, 10],
        &[11, 31, 32, 33, 34],
        &[9, 25],
        &[13, 33],
        &[52, 44, 14, 15, 16, 17, 18, 20, 19],
        &[17, 35, 36, 37, 38],
        &[16, 26],
        &[20, 37],
        &[
            68, 69, 70, 71, 72, 64, 65, 63, 66, 67, 73, 74, 75, 76, 77, 81, 82, 83, 79, 80,
        ],
        &[102, 92, 93, 94, 96, 97, 98, 99, 100, 103],
        &[109, 108, 107, 110, 106],
        &[109, 105],
        &[109, 106],
        &[106, 107],
        &[108, 105],
        &[131, 132, 133],
        &[80, 105],
    ];
    for chain in WAYPOINT_CHAINS {
        for pair in chain.windows(2) {
            add_edge(pair[0], pair[1], MapHopKind::AutoWaypoint);
            add_edge(pair[1], pair[0], MapHopKind::AutoWaypoint);
        }
    }

    // Race home map (`LoadLinkMapsHome`, `XmapData.cs:186-193`)
    let g = i32::from(gender.clamp(0, 2));
    let home = 21 + g;
    let village = 7 * g;
    add_edge(village, home, MapHopKind::AutoWaypoint);
    add_edge(home, village, MapHopKind::AutoWaypoint);

    // Siêu thị back to race spaceship (`LoadLinkMapSieuThi`, `XmapData.cs:195-201`)
    add_edge(
        84,
        24 + g,
        MapHopKind::NpcMenu {
            npc_id: 10,
            choices: vec![0],
        },
    );

    // Future access via Ca Lích (NPC 38 on Rừng Bamboo, Map 27) unlocks at Task 24
    if task_id >= 24 {
        add_edge(
            27,
            102,
            MapHopKind::NpcMenu {
                npc_id: 38,
                choices: vec![1],
            },
        );
    }

    // Cold shortcut from Thành phố Vegeta (`LoadLinkMapToCold`, `XmapData.cs:203-210`)
    if task_id > 30 {
        add_edge(
            19,
            109,
            MapHopKind::NpcMenu {
                npc_id: 12,
                choices: vec![0],
            },
        );
    }

    graph
}

fn is_bad_way(way: &[i32]) -> bool {
    // Exact port of `XmapAlgorithm.IsWayGoFutureAndBack`: avoids detour 27/28/29 -> 102 -> 24.
    way.windows(3)
        .any(|w| matches!(w[0], 27..=29) && w[1] == 102 && w[2] == 24)
}

/// Shortest path search matching `XmapAlgorithm.FindWay` (BFS over unweighted graph, penalizing `is_bad_way`).
#[must_use]
pub fn find_way(
    graph: &HashMap<i32, Vec<MapEdge>>,
    start_map: i32,
    end_map: i32,
) -> Option<Vec<i32>> {
    if start_map == end_map {
        return Some(vec![start_map]);
    }
    let mut best_good: Option<Vec<i32>> = None;
    let mut best_bad: Option<Vec<i32>> = None;
    let mut queue: VecDeque<Vec<i32>> = VecDeque::new();
    let mut best_depth: HashMap<(i32, bool), usize> = HashMap::new();
    queue.push_back(vec![start_map]);
    best_depth.insert((start_map, false), 1);

    while let Some(path) = queue.pop_front() {
        let bad = is_bad_way(&path);
        if !bad {
            if let Some(ref good) = best_good {
                if path.len() >= good.len() {
                    continue;
                }
            }
        } else if best_good.is_some() {
            continue;
        } else if let Some(ref fallback) = best_bad {
            if path.len() >= fallback.len() {
                continue;
            }
        }

        let current = *path.last()?;
        let Some(edges) = graph.get(&current) else {
            continue;
        };
        for edge in edges {
            if path.contains(&edge.to_map) {
                continue;
            }
            let mut next_path = path.clone();
            next_path.push(edge.to_map);
            let next_bad = is_bad_way(&next_path);
            if edge.to_map == end_map {
                if !next_bad {
                    if best_good.as_ref().is_none_or(|b| next_path.len() < b.len()) {
                        best_good = Some(next_path);
                    }
                } else if best_bad.as_ref().is_none_or(|b| next_path.len() < b.len()) {
                    best_bad = Some(next_path);
                }
                continue;
            }
            let key = (edge.to_map, next_bad);
            if best_depth
                .get(&key)
                .is_none_or(|&depth| next_path.len() < depth)
            {
                best_depth.insert(key, next_path.len());
                queue.push_back(next_path);
            }
        }
    }

    best_good.or(best_bad)
}

fn cached_map_graph(gender: i8, task_id: i16) -> &'static HashMap<i32, Vec<MapEdge>> {
    static CACHE: std::sync::OnceLock<[HashMap<i32, Vec<MapEdge>>; 9]> = std::sync::OnceLock::new();
    let graphs = CACHE.get_or_init(|| {
        [
            build_map_graph(0, 0),
            build_map_graph(0, 24),
            build_map_graph(0, 31),
            build_map_graph(1, 0),
            build_map_graph(1, 24),
            build_map_graph(1, 31),
            build_map_graph(2, 0),
            build_map_graph(2, 24),
            build_map_graph(2, 31),
        ]
    });
    let g = gender.clamp(0, 2) as usize;
    let tier = if task_id > 30 {
        2
    } else if task_id >= 24 {
        1
    } else {
        0
    };
    &graphs[g * 3 + tier]
}

const fn is_future_map(map_id: i32) -> bool {
    matches!(map_id, 92..=103)
}

/// Instant character move matching `LoadMapNhanh.MoveMyChar` (`LoadMapNhanh.cs:30-44`).
pub fn fast_move_char(state: &mut GameState, net: &mut NetworkSession, x: i16, y: i16) {
    let clamped_x = x.clamp(10, (state.map.pixel_width() - 10).max(10) as i16);
    let max_y = (state.map.pixel_height() - 4).max(0) as i16;
    let clamped_y = y.clamp(0, max_y);
    teleport_to(state, net, clamped_x, clamped_y);
    let has_tdlt = state
        .item_times
        .iter()
        .any(|entry| entry.icon_id == 4387 && entry.remaining_secs() > 0);
    if !has_tdlt {
        let nudged_y = if clamped_y < max_y {
            clamped_y + 1
        } else {
            clamped_y.saturating_sub(1)
        };
        teleport_to(state, net, clamped_x, nudged_y);
        teleport_to(state, net, clamped_x, clamped_y);
    }
}

/// Port of `LoadMapNhanh.FindWaypoint` (`LoadMapNhanh.cs:46-94`).
/// `dir`: `0` = Left (`J`), `1` = Middle (`K`), `2` = Right (`L`).
#[must_use]
pub fn find_quick_waypoint(
    map_id: i32,
    map_width: i32,
    waypoints: &[Waypoint],
    dir: u8,
) -> Option<Waypoint> {
    if waypoints.len() == 1 {
        return Some(waypoints[0].clone());
    }
    for wp in waypoints {
        let label = wp.name.trim();
        match dir {
            0 => {
                if (map_id == 70 && label == "Vực cấm")
                    || (map_id == 73 && label == "Vực chết")
                    || (map_id == 110 && label == "Rừng tuyết")
                {
                    return Some(wp.clone());
                }
                if wp.max_x < 60 {
                    return Some(wp.clone());
                }
            }
            1 => {
                if ((map_id == 106 || map_id == 107) && label == "Hang băng")
                    || ((map_id == 105 || map_id == 108) && label == "Rừng băng")
                    || (map_id == 109 && label == "Cánh đồng tuyết")
                {
                    return Some(wp.clone());
                }
                if map_id == 27 {
                    return None;
                }
                if i32::from(wp.min_x) < map_width - 60 && wp.max_x >= 60 {
                    return Some(wp.clone());
                }
            }
            _ => {
                if map_id == 70 && label == "Căn cứ Raspberry" {
                    return Some(wp.clone());
                }
                if i32::from(wp.min_x) > map_width - 60 {
                    return Some(wp.clone());
                }
            }
        }
    }
    None
}

/// Exact port of `XmapData.GetPosWaypointX` / `LoadMapNhanh.LoadMap` (`LoadMapNhanh.cs:96-108`).
#[must_use]
pub fn waypoint_teleport_pos(wp: &Waypoint, map_width: i32) -> (i16, i16) {
    let x = if wp.max_x < 60 {
        15_i16.clamp(wp.min_x, wp.max_x.max(wp.min_x))
    } else if i32::from(wp.min_x) <= map_width - 60 {
        wp.min_x.saturating_add(30).min(wp.max_x)
    } else {
        let right = (map_width - 15).max(15) as i16;
        right.clamp(wp.min_x, wp.max_x.max(wp.min_x))
    };
    (x, wp.max_y)
}

/// Port of `LoadMapNhanh.LoadMap(type)` (`LoadMapNhanh.cs:96-108`) for `J` (0), `K` (1), `L` (2).
pub fn load_map(state: &mut GameState, net: &mut NetworkSession, dir: u8) -> bool {
    if state.map.is_loading || state.player.dead {
        return false;
    }
    let map_w = state.map.pixel_width().max(1);
    let Some(wp) = find_quick_waypoint(state.map.map_id, map_w, &state.map.waypoints, dir) else {
        return false;
    };
    let (tx, ty) = waypoint_teleport_pos(&wp, map_w);
    fast_move_char(state, net, tx, ty);
    crate::map_transition::request(state, net, Some(&wp));
    true
}

#[must_use]
pub fn map_name_for_id(state: &GameState, map_id: i32) -> String {
    state
        .map_names
        .get(usize::try_from(map_id).unwrap_or(usize::MAX))
        .filter(|name| !name.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("Map {map_id}"))
}

#[must_use]
pub fn is_map_reachable(from_map: i32, to_map: i32, gender: i8, task_id: i16) -> bool {
    if from_map == to_map {
        return true;
    }
    let graph = cached_map_graph(gender, task_id);
    find_way(graph, from_map, to_map).is_some()
}

pub fn start_xmap(state: &mut GameState, net: &mut NetworkSession, target_map: i32) {
    let task_id = state.task.as_ref().map_or(0, |task| task.task_id);
    if is_future_map(target_map) && !is_future_map(state.map.map_id) && task_id < 24 {
        finish_xmap(
            state,
            Some("Cần đạt nhiệm vụ 24 (Chú bé đến từ tương lai) mới có thể đến Tương lai".to_owned()),
        );
        return;
    }
    state.mod_config.xmap_target = Some(target_map);
    state.mod_config.xmap_path.clear();
    state.mod_config.xmap_step = 0;
    state.mod_config.xmap_wait_until = None;
    let label = map_name_for_id(state, target_map);
    state.push_info_toast(format!("Xmap tới: {label} ({target_map})"));
    tick_xmap(state, net);
}

pub fn finish_xmap(state: &mut GameState, message: Option<String>) {
    state.mod_config.xmap_target = None;
    state.mod_config.xmap_path.clear();
    state.mod_config.xmap_step = 0;
    state.mod_config.xmap_wait_until = None;
    if let Some(msg) = message {
        state.push_info_toast(msg);
    }
}

/// Port of `XmapController.Update` (`XmapController.cs:31-93`).
pub fn tick_xmap(state: &mut GameState, net: &mut NetworkSession) {
    let Some(target_map) = state.mod_config.xmap_target else {
        return;
    };
    if state.map.is_loading || state.transport.blocks_actor(state.player.id, true) {
        return;
    }
    if let Some(wait_until) = state.mod_config.xmap_wait_until {
        if Instant::now() < wait_until {
            return;
        }
        state.mod_config.xmap_wait_until = None;
    }

    if state.map.map_id == target_map && !state.player.dead {
        let name = map_name_for_id(state, target_map);
        finish_xmap(state, Some(format!("Đã đến: {name}")));
        return;
    }

    if state.player.dead {
        net.send(build_return_home());
        state.mod_config.xmap_path.clear();
        state.mod_config.xmap_step = 0;
        state.mod_config.xmap_wait_until = Some(Instant::now() + Duration::from_millis(700));
        return;
    }

    let task_id = state.task.as_ref().map_or(0, |task| task.task_id);
    let graph = cached_map_graph(state.player.gender, task_id);

    if state.mod_config.xmap_path.is_empty() {
        let Some(way) = find_way(graph, state.map.map_id, target_map) else {
            finish_xmap(state, Some("Không thể tìm thấy đường đi".to_owned()));
            return;
        };
        state.mod_config.xmap_path = way;
        state.mod_config.xmap_step = 0;
    }

    let step = state.mod_config.xmap_step;
    if step + 1 >= state.mod_config.xmap_path.len() {
        state.mod_config.xmap_path.clear();
        return;
    }

    let expected_cur = state.mod_config.xmap_path[step];
    let expected_next = state.mod_config.xmap_path[step + 1];
    if state.map.map_id == expected_next {
        state.mod_config.xmap_step += 1;
        state.mod_config.xmap_wait_until = Some(Instant::now() + Duration::from_millis(200));
        return;
    }
    if state.map.map_id != expected_cur {
        // Recompute from new current map
        state.mod_config.xmap_path.clear();
        state.mod_config.xmap_step = 0;
        return;
    }

    let edge = graph
        .get(&expected_cur)
        .and_then(|edges| edges.iter().find(|e| e.to_map == expected_next))
        .cloned();
    let Some(edge) = edge else {
        finish_xmap(state, Some("Lỗi dữ liệu đường đi Xmap".to_owned()));
        return;
    };

    execute_hop(state, net, &edge, target_map);
    if state.mod_config.xmap_target.is_some() {
        state.mod_config.xmap_wait_until = Some(Instant::now() + Duration::from_millis(550));
    }
}

fn find_waypoint_for_map(state: &GameState, next_map_id: i32, end_map_id: i32) -> Option<Waypoint> {
    if end_map_id == 124 && state.map.map_id == 123 {
        return state.map.waypoints.last().cloned();
    }
    let wanted = map_name_for_id(state, next_map_id).trim().to_lowercase();
    if let Some(wp) = state
        .map
        .waypoints
        .iter()
        .find(|wp| wp.name.trim().to_lowercase() == wanted)
    {
        return Some(wp.clone());
    }
    // Partial / fallback match if server name formatting varies slightly
    state
        .map
        .waypoints
        .iter()
        .find(|wp| {
            let label = wp.name.trim().to_lowercase();
            !label.is_empty() && (label.contains(&wanted) || wanted.contains(&label))
        })
        .cloned()
}

fn execute_hop(state: &mut GameState, net: &mut NetworkSession, edge: &MapEdge, end_map_id: i32) {
    match &edge.kind {
        MapHopKind::AutoWaypoint => {
            if let Some(wp) = find_waypoint_for_map(state, edge.to_map, end_map_id) {
                let map_w = state.map.pixel_width().max(1);
                let (tx, ty) = waypoint_teleport_pos(&wp, map_w);
                fast_move_char(state, net, tx, ty);
                crate::map_transition::request(state, net, Some(&wp));
            } else {
                finish_xmap(
                    state,
                    Some(format!(
                        "Không tìm thấy cổng tới {}",
                        map_name_for_id(state, edge.to_map)
                    )),
                );
            }
        }
        MapHopKind::NpcMenu { npc_id, choices } => {
            let npc = state
                .map
                .npcs
                .iter()
                .find(|npc| i16::from(npc.template_id) == *npc_id)
                .cloned();
            let Some(npc) = npc else {
                if *npc_id == 38 && state.map.map_id == 27 {
                    finish_xmap(
                        state,
                        Some(
                            "Không thấy Ca Lích trên bản đồ — cần đủ nhiệm vụ 24 để đến Tương lai"
                                .to_owned(),
                        ),
                    );
                } else if *npc_id == 38 && matches!(state.map.map_id, 28..=29) {
                    // Route to Rừng Bamboo (Map 27) where Ca Lích spawns
                    if let Some(wp) = find_waypoint_for_map(state, state.map.map_id - 1, end_map_id) {
                        let map_w = state.map.pixel_width().max(1);
                        let (tx, ty) = waypoint_teleport_pos(&wp, map_w);
                        fast_move_char(state, net, tx, ty);
                        crate::map_transition::request(state, net, Some(&wp));
                    }
                }
                return;
            };
            if (i32::from(npc.x) - i32::from(state.player.x)).abs() >= 50 {
                fast_move_char(state, net, npc.x, npc.y.saturating_sub(1));
            }
            net.send(build_open_npc(*npc_id));
            for &choice in choices {
                net.send(build_confirm_npc(*npc_id, choice));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_way_connects_earth_to_namek_and_avoids_future_detour() {
        let graph = build_map_graph(0, 35);
        // Làng Aru (0) -> Làng Mori (7) via Trạm tàu 24 -> 25
        let path = find_way(&graph, 0, 7).expect("path from 0 to 7");
        assert_eq!(path.first(), Some(&0));
        assert_eq!(path.last(), Some(&7));
        assert!(path.contains(&24) && path.contains(&25));

        // Đảo Kame (5) -> Trạm tàu 24 should NOT go through Future (102)
        let to_station = find_way(&graph, 5, 24).expect("path from 5 to 24");
        assert!(!to_station.contains(&102));
        assert_eq!(to_station, vec![5, 4, 3, 2, 24]);
    }

    #[test]
    fn quick_waypoint_matches_csharp_load_map_nhanh_rules() {
        let wps = vec![
            Waypoint {
                min_x: 0,
                max_x: 40,
                min_y: 200,
                max_y: 300,
                name: "Trái".to_owned(),
                ..Default::default()
            },
            Waypoint {
                min_x: 400,
                max_x: 460,
                min_y: 200,
                max_y: 300,
                name: "Giữa".to_owned(),
                ..Default::default()
            },
            Waypoint {
                min_x: 960,
                max_x: 1000,
                min_y: 200,
                max_y: 300,
                name: "Phải".to_owned(),
                ..Default::default()
            },
        ];
        assert_eq!(find_quick_waypoint(5, 1000, &wps, 0).unwrap().name, "Trái");
        assert_eq!(find_quick_waypoint(5, 1000, &wps, 1).unwrap().name, "Giữa");
        assert_eq!(find_quick_waypoint(5, 1000, &wps, 2).unwrap().name, "Phải");
        // Map 27 special rule in C# returns None for middle waypoint
        assert!(find_quick_waypoint(27, 1000, &wps, 1).is_none());
    }

    #[test]
    fn future_route_requires_task_24_and_uses_map_27_calick() {
        let locked = build_map_graph(0, 21);
        assert!(find_way(&locked, 5, 102).is_none());
        assert!(find_way(&locked, 27, 102).is_none());
        // Returning from Future back to Past always remains available
        assert_eq!(find_way(&locked, 102, 24), Some(vec![102, 24]));

        let unlocked = build_map_graph(0, 24);
        let to_future = find_way(&unlocked, 5, 102).expect("path from 5 to 102 at task 24");
        assert_eq!(to_future.first(), Some(&5));
        assert!(to_future.ends_with(&[27, 102]));
        assert_eq!(to_future.len(), 5);
    }
}
