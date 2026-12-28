//! Runs the engine against a fake Mac and checks what it offers, what it removes, and above all what it leaves alone.

#[path = "../dev/fixture.rs"]
mod fixture;

use brightwork_engine::{ctx::Ctx, Engine};
use fixture::{build, FakeMac};
use serde_json::{json, Value};
use std::fs;

fn start(tag: &str) -> (FakeMac, Engine) {
    let m = build(tag);
    let e = Engine::new(Ctx::fake(&m.root));
    (m, e)
}
fn call(e: &Engine, name: &str, a: Value) -> Result<Value, String> {
    e.call(name, a.as_array().unwrap(), &|_| {})
}
fn ok(e: &Engine, name: &str, a: Value) -> Value {
    call(e, name, a).unwrap_or_else(|x| panic!("{name}: {x}"))
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}
/// Shows the plan, then runs it, like the screen does.
fn remove(e: &Engine, ids: Vec<u64>) -> (Value, Value) {
    let p = ok(e, "prepare", json!([ids]));
    if p["count"] == 0 {
        return (p, Value::Null);
    }
    let r = ok(e, "execute", json!([p["token"], p["count"], p["bytes"], "Test"]));
    (p, r)
}
/// Every row of a junk scan: (group, row).
fn rows(v: &Value) -> Vec<(String, Value)> {
    arr(&v["groups"]).iter().flat_map(|g| arr(&g["rows"]).iter().map(move |r| (g["id"].as_str().unwrap().to_string(), r.clone()))).collect()
}
fn ids(r: &Value) -> Vec<u64> {
    arr(&r["items"]).iter().map(|i| i["id"].as_u64().unwrap()).collect()
}
fn row(v: &Value, name: &str) -> Value {
    rows(v).into_iter().find(|(_, r)| r["name"] == name).unwrap_or_else(|| panic!("no row {name} in {:?}", rows(v).iter().map(|r| r.1["name"].clone()).collect::<Vec<_>>())).1
}

#[test]
fn cleaning_offers_what_is_safe_and_undo_brings_it_back() {
    let (m, e) = start("junk");
    let v = ok(&e, "junk", json!([]));
    let all = rows(&v);
    let paths: Vec<String> = all.iter().flat_map(|(_, r)| arr(&r["items"]).iter().map(|i| i["path"].as_str().unwrap().to_string()).collect::<Vec<_>>()).collect();

    // Real work in cache folders, and things that belong to macOS or security tools, are not even offered.
    for never in ["Adobe", "rclone", "LocalHistory", "mcp-chrome", "virtualenvs", "com.apple.bird", "CloudKit", "crowdstrike", ".cache/zsh", "com.apple.Notes", "precious", "photos/target", "busy-site", "fresh"] {
        assert!(!paths.iter().any(|p| p.contains(never)), "{never} was offered: {paths:?}");
    }
    assert_eq!(row(&v, "Paint")["tick"], true);
    assert_eq!(row(&v, "Google Chrome")["tick"], true);
    assert_eq!(row(&v, "Viewer")["what"], "Copies made by an app or tool that Brightwork does not know by name.");
    for unticked in ["SomeTool", "npm", "Homebrew downloads", "JetBrains editors", "Your Trash", "Paint.dmg", "Sam's iPhone", "Downloaded aerial wallpapers", "tiny:latest", "old-site", "Install macOS Tahoe", "Chrome's built-in AI model"] {
        assert_eq!(row(&v, unticked)["tick"], false, "{unticked}");
    }
    // Chat keeps its caches in two places. They are one row, without the tiny one, and its settings are not in it.
    let chat = row(&v, "Chat");
    assert_eq!(arr(&chat["items"]).len(), 3);
    assert!(!paths.iter().any(|p| p.contains("Local Storage")));
    // A model's size counts only the parts no other model uses.
    assert_eq!(row(&v, "tiny:latest")["size"], 900 * 1024);
    // Nothing is counted twice: no offered path lies inside another.
    for a in &paths {
        assert!(!paths.iter().any(|b| b != a && b.starts_with(&format!("{a}/"))), "{a} contains another offered path");
    }

    let ticked: Vec<u64> = all.iter().filter(|(_, r)| r["tick"] == true).flat_map(|(_, r)| ids(r)).collect();
    let (p, r) = remove(&e, ticked);
    assert_eq!(p["kept"], json!([]), "{p}");
    assert_eq!(r["failed"], json!([]));
    assert_eq!(p["bytes"], v["ready"]);
    assert!(!m.lib("Caches/com.acme.paint").exists() && !m.home("Downloads/film.mp4.crdownload").exists());
    for stays in ["Caches/Adobe/AutoRecover/poster.psd", "Caches/rclone/vfs/waiting.mov", "Caches/JetBrains/IdeaIC2026.1/LocalHistory/changes", "Application Support/Chat/Local Storage/keep", "Application Support/Google/Chrome/Default/Login Data", "Application Support/Google/Chrome/Default/Bookmarks", "Containers/com.writer.notes/Data/Documents/novel.txt", "Containers/com.writer.notes/Data/Library/Caches"] {
        assert!(m.lib(stays).exists(), "{stays} is gone");
    }

    // The app made its folder again in the meantime. Undo still works.
    fs::create_dir_all(m.lib("Caches/com.acme.paint")).unwrap();
    let u = ok(&e, "undo", json!([r["undo"]]));
    assert_eq!((u["lost"].clone(), u["problem"].clone()), (json!(0), Value::Null), "{u}");
    assert_eq!(u["back"].as_u64().unwrap() as usize, arr(&r["done"]).len());
    assert_eq!(fs::metadata(m.lib("Caches/com.acme.paint/a.bin")).unwrap().len(), 4000 * 1024);
    assert!(m.lib("Containers/com.writer.notes/Data/Library/Caches/thumbs/x").exists());
    // The half-finished download went to the Trash in the same clean. Undo means everything, so it is back too.
    assert!(m.home("Downloads/film.mp4.crdownload").exists() && !m.home(".Trash/film.mp4.crdownload").exists());
    assert_eq!(ok(&e, "history", json!([]))["items"], json!([]));
    assert!(call(&e, "undo", json!([r["undo"]])).is_err(), "undo works once");
}

#[test]
fn what_undo_cannot_bring_back_stays_in_the_history() {
    let (m, e) = start("half");
    let v = ok(&e, "junk", json!([]));
    let some: Vec<u64> = rows(&v).iter().filter(|(_, r)| r["name"] == "Paint" || r["name"] == "Unfinished downloads").flat_map(|(_, r)| ids(r)).collect();
    let (p, r) = remove(&e, some);
    assert_eq!((p["by"]["clear"]["count"].clone(), p["by"]["trash"]["count"].clone()), (json!(1), json!(1)), "{p}");
    // The download was started again, so its old place is taken.
    m.put("Users/me/Downloads/film.mp4.crdownload", b"new");
    let u = ok(&e, "undo", json!([r["undo"]]));
    assert_eq!((u["back"].clone(), u["problem"].clone()), (json!(1), json!("Something else is in its old place now")));
    assert!(m.lib("Caches/com.acme.paint/a.bin").exists() && fs::read(m.home("Downloads/film.mp4.crdownload")).unwrap() == b"new");
    // Its old half is still in the Trash, and the history knows where it belongs.
    let h = ok(&e, "history", json!([]));
    assert_eq!((h["items"][0]["can"].clone(), h["items"][0]["freed"].clone()), (json!(1), json!(0)), "{h}");
    fs::remove_file(m.home("Downloads/film.mp4.crdownload")).unwrap();
    assert_eq!(ok(&e, "putBack", json!([h["items"][0]["id"]]))["back"], 1);
}

#[test]
fn purging_gives_the_space_back() {
    let (m, e) = start("purge");
    let v = ok(&e, "junk", json!([]));
    let (_, r) = remove(&e, ids(&row(&v, "Paint")));
    let hold = m.lib("Application Support/Brightwork/Undo").join(r["undo"].as_str().unwrap());
    assert!(hold.join("moves.json").exists());
    ok(&e, "purge", json!([r["undo"]]));
    assert!(!hold.exists() && !m.lib("Caches/com.acme.paint").exists());
    for bad in ["../../x", "", "a", "1/2"] {
        assert!(call(&e, "purge", json!([bad])).is_err(), "{bad}");
    }
}

#[test]
fn a_plan_runs_once_and_only_as_shown() {
    let (m, e) = start("plan");
    let v = ok(&e, "junk", json!([]));
    let p = ok(&e, "prepare", json!([ids(&row(&v, "Paint"))]));
    for (n, b) in [(json!(99), p["bytes"].clone()), (p["count"].clone(), json!(1))] {
        assert!(call(&e, "execute", json!([p["token"], n, b, ""])).is_err());
        assert!(m.lib("Caches/com.acme.paint").exists());
        ok(&e, "prepare", json!([ids(&row(&v, "Paint"))]));
    }
    // An old plan is worthless once a new one was made.
    let old = ok(&e, "prepare", json!([ids(&row(&v, "Paint"))]));
    ok(&e, "junk", json!([]));
    assert!(call(&e, "execute", json!([old["token"], old["count"], old["bytes"], ""])).is_err());
    assert!(m.lib("Caches/com.acme.paint").exists());
}

#[test]
fn what_changed_since_the_scan_stays() {
    let (m, e) = start("changed");
    let v = ok(&e, "large", json!([25_000_000]));
    assert_eq!(arr(&v).iter().map(|f| f["name"].as_str().unwrap()).collect::<Vec<_>>(), ["trip.mov", "party.mov"]);
    let id = |n: usize| v[n]["id"].as_u64().unwrap();
    m.file("Users/me/Movies/party.mov", 30_001, 0);
    // A folder on the way was swapped for a link to somewhere else.
    let (p, _) = remove(&e, vec![id(1)]);
    assert_eq!(p["count"], 0);
    assert!(p["kept"][0]["reason"].as_str().unwrap().contains("changed"));
    let (_, r) = remove(&e, vec![id(0)]);
    assert_eq!(r["trashed"], v[0]["free"]);
    assert!(!m.home("Movies/trip.mov").exists() && m.home(".Trash/trip.mov").exists());

    // The history puts it back, and says so.
    let h = ok(&e, "history", json!([]));
    assert_eq!((h["items"][0]["can"].clone(), h["items"][0]["title"].clone()), (json!(1), json!("Test")));
    assert_eq!(ok(&e, "putBack", json!([h["items"][0]["id"], 0]))["back"], 1);
    assert!(m.home("Movies/trip.mov").exists());
    assert!(call(&e, "putBack", json!([h["items"][0]["id"], 0])).is_err() || ok(&e, "history", json!([]))["items"][0]["can"] == 0);
}

#[test]
fn history_never_overwrites_and_is_not_trusted() {
    let (m, e) = start("history");
    let v = ok(&e, "large", json!([25_000_000]));
    remove(&e, vec![v[0]["id"].as_u64().unwrap()]);
    fs::write(m.home("Movies/trip.mov"), b"a new film").unwrap();
    let h = ok(&e, "history", json!([]));
    assert!(call(&e, "putBack", json!([h["items"][0]["id"], 0])).unwrap_err().contains("Something else"));
    assert_eq!(fs::read(m.home("Movies/trip.mov")).unwrap(), b"a new film");
    // Somebody edits the history to make Brightwork move another file.
    let f = m.lib("Application Support/Brightwork/history.json");
    let t = fs::read_to_string(&f).unwrap().replace(m.home(".Trash/trip.mov").to_str().unwrap(), m.home("Documents/report.pdf").to_str().unwrap()).replace("Movies/trip.mov", "stolen.pdf");
    fs::write(&f, t).unwrap();
    assert!(call(&e, "putBack", json!([h["items"][0]["id"], 0])).is_err());
    assert!(m.home("Documents/report.pdf").exists() && !m.home("stolen.pdf").exists());
}

#[test]
fn duplicates_always_leave_a_copy_and_merging_loses_nothing() {
    let (m, e) = start("dupes");
    let v = ok(&e, "duplicates", json!([1_000_000]));
    // No hard links and nothing from inside a photo library.
    assert_eq!(arr(&v).len(), 1, "{v}");
    let files = arr(&v[0]["files"]);
    assert_eq!(files.iter().map(|f| f["name"].as_str().unwrap()).collect::<Vec<_>>(), ["report.pdf", "report copy.pdf", "report (1).pdf"]);
    let all: Vec<u64> = files.iter().map(|f| f["id"].as_u64().unwrap()).collect();
    let (_, r) = remove(&e, all.clone());
    assert_eq!((r["done"].clone(), arr(&r["failed"]).len()), (json!([]), 3));

    // Merging keeps every file, its content and its date.
    let before = fs::metadata(m.home("Desktop/report copy.pdf")).unwrap().modified().unwrap();
    let want = fs::read(m.home("Documents/report.pdf")).unwrap();
    let pairs = ok(&e, "asMerge", json!([[all[1]]]));
    assert_eq!((arr(&pairs).len(), pairs[0][0].clone()), (1, json!(all[1])));
    let (p, r) = remove(&e, vec![pairs[0][1].as_u64().unwrap()]);
    assert_eq!((p["by"]["merge"]["count"].clone(), r["failed"].clone()), (json!(1), json!([])));
    assert_eq!(fs::read(m.home("Desktop/report copy.pdf")).unwrap(), want);
    assert_eq!(fs::metadata(m.home("Desktop/report copy.pdf")).unwrap().modified().unwrap(), before);
    assert!(fs::read_dir(m.home("Desktop")).unwrap().count() == 1, "a temporary file was left behind");

    // The copy that would stay was edited after the scan. Then nothing goes.
    let v = ok(&e, "duplicates", json!([1_000_000]));
    let f = arr(&v[0]["files"]);
    fs::write(m.home("Documents/report.pdf"), b"edited").unwrap();
    fs::write(m.home("Desktop/report copy.pdf"), b"edited too").unwrap();
    let (_, r) = remove(&e, vec![f[2]["id"].as_u64().unwrap()]);
    assert_eq!(r["done"], json!([]), "the last good copy was removed");
    assert!(m.home("Downloads/report (1).pdf").exists());
}

#[test]
fn uninstalling_takes_what_belongs_to_the_app_and_nothing_else() {
    let (m, e) = start("apps");
    let apps = ok(&e, "apps", json!([]));
    let find = |n: &str| arr(&apps).iter().find(|a| a["name"] == n).cloned();
    assert!(find("Safari").is_none(), "parts of macOS are not listed");
    assert_eq!(find("Falcon").unwrap()["uninstaller"], "CrowdStrike");
    let paint = find("Paint").unwrap()["id"].as_u64().unwrap();
    let l = ok(&e, "leftovers", json!([[paint]]));
    let files = arr(&l[0]["files"]);
    let name = |f: &Value| f["name"].as_str().unwrap().to_string();
    let mut sure: Vec<String> = files.iter().filter(|f| f["tick"] == true).map(name).collect();
    sure.sort();
    assert_eq!(sure, ["ABCDE12345.com.acme.paint", "Paint", "Paint", "Paint", "Paint-2026-11-02-101010.ips", "com.acme.paint", "com.acme.paint", "com.acme.paint", "com.acme.paint.helper", "com.acme.paint.plist", "helper-of-somebody.plist"]);
    for f in files {
        assert!(!["com.acme.paint.beta.plist", "com.acme.painter.plist"].contains(&name(f).as_str()), "belongs to another app: {f}");
        assert!(!f["why"].as_str().unwrap().is_empty());
    }
    // What you made with an app is pointed out and not ticked.
    let notes = ok(&e, "leftovers", json!([[find("Notes Pro").unwrap()["id"]]]));
    let c = arr(&notes[0]["files"]).iter().find(|f| f["place"] == "App data").unwrap();
    assert_eq!((c["tick"].clone(), c["holds"].clone()), (json!(false), json!("documents you made with it")));
    let vault = ok(&e, "leftovers", json!([[find("Vault").unwrap()["id"]]]));
    assert_eq!(vault[0]["files"][0]["holds"], "passwords");

    let l = ok(&e, "leftovers", json!([[paint]]));
    let mut ids: Vec<u64> = arr(&l[0]["files"]).iter().filter(|f| f["tick"] == true).map(|f| f["id"].as_u64().unwrap()).collect();
    ids.push(paint);
    let (p, r) = remove(&e, ids);
    assert_eq!((p["kept"].clone(), r["failed"].clone()), (json!([]), json!([])));
    // Its cache in macOS's temporary folder is cleared; everything else goes to the Trash.
    assert_eq!((p["by"]["admin"]["count"].clone(), p["by"]["clear"]["count"].clone()), (json!(2), json!(1)));
    assert!(!m.root.join("private/var/folders/ab/cd/C/com.acme.paint").exists());
    assert!(!m.root.join("Applications/Paint.app").exists() && !m.root.join("Library/PrivilegedHelperTools/com.acme.paint.helper").exists());
    assert!(m.root.join("Applications/Paint Beta.app").exists() && m.lib("Preferences/com.acme.paint.beta.plist").exists() && m.lib("Preferences/com.acme.painter.plist").exists());

    // An app dragged to the Trash by hand is noticed, and what it left is found. One that Brightwork removed is not.
    assert_eq!(ok(&e, "trashedApps", json!([])), json!([]));
    std::fs::rename(m.root.join("Applications/Chat.app"), m.home(".Trash/Chat.app")).unwrap();
    assert_eq!(arr(&ok(&e, "trashedApps", json!([])))[0]["name"], "Chat");
    assert!(!arr(&ok(&e, "trashedLeftovers", json!(["com.talk.chat"]))[0]["files"]).is_empty());
    let h = ok(&e, "history", json!([]));
    assert!(!m.root.join("Library/Application Support/Paint").exists());
    let back = ok(&e, "putBack", json!([h["items"][0]["id"]]));
    assert!(m.root.join("Applications/Paint.app").exists() && m.lib("Preferences/com.acme.paint.plist").exists(), "{back}");
    // System folders come back too, except what would run with full rights: any program could have changed it meanwhile.
    assert!(m.root.join("Library/Application Support/Paint").exists() && !m.root.join("Library/PrivilegedHelperTools/com.acme.paint.helper").exists());
    assert!(back["problem"].as_str().unwrap().contains("only its installer can bring it back"), "{back}");
    assert_eq!(ok(&e, "history", json!([]))["items"][0]["can"], 1);
}

#[test]
fn a_second_copy_in_the_trash_does_not_cost_the_installed_app_its_files() {
    let (m, e) = start("copy");
    ok(&e, "apps", json!([]));
    // Installed after the list was made, and a second copy thrown away.
    for at in ["Applications/Late.app", "Users/me/.Trash/Late.app"] {
        m.put(format!("{at}/Contents/Info.plist"), fixture::plist("<key>CFBundleIdentifier</key><string>com.late.app</string><key>CFBundleName</key><string>Late</string>").as_bytes());
    }
    m.file("Users/me/Library/Preferences/com.late.app.plist", 4, 1);
    assert_eq!(ok(&e, "trashedApps", json!([])), json!([]));
    assert!(call(&e, "trashedLeftovers", json!(["com.late.app"])).is_err());
    fs::remove_dir_all(m.root.join("Applications/Late.app")).unwrap();
    assert_eq!(arr(&ok(&e, "trashedApps", json!([]))).len(), 1);

    // Two copies are installed and one is removed: what both share stays.
    let apps = ok(&e, "apps", json!([]));
    m.put("Users/me/Applications/Paint.app/Contents/Info.plist", fixture::plist("<key>CFBundleIdentifier</key><string>com.acme.paint</string><key>CFBundleName</key><string>Paint</string>").as_bytes());
    let id = arr(&apps).iter().find(|a| a["name"] == "Paint").unwrap()["id"].clone();
    let l = ok(&e, "leftovers", json!([[id]]));
    let ticked: Vec<&Value> = arr(&l[0]["files"]).iter().filter(|f| f["tick"] == true).collect();
    assert!(ticked.is_empty(), "{ticked:?}");
}

#[test]
fn the_self_test_passes_leaves_nothing_behind_and_guards_every_removal() {
    let (m, e) = start("selftest");
    let v = ok(&e, "selftest", json!([]));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(arr(&v["checks"]).len(), 8);
    assert_eq!(ok(&e, "history", json!([]))["items"], json!([]));
    assert!(!m.lib("Caches/test.brightwork.selfcheck").exists() && !m.lib("Application Support/Brightwork/Selftest").exists());
    assert!(!fs::read_dir(m.home(".Trash")).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("Brightwork")));
}

#[test]
fn files_come_back_from_the_trash_of_icloud_and_to_homebrew() {
    let (m, e) = start("icloud");
    let at = m.put("Users/me/Library/Mobile Documents/com~apple~CloudDocs/.Trash/letter.pages", b"dear");
    let from = m.home("Documents/letter.pages");
    // Homebrew's record of an app lies outside the home folder and comes back too.
    m.put("Users/me/.Trash/rectangle/2.0/x", b"record");
    let cask = m.root.join("opt/homebrew/Caskroom/rectangle");
    let record = json!({ "name": "rectangle", "path": "", "from": cask, "size": 4, "method": "trash", "trash": m.home(".Trash/rectangle") });
    let item = json!({ "name": "letter.pages", "path": "~/Documents/letter.pages", "from": from, "size": 4, "method": "trash", "trash": at });
    m.put("Users/me/Library/Application Support/Brightwork/history.json", json!([{ "id": "7-7", "time": 1, "title": "x", "freed": 0, "trashed": 4, "count": 1, "items": [item, record] }]).to_string().as_bytes());
    assert_eq!(ok(&e, "putBack", json!(["7-7"])), json!({ "back": 2, "problem": null }));
    assert!(fs::read(from).unwrap() == b"dear" && cask.join("2.0/x").exists());
}

#[test]
fn an_older_brightwork_leaves_nothing_behind() {
    let (m, e) = start("older");
    let own = "Users/me/Library/Application Support/Brightwork";
    for old in ["Code Cache/js/index", "GPUCache/data_0", "Local State", "Preferences", "Network/Cookies"] {
        m.put(format!("{own}/{old}"), b"chromium");
    }
    let elsewhere = m.put("Users/me/Documents/letter.txt", b"dear");
    std::os::unix::fs::symlink(&elsewhere, m.root.join(own).join("SingletonLock")).unwrap();
    m.put(format!("{own}/settings.json"), br#"{"remind_gb":20}"#);
    m.put(format!("{own}/Undo/1-1/moves.json"), b"[]");
    e.forget_old_version();
    let mut left: Vec<String> = fs::read_dir(m.root.join(own)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["Undo", "settings.json"]);
    assert_eq!(fs::read(elsewhere).unwrap(), b"dear");
}

#[test]
fn a_changed_history_cannot_place_files_anywhere() {
    let (m, e) = start("forged");
    m.put("Users/me/.Trash/evil.plist", b"x");
    let at = m.home(".Trash/evil.plist");
    for (n, to) in ["Library/LaunchDaemons/evil.plist", "etc/evil.plist", "Library/Application Support/../../etc/evil.plist", "Library/Preferences/com.apple.evil.plist"].iter().enumerate() {
        let item = json!({ "name": "x", "path": "x", "from": m.root.join(to), "size": 1, "method": "admin", "trash": at, "owner": "0:0; touch /tmp/oops" });
        m.put("Users/me/Library/Application Support/Brightwork/history.json", json!([{ "id": format!("{n}-1"), "time": 1, "title": "x", "freed": 0, "trashed": 1, "count": 1, "items": [item] }]).to_string().as_bytes());
        assert!(e.call("putBack", &[json!(format!("{n}-1"))], &|_| {}).is_err(), "{to}");
        assert!(at.exists() && !m.root.join(to).exists());
    }
}

#[test]
fn an_open_app_is_left_alone() {
    let (m, e) = start("open");
    let _ = &e;
    use brightwork_engine::busy::Busy;
    let b = Busy::with(&["com.talk.chat", "com.google.Chrome.helper"], &[m.lib("Caches/com.acme.paint/a.bin")]);
    assert!(b.app("com.talk.chat") && b.app("com.google.Chrome") && !b.app("com.acme.paint") && !b.app("com.tal"));
    assert!(b.could_own("com.talk.chat") && b.could_own("Chat") && !b.could_own("Paint"));
    assert!(b.inside(&m.lib("Caches/com.acme.paint")) && b.inside(&m.lib("caches/COM.acme.paint")) && !b.inside(&m.lib("Caches/com.acme.pain")));
    // When macOS does not answer, everything counts as in use.
    let u = Busy::unknown();
    assert!(u.app("x.y") && u.could_own("x") && u.inside(&m.root));
}

#[test]
fn leftovers_of_apps_that_are_gone() {
    let (_m, e) = start("orphans");
    let v = ok(&e, "orphans", json!([]));
    let files: Vec<&Value> = arr(&v).iter().flat_map(|g| arr(&g["files"])).collect();
    let mut names: Vec<(String, u64)> = files.iter().map(|f| (f["name"].as_str().unwrap().to_string(), f["sure"].as_u64().unwrap())).collect();
    names.sort();
    // com.acme.painter shares its maker with an installed app, so nothing can be said about it.
    assert_eq!(names, [("com.gone.viewer".to_string(), 3), ("com.gone.viewer".to_string(), 3), ("com.recent.tool".to_string(), 1), ("org.longgone.tool.plist".into(), 3)]);
}

#[test]
fn protection_finds_what_is_wrong() {
    let (m, e) = start("protect");
    let s = ok(&e, "startup", json!([]));
    let level = |l: &str| arr(&s).iter().find(|x| x["label"] == l).unwrap()["level"].as_str().unwrap().to_string();
    assert_eq!((level("com.sneaky"), level("com.missing"), level("com.talk.updater")), ("bad".into(), "warn".into(), "ok".into()));
    assert_eq!(s[0]["label"], "com.sneaky", "the worst comes first");
    assert_eq!(ok(&e, "meddling", json!([]))[0]["state"], "warn");

    // Rules of our own stand in for Apple's.
    let dir = "Library/Apple/System/Library/CoreServices/XProtect.bundle/Contents/Resources";
    m.put(format!("{dir}/XProtect.meta.plist"), fixture::plist("<key>Version</key><integer>5300</integer>").as_bytes());
    assert!(call(&e, "malware", json!([false])).is_err(), "without rules the answer must not be \"clean\"");
    m.put(format!("{dir}/XProtect.yara"), b"private rule Macho { condition: uint32(0) == 0xfeedfacf }\nrule X { meta: description = \"MACOS.TEST\" strings: $a = \"very evil\" condition: Macho and $a }");
    m.put("Applications/Notes Pro.app/Contents/MacOS/extra", b"\xcf\xfa\xed\xfe very evil");
    m.put("Users/me/Downloads/readme.txt", b"very evil, but only text");
    let v = ok(&e, "malware", json!([false]));
    assert_eq!((arr(&v["items"]).len(), v["items"][0]["name"].clone(), v["items"][0]["what"].clone(), v["version"].clone()), (1, json!("Notes Pro.app"), json!("MACOS.TEST"), json!(5300)));

    // Privacy: the history goes, sign-ins and bookmarks stay.
    let p = ok(&e, "privacy", json!([]));
    let g = |n: &str| arr(&p).iter().find(|g| g["name"] == n).cloned().unwrap();
    let ids: Vec<u64> = arr(&g("Chrome")["items"]).iter().chain(arr(&g("Safari")["items"])).chain(arr(&g("Recent items")["items"])).map(|i| i["id"].as_u64().unwrap()).collect();
    let (pl, r) = remove(&e, ids);
    assert_eq!((pl["kept"].clone(), r["failed"].clone()), (json!([]), json!([])));
    let left: Vec<String> = fs::read_dir(m.lib("Application Support/Google/Chrome/Default")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|n| !n.contains("Cache")).collect();
    let mut left = left;
    left.sort();
    assert_eq!(left, ["Bookmarks", "Extensions", "Login Data", "Preferences"]);
    assert!(m.lib("Safari/Bookmarks.plist").exists() && !m.lib("Safari/History.db").exists());

    let x = ok(&e, "browserExtensions", json!([]));
    assert_eq!((x[0]["name"].clone(), x[0]["all"].clone(), x[0]["profile"].clone()), (json!("Coupon Helper"), json!(true), json!("Work")));
}

#[test]
fn the_map_adds_up_and_follows_removals() {
    let (m, e) = start("space");
    let v = ok(&e, "spaceScan", json!([null, false]));
    let sum: u64 = arr(&v["items"]).iter().map(|i| i["size"].as_u64().unwrap()).sum::<u64>() + v["rest"].as_u64().unwrap();
    assert_eq!(v["size"], sum);
    let by = |v: &Value, n: &str| arr(&v["items"]).iter().find(|i| i["name"] == n).cloned().unwrap();
    assert!(by(&v, "Library")["id"].is_null() && by(&v, "Movies")["id"].is_null(), "standard folders stay");
    let movies = ok(&e, "spaceView", json!([m.home("Movies")]));
    let trip = by(&movies, "trip.mov");
    remove(&e, vec![trip["id"].as_u64().unwrap()]);
    let after = ok(&e, "spaceView", json!([m.home("Movies")]));
    assert_eq!(after["size"].as_u64().unwrap(), movies["size"].as_u64().unwrap() - trip["size"].as_u64().unwrap());
    assert!(call(&e, "spaceView", json!(["/etc"])).is_err());
    assert!(call(&e, "spaceScan", json!(["/etc", false])).is_err());
    // A photo library, and a folder that holds one, cannot go from here.
    let pics = ok(&e, "spaceView", json!([m.home("Pictures")]));
    assert!(by(&pics, "Holiday.photoslibrary")["id"].is_null());
}

#[test]
fn making_room_picks_what_is_missed_least() {
    let (_m, e) = start("room");
    ok(&e, "junk", json!([]));
    let small = ok(&e, "room", json!([1_000_000]));
    assert!(small["enough"] == true && arr(&small["picked"]).iter().all(|p| p["after"] == "itself"), "{small}");
    let big = ok(&e, "room", json!([900_000_000]));
    assert_eq!(big["enough"], false);
    let picked: Vec<&str> = arr(&big["picked"]).iter().map(|p| p["name"].as_str().unwrap()).collect();
    for never in ["Your Trash", "Sam's iPhone", "Paint.dmg", "tiny:latest"] {
        assert!(!picked.contains(&never), "{never} was picked");
    }
}

#[test]
fn exclusions_hold_everywhere() {
    let (m, e) = start("excluded");
    ok(&e, "setSettings", json!([{ "exclusions": [m.lib("Caches/com.acme.paint"), m.home("Documents")] }]));
    let v = ok(&e, "junk", json!([]));
    assert!(!rows(&v).iter().any(|(_, r)| r["items"].to_string().contains("Caches/com.acme.paint")));
    assert!(!ok(&e, "duplicates", json!([1_000_000])).to_string().contains("Documents"));
    assert!(call(&e, "setSettings", json!([{ "nonsense": 1 }])).is_err());
}

#[test]
fn downloads_cloud_updates_and_the_rest_answer() {
    let (m, e) = start("rest");
    assert!(arr(&ok(&e, "downloads", json!([]))).iter().any(|d| d["name"] == "Paint.dmg" && d["kind"] == "disk image"));
    assert_eq!(ok(&e, "cloud", json!([]))[0]["name"], "talk.key");
    m.put("Users/me/Library/Application Support/Brightwork/casks.json", br#"[{"token":"chat","version":"9.0","artifacts":[{"app":["Chat.app"]}]}]"#);
    let u = ok(&e, "updates", json!([]));
    assert_eq!((u["items"][0]["name"].clone(), u["items"][0]["to"].clone()), (json!("Chat"), json!("9.0")));
    assert!(call(&e, "brewUpgrade", json!(["anything", false])).is_err());
    assert!(ok(&e, "live", json!([]))["disk"]["total"].as_u64().unwrap() > 0);
    assert!(!arr(&ok(&e, "activity", json!([]))).is_empty());
    let h = ok(&e, "health", json!([]));
    assert_eq!((h["battery"]["capacity"].clone(), h["disk"]["verdict"].clone()), (json!(98), json!("Verified")));
    assert_eq!(arr(&ok(&e, "tasks", json!([]))).len(), 9);
    assert!(call(&e, "runTasks", json!([["dns"]])).is_err());
    assert!(call(&e, "revoke", json!(["Camera", "a.b"])).is_err());
    assert!(call(&e, "nope", json!([])).is_err());
}

#[test]
fn the_guard_says_no() {
    use brightwork_engine::guard::{Guard, How};
    let (m, e) = start("guard");
    let g = Guard::new(&e.ctx, vec![]);
    let no = |p: std::path::PathBuf, how: How| assert!(g.check(&p, how, None).is_err(), "{how:?} {} was allowed", p.display());
    let yes = |p: std::path::PathBuf, how: How| {
        if let Err(x) = g.check(&p, how, None) {
            panic!("{how:?} {}: {x}", p.display())
        }
    };
    for p in ["", "Library", "Documents", ".Trash", "Library/Caches", "Library/Application Support", "Library/Containers/com.writer.notes/Data", "Library/Caches/com.apple.bird", "library/caches/COM.APPLE.BIRD", "Library/Safari/Bookmarks.plist", "Library/Caches/Adobe", "Library/Caches/JetBrains", "Library/Mobile Documents/com~apple~CloudDocs/talk.key"] {
        no(m.home(p), How::Clear);
        no(m.home(p), How::Trash);
    }
    // Only caches and the like can be cleared for good.
    no(m.home("Documents/report.pdf"), How::Clear);
    no(m.lib("Application Support/Paint"), How::Clear);
    yes(m.home("Documents/report.pdf"), How::Trash);
    yes(m.lib("Caches/com.acme.paint"), How::Clear);
    yes(m.lib("Safari/History.db"), How::Clear);
    // Tricks with paths.
    no(m.home("Library/Caches/../../Documents/report.pdf"), How::Clear);
    no(m.root.join("etc/hosts"), How::Trash);
    no(m.root.join("Applications/Paint.app/Contents/MacOS/Paint"), How::Trash);
    no(m.root.join("Applications"), How::Trash);
    // A cache folder that is really a link to your documents: the link may go, what it leads to may not.
    std::os::unix::fs::symlink(m.home("Documents"), m.lib("Caches/linked")).unwrap();
    no(m.lib("Caches/linked/report.pdf"), How::Clear);
    yes(m.lib("Caches/linked"), How::Clear);
    // A whole folder around a protected one, reached through a link.
    std::os::unix::fs::symlink(m.lib("Caches/com.apple.bird"), m.lib("Caches/alias")).unwrap();
    no(m.lib("Caches/alias/state"), How::Clear);
    // A folder with a photo library inside.
    fs::create_dir_all(m.home("Documents/Old/Family.photoslibrary")).unwrap();
    no(m.home("Documents/Old"), How::Trash);
    // Administrator rights reach a few folders only, one level deep, and nothing of Apple's.
    m.put("Library/LaunchDaemons/com.apple.x.plist", b"x");
    m.put("Library/Extensions/x.kext", b"x");
    no(m.root.join("Library/LaunchDaemons/com.apple.x.plist"), How::Admin);
    no(m.root.join("Library/Extensions/x.kext"), How::Admin);
    no(m.root.join("Library/LaunchDaemons"), How::Admin);
    yes(m.root.join("Library/LaunchDaemons/com.missing.plist"), How::Admin);
}
