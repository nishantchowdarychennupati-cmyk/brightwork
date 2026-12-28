//! Everything that talks to macOS directly.
#![cfg(target_os = "macos")]

use objc2::rc::{autoreleasepool, Retained};
use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSDictionary, NSFileManager, NSProcessInfo, NSRect, NSSize, NSString, NSURL};
use std::ffi::{c_char, c_void, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub struct Running {
    pub bundle: String,
    pub name: String,
    pub path: PathBuf,
    pub pid: i32,
}

/// Apps with a window or a menu bar icon. None when macOS gives no answer.
pub fn running_apps() -> Option<Vec<Running>> {
    autoreleasepool(|_| {
        let list = NSWorkspace::sharedWorkspace().runningApplications();
        let v: Vec<Running> = list
            .iter()
            .map(|a| Running {
                bundle: a.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default(),
                name: a.localizedName().map(|s| s.to_string()).unwrap_or_default(),
                path: a.bundleURL().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())).unwrap_or_default(),
                pid: a.processIdentifier(),
            })
            .collect();
        // There is always at least the Finder or Dock, so an empty list means the question failed.
        (!v.is_empty()).then_some(v)
    })
}

/// Asks an app to quit, the way ⌘Q does, so it can still save. True when at least one copy was asked.
pub fn quit(bundle: &str) -> bool {
    autoreleasepool(|_| {
        let list = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle));
        let mut asked = false;
        for a in list.iter() {
            asked |= a.terminate();
        }
        asked
    })
}

/// Moves something to the Trash and says where it is now.
pub fn trash(p: &Path) -> Result<PathBuf, String> {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
        let mut out: Option<Retained<NSURL>> = None;
        NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut out)).map_err(|e| e.localizedDescription().to_string())?;
        Ok(out.and_then(|u| u.path()).map(|s| PathBuf::from(s.to_string())).unwrap_or_default())
    })
}

/// Asks for a folder. Only on the main thread; None when the person cancelled.
pub fn choose_folder() -> Option<PathBuf> {
    let m = objc2::MainThreadMarker::new()?;
    let p = objc2_app_kit::NSOpenPanel::openPanel(m);
    p.setCanChooseDirectories(true);
    p.setCanChooseFiles(false);
    p.setPrompt(Some(&NSString::from_str("Choose")));
    if p.runModal() != objc2_app_kit::NSModalResponseOK {
        return None;
    }
    p.URL().and_then(|u| u.path()).map(|s| PathBuf::from(s.to_string()))
}

/// Free space the way Finder counts it.
pub fn available(p: &Path) -> Option<u64> {
    autoreleasepool(|_| {
        // The key's name is also its value. Written out, an old or new macOS without it only gives no answer.
        let key = &*NSString::from_str("NSURLVolumeAvailableCapacityForImportantUsageKey");
        let url = NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
        let v = url.resourceValuesForKeys_error(&objc2_foundation::NSArray::from_slice(&[key])).ok()?;
        let n = v.objectForKey(key)?.downcast::<objc2_foundation::NSNumber>().ok()?;
        Some(n.unsignedLongLongValue()).filter(|n| *n > 0)
    })
}

/// The icon Finder shows for a file, as a PNG.
pub fn icon(p: &Path, size: f64) -> Option<Vec<u8>> {
    autoreleasepool(|_| unsafe {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&p.to_string_lossy()));
        let mut r = NSRect::new(objc2_foundation::NSPoint::new(0.0, 0.0), NSSize::new(size, size));
        let cg = image.CGImageForProposedRect_context_hints(&mut r, None, None)?;
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
        rep.setSize(NSSize::new(size, size));
        let data = rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?;
        Some(data.to_vec())
    })
}

/// 0 normal, 1 warm, 2 hot, 3 critical
pub fn thermal() -> i64 {
    NSProcessInfo::processInfo().thermalState().0 as i64
}

// ---- pictures, decoded by macOS so every format it knows works

type Cf = *const c_void;
/// Sixteen bytes that C passes by value, which only a struct does.
#[repr(C)]
#[derive(Clone, Copy)]
struct Uuid([u8; 16]);
#[repr(C)]
#[derive(Clone, Copy)]
struct CgRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: Cf;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(o: Cf);
    fn CFURLCreateFromFileSystemRepresentation(a: Cf, s: *const u8, len: isize, dir: u8) -> Cf;
    fn CFNumberCreate(a: Cf, kind: isize, v: *const c_void) -> Cf;
    fn CFNumberGetValue(n: Cf, kind: isize, v: *mut c_void) -> u8;
    fn CFDictionaryCreate(a: Cf, k: *const Cf, v: *const Cf, n: isize, kc: *const c_void, vc: *const c_void) -> Cf;
    fn CFDictionaryGetValue(d: Cf, k: Cf) -> Cf;
    fn CFStringCreateWithCString(a: Cf, s: *const c_char, enc: u32) -> Cf;
    fn CFEqual(a: Cf, b: Cf) -> u8;
    fn CFUUIDCreateFromUUIDBytes(a: Cf, b: Uuid) -> Cf;
}
#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: Cf;
    static kCGImageSourceCreateThumbnailWithTransform: Cf;
    static kCGImageSourceThumbnailMaxPixelSize: Cf;
    static kCGImagePropertyPixelWidth: Cf;
    static kCGImagePropertyPixelHeight: Cf;
    static kCGImagePropertyOrientation: Cf;
    fn CGImageSourceCreateWithURL(u: Cf, o: Cf) -> Cf;
    fn CGImageSourceCopyPropertiesAtIndex(s: Cf, i: usize, o: Cf) -> Cf;
    fn CGImageSourceCreateThumbnailAtIndex(s: Cf, i: usize, o: Cf) -> Cf;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Cf;
    fn CGBitmapContextCreate(d: *mut c_void, w: usize, h: usize, bits: usize, row: usize, cs: Cf, info: u32) -> Cf;
    fn CGContextDrawImage(c: Cf, r: CgRect, i: Cf);
    fn CGContextSetInterpolationQuality(c: Cf, q: i32);
    fn CGImageGetWidth(i: Cf) -> usize;
    fn CGImageGetHeight(i: Cf) -> usize;
}

/// Releases a Core Foundation object when it goes out of use.
struct Own(Cf);
impl Own {
    fn new(p: Cf) -> Option<Own> {
        // Not `then_some`: that would make an Own of nothing first and release it, which ends the program.
        if p.is_null() { None } else { Some(Own(p)) }
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

pub struct Picture {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn decode(p: &Path, max: i32) -> Option<(Own, u32, u32)> {
    unsafe {
        let b = p.as_os_str().as_bytes();
        let url = Own::new(CFURLCreateFromFileSystemRepresentation(std::ptr::null(), b.as_ptr(), b.len() as isize, 0))?;
        let src = Own::new(CGImageSourceCreateWithURL(url.0, std::ptr::null()))?;
        let props = Own::new(CGImageSourceCopyPropertiesAtIndex(src.0, 0, std::ptr::null()))?;
        let number = |k: Cf| {
            let v = CFDictionaryGetValue(props.0, k);
            let mut n = 0i32;
            (!v.is_null() && CFNumberGetValue(v, 3 /* SInt32 */, (&mut n as *mut i32).cast()) != 0).then_some(n)
        };
        let (mut w, mut h) = (number(kCGImagePropertyPixelWidth)? as u32, number(kCGImagePropertyPixelHeight)? as u32);
        if number(kCGImagePropertyOrientation).is_some_and(|o| o >= 5) {
            std::mem::swap(&mut w, &mut h); // the camera was held sideways
        }
        let size = Own::new(CFNumberCreate(std::ptr::null(), 3, (&max as *const i32).cast()))?;
        let keys = [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize];
        let values = [kCFBooleanTrue, kCFBooleanTrue, size.0];
        let opts = Own::new(CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 3, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks))?;
        Some((Own::new(CGImageSourceCreateThumbnailAtIndex(src.0, 0, opts.0))?, w, h))
    }
}
fn draw(img: &Own, w: usize, h: usize) -> Option<Vec<u8>> {
    let mut px = vec![255u8; w * h * 4];
    unsafe {
        let cs = Own::new(CGColorSpaceCreateDeviceRGB())?;
        // One byte each of red, green and blue, and one that is not used. See-through parts end up white.
        let c = Own::new(CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, cs.0, 5 /* NoneSkipLast */))?;
        CGContextSetInterpolationQuality(c.0, 3);
        CGContextDrawImage(c.0, CgRect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 }, img.0);
    }
    Some(px)
}
/// A picture squeezed into `w` by `h` points, with its real size.
pub fn picture(p: &Path, w: usize, h: usize) -> Option<Picture> {
    let (img, width, height) = decode(p, 96)?;
    Some(Picture { pixels: draw(&img, w, h)?, width, height })
}
pub fn thumb(p: &Path, height: u32) -> Option<(Vec<u8>, u32, u32)> {
    let (img, w, h) = decode(p, (height * 4) as i32)?;
    let _ = (unsafe { CGImageGetWidth(img.0) }, unsafe { CGImageGetHeight(img.0) });
    let w = (w as u64 * height as u64 / h.max(1) as u64).clamp(1, height as u64 * 4) as u32;
    Some((draw(&img, w as usize, height as usize)?, w, height))
}

// ---- live readings

pub fn sysctl<T: Copy>(name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let mut v = std::mem::MaybeUninit::<T>::zeroed();
    let mut len = std::mem::size_of::<T>();
    let ok = unsafe { libc::sysctlbyname(c.as_ptr(), v.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    (ok == 0 && len == std::mem::size_of::<T>()).then(|| unsafe { v.assume_init() })
}
pub fn sysctl_text(name: &str) -> String {
    let Ok(c) = CString::new(name) else { return String::new() };
    let mut len = 0;
    unsafe { libc::sysctlbyname(c.as_ptr(), std::ptr::null_mut(), &mut len, std::ptr::null_mut(), 0) };
    let mut b = vec![0u8; len];
    let ok = unsafe { libc::sysctlbyname(c.as_ptr(), b.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if ok != 0 { String::new() } else { String::from_utf8_lossy(&b[..len]).trim_end_matches('\0').to_string() }
}

/// Every question about the computer as a whole goes through this port. Asked for once, because each time counts.
fn host() -> u32 {
    static HOST: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *HOST.get_or_init(|| unsafe { mach_host_self() })
}

extern "C" {
    fn mach_host_self() -> u32;
    static mach_task_self_: u32;
    fn mach_timebase_info(i: *mut [u32; 2]) -> i32;
}

/// Ticks of all processor cores: (busy, all).
pub fn cpu_ticks() -> Option<(u64, u64)> {
    unsafe {
        let (mut n, mut info, mut count) = (0u32, std::ptr::null_mut::<i32>(), 0u32);
        if libc::host_processor_info(host(), libc::PROCESSOR_CPU_LOAD_INFO, &mut n, &mut info, &mut count) != 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(info.cast::<u32>(), count as usize);
        // user, system, idle, nice
        let (mut busy, mut all) = (0u64, 0u64);
        for c in v.chunks(4) {
            let t: u64 = c.iter().map(|x| *x as u64).sum();
            all += t;
            busy += t - c[2] as u64;
        }
        libc::vm_deallocate(mach_task_self_, info as usize, count as usize * 4);
        Some((busy, all))
    }
}

/// Memory the way Activity Monitor counts it: (apps, system, compressed, files kept for speed), in bytes.
pub fn memory() -> Option<(u64, u64, u64, u64)> {
    unsafe {
        let mut v: libc::vm_statistics64 = std::mem::zeroed();
        let mut n = libc::HOST_VM_INFO64_COUNT;
        if libc::host_statistics64(host(), libc::HOST_VM_INFO64, (&mut v as *mut libc::vm_statistics64).cast(), &mut n) != 0 {
            return None;
        }
        let page = libc::sysconf(libc::_SC_PAGESIZE) as u64;
        let (internal, purgeable) = (v.internal_page_count as u64, v.purgeable_count as u64);
        Some((internal.saturating_sub(purgeable) * page, v.wire_count as u64 * page, v.compressor_page_count as u64 * page, (v.external_page_count as u64 + purgeable) * page))
    }
}

/// Bytes received and sent on Wi-Fi and Ethernet since the start.
pub fn network() -> Option<(u64, u64)> {
    unsafe {
        let mut mib = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
        let mut len = 0usize;
        if libc::sysctl(mib.as_mut_ptr(), 6, std::ptr::null_mut(), &mut len, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        let mut b = vec![0u8; len + 4096];
        len = b.len();
        if libc::sysctl(mib.as_mut_ptr(), 6, b.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        let (mut at, mut rx, mut tx) = (0usize, 0u64, 0u64);
        while at + 4 <= len {
            let size = u16::from_ne_bytes([b[at], b[at + 1]]) as usize;
            if size == 0 || at + size > len {
                break;
            }
            if b[at + 3] as i32 == libc::RTM_IFINFO2 && size >= std::mem::size_of::<libc::if_msghdr2>() {
                let m: libc::if_msghdr2 = std::ptr::read_unaligned(b[at..].as_ptr().cast());
                let d = m.ifm_data;
                // 6 is Ethernet, which Wi-Fi reports too. Tunnels and the loopback would count the same bytes twice.
                if d.ifi_type == 6 {
                    rx += d.ifi_ibytes;
                    tx += d.ifi_obytes;
                }
            }
            at += size;
        }
        Some((rx, tx))
    }
}

pub struct Proc {
    pub pid: i32,
    /// The app this process works for, or itself.
    pub lead: i32,
    pub path: PathBuf,
    /// Processor time so far, in nanoseconds.
    pub cpu: u64,
    pub memory: u64,
}

/// Processes of this account.
pub fn processes() -> Vec<Proc> {
    // Which process another one works for. Not in Apple's headers, but in every macOS since 10.14; looked up by name
    // so that nothing breaks if it goes away.
    type Lead = unsafe extern "C" fn(i32) -> i32;
    let lead: Option<Lead> = unsafe {
        let f = libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_get_pid_responsible_for_pid".as_ptr());
        (!f.is_null()).then(|| std::mem::transmute::<*mut c_void, Lead>(f))
    };
    let mut tb = [0u32; 2];
    unsafe { mach_timebase_info(&mut tb) };
    let ns = |t: u64| (t as u128 * tb[0] as u128 / tb[1].max(1) as u128) as u64;
    let mut pids = vec![0i32; 8192];
    let n = unsafe { libc::proc_listpids(4 /* PROC_UID_ONLY */, libc::getuid(), pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    pids.truncate(n.max(0) as usize / 4);
    pids.into_iter()
        .filter(|p| *p > 0)
        .filter_map(|pid| unsafe {
            let mut r: libc::rusage_info_v2 = std::mem::zeroed();
            if libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&mut r as *mut libc::rusage_info_v2).cast()) != 0 {
                return None;
            }
            let mut b = [0u8; 4096];
            let n = libc::proc_pidpath(pid, b.as_mut_ptr().cast(), b.len() as u32);
            let path = PathBuf::from(std::ffi::OsStr::from_bytes(&b[..n.max(0) as usize]));
            Some(Proc { pid, lead: lead.map(|f| f(pid)).filter(|l| *l > 0).unwrap_or(pid), path, cpu: ns(r.ri_user_time + r.ri_system_time), memory: r.ri_phys_footprint })
        })
        .collect()
}
pub fn path_of(pid: i32) -> PathBuf {
    let mut b = [0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid, b.as_mut_ptr().cast(), b.len() as u32) };
    PathBuf::from(std::ffi::OsStr::from_bytes(&b[..n.max(0) as usize]))
}

// ---- the health report of the built-in SSD
//
// The drive keeps a log of its own wear. macOS reads it through a plug-in that smartmontools documented; MacSweep
// (MIT licence, see docs/credits.md) showed how to reach it from Rust.

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOBSDNameMatching(port: u32, options: u32, name: *const c_char) -> Cf;
    fn IOServiceGetMatchingService(port: u32, matching: Cf) -> u32;
    fn IORegistryEntryGetParentEntry(entry: u32, plane: *const c_char, parent: *mut u32) -> i32;
    fn IORegistryEntryCreateCFProperty(entry: u32, key: Cf, a: Cf, options: u32) -> Cf;
    fn IOObjectRelease(o: u32) -> i32;
    fn IOCreatePlugInInterfaceForService(service: u32, kind: Cf, interface: Cf, out: *mut *mut *mut PlugIn, score: *mut i32) -> i32;
    fn IODestroyPlugInInterface(i: *mut *mut PlugIn) -> i32;
}
type Query = unsafe extern "C" fn(*mut c_void, Uuid, *mut *mut c_void) -> i32;
type Count = unsafe extern "C" fn(*mut c_void) -> u32;
#[repr(C)]
struct PlugIn {
    _reserved: *mut c_void,
    query: Query,
    _add: Count,
    _release: Count,
}
#[repr(C)]
struct Smart {
    _reserved: *mut c_void,
    _query: Query,
    _add: Count,
    release: Count,
    _version: u16,
    _revision: u16,
    read: unsafe extern "C" fn(*mut c_void, *mut [u8; 512]) -> i32,
}
const CLIENT: Uuid = Uuid([0xAA, 0x0F, 0xA6, 0xF9, 0xC2, 0xD6, 0x45, 0x7F, 0xB1, 0x0B, 0x59, 0xA1, 0x32, 0x53, 0x29, 0x2F]);
const INTERFACE: Uuid = Uuid([0xCC, 0xD1, 0xDB, 0x19, 0xFD, 0x9A, 0x4D, 0xAF, 0xBF, 0x95, 0x12, 0x45, 0x4B, 0x23, 0x0A, 0xB6]);
const PLUGIN: Uuid = Uuid([0xC2, 0x44, 0xE8, 0x58, 0x10, 0x9C, 0x11, 0xD4, 0x91, 0xD4, 0x00, 0x50, 0xE4, 0xC6, 0x42, 0x6F]);

/// The 512-byte health log of the start-up disk, or nothing when the drive does not offer one.
pub fn smart_log() -> Option<[u8; 512]> {
    unsafe {
        let mut entry = IOServiceGetMatchingService(0, IOBSDNameMatching(0, 0, c"disk0".as_ptr()));
        let capable = |e: u32| {
            let Some(k) = Own::new(CFStringCreateWithCString(std::ptr::null(), c"NVMe SMART Capable".as_ptr(), 0x0800_0100)) else { return false };
            Own::new(IORegistryEntryCreateCFProperty(e, k.0, std::ptr::null(), 0)).is_some_and(|v| CFEqual(v.0, kCFBooleanTrue) != 0)
        };
        // The controller that keeps the log is some steps above the disk.
        while entry != 0 && !capable(entry) {
            let mut up = 0;
            let r = IORegistryEntryGetParentEntry(entry, c"IOService".as_ptr(), &mut up);
            IOObjectRelease(entry);
            entry = if r == 0 { up } else { 0 };
        }
        if entry == 0 {
            return None;
        }
        let (a, b) = (Own::new(CFUUIDCreateFromUUIDBytes(std::ptr::null(), CLIENT))?, Own::new(CFUUIDCreateFromUUIDBytes(std::ptr::null(), PLUGIN))?);
        let (mut plug, mut score) = (std::ptr::null_mut::<*mut PlugIn>(), 0);
        let r = IOCreatePlugInInterfaceForService(entry, a.0, b.0, &mut plug, &mut score);
        IOObjectRelease(entry);
        if r != 0 || plug.is_null() {
            return None;
        }
        let mut smart = std::ptr::null_mut::<*mut Smart>();
        let q = ((**plug).query)(plug.cast(), INTERFACE, (&mut smart as *mut *mut *mut Smart).cast());
        let mut log = [0u8; 512];
        let mut ok = false;
        if q == 0 && !smart.is_null() {
            ok = ((**smart).read)(smart.cast(), &mut log) == 0;
            ((**smart).release)(smart.cast());
        }
        IODestroyPlugInInterface(plug);
        ok.then_some(log)
    }
}
