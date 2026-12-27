//! The space map: one scan, then every folder opens at once. Also remembers sizes, to show what grew since last time.

use crate::attrs::Kind;
use crate::remove::{Item, Method};
use crate::util::{file_name, now};
use crate::walk::{self, Dir};
use crate::Engine;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

struct Node {
    parent: u32,
    name: Box<str>,
    size: u64,
    files: u64,
    newest: i64,
    dir: bool,
    kids: Vec<u32>,
    gone: bool,
}
pub struct Tree {
    root: PathBuf,
    nodes: Vec<Node>,
    ids: HashMap<u32, u64>,
    denied: u32,
    grown: Value,
}

/// Smaller files are counted in their folder but get no box of their own.
const SMALLEST: u64 = 1 << 20;

impl Tree {
    fn find(&self, p: &Path) -> Option<u32> {
        let mut at = 0u32;
        for c in p.strip_prefix(&self.root).ok()?.components() {
            let c = c.as_os_str().to_string_lossy();
            at = *self.nodes[at as usize].kids.iter().find(|k| *self.nodes[**k as usize].name == *c && !self.nodes[**k as usize].gone)?;
        }
        Some(at)
    }
    fn path(&self, mut n: u32) -> PathBuf {
        let mut v = Vec::new();
        while n != 0 {
            v.push(&self.nodes[n as usize].name);
            n = self.nodes[n as usize].parent;
        }
        let mut p = self.root.clone();
        v.iter().rev().for_each(|s| p.push(&***s));
        p
    }
    /// The volume with your files is mounted inside `/System`, but nobody writes its paths that way.
    fn shown(&self, p: &Path) -> PathBuf {
        match p.strip_prefix(&self.root) {
            Ok(r) if self.root.ends_with("System/Volumes/Data") => Path::new("/").join(r),
            _ => p.into(),
        }
    }
    fn real(&self, p: &Path) -> PathBuf {
        if self.root.ends_with("System/Volumes/Data") && !p.starts_with(&self.root) { self.root.join(p.strip_prefix("/").unwrap_or(p)) } else { p.into() }
    }
    /// Takes removed items out, so the map stays right without another scan.
    pub fn drop_ids(&mut self, gone: &std::collections::HashSet<u64>) {
        let nodes: Vec<u32> = self.ids.iter().filter(|(_, id)| gone.contains(id)).map(|(n, _)| *n).collect();
        nodes.into_iter().for_each(|n| self.drop_node(n));
    }
    fn drop_node(&mut self, mut n: u32) {
        if n == 0 || self.nodes[n as usize].gone {
            return;
        }
        let (size, files) = (self.nodes[n as usize].size, self.nodes[n as usize].files);
        self.nodes[n as usize].gone = true;
        while n != 0 {
            n = self.nodes[n as usize].parent;
            let x = &mut self.nodes[n as usize];
            x.size = x.size.saturating_sub(size);
            x.files = x.files.saturating_sub(files);
        }
    }
}

impl Engine {
    /// `whole` maps the disk, otherwise the home folder or `at`.
    pub fn space_scan(&self, at: Option<&str>, whole: bool, tell: crate::Tell) -> Result<Value, String> {
        self.pace.stop.store(false, Relaxed);
        self.pace.files.store(0, Relaxed);
        let root = match at {
            _ if whole => {
                // Everything that can change lies on this volume. "/" itself is a sealed copy of macOS.
                let data = self.ctx.sys("/System/Volumes/Data");
                if data.is_dir() { data } else { self.ctx.root.clone() }
            }
            Some(p) => {
                let p = PathBuf::from(p).canonicalize().map_err(|e| e.to_string())?;
                if !p.is_dir() || !p.starts_with(&self.ctx.root) {
                    return Err("That is not a folder on this Mac".into());
                }
                p
            }
            None => self.ctx.home.clone(),
        };
        let dev = crate::attrs::one(&root).map_err(|e| e.to_string())?.dev;
        let next = AtomicU32::new(1);
        let last = Mutex::new(std::time::Instant::now());
        #[derive(Default)]
        struct Part {
            dirs: Vec<(u32, u32, Box<str>)>,
            own: Vec<(u32, u64, u64, i64)>,
            files: Vec<(u32, Box<str>, u64, i64)>,
            denied: u32,
        }
        let g = self.guard();
        let parts = walk::traverse(vec![Dir { path: root.clone(), tag: 0, depth: 0 }], &self.pace, Part::default, |s, d, r, more| {
            if let Ok(mut l) = last.try_lock() {
                if l.elapsed().as_millis() > 150 {
                    *l = std::time::Instant::now();
                    tell(json!({ "label": format!("{} files measured", self.pace.files.load(Relaxed)) }));
                }
            }
            let Ok(list) = r else {
                s.denied += 1;
                return;
            };
            let (mut own, mut files, mut newest) = (0, 0, 0);
            for e in list.iter() {
                match e.kind {
                    Kind::Dir if e.dev == dev => {
                        let id = next.fetch_add(1, Relaxed);
                        s.dirs.push((id, d.tag, e.name.to_string_lossy().into()));
                        more.push(Dir { path: d.path.join(&e.name), tag: id, depth: d.depth.saturating_add(1) });
                    }
                    Kind::File => {
                        // Files that share storage each carry a fair part of it, so the map adds up to what is really used.
                        let size = if e.links > 1 { e.alloc / e.links as u64 } else if e.shares { e.private + e.alloc.saturating_sub(e.private) / e.clones.max(1) as u64 } else { e.alloc };
                        files += 1;
                        newest = newest.max(e.modified);
                        if size >= SMALLEST {
                            s.files.push((d.tag, e.name.to_string_lossy().into(), size, e.modified));
                        } else {
                            own += size;
                        }
                    }
                    _ => {}
                }
            }
            s.own.push((d.tag, own, files, newest));
        });
        if self.pace.stopped() {
            return Err("Stopped".into());
        }
        let blank = || Node { parent: 0, name: "".into(), size: 0, files: 0, newest: 0, dir: true, kids: vec![], gone: false };
        let mut nodes: Vec<Node> = (0..next.load(Relaxed)).map(|_| blank()).collect();
        let mut denied = 0;
        let mut big = Vec::new();
        for p in parts {
            denied += p.denied;
            for (id, parent, name) in p.dirs {
                (nodes[id as usize].parent, nodes[id as usize].name) = (parent, name);
            }
            for (id, size, files, newest) in p.own {
                let n = &mut nodes[id as usize];
                (n.size, n.files, n.newest) = (size, files, newest);
            }
            big.extend(p.files);
        }
        for (dir, name, size, newest) in big {
            nodes.push(Node { parent: dir, name, size, files: 0, newest, dir: false, kids: vec![], gone: false });
        }
        // A folder always has a higher number than the folder it is in, and files come last.
        for i in (1..nodes.len()).rev() {
            let (p, size, files, newest) = (nodes[i].parent as usize, nodes[i].size, nodes[i].files, nodes[i].newest);
            let n = &mut nodes[p];
            n.size += size;
            n.files += files;
            n.newest = n.newest.max(newest);
            n.kids.push(i as u32);
        }
        let mut t = Tree { root: root.clone(), nodes, ids: HashMap::new(), denied, grown: json!([]) };
        t.grown = self.compare(&t);
        *self.tree.lock().unwrap() = Some(t);
        self.reg.lock().unwrap().reset("space");
        drop(g);
        self.space_view(None)
    }

    /// One folder of the last scan.
    pub fn space_view(&self, path: Option<&str>) -> Result<Value, String> {
        let mut lock = self.tree.lock().unwrap();
        let t = lock.as_mut().ok_or("Scan first")?;
        let at = match path {
            Some(p) => t.find(&t.real(Path::new(p))).ok_or("This folder is not in the map")?,
            None => 0,
        };
        let dir = t.shown(&t.path(at));
        let mut kids: Vec<u32> = t.nodes[at as usize].kids.iter().copied().filter(|k| !t.nodes[*k as usize].gone && t.nodes[*k as usize].size > 0).collect();
        kids.sort_by_key(|k| std::cmp::Reverse(t.nodes[*k as usize].size));
        let shown: u64 = kids.iter().take(200).map(|k| t.nodes[*k as usize].size).sum();
        let g = self.guard();
        let rows: Vec<Value> = kids
            .iter()
            .take(200)
            .map(|&k| {
                let n = &t.nodes[k as usize];
                let p = dir.join(&*n.name);
                // Only your own files can go from here. Settings and hidden folders have pages of their own.
                let first = p.strip_prefix(&self.ctx.home).ok().and_then(|r| r.components().next()).map(|c| c.as_os_str().to_string_lossy().into_owned());
                let mine = first.is_some_and(|f| f != "Library" && !f.starts_with('.')) && g.check(&p, crate::guard::How::Trash, None).is_ok();
                let id = mine.then(|| *t.ids.entry(k).or_insert_with(|| self.reg.lock().unwrap().add(Item::new("space", &p, Method::Trash).size(n.size, n.size))));
                // The two largest things inside, for the outer ring of the picture.
                let mut inner: Vec<(&str, u64)> = n.kids.iter().map(|i| &t.nodes[*i as usize]).filter(|x| !x.gone && x.size > n.size / 40).map(|x| (&*x.name, x.size)).collect();
                inner.sort_by_key(|x| std::cmp::Reverse(x.1));
                inner.truncate(12);
                json!({ "id": id, "name": n.name, "path": p, "size": n.size, "files": n.files, "dir": n.dir, "changed": n.newest, "inner": inner })
            })
            .collect();
        let n = &t.nodes[at as usize];
        let mut crumbs = Vec::new();
        let mut x = at;
        loop {
            let p = t.shown(&t.path(x));
            crumbs.push(json!({ "name": if x == 0 { root_name(&self.ctx, &p) } else { file_name(&p) }, "path": p }));
            if x == 0 {
                break;
            }
            x = t.nodes[x as usize].parent;
        }
        crumbs.reverse();
        let used = self.disk().map(|d| d.0 - d.1).unwrap_or(0);
        Ok(json!({ "path": dir, "size": n.size, "files": n.files, "rest": n.size.saturating_sub(shown), "items": rows, "crumbs": crumbs, "denied": t.denied, "grown": if at == 0 { t.grown.clone() } else { json!([]) },
            // What the scan cannot see when it maps the whole disk: macOS itself, snapshots and other accounts.
            "hidden": if at == 0 && !t.root.starts_with(&self.ctx.home) { used.saturating_sub(n.size) } else { 0 } }))
    }

    /// Compares folder sizes with those of the last scan of the same place, then remembers the new ones.
    fn compare(&self, t: &Tree) -> Value {
        let file = self.ctx.data().join("sizes.json");
        let mut all: Map<String, Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let key = t.root.display().to_string();
        let mut sizes: BTreeMap<String, u64> = BTreeMap::new();
        let mut todo = vec![(0u32, String::new(), 0u8)];
        while let Some((n, rel, depth)) = todo.pop() {
            let x = &t.nodes[n as usize];
            if !x.dir || x.size < 50_000_000 {
                continue;
            }
            for k in &x.kids {
                if depth < 7 {
                    let name = &t.nodes[*k as usize].name;
                    todo.push((*k, if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") }, depth + 1));
                }
            }
            sizes.insert(rel, x.size);
        }
        let old = &all.get(&key).cloned().unwrap_or(Value::Null);
        let mut grown: Vec<(String, i64)> = Vec::new();
        if let Some(o) = old["sizes"].as_object() {
            let was = |p: &str| o.get(p).and_then(|v| v.as_i64());
            for (p, s) in &sizes {
                // A folder that was too small to be remembered counts as new only when its parent was there.
                let d = *s as i64 - was(p).unwrap_or(0);
                if !p.is_empty() && d >= 100_000_000 {
                    grown.push((p.clone(), d));
                }
            }
            // Name the folder that explains the growth, not everything above it.
            let g = grown.clone();
            grown.retain(|(p, d)| !g.iter().any(|(c, e)| c.starts_with(&format!("{p}/")) && *e * 10 >= *d * 8));
            grown.sort_by_key(|x| std::cmp::Reverse(x.1));
            grown.truncate(8);
        }
        let since = old["time"].as_i64();
        // Comparing with a scan of an hour ago says nothing, so the older one is kept for a day.
        if since.is_none_or(|s| now() - s > 20 * 3600) {
            all.insert(key, json!({ "time": now(), "sizes": sizes }));
            crate::settings::save(&file, &Value::Object(all));
        }
        json!({ "since": since, "items": grown.iter().map(|(p, d)| json!({ "path": t.shown(&t.root.join(p)), "name": file_name(Path::new(p)), "short": self.ctx.short(&t.shown(&t.root.join(p))), "by": d })).collect::<Vec<_>>() })
    }
}

fn root_name(ctx: &crate::ctx::Ctx, p: &Path) -> String {
    if p == ctx.home { "Home".into() } else if p == Path::new("/") || p == ctx.root { "This Mac".into() } else { file_name(p) }
}
