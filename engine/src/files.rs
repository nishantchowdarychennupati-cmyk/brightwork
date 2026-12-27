//! Your own files: large ones, old ones, copies, pictures that look alike, and downloads from iCloud.

use crate::attrs::{Entry, Kind};
use crate::guard::is_collection;
use crate::remove::{Item, Method};
use crate::util::{file_name, secs};
use crate::walk::{self, Dir};
use crate::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Folders Finder shows as one file. Never reach inside them.
const PACKAGES: &[&str] = &[
    "app", "band", "bundle", "framework", "sparsebundle", "xcodeproj", "xcworkspace", "pages", "numbers", "key", "rtfd", "logicx", "vmwarevm", "pvm", "utm", "plugin", "kext", "component", "vst", "vst3", "prefpane", "qlgenerator", "download",
    "lproj", "scptd", "dsym", "xcarchive", "docset", "playground", "sketch", "graffle", "nib", "mpkg", "epub", "textbundle", "oo3", "photoslibrary", "aplibrary",
];
const SKIP: &[&str] = &["node_modules", "Library", "Applications", "venv", "__pycache__", "site-packages", "Pods", "DerivedData"];

pub struct Found {
    pub path: PathBuf,
    pub e: Entry,
}
impl Found {
    fn free(&self) -> u64 {
        if self.e.links > 1 { 0 } else if self.e.shares { self.e.private } else { self.e.alloc }
    }
}

fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP.contains(&name) || is_collection(name) || name.rsplit_once('.').is_some_and(|(_, e)| PACKAGES.contains(&e.to_lowercase().as_str()))
}
pub fn kind_of(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default().as_str() {
        "mov" | "mp4" | "m4v" | "mkv" | "avi" | "webm" | "mts" | "mxf" | "braw" | "r3d" => "video",
        "mp3" | "wav" | "aif" | "aiff" | "flac" | "m4a" | "ogg" | "caf" => "audio",
        "jpg" | "jpeg" | "png" | "heic" | "tif" | "tiff" | "gif" | "webp" | "psd" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "raw" | "svg" | "avif" => "picture",
        "zip" | "rar" | "7z" | "gz" | "tar" | "tgz" | "bz2" | "xz" | "zst" => "archive",
        "dmg" | "pkg" | "iso" | "xip" | "img" | "ipsw" | "sparseimage" | "vmdk" | "qcow2" | "vdi" => "disk image",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers" | "key" | "txt" | "md" | "csv" | "epub" => "document",
        "gguf" | "safetensors" | "ckpt" | "pt" | "onnx" | "bin" => "model or data",
        _ => "other",
    }
}

impl Engine {
    /// All files in these folders that `keep` wants. Placeholders of files that are only in iCloud are left out:
    /// reading one would download it.
    fn find_files(&self, roots: &[PathBuf], tell: crate::Tell, keep: impl Fn(&Entry) -> bool + Sync) -> Vec<Found> {
        self.pace.stop.store(false, Relaxed);
        self.pace.files.store(0, Relaxed);
        let g = self.guard();
        let seeds = roots.iter().filter(|r| r.is_dir()).map(|r| Dir { path: r.clone(), tag: 0, depth: 0 }).collect();
        let last = Mutex::new(std::time::Instant::now());
        let v = walk::traverse(seeds, &self.pace, Vec::new, |s: &mut Vec<Found>, d, r, more| {
            if let Ok(mut l) = last.try_lock() {
                if l.elapsed() > secs(1) / 5 {
                    *l = std::time::Instant::now();
                    tell(json!({ "label": format!("{} files checked", self.pace.files.load(Relaxed)) }));
                }
            }
            for e in r.into_iter().flat_map(|v| v.drain(..)) {
                match e.kind {
                    Kind::Dir if !skip_dir(&e.name.to_string_lossy()) => {
                        let p = d.path.join(&e.name);
                        if !g.excluded(&p) {
                            more.push(Dir { path: p, tag: 0, depth: d.depth + 1 });
                        }
                    }
                    Kind::File if e.alloc > 0 && !e.dataless && !e.name.to_string_lossy().starts_with('.') && keep(&e) => s.push(Found { path: d.path.join(&e.name), e }),
                    _ => {}
                }
            }
        });
        let mut v: Vec<Found> = v.into_iter().flatten().filter(|f| !g.excluded(&f.path)).collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        v
    }

    fn add_file(&self, scope: &'static str, f: &Found, group: Option<u32>) -> u64 {
        let mut i = Item::new(scope, &f.path, Method::Trash).size(f.e.alloc, f.free());
        i.group = group;
        self.reg.lock().unwrap().add(i)
    }
    fn show(&self, id: u64, f: &Found, used: i64) -> Value {
        json!({ "id": id, "name": file_name(&f.path), "path": self.ctx.short(&f.path), "size": f.e.alloc, "free": f.free(), "kind": kind_of(&file_name(&f.path)), "used": used, "changed": f.e.modified, "created": f.e.created })
    }

    pub fn large(&self, min: u64, tell: crate::Tell) -> Result<Value, String> {
        self.reg.lock().unwrap().reset("large");
        let mut v = self.find_files(&[self.ctx.home.clone()], tell, |e| e.alloc >= min);
        if self.pace.stopped() {
            return Err("Stopped".into());
        }
        v.sort_by_key(|f| std::cmp::Reverse(f.e.alloc));
        v.truncate(500);
        tell(json!({ "label": "Asking macOS when each one was last opened" }));
        let used = self.last_used(&v.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
        Ok(json!(v
            .iter()
            .zip(used)
            .map(|(f, u)| {
                // Without a record, the newest of the file's own dates is the best answer there is.
                let u = if u > 0 { u.max(f.e.modified) } else { f.e.accessed.max(f.e.modified) };
                self.show(self.add_file("large", f, None), f, u)
            })
            .collect::<Vec<_>>()))
    }

    pub fn downloads(&self) -> Result<Value, String> {
        self.reg.lock().unwrap().reset("downloads");
        let dir = self.ctx.home("Downloads");
        let mut list: Vec<Entry> = walk::entries(&dir).into_iter().filter(|e| !e.name.to_string_lossy().starts_with('.')).collect();
        list.sort_by_key(|e| std::cmp::Reverse(e.created));
        let paths: Vec<PathBuf> = list.iter().map(|e| dir.join(&e.name)).collect();
        let sizes = walk::measure(&paths, &self.pace);
        let used = self.last_used(&paths);
        let mut out: Vec<Value> = Vec::new();
        for (((p, e), m), u) in paths.iter().zip(&list).zip(sizes).zip(used) {
            let id = self.reg.lock().unwrap().add(Item::new("downloads", p, Method::Trash).size(m.alloc, m.free));
            let u = if u > 0 { u } else { e.accessed.max(e.modified) };
            out.push(json!({ "id": id, "name": file_name(p), "path": self.ctx.short(p), "size": m.alloc, "free": m.free, "kind": if e.kind == Kind::Dir { "folder" } else { kind_of(&file_name(p)) }, "used": u, "changed": m.newest, "created": e.created }));
        }
        out.sort_by_key(|v| std::cmp::Reverse(v["size"].as_u64()));
        Ok(json!(out))
    }

    pub fn duplicates(&self, min: u64, tell: crate::Tell) -> Result<Value, String> {
        self.reg.lock().unwrap().reset("dupes");
        let files = self.find_files(&[self.ctx.home.clone()], tell, |e| e.logical >= min);
        let mut by: HashMap<u64, Vec<Found>> = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for f in files {
            // A second name for the same file is not a second copy.
            if seen.insert((f.e.dev, f.e.ino)) {
                by.entry(f.e.logical).or_default().push(f);
            }
        }
        let groups: Vec<Vec<Found>> = by.into_values().filter(|g| g.len() > 1).collect();
        // First the beginning and the end of each file, then all of it.
        let groups = self.split(groups, tell, "Comparing the first bytes", |p, n| hash_ends(p, n));
        let groups = self.split(groups, tell, "Comparing", |p, _| hash_all(p, &self.pace));
        if self.pace.stopped() {
            return Err("Stopped".into());
        }
        let mut out: Vec<Value> = groups
            .into_iter()
            .enumerate()
            .map(|(n, mut g)| {
                g.sort_by_cached_key(|f| (copy_score(&f.path, &self.ctx.home), f.e.created, f.path.as_os_str().len()));
                let first = &g[0].e;
                // Clones already share their storage, so removing one frees nothing.
                let shared = first.shares && g[1..].iter().all(|f| f.e.shares && f.e.clone == first.clone && f.e.clone != 0);
                let extra: u64 = g[1..].iter().map(|f| f.free()).sum();
                let files: Vec<Value> = g.iter().map(|f| self.show(self.add_file("dupes", f, Some(n as u32)), f, f.e.modified)).collect();
                json!({ "size": first.alloc, "extra": extra, "shared": shared, "files": files })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse(g["extra"].as_u64()));
        Ok(json!(out))
    }

    /// Splits groups of possible copies by a key that several threads compute.
    fn split(&self, groups: Vec<Vec<Found>>, tell: crate::Tell, label: &str, key: impl Fn(&Path, u64) -> Option<[u8; 32]> + Sync) -> Vec<Vec<Found>> {
        let flat: Vec<(usize, Found)> = groups.into_iter().enumerate().flat_map(|(i, g)| g.into_iter().map(move |f| (i, f))).collect();
        let paths: Vec<(&Path, u64)> = flat.iter().map(|(_, f)| (f.path.as_path(), f.e.logical)).collect();
        let keys = parallel(paths.len(), 6, |i| {
            if self.pace.stopped() {
                return None;
            }
            if i % 8 == 0 {
                tell(json!({ "label": format!("{label}: {}", file_name(paths[i].0)), "done": i, "total": paths.len() }));
            }
            key(paths[i].0, paths[i].1)
        });
        let mut m: HashMap<(usize, [u8; 32]), Vec<Found>> = HashMap::new();
        for ((g, f), k) in flat.into_iter().zip(keys) {
            if let Some(k) = k {
                m.entry((g, k)).or_default().push(f);
            }
        }
        let mut v: Vec<_> = m.into_values().filter(|g| g.len() > 1).collect();
        v.sort_by(|a, b| a[0].path.cmp(&b[0].path));
        v
    }

    /// The same files again, to be merged instead of removed. Returns numbers for `prepare`.
    pub fn as_merge(&self, ids: &[u64]) -> Result<Vec<u64>, String> {
        let mut reg = self.reg.lock().unwrap();
        reg.reset("merge");
        let groups: std::collections::HashSet<u32> = ids.iter().filter_map(|i| reg.get(*i)).filter(|i| i.scope == "dupes").filter_map(|i| i.group).collect();
        let all: Vec<(u64, Item)> = reg.each("dupes").filter(|(_, i)| i.group.is_some_and(|g| groups.contains(&g))).map(|(k, i)| (k, i.clone())).collect();
        let mut out = Vec::new();
        for (id, mut i) in all {
            let chosen = ids.contains(&id);
            i.scope = "merge";
            i.method = if chosen { Method::Merge } else { Method::Look };
            let n = reg.add(i);
            if chosen {
                out.push(n);
            }
        }
        if out.is_empty() { Err("Choose the extra copies first".into()) } else { Ok(out) }
    }

    pub fn similar(&self, tell: crate::Tell) -> Result<Value, String> {
        self.reg.lock().unwrap().reset("similar");
        const EXT: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "webp", "avif", "bmp"];
        let mut v = self.find_files(&[self.ctx.home.clone()], tell, |e| e.logical > 10_000 && Path::new(&e.name).extension().is_some_and(|x| EXT.contains(&x.to_string_lossy().to_lowercase().as_str())));
        let left = v.len().saturating_sub(20_000);
        v.sort_by_key(|f| std::cmp::Reverse(f.e.modified));
        v.truncate(20_000);
        let looks = parallel(v.len(), 6, |i| {
            if self.pace.stopped() {
                return None;
            }
            if i % 10 == 0 {
                tell(json!({ "label": file_name(&v[i].path), "done": i, "total": v.len() }));
            }
            crate::pictures::look(&v[i].path)
        });
        if self.pace.stopped() {
            return Err("Stopped".into());
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, l) in looks.iter().enumerate() {
            let Some(l) = l else { continue };
            match groups.iter_mut().find(|g| looks[g[0]].as_ref().is_some_and(|f| f.like(l))) {
                Some(g) => g.push(i),
                None => groups.push(vec![i]),
            }
        }
        let mut n = 0;
        let mut out: Vec<Value> = groups
            .into_iter()
            .filter(|g| g.len() > 1)
            .map(|mut g| {
                n += 1;
                // The most pixels first, then the largest file.
                g.sort_by_key(|&i| std::cmp::Reverse((looks[i].as_ref().map(|l| l.width as u64 * l.height as u64), v[i].e.logical)));
                let extra: u64 = g[1..].iter().map(|&i| v[i].free()).sum();
                let files: Vec<Value> = g
                    .iter()
                    .map(|&i| {
                        let mut x = self.show(self.add_file("similar", &v[i], Some(n)), &v[i], v[i].e.modified);
                        let l = looks[i].as_ref().unwrap();
                        x["pixels"] = json!(format!("{} × {}", l.width, l.height));
                        x["file"] = json!(v[i].path);
                        x
                    })
                    .collect();
                json!({ "extra": extra, "files": files })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse(g["extra"].as_u64()));
        Ok(json!({ "groups": out, "left": left }))
    }

    /// Files from iCloud Drive and other services that take up space here.
    pub fn cloud(&self, tell: crate::Tell) -> Result<Value, String> {
        self.pace.stop.store(false, Relaxed);
        self.reg.lock().unwrap().reset("cloud");
        let mut roots = vec![(self.ctx.lib("Mobile Documents"), "iCloud Drive".to_string(), true)];
        for d in ["Desktop", "Documents"] {
            if synced_with_icloud(&self.ctx.home(d)) {
                roots.push((self.ctx.home(d), format!("iCloud {d}"), true));
            }
        }
        for e in walk::entries(&self.ctx.lib("CloudStorage")).iter().filter(|e| e.kind == Kind::Dir) {
            let n = e.name.to_string_lossy().into_owned();
            roots.push((self.ctx.lib("CloudStorage").join(&e.name), n.split('-').next().unwrap_or(&n).to_string(), false));
        }
        let mut out = Vec::new();
        for (root, tag, icloud) in roots.into_iter().filter(|r| r.0.is_dir()) {
            tell(json!({ "label": tag }));
            for f in self.find_files(&[root], tell, |e| e.alloc >= 1 << 20) {
                let id = self.reg.lock().unwrap().add(Item::new("cloud", &f.path, if icloud { Method::Evict } else { Method::Look }).size(f.e.alloc, f.free()));
                let mut x = self.show(id, &f, f.e.accessed.max(f.e.modified));
                (x["tag"], x["can"]) = (json!(tag), json!(icloud));
                out.push(x);
            }
        }
        out.sort_by_key(|v: &Value| std::cmp::Reverse(v["size"].as_u64()));
        out.truncate(500);
        Ok(json!(out))
    }
}

/// How much a file looks like the copy rather than the original. Lower is more original.
fn copy_score(p: &Path, home: &Path) -> u32 {
    let n = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let numbered = n.ends_with(')') && n.rsplit_once('(').is_some_and(|(_, x)| x[..x.len() - 1].bytes().all(|b| b.is_ascii_digit()));
    let copy = n.contains(" copy") || n.starts_with("copy of") || n.contains("-copy") || numbered;
    copy as u32 * 4 + (p.starts_with(home.join("Downloads")) as u32) * 2 + p.starts_with(home.join("Desktop")) as u32
}

/// Runs `f` for 0..n on several threads and returns the answers in order.
pub fn parallel<T: Send>(n: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads.min(n.max(1)))
            .map(|_| {
                s.spawn(|| {
                    let mut v = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        if i >= n {
                            return v;
                        }
                        v.push((i, f(i)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("worker")).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

fn hash_ends(p: &Path, size: u64) -> Option<[u8; 32]> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut b = vec![0u8; 16 * 1024];
    let mut h = blake3::Hasher::new();
    let n = f.read(&mut b).ok()?;
    h.update(&b[..n]);
    if size > 32 * 1024 {
        f.seek(SeekFrom::End(-(b.len() as i64))).ok()?;
        let n = f.read(&mut b).ok()?;
        h.update(&b[..n]);
    }
    Some(*h.finalize().as_bytes())
}
fn hash_all(p: &Path, pace: &walk::Pace) -> Option<[u8; 32]> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut b = vec![0u8; 1 << 20];
    let mut h = blake3::Hasher::new();
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(*h.finalize().as_bytes()),
            _ if pace.stopped() => return None,
            n => h.update(&b[..n]),
        };
    }
}

/// Replaces `copy` with a file that shares its storage with `keep`. Both stay usable and independent: changing one does
/// not change the other. Anything unexpected leaves `copy` as it was.
pub fn merge(keep: &Path, copy: &Path) -> Result<(), String> {
    let (a, b) = (crate::attrs::one(keep).map_err(|e| e.to_string())?, crate::attrs::one(copy).map_err(|e| e.to_string())?);
    if a.kind != Kind::File || b.kind != Kind::File || a.links > 1 || b.links > 1 {
        return Err("Only plain files can be merged".into());
    }
    if a.dev != b.dev {
        return Err("The copies are on different disks".into());
    }
    let pace = walk::Pace::default();
    let (h, h2) = (hash_all(keep, &pace), hash_all(copy, &pace));
    if h.is_none() || h != h2 {
        return Err("The copies are no longer the same".into());
    }
    let name = copy.file_name().ok_or("The path is not valid")?.to_string_lossy();
    let tmp = copy.with_file_name(format!(".{name}.brightwork-{}", std::process::id()));
    let r = (|| {
        clone_file(keep, &tmp)?;
        // The date, permissions, tags and comments of the copy stay its own.
        copy_metadata(copy, &tmp)?;
        if hash_all(&tmp, &pace) != h {
            return Err("The merged file did not match, so nothing was changed".into());
        }
        // Somebody may have saved the file while it was compared.
        if crate::attrs::one(copy).ok().map(|n| (n.ino, n.modified, n.logical)) != Some((b.ino, b.modified, b.logical)) {
            return Err("It changed while it was compared".to_string());
        }
        std::fs::rename(&tmp, copy).map_err(|e| e.to_string())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

#[cfg(target_os = "macos")]
fn cpath(p: &Path) -> Result<std::ffi::CString, String> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| "The path is not valid".to_string())
}
#[cfg(target_os = "macos")]
fn clone_file(from: &Path, to: &Path) -> Result<(), String> {
    let (a, b) = (cpath(from)?, cpath(to)?);
    if unsafe { libc::clonefile(a.as_ptr(), b.as_ptr(), 0) } == 0 { Ok(()) } else { Err(format!("This disk cannot share storage between files ({})", std::io::Error::last_os_error())) }
}
#[cfg(target_os = "macos")]
fn copy_metadata(from: &Path, to: &Path) -> Result<(), String> {
    extern "C" {
        fn copyfile(from: *const libc::c_char, to: *const libc::c_char, state: *mut libc::c_void, flags: u32) -> i32;
    }
    let (a, b) = (cpath(from)?, cpath(to)?);
    // COPYFILE_ACL | COPYFILE_STAT | COPYFILE_XATTR
    if unsafe { copyfile(a.as_ptr(), b.as_ptr(), std::ptr::null_mut(), 1 | 2 | 4) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}
#[cfg(target_os = "macos")]
fn synced_with_icloud(p: &Path) -> bool {
    let Ok(c) = cpath(p) else { return false };
    [c"com.apple.icloud.desktop", c"com.apple.file-provider-domain-id"].iter().any(|n| unsafe { libc::getxattr(c.as_ptr(), n.as_ptr(), std::ptr::null_mut(), 0, 0, 0) } >= 0)
}

// Other systems only run the tests, where an ordinary copy shows that nothing gets lost.
#[cfg(not(target_os = "macos"))]
fn clone_file(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
}
#[cfg(not(target_os = "macos"))]
fn copy_metadata(from: &Path, to: &Path) -> Result<(), String> {
    let m = from.metadata().map_err(|e| e.to_string())?;
    std::fs::set_permissions(to, m.permissions()).map_err(|e| e.to_string())?;
    let f = std::fs::File::options().write(true).open(to).map_err(|e| e.to_string())?;
    f.set_modified(m.modified().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
#[cfg(not(target_os = "macos"))]
fn synced_with_icloud(_: &Path) -> bool {
    false
}
