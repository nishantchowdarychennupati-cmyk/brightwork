//! Small helpers: running tools with a time limit, reading plists, encoding.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct Out {
    /// None when the tool was stopped at its time limit.
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}
impl Out {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
    /// The last useful line of an error, for people.
    pub fn reason(&self) -> String {
        if self.code.is_none() {
            return "It took too long and was stopped".into();
        }
        let t = if self.err.trim().is_empty() { &self.out } else { &self.err };
        t.trim().lines().last().unwrap_or("Unknown error").to_string()
    }
}

/// Runs a tool without a shell. Arguments are passed as they are, so a file name can never become a command.
pub fn run(cmd: &str, args: &[&str], limit: Duration) -> Result<Out, String> {
    let mut child = Command::new(cmd)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{cmd}: {e}"))?;
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let a = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let b = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let code = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break Some(s.code().unwrap_or(-1)),
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(if start.elapsed().as_millis() < 200 { 5 } else { 40 })),
        }
    };
    let text = |v: Vec<u8>| String::from_utf8_lossy(&v).into_owned();
    // A killed tool may leave a grandchild holding the pipe, so its output is not waited for.
    if code.is_none() {
        return Ok(Out { code, out: String::new(), err: String::new() });
    }
    Ok(Out { code, out: text(a.join().unwrap_or_default()), err: text(b.join().unwrap_or_default()) })
}

pub fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
pub const DAY: i64 = 86_400;

pub fn plist(p: &Path) -> Option<plist::Dictionary> {
    // Only regular files: opening a pipe that somebody named x.plist would wait forever.
    let m = p.metadata().ok()?;
    if !m.is_file() || m.len() > 32 << 20 {
        return None;
    }
    plist::Value::from_file(p).ok()?.into_dictionary()
}
pub fn pstr(d: &plist::Dictionary, k: &str) -> String {
    d.get(k).and_then(|v| v.as_string()).unwrap_or("").to_string()
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i > c.len() { '=' } else { T[(n >> (18 - 6 * i) & 63) as usize] as char });
        }
    }
    s
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}
/// `Name.app` without the ending.
pub fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Is version `a` newer than `b`? Compares the numbers only, so "1.10" is newer than "1.9".
pub fn newer(a: &str, b: &str) -> bool {
    let n = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse::<u64>().unwrap_or(u64::MAX)).collect::<Vec<_>>();
    let (x, y) = (n(a), n(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodes() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }
    #[test]
    fn versions() {
        assert!(newer("2.10", "2.9.4") && !newer("2.0", "2") && !newer("1.2", "1.2.1") && newer("8.1 (81100)", "8.0.9"));
    }
    #[test]
    fn time_limit() {
        let o = run("sleep", &["5"], Duration::from_millis(150)).unwrap();
        assert!(o.code.is_none());
        assert_eq!(run("echo", &["hi"], secs(5)).unwrap().out, "hi\n");
    }
}

/// "today", "yesterday", "12 days ago"
pub fn days_ago(t: i64) -> String {
    match (now() - t) / DAY {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        n if n < 60 => format!("{n} days ago"),
        n if n < 700 => format!("{} months ago", n / 30),
        n => format!("{} years ago", (n + 180) / 365),
    }
}

/// Takes a lock. If another thread failed while it held it, its data is still good enough to go on with.
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
