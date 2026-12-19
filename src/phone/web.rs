//! Token-protected local HTTP server for zero-install phone browser file sharing
//! (scan QR with Google Lens / Camera on the same Wi-Fi).

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::PhoneNews;
use super::crypto::{ct_eq, hex_encode, random_bytes};
use super::transfer::{safe_filename, unique_dest};
use crate::events::{AppEvent, EventSender};
use crate::log;

const MAX_UPLOAD_BYTES: u64 = 256 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

/// Binds the local HTTP web-share listener (requested port or OS-assigned fallback).
pub fn bind_server(port: u16) -> Result<(TcpListener, u16), String> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))
        .or_else(|_| TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|e| format!("web-share bind: {e}"))?;
    let _ = listener.set_nonblocking(true);
    let actual = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    Ok((listener, actual))
}

/// Generates a random 16-byte hex session token for browser QR links.
pub fn new_session_token() -> String {
    let mut buf = [0u8; 16];
    let _ = random_bytes(&mut buf);
    hex_encode(&buf)
}

/// Runs the local HTTP server until `stop` becomes true.
pub fn run_server(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    token: String,
    downloads_dir: impl Fn() -> PathBuf + Send + Sync + 'static,
    auto_open: impl Fn() -> bool + Send + Sync + 'static,
    tx: EventSender,
) {
    let dir_fn = Arc::new(downloads_dir);
    let open_fn = Arc::new(auto_open);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let (tok, d, o, t) = (token.clone(), dir_fn.clone(), open_fn.clone(), tx.clone());
                crate::net::spawn("phone-web-conn", move || handle_conn(stream, &tok, &*d, o(), &t));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => {
                log::debug(&format!("web-share accept: {e}"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn handle_conn(mut stream: TcpStream, token: &str, dir_fn: &dyn Fn() -> PathBuf, auto_open: bool, tx: &EventSender) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut content_len: u64 = 0;
    let mut x_filename = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0);
            } else if key == "x-filename" {
                x_filename = percent_decode(val);
            }
        }
    }

    if !query_token(query).is_some_and(|t| ct_eq(t.as_bytes(), token.as_bytes())) {
        let _ = write_resp(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"Invalid or expired Valtro session token.");
        return;
    }

    match (method, path) {
        ("GET", "/") => {
            let html = page_html(token, &list_files(&dir_fn()));
            let _ = write_resp(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", "/shelf") => {
            let html = super::web_shelf::shelf_page_html(token);
            let _ = write_resp(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", p) if p.starts_with("/shelf/dl/") => {
            if let Ok(idx) = p["/shelf/dl/".len()..].parse::<usize>()
                && super::web_shelf::serve_shelf_download(&mut stream, idx)
            {
                return;
            }
            let _ = write_resp(&mut stream, "404 Not Found", "text/plain", b"File not found");
        }
        ("GET", p) if p.starts_with("/download/") => {
            let name = percent_decode(&p["/download/".len()..]);
            let safe = safe_filename(&name);
            let file_path = dir_fn().join(&safe);
            match fs::read(&file_path) {
                Ok(bytes) => {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{safe}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&bytes);
                }
                Err(_) => {
                    let _ = write_resp(&mut stream, "404 Not Found", "text/plain", b"File not found");
                }
            }
        }
        ("POST", "/upload") => {
            if content_len == 0 || content_len > MAX_UPLOAD_BYTES {
                let _ = write_resp(&mut stream, "400 Bad Request", "text/plain", b"Invalid file size");
                return;
            }
            let dest = unique_dest(&dir_fn(), &x_filename);
            if save_body(&mut reader, content_len, &dest).is_err() {
                let _ = fs::remove_file(&dest);
                let _ = write_resp(&mut stream, "500 Internal Server Error", "text/plain", b"Save failed");
                return;
            }
            let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
            tx.send(AppEvent::Phone(PhoneNews::FileReceived {
                path: dest.to_string_lossy().to_string(),
                name: name.clone(),
                auto_open,
            }));
            let _ = write_resp(&mut stream, "200 OK", "application/json", format!("{{\"ok\":true,\"name\":\"{name}\"}}").as_bytes());
        }
        _ => {
            let _ = write_resp(&mut stream, "404 Not Found", "text/plain", b"Not found");
        }
    }
}

fn save_body(reader: &mut BufReader<TcpStream>, mut left: u64, dest: &PathBuf) -> std::io::Result<()> {
    let mut f = File::create(dest)?;
    let mut buf = vec![0u8; CHUNK];
    while left > 0 {
        let want = (left as usize).min(buf.len());
        let n = reader.read(&mut buf[..want])?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "eof"));
        }
        f.write_all(&buf[..n])?;
        left -= n as u64;
    }
    f.flush()
}

fn query_token(query: &str) -> Option<&str> {
    query.split('&').find_map(|kv| kv.strip_prefix("t="))
}

fn list_files(dir: &PathBuf) -> Vec<(String, u64)> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), m.len()))
        })
        .collect();
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out.truncate(30);
    out
}

fn write_resp(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let hdr = format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(hdr.as_bytes())?;
    stream.write_all(body)
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn page_html(token: &str, files: &[(String, u64)]) -> String {
    let items: String = if files.is_empty() {
        "<p class='muted'>No files in Downloads\\Valtro yet.</p>".into()
    } else {
        files
            .iter()
            .map(|(n, sz)| format!("<a class='row' href='/download/{}?t={token}'><span>{}</span><span class='muted'>{} KB</span></a>", n, n, (sz + 1023) / 1024))
            .collect()
    };
    format!(
        "<!doctype html><html><head><meta name='viewport' content='width=device-width,initial-scale=1'><title>Valtro Share</title>\
        <style>body{{font-family:system-ui,sans-serif;background:#0d0e14;color:#f3f4f6;margin:0;padding:20px}}h1{{font-size:20px;margin:0 0 6px}}\
        .card{{background:#181a24;border:1px solid #2b2f42;border-radius:14px;padding:16px;margin:14px 0}}.btn{{background:#06b6d4;color:#081018;border:0;border-radius:10px;padding:10px 16px;font-weight:700;width:100%;margin-top:10px}}\
        .row{{display:flex;justify-content:space-between;padding:10px 0;border-bottom:1px solid #252838;color:#e5e7eb;text-decoration:none}}.muted{{color:#9ca3af;font-size:13px}}</style></head>\
        <body><h1>Valtro Browser Share</h1><p class='muted'>Same-Wi-Fi instant transfer</p>\
        <div class='card'><strong>Send to PC</strong><br><input id='f' type='file' multiple style='margin-top:10px;width:100%'>\
        <button class='btn' onclick='up()'>Upload Selected</button><p id='st' class='muted'></p></div>\
        <div class='card'><strong>Files on PC (Downloads\\Valtro)</strong>{items}</div>\
        <script>async function up(){{const s=document.getElementById('st'),fs=document.getElementById('f').files;for(const f of fs){{s.textContent='Sending '+f.name+'...';\
        await fetch('/upload?t={token}',{{method:'POST',headers:{{'X-Filename':encodeURIComponent(f.name)}},body:f}});}}s.textContent=fs.length?'Done! Refreshing...':'Pick a file first';if(fs.length)location.reload();}}</script></body></html>"
    )
}
