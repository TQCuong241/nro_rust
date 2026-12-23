use crate::models::{PersistedStore, default_drop_presets};
use std::path::{Path, PathBuf};

pub fn store_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("CuongBro_QLTK").join("qltk_store.json")
}

pub fn auto_detect_client_exe() -> String {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("cuongbro-client.exe"));
            candidates.push(dir.join("PC").join("cuongbro-client.exe"));
            candidates.push(dir.join("client").join("PC").join("cuongbro-client.exe"));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("cuongbro-client.exe"));
                candidates.push(parent.join("client").join("PC").join("cuongbro-client.exe"));
            }
            if let Some(client) = dir.ancestors().find(|path| path.ends_with("client")) {
                candidates.push(client.join("Done_All/PC/cuongbro-client.exe"));
                candidates.push(client.join("target/release/cuongbro-client.exe"));
            }
        }
    }
    for candidate in candidates {
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    String::new()
}

pub fn load_store() -> PersistedStore {
    let path = store_path();
    let mut store: PersistedStore = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    if store.settings.client_exe_path.trim().is_empty()
        || !Path::new(&store.settings.client_exe_path).is_file()
    {
        let detected = auto_detect_client_exe();
        if !detected.is_empty() {
            store.settings.client_exe_path = detected;
        }
    }
    if store.drop_presets.is_empty() {
        store.drop_presets = default_drop_presets();
    }
    store
}

pub fn save_store(store: &PersistedStore) -> Result<(), String> {
    let path = store_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Không tạo được thư mục lưu: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| format!("Lỗi tuần tự hóa dữ liệu QLTK: {e}"))?;
    std::fs::write(&tmp, json).map_err(|e| format!("Không ghi được file tạm: {e}"))?;
    std::fs::rename(&tmp, &path).or_else(|_| {
        std::fs::copy(&tmp, &path)
            .map(|_| ())
            .and_then(|_| std::fs::remove_file(&tmp))
    })
    .map_err(|e| format!("Không lưu được dữ liệu QLTK: {e}"))
}
