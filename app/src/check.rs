//! `Brightwork --check` runs every scan and removes nothing. It prints one line for each, so a Mac can be tested
//! without touching it.

use brightwork_engine::{ctx::Ctx, Engine};
use serde_json::{json, Value};
use std::time::Instant;

pub fn run() -> i32 {
    let e = Engine::new(Ctx::from_env());
    println!("Brightwork {} on {}", env!("CARGO_PKG_VERSION"), e.ctx.home.display());
    println!("Full Disk Access: {}", e.access());
    let mut failed = 0;
    for c in e.selftest()["checks"].as_array().into_iter().flatten() {
        println!("{} {}: {}", if c["ok"] == true { "ok  " } else { "FAIL" }, c["name"].as_str().unwrap_or(""), c["say"].as_str().unwrap_or(""));
        failed += (c["ok"] != true) as i32;
    }
    let mut ask = |name: &str, args: Vec<Value>| -> Value {
        let t = Instant::now();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.call(name, &args, &|_| {}))).unwrap_or_else(|_| {
            failed += 1;
            Err("crashed".into())
        });
        let ms = t.elapsed().as_millis();
        match r {
            Ok(v) => {
                println!("{name:18} {ms:6} ms  {}", brief(&v));
                v
            }
            Err(why) => {
                println!("{name:18} {ms:6} ms  no: {why}");
                Value::Null
            }
        }
    };
    ask("live", vec![]);
    std::thread::sleep(std::time::Duration::from_millis(700));
    for n in ["live", "activity", "activity", "health", "trend", "tasks", "settings"] {
        ask(n, vec![]);
    }
    let apps = ask("apps", vec![]);
    ask("appSizes", vec![]);
    for a in apps.as_array().into_iter().flatten().take(4) {
        ask("leftovers", vec![json!([a["id"]])]);
    }
    let junk = ask("junk", vec![]);
    let ticked: Vec<&Value> = junk["groups"].as_array().into_iter().flatten().flat_map(|g| g["rows"].as_array().into_iter().flatten()).filter(|r| r["tick"] == true).flat_map(|r| r["items"].as_array().into_iter().flatten()).map(|i| &i["id"]).collect();
    ask("prepare", vec![json!(ticked)]);
    ask("room", vec![json!(5_000_000_000u64)]);
    for n in ["orphans", "extensions", "trashedApps", "similar", "downloads", "cloud", "startup", "meddling", "security", "privacy", "browserExtensions", "wifi", "permissions", "history", "malwareLast"] {
        ask(n, vec![]);
    }
    ask("large", vec![json!(20_000_000)]);
    ask("duplicates", vec![json!(1_000_000)]);
    ask("spaceScan", vec![Value::Null, json!(false)]);
    ask("malware", vec![json!(false)]);
    if std::env::args().any(|a| a == "--online") {
        ask("updates", vec![]);
    }
    println!("{}", if failed == 0 { "Every scan came back." } else { "Some scans crashed." });
    failed
}

/// The start of an answer, short enough for one line.
fn brief(v: &Value) -> String {
    let t = match v {
        Value::Array(a) => format!("{} entries {}", a.len(), a.first().map(|x| x.to_string()).unwrap_or_default()),
        Value::Object(o) => o.iter().map(|(k, x)| match x {
            Value::Array(a) => format!("{k}: {} entries", a.len()),
            x => format!("{k}: {x}"),
        }).collect::<Vec<_>>().join(", "),
        x => x.to_string(),
    };
    t.chars().take(420).collect()
}
