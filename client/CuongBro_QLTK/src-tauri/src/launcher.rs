use crate::{
    crypto,
    ipc::{QltkSharedState, RunningChild, now_ms},
    models::ClientCommand,
};
use std::{
    path::Path,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::AppHandle;

pub fn launch_single_account(
    shared: &Arc<QltkSharedState>,
    account_id: &str,
) -> Result<u32, String> {
    // Skip if already running
    {
        let mut children = shared.children.lock().expect("children lock");
        if let Some(existing) = children.get_mut(account_id) {
            if matches!(existing.child.try_wait(), Ok(None)) {
                return Ok(existing.pid);
            }
        }
    }

    let (exe_path, width, height, username, password, host, port, proxy, title) = {
        let store = shared.store.lock().expect("store lock");
        let acc = store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| "Không tìm thấy tài khoản.".to_owned())?;
        let exe = store.settings.client_exe_path.trim().to_owned();
        if exe.is_empty() || !Path::new(&exe).is_file() {
            return Err(
                "Chưa tìm thấy file cuongbro-client.exe. Hãy chọn đúng đường dẫn trong tab Cài Đặt."
                    .to_owned(),
            );
        }
        let host = acc.server_host.trim().to_owned();
        let port = if acc.server_port == 0 {
            store.settings.default_port
        } else {
            acc.server_port
        };
        let display_name = if !acc.label.trim().is_empty() {
            acc.label.trim().to_owned()
        } else if !acc.cached_assets.character_name.trim().is_empty() {
            acc.cached_assets.character_name.clone()
        } else {
            acc.username.clone()
        };
        let title = format!("Ngọc Rồng Chill — {display_name} ({})", acc.username);
        (
            exe,
            store.settings.window_width.clamp(360, 1920),
            store.settings.window_height.clamp(240, 1080),
            acc.username.clone(),
            crypto::decrypt_password(&acc.password_enc),
            host,
            port,
            acc.proxy.trim().to_owned(),
            title,
        )
    };

    let exe_path_ref = Path::new(&exe_path);
    let mut cmd = Command::new(exe_path_ref);
    if let Some(work_dir) = exe_path_ref.parent() {
        cmd.current_dir(work_dir);
    }
    // With no explicit endpoint, the game client uses its online server list.
    if !host.is_empty() {
        cmd.args(["--server-host", &host, "--server-port", &port.to_string()]);
    }
    cmd.args([
        "--autologin",
        "--width",
        &width.to_string(),
        "--height",
        &height.to_string(),
    ]);
    cmd.env("NRO_QLTK_IPC_PORT", shared.ipc_port.to_string());
    cmd.env("NRO_QLTK_IPC_TOKEN", &shared.ipc_token);
    cmd.env("NRO_QLTK_ACCOUNT_ID", account_id);
    cmd.env("NRO_QLTK_USER", &username);
    cmd.env("NRO_QLTK_PASS", &password);
    cmd.env("NRO_QLTK_WINDOW_TITLE", &title);
    if !proxy.is_empty() {
        cmd.env("NRO_PROXY_URL", &proxy);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Không khởi chạy được cuongbro-client.exe: {e}"))?;
    let pid = child.id();

    {
        let mut children = shared.children.lock().expect("children lock");
        children.insert(
            account_id.to_owned(),
            RunningChild {
                pid,
                child,
                intended_running: true,
                last_launch: Instant::now(),
            },
        );
    }
    {
        let mut live = shared.live.lock().expect("live lock");
        let entry = live.entry(account_id.to_owned()).or_default();
        entry.running = true;
        entry.pid = Some(pid);
        entry.ipc_connected = false;
        entry.status = "Đang mở game & đăng nhập...".to_owned();
        entry.last_seen_ms = now_ms();
    }
    Ok(pid)
}

pub fn close_single_account(shared: &Arc<QltkSharedState>, account_id: &str) {
    // First ask gracefully via IPC so client flushes cleanly.
    let _ = shared.send_command(account_id, &ClientCommand::Quit);

    let mut children = shared.children.lock().expect("children lock");
    if let Some(entry) = children.get_mut(account_id) {
        entry.intended_running = false;
        let _ = entry.child.kill();
        let _ = entry.child.wait();
    }
    children.remove(account_id);
    drop(children);

    let mut live = shared.live.lock().expect("live lock");
    if let Some(entry) = live.get_mut(account_id) {
        entry.running = false;
        entry.pid = None;
        entry.ipc_connected = false;
        entry.server_connected = false;
        entry.status = "Đã đóng".to_owned();
    }
}

pub fn start_watchdog(shared: Arc<QltkSharedState>, app: AppHandle) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        loop {
            ticker.tick().await;
            let auto_restart = shared
                .store
                .lock()
                .expect("store lock")
                .settings
                .auto_restart_crashed;
            let mut exited_ids: Vec<(String, bool)> = Vec::new();
            let now = now_ms();
            let live_stale: std::collections::HashSet<String> = if auto_restart {
                let live = shared.live.lock().expect("live lock");
                live.iter()
                    .filter(|(_, s)| {
                        s.running && s.last_seen_ms > 0 && now.saturating_sub(s.last_seen_ms) > 90_000
                    })
                    .map(|(id, _)| id.clone())
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
            {
                let mut children = shared.children.lock().expect("children lock");
                let mut to_remove = Vec::new();
                for (acc_id, running) in children.iter_mut() {
                    if let Ok(Some(_status)) = running.child.try_wait() {
                        let should_restart = auto_restart
                            && running.intended_running
                            && running.last_launch.elapsed() >= Duration::from_secs(10);
                        exited_ids.push((acc_id.clone(), should_restart));
                        to_remove.push(acc_id.clone());
                    } else if auto_restart
                        && running.intended_running
                        && running.last_launch.elapsed() >= Duration::from_secs(90)
                        && live_stale.contains(acc_id)
                    {
                        let _ = running.child.kill();
                        let _ = running.child.wait();
                        exited_ids.push((acc_id.clone(), true));
                        to_remove.push(acc_id.clone());
                    }
                }
                for id in to_remove {
                    children.remove(&id);
                }
            }
            if !exited_ids.is_empty() {
                {
                    let mut live = shared.live.lock().expect("live lock");
                    for (acc_id, _) in &exited_ids {
                        if let Some(entry) = live.get_mut(acc_id) {
                            entry.running = false;
                            entry.pid = None;
                            entry.ipc_connected = false;
                            entry.server_connected = false;
                            entry.status = "Đã thoát".to_owned();
                        }
                    }
                }
                for (acc_id, should_restart) in exited_ids {
                    if should_restart {
                        let _ = launch_single_account(&shared, &acc_id);
                    }
                }
                shared.emit_state(&app);
            }
        }
    });
}
