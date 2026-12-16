//! Apples-to-apples benchmark for Argus vs MoonTask view-logic hot paths:
//! 1. Natural collation key generation (`collation::key_with`) across 50,000 realistic process/service/connection names.
//! 2. Case-insensitive search filtering (`search_fold::contains`) across 50,000 names.
//! Run with: `cargo +stable-x86_64-pc-windows-msvc run --release -p argus-view-logic --example perf_compare`

use argus_core::i18n::Locale;
use argus_view_logic::collation::{self, CollationProvider};
use argus_view_logic::search_fold;
use std::sync::Arc;
use std::time::Instant;

struct NoProvider;
impl CollationProvider for NoProvider {
    fn sort_key(&self, _locale: &Locale, _text: &str) -> Option<Arc<[u8]>> {
        None
    }
}

fn make_names(n: usize) -> Vec<String> {
    let base = [
        "svchost.exe", "chrome.exe", "msedgewebview2.exe", "Code.exe", "FoolMoon.exe",
        "MoonFiles.exe", "MoonTask.exe", "Discord.exe", "Spotify.exe", "steamwebhelper.exe",
        "SearchHost.exe", "RuntimeBroker.exe", "WindowsTerminal.exe", "powershell.exe",
        "nvcontainer.exe", "System", "Registry", "explorer.exe", "dwm.exe",
        "192.168.1.42:443 -> api.github.com:443", "10.0.0.15:52310 -> edge-chat.svc.ms:443",
    ];
    (0..n)
        .map(|i| format!("{} [worker-{}]", base[i % base.len()], i))
        .collect()
}

fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    f();
    f();
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        f();
        times.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.total_cmp(b));
    times[times.len() / 2]
}

fn main() {
    let names = make_names(50_000);
    let mut hash_col = 0u64;
    let t_col = median_ms(7, || {
        let mut h = 0u64;
        for s in &names {
            let k = collation::key_with(&NoProvider, &Locale::EnUs, s);
            h = h.wrapping_mul(31).wrapping_add(format!("{k:?}").len() as u64);
        }
        hash_col = h;
    });

    let queries = [
        search_fold::fold("webview"),
        search_fold::fold("github"),
        search_fold::fold("svchost"),
        search_fold::fold("worker-4999"),
        search_fold::fold("notfoundxyz"),
    ];
    let mut hits = 0usize;
    let t_search = median_ms(7, || {
        let mut c = 0usize;
        for q in &queries {
            for s in &names {
                if search_fold::contains(s, q) {
                    c += 1;
                }
            }
        }
        hits = c;
    });

    println!("50k collation keys      : {:7.2} ms  (check={:016x})", t_col, hash_col);
    println!("250k search_fold scans  : {:7.2} ms  (hits={})", t_search, hits);
}
