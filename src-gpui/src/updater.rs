//! Updates of MoonTask: the FoolMoon launcher looks for a newer version of every app of the family, checks its
//! signature and installs it. MoonTask reads what the launcher noted (`foolmoon_core::apps`), says so, and opens the
//! launcher's Apps page. It asks the internet for nothing and starts no installer itself.

use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::native_runtime::{Host, HostEvent, Url};
use crate::update_state::Inner;
pub use crate::update_state::{InstallError, ReleaseEntry, UpdatePhase, UpdateStatus, Updates};
use argus_core::tr;

pub(crate) const REPO: &str = "https://github.com/zaorenn/moontask";

/// Passed by the installer when it starts the updated app again.
pub const UPDATED_ARG: &str = "--updated";
/// Its name in the family's list of apps.
const ID: &str = "moontask";

/// How long after the start, and how often, the launcher's note is read.
const FIRST_CHECK: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_secs(600);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Whether this image is a portable download rather than the installation:
/// the installed argus.exe, or a copy made from it (an administrator start's,
/// or the Task Manager replacement's), neither of which has the uninstaller
/// beside it. A portable download stays portable wherever it runs, even beside
/// another installation's uninstaller.
fn is_portable(id: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let installed = crate::autostart::installed(argus_app::config::product_name());
    let admin_source = argus_service::admin::is_copy(&exe, id)
        .then(|| argus_service::admin::source(id))
        .flatten();
    !installed_image(
        &exe,
        installed.as_deref(),
        admin_source.as_deref(),
        argus_service::taskmgr::is_interface_copy(&exe),
    )
}

/// `exe` is the installed image, a Task Manager interface copy (only an
/// installation sets the replacement up), or an administrator copy of the
/// installed image.
fn installed_image(
    exe: &Path,
    installed: Option<&Path>,
    admin_source: Option<&Path>,
    task_manager_copy: bool,
) -> bool {
    let same = |a: &Path, b: &Path| {
        let full = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        full(a)
            .to_string_lossy()
            .eq_ignore_ascii_case(&full(b).to_string_lossy())
    };
    task_manager_copy
        || installed.is_some_and(|installed| {
            same(exe, installed) || admin_source.is_some_and(|source| same(source, installed))
        })
}

/// Read-only package check, before single-instance routing or a window.
/// Exit 0 means an installed image, 1 a portable one.
pub fn run_mode() -> Option<i32> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    args.first()
        .is_some_and(|a| a == "--argus-updater-check")
        .then(|| {
            if args.len() == 1 {
                i32::from(is_portable(argus_app::config::identifier()))
            } else {
                87
            }
        })
}

/// The updates of this run, and whether they are looked for (`start`).
/// `settings_unread`: the saved settings could not be read at start
/// (`SettingsStore::unread`), so whether to look is not known.
pub fn init_updates(identifier: &str, settings_unread: bool) -> (Updates, bool) {
    let disabled = settings_unread.then(|| tr!("app.settingsUnread"));
    let status = UpdateStatus {
        state: if disabled.is_some() {
            UpdatePhase::Disabled
        } else {
            UpdatePhase::Idle
        },
        error: disabled.clone(),
        portable: is_portable(identifier),
        ..Default::default()
    };
    (
        Updates(Mutex::new(Inner::new(status))),
        disabled.is_none(),
    )
}

pub fn start(app: &Host) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("argus-updates".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                if app.settings().get().update_check {
                    check(&app);
                }
                std::thread::sleep(TICK);
            }
        });
}

pub fn status(app: &Host) -> UpdateStatus {
    app.updates().0.lock().unwrap().status.clone()
}

/// Reads the launcher's note.
pub fn check(app: &Host) {
    let version = foolmoon_core::apps::newer(ID, env!("CARGO_PKG_VERSION"))
        .filter(|v| above(v, env!("CARGO_PKG_VERSION")));
    let launcher = crate::foolmoon_bridge::launcher_exe().is_some();
    let status = {
        let mut inner = app.updates().0.lock().unwrap();
        if inner.status.state == UpdatePhase::Disabled {
            return;
        }
        let next = found(version, launcher, inner.status.portable, now_ms());
        let same = next.state == inner.status.state && next.version == inner.status.version;
        inner.status = next;
        if same {
            return;
        }
        inner.status.clone()
    };
    app.emit(HostEvent::UpdateStatus(status.clone()));
    crate::shell::set_tray_update(app, status.version.as_deref());
}

/// What there is to say. Without the launcher nobody looks: nothing is claimed then.
fn found(version: Option<String>, launcher: bool, portable: bool, now: i64) -> UpdateStatus {
    UpdateStatus {
        state: match (&version, launcher) {
            (Some(_), _) => UpdatePhase::Available,
            (None, true) => UpdatePhase::UpToDate,
            (None, false) => UpdatePhase::Idle,
        },
        checked_at: (launcher || version.is_some()).then_some(now),
        version,
        portable,
        ..Default::default()
    }
}

fn above(version: &str, than: &str) -> bool {
    match (
        semver::Version::parse(version.trim_start_matches('v')),
        semver::Version::parse(than),
    ) {
        (Ok(version), Ok(than)) => version > than,
        _ => false,
    }
}

/// Checks that a proxy prefix is an https URL the GitHub URL can follow.
pub fn normalize_proxy(proxy: &str) -> Result<String, String> {
    let proxy = proxy.trim();
    let url = Url::parse(proxy).map_err(|_| tr!("updater.proxyInvalid"))?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err(tr!("updater.proxyNotHttps"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(tr!("updater.proxyQuery"));
    }
    Ok(if proxy.ends_with('/') {
        proxy.to_string()
    } else {
        format!("{proxy}/")
    })
}


/// Opens the launcher's Apps page, where the update is installed; without the
/// launcher, the release page of `version`.
pub fn open_release_page(version: &str) -> Result<(), String> {
    if crate::foolmoon_bridge::launcher_exe().is_some() {
        crate::foolmoon_bridge::open_launcher_updates();
        return Ok(());
    }
    if !version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        return Err(tr!("updater.invalidVersion"));
    }
    crate::shell::open_url(&format!("{REPO}/releases/tag/v{version}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_the_installation_update_through_the_installer() {
        let installed = Path::new(r"C:Program FilesArgusargus.exe");
        let portable = Path::new(r"C:Downloadsargus.exe");
        let copy = Path::new(r"C:UsersaAppDataLocaladminargus-admin-1.exe");
        assert!(installed_image(installed, Some(installed), None, false));
        assert!(installed_image(
            Path::new(r"c:program filesargusARGUS.EXE"),
            Some(installed),
            None,
            false
        ));
        assert!(!installed_image(portable, Some(installed), None, false));
        assert!(!installed_image(portable, None, None, false));
        assert!(installed_image(
            copy,
            Some(installed),
            Some(installed),
            false
        ));
        assert!(!installed_image(
            copy,
            Some(installed),
            Some(portable),
            false
        ));
        assert!(installed_image(copy, None, None, true));
    }

    #[test]
    fn the_launchers_note_is_told_and_nothing_is_claimed_without_the_launcher() {
        let told = found(Some("9.9.9".into()), true, false, 5);
        assert_eq!(told.state, UpdatePhase::Available);
        assert_eq!(told.version.as_deref(), Some("9.9.9"));
        assert_eq!(found(None, true, false, 5).state, UpdatePhase::UpToDate);
        let alone = found(None, false, false, 5);
        assert_eq!((alone.state, alone.checked_at), (UpdatePhase::Idle, None));
    }

    #[test]
    fn only_a_higher_version_counts() {
        assert!(above("0.9.0", "0.8.5"));
        assert!(above("0.10.0", "0.9.9"));
        assert!(!above("0.8.5", "0.8.5"));
        assert!(!above("0.8.4", "0.8.5"));
        assert!(above("0.8.5", "0.8.5-beta.1"));
        assert!(!above("new", "0.8.5"));
    }

    #[test]
    fn proxy_addresses_are_checked() {
        assert_eq!(
            normalize_proxy(" https://p.example ").unwrap(),
            "https://p.example/"
        );
        assert_eq!(
            normalize_proxy("https://p.example/gh/").unwrap(),
            "https://p.example/gh/"
        );
        assert!(normalize_proxy("http://p.example/").is_err());
        assert!(normalize_proxy("https://p.example/?u=").is_err());
        assert!(normalize_proxy("p.example").is_err());
    }
}
