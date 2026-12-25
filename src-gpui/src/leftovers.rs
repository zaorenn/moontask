use std::path::Path;
use std::time::Duration;

use argus_core::{ProcessBirthMs, actions, details, process};

/// Longest wait for the leftovers to finish exiting before starting anyway.
const WAIT: Duration = Duration::from_secs(3);

/// The installer and the uninstaller run Argus with this; see `close_copies`.
pub const CLOSE_COPIES_ARG: &str = "--argus-close-copies";

/// The family's installer runs MoonTask with this once it is in place. It has
/// no administrator rights, so what is kept in Program Files is still the
/// version before; see `argus_service::copies`.
const AFTER_INSTALL_ARG: &str = "--after-install";
/// The part of it that waits for the user's answer, which the installer does not.
const ASK_ARG: &str = "--argus-copies-ask";

/// The modes that bring the protected copies along after an installation.
pub fn copies_mode(identifier: &str) -> Option<i32> {
    use argus_service::copies;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [arg] = args.as_slice() else { return None };
    match arg.as_str() {
        AFTER_INSTALL_ARG => {
            if copies::behind(identifier) {
                start(ASK_ARG);
            }
            Some(0)
        }
        ASK_ARG => {
            // One that is open goes with the version before: the new one takes
            // its place in the tray.
            let open = !open_copies(identifier).is_empty();
            if copies::ask() && open {
                start("--hidden");
            }
            Some(0)
        }
        copies::REFRESH_ARG => {
            close_copies(identifier);
            Some(copies::refresh(identifier).map_or_else(|code| code as i32, |()| 0))
        }
        _ => None,
    }
}

fn start(arg: &str) {
    use std::process::{Command, Stdio};
    let started = std::env::current_exe().and_then(|exe| {
        Command::new(exe)
            .arg(arg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    if let Err(error) = started {
        argus_core::diagnostics::warn("start after installation", error);
    }
}

pub fn is_close_arg(arg: &str) -> bool {
    arg == CLOSE_COPIES_ARG
}

/// Closes verified task manager interface copies and administrator copies
/// during installation or removal.
pub fn close_copies(identifier: &str) {
    actions::end_and_wait(&open_copies(identifier), WAIT);
}

fn open_copies(identifier: &str) -> Vec<(u32, ProcessBirthMs)> {
    // A copy an update replaced while it ran is listed under its new name.
    process::find_by(|name| {
        let name = name.to_ascii_lowercase();
        ["argus-taskmgr-ui", "argus-admin", "moontask-admin"]
            .iter()
            .any(|copy| name.starts_with(copy))
    })
    .into_iter()
    .filter(|p| {
        details::image_path_of(p.pid).is_some_and(|path| {
            argus_service::taskmgr::is_interface_copy(Path::new(&path))
                || argus_service::admin::is_copy(Path::new(&path), identifier)
        })
    })
    .map(|p| (p.pid, p.create_time))
    .collect()
}
