//! Traces of what you did, browser extensions, saved Wi-Fi networks, app permissions and security settings.

use crate::attrs::Kind;
use crate::remove::{Item, Method};
use crate::util::{file_name, now, plist, pstr, run, secs, DAY};
use crate::{walk, Engine};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Name, folder in Application Support, bundle identifier.
const CHROMIUM: &[(&str, &str, &str)] = &[
    ("Chrome", "Google/Chrome", "com.google.Chrome"), ("Brave", "BraveSoftware/Brave-Browser", "com.brave.Browser"), ("Edge", "Microsoft Edge", "com.microsoft.edgemac"), ("Arc", "Arc/User Data", "company.thebrowser.Browser"),
    ("Vivaldi", "Vivaldi", "com.vivaldi.Vivaldi"), ("Opera", "com.operasoftware.Opera", "com.operasoftware.Opera"), ("Chromium", "Chromium", "org.chromium.Chromium"),
];
const FIREFOX: &[(&str, &str, &str)] = &[("Firefox", "Firefox/Profiles", "org.mozilla.firefox"), ("Zen", "zen/Profiles", "app.zen-browser.zen")];

const HISTORY: &str = "Sites you visited and files you downloaded.";
const COOKIES: &str = "Websites forget you, so you have to sign in again.";
const TABS: &str = "Tabs that were open, and recently closed ones.";

impl Engine {
    fn profiles(&self, dir: &str) -> Vec<(PathBuf, String)> {
        let base = self.ctx.lib("Application Support").join(dir);
        let mut v: Vec<(PathBuf, String)> = walk::entries(&base)
            .iter()
            .filter(|e| e.kind == Kind::Dir)
            .map(|e| e.name.to_string_lossy().into_owned())
            .filter(|n| dir.ends_with("Profiles") || n == "Default" || n.starts_with("Profile "))
            .map(|n| {
                // The name people gave the profile.
                let shown = std::fs::read(base.join(&n).join("Preferences")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["profile"]["name"].as_str().map(String::from)).unwrap_or_else(|| n.clone());
                (base.join(&n), shown)
            })
            .collect();
        v.sort();
        v
    }

    /// Bookmarks, saved passwords and extensions are never listed.
    pub fn privacy(&self) -> Result<Value, String> {
        self.reg.lock().unwrap().reset("privacy");
        let mut groups: Vec<(String, String, String, Vec<Value>)> = Vec::new();
        let add = |group: &str, owner: &str, note: &str, name: String, what: &str, p: PathBuf, also: Vec<PathBuf>, groups: &mut Vec<(String, String, String, Vec<Value>)>| {
            if p.symlink_metadata().is_err() {
                return;
            }
            let m = walk::weigh(&p);
            let mut i = Item::new("privacy", &p, Method::Clear).size(m.alloc, m.free).owned(owner).named(format!("{group}: {name}"));
            i.also = also;
            // Browsers write these files all the time, so only the file itself has to be the same one.
            i.ident = None;
            let id = self.reg.lock().unwrap().add(i);
            let row = json!({ "id": id, "name": name, "what": what, "size": m.alloc, "path": self.ctx.short(&p) });
            match groups.iter_mut().find(|g| g.0 == group) {
                Some(g) => g.3.push(row),
                None => groups.push((group.into(), owner.into(), note.into(), vec![row])),
            }
        };
        let close = "Quit it before you remove anything.";
        for (name, dir, id) in CHROMIUM {
            let ps = self.profiles(dir);
            for (p, shown) in &ps {
                let tail = if ps.len() > 1 { format!(" ({shown})") } else { String::new() };
                let f = |n: &str| p.join(n);
                add(name, id, close, format!("History{tail}"), HISTORY, f("History"), vec![f("History-journal"), f("Visited Links"), f("Top Sites"), f("Top Sites-journal"), f("Shortcuts"), f("Shortcuts-journal")], &mut groups);
                for c in ["Cookies", "Network/Cookies"] {
                    add(name, id, close, format!("Cookies{tail}"), COOKIES, f(c), vec![f(&format!("{c}-journal"))], &mut groups);
                }
                add(name, id, close, format!("Open tabs{tail}"), TABS, f("Sessions"), vec![], &mut groups);
            }
        }
        for (name, dir, id) in FIREFOX {
            let ps = self.profiles(dir);
            for (p, shown) in &ps {
                let tail = if ps.len() > 1 { format!(" ({})", shown.split_once('.').map(|x| x.1).unwrap_or(shown)) } else { String::new() };
                let f = |n: &str| p.join(n);
                add(name, id, "Quit it before you remove anything. It keeps history and bookmarks in one file, so clear history in the browser itself.", format!("Cookies{tail}"), COOKIES, f("cookies.sqlite"), vec![f("cookies.sqlite-wal"), f("cookies.sqlite-shm")], &mut groups);
                add(name, id, "", format!("Form entries{tail}"), "Words you typed into forms and searches.", f("formhistory.sqlite"), vec![], &mut groups);
                add(name, id, "", format!("Open tabs{tail}"), TABS, f("sessionstore-backups"), vec![f("sessionstore.jsonlz4")], &mut groups);
            }
        }
        let s = |n: &str| self.ctx.lib("Safari").join(n);
        add("Safari", "com.apple.Safari", close, "History".into(), HISTORY, s("History.db"), vec![s("History.db-wal"), s("History.db-shm"), s("History.db-lock")], &mut groups);
        add("Safari", "com.apple.Safari", close, "Download list".into(), "Names of downloaded files. The files stay.", s("Downloads.plist"), vec![], &mut groups);
        add("Safari", "com.apple.Safari", close, "Open tabs".into(), TABS, s("LastSession.plist"), vec![s("RecentlyClosedTabs.plist")], &mut groups);
        let recent = self.ctx.lib("Application Support/com.apple.sharedfilelist");
        for e in walk::entries(&recent) {
            let n = e.name.to_string_lossy().into_owned();
            let what = match n.strip_prefix("com.apple.LSSharedFileList.Recent").and_then(|r| r.split('.').next()) {
                Some("Documents") => "Recent documents",
                Some("Applications") => "Recent apps",
                Some("Servers") => "Recent servers",
                Some("Hosts") => "Recent computers",
                _ => continue,
            };
            add("Recent items", "", "The lists in the Apple menu. They empty after you log in again.", what.into(), "Only the list goes, never the files.", recent.join(&e.name), vec![], &mut groups);
        }
        for (n, what) in [(".zsh_history", "zsh commands"), (".bash_history", "bash commands"), (".zsh_sessions", "Terminal sessions"), (".python_history", "Python commands"), (".node_repl_history", "Node commands"), (".lesshst", "Search terms in less"), (".viminfo", "Vim history")] {
            add("Terminal", "", "Commands you typed. They may contain passwords.", what.into(), "Typed commands are no longer suggested.", self.ctx.home(n), vec![], &mut groups);
        }
        let busy = crate::busy::Busy::now(&self.ctx);
        Ok(json!(groups.into_iter().map(|(name, owner, note, items)| json!({ "name": name, "note": note, "open": !owner.is_empty() && busy.app(&owner), "bundle": owner, "items": items, "icon": self.app_path(&owner) })).collect::<Vec<_>>()))
    }

    pub fn app_path(&self, bundle: &str) -> Option<PathBuf> {
        if bundle.is_empty() {
            return None;
        }
        if bundle == "com.apple.Safari" {
            return Some("/Applications/Safari.app".into());
        }
        self.known_apps().into_iter().find(|a| a.bundle.eq_ignore_ascii_case(bundle)).map(|a| a.path)
    }

    /// Everything that runs inside your browsers.
    pub fn browser_extensions(&self) -> Result<Value, String> {
        let mut out = Vec::new();
        for (browser, dir, id) in CHROMIUM {
            for (p, profile) in self.profiles(dir) {
                for e in walk::entries(&p.join("Extensions")).iter().filter(|e| e.kind == Kind::Dir && e.name.len() == 32) {
                    let base = p.join("Extensions").join(&e.name);
                    let mut versions: Vec<_> = walk::entries(&base).into_iter().filter(|v| v.kind == Kind::Dir).collect();
                    versions.sort_by_key(|v| v.modified);
                    let Some(v) = versions.last() else { continue };
                    let root = base.join(&v.name);
                    let Some(m) = read_json(&root.join("manifest.json")) else { continue };
                    let name = message(&root, &m, "name");
                    let all: Vec<&str> = ["permissions", "host_permissions"].iter().flat_map(|k| m[k].as_array().into_iter().flatten()).chain(m["content_scripts"].as_array().into_iter().flatten().flat_map(|c| c["matches"].as_array().into_iter().flatten())).filter_map(|v| v.as_str()).collect();
                    out.push(json!({ "browser": browser, "bundle": id, "profile": profile, "name": name, "about": message(&root, &m, "description"), "version": m["version"], "all": sees_all(&all), "id": e.name.to_string_lossy(), "added": e.created }));
                }
            }
        }
        for (browser, dir, id) in FIREFOX {
            for (p, profile) in self.profiles(dir) {
                for a in read_json(&p.join("extensions.json")).and_then(|v| v["addons"].as_array().cloned()).into_iter().flatten().filter(|a| a["type"] == "extension" && a["location"] == "app-profile") {
                    let all: Vec<&str> = a["userPermissions"]["origins"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
                    out.push(json!({ "browser": browser, "bundle": id, "profile": profile, "name": a["defaultLocale"]["name"], "about": a["defaultLocale"]["description"], "version": a["version"], "all": sees_all(&all), "id": a["id"], "added": a["installDate"].as_i64().map(|d| d / 1000) }));
                }
            }
        }
        if !self.ctx.fake {
            for kind in ["com.apple.Safari.web-extension", "com.apple.Safari.extension", "com.apple.Safari.content-blocker"] {
                for l in run("/usr/bin/pluginkit", &["-mAv", "-p", kind], secs(15)).map(|o| o.out).unwrap_or_default().lines() {
                    // "+    com.acme.x(1.2)\tUUID\t2026-01-02 …\t/Applications/X.app/…/X.appex"
                    let c: Vec<&str> = l.trim_start_matches(['+', '-', '!', '=', '?', ' ']).split('\t').collect();
                    let Some(path) = c.last().filter(|p| p.starts_with('/')) else { continue };
                    let app = Path::new(path).ancestors().filter(|a| a.extension().is_some_and(|x| x == "app")).last();
                    let i = plist(&Path::new(path).join("Contents/Info.plist")).unwrap_or_default();
                    out.push(json!({ "browser": "Safari", "bundle": "com.apple.Safari", "profile": "", "name": pstr(&i, "CFBundleDisplayName"), "about": app.map(|a| format!("Comes with {}", crate::util::stem(a))), "version": pstr(&i, "CFBundleShortVersionString"),
                        "all": kind != "com.apple.Safari.content-blocker" && i.get("NSExtension").map(|n| format!("{n:?}")).unwrap_or_default().contains("All"), "id": c[0].split('(').next(), "added": 0, "off": l.trim_start().starts_with('-') }));
                }
            }
        }
        out.sort_by_key(|v| (v["all"] != true, v["browser"].as_str().unwrap_or("").to_string(), v["name"].as_str().unwrap_or("").to_lowercase()));
        Ok(json!(out))
    }

    fn wifi_port(&self) -> Option<String> {
        let t = run("/usr/sbin/networksetup", &["-listallhardwareports"], secs(10)).ok()?.out;
        let mut l = t.lines().skip_while(|l| !l.contains("Wi-Fi") && !l.contains("AirPort"));
        l.next()?;
        l.next()?.strip_prefix("Device: ").map(String::from)
    }
    pub fn wifi(&self) -> Result<Value, String> {
        if self.ctx.fake {
            return Ok(json!([]));
        }
        let port = self.wifi_port().ok_or("This Mac has no Wi-Fi")?;
        let o = run("/usr/sbin/networksetup", &["-listpreferredwirelessnetworks", &port], secs(10))?;
        if !o.ok() {
            return Err(o.reason());
        }
        Ok(json!(o.out.lines().skip(1).map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>()))
    }
    pub fn wifi_forget(&self, names: &[String]) -> Result<Value, String> {
        let port = self.wifi_port().ok_or("This Mac has no Wi-Fi")?;
        let s: String = names.iter().map(|n| format!("/usr/sbin/networksetup -removepreferredwirelessnetwork {} {}\n", crate::remove::quote(&port), crate::remove::quote(n))).collect();
        self.admin(&s)?;
        self.wifi()
    }

    /// Which app may use what. macOS shows this by permission; here it is by app.
    pub fn permissions(&self) -> Result<Value, String> {
        if self.ctx.fake {
            return Ok(json!([]));
        }
        let mut rows = String::new();
        for db in [self.ctx.lib("Application Support/com.apple.TCC/TCC.db"), self.ctx.sys("/Library/Application Support/com.apple.TCC/TCC.db")] {
            let o = run("/usr/bin/sqlite3", &["-readonly", &db.to_string_lossy(), "select service, client, client_type, last_modified from access where auth_value >= 2"], secs(10))?;
            if !o.ok() {
                return Err("Give Brightwork Full Disk Access to see this list".into());
            }
            rows += &o.out;
        }
        let list = parse_grants(&rows);
        let mut apps: Vec<(String, Vec<Value>)> = Vec::new();
        for g in list {
            let row = json!({ "service": g.0, "title": g.2, "since": g.3 });
            match apps.iter_mut().find(|a| a.0 == g.1) {
                Some(a) => a.1.push(row),
                None => apps.push((g.1, vec![row])),
            }
        }
        *self.grants.lock().unwrap() = apps.iter().flat_map(|(c, r)| r.iter().map(move |x| (x["service"].as_str().unwrap_or("").to_string(), c.clone()))).collect();
        let known = self.known_apps();
        let mut out: Vec<Value> = apps
            .into_iter()
            .map(|(client, grants)| {
                let app = known.iter().find(|a| a.bundle.eq_ignore_ascii_case(&client));
                json!({ "client": client, "name": app.map(|a| a.name.clone()).unwrap_or_else(|| if client.starts_with('/') { file_name(Path::new(&client)) } else { crate::apps::pretty_id(&client) }), "file": app.map(|a| a.path.clone()), "gone": app.is_none() && !client.starts_with('/'), "grants": grants })
            })
            .collect();
        out.sort_by_key(|a| a["name"].as_str().unwrap_or("").to_lowercase());
        Ok(json!(out))
    }
    pub fn revoke(&self, service: &str, client: &str) -> Result<(), String> {
        // Only what the last list showed can be taken back.
        if !self.grants.lock().unwrap().iter().any(|(s, c)| s == service && c == client) || client.starts_with('/') {
            return Err("Change this one in System Settings".into());
        }
        let o = run("/usr/bin/tccutil", &["reset", service, client], secs(10))?;
        if o.ok() { Ok(()) } else { Err(o.reason()) }
    }

    /// The security settings of this Mac. A question without an answer stays "unknown".
    pub fn security(&self) -> Result<Value, String> {
        const PRIV: &str = "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension";
        let ask = |cmd: &str, args: &[&str]| if self.ctx.fake { String::new() } else { run(cmd, args, secs(8)).map(|o| format!("{}{}", o.out, o.err)).unwrap_or_default() };
        let mut out = Vec::new();
        let mut add = |title: &str, answer: Option<bool>, yes: &str, no: &str, open: String| {
            out.push(json!({ "title": title, "state": match answer { Some(true) => "ok", Some(false) => "warn", None => "unknown" }, "text": match answer { Some(true) => yes, Some(false) => no, None => "macOS did not answer." }, "open": open }));
        };
        let tell = |t: &str, yes: &str, no: &str| if t.contains(yes) { Some(true) } else if t.contains(no) { Some(false) } else { None };

        let t = ask("/usr/bin/fdesetup", &["status"]);
        add("Disk encryption", tell(&t, "FileVault is On", "FileVault is Off"), "FileVault is on. Nobody can read your files without your password.", "FileVault is off. Whoever has this Mac can read your files.", format!("{PRIV}?FileVault"));
        let t = ask("/usr/libexec/ApplicationFirewall/socketfilterfw", &["--getglobalstate"]);
        add("Firewall", tell(&t, "enabled", "disabled"), "The firewall blocks connections you did not ask for.", "The firewall is off. Turn it on if you use public Wi-Fi.", "x-apple.systempreferences:com.apple.Network-Settings.extension?Firewall".into());
        let t = ask("/usr/sbin/spctl", &["--status"]);
        add("App check", tell(&t, "assessments enabled", "assessments disabled"), "Gatekeeper checks new apps before they open.", "Gatekeeper is off, so any app can open without a check.", PRIV.into());
        let t = ask("/usr/bin/csrutil", &["status"]);
        add("System protection", tell(&t, "status: enabled", "status: disabled"), "System files are protected, even from administrators.", "System Integrity Protection is off. Turn it on again in Recovery.", String::new());
        let t = ask("/usr/sbin/sysadminctl", &["-screenLock", "status"]);
        let lock = if t.contains("screenLock is off") { Some(false) } else if t.contains("screenLock delay") { Some(true) } else { None };
        add("Screen lock", lock, "Your Mac asks for the password after the screen turns off.", "Your Mac does not ask for a password after the screen turns off.", "x-apple.systempreferences:com.apple.Lock-Screen-Settings.extension".into());
        let on = |k: &str| match ask("/usr/bin/defaults", &["read", "/Library/Preferences/com.apple.SoftwareUpdate", k]).trim() { "1" => Some(true), "0" => Some(false), _ => None };
        // Not written down means macOS uses its default, which is on.
        let auto = if self.ctx.fake { None } else { Some(on("CriticalUpdateInstall").unwrap_or(true) && on("ConfigDataInstall").unwrap_or(true)) };
        add("Security updates", auto, "macOS installs security updates by itself.", "Security updates are not installed by themselves.", "x-apple.systempreferences:com.apple.Software-Update-Settings.extension".into());
        let ssh = if self.ctx.fake { None } else { Some(!run("/bin/launchctl", &["print", "system/com.openssh.sshd"], secs(8)).is_ok_and(|o| o.ok())) };
        add("Remote login", ssh, "Nobody can log in to this Mac over the network.", "Other computers can log in to this Mac over the network.", "x-apple.systempreferences:com.apple.Sharing-Settings.extension".into());
        let x = ["/private/var/protected/xprotect/XProtect.bundle", "/Library/Apple/System/Library/CoreServices/XProtect.bundle"]
            .iter()
            .filter_map(|b| {
                let d = self.ctx.sys(b).join("Contents/Resources");
                Some((plist(&d.join("XProtect.meta.plist"))?.get("Version")?.as_signed_integer()?, crate::attrs::one(&d.join("XProtect.yara")).ok()?.modified))
            })
            .max();
        out.push(match x {
            Some((v, when)) => {
                let days = (now() - when) / DAY;
                json!({ "title": "Malware rules", "state": if days > 90 { "warn" } else { "ok" }, "text": format!("Apple's rules are version {v}, from {days} days ago."), "open": "" })
            }
            None => json!({ "title": "Malware rules", "state": "unknown", "text": "macOS did not answer.", "open": "" }),
        });
        Ok(json!(out))
    }
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}
/// Extension names are often a placeholder that a language file fills in.
fn message(root: &Path, m: &Value, key: &str) -> String {
    let raw = m[key].as_str().unwrap_or("");
    let Some(k) = raw.strip_prefix("__MSG_").and_then(|r| r.strip_suffix("__")) else { return raw.to_string() };
    let lang = m["default_locale"].as_str().unwrap_or("en");
    ["en", "en_US", lang]
        .iter()
        .filter_map(|l| read_json(&root.join("_locales").join(l).join("messages.json")))
        .find_map(|v| v.as_object()?.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, v)| v["message"].as_str().map(String::from)))
        .unwrap_or_else(|| "Extension without a name".into())
}
fn sees_all(p: &[&str]) -> bool {
    p.iter().any(|x| matches!(*x, "<all_urls>" | "*://*/*" | "http://*/*" | "https://*/*"))
}

const SERVICES: &[(&str, &str)] = &[
    ("Camera", "Camera"), ("Microphone", "Microphone"), ("ScreenCapture", "Screen recording"), ("SystemPolicyAllFiles", "All files"), ("Accessibility", "Control this Mac"), ("ListenEvent", "Watch the keyboard"), ("PostEvent", "Send keystrokes"), ("AddressBook", "Contacts"),
    ("Calendar", "Calendar"), ("Reminders", "Reminders"), ("Photos", "Photos"), ("AppleEvents", "Control other apps"), ("SystemPolicyDesktopFolder", "Desktop folder"), ("SystemPolicyDocumentsFolder", "Documents folder"),
    ("SystemPolicyDownloadsFolder", "Downloads folder"), ("SystemPolicyRemovableVolumes", "External disks"), ("SystemPolicyNetworkVolumes", "Network disks"), ("SystemPolicyAppBundles", "Change other apps"), ("SystemPolicyAppData", "Data of other apps"),
    ("SpeechRecognition", "Speech recognition"), ("BluetoothAlways", "Bluetooth"), ("MediaLibrary", "Media library"), ("DeveloperTool", "Run unsigned programs"), ("FileProviderDomain", "Cloud files"),
];
fn parse_grants(t: &str) -> Vec<(String, String, &'static str, i64)> {
    let mut v: Vec<_> = t
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('|').collect();
            let s = c.first()?.strip_prefix("kTCCService")?;
            let title = SERVICES.iter().find(|x| x.0 == s)?.1;
            let client = c.get(1).filter(|x| !x.is_empty() && !x.starts_with("com.apple.") && !x.starts_with("/System/") && !x.starts_with("/usr/"))?;
            Some((s.to_string(), client.to_string(), title, c.get(3).and_then(|x| x.parse().ok()).unwrap_or(0)))
        })
        .collect();
    v.sort_by(|a, b| (&a.1, a.2).cmp(&(&b.1, b.2)));
    v.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grants() {
        let g = parse_grants("kTCCServiceCamera|us.zoom.xos|0|1700000000\nkTCCServiceCamera|com.apple.FaceTime|0|1\nkTCCServiceCamera|us.zoom.xos|0|1700000000\nkTCCServiceUnknown|a.b|0|1\n");
        assert_eq!(g, vec![("Camera".to_string(), "us.zoom.xos".to_string(), "Camera", 1_700_000_000)]);
    }
    #[test]
    fn reach() {
        assert!(sees_all(&["tabs", "<all_urls>"]) && !sees_all(&["https://*.acme.com/*"]));
    }
}
