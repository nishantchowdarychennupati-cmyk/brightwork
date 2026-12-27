//! Newer versions of your apps. Asks the App Store, each maker's own update address, and Homebrew's public catalogue.

use crate::apps::App;
use crate::files::parallel;
use crate::util::{lock, newer, now, run, secs};
use crate::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;

const CATALOGUE: &str = "https://formulae.brew.sh/api/cask.json";

/// macOS's own downloader. It uses the system's certificates and proxy settings, and sends no name of this app.
fn fetch(url: &str, limit: &str) -> Result<String, String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_control() || c == ' ') {
        return Err("Not a safe address".into());
    }
    let o = run("/usr/bin/curl", &["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-time", limit, "--max-filesize", "60000000", "-A", "Mozilla/5.0 (Macintosh)", "--", url], secs(100))?;
    if o.ok() { Ok(o.out) } else { Err("No answer".into()) }
}

/// The newest ordinary release in a Sparkle feed, the format most Mac apps outside the App Store use.
/// Returns (build number, version, address of the release notes).
fn sparkle(xml: &str, macos: &str) -> Option<(String, String, String)> {
    let tag = |s: &str, k: &str| -> String {
        let el = format!("<sparkle:{k}");
        if let Some(i) = s.find(&el) {
            let r = &s[i..];
            if let (Some(a), Some(b)) = (r.find('>'), r.find("</")) {
                if a < b {
                    return r[a + 1..b].trim().trim_start_matches("<![CDATA[").trim_end_matches("]]>").trim().to_string();
                }
            }
        }
        let at = format!("sparkle:{k}=\"");
        s.find(&at).and_then(|i| s[i + at.len()..].split('"').next()).unwrap_or("").trim().to_string()
    };
    let mut best: Option<(String, String, String)> = None;
    for item in xml.split("<item").skip(1).map(|s| s.split("</item>").next().unwrap_or(s)) {
        // Test versions have a channel. Versions for a newer macOS do not run here.
        if !tag(item, "channel").is_empty() || (!macos.is_empty() && newer(&tag(item, "minimumSystemVersion"), macos)) {
            continue;
        }
        let (build, short) = (tag(item, "version"), tag(item, "shortVersionString"));
        let key = |b: &(String, String, String)| if b.0.is_empty() { b.1.clone() } else { b.0.clone() };
        let this = (build, short, Some(tag(item, "releaseNotesLink")).filter(|l| l.starts_with("https://")).unwrap_or_default());
        if key(&this).is_empty() || best.as_ref().is_some_and(|b| !newer(&key(&this), &key(b))) {
            continue;
        }
        best = Some(this);
    }
    best
}

/// Top-level `key: value` lines of a small YAML file.
fn yaml(t: &str) -> HashMap<String, String> {
    t.lines().filter(|l| !l.starts_with([' ', '-', '#', '\t'])).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().into(), v.trim().trim_matches(['\'', '"']).into())).collect()
}
/// Where an app built with electron-updater looks for a new version.
fn electron(y: &HashMap<String, String>) -> Option<String> {
    let g = |k: &str| y.get(k).filter(|v| !v.is_empty() && !v.contains([' ', '\\', '?', '#']));
    let channel = g("channel").filter(|c| !c.contains('/')).cloned().unwrap_or("latest".into());
    match g("provider")?.as_str() {
        "github" => Some(format!("https://github.com/{}/{}/releases/latest/download/{channel}-mac.yml", g("owner")?, g("repo")?)),
        "generic" => Some(format!("{}/{channel}-mac.yml", g("url")?.trim_end_matches('/'))),
        _ => None,
    }
}

struct Cask {
    version: String,
    /// Its website.
    home: String,
    /// Everything it installs and leaves behind, as text. Bundle identifiers appear in it.
    text: String,
}
/// App file name in lower case -> what Homebrew's catalogue says about it.
type Catalogue = HashMap<String, Vec<Cask>>;
fn catalogue(json_text: &str) -> Catalogue {
    let v: Vec<Value> = serde_json::from_str(json_text).unwrap_or_default();
    let mut m = Catalogue::new();
    for c in v {
        let (Some(token), Some(version)) = (c["token"].as_str(), c["version"].as_str()) else { continue };
        if version == "latest" || c["deprecated"] == true || c["disabled"] == true || token.contains('@') {
            continue;
        }
        let hay = c["artifacts"].to_string();
        for a in c["artifacts"].as_array().into_iter().flatten().filter_map(|a| a["app"].as_array()).flatten().filter_map(|a| a.as_str()) {
            m.entry(a.rsplit('/').next().unwrap_or(a).to_lowercase()).or_default().push(Cask {
                version: version.split(',').next().unwrap_or(version).into(),
                home: c["homepage"].as_str().filter(|h| h.starts_with("https://")).unwrap_or("").into(),
                text: hay.clone(),
            });
        }
    }
    m
}
fn in_catalogue<'a>(m: &'a Catalogue, a: &App) -> Option<&'a Cask> {
    let v = m.get(&format!("{}.app", crate::util::stem(&a.path)).to_lowercase())?;
    // Two different apps can have one name. Then only the identifier decides.
    if v.len() == 1 { v.first() } else { v.iter().find(|c| !a.bundle.is_empty() && c.text.contains(&a.bundle)) }
}

impl Engine {
    fn brew(&self) -> Option<&'static str> {
        ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].into_iter().find(|b| !self.ctx.fake && std::path::Path::new(b).exists())
    }

    pub fn updates(&self, tell: crate::Tell) -> Result<Value, String> {
        let apps: Vec<App> = self.find_apps().into_iter().filter(|a| !a.bundle.starts_with("com.apple.") && a.bundle != "local.brightwork" && !a.version.is_empty()).collect();
        let macos = macos_version();
        tell(json!({ "label": "Loading Homebrew's list of apps" }));
        let file = self.ctx.data().join("casks.json");
        let fresh = file.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|e| e < secs(6 * 3600));
        let text = if fresh { std::fs::read_to_string(&file).unwrap_or_default() } else {
            match if self.ctx.fake { Err(String::new()) } else { fetch(CATALOGUE, "60") } {
                Ok(t) => {
                    let _ = std::fs::create_dir_all(self.ctx.data());
                    let _ = std::fs::write(&file, &t);
                    t
                }
                Err(_) => std::fs::read_to_string(&file).unwrap_or_default(),
            }
        };
        let list = catalogue(&text);
        let casks = self.casks();
        let region = if self.ctx.fake { "us".into() } else { run("/usr/bin/defaults", &["read", "-g", "AppleLocale"], secs(5)).ok().and_then(|o| o.out.trim().split('@').next().and_then(|l| l.split_once('_')).map(|x| x.1.to_lowercase())).filter(|r| r.len() == 2).unwrap_or("us".into()) };

        // None: nobody could say. Some(None): up to date.
        let answers = parallel(apps.len(), 8, |i| -> Option<Option<Value>> {
            let a = &apps[i];
            tell(json!({ "label": a.name, "done": i, "total": apps.len() }));
            let base = |kind: &str, to: &str, notes: &str| json!({ "name": a.name, "bundle": a.bundle, "file": a.path, "from": a.version, "to": to, "kind": kind, "notes": notes });
            let site = || in_catalogue(&list, a).map(|c| {
                newer(&c.version, &a.version).then(|| {
                    let mut u = base("site", &c.version, "");
                    u["home"] = json!(c.home);
                    u
                })
            });
            if self.ctx.fake {
                return site();
            }
            if a.store {
                for r in [region.as_str(), "us"] {
                    let t = fetch(&format!("https://itunes.apple.com/lookup?entity=macSoftware&country={r}&bundleId={}", a.bundle), "15").ok()?;
                    let v: Value = serde_json::from_str(&t).ok()?;
                    if let Some(x) = v["results"].get(0) {
                        let to = x["version"].as_str()?;
                        return Some(newer(to, &a.version).then(|| {
                            let mut u = base("store", to, "");
                            u["key"] = json!(x["trackId"].as_u64().unwrap_or(0).to_string());
                            u
                        }));
                    }
                }
                return None;
            }
            let cask = casks.get(&format!("{}.app", crate::util::stem(&a.path)).to_lowercase());
            if let (Some(token), Some(c)) = (cask, in_catalogue(&list, a)) {
                return Some(newer(&c.version, &a.version).then(|| {
                    let mut u = base("brew", &c.version, "");
                    u["key"] = json!(token);
                    u
                }));
            }
            if a.feed.starts_with("https://") {
                if let Some((build, short, notes)) = fetch(&a.feed, "15").ok().and_then(|t| sparkle(&t, &macos)) {
                    let is = if !build.is_empty() && !a.build.is_empty() { newer(&build, &a.build) } else { newer(&short, &a.version) };
                    return Some(is.then(|| base("app", if short.is_empty() { &build } else { &short }, &notes)));
                }
            }
            if let Some(u) = std::fs::read_to_string(a.path.join("Contents/Resources/app-update.yml")).ok().and_then(|t| electron(&yaml(&t))) {
                if let Some(to) = fetch(&u, "15").ok().and_then(|t| yaml(&t).remove("version")).filter(|v| !v.is_empty()) {
                    return Some(newer(&to, &a.version).then(|| base("app", &to, "")));
                }
            }
            // Many apps have no address that others can ask, but Homebrew's volunteers follow them anyway.
            site()
        });
        let unknown: Vec<&str> = apps.iter().zip(&answers).filter(|(_, r)| r.is_none()).map(|(a, _)| a.name.as_str()).collect();
        let mut items: Vec<Value> = answers.iter().flatten().flatten().cloned().collect();
        // Command-line tools from Homebrew.
        if let Some(b) = self.brew() {
            tell(json!({ "label": "Asking Homebrew" }));
            let o = run(b, &["outdated", "--formula", "--json=v2"], secs(120)).map(|o| o.out).unwrap_or_default();
            let v: Value = o.find('{').and_then(|i| serde_json::from_str(&o[i..]).ok()).unwrap_or_default();
            for f in v["formulae"].as_array().into_iter().flatten().filter(|f| f["pinned"] != true) {
                items.push(json!({ "name": f["name"], "from": f["installed_versions"].as_array().and_then(|a| a.last().cloned()), "to": f["current_version"], "kind": "tool", "key": f["name"], "notes": "" }));
            }
        }
        *lock(&self.offered) = items.iter().filter(|i| i["kind"] == "brew" || i["kind"] == "tool").filter_map(|i| i["key"].as_str().map(String::from)).collect();
        items.sort_by_key(|i| (i["kind"] == "tool", i["name"].as_str().unwrap_or("").to_lowercase()));
        Ok(json!({ "items": items, "checked": apps.len() - unknown.len(), "unknown": unknown, "time": now() }))
    }

    /// Lets Homebrew install the new version. Only names the last check offered are accepted.
    pub fn brew_upgrade(&self, key: &str, tool: bool) -> Result<(), String> {
        if !lock(&self.offered).iter().any(|k| k == key) {
            return Err("Check for updates again first".into());
        }
        let b = self.brew().ok_or("Homebrew is not here")?;
        let o = run(b, &["upgrade", if tool { "--formula" } else { "--cask" }, key], secs(1800))?;
        if o.ok() { Ok(()) } else { Err(o.reason()) }
    }
}

#[cfg(target_os = "macos")]
fn macos_version() -> String {
    crate::mac::sysctl_text("kern.osproductversion")
}
#[cfg(not(target_os = "macos"))]
fn macos_version() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_feeds() {
        let x = r#"<rss><channel>
          <item><sparkle:channel>beta</sparkle:channel><enclosure sparkle:version="99"/></item>
          <item><sparkle:minimumSystemVersion>99.0</sparkle:minimumSystemVersion><enclosure sparkle:version="50" sparkle:shortVersionString="5.0"/></item>
          <item><sparkle:releaseNotesLink>https://x.test/n</sparkle:releaseNotesLink><enclosure sparkle:version="12" sparkle:shortVersionString="1.2"/></item>
          <item><sparkle:version>9</sparkle:version><sparkle:shortVersionString>0.9</sparkle:shortVersionString></item></channel></rss>"#;
        assert_eq!(sparkle(x, "26.1"), Some(("12".into(), "1.2".into(), "https://x.test/n".into())));
        assert_eq!(sparkle("<html>", ""), None);
    }
    #[test]
    fn electron_addresses() {
        let y = yaml("provider: github\nowner: acme\nrepo: 'chat'\nextra:\n  x: 1\n");
        assert_eq!(electron(&y).unwrap(), "https://github.com/acme/chat/releases/latest/download/latest-mac.yml");
        assert!(electron(&yaml("provider: s3\nbucket: x\n")).is_none());
    }
    #[test]
    fn same_name_needs_the_identifier() {
        let m = catalogue(r#"[{"token":"a","version":"2.0,99","artifacts":[{"app":["Chat.app"]}]},{"token":"b","version":"3.0","artifacts":[{"app":["Chat.app"]},{"zap":[{"trash":"~/Library/Caches/com.b.chat"}]}]},{"token":"c","version":"latest","artifacts":[{"app":["C.app"]}]}]"#);
        let app = |b: &str| App { path: "/Applications/Chat.app".into(), bundle: b.into(), ..Default::default() };
        assert_eq!(in_catalogue(&m, &app("com.b.chat")).unwrap().version, "3.0");
        assert!(in_catalogue(&m, &app("com.z.chat")).is_none());
        assert!(!m.contains_key("c.app"));
    }
}
