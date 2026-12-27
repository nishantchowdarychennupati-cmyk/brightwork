//! Reads a whole folder's metadata at once.
//!
//! On a Mac `getattrlistbulk` answers for every entry of a folder in one system call, and it knows what
//! `ls` and `du` do not: how many bytes belong to a file alone. Files on APFS often share storage (a copy made in
//! Finder is a clone), and deleting one side of a shared pair gives back almost nothing.

use std::ffi::OsString;
use std::io;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    File,
    Dir,
    Link,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    pub dev: u64,
    pub ino: u64,
    pub links: u32,
    /// The size the file says it has.
    pub logical: u64,
    /// Blocks it occupies, the figure Finder and `du` show.
    pub alloc: u64,
    /// Blocks nobody else uses. Only meaningful when `shares`.
    pub private: u64,
    pub shares: bool,
    pub clone: u64,
    pub clones: u32,
    pub created: i64,
    pub modified: i64,
    pub accessed: i64,
    /// Only a placeholder is on this disk, as with an iCloud file that was not downloaded.
    pub dataless: bool,
}

pub use imp::{list, one};

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::OnceLock;

    // <sys/attr.h>
    const CMN_NAME: u32 = 0x1;
    const CMN_DEVID: u32 = 0x2;
    const CMN_OBJTYPE: u32 = 0x8;
    const CMN_CRTIME: u32 = 0x200;
    const CMN_MODTIME: u32 = 0x400;
    const CMN_ACCTIME: u32 = 0x1000;
    const CMN_FLAGS: u32 = 0x4_0000;
    const CMN_FILEID: u32 = 0x200_0000;
    const CMN_ERROR: u32 = 0x2000_0000;
    const CMN_RETURNED: u32 = 0x8000_0000;
    const FILE_LINKCOUNT: u32 = 0x1;
    const FILE_ALLOCSIZE: u32 = 0x4;
    const FILE_DATALENGTH: u32 = 0x200;
    const NEXT_PRIVATESIZE: u32 = 0x8;
    const NEXT_CLONEID: u32 = 0x100;
    const NEXT_EXT_FLAGS: u32 = 0x200;
    const NEXT_CLONE_REFCNT: u32 = 0x1000;
    const MAY_SHARE_BLOCKS: u64 = 0x1;
    const OPTIONS: u32 = 0x1 | 0x20; // NOFOLLOW | ATTR_CMN_EXTENDED
    const SF_DATALESS: u32 = 0x4000_0000;

    fn request(bulk: bool, next: u32) -> libc::attrlist {
        libc::attrlist {
            bitmapcount: 5,
            reserved: 0,
            commonattr: CMN_RETURNED | CMN_NAME | CMN_DEVID | CMN_OBJTYPE | CMN_CRTIME | CMN_MODTIME | CMN_ACCTIME | CMN_FLAGS | CMN_FILEID
                | if bulk { CMN_ERROR } else { 0 },
            volattr: 0,
            dirattr: 0,
            fileattr: FILE_LINKCOUNT | FILE_ALLOCSIZE | FILE_DATALENGTH,
            forkattr: next,
        }
    }

    /// A kernel that does not know one attribute refuses the whole request, so ask once which set it accepts.
    fn extended() -> u32 {
        static NEXT: OnceLock<u32> = OnceLock::new();
        *NEXT.get_or_init(|| {
            let base = NEXT_PRIVATESIZE | NEXT_CLONEID | NEXT_EXT_FLAGS;
            [base | NEXT_CLONE_REFCNT, base, 0].into_iter().find(|&n| single(Path::new("/private/tmp"), n).is_ok()).unwrap_or(0)
        })
    }

    struct Cursor<'a>(&'a [u8], usize);
    impl Cursor<'_> {
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            let b = self.0.get(self.1..self.1 + N)?.try_into().ok()?;
            self.1 += N;
            Some(b)
        }
        fn u32(&mut self) -> Option<u32> {
            self.take::<4>().map(u32::from_ne_bytes)
        }
        fn u64(&mut self) -> Option<u64> {
            self.take::<8>().map(u64::from_ne_bytes)
        }
        fn time(&mut self) -> Option<i64> {
            self.take::<16>().map(|b| i64::from_ne_bytes(b[..8].try_into().unwrap()))
        }
    }

    /// One record: its length, the set of attributes that follow, then those attributes in the order of their bits.
    fn parse(rec: &[u8]) -> Option<Entry> {
        let mut c = Cursor(rec, 4);
        let (common, _vol, _dir, file, next) = (c.u32()?, c.u32()?, c.u32()?, c.u32()?, c.u32()?);
        if common & CMN_ERROR != 0 && c.u32()? != 0 {
            return None;
        }
        let mut e = Entry { links: 1, ..Default::default() };
        if common & CMN_NAME != 0 {
            let at = c.1;
            let off = i32::from_ne_bytes(c.take()?);
            let len = c.u32()? as usize; // counts the closing zero byte
            let start = at.checked_add(usize::try_from(off).ok()?)?;
            e.name = OsString::from_vec(rec.get(start..start + len.checked_sub(1)?)?.to_vec());
        }
        if common & CMN_DEVID != 0 {
            e.dev = c.u32()? as u64;
        }
        if common & CMN_OBJTYPE != 0 {
            e.kind = match c.u32()? {
                1 => Kind::File,
                2 => Kind::Dir,
                5 => Kind::Link,
                _ => Kind::Other,
            };
        }
        if common & CMN_CRTIME != 0 {
            e.created = c.time()?;
        }
        if common & CMN_MODTIME != 0 {
            e.modified = c.time()?;
        }
        if common & CMN_ACCTIME != 0 {
            e.accessed = c.time()?;
        }
        if common & CMN_FLAGS != 0 {
            e.dataless = c.u32()? & SF_DATALESS != 0;
        }
        if common & CMN_FILEID != 0 {
            e.ino = c.u64()?;
        }
        if file & FILE_LINKCOUNT != 0 {
            e.links = c.u32()?;
        }
        if file & FILE_ALLOCSIZE != 0 {
            e.alloc = c.u64()?;
        }
        if file & FILE_DATALENGTH != 0 {
            e.logical = c.u64()?;
        }
        let has_private = next & NEXT_PRIVATESIZE != 0;
        if has_private {
            e.private = c.u64()?;
        }
        if next & NEXT_CLONEID != 0 {
            e.clone = c.u64()?;
        }
        if next & NEXT_EXT_FLAGS != 0 {
            e.shares = c.u64()? & MAY_SHARE_BLOCKS != 0 && has_private && e.kind == Kind::File;
        }
        if next & NEXT_CLONE_REFCNT != 0 {
            e.clones = c.u32()?;
        }
        Some(e)
    }

    pub fn list(dir: &Path, buf: &mut Vec<u8>, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(dir)?;
        buf.resize(256 * 1024, 0);
        let mut req = request(true, extended());
        loop {
            let n = unsafe {
                libc::getattrlistbulk(f.as_raw_fd(), (&mut req as *mut libc::attrlist).cast(), buf.as_mut_ptr().cast(), buf.len(), OPTIONS as u64)
            };
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            if n == 0 {
                return Ok(());
            }
            let mut at = 0;
            for _ in 0..n {
                let Some(len) = buf.get(at..at + 4).map(|b| u32::from_ne_bytes(b.try_into().unwrap()) as usize) else { break };
                if len < 24 || at + len > buf.len() {
                    break;
                }
                if let Some(e) = parse(&buf[at..at + len]) {
                    each(e);
                }
                at += len;
            }
        }
    }

    fn single(p: &Path, next: u32) -> io::Result<Entry> {
        let c = CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut req = request(false, next);
        let mut buf = [0u8; 2048];
        let r = unsafe { libc::getattrlist(c.as_ptr(), (&mut req as *mut libc::attrlist).cast(), buf.as_mut_ptr().cast(), buf.len(), OPTIONS) };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
        let len = (u32::from_ne_bytes(buf[..4].try_into().unwrap()) as usize).min(buf.len());
        parse(&buf[..len]).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
    }

    pub fn one(p: &Path) -> io::Result<Entry> {
        single(p, extended())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn entry(name: OsString, m: &std::fs::Metadata) -> Entry {
        let t = m.file_type();
        Entry {
            name,
            kind: if t.is_file() { Kind::File } else if t.is_dir() { Kind::Dir } else if t.is_symlink() { Kind::Link } else { Kind::Other },
            dev: m.dev(),
            ino: m.ino(),
            links: m.nlink() as u32,
            logical: m.size(),
            alloc: m.blocks() * 512,
            created: m.ctime().min(m.mtime()),
            modified: m.mtime(),
            accessed: m.atime(),
            ..Default::default()
        }
    }
    pub fn list(dir: &Path, _buf: &mut Vec<u8>, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        for e in std::fs::read_dir(dir)?.flatten() {
            if let Ok(m) = e.metadata() {
                each(entry(e.file_name(), &m));
            }
        }
        Ok(())
    }
    pub fn one(p: &Path) -> io::Result<Entry> {
        Ok(entry(p.file_name().unwrap_or_default().to_os_string(), &p.symlink_metadata()?))
    }
}
