use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ShortClip,
    LongClip,
    Screenshot,
}

#[derive(Debug, Clone)]
pub struct HotkeyBindings {
    pub short_clip_vk: u32,
    pub long_clip_vk: u32,
    pub screenshot_vk: u32,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            short_clip_vk: parse_vk("F8").unwrap_or(0x77),
            long_clip_vk: parse_vk("F9").unwrap_or(0x78),
            screenshot_vk: parse_vk("F7").unwrap_or(0x76),
        }
    }
}

pub fn parse_vk(key: &str) -> Option<u32> {
    let k = key.trim().to_uppercase();
    match k.as_str() {
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "INSERT" => Some(0x2D),
        "HOME" => Some(0x24),
        "PAGEUP" => Some(0x21),
        "PAGEDOWN" => Some(0x22),
        "END" => Some(0x23),
        "PRINTSCREEN" => Some(0x2C),
        "PAUSE" => Some(0x13),
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_alphanumeric() {
                Some(b as u32)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(windows)]
mod win_hook {
    use super::*;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    };

    struct HookContext {
        bindings: Arc<Mutex<HotkeyBindings>>,
        tx: mpsc::UnboundedSender<HotkeyAction>,
        last_short: Option<std::time::Instant>,
        last_long: Option<std::time::Instant>,
        last_shot: Option<std::time::Instant>,
    }

    const DEBOUNCE_MS: u128 = 350;

    static HOOK_CTX: OnceLock<Mutex<Option<HookContext>>> = OnceLock::new();

    unsafe extern "system" fn ll_keyboard_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 && (w_param.0 as u32 == WM_KEYDOWN || w_param.0 as u32 == WM_SYSKEYDOWN) {
            let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode;
            if let Some(ctx_cell) = HOOK_CTX.get() {
                if let Some(ref mut ctx) = *ctx_cell.lock() {
                    let b = ctx.bindings.lock();
                    let now = std::time::Instant::now();
                    if vk == b.short_clip_vk {
                        if ctx
                            .last_short
                            .map(|t| now.duration_since(t).as_millis() >= DEBOUNCE_MS)
                            .unwrap_or(true)
                        {
                            ctx.last_short = Some(now);
                            let _ = ctx.tx.send(HotkeyAction::ShortClip);
                        }
                    } else if vk == b.long_clip_vk {
                        if ctx
                            .last_long
                            .map(|t| now.duration_since(t).as_millis() >= DEBOUNCE_MS)
                            .unwrap_or(true)
                        {
                            ctx.last_long = Some(now);
                            let _ = ctx.tx.send(HotkeyAction::LongClip);
                        }
                    } else if vk == b.screenshot_vk {
                        if ctx
                            .last_shot
                            .map(|t| now.duration_since(t).as_millis() >= DEBOUNCE_MS)
                            .unwrap_or(true)
                        {
                            ctx.last_shot = Some(now);
                            let _ = ctx.tx.send(HotkeyAction::Screenshot);
                        }
                    }
                }
            }
        }
        CallNextHookEx(None, n_code, w_param, l_param)
    }

    pub fn spawn_hook_thread(
        bindings: Arc<Mutex<HotkeyBindings>>,
        tx: mpsc::UnboundedSender<HotkeyAction>,
        stop_flag: Arc<AtomicBool>,
    ) {
        let cell = HOOK_CTX.get_or_init(|| Mutex::new(None));
        *cell.lock() = Some(HookContext {
            bindings,
            tx,
            last_short: None,
            last_long: None,
            last_shot: None,
        });

        std::thread::spawn(move || unsafe {
            let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0)
            else {
                tracing::error!("Failed to install WH_KEYBOARD_LL global hotkey hook");
                return;
            };

            let mut msg = MSG::default();
            while !stop_flag.load(Ordering::Relaxed) {
                let res = GetMessageW(&mut msg, None, 0, 0);
                if res.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        });
    }
}

pub fn start_global_hotkeys(
    bindings: Arc<Mutex<HotkeyBindings>>,
    stop_flag: Arc<AtomicBool>,
) -> mpsc::UnboundedReceiver<HotkeyAction> {
    let (tx, rx) = mpsc::unbounded_channel();
    #[cfg(windows)]
    {
        win_hook::spawn_hook_thread(bindings, tx, stop_flag);
    }
    #[cfg(not(windows))]
    {
        let _ = (bindings, tx, stop_flag);
    }
    rx
}
