mod crypto;
mod ipc;
mod launcher;
mod models;
mod storage;
mod window_mgr;

use ipc::QltkSharedState;
use models::{
    AccountSetup, AppSettings, ClientCommand, DashboardSnapshot, DropPreset, FleetAutoDropRequest,
    FleetBoMongRequest, FleetBossHuntRequest, FleetBossScanRequest, FleetDropRequest,
    FleetGoToRequest, FleetIntrinsicRequest, FleetModPatch, FleetTradeCollectRequest,
    FleetUpgradeRequest, SaveAccountInput, StoredAccount,
};
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

struct ManagedQltk(Arc<QltkSharedState>);

#[tauri::command]
fn get_dashboard_state(state: State<'_, ManagedQltk>) -> DashboardSnapshot {
    state.0.snapshot()
}

fn server_host(value: &str) -> Result<String, String> {
    let host = value.trim();
    if host.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-')) {
        Ok(host.to_owned())
    } else {
        Err("Nhập IP hoặc tên miền máy chủ. Nhập port ở ô riêng.".to_owned())
    }
}

#[tauri::command]
fn save_account(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    input: SaveAccountInput,
) -> Result<DashboardSnapshot, String> {
    let username = input.username.trim().to_owned();
    if username.is_empty() {
        return Err("Tên tài khoản không được để trống.".to_owned());
    }
    let mut store = state.0.store.lock().expect("store lock");
    let group = if input.group.trim().is_empty() {
        "Mặc định".to_owned()
    } else {
        input.group.trim().to_owned()
    };
    let host = server_host(&input.server_host)?;
    let port = if input.server_port == 0 {
        store.settings.default_port
    } else {
        input.server_port
    };

    if let Some(id) = input.id.filter(|s| !s.trim().is_empty()) {
        let acc = store
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| "Không tìm thấy tài khoản cần sửa.".to_owned())?;
        acc.username = username;
        if let Some(pw) = input.password.filter(|p| !p.is_empty()) {
            acc.password_enc = crypto::encrypt_password(&pw);
        }
        acc.label = input.label.trim().to_owned();
        acc.group = group;
        acc.server_host = host;
        acc.server_port = port;
        acc.proxy = input.proxy.trim().to_owned();
        acc.note = input.note.trim().to_owned();
        if let Some(setup) = input.setup {
            acc.setup = setup;
        }
    } else {
        let pw = input.password.unwrap_or_default();
        if pw.is_empty() {
            return Err("Mật khẩu không được để trống khi thêm tài khoản mới.".to_owned());
        }
        store.accounts.push(StoredAccount {
            id: Uuid::new_v4().to_string(),
            username,
            password_enc: crypto::encrypt_password(&pw),
            label: input.label.trim().to_owned(),
            group,
            server_host: host,
            server_port: port,
            proxy: input.proxy.trim().to_owned(),
            note: input.note.trim().to_owned(),
            setup: input.setup.unwrap_or_default(),
            cached_assets: Default::default(),
        });
    }
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[tauri::command]
fn import_accounts_bulk(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    raw_lines: String,
    group: String,
    server_host: String,
    server_port: u16,
) -> Result<(usize, DashboardSnapshot), String> {
    let mut store = state.0.store.lock().expect("store lock");
    let group = if group.trim().is_empty() {
        "Mặc định".to_owned()
    } else {
        group.trim().to_owned()
    };
    let host = self::server_host(&server_host)?;
    let port = if server_port == 0 {
        store.settings.default_port
    } else {
        server_port
    };
    let mut added = 0usize;
    for line in raw_lines.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = if trimmed.contains('|') {
            trimmed.split('|').collect()
        } else if trimmed.contains(':') {
            trimmed.split(':').collect()
        } else {
            trimmed.split_whitespace().collect()
        };
        if parts.len() < 2 {
            continue;
        }
        let username = parts[0].trim();
        let password = parts[1].trim();
        let label = parts.get(2).map_or("", |s| s.trim());
        let line_group = parts
            .get(3)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(&group);
        let line_proxy = parts.get(4).map_or("", |s| s.trim());
        if username.is_empty() || password.is_empty() {
            continue;
        }
        if let Some(existing) = store
            .accounts
            .iter_mut()
            .find(|a| a.username.eq_ignore_ascii_case(username) && a.server_host == host && a.server_port == port)
        {
            existing.password_enc = crypto::encrypt_password(password);
            if !label.is_empty() {
                existing.label = label.to_owned();
            }
            existing.group = line_group.to_owned();
            if !line_proxy.is_empty() {
                existing.proxy = line_proxy.to_owned();
            }
        } else {
            store.accounts.push(StoredAccount {
                id: Uuid::new_v4().to_string(),
                username: username.to_owned(),
                password_enc: crypto::encrypt_password(password),
                label: label.to_owned(),
                group: line_group.to_owned(),
                server_host: host.clone(),
                server_port: port,
                proxy: line_proxy.to_owned(),
                note: String::new(),
                setup: AccountSetup::default(),
                cached_assets: Default::default(),
            });
        }
        added += 1;
    }
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok((added, snap))
}

#[tauri::command]
fn delete_accounts(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
) -> Result<DashboardSnapshot, String> {
    for id in &account_ids {
        launcher::close_single_account(&state.0, id);
    }
    let mut store = state.0.store.lock().expect("store lock");
    store.accounts.retain(|a| !account_ids.contains(&a.id));
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[tauri::command]
fn update_account_setup(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    account_id: String,
    setup: AccountSetup,
) -> Result<DashboardSnapshot, String> {
    let mut store = state.0.store.lock().expect("store lock");
    let acc = store
        .accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "Không tìm thấy tài khoản.".to_owned())?;
    acc.setup = setup;
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    mut settings: AppSettings,
) -> Result<DashboardSnapshot, String> {
    settings.default_host = server_host(&settings.default_host)?;
    let mut store = state.0.store.lock().expect("store lock");
    store.settings = settings;
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[tauri::command]
async fn launch_accounts(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
) -> Result<usize, String> {
    let shared = state.0.clone();
    let delay_ms = shared
        .store
        .lock()
        .expect("store lock")
        .settings
        .launch_delay_ms
        .clamp(200, 10_000);
    let mut launched = 0usize;
    let mut first_err: Option<String> = None;

    for (idx, acc_id) in account_ids.iter().enumerate() {
        if idx > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        match launcher::launch_single_account(&shared, acc_id) {
            Ok(_) => {
                launched += 1;
                shared.emit_state(&app);
            }
            Err(err) => {
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
        }
    }
    if launched == 0 {
        if let Some(err) = first_err {
            return Err(err);
        }
    }
    Ok(launched)
}

#[tauri::command]
fn close_accounts(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
) -> DashboardSnapshot {
    for id in &account_ids {
        launcher::close_single_account(&state.0, id);
    }
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    snap
}

#[tauri::command]
fn fleet_goto(state: State<'_, ManagedQltk>, req: FleetGoToRequest) -> usize {
    let cmd = ClientCommand::GoTo {
        map_id: req.map_id,
        zone_id: req.zone_id,
        x: req.x,
        y: req.y,
        lock_pos: req.lock_pos,
        auto_farm: req.auto_farm,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_goto_saved_setup(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    let setups: Vec<(String, AccountSetup)> = {
        let store = state.0.store.lock().expect("store lock");
        store
            .accounts
            .iter()
            .filter(|a| account_ids.contains(&a.id))
            .map(|a| (a.id.clone(), a.setup.clone()))
            .collect()
    };
    let mut sent = 0usize;
    for (id, setup) in setups {
        if let Some(map_id) = setup.map_id {
            let cmd = ClientCommand::GoTo {
                map_id,
                zone_id: setup.zone_id,
                x: setup.x,
                y: setup.y,
                lock_pos: setup.lock_pos,
                auto_farm: Some(setup.auto_farm),
            };
            if state.0.send_command(&id, &cmd) {
                sent += 1;
            }
            if setup.auto_pick
                || setup.lite_mode
                || setup.auto_skill_rotation
                || setup.auto_empty_zone
                || setup.auto_dodge_boss
            {
                let _ = state.0.send_command(
                    &id,
                    &ClientCommand::SetMod {
                        auto_attack: None,
                        auto_ak: None,
                        dich_chuyen_pem: None,
                        auto_skill_rotation: setup.auto_skill_rotation.then_some(true),
                        auto_pick: setup.auto_pick.then_some(true),
                        pick_only_mine: None,
                        avoid_super_mob: None,
                        auto_dodge_boss: setup.auto_dodge_boss.then_some(true),
                        auto_empty_zone: setup.auto_empty_zone.then_some(true),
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
                        lite_mode: setup.lite_mode.then_some(true),
                    },
                );
            }
            if setup.auto_goback {
                let _ = state.0.send_command(
                    &id,
                    &ClientCommand::SetGoback {
                        enabled: true,
                        map_id: Some(map_id),
                        zone_id: setup.zone_id,
                        x: setup.x,
                        y: setup.y,
                        lock_pos: setup.lock_pos,
                        auto_farm: setup.auto_farm,
                        auto_pick: setup.auto_pick,
                    },
                );
            }
        } else if let Some(zone_id) = setup.zone_id {
            if state
                .0
                .send_command(&id, &ClientCommand::ChangeZone { zone_id })
            {
                sent += 1;
            }
        }
    }
    sent
}

#[tauri::command]
fn fleet_change_zone(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    zone_id: i8,
) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::ChangeZone { zone_id })
}

#[tauri::command]
fn fleet_stop_move(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::StopMove)
}

#[tauri::command]
fn fleet_set_goback(state: State<'_, ManagedQltk>, account_ids: Vec<String>, enabled: bool) -> usize {
    let setups: Vec<(String, AccountSetup)> = {
        let store = state.0.store.lock().expect("store lock");
        store
            .accounts
            .iter()
            .filter(|a| account_ids.contains(&a.id))
            .map(|a| (a.id.clone(), a.setup.clone()))
            .collect()
    };
    let mut sent = 0usize;
    for (id, setup) in setups {
        let cmd = ClientCommand::SetGoback {
            enabled,
            map_id: setup.map_id,
            zone_id: setup.zone_id,
            x: setup.x,
            y: setup.y,
            lock_pos: setup.lock_pos,
            auto_farm: setup.auto_farm,
            auto_pick: setup.auto_pick,
        };
        if state.0.send_command(&id, &cmd) {
            sent += 1;
        }
    }
    sent
}

#[tauri::command]
fn fleet_switch_empty_zone(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::SwitchEmptyZone)
}

#[tauri::command]
fn fleet_start_trade_collect(
    state: State<'_, ManagedQltk>,
    req: FleetTradeCollectRequest,
) -> Result<usize, String> {
    if matches!(req.map_id, 21..=23) {
        return Err("Server không cho phép giao dịch tại bản đồ nhà (21-23). Hãy chọn map khác (vd: Đảo Kamê #5, Làng Aru #0)!".to_owned());
    }
    let (receiver_name, receiver_pid) = {
        let store = state.0.store.lock().expect("store lock");
        let acc = store
            .accounts
            .iter()
            .find(|a| a.id == req.receiver_account_id)
            .ok_or_else(|| "Không tìm thấy Acc nhận giao dịch.".to_owned())?;
        let name = if !acc.cached_assets.character_name.trim().is_empty() {
            acc.cached_assets.character_name.clone()
        } else {
            acc.username.clone()
        };
        (name, None)
    };
    let _ = state.0.send_command(
        &req.receiver_account_id,
        &ClientCommand::StartTradeReceive {
            map_id: req.map_id,
            zone_id: req.zone_id,
        },
    );
    let mut sent = 0usize;
    for sender_id in &req.sender_ids {
        if sender_id == &req.receiver_account_id {
            continue;
        }
        let cmd = ClientCommand::StartTradeSend {
            receiver_name: receiver_name.clone(),
            receiver_player_id: receiver_pid,
            map_id: req.map_id,
            zone_id: req.zone_id,
            include_gold: req.include_gold,
            keep_gold: req.keep_gold.max(0),
            include_gold_bars: req.include_gold_bars,
            include_skh: req.include_skh,
            include_god: req.include_god,
            include_star4: req.include_star4,
            include_dragon_balls: req.include_dragon_balls,
            custom_template_ids: req.custom_template_ids.clone(),
            return_after: req.return_after,
        };
        if state.0.send_command(sender_id, &cmd) {
            sent += 1;
        }
    }
    Ok(sent)
}

#[tauri::command]
fn fleet_stop_trade(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    state.0.send_command_many(&account_ids, &ClientCommand::StopTrade)
}

#[tauri::command]
fn fleet_sell_trash_now(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::SellTrashNow)
}

#[tauri::command]
fn fleet_start_boss_scan(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    req: FleetBossScanRequest,
) -> usize {
    if req.account_ids.is_empty() {
        return 0;
    }
    *state.0.auto_pull_fleet_to_boss.lock().expect("pull lock") = req.auto_pull_fleet;
    *state.0.boss_hunt_fleet_ids.lock().expect("fleet lock") = req.account_ids.clone();
    *state.0.last_boss_pull.lock().expect("boss pull lock") = None;

    let total = req.total_zones.clamp(1, 50);
    let n_acc = req.account_ids.len();
    let mut sent = 0usize;
    for (idx, acc_id) in req.account_ids.iter().enumerate() {
        let zones: Vec<i8> = (0..total)
            .filter(|&z| usize::from(z) % n_acc == idx)
            .map(|z| z as i8)
            .collect();
        let cmd = ClientCommand::StartBossScan {
            map_id: req.map_id,
            zones,
            boss_filter: req.boss_filter.clone(),
        };
        if state.0.send_command(acc_id, &cmd) {
            sent += 1;
        }
    }
    state.0.emit_state(&app);
    sent
}

#[tauri::command]
fn fleet_stop_boss_scan(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
) -> usize {
    let sent = state
        .0
        .send_command_many(&account_ids, &ClientCommand::StopBossScan);
    state.0.emit_state(&app);
    sent
}

#[tauri::command]
fn fleet_set_auto_pull_boss(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    enabled: bool,
    account_ids: Vec<String>,
) -> bool {
    *state.0.auto_pull_fleet_to_boss.lock().expect("pull lock") = enabled;
    *state.0.boss_hunt_fleet_ids.lock().expect("fleet lock") = account_ids;
    state.0.emit_state(&app);
    enabled
}

#[tauri::command]
fn fleet_set_boss_hunt(state: State<'_, ManagedQltk>, req: FleetBossHuntRequest) -> usize {
    let cmd = ClientCommand::SetBossHunt {
        auto_focus_boss: req.auto_focus_boss,
        auto_stick_boss: req.auto_stick_boss,
        auto_combo_mode: req.auto_combo_mode,
        boss_filter: req.boss_filter,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_cast_skill(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    slot: usize,
    focus_boss: bool,
) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::CastSkill { slot, focus_boss })
}

#[tauri::command]
fn fleet_trigger_combo(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    mode: u8,
) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::TriggerComboBurst { mode })
}

#[tauri::command]
fn fleet_start_auto_upgrade(state: State<'_, ManagedQltk>, req: FleetUpgradeRequest) -> usize {
    let cmd = ClientCommand::StartAutoUpgrade {
        kind: req.kind,
        target_slot: req.target_slot,
        spl_template_id: req.spl_template_id,
        target_stars: req.target_stars,
        batch_option: req.batch_option,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_start_auto_intrinsic(state: State<'_, ManagedQltk>, req: FleetIntrinsicRequest) -> usize {
    let cmd = ClientCommand::StartAutoIntrinsic {
        use_vip: req.use_vip,
        keyword: req.keyword,
        min_value: req.min_value,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_start_lucky_wheel(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    spins: u32,
    batch: u8,
) -> usize {
    state.0.send_command_many(
        &account_ids,
        &ClientCommand::StartAutoLuckyWheel { spins, batch },
    )
}

#[tauri::command]
fn fleet_stop_advanced_utils(state: State<'_, ManagedQltk>, account_ids: Vec<String>) -> usize {
    state
        .0
        .send_command_many(&account_ids, &ClientCommand::StopAdvancedUtils)
}

#[tauri::command]
fn fleet_set_bo_mong(state: State<'_, ManagedQltk>, req: FleetBoMongRequest) -> usize {
    let cmd = ClientCommand::SetBoMong {
        enabled: req.enabled,
        difficulty: req.difficulty.min(4),
        max_mob_count: req.max_mob_count,
        cancel_unreachable_map: req.cancel_unreachable_map,
        cancel_single_mob: req.cancel_single_mob,
        auto_quit_when_done: req.auto_quit_when_done,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_set_mod(state: State<'_, ManagedQltk>, patch: FleetModPatch) -> usize {
    let cmd = ClientCommand::SetMod {
        auto_attack: patch.auto_attack,
        auto_ak: patch.auto_ak,
        dich_chuyen_pem: patch.dich_chuyen_pem,
        auto_skill_rotation: patch.auto_skill_rotation,
        auto_pick: patch.auto_pick,
        pick_only_mine: patch.pick_only_mine,
        avoid_super_mob: patch.avoid_super_mob,
        auto_dodge_boss: patch.auto_dodge_boss,
        auto_empty_zone: patch.auto_empty_zone,
        auto_goback: patch.auto_goback,
        auto_discard_non_skh: patch.auto_discard_non_skh,
        auto_discard_god_items: patch.auto_discard_god_items,
        auto_discard_existing_bag: patch.auto_discard_existing_bag,
        auto_harvest_beans: patch.auto_harvest_beans,
        auto_donate_beans: patch.auto_donate_beans,
        auto_ask_beans: patch.auto_ask_beans,
        auto_attack_on_pet_call: patch.auto_attack_on_pet_call,
        auto_store_vip_to_box: patch.auto_store_vip_to_box,
        auto_sell_trash_under_4star: patch.auto_sell_trash_under_4star,
        auto_revive: patch.auto_revive,
        auto_revive_mode: patch.auto_revive_mode,
        auto_reconnect: patch.auto_reconnect,
        auto_bean_hp_percent: patch.auto_bean_hp_percent,
        auto_bean_mp_percent: patch.auto_bean_mp_percent,
        hide_background: patch.hide_background,
        hide_other_players: patch.hide_other_players,
        reduce_effects: patch.reduce_effects,
        lock_position: patch.lock_position,
        lock_x: patch.lock_x,
        lock_y: patch.lock_y,
        lite_mode: patch.lite_mode,
    };
    state.0.send_command_many(&patch.account_ids, &cmd)
}

#[tauri::command]
fn fleet_drop_items(state: State<'_, ManagedQltk>, req: FleetDropRequest) -> usize {
    let cmd = ClientCommand::DropItems {
        slot: req.slot,
        template_ids: req.template_ids,
        name_contains: req.name_contains,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn fleet_set_auto_drop(state: State<'_, ManagedQltk>, req: FleetAutoDropRequest) -> usize {
    let cmd = ClientCommand::SetAutoDrop {
        enabled: req.enabled,
        template_ids: req.template_ids,
        name_contains: req.name_contains,
    };
    state.0.send_command_many(&req.account_ids, &cmd)
}

#[tauri::command]
fn account_use_item(state: State<'_, ManagedQltk>, account_id: String, slot: usize) -> bool {
    state
        .0
        .send_command(&account_id, &ClientCommand::UseItem { slot })
}

#[tauri::command]
fn fleet_quick_action(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    action: String,
    text: Option<String>,
    pet_status: Option<i8>,
) -> usize {
    let cmd = match action.as_str() {
        "return_home" => ClientCommand::ReturnHome,
        "revive" => ClientCommand::Revive,
        "chat" => ClientCommand::Chat {
            text: text.unwrap_or_default(),
        },
        "pet_status" => ClientCommand::SetPetStatus {
            status: pet_status.unwrap_or(0),
        },
        _ => return 0,
    };
    state.0.send_command_many(&account_ids, &cmd)
}

#[tauri::command]
fn arrange_windows(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    preset: String,
) -> usize {
    let filter = (!account_ids.is_empty()).then_some(account_ids.as_slice());
    let pids = state.0.running_pids(filter);
    window_mgr::arrange_grid(&pids, &preset)
}

#[tauri::command]
fn focus_window(state: State<'_, ManagedQltk>, account_id: String) -> bool {
    let pid = {
        let live = state.0.live.lock().expect("live lock");
        live.get(&account_id).and_then(|s| s.pid)
    };
    pid.is_some_and(window_mgr::focus_pid)
}

#[tauri::command]
fn toggle_windows_visibility(
    state: State<'_, ManagedQltk>,
    account_ids: Vec<String>,
    minimize: bool,
) -> usize {
    let filter = (!account_ids.is_empty()).then_some(account_ids.as_slice());
    let pids = state.0.running_pids(filter);
    window_mgr::set_minimized(&pids, minimize)
}

#[tauri::command]
fn save_drop_preset(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    preset: DropPreset,
) -> Result<DashboardSnapshot, String> {
    let name = preset.name.trim().to_owned();
    if name.is_empty() {
        return Err("Tên cấu hình vứt đồ không được để trống.".to_owned());
    }
    let mut store = state.0.store.lock().expect("store lock");
    let id = if preset.id.trim().is_empty() {
        Uuid::new_v4().to_string()
    } else {
        preset.id.clone()
    };
    if let Some(existing) = store.drop_presets.iter_mut().find(|p| p.id == id) {
        existing.name = name;
        existing.template_ids = preset.template_ids;
        existing.name_contains = preset.name_contains;
    } else {
        store.drop_presets.push(DropPreset {
            id,
            name,
            template_ids: preset.template_ids,
            name_contains: preset.name_contains,
        });
    }
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[tauri::command]
fn delete_drop_preset(
    app: AppHandle,
    state: State<'_, ManagedQltk>,
    preset_id: String,
) -> Result<DashboardSnapshot, String> {
    let mut store = state.0.store.lock().expect("store lock");
    store.drop_presets.retain(|p| p.id != preset_id);
    storage::save_store(&store)?;
    drop(store);
    let snap = state.0.snapshot();
    state.0.emit_state(&app);
    Ok(snap)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_store = storage::load_store();
    let ipc_token = Uuid::new_v4().simple().to_string();

    // Bind ephemeral localhost TCP port synchronously before Tauri builds window state.
    let std_listener =
        std::net::TcpListener::bind("127.0.0.1:0").expect("failed to bind QLTK local IPC port");
    std_listener
        .set_nonblocking(true)
        .expect("failed to set IPC listener nonblocking");
    let ipc_port = std_listener
        .local_addr()
        .expect("missing IPC local addr")
        .port();

    let shared = QltkSharedState::new(ipc_port, ipc_token, initial_store);
    let setup_shared = shared.clone();

    tauri::Builder::default()
        .manage(ManagedQltk(shared))
        .setup(move |app| {
            let handle = app.handle().clone();
            let ipc_shared = setup_shared.clone();
            let wd_shared = setup_shared.clone();
            let wd_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let listener = tokio::net::TcpListener::from_std(std_listener)
                    .expect("failed to convert IPC TcpListener");
                ipc::start_ipc_server(listener, ipc_shared, handle).await;
            });
            tauri::async_runtime::spawn(async move {
                launcher::start_watchdog(wd_shared, wd_handle);
            });
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dashboard_state,
            save_account,
            import_accounts_bulk,
            delete_accounts,
            update_account_setup,
            update_settings,
            launch_accounts,
            close_accounts,
            fleet_goto,
            fleet_goto_saved_setup,
            fleet_set_goback,
            fleet_switch_empty_zone,
            fleet_start_trade_collect,
            fleet_stop_trade,
            fleet_sell_trash_now,
            fleet_set_bo_mong,
            fleet_start_boss_scan,
            fleet_stop_boss_scan,
            fleet_set_auto_pull_boss,
            fleet_set_boss_hunt,
            fleet_cast_skill,
            fleet_trigger_combo,
            fleet_start_auto_upgrade,
            fleet_start_auto_intrinsic,
            fleet_start_lucky_wheel,
            fleet_stop_advanced_utils,
            fleet_change_zone,
            fleet_stop_move,
            fleet_set_mod,
            fleet_drop_items,
            fleet_set_auto_drop,
            account_use_item,
            fleet_quick_action,
            arrange_windows,
            focus_window,
            toggle_windows_visibility,
            save_drop_preset,
            delete_drop_preset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ngoc Rong Chill QLTK");
}
