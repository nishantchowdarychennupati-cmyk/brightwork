//! Lets a script click through the real app, to test it on a build machine and to take pictures of it.
//!
//! It only works on a fake Mac (BRIGHTWORK_ROOT), so it can never touch a real file.

use crate::{panel, Shell};
use brightwork_engine::util::{run, secs};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

fn on(h: &AppHandle) -> bool {
    h.state::<Shell>().engine.ctx.fake
}

/// Runs the script in BRIGHTWORK_TOUR inside the main window.
pub fn start(h: &AppHandle) {
    let Some(js) = std::env::var("BRIGHTWORK_TOUR").ok().filter(|_| on(h)).and_then(|f| std::fs::read_to_string(f).ok()) else { return };
    let h = h.clone();
    std::thread::spawn(move || {
        std::thread::sleep(secs(4));
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.eval(js);
        }
    });
}

pub fn step(h: &AppHandle, name: &str, args: &[Value]) -> Result<Value, String> {
    if !on(h) {
        return Err("Only for tests".into());
    }
    let text = args.first().and_then(|v| v.as_str()).unwrap_or("");
    match name {
        "tour:picture" => {
            let to = format!("{}/{}.png", std::env::var("BRIGHTWORK_SHOTS").unwrap_or(".".into()), text.replace('/', ""));
            let o = if cfg!(target_os = "macos") { run("/usr/sbin/screencapture", &["-x", &to], secs(20)) } else { run("/usr/bin/import", &["-window", "root", &to], secs(20)) }?;
            if !o.ok() {
                println!("no picture of {text}: {}", o.reason());
            }
        }
        "tour:panel" => {
            let r = h.tray_by_id("main").and_then(|t| t.rect().ok().flatten());
            let (x, y) = r.map(|r| (r.position.to_physical::<f64>(1.0), r.size.to_physical::<f64>(1.0))).map(|(p, s)| (p.x + s.width / 2.0, p.y + s.height)).unwrap_or((900.0, 30.0));
            println!("the menu bar icon is at {x}, {y}");
            let h2 = h.clone();
            let _ = h.run_on_main_thread(move || panel(&h2, x, y));
        }
        // A real press of the mouse button, to see that small windows and the menu bar icon react to one.
        #[cfg(target_os = "macos")]
        "tour:click" => {
            let n = |i: usize| args.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0);
            click(n(0), n(1));
        }
        "tour:window" => {
            let w = h.get_webview_window(text).filter(|w| w.is_visible().unwrap_or(false));
            return Ok(w.and_then(|w| Some((w.outer_position().ok()?, w.outer_size().ok()?, w.scale_factor().ok()?))).map(|(p, s, k)| json!([p.x as f64 / k, p.y as f64 / k, s.width as f64 / k, s.height as f64 / k])).unwrap_or(Value::Null));
        }
        "tour:icon" => {
            let r = h.tray_by_id("main").and_then(|t| t.rect().ok().flatten());
            return Ok(json!(r.map(|r| (r.position.to_physical::<f64>(1.0), r.size.to_physical::<f64>(1.0))).map(|(p, s)| [p.x + s.width / 2.0, p.y + s.height / 2.0])));
        }
        "tour:say" => println!("tour: {text}"),
        "tour:exists" => return Ok(json!(h.state::<Shell>().engine.ctx.root.join(text).symlink_metadata().is_ok())),
        "tour:trash" => {
            let c = &h.state::<Shell>().engine.ctx;
            let from = c.root.join(text);
            std::fs::rename(&from, c.home(".Trash").join(from.file_name().ok_or("no name")?)).map_err(|e| e.to_string())?;
        }
        "tour:end" => {
            println!("tour: {}", if text.is_empty() { "every step worked" } else { text });
            h.exit(if text.is_empty() { 0 } else { 1 });
        }
        _ => return Err(format!("Unknown step: {name}")),
    }
    Ok(Value::Null)
}

#[cfg(target_os = "macos")]
fn click(x: f64, y: f64) {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point(f64, f64);
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: Point, button: u32) -> *const c_void;
        fn CGEventPost(tap: u32, event: *const c_void);
    }
    // moved, pressed, let go
    for kind in [5, 1, 2] {
        unsafe {
            let e = CGEventCreateMouseEvent(std::ptr::null(), kind, Point(x, y), 0);
            if !e.is_null() {
                CGEventPost(0, e); // a few bytes that a test does not need to give back
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(90));
    }
}
