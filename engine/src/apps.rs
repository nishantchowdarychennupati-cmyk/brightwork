//! Installed apps, the files that belong to them, and the files of apps that are gone.

use crate::attrs::Kind;
use crate::busy::Busy;
use crate::remove::{Item, Method};
use crate::util::{file_name, lock, now, plist, pstr, run, secs, stem, DAY};
use crate::{walk, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize)]
pub struct App {
    pub path: PathBuf,
    pub name: String,
    pub bundle: String,
    pub version: String,
    pub build: String,
    pub exec: String,
    #[serde(skip)]
    pub feed: String,
    pub store: bool,
    /// Bundle identifiers of the helpers and extensions inside the app.
    #[serde(skip)]
    pub inner: Vec<String>,
}
impl App {
    pub fn vendor(&self) -> String {
        vendor(&self.bundle)
    }
}
/// `com.acme` of `com.acme.paint.helper`.
fn vendor(id: &str) -> String {
    id.to_lowercase().split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Apps from Apple that people install themselves. All others are part of macOS.
const APPLE_OK: &[&str] = &[
    "com.apple.dt.", "com.apple.FinalCut", "com.apple.motionapp", "com.apple.Compressor", "com.apple.logic", "com.apple.garageband", "com.apple.iMovie", "com.apple.iWork.", "com.apple.mainstage", "com.apple.Playgrounds",
    "com.apple.configurator", "com.apple.TestFlight", "com.apple.InstallAssistant", "com.apple.SFSymbols", "com.apple.RealityComposer", "com.apple.shazam", "com.apple.CreateML",
];

/// Why an app is never offered, if it is not.
pub fn stays(bundle: &str) -> Option<&'static str> {
    let b = bundle.to_lowercase();
    if b == "local.brightwork" {
        return Some("This is Brightwork itself. Drag it to the Trash in Finder");
    }
    (b.starts_with("com.apple.") && !APPLE_OK.iter().any(|p| b.starts_with(&p.to_lowercase()))).then_some("It belongs to macOS")
}

/// Security and management tools leave drivers and guards that only their own uninstaller removes.
const OWN_UNINSTALLER: &[(&str, &str)] = &[
    ("com.crowdstrike.", "CrowdStrike"), ("com.sentinelone.", "SentinelOne"), ("com.eset.", "ESET"), ("com.jamf", "Jamf"), ("com.paloaltonetworks.", "Palo Alto Networks"), ("com.cisco.anyconnect", "Cisco"),
    ("com.cisco.secureclient", "Cisco"), ("com.avast.", "Avast"), ("com.avg.", "AVG"), ("com.malwarebytes.", "Malwarebytes"), ("com.teamviewer.", "TeamViewer"), ("com.bitdefender.", "Bitdefender"), ("com.intego.", "Intego"),
    ("com.kaspersky.", "Kaspersky"), ("com.symantec.", "Norton"), ("com.norton.", "Norton"), ("com.trendmicro.", "Trend Micro"), ("com.sophos.", "Sophos"), ("com.mcafee.", "McAfee"), ("com.adobe.acc", "Adobe Creative Cloud"),
];

/// Apps whose files may exist nowhere else, and what they hold.
const PRECIOUS: &[(&str, &str)] = &[
    ("com.1password", "passwords"), ("com.agilebits", "passwords"), ("org.keepassxc", "passwords"), ("com.strongbox", "passwords"), ("com.markmcguill.strongbox", "passwords"), ("com.authy", "sign-in codes"), ("com.bitwarden", "passwords"),
    ("org.whispersystems.signal-desktop", "messages"), ("net.whatsapp.", "messages"), ("ru.keepcoder.telegram", "messages"), ("org.telegram", "messages"), ("com.tencent.xinwechat", "messages"),
    ("com.docker.", "containers and their data"), ("dev.orbstack.", "containers and their data"), ("com.utmapp.", "virtual machines"), ("com.parallels.", "virtual machines"), ("com.vmware.", "virtual machines"), ("org.virtualbox.", "virtual machines"),
    ("io.exodus", "a crypto wallet"), ("exodus", "a crypto wallet"), ("com.ledger", "a crypto wallet"), ("org.electrum", "a crypto wallet"), ("org.bitcoin", "a crypto wallet"),
    ("com.mojang.", "game worlds"), ("com.valvesoftware.steam", "games and saves"), ("com.culturedcode.", "your tasks"), ("com.bear-writer", "your notes"), ("net.shinyfrog.bear", "your notes"), ("md.obsidian", "your notes"),
    ("com.postgresapp.", "databases"), ("com.sequel-ace.", "saved connections"), ("com.blackmagic-design.", "projects"), ("com.obsproject.", "scenes and profiles"),
];

pub fn read_app(p: &Path) -> Option<App> {
    let info = plist(&p.join("Contents/Info.plist"))?;
    let mut name = stem(p);
    // Some makers call the bundle one thing and show another.
    let shown = pstr(&info, "CFBundleDisplayName");
    if name.len() < 3 && !shown.is_empty() {
        name = shown;
    }
    let mut inner = Vec::new();
    for dir in ["Contents/PlugIns", "Contents/XPCServices", "Contents/Library/LoginItems", "Contents/Helpers", "Contents/Extensions"] {
        for e in walk::entries(&p.join(dir)).iter().filter(|e| e.kind == Kind::Dir).take(60) {
            if let Some(i) = plist(&p.join(dir).join(&e.name).join("Contents/Info.plist")) {
                inner.push(pstr(&i, "CFBundleIdentifier").to_lowercase());
            }
        }
    }
    for dir in ["Contents/Library/LaunchServices", "Contents/Library/LaunchDaemons", "Contents/Library/LaunchAgents"] {
        inner.extend(walk::entries(&p.join(dir)).iter().map(|e| e.name.to_string_lossy().trim_end_matches(".plist").to_lowercase()));
    }
    inner.retain(|i| i.contains('.'));
    Some(App {
        path: p.into(),
        name,
        bundle: pstr(&info, "CFBundleIdentifier"),
        version: pstr(&info, "CFBundleShortVersionString"),
        build: pstr(&info, "CFBundleVersion"),
        exec: pstr(&info, "CFBundleExecutable"),
        feed: pstr(&info, "SUFeedURL"),
        store: p.join("Contents/_MASReceipt/receipt").exists(),
        inner,
    })
}

impl Engine {
    /// Every app in the Applications folders, one folder deep.
    pub fn find_apps(&self) -> Vec<App> {
        let mut out = Vec::new();
        for top in [self.ctx.sys("/Applications"), self.ctx.home("Applications")] {
            for e in walk::entries(&top) {
                let (p, n) = (top.join(&e.name), e.name.to_string_lossy().into_owned());
                if n.starts_with('.') || e.kind != Kind::Dir {
                    continue;
                }
                if n.ends_with(".app") {
                    out.extend(read_app(&p));
                    continue;
                }
                for e in walk::entries(&p).iter().filter(|e| e.kind == Kind::Dir && e.name.to_string_lossy().ends_with(".app")) {
                    out.extend(read_app(&p.join(&e.name)));
                }
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        *lock(&self.apps) = out.clone();
        out
    }

    /// The list of a moment ago, or a fresh one.
    pub fn known_apps(&self) -> Vec<App> {
        let v = lock(&self.apps).clone();
        if v.is_empty() { self.find_apps() } else { v }
    }

    pub fn list_apps(&self, tell: crate::Tell) -> Result<Value, String> {
        lock(&self.reg).reset("apps");
        tell(json!({ "label": "Finding apps" }));
        let mut apps = self.find_apps();
        apps.retain(|a| stays(&a.bundle).is_none());
        let paths: Vec<_> = apps.iter().map(|a| a.path.clone()).collect();
        let used = self.last_used(&paths);
        let casks = self.casks();
        let busy = Busy::now(&self.ctx);
        let mut reg = lock(&self.reg);
        let rows: Vec<Value> = apps
            .iter()
            .zip(used)
            .map(|(a, used)| {
                let id = reg.add(Item::new("apps", &a.path, Method::Trash).named(&a.name).owned(&a.bundle));
                let cask = casks.get(&file_name(&a.path).to_lowercase()).cloned();
                let own = OWN_UNINSTALLER.iter().find(|(p, _)| a.bundle.to_lowercase().starts_with(p)).map(|(_, n)| *n);
                json!({ "id": id, "name": a.name, "bundle": a.bundle, "version": a.version, "path": self.ctx.short(&a.path), "file": a.path, "size": Value::Null, "used": used, "from": if a.store { "App Store" } else if cask.is_some() { "Homebrew" } else { "" },
                    "cask": cask, "open": busy.app(&a.bundle), "note": arch_note(&a.path.join("Contents/MacOS").join(&a.exec)), "uninstaller": own })
            })
            .collect();
        Ok(json!(rows))
    }

    /// Measures the listed apps, the small ones first, and tells every size as soon as it is known. Xcode alone has
    /// hundreds of thousands of files, and nobody should have to wait for that to see a list of names.
    pub fn app_sizes(&self, tell: crate::Tell) -> Result<Value, String> {
        let list: Vec<(u64, PathBuf)> = lock(&self.reg).each("apps").map(|(id, i)| (id, i.path.clone())).collect();
        let slow = |p: &Path| p.join("Contents/Developer").exists();
        let (last, first): (Vec<_>, Vec<_>) = list.into_iter().partition(|(_, p)| slow(p));
        let mut out = Vec::new();
        for (id, p) in first.into_iter().chain(last) {
            let m = walk::weigh(&p);
            lock(&self.reg).set_size(id, m.alloc, m.free);
            tell(json!({ "event": "size", "id": id, "size": m.alloc }));
            out.push((id, m.alloc));
        }
        Ok(json!(out))
    }

    /// When each app was last opened, in seconds, or 0 when macOS has no record.
    pub fn last_used(&self, paths: &[PathBuf]) -> Vec<i64> {
        if self.ctx.fake || paths.is_empty() || cfg!(not(target_os = "macos")) {
            return vec![0; paths.len()];
        }
        let mut out = Vec::new();
        for part in paths.chunks(100) {
            let mut args = vec!["-raw", "-name", "kMDItemLastUsedDate", "-nullMarker", "-"];
            let p: Vec<_> = part.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            args.extend(p.iter().map(|s| s.as_str()));
            let t = run("/usr/bin/mdls", &args, secs(30)).map(|o| o.out).unwrap_or_default();
            let v: Vec<i64> = t.split('\0').map(|s| parse_date(s.trim())).collect();
            // Fewer answers than questions means one file was unknown, and then no answer can be matched to its file.
            out.extend(if v.len() >= part.len() { v[..part.len()].to_vec() } else { vec![0; part.len()] });
        }
        out
    }

    /// Homebrew's records: app file name in lower case -> cask.
    pub fn casks(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        for room in ["/opt/homebrew/Caskroom", "/usr/local/Caskroom"] {
            let room = self.ctx.sys(room);
            for c in walk::entries(&room).iter().filter(|c| c.kind == Kind::Dir && !c.name.to_string_lossy().starts_with('.')) {
                let token = c.name.to_string_lossy().into_owned();
                for v in walk::entries(&room.join(&c.name)).iter().filter(|v| v.kind == Kind::Dir) {
                    for f in walk::entries(&room.join(&c.name).join(&v.name)) {
                        let n = f.name.to_string_lossy().to_lowercase();
                        if n.ends_with(".app") {
                            m.insert(n, token.clone());
                        }
                    }
                }
            }
        }
        m
    }

    /// Everything on the disk that belongs to these apps, each with the reason why.
    pub fn leftovers(&self, ids: &[u64]) -> Result<Value, String> {
        let all = self.find_apps();
        let chosen: Vec<(u64, App)> = {
            let reg = lock(&self.reg);
            ids.iter().filter_map(|id| reg.get(*id).filter(|i| i.scope == "apps").and_then(|i| all.iter().find(|a| a.path == i.path)).map(|a| (*id, a.clone()))).collect()
        };
        if chosen.is_empty() {
            return Err("List the apps again".into());
        }
        lock(&self.reg).reset("leftovers");
        let staying: Vec<&App> = all.iter().filter(|a| !chosen.iter().any(|(_, c)| c.path == a.path)).collect();
        let casks = self.casks();
        let mut out = Vec::new();
        for (id, app) in &chosen {
            let sig = if self.ctx.fake { Signature::default() } else { signature(&app.path) };
            let mut hits = self.match_files(app, &sig, &staying);
            if let Some(token) = casks.get(&file_name(&app.path).to_lowercase()) {
                for room in ["/opt/homebrew/Caskroom", "/usr/local/Caskroom"] {
                    let p = self.ctx.sys(room).join(token);
                    if p.exists() {
                        hits.push(Hit { path: p, place: "Homebrew", kind: "record", sure: 3, why: "Homebrew's record of this app".into(), admin: false });
                    }
                }
            }
            let sizes = walk::measure(&hits.iter().map(|h| h.path.clone()).collect::<Vec<_>>(), &self.pace);
            let precious = PRECIOUS.iter().find(|(p, _)| app.bundle.to_lowercase().starts_with(p)).map(|(_, w)| *w);
            let g = self.guard();
            let mut reg = lock(&self.reg);
            let rows: Vec<Value> = hits
                .iter()
                .zip(sizes)
                .filter(|(h, _)| h.admin || g.off_limits(&h.path).is_none())
                .map(|(h, m)| {
                    let docs = h.kind == "data" && !walk::entries(&h.path.join("Data/Documents")).iter().all(|e| e.name.to_string_lossy().starts_with('.'));
                    let holds = if docs { Some("documents you made with it".to_string()) } else if h.kind == "data" { precious.map(String::from) } else { None };
                    let tick = h.sure >= 2 && holds.is_none();
                    let iid = reg.add(Item::new("leftovers", &h.path, h.method()).size(m.alloc, m.free).owned(&app.bundle));
                    json!({ "id": iid, "name": file_name(&h.path), "path": self.ctx.short(&h.path), "place": h.place, "kind": h.kind, "sure": h.sure, "why": h.why, "size": m.free, "tick": tick, "holds": holds, "admin": h.admin })
                })
                .collect();
            out.push(json!({ "id": id, "name": app.name, "file": app.path, "size": reg.get(*id).map(|i| i.free), "team": sig.team, "signer": sig.signer, "files": rows }));
        }
        Ok(json!(out))
    }

    fn match_files(&self, app: &App, sig: &Signature, staying: &[&App]) -> Vec<Hit> {
        let id = app.bundle.to_lowercase();
        // Another copy with the same identifier stays, so everything they share stays too.
        if !id.is_empty() && staying.iter().any(|a| a.bundle.to_lowercase() == id) {
            return vec![];
        }
        let others: Vec<String> = staying.iter().flat_map(|a| std::iter::once(a.bundle.to_lowercase()).chain(a.inner.iter().cloned())).filter(|b| !b.is_empty()).collect();
        let name = app.name.to_lowercase();
        let name_taken = staying.iter().any(|a| a.name.to_lowercase() == name || a.exec.to_lowercase() == name);
        let maker_stays = staying.iter().any(|a| a.vendor() == app.vendor());
        let mut out: Vec<Hit> = Vec::new();

        let by_id = |n: &str| -> Option<&'static str> {
            if !id.contains('.') {
                return None;
            }
            if n == id {
                return Some("Named after the app's identifier");
            }
            if app.inner.iter().any(|i| i == n) {
                return Some("Belongs to a helper inside the app");
            }
            let mine = |base: &str| n.strip_prefix(base).is_some_and(|r| r.starts_with('.') || r.starts_with('_')) && !others.iter().any(|o| o.len() > base.len() && (n == o || n.strip_prefix(o.as_str()).is_some_and(|r| r.starts_with('.'))));
            (mine(&id) || app.inner.iter().any(|i| mine(i))).then_some("Its name begins with the app's identifier")
        };

        for (place, dir, kind) in PLACES {
            let dir = self.ctx.lib(dir);
            for e in walk::entries(&dir) {
                let n = e.name.to_string_lossy().to_lowercase();
                if n.starts_with('.') {
                    continue;
                }
                let bare = ["plist", "savedstate", "binarycookies", "sfl3", "sfl4"].iter().find_map(|x| n.strip_suffix(&format!(".{x}"))).unwrap_or(&n);
                let mut hit = by_id(bare).map(|w| (3, w.to_string()));
                if hit.is_none() && *place == "Shared data" {
                    // `TEAM.id` or `group.id`: the app says in its signature which of these it uses.
                    if sig.groups.iter().any(|g| g.to_lowercase() == n) {
                        let shared = staying.iter().any(|a| a.vendor() == app.vendor());
                        hit = Some(if shared { (1, "The app shares this folder with another app of the same maker".into()) } else { (3, "The app declares this folder as its own".into()) });
                    } else if n.strip_prefix("group.").is_some_and(|r| by_id(r).is_some()) || n.split_once('.').is_some_and(|(t, r)| is_team(t) && by_id(r.strip_prefix("group.").unwrap_or(r)).is_some()) {
                        hit = Some((3, "Named after the app's identifier".into()));
                    }
                }
                if hit.is_none() && *place == "Background job" {
                    // A job that starts a program inside the app belongs to it, whatever the file is called.
                    if let Some(prog) = plist(&dir.join(&e.name)).and_then(|p| crate::startup::program(&p)) {
                        if Path::new(&prog).starts_with(&app.path) {
                            hit = Some((3, "It starts a program inside the app".into()));
                        }
                    }
                }
                if hit.is_none() && BY_NAME.contains(place) && name.len() > 2 && (bare == name || (!app.exec.is_empty() && bare == app.exec.to_lowercase())) {
                    hit = Some(if name_taken { (1, "Has the app's name, but another app could use it".into()) } else { (2, "Has the app's name".into()) });
                }
                if hit.is_none() && *place == "Crash reports" && !app.exec.is_empty() && n.starts_with(&format!("{}-", app.exec.to_lowercase())) {
                    hit = Some((3, "A crash report of this app".into()));
                }
                if let Some((sure, why)) = hit {
                    out.push(Hit { path: dir.join(&e.name), place, kind, sure, why, admin: false });
                } else if e.kind == Kind::Dir && *place == "Support files" && !maker_stays {
                    // `Application Support/<Maker>/<App>`
                    let m = n.replace(' ', "");
                    if m.len() > 3 && id.split('.').nth(1).is_some_and(|v| m == v || m.starts_with(v)) {
                        for s in walk::entries(&dir.join(&e.name)).iter().filter(|s| s.name.to_string_lossy().to_lowercase() == name) {
                            out.push(Hit { path: dir.join(&e.name).join(&s.name), place, kind, sure: 2, why: "Has the app's name, in its maker's folder".into(), admin: false });
                        }
                    }
                }
            }
        }
        // Hidden folders in the home folder only carry a name, so they are a guess.
        let plain = name.replace(' ', "-");
        for p in [format!(".{plain}"), format!(".config/{plain}"), format!(".local/share/{plain}"), format!(".cache/{plain}")] {
            let p = self.ctx.home(&p);
            if plain.len() > 2 && p.is_dir() {
                out.push(Hit { path: p, place: "Home folder", kind: "data", sure: 1, why: "Has the app's name. A command-line tool may use it too".into(), admin: false });
            }
        }
        if let Some(var) = self.ctx.tmp.parent() {
            for (d, end) in [("T", ""), ("C", ""), ("X", ".code_sign_clone")] {
                let p = var.join(d).join(format!("{}{end}", app.bundle));
                if !app.bundle.is_empty() && p.exists() {
                    out.push(Hit { path: p, place: "Temporary files", kind: "cache", sure: 3, why: "Named after the app's identifier".into(), admin: false });
                }
            }
        }
        // Outside the home folder. An administrator has to agree to these.
        for (place, dir, kind) in SYSTEM_PLACES {
            let dir = self.ctx.sys(dir);
            for e in walk::entries(&dir) {
                let n = e.name.to_string_lossy().to_lowercase();
                let bare = n.strip_suffix(".plist").unwrap_or(&n);
                if n.starts_with('.') || n.starts_with("com.apple.") {
                    continue;
                }
                let mut hit = by_id(bare).map(|w| (3, w.to_string()));
                if hit.is_none() && dir.file_name().is_some_and(|f| f.to_string_lossy().starts_with("Launch")) {
                    if let Some(prog) = plist(&dir.join(&e.name)).and_then(|p| crate::startup::program(&p)) {
                        if Path::new(&prog).starts_with(&app.path) {
                            hit = Some((3, "It starts a program inside the app".into()));
                        }
                    }
                }
                if hit.is_none() && *place == "Support files" && name.len() > 3 && bare == name {
                    hit = Some((if name_taken { 1 } else { 2 }, "Has the app's name".into()));
                }
                if let Some((sure, why)) = hit {
                    out.push(Hit { path: dir.join(&e.name), place, kind, sure, why, admin: true });
                }
            }
        }
        out.sort_by(|a, b| b.sure.cmp(&a.sure).then(a.path.cmp(&b.path)));
        out.dedup_by(|a, b| a.path == b.path);
        out
    }

    /// Files whose app is no longer installed. Errs on the side of leaving things alone.
    pub fn orphans(&self, tell: crate::Tell) -> Result<Value, String> {
        lock(&self.reg).reset("orphans");
        tell(json!({ "label": "Listing installed apps" }));
        let apps = self.find_apps();
        let mut makers: HashSet<String> = ["com.apple", "local.brightwork", "com.microsoft", "org.swift", "org.python", "org.cups", "io.fabric", "com.crashlytics", "com.plausiblelabs", "org.sparkle-project", "com.googlecode", "com.github"].iter().map(|s| s.to_string()).collect();
        makers.extend(apps.iter().flat_map(|a| std::iter::once(a.vendor()).chain(a.inner.iter().map(|i| vendor(i)))));
        let names: HashSet<String> = apps.iter().map(|a| a.name.to_lowercase()).collect();
        // Apps outside the Applications folders. Without an answer nothing can be called an orphan.
        if !self.ctx.fake {
            let o = run("/usr/bin/mdfind", &["kMDItemContentType == 'com.apple.application-bundle'"], secs(60))?;
            if !o.ok() {
                return Err("macOS could not list your apps, so nothing can be said about leftovers. Try again later".into());
            }
            for p in o.out.lines().filter(|l| !l.starts_with("/System/")) {
                if let Some(i) = plist(&Path::new(p).join("Contents/Info.plist")) {
                    makers.insert(vendor(&pstr(&i, "CFBundleIdentifier")));
                }
            }
        }
        for m in ["com.microsoft"] {
            // Microsoft's leftovers are only named when none of its apps is here.
            if !apps.iter().any(|a| a.vendor() == m) {
                makers.remove(m);
            }
        }
        let g = self.guard();
        let mut hits: Vec<(PathBuf, &str, String)> = Vec::new();
        for (place, dir, _) in PLACES.iter().filter(|(p, _, _)| !matches!(*p, "Shared data" | "Crash reports" | "Scripts")) {
            let dir = self.ctx.lib(dir);
            for e in walk::entries(&dir) {
                let n = e.name.to_string_lossy().into_owned();
                let l = n.to_lowercase();
                let bare = ["plist", "savedstate", "binarycookies"].iter().find_map(|x| l.strip_suffix(&format!(".{x}"))).unwrap_or(&l);
                if !looks_like_id(bare) || makers.contains(&vendor(bare)) || names.iter().any(|a| bare.ends_with(&format!(".{a}"))) {
                    continue;
                }
                let p = dir.join(&e.name);
                if g.off_limits(&p).is_some() || g.holds_off_limits(&p).is_some() || g.excluded(&p) {
                    continue;
                }
                if *place == "Background job" && plist(&p).and_then(|x| crate::startup::program(&x)).is_some_and(|x| self.exists(&x)) {
                    continue; // its program is still there, so it is in use
                }
                hits.push((p, place, bare.to_string()));
            }
        }
        tell(json!({ "label": format!("Measuring {} leftovers", hits.len()) }));
        let sizes = walk::measure(&hits.iter().map(|h| h.0.clone()).collect::<Vec<_>>(), &self.pace);
        let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
        let mut reg = lock(&self.reg);
        for ((p, place, bare), m) in hits.into_iter().zip(sizes) {
            let days = (now() - m.newest) / DAY;
            // Something that changed lately is still used by somebody, whatever the list of apps says.
            let sure = if m.denied > 0 { 1 } else if days >= 60 { 3 } else if days >= 14 { 2 } else { 1 };
            let id = reg.add(Item::new("orphans", &p, Method::Trash).size(m.alloc, m.free));
            groups.entry(vendor(&bare)).or_default().push(json!({ "id": id, "name": file_name(&p), "path": self.ctx.short(&p), "place": place, "size": m.free, "changed": m.newest, "sure": sure, "app": bare }));
        }
        let mut out: Vec<Value> = groups
            .into_iter()
            .map(|(maker, files)| {
                let name = files.iter().filter_map(|f| f["app"].as_str()).min_by_key(|s| s.len()).map(pretty_id).unwrap_or(maker);
                json!({ "name": name, "size": files.iter().filter_map(|f| f["size"].as_u64()).sum::<u64>(), "files": files })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse(g["size"].as_u64()));
        Ok(json!(out))
    }

    /// Does a program named by a background job exist? Inside a fake Mac the path is looked up there.
    pub fn exists(&self, abs: &str) -> bool {
        if self.ctx.fake { self.ctx.sys(abs).exists() || Path::new(abs).starts_with(&self.ctx.root) && Path::new(abs).exists() } else { Path::new(abs).exists() }
    }

    /// Plug-ins, services and panes that apps added.
    pub fn extensions(&self) -> Result<Value, String> {
        lock(&self.reg).reset("extensions");
        let mut hits = Vec::new();
        for (dir, kind) in [
            ("QuickLook", "Quick Look"), ("PreferencePanes", "Settings pane"), ("Internet Plug-Ins", "Browser plug-in"), ("Services", "Service"), ("Screen Savers", "Screen saver"), ("Spotlight", "Search importer"),
            ("Input Methods", "Input method"), ("Audio/Plug-Ins/Components", "Audio Unit"), ("Audio/Plug-Ins/VST", "VST"), ("Audio/Plug-Ins/VST3", "VST3"), ("ColorPickers", "Colour picker"), ("Audio/Plug-Ins/HAL", "Audio driver"),
        ] {
            for (base, admin) in [(self.ctx.lib(dir), false), (self.ctx.sys("/Library").join(dir), true)] {
                for e in walk::entries(&base) {
                    let n = e.name.to_string_lossy().into_owned();
                    let p = base.join(&e.name);
                    let info = plist(&p.join("Contents/Info.plist"));
                    let id = info.as_ref().map(|i| pstr(i, "CFBundleIdentifier")).unwrap_or_default();
                    if n.starts_with('.') || n.starts_with("com.apple.") || id.starts_with("com.apple.") || (admin && dir == "ColorPickers") {
                        continue;
                    }
                    hits.push((p, kind, admin, info.map(|i| pstr(&i, "CFBundleShortVersionString")).unwrap_or_default()));
                }
            }
        }
        let sizes = walk::measure(&hits.iter().map(|h| h.0.clone()).collect::<Vec<_>>(), &self.pace);
        let mut reg = lock(&self.reg);
        Ok(json!(hits
            .iter()
            .zip(sizes)
            .map(|((p, kind, admin, version), m)| {
                let id = reg.add(Item::new("extensions", p, if *admin { Method::Admin } else { Method::Trash }).size(m.alloc, m.free).named(stem(p)));
                json!({ "id": id, "name": stem(p), "path": self.ctx.short(p), "tag": kind, "version": version, "size": m.free, "admin": admin })
            })
            .collect::<Vec<_>>()))
    }

    /// Apps that were dragged to the Trash by hand. Those Brightwork removed itself are already cleared up after.
    pub fn trashed_apps(&self) -> Vec<App> {
        let dir = self.ctx.home(".Trash");
        // Looked up now, not remembered: an app that was installed a minute ago still needs its files.
        let here = self.find_apps();
        let own: std::collections::HashSet<PathBuf> = self.history().iter().flat_map(|r| r["items"].as_array().cloned().unwrap_or_default()).filter_map(|i| i["trash"].as_str().map(PathBuf::from)).collect();
        walk::entries(&dir)
            .iter()
            .filter(|e| e.kind == Kind::Dir && e.name.to_string_lossy().ends_with(".app"))
            .map(|e| dir.join(&e.name))
            .filter(|p| !own.contains(p))
            .filter_map(|p| read_app(&p))
            .filter(|a| !a.bundle.is_empty() && !a.bundle.starts_with("com.apple.") && !here.iter().any(|h| h.bundle == a.bundle && h.path.exists()))
            .collect()
    }
    /// What an app in the Trash left behind.
    pub fn trashed_leftovers(&self, bundle: &str) -> Result<Value, String> {
        let app = self.trashed_apps().into_iter().find(|a| a.bundle == bundle).ok_or("The app is no longer in the Trash")?;
        lock(&self.reg).reset("leftovers");
        let all = self.find_apps();
        let hits: Vec<Hit> = self.match_files(&app, &Signature::default(), &all.iter().collect::<Vec<_>>());
        let sizes = walk::measure(&hits.iter().map(|h| h.path.clone()).collect::<Vec<_>>(), &self.pace);
        let g = self.guard();
        let mut reg = lock(&self.reg);
        let files: Vec<Value> = hits
            .iter()
            .zip(sizes)
            .filter(|(h, _)| h.admin || g.off_limits(&h.path).is_none())
            .map(|(h, m)| {
                let id = reg.add(Item::new("leftovers", &h.path, h.method()).size(m.alloc, m.free));
                json!({ "id": id, "name": file_name(&h.path), "path": self.ctx.short(&h.path), "place": h.place, "kind": h.kind, "sure": h.sure, "why": h.why, "size": m.free, "tick": h.sure >= 2 && h.kind != "data", "holds": Value::Null, "admin": h.admin })
            })
            .collect();
        Ok(json!([{ "id": Value::Null, "name": app.name, "size": 0, "files": files, "gone": true }]))
    }
}

impl Hit {
    fn method(&self) -> Method {
        // macOS empties its temporary folders by itself, so what lies there does not need a place in your Trash.
        if self.admin { Method::Admin } else if self.place == "Temporary files" { Method::Clear } else { Method::Trash }
    }
}
struct Hit {
    path: PathBuf,
    place: &'static str,
    /// "settings", "cache", "data", "job", "log" or "record"
    kind: &'static str,
    /// 3 certain, 2 likely, 1 a guess
    sure: u8,
    why: String,
    admin: bool,
}

const PLACES: &[(&str, &str, &str)] = &[
    ("Support files", "Application Support", "data"), ("Caches", "Caches", "cache"), ("Settings", "Preferences", "settings"), ("Settings", "Preferences/ByHost", "settings"), ("App data", "Containers", "data"),
    ("Shared data", "Group Containers", "data"), ("Window positions", "Saved Application State", "cache"), ("Web storage", "HTTPStorages", "cache"), ("Web storage", "WebKit", "cache"), ("Logs", "Logs", "log"),
    ("Background job", "LaunchAgents", "job"), ("Scripts", "Application Scripts", "settings"), ("Settings", "SyncedPreferences", "settings"), ("Crash reports", "Logs/DiagnosticReports", "log"),
];
const BY_NAME: &[&str] = &["Support files", "Caches", "Logs"];
const SYSTEM_PLACES: &[(&str, &str, &str)] = &[
    ("Support files", "/Library/Application Support", "data"), ("Caches", "/Library/Caches", "cache"), ("Settings", "/Library/Preferences", "settings"), ("Background job", "/Library/LaunchAgents", "job"), ("System job", "/Library/LaunchDaemons", "job"),
    ("System helper", "/Library/PrivilegedHelperTools", "job"), ("Logs", "/Library/Logs", "log"),
];

/// Apple gives every maker a code of ten letters and digits.
fn is_team(s: &str) -> bool {
    s.len() == 10 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn looks_like_id(s: &str) -> bool {
    let mut p = s.split('.');
    p.next().is_some_and(|t| matches!(t, "com" | "org" | "net" | "io" | "co" | "de" | "app" | "dev" | "me" | "us" | "eu" | "fr" | "uk" | "ai" | "tv" | "ch" | "nl" | "se" | "jp" | "cn" | "ru" | "at" | "it" | "es" | "pl" | "ca" | "au" | "pro" | "xyz" | "fm" | "so" | "sh" | "im" | "cc" | "company" | "design" | "studio" | "tech" | "software"))
        && p.next().is_some_and(|v| !v.is_empty())
        && p.next().is_some()
}
/// "com.acme.paint-pro" becomes "Paint pro".
pub fn pretty_id(id: &str) -> String {
    let skip = ["mac", "macos", "osx", "app", "desktop", "client", "helper", "shipit", "beta"];
    let last = id.split('.').skip(1).filter(|p| !skip.contains(&p.to_lowercase().as_str())).last().unwrap_or(id).replace(['-', '_'], " ");
    let mut c = last.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// `2026-12-20 09:15:00 +0000`
fn parse_date(s: &str) -> i64 {
    let n: Vec<i64> = s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).take(6).filter_map(|x| x.parse().ok()).collect();
    if n.len() < 6 || n[0] < 1990 {
        return 0;
    }
    days_from_civil(n[0], n[1], n[2]) * DAY + n[3] * 3600 + n[4] * 60 + n[5]
}
/// Days since 1970 for a calendar date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Which processors a program was built for, read from its first bytes.
fn arch_note(exec: &Path) -> &'static str {
    use std::io::Read;
    let mut b = [0u8; 512];
    if std::fs::File::open(exec).and_then(|mut f| f.read(&mut b)).unwrap_or(0) < 32 {
        return "";
    }
    let be = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    let cpus: Vec<u32> = match be(0) {
        0xcafe_babe => (0..be(4).min(20) as usize).map(|i| be(8 + i * 20)).collect(),
        0xcffa_edfe | 0xcefa_edfe => vec![u32::from_le_bytes(b[4..8].try_into().unwrap())],
        _ => return "",
    };
    if cpus.contains(&0x0100_000c) {
        ""
    } else if cpus.contains(&0x0100_0007) {
        if cfg!(target_arch = "aarch64") { "Made for Intel Macs, needs Rosetta" } else { "" }
    } else {
        "Too old to run on this macOS"
    }
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Signature {
    pub team: String,
    /// Who signed it, in words. Empty when nobody did.
    pub signer: String,
    /// macOS confirmed that Apple made it. Only looked up for programs that start by themselves.
    pub apple: bool,
    /// It names a signer, but macOS did not confirm the signature.
    pub doubtful: bool,
    #[serde(skip)]
    pub groups: Vec<String>,
}
/// Does macOS confirm that a program meets a requirement? The names in a signature can be made up, this cannot.
pub fn meets(p: &Path, requirement: &str) -> bool {
    run("/usr/bin/codesign", &["--verify", "--ignore-resources", &format!("-R={requirement}"), &p.to_string_lossy()], secs(30)).is_ok_and(|o| o.ok())
}
/// The signature of a program, and whether to believe it.
pub fn checked_signature(p: &Path) -> Signature {
    let mut s = signature(p);
    s.apple = meets(p, "anchor apple");
    s.doubtful = !s.apple && !s.signer.is_empty() && !meets(p, "anchor apple generic");
    s
}
pub fn signature(p: &Path) -> Signature {
    let path = p.to_string_lossy();
    let Ok(o) = run("/usr/bin/codesign", &["-dv", "--verbose=2", "--entitlements", "-", "--xml", &path], secs(20)) else { return Signature::default() };
    parse_signature(&o.err, o.out.as_bytes())
}
fn parse_signature(text: &str, entitlements: &[u8]) -> Signature {
    let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").to_string();
    let who = field("Authority=");
    let team = field("TeamIdentifier=");
    let ent = plist::Value::from_reader_xml(entitlements).ok().and_then(|v| v.into_dictionary());
    let kinds = ["Developer ID Application: ", "Developer ID Installer: ", "Apple Development: ", "Apple Distribution: ", "Mac Developer: ", "3rd Party Mac Developer Application: "];
    let name = kinds.iter().find_map(|k| who.strip_prefix(k)).unwrap_or(&who);
    Signature {
        apple: false,
        doubtful: false,
        signer: if who == "Apple Mac OS Application Signing" { "App Store".into() } else { name.rsplit_once(" (").map(|(a, _)| a).unwrap_or(name).to_string() },
        team: if team == "not set" { String::new() } else { team },
        groups: ent.and_then(|d| d.get("com.apple.security.application-groups").and_then(|v| v.as_array().cloned())).into_iter().flatten().filter_map(|v| v.into_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_names() {
        assert_eq!(parse_date("2000-01-01 00:00:01 +0000"), 946_684_801);
        assert_eq!(parse_date("2026-12-27 12:00:00 +0000"), 1_798_372_800);
        assert_eq!(parse_date("-"), 0);
        assert_eq!(pretty_id("com.acme.paint-pro"), "Paint pro");
        assert_eq!(pretty_id("us.zoom.xos"), "Xos");
        assert!(looks_like_id("com.acme.paint") && !looks_like_id("com.acme") && !looks_like_id("Slack"));
    }
    #[test]
    fn signatures() {
        let s = parse_signature("Identifier=com.x\nAuthority=Developer ID Application: Acme, Inc. (ABCDE12345)\nAuthority=Developer ID Certification Authority\nTeamIdentifier=ABCDE12345\n",
            br#"<?xml version="1.0"?><plist version="1.0"><dict><key>com.apple.security.application-groups</key><array><string>ABCDE12345.shared</string></array></dict></plist>"#);
        assert_eq!((s.signer.as_str(), s.team.as_str(), s.groups.len(), s.apple), ("Acme, Inc.", "ABCDE12345", 1, false));
        // Whether it really is Apple's is for macOS to say, not for the name.
        assert!(!parse_signature("Authority=Software Signing\nTeamIdentifier=not set\n", b"").apple);
        assert_eq!(parse_signature("Authority=Apple Development: Jo Doe (ABCDE12345)\n", b"").signer, "Jo Doe");
        assert_eq!(parse_signature("Authority=Apple Mac OS Application Signing\nTeamIdentifier=ABCDE12345\n", b"").signer, "App Store");
    }
}
