use crate::{
    models::{
        CachedAssets, ClientCommand, DashboardSnapshot, InboundHello, InboundTelemetry,
        LiveSessionView, PersistedStore, build_dashboard_snapshot,
    },
    storage,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

pub struct RunningChild {
    pub pid: u32,
    pub child: std::process::Child,
    pub intended_running: bool,
    pub last_launch: Instant,
}

pub struct QltkSharedState {
    pub ipc_port: u16,
    pub ipc_token: String,
    pub store: Mutex<PersistedStore>,
    pub live: Mutex<HashMap<String, LiveSessionView>>,
    pub senders: Mutex<HashMap<String, mpsc::UnboundedSender<String>>>,
    pub children: Mutex<HashMap<String, RunningChild>>,
    pub dirty_cache: Mutex<bool>,
    pub auto_applied_setup: Mutex<HashSet<String>>,
    /// When true, as soon as any 1 account detects a live Boss, QLTK automatically pulls
    /// all participating/online fleet accounts straight into that Boss's map & zone.
    pub auto_pull_fleet_to_boss: Mutex<bool>,
    pub boss_hunt_fleet_ids: Mutex<Vec<String>>,
    pub last_boss_pull: Mutex<Option<(i32, i8, Instant)>>,
}

impl QltkSharedState {
    pub fn new(ipc_port: u16, ipc_token: String, store: PersistedStore) -> Arc<Self> {
        Arc::new(Self {
            ipc_port,
            ipc_token,
            store: Mutex::new(store),
            live: Mutex::new(HashMap::new()),
            senders: Mutex::new(HashMap::new()),
            children: Mutex::new(HashMap::new()),
            dirty_cache: Mutex::new(false),
            auto_applied_setup: Mutex::new(HashSet::new()),
            auto_pull_fleet_to_boss: Mutex::new(false),
            boss_hunt_fleet_ids: Mutex::new(Vec::new()),
            last_boss_pull: Mutex::new(None),
        })
    }

    pub fn snapshot(&self) -> DashboardSnapshot {
        let store = self.store.lock().expect("store lock poisoned");
        let live = self.live.lock().expect("live lock poisoned");
        let auto_pull = *self.auto_pull_fleet_to_boss.lock().expect("pull lock");
        build_dashboard_snapshot(self.ipc_port, &store, &live, auto_pull)
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let snap = self.snapshot();
        let _ = app.emit("qltk://state", &snap);
    }

    pub fn send_command(&self, account_id: &str, cmd: &ClientCommand) -> bool {
        let Ok(line) = serde_json::to_string(cmd) else {
            return false;
        };
        let senders = self.senders.lock().expect("senders lock poisoned");
        senders
            .get(account_id)
            .is_some_and(|tx| tx.send(line).is_ok())
    }

    pub fn send_command_many(&self, account_ids: &[String], cmd: &ClientCommand) -> usize {
        let Ok(line) = serde_json::to_string(cmd) else {
            return 0;
        };
        let senders = self.senders.lock().expect("senders lock poisoned");
        let mut sent = 0;
        for id in account_ids {
            if senders.get(id).is_some_and(|tx| tx.send(line.clone()).is_ok()) {
                sent += 1;
            }
        }
        sent
    }

    pub fn running_pids(&self, filter_ids: Option<&[String]>) -> Vec<u32> {
        let store = self.store.lock().expect("store lock poisoned");
        let live = self.live.lock().expect("live lock poisoned");
        let mut pids = Vec::new();
        for acc in &store.accounts {
            if let Some(ids) = filter_ids {
                if !ids.is_empty() && !ids.iter().any(|id| id == &acc.id) {
                    continue;
                }
            }
            if let Some(session) = live.get(&acc.id) {
                if session.running {
                    if let Some(pid) = session.pid {
                        pids.push(pid);
                    }
                }
            }
        }
        pids
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub async fn start_ipc_server(
    listener: TcpListener,
    shared: Arc<QltkSharedState>,
    app: AppHandle,
) {
    // Periodic disk flush of cached asset snapshots (at most once every 4 seconds when dirty)
    let flush_shared = shared.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(4));
        loop {
            ticker.tick().await;
            let should_flush = {
                let mut dirty = flush_shared.dirty_cache.lock().expect("dirty lock");
                if *dirty {
                    *dirty = false;
                    true
                } else {
                    false
                }
            };
            if should_flush {
                let snapshot = flush_shared.store.lock().expect("store lock").clone();
                let _ = storage::save_store(&snapshot);
            }
        }
    });

    // Periodic UI emit (every 800ms) while any window is running
    let emit_shared = shared.clone();
    let emit_app = app.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(800));
        loop {
            ticker.tick().await;
            let any_active = {
                let live = emit_shared.live.lock().expect("live lock");
                live.values().any(|v| v.running || v.ipc_connected)
            };
            if any_active {
                emit_shared.emit_state(&emit_app);
            }
        }
    });

    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let conn_shared = shared.clone();
        let conn_app = app.clone();
        tokio::spawn(async move {
            handle_client_connection(stream, conn_shared, conn_app).await;
        });
    }
}

async fn handle_client_connection(
    stream: TcpStream,
    shared: Arc<QltkSharedState>,
    app: AppHandle,
) {
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut first_line = String::new();
    match tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut first_line)).await {
        Ok(Ok(n)) if n > 0 => {}
        _ => return,
    }
    let Ok(hello) = serde_json::from_str::<InboundHello>(first_line.trim()) else {
        return;
    };
    if hello.kind != "hello" || hello.token != shared.ipc_token || hello.account_id.is_empty() {
        return;
    }

    let account_id = hello.account_id;
    let pid = hello.pid;
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();

    {
        let mut senders = shared.senders.lock().expect("senders lock");
        senders.insert(account_id.clone(), tx);
    }
    {
        let mut live = shared.live.lock().expect("live lock");
        let entry = live.entry(account_id.clone()).or_default();
        entry.running = true;
        entry.pid = Some(pid);
        entry.ipc_connected = true;
        entry.last_seen_ms = now_ms();
    }
    shared.emit_state(&app);

    let writer_task = tokio::spawn(async move {
        while let Some(mut line) = rx.recv().await {
            if !line.ends_with('\n') {
                line.push('\n');
            }
            if write_half.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });

    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(tele) = serde_json::from_str::<InboundTelemetry>(trimmed) {
                    if tele.kind == "telemetry" && tele.account_id == account_id {
                        apply_telemetry(&shared, tele);
                    }
                }
            }
        }
    }

    writer_task.abort();
    {
        let mut senders = shared.senders.lock().expect("senders lock");
        senders.remove(&account_id);
    }
    {
        let mut live = shared.live.lock().expect("live lock");
        if let Some(entry) = live.get_mut(&account_id) {
            entry.ipc_connected = false;
        }
    }
    {
        let mut applied = shared.auto_applied_setup.lock().expect("setup lock");
        applied.remove(&account_id);
    }
    shared.emit_state(&app);
}

fn apply_telemetry(shared: &Arc<QltkSharedState>, tele: InboundTelemetry) {
    let ts = now_ms();
    let in_game = tele.screen == "Game";

    {
        let mut live = shared.live.lock().expect("live lock");
        let entry = live.entry(tele.account_id.clone()).or_default();
        entry.running = true;
        entry.pid = Some(tele.pid);
        entry.ipc_connected = true;
        entry.screen = tele.screen.clone();
        entry.server_connected = tele.connected;
        entry.status = tele.status.clone();
        entry.hp = tele.player.hp;
        entry.max_hp = tele.player.max_hp;
        entry.mp = tele.player.mp;
        entry.max_mp = tele.player.max_mp;
        entry.dead = tele.player.dead;
        entry.x = tele.player.x;
        entry.y = tele.player.y;
        entry.map_id = tele.player.map_id;
        entry.map_name = tele.player.map_name.clone();
        entry.zone_id = tele.player.zone_id;
        entry.mobs_killed = tele.player.mobs_killed;
        entry.mods = tele.mods.clone();
        entry.detected_boss = tele.detected_boss.clone();
        entry.last_seen_ms = ts;
    }

    // Wave 4: Auto pull entire fleet into Boss zone the instant ANY 1 account spots a live Boss!
    if in_game {
        if let Some(boss) = tele.detected_boss.as_ref() {
            let auto_pull = *shared.auto_pull_fleet_to_boss.lock().expect("pull lock");
            if auto_pull {
                let should_pull = {
                    let mut last = shared.last_boss_pull.lock().expect("boss pull lock");
                    let fresh = last.as_ref().is_none_or(|&(m, z, at)| {
                        m != boss.map_id
                            || z != boss.zone_id
                            || at.elapsed() >= Duration::from_secs(12)
                    });
                    if fresh {
                        *last = Some((boss.map_id, boss.zone_id, Instant::now()));
                    }
                    fresh
                };
                if should_pull {
                    let targets: Vec<String> = {
                        let fleet = shared.boss_hunt_fleet_ids.lock().expect("fleet lock");
                        if !fleet.is_empty() {
                            fleet.clone()
                        } else {
                            let senders = shared.senders.lock().expect("senders lock");
                            senders.keys().cloned().collect()
                        }
                    };
                    for acc_id in targets {
                        if acc_id == tele.account_id {
                            continue;
                        }
                        let _ = shared.send_command(&acc_id, &ClientCommand::StopBossScan);
                        let _ = shared.send_command(
                            &acc_id,
                            &ClientCommand::GoTo {
                                map_id: boss.map_id,
                                zone_id: Some(boss.zone_id),
                                x: Some(boss.x),
                                y: Some(boss.y),
                                lock_pos: false,
                                auto_farm: None,
                            },
                        );
                    }
                }
            }
        }
    }

    // Update persisted asset cache whenever the player is in Game with valid synced data.
    let auto_setup_cmds: Vec<(String, ClientCommand)> = if in_game && !tele.player.name.trim().is_empty() {
        let mut store = shared.store.lock().expect("store lock");
        let mut cmds = Vec::new();
        if let Some(acc) = store.accounts.iter_mut().find(|a| a.id == tele.account_id) {
            acc.cached_assets = CachedAssets {
                character_name: tele.player.name,
                gender: tele.player.gender,
                power: tele.player.power,
                potential: tele.player.potential,
                gold: tele.player.gold,
                gems: tele.player.gems,
                ruby: tele.player.ruby,
                gold_bars: tele.player.gold_bars,
                yadrat_points: tele.player.yadrat_points,
                yadrat_costumes: tele.player.yadrat_costumes,
                damage: tele.player.damage,
                defense: tele.player.defense,
                critical: tele.player.critical,
                max_hp: tele.player.max_hp,
                max_mp: tele.player.max_mp,
                map_id: tele.player.map_id,
                map_name: tele.player.map_name,
                zone_id: tele.player.zone_id,
                have_pet: tele.player.have_pet,
                pet_name: tele.player.pet_name,
                pet_power: tele.player.pet_power,
                inventory: tele.inventory,
                equipment: tele.equipment,
                box_items: tele.box_items,
                updated_at_ms: ts,
            };
            *shared.dirty_cache.lock().expect("dirty lock") = true;

            // On first entry into Game after QLTK launch, automatically apply configured
            // mods & 24/24 Goback setup if enabled on this account.
            let mut applied = shared.auto_applied_setup.lock().expect("setup lock");
            if applied.insert(acc.id.clone()) {
                let s = &acc.setup;
                if s.lite_mode || s.auto_pick || s.auto_skill_rotation || s.auto_empty_zone || s.auto_dodge_boss {
                    cmds.push((
                        acc.id.clone(),
                        ClientCommand::SetMod {
                            auto_attack: None,
                            auto_ak: None,
                            dich_chuyen_pem: None,
                            auto_skill_rotation: s.auto_skill_rotation.then_some(true),
                            auto_pick: s.auto_pick.then_some(true),
                            pick_only_mine: None,
                            avoid_super_mob: None,
                            auto_dodge_boss: s.auto_dodge_boss.then_some(true),
                            auto_empty_zone: s.auto_empty_zone.then_some(true),
                            auto_goback: None,
                            auto_discard_non_skh: None,
                            auto_discard_god_items: None,
                            auto_discard_existing_bag: None,
                            auto_harvest_beans: None,
                            auto_donate_beans: None,
                            auto_ask_beans: None,
                            auto_attack_on_pet_call: None,
                            auto_store_vip_to_box: None,
                            auto_sell_trash_under_4star: None,
                            auto_revive: None,
                            auto_revive_mode: None,
                            auto_reconnect: Some(true),
                            auto_bean_hp_percent: None,
                            auto_bean_mp_percent: None,
                            hide_background: None,
                            hide_other_players: None,
                            reduce_effects: None,
                            lock_position: None,
                            lock_x: None,
                            lock_y: None,
                            lite_mode: s.lite_mode.then_some(true),
                        },
                    ));
                }
                if s.auto_goback && s.map_id.is_some() {
                    cmds.push((
                        acc.id.clone(),
                        ClientCommand::SetGoback {
                            enabled: true,
                            map_id: s.map_id,
                            zone_id: s.zone_id,
                            x: s.x,
                            y: s.y,
                            lock_pos: s.lock_pos,
                            auto_farm: s.auto_farm,
                            auto_pick: s.auto_pick,
                        },
                    ));
                }
            }
        }
        cmds
    } else {
        Vec::new()
    };

    for (acc_id, cmd) in auto_setup_cmds {
        shared.send_command(&acc_id, &cmd);
    }
}
