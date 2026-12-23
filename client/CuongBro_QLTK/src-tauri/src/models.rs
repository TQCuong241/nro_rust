use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct AccountSetup {
    pub map_id: Option<i32>,
    pub zone_id: Option<i8>,
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub lock_pos: bool,
    pub auto_farm: bool,
    pub auto_pick: bool,
    pub lite_mode: bool,
    pub auto_goback: bool,
    pub auto_skill_rotation: bool,
    pub auto_empty_zone: bool,
    pub auto_dodge_boss: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ItemSnapshot {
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

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct CachedAssets {
    pub character_name: String,
    pub gender: i8,
    pub power: i64,
    pub potential: i64,
    pub gold: i64,
    pub gems: i64,
    pub ruby: i64,
    pub gold_bars: i64,
    pub yadrat_points: i64,
    pub yadrat_costumes: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i8,
    pub max_hp: i64,
    pub max_mp: i64,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub have_pet: bool,
    pub pet_name: String,
    pub pet_power: i64,
    pub inventory: Vec<ItemSnapshot>,
    pub equipment: Vec<ItemSnapshot>,
    pub box_items: Vec<ItemSnapshot>,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct StoredAccount {
    pub id: String,
    pub username: String,
    /// Encrypted via Windows DPAPI (`dpapi:<hex>`) on disk.
    pub password_enc: String,
    pub label: String,
    pub group: String,
    pub server_host: String,
    pub server_port: u16,
    pub proxy: String,
    pub note: String,
    pub setup: AccountSetup,
    pub cached_assets: CachedAssets,
}

impl Default for StoredAccount {
    fn default() -> Self {
        Self {
            id: String::new(),
            username: String::new(),
            password_enc: String::new(),
            label: String::new(),
            group: "Mặc định".to_owned(),
            server_host: String::new(),
            server_port: 14445,
            proxy: String::new(),
            note: String::new(),
            setup: AccountSetup::default(),
            cached_assets: CachedAssets::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct DropPreset {
    pub id: String,
    pub name: String,
    pub template_ids: Vec<i16>,
    pub name_contains: Vec<String>,
}

impl Default for DropPreset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            template_ids: Vec::new(),
            name_contains: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AppSettings {
    pub client_exe_path: String,
    pub default_host: String,
    pub default_port: u16,
    pub window_width: i32,
    pub window_height: i32,
    pub launch_delay_ms: u64,
    pub auto_restart_crashed: bool,
    pub grid_preset: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            client_exe_path: String::new(),
            default_host: String::new(),
            default_port: 14445,
            window_width: 720,
            window_height: 430,
            launch_delay_ms: 1_200,
            auto_restart_crashed: false,
            grid_preset: "auto".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PersistedStore {
    pub settings: AppSettings,
    pub accounts: Vec<StoredAccount>,
    pub drop_presets: Vec<DropPreset>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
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

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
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

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct DetectedBossSnapshot {
    pub name: String,
    pub hp: i64,
    pub max_hp: i64,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LiveSessionView {
    pub running: bool,
    pub pid: Option<u32>,
    pub ipc_connected: bool,
    pub screen: String,
    pub server_connected: bool,
    pub status: String,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub dead: bool,
    pub x: i16,
    pub y: i16,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i8,
    pub mobs_killed: u64,
    pub mods: ModTelemetry,
    pub detected_boss: Option<DetectedBossSnapshot>,
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccountView {
    pub id: String,
    pub username: String,
    pub has_password: bool,
    pub label: String,
    pub group: String,
    pub server_host: String,
    pub server_port: u16,
    pub proxy: String,
    pub note: String,
    pub setup: AccountSetup,
    pub assets: CachedAssets,
    pub live: LiveSessionView,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PortfolioSummary {
    pub total_accounts: usize,
    pub online_accounts: usize,
    pub running_windows: usize,
    pub farming_accounts: usize,
    pub total_gold: i64,
    pub total_gold_bars: i64,
    pub total_gems: i64,
    pub total_ruby: i64,
    pub total_power: i64,
    pub total_mobs_killed: u64,
    pub total_yadrat_points: i64,
    pub total_yadrat_costumes: i64,
    pub total_skh_items: usize,
    pub total_god_items: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct SpottedBossEntry {
    pub account_id: String,
    pub account_name: String,
    pub boss: DetectedBossSnapshot,
}

#[derive(Clone, Debug, Serialize)]
pub struct DashboardSnapshot {
    pub ipc_port: u16,
    pub settings: AppSettings,
    pub summary: PortfolioSummary,
    pub groups: Vec<String>,
    pub accounts: Vec<AccountView>,
    pub drop_presets: Vec<DropPreset>,
    pub spotted_bosses: Vec<SpottedBossEntry>,
    pub auto_pull_fleet_to_boss: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SaveAccountInput {
    pub id: Option<String>,
    pub username: String,
    pub password: Option<String>,
    pub label: String,
    pub group: String,
    pub server_host: String,
    pub server_port: u16,
    pub proxy: String,
    pub note: String,
    pub setup: Option<AccountSetup>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ClientCommand {
    GoTo {
        map_id: i32,
        zone_id: Option<i8>,
        x: Option<i16>,
        y: Option<i16>,
        lock_pos: bool,
        auto_farm: Option<bool>,
    },
    ChangeZone {
        zone_id: i8,
    },
    StopMove,
    SetMod {
        auto_attack: Option<bool>,
        auto_ak: Option<bool>,
        dich_chuyen_pem: Option<bool>,
        auto_skill_rotation: Option<bool>,
        auto_pick: Option<bool>,
        pick_only_mine: Option<bool>,
        avoid_super_mob: Option<bool>,
        auto_dodge_boss: Option<bool>,
        auto_empty_zone: Option<bool>,
        auto_goback: Option<bool>,
        auto_discard_non_skh: Option<bool>,
        auto_discard_god_items: Option<bool>,
        auto_discard_existing_bag: Option<bool>,
        auto_harvest_beans: Option<bool>,
        auto_donate_beans: Option<bool>,
        auto_ask_beans: Option<bool>,
        auto_attack_on_pet_call: Option<bool>,
        auto_store_vip_to_box: Option<bool>,
        auto_sell_trash_under_4star: Option<bool>,
        auto_revive: Option<bool>,
        auto_revive_mode: Option<u8>,
        auto_reconnect: Option<bool>,
        auto_bean_hp_percent: Option<u8>,
        auto_bean_mp_percent: Option<u8>,
        hide_background: Option<bool>,
        hide_other_players: Option<bool>,
        reduce_effects: Option<bool>,
        lock_position: Option<bool>,
        lock_x: Option<i16>,
        lock_y: Option<i16>,
        lite_mode: Option<bool>,
    },
    SetGoback {
        enabled: bool,
        map_id: Option<i32>,
        zone_id: Option<i8>,
        x: Option<i16>,
        y: Option<i16>,
        lock_pos: bool,
        auto_farm: bool,
        auto_pick: bool,
    },
    SwitchEmptyZone,
    StartTradeReceive {
        map_id: i32,
        zone_id: i8,
    },
    StartTradeSend {
        receiver_name: String,
        receiver_player_id: Option<i32>,
        map_id: i32,
        zone_id: i8,
        include_gold: bool,
        keep_gold: i64,
        include_gold_bars: bool,
        include_skh: bool,
        include_god: bool,
        include_star4: bool,
        include_dragon_balls: bool,
        custom_template_ids: Vec<i16>,
        return_after: bool,
    },
    StopTrade,
    SellTrashNow,
    SetBoMong {
        enabled: bool,
        difficulty: u8,
        max_mob_count: u32,
        cancel_unreachable_map: bool,
        cancel_single_mob: bool,
        auto_quit_when_done: bool,
    },
    StartBossScan {
        map_id: i32,
        zones: Vec<i8>,
        boss_filter: String,
    },
    StopBossScan,
    SetBossHunt {
        auto_focus_boss: Option<bool>,
        auto_stick_boss: Option<bool>,
        auto_combo_mode: Option<u8>,
        boss_filter: Option<String>,
    },
    CastSkill {
        slot: usize,
        focus_boss: bool,
    },
    TriggerComboBurst {
        mode: u8,
    },
    StartAutoUpgrade {
        kind: u8,
        target_slot: usize,
        spl_template_id: i16,
        target_stars: u8,
        batch_option: i8,
    },
    StartAutoIntrinsic {
        use_vip: bool,
        keyword: String,
        min_value: u32,
    },
    StartAutoLuckyWheel {
        spins: u32,
        batch: u8,
    },
    StopAdvancedUtils,
    DropItems {
        slot: Option<usize>,
        template_ids: Vec<i16>,
        name_contains: Vec<String>,
    },
    SetAutoDrop {
        enabled: bool,
        template_ids: Vec<i16>,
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetModPatch {
    pub account_ids: Vec<String>,
    pub auto_attack: Option<bool>,
    pub auto_ak: Option<bool>,
    pub dich_chuyen_pem: Option<bool>,
    pub auto_skill_rotation: Option<bool>,
    pub auto_pick: Option<bool>,
    pub pick_only_mine: Option<bool>,
    pub avoid_super_mob: Option<bool>,
    pub auto_dodge_boss: Option<bool>,
    pub auto_empty_zone: Option<bool>,
    pub auto_goback: Option<bool>,
    pub auto_discard_non_skh: Option<bool>,
    pub auto_discard_god_items: Option<bool>,
    pub auto_discard_existing_bag: Option<bool>,
    pub auto_harvest_beans: Option<bool>,
    pub auto_donate_beans: Option<bool>,
    pub auto_ask_beans: Option<bool>,
    pub auto_attack_on_pet_call: Option<bool>,
    pub auto_store_vip_to_box: Option<bool>,
    pub auto_sell_trash_under_4star: Option<bool>,
    pub auto_revive: Option<bool>,
    pub auto_revive_mode: Option<u8>,
    pub auto_reconnect: Option<bool>,
    pub auto_bean_hp_percent: Option<u8>,
    pub auto_bean_mp_percent: Option<u8>,
    pub hide_background: Option<bool>,
    pub hide_other_players: Option<bool>,
    pub reduce_effects: Option<bool>,
    pub lock_position: Option<bool>,
    pub lock_x: Option<i16>,
    pub lock_y: Option<i16>,
    pub lite_mode: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetGoToRequest {
    pub account_ids: Vec<String>,
    pub map_id: i32,
    pub zone_id: Option<i8>,
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub lock_pos: bool,
    pub auto_farm: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetDropRequest {
    pub account_ids: Vec<String>,
    pub slot: Option<usize>,
    pub template_ids: Vec<i16>,
    pub name_contains: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetAutoDropRequest {
    pub account_ids: Vec<String>,
    pub enabled: bool,
    pub template_ids: Vec<i16>,
    pub name_contains: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetTradeCollectRequest {
    pub sender_ids: Vec<String>,
    pub receiver_account_id: String,
    pub map_id: i32,
    pub zone_id: i8,
    pub include_gold: bool,
    pub keep_gold: i64,
    pub include_gold_bars: bool,
    pub include_skh: bool,
    pub include_god: bool,
    pub include_star4: bool,
    pub include_dragon_balls: bool,
    pub custom_template_ids: Vec<i16>,
    pub return_after: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetBoMongRequest {
    pub account_ids: Vec<String>,
    pub enabled: bool,
    pub difficulty: u8,
    pub max_mob_count: u32,
    pub cancel_unreachable_map: bool,
    pub cancel_single_mob: bool,
    pub auto_quit_when_done: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetBossScanRequest {
    pub account_ids: Vec<String>,
    pub map_id: i32,
    pub total_zones: u8,
    pub boss_filter: String,
    pub auto_pull_fleet: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetBossHuntRequest {
    pub account_ids: Vec<String>,
    pub auto_focus_boss: Option<bool>,
    pub auto_stick_boss: Option<bool>,
    pub auto_combo_mode: Option<u8>,
    pub boss_filter: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetUpgradeRequest {
    pub account_ids: Vec<String>,
    pub kind: u8,
    pub target_slot: usize,
    pub spl_template_id: i16,
    pub target_stars: u8,
    pub batch_option: i8,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FleetIntrinsicRequest {
    pub account_ids: Vec<String>,
    pub use_vip: bool,
    pub keyword: String,
    pub min_value: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InboundTelemetry {
    #[serde(rename = "type")]
    pub kind: String,
    pub account_id: String,
    pub pid: u32,
    pub screen: String,
    pub connected: bool,
    pub status: String,
    pub player: PlayerTelemetry,
    pub mods: ModTelemetry,
    #[serde(default)]
    pub detected_boss: Option<DetectedBossSnapshot>,
    pub inventory: Vec<ItemSnapshot>,
    pub equipment: Vec<ItemSnapshot>,
    pub box_items: Vec<ItemSnapshot>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InboundHello {
    #[serde(rename = "type")]
    pub kind: String,
    pub token: String,
    pub account_id: String,
    pub pid: u32,
}

pub fn default_drop_presets() -> Vec<DropPreset> {
    vec![
        DropPreset {
            id: "preset-basic-gear".to_owned(),
            name: "Đồ trắng cơ bản (Áo/Quần/Găng/Giày vải)".to_owned(),
            template_ids: vec![0, 1, 2, 6, 7, 8, 21, 22, 23, 27, 28, 29],
            name_contains: vec!["vải thô".to_owned(), "vải sợi".to_owned()],
        },
        DropPreset {
            id: "preset-trash-drops".to_owned(),
            name: "Đá nâng cấp vụn / Rác up quái".to_owned(),
            template_ids: vec![220, 221, 222, 223, 224],
            name_contains: vec![],
        },
    ]
}

pub fn build_dashboard_snapshot(
    ipc_port: u16,
    store: &PersistedStore,
    live_map: &HashMap<String, LiveSessionView>,
    auto_pull_fleet_to_boss: bool,
) -> DashboardSnapshot {
    let mut summary = PortfolioSummary {
        total_accounts: store.accounts.len(),
        ..Default::default()
    };
    let mut group_set: Vec<String> = Vec::new();
    let mut accounts = Vec::with_capacity(store.accounts.len());
    let mut spotted_bosses = Vec::new();

    for acc in &store.accounts {
        let g = if acc.group.trim().is_empty() {
            "Mặc định".to_owned()
        } else {
            acc.group.trim().to_owned()
        };
        if !group_set.contains(&g) {
            group_set.push(g.clone());
        }
        let live = live_map.get(&acc.id).cloned().unwrap_or_default();
        if live.running {
            summary.running_windows += 1;
        }
        if live.ipc_connected && live.screen == "Game" {
            summary.online_accounts += 1;
        }
        if live.ipc_connected && live.mods.auto_attack {
            summary.farming_accounts += 1;
        }
        summary.total_gold = summary.total_gold.saturating_add(acc.cached_assets.gold);
        summary.total_gold_bars = summary
            .total_gold_bars
            .saturating_add(acc.cached_assets.gold_bars);
        summary.total_gems = summary.total_gems.saturating_add(acc.cached_assets.gems);
        summary.total_ruby = summary.total_ruby.saturating_add(acc.cached_assets.ruby);
        summary.total_power = summary.total_power.saturating_add(acc.cached_assets.power);
        summary.total_mobs_killed = summary.total_mobs_killed.saturating_add(live.mobs_killed);
        summary.total_yadrat_points = summary
            .total_yadrat_points
            .saturating_add(acc.cached_assets.yadrat_points);
        summary.total_yadrat_costumes = summary
            .total_yadrat_costumes
            .saturating_add(acc.cached_assets.yadrat_costumes);
        for item in acc
            .cached_assets
            .inventory
            .iter()
            .chain(acc.cached_assets.equipment.iter())
            .chain(acc.cached_assets.box_items.iter())
        {
            if item.is_skh {
                summary.total_skh_items += 1;
            }
            if item.is_god {
                summary.total_god_items += 1;
            }
        }

        if live.ipc_connected {
            if let Some(boss) = live.detected_boss.clone() {
                let acc_name = if !acc.cached_assets.character_name.is_empty() {
                    acc.cached_assets.character_name.clone()
                } else {
                    acc.username.clone()
                };
                spotted_bosses.push(SpottedBossEntry {
                    account_id: acc.id.clone(),
                    account_name: acc_name,
                    boss,
                });
            }
        }
        accounts.push(AccountView {
            id: acc.id.clone(),
            username: acc.username.clone(),
            has_password: !acc.password_enc.is_empty(),
            label: acc.label.clone(),
            group: g,
            server_host: acc.server_host.clone(),
            server_port: acc.server_port,
            proxy: acc.proxy.clone(),
            note: acc.note.clone(),
            setup: acc.setup.clone(),
            assets: acc.cached_assets.clone(),
            live,
        });
    }

    DashboardSnapshot {
        ipc_port,
        settings: store.settings.clone(),
        summary,
        groups: group_set,
        accounts,
        drop_presets: store.drop_presets.clone(),
        spotted_bosses,
        auto_pull_fleet_to_boss,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_wire_protocol_and_portfolio_summary_match_client_bridge() {
        let hello_json = r#"{"type":"hello","token":"tok123","account_id":"acc-1","pid":4242}"#;
        let hello: InboundHello = serde_json::from_str(hello_json).expect("parse hello");
        assert_eq!(hello.kind, "hello");
        assert_eq!(hello.token, "tok123");
        assert_eq!(hello.account_id, "acc-1");
        assert_eq!(hello.pid, 4242);

        let cmd = ClientCommand::GoTo {
            map_id: 27,
            zone_id: Some(3),
            x: Some(400),
            y: Some(336),
            lock_pos: true,
            auto_farm: Some(true),
        };
        let encoded = serde_json::to_string(&cmd).expect("encode goto");
        assert!(encoded.contains(r#""cmd":"go_to""#));
        assert!(encoded.contains(r#""map_id":27"#));

        let partial_mod_patch = r#"{"account_ids":["acc-1"],"auto_attack":true,"lite_mode":true}"#;
        let patch: FleetModPatch =
            serde_json::from_str(partial_mod_patch).expect("parse partial mod patch");
        assert_eq!(patch.auto_attack, Some(true));
        assert_eq!(patch.lite_mode, Some(true));
        assert_eq!(patch.auto_pick, None);

        let mut store = PersistedStore::default();
        store.accounts.push(StoredAccount {
            id: "acc-1".to_owned(),
            username: "cuong1".to_owned(),
            group: "Up Đệ".to_owned(),
            cached_assets: CachedAssets {
                gold: 2_000_000_000,
                gold_bars: 50,
                gems: 100_000,
                ruby: 500,
                power: 40_000_000_000,
                ..Default::default()
            },
            ..Default::default()
        });
        store.accounts.push(StoredAccount {
            id: "acc-2".to_owned(),
            username: "cuong2".to_owned(),
            group: "Săn Boss".to_owned(),
            cached_assets: CachedAssets {
                gold: 500_000_000,
                gold_bars: 12,
                gems: 25_000,
                ruby: 200,
                power: 15_000_000_000,
                ..Default::default()
            },
            ..Default::default()
        });
        let mut live = HashMap::new();
        live.insert(
            "acc-1".to_owned(),
            LiveSessionView {
                running: true,
                pid: Some(4242),
                ipc_connected: true,
                screen: "Game".to_owned(),
                mobs_killed: 123,
                mods: ModTelemetry {
                    auto_attack: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        let snap = build_dashboard_snapshot(55555, &store, &live, false);
        assert_eq!(snap.summary.total_accounts, 2);
        assert_eq!(snap.summary.online_accounts, 1);
        assert_eq!(snap.summary.farming_accounts, 1);
        assert_eq!(snap.summary.total_gold, 2_500_000_000);
        assert_eq!(snap.summary.total_gold_bars, 62);
        assert_eq!(snap.summary.total_gems, 125_000);
        assert_eq!(snap.summary.total_ruby, 700);
        assert_eq!(snap.summary.total_power, 55_000_000_000);
        assert_eq!(snap.summary.total_mobs_killed, 123);
        assert_eq!(snap.groups, vec!["Up Đệ", "Săn Boss"]);
    }
}
