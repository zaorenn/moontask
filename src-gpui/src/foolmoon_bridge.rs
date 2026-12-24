//! FoolMoon Ecosystem Bridge for MoonTask (AGPL-3.0-or-later, derived from Ray-lea/Argus):
//! 1. Registers MoonTask in `%APPDATA%\FoolMoon\shared\apps.json` so FoolMoon Launcher & Hub discover it.
//! 2. Watches `%APPDATA%\FoolMoon\shared\theme.json` and applies FoolMoon's full live Palette
//!    (Editorial Cream Matte Paper, Blood Moon Matte Velvet, Nebula Matte Indigo) to every MoonTask
//!    window without restarting.
//! 3. Trims cold startup working-set pages back to Windows once startup settles (once: trimming again
//!    and again only made Windows read the same pages back in).
//! 4. Ctrl+Shift+Esc, when chosen, opens MoonTask: the launcher's keyboard hook answers it while the
//!    launcher runs (`launcherTaskKey`), and only without it does MoonTask keep a hook of its own. The
//!    switch is read when `system.json` changes, not on a timer.

use crate::native_runtime::HostEvent;
use foolmoon_core::{Color, Look, Theme};
use gpui_kit::{App, Hsla, rgb};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The look the launcher chose, worked out by the same engine as every FoolMoon app (foolmoon-core),
/// so a material (Ceramic, Crystal…) reads here exactly as it does in the launcher and MoonFiles.
static ACTIVE_LOOK: OnceLock<RwLock<Option<Look>>> = OnceLock::new();
static THEME_GEN: AtomicU64 = AtomicU64::new(0);
static INITIALIZED: AtomicBool = AtomicBool::new(false);
/// Liquid glass lies under the window: its ground is the glass, and nothing is painted over it.
static GLASS: AtomicBool = AtomicBool::new(false);
static FOLLOW_LOOK: AtomicBool = AtomicBool::new(true);
static LAUNCHER_TASK_KEY: AtomicBool = AtomicBool::new(false);

fn follow_file() -> PathBuf {
    shared_dir().join("moontask-look.json")
}

fn load_follow_look() -> bool {
    let Ok(bytes) = std::fs::read(follow_file()) else { return true };
    serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|v| v.get("follow").and_then(Value::as_bool))
        .unwrap_or(true)
}

pub fn follow_look() -> bool {
    FOLLOW_LOOK.load(Ordering::Relaxed)
}

/// Tells the window its look changed: light or dark, its own colours and the component library's.
/// Whether FoolMoon asks for less motion.
pub fn calm() -> bool {
    CALM.load(Ordering::Relaxed)
}
static CALM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn wear(host: &crate::native_runtime::Host) {
    crate::shell::apply_theme(host, host.settings().get().theme);
}

pub fn set_follow_look(on: bool, host: &crate::native_runtime::Host, cx: &mut App) {
    FOLLOW_LOOK.store(on, Ordering::Relaxed);
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({ "follow": on })).unwrap_or_default();
    let _ = write_atomic(&follow_file(), &bytes);
    if on {
        reload_shared_theme();
    }
    THEME_GEN.fetch_add(1, Ordering::Relaxed);
    wear(host);
    cx.refresh_windows();
}

/// Whether the look MoonTask follows is a dark one; none when it goes its own way or there is no look.
pub fn look_dark() -> Option<bool> {
    if !follow_look() {
        return None;
    }
    active_look().read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| !l.tokens.light)
}

/// The look's colour for one of the product's theme names (resources/theme.json), for what the component library draws by
/// itself: menus, lists, boxes, the window's buttons. Names it has no answer for stay the product's.
pub fn look_color(name: &str) -> Option<Hsla> {
    if !follow_look() {
        return None;
    }
    let guard = active_look().read().unwrap_or_else(|e| e.into_inner());
    let t = &guard.as_ref()?.tokens;
    Some(match name {
        "window-bg" => color(t.canvas),
        "layer" => color(t.stone),
        "flyout" => color(t.float),
        "control" => color(t.raise),
        "control-checked" => color(t.accent_soft),
        "ink" => color(t.ink1),
        "ink-2" => color(t.ink2),
        "ink-3" => color(t.ink3),
        "stroke" => color(t.line),
        "hover" => veil(t.ink1, if t.light { 0.05 } else { 0.055 }),
        "accent" => color(accent_of(t).0),
        "on-accent" => color(accent_of(t).1),
        _ => return None,
    })
}

pub fn launcher_answers_task_key() -> bool {
    LAUNCHER_TASK_KEY.load(Ordering::Relaxed)
}

pub fn launcher_exe() -> Option<PathBuf> {
    let p = shared_dir().join("apps.json");
    let v = std::fs::read(&p).ok().and_then(|b| {
        let s = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
        serde_json::from_slice::<Value>(s).ok()
    });
    let from_apps = v
        .as_ref()
        .and_then(|m| m.get("launcher"))
        .and_then(|x| x.get("exe"))
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("FoolMoon").join("FoolMoon").join("foolmoon.exe"));
    from_apps.into_iter().chain(local).find(|x| x.is_file())
}

pub fn open_launcher_updates() {
    // (its Apps page is where every app of the family is updated, this one too)
    std::thread::spawn(foolmoon_core::apps::open_page);
}

fn active_look() -> &'static RwLock<Option<Look>> {
    ACTIVE_LOOK.get_or_init(|| RwLock::new(None))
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

fn color(c: Color) -> Hsla {
    let mut h: Hsla = rgb(c.rgb()).into();
    h.a = c.alpha();
    h
}

fn veil(c: Color, a: f32) -> Hsla {
    Hsla { a, ..color(c) }
}

fn reload_shared_theme() -> bool {
    let next = Theme::load().map(|t| t.choice.resolve());
    let mut g = active_look().write().unwrap_or_else(|e| e.into_inner());
    if *g == next {
        return false;
    }
    *g = next;
    THEME_GEN.fetch_add(1, Ordering::Relaxed);
    true
}

/// Puts the look's liquid glass under the window, or gives the window back the backdrop Windows has for it. Asked again a little later:
/// a graphics driver that refuses the glass says so only after it was tried.
pub fn lay_glass(window: &mut gpui_kit::Window, cx: &mut App) {
    if lay(window) {
        window
            .spawn(cx, async move |cx| {
                smol::Timer::after(Duration::from_secs(4)).await;
                let _ = cx.update(|window, _| lay(window));
            })
            .detach();
    }
}

fn lay(window: &mut gpui_kit::Window) -> bool {
    use gpui_kit::gpui::WindowBackgroundAppearance as Ground;
    let hwnd = crate::shell::hwnd_of(window).0 as isize;
    let look = active_look().read().unwrap_or_else(|e| e.into_inner()).clone().filter(|_| follow_look());
    let backdrop = crate::platform::supports_backdrop();
    let on = backdrop && look.is_some_and(|l| crate::liquid::wanted(&l) && crate::liquid::put(hwnd, &l));
    if !on {
        crate::liquid::take(hwnd);
    }
    window.set_background_appearance(if on {
        Ground::Transparent
    } else if backdrop {
        Ground::MicaBackdrop
    } else {
        Ground::Opaque
    });
    if GLASS.swap(on, Ordering::Relaxed) != on {
        THEME_GEN.fetch_add(1, Ordering::Relaxed);
        window.refresh();
    }
    on
}

/// Applies the live FoolMoon look onto MoonTask's GPUI palette when following FoolMoon.
pub fn apply_palette(p: &mut crate::frontend::theme::Palette) {
    if !follow_look() {
        return;
    }
    let guard = active_look().read().unwrap_or_else(|e| e.into_inner());
    if let Some(look) = guard.as_ref() {
        paint(p, look);
        if GLASS.load(Ordering::Relaxed) {
            // the glass is tinted and softened under the window already, and what lies in the window is of the same glass: a card is
            // a thinner place that lets more light through, a field a darker one (as :root[data-liquid] in the launcher's tokens.css)
            let t = &look.tokens;
            let thin = |dark: f32, light: f32| if t.light { veil(Color::WHITE, light) } else { veil(Color::WHITE, dark) };
            let deep = |dark: f32, light: f32| veil(Color::BLACK, if t.light { light } else { dark });
            p.background = veil(t.canvas, 0.);
            p.layer = thin(0.06, 0.34);
            p.chart_surface = thin(0.04, 0.28);
            p.layer_strong = thin(0.09, 0.44);
            p.face = thin(0.08, 0.42);
            p.control = deep(0.2, 0.08);
            p.control_face = thin(0.1, 0.5);
            p.control_hover = thin(0.15, 0.62);
            p.muted = color(t.ink1.toward(t.stone, 0.1));
            p.faint = color(t.ink1.toward(t.stone, 0.2));
            p.glyph = p.muted;
        }
    }
}

/// A look as MoonTask's palette. The words come checked from the core: each reads on every ground it stands on.
fn paint(p: &mut crate::frontend::theme::Palette, look: &Look) {
    let t = &look.tokens;
    // a clear material lets the desktop through the window's ground; what lies on it stays a step of the same stone
    let clear = look.finish.clear as f32;
    let glassy = clear > 0.02;
    p.dark = !t.light;
    p.background = veil(t.canvas, 1. - clear);
    p.layer = veil(t.stone, if glassy { (1. - clear).min(0.72) } else { 1. });
    p.chart_surface = color(t.sunk);
    p.layer_strong = color(t.raise);
    p.flyout = color(t.float);
    p.tip = color(t.float);
    p.face = veil(t.stone, if glassy { 0.8 } else { 1. });
    p.raised = color(t.raise);
    p.control = veil(t.sunk, if glassy { 0.6 } else { 1. });
    p.control_face = color(t.raise);
    p.control_hover = color(t.raise.toward(t.ink1, 0.05));
    p.control_checked = color(t.accent_soft);
    p.control_edge = color(t.edge);
    let wash = |a: f32| veil(t.ink1, a);
    p.hover = wash(if t.light { 0.05 } else { 0.055 });
    p.hover_strong = wash(0.09);
    p.press = wash(if t.light { 0.11 } else { 0.13 });
    p.stroke = color(t.line);
    p.stroke_strong = color(t.edge);
    p.ink = color(t.ink1);
    p.muted = color(t.ink2);
    p.faint = color(t.ink3);
    p.glyph = color(t.ink2);
    let (accent, on_accent) = accent_of(t);
    p.accent = color(accent);
    p.on_accent = color(on_accent);
}

/// The accent and the ink on it. MoonTask draws words, icons and thin marks in it, not only filled buttons: an accent that
/// hardly shows on the look's stone (New Moon's silver on white ceramic) gives way to the look's own ink of that colour.
fn accent_of(t: &foolmoon_core::Tokens) -> (Color, Color) {
    if [t.canvas, t.stone, t.raise].iter().all(|ground| t.accent.contrast(*ground) >= 3.) {
        return (t.accent, t.on_accent);
    }
    let ink = t.accent_ink;
    let best = |a: Color, b: Color| if b.contrast(ink) > a.contrast(ink) { b } else { a };
    (ink, best(best(Color::WHITE, t.ink1), t.canvas))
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
    let Some(exe) = std::env::current_exe().ok().and_then(|p| listed_exe(&p)) else { return };
    let _ = register_app_in(&shared_dir(), &exe.display().to_string(), env!("CARGO_PKG_VERSION"));
}

/// The program the other apps should start: this one when it is the installed `moontask.exe`; never a copy running as
/// administrator (`moontask-admin.exe` in the service's folder), which only the service may start. Listed, that copy sent the
/// launcher and MoonFiles to a folder they cannot run from; the installed program is named in its place.
fn listed_exe(current: &Path) -> Option<PathBuf> {
    let is_plain = current.file_name().is_some_and(|n| n.eq_ignore_ascii_case("moontask.exe"));
    if is_plain {
        return Some(current.to_owned());
    }
    let installed = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"FoolMoon\MoonTask\moontask.exe");
    installed.is_file().then_some(installed)
}

/// Before the first colour is picked: the window comes up in the look, not in its own colours for a moment.
pub fn init(host: &crate::native_runtime::Host, cx: &mut App) {
    if INITIALIZED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(register_app);
    FOLLOW_LOOK.store(load_follow_look(), Ordering::Relaxed);
    reload_shared_theme();
    CALM.store(Theme::calm(), Ordering::Relaxed);
    let host = host.clone();
    let asked = host.clone();

    // The look changes when the launcher writes it (the shared one, or MoonTask's own): Windows says so, and nothing is read
    // in between. It used to be looked at twice a second, all day.
    let (said, heard) = smol::channel::unbounded::<()>();
    let watch = foolmoon_core::shared::watch(&["theme.json"], move |_| { let _ = said.try_send(()); });
    cx.spawn(async move |cx| {
        let _watch = watch;
        while heard.recv().await.is_ok() {
            let calm = Theme::calm();
            if CALM.swap(calm, Ordering::Relaxed) != calm {
                host.emit(HostEvent::Calm);
            }
            if reload_shared_theme() {
                wear(&host);
                let _ = cx.update(|cx| cx.refresh_windows());
            }
        }
    })
    .detach();

    // What FoolMoon's Settings ask for is carried out by the window.
    let wishes = foolmoon_core::prefs::wish_name("moontask");
    match foolmoon_core::shared::watch(&[&wishes], move |_| asked.emit(HostEvent::Wishes)) {
        Ok(w) => std::mem::forget(w),
        Err(e) => log::warn!("FoolMoon's wishes are not watched: {e}"),
    }

    // Ctrl+Shift+Esc: read now and again when system.json changes; nothing wakes in between.
    #[cfg(windows)]
    {
        refresh_system_flags();
        match foolmoon_core::shared::watch(&["system.json"], |_| refresh_system_flags()) {
            Ok(w) => std::mem::forget(w), // for as long as MoonTask runs
            Err(e) => log::warn!("system.json is not watched: {e}"),
        }
        // once start-up has settled, what only the start used goes back to Windows
        std::thread::Builder::new()
            .name("moontask-ram-trim".into())
            .spawn(|| {
                std::thread::sleep(Duration::from_secs(6));
                trim_working_set();
            })
            .ok();
    }
}

static TASKMGR_REPLACE: AtomicBool = AtomicBool::new(false);
static ESC_SWALLOWED: AtomicBool = AtomicBool::new(false);

fn refresh_system_flags() {
    let p = shared_dir().join("system.json");
    let v = std::fs::read(&p).ok().and_then(|b| {
        let s = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
        serde_json::from_slice::<serde_json::Value>(s).ok()
    });
    let flag = |k: &str| v.as_ref().and_then(|v| v.get(k)).and_then(serde_json::Value::as_bool).unwrap_or(false);
    let launcher_answers = flag("launcherTaskKey");
    LAUNCHER_TASK_KEY.store(launcher_answers, Ordering::Relaxed);
    let on = own_task_key(flag("taskMgrReplace"), launcher_answers);
    TASKMGR_REPLACE.store(on, Ordering::Relaxed);
    #[cfg(windows)]
    keep_hook(on);
}

/// Whether MoonTask answers Ctrl+Shift+Esc itself: chosen, and the launcher is not answering it. Pure.
pub(crate) fn own_task_key(chosen: bool, launcher_answers: bool) -> bool {
    chosen && !launcher_answers
}

/// The hook's thread while it runs (0: none; `u32::MAX`: being started).
#[cfg(windows)]
static HOOK_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Starts the hook when wanted and none runs; ends it when not wanted.
#[cfg(windows)]
fn keep_hook(want: bool) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    if want {
        if HOOK_THREAD.compare_exchange(0, u32::MAX, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            spawn_taskmgr_hotkey_hook();
        }
        return;
    }
    let tid = HOOK_THREAD.load(Ordering::SeqCst);
    if tid != 0 && tid != u32::MAX {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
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
            HOOK_THREAD.store(windows::Win32::System::Threading::GetCurrentThreadId(), Ordering::SeqCst);
            // not wanted any more while this thread was starting
            if !TASKMGR_REPLACE.load(Ordering::Relaxed) {
                HOOK_THREAD.store(0, Ordering::SeqCst);
                return;
            }
            let module = GetModuleHandleW(None).ok();
            if let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), module.map(Into::into), 0) {
                // until keep_hook says WM_QUIT: the launcher took the key, or the switch went off
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = windows::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx(hook);
            }
            HOOK_THREAD.store(0, Ordering::SeqCst);
            // the switch may have come on again meanwhile
            if TASKMGR_REPLACE.load(Ordering::Relaxed) {
                keep_hook(true);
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
    use super::{accent_of, is_exact_ctrl_shift_esc, own_task_key, paint, register_app_in};

    #[test]
    fn ctrl_shift_esc_is_hooked_here_only_when_the_launcher_does_not_answer_it() {
        assert!(own_task_key(true, false));
        assert!(!own_task_key(true, true), "the launcher's hook answers it: no second hook");
        assert!(!own_task_key(false, false), "not chosen: no hook at all");
    }
    use foolmoon_core::{Choice, Color, Material, theme::Base};

    #[test]
    fn the_accent_shows_on_every_stone_in_every_look() {
        for base in [Base::Blood, Base::New] {
            for material in Material::ALL {
                for accent in [None, Some(Color::WHITE), Some(Color::BLACK), Some(Color(0xE8D8_40FF))] {
                    let t = Choice { base, material, accent, ..Default::default() }.resolve().tokens;
                    let (fill, on) = accent_of(&t);
                    assert!([t.canvas, t.stone, t.raise].iter().all(|g| fill.contrast(*g) >= 3.), "{base:?} {material:?} {accent:?}");
                    assert!(on.contrast(fill) >= 3., "{base:?} {material:?} {accent:?}: the words on it");
                }
            }
        }
    }

    #[test]
    fn every_material_reads_on_its_own_ground_and_light_ones_paint_light() {
        for material in Material::ALL {
            let look = Choice { material, ..Default::default() }.resolve();
            let mut p = crate::frontend::theme::Palette::default();
            paint(&mut p, &look);
            assert_eq!(p.dark, !look.tokens.light, "{material:?}");
            assert!(look.tokens.ink1.contrast(look.tokens.stone) >= 7., "{material:?}");
        }
        let mut p = crate::frontend::theme::Palette::default();
        paint(&mut p, &Choice { material: Material::Ceramic, ..Default::default() }.resolve());
        assert!(!p.dark && p.background.l > 0.8);
        paint(&mut p, &Choice { material: Material::Crystal, ..Default::default() }.resolve());
        assert!(!p.dark && p.background.a < 0.7, "crystal lets the desktop through");
    }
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
