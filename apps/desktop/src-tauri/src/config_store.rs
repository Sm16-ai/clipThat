use shared::LocalConfig;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("ClipThat");
    }
    directories::ProjectDirs::from("com", "ClipThat", "ClipThat")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_local_config() -> LocalConfig {
    let path = config_file_path();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<LocalConfig>(&text) {
            #[cfg(not(debug_assertions))]
            {
                if cfg.server_url.trim().is_empty() || shared::is_local_dev_url(&cfg.server_url) {
                    cfg.server_url = shared::default_server_url().to_string();
                    let _ = save_local_config(&cfg);
                }
            }
            return cfg;
        }
    }
    LocalConfig::default()
}

pub fn save_local_config(cfg: &LocalConfig) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Create config dir failed: {e}"))?;
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Serialize config failed: {e}"))?;
    std::fs::write(config_file_path(), json).map_err(|e| format!("Write config failed: {e}"))?;
    sync_windows_autostart(cfg.system.auto_start_windows)?;
    Ok(())
}

/// Manages `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\ClipThat` without admin rights.
#[cfg(windows)]
pub fn sync_windows_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("Registry open failed: {e}"))?;

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Current exe path failed: {e}"))?;
        let val = format!("\"{}\" --minimized", exe.to_string_lossy());
        run_key
            .set_value("ClipThat", &val)
            .map_err(|e| format!("Registry set failed: {e}"))?;
    } else {
        let _ = run_key.delete_value("ClipThat");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn sync_windows_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}

/// Resolves FFmpeg/FFprobe binary path: bundled sidecar next to exe -> `ffmpeg` in PATH.
pub fn resolve_binary(name: &str) -> String {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join(format!("{name}.exe")),
                dir.join(format!("{name}-x86_64-pc-windows-msvc.exe")),
                dir.join(format!("{name}-x86_64-pc-windows-gnu.exe")),
                dir.join("binaries").join(format!("{name}.exe")),
            ] {
                if candidate.exists() {
                    return candidate.to_string_lossy().to_string();
                }
            }
        }
    }
    name.to_string()
}
