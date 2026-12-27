//! Where things are. Tests point `root` at a small fake Mac; real use leaves it at `/`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Ctx {
    pub home: PathBuf,
    pub root: PathBuf,
    /// This account's private temporary folder and the cache folder beside it.
    pub tmp: PathBuf,
    pub uid: u32,
    pub fake: bool,
}

impl Ctx {
    pub fn real() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/var/empty"));
        let tmp = std::env::temp_dir();
        let tmp = tmp.canonicalize().unwrap_or(tmp);
        Ctx { home, root: PathBuf::from("/"), tmp, uid: unsafe { libc::getuid() }, fake: false }
    }

    pub fn fake(root: &Path) -> Self {
        let root = root.canonicalize().expect("fake root exists");
        Ctx { home: root.join("Users/me"), tmp: root.join("private/var/folders/ab/cd/T"), root, uid: unsafe { libc::getuid() }, fake: true }
    }

    pub fn from_env() -> Self {
        match std::env::var_os("BRIGHTWORK_ROOT") {
            Some(r) => Ctx::fake(Path::new(&r)),
            None => Ctx::real(),
        }
    }

    pub fn home(&self, rel: &str) -> PathBuf {
        self.home.join(rel)
    }
    pub fn lib(&self, rel: &str) -> PathBuf {
        self.home.join("Library").join(rel)
    }
    /// A system path such as `/Applications`, inside the fake Mac when there is one.
    pub fn sys(&self, abs: &str) -> PathBuf {
        self.root.join(abs.trim_start_matches('/'))
    }
    /// Brightwork's own files.
    pub fn data(&self) -> PathBuf {
        self.lib("Application Support/Brightwork")
    }
    /// `~/…` for people.
    pub fn short(&self, p: &Path) -> String {
        if let Ok(r) = p.strip_prefix(&self.home) {
            return if r.as_os_str().is_empty() { "~".into() } else { format!("~/{}", r.display()) };
        }
        if self.fake {
            if let Ok(r) = p.strip_prefix(&self.root) {
                return format!("/{}", r.display());
            }
        }
        p.display().to_string()
    }

    /// Fills in `~` and `*`. `*` matches within one name and never a hidden one.
    pub fn expand(&self, pattern: &str) -> Vec<PathBuf> {
        let (base, rest) = match pattern.strip_prefix("~/") {
            Some(r) => (self.home.clone(), r),
            None => (self.root.clone(), pattern.trim_start_matches('/')),
        };
        let mut found = vec![base];
        for part in rest.split('/').filter(|s| !s.is_empty()) {
            if !part.contains('*') {
                found = found.into_iter().map(|p| p.join(part)).collect();
                continue;
            }
            let mut next = Vec::new();
            for p in found {
                let Ok(rd) = std::fs::read_dir(&p) else { continue };
                for e in rd.flatten() {
                    let n = e.file_name();
                    let n = n.to_string_lossy();
                    if (!n.starts_with('.') || part.starts_with('.')) && glob(part, &n) {
                        next.push(e.path());
                    }
                }
            }
            next.sort();
            found = next;
        }
        found.retain(|p| p.symlink_metadata().is_ok());
        found
    }
}

/// `*` in the pattern stands for any run of characters. Letter case is ignored, as on a Mac disk.
pub fn glob(pattern: &str, name: &str) -> bool {
    let (p, n) = (pattern.to_lowercase(), name.to_lowercase());
    let mut parts = p.split('*');
    let Some(mut rest) = n.strip_prefix(parts.next().unwrap_or("")) else { return false };
    if !p.contains('*') {
        return rest.is_empty();
    }
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::glob;
    #[test]
    fn globs() {
        assert!(glob("Profile *", "Profile 12"));
        assert!(glob("*.dmg", "A.DMG"));
        assert!(glob("a*b*c", "a1b2c"));
        assert!(!glob("a*b*c", "a1c2b"));
        assert!(glob("*", "x"));
        assert!(!glob("abc", "abcd"));
        assert!(!glob("mcp-*", "chromium-1"));
    }
}
