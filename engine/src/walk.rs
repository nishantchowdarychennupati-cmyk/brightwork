//! Walks folders on several threads and adds up what is inside.

use crate::util::lock;
use crate::attrs::{self, Entry, Kind};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

pub struct Dir {
    pub path: PathBuf,
    /// Which of the caller's starting points this folder belongs to, or any number the caller likes.
    pub tag: u32,
    pub depth: u16,
}

/// Shared by everything that takes a while: says whether to stop, and how far it is.
#[derive(Default)]
pub struct Pace {
    pub stop: AtomicBool,
    pub files: AtomicU64,
}
impl Pace {
    pub fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
}

fn threads() -> usize {
    // Reading metadata gets faster up to about eight threads, then it only adds heat.
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8)
}

/// Calls `visit` once for every folder reachable from `seeds`. `visit` pushes the subfolders it wants to see next.
/// Every thread has a state of its own, and all of them are returned.
pub fn traverse<S: Send>(
    seeds: Vec<Dir>,
    pace: &Pace,
    init: impl Fn() -> S + Sync,
    visit: impl Fn(&mut S, &Dir, io::Result<&mut Vec<Entry>>, &mut Vec<Dir>) + Sync,
) -> Vec<S> {
    let queue = Mutex::new((seeds, 0usize)); // folders to read, threads that are reading
    let wake = Condvar::new();
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads())
            .map(|_| {
                sc.spawn(|| {
                    let mut s = init();
                    let (mut buf, mut entries, mut more) = (Vec::new(), Vec::new(), Vec::new());
                    loop {
                        let dir = {
                            let mut q = lock(&queue);
                            loop {
                                if pace.stopped() {
                                    wake.notify_all();
                                    return s;
                                }
                                if let Some(d) = q.0.pop() {
                                    q.1 += 1;
                                    break d;
                                }
                                if q.1 == 0 {
                                    wake.notify_all();
                                    return s;
                                }
                                q = wake.wait_timeout(q, std::time::Duration::from_millis(50)).unwrap().0;
                            }
                        };
                        entries.clear();
                        let r = attrs::list(&dir.path, &mut buf, &mut |e| entries.push(e));
                        pace.files.fetch_add(entries.len() as u64, Relaxed);
                        visit(&mut s, &dir, r.map(|_| &mut entries), &mut more);
                        let mut q = lock(&queue);
                        q.1 -= 1;
                        q.0.append(&mut more);
                        wake.notify_all();
                    }
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().expect("walker thread")).collect()
    })
}

/// What one item on disk weighs.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Measure {
    /// Blocks the item occupies, the figure Finder shows.
    pub alloc: u64,
    /// What the disk gets back when it is deleted.
    pub free: u64,
    pub files: u64,
    /// Newest change to any file inside.
    pub newest: i64,
    /// Folders macOS did not let us open, so the numbers are a lower bound.
    pub denied: u32,
}

#[derive(Default)]
struct Part {
    m: Measure,
    /// inode -> (names seen, names there are, size)
    links: HashMap<u64, (u32, u32, u64)>,
    /// clone id -> (copies seen, copies there are, largest, bytes of their own)
    clones: HashMap<u64, (u32, u32, u64, u64)>,
}
impl Part {
    fn add(&mut self, e: &Entry) {
        self.m.files += 1;
        self.m.newest = self.m.newest.max(e.modified);
        if e.links > 1 {
            self.links.entry(e.ino).or_insert((0, e.links, e.alloc)).0 += 1;
        } else if e.shares {
            self.m.alloc += e.alloc;
            let c = self.clones.entry(e.clone).or_insert((0, e.clones, 0, 0));
            c.0 += 1;
            c.2 = c.2.max(e.alloc);
            c.3 += e.private;
        } else {
            self.m.alloc += e.alloc;
            self.m.free += e.alloc;
        }
    }
    fn merge(&mut self, o: Part) {
        self.m.alloc += o.m.alloc;
        self.m.free += o.m.free;
        self.m.files += o.m.files;
        self.m.newest = self.m.newest.max(o.m.newest);
        self.m.denied += o.m.denied;
        for (k, v) in o.links {
            self.links.entry(k).or_insert((0, v.1, v.2)).0 += v.0;
        }
        for (k, v) in o.clones {
            let c = self.clones.entry(k).or_insert((0, v.1, 0, 0));
            c.0 += v.0;
            c.2 = c.2.max(v.2);
            c.3 += v.3;
        }
    }
    /// Files that share storage count only once it is known whether everyone who shares is inside.
    fn seal(self) -> Measure {
        let mut m = self.m;
        for (seen, all, size) in self.links.into_values() {
            m.alloc += size;
            if seen >= all {
                m.free += size;
            }
        }
        for (seen, all, largest, own) in self.clones.into_values() {
            m.free += if all > 0 && seen >= all { largest.max(own) } else { own };
        }
        m
    }
}

/// Weighs many items at once. Links are not followed and other disks mounted inside are not entered.
pub fn measure(paths: &[PathBuf], pace: &Pace) -> Vec<Measure> {
    let mut total: Vec<Part> = paths.iter().map(|_| Part::default()).collect();
    let mut seeds = Vec::new();
    let mut devs = vec![0u64; paths.len()];
    for (i, p) in paths.iter().enumerate() {
        match attrs::one(p) {
            Ok(e) if e.kind == Kind::Dir => {
                devs[i] = e.dev;
                total[i].m.newest = e.modified;
                seeds.push(Dir { path: p.clone(), tag: i as u32, depth: 0 });
            }
            Ok(e) if e.kind == Kind::File => total[i].add(&e),
            _ => {}
        }
    }
    let parts = traverse(seeds, pace, HashMap::<u32, Part>::new, |s, d, r, more| {
        let part = s.entry(d.tag).or_default();
        let Ok(entries) = r else {
            part.m.denied += 1;
            return;
        };
        for e in entries.iter() {
            match e.kind {
                Kind::File => part.add(e),
                Kind::Dir if e.dev == devs[d.tag as usize] => more.push(Dir { path: d.path.join(&e.name), tag: d.tag, depth: d.depth.saturating_add(1) }),
                _ => {}
            }
        }
    });
    for s in parts {
        for (i, p) in s {
            total[i as usize].merge(p);
        }
    }
    total.into_iter().map(Part::seal).collect()
}

pub fn weigh(p: &Path) -> Measure {
    measure(std::slice::from_ref(&p.to_path_buf()), &Pace::default())[0]
}

/// The entries of one folder, or nothing when it cannot be read.
pub fn entries(dir: &Path) -> Vec<Entry> {
    let mut v = Vec::new();
    let _ = attrs::list(dir, &mut Vec::new(), &mut |e| v.push(e));
    v
}
