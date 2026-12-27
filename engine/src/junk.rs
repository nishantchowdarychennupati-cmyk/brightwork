//! Finds what can be cleaned and groups it by app or purpose.

use crate::apps::{pretty_id, App};
use crate::attrs::Kind;
use crate::busy::Busy;
use crate::guard::{CACHE_NAMES, MODEL_STORES};
use crate::remove::{Item, Method};
use crate::rules::{After, Group, MODELS, NOT_AN_APP_CACHE, RULES};
use crate::util::{file_name, now, plist, run, secs, stem, DAY};
use crate::{projects, walk, Engine};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const GROUPS: &[(&str, &str, &str)] = &[
    ("apps", "App caches", "Copies apps keep so they start faster. They are made again when needed."),
    ("browsers", "Browser caches", "Copies of web pages. History, passwords and sign-ins stay."),
    ("logs", "Logs and reports", "Records apps write about themselves. Only useful when you look into a problem."),
    ("system", "macOS leftovers", "Temporary files and pictures macOS and its apps no longer need."),
    ("trash", "Trash", "What you already threw away. Emptying it is final."),
    ("installers", "Installers", "Disk images and packages. Keep any you cannot download again."),
    ("media", "Media and downloads", "Large files that come back when you ask for them."),
    ("backups", "iPhone and iPad backups", "Full copies of a device. Make sure you have a newer one first."),
    ("mail", "Opened mail attachments", "Copies Mail made when you opened an attachment. The originals stay in your mail."),
    ("models", "AI models", "Language and image models you downloaded. They can be downloaded again."),
    ("developer", "Developer files", "Safe to remove, but the next build or install takes longer."),
    ("projects", "Old projects", "Build folders of projects nobody touched for a month. Your code stays."),
    ("snapshots", "Time Machine snapshots", "Backups macOS keeps on this disk. It removes them itself when space runs low."),
];
fn group_id(g: Group) -> &'static str {
    match g {
        Group::Apps => "apps",
        Group::Browsers => "browsers",
        Group::Logs => "logs",
        Group::System => "system",
        Group::Developer => "developer",
        Group::Models => "models",
        Group::Installers => "installers",
        Group::Media => "media",
    }
}

/// One thing a scan found, before it is weighed.
struct Find {
    group: &'static str,
    /// Finds with the same key share a row.
    key: String,
    name: String,
    what: String,
    after: After,
    tick: bool,
    icon: Option<PathBuf>,
    item: Item,
    /// Known already, for things that cannot be weighed.
    size: Option<u64>,
    note: String,
    /// Entries smaller than this are not worth a line.
    min: u64,
}
impl Find {
    fn new(group: &'static str, key: impl Into<String>, name: impl Into<String>, what: &str, after: After, tick: bool, item: Item) -> Find {
        Find { group, key: key.into(), name: name.into(), what: what.into(), after, tick, icon: None, item, size: None, note: String::new(), min: 1 }
    }
}

impl Engine {
    pub fn scan_junk(&self, tell: crate::Tell) -> Result<Value, String> {
        self.pace.stop.store(false, std::sync::atomic::Ordering::Relaxed);
        self.reg.lock().unwrap().reset("junk");
        tell(json!({ "label": "Looking at installed apps", "done": 0, "total": 6 }));
        let apps = self.find_apps();
        let busy = Busy::now(&self.ctx);
        let mut f = Vec::new();
        self.by_rule(&mut f, &apps);
        tell(json!({ "label": "Looking for app caches", "done": 1, "total": 6 }));
        self.app_caches(&mut f, &apps, &busy);
        self.logs(&mut f);
        self.temporary(&mut f, &busy);
        tell(json!({ "label": "Looking for installers and backups", "done": 2, "total": 6 }));
        self.downloads_junk(&mut f);
        self.backups_and_mail(&mut f);
        self.trash_bins(&mut f);
        self.models(&mut f);
        self.with_tools(&mut f);
        tell(json!({ "label": "Looking for old projects", "done": 3, "total": 6 }));
        for p in projects::find(self) {
            let mut x = Find::new("projects", &p.project, &p.project, "", if p.name == "node_modules" || p.name == "Pods" { After::Download } else { After::Rebuild }, false, Item::new("junk", &p.path, Method::Trash).named(p.name.clone()));
            x.what = format!("Last worked on {} days ago.", (now() - p.last) / DAY);
            x.min = 1 << 20;
            f.push(x);
        }
        if self.pace.stopped() {
            return Err("Stopped".into());
        }

        let g = self.guard();
        f.retain(|x| !g.excluded(&x.item.path) && (x.item.contents || matches!(x.item.method, Method::Tool(..)) || g.off_limits(&x.item.path).is_none()));
        let mut seen = std::collections::HashSet::new();
        f.retain(|x| seen.insert((x.item.path.clone(), x.item.name.clone())));
        tell(json!({ "label": format!("Measuring {} places", f.len()), "done": 4, "total": 6 }));
        // What a tool removes has a size of its own, and its path only stands for the disk.
        let places: Vec<PathBuf> = f.iter().map(|x| if x.size.is_some() { PathBuf::new() } else { x.item.path.clone() }).collect();
        let sizes = walk::measure(&places, &self.pace);
        if self.pace.stopped() {
            return Err("Stopped".into());
        }

        // Rows, in the order they were found.
        let mut rows: BTreeMap<(usize, String), (Value, Vec<Value>)> = BTreeMap::new();
        let mut reg = self.reg.lock().unwrap();
        for (mut x, m) in f.into_iter().zip(sizes) {
            let (alloc, free) = x.size.map(|s| (s, s)).unwrap_or((m.alloc, m.free));
            if alloc < x.min && x.size.is_none() {
                continue;
            }
            (x.item.alloc, x.item.free) = (alloc, free);
            let order = GROUPS.iter().position(|(g, ..)| *g == x.group).unwrap_or(99);
            let open = !x.item.owner.is_empty() && if let Some(n) = x.item.owner.strip_prefix('~') { busy.could_own(n) } else { busy.app(&x.item.owner) };
            let shared = alloc.saturating_sub(free);
            let mut note = x.note.clone();
            if shared > 50_000_000 && shared > alloc / 5 {
                note = "Shares storage with files that stay, so it frees less than its size".into();
            }
            let v = json!({ "id": reg.add(x.item.clone()), "name": x.item.name, "path": self.ctx.short(&x.item.path), "size": free, "alloc": alloc, "changed": m.newest, "note": note, "method": x.item.method.word() });
            let row = rows.entry((order, x.key.clone())).or_insert_with(|| {
                (json!({ "key": x.key, "name": x.name, "what": x.what, "after": x.after.word(), "icon": x.icon, "open": false, "tick": x.tick }), vec![])
            });
            if open {
                row.0["open"] = json!(true);
            }
            row.1.push(v);
        }
        drop(reg);
        let mut groups: Vec<Value> = Vec::new();
        for (n, (id, title, note)) in GROUPS.iter().enumerate() {
            let mut list: Vec<Value> = rows
                .iter()
                .filter(|((o, _), _)| *o == n)
                .map(|(_, (row, items))| {
                    let mut r = row.clone();
                    let mut items = items.clone();
                    items.sort_by_key(|i| std::cmp::Reverse(i["size"].as_u64()));
                    r["size"] = json!(items.iter().filter_map(|i| i["size"].as_u64()).sum::<u64>());
                    r["changed"] = json!(items.iter().filter_map(|i| i["changed"].as_i64()).max());
                    if r["open"] == true {
                        r["tick"] = json!(false);
                    }
                    r["items"] = json!(items);
                    r
                })
                .collect();
            list.sort_by_key(|r| std::cmp::Reverse(r["size"].as_u64()));
            if !list.is_empty() {
                groups.push(json!({ "id": id, "title": title, "note": note, "size": list.iter().filter_map(|r| r["size"].as_u64()).sum::<u64>(), "rows": list }));
            }
        }
        tell(json!({ "label": "Done", "done": 6, "total": 6 }));
        let ticked: u64 = groups.iter().flat_map(|g| g["rows"].as_array().unwrap()).filter(|r| r["tick"] == true).filter_map(|r| r["size"].as_u64()).sum();
        Ok(json!({ "groups": groups, "ready": ticked, "time": now() }))
    }

    fn by_rule(&self, f: &mut Vec<Find>, apps: &[App]) {
        for r in RULES {
            for p in r.paths.iter().flat_map(|p| self.ctx.expand(p)) {
                let trash = matches!(r.id, "aerials" | "firmware");
                let mut push = |p: &Path, contents: bool| {
                    let mut i = Item::new("junk", p, if trash { Method::Trash } else { Method::Clear }).owned(r.app);
                    i.contents = contents;
                    let mut x = Find::new(group_id(r.group), r.id, r.name, r.what, r.after, r.tick, i);
                    x.icon = apps.iter().find(|a| !r.app.is_empty() && a.bundle.eq_ignore_ascii_case(r.app)).map(|a| a.path.clone());
                    x.min = 4096;
                    f.push(x);
                };
                if r.days > 0 {
                    for e in walk::entries(&p).iter().filter(|e| now() - e.modified > r.days as i64 * DAY && !e.name.to_string_lossy().starts_with("com.apple.")) {
                        push(&p.join(&e.name), false);
                    }
                } else {
                    // A container belongs to macOS: its own folders stay, only what is inside goes.
                    push(&p, p.starts_with(self.ctx.lib("Containers")));
                }
            }
        }
    }

    fn app_caches(&self, f: &mut Vec<Find>, apps: &[App], busy: &Busy) {
        let g = self.guard();
        let mut by_id: Vec<&App> = apps.iter().filter(|a| !a.bundle.is_empty()).collect();
        by_id.sort_by_key(|a| std::cmp::Reverse(a.bundle.len())); // the most specific identifier wins
        // Which app does a folder with this name belong to?
        let owner = |n: &str| -> Option<&App> {
            let l = n.to_lowercase();
            by_id
                .iter()
                .find(|a| {
                    let b = a.bundle.to_lowercase();
                    l == b || l.strip_prefix(b.as_str()).is_some_and(|r| r.starts_with('.')) || a.inner.iter().any(|i| *i == l)
                })
                .or_else(|| by_id.iter().find(|a| a.name.to_lowercase() == l || a.name.to_lowercase().replace(' ', "") == l.replace(' ', "")))
                .copied()
        };
        let mut push = |p: PathBuf, n: &str, contents: bool, known: bool| {
            let app = owner(n);
            let mut i = Item::new("junk", &p, Method::Clear);
            i.contents = contents;
            i.owner = app.map(|a| a.bundle.clone()).unwrap_or(format!("~{n}"));
            let id = n.contains('.') && !n.contains(' ');
            let name = app.map(|a| a.name.clone()).unwrap_or_else(|| if id { pretty_id(n) } else { n.to_string() });
            // A folder that only has a plain name may belong to a tool nobody here knows, so it is not ticked.
            let tick = (app.is_some() || id || known) && !["password", "auth", "keychain", "login", "vpn", "wallet"].iter().any(|w| n.to_lowercase().contains(w));
            let mut x = Find::new("apps", app.map(|a| a.bundle.clone()).unwrap_or_else(|| n.to_lowercase()), name, "Pictures, pages and other copies this app can make again.", After::Itself, tick, i);
            x.icon = app.map(|a| a.path.clone());
            x.min = 100_000;
            if app.is_none() && id {
                x.what = "Copies made by an app or tool that Brightwork does not know by name.".into();
            }
            f.push(x);
        };

        let caches = self.ctx.lib("Caches");
        for e in walk::entries(&caches) {
            let n = e.name.to_string_lossy().into_owned();
            let p = caches.join(&e.name);
            if n.starts_with('.') || n.starts_with("com.apple.") || NOT_AN_APP_CACHE.iter().any(|x| x.eq_ignore_ascii_case(&n)) || MODEL_STORES.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                continue;
            }
            if e.kind != Kind::Dir || g.off_limits(&p).is_some() || g.holds_off_limits(&p).is_some() {
                continue;
            }
            push(p, &n, false, false);
        }
        // Apps from the App Store keep theirs inside their container.
        let boxes = self.ctx.lib("Containers");
        for e in walk::entries(&boxes) {
            let n = e.name.to_string_lossy().into_owned();
            if n.starts_with("com.apple.") || n == "com.microsoft.teams2" || e.kind != Kind::Dir {
                continue;
            }
            // Some containers are named with a number, and a file inside says whose they are.
            let id = if looks_like_uuid(&n) {
                plist(&boxes.join(&e.name).join(".com.apple.containermanagerd.metadata.plist")).map(|d| crate::util::pstr(&d, "MCMMetadataIdentifier")).filter(|s| !s.is_empty() && !s.starts_with("com.apple."))
            } else {
                Some(n)
            };
            let Some(id) = id else { continue };
            let p = boxes.join(&e.name).join("Data/Library/Caches");
            if p.is_dir() {
                push(p, &id, true, false);
            }
        }
        // Apps built on Chromium (Slack, Discord, VS Code, Claude and many more) keep theirs in Application Support.
        let support = self.ctx.lib("Application Support");
        for e in walk::entries(&support) {
            let n = e.name.to_string_lossy().into_owned();
            if e.kind != Kind::Dir || n.starts_with('.') || n.starts_with("com.apple.") || matches!(n.as_str(), "Google" | "BraveSoftware" | "Microsoft Edge" | "Vivaldi" | "Chromium" | "Arc" | "Firefox" | "zen" | "Brightwork" | "CloudDocs") {
                continue;
            }
            let dir = support.join(&e.name);
            for (base, _) in std::iter::once((dir.clone(), ())).chain(self.ctx.expand(&format!("~/Library/Application Support/{}/Partitions/*", n.replace('*', "?"))).into_iter().map(|p| (p, ()))) {
                let inside: Vec<String> = walk::entries(&base).iter().filter(|e| e.kind == Kind::Dir).map(|e| e.name.to_string_lossy().into_owned()).collect();
                // Only this layout is known to be filled again by itself. A lone "Cache" folder could be anything.
                if !inside.iter().any(|x| x == "GPUCache" || x == "Code Cache" || x == "DawnGraphiteCache") {
                    continue;
                }
                for c in inside.iter().filter(|c| ["Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache", "ShaderCache", "CachedData", "CachedExtensionVSIXs", "CachedProfilesData", "logs"].contains(&c.as_str())) {
                    debug_assert!(CACHE_NAMES.contains(&c.as_str()));
                    push(base.join(c), &n, false, true);
                }
                for c in ["Service Worker/CacheStorage", "Service Worker/ScriptCache"] {
                    if base.join(c).is_dir() {
                        push(base.join(c), &n, false, true);
                    }
                }
            }
        }
        let _ = busy;
        // The shared folder of command-line tools. Tools nobody here knows are shown, not ticked.
        let xdg = self.ctx.home(".cache");
        for e in walk::entries(&xdg) {
            let n = e.name.to_string_lossy().into_owned();
            let p = xdg.join(&e.name);
            if n.starts_with('.') || e.kind != Kind::Dir || matches!(n.as_str(), "uv" | "puppeteer") || MODEL_STORES.contains(&n.as_str()) || g.off_limits(&p).is_some() || g.holds_off_limits(&p).is_some() {
                continue;
            }
            let mut x = Find::new("developer", "tools", "Other command-line tools", "Folders that tools on this Mac use to work faster.", After::Download, false, Item::new("junk", &p, Method::Clear).named(n));
            x.min = 1 << 20;
            f.push(x);
        }
    }

    fn logs(&self, f: &mut Vec<Find>) {
        let dir = self.ctx.lib("Logs");
        for e in walk::entries(&dir) {
            let n = e.name.to_string_lossy().into_owned();
            let p = dir.join(&e.name);
            if n.starts_with('.') {
                continue;
            }
            if n == "DiagnosticReports" || n == "CrashReporter" {
                let mut i = Item::new("junk", &p, Method::Clear).named("Crash reports");
                i.contents = true;
                f.push(Find::new("logs", "crashes", "Crash reports", "What macOS wrote down when an app stopped working. A developer may ask you for a recent one.", After::Never, true, i));
            } else {
                let mut x = Find::new("logs", "logs", "App logs", "What apps wrote down about their work.", After::Itself, true, Item::new("junk", &p, Method::Clear));
                x.min = 4096;
                f.push(x);
            }
        }
    }

    fn temporary(&self, f: &mut Vec<Find>, busy: &Busy) {
        let Some(var) = self.ctx.tmp.parent() else { return };
        for (d, days) in [("T", 7), ("C", 30)] {
            let dir = var.join(d);
            for e in walk::entries(&dir) {
                let n = e.name.to_string_lossy().into_owned();
                let p = dir.join(&e.name);
                let keep = n.starts_with("com.apple.") || n.starts_with('.') || n.ends_with(".Sandbox") || matches!(n.as_str(), "TemporaryItems" | "ShortcutsSandboxCache" | "CleanupAtStartup" | "clang") || [".db", ".sqlite", ".plist"].iter().any(|x| n.ends_with(x));
                if keep || now() - e.modified < days * DAY || busy.inside(&p) || busy.could_own(&n) {
                    continue;
                }
                let mut x = Find::new("system", "temporary", "Old temporary files", "Scratch files nobody has touched for a week or longer.", After::Itself, true, Item::new("junk", &p, Method::Clear));
                x.min = 4096;
                f.push(x);
            }
        }
        for e in walk::entries(&var.join("X")) {
            let n = e.name.to_string_lossy().into_owned();
            if let Some(id) = n.strip_suffix(".code_sign_clone") {
                f.push(Find::new("system", "clones", "Copies browsers left of themselves", "Chrome and similar browsers copy themselves while they run and sometimes forget to clean up.", After::Itself, true, Item::new("junk", &var.join("X").join(&e.name), Method::Clear).owned(id)));
            }
        }
    }

    fn downloads_junk(&self, f: &mut Vec<Find>) {
        for d in ["Downloads", "Desktop"] {
            let dir = self.ctx.home(d);
            for e in walk::entries(&dir) {
                let n = e.name.to_string_lossy().to_lowercase();
                let p = dir.join(&e.name);
                let ends = |l: &[&str]| l.iter().any(|x| n.ends_with(x));
                if ends(&[".crdownload", ".download", ".part", ".partial", ".opdownload"]) && now() - e.modified > DAY {
                    f.push(Find::new("system", "partial", "Unfinished downloads", "Downloads that stopped half way, more than a day ago.", After::Never, true, Item::new("junk", &p, Method::Trash)));
                } else if e.kind == Kind::File && ends(&[".dmg", ".pkg", ".mpkg", ".xip", ".iso"]) {
                    let mut x = Find::new("installers", file_name(&p), file_name(&p), "An installer in your Downloads folder.", After::Never, false, Item::new("junk", &p, Method::Trash));
                    if d == "Desktop" {
                        x.what = "An installer on your desktop.".into();
                    }
                    f.push(x);
                }
            }
        }
        for p in walk::entries(&self.ctx.sys("/Applications")).iter().filter(|e| e.name.to_string_lossy().starts_with("Install macOS")).map(|e| self.ctx.sys("/Applications").join(&e.name)) {
            let mut x = Find::new("installers", file_name(&p), stem(&p), "A complete macOS installer, 12 GB or more. Only needed to make a bootable disk.", After::Download, false, Item::new("junk", &p, Method::Trash).owned("com.apple.InstallAssistant"));
            x.icon = Some(p.clone());
            f.push(x);
        }
    }

    fn backups_and_mail(&self, f: &mut Vec<Find>) {
        let dir = self.ctx.lib("Application Support/MobileSync/Backup");
        for e in walk::entries(&dir).iter().filter(|e| e.kind == Kind::Dir) {
            let p = dir.join(&e.name);
            let info = plist(&p.join("Info.plist")).unwrap_or_default();
            let name = info.get("Device Name").and_then(|v| v.as_string()).unwrap_or("A device").to_string();
            let when = info.get("Last Backup Date").and_then(|v| v.as_date()).map(|d| std::time::SystemTime::from(d).duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)).unwrap_or(e.modified);
            let mut x = Find::new("backups", file_name(&p), &name, "", After::Never, false, Item::new("junk", &p, Method::Trash).named(format!("Backup of {name}")));
            x.what = format!("{}, backed up {} days ago.", info.get("Product Name").and_then(|v| v.as_string()).unwrap_or("Device"), (now() - when) / DAY);
            f.push(x);
        }
        for p in self.ctx.expand("~/Library/Containers/com.apple.mail/Data/Library/Mail Downloads/*") {
            f.push(Find::new("mail", "mail", "Attachments", "Files you opened from Mail.", After::Download, false, Item::new("junk", &p, Method::Trash)));
        }
    }

    fn trash_bins(&self, f: &mut Vec<Find>) {
        let mut bins = vec![(self.ctx.home(".Trash"), "Your Trash".to_string())];
        for v in walk::entries(&self.ctx.sys("/Volumes")).iter().filter(|v| v.kind == Kind::Dir) {
            let n = v.name.to_string_lossy().into_owned();
            bins.push((self.ctx.sys("/Volumes").join(&v.name).join(".Trashes").join(self.ctx.uid.to_string()), format!("Trash of {n}")));
        }
        for (dir, name) in bins {
            for e in walk::entries(&dir).iter().filter(|e| e.name != ".DS_Store") {
                let mut x = Find::new("trash", &name, &name, "What you already threw away.", After::Never, false, Item::new("junk", &dir.join(&e.name), Method::Clear));
                x.min = 0;
                f.push(x);
            }
        }
    }

    fn models(&self, f: &mut Vec<Find>) {
        for (tool, pattern) in MODELS {
            for p in self.ctx.expand(pattern) {
                let name = file_name(&p).trim_start_matches("models--").trim_start_matches("datasets--").replace("--", "/");
                let mut x = Find::new("models", self.ctx.short(&p), &name, "", After::Download, false, Item::new("junk", &p, Method::Trash).named(name.clone()));
                x.what = format!("{tool}.");
                x.min = 10 << 20;
                f.push(x);
            }
        }
        // Ollama splits a model into parts that several models can share. Only the parts nobody else uses go with it.
        let root = self.ctx.home(".ollama/models");
        let mut users: HashMap<String, u32> = HashMap::new();
        let mut found = Vec::new();
        for p in self.ctx.expand("~/.ollama/models/manifests/*/*/*/*") {
            let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            let parts: Vec<(String, u64)> = v["layers"].as_array().into_iter().flatten().chain(std::iter::once(&v["config"])).filter_map(|l| Some((l["digest"].as_str()?.replace(':', "-"), l["size"].as_u64()?))).collect();
            for (d, _) in &parts {
                *users.entry(d.clone()).or_default() += 1;
            }
            found.push((p, parts));
        }
        for (p, parts) in found {
            let name = format!("{}:{}", p.parent().map(file_name).unwrap_or_default(), file_name(&p));
            let own: Vec<_> = parts.iter().filter(|(d, _)| users[d] == 1 && d.starts_with("sha256-") && d[7..].bytes().all(|b| b.is_ascii_hexdigit())).collect();
            let mut i = Item::new("junk", &p, Method::Trash).named(name.clone()).owned("com.electron.ollama");
            i.also = own.iter().map(|(d, _)| root.join("blobs").join(d)).collect();
            let mut x = Find::new("models", self.ctx.short(&p), name, "Ollama.", After::Download, false, i);
            x.size = Some(own.iter().map(|(_, s)| s).sum());
            f.push(x);
        }
    }

    /// Things only a tool can list and remove.
    fn with_tools(&self, f: &mut Vec<Find>) {
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            return;
        }
        if let Ok(o) = run("/usr/bin/tmutil", &["listlocalsnapshots", "/"], secs(15)) {
            for l in o.out.lines() {
                // Snapshots of macOS updates have another name and are never offered.
                if let Some(d) = l.trim().strip_prefix("com.apple.TimeMachine.").and_then(|r| r.strip_suffix(".local")) {
                    let i = Item::new("junk", Path::new("/"), Method::Tool("/usr/bin/tmutil".into(), vec!["deletelocalsnapshots".into(), d.into()])).named(format!("Snapshot of {}", d.replacen('-', "/", 2).replace('-', " ")));
                    let mut x = Find::new("snapshots", "snapshots", "Local snapshots", "Older versions of your files that Time Machine keeps between backups. macOS does not say how large each one is.", After::Never, false, i);
                    x.size = Some(0);
                    f.push(x);
                }
            }
        }
        // `xcrun` offers to install Apple's developer tools when they are missing, so ask first whether they are here.
        if run("/usr/bin/xcode-select", &["-p"], secs(5)).is_ok_and(|o| o.ok() && o.out.contains(".app/")) {
            if let Ok(o) = run("/usr/bin/xcrun", &["simctl", "list", "devices", "unavailable", "-j"], secs(30)) {
                let v: Value = serde_json::from_str(&o.out).unwrap_or_default();
                let devices: Vec<&Value> = v["devices"].as_object().into_iter().flat_map(|m| m.values()).filter_map(|a| a.as_array()).flatten().collect();
                if !devices.is_empty() {
                    let paths: Vec<PathBuf> = devices.iter().filter_map(|d| d["udid"].as_str()).map(|u| self.ctx.lib("Developer/CoreSimulator/Devices").join(u)).collect();
                    let size: u64 = walk::measure(&paths, &self.pace).iter().map(|m| m.free).sum();
                    let i = Item::new("junk", &self.ctx.lib("Developer/CoreSimulator/Devices"), Method::Tool("/usr/bin/xcrun".into(), vec!["simctl".into(), "delete".into(), "unavailable".into()])).named(format!("{} simulators", devices.len()));
                    let mut x = Find::new("developer", "simulators", "Simulators nothing can start", "iPhone and iPad simulators whose system version was removed. Apps and data inside them go too.", After::Never, false, i);
                    x.size = Some(size);
                    f.push(x);
                }
            }
        }
        // Debug files for every iPhone system version Xcode ever met. The newest of each kind stays.
        for dir in self.ctx.expand("~/Library/Developer/Xcode/* DeviceSupport") {
            let mut v: Vec<_> = walk::entries(&dir).into_iter().filter(|e| e.kind == Kind::Dir).collect();
            v.sort_by_key(|e| std::cmp::Reverse(e.modified));
            for e in v.iter().skip(1) {
                f.push(Find::new("developer", "device-support", "Old device support files", "Debug files for iPhone and iPad versions you no longer use. The newest stays.", After::Download, false, Item::new("junk", &dir.join(&e.name), Method::Clear)));
            }
        }
        for docker in ["/usr/local/bin/docker", "/opt/homebrew/bin/docker"] {
            if !Path::new(docker).exists() {
                continue;
            }
            let Ok(o) = run(docker, &["system", "df", "--format", "{{.Type}}\t{{.Reclaimable}}"], secs(10)) else { break };
            for (kind, name, args) in [("Build Cache", "Docker build cache", &["builder", "prune", "-f"][..]), ("Images", "Docker images without a name", &["image", "prune", "-f"][..])] {
                if let Some(size) = o.out.lines().find_map(|l| l.strip_prefix(kind)).map(parse_size).filter(|s| *s > 1 << 20) {
                    let i = Item::new("junk", Path::new("/"), Method::Tool(docker.into(), args.iter().map(|s| s.to_string()).collect())).named(name);
                    let mut x = Find::new("developer", name, name, "Layers Docker made while building images. Containers, volumes and named images stay.", After::Rebuild, false, i);
                    x.size = Some(size);
                    f.push(x);
                }
            }
            break;
        }
    }
}

fn looks_like_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}
/// "1.5GB (40%)" in bytes.
fn parse_size(s: &str) -> u64 {
    let s = s.trim();
    let n = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let unit = match s[n..].chars().next() {
        Some('k' | 'K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        Some('T') => 1e12,
        _ => 1.0,
    };
    (s[..n].parse::<f64>().unwrap_or(0.0) * unit) as u64
}

/// Picks what to clean when a certain amount of space is needed, starting with what nobody would miss.
///
/// First what an app fills again by itself, then what was not used for a long time and can be fetched or built again,
/// then what was used lately. Things that cannot come back are never picked, only suggested.
pub fn make_room(scan: &Value, goal: u64) -> Value {
    struct C<'a> {
        row: &'a Value,
        size: u64,
        regret: u32,
    }
    let (mut can, mut ask) = (Vec::new(), Vec::new());
    for g in scan["groups"].as_array().into_iter().flatten() {
        for r in g["rows"].as_array().into_iter().flatten() {
            let size = r["size"].as_u64().unwrap_or(0);
            if r["open"] == true || size == 0 {
                continue;
            }
            let idle = (now() - r["changed"].as_i64().unwrap_or_else(now)) / DAY;
            let regret = match r["after"].as_str().unwrap_or("") {
                "itself" if r["tick"] == true => Some(0),
                "itself" => Some(3),
                "download" | "rebuild" if g["id"] != "models" && g["id"] != "media" => Some(if idle >= 60 { 2 } else if idle >= 14 { 4 } else { 6 } + (r["after"] == "rebuild") as u32),
                "never" if r["tick"] == true => Some(1),
                _ => None,
            };
            match regret {
                Some(regret) => can.push(C { row: r, size, regret }),
                None => ask.push(C { row: r, size, regret: 9 }),
            }
        }
    }
    can.sort_by(|a, b| a.regret.cmp(&b.regret).then(b.size.cmp(&a.size)));
    let reach: u64 = can.iter().map(|c| c.size).sum();
    let (mut picked, mut total) = (Vec::new(), 0);
    for c in can {
        if total >= goal {
            break;
        }
        total += c.size;
        picked.push(c);
    }
    // A large last pick can make earlier ones unnecessary. Give back what would be missed most.
    let mut n = picked.len();
    while n > 0 {
        n -= 1;
        if picked[n].regret >= 2 && total - picked[n].size >= goal {
            total -= picked.remove(n).size;
        }
    }
    ask.sort_by_key(|c| std::cmp::Reverse(c.size));
    let brief = |c: &C| json!({ "key": c.row["key"], "name": c.row["name"], "what": c.row["what"], "after": c.row["after"], "size": c.size, "ids": c.row["items"].as_array().into_iter().flatten().map(|i| i["id"].clone()).collect::<Vec<_>>() });
    json!({ "goal": goal, "total": total, "enough": total >= goal, "reach": reach, "picked": picked.iter().map(brief).collect::<Vec<_>>(),
        "ask": if total >= goal { vec![] } else { ask.iter().filter(|c| c.size > 100_000_000).take(6).map(brief).collect::<Vec<_>>() } })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(parse_size("\t1.5GB (40%)"), 1_500_000_000);
        assert_eq!(parse_size("0B"), 0);
        assert!(looks_like_uuid("0B8C4A6E-1111-2222-3333-444455556666") && !looks_like_uuid("com.acme"));
    }
    #[test]
    fn room() {
        let old = now() - 90 * DAY;
        let row = |k: &str, after: &str, size: u64, tick: bool, changed: i64| json!({ "key": k, "name": k, "after": after, "size": size, "tick": tick, "changed": changed, "open": false, "items": [{ "id": 1 }] });
        let s = json!({ "groups": [{ "id": "apps", "rows": [row("a", "itself", 10, true, now()), row("b", "itself", 5, true, now())] },
            { "id": "developer", "rows": [row("old", "download", 30, false, old), row("new", "download", 100, false, now())] }, { "id": "trash", "rows": [row("t", "never", 200_000_000, false, old)] }] });
        let keys = |v: &Value| v["picked"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(keys(&make_room(&s, 12)), ["a", "b"]);
        assert_eq!(keys(&make_room(&s, 40)), ["a", "b", "old"]);
        // The big recent one makes the old one unnecessary.
        assert_eq!(keys(&make_room(&s, 110)), ["a", "b", "new"]);
        let short = make_room(&s, 1000);
        assert_eq!((short["enough"].clone(), short["total"].clone(), short["ask"][0]["key"].clone()), (json!(false), json!(145), json!("t")));
    }
}
