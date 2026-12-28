//! The only code that removes anything.
//!
//! A scan hands out numbers, never paths. `prepare` turns chosen numbers into a plan and says exactly what would
//! happen; `execute` runs that plan once, and only if its size is still what the person saw. Every item is
//! checked again right before it goes.

use crate::busy::Busy;
use crate::guard::{Guard, How, Ident};
use crate::util::{file_name, lock, now, run, secs};
use crate::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Debug, PartialEq)]
pub enum Method {
    /// Set aside for a short time so it can be undone, then deleted.
    Clear,
    Trash,
    /// Needs an administrator's password.
    Admin,
    /// A tool of macOS or of the app removes it, with these fixed arguments.
    Tool(String, Vec<String>),
    /// Takes the local copy away; the file stays in iCloud.
    Evict,
    /// Replaces the file with a copy that shares storage with `group`'s kept file.
    Merge,
    /// Shown, never removed.
    Look,
}
impl Method {
    pub fn word(&self) -> &'static str {
        match self {
            Method::Clear => "clear",
            Method::Trash => "trash",
            Method::Admin => "admin",
            Method::Tool(..) => "tool",
            Method::Evict => "evict",
            Method::Merge => "merge",
            Method::Look => "look",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub scope: &'static str,
    pub path: PathBuf,
    pub name: String,
    pub alloc: u64,
    pub free: u64,
    pub method: Method,
    pub ident: Option<Ident>,
    /// Copies of one file share a group. One of them always stays.
    pub group: Option<u32>,
    /// Bundle identifiers of apps that must be closed first.
    pub owner: String,
    /// Files that go together with this one.
    pub also: Vec<PathBuf>,
    /// Remove what is inside and leave the folder.
    pub contents: bool,
}
impl Item {
    pub fn new(scope: &'static str, path: &Path, method: Method) -> Item {
        Item { scope, path: path.into(), name: file_name(path), alloc: 0, free: 0, method, ident: Ident::of(path), group: None, owner: String::new(), also: vec![], contents: false }
    }
    pub fn size(mut self, alloc: u64, free: u64) -> Item {
        (self.alloc, self.free) = (alloc, free);
        self
    }
    pub fn named(mut self, n: impl Into<String>) -> Item {
        self.name = n.into();
        self
    }
    pub fn owned(mut self, o: &str) -> Item {
        self.owner = o.into();
        self
    }
}

#[derive(Default)]
pub struct Registry {
    items: HashMap<u64, Item>,
    next: u64,
    plan: Option<(u64, Vec<u64>, u64)>,
}
impl Registry {
    pub fn reset(&mut self, scope: &str) {
        self.items.retain(|_, i| i.scope != scope);
        self.plan = None;
    }
    pub fn add(&mut self, i: Item) -> u64 {
        self.next += 1;
        self.items.insert(self.next, i);
        self.next
    }
    pub fn set_size(&mut self, id: u64, alloc: u64, free: u64) {
        if let Some(i) = self.items.get_mut(&id) {
            (i.alloc, i.free) = (alloc, free);
        }
    }
    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.get(&id)
    }
    pub fn each<'a>(&'a self, scope: &'a str) -> impl Iterator<Item = (u64, &'a Item)> + 'a {
        let mut v: Vec<_> = self.items.iter().filter(move |(_, i)| i.scope == scope).map(|(k, i)| (*k, i)).collect();
        v.sort_by_key(|x| x.0);
        v.into_iter()
    }
    pub fn drop_ids(&mut self, ids: &[u64]) {
        for i in ids {
            self.items.remove(i);
        }
    }
}

#[derive(Serialize)]
struct Failure {
    id: u64,
    name: String,
    path: String,
    reason: String,
    /// The app that is in the way, so the screen can offer to quit it.
    quit: Option<String>,
}

fn check_item(g: &Guard, i: &Item) -> Result<(), String> {
    let how = match i.method {
        Method::Clear => How::Clear,
        Method::Trash => How::Trash,
        Method::Admin => How::Admin,
        Method::Merge => {
            if g.excluded(&i.path) {
                return Err("You asked Brightwork to leave this alone".into());
            }
            return if Ident::of(&i.path) == i.ident { Ok(()) } else { Err("It changed since the scan. Scan again".into()) };
        }
        Method::Tool(..) | Method::Evict => return Ok(()),
        Method::Look => return Err("It can only be looked at here".into()),
    };
    if i.contents {
        return Ok(()); // each entry is checked when its turn comes
    }
    g.check(&i.path, how, i.ident)?;
    for a in &i.also {
        if a.symlink_metadata().is_ok() {
            g.check(a, how, None)?;
        }
    }
    Ok(())
}

impl Engine {
    pub fn guard(&self) -> Guard {
        Guard::new(&self.ctx, self.settings().exclusions.iter().map(PathBuf::from).collect())
    }

    /// What would happen to these items. Nothing is touched.
    pub fn prepare(&self, ids: &[u64]) -> Result<Value, String> {
        self.trusted()?;
        self.plan(ids)
    }
    pub(crate) fn plan(&self, ids: &[u64]) -> Result<Value, String> {
        let g = self.guard();
        let busy = Busy::now(&self.ctx);
        let mut reg = lock(&self.reg);
        let mut seen = HashSet::new();
        let ids: Vec<u64> = ids.iter().copied().filter(|i| seen.insert(*i)).collect();
        let (mut ok, mut kept, mut rows) = (Vec::new(), Vec::new(), Vec::new());
        let mut sums: HashMap<&str, (u64, u64)> = HashMap::new();
        for id in ids {
            let Some(i) = reg.items.get(&id) else { continue };
            let r = check_item(&g, i).and_then(|_| in_use(&busy, i));
            if let Err(reason) = r {
                let quit = (reason.starts_with(OPEN) && !i.owner.is_empty() && !i.owner.starts_with('~')).then(|| i.owner.clone());
                kept.push(Failure { id, name: i.name.clone(), path: self.ctx.short(&i.path), reason, quit });
                continue;
            }
            ok.push(id);
            let s = sums.entry(i.method.word()).or_default();
            s.0 += 1;
            s.1 += i.free;
            rows.push(json!({ "id": id, "name": i.name, "path": self.ctx.short(&i.path), "size": i.free, "method": i.method.word(), "more": i.also.len() }));
        }
        let bytes: u64 = ok.iter().map(|i| reg.items[i].free).sum();
        let token = (now() as u64) << 20 | (reg.next & 0xf_ffff);
        rows.sort_by_key(|r| std::cmp::Reverse(r["size"].as_u64()));
        reg.plan = (!ok.is_empty()).then_some((token, ok.clone(), bytes));
        Ok(json!({ "token": token.to_string(), "count": ok.len(), "bytes": bytes, "items": rows, "kept": kept,
            "by": sums.iter().map(|(k, v)| (k.to_string(), json!({ "count": v.0, "bytes": v.1 }))).collect::<serde_json::Map<_, _>>() }))
    }

    /// Runs the plan that was shown, once.
    pub fn execute(&self, token: &str, count: u64, bytes: u64, title: &str, tell: crate::Tell) -> Result<Value, String> {
        self.trusted()?;
        self.carry_out(token, count, bytes, title, tell)
    }
    pub(crate) fn carry_out(&self, token: &str, count: u64, bytes: u64, title: &str, tell: crate::Tell) -> Result<Value, String> {
        let ids = {
            let mut reg = lock(&self.reg);
            match reg.plan.take() {
                Some((t, ids, b)) if t.to_string() == token && ids.len() as u64 == count && b == bytes => ids,
                _ => return Err("The list changed in the meantime. Please look at it again".into()),
            }
        };
        self.pace.stop.store(false, Relaxed);
        let g = self.guard();
        let busy = Busy::now(&self.ctx);
        let free_before = self.free_space();
        let chosen: HashSet<u64> = ids.iter().copied().collect();
        let items: Vec<(u64, Item)> = {
            let reg = lock(&self.reg);
            ids.iter().filter_map(|i| reg.items.get(i).map(|x| (*i, x.clone()))).collect()
        };
        let batch = format!("{}-{}", now(), token);
        let mut hold = Hold::new(self.ctx.data().join("Undo").join(&batch));
        let (mut done, mut failed, mut records) = (Vec::new(), Vec::new(), Vec::new());
        let (mut cleared, mut trashed, mut merged, mut other) = (0u64, 0u64, 0u64, 0u64);
        let mut keepers: HashMap<u32, Option<PathBuf>> = HashMap::new();
        let mut admin: Vec<(u64, Item)> = Vec::new();
        let total = items.len();
        for (n, (id, i)) in items.into_iter().enumerate() {
            if self.pace.stopped() {
                break;
            }
            tell(json!({ "done": n, "total": total, "label": i.name }));
            let (mut trash_path, mut also) = (None, Vec::new());
            let r = check_item(&g, &i).and_then(|_| in_use(&busy, &i)).and_then(|_| {
                if let Some(gr) = i.group {
                    // One copy that is not being removed must still be there, unchanged, before another copy goes.
                    let k = keepers.entry(gr).or_insert_with(|| self.keeper(gr, i.scope, &chosen));
                    if k.is_none() {
                        return Err("Kept: this would have removed every copy".into());
                    }
                }
                match &i.method {
                    Method::Clear => {
                        if i.contents {
                            hold.take_contents(&g, &busy, &i.path)?;
                        } else {
                            let real = g.check(&i.path, How::Clear, i.ident)?;
                            hold.take(&real)?;
                            for a in &i.also {
                                if let Ok(real) = g.check(a, How::Clear, None) {
                                    hold.take(&real)?;
                                }
                            }
                        }
                        cleared += i.free;
                    }
                    Method::Trash => {
                        self.stop_job(&i.path);
                        trash_path = Some(self.trash(&i.path)?);
                        for a in i.also.iter().filter(|a| a.symlink_metadata().is_ok()) {
                            also.push((a.clone(), self.trash(a)?));
                        }
                        trashed += i.free;
                    }
                    Method::Admin => {
                        admin.push((id, i.clone()));
                        return Err(String::new());
                    }
                    Method::Tool(cmd, args) => {
                        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                        let o = run(cmd, &a, secs(600))?;
                        if !o.ok() {
                            return Err(o.reason());
                        }
                        other += i.free;
                    }
                    Method::Evict => {
                        let o = run("/usr/bin/brctl", &["evict", &i.path.to_string_lossy()], secs(60))?;
                        if !o.ok() {
                            return Err(o.reason());
                        }
                        other += i.free;
                    }
                    Method::Merge => {
                        let keep = keepers[&i.group.unwrap_or(0)].clone().ok_or("There is nothing to merge it with")?;
                        crate::files::merge(&keep, &i.path)?;
                        merged += i.free;
                    }
                    Method::Look => return Err("It can only be looked at here".into()),
                }
                Ok(())
            });
            match r {
                Ok(()) => {
                    done.push(id);
                    records.push(record(&i, &self.ctx.short(&i.path), trash_path.as_deref()));
                    if !also.is_empty() {
                        records.last_mut().unwrap()["also"] = json!(also);
                    }
                }
                Err(e) if e.is_empty() => {}
                Err(reason) => failed.push(Failure { id, name: i.name.clone(), path: self.ctx.short(&i.path), reason, quit: None }),
            }
        }
        if !admin.is_empty() && !self.pace.stopped() {
            tell(json!({ "label": "Waiting for your password" }));
            for ((id, i), r) in admin.iter().zip(self.admin_remove(&admin)) {
                match r {
                    Ok(to) => {
                        done.push(*id);
                        records.push(record(i, &self.ctx.short(&i.path), to.as_ref().map(|t| t.0.as_path())));
                        if let Some((_, owner)) = &to {
                            records.last_mut().unwrap()["owner"] = json!(owner);
                            trashed += i.free
                        } else {
                            other += i.free
                        }
                    }
                    Err(reason) => failed.push(Failure { id: *id, name: i.name.clone(), path: self.ctx.short(&i.path), reason, quit: None }),
                }
            }
        }
        lock(&self.reg).drop_ids(&done);
        let undo = hold.finish()?;
        let stopped = self.pace.stopped();
        if !records.is_empty() {
            self.remember(json!({ "id": batch, "time": now(), "title": title, "freed": cleared + merged + other, "trashed": trashed, "count": records.len(), "items": records }));
        }
        Ok(json!({ "done": done, "failed": failed, "cleared": cleared, "trashed": trashed, "merged": merged, "other": other, "undo": undo.then_some(&batch), "batch": batch,
            "stopped": stopped, "before": free_before, "after": self.free_space() }))
    }

    /// The copy that stays: the first of the group that was not chosen and has not changed.
    fn keeper(&self, group: u32, scope: &str, chosen: &HashSet<u64>) -> Option<PathBuf> {
        let reg = lock(&self.reg);
        let mut v: Vec<_> = reg.items.iter().filter(|(id, i)| i.group == Some(group) && i.scope == scope && !chosen.contains(id)).collect();
        v.sort_by_key(|(id, _)| **id);
        v.into_iter().find(|(_, i)| i.ident.is_some() && Ident::of(&i.path) == i.ident).map(|(_, i)| i.path.clone())
    }

    /// A background job is stopped before its file goes, or it would run on until the next restart.
    fn stop_job(&self, p: &Path) {
        if !self.ctx.fake && p.parent() == Some(&self.ctx.lib("LaunchAgents")) {
            let _ = run("/bin/launchctl", &["bootout", &format!("gui/{}", self.ctx.uid), &p.to_string_lossy()], secs(10));
        }
    }

    /// Moves one item to the Trash and says where it is now.
    pub fn trash(&self, p: &Path) -> Result<PathBuf, String> {
        if self.ctx.fake || cfg!(not(target_os = "macos")) {
            let to = free_name(&self.ctx.home(".Trash"), &file_name(p));
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            return fs::rename(p, &to).map(|_| to).map_err(|e| e.to_string());
        }
        #[cfg(target_os = "macos")]
        {
            let first = crate::mac::trash(p);
            if first.is_ok() || p.symlink_metadata().is_err() {
                return first;
            }
            // An app that belongs to the system administrator: Finder asks for the password itself.
            let o = run("/usr/bin/osascript", &["-e", "on run argv", "-e", "tell application \"Finder\" to set r to delete (POSIX file (item 1 of argv) as alias)", "-e", "return POSIX path of (r as alias)", "-e", "end run", &p.to_string_lossy()], secs(300))?;
            if o.ok() && p.symlink_metadata().is_err() {
                return Ok(PathBuf::from(o.out.trim().trim_end_matches('/')));
            }
            return first.map_err(|e| if o.err.contains("-128") { "You cancelled".into() } else { e });
        }
        #[allow(unreachable_code)]
        Err("Not available here".into())
    }

    /// One password prompt for the whole list. Caches and logs are deleted, anything else goes to your Trash.
    /// For what went to the Trash: where it is now, and who owned it before.
    fn admin_remove(&self, items: &[(u64, Item)]) -> Vec<Result<Option<(PathBuf, String)>, String>> {
        use std::os::unix::fs::MetadataExt;
        let trash = self.ctx.home(".Trash");
        let mut script = String::new();
        let (mut places, mut taken) = (Vec::new(), HashSet::new());
        for (_, i) in items {
            let p = quote(&i.path.to_string_lossy());
            let dir = i.path.parent().map(file_name).unwrap_or_default();
            if dir == "Caches" || dir == "Logs" {
                script += &format!("/bin/rm -rf -- {p}\n");
                places.push(None);
                continue;
            }
            if dir == "LaunchDaemons" {
                script += &format!("/bin/launchctl bootout system {p} 2>/dev/null || true\n");
            } else if dir == "LaunchAgents" {
                script += &format!("/bin/launchctl bootout gui/{} {p} 2>/dev/null || true\n", self.ctx.uid);
            }
            let mut to = free_name(&trash, &file_name(&i.path));
            while !taken.insert(to.clone()) {
                to = to.with_file_name(format!("{} again", file_name(&to)));
            }
            // Yours from now on, so that emptying the Trash does not ask for the password once more.
            let q = quote(&to.to_string_lossy());
            script += &format!("/bin/mv -n -- {p} {q} && /usr/sbin/chown -R {} {q}\n", self.ctx.uid);
            let owner = i.path.symlink_metadata().map(|m| format!("{}:{}", m.uid(), m.gid())).unwrap_or_default();
            places.push(Some((to, owner)));
        }
        let r = self.admin(&(script + "true"));
        // What the disk says counts, not what the script says: one line can fail while the others worked.
        let sorry = r.err().unwrap_or("macOS did not allow it".into());
        items.iter().zip(places).map(|((_, i), to)| if i.path.symlink_metadata().is_ok() { Err(sorry.clone()) } else { Ok(to) }).collect()
    }

    /// Runs a script as administrator. macOS shows its own password window.
    pub fn admin(&self, script: &str) -> Result<String, String> {
        if self.ctx.fake {
            // Tests have no administrator. chown and launchctl make no sense there.
            let s: String = script.lines().filter(|l| !l.starts_with("/bin/launchctl")).map(|l| l.split(" && /usr/sbin/chown").next().unwrap()).collect::<Vec<_>>().join("\n");
            let o = run("/bin/sh", &["-c", &s], secs(20))?;
            return if o.ok() { Ok(o.out) } else { Err(o.reason()) };
        }
        let o = run("/usr/bin/osascript", &["-e", "on run argv", "-e", "do shell script (item 1 of argv) with prompt \"Brightwork needs your password for this step.\" with administrator privileges", "-e", "end run", script], secs(900))?;
        if o.ok() {
            Ok(o.out)
        } else if o.err.contains("-128") {
            Err("You cancelled the password window".into())
        } else {
            Err(o.reason())
        }
    }
}

const OPEN: &str = "Its app is open";
fn in_use(b: &Busy, i: &Item) -> Result<(), String> {
    // "~name" is a folder whose app is only known by that name.
    let open = match i.owner.strip_prefix('~') {
        Some(n) => b.could_own(n),
        None => !i.owner.is_empty() && b.app(&i.owner),
    };
    if open {
        return Err(format!("{OPEN}. Quit it first"));
    }
    if i.method == Method::Clear && !i.path.components().any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes") && b.inside(&i.path) && !i.contents {
        return Err("A program is using it right now".into());
    }
    Ok(())
}

fn record(i: &Item, path: &str, trash: Option<&Path>) -> Value {
    json!({ "name": i.name, "path": path, "from": i.path, "size": i.free, "method": i.method.word(), "trash": trash })
}

pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A name that is not taken yet, the way Finder does it: `name`, `name 2`, `name 3`.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    let (a, b) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() => (a.to_string(), format!(".{b}")),
        _ => (name.to_string(), String::new()),
    };
    (2..).map(|n| dir.join(format!("{a} {n}{b}"))).find(|p| p.symlink_metadata().is_err()).unwrap()
}

/// Where cleared items wait while the clean can still be undone.
///
/// Not the Trash: hundreds of cache folders would bury your own files there. This folder is on the same disk as your
/// home folder, so setting something aside is one rename however large it is.
struct Hold {
    dir: PathBuf,
    moves: Vec<(PathBuf, PathBuf)>,
}
impl Hold {
    fn new(dir: PathBuf) -> Hold {
        Hold { dir, moves: vec![] }
    }
    fn take(&mut self, p: &Path) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let to = self.dir.join(self.moves.len().to_string());
        match rename(p, &to) {
            Ok(()) => {
                self.moves.push((p.into(), to));
                Ok(())
            }
            // On another disk, such as the Trash of a USB stick, there is nothing to set aside.
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => force_remove(p),
            Err(e) => Err(if matches!(e.raw_os_error(), Some(libc::EPERM | libc::EACCES)) { "macOS did not allow it".into() } else { e.to_string() }),
        }
    }
    fn take_contents(&mut self, g: &Guard, busy: &Busy, dir: &Path) -> Result<(), String> {
        let (mut n, mut last) = (0, None);
        for e in crate::walk::entries(dir) {
            let p = dir.join(&e.name);
            let r = if busy.inside(&p) { Err("A program is using it right now".into()) } else { g.check(&p, How::Clear, None) };
            match r.and_then(|p| self.take(&p)) {
                Ok(()) => n += 1,
                Err(e) => last = Some(e),
            }
        }
        match (n, last) {
            (0, Some(e)) => Err(e),
            _ => Ok(()),
        }
    }
    /// True when there is something to undo.
    fn finish(self) -> Result<bool, String> {
        if self.moves.is_empty() {
            return Ok(false);
        }
        let list: Vec<_> = self.moves.iter().map(|(a, b)| json!({ "from": a, "at": b })).collect();
        fs::write(self.dir.join("moves.json"), serde_json::to_vec(&list).unwrap()).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

fn rename(a: &Path, b: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let first = fs::rename(a, b);
    if let Err(e) = &first {
        // Moving a folder rewrites its "..", which needs write permission on the folder itself. Go's store is read-only.
        if e.raw_os_error() == Some(libc::EACCES) {
            if let Ok(m) = a.symlink_metadata().filter_dir() {
                let old = m.permissions();
                let _ = fs::set_permissions(a, fs::Permissions::from_mode(old.mode() | 0o700));
                let r = fs::rename(a, b);
                let _ = fs::set_permissions(if r.is_ok() { b } else { a }, old);
                return r;
            }
        }
    }
    first
}
trait FilterDir {
    fn filter_dir(self) -> std::io::Result<fs::Metadata>;
}
impl FilterDir for std::io::Result<fs::Metadata> {
    fn filter_dir(self) -> std::io::Result<fs::Metadata> {
        self.and_then(|m| if m.is_dir() { Ok(m) } else { Err(std::io::Error::from(std::io::ErrorKind::NotADirectory)) })
    }
}

/// Deletes a file or a whole folder, read-only and locked ones included. Links are removed, not followed.
pub fn force_remove(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let folder = p.symlink_metadata().is_ok_and(|m| m.is_dir());
    let del = |p: &Path| if folder { fs::remove_dir_all(p) } else { fs::remove_file(p) };
    if p.symlink_metadata().is_err() || del(p).is_ok() {
        return Ok(());
    }
    if cfg!(target_os = "macos") {
        let _ = run("/usr/bin/chflags", &["-R", "-P", "nouchg,nouappnd", &p.to_string_lossy()], secs(120));
    }
    // Only real folders: the permissions of a link are those of what it points to.
    let mut dirs = if folder { vec![p.to_path_buf()] } else { vec![] };
    while let Some(d) = dirs.pop() {
        let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o700));
        dirs.extend(crate::walk::entries(&d).into_iter().filter(|e| e.kind == crate::attrs::Kind::Dir).map(|e| d.join(e.name)));
    }
    del(p).map_err(|e| e.to_string())
}

impl Engine {
    fn undo_dir(&self, batch: &str) -> Result<PathBuf, String> {
        if batch.is_empty() || !batch.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            return Err("Unknown clean".into());
        }
        Ok(self.ctx.data().join("Undo").join(batch))
    }

    /// Puts back everything a clean took away: what it set aside, and what it moved to the Trash.
    pub fn undo(&self, batch: &str) -> Result<Value, String> {
        let dir = self.undo_dir(batch)?;
        let list: Vec<Value> = fs::read(dir.join("moves.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("The time to undo is over")?;
        let g = self.guard();
        let (mut back, mut lost) = (0u64, 0u64);
        for m in list.iter().rev() {
            let (Some(from), Some(at)) = (m["from"].as_str().map(Path::new), m["at"].as_str().map(Path::new)) else { continue };
            // The list is a plain file that any program could edit, so it is not trusted.
            if at.parent() != Some(&dir) || !g.disposable(from) {
                lost += 1;
                continue;
            }
            // An app may have made the folder again. An empty one can go; anything newer than what comes back stays.
            let _ = fs::remove_dir(from);
            let ok = from.symlink_metadata().is_err() && from.parent().is_some_and(|p| fs::create_dir_all(p).is_ok()) && rename(at, from).is_ok();
            if ok { back += 1 } else { lost += 1 }
        }
        let _ = force_remove(&dir);
        let trashed = self.history().iter().any(|r| r["id"] == batch && r["items"].as_array().into_iter().flatten().any(|i| !i["trash"].is_null()));
        let problem = if !trashed { None } else {
            match self.put_back(batch, None) {
                Ok(v) => {
                    back += v["back"].as_u64().unwrap_or(0);
                    v["problem"].as_str().map(String::from)
                }
                Err(e) => Some(e),
            }
        };
        if problem.is_none() {
            self.forget(batch);
        } else {
            // Something still lies in the Trash, so its entry stays. The rest of it is history no more.
            let mut h = self.history();
            for r in h.iter_mut().filter(|r| r["id"] == batch) {
                r["freed"] = json!(0);
                for i in r["items"].as_array_mut().into_iter().flatten().filter(|i| i["method"] == "clear") {
                    i["restored"] = json!(true);
                }
            }
            self.save_history(&h);
        }
        Ok(json!({ "back": back, "lost": lost, "problem": problem }))
    }

    /// The time to undo is over: the space is given back now.
    pub fn purge(&self, batch: &str) -> Result<Value, String> {
        let dir = self.undo_dir(batch)?;
        force_remove(&dir)?;
        Ok(json!({ "after": self.free_space() }))
    }

    /// What an earlier run set aside and did not get to delete, because it was quit first.
    pub fn purge_old(&self) {
        for e in crate::walk::entries(&self.ctx.data().join("Undo")) {
            let _ = force_remove(&self.ctx.data().join("Undo").join(e.name));
        }
    }

    /// Versions before 3 were built on Chromium, which kept its caches in Brightwork's own folder. Brightwork never
    /// offers that folder for cleaning, so it clears up after itself.
    pub fn forget_old_version(&self) {
        const CHROMIUM: &[&str] = &[
            "Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache", "GrShaderCache", "GraphiteDawnCache", "ShaderCache", "Local Storage", "Session Storage", "IndexedDB",
            "WebStorage", "databases", "File System", "Service Worker", "SharedStorage", "Shared Dictionary", "blob_storage", "shared_proto_db", "Partitions", "Network", "Cookies", "Cookies-journal", "Trust Tokens",
            "Trust Tokens-journal", "Network Persistent State", "TransportSecurity", "Preferences", "Local State", "Crashpad", "DIPS", "DIPS-shm", "DIPS-wal", "VideoDecodeStats", "SingletonLock", "SingletonCookie", "SingletonSocket",
        ];
        for n in CHROMIUM {
            let _ = force_remove(&self.ctx.data().join(n));
        }
    }

    // ---- history

    fn history_file(&self) -> PathBuf {
        self.ctx.data().join("history.json")
    }
    pub fn history(&self) -> Vec<Value> {
        fs::read(self.history_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save_history(&self, v: &[Value]) {
        crate::settings::save(&self.history_file(), &json!(v));
    }
    fn remember(&self, r: Value) {
        let mut h = self.history();
        h.insert(0, r);
        h.truncate(200);
        self.save_history(&h);
    }
    pub(crate) fn forget(&self, batch: &str) {
        let mut h = self.history();
        h.retain(|r| r["id"] != batch);
        self.save_history(&h);
    }

    /// History for the screen, with what can still be put back.
    pub fn history_view(&self) -> Value {
        let list: Vec<Value> = self
            .history()
            .into_iter()
            .map(|mut r| {
                let mut can = 0;
                for i in r["items"].as_array_mut().into_iter().flatten() {
                    let here = i["trash"].as_str().is_some_and(|t| Path::new(t).symlink_metadata().is_ok());
                    i["back"] = json!(here);
                    can += here as u32;
                }
                r["can"] = json!(can);
                r
            })
            .collect();
        let freed: u64 = list.iter().map(|r| r["freed"].as_u64().unwrap_or(0) + r["trashed"].as_u64().unwrap_or(0)).sum();
        json!({ "items": list, "total": freed })
    }

    /// Puts what a clean moved to the Trash back where it was. `index` picks one item.
    pub fn put_back(&self, batch: &str, index: Option<usize>) -> Result<Value, String> {
        let mut h = self.history();
        let r = h.iter_mut().find(|r| r["id"] == batch).ok_or("This entry is no longer in the history")?;
        let (mut back, mut why, mut script, mut asked) = (0, None, String::new(), Vec::new());
        let path = |v: &Value| PathBuf::from(v.as_str().unwrap_or(""));
        for (n, i) in r["items"].as_array_mut().into_iter().flatten().enumerate() {
            if index.is_some_and(|x| x != n) || i["trash"].is_null() {
                continue;
            }
            let (from, at) = (path(&i["from"]), path(&i["trash"]));
            match self.can_put(&from, &at) {
                Ok(true) => {
                    let owner = i["owner"].as_str().filter(|o| !o.is_empty() && o.bytes().all(|b| b.is_ascii_digit() || b == b':')).unwrap_or("0:0");
                    let (a, b) = (quote(&at.to_string_lossy()), quote(&from.to_string_lossy()));
                    script += &format!("/bin/mv -n -- {a} {b} && /usr/sbin/chown -R {owner} {b}\n");
                    asked.push(n);
                    continue;
                }
                Ok(false) => match put_one(&from, &at) {
                    Ok(()) => {
                        for a in i["also"].as_array().cloned().into_iter().flatten() {
                            let (from, at) = (path(&a[0]), path(&a[1]));
                            if self.can_put(&from, &at) == Ok(false) {
                                let _ = put_one(&from, &at);
                            }
                        }
                    }
                    // An app from the App Store belongs to the system, in the Trash too.
                    Err(e) if e == DENIED => {
                        script += &format!("/bin/mv -n -- {} {}\n", quote(&at.to_string_lossy()), quote(&from.to_string_lossy()));
                        asked.push(n);
                        continue;
                    }
                    Err(e) => {
                        why = Some(e);
                        continue;
                    }
                },
                Err(e) => {
                    why = Some(e);
                    continue;
                }
            }
            (i["trash"], i["restored"]) = (Value::Null, json!(true));
            back += 1;
        }
        if !script.is_empty() {
            let sorry = self.admin(&(script + "true")).err().unwrap_or("macOS did not allow it".into());
            for n in asked {
                let i = &mut r["items"][n];
                if path(&i["from"]).symlink_metadata().is_ok() && path(&i["trash"]).symlink_metadata().is_err() {
                    (i["trash"], i["restored"]) = (Value::Null, json!(true));
                    back += 1;
                } else {
                    why = Some(sorry.clone());
                }
            }
        }
        self.save_history(&h);
        match (back, why) {
            (0, Some(e)) => Err(e),
            (n, e) => Ok(json!({ "back": n, "problem": e })),
        }
    }

    /// May this go back, and does it need an administrator?
    ///
    /// The history is a plain file that any program could edit, so its entries are not trusted: only something that
    /// lies directly in a Trash folder goes back, and only to a place Brightwork could have taken it from.
    fn can_put(&self, from: &Path, at: &Path) -> Result<bool, String> {
        // Files that live in iCloud have a Trash of their own, inside the folder of iCloud Drive.
        let in_trash = at.parent().is_some_and(|d| (file_name(d) == ".Trash" && d.starts_with(&self.ctx.home) && !at.components().any(|c| c.as_os_str() == "..")) || (d.parent().map(file_name).as_deref() == Some(".Trashes") && d.starts_with(self.ctx.sys("/Volumes"))));
        if !in_trash || at.symlink_metadata().is_err() {
            return Err("It is no longer in the Trash".into());
        }
        if from.symlink_metadata().is_ok() {
            return Err("Something else is in its old place now".into());
        }
        let plain = !from.components().any(|c| c.as_os_str() == "..");
        if plain && (from.starts_with(&self.ctx.home) || from.starts_with(self.ctx.sys("/Applications")) || self.guard().cask_record(from)) {
            return Ok(false);
        }
        let dir = from.parent().map(file_name).unwrap_or_default();
        // While it was in the Trash any program could have changed it, and these two run with full rights.
        if dir == "LaunchDaemons" || dir == "PrivilegedHelperTools" {
            return Err(format!("{} runs as administrator, so only its installer can bring it back", file_name(from)));
        }
        if plain && self.guard().admin_place(from) {
            return Ok(true);
        }
        Err("Move it back in Finder. It does not belong to a place Brightwork knows".into())
    }
}

const DENIED: &str = "macOS did not allow it";
fn put_one(from: &Path, at: &Path) -> Result<(), String> {
    let say = |e: std::io::Error| match e.raw_os_error() {
        Some(libc::EXDEV) => "It is on another disk. Move it back in Finder".into(),
        Some(libc::EACCES | libc::EPERM) => DENIED.into(),
        _ => e.to_string(),
    };
    fs::create_dir_all(from.parent().unwrap_or(from)).map_err(say)?;
    fs::rename(at, from).map_err(say)
}
