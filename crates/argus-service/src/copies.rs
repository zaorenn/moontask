//! What this program keeps in Program Files is not reached by an installer that
//! runs without administrator rights, as FoolMoon's do. After such an
//! installation the protected copies are still the version before: the one
//! Ctrl+Shift+Esc opens, the one that starts at sign-in, and the service.
//! `behind` says whether one of them is older than this program, `ask` starts
//! this program once more with administrator rights, and `refresh` is what it
//! then does.

use std::time::Duration;

use crate::uac;
use crate::util::Result;

/// The program started with administrator rights to bring the copies along.
pub const REFRESH_ARG: &str = "--argus-copies-refresh";

/// Whether a protected copy in use is older than this program. What is not
/// there, turned off or not ours is nobody's to replace.
pub fn behind(id: &str) -> bool {
    crate::taskmgr::copy_behind() || crate::install::image_behind() || crate::admin::copy_behind(id)
}

/// Asks the user for administrator rights, once, and waits for `refresh`.
/// False when they said no or something was left as it was.
pub fn ask() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let done = uac::run(&uac::Request {
        exe: &exe,
        parameters: REFRESH_ARG,
        directory: exe.parent(),
        timeout_ms: Duration::from_secs(180).as_millis() as u32,
        shell_stage: "protected copies elevation",
        exit_stage: Some("protected copies refresh"),
        collect_label: None,
    });
    matches!(done, Ok(0))
}

/// Replaces what is there; turns nothing on that is off.
pub fn refresh(id: &str) -> Result<()> {
    let admin = crate::util::stage("administrator copy refresh", crate::admin::bring_along(id));
    let service = crate::util::stage("service refresh", crate::install::refresh());
    admin.and(service)
}

#[cfg(test)]
mod tests {
    /// Only looks: says which of this PC's protected copies are older than
    /// this program. `--ignored --nocapture`.
    #[test]
    #[ignore = "looks at the copies on this PC"]
    fn what_is_behind_here() {
        println!(
            "ctrl+shift+esc {}, service {}, sign-in {}",
            crate::taskmgr::copy_behind(),
            crate::install::image_behind(),
            crate::admin::copy_behind("dev.argus.taskmanager")
        );
    }

    #[test]
    fn a_program_that_is_not_newer_replaces_nothing() {
        use crate::taskmgr::older;
        assert!(older((0, 8, 0), "0.8.5"));
        assert!(!older((0, 8, 5), "0.8.5"));
        assert!(!older((0, 9, 2), "0.8.5"));
    }
}
