//! The Mac app around the engine: its windows, the menu bar, and what only an app can do. Everything that touches
//! files happens in the engine.

mod check;
mod tour;
mod watch;

use brightwork_engine::util::{lock, run, secs};
use brightwork_engine::{ctx::Ctx, Engine};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::tray::{MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, DragDropEvent, Emitter, LogicalSize, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub struct Shell {
    engine: Arc<Engine>,
    /// Requests that are still being worked on.
    busy: AtomicU64,
    /// What the main window should do as soon as it can: open a page, or clear up after an app.
    pending: Mutex<Value>,
    /// What the small window in the corner says.
    notice: Mutex<Value>,
    /// When a window was put away. Long unused ones are closed for good, to give back their memory.
    hidden: Mutex<Vec<(String, Instant)>>,
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    match arg.as_str() {
        "--check" => std::process::exit(check::run()),
        "--purge" => return Engine::new(Ctx::from_env()).purge_old(),
        #[cfg(target_os = "macos")]
        "--wear" => return println!("{}", brightwork_engine::mac::smart_log().iter().flatten().map(|b| format!("{b:02x}")).collect::<String>()),
        "--version" => return println!("{}", env!("CARGO_PKG_VERSION")),
        _ => {}
    }
    let engine = Arc::new(Engine::new(Ctx::from_env()));
    let door = engine.ctx.data().join("door");
    // Another Brightwork is already running, such as the one in the menu bar: it shows its window instead.
    if UnixStream::connect(&door).and_then(|mut s| s.write_all(b"show")).is_ok() {
        return;
    }
    let hidden = arg == "--hidden";
    let shell = Shell { engine, busy: Default::default(), pending: Default::default(), notice: Default::default(), hidden: Default::default() };
    tauri::Builder::default()
        .manage(shell)
        .invoke_handler(tauri::generate_handler![call, app])
        .on_window_event(window_event)
        .setup(move |a| {
            let h = a.handle().clone();
            open_door(&h, &door);
            tray(&h)?;
            if hidden { dock(&h, false) } else { show(&h) }
            watch::start(&h);
            tour::start(&h);
            // What the last run set aside and did not get to delete.
            let e = h.state::<Shell>().engine.clone();
            std::thread::spawn(move || {
                e.purge_old();
                e.forget_old_version();
                e.selftest();
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Brightwork could not start")
        .run(|h, e| match e {
            // The menu bar icon stays when the last window closes.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Exit => goodbye(h),
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show(h),
            _ => {}
        });
}

/// Caches that can still be put back are deleted when Brightwork quits. That can take a while, so a second,
/// invisible run does it.
fn goodbye(h: &AppHandle) {
    let data = h.state::<Shell>().engine.ctx.data();
    let _ = std::fs::remove_file(data.join("door"));
    if data.join("Undo").read_dir().is_ok_and(|mut d| d.next().is_some()) {
        if let Ok(me) = std::env::current_exe() {
            let _ = std::process::Command::new(me).arg("--purge").spawn();
        }
    }
}

/// A second start of the app knocks here.
fn open_door(h: &AppHandle, door: &Path) {
    let _ = std::fs::create_dir_all(door.parent().unwrap_or(door));
    let _ = std::fs::remove_file(door);
    let Ok(l) = UnixListener::bind(door) else { return };
    let h = h.clone();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut b = [0; 4];
            if s.read_exact(&mut b).is_ok() && &b == b"show" {
                let h2 = h.clone();
                let _ = h.run_on_main_thread(move || show(&h2));
            }
        }
    });
}

// ---- windows

/// Brightwork has a place in the Dock only while its window is open.
fn dock(h: &AppHandle, on: bool) {
    #[cfg(target_os = "macos")]
    let _ = h.set_activation_policy(if on { tauri::ActivationPolicy::Regular } else { tauri::ActivationPolicy::Accessory });
    let _ = (h, on);
}

pub fn show(h: &AppHandle) {
    dock(h, true);
    lock(&h.state::<Shell>().hidden).retain(|x| x.0 != "main");
    let w = match h.get_webview_window("main") {
        Some(w) => w,
        None => {
            // Never larger than the screen has room for.
            let (mut wide, mut tall) = (1120.0f64, 740.0f64);
            if let Ok(Some(m)) = h.primary_monitor() {
                let (room, s) = (m.work_area().size, m.scale_factor());
                (wide, tall) = (wide.min(room.width as f64 / s - 24.0), tall.min(room.height as f64 / s - 24.0));
            }
            let b = WebviewWindowBuilder::new(h, "main", WebviewUrl::App("index.html".into())).title("Brightwork").inner_size(wide, tall).min_inner_size(wide.min(900.0), tall.min(600.0)).center().background_color(tauri::window::Color(14, 70, 80, 255));
            #[cfg(target_os = "macos")]
            let b = b.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 22.0));
            match b.build() {
                Ok(w) => w,
                Err(e) => return eprintln!("The window could not open: {e}"),
            }
        }
    };
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// Shows the main window and lets it do something. A new window asks for it once it has loaded.
pub fn tell_main(h: &AppHandle, what: Value) {
    *lock(&h.state::<Shell>().pending) = what;
    show(h);
    let _ = h.emit_to("main", "engine", json!({ "event": "pending" }));
}

fn put_away(h: &AppHandle, label: &str) {
    if let Some(w) = h.get_webview_window(label) {
        let _ = w.hide();
        let shell = h.state::<Shell>();
        let mut v = lock(&shell.hidden);
        v.retain(|x| x.0 != label);
        v.push((label.into(), Instant::now()));
    }
}

/// A small window without a frame, for the menu bar and for notices.
fn small(h: &AppHandle, label: &str, page: &str, wide: f64, tall: f64) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(h, label, WebviewUrl::App(page.into())).title("Brightwork").inner_size(wide, tall).resizable(false).decorations(false).transparent(true).shadow(true).always_on_top(true).visible_on_all_workspaces(true).skip_taskbar(true).accept_first_mouse(true).visible(false).focused(label == "panel").focusable(label == "panel").build()
}

fn window_event(w: &tauri::Window, e: &WindowEvent) {
    let h = w.app_handle();
    match (w.label(), e) {
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            put_away(h, "main");
            dock(h, false);
        }
        ("panel", WindowEvent::Focused(false)) => put_away(h, "panel"),
        ("main", WindowEvent::DragDrop(d)) => {
            let m = match d {
                DragDropEvent::Enter { paths, .. } if paths.iter().any(|p| is_app(p)) => json!({ "event": "hover", "on": true }),
                DragDropEvent::Drop { paths, .. } => json!({ "event": "drop", "files": paths.iter().filter(|p| is_app(p)).collect::<Vec<_>>() }),
                DragDropEvent::Leave => json!({ "event": "hover", "on": false }),
                _ => return,
            };
            let _ = h.emit_to("main", "engine", m);
        }
        _ => {}
    }
}
fn is_app(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "app") && p.is_dir()
}

// ---- the menu bar

fn tray(h: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id("main")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("Brightwork")
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { rect, button_state: MouseButtonState::Up, .. } = e {
                let (at, size) = (rect.position.to_physical::<f64>(1.0), rect.size.to_physical::<f64>(1.0));
                panel(t.app_handle(), at.x + size.width / 2.0, at.y + size.height);
            }
        })
        .build(h)?;
    Ok(())
}

/// Opens the panel under the icon, or closes it.
pub fn panel(h: &AppHandle, middle: f64, below: f64) {
    // The click that takes the focus away from the open panel has already closed it.
    let just_closed = lock(&h.state::<Shell>().hidden).iter().any(|x| x.0 == "panel" && x.1.elapsed().as_millis() < 350);
    if just_closed {
        return;
    }
    let w = match h.get_webview_window("panel").map(Ok).unwrap_or_else(|| small(h, "panel", "menu.html", 320.0, 470.0)) {
        Ok(w) => w,
        Err(e) => return eprintln!("The panel could not open: {e}"),
    };
    if w.is_visible().unwrap_or(false) {
        return put_away(h, "panel");
    }
    lock(&h.state::<Shell>().hidden).retain(|x| x.0 != "panel");
    let screen = w.available_monitors().unwrap_or_default().into_iter().find(|m| middle >= m.position().x as f64 && middle < m.position().x as f64 + m.size().width as f64);
    let scale = screen.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let wide = 320.0 * scale;
    let edge = screen.map(|m| m.position().x as f64 + m.size().width as f64 - wide - 8.0 * scale).unwrap_or(f64::MAX);
    let _ = w.set_position(PhysicalPosition::new((middle - wide / 2.0).min(edge), below + 5.0 * scale));
    let _ = w.show();
    let _ = w.set_focus();
}

/// Says something in the corner of the screen, with one button that does something about it.
pub fn notice(h: &AppHandle, what: Value) {
    let h2 = h.clone();
    let _ = h.run_on_main_thread(move || {
        *lock(&h2.state::<Shell>().notice) = what;
        if let Some(w) = h2.get_webview_window("notice") {
            let _ = w.emit_to("notice", "engine", json!({ "event": "notice" }));
            return;
        }
        let Ok(w) = small(&h2, "notice", "notice.html", 380.0, 120.0) else { return };
        if let Ok(Some(m)) = w.primary_monitor() {
            let (s, area) = (m.scale_factor(), m.work_area());
            let _ = w.set_position(PhysicalPosition::new(area.position.x as f64 + area.size.width as f64 - 392.0 * s, area.position.y as f64 + 12.0 * s));
        }
    });
}

// ---- requests from the pages

/// Everything the engine can do. See `Engine::call`.
#[tauri::command]
async fn call(app: AppHandle, name: String, args: Vec<Value>) -> Result<Value, String> {
    let engine = app.state::<Shell>().engine.clone();
    app.state::<Shell>().busy.fetch_add(1, Relaxed);
    let h = app.clone();
    let tell: Arc<dyn Fn(Value) + Send + Sync> = Arc::new(move |m| {
        let _ = h.emit_to("main", "engine", m);
    });
    let r = tauri::async_runtime::spawn_blocking(move || engine.handle(&name, &args, tell)).await;
    app.state::<Shell>().busy.fetch_sub(1, Relaxed);
    r.unwrap_or_else(|_| Err("Something went wrong inside Brightwork. Nothing was removed after that point".into()))
}

/// What only the app around the pages can do.
#[tauri::command]
async fn app(app: AppHandle, window: WebviewWindow, name: String, args: Vec<Value>) -> Result<Value, String> {
    let text = args.first().and_then(|v| v.as_str()).unwrap_or("");
    let yes = args.first().and_then(|v| v.as_bool());
    let shell = app.state::<Shell>();
    match name.as_str() {
        "info" => return Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "login": login_file(&shell.engine).exists(), "place": installed() })),
        "pending" => return Ok(std::mem::take(&mut *lock(&shell.pending))),
        "notice" => return Ok(lock(&shell.notice).clone()),
        "answer" => {
            let _ = window.close();
            let event = lock(&shell.notice)["event"].clone();
            if yes == Some(true) {
                let h = app.clone();
                let _ = app.run_on_main_thread(move || tell_main(&h, event));
            }
        }
        "window" => {
            let h = app.clone();
            let _ = app.run_on_main_thread(move || {
                put_away(&h, "panel");
                show(&h)
            });
        }
        "fit" if window.label() != "main" => {
            let tall = args.first().and_then(|v| v.as_f64()).unwrap_or(400.0).clamp(60.0, 900.0);
            let wide = if window.label() == "panel" { 320.0 } else { 380.0 };
            let _ = window.set_size(LogicalSize::new(wide, tall));
            if window.label() == "notice" {
                let _ = window.show();
            }
        }
        "exit" => app.exit(0),
        "restart" => app.restart(),
        "changed" => watch::title(&app, &shell.engine),
        "login" => return open_at_login(&shell.engine, yes == Some(true)).map(|on| json!(on)),
        "copy" => {
            let mut p = std::process::Command::new("/usr/bin/pbcopy").stdin(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(text.as_bytes());
            }
            let _ = p.wait();
        }
        "reveal" if Path::new(text).is_absolute() => open(&["-R", text])?,
        "launch" if is_app(Path::new(text)) => open(&[text])?,
        // Web pages, the App Store and System Settings. Nothing that could start a program.
        "open" if ["https://", "macappstore://", "x-apple.systempreferences:"].iter().any(|s| text.starts_with(s)) => open(&[text])?,
        "settings" => {
            if text == "access" && !shell.engine.access() {
                ask_access(&shell.engine);
            }
            open(&[if text == "login" { "x-apple.systempreferences:com.apple.LoginItems-Settings.extension" } else { "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles" }])?
        }
        "extensions" => match text {
            "org.mozilla.firefox" => open(&["-b", text, "about:addons"])?,
            "com.apple.Safari" => open(&["-b", text])?,
            b if b.split('.').count() > 1 && !b.starts_with('-') => open(&["-b", b, "chrome://extensions/"])?,
            _ => return Err("This browser is unknown".into()),
        },
        "choose" => return choose(&app).await,
        n if n.starts_with("tour:") => return tour::step(&app, n, &args),
        _ => return Err(format!("Unknown request: {name}")),
    }
    Ok(Value::Null)
}

fn open(args: &[&str]) -> Result<(), String> {
    let o = run("/usr/bin/open", args, secs(20))?;
    if o.ok() { Ok(()) } else { Err(o.reason()) }
}

#[cfg(target_os = "macos")]
async fn choose(app: &AppHandle) -> Result<Value, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(brightwork_engine::mac::choose_folder());
    })
    .map_err(|e| e.to_string())?;
    let p = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await;
    Ok(json!(p.ok().flatten()))
}
#[cfg(not(target_os = "macos"))]
async fn choose(_: &AppHandle) -> Result<Value, String> {
    Ok(Value::Null)
}

/// macOS remembers this permission for one exact version of an app without a paid signature. The list then still shows
/// an old Brightwork as allowed while the new one is not. Forgetting it first gives a list that tells the truth, and
/// one look at a protected file puts Brightwork on it.
fn ask_access(e: &Engine) {
    let _ = run("/usr/bin/tccutil", &["reset", "SystemPolicyAllFiles", "local.brightwork"], secs(10));
    let _ = std::fs::read_dir(e.ctx.lib("Safari"));
    let _ = std::fs::read_dir(e.ctx.home(".Trash"));
    e.access();
}

/// Is this the copy in the Applications folder? One that runs from the disk image loses its permissions.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("/Applications/"))
}

// ---- open at login

fn login_file(e: &Engine) -> PathBuf {
    e.ctx.lib("LaunchAgents/local.brightwork.plist")
}
fn open_at_login(e: &Engine, on: bool) -> Result<bool, String> {
    let f = login_file(e);
    if !on {
        let _ = std::fs::remove_file(&f);
        return Ok(false);
    }
    if !installed() {
        return Err("Move Brightwork to your Applications folder first".into());
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
    std::fs::write(&f, format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>local.brightwork</string>\n<key>ProgramArguments</key><array><string>{me}</string><string>--hidden</string></array>\n<key>RunAtLoad</key><true/>\n<key>LimitLoadToSessionType</key><string>Aqua</string>\n<key>ProcessType</key><string>Interactive</string>\n<key>AssociatedBundleIdentifiers</key><string>local.brightwork</string>\n</dict></plist>\n")).map_err(|e| e.to_string())?;
    Ok(true)
}
