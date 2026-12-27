//! What you chose. Kept in one small file.

use crate::util::lock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Folders and files that are never offered and never removed.
    pub exclusions: Vec<String>,
    /// How long a clean can be undone.
    pub undo_seconds: u64,
    /// Remind me when this much can be cleaned, in gigabytes. 0 is off.
    pub remind_gb: u64,
    /// What the menu bar shows beside the icon: "disk", "cpu", "memory", "network" or "icon".
    pub menu: String,
    pub watch_trash: bool,
    /// Folders to look for old projects in, besides the usual ones.
    pub projects: Vec<String>,
    pub welcomed: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { exclusions: vec![], undo_seconds: 60, remind_gb: 5, menu: "disk".into(), watch_trash: true, projects: vec![], welcomed: false }
    }
}

/// Written to a second file first, so a crash half way leaves the old one intact.
pub fn save(p: &Path, v: &Value) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, serde_json::to_vec(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, p);
    }
}

impl crate::Engine {
    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }
    pub fn load_settings(ctx: &crate::ctx::Ctx) -> Settings {
        std::fs::read(ctx.data().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn change_settings(&self, v: &Value) -> Result<Settings, String> {
        let mut now = serde_json::to_value(self.settings()).unwrap();
        for (k, x) in v.as_object().ok_or("Nothing to change")? {
            if now.get(k).is_none() {
                return Err(format!("Unknown setting: {k}"));
            }
            now[k] = x.clone();
        }
        let mut s: Settings = serde_json::from_value(now).map_err(|e| e.to_string())?;
        s.undo_seconds = s.undo_seconds.clamp(10, 3600);
        s.exclusions.retain(|e| Path::new(e).is_absolute());
        save(&self.ctx.data().join("settings.json"), &serde_json::to_value(&s).unwrap());
        *lock(&self.settings) = s.clone();
        Ok(s)
    }
}
