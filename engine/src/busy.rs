//! Which apps are running and which files are open. When it cannot be told, everything counts as in use:
//! deleting a database that an app still has open can make that app write until the disk is full.

use crate::ctx::Ctx;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub struct Busy {
    /// Bundle identifiers and names of running apps, in lower case.
    apps: Option<HashSet<String>>,
    /// Files and folders that a program of this account has open, in lower case.
    open: Option<Vec<PathBuf>>,
}

impl Busy {
    pub fn now(ctx: &Ctx) -> Busy {
        if ctx.fake {
            let list = |k: &str| std::env::var(k).ok().map(|v| v.split(',').filter(|s| !s.is_empty()).map(|s| s.to_lowercase()).collect::<Vec<_>>()).unwrap_or_default();
            return Busy { apps: Some(list("BRIGHTWORK_RUNNING").into_iter().collect()), open: Some(list("BRIGHTWORK_OPEN").into_iter().map(PathBuf::from).collect()) };
        }
        Busy { apps: running(), open: open_files() }
    }

    pub fn with(apps: &[&str], open: &[PathBuf]) -> Busy {
        Busy { apps: Some(apps.iter().map(|s| s.to_lowercase()).collect()), open: Some(open.iter().map(|p| low(p)).collect()) }
    }
    pub fn unknown() -> Busy {
        Busy { apps: None, open: None }
    }

    /// `owner` is a bundle identifier, or several separated by a space. A helper such as `com.google.Chrome.helper` counts too.
    pub fn app(&self, owner: &str) -> bool {
        let Some(apps) = &self.apps else { return true };
        owner.to_lowercase().split_whitespace().any(|o| apps.iter().any(|a| a == o || a.strip_prefix(o).is_some_and(|r| r.starts_with('.'))))
    }

    /// For a cache folder that only has a name: is an app running that could own it?
    pub fn could_own(&self, folder: &str) -> bool {
        let Some(apps) = &self.apps else { return true };
        let f = folder.to_lowercase();
        apps.iter().any(|a| {
            *a == f || f.strip_prefix(a.as_str()).is_some_and(|r| r.starts_with('.')) || a.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with('.')) || (!f.contains('.') && f.len() > 2 && a.split('.').any(|x| x == f))
        })
    }

    pub fn inside(&self, p: &Path) -> bool {
        let Some(open) = &self.open else { return true };
        let p = low(p);
        open.iter().any(|o| o.starts_with(&p))
    }
}
fn low(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().to_lowercase())
}

/// From two sources, because each one alone can miss something: macOS's list of apps is sometimes a moment behind, and
/// a program without a bundle has no identifier.
#[cfg(target_os = "macos")]
fn running() -> Option<HashSet<String>> {
    let mut all: HashSet<String> = crate::mac::running_apps()?.into_iter().flat_map(|a| [a.bundle.to_lowercase(), a.name.to_lowercase()]).collect();
    let paths: HashSet<PathBuf> = crate::mac::processes().into_iter().flat_map(|p| p.path.ancestors().filter(|a| a.extension().is_some_and(|x| x == "app")).map(Path::to_path_buf).collect::<Vec<_>>()).collect();
    for a in paths {
        all.insert(crate::util::stem(&a).to_lowercase());
        all.extend(crate::util::plist(&a.join("Contents/Info.plist")).map(|i| crate::util::pstr(&i, "CFBundleIdentifier").to_lowercase()));
    }
    all.remove("");
    Some(all)
}

#[cfg(target_os = "macos")]
fn open_files() -> Option<Vec<PathBuf>> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn proc_pidfdinfo(pid: i32, fd: i32, flavor: i32, buf: *mut libc::c_void, size: i32) -> i32;
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FdInfo {
        fd: i32,
        kind: u32,
    }
    const PIDLISTFDS: i32 = 1;
    const FD_VNODE: u32 = 1;
    const VNODEPATHINFO: i32 = 2;
    // struct vnode_fdinfowithpath: proc_fileinfo (24 bytes), vnode_info (152 bytes), then the path.
    const PATH_AT: usize = 24 + 152;
    const SIZE: usize = PATH_AT + 1024;

    let me = unsafe { libc::getuid() };
    let mut pids = vec![0i32; 8192];
    let n = unsafe { libc::proc_listpids(4 /* PROC_UID_ONLY */, me, pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    if n <= 0 {
        return None;
    }
    pids.truncate(n as usize / 4);
    let mut out = Vec::new();
    let mut fds: Vec<FdInfo> = vec![FdInfo { fd: 0, kind: 0 }; 4096];
    let mut info = vec![0u8; SIZE];
    for pid in pids.into_iter().filter(|p| *p > 0) {
        let n = unsafe { libc::proc_pidinfo(pid, PIDLISTFDS, 0, fds.as_mut_ptr().cast(), (fds.len() * 8) as i32) };
        if n <= 0 {
            continue; // it ended in the meantime
        }
        for f in fds[..n as usize / 8].iter().filter(|f| f.kind == FD_VNODE) {
            let n = unsafe { proc_pidfdinfo(pid, f.fd, VNODEPATHINFO, info.as_mut_ptr().cast(), SIZE as i32) };
            if n as usize >= SIZE {
                let p = &info[PATH_AT..];
                let end = p.iter().position(|b| *b == 0).unwrap_or(p.len());
                if end > 1 {
                    out.push(low(Path::new(OsStr::from_bytes(&p[..end]))));
                }
            }
        }
        // The program itself: a tool may run straight out of a cache folder.
        let mut path = [0u8; 4096];
        let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        if n > 0 {
            out.push(low(Path::new(OsStr::from_bytes(&path[..n as usize]))));
        }
    }
    Some(out)
}

#[cfg(not(target_os = "macos"))]
fn running() -> Option<HashSet<String>> {
    Some(HashSet::new())
}
#[cfg(not(target_os = "macos"))]
fn open_files() -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in std::fs::read_dir("/proc").ok()?.flatten().filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit())) {
        for f in std::fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten() {
            if let Ok(t) = std::fs::read_link(f.path()) {
                out.push(low(&t));
            }
        }
    }
    Some(out)
}
