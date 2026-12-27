//! What Brightwork does while its window is closed: the number in the menu bar, apps that land in the Trash, a weekly
//! look at what can go, and a word when the disk is nearly full. It looks and tells; it never removes anything.

use crate::{notice, Shell};
use brightwork_engine::util::{lock, now};
use brightwork_engine::{settings::save, Engine};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const DAY: i64 = 86_400;

pub fn start(h: &AppHandle) {
    let h = h.clone();
    std::thread::spawn(move || {
        // Its own engine, so that these looks never disturb a list on the screen.
        let own = Engine::new(h.state::<Shell>().engine.ctx.clone());
        let mut seen: Option<HashSet<PathBuf>> = None;
        for n in 0u64.. {
            let settings = h.state::<Shell>().engine.settings();
            if n % 10 == 0 || settings.menu != "disk" {
                title(&h, &own);
            }
            if settings.watch_trash && n % 2 == 1 {
                trash(&h, &own, &mut seen);
            }
            if n % 1200 == 20 {
                own.note_space();
                hourly(&h, &own, settings.remind_gb);
            }
            close_unused(&h);
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

pub fn size(n: u64) -> String {
    let (mut n, mut i) = (n as f64, 0);
    while n >= 999.5 && i < 4 {
        n /= 1000.0;
        i += 1;
    }
    let u = ["bytes", "KB", "MB", "GB", "TB"][i];
    if i > 2 && n < 99.95 { format!("{n:.1} {u}") } else { format!("{n:.0} {u}") }
}

/// The text beside the menu bar icon.
pub fn title(h: &AppHandle, e: &Engine) {
    let Some(t) = h.tray_by_id("main") else { return };
    let percent = |v: f64| format!("{:.0}%", v * 100.0);
    let v = e.live();
    let text = match h.state::<Shell>().engine.settings().menu.as_str() {
        "cpu" => v["cpu"].as_f64().map(percent),
        "memory" => v["mem"]["total"].as_f64().filter(|t| *t > 0.0).map(|t| percent(v["mem"]["used"].as_f64().unwrap_or(0.0) / t)),
        "network" => v["net"]["down"].as_f64().map(|n| if n < 1e6 { format!("{:.0} KB/s", n / 1e3) } else { format!("{:.1} MB/s", n / 1e6) }),
        "disk" => v["disk"]["free"].as_u64().map(|n| if n < 10_000_000_000 { size(n) } else { format!("{:.0} GB", n as f64 / 1e9) }),
        _ => None,
    };
    let _ = t.set_title(Some(text.map(|t| format!(" {t}")).unwrap_or_default()));
}

/// An app was dragged to the Trash: offer to clear up what it left behind.
fn trash(h: &AppHandle, e: &Engine, seen: &mut Option<HashSet<PathBuf>>) {
    let Ok(list) = std::fs::read_dir(e.ctx.home(".Trash")) else { return };
    let apps: HashSet<PathBuf> = list.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "app")).collect();
    let old = seen.replace(apps.clone());
    // Apps that lay there before Brightwork started are old news.
    let Some(old) = old else { return };
    if apps.iter().all(|a| old.contains(a)) {
        return;
    }
    for a in e.trashed_apps().into_iter().filter(|a| !old.contains(&a.path)) {
        let Ok(v) = e.trashed_leftovers(&a.bundle) else { continue };
        let files = v[0]["files"].as_array().cloned().unwrap_or_default();
        let bytes: u64 = files.iter().filter_map(|f| f["size"].as_u64()).sum();
        if files.is_empty() {
            continue;
        }
        let n = if files.len() == 1 { "one file".to_string() } else { format!("{} files", files.len()) };
        notice(h, json!({ "title": format!("{} is in the Trash", a.name), "text": format!("It left {n} behind, {}.", size(bytes)), "yes": "Look at them", "event": { "event": "trashed", "app": { "bundle": a.bundle, "name": a.name, "path": a.path } } }));
    }
}

/// Once a week, how much could go; at most once a day, a word about a full disk. Both can be turned off.
fn hourly(h: &AppHandle, e: &Engine, from_gb: u64) {
    if from_gb == 0 {
        return;
    }
    let f = e.ctx.data().join("told.json");
    let mut told: Value = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({ "week": now(), "low": 0 }));
    let due = |k: &str, days: i64| now() - told[k].as_i64().unwrap_or(0) >= days * DAY;
    let (low, week) = (due("low", 1), due("week", 7));
    let (total, free) = e.disk().unwrap_or((0, u64::MAX));
    if low && free < 10_000_000_000.min(total / 10) {
        told["low"] = json!(now());
        notice(h, json!({ "title": format!("Only {} free", size(free)), "text": "macOS needs room to work. Brightwork can show what would be missed least.", "yes": "Make room", "event": { "event": "open", "page": "cleanup", "tab": "room" } }));
    } else if week {
        told["week"] = json!(now());
        let ready = e.call("junk", &[], &|_| {}).ok().and_then(|v| v["ready"].as_u64()).unwrap_or(0);
        if ready >= from_gb * 1_000_000_000 {
            notice(h, json!({ "title": format!("{} can go", size(ready)), "text": "Caches, logs and other files nobody misses.", "yes": "Look", "event": { "event": "open", "page": "cleanup", "tab": "found" } }));
        }
    }
    save(&f, &told);
}

/// A closed window keeps what it found for ten minutes. After that it gives back its memory.
fn close_unused(h: &AppHandle) {
    let shell = h.state::<Shell>();
    if shell.busy.load(Relaxed) > 0 {
        return;
    }
    let old: Vec<String> = lock(&shell.hidden).iter().filter(|x| x.1.elapsed().as_secs() > 600).map(|x| x.0.clone()).collect();
    for label in old {
        lock(&shell.hidden).retain(|x| x.0 != label);
        if let Some(w) = h.get_webview_window(&label).filter(|w| !w.is_visible().unwrap_or(true)) {
            let _ = w.destroy();
        }
    }
}
