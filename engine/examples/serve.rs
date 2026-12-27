//! Shows the interface in an ordinary browser, with the real engine and a fake Mac. For working on the interface
//! and for its tests; it is not part of the app.
//!
//!     cargo run -p brightwork-engine --example serve -- 7070
//!     cargo run -p brightwork-engine --example serve -- build     (only makes the fake Mac and prints where it is)

#[path = "../dev/fixture.rs"]
#[allow(dead_code)]
mod fixture;

use brightwork_engine::{ctx::Ctx, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

type Listeners = Arc<Mutex<Vec<mpsc::Sender<String>>>>;

fn main() {
    let port = std::env::args().nth(1).unwrap_or("7070".into());
    let mac = fixture::build(&format!("ui-{port}"));
    decorate(&mac);
    if port == "build" {
        println!("{}", mac.root.display());
        return std::mem::forget(mac);
    }
    let ui = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let engine = Arc::new(Engine::new(Ctx::fake(&mac.root)));
    let listeners: Listeners = Default::default();
    let l = TcpListener::bind(format!("127.0.0.1:{port}")).expect("port is free");
    println!("http://127.0.0.1:{port}/ {}", mac.root.display());
    for s in l.incoming().flatten() {
        let (engine, listeners, ui) = (engine.clone(), listeners.clone(), ui.clone());
        std::thread::spawn(move || answer(s, engine, listeners, ui));
    }
}

fn answer(mut s: TcpStream, engine: Arc<Engine>, listeners: Listeners, ui: PathBuf) -> Option<()> {
    let mut r = BufReader::new(s.try_clone().ok()?);
    let mut first = String::new();
    r.read_line(&mut first).ok()?;
    let mut len = 0;
    loop {
        let mut l = String::new();
        r.read_line(&mut l).ok()?;
        if l.trim().is_empty() {
            break;
        }
        if let Some(v) = l.to_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().ok()?;
        }
    }
    let path = first.split(' ').nth(1)?.split('?').next()?.to_string();
    let send = |s: &mut TcpStream, kind: &str, body: &[u8]| -> Option<()> {
        s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n", body.len()).as_bytes()).ok()?;
        s.write_all(body).ok()
    };
    match path.as_str() {
        "/events" => {
            let (tx, rx) = mpsc::channel();
            listeners.lock().unwrap().push(tx);
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n").ok()?;
            for m in rx {
                s.write_all(format!("data: {m}\n\n").as_bytes()).ok()?;
            }
        }
        "/call" => {
            let mut b = vec![0; len];
            r.read_exact(&mut b).ok()?;
            let v: Value = serde_json::from_slice(&b).ok()?;
            let name = v["name"].as_str().unwrap_or("").to_string();
            let args = v["args"].as_array().cloned().unwrap_or_default();
            let tell = move |m: Value| listeners.lock().unwrap().retain(|l| l.send(m.to_string()).is_ok());
            let a = if let Some(shell) = name.strip_prefix("app:") {
                // What only the real app can do.
                Ok(match shell {
                    "info" => json!({ "version": "preview", "login": false }),
                    _ => Value::Null,
                })
            } else {
                engine.handle(&name, &args, Arc::new(tell))
            };
            send(&mut s, "application/json", json!(match a { Ok(v) => json!({ "ok": v }), Err(e) => json!({ "error": e }) }).to_string().as_bytes())?;
        }
        p => {
            let f = ui.join(if p == "/" { "index.html" } else { p.trim_start_matches('/') });
            if p.contains("..") || !f.is_file() {
                s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").ok()?;
                return None;
            }
            let kind = match f.extension().and_then(|e| e.to_str()) { Some("html") => "text/html; charset=utf-8", Some("css") => "text/css", Some("js") => "text/javascript", _ => "application/octet-stream" };
            send(&mut s, kind, &std::fs::read(&f).ok()?)?;
        }
    }
    Some(())
}

/// Pictures to compare, icons for the apps, and a few weeks of history, so every page has something to show.
fn decorate(m: &fixture::FakeMac) {
    use image::{Rgb, RgbImage, Rgba, RgbaImage};
    let shot = |hue: f32, zoom: f32| RgbImage::from_fn(900, 600, |x, y| {
        let (u, v) = (x as f32 / 900.0 * zoom, y as f32 / 600.0 * zoom);
        let hill = 0.55 + 0.12 * (u * 7.0 + hue).sin() + 0.05 * (u * 17.0).cos();
        let c = if v > hill { [40.0 + 60.0 * hue, 90.0 + 40.0 * (u * 9.0).sin(), 60.0] } else { [250.0 - 110.0 * v, 190.0 - 90.0 * v * hue, 120.0 + 120.0 * v] };
        let grain = ((x * 7919 + y * 104_729) % 7) as f32;
        Rgb(c.map(|c| (c + grain).clamp(0.0, 255.0) as u8))
    });
    let dir = m.home("Pictures/Trip");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, hue) in [("harbour", 0.3), ("cliffs", 1.4)] {
        let i = shot(hue, 1.0);
        i.save(dir.join(format!("{n}.png"))).unwrap();
        image::imageops::resize(&i, 700, 467, image::imageops::FilterType::Triangle).save(dir.join(format!("{n} small.jpg"))).unwrap();
    }
    shot(1.4, 0.9).save(dir.join("cliffs again.jpg")).unwrap();
    shot(2.6, 1.7).save(dir.join("alone.jpg")).unwrap();
    for (n, c) in [("Paint", [230, 90, 70]), ("Paint Beta", [120, 90, 200]), ("Chat", [60, 160, 110]), ("Notes Pro", [240, 190, 60]), ("Vault", [70, 110, 190]), ("Google Chrome", [90, 140, 230])] {
        RgbaImage::from_fn(64, 64, |x, y| {
            let (dx, dy) = ((x as f32 - 31.5).abs(), (y as f32 - 31.5).abs());
            let inside = dx.max(dy) < 28.0 && dx + dy < 48.0;
            let ring = (dx * dx + dy * dy).sqrt();
            Rgba(if !inside { [0, 0, 0, 0] } else if ring > 9.0 && ring < 16.0 { [255, 255, 255, 235] } else { [c[0], c[1], c[2], 255] })
        }).save(m.root.join(format!("Applications/{n}.app/icon.png"))).unwrap();
    }
    let day = brightwork_engine::util::now() / 86_400;
    let free = |i: i64| (92.0 - i as f64 * 0.62 + (i as f64 * 1.3).sin() * 1.4) * 1e9;
    let v: Vec<(i64, u64)> = (0..45).map(|i| (day - 44 + i, free(i) as u64)).collect();
    m.put("Users/me/Library/Application Support/Brightwork/space.json", &serde_json::to_vec(&v).unwrap());
    m.put("Users/me/Library/Application Support/Brightwork/casks.json", br#"[{"token":"chat","version":"9.0","homepage":"https://chat.example/","artifacts":[{"app":["Chat.app"]}]},{"token":"paint","version":"2.4","artifacts":[{"app":["Paint.app"]}]},{"token":"google-chrome","version":"140.0","artifacts":[{"app":["Google Chrome.app"]}]}]"#);
    let x = "Library/Apple/System/Library/CoreServices/XProtect.bundle/Contents/Resources";
    m.put(format!("{x}/XProtect.meta.plist"), fixture::plist("<key>Version</key><integer>5300</integer>").as_bytes());
    m.put(format!("{x}/XProtect.yara"), b"rule X { meta: description = \"MACOS.TEST\" strings: $a = \"very evil\" condition: $a }");
}
