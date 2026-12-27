//! What can be cleaned, one entry per kind of thing, each with a plain explanation.
//!
//! The paths come from the documentation of each tool and from what other open-source cleaners learned the hard way
//! (see docs/credits.md). `tests::every_rule_is_allowed` checks that the guard really lets each of them go.

use After::*;
use Group::*;

/// What happens after it is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum After {
    /// The app fills it again without anybody noticing.
    Itself,
    /// It is downloaded again when it is needed.
    Download,
    /// It is built again, which takes a while.
    Rebuild,
    /// It is gone.
    Never,
}
impl After {
    pub fn word(self) -> &'static str {
        match self {
            Itself => "itself",
            Download => "download",
            Rebuild => "rebuild",
            Never => "never",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Group {
    Apps,
    Browsers,
    Logs,
    System,
    Developer,
    Models,
    Installers,
    Media,
}

pub struct Rule {
    pub id: &'static str,
    pub group: Group,
    pub name: &'static str,
    /// What it is, in one sentence a person without technical knowledge understands.
    pub what: &'static str,
    pub after: After,
    /// Ticked without asking. Only for things nobody misses.
    pub tick: bool,
    pub paths: &'static [&'static str],
    /// Bundle identifiers that must be closed.
    pub app: &'static str,
    /// Only entries nobody changed for this many days. 0 takes the whole folder.
    pub days: u32,
}

const fn r(id: &'static str, group: Group, name: &'static str, what: &'static str, after: After, tick: bool, paths: &'static [&'static str]) -> Rule {
    Rule { id, group, name, what, after, tick, paths, app: "", days: 0 }
}
const fn a(rule: Rule, app: &'static str) -> Rule {
    Rule { app, ..rule }
}
const fn d(rule: Rule, days: u32) -> Rule {
    Rule { days, ..rule }
}

macro_rules! chromium {
    ($dir:literal) => {
        &[
            concat!("~/Library/Application Support/", $dir, "/*/Cache"), concat!("~/Library/Application Support/", $dir, "/*/Code Cache"), concat!("~/Library/Application Support/", $dir, "/*/GPUCache"),
            concat!("~/Library/Application Support/", $dir, "/*/DawnGraphiteCache"), concat!("~/Library/Application Support/", $dir, "/*/DawnWebGPUCache"), concat!("~/Library/Application Support/", $dir, "/*/Service Worker/CacheStorage"),
            concat!("~/Library/Application Support/", $dir, "/*/Service Worker/ScriptCache"), concat!("~/Library/Application Support/", $dir, "/ShaderCache"), concat!("~/Library/Application Support/", $dir, "/GrShaderCache"),
            concat!("~/Library/Application Support/", $dir, "/GraphiteDawnCache"), concat!("~/Library/Application Support/", $dir, "/component_crx_cache"), concat!("~/Library/Application Support/", $dir, "/extensions_crx_cache"),
            concat!("~/Library/Caches/", $dir),
        ]
    };
}
const PAGES: &str = "Copies of web pages and pictures, kept so sites open faster. Passwords, history and sign-ins are not part of it.";

pub static RULES: &[Rule] = &[
    // ---- browsers
    a(r("safari", Browsers, "Safari", PAGES, Itself, true, &["~/Library/Caches/com.apple.Safari", "~/Library/Containers/com.apple.Safari/Data/Library/Caches"]), "com.apple.Safari"),
    a(r("chrome", Browsers, "Google Chrome", PAGES, Itself, true, chromium!("Google/Chrome")), "com.google.Chrome"),
    a(r("brave", Browsers, "Brave", PAGES, Itself, true, chromium!("BraveSoftware/Brave-Browser")), "com.brave.Browser"),
    a(r("edge", Browsers, "Microsoft Edge", PAGES, Itself, true, chromium!("Microsoft Edge")), "com.microsoft.edgemac"),
    a(r("vivaldi", Browsers, "Vivaldi", PAGES, Itself, true, chromium!("Vivaldi")), "com.vivaldi.Vivaldi"),
    a(r("chromium", Browsers, "Chromium", PAGES, Itself, true, chromium!("Chromium")), "org.chromium.Chromium"),
    a(r("arc", Browsers, "Arc", PAGES, Itself, true, &["~/Library/Caches/Arc", "~/Library/Application Support/Arc/User Data/*/Cache", "~/Library/Application Support/Arc/User Data/*/Code Cache", "~/Library/Application Support/Arc/User Data/*/GPUCache", "~/Library/Application Support/Arc/User Data/*/Service Worker/CacheStorage"]), "company.thebrowser.Browser"),
    a(r("firefox", Browsers, "Firefox", PAGES, Itself, true, &["~/Library/Caches/Firefox/Profiles"]), "org.mozilla.firefox"),
    a(r("zen", Browsers, "Zen", PAGES, Itself, true, &["~/Library/Caches/zen/Profiles"]), "app.zen-browser.zen"),
    a(r("opera", Browsers, "Opera", PAGES, Itself, true, &["~/Library/Caches/com.operasoftware.Opera"]), "com.operasoftware.Opera"),
    a(r("chrome-ai", Models, "Chrome's built-in AI model", "A language model Chrome downloads for its writing features, about 4 GB. Chrome may download it again.", Download, false, &["~/Library/Application Support/Google/Chrome/OptGuideOnDeviceModel"]), "com.google.Chrome"),
    // ---- apps whose caches lie in unusual places
    a(r("teams", Apps, "Microsoft Teams", "Pictures, messages and scripts Teams keeps a copy of.", Itself, true, &["~/Library/Containers/com.microsoft.teams2/Data/Library/Caches"]), "com.microsoft.teams2"),
    a(r("spotify", Media, "Spotify songs and stream cache", "Music Spotify streamed before, and songs you downloaded for offline listening. You would have to download those again.", Download, false, &["~/Library/Application Support/Spotify/PersistentCache"]), "com.spotify.client"),
    a(r("zoom", Apps, "Zoom update installers", "Every update Zoom downloaded and already installed.", Download, true, &["~/Library/Application Support/zoom.us/AutoUpdater"]), "us.zoom.xos"),
    a(r("adobe-media", Media, "Adobe media cache", "Preview files Premiere Pro, After Effects and Audition make for your clips. They are made again when you open a project.", Rebuild, false, &["~/Library/Application Support/Adobe/Common/Media Cache Files", "~/Library/Application Support/Adobe/Common/Media Cache"]), "com.adobe"),
    a(r("steam", Apps, "Steam", "Store pages and pictures Steam keeps a copy of. Games are not part of it.", Itself, true, &["~/Library/Application Support/Steam/appcache/httpcache", "~/Library/Application Support/Steam/config/htmlcache", "~/Library/Application Support/Steam/logs", "~/Library/Application Support/Steam/depotcache"]), "com.valvesoftware.steam"),
    r("minecraft", Apps, "Minecraft logs", "Old log files and crash reports. Worlds are not part of it.", Itself, true, &["~/Library/Application Support/minecraft/logs", "~/Library/Application Support/minecraft/crash-reports", "~/Library/Application Support/minecraft/webcache2"]),
    r("google-updater", Apps, "Google updater", "Update files Google's updater already used.", Download, true, &["~/Library/Application Support/Google/GoogleUpdater/crx_cache"]),
    a(r("obs", Logs, "OBS logs", "Records of past recordings and streams, useful only when something went wrong.", Itself, true, &["~/Library/Application Support/obs-studio/logs", "~/Library/Application Support/obs-studio/profiler_data"]), "com.obsproject.obs-studio"),
    // ---- what macOS itself leaves
    r("apple-media", System, "Music, TV and Podcasts artwork", "Covers and pages from Apple's stores. They load again when you scroll past them.", Itself, true, &["~/Library/Caches/com.apple.AppleMediaServices", "~/Library/Caches/com.apple.Music", "~/Library/Caches/com.apple.podcasts", "~/Library/Caches/com.apple.TV"]),
    a(r("mail-cache", System, "Mail cache", "Pictures and pages Mail loaded. Your messages are not part of it.", Itself, true, &["~/Library/Caches/com.apple.mail"]), "com.apple.mail"),
    r("media-analysis", System, "Photo analysis leftovers", "Scratch files macOS leaves after it looked through your photos for faces and text. They can grow to many gigabytes.", Itself, true, &["~/Library/Containers/com.apple.mediaanalysisd/Data/Library/Caches", "~/Library/Containers/com.apple.mediaanalysisd/Data/tmp"]),
    r("wallpaper-cache", System, "Wallpaper previews", "Small pictures the wallpaper picker shows.", Itself, true, &["~/Library/Containers/com.apple.wallpaper.agent/Data/Library/Caches"]),
    r("help", System, "Help pages", "Help texts macOS downloaded.", Download, true, &["~/Library/Caches/com.apple.helpd"]),
    d(r("saved-state", System, "Old window positions", "Where windows were when an app was last closed. Only of apps you have not used for a month.", Itself, true, &["~/Library/Saved Application State"]), 30),
    r("aerials", Media, "Downloaded aerial wallpapers", "Moving wallpapers and screen savers, often a gigabyte each. macOS downloads one again when you choose it.", Download, false, &["~/Library/Application Support/com.apple.wallpaper/aerials/videos/*.mov"]),
    r("firmware", Installers, "iPhone and iPad system files", "System versions Finder downloaded to update or restore a device.", Download, false, &["~/Library/iTunes/iPhone Software Updates/*.ipsw", "~/Library/iTunes/iPad Software Updates/*.ipsw", "~/Library/Group Containers/*.group.com.apple.configurator/Library/Caches/Firmware/*.ipsw"]),
    // ---- Xcode
    a(r("derived-data", Developer, "Xcode build data", "Everything Xcode built from your projects. The next build takes longer.", Rebuild, false, &["~/Library/Developer/Xcode/DerivedData/*"]), "com.apple.dt.Xcode"),
    r("previews", Developer, "Xcode previews", "What the SwiftUI canvas built.", Rebuild, false, &["~/Library/Developer/Xcode/UserData/Previews"]),
    r("sim-caches", Developer, "Simulator caches", "Scratch files of the iPhone and iPad simulators.", Rebuild, false, &["~/Library/Developer/CoreSimulator/Caches"]),
    // ---- package managers and tools
    r("homebrew", Developer, "Homebrew downloads", "Installers of programs that are already installed.", Download, false, &["~/Library/Caches/Homebrew"]),
    r("npm", Developer, "npm", "JavaScript packages npm downloaded.", Download, false, &["~/.npm/_cacache", "~/.npm/_logs", "~/.npm/_prebuilds"]),
    r("npx", Developer, "npx tools", "Tools started with npx, kept so they start faster.", Download, false, &["~/.npm/_npx/*"]),
    r("yarn", Developer, "Yarn", "JavaScript packages Yarn downloaded.", Download, false, &["~/Library/Caches/Yarn"]),
    r("pnpm", Developer, "pnpm", "JavaScript packages shared between your projects. Much of it frees nothing while projects still use it.", Download, false, &["~/Library/pnpm/store", "~/Library/Caches/pnpm"]),
    r("bun", Developer, "Bun", "JavaScript packages Bun downloaded.", Download, false, &["~/.bun/install/cache"]),
    r("deno", Developer, "Deno", "Code Deno downloaded and compiled.", Download, false, &["~/Library/Caches/deno/gen", "~/Library/Caches/deno/remote", "~/Library/Caches/deno/npm", "~/Library/Caches/deno/deps"]),
    r("pip", Developer, "Python packages", "Packages pip, Poetry and PDM downloaded.", Download, false, &["~/Library/Caches/pip", "~/Library/Caches/pypoetry/cache", "~/Library/Caches/pypoetry/artifacts", "~/Library/Caches/pdm", "~/Library/Caches/pipenv"]),
    r("uv", Developer, "uv", "Python packages shared between your projects. Much of it frees nothing while projects still use it.", Download, false, &["~/.cache/uv", "~/Library/Caches/uv"]),
    r("conda", Developer, "Conda packages", "Archives of packages that are already unpacked in your environments.", Download, false, &["~/miniconda3/pkgs", "~/anaconda3/pkgs", "~/miniforge3/pkgs", "~/.conda/pkgs"]),
    r("cargo", Developer, "Rust packages", "Source code Cargo downloaded.", Download, false, &["~/.cargo/registry/cache", "~/.cargo/registry/src", "~/.cargo/registry/index", "~/.cargo/git/checkouts", "~/.cargo/git/db"]),
    r("go", Developer, "Go", "What Go built and downloaded.", Rebuild, false, &["~/Library/Caches/go-build", "~/go/pkg/mod/cache/download"]),
    r("gradle", Developer, "Gradle", "Libraries and build results of Android and Java projects.", Download, false, &["~/.gradle/caches", "~/.gradle/wrapper/dists", "~/.gradle/daemon"]),
    r("maven", Developer, "Maven versions", "Copies of the Maven build tool.", Download, false, &["~/.m2/wrapper/dists"]),
    r("cocoapods", Developer, "CocoaPods", "Libraries CocoaPods downloaded.", Download, false, &["~/Library/Caches/CocoaPods"]),
    r("swiftpm", Developer, "Swift packages", "Swift packages Xcode downloaded.", Download, false, &["~/Library/Caches/org.swift.swiftpm"]),
    r("composer", Developer, "Composer", "PHP packages Composer downloaded.", Download, false, &["~/.composer/cache", "~/Library/Caches/composer"]),
    r("dart", Developer, "Dart and Flutter", "Packages Dart downloaded.", Download, false, &["~/.pub-cache/hosted", "~/.pub-cache/git"]),
    r("nuget", Developer, "NuGet", ".NET packages.", Download, false, &["~/.nuget/packages", "~/.local/share/NuGet/http-cache"]),
    r("test-browsers", Developer, "Browsers for automated tests", "Whole browsers that Playwright, Puppeteer and Cypress downloaded, one per version.", Download, false, &["~/Library/Caches/ms-playwright/chromium*", "~/Library/Caches/ms-playwright/firefox*", "~/Library/Caches/ms-playwright/webkit*", "~/Library/Caches/ms-playwright/ffmpeg*", "~/Library/Caches/ms-playwright-go", "~/Library/Caches/Cypress", "~/.cache/puppeteer"]),
    r("electron", Developer, "Electron downloads", "Files used to build desktop apps.", Download, false, &["~/Library/Caches/electron", "~/Library/Caches/electron-builder", "~/Library/Caches/node-gyp", "~/.node-gyp"]),
    r("ccache", Developer, "Compiler caches", "Build results ccache and sccache keep.", Rebuild, false, &["~/Library/Caches/ccache", "~/.ccache", "~/Library/Caches/Mozilla.sccache"]),
    a(r("android", Developer, "Android Studio", "Indexes and downloads of Android Studio.", Rebuild, false, &["~/.android/cache", "~/.android/build-cache", "~/Library/Caches/Google/AndroidStudio*/caches", "~/Library/Caches/Google/AndroidStudio*/index"]), "com.google.android.studio"),
    a(r("jetbrains", Developer, "JetBrains editors", "Indexes that IntelliJ, PyCharm, WebStorm and others build. Your local change history stays.", Rebuild, false, &["~/Library/Caches/JetBrains/*/caches", "~/Library/Caches/JetBrains/*/index"]), "com.jetbrains"),
    r("kotlin", Developer, "Kotlin/Native", "Compilers Kotlin downloaded.", Download, false, &["~/.konan/dependencies", "~/.konan/cache"]),
    r("unity", Developer, "Unity asset cache", "Assets Unity converted for your projects.", Download, false, &["~/Library/Unity/cache"]),
    r("colima", Developer, "Lima and Colima downloads", "Disk images for virtual machines.", Download, false, &["~/Library/Caches/lima", "~/Library/Caches/colima"]),
    r("typescript", Developer, "Editor type definitions", "Type information editors download for JavaScript.", Download, false, &["~/Library/Caches/typescript"]),
    r("ai-logs", Logs, "AI tool logs", "Debug records of Ollama, LM Studio, Claude and Codex. Conversations are not part of it.", Itself, true, &["~/.ollama/logs", "~/.lmstudio/server-logs", "~/.claude/debug", "~/.codex/tmp"]),
];

/// Folders in `~/Library/Caches` that a rule above, a page of its own or the list of AI models takes care of.
pub const NOT_AN_APP_CACHE: &[&str] = &[
    "Google", "BraveSoftware", "Microsoft Edge", "Vivaldi", "Chromium", "Arc", "Firefox", "Mozilla", "zen", "com.operasoftware.Opera", "Homebrew", "Yarn", "pnpm", "pip", "pypoetry", "pdm", "pipenv", "uv", "go-build",
    "CocoaPods", "org.swift.swiftpm", "composer", "deno", "ms-playwright", "ms-playwright-go", "ms-playwright-mcp", "Cypress", "electron", "electron-builder", "node-gyp", "ccache", "Mozilla.sccache", "JetBrains", "lima", "colima",
    "typescript", "Coursier", "org.R-project.R", "rclone", "GeoServices", "Metadata", "com.plausiblelabs.crashreporter.data",
];

/// Where each AI tool keeps its models, one model per entry.
pub static MODELS: &[(&str, &str)] = &[
    ("Hugging Face", "~/.cache/huggingface/hub/models--*"),
    ("Hugging Face data set", "~/.cache/huggingface/hub/datasets--*"),
    ("LM Studio", "~/.lmstudio/models/*/*"),
    ("LM Studio", "~/.cache/lm-studio/models/*/*"),
    ("GPT4All", "~/Library/Application Support/nomic.ai/GPT4All/*.gguf"),
    ("Whisper", "~/.cache/whisper/*.pt"),
    ("PyTorch", "~/.cache/torch/hub/checkpoints/*"),
    ("ModelScope", "~/.cache/modelscope/hub/models/*/*"),
    ("Kaggle", "~/.cache/kagglehub/models/*/*"),
    ("llama.cpp", "~/Library/Caches/llama.cpp/*.gguf"),
    ("Jan", "~/Library/Application Support/Jan/data/llamacpp/models/*"),
    ("ComfyUI", "~/Documents/ComfyUI/models/checkpoints/*"),
    ("DiffusionBee", "~/.diffusionbee/downloads/*"),
    ("Draw Things", "~/Library/Containers/com.liuliu.draw-things/Data/Documents/Models/*.ckpt"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::Ctx;
    use crate::guard::Guard;

    #[test]
    fn every_rule_is_allowed() {
        let d = std::env::temp_dir().join(format!("bw-rules-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Users/me")).unwrap();
        let ctx = Ctx::fake(&d);
        let g = Guard::new(&ctx, vec![]);
        let mut ids = std::collections::HashSet::new();
        for r in RULES {
            assert!(ids.insert(r.id), "{} twice", r.id);
            assert!(r.what.ends_with('.') && r.paths.len() > 0, "{}", r.id);
            assert!(!r.tick || r.after == Itself || r.after == Download, "{} is ticked but does not come back by itself", r.id);
            for p in r.paths {
                // An example of what the pattern stands for.
                let mut p = ctx.home(&p.trim_start_matches("~/").replace('*', "x"));
                if r.days > 0 || p.starts_with(ctx.lib("Containers")) {
                    p = p.join("x");
                }
                if matches!(r.id, "aerials" | "firmware") {
                    continue; // these go to the Trash
                }
                assert!(g.off_limits(&p).is_none() || g.known(&p), "{}: {} is off limits", r.id, p.display());
                assert!(g.disposable(&p), "{}: {} is not disposable", r.id, p.display());
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
