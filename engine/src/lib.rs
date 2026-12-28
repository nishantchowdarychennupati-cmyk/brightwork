//! Brightwork's engine: finds, explains and removes, and never more than you confirmed.
//!
//! The screen talks to it through `Engine::call`, with a name and plain values. A scan hands out numbers; only those
//! numbers can be prepared, and only what was prepared can be removed (see `remove.rs`).

pub mod apps;
pub mod attrs;
pub mod busy;
pub mod ctx;
pub mod files;
pub mod guard;
pub mod junk;
pub mod mac;
pub mod malware;
pub mod pictures;
pub mod privacy;
pub mod projects;
pub mod remove;
pub mod rules;
pub mod selftest;
pub mod settings;
pub mod space;
pub mod startup;
pub mod system;
pub mod updates;
pub mod util;
pub mod walk;

use crate::util::lock;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

/// Reports progress to the screen.
pub type Tell<'a> = &'a (dyn Fn(Value) + Sync);

pub struct Engine {
    pub ctx: ctx::Ctx,
    pub reg: Mutex<remove::Registry>,
    pub pace: walk::Pace,
    settings: Mutex<settings::Settings>,
    apps: Mutex<Vec<apps::App>>,
    tree: Mutex<Option<space::Tree>>,
    last: Mutex<system::Last>,
    scan: Mutex<Value>,
    grants: Mutex<HashSet<(String, String)>>,
    offered: Mutex<HashSet<String>>,
    icons: Mutex<HashMap<PathBuf, String>>,
    /// What the self-test found, or null before it ran.
    tested: Mutex<Value>,
}

#[cfg(target_os = "macos")]
fn icon_of(p: &Path) -> Option<Vec<u8>> {
    crate::mac::icon(p, 64.0)
}
#[cfg(not(target_os = "macos"))]
fn icon_of(_: &Path) -> Option<Vec<u8>> {
    None
}

impl Engine {
    pub fn new(ctx: ctx::Ctx) -> Engine {
        let settings = Mutex::new(Engine::load_settings(&ctx));
        Engine { ctx, reg: Default::default(), pace: Default::default(), settings, apps: Default::default(), tree: Default::default(), last: Default::default(), scan: Mutex::new(Value::Null), grants: Default::default(), offered: Default::default(), icons: Default::default(), tested: Mutex::new(Value::Null) }
    }

    /// Can Brightwork read what macOS protects? Without it the Trash, Safari and Mail are left out.
    pub fn access(&self) -> bool {
        self.ctx.fake || cfg!(not(target_os = "macos")) || std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
    }

    fn icon(&self, p: &Path) -> Option<String> {
        if let Some(s) = lock(&self.icons).get(p) {
            return Some(s.clone());
        }
        let png = if self.ctx.fake { std::fs::read(p.join("icon.png")).ok()? } else { icon_of(p)? };
        let s = format!("data:image/png;base64,{}", util::base64(&png));
        lock(&self.icons).insert(p.into(), s.clone());
        Some(s)
    }

    pub fn call(&self, name: &str, a: &[Value], tell: Tell) -> Result<Value, String> {
        let text = |i: usize| a.get(i).and_then(|v| v.as_str()).unwrap_or("");
        let num = |i: usize| a.get(i).and_then(|v| v.as_u64()).unwrap_or(0);
        let yes = |i: usize| a.get(i).and_then(|v| v.as_bool()).unwrap_or(false);
        let ids = |i: usize| -> Vec<u64> { a.get(i).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_u64()).collect() };
        let words = |i: usize| -> Vec<String> { a.get(i).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect() };
        Ok(match name {
            "live" => self.live(),
            "activity" => self.activity(),
            "health" => self.health(),
            "trend" => self.trend(),
            "tasks" => self.tasks(),
            "runTasks" => self.run_tasks(&words(0), tell)?,

            "junk" => {
                let v = self.scan_junk(tell)?;
                *lock(&self.scan) = v.clone();
                v
            }
            "room" => junk::make_room(&lock(&self.scan), num(0)),
            "prepare" => self.prepare(&ids(0))?,
            "execute" => {
                let r = self.execute(text(0), num(1), num(2), text(3), tell)?;
                self.after(&r);
                r
            }
            "selftest" => self.selftest(),
            "stop" => {
                self.pace.stop.store(true, Relaxed);
                Value::Null
            }
            "undo" => self.undo(text(0))?,
            "purge" => self.purge(text(0))?,
            "history" => self.history_view(),
            "putBack" => self.put_back(text(0), a.get(1).and_then(|v| v.as_u64()).map(|n| n as usize))?,

            "apps" => self.list_apps(tell)?,
            "appSizes" => self.app_sizes(tell)?,
            "leftovers" => self.leftovers(&ids(0))?,
            "orphans" => self.orphans(tell)?,
            "extensions" => self.extensions()?,
            "updates" => self.updates(tell)?,
            "brewUpgrade" => self.brew_upgrade(text(0), yes(1)).map(|_| Value::Null)?,
            "trashedApps" => json!(self.trashed_apps()),
            "trashedLeftovers" => self.trashed_leftovers(text(0))?,
            "quit" => json!(self.quit_app(text(0))?),

            "large" => self.large(num(0).max(1 << 20), tell)?,
            "duplicates" => self.duplicates(num(0).max(1000), tell)?,
            "asMerge" => json!(self.as_merge(&ids(0))?),
            "similar" => self.similar(tell)?,
            "downloads" => self.downloads()?,
            "cloud" => self.cloud(tell)?,
            "spaceScan" => self.space_scan(a.first().and_then(|v| v.as_str()), yes(1), tell)?,
            "spaceView" => self.space_view(a.first().and_then(|v| v.as_str()))?,

            "malware" => self.malware(yes(0), tell)?,
            "malwareLast" => self.malware_last(),
            "startup" => self.startup()?,
            "startupSwitch" => json!(self.startup_switch(num(0), yes(1))?),
            "loginItems" => self.login_items()?,
            "loginItemRemove" => self.login_item_remove(text(0)).map(|_| Value::Null)?,
            "meddling" => self.meddling()?,
            "security" => self.security()?,
            "privacy" => self.privacy()?,
            "browserExtensions" => self.browser_extensions()?,
            "wifi" => self.wifi()?,
            "wifiForget" => self.wifi_forget(&words(0))?,
            "permissions" => self.permissions()?,
            "revoke" => self.revoke(text(0), text(1)).map(|_| Value::Null)?,

            "icon" => json!(self.icon(Path::new(text(0)))),
            "thumb" => json!(pictures::thumb(Path::new(text(0)), 112)),
            "settings" => json!(self.settings()),
            "setSettings" => json!(self.change_settings(a.first().unwrap_or(&Value::Null))?),
            "access" => json!(self.access()),
            _ => return Err(format!("Unknown request: {name}")),
        })
    }

    /// `call`, and what has to happen later: a clean that can be undone becomes final when its time is over.
    pub fn handle(self: &std::sync::Arc<Self>, name: &str, a: &[Value], tell: std::sync::Arc<dyn Fn(Value) + Send + Sync>) -> Result<Value, String> {
        let mut r = self.call(name, a, &*tell)?;
        if name == "execute" {
            if let Some(batch) = r["undo"].as_str().map(String::from) {
                let wait = self.settings().undo_seconds;
                r["seconds"] = json!(wait);
                let me = self.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(util::secs(wait));
                    if me.ctx.data().join("Undo").join(&batch).exists() {
                        let r = me.purge(&batch);
                        tell(json!({ "event": "final", "undo": batch, "free": me.free_space(), "problem": r.err() }));
                    }
                });
            }
        }
        Ok(r)
    }

    /// Keeps the space map right after something was removed.
    fn after(&self, receipt: &Value) {
        if let Some(t) = lock(&self.tree).as_mut() {
            let gone: HashSet<u64> = receipt["done"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect();
            t.drop_ids(&gone);
        }
    }
}
