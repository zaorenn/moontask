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
//! With nobody busy, a program holding a large part of the memory while there is hardly any left is told of the same way, with
//! `mem` (percent of the memory) beside it: that slows a PC down just as well.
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
/// The memory counts as nearly full from here, and as free again below [`ROOMY`], in percent.
pub const FULL: f32 = 90.0;
const ROOMY: f32 = 84.0;
/// A program that has this much of the memory then, for [`HELD`], percent.
pub const HOLDS: f32 = 25.0;
const HELD: Duration = Duration::from_secs(30);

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
    /// Percent of the memory, when that is what it is told of for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem: Option<u32>,
}

/// One process of a sample, as the watch needs it.
pub struct Seen<'a> {
    pub pid: u32,
    pub birth: i64,
    pub name: &'a str,
    pub cpu: f32,
    /// Its memory, in bytes.
    pub mem: u64,
}

#[derive(Default)]
pub struct HogWatch {
    /// Since when each busy process has been over `SHARE` (by pid and start time: a pid used again is another program).
    busy: HashMap<(u32, i64), Instant>,
    told: Option<Hog>,
    told_at: Option<Instant>,
    /// Since when the memory is nearly full.
    full: Option<Instant>,
    /// The memory there is and how much of it is taken, in bytes.
    room: (u64, u64),
}

impl HogWatch {
    /// How much memory there is and how much of it is taken now.
    pub fn memory(&mut self, total: u64, used: u64) -> &mut Self {
        self.room = (total, used);
        self
    }

    /// The program that holds the most of a memory that has been nearly full for a while.
    fn holder<'a, 'b>(&mut self, procs: &'a [Seen<'b>], now: Instant) -> Option<&'a Seen<'b>> {
        let (total, used) = self.room;
        let taken = if total > 0 { used as f32 / total as f32 * 100.0 } else { 0.0 };
        self.full = match self.full {
            Some(t) if taken >= ROOMY => Some(t),
            _ => (taken >= FULL).then_some(now),
        };
        let since = self.full?;
        let most = procs.iter().filter(|p| p.pid != 0 && p.pid != 4 && !NEVER.contains(&p.name.to_ascii_lowercase().as_str())).max_by_key(|p| p.mem)?;
        (now.saturating_duration_since(since) >= HELD && share_of(most.mem, total) >= HOLDS).then_some(most)
    }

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
        let keep = self.told.as_ref().filter(|t| t.mem.is_none()).and_then(|t| procs.iter().find(|p| p.pid == t.pid && p.cpu >= calm));
        let pick = keep.or(best.map(|(p, _)| p)).filter(|p| !quiet(&p.name.to_ascii_lowercase()));
        let total = self.room.0;
        let holder = self.holder(procs, now);
        let hog = pick.map(|p| Hog { pid: p.pid, name: p.name.to_string(), cpu: p.cpu.round() as u32, mem: None }).or_else(|| {
            holder.filter(|p| !quiet(&p.name.to_ascii_lowercase())).map(|p| Hog { pid: p.pid, name: p.name.to_string(), cpu: p.cpu.round() as u32, mem: Some(share_of(p.mem, total).round() as u32) })
        });
        let who = |h: Option<&Hog>| h.map(|h| (h.pid, h.mem.is_some()));
        let same = who(self.told.as_ref()) == who(hog.as_ref());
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

fn share_of(part: u64, total: u64) -> f32 {
    if total > 0 { part as f32 / total as f32 * 100.0 } else { 0.0 }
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
        Seen { pid, birth: 1, name, cpu, mem: 0 }
    }

    #[test]
    fn with_the_memory_nearly_full_the_one_who_holds_it_is_told_of() {
        const G: u64 = 1 << 30;
        let mut w = HogWatch::default();
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let seen = [Seen { mem: 12 * G, ..p(10, "render.exe", 2.0) }, Seen { mem: 3 * G, ..p(11, "chrome.exe", 1.0) }];
        // much memory held, but enough is left: nobody's business
        assert_eq!(w.memory(32 * G, 20 * G).look(&seen, t0, |_| false), Some(None));
        assert_eq!(w.memory(32 * G, 20 * G).look(&seen, at(300), |_| false), None);
        assert_eq!(w.memory(32 * G, 30 * G).look(&seen, at(310), |_| false), None, "only just full");
        let told = w.memory(32 * G, 30 * G).look(&seen, at(341), |_| false).flatten().unwrap();
        assert_eq!((told.pid, told.mem), (10, Some(38)));
        assert_eq!(serde_json::to_value(&told).unwrap()["mem"], 38);
        // one that is busy as well comes first, and is told of as before
        let busy = [Seen { cpu: 60.0, ..p(12, "game.exe", 0.0) }];
        w.memory(32 * G, 30 * G).look(&busy, at(350), |_| false);
        assert_eq!(w.memory(32 * G, 30 * G).look(&busy, at(441), |_| false).flatten().map(|h| (h.pid, h.mem)), Some((12, None)));
        // left alone when the user said so, and gone when there is room again
        let mut w = HogWatch::default();
        w.memory(32 * G, 30 * G).look(&seen, t0, |_| true);
        assert_eq!(w.memory(32 * G, 30 * G).look(&seen, at(60), |_| true), None);
        assert!(w.memory(32 * G, 30 * G).look(&seen, at(61), |_| false).flatten().is_some());
        assert_eq!(w.memory(32 * G, 20 * G).look(&seen, at(62), |_| false), Some(None));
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
        assert_eq!(told, Some(Some(Hog { pid: 10, name: "chrome.exe".into(), cpu: 41, mem: None })));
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
        w.look(&[Seen { pid: 7, birth: 1, name: "old.exe", cpu: 40.0, mem: 0 }], t0, |_| false);
        assert_eq!(w.look(&[Seen { pid: 7, birth: 2, name: "new.exe", cpu: 40.0, mem: 0 }], t0 + FOR, |_| false), None);
    }
}
