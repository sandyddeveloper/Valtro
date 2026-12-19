//! Serves live Shelf items over the local HTTP web-share endpoint so any phone
//! can scan a QR code and download shared Shelf files directly in a mobile browser.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use super::transfer::safe_filename;

fn shelf_files() -> &'static Mutex<Vec<PathBuf>> {
    static LIST: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    LIST.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn set_shelf_share(paths: Vec<PathBuf>) {
    if let Ok(mut g) = shelf_files().lock() {
        *g = paths;
    }
}

pub fn shelf_items() -> Vec<(String, u64)> {
    let Ok(g) = shelf_files().lock() else { return Vec::new() };
    g.iter()
        .map(|p| {
            let name = p.file_name().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned());
            let size = fs::metadata(p).map_or(0, |m| m.len());
            (name, size)
        })
        .collect()
}

pub fn shelf_page_html(token: &str) -> String {
    let items = shelf_items();
    let mut rows = String::new();
    for (idx, (name, sz)) in items.iter().enumerate() {
        let esc = name.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        rows.push_str(&format!(
            "<div class=\"item\"><div><strong>{esc}</strong><div class=\"meta\">{:.2} MB</div></div>\
             <a class=\"btn\" href=\"/shelf/dl/{idx}?t={token}\">Download</a></div>",
            *sz as f64 / (1024.0 * 1024.0)
        ));
    }
    if rows.is_empty() {
        rows = "<div class=\"meta\">No files currently shared from Valtro Shelf.</div>".into();
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>Valtro Shelf Share</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1020;color:#eef2ff;margin:0;padding:20px}}\
.card{{max-width:480px;margin:0 auto;background:#141b33;border:1px solid #263159;border-radius:16px;padding:18px}}\
h2{{margin:0 0 6px;font-size:19px}}.meta{{font-size:12px;color:#9aa8d1}}\
.item{{display:flex;justify-content:space-between;align-items:center;padding:10px 0;border-bottom:1px solid #222d52;gap:12px}}\
.btn{{background:#38bdf8;color:#08101c;font-weight:700;padding:8px 14px;border-radius:8px;text-decoration:none;white-space:nowrap}}</style>\
</head><body><div class=\"card\"><h2>Valtro Shelf</h2><div class=\"meta\">Instant LAN share from PC</div>{rows}</div></body></html>"
    )
}

pub fn serve_shelf_download(stream: &mut TcpStream, idx: usize) -> bool {
    let path = {
        let Ok(g) = shelf_files().lock() else { return false };
        let Some(p) = g.get(idx).cloned() else { return false };
        p
    };
    let Ok(meta) = fs::metadata(&path) else { return false };
    let Ok(mut f) = File::open(&path) else { return false };
    let safe = safe_filename(&path.file_name().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned()));
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{safe}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        meta.len()
    );
    if stream.write_all(hdr.as_bytes()).is_err() {
        return true;
    }
    let mut buf = [0u8; 64 * 1024];
    while let Ok(n) = f.read(&mut buf) {
        if n == 0 || stream.write_all(&buf[..n]).is_err() {
            break;
        }
    }
    true
}
