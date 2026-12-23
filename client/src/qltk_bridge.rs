use crate::{
    network::NetworkSession,
    protocol::{
        build_change_zone, build_drop_bag_item, build_pet_status, build_return_home, build_revive,
        build_use_bag_item, build_zone_chat,
    },
    state::{GameState, ItemEntry, ScreenMode},
    xmap,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const TELEMETRY_INTERVAL: Duration = Duration::from_millis(750);
const DROP_INTERVAL: Duration = Duration::from_millis(200);
const AUTO_DROP_INTERVAL: Duration = Duration::from_secs(5);
const ZONE_RETRY_INTERVAL: Duration = Duration::from_millis(1_800);
const GOLD_BAR_TEMPLATE_ID: i16 = 457;

#[must_use]
pub fn is_qltk_managed() -> bool {
    std::env::var_os("NRO_QLTK_IPC_PORT").is_some()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum QltkCommand {
    GoTo {
        map_id: i32,
        #[serde(default)]
        zone_id: Option<i8>,
        #[serde(default)]
        x: Option<i16>,
        #[serde(default)]
        y: Option<i16>,
        #[serde(default)]
        lock_pos: bool,
        #[serde(default)]
        auto_farm: Option<bool>,
    },
    ChangeZone {
        zone_id: i8,
    },
    StopMove,
    SetMod {
        #[serde(default)]
        auto_attack: Option<bool>,
        #[serde(default)]
        auto_ak: Option<bool>,
        #[serde(default)]
        dich_chuyen_pem: Option<bool>,
        #[serde(default)]
        auto_skill_rotation: Option<bool>,
        #[serde(default)]
        auto_pick: Option<bool>,
        #[serde(default)]
        pick_only_mine: Option<bool>,
        #[serde(default)]
        avoid_super_mob: Option<bool>,
        #[serde(default)]
        auto_dodge_boss: Option<bool>,
        #[serde(default)]
        auto_empty_zone: Option<bool>,
        #[serde(default)]
        auto_goback: Option<bool>,
        #[serde(default)]
        auto_discard_non_skh: Option<bool>,
        #[serde(default)]
        auto_discard_god_items: Option<bool>,
        #[serde(default)]
        auto_discard_existing_bag: Option<bool>,
        #[serde(default)]
        auto_harvest_beans: Option<bool>,
        #[serde(default)]
        auto_donate_beans: Option<bool>,
        #[serde(default)]
        auto_ask_beans: Option<bool>,
        #[serde(default)]
        auto_attack_on_pet_call: Option<bool>,
        #[serde(default)]
        auto_store_vip_to_box: Option<bool>,
        #[serde(default)]
        auto_sell_trash_under_4star: Option<bool>,
        #[serde(default)]
        auto_revive: Option<bool>,
        #[serde(default)]
        auto_revive_mode: Option<u8>,
        #[serde(default)]
        auto_reconnect: Option<bool>,
        #[serde(default)]
        auto_bean_hp_percent: Option<u8>,
        #[serde(default)]
        auto_bean_mp_percent: Option<u8>,
        #[serde(default)]
        hide_background: Option<bool>,
        #[serde(default)]
        hide_other_players: Option<bool>,
        #[serde(default)]
        reduce_effects: Option<bool>,
        #[serde(default)]
        lock_position: Option<bool>,
        #[serde(default)]
        lock_x: Option<i16>,
        #[serde(default)]
        lock_y: Option<i16>,
        #[serde(default)]
        lite_mode: Option<bool>,
    },
    SetGoback {
        enabled: bool,
        #[serde(default)]
        map_id: Option<i32>,
        #[serde(default)]
        zone_id: Option<i8>,
        #[serde(default)]
        x: Option<i16>,
        #[serde(default)]
        y: Option<i16>,
        #[serde(default)]
        lock_pos: bool,
        #[serde(default)]
        auto_farm: bool,
        #[serde(default)]
        auto_pick: bool,
    },
    SwitchEmptyZone,
    StartTradeReceive {
        map_id: i32,
        zone_id: i8,
    },
    StartTradeSend {
        receiver_name: String,
        #[serde(default)]
        receiver_player_id: Option<i32>,
        map_id: i32,
        zone_id: i8,
        #[serde(default)]
        include_gold: bool,
        #[serde(default)]
        keep_gold: i64,
        #[serde(default)]
        include_gold_bars: bool,
        #[serde(default)]
        include_skh: bool,
        #[serde(default)]
        include_god: bool,
        #[serde(default)]
        include_star4: bool,
        #[serde(default)]
        include_dragon_balls: bool,
        #[serde(default)]
        custom_template_ids: Vec<i16>,
        #[serde(default)]
        return_after: bool,
    },
    StopTrade,
    SellTrashNow,
    SetBoMong {
        enabled: bool,
        #[serde(default)]
        difficulty: u8,
        #[serde(default)]
        max_mob_count: u32,
        #[serde(default)]
        cancel_unreachable_map: bool,
        #[serde(default)]
        cancel_single_mob: bool,
        #[serde(default)]
        auto_quit_when_done: bool,
    },
    StartBossScan {
        map_id: i32,
        #[serde(default)]
        zones: Vec<i8>,
        #[serde(default)]
        boss_filter: String,
    },
    StopBossScan,
    SetBossHunt {
        #[serde(default)]
        auto_focus_boss: Option<bool>,
        #[serde(default)]
        auto_stick_boss: Option<bool>,
        #[serde(default)]
        auto_combo_mode: Option<u8>,
        #[serde(default)]
        boss_filter: Option<String>,
    },
    CastSkill {
        slot: usize,
        #[serde(default)]
        focus_boss: bool,
    },
    TriggerComboBurst {
        #[serde(default)]
        mode: u8,
    },
    StartAutoUpgrade {
        /// `0` = Pha lê hóa (Crystalize), `1` = Ép SPL (InsertSpl).
        kind: u8,
        target_slot: usize,
        #[serde(default)]
        spl_template_id: i16,
        target_stars: u8,
        #[serde(default)]
        batch_option: i8,
    },
    StartAutoIntrinsic {
        use_vip: bool,
        #[serde(default)]
        keyword: String,
        #[serde(default)]
        min_value: u32,
    },
    StartAutoLuckyWheel {
        spins: u32,
        #[serde(default)]
        batch: u8,
    },
    StopAdvancedUtils,
    DropItems {
        #[serde(default)]
        slot: Option<usize>,
        #[serde(default)]
        template_ids: Vec<i16>,
        #[serde(default)]
        name_contains: Vec<String>,
    },
    SetAutoDrop {
        enabled: bool,
        #[serde(default)]
        template_ids: Vec<i16>,
        #[serde(default)]
        name_contains: Vec<String>,
    },
    UseItem {
        slot: usize,
    },
    ReturnHome,
    Revive,
    Chat {
        text: String,
    },
    SetPetStatus {
        status: i8,
    },
    Quit,
}

#[derive(Clone, Debug, Serialize)]
struct HelloMessage<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    token: &'a str,
    account_id: &'a str,
    pid: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct DetectedBossTelemetry {
    pub name: String,
    pub hp: i64,
    pub max_hp: i64,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug, Serialize)]
pub struct TelemetryEnvelope {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub account_id: String,
    pub pid: u32,
    pub screen: &'static str,
    pub connected: bool,
    pub status: String,
    pub player: PlayerTelemetry,
    pub mods: ModTelemetry,
    pub detected_boss: Option<DetectedBossTelemetry>,
    pub inventory: Vec<ItemTelemetry>,
    pub equipment: Vec<ItemTelemetry>,
    pub box_items: Vec<ItemTelemetry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlayerTelemetry {
    pub id: i32,
    pub name: String,
    pub gender: i8,
    pub power: i64,
    pub potential: i64,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i8,
    pub gold: i64,
    pub gems: i64,
    pub ruby: i64,
    pub gold_bars: i64,
    pub dead: bool,
    pub x: i16,
    pub y: i16,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub have_pet: bool,
    pub pet_name: String,
    pub pet_power: i64,
    pub mobs_killed: u64,
    pub yadrat_points: i64,
    pub yadrat_costumes: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModTelemetry {
    pub auto_attack: bool,
    pub auto_ak: bool,
    pub dich_chuyen_pem: bool,
    pub auto_skill_rotation: bool,
    pub auto_pick: bool,
    pub pick_only_mine: bool,
    pub avoid_super_mob: bool,
    pub auto_dodge_boss: bool,
    pub auto_empty_zone: bool,
    pub auto_goback: bool,
    pub goback_map_id: Option<i32>,
    pub goback_zone_id: Option<i8>,
    pub auto_discard_non_skh: bool,
    pub auto_discard_god_items: bool,
    pub auto_harvest_beans: bool,
    pub auto_donate_beans: bool,
    pub auto_attack_on_pet_call: bool,
    pub auto_store_vip_to_box: bool,
    pub auto_sell_trash_under_4star: bool,
    pub auto_trade_active: bool,
    pub bo_mong_enabled: bool,
    pub bo_mong_status: String,
    pub boss_scan_active: bool,
    pub auto_focus_boss: bool,
    pub auto_stick_boss: bool,
    pub auto_combo_mode: u8,
    pub auto_revive: bool,
    pub auto_revive_mode: u8,
    pub auto_reconnect: bool,
    pub auto_bean_hp_percent: u8,
    pub auto_bean_mp_percent: u8,
    pub hide_background: bool,
    pub hide_other_players: bool,
    pub reduce_effects: bool,
    pub lock_position: bool,
    pub lock_x: i16,
    pub lock_y: i16,
    pub xmap_target: Option<i32>,
    pub pending_goto_map: Option<i32>,
    pub pending_goto_zone: Option<i8>,
    pub auto_drop_enabled: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ItemTelemetry {
    pub slot: usize,
    pub template_id: i16,
    pub name: String,
    pub quantity: i64,
    pub item_type: i8,
    pub options: Vec<String>,
    pub stars: u8,
    pub spl_stars: u8,
    pub upgrade_level: u8,
    pub is_god: bool,
    pub is_skh: bool,
    pub skh_set_name: String,
    pub slot_kind: String,
}

#[derive(Clone, Debug)]
struct PendingGoTo {
    map_id: i32,
    zone_id: Option<i8>,
    x: Option<i16>,
    y: Option<i16>,
    lock_pos: bool,
    auto_farm: Option<bool>,
    started_xmap: bool,
    last_zone_attempt: Option<Instant>,
    zone_attempts: u8,
}

#[derive(Clone, Debug, Default)]
struct AutoDropRule {
    enabled: bool,
    template_ids: Vec<i16>,
    name_contains: Vec<String>,
}

pub struct QltkBridge {
    account_id: String,
    pid: u32,
    cmd_rx: Receiver<QltkCommand>,
    out_tx: Sender<String>,
    last_telemetry: Instant,
    force_telemetry: bool,
    pending_goto: Option<PendingGoTo>,
    drop_queue: VecDeque<usize>,
    last_drop_at: Instant,
    auto_drop: AutoDropRule,
    last_auto_drop_scan: Instant,
}

impl QltkBridge {
    pub fn from_env() -> Option<Self> {
        let port: u16 = std::env::var("NRO_QLTK_IPC_PORT").ok()?.parse().ok()?;
        let token = std::env::var("NRO_QLTK_IPC_TOKEN").ok()?;
        let account_id = std::env::var("NRO_QLTK_ACCOUNT_ID").ok()?;
        if port == 0 || token.is_empty() || account_id.is_empty() {
            return None;
        }
        let pid = std::process::id();
        let (cmd_tx, cmd_rx) = mpsc::channel::<QltkCommand>();
        let (out_tx, out_rx) = mpsc::channel::<String>();

        let worker_account = account_id.clone();
        let _ = std::thread::Builder::new()
            .name("qltk-ipc-bridge".to_owned())
            .spawn(move || run_ipc_worker(port, token, worker_account, pid, cmd_tx, out_rx));

        Some(Self {
            account_id,
            pid,
            cmd_rx,
            out_tx,
            last_telemetry: Instant::now() - TELEMETRY_INTERVAL,
            force_telemetry: true,
            pending_goto: None,
            drop_queue: VecDeque::new(),
            last_drop_at: Instant::now() - DROP_INTERVAL,
            auto_drop: AutoDropRule::default(),
            last_auto_drop_scan: Instant::now(),
        })
    }

    /// Processes incoming QLTK commands, advances automated GoTo/Drop state machines,
    /// and periodically streams live telemetry back to QLTK. Returns `true` if `Quit` was requested.
    pub fn tick(&mut self, state: &mut GameState, net: &mut NetworkSession) -> bool {
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            self.force_telemetry = true;
            if self.apply_command(cmd, state, net) {
                return true;
            }
        }

        self.tick_pending_goto(state, net);
        self.tick_drop_queue(state, net);
        self.tick_auto_drop(state);

        if self.force_telemetry || self.last_telemetry.elapsed() >= TELEMETRY_INTERVAL {
            self.force_telemetry = false;
            self.last_telemetry = Instant::now();
            let snapshot = build_telemetry(
                &self.account_id,
                self.pid,
                state,
                net.is_connected(),
                self.pending_goto.as_ref().map(|g| g.map_id),
                self.pending_goto.as_ref().and_then(|g| g.zone_id),
                self.auto_drop.enabled,
            );
            if let Ok(line) = serde_json::to_string(&snapshot) {
                let _ = self.out_tx.send(line);
            }
        }
        false
    }

    fn apply_command(
        &mut self,
        cmd: QltkCommand,
        state: &mut GameState,
        net: &mut NetworkSession,
    ) -> bool {
        match cmd {
            QltkCommand::Quit => return true,
            QltkCommand::GoTo {
                map_id,
                zone_id,
                x,
                y,
                lock_pos,
                auto_farm,
            } => {
                state.mod_config.lock_position = false;
                if auto_farm == Some(false) {
                    state.mod_config.auto_attack = false;
                }
                self.pending_goto = Some(PendingGoTo {
                    map_id,
                    zone_id,
                    x,
                    y,
                    lock_pos,
                    auto_farm,
                    started_xmap: false,
                    last_zone_attempt: None,
                    zone_attempts: 0,
                });
                state.push_log(format!(
                    "[QLTK] Nhận lệnh đi tới map {map_id}{}",
                    zone_id.map_or_else(String::new, |z| format!(" khu {z}"))
                ));
            }
            QltkCommand::ChangeZone { zone_id } => {
                if state.screen == ScreenMode::Game {
                    net.send(build_change_zone(zone_id));
                }
            }
            QltkCommand::StopMove => {
                self.pending_goto = None;
                xmap::finish_xmap(state, Some("[QLTK] Đã dừng di chuyển".to_owned()));
                state.mod_config.lock_position = false;
            }
            QltkCommand::SetMod {
                auto_attack,
                auto_ak,
                dich_chuyen_pem,
                auto_skill_rotation,
                auto_pick,
                pick_only_mine,
                avoid_super_mob,
                auto_dodge_boss,
                auto_empty_zone,
                auto_goback,
                auto_discard_non_skh,
                auto_discard_god_items,
                auto_discard_existing_bag,
                auto_harvest_beans,
                auto_donate_beans,
                auto_ask_beans,
                auto_attack_on_pet_call,
                auto_store_vip_to_box,
                auto_sell_trash_under_4star,
                auto_revive,
                auto_revive_mode,
                auto_reconnect,
                auto_bean_hp_percent,
                auto_bean_mp_percent,
                hide_background,
                hide_other_players,
                reduce_effects,
                lock_position,
                lock_x,
                lock_y,
                lite_mode,
            } => {
                if let Some(v) = auto_discard_god_items {
                    crate::auto_items::set_auto_discard_god_items(state, v);
                }
                if let Some(v) = auto_discard_existing_bag {
                    crate::auto_items::set_auto_discard_existing_bag(state, v);
                }
                if let Some(v) = auto_discard_non_skh {
                    crate::auto_items::set_auto_discard_enabled(state, v);
                }
                let m = &mut state.mod_config;
                if let Some(v) = auto_attack {
                    m.auto_attack = v;
                }
                if let Some(v) = auto_ak {
                    m.auto_ak = v;
                }
                if let Some(v) = dich_chuyen_pem {
                    m.dich_chuyen_pem = v;
                }
                if let Some(v) = auto_skill_rotation {
                    m.auto_skill_rotation = v;
                }
                if let Some(v) = auto_pick {
                    m.auto_pick = v;
                }
                if let Some(v) = pick_only_mine {
                    m.pick_only_mine = v;
                }
                if let Some(v) = avoid_super_mob {
                    m.avoid_super_mob = v;
                }
                if let Some(v) = auto_dodge_boss {
                    m.auto_dodge_boss = v;
                }
                if let Some(v) = auto_empty_zone {
                    m.auto_empty_zone = v;
                }
                if let Some(v) = auto_goback {
                    m.auto_goback = v;
                }
                if let Some(v) = auto_harvest_beans {
                    m.auto_harvest_beans = v;
                }
                if let Some(v) = auto_donate_beans {
                    m.auto_donate_beans = v;
                }
                if let Some(v) = auto_ask_beans {
                    m.auto_ask_beans = v;
                }
                if let Some(v) = auto_attack_on_pet_call {
                    m.auto_attack_on_pet_call = v;
                }
                if let Some(v) = auto_store_vip_to_box {
                    m.auto_store_vip_to_box = v;
                }
                if let Some(v) = auto_sell_trash_under_4star {
                    m.auto_sell_trash_under_4star = v;
                }
                if let Some(v) = auto_revive {
                    m.auto_revive = v;
                    if v && m.auto_revive_mode == 0 {
                        m.auto_revive_mode = 1;
                    } else if !v {
                        m.auto_revive_mode = 0;
                    }
                }
                if let Some(v) = auto_revive_mode {
                    m.auto_revive_mode = v.min(2);
                    m.auto_revive = v > 0;
                }
                if let Some(v) = auto_reconnect {
                    m.auto_reconnect = v;
                }
                if let Some(v) = auto_bean_hp_percent {
                    m.auto_bean_hp_percent = v.min(95);
                }
                if let Some(v) = auto_bean_mp_percent {
                    m.auto_bean_mp_percent = v.min(95);
                }
                if let Some(lite) = lite_mode {
                    m.hide_background = lite;
                    m.hide_other_players = lite;
                    m.reduce_effects = lite;
                }
                if let Some(v) = hide_background {
                    m.hide_background = v;
                }
                if let Some(v) = hide_other_players {
                    m.hide_other_players = v;
                }
                if let Some(v) = reduce_effects {
                    m.reduce_effects = v;
                }
                if let Some(v) = lock_position {
                    m.lock_position = v;
                    if v && lock_x.is_none() && lock_y.is_none() {
                        m.lock_x = state.player.x;
                        m.lock_y = state.player.y;
                    }
                }
                if let Some(v) = lock_x {
                    m.lock_x = v;
                }
                if let Some(v) = lock_y {
                    m.lock_y = v;
                }
            }
            QltkCommand::SetGoback {
                enabled,
                map_id,
                zone_id,
                x,
                y,
                lock_pos,
                auto_farm,
                auto_pick,
            } => {
                let m = &mut state.mod_config;
                m.auto_goback = enabled;
                if let Some(mid) = map_id {
                    m.goback_map_id = Some(mid);
                    m.goback_zone_id = zone_id;
                    m.goback_x = x;
                    m.goback_y = y;
                    m.goback_lock_pos = lock_pos;
                    m.goback_auto_farm = auto_farm;
                    m.goback_auto_pick = auto_pick;
                }
                if enabled && m.auto_revive_mode == 0 {
                    m.auto_revive = true;
                    m.auto_revive_mode = 1;
                }
                let log_msg = if enabled {
                    format!(
                        "[QLTK] Bật Auto Goback 24/24 -> Map {:?} Khu {:?}",
                        m.goback_map_id, m.goback_zone_id
                    )
                } else {
                    "[QLTK] Đã tắt Auto Goback 24/24".to_owned()
                };
                state.push_log(log_msg);
            }
            QltkCommand::SwitchEmptyZone => {
                crate::gameplay::request_empty_zone_switch(state, net);
            }
            QltkCommand::StartTradeReceive { map_id, zone_id } => {
                crate::fleet_automation::start_auto_trade_receive(state, map_id, zone_id);
            }
            QltkCommand::StartTradeSend {
                receiver_name,
                receiver_player_id,
                map_id,
                zone_id,
                include_gold,
                keep_gold,
                include_gold_bars,
                include_skh,
                include_god,
                include_star4,
                include_dragon_balls,
                custom_template_ids,
                return_after,
            } => {
                let filter = crate::fleet_automation::AutoTradeFilter {
                    include_gold,
                    keep_gold,
                    include_gold_bars,
                    include_skh,
                    include_god,
                    include_star4,
                    include_dragon_balls,
                    custom_template_ids,
                };
                crate::fleet_automation::start_auto_trade_send(
                    state,
                    receiver_name,
                    receiver_player_id,
                    map_id,
                    zone_id,
                    filter,
                    return_after,
                );
            }
            QltkCommand::StopTrade => {
                crate::fleet_automation::stop_auto_trade_and_sell(state);
            }
            QltkCommand::SellTrashNow => {
                let _ = crate::fleet_automation::start_sell_trash_trip(state);
            }
            QltkCommand::SetBoMong {
                enabled,
                difficulty,
                max_mob_count,
                cancel_unreachable_map,
                cancel_single_mob,
                auto_quit_when_done,
            } => {
                state.mod_config.bo_mong.difficulty = difficulty.min(4);
                state.mod_config.bo_mong.max_mob_count = max_mob_count;
                state.mod_config.bo_mong.cancel_unreachable_map = cancel_unreachable_map;
                state.mod_config.bo_mong.cancel_single_mob = cancel_single_mob;
                state.mod_config.bo_mong.auto_quit_when_done = auto_quit_when_done;
                crate::bo_mong::set_bo_mong_enabled(state, enabled);
            }
            QltkCommand::StartBossScan {
                map_id,
                zones,
                boss_filter,
            } => {
                crate::boss_hunt::start_boss_scan(state, map_id, zones, boss_filter);
            }
            QltkCommand::StopBossScan => {
                crate::boss_hunt::stop_boss_scan(state);
            }
            QltkCommand::SetBossHunt {
                auto_focus_boss,
                auto_stick_boss,
                auto_combo_mode,
                boss_filter,
            } => {
                let bh = &mut state.mod_config.boss_hunt;
                if let Some(v) = auto_focus_boss {
                    bh.auto_focus_boss = v;
                }
                if let Some(v) = auto_stick_boss {
                    bh.auto_stick_boss = v;
                }
                if let Some(v) = auto_combo_mode {
                    bh.auto_combo_mode = v.min(3);
                }
                if let Some(f) = boss_filter {
                    bh.boss_filter = f;
                }
            }
            QltkCommand::CastSkill { slot, focus_boss } => {
                crate::boss_hunt::cast_skill_on_boss_or_target(state, net, slot, focus_boss);
            }
            QltkCommand::TriggerComboBurst { mode } => {
                crate::boss_hunt::trigger_combo_burst(state, mode);
            }
            QltkCommand::StartAutoUpgrade {
                kind,
                target_slot,
                spl_template_id,
                target_stars,
                batch_option,
            } => {
                let kind = if kind == 1 {
                    crate::advanced_utils::AutoUpgradeKind::InsertSpl
                } else {
                    crate::advanced_utils::AutoUpgradeKind::Crystalize
                };
                crate::advanced_utils::start_auto_upgrade(
                    state,
                    kind,
                    target_slot,
                    spl_template_id,
                    target_stars,
                    batch_option,
                );
            }
            QltkCommand::StartAutoIntrinsic {
                use_vip,
                keyword,
                min_value,
            } => {
                crate::advanced_utils::start_auto_intrinsic(state, use_vip, keyword, min_value);
            }
            QltkCommand::StartAutoLuckyWheel { spins, batch } => {
                crate::advanced_utils::start_auto_lucky_wheel(state, spins, batch);
            }
            QltkCommand::StopAdvancedUtils => {
                crate::advanced_utils::stop_all_advanced_utils(state);
            }
            QltkCommand::DropItems {
                slot,
                template_ids,
                name_contains,
            } => {
                if let Some(slot) = slot {
                    if state.player.inventory.get(slot).and_then(|s| s.as_ref()).is_some()
                        && !self.drop_queue.contains(&slot)
                    {
                        self.drop_queue.push_back(slot);
                    }
                } else {
                    for slot in collect_matching_bag_slots(state, &template_ids, &name_contains) {
                        if !self.drop_queue.contains(&slot) {
                            self.drop_queue.push_back(slot);
                        }
                    }
                }
            }
            QltkCommand::SetAutoDrop {
                enabled,
                template_ids,
                name_contains,
            } => {
                self.auto_drop = AutoDropRule {
                    enabled,
                    template_ids,
                    name_contains,
                };
            }
            QltkCommand::UseItem { slot } => {
                if state.screen == ScreenMode::Game {
                    if let Ok(slot_i8) = i8::try_from(slot) {
                        net.send(build_use_bag_item(slot_i8));
                    }
                }
            }
            QltkCommand::ReturnHome => {
                if state.screen == ScreenMode::Game {
                    net.send(build_return_home());
                }
            }
            QltkCommand::Revive => {
                if state.screen == ScreenMode::Game {
                    net.send(build_revive());
                }
            }
            QltkCommand::Chat { text } => {
                if state.screen == ScreenMode::Game && !text.trim().is_empty() {
                    if let Ok(msg) = build_zone_chat(text.trim()) {
                        net.send(msg);
                    }
                }
            }
            QltkCommand::SetPetStatus { status } => {
                if state.screen == ScreenMode::Game && state.player.have_pet {
                    net.send(build_pet_status(status));
                }
            }
        }
        false
    }

    fn tick_pending_goto(&mut self, state: &mut GameState, net: &mut NetworkSession) {
        if state.screen != ScreenMode::Game || state.map.is_loading {
            return;
        }
        let Some(goal) = self.pending_goto.as_mut() else {
            return;
        };

        // Step 1: Navigate to target map via XMap if we are on a different map.
        if state.map.map_id != goal.map_id {
            if !goal.started_xmap || state.mod_config.xmap_target != Some(goal.map_id) {
                goal.started_xmap = true;
                xmap::start_xmap(state, net, goal.map_id);
            }
            return;
        }

        // Arrived on target map -> cancel any lingering XMap state.
        if state.mod_config.xmap_target.is_some() {
            xmap::finish_xmap(state, None);
        }

        // Step 2: Switch to target zone if requested.
        if let Some(target_zone) = goal.zone_id {
            if state.map.zone_id != target_zone {
                if goal.zone_attempts >= 5 {
                    state.push_log(format!(
                        "[QLTK] Không thể vào khu {target_zone} sau 5 lần thử, tiếp tục tại khu {}.",
                        state.map.zone_id
                    ));
                } else {
                    let ready = goal
                        .last_zone_attempt
                        .is_none_or(|t| t.elapsed() >= ZONE_RETRY_INTERVAL);
                    if ready {
                        goal.last_zone_attempt = Some(Instant::now());
                        goal.zone_attempts = goal.zone_attempts.saturating_add(1);
                        net.send(build_change_zone(target_zone));
                    }
                    return;
                }
            }
        }

        // Step 3: Optional coordinate move, lock position, and auto-farm toggle.
        let goal = self.pending_goto.take().unwrap();
        if let (Some(tx), Some(ty)) = (goal.x, goal.y) {
            xmap::fast_move_char(state, net, tx, ty);
            if goal.lock_pos {
                state.mod_config.lock_position = true;
                state.mod_config.lock_x = tx;
                state.mod_config.lock_y = ty;
            }
        } else if goal.lock_pos {
            state.mod_config.lock_position = true;
            state.mod_config.lock_x = state.player.x;
            state.mod_config.lock_y = state.player.y;
        }
        if let Some(farm) = goal.auto_farm {
            state.mod_config.auto_attack = farm;
        }
        self.force_telemetry = true;
    }

    fn tick_drop_queue(&mut self, state: &mut GameState, net: &mut NetworkSession) {
        if state.screen != ScreenMode::Game || state.map.is_loading || self.drop_queue.is_empty() {
            return;
        }
        if self.last_drop_at.elapsed() < DROP_INTERVAL {
            return;
        }
        while let Some(slot) = self.drop_queue.pop_front() {
            if state
                .player
                .inventory
                .get(slot)
                .and_then(|s| s.as_ref())
                .is_none()
            {
                continue;
            }
            if let Ok(slot_i8) = i8::try_from(slot) {
                net.send(build_drop_bag_item(slot_i8));
                self.last_drop_at = Instant::now();
                self.force_telemetry = true;
                break;
            }
        }
    }

    fn tick_auto_drop(&mut self, state: &GameState) {
        if !self.auto_drop.enabled
            || state.screen != ScreenMode::Game
            || self.last_auto_drop_scan.elapsed() < AUTO_DROP_INTERVAL
        {
            return;
        }
        self.last_auto_drop_scan = Instant::now();
        for slot in collect_matching_bag_slots(
            state,
            &self.auto_drop.template_ids,
            &self.auto_drop.name_contains,
        ) {
            if !self.drop_queue.contains(&slot) {
                self.drop_queue.push_back(slot);
            }
        }
    }
}

pub fn collect_matching_bag_slots(
    state: &GameState,
    template_ids: &[i16],
    name_contains: &[String],
) -> Vec<usize> {
    if template_ids.is_empty() && name_contains.is_empty() {
        return Vec::new();
    }
    let needles: Vec<String> = name_contains
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut slots = Vec::new();
    for (idx, item) in state.player.inventory.iter().enumerate() {
        let Some(item) = item.as_ref() else {
            continue;
        };
        if template_ids.contains(&item.template_id) {
            slots.push(idx);
            continue;
        }
        if !needles.is_empty() {
            let name = state
                .item_templates
                .get(&item.template_id)
                .map_or("", |tpl| tpl.name.as_str())
                .to_lowercase();
            if needles.iter().any(|needle| name.contains(needle)) {
                slots.push(idx);
            }
        }
    }
    slots
}

fn item_to_telemetry(state: &GameState, slot: usize, item: &ItemEntry) -> ItemTelemetry {
    let tpl = state.item_templates.get(&item.template_id);
    let name = tpl.map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |t| t.name.clone(),
    );
    let item_type = tpl.map_or(-1, |t| t.item_type);
    let options = item
        .options
        .iter()
        .map(|opt| state.format_option(opt))
        .collect();
    let skh_set = crate::auto_items::item_skh_set_name(item, state);
    ItemTelemetry {
        slot,
        template_id: item.template_id,
        name,
        quantity: item.quantity,
        item_type,
        options,
        stars: crate::auto_items::item_star_slots(item),
        spl_stars: crate::auto_items::item_spl_stars(item),
        upgrade_level: crate::auto_items::item_upgrade_level(item),
        is_god: crate::auto_items::is_god_equipment(item, state),
        is_skh: skh_set.is_some(),
        skh_set_name: skh_set.unwrap_or_default(),
        slot_kind: crate::auto_items::item_slot_kind_label(item_type).to_owned(),
    }
}

pub fn count_gold_bars(state: &GameState) -> i64 {
    state
        .player
        .inventory
        .iter()
        .chain(state.player.box_items.iter())
        .flatten()
        .filter(|item| item.template_id == GOLD_BAR_TEMPLATE_ID)
        .map(|item| item.quantity.max(0))
        .sum()
}

pub fn build_telemetry(
    account_id: &str,
    pid: u32,
    state: &GameState,
    connected: bool,
    pending_goto_map: Option<i32>,
    pending_goto_zone: Option<i8>,
    auto_drop_enabled: bool,
) -> TelemetryEnvelope {
    let screen = match state.screen {
        ScreenMode::Login => "Login",
        ScreenMode::CreateChar => "CreateChar",
        ScreenMode::Loading => "Loading",
        ScreenMode::Game => "Game",
    };
    let map_name = if !state.map.map_name.trim().is_empty() {
        state.map.map_name.clone()
    } else if state.screen == ScreenMode::Game {
        xmap::map_name_for_id(state, state.map.map_id)
    } else {
        String::new()
    };
    let inventory = state
        .player
        .inventory
        .iter()
        .enumerate()
        .filter_map(|(slot, item)| item.as_ref().map(|it| item_to_telemetry(state, slot, it)))
        .collect();
    let equipment = state
        .player
        .equipment
        .iter()
        .enumerate()
        .filter_map(|(slot, item)| item.as_ref().map(|it| item_to_telemetry(state, slot, it)))
        .collect();
    let box_items = state
        .player
        .box_items
        .iter()
        .enumerate()
        .filter_map(|(slot, item)| item.as_ref().map(|it| item_to_telemetry(state, slot, it)))
        .collect();

    TelemetryEnvelope {
        kind: "telemetry",
        account_id: account_id.to_owned(),
        pid,
        screen,
        connected,
        status: state.status_banner.clone(),
        player: PlayerTelemetry {
            id: state.player.id,
            name: state.player.name.clone(),
            gender: state.player.gender,
            power: state.player.power,
            potential: state.player.potential,
            hp: state.player.hp,
            max_hp: state.player.max_hp,
            mp: state.player.mp,
            max_mp: state.player.max_mp,
            damage: state.player.damage,
            defense: state.player.defense,
            critical: state.player.critical,
            gold: state.player.gold,
            gems: state.player.gems,
            ruby: state.player.ruby,
            gold_bars: count_gold_bars(state),
            dead: state.player.dead,
            x: state.player.x,
            y: state.player.y,
            map_id: state.map.map_id,
            map_name,
            zone_id: state.map.zone_id,
            have_pet: state.player.have_pet,
            pet_name: state.pet.name.clone(),
            pet_power: state.pet.power,
            mobs_killed: state.farm_stats.mobs_killed,
            yadrat_points: crate::auto_items::count_yadrat_points(state),
            yadrat_costumes: crate::auto_items::count_yadrat_costumes(state),
        },
        mods: ModTelemetry {
            auto_attack: state.mod_config.auto_attack,
            auto_ak: state.mod_config.auto_ak,
            dich_chuyen_pem: state.mod_config.dich_chuyen_pem,
            auto_skill_rotation: state.mod_config.auto_skill_rotation,
            auto_pick: state.mod_config.auto_pick,
            pick_only_mine: state.mod_config.pick_only_mine,
            avoid_super_mob: state.mod_config.avoid_super_mob,
            auto_dodge_boss: state.mod_config.auto_dodge_boss,
            auto_empty_zone: state.mod_config.auto_empty_zone,
            auto_goback: state.mod_config.auto_goback,
            goback_map_id: state.mod_config.goback_map_id,
            goback_zone_id: state.mod_config.goback_zone_id,
            auto_discard_non_skh: state.mod_config.auto_discard_non_skh,
            auto_discard_god_items: state.mod_config.auto_discard_god_items,
            auto_harvest_beans: state.mod_config.auto_harvest_beans,
            auto_donate_beans: state.mod_config.auto_donate_beans,
            auto_attack_on_pet_call: state.mod_config.auto_attack_on_pet_call,
            auto_store_vip_to_box: state.mod_config.auto_store_vip_to_box,
            auto_sell_trash_under_4star: state.mod_config.auto_sell_trash_under_4star,
            auto_trade_active: state.mod_config.auto_trade_task.is_some(),
            bo_mong_enabled: state.mod_config.bo_mong.enabled,
            bo_mong_status: state.mod_config.bo_mong.status_text.clone(),
            boss_scan_active: state.mod_config.boss_hunt.scan_task.is_some(),
            auto_focus_boss: state.mod_config.boss_hunt.auto_focus_boss,
            auto_stick_boss: state.mod_config.boss_hunt.auto_stick_boss,
            auto_combo_mode: state.mod_config.boss_hunt.auto_combo_mode,
            auto_revive: state.mod_config.auto_revive,
            auto_revive_mode: state.mod_config.auto_revive_mode,
            auto_reconnect: state.mod_config.auto_reconnect,
            auto_bean_hp_percent: state.mod_config.auto_bean_hp_percent,
            auto_bean_mp_percent: state.mod_config.auto_bean_mp_percent,
            hide_background: state.mod_config.hide_background,
            hide_other_players: state.mod_config.hide_other_players,
            reduce_effects: state.mod_config.reduce_effects,
            lock_position: state.mod_config.lock_position,
            lock_x: state.mod_config.lock_x,
            lock_y: state.mod_config.lock_y,
            xmap_target: state.mod_config.xmap_target,
            pending_goto_map,
            pending_goto_zone,
            auto_drop_enabled,
        },
        detected_boss: crate::boss_hunt::current_detected_boss(state).map(|b| {
            DetectedBossTelemetry {
                name: b.name,
                hp: b.hp,
                max_hp: b.max_hp,
                map_id: b.map_id,
                map_name: b.map_name,
                zone_id: b.zone_id,
                x: b.x,
                y: b.y,
            }
        }),
        inventory,
        equipment,
        box_items,
    }
}

fn run_ipc_worker(
    port: u16,
    token: String,
    account_id: String,
    pid: u32,
    cmd_tx: Sender<QltkCommand>,
    out_rx: Receiver<String>,
) {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut latest_telemetry: Option<String> = None;

    loop {
        while let Ok(line) = out_rx.try_recv() {
            latest_telemetry = Some(line);
        }
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let hello = HelloMessage {
            kind: "hello",
            token: &token,
            account_id: &account_id,
            pid,
        };
        if serde_json::to_string(&hello)
            .ok()
            .and_then(|line| writeln!(stream, "{line}").ok())
            .is_none()
        {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        if let Some(ref line) = latest_telemetry {
            let _ = writeln!(stream, "{line}");
        }

        let Ok(read_stream) = stream.try_clone() else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let reader_tx = cmd_tx.clone();
        let reader_handle = std::thread::spawn(move || {
            let mut reader = BufReader::new(read_stream);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(cmd) = serde_json::from_str::<QltkCommand>(trimmed) {
                            if reader_tx.send(cmd).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        });

        loop {
            if reader_handle.is_finished() {
                break;
            }
            match out_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(mut line) => {
                    while let Ok(newer) = out_rx.try_recv() {
                        line = newer;
                    }
                    latest_telemetry = Some(line.clone());
                    if writeln!(stream, "{line}").is_err() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        let _ = stream.shutdown(std::net::Shutdown::Both);
        let _ = reader_handle.join();
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemTemplate;

    fn sample_state() -> GameState {
        let mut state = GameState::new("127.0.0.1".to_owned(), 14445);
        state.screen = ScreenMode::Game;
        state.player.name = "VuongLam".to_owned();
        state.player.gold = 500_000_000;
        state.player.gems = 12_000;
        state.player.ruby = 34_000;
        state.item_templates.insert(
            457,
            ItemTemplate {
                id: 457,
                name: "Thỏi vàng".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            18,
            ItemTemplate {
                id: 18,
                name: "Ngọc Rồng 5 sao".to_owned(),
                ..Default::default()
            },
        );
        state.item_templates.insert(
            200,
            ItemTemplate {
                id: 200,
                name: "Áo vải thô".to_owned(),
                ..Default::default()
            },
        );
        state.player.inventory = vec![
            Some(ItemEntry {
                slot: 0,
                template_id: 457,
                quantity: 120,
                info: String::new(),
                content: String::new(),
                options: Vec::new(),
            }),
            Some(ItemEntry {
                slot: 1,
                template_id: 200,
                quantity: 1,
                info: String::new(),
                content: String::new(),
                options: Vec::new(),
            }),
            Some(ItemEntry {
                slot: 2,
                template_id: 18,
                quantity: 3,
                info: String::new(),
                content: String::new(),
                options: Vec::new(),
            }),
        ];
        state.player.box_items = vec![Some(ItemEntry {
            slot: 0,
            template_id: 457,
            quantity: 80,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        })];
        state
    }

    #[test]
    fn telemetry_counts_gold_bars_across_bag_and_box_and_matches_drop_filters() {
        let state = sample_state();
        assert_eq!(count_gold_bars(&state), 200);
        let snap = build_telemetry("acc-1", 42, &state, true, Some(4), Some(2), false);
        assert_eq!(snap.player.gold_bars, 200);
        assert_eq!(snap.inventory.len(), 3);
        assert_eq!(snap.mods.pending_goto_map, Some(4));
        assert_eq!(snap.mods.pending_goto_zone, Some(2));

        let slots = collect_matching_bag_slots(&state, &[18], &["vải thô".to_owned()]);
        assert_eq!(slots, vec![1, 2]);
    }

    #[test]
    fn command_set_mod_lite_mode_and_goto_deserialize_cleanly() {
        let raw = r#"{"cmd":"set_mod","auto_attack":true,"lite_mode":true,"auto_bean_hp_percent":45}"#;
        let parsed: QltkCommand = serde_json::from_str(raw).unwrap();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (out_tx, _out_rx) = mpsc::channel();
        let mut bridge = QltkBridge {
            account_id: "a1".to_owned(),
            pid: 1,
            cmd_rx,
            out_tx,
            last_telemetry: Instant::now(),
            force_telemetry: false,
            pending_goto: None,
            drop_queue: VecDeque::new(),
            last_drop_at: Instant::now(),
            auto_drop: AutoDropRule::default(),
            last_auto_drop_scan: Instant::now(),
        };
        let mut state = sample_state();
        let mut net = NetworkSession::new();
        cmd_tx.send(parsed).unwrap();
        assert!(!bridge.tick(&mut state, &mut net));
        assert!(state.mod_config.auto_attack);
        assert!(state.mod_config.hide_background);
        assert!(state.mod_config.hide_other_players);
        assert!(state.mod_config.reduce_effects);
        assert_eq!(state.mod_config.auto_bean_hp_percent, 45);
    }
}
