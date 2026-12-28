//! Live readings, the health of battery and disk, what uses memory, and maintenance.

use crate::util::{lock, now, run, secs, stem, DAY};
use crate::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The readings of a moment ago. Speeds are differences between two moments.
#[derive(Default)]
pub struct Last {
    cpu: Option<(u64, u64)>,
    net: Option<(u64, u64, std::time::Instant)>,
    procs: HashMap<i32, u64>,
    procs_at: Option<std::time::Instant>,
    /// When macOS was last asked what it could free by itself, and what it said. The answer takes it a while.
    #[cfg(target_os = "macos")]
    more: Option<(std::time::Instant, u64)>,
    #[cfg(target_os = "macos")]
    charge: Option<(std::time::Instant, Value)>,
}

pub struct Task {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// What notices it, so nobody runs it without a reason.
    pub when: &'static str,
    admin: bool,
    cmd: &'static str,
}
/// Fixed commands. Nothing from the screen ever reaches a shell.
///
/// Left out on purpose: rebuilding the "Open With" database (it makes VPN apps look freshly installed and disconnects them) and
/// "repairing permissions" (macOS protects its own files since 2015).
pub const TASKS: &[Task] = &[
    Task { id: "dns", name: "Forget website addresses", what: "Clears the list of addresses this Mac remembers (the DNS cache).", when: "A website opens on your phone but not here.", admin: true, cmd: "/usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder" },
    Task { id: "finder", name: "Restart Finder, Dock and menu bar", what: "Starts them again. Finder windows close and come back.", when: "Icons are missing, or the Dock or menu bar is stuck.", admin: false, cmd: "/usr/bin/killall Finder Dock SystemUIServer ControlCenter 2>/dev/null; true" },
    Task { id: "quicklook", name: "Renew file previews", what: "Clears the previews Finder made (Quick Look).", when: "Thumbnails are blank or show an old version.", admin: false, cmd: "/usr/bin/qlmanage -r >/dev/null 2>&1; /usr/bin/qlmanage -r cache >/dev/null 2>&1" },
    Task { id: "spotlight", name: "Rebuild the search index", what: "Spotlight reads your whole disk again. Search is incomplete for an hour or more, and the Mac is busier.", when: "Search does not find files that are there.", admin: true, cmd: "/usr/bin/mdutil -E / >/dev/null" },
    Task { id: "sound", name: "Restart sound", what: "Starts the sound system again. Playing sound stops for a second.", when: "There is no sound, or it crackles.", admin: true, cmd: "/usr/bin/killall coreaudiod" },
    Task { id: "snapshots", name: "Shrink local snapshots", what: "Asks macOS to give back up to 20 GB of local Time Machine snapshots. Your backup disk is not touched.", when: "The disk is full although you deleted files.", admin: true, cmd: "/usr/bin/tmutil thinlocalsnapshots / 21474836480 4 >/dev/null" },
    Task { id: "ram", name: "Empty the file cache", what: "Frees memory that macOS uses to open files faster. macOS does this by itself when an app needs the memory.", when: "An app says there is not enough memory. It does not make a Mac faster.", admin: true, cmd: "/usr/sbin/purge" },
    Task { id: "dsstore", name: "Keep other disks tidy", what: "Finder stops leaving hidden .DS_Store files on network and USB disks. Works after the next login.", when: "Windows users complain about strange files.", admin: false, cmd: "/usr/bin/defaults write com.apple.desktopservices DSDontWriteNetworkStores -bool true && /usr/bin/defaults write com.apple.desktopservices DSDontWriteUSBStores -bool true" },
    Task { id: "verify", name: "Check the disk for errors", what: "Reads the structure of the disk and changes nothing. The Mac may freeze for a minute.", when: "Files disappear or cannot be opened.", admin: false, cmd: "/usr/sbin/diskutil verifyVolume / >/dev/null" },
];

impl Engine {
    /// (size, free) of the disk with the home folder, in bytes.
    pub fn disk(&self) -> Option<(u64, u64)> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(self.ctx.home.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        let unit = s.f_frsize as u64;
        Some((s.f_blocks as u64 * unit, s.f_bavail as u64 * unit))
    }
    pub fn free_space(&self) -> u64 {
        self.disk().map(|d| d.1).unwrap_or(0)
    }

    pub fn live(&self) -> Value {
        let mut last = lock(&self.last);
        let (total, free) = self.disk().unwrap_or((0, 0));
        let mut v = json!({ "disk": { "total": total, "free": free } });
        #[cfg(target_os = "macos")]
        {
            // Finder counts this as free too: copies and caches that macOS gives up by itself when space runs out.
            if last.more.is_none_or(|m| m.0.elapsed().as_secs() > 60) {
                last.more = crate::mac::available(&self.ctx.home).map(|n| (std::time::Instant::now(), n.saturating_sub(free)));
            }
            v["disk"]["more"] = json!(last.more.map(|m| m.1));
        }
        let ticks = cpu_ticks();
        v["cpu"] = match (last.cpu, ticks) {
            (Some(a), Some(b)) if b.1 > a.1 => json!((b.0 - a.0) as f64 / (b.1 - a.1) as f64),
            _ => Value::Null,
        };
        last.cpu = ticks.or(last.cpu);
        v["mem"] = memory();
        if let Some((rx, tx)) = network() {
            if let Some((a, b, t)) = last.net {
                let s = t.elapsed().as_secs_f64().max(0.1);
                v["net"] = json!({ "down": rx.saturating_sub(a) as f64 / s, "up": tx.saturating_sub(b) as f64 / s });
            }
            last.net = Some((rx, tx, std::time::Instant::now()));
        }
        #[cfg(target_os = "macos")]
        {
            v["thermal"] = json!(crate::mac::thermal());
            if last.charge.as_ref().is_none_or(|c| c.0.elapsed().as_secs() > 20) {
                last.charge = Some((std::time::Instant::now(), charge()));
            }
            v["battery"] = last.charge.as_ref().map(|c| c.1.clone()).unwrap_or_default();
            if let Some(b) = crate::mac::sysctl::<libc::timeval>("kern.boottime") {
                v["uptime"] = json!(now() - b.tv_sec);
            }
        }
        v
    }

    /// Programs of this account, grouped by the app they work for.
    pub fn activity(&self) -> Value {
        let mut last = lock(&self.last);
        let span = last.procs_at.map(|t| t.elapsed().as_nanos() as f64);
        let list = procs();
        struct G {
            name: String,
            file: Option<PathBuf>,
            bundle: String,
            memory: u64,
            cpu: f64,
            count: u32,
            pids: Vec<i32>,
        }
        let mut groups: HashMap<String, G> = HashMap::new();
        let mut seen = HashMap::new();
        for p in list {
            seen.insert(p.0, p.3);
            let cpu = match (last.procs.get(&p.0), span) {
                (Some(old), Some(ns)) if ns > 0.0 => p.3.saturating_sub(*old) as f64 / ns,
                _ => 0.0,
            };
            // The outermost app this program belongs to, or the program itself.
            let app = p.2.ancestors().filter(|a| a.extension().is_some_and(|x| x == "app")).last().map(Path::to_path_buf);
            let key = app.clone().unwrap_or_else(|| p.2.clone()).display().to_string();
            let g = groups.entry(key).or_insert_with(|| G { name: stem(app.as_deref().unwrap_or(&p.2)), file: app, bundle: String::new(), memory: 0, cpu: 0.0, count: 0, pids: vec![] });
            g.memory += p.4;
            g.cpu += cpu;
            g.count += 1;
            g.pids.push(p.0);
        }
        last.procs = seen;
        last.procs_at = Some(std::time::Instant::now());
        drop(last);
        let mut v: Vec<G> = groups.into_values().collect();
        v.sort_by_key(|g| std::cmp::Reverse(g.memory));
        v.truncate(40);
        for g in v.iter_mut() {
            if let Some(f) = &g.file {
                g.bundle = crate::util::plist(&f.join("Contents/Info.plist")).map(|p| crate::util::pstr(&p, "CFBundleIdentifier")).unwrap_or_default();
            }
        }
        json!(v.iter().map(|g| json!({ "name": g.name, "file": g.file, "bundle": g.bundle, "memory": g.memory, "cpu": g.cpu, "count": g.count, "quit": can_quit(g.file.as_deref(), &g.bundle) })).collect::<Vec<_>>())
    }

    /// Asks an app to quit, so it can still save its work.
    pub fn quit_app(&self, bundle: &str) -> Result<bool, String> {
        if self.ctx.fake {
            return Ok(true);
        }
        #[cfg(target_os = "macos")]
        {
            if !crate::mac::quit(bundle) {
                return Err("The app did not react. Quit it yourself, then try again".into());
            }
            // Gone when its programs are gone. macOS's own list of apps can lag behind.
            let paths: Vec<PathBuf> = crate::mac::running_apps().unwrap_or_default().into_iter().filter(|a| a.bundle == bundle).map(|a| a.path).collect();
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(150));
                if !crate::mac::processes().iter().any(|p| paths.iter().any(|a| p.path.starts_with(a.join("Contents/MacOS")))) {
                    return Ok(true);
                }
            }
        }
        let _ = bundle;
        Err("The app is still open. It may be asking you something".into())
    }

    pub fn tasks(&self) -> Value {
        json!(TASKS.iter().map(|t| json!({ "id": t.id, "name": t.name, "what": t.what, "when": t.when, "admin": t.admin })).collect::<Vec<_>>())
    }
    /// Runs the chosen tasks. All that need an administrator share one password window.
    pub fn run_tasks(&self, ids: &[String], tell: crate::Tell) -> Result<Value, String> {
        let list: Vec<&Task> = TASKS.iter().filter(|t| ids.iter().any(|i| i == t.id)).collect();
        if list.is_empty() {
            return Err("Choose a task first".into());
        }
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            return Err("Tasks only run on a Mac".into());
        }
        let mut out = Vec::new();
        let (root, own): (Vec<&Task>, Vec<&Task>) = list.into_iter().partition(|t| t.admin);
        for t in own {
            tell(json!({ "label": t.name }));
            let o = run("/bin/sh", &["-c", t.cmd], secs(600))?;
            out.push(json!({ "name": t.name, "ok": o.ok(), "why": if o.ok() { String::new() } else { o.reason() } }));
        }
        if !root.is_empty() {
            tell(json!({ "label": "Waiting for your password" }));
            let r = self.admin(&root.iter().map(|t| t.cmd).collect::<Vec<_>>().join("\n"));
            out.extend(root.iter().map(|t| json!({ "name": t.name, "ok": r.is_ok(), "why": r.as_ref().err() })));
        }
        Ok(json!(out))
    }

    /// Battery, disk and system, as macOS itself reports them. What it does not say stays empty.
    pub fn health(&self) -> Value {
        let text = if self.ctx.fake { std::fs::read_to_string(self.ctx.sys("/profiler.txt")).unwrap_or_default() } else { run("/usr/sbin/system_profiler", &["SPPowerDataType", "SPNVMeDataType"], secs(30)).map(|o| o.out).unwrap_or_default() };
        let field = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(k).and_then(|r| r.strip_prefix(':'))).map(|s| s.trim().to_string());
        let battery = field("Cycle Count").map(|c| json!({ "cycles": c.parse::<u32>().ok(), "condition": field("Condition"), "capacity": field("Maximum Capacity").and_then(|c| c.trim_end_matches('%').parse::<u32>().ok()), "watts": field("Wattage (W)") }));
        #[cfg(target_os = "macos")]
        let log = if self.ctx.fake { None } else { wear_log() };
        #[cfg(not(target_os = "macos"))]
        let log: Option<[u8; 512]> = None;
        let disk = json!({ "model": field("Model"), "verdict": field("S.M.A.R.T. status"), "wear": log.map(|l| smart(&l)) });
        #[cfg(target_os = "macos")]
        let name = run("/usr/sbin/ioreg", &["-p", "IODeviceTree", "-r", "-n", "product", "-d", "1"], secs(5)).ok().and_then(|o| product_name(&o.out));
        #[cfg(target_os = "macos")]
        let system = json!({ "model": name.unwrap_or_else(|| crate::mac::sysctl_text("hw.model")), "chip": crate::mac::sysctl_text("machdep.cpu.brand_string"), "macos": crate::mac::sysctl_text("kern.osproductversion"), "build": crate::mac::sysctl_text("kern.osversion"), "memory": crate::mac::sysctl::<u64>("hw.memsize") });
        #[cfg(not(target_os = "macos"))]
        let system = json!({});
        json!({ "battery": battery, "disk": disk, "system": system })
    }

    // ---- how free space changes over time

    /// Writes down today's free space, once a day.
    pub fn note_space(&self) {
        let f = self.ctx.data().join("space.json");
        let mut v: Vec<(i64, u64)> = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let day = now() / DAY;
        match v.last_mut() {
            Some(l) if l.0 == day => l.1 = self.free_space(),
            _ => v.push((day, self.free_space())),
        }
        let skip = v.len().saturating_sub(400);
        crate::settings::save(&f, &json!(v[skip..]));
    }
    pub fn trend(&self) -> Value {
        let v: Vec<(i64, u64)> = std::fs::read(self.ctx.data().join("space.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        json!({ "days": v.iter().rev().take(90).rev().collect::<Vec<_>>(), "full_in": forecast(&v) })
    }
}

/// The Dock, Spotlight and their like belong to macOS and start again at once.
fn can_quit(app: Option<&Path>, bundle: &str) -> bool {
    app.is_some_and(|a| !a.starts_with("/System/Library")) && bundle != "local.brightwork"
}

/// "MacBook Air (15-inch, M4, 2025)" out of what `ioreg` prints, if it knows the name.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn product_name(text: &str) -> Option<String> {
    let l = text.lines().find(|l| l.contains("\"product-name\""))?;
    let name = l.split("<\"").nth(1)?.split('"').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// The disk's own log. It comes through a rarely used part of macOS, so the app lets a second run of itself ask: if that
/// one stumbles, only the numbers are missing.
#[cfg(target_os = "macos")]
fn wear_log() -> Option<[u8; 512]> {
    let me = std::env::current_exe().ok()?;
    if stem(&me) != "Brightwork" {
        return crate::mac::smart_log();
    }
    let t = run(&me.to_string_lossy(), &["--wear"], secs(10)).ok()?.out;
    let b: Vec<u8> = (0..t.trim().len() / 2).filter_map(|i| u8::from_str_radix(t.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    b.try_into().ok()
}

/// In how many days the disk will be full if things go on like this. Only an answer when the last weeks point clearly
/// one way.
fn forecast(v: &[(i64, u64)]) -> Option<i64> {
    let v: Vec<(f64, f64)> = v.iter().filter(|x| x.0 > v.last().map(|l| l.0 - 30).unwrap_or(0)).map(|x| (x.0 as f64, x.1 as f64)).collect();
    if v.len() < 7 || v.last()?.0 - v[0].0 < 10.0 {
        return None;
    }
    let n = v.len() as f64;
    let (mx, my) = (v.iter().map(|p| p.0).sum::<f64>() / n, v.iter().map(|p| p.1).sum::<f64>() / n);
    let sxy: f64 = v.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let (sxx, syy): (f64, f64) = (v.iter().map(|p| (p.0 - mx).powi(2)).sum(), v.iter().map(|p| (p.1 - my).powi(2)).sum());
    let slope = sxy / sxx;
    let fit = if syy > 0.0 { sxy * sxy / (sxx * syy) } else { 0.0 };
    if slope > -50e6 || fit < 0.6 {
        return None;
    }
    let days = (v.last()?.1 / -slope) as i64;
    (days < 180).then_some(days)
}

/// The health log of an NVMe drive, as the NVMe specification lays it out.
fn smart(l: &[u8; 512]) -> Value {
    let n = |o: usize| l[o..o + 16].iter().rev().fold(0u128, |a, b| a << 8 | *b as u128) as u64;
    json!({ "warning": l[0] != 0, "used": l[5], "spare": l[3], "heat": u16::from_le_bytes([l[1], l[2]]) as i32 - 273, "written": n(48).saturating_mul(512_000), "read": n(32).saturating_mul(512_000), "hours": n(128), "starts": n(112), "errors": n(160), "cuts": n(144) })
}

#[cfg(target_os = "macos")]
fn cpu_ticks() -> Option<(u64, u64)> {
    crate::mac::cpu_ticks()
}
#[cfg(target_os = "macos")]
fn network() -> Option<(u64, u64)> {
    crate::mac::network()
}
#[cfg(target_os = "macos")]
fn memory() -> Value {
    let Some((apps, system, compressed, files)) = crate::mac::memory() else { return Value::Null };
    let total = crate::mac::sysctl::<u64>("hw.memsize").unwrap_or(0);
    let swap = crate::mac::sysctl::<libc::xsw_usage>("vm.swapusage").map(|s| s.xsu_used).unwrap_or(0);
    let pressure = match crate::mac::sysctl::<i32>("kern.memorystatus_vm_pressure_level") { Some(1) => "normal", Some(2) => "high", Some(4) => "critical", _ => "" };
    json!({ "total": total, "used": apps + system + compressed, "apps": apps, "system": system, "compressed": compressed, "files": files, "swap": swap, "pressure": pressure })
}
#[cfg(target_os = "macos")]
fn procs() -> Vec<(i32, i32, PathBuf, u64, u64)> {
    let v = crate::mac::processes();
    let paths: HashMap<i32, PathBuf> = v.iter().map(|p| (p.pid, p.path.clone())).collect();
    v.into_iter().map(|p| (p.pid, p.lead, if p.lead == p.pid { p.path } else { paths.get(&p.lead).cloned().unwrap_or_else(|| crate::mac::path_of(p.lead)) }, p.cpu, p.memory)).filter(|p| p.2.as_os_str().len() > 1).collect()
}
#[cfg(target_os = "macos")]
fn charge() -> Value {
    // " -InternalBattery-0 (id=…)	87%; discharging; 5:12 remaining present: true"
    let t = run("/usr/bin/pmset", &["-g", "batt"], secs(3)).map(|o| o.out).unwrap_or_default();
    let Some(l) = t.lines().find(|l| l.contains("InternalBattery")) else { return Value::Null };
    let pct = l.split('%').next().and_then(|s| s.rsplit(['\t', ' ']).next()).and_then(|s| s.parse::<u32>().ok());
    let left = l.split(';').nth(2).and_then(|s| s.split_whitespace().next()).filter(|s| s.contains(':')).map(String::from);
    json!({ "percent": pct, "charging": t.contains("AC Power"), "left": left })
}

#[cfg(not(target_os = "macos"))]
fn cpu_ticks() -> Option<(u64, u64)> {
    let t = std::fs::read_to_string("/proc/stat").ok()?;
    let n: Vec<u64> = t.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    let all = n.iter().sum::<u64>();
    Some((all - n.get(3)? - n.get(4)?, all))
}
#[cfg(not(target_os = "macos"))]
fn network() -> Option<(u64, u64)> {
    let t = std::fs::read_to_string("/proc/net/dev").ok()?;
    Some(t.lines().skip(2).filter(|l| !l.trim_start().starts_with("lo:")).filter_map(|l| l.split_once(':')).map(|(_, r)| r.split_whitespace().filter_map(|x| x.parse::<u64>().ok()).collect::<Vec<_>>()).filter(|c| c.len() > 8).fold((0, 0), |a, c| (a.0 + c[0], a.1 + c[8])))
}
#[cfg(not(target_os = "macos"))]
fn memory() -> Value {
    let t = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let g = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.split_whitespace().next()).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) * 1024;
    let (total, free) = (g("MemTotal:"), g("MemAvailable:"));
    json!({ "total": total, "used": total - free, "apps": (total - free) / 2, "system": (total - free) / 3, "compressed": (total - free) / 6, "files": g("Cached:"), "swap": 0, "pressure": "normal" })
}
#[cfg(not(target_os = "macos"))]
fn procs() -> Vec<(i32, i32, PathBuf, u64, u64)> {
    let mut v = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else { continue };
        let s = std::fs::read_to_string(e.path().join("stat")).unwrap_or_default();
        let c: Vec<&str> = s.rsplit(')').next().unwrap_or("").split_whitespace().collect();
        let Ok(path) = std::fs::read_link(e.path().join("exe")) else { continue };
        let n = |i: usize| c.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        v.push((pid, pid, path, (n(11) + n(12)) * 10_000_000, n(21) * 4096));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn predicts_only_when_it_is_clear() {
        let g = 1_000_000_000u64;
        let down: Vec<(i64, u64)> = (0..20).map(|d| (d, (100 - d as u64 * 2) * g)).collect();
        assert_eq!(forecast(&down), Some(31));
        assert_eq!(forecast(&(0..20).map(|d| (d, 100 * g)).collect::<Vec<_>>()), None);
        assert_eq!(forecast(&(0..20).map(|d| (d, if d % 2 == 0 { 100 * g } else { 60 * g })).collect::<Vec<_>>()), None);
        assert_eq!(forecast(&down[..4]), None);
    }
    #[test]
    fn names_and_what_can_be_quit() {
        assert_eq!(product_name("+-o product  <class IOService>\n    {\n      \"product-name\" = <\"MacBook Air (15-inch, M4, 2025)\">\n").as_deref(), Some("MacBook Air (15-inch, M4, 2025)"));
        assert_eq!(product_name("nothing"), None);
        assert!(can_quit(Some(Path::new("/Applications/Chat.app")), "com.talk.chat"));
        assert!(!can_quit(Some(Path::new("/System/Library/CoreServices/Dock.app")), "com.apple.dock") && !can_quit(None, ""));
    }
    #[test]
    fn reads_a_health_log() {
        let mut l = [0u8; 512];
        (l[1], l[2], l[3], l[5]) = (0x37, 0x01, 100, 3); // 311 kelvin
        l[48..50].copy_from_slice(&1000u16.to_le_bytes());
        let v = smart(&l);
        assert_eq!((v["heat"].clone(), v["used"].clone(), v["spare"].clone(), v["written"].clone()), (json!(38), json!(3), json!(100), json!(512_000_000)));
    }
}
