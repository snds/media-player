//! The fake server: a real local HTTP process, so effects cross a real socket on every host.
//! It is stateless on purpose, so a refresh always returns the same library.
//! usage: fake-server [port] [static-dir]
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

const HOME: &str = r##"{
  "profile_name": "Sean", "is_child": false,
  "items": [
    {"id":"dune","title":"Dune","kind":"film","year":2021,"color":"#B5722D","runtime_min":155,"watched_min":117,"last_watched":90,"added":10,"badges":["4K","Dolby Vision","Atmos"]},
    {"id":"severance","title":"Severance","kind":"series","year":2022,"color":"#2D6FB5","runtime_min":50,"watched_min":12,"last_watched":70,"added":20,"badges":["4K"]},
    {"id":"arrival","title":"Arrival","kind":"film","year":2016,"color":"#5E6B73","runtime_min":116,"watched_min":30,"last_watched":40,"added":30,"badges":["HDR10"]},
    {"id":"finished","title":"Finished Film","kind":"film","year":2019,"color":"#444444","runtime_min":100,"watched_min":99,"last_watched":95,"added":5,"badges":[]},
    {"id":"blade","title":"Blade Runner 2049","kind":"film","year":2017,"color":"#C2452D","runtime_min":164,"added":80,"badges":["4K","Dolby Vision"]},
    {"id":"andor","title":"Andor","kind":"series","year":2022,"color":"#3E7D5A","runtime_min":45,"added":70,"badges":["4K","Atmos"]},
    {"id":"past","title":"Past Lives","kind":"film","year":2023,"color":"#8A5FA8","runtime_min":106,"added":60,"badges":[]},
    {"id":"nomad","title":"Nomadland","kind":"film","year":2020,"color":"#C9A23B","runtime_min":108,"added":50,"badges":["HDR10"]}
  ]
}"##;

fn big_home() -> String {
    let items: Vec<String> = (0..20)
        .map(|n| {
            format!(
                r##"{{"id":"item-{n}","title":"Long Title Number {n}","kind":"film","year":{},"color":"#336699","runtime_min":120,"watched_min":{},"last_watched":{n},"added":{n},"badges":["4K","Dolby Vision","Atmos"]}}"##,
                2000 + n,
                if n % 2 == 0 { 30 } else { 0 }
            )
        })
        .collect();
    format!(r#"{{"profile_name":"Sean","is_child":false,"extra_rails":4,"items":[{}]}}"#, items.join(","))
}

fn respond(s: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

fn serve_file(s: &mut TcpStream, dir: &str, path: &str) {
    let rel = path.split('?').next().unwrap_or("/").trim_start_matches('/');
    if rel.contains("..") {
        return respond(s, "403 Forbidden", "text/plain", b"no");
    }
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let ctype = match rel.rsplit('.').next() {
        Some("html") => "text/html",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        _ => "application/octet-stream",
    };
    match std::fs::read(format!("{dir}/{rel}")) {
        Ok(b) => respond(s, "200 OK", ctype, &b),
        Err(_) => respond(s, "404 Not Found", "text/plain", b"missing"),
    }
}

fn handle(mut s: TcpStream, dir: &str) {
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    match (method, path) {
        ("GET", "/api/ping") => respond(&mut s, "200 OK", "text/plain", b"pong"),
        ("GET", "/api/home?scenario=small") => respond(&mut s, "200 OK", "application/json", HOME.as_bytes()),
        ("GET", "/api/home?scenario=big") => respond(&mut s, "200 OK", "application/json", big_home().as_bytes()),
        ("POST", p) if p.starts_with("/api/continue-watching/") => respond(&mut s, "204 No Content", "text/plain", b""),
        ("GET", p) if !dir.is_empty() && !p.starts_with("/api/") => serve_file(&mut s, dir, p),
        _ => respond(&mut s, "404 Not Found", "text/plain", b"missing"),
    }
}

fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "8810".into());
    let dir = std::env::args().nth(2).unwrap_or_default();
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).expect("bind");
    println!("fake server on 127.0.0.1:{port}");
    for s in listener.incoming().flatten() {
        let dir = dir.clone();
        std::thread::spawn(move || handle(s, &dir));
    }
}
