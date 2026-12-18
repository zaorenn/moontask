//! The quiet watch: a program that keeps a large part of the processor busy for a long while is told to the family, in the
//! shared `hog.json` (`%APPDATA%\FoolMoon\shared`), and the launcher's notch says it in one line with a way to close it. The
//! samples are the ones MoonTask takes anyway (in the tray too), so this costs a pass over the list and nothing more; the file
//! is written only when the one told about changes, and again every 30 s while it lasts, so a reader can tell a MoonTask that
//! is gone (its `at` grows old).
//!
//! {"at":1797559144000,"hog":{"pid":4242,"name":"chrome.exe","cpu":41}}   or   {"at":…,"hog":null}
//!
//! Told: the busiest program over [`SHARE`] of the whole machine for [`FOR`] without a pause below [`CALM`]. Never Windows'
//! own core (System, Idle, …) nor MoonTask itself, and never one the user said to leave alone from the notch (the shared
//! `system.json` list `hogQuiet`, read only when there is someone to tell about).
//!
//! Akıllı Odak: while a focus session runs the bar is lower and the wait shorter (foolmoon_core::focus::Mode::hog_bar): while
//! gaming a program busy in the background is told of after 20 s over a tenth of the machine.

use serde::Serialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A part of the whole machine (all its logical processors), in percent.
pub const SHARE: f32 = 25.0;
/// Below this the program is calm again: a moment under `SHARE` alone does not start the count again.
pub const CALM: f32 = 15.0;
pub const FOR: Duration = Duration::from_secs(90);
const AGAIN: Duration = Duration::from_secs(30);

/// Windows' own and MoonTask's: never told about.
const NEVER: &[&str] = &[
    "system", "idle", "system idle process", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe",
    "services.exe", "lsass.exe", "dwm.exe", "moontask.exe", "moontask-admin.exe", "moontask-service.exe", "argus.exe", "argus-admin.exe",
    "argus-service.exe",
];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Hog {
    pub pid: u32,
    pub name: String,
    /// Percent of the whole machine, rounded.
    pub cpu: u32,
}

/// One process of a sample, as the watch needs it.
pub struct Seen<'a> {
    pub pid: u32,
    pub birth: i64,
    pub name: &'a str,
    pub cpu: f32,
}

#[derive(Default)]
pub struct HogWatch {
    /// Since when each busy process has been over `SHARE` (by pid and start time: a pid used again is another program).
    busy: HashMap<(u32, i64), Instant>,
    told: Option<Hog>,
    told_at: Option<Instant>,
}

impl HogWatch {
    /// Takes one sample. Returns what to write when it is news (someone new, someone gone, or the 30 s again).
    pub fn look(&mut self, procs: &[Seen], now: Instant, quiet: impl Fn(&str) -> bool) -> Option<Option<Hog>> {
        self.look_by(procs, now, quiet, (SHARE, CALM, FOR))
    }

    /// [`look`](Self::look) with a bar of its own: (share, calm, for how long).
    pub fn look_by(&mut self, procs: &[Seen], now: Instant, quiet: impl Fn(&str) -> bool, bar: (f32, f32, Duration)) -> Option<Option<Hog>> {
        let (share, calm, wait) = bar;
        let mut still = HashMap::new();
        let mut best: Option<(&Seen, f32)> = None;
        for p in procs {
            if p.pid == 0 || p.pid == 4 || NEVER.contains(&p.name.to_ascii_lowercase().as_str()) {
                continue;
            }
            let key = (p.pid, p.birth);
            let since = match self.busy.get(&key) {
                Some(&t) if p.cpu >= calm => t,
                _ if p.cpu >= share => now,
                _ => continue,
            };
            still.insert(key, since);
            if p.cpu >= share && now.saturating_duration_since(since) >= wait && best.is_none_or(|(_, c)| p.cpu > c) {
                best = Some((p, p.cpu));
            }
        }
        self.busy = still;
        // the one told about stays told while it is still busy, so the notch does not hop from one to another
        let keep = self.told.as_ref().and_then(|t| procs.iter().find(|p| p.pid == t.pid && p.cpu >= calm));
        let pick = keep.or(best.map(|(p, _)| p)).filter(|p| !quiet(&p.name.to_ascii_lowercase()));
        let hog = pick.map(|p| Hog { pid: p.pid, name: p.name.to_string(), cpu: p.cpu.round() as u32 });
        let same = self.told.as_ref().map(|t| t.pid) == hog.as_ref().map(|h| h.pid);
        let again = hog.is_some() && self.told_at.is_some_and(|t| now.saturating_duration_since(t) >= AGAIN);
        // the first look always writes: what a MoonTask before this one left is cleared
        if same && !again && self.told_at.is_some() {
            return None;
        }
        self.told = hog.clone();
        self.told_at = Some(now);
        Some(hog)
    }
}

/// Whether the user said to leave this program alone (the shared `system.json`, list `hogQuiet`).
pub fn quieted(name: &str) -> bool {
    let path = foolmoon_core::shared::path("system.json");
    let list: Option<serde_json::Value> = foolmoon_core::shared::read(&path);
    list.as_ref()
        .and_then(|v| v.get("hogQuiet"))
        .and_then(|l| l.as_array())
        .is_some_and(|l| l.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(name))))
}

/// Writes it where the family reads it.
pub fn say(hog: &Option<Hog>) {
    let body = serde_json::json!({ "at": foolmoon_core::shared::now_ms(), "hog": hog });
    if let Ok(bytes) = serde_json::to_vec(&body) {
        let _ = foolmoon_core::shared::write(&foolmoon_core::shared::path("hog.json"), &bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str, cpu: f32) -> Seen<'_> {
        Seen { pid, birth: 1, name, cpu }
    }

    #[test]
    fn a_program_is_told_about_only_after_ninety_busy_seconds() {
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        assert_eq!(w.look(&[p(10, "chrome.exe", 40.0)], t0, |_| false), Some(None), "the first look says there is nobody");
        assert_eq!(w.look(&[p(10, "chrome.exe", 40.0)], t0 + Duration::from_secs(60), |_| false), None);
        // a dip that is not calm does not start the count again
        assert_eq!(w.look(&[p(10, "chrome.exe", 20.0)], t0 + Duration::from_secs(70), |_| false), None);
        let told = w.look(&[p(10, "chrome.exe", 40.6)], t0 + Duration::from_secs(91), |_| false);
        assert_eq!(told, Some(Some(Hog { pid: 10, name: "chrome.exe".into(), cpu: 41 })));
        // nothing new while it lasts, then the 30 s again
        assert_eq!(w.look(&[p(10, "chrome.exe", 40.0)], t0 + Duration::from_secs(100), |_| false), None);
        assert!(w.look(&[p(10, "chrome.exe", 40.0)], t0 + Duration::from_secs(122), |_| false).is_some());
        // calm again: gone
        assert_eq!(w.look(&[p(10, "chrome.exe", 3.0)], t0 + Duration::from_secs(130), |_| false), Some(None));
    }

    #[test]
    fn while_gaming_a_busy_program_is_told_sooner() {
        let mut w = HogWatch::default();
        let t = Instant::now();
        let bar = foolmoon_core::focus::Mode::Game.hog_bar();
        let bar = (bar.0, bar.1, Duration::from_secs(bar.2));
        let seen = [p(9, "updater.exe", 12.0)];
        assert_eq!(w.look_by(&seen, t, |_| false, bar), Some(None));
        let told = w.look_by(&seen, t + Duration::from_secs(21), |_| false, bar);
        assert_eq!(told.flatten().map(|h| h.name), Some("updater.exe".into()));
        // the usual bar would not have told of it at all
        let mut u = HogWatch::default();
        let _ = u.look(&seen, t, |_| false);
        assert_eq!(u.look(&seen, t + Duration::from_secs(200), |_| false), None);
    }

    #[test]
    fn a_calm_moment_starts_the_count_again() {
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        w.look(&[p(10, "x.exe", 40.0)], t0, |_| false);
        w.look(&[p(10, "x.exe", 5.0)], t0 + Duration::from_secs(60), |_| false);
        assert_eq!(w.look(&[p(10, "x.exe", 40.0)], t0 + Duration::from_secs(100), |_| false), None, "busy again for 40 s only");
    }

    #[test]
    fn windows_moontask_and_the_quieted_are_never_told_about() {
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        let all = [p(4, "System", 90.0), p(20, "MoonTask-Admin.exe", 90.0), p(30, "game.exe", 60.0)];
        w.look(&all, t0, |_| false);
        assert_eq!(w.look(&all, t0 + FOR, |n| n == "game.exe"), None, "nobody to tell about");
    }

    #[test]
    fn the_busiest_is_told_and_stays_told_while_it_is_busy() {
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        w.look(&[p(1, "a.exe", 30.0), p(2, "b.exe", 50.0)], t0, |_| false);
        let told = w.look(&[p(1, "a.exe", 30.0), p(2, "b.exe", 50.0)], t0 + FOR, |_| false).unwrap().unwrap();
        assert_eq!(told.pid, 2);
        // a.exe is busier now, but b.exe is still busy: no hop
        assert_eq!(w.look(&[p(1, "a.exe", 70.0), p(2, "b.exe", 30.0)], t0 + FOR + Duration::from_secs(5), |_| false), None);
    }

    #[test]
    fn a_pid_used_again_by_another_program_starts_from_nothing() {
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        w.look(&[Seen { pid: 7, birth: 1, name: "old.exe", cpu: 40.0 }], t0, |_| false);
        assert_eq!(w.look(&[Seen { pid: 7, birth: 2, name: "new.exe", cpu: 40.0 }], t0 + FOR, |_| false), None);
    }
}
