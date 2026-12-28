//! Decides what may be removed. Every removal passes through `Guard::check`, right before it happens.
//!
//! Three rules, in this order:
//! 1. Some places are never touched, whatever a scan says (`NEVER`, `KEEP_ITSELF`, `WORK_IN_CACHES`).
//! 2. Only disposable places (`DISPOSABLE`) can be cleared for good. Anything else can only go to the Trash.
//! 3. What is checked is what gets removed: names are resolved on disk, and an item that changed since the scan stays.

use crate::attrs::{self, Kind};
use crate::ctx::{glob, Ctx};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// Nothing inside these goes, unless `KNOWN` names it. Paths are relative to the home folder.
const NEVER: &[&str] = &[
    // Files that live on other devices too: removing one here removes it everywhere.
    "Library/Mobile Documents", "Library/CloudStorage", "Library/Application Support/CloudDocs", "Library/Application Support/FileProvider",
    "Library/Daemon Containers", "Library/Caches/CloudKit", "Library/Caches/com.apple.bird", "Library/Caches/com.apple.cloudd",
    "Library/Caches/com.apple.cloudkit*", "Library/Caches/com.apple.FileProvider*", "Library/Caches/com.apple.nsurlsessiond",
    // Passwords, keys and accounts.
    "Library/Keychains", "Library/Passes", "Library/Accounts", "Library/Finance", "Library/IdentityServices", ".ssh", ".gnupg", ".password-store",
    ".aws/credentials", ".aws/config", ".git-credentials", ".netrc", ".npmrc", ".pub-cache/credentials.json", ".cargo/credentials*", ".gradle/gradle.properties",
    ".m2/settings*.xml", ".android/debug.keystore", ".docker/config.json", ".kube/config",
    // What you wrote, said and planned.
    "Library/Mail", "Library/Messages", "Library/Calendars", "Library/Reminders", "Library/Contacts", "Library/Safari", "Library/Photos", "Library/Shortcuts",
    "Library/HomeKit", "Library/Spelling", "Library/KeyboardServices", "Library/Autosave Information", "Library/Cookies",
    "Library/Application Support/AddressBook", "Library/Application Support/CallHistoryDB", "Library/Application Support/CallHistoryTransactions",
    "Library/Application Support/FaceTime", "Library/Application Support/MobileSync", "Library/Application Support/com.apple.*",
    "Library/Containers/com.apple.*", "Library/Group Containers/*com.apple.*", "Library/Caches/com.apple.HomeKit", "Library/Caches/FamilyCircle", "Library/Caches/PassKit",
    // Security agents report it as an attack when somebody touches their files.
    "Library/Caches/com.crowdstrike.*", "Library/Caches/com.sentinelone.*", "Library/Caches/com.sentinel-labs.*", "Library/Caches/com.eset.*", "Library/Caches/com.jamf*",
    "Library/Caches/com.paloaltonetworks.*", "Library/Caches/com.cisco.*",
    // Brightwork's own records, which include what can still be undone.
    "Library/Application Support/Brightwork", "Library/Caches/local.brightwork*",
];

/// Real work that some apps keep inside a cache folder and nowhere else.
pub const WORK_IN_CACHES: &[(&str, &str)] = &[
    ("Library/Caches/Adobe*", "Adobe apps keep documents they recovered after a crash here"),
    ("Library/Caches/TemporaryItems", "Apps keep unsaved work here after a crash"),
    ("Library/Caches/Cleanup At Startup", "Apps keep unsaved work here after a crash"),
    ("Library/Caches/rclone", "Files that still wait to be uploaded"),
    (".cache/rclone", "Files that still wait to be uploaded"),
    ("Library/Caches/JetBrains/*/LocalHistory", "The editor's own history of your changes"),
    ("Library/Caches/Google/AndroidStudio*/LocalHistory", "The editor's own history of your changes"),
    ("Library/Caches/com.raycast.macos/Clipboard", "Pictures in your clipboard history"),
    ("Library/Caches/org.Zellij-Contributors.Zellij/*/session_info", "Terminal sessions you can still bring back"),
    ("Library/Caches/ms-playwright-mcp", "Browser profiles that are signed in to websites"),
    ("Library/Caches/ms-playwright/mcp-*", "Browser profiles that are signed in to websites"),
    (".cache/ms-playwright-mcp", "Browser profiles that are signed in to websites"),
    (".cache/ms-playwright/mcp-*", "Browser profiles that are signed in to websites"),
    (".cache/chrome-devtools-mcp", "A browser profile that is signed in to websites"),
    ("Library/Caches/deno/*location_data", "Databases that Deno programs keep"),
    ("Library/Caches/pypoetry/virtualenvs", "Python projects run from these folders"),
    (".cache/pypoetry/virtualenvs", "Python projects run from these folders"),
    ("Library/Caches/org.R-project.R", "R packages that projects link to"),
    (".cache/R", "R packages that projects link to"),
    ("Library/Caches/Coursier/jvm", "Java versions that tools run from"),
    ("Library/Caches/Coursier/arc", "Programs that tools run from"),
    (".cache/pre-commit/patch*", "Code changes set aside while a check runs"),
    (".cache/zsh", "Your command history"),
    (".cache/bash", "Your command history"),
    (".cache/fish", "Your command history"),
    (".pub-cache/bin", "Tools you installed"),
    (".pub-cache/global_packages", "Tools you installed"),
    (".npm/_npx/*/node_modules/@modelcontextprotocol/server-memory", "Notes an AI assistant keeps"),
];

/// Multi-gigabyte downloads somebody chose. Shown one by one as AI models, never swept up as a cache.
pub const MODEL_STORES: &[&str] = &[
    "huggingface", "lm-studio", "torch", "whisper", "gpt4all", "modelscope", "clip", "kagglehub", "chroma", "fastembed", "llama.cpp", "mlx", "nltk_data",
];

/// Exceptions to `NEVER`: single, named things that are safe on their own.
const KNOWN: &[&str] = &[
    "Library/Safari/History.db*", "Library/Safari/Downloads.plist", "Library/Safari/LastSession.plist", "Library/Safari/RecentlyClosedTabs.plist",
    "Library/Application Support/com.apple.sharedfilelist/com.apple.LSSharedFileList.Recent*",
    "Library/Application Support/MobileSync/Backup/*",
    "Library/Application Support/com.apple.wallpaper/aerials/videos/*.mov",
    "Library/Containers/com.apple.mail/Data/Library/Mail Downloads/*",
    "Library/Containers/com.apple.*/Data/Library/Caches/*", "Library/Containers/com.apple.*/Data/tmp/*",
    "Library/Group Containers/*.group.com.apple.configurator/Library/Caches/Firmware/*.ipsw",
];

/// These folders stay. What is inside them may go if the other rules allow it.
const KEEP_ITSELF: &[&str] = &[
    "Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public", "Sites", ".Trash",
    ".config", ".cache", ".local", ".local/share", ".local/state", ".kube", ".docker", ".aws", ".npm", ".cargo", ".gradle", ".m2", ".android", ".pub-cache",
    ".zshrc", ".zprofile", ".zshenv", ".bashrc", ".bash_profile", ".profile", ".gitconfig", ".CFUserTextEncoding", "Library/*",
    "Library/Application Support/Google", "Library/Application Support/Adobe", "Library/Application Support/Microsoft", "Library/Application Support/JetBrains",
    "Library/Containers/*/Data", "Library/Containers/*/Data/Library", "Library/Containers/*/Data/Library/Application Support", "Library/Audio/Plug-Ins", "Library/Audio/Plug-Ins/*",
    "Library/Developer/Xcode", "Library/Developer/CoreSimulator", "Library/Developer/CoreSimulator/Devices", "Library/Preferences/ByHost", "Library/Preferences/.GlobalPreferences*",
    "Library/Application Support/MobileSync/Backup",
];

/// The names apps give folders they can fill again. In Application Support only these count, and only inside an app's own folder.
pub const CACHE_NAMES: &[&str] = &[
    "Cache", "Caches", "Code Cache", "GPUCache", "CachedData", "CachedExtensionVSIXs", "CachedExtensions", "CachedProfilesData", "Cache_Data", "DawnCache", "DawnGraphiteCache",
    "DawnWebGPUCache", "GraphiteDawnCache", "ShaderCache", "GrShaderCache", "CacheStorage", "ScriptCache", "component_crx_cache", "extensions_crx_cache", "crx_cache", "logs", "Logs", "log",
    "Crashpad", "Crash Reports", "crash-reports", "CrashDumps", "webcache", "webcache2", "htmlcache", "httpcache", "appcache", "depotcache", "shadercache", "PersistentCache", "Media Cache", "Media Cache Files",
    "AutoUpdater", "GPUPersistentCache", "OptGuideOnDeviceModel", "media_cache", "cache", "caches", "Thumbnails", "profiler_data", "Cache.noindex", "blob_storage", "crashes", "EncodeLogs",
];

/// The only places that can be cleared without going through the Trash. A path counts when it is one of these or lies inside one.
const DISPOSABLE: &[&str] = &[
    "Library/Caches/*", "Library/Logs/*", "Library/Saved Application State/*", "Library/Containers/*/Data/Library/Caches", "Library/Containers/*/Data/Library/Logs", "Library/Containers/*/Data/tmp",
    "Library/Group Containers/*/Library/Caches", "Library/Developer/Xcode/DerivedData/*", "Library/Developer/Xcode/UserData/Previews", "Library/Developer/Xcode/* DeviceSupport/*",
    "Library/Developer/CoreSimulator/Caches", "Library/Developer/XCTestDevices", "Library/Unity/cache", "Library/pnpm/store",
    ".Trash/*", ".npm/_cacache", ".npm/_logs", ".npm/_prebuilds", ".npm/_npx/*", ".yarn/berry/cache", ".bun/install/cache", ".cargo/registry/cache", ".cargo/registry/index", ".cargo/registry/src",
    ".cargo/git/checkouts", ".cargo/git/db", "go/pkg/mod/cache/download", ".gradle/caches", ".gradle/wrapper/dists", ".gradle/daemon", ".m2/wrapper/dists", ".composer/cache", ".pub-cache/hosted", ".pub-cache/git",
    ".konan/dependencies", ".konan/cache", ".android/cache", ".android/build-cache", ".ccache", ".node-gyp", ".cache/*", ".expo/*-cache", ".nuget/packages", ".local/share/NuGet/http-cache", ".ollama/logs", ".lmstudio/server-logs",
    ".claude/cache", ".claude/debug", ".codex/cache", ".codex/tmp", ".conda/pkgs", "miniconda3/pkgs", "anaconda3/pkgs", "miniforge3/pkgs", ".terraform.d/plugin-cache", ".swiftpm/cache", ".hex/packages",
    // Traces, which people clear exactly because they should be gone.
    "Library/Safari/History.db*", "Library/Safari/Downloads.plist", "Library/Safari/LastSession.plist", "Library/Safari/RecentlyClosedTabs.plist",
    "Library/Application Support/com.apple.sharedfilelist/com.apple.LSSharedFileList.Recent*", ".zsh_history", ".bash_history", ".zsh_sessions", ".lesshst", ".viminfo", ".python_history", ".node_repl_history",
];
/// The same, for the traces of browsers: `<browser folder>/<profile>/<one of these>`.
const BROWSER_TRACES: &[&str] = &[
    "History", "History-journal", "Visited Links", "Cookies", "Cookies-journal", "Network", "Sessions", "Top Sites", "Top Sites-journal", "Shortcuts", "Shortcuts-journal", "Favicons", "Favicons-journal",
    "cookies.sqlite", "cookies.sqlite-wal", "cookies.sqlite-shm", "formhistory.sqlite", "sessionstore-backups", "sessionstore.jsonlz4",
];
pub const BROWSER_ROOTS: &[&str] = &[
    "Google/Chrome", "Google/Chrome Beta", "BraveSoftware/Brave-Browser", "Microsoft Edge", "Arc/User Data", "Vivaldi", "Chromium", "com.operasoftware.Opera", "Firefox/Profiles", "zen/Profiles", "Helium",
];

/// What only an administrator can move. Direct children only: their parents belong to the system, so nothing can be swapped underneath.
const ADMIN: &[&str] = &[
    "Library/Caches", "Library/Logs", "Library/LaunchAgents", "Library/LaunchDaemons", "Library/PrivilegedHelperTools", "Library/Application Support", "Library/Preferences",
    "Library/Internet Plug-Ins", "Library/PreferencePanes", "Library/QuickLook", "Library/Screen Savers", "Library/Services", "Library/Spotlight", "Library/Audio/Plug-Ins/Components",
    "Library/Audio/Plug-Ins/VST", "Library/Audio/Plug-Ins/VST3", "Library/Audio/Plug-Ins/HAL", "Library/Input Methods",
];

/// A whole photo, music or video collection that looks like one file in Finder.
pub const COLLECTIONS: &[&str] = &["photoslibrary", "photolibrary", "migratedphotolibrary", "musiclibrary", "tvlibrary", "imovielibrary", "fcpbundle", "aplibrary", "lrlibrary", "lrcat-data"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// Cleared for good after a short time to undo.
    Clear,
    Trash,
    /// Moved to the Trash with an administrator's password.
    Admin,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ident {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    pub modified: i64,
    pub dir: bool,
}
impl Ident {
    pub fn of(p: &Path) -> Option<Ident> {
        let e = attrs::one(p).ok()?;
        let dir = e.kind == Kind::Dir;
        // A folder may gain and lose files while it stays the same folder.
        Some(Ident { dev: e.dev, ino: e.ino, size: if dir { 0 } else { e.logical }, modified: if dir { 0 } else { e.modified }, dir })
    }
}

pub struct Guard {
    ctx: Ctx,
    pub exclusions: Vec<PathBuf>,
    /// The protected places as the disk knows them, so another spelling or a link does not hide one.
    ids: HashSet<(u64, u64)>,
    mounts: Vec<PathBuf>,
}

fn parts(p: &Path) -> Vec<String> {
    p.components().filter_map(|c| if let Component::Normal(s) = c { Some(s.to_string_lossy().into_owned()) } else { None }).collect()
}
/// Is `path` the place `pattern` names (`exact`), or that place or anything inside it?
fn matches(path: &[String], pattern: &str, exact: bool) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    (if exact { path.len() == pat.len() } else { path.len() >= pat.len() }) && pat.iter().zip(path).all(|(a, b)| glob(a, b))
}

impl Guard {
    pub fn new(ctx: &Ctx, exclusions: Vec<PathBuf>) -> Self {
        let mut ids = HashSet::new();
        for p in NEVER.iter().filter(|p| !p.contains('*')) {
            // Files such as credentials are compared too, hence no check for a folder.
            if let Some(i) = Ident::of(&ctx.home(p)) {
                ids.insert((i.dev, i.ino));
            }
        }
        Guard { ctx: ctx.clone(), exclusions, ids, mounts: mounts() }
    }

    fn rel(&self, p: &Path) -> Option<Vec<String>> {
        // The disk ignores letter case, so compare that way.
        let (h, q) = (parts(&self.ctx.home), parts(p));
        (q.len() > h.len() && h.iter().zip(&q).all(|(a, b)| a.to_lowercase() == b.to_lowercase())).then(|| q[h.len()..].to_vec())
    }

    pub fn known(&self, p: &Path) -> bool {
        self.rel(p).is_some_and(|r| KNOWN.iter().any(|k| matches(&r, k, false)))
    }

    /// Why the place itself must stay, judged by its name alone. Used while scanning, to leave things out early.
    pub fn off_limits(&self, p: &Path) -> Option<&'static str> {
        let r = self.rel(p)?;
        if let Some((_, why)) = WORK_IN_CACHES.iter().find(|(k, _)| matches(&r, k, false)) {
            return Some(why);
        }
        if !KNOWN.iter().any(|k| matches(&r, k, false)) && NEVER.iter().any(|k| matches(&r, k, false)) {
            return Some("macOS or an app keeps something here that cannot be made again");
        }
        None
    }

    /// Something that must stay lies inside `p`.
    pub fn holds_off_limits(&self, p: &Path) -> Option<&'static str> {
        let r = self.rel(p)?;
        let inner = |k: &str| {
            let pat: Vec<&str> = k.split('/').collect();
            // Only when the pattern reaches further down than the item, and such a thing really exists.
            pat.len() > r.len() && r.iter().zip(&pat).all(|(a, b)| glob(b, a)) && {
                let rest = pat[r.len()..].join("/");
                !Ctx { home: p.to_path_buf(), ..self.ctx.clone() }.expand(&format!("~/{rest}")).is_empty()
            }
        };
        if let Some((_, why)) = WORK_IN_CACHES.iter().find(|(k, _)| inner(k)) {
            return Some(why);
        }
        NEVER.iter().any(|k| inner(k)).then_some("It contains something that cannot be made again")
    }

    pub fn disposable(&self, p: &Path) -> bool {
        // The private temporary folder, the cache folder beside it, and copies that browsers leave of themselves.
        if let Some(var) = self.ctx.tmp.parent() {
            for (dir, end) in [("T", ""), ("C", ""), ("X", ".code_sign_clone")] {
                if p.strip_prefix(var.join(dir)).is_ok_and(|r| parts(r).first().is_some_and(|f| f.ends_with(end))) {
                    return true;
                }
            }
        }
        // The Trash of another disk: /Volumes/<disk>/.Trashes/<user>/<item>
        if let Ok(r) = p.strip_prefix(self.ctx.sys("/Volumes")) {
            let r = parts(r);
            return r.len() >= 4 && r[1] == ".Trashes" && r[2] == self.ctx.uid.to_string();
        }
        let Some(r) = self.rel(p) else { return false };
        if DISPOSABLE.iter().any(|d| matches(&r, d, false)) {
            return true;
        }
        if r.len() >= 4 && r[0].eq_ignore_ascii_case("Library") && r[1].eq_ignore_ascii_case("Application Support") {
            // Never an app's whole folder, only a named cache inside it.
            if r[3..].iter().any(|n| CACHE_NAMES.contains(&n.as_str())) {
                return true;
            }
            let inside = r[2..].join("/");
            return BROWSER_ROOTS.iter().any(|b| inside.strip_prefix(b).and_then(|x| x.strip_prefix('/')).is_some_and(|x| {
                let mut x = x.split('/');
                x.next().is_some() && x.next().is_some_and(|f| BROWSER_TRACES.contains(&f))
            }));
        }
        false
    }

    pub fn excluded(&self, p: &Path) -> bool {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        let p = low(p);
        self.exclusions.iter().any(|x| {
            let x = low(x);
            p.starts_with(&x) || x.starts_with(&p)
        })
    }

    /// The final word. Returns where the item really is, or why it stays.
    pub fn check(&self, path: &Path, how: How, ident: Option<Ident>) -> Result<PathBuf, String> {
        let text = path.to_string_lossy();
        if !path.is_absolute() || text.chars().any(|c| c.is_control()) || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
            return Err("The path is not valid".into());
        }
        let name = path.file_name().ok_or("The path is not valid")?;
        let Some(now) = Ident::of(path) else { return Err("It no longer exists".into()) };
        if ident.is_some_and(|i| i != now) {
            return Err("It changed since the scan. Scan again".into());
        }
        // Resolve the folder it sits in, so a linked folder cannot lead somewhere else. The item itself stays
        // unresolved: removing a link removes the link, not what it points to.
        let parent = path.parent().and_then(|p| p.canonicalize().ok()).ok_or("It no longer exists")?;
        let real = parent.join(name);
        for p in [path, real.as_path()] {
            self.judge(p, how)?;
        }
        // By the disk's own numbers: the item, or any folder it sits in, is one of the protected places.
        if !self.known(&real) {
            for a in real.ancestors() {
                if a == self.ctx.home || a == self.ctx.root {
                    break;
                }
                if Ident::of(a).is_some_and(|i| self.ids.contains(&(i.dev, i.ino))) {
                    return Err("It is in a protected place".into());
                }
            }
        }
        if self.mounts.iter().any(|m| m.starts_with(&real)) || Ident::of(&parent).is_some_and(|i| i.dev != now.dev) {
            return Err("Another disk is mounted inside it".into());
        }
        if self.excluded(&real) || self.excluded(path) {
            return Err("You asked Brightwork to leave this alone".into());
        }
        if let Some(why) = self.holds_off_limits(&real) {
            return Err(format!("Kept: {}{}", why[..1].to_lowercase(), &why[1..]));
        }
        if how != How::Clear && now.dir && holds_collection(&real) {
            return Err("It contains a photo, music or video library. Move it in Finder if you are sure".into());
        }
        Ok(real)
    }

    /// The record Homebrew keeps of an app it installed. It goes and comes back with the app.
    pub fn cask_record(&self, p: &Path) -> bool {
        let r = p.strip_prefix(&self.ctx.root).map(parts).unwrap_or_default();
        matches(&r, "opt/homebrew/Caskroom/*", true) || matches(&r, "usr/local/Caskroom/*", true)
    }

    /// Is this a place from which an administrator could have moved something to the Trash?
    pub fn admin_place(&self, p: &Path) -> bool {
        p.parent().and_then(|d| Some((d, d.canonicalize().ok()?))).is_some_and(|(d, real)| d == real) && self.judge(p, How::Admin).is_ok()
    }

    fn judge(&self, p: &Path, how: How) -> Result<(), String> {
        if how == How::Admin {
            let r = p.strip_prefix(&self.ctx.root).map(parts).unwrap_or_default();
            let (Some((name, dir)), true) = (r.split_last(), r.len() >= 2) else { return Err("It is in a protected place".into()) };
            if name.to_lowercase().starts_with("com.apple.") || name.starts_with('.') || !ADMIN.contains(&dir.join("/").as_str()) {
                return Err("It belongs to macOS".into());
            }
            return Ok(());
        }
        if how == How::Clear {
            if self.off_limits(p).is_some() && !self.known(p) {
                return Err("It is in a protected place".into());
            }
            return if self.disposable(p) { Ok(()) } else { Err("Only caches, logs and the Trash can be cleared for good".into()) };
        }
        if let Some(r) = self.rel(p) {
            if KEEP_ITSELF.iter().any(|k| matches(&r, k, true)) {
                return Err("This folder belongs to your account and stays".into());
            }
            if let Some(why) = self.off_limits(p) {
                return Err(format!("Kept: {}{}", why[..1].to_lowercase(), &why[1..]));
            }
            if r[0].eq_ignore_ascii_case(".Trash") {
                return Err("It is already in the Trash".into());
            }
            return Ok(());
        }
        // Outside the home folder only whole apps can go.
        let apps = self.ctx.sys("/Applications");
        match p.strip_prefix(&apps).map(parts) {
            Ok(r) if !r.is_empty() && !r[0].eq_ignore_ascii_case("Utilities") || p.extension() == Some(OsStr::new("app")) && p.starts_with(&apps) => {
                let inside_app = p.parent().is_some_and(|d| d.components().any(|c| Path::new(c.as_os_str()).extension() == Some(OsStr::new("app"))));
                if inside_app {
                    return Err("It is part of an app. Remove the whole app instead".into());
                }
                // Safari sits here too, next to the apps you installed.
                match crate::apps::read_app(p).and_then(|a| crate::apps::stays(&a.bundle)) {
                    Some(why) => Err(why.into()),
                    None => Ok(()),
                }
            }
            _ => {
                if self.cask_record(p) { Ok(()) } else { Err("It is outside your home folder".into()) }
            }
        }
    }
}

pub fn is_collection(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| COLLECTIONS.contains(&e.to_lowercase().as_str()))
}
/// Looks two levels down for a photo, music or video library. An unreadable folder counts as holding one.
fn holds_collection(p: &Path) -> bool {
    fn look(p: &Path, depth: u8) -> bool {
        let mut found = false;
        let mut dirs = Vec::new();
        let r = attrs::list(p, &mut Vec::new(), &mut |e| {
            if e.kind == Kind::Dir {
                let n = e.name.to_string_lossy();
                found |= is_collection(&n);
                dirs.push(p.join(&e.name));
            }
        });
        found || r.is_err() || (depth > 0 && dirs.len() < 2000 && dirs.iter().any(|d| look(d, depth - 1)))
    }
    is_collection(&p.file_name().unwrap_or_default().to_string_lossy()) || (p.extension() != Some(OsStr::new("app")) && look(p, 1))
}

#[cfg(target_os = "macos")]
fn mounts() -> Vec<PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;
    unsafe {
        let n = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if n <= 0 {
            return Vec::new();
        }
        let mut v: Vec<libc::statfs> = vec![std::mem::zeroed(); n as usize + 8];
        let n = libc::getfsstat(v.as_mut_ptr(), (v.len() * std::mem::size_of::<libc::statfs>()) as i32, libc::MNT_NOWAIT);
        v[..n.max(0) as usize]
            .iter()
            .map(|s| PathBuf::from(OsStr::from_bytes(CStr::from_ptr(s.f_mntonname.as_ptr()).to_bytes())))
            .filter(|p| p != Path::new("/"))
            .collect()
    }
}
#[cfg(not(target_os = "macos"))]
fn mounts() -> Vec<PathBuf> {
    std::fs::read_to_string("/proc/mounts").unwrap_or_default().lines().filter_map(|l| l.split(' ').nth(1)).filter(|p| *p != "/").map(PathBuf::from).collect()
}
