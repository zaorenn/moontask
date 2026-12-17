//! FoolMoon Ecosystem Bridge for MoonTask (AGPL-3.0-or-later, derived from Ray-lea/Argus):
//! 1. Registers MoonTask in `%APPDATA%\FoolMoon\shared\apps.json` so FoolMoon Launcher & Hub discover it.
//! 2. Watches `%APPDATA%\FoolMoon\shared\theme.json` and applies FoolMoon's full live Palette
//!    (Editorial Cream Matte Paper, Blood Moon Matte Velvet, Nebula Matte Indigo) to every MoonTask
//!    window without restarting.
//! 3. Trims cold startup working-set pages back to Windows once startup settles and periodically
//!    while idle so MoonTask stays feather-light in RAM.

use gpui_kit::{App, Hsla, rgb};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
struct SharedTheme {
    #[serde(default)]
    base: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    accent: String,
    #[serde(default)]
    tint: String,
    #[serde(default)]
    material: String,
    #[serde(default)]
    paper: String,
    #[serde(default)]
    opacity: Option<f32>,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

static ACTIVE_THEME: OnceLock<RwLock<Option<SharedTheme>>> = OnceLock::new();
static THEME_GEN: AtomicU64 = AtomicU64::new(0);
static INITIALIZED: AtomicBool = AtomicBool::new(false);

fn active_theme() -> &'static RwLock<Option<SharedTheme>> {
    ACTIVE_THEME.get_or_init(|| RwLock::new(None))
}

pub fn theme_generation() -> u64 {
    THEME_GEN.load(Ordering::Relaxed)
}

pub fn shared_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FOOLMOON_SHARED").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    if cfg!(debug_assertions) {
        return std::env::temp_dir().join("FoolMoon-dev").join("shared");
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("FoolMoon")
        .join("shared")
}

fn parse_hex_rgb(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

fn hexa(c: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(c).into();
    h.a = a;
    h
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t).round().clamp(0.0, 255.0) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn is_light(c: u32) -> bool {
    let (r, g, b) = (((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32);
    (0.299 * r + 0.587 * g + 0.114 * b) / 255.0 > 0.58
}

fn reload_shared_theme() -> bool {
    let p = shared_dir().join("theme.json");
    let next = std::fs::read(&p).ok().and_then(|b| {
        let slice = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
        serde_json::from_slice::<SharedTheme>(slice).ok()
    });
    let mut g = active_theme().write().unwrap_or_else(|e| e.into_inner());
    if *g == next {
        return false;
    }
    *g = next;
    THEME_GEN.fetch_add(1, Ordering::Relaxed);
    true
}

/// Applies the live FoolMoon shared theme onto MoonTask's GPUI Palette.
pub fn apply_palette(p: &mut crate::frontend::theme::Palette) {
    let guard = active_theme().read().unwrap_or_else(|e| e.into_inner());
    let Some(t) = guard.as_ref() else { return };

    let acc_hex = if !t.accent.is_empty() {
        t.accent.as_str()
    } else if let Some(c) = t.colors.get("acc") {
        c.as_str()
    } else if t.base == "new" {
        "#4C8DFF"
    } else {
        "#E5383B"
    };
    let acc = parse_hex_rgb(acc_hex).unwrap_or(0xE5383B);

    if t.material == "neumorph" {
        let base_hex = if !t.paper.is_empty() { t.paper.as_str() } else if !t.tint.is_empty() { t.tint.as_str() } else { "#E7EBF0" };
        let bg = parse_hex_rgb(base_hex).unwrap_or(0xE7EBF0);
        if is_light(bg) {
            let ink = 0x1B2028;
            p.dark = false;
            p.background = hex(bg);
            p.layer = hex(mix(bg, 0xFFFFFF, 0.28));
            p.chart_surface = hex(mix(bg, 0xA2AEBD, 0.08));
            p.layer_strong = hex(mix(bg, 0xA2AEBD, 0.14));
            p.flyout = hex(mix(bg, 0xFFFFFF, 0.55));
            p.tip = hex(mix(bg, 0xFFFFFF, 0.65));
            p.face = hex(bg);
            p.raised = hex(mix(bg, 0xFFFFFF, 0.36));
            p.control = hex(mix(bg, 0xFFFFFF, 0.34));
            p.control_face = hex(mix(bg, 0xFFFFFF, 0.34));
            p.control_hover = hex(mix(bg, 0xFFFFFF, 0.52));
            p.control_checked = hexa(acc, 0.15);
            p.control_edge = hexa(0xFFFFFF, 0.72);
            p.hover = hexa(ink, 0.045);
            p.hover_strong = hexa(ink, 0.08);
            p.press = hexa(ink, 0.11);
            p.stroke = hexa(0x8D9BB0, 0.28);
            p.stroke_strong = hexa(0x8D9BB0, 0.44);
            p.ink = hex(ink);
            p.muted = hexa(ink, 0.70);
            p.faint = hexa(ink, 0.50);
            p.glyph = hexa(ink, 0.58);
            p.accent = hex(acc);
            p.on_accent = if is_light(acc) { hex(0x16191D) } else { hex(0xFAFBFD) };
            return;
        }
        let ink = 0xEEF1F6;
        p.dark = true;
        p.background = hex(bg);
        p.layer = hex(mix(bg, 0xFFFFFF, 0.035));
        p.chart_surface = hex(mix(bg, 0x000000, 0.14));
        p.layer_strong = hex(mix(bg, 0xFFFFFF, 0.075));
        p.flyout = hex(mix(bg, 0xFFFFFF, 0.09));
        p.tip = hex(mix(bg, 0xFFFFFF, 0.11));
        p.face = hex(bg);
        p.raised = hex(mix(bg, 0xFFFFFF, 0.05));
        p.control = hex(mix(bg, 0xFFFFFF, 0.045));
        p.control_face = hex(mix(bg, 0xFFFFFF, 0.045));
        p.control_hover = hex(mix(bg, 0xFFFFFF, 0.08));
        p.control_checked = hexa(acc, 0.20);
        p.control_edge = hexa(0xFFFFFF, 0.07);
        p.hover = hexa(0xFFFFFF, 0.05);
        p.hover_strong = hexa(0xFFFFFF, 0.09);
        p.press = hexa(0x000000, 0.24);
        p.stroke = hexa(0xFFFFFF, 0.07);
        p.stroke_strong = hexa(0xFFFFFF, 0.14);
        p.ink = hex(ink);
        p.muted = hexa(ink, 0.68);
        p.faint = hexa(ink, 0.46);
        p.glyph = hexa(ink, 0.56);
        p.accent = hex(acc);
        p.on_accent = if is_light(acc) { hex(0x16191D) } else { hex(0xFAFBFD) };
        return;
    }

    if t.material == "paper" {
        let paper = parse_hex_rgb(&t.paper).unwrap_or(0xEFE8DA);
        if is_light(paper) {
            let layer = mix(paper, 0xFFFFFF, 0.42);
            let strong = mix(paper, 0x000000, 0.055);
            let flyout = mix(paper, 0xFFFFFF, 0.65);
            let ink = 0x1D1916;
            p.dark = false;
            p.background = hex(paper);
            p.layer = hex(layer);
            p.chart_surface = hex(layer);
            p.layer_strong = hex(strong);
            p.flyout = hex(flyout);
            p.tip = hex(flyout);
            p.face = hex(layer);
            p.raised = hex(flyout);
            p.control = hexa(ink, 0.05);
            p.control_face = hexa(ink, 0.05);
            p.control_hover = hexa(ink, 0.09);
            p.control_checked = hexa(acc, 0.16);
            p.control_edge = hexa(ink, 0.14);
            p.hover = hexa(ink, 0.06);
            p.hover_strong = hexa(ink, 0.10);
            p.press = hexa(ink, 0.12);
            p.stroke = hexa(ink, 0.11);
            p.stroke_strong = hexa(ink, 0.18);
            p.ink = hex(ink);
            p.muted = hexa(ink, 0.68);
            p.faint = hexa(ink, 0.48);
            p.glyph = hexa(ink, 0.55);
            p.accent = hex(acc);
            p.on_accent = if is_light(acc) { hex(0x181512) } else { hex(0xFAF7F2) };
            return;
        }
    }

    let base_tint = parse_hex_rgb(&t.tint)
        .or_else(|| t.colors.get("tint").and_then(|s| parse_hex_rgb(s)))
        .unwrap_or_else(|| if t.base == "blood" { 0x1A1014 } else { 0x14161D });

    let bg = mix(base_tint, 0x09090C, 0.16);
    let layer = mix(bg, 0xFFFFFF, 0.045);
    let strong = mix(bg, 0xFFFFFF, 0.09);
    let flyout = mix(bg, 0xFFFFFF, 0.11);
    let ink = 0xF3F1F5;

    let glass_a = if matches!(t.material.as_str(), "glass" | "frost") {
        t.opacity.unwrap_or(if t.material == "frost" { 0.62 } else { 0.48 }).clamp(0.18, 0.96)
    } else {
        1.0
    };
    p.dark = true;
    p.background = hexa(bg, glass_a);
    p.layer = hexa(layer, (glass_a + 0.08).min(1.0));
    p.chart_surface = hex(layer);
    p.layer_strong = hex(strong);
    p.flyout = hex(flyout);
    p.tip = hex(flyout);
    p.face = hex(layer);
    p.raised = hex(flyout);
    p.control = hexa(0xFFFFFF, 0.055);
    p.control_face = hexa(0xFFFFFF, 0.055);
    p.control_hover = hexa(0xFFFFFF, 0.095);
    p.control_checked = hexa(acc, 0.22);
    p.control_edge = hexa(acc, 0.24);
    p.hover = hexa(0xFFFFFF, 0.065);
    p.hover_strong = hexa(0xFFFFFF, 0.11);
    p.press = hexa(0xFFFFFF, 0.13);
    p.stroke = hexa(acc, 0.16);
    p.stroke_strong = hexa(acc, 0.28);
    p.ink = hexa(ink, 0.95);
    p.muted = hexa(ink, 0.70);
    p.faint = hexa(ink, 0.46);
    p.glyph = hexa(ink, 0.55);
    p.accent = hex(acc);
    p.on_accent = if is_light(acc) { hex(0x111114) } else { hex(0xFAF8FC) };
}

#[cfg(windows)]
struct SharedLock(Option<windows::Win32::Foundation::HANDLE>);

#[cfg(windows)]
impl SharedLock {
    fn acquire(path: &Path) -> Self {
        use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        use windows::core::PCWSTR;
        let key: String = path
            .to_string_lossy()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let tail = key.char_indices().rev().nth(180).map_or(0, |x| x.0);
        let wide: Vec<u16> = format!("Local\\FoolMoon.{}", &key[tail..])
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            match CreateMutexW(None, false, PCWSTR(wide.as_ptr())) {
                Ok(h) if !h.is_invalid() => {
                    let _ = WaitForSingleObject(h, 3000);
                    Self(Some(h))
                }
                _ => Self(None),
            }
        }
    }
}

#[cfg(windows)]
impl Drop for SharedLock {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::ReleaseMutex;
        if let Some(h) = self.0.take() {
            unsafe {
                let _ = ReleaseMutex(h);
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(not(windows))]
struct SharedLock;

#[cfg(not(windows))]
impl SharedLock {
    fn acquire(_path: &Path) -> Self {
        Self
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let put = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        let mut left = 12;
        loop {
            match std::fs::rename(&tmp, path) {
                Err(e) if left > 0 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                    left -= 1;
                    std::thread::sleep(Duration::from_millis(15));
                }
                r => return r,
            }
        }
    };
    let r = put();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

pub(crate) fn register_app_in(dir: &Path, exe: &str, version: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("apps.json");
    let _lock = SharedLock::acquire(&path);
    let mut map: Map<String, Value> = match std::fs::read(&path) {
        Ok(b) => {
            let slice = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
            serde_json::from_slice(slice)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e),
    };

    let old = map.get("moontask").and_then(Value::as_object).cloned();
    let mut entry = old.clone().unwrap_or_default();
    let old_version = entry.get("version").and_then(Value::as_str).unwrap_or("");
    if old_version != version {
        entry.remove("newer");
    }
    let unchanged = old.as_ref().is_some_and(|o| {
        o.get("name").and_then(Value::as_str) == Some("MoonTask")
            && o.get("exe").and_then(Value::as_str) == Some(exe)
            && o.get("version").and_then(Value::as_str) == Some(version)
            && *o == entry
    });
    if unchanged {
        return Ok(());
    }

    entry.insert("name".into(), Value::String("MoonTask".into()));
    entry.insert("exe".into(), Value::String(exe.into()));
    entry.insert("version".into(), Value::String(version.into()));
    entry.insert("updatedAt".into(), Value::from(now_ms()));
    map.insert("moontask".into(), Value::Object(entry));

    let bytes = serde_json::to_vec_pretty(&map)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_atomic(&path, &bytes)
}

fn register_app() {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let _ = register_app_in(&shared_dir(), &exe, env!("CARGO_PKG_VERSION"));
}

pub fn init(cx: &mut App) {
    if INITIALIZED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(register_app);
    reload_shared_theme();

    // Lightweight mtime poll on %APPDATA%\FoolMoon\shared\theme.json using GPUI's native timer
    cx.spawn(async move |cx| {
        let path = shared_dir().join("theme.json");
        let mut last_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        loop {
            cx.background_executor().timer(Duration::from_millis(450)).await;
            let now_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if now_mtime != last_mtime {
                last_mtime = now_mtime;
                if reload_shared_theme() {
                    let _ = cx.update(|cx| cx.refresh_windows());
                }
            }
        }
    })
    .detach();

    // Smart working-set trimmer & optional Ctrl+Shift+Esc replacement watcher.
    #[cfg(windows)]
    std::thread::Builder::new()
        .name("moontask-ram-trim".into())
        .spawn(|| {
            refresh_system_flags();
            std::thread::sleep(Duration::from_secs(6));
            trim_working_set();
            let mut ticks = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                refresh_system_flags();
                ticks = ticks.wrapping_add(1);
                if ticks % 45 == 0 {
                    trim_working_set();
                }
            }
        })
        .ok();

    #[cfg(windows)]
    spawn_taskmgr_hotkey_hook();
}

static TASKMGR_REPLACE: AtomicBool = AtomicBool::new(false);
static ESC_SWALLOWED: AtomicBool = AtomicBool::new(false);

fn refresh_system_flags() {
    let p = shared_dir().join("system.json");
    let on = std::fs::read(&p)
        .ok()
        .and_then(|b| {
            let s = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
            serde_json::from_slice::<serde_json::Value>(s).ok()
        })
        .and_then(|v| v.get("taskMgrReplace").and_then(serde_json::Value::as_bool))
        .unwrap_or(false);
    TASKMGR_REPLACE.store(on, Ordering::Relaxed);
}

/// Matches strictly `Ctrl+Shift+Esc` with no Alt or Win modifiers so every other shortcut
/// (`Esc`, `Ctrl+Esc`, `Shift+Esc`, `Ctrl+Alt+Esc`, `Ctrl+Shift+Tab`, `Win+*`) stays untouched.
pub(crate) fn is_exact_ctrl_shift_esc(vk: u16, ctrl: bool, shift: bool, alt: bool, win: bool) -> bool {
    vk == 0x1B && ctrl && shift && !alt && !win
}

#[cfg(windows)]
fn spawn_taskmgr_hotkey_hook() {
    let _ = std::thread::Builder::new().name("moontask-cse-hook".into()).spawn(|| {
        use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
            KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
            WM_SYSKEYDOWN, WM_SYSKEYUP,
        };

        unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            if code >= 0 && TASKMGR_REPLACE.load(Ordering::Relaxed) {
                let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
                if kb.flags.0 & LLKHF_INJECTED.0 == 0 {
                    let vk = kb.vkCode as u16;
                    let msg = wparam.0 as u32;
                    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                    let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                    let held = |k: i32| unsafe { (GetAsyncKeyState(k) as u16 & 0x8000) != 0 };
                    if down {
                        let ctrl = held(0x11) || held(0xA2) || held(0xA3);
                        let shift = held(0x10) || held(0xA0) || held(0xA1);
                        let alt = held(0x12) || held(0xA4) || held(0xA5);
                        let win = held(0x5B) || held(0x5C);
                        if is_exact_ctrl_shift_esc(vk, ctrl, shift, alt, win) {
                            ESC_SWALLOWED.store(true, Ordering::Relaxed);
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = std::process::Command::new(exe).spawn();
                            }
                            return LRESULT(1);
                        }
                    } else if up && vk == 0x1B && ESC_SWALLOWED.swap(false, Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                }
            }
            unsafe { CallNextHookEx(None, code, wparam, lparam) }
        }

        unsafe {
            let module = GetModuleHandleW(None).ok();
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), module.map(Into::into), 0).is_ok() {
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    });
}

#[cfg(windows)]
fn trim_working_set() {
    use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0));
    }
}

#[cfg(test)]
mod tests {
    use super::{is_exact_ctrl_shift_esc, register_app_in};
    use serde_json::{Value, json};

    #[test]
    fn matches_only_exact_ctrl_shift_esc() {
        assert!(is_exact_ctrl_shift_esc(0x1B, true, true, false, false));
        assert!(!is_exact_ctrl_shift_esc(0x1B, false, false, false, false));
        assert!(!is_exact_ctrl_shift_esc(0x1B, true, false, false, false));
        assert!(!is_exact_ctrl_shift_esc(0x1B, false, true, false, false));
        assert!(!is_exact_ctrl_shift_esc(0x1B, true, true, true, false));
        assert!(!is_exact_ctrl_shift_esc(0x1B, true, true, false, true));
        assert!(!is_exact_ctrl_shift_esc(0x09, true, true, false, false));
    }

    #[test]
    fn register_app_creates_and_preserves_other_apps_and_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("apps.json");
        let mut initial = vec![0xEF, 0xBB, 0xBF];
        initial.extend_from_slice(br#"{"moonfiles":{"name":"MoonFiles","exe":"C:\\mf.exe","version":"1.4.0","updatedAt":1}}"#);
        std::fs::write(&path, initial).unwrap();

        register_app_in(dir.path(), r"C:\mt.exe", "0.8.0").unwrap();
        let got: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(got["moonfiles"]["name"], "MoonFiles");
        assert_eq!(got["moontask"]["name"], "MoonTask");
        assert_eq!(got["moontask"]["exe"], r"C:\mt.exe");
        assert_eq!(got["moontask"]["version"], "0.8.0");
    }

    #[test]
    fn register_app_preserves_newer_on_same_version_and_clears_on_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("apps.json");
        let seeded = json!({
            "moontask": {
                "name": "MoonTask",
                "exe": r"C:\mt.exe",
                "version": "0.8.0",
                "newer": "0.9.0",
                "updatedAt": 42
            }
        });
        std::fs::write(&path, serde_json::to_vec(&seeded).unwrap()).unwrap();

        register_app_in(dir.path(), r"C:\mt.exe", "0.8.0").unwrap();
        let same: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(same["moontask"]["newer"], "0.9.0");
        assert_eq!(same["moontask"]["updatedAt"], 42);

        register_app_in(dir.path(), r"C:\mt.exe", "0.9.0").unwrap();
        let upgraded: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(upgraded["moontask"].get("newer").is_none());
        assert_eq!(upgraded["moontask"]["version"], "0.9.0");
    }

    #[test]
    fn register_app_does_not_overwrite_corrupt_apps_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("apps.json");
        std::fs::write(&path, b"{not json").unwrap();

        assert!(register_app_in(dir.path(), r"C:\mt.exe", "0.8.0").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{not json");
    }
}
