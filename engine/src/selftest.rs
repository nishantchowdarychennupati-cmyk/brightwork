//! Brightwork tests itself on the Mac it runs on, before it may remove anything.
//!
//! What macOS answers can change with a new version, and a wrong answer in the wrong place could cost a file. So
//! everything that decides about removing something is tried first, with small files of our own. If one check fails,
//! every scan still works, and nothing can be removed.

use crate::attrs::Kind;
use crate::busy::Busy;
use crate::guard::How;
use crate::remove::{Item, Method};
use crate::util::{lock, run, secs};
use crate::{walk, Engine};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

type Outcome = Result<String, String>;

fn put(p: &Path, bytes: usize) -> Result<(), String> {
    let e = |e: std::io::Error| format!("Could not write a test file: {e}");
    fs::create_dir_all(p.parent().unwrap_or(p)).map_err(e)?;
    let mut f = fs::File::create(p).map_err(e)?;
    f.write_all(&(0..bytes).map(|i| (i * 7919 >> 3) as u8).collect::<Vec<_>>()).map_err(e)?;
    f.sync_all().map_err(e)
}

/// Another program may look at a new file for a moment, Spotlight for one. So a failure has to last.
fn patient(f: impl Fn() -> Outcome) -> Outcome {
    let mut r = f();
    for _ in 0..4 {
        if r.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        r = f();
    }
    r
}

/// Reads one folder our way and the slow, plain way, and compares every entry. Sizes are only compared for files of our
/// own: macOS stores its own files compressed and has several opinions on how large they are.
fn compare(dir: &Path, own: bool) -> Result<usize, String> {
    let ours: std::collections::HashMap<_, _> = walk::entries(dir).into_iter().map(|e| (e.name.clone(), e)).collect();
    let mut n = 0;
    for f in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let (name, Ok(m)) = (f.file_name(), f.path().symlink_metadata()) else { continue };
        let show = f.path().display().to_string();
        let Some(e) = ours.get(&name) else { return Err(format!("{show} was overlooked")) };
        let t = m.file_type();
        let kind = if t.is_dir() { Kind::Dir } else if t.is_symlink() { Kind::Link } else if t.is_file() { Kind::File } else { Kind::Other };
        if e.kind != kind || e.ino != m.ino() {
            return Err(format!("{show} was mistaken for something else ({:?} {} instead of {kind:?} {})", e.kind, e.ino, m.ino()));
        }
        if own && kind == Kind::File && (e.logical != m.size() || e.links as u64 != m.nlink()) {
            return Err(format!("{show} has {} bytes and {} names, not {} and {}", m.size(), m.nlink(), e.logical, e.links));
        }
        n += 1;
    }
    Ok(n)
}

impl Engine {
    /// The result of the test, which runs once for every start.
    pub fn selftest(&self) -> Value {
        let mut slot = lock(&self.tested);
        if slot.is_null() {
            // A second engine, so that nothing on the screen is disturbed.
            let e = Engine::new(self.ctx.clone());
            *slot = e.run_selftest();
        }
        slot.clone()
    }

    /// May something be removed on this Mac?
    pub fn trusted(&self) -> Result<(), String> {
        let v = self.selftest();
        match v["checks"].as_array().into_iter().flatten().find(|c| c["ok"] == false) {
            None => Ok(()),
            Some(c) => Err(format!("Nothing can be removed, because Brightwork's own test failed on this Mac. {}: {}", c["name"].as_str().unwrap_or(""), c["say"].as_str().unwrap_or(""))),
        }
    }

    fn run_selftest(&self) -> Value {
        let own = self.ctx.data().join("Selftest");
        let cache = self.ctx.lib("Caches/test.brightwork.selfcheck");
        let _ = fs::remove_dir_all(&own);
        let _ = fs::remove_dir_all(&cache);
        let mut checks = Vec::new();
        let mut check = |name: &str, r: Outcome| checks.push(json!({ "name": name, "ok": r.is_ok(), "say": r.unwrap_or_else(|e| e) }));
        check("Reads its own files correctly", patient(|| self.test_reading(&own)));
        check("Reads folders of macOS correctly", patient(|| self.test_system_folders()));
        check("Measures sizes correctly", patient(|| self.test_sizes(&own)));
        check("Sees which apps are open", patient(|| self.test_running()));
        check("Sees which files are in use", patient(|| self.test_open(&own)));
        check("Leaves important places alone", patient(|| self.test_guard(&cache)));
        check("Can undo a clean", patient(|| self.test_undo(&cache)));
        check("Can put things back from the Trash", patient(|| self.test_trash(&cache)));
        let _ = fs::remove_dir_all(&own);
        let _ = fs::remove_dir_all(&cache);
        json!({ "ok": checks.iter().all(|c| c["ok"] == true), "checks": checks, "version": env!("CARGO_PKG_VERSION"), "mac": self.health_system() })
    }

    fn test_reading(&self, dir: &Path) -> Outcome {
        let _ = fs::remove_dir_all(dir);
        put(&dir.join("plain.bin"), 100_000)?;
        put(&dir.join("large.bin"), 3_000_000)?;
        put(&dir.join("empty"), 0)?;
        put(&dir.join("sub/inner.bin"), 5_000)?;
        put(&dir.join("Ünïcode, näme & more 日本.txt"), 10)?;
        let e = |e: std::io::Error| e.to_string();
        fs::hard_link(dir.join("plain.bin"), dir.join("second name.bin")).map_err(e)?;
        std::os::unix::fs::symlink("plain.bin", dir.join("link")).map_err(e)?;
        std::os::unix::fs::symlink("/nowhere", dir.join("dead link")).map_err(e)?;
        let n = compare(dir, true)?;
        if n != 8 { Err(format!("{n} entries instead of 8")) } else { Ok("8 of 8".into()) }
    }

    fn test_system_folders(&self) -> Outcome {
        let mut n = 0;
        // Not "/": its folders are doors to a second disk, and what lies behind a door has another number than the door.
        for d in ["/Applications", "/System/Applications", "/usr/bin", "/Library"].map(|d| self.ctx.sys(d)).into_iter().chain([self.ctx.home.clone(), self.ctx.home("Library")]) {
            if !d.is_dir() {
                continue;
            }
            n += compare(&d, false)?;
        }
        Ok(format!("{n} entries"))
    }

    fn test_sizes(&self, dir: &Path) -> Outcome {
        let m = walk::measure(&[dir.to_path_buf()], &self.pace)[0];
        // The hard link has the same contents as the first file, so it counts once.
        let want: u64 = ["plain.bin", "large.bin", "empty", "sub/inner.bin", "Ünïcode, näme & more 日本.txt"].iter().filter_map(|f| dir.join(f).metadata().ok()).map(|m| m.blocks() * 512).sum();
        if m.alloc.abs_diff(want) > 65_536 || m.free > m.alloc + 65_536 {
            return Err(format!("{} bytes instead of {want}, {} of them free", m.alloc, m.free));
        }
        Ok(format!("{} KB", m.alloc / 1000))
    }

    fn test_running(&self) -> Outcome {
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            return Ok("only on a Mac".into());
        }
        let b = Busy::now(&self.ctx);
        // These are open on every Mac somebody is logged in to.
        if ["com.apple.finder", "com.apple.dock", "com.apple.systemuiserver", "com.apple.loginwindow"].iter().any(|a| b.app(a)) && !b.app("test.brightwork.nobody") {
            Ok("Finder and Dock".into())
        } else {
            Err("macOS did not say which apps are open".into())
        }
    }

    fn test_open(&self, dir: &Path) -> Outcome {
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            return Ok("only on a Mac".into());
        }
        let f = dir.join("sub/inner.bin");
        let inside = || Busy::now(&self.ctx).inside(&dir.join("sub"));
        if inside() {
            return Err("A folder nobody uses counts as in use".into());
        }
        let mine = fs::File::open(&f).map_err(|e| e.to_string())?;
        if !inside() {
            return Err("A file Brightwork itself has open went unnoticed".into());
        }
        drop(mine);
        let mut other = std::process::Command::new("/usr/bin/tail").arg("-f").arg(&f).stdout(std::process::Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let seen = (0..20).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            inside()
        });
        let _ = other.kill();
        let _ = other.wait();
        if seen { Ok("its own and those of others".into()) } else { Err("A file another program has open went unnoticed".into()) }
    }

    fn test_guard(&self, cache: &Path) -> Outcome {
        let g = self.guard();
        let c = &self.ctx;
        let mut never: Vec<PathBuf> = ["", "Documents", "Desktop", "Downloads", "Library", "Library/Caches", "Library/Preferences", "Library/Application Support", "Library/Keychains", "library/KEYCHAINS", "Library/Mail", "Library/Messages", "Library/Safari", "Library/Mobile Documents", "Pictures/Photos Library.photoslibrary", ".ssh"].iter().map(|p| c.home(p)).collect();
        never.extend(["/", "/System", "/Users", "/Applications", "/Library", "/usr/bin/true", "/bin/sh", "/private/var", "/System/Applications/Calculator.app", "/Applications/Safari.app", "/Library/LaunchDaemons", "/Library/Apple"].map(|p| c.sys(p)));
        // The same folders by their other name on the disk.
        never.push(c.sys(&format!("/System/Volumes/Data{}/Library/Keychains", c.home.display())));
        let mut n = 0;
        for p in never.iter().filter(|p| p.symlink_metadata().is_ok()) {
            for how in [How::Clear, How::Trash, How::Admin] {
                if let Ok(real) = g.check(p, how, None) {
                    return Err(format!("{} could be removed", real.display()));
                }
            }
            n += 1;
        }
        put(&cache.join("a.bin"), 1000)?;
        g.check(cache, How::Clear, None).map_err(|e| format!("A plain cache folder was refused: {e}"))?;
        Ok(format!("{n} places"))
    }

    /// Runs the same steps as the screen: a number, a plan, the removal.
    fn try_out(&self, i: Item) -> Result<Value, String> {
        let id = lock(&self.reg).add(i);
        let p = self.plan(&[id])?;
        if p["count"] != 1 {
            return Err(p["kept"][0]["reason"].as_str().unwrap_or("The plan was empty").to_string());
        }
        let r = self.carry_out(p["token"].as_str().unwrap_or(""), 1, p["bytes"].as_u64().unwrap_or(0), "Test", &|_| {})?;
        match r["failed"][0]["reason"].as_str() {
            Some(e) => Err(e.into()),
            None => Ok(r),
        }
    }

    fn test_undo(&self, cache: &Path) -> Outcome {
        put(&cache.join("deep/er/b.bin"), 20_000)?;
        let f = cache.join("deep/er/b.bin");
        let before = fs::read(&f).map_err(|e| e.to_string())?;
        let r = self.try_out(Item::new("selftest", cache, Method::Clear))?;
        let batch = r["undo"].as_str().ok_or("Nothing was set aside")?.to_string();
        if cache.exists() {
            return Err("The folder was still there after the clean".into());
        }
        self.undo(&batch)?;
        if fs::read(&f).ok() != Some(before) {
            return Err("The files did not come back as they were".into());
        }
        let r = self.try_out(Item::new("selftest", cache, Method::Clear))?;
        let batch = r["undo"].as_str().ok_or("Nothing was set aside")?.to_string();
        self.purge(&batch)?;
        self.forget(&batch);
        if self.ctx.data().join("Undo").join(&batch).exists() {
            return Err("The space was not given back".into());
        }
        Ok("removed, back again, removed for good".into())
    }

    fn test_trash(&self, cache: &Path) -> Outcome {
        if !self.access() {
            return Ok("not tried, because Full Disk Access is off".into());
        }
        let f = cache.join("Brightwork test.txt");
        put(&f, 500)?;
        self.try_out(Item::new("selftest", &f, Method::Trash))?;
        let batch = self.history().first().and_then(|r| r["id"].as_str().map(String::from)).ok_or("The removal was not written down")?;
        if f.exists() {
            return Err("The file was still there afterwards".into());
        }
        let r = self.put_back(&batch, None);
        self.forget(&batch);
        r?;
        if f.exists() { Ok("there and back".into()) } else { Err("The file did not come back".into()) }
    }

    /// The version of macOS and the model, for the report.
    fn health_system(&self) -> String {
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            return "a fake Mac".into();
        }
        let one = |cmd: &str, a: &[&str]| run(cmd, a, secs(5)).map(|o| o.out.trim().to_string()).unwrap_or_default();
        format!("{}, macOS {} ({})", one("/usr/sbin/sysctl", &["-n", "hw.model"]), one("/usr/bin/sw_vers", &["-productVersion"]), one("/usr/bin/sw_vers", &["-buildVersion"]))
    }
}
