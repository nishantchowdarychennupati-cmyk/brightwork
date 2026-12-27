//! Build folders of projects nobody works on.
//!
//! A folder only counts when the file of the tool that makes it lies right next to it, so a folder somebody happened to
//! call "target" is never offered. One recent change anywhere in the project keeps all of it.

use crate::attrs::Kind;
use crate::util::{file_name, now, DAY};
use crate::{walk, Engine};
use std::path::{Path, PathBuf};

pub struct Old {
    pub path: PathBuf,
    pub project: String,
    pub name: String,
    pub last: i64,
}

const NODE: &[&str] = &["node_modules", ".next", ".nuxt", ".turbo", ".svelte-kit", ".parcel-cache", ".angular", ".expo", ".output"];
const PYTHON: &[&str] = &[".venv", "venv", ".tox", ".nox", ".mypy_cache", ".pytest_cache", ".ruff_cache"];
const JVM: &[&str] = &["build", ".gradle"];
/// The tool's file, and the folders next to it that the tool can make again. "dist" and "vendor" are left out on
/// purpose: both can hold code somebody wrote by hand.
const TOOLS: &[(&str, &[&str])] = &[
    ("package.json", NODE), ("Cargo.toml", &["target"]), ("pom.xml", &["target"]), ("pyproject.toml", PYTHON), ("requirements.txt", PYTHON), ("setup.py", PYTHON), ("Pipfile", PYTHON), ("Podfile", &["Pods"]), ("Package.swift", &[".build"]),
    ("pubspec.yaml", &["build", ".dart_tool"]), ("build.gradle", JVM), ("build.gradle.kts", JVM), ("settings.gradle", JVM), ("settings.gradle.kts", JVM), ("mix.exs", &["_build", "deps"]), ("build.zig", &[".zig-cache", "zig-cache", "zig-out"]),
    ("stack.yaml", &[".stack-work"]), ("elm.json", &["elm-stuff"]), ("CMakePresets.json", &["cmake-build-debug", "cmake-build-release"]),
];
const PLACES: &[&str] = &["Developer", "Projects", "projects", "Code", "code", "dev", "src", "repos", "git", "GitHub", "work", "workspace", "Sites", "Documents/GitHub", "Documents/Projects", "Documents/Code", "Desktop/Projects"];
const DAYS: i64 = 30;

pub fn find(e: &Engine) -> Vec<Old> {
    let mut places: Vec<PathBuf> = PLACES.iter().map(|p| e.ctx.home(p)).collect();
    places.extend(e.settings().projects.iter().map(PathBuf::from).filter(|p| p.starts_with(&e.ctx.home)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in places {
        // "Code" and "code" are one folder on most Macs.
        if crate::guard::Ident::of(&p).is_some_and(|i| i.dir && seen.insert((i.dev, i.ino))) {
            look(e, &p, 0, &mut out);
        }
    }
    out
}

fn look(e: &Engine, dir: &Path, depth: u8, out: &mut Vec<Old>) {
    if e.pace.stopped() {
        return;
    }
    let list = walk::entries(dir);
    if list.iter().any(|x| x.name == ".git" || TOOLS.iter().any(|(m, _)| x.name == *m)) {
        project(e, dir, out);
    } else if depth < 3 {
        for x in list.iter().filter(|x| x.kind == Kind::Dir && !x.name.to_string_lossy().starts_with('.')) {
            look(e, &dir.join(&x.name), depth + 1, out);
        }
    }
}

fn project(e: &Engine, root: &Path, out: &mut Vec<Old>) {
    let limit = now() - DAYS * DAY;
    // Git touches these with every commit and checkout. That settles most active projects without reading any source.
    let stamp = |p: PathBuf| crate::attrs::one(&p).map(|x| x.modified).unwrap_or(0);
    let mut newest = [".git/index", ".git/HEAD", ".git/logs/HEAD"].iter().map(|p| stamp(root.join(p))).max().unwrap_or(0);
    if newest >= limit {
        return;
    }
    let (mut found, mut dirs, mut read) = (Vec::new(), vec![(root.to_path_buf(), 0u8)], 0);
    while let Some((dir, depth)) = dirs.pop() {
        let list = walk::entries(&dir);
        read += list.len();
        if read > 200_000 || e.pace.stopped() {
            return; // too large to check in full, so it counts as active
        }
        let made: Vec<&str> = TOOLS.iter().filter(|(m, _)| list.iter().any(|x| x.name == *m)).flat_map(|(_, d)| d.iter().copied()).collect();
        for x in &list {
            let n = x.name.to_string_lossy();
            let p = dir.join(&x.name);
            if made.contains(&n.as_ref()) && (!n.contains("venv") || p.join("pyvenv.cfg").exists()) {
                if x.kind != Kind::Dir {
                    continue;
                }
                // Somebody still runs the project when its packages were filled lately.
                newest = newest.max(x.modified).max(walk::entries(&p).iter().filter(|y| y.name != ".DS_Store").map(|y| y.modified).max().unwrap_or(0));
                if depth <= 4 {
                    found.push((p, n.into_owned()));
                }
            } else if x.kind == Kind::Dir && n == ".git" || n == ".DS_Store" {
                continue;
            } else {
                newest = newest.max(x.modified);
                if x.kind == Kind::Dir {
                    dirs.push((p, depth + 1));
                }
            }
            if newest >= limit {
                return;
            }
        }
    }
    let name = file_name(root);
    out.extend(found.into_iter().map(|(path, n)| Old { path, project: name.clone(), name: n, last: newest }));
}
