//! What only a real Mac can answer: the Trash, storage that files share, files in use, signatures, Apple's rules.
//!
//! These tests clean the caches of the account they run in, so they do nothing unless BRIGHTWORK_REAL=1 is set. The
//! build machine sets it; it is thrown away afterwards.
#![cfg(target_os = "macos")]

use brightwork_engine::{attrs, ctx::Ctx, mac, walk, Engine};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn real() -> Option<Engine> {
    if std::env::var("BRIGHTWORK_REAL").as_deref() != Ok("1") {
        eprintln!("skipped: BRIGHTWORK_REAL is not set");
        return None;
    }
    Some(Engine::new(Ctx::real()))
}
fn ok(e: &Engine, name: &str, a: Value) -> Value {
    e.call(name, a.as_array().unwrap(), &|_| {}).unwrap_or_else(|x| panic!("{name}: {x}"))
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}
fn sh(cmd: &str) -> String {
    let o = Command::new("/bin/sh").args(["-c", cmd]).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}
fn run(e: &Engine, ids: Vec<u64>, title: &str) -> (Value, Value) {
    let p = ok(e, "prepare", json!([ids]));
    let r = if p["count"] == 0 { Value::Null } else { ok(e, "execute", json!([p["token"], p["count"], p["bytes"], title])) };
    (p, r)
}
/// A folder in the home folder that cleans up after itself.
struct Dir(PathBuf);
impl Dir {
    fn new(rel: &str) -> Dir {
        let d = PathBuf::from(std::env::var("HOME").unwrap()).join(rel);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn put(&self, name: &str, bytes: usize, seed: u64) -> PathBuf {
        let mut x = seed | 1;
        let v: Vec<u8> = (0..bytes)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as u8
            })
            .collect();
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, v).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn sizes_match_du_and_shared_storage_counts_as_shared() {
    let Some(e) = real() else { return };
    let d = Dir::new("Brightwork test sizes");
    let a = d.put("a.bin", 5_000_000, 3);
    d.put("deep/er/b.bin", 123_456, 5);
    assert!(Command::new("/bin/cp").args(["-c"]).arg(&a).arg(d.0.join("clone.bin")).status().unwrap().success());
    fs::hard_link(&a, d.0.join("link.bin")).unwrap();
    let m = &walk::measure(&[d.0.clone()], &e.pace)[0];
    let du: u64 = sh(&format!("du -sk '{}' | cut -f1", d.0.display())).parse::<u64>().unwrap() * 1024;
    println!("measured {} and du says {du}; removing it frees {}", m.alloc, m.free);
    assert!(m.alloc.abs_diff(du) < 200_000, "{} and {du}", m.alloc);
    // The copy made with cp -c shares every byte, so the whole folder gives back about one copy, not two.
    assert!(m.free < 6_000_000, "{}", m.free);
    let one = attrs::one(&d.0.join("clone.bin")).unwrap();
    println!("clone: {one:?}");
}

#[test]
fn to_the_trash_and_back() {
    let Some(e) = real() else { return };
    let d = Dir::new("Downloads/Brightwork test trash");
    d.put("inside.bin", 2_000_000, 7);
    let v = ok(&e, "downloads", json!([]));
    let i = arr(&v).iter().find(|i| i["name"] == "Brightwork test trash").expect("the folder is listed");
    let (p, r) = run(&e, vec![i["id"].as_u64().unwrap()], "Trash test");
    assert_eq!((p["by"]["trash"]["count"].clone(), r["failed"].clone()), (json!(1), json!([])), "{r}");
    assert!(!d.0.exists());
    let h = ok(&e, "history", json!([]));
    let place = h["items"][0]["items"][0]["trash"].as_str().unwrap().to_string();
    println!("now at {place}");
    assert!(PathBuf::from(&place).join("inside.bin").exists() && h["items"][0]["can"] == 1, "{}", h["items"][0]);
    let b = ok(&e, "putBack", json!([h["items"][0]["id"]]));
    assert!(d.0.join("inside.bin").exists() && b["back"] == 1, "{b}");
}

#[test]
fn merging_keeps_both_files_and_frees_one() {
    let Some(e) = real() else { return };
    let d = Dir::new("Documents/Brightwork test merge");
    let (a, b) = (d.put("first.bin", 30_000_000, 11), d.put("second.bin", 30_000_000, 11));
    sh(&format!("chmod 640 '{}'; xattr -w test.note hello '{}'; touch -t 202001010101 '{}'", b.display(), b.display(), b.display()));
    let v = ok(&e, "duplicates", json!([1_000_000]));
    let g = arr(&v).iter().find(|g| arr(&g["files"]).iter().any(|f| f["path"].as_str().unwrap().contains("test merge"))).expect("the pair is found");
    let second = arr(&g["files"]).iter().find(|f| f["name"] == "second.bin").unwrap()["id"].as_u64().unwrap();
    let before = fs::read(&b).unwrap();
    let merge = ok(&e, "asMerge", json!([[second]]));
    let (p, r) = run(&e, arr(&merge).iter().map(|i| i[1].as_u64().unwrap()).collect(), "Merge test");
    assert_eq!((p["by"]["merge"]["count"].clone(), r["failed"].clone()), (json!(1), json!([])), "{r}");
    assert!(a.exists() && fs::read(&b).unwrap() == before);
    let (x, y) = (attrs::one(&a).unwrap(), attrs::one(&b).unwrap());
    println!("{x:?}\n{y:?}");
    // What makes the second file its own stays its own.
    assert_eq!(sh(&format!("stat -f %Lp '{}'; xattr -p test.note '{}'; stat -f %Sm -t %Y '{}'", b.display(), b.display(), b.display())), "640\nhello\n2020");
    let m = &walk::measure(&[d.0.clone()], &e.pace)[0];
    assert!(m.free < 35_000_000, "both share one copy: {}", m.free);
    // Found again, they are reported as shared: there is nothing left to gain.
    let v = ok(&e, "duplicates", json!([1_000_000]));
    if let Some(g) = arr(&v).iter().find(|g| arr(&g["files"]).iter().any(|f| f["path"].as_str().unwrap().contains("test merge"))) {
        assert_eq!(g["shared"], true, "{g}");
    }
}

#[test]
fn a_file_in_use_stays() {
    let Some(e) = real() else { return };
    let (busy, idle) = (Dir::new("Library/Caches/test.brightwork.busy"), Dir::new("Library/Caches/test.brightwork.idle"));
    let f = busy.put("open.db", 3_000_000, 13);
    idle.put("old.db", 3_000_000, 17);
    let mut reader = Command::new("/usr/bin/tail").arg("-f").arg(&f).stdout(std::process::Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let v = ok(&e, "junk", json!([]));
    let all: Vec<Value> = arr(&v["groups"]).iter().flat_map(|g| arr(&g["rows"]).clone()).flat_map(|r| arr(&r["items"]).clone()).collect();
    let id = |n: &str| all.iter().find(|i| i["path"].as_str().unwrap().ends_with(n)).map(|i| i["id"].as_u64().unwrap());
    let (b, i) = (id("test.brightwork.busy"), id("test.brightwork.idle").expect("the idle cache is offered"));
    if let Some(b) = b {
        let p = ok(&e, "prepare", json!([[b, i]]));
        assert_eq!((p["count"].clone(), p["kept"][0]["reason"].clone()), (json!(1), json!("A program is using it right now")), "{p}");
    }
    reader.kill().unwrap();
    let _ = reader.wait();
}

/// The whole way, with everything the build machine has collected: clean, undo, clean again, and look at the disk.
#[test]
fn a_real_clean_can_be_undone_and_then_frees_what_it_promised() {
    let Some(e) = real() else { return };
    // Something of a known size, so that the numbers mean something on a clean machine too.
    let d = Dir::new("Library/Caches/test.brightwork.big");
    d.put("a.bin", 400_000_000, 19);
    fs::create_dir_all(d.0.join("locked/inner")).unwrap();
    fs::write(d.0.join("locked/inner/x"), b"x").unwrap();
    sh(&format!("chmod -R a-w '{}'", d.0.join("locked").display()));
    let ticked = |v: &Value| -> Vec<u64> { arr(&v["groups"]).iter().flat_map(|g| arr(&g["rows"]).clone()).filter(|r| r["tick"] == true || r["name"].as_str().unwrap().to_lowercase().contains("brightwork") || r["key"].as_str().unwrap_or("").contains("test.brightwork")).flat_map(|r| arr(&r["items"]).clone()).map(|i| i["id"].as_u64().unwrap()).collect() };
    let v = ok(&e, "junk", json!([]));
    for g in arr(&v["groups"]) {
        println!("{:>14}  {}", g["size"].to_string(), g["title"]);
        for r in arr(&g["rows"]).iter().take(40) {
            println!("{:>14}    [{}] {} ({})", r["size"].to_string(), if r["tick"] == true { "x" } else { " " }, r["name"], r["key"]);
        }
    }
    let (p, r) = run(&e, ticked(&v), "Real clean");
    println!("plan: {} items, {} bytes; kept {:?}", p["count"], p["bytes"], arr(&p["kept"]).iter().map(|k| format!("{}: {}", k["name"], k["reason"])).collect::<Vec<_>>());
    println!("failed: {}", r["failed"]);
    assert!(!d.0.exists() && r["undo"].is_string());
    let u = ok(&e, "undo", json!([r["undo"]]));
    println!("undone: {u}");
    assert!(d.0.join("a.bin").exists() && d.0.join("locked/inner/x").exists() && u["lost"] == 0, "{u}");

    let v = ok(&e, "junk", json!([]));
    let (p, r) = run(&e, ticked(&v), "Real clean");
    let before = e.free_space();
    ok(&e, "purge", json!([r["undo"]]));
    std::thread::sleep(std::time::Duration::from_secs(3));
    let gained = e.free_space().saturating_sub(before);
    println!("promised {} and the disk gained {gained}", p["bytes"]);
    assert!(gained as f64 > 380_000_000.0, "{gained}");
    sh(&format!("chmod -R u+w '{}' 2>/dev/null", d.0.display()));
}

#[test]
fn macos_answers_about_apps_signatures_icons_and_itself() {
    let Some(e) = real() else { return };
    assert!(mac::running_apps().unwrap().iter().any(|a| a.bundle == "com.apple.finder"), "Finder is running");
    use brightwork_engine::apps::checked_signature;
    for p in ["/bin/sleep", "/System/Applications/Calculator.app"] {
        let s = checked_signature(&PathBuf::from(p));
        println!("{p}: {s:?}");
        assert!(s.apple && !s.doubtful, "Apple made {p}: {s:?}");
    }
    // This test program carries only the linker's own signature.
    let me = checked_signature(&std::env::current_exe().unwrap());
    assert!(!me.apple && me.signer.is_empty(), "{me:?}");
    let png = mac::icon(&PathBuf::from("/System/Applications/Calculator.app"), 64.0).unwrap();
    assert!(png.starts_with(b"\x89PNG") && png.len() > 1000);
    let v = ok(&e, "live", json!([]));
    println!("live: {v}");
    assert!(v["disk"]["free"].as_u64().unwrap() > 0 && v["mem"]["total"].as_u64().unwrap() > 1 << 30);
    println!("health: {}", ok(&e, "health", json!([])));
    let a = ok(&e, "activity", json!([]));
    assert!(arr(&a).iter().any(|x| x["memory"].as_u64().unwrap() > 1_000_000));
    // An app that is open can be asked to quit.
    sh("open -g -a TextEdit");
    std::thread::sleep(std::time::Duration::from_secs(4));
    if mac::running_apps().unwrap().iter().any(|a| a.bundle == "com.apple.TextEdit") {
        println!("quit TextEdit: {:?}", e.call("quit", &[json!("com.apple.TextEdit")], &|_| {}));
        assert!(!mac::running_apps().unwrap().iter().any(|a| a.bundle == "com.apple.TextEdit"));
    }
}

#[test]
fn apples_malware_rules_work() {
    let Some(e) = real() else { return };
    let v = ok(&e, "malware", json!([false]));
    println!("malware: {} rules, {} unused, {} files, version {}, hits {}", v["rules"], v["unused"], v["checked"], v["version"], v["items"]);
    println!("{}", ok(&e, "security", json!([])));
    assert!(v["rules"].as_u64().unwrap() > 100 && v["version"].as_i64().unwrap() > 1000, "{v}");
    assert!(v["unused"].as_u64().unwrap() * 10 < v["rules"].as_u64().unwrap(), "most rules are used");
    assert_eq!(v["items"], json!([]), "a clean Mac is called clean");
}

#[test]
fn a_startup_item_can_be_switched_off_on_and_removed() {
    let Some(e) = real() else { return };
    let f = PathBuf::from(std::env::var("HOME").unwrap()).join("Library/LaunchAgents/test.brightwork.agent.plist");
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(&f, r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>Label</key><string>test.brightwork.agent</string><key>ProgramArguments</key><array><string>/bin/sleep</string><string>3000</string></array><key>RunAtLoad</key><true/></dict></plist>"#).unwrap();
    let find = || arr(&ok(&e, "startup", json!([]))).iter().find(|i| i["label"] == "test.brightwork.agent").cloned();
    let i = find().expect("it is listed");
    println!("{i}");
    assert_eq!(ok(&e, "startupSwitch", json!([i["id"], false])), false);
    let i = find().unwrap();
    assert_eq!(i["on"], false, "{i}");
    assert_eq!(ok(&e, "startupSwitch", json!([i["id"], true])), true);
    let i = find().unwrap();
    assert_eq!(i["on"], true, "{i}");
    let (_, r) = run(&e, vec![i["id"].as_u64().unwrap()], "Startup test");
    assert_eq!(r["failed"], json!([]));
    assert!(!f.exists() && find().is_none());
    assert!(!sh("launchctl list").contains("test.brightwork.agent"), "it no longer runs");
}

/// A real app: installed, opened once, removed with everything it left, and brought back.
#[test]
fn a_real_app_goes_completely_and_comes_back() {
    let Some(e) = real() else { return };
    println!("{}", sh("HOMEBREW_NO_AUTO_UPDATE=1 /opt/homebrew/bin/brew install --cask rectangle 2>&1 | tail -3"));
    let app = PathBuf::from("/Applications/Rectangle.app");
    if !app.exists() {
        println!("Homebrew could not install the app, so there is nothing to test");
        return;
    }
    let lib = PathBuf::from(std::env::var("HOME").unwrap()).join("Library");
    let prefs = lib.join("Preferences/com.knollsoft.Rectangle.plist");
    sh("xattr -dr com.apple.quarantine /Applications/Rectangle.app; open -g /Applications/Rectangle.app; sleep 7");
    println!("open: {}", mac::processes().iter().any(|p| p.path.starts_with(&app)));
    let find = || arr(&ok(&e, "apps", json!([]))).iter().find(|a| a["name"] == "Rectangle").cloned().expect("it is listed");
    // While it is open it stays.
    let p = ok(&e, "prepare", json!([[find()["id"]]]));
    println!("while open: {} can go, kept {}", p["count"], p["kept"]);
    println!("quit: {:?}", e.call("quit", &[json!("com.knollsoft.Rectangle")], &|_| {}));
    sh("pkill -x Rectangle; sleep 1; defaults write com.knollsoft.Rectangle test 1; mkdir -p ~/Library/Caches/com.knollsoft.Rectangle; echo x > ~/Library/Caches/com.knollsoft.Rectangle/x; sleep 1");

    let a = find();
    println!("{a}\nsizes: {}", ok(&e, "appSizes", json!([])));
    let l = ok(&e, "leftovers", json!([[a["id"]]]));
    let files = arr(&l[0]["files"]);
    println!("made by {}", l[0]["signer"]);
    for f in files {
        println!("  [{}] {} ({}, {})", if f["tick"] == true { "x" } else { " " }, f["path"], f["why"], f["sure"]);
    }
    assert!(files.iter().any(|f| f["name"] == "com.knollsoft.Rectangle.plist" && f["tick"] == true));
    assert!(files.iter().all(|f| f["path"].as_str().unwrap().to_lowercase().contains("rectangle")), "nothing of another app");
    let mut ids: Vec<u64> = files.iter().filter(|f| f["tick"] == true && f["admin"] != true).map(|f| f["id"].as_u64().unwrap()).collect();
    ids.push(a["id"].as_u64().unwrap());
    let (p, r) = run(&e, ids, "Uninstall test");
    println!("kept {} failed {}", p["kept"], r["failed"]);
    assert_eq!((p["kept"].clone(), r["failed"].clone()), (json!([]), json!([])));
    assert!(!app.exists() && !prefs.exists() && !lib.join("Caches/com.knollsoft.Rectangle").exists());
    let h = ok(&e, "history", json!([]));
    let b = ok(&e, "putBack", json!([h["items"][0]["id"]]));
    println!("back: {b}");
    assert_eq!(b["problem"], Value::Null, "whatever can go can also come back");
    assert!(app.exists() && prefs.exists(), "{b}");
    assert!(sh("codesign --verify --strict /Applications/Rectangle.app && echo intact") == "intact", "the app is still in one piece");

    // Once more, as if it came from the App Store: such apps belong to the system, and coming back takes the password.
    sh("sudo -n security authorizationdb write system.privilege.admin allow");
    if sh("perl -e 'alarm 15; exec @ARGV' osascript -e 'do shell script \"id -u\" with administrator privileges'") == "0" {
        let id = find()["id"].as_u64().unwrap();
        run(&e, vec![id], "Store test");
        let h = ok(&e, "history", json!([]));
        let at = h["items"][0]["items"][0]["trash"].as_str().unwrap().to_string();
        sh(&format!("sudo -n chown -R root:wheel '{at}'"));
        println!("back with the password: {}", ok(&e, "putBack", json!([h["items"][0]["id"]])));
        assert!(app.exists());
        sh("sudo -n rm -rf /Applications/Rectangle.app");
    }
}

/// The way with an administrator's password. Nobody can type one here, so the build machine is told to allow it without
/// asking. Everything after that is the real way.
#[test]
fn a_system_file_goes_and_comes_back_as_it_was() {
    use std::os::unix::fs::MetadataExt;
    let Some(e) = real() else { return };
    sh("sudo -n security authorizationdb write system.privilege.admin allow");
    let id = sh("perl -e 'alarm 15; exec @ARGV' osascript -e 'do shell script \"id -u\" with administrator privileges'");
    if id != "0" {
        println!("this machine asks for a password ({id}), so there is nothing to test");
        return;
    }
    let p = PathBuf::from("/Library/PreferencePanes/BrightworkTest.prefPane");
    sh("sudo -n mkdir -p /Library/PreferencePanes/BrightworkTest.prefPane/Contents; echo '<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>test.brightwork.pane</string></dict></plist>' | sudo -n tee /Library/PreferencePanes/BrightworkTest.prefPane/Contents/Info.plist; sudo -n chown -R root:wheel /Library/PreferencePanes/BrightworkTest.prefPane");
    let v = ok(&e, "extensions", json!([]));
    let i = arr(&v).iter().find(|i| i["name"] == "BrightworkTest").expect("the plug-in is listed").clone();
    assert_eq!(i["admin"], true, "{i}");
    let (plan, r) = run(&e, vec![i["id"].as_u64().unwrap()], "System test");
    println!("{}\n{r}", plan["by"]);
    assert_eq!((plan["by"]["admin"]["count"].clone(), r["failed"].clone(), p.exists()), (json!(1), json!([]), false));
    let h = ok(&e, "history", json!([]));
    let at = PathBuf::from(h["items"][0]["items"][0]["trash"].as_str().unwrap());
    // In the Trash it is yours, so that it can be emptied without the password.
    assert_eq!(fs::metadata(at.join("Contents/Info.plist")).unwrap().uid(), unsafe { libc::getuid() });
    println!("back: {}", ok(&e, "putBack", json!([h["items"][0]["id"]])));
    assert!(p.join("Contents/Info.plist").exists() && !at.exists());
    assert_eq!((fs::metadata(&p).unwrap().uid(), fs::metadata(&p).unwrap().gid()), (0, 0), "it belongs to the system again");
    sh("sudo -n rm -rf /Library/PreferencePanes/BrightworkTest.prefPane");
}

#[test]
fn login_items_can_be_read() {
    let Some(e) = real() else { return };
    println!("{:?}", e.call("loginItems", &[], &|_| {}));
}

#[test]
fn damaged_pictures_are_skipped() {
    let Some(e) = real() else { return };
    let d = Dir::new("Pictures/Brightwork test damage");
    let icon = mac::icon(&PathBuf::from("/System/Applications/Maps.app"), 512.0).unwrap();
    fs::write(d.0.join("empty.jpg"), b"").unwrap();
    fs::write(d.0.join("text.heic"), "not a picture ".repeat(4000)).unwrap();
    fs::write(d.0.join("cut.png"), &icon[..icon.len() / 3]).unwrap();
    fs::write(d.0.join("head only.png"), &icon[..40]).unwrap();
    d.put("noise.jpeg", 300_000, 23);
    fs::create_dir(d.0.join("folder.png")).unwrap();
    std::os::unix::fs::symlink("/nowhere.jpg", d.0.join("link.jpg")).unwrap();
    for f in fs::read_dir(&d.0).unwrap().flatten() {
        println!("{:?}: {}", f.file_name(), mac::picture(&f.path(), 8, 8).is_some());
        let _ = e.call("thumb", &[json!(f.path())], &|_| {});
        let _ = e.call("icon", &[json!(f.path())], &|_| {});
    }
    ok(&e, "similar", json!([]));
}

#[test]
fn pictures_are_read_by_macos_itself() {
    let Some(e) = real() else { return };
    let d = Dir::new("Pictures/Brightwork test pictures");
    // The same picture as HEIC and as a smaller JPEG, made from an icon that is on every Mac.
    let src = d.0.join("a.png");
    fs::write(&src, mac::icon(&PathBuf::from("/System/Applications/Maps.app"), 512.0).unwrap()).unwrap();
    println!("{}", sh(&format!("cd '{}' && sips -s format heic a.png --out big.heic; sips -s format jpeg -Z 300 a.png --out small.jpg; rm a.png; ls -l", d.0.display())));
    let v = ok(&e, "similar", json!([]));
    let g = arr(&v["groups"]).iter().find(|g| arr(&g["files"]).iter().any(|f| f["path"].as_str().unwrap().contains("test pictures"))).unwrap_or_else(|| panic!("{v}"));
    assert_eq!(arr(&g["files"]).len(), 2, "{g}");
    assert!(ok(&e, "thumb", json!([g["files"][0]["file"]])).as_str().unwrap().starts_with("data:image/"));
}
