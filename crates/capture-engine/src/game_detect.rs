use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct DetectedGame {
    pub hwnd: isize,
    pub pid: u32,
    pub exe_name: String,
    pub window_title: String,
    pub game_name: String,
    pub width: u32,
    pub height: u32,
    pub window_left: i32,
    pub window_top: i32,
    pub monitor_output_idx: u32,
    pub monitor_left: i32,
    pub monitor_top: i32,
    pub monitor_width: u32,
    pub monitor_height: u32,
    pub is_fullscreen_or_borderless: bool,
}

const EXCLUDED_EXES: &[&str] = &[
    "explorer.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "dwm.exe",
    "taskmgr.exe",
    "clipthat.exe",
    "clipthat-desktop.exe",
];

const EXCLUDED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

pub fn resolve_game_name(
    exe_name: &str,
    window_title: &str,
    custom_aliases: &HashMap<String, String>,
) -> String {
    let exe_lower = exe_name.to_lowercase();
    for (k, v) in custom_aliases {
        if k.eq_ignore_ascii_case(exe_name) && !v.trim().is_empty() {
            return v.trim().to_string();
        }
    }

    let builtin = match exe_lower.as_str() {
        "rocketleague.exe" => Some("Rocket League"),
        "valorant-win64-shipping.exe" => Some("VALORANT"),
        "cs2.exe" => Some("Counter-Strike 2"),
        "csgo.exe" => Some("Counter-Strike"),
        "fortniteclient-win64-shipping.exe" => Some("Fortnite"),
        "league of legends.exe" => Some("League of Legends"),
        "r5apex.exe" => Some("Apex Legends"),
        "overwatch.exe" => Some("Overwatch 2"),
        "javaw.exe" | "minecraft.windows.exe" => Some("Minecraft"),
        "gta5.exe" | "gta5_enhanced.exe" => Some("Grand Theft Auto V"),
        "rdr2.exe" => Some("Red Dead Redemption 2"),
        "rainbowsix.exe" | "rainbowsix_vulkan.exe" | "rainbowsix_dx11.exe" => {
            Some("Rainbow Six Siege")
        }
        "cod.exe" => Some("Call of Duty"),
        "eldenring.exe" => Some("Elden Ring"),
        "cyberpunk2077.exe" => Some("Cyberpunk 2077"),
        "destiny2.exe" => Some("Destiny 2"),
        "pubg.exe" | "tslgame.exe" => Some("PUBG"),
        "marvel-win64-shipping.exe" => Some("Marvel Rivals"),
        "bf2042.exe" => Some("Battlefield 2042"),
        "bf1.exe" => Some("Battlefield 1"),
        "bfv.exe" => Some("Battlefield V"),
        "deadbydaylight-win64-shipping.exe" => Some("Dead by Daylight"),
        "rustclient.exe" => Some("Rust"),
        "escapefromtarkov.exe" => Some("Escape from Tarkov"),
        "forzahorizon5.exe" => Some("Forza Horizon 5"),
        "fc24.exe" => Some("EA SPORTS FC 24"),
        "fc25.exe" => Some("EA SPORTS FC 25"),
        "helldivers2.exe" => Some("HELLDIVERS 2"),
        "lethal company.exe" => Some("Lethal Company"),
        "bg3.exe" | "bg3_dx11.exe" => Some("Baldur's Gate 3"),
        "dota2.exe" => Some("Dota 2"),
        "discovery.exe" => Some("THE FINALS"),
        "trackmania.exe" => Some("Trackmania"),
        "osu!.exe" => Some("osu!"),
        "geometrydash.exe" => Some("Geometry Dash"),
        "palworld-win64-shipping.exe" => Some("Palworld"),
        "valheim.exe" => Some("Valheim"),
        "phasmophobia.exe" => Some("Phasmophobia"),
        "fallguys_client_game.exe" => Some("Fall Guys"),
        "project8.exe" | "deadlock.exe" => Some("Deadlock"),
        "rematch-win64-shipping.exe" => Some("Rematch"),
        "pioneergame.exe" => Some("ARC Raiders"),
        _ if exe_lower.starts_with("fivem") && exe_lower.contains("gtaprocess") => {
            Some("Grand Theft Auto V")
        }
        _ => None,
    };

    if let Some(name) = builtin {
        return name.to_string();
    }

    if let Some(cleaned_title) = clean_window_title(window_title) {
        return cleaned_title;
    }

    let humanized = humanize_exe_name(exe_name);
    if !humanized.is_empty() {
        return humanized;
    }

    "Jeu inconnu".to_string()
}

fn clean_window_title(window_title: &str) -> Option<String> {
    let trimmed = window_title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lowered = trimmed.to_lowercase();
    if lowered == "unrealwindow" || lowered == "unitywndclass" || lowered == "directx" {
        return None;
    }
    // Strip trailing technical info in parentheses, e.g. "Rocket League (64-bit, DX11, Cooked)"
    let base = if let Some(idx) = trimmed.find(" (") {
        let paren = &trimmed[idx..].to_lowercase();
        if paren.contains("64-bit")
            || paren.contains("32-bit")
            || paren.contains("dx11")
            || paren.contains("dx12")
            || paren.contains("vulkan")
            || paren.contains("cooked")
        {
            trimmed[..idx].trim()
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    if !base.is_empty() && base.len() <= 50 {
        Some(base.to_string())
    } else {
        None
    }
}

fn humanize_exe_name(exe_name: &str) -> String {
    let mut s = exe_name.trim().to_string();
    for suffix in [
        ".exe",
        ".EXE",
        "-win64-shipping",
        "-Win64-Shipping",
        "-win64",
        "-Win64",
        "_win64",
        "_Win64",
        "_x64",
        "x64",
        "Client",
        "client",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            if !stripped.trim().is_empty() {
                s = stripped.to_string();
            }
        }
    }
    let replaced = s.replace(['_', '-'], " ");
    let mut out = String::with_capacity(replaced.len() + 8);
    let chars: Vec<char> = replaced.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0 {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            let split_camel = ch.is_uppercase()
                && (prev.is_lowercase()
                    || (prev.is_uppercase() && next.map(|n| n.is_lowercase()).unwrap_or(false)));
            if split_camel && !out.ends_with(' ') {
                out.push(' ');
            }
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
pub fn detect_active_game(custom_aliases: &HashMap<String, String>) -> Option<DetectedGame> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }

        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if EXCLUDED_CLASSES.iter().any(|c| *c == class_name) {
            return None;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return None;
        }

        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path_buf = [0u16; 1024];
        let mut size = path_buf.len() as u32;
        let query_ok = QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(proc_handle);
        if !query_ok || size == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&path_buf[..size as usize]);
        let exe_name = std::path::Path::new(&full_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        let exe_lower = exe_name.to_lowercase();
        if exe_lower.is_empty() || EXCLUDED_EXES.iter().any(|e| *e == exe_lower) {
            return None;
        }

        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        if width < 640 || height < 360 {
            return None;
        }

        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mon_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (is_fullscreen_or_borderless, mon_left, mon_top, mon_w, mon_h, monitor_output_idx) =
            if GetMonitorInfoW(monitor, &mut mon_info).as_bool() {
                let r = mon_info.rcMonitor;
                let mw = (r.right - r.left).max(1) as u32;
                let mh = (r.bottom - r.top).max(1) as u32;
                let fs = width >= mw.saturating_sub(16) && height >= mh.saturating_sub(16);
                let out_idx = resolve_dxgi_output_index(&r);
                (fs, r.left, r.top, mw, mh, out_idx)
            } else {
                (false, 0, 0, width, height, 0)
            };

        let is_explicit_alias = custom_aliases
            .keys()
            .any(|k| k.eq_ignore_ascii_case(&exe_name));

        if !is_fullscreen_or_borderless && !is_explicit_alias {
            return None;
        }

        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, &mut title_buf);
        let window_title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
        let game_name = resolve_game_name(&exe_name, &window_title, custom_aliases);

        Some(DetectedGame {
            hwnd: hwnd.0 as isize,
            pid,
            exe_name,
            window_title,
            game_name,
            width,
            height,
            window_left: rect.left,
            window_top: rect.top,
            monitor_output_idx,
            monitor_left: mon_left,
            monitor_top: mon_top,
            monitor_width: mon_w,
            monitor_height: mon_h,
            is_fullscreen_or_borderless,
        })
    }
}

#[cfg(windows)]
unsafe fn resolve_dxgi_output_index(mon_rect: &windows::Win32::Foundation::RECT) -> u32 {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

    let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
        return 0;
    };
    let mut adapter_idx = 0u32;
    while let Ok(adapter) = factory.EnumAdapters1(adapter_idx) {
        let mut out_idx = 0u32;
        while let Ok(output) = adapter.EnumOutputs(out_idx) {
            if let Ok(desc) = output.GetDesc() {
                let c = desc.DesktopCoordinates;
                if c.left == mon_rect.left
                    && c.top == mon_rect.top
                    && c.right == mon_rect.right
                    && c.bottom == mon_rect.bottom
                {
                    return out_idx;
                }
            }
            out_idx += 1;
        }
        adapter_idx += 1;
    }
    0
}

#[cfg(not(windows))]
pub fn detect_active_game(_custom_aliases: &HashMap<String, String>) -> Option<DetectedGame> {
    None
}

#[cfg(windows)]
pub fn find_process_pid_by_name(target_exe: &str) -> Option<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let target = target_exe.trim();
    if target.is_empty() {
        return None;
    }

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case(target) {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

#[cfg(not(windows))]
pub fn find_process_pid_by_name(_target_exe: &str) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_builtin_and_fallback_game_names_cleanly() {
        let empty = HashMap::new();
        assert_eq!(
            resolve_game_name("RocketLeague.exe", "Rocket League (64-bit, DX11, Cooked)", &empty),
            "Rocket League"
        );
        assert_eq!(
            resolve_game_name("VALORANT-Win64-Shipping.exe", "VALORANT  ", &empty),
            "VALORANT"
        );
        assert_eq!(
            resolve_game_name("SomeNewGame-Win64-Shipping.exe", "", &empty),
            "Some New Game"
        );
        assert_eq!(
            resolve_game_name("UnknownGame.exe", "My Indie Game (64-bit, DX12)", &empty),
            "My Indie Game"
        );
        assert_eq!(resolve_game_name("", "", &empty), "Jeu inconnu");
    }
}
