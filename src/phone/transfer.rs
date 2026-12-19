//! Token-authenticated chunked LAN file transfer server & client (`:41822`).

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::PhoneNews;
use super::crypto::{Sha256, ct_eq, hex_decode, hex_encode, hmac_sha256};
use crate::events::{AppEvent, EventSender};
use crate::log;

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransferHeader {
    pub mode: String,
    pub device_id: String,
    #[serde(default)]
    pub remote_id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub sha256_hex: String,
    pub token: String,
    #[serde(default)]
    pub auto_open: bool,
}

pub fn token_for(secret: &[u8; 32], mode: &str, name: &str, size: u64) -> String {
    hex_encode(&hmac_sha256(secret, format!("XFER:{mode}:{name}:{size}").as_bytes()))
}

pub fn downloads_dir(custom: &str) -> PathBuf {
    let dir = if !custom.trim().is_empty() {
        PathBuf::from(custom)
    } else if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Downloads").join("PixelPerch")
    } else {
        crate::config::data_dir().join("received")
    };
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw).file_name().map_or("file.bin", |n| n.to_str().unwrap_or("file.bin"));
    let clean: String = base
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = clean.trim_matches(['.', ' ']);
    if trimmed.is_empty() { "file.bin".into() } else { trimmed.into() }
}

pub fn unique_dest(dir: &Path, filename: &str) -> PathBuf {
    let clean = safe_filename(filename);
    let candidate = dir.join(&clean);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(&clean).file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = Path::new(&clean).extension().and_then(|s| s.to_str());
    for n in 1..1000 {
        let next = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let p = dir.join(next);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}-dup"))
}

/// Binds the bulk transfer listener (requested port or OS-assigned fallback).
pub fn bind_server(port: u16) -> Result<(TcpListener, u16), String> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))
        .or_else(|_| TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|e| format!("transfer bind: {e}"))?;
    let _ = listener.set_nonblocking(true);
    let actual = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    Ok((listener, actual))
}

/// Runs the incoming phone->PC file receiver loop until `stop` is raised.
pub fn run_server(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    secret_for: impl Fn(&str) -> Option<[u8; 32]> + Send + Sync + 'static,
    dest_dir: impl Fn() -> PathBuf + Send + Sync + 'static,
    auto_open_cfg: impl Fn() -> bool + Send + Sync + 'static,
    tx: EventSender,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                if let Some((path, name, open)) = handle_incoming(stream, &secret_for, &dest_dir, &auto_open_cfg) {
                    tx.send(AppEvent::Phone(PhoneNews::FileReceived { path, name, auto_open: open }));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                log::debug(&format!("phone transfer accept: {e}"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn handle_incoming(
    stream: TcpStream,
    secret_for: &dyn Fn(&str) -> Option<[u8; 32]>,
    dest_dir: &dyn Fn() -> PathBuf,
    auto_open_cfg: &dyn Fn() -> bool,
) -> Option<(String, String, bool)> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let hdr: TransferHeader = serde_json::from_str(line.trim()).ok()?;
    if hdr.mode != "push" || hdr.size > MAX_FILE_BYTES {
        return None;
    }
    let secret = secret_for(&hdr.device_id)?;
    let expected = token_for(&secret, "push", &hdr.name, hdr.size);
    let (tb, eb) = (hex_decode(&hdr.token)?, hex_decode(&expected)?);
    if !ct_eq(&tb, &eb) {
        return None;
    }
    let dest = unique_dest(&dest_dir(), &hdr.name);
    let name = dest.file_name()?.to_string_lossy().into_owned();
    let mut file = File::create(&dest).ok()?;
    let mut hasher = Sha256::new();
    let mut remaining = hdr.size;
    let mut buf = [0u8; CHUNK];
    while remaining > 0 {
        let want = (remaining as usize).min(CHUNK);
        let n = reader.read(&mut buf[..want]).ok()?;
        if n == 0 {
            drop(file);
            let _ = fs::remove_file(&dest);
            return None;
        }
        file.write_all(&buf[..n]).ok()?;
        hasher.update(&buf[..n]);
        remaining -= n as u64;
    }
    file.flush().ok()?;
    let digest = hex_encode(&hasher.finish());
    if !hdr.sha256_hex.is_empty() && !hdr.sha256_hex.eq_ignore_ascii_case(&digest) {
        let _ = fs::remove_file(&dest);
        return None;
    }
    let mut inner = reader.into_inner();
    let _ = inner.write_all(b"OK\n");
    Some((dest.to_string_lossy().into_owned(), name, hdr.auto_open || auto_open_cfg()))
}

/// Pushes one local file over LAN to the paired phone's transfer server.
pub fn push_file_to_phone(ip: &str, file_port: u16, device_id: &str, secret: &[u8; 32], path: &Path, auto_open: bool) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("read file metadata: {e}"))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err("File exceeds 512 MiB LAN limit".into());
    }
    let name = safe_filename(&path.file_name().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned()));
    let sha = file_sha256(path)?;
    let hdr = TransferHeader {
        mode: "push".into(),
        device_id: device_id.into(),
        remote_id: String::new(),
        name: name.clone(),
        size: meta.len(),
        sha256_hex: sha,
        token: token_for(secret, "push", &name, meta.len()),
        auto_open,
    };
    let mut stream = TcpStream::connect((ip, file_port)).map_err(|e| format!("connect phone transfer: {e}"))?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let line = serde_json::to_string(&hdr).map_err(|e| e.to_string())?;
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    std::io::copy(&mut file, &mut stream).map_err(|e| format!("stream file: {e}"))?;
    stream.flush().map_err(|e| e.to_string())?;
    Ok(name)
}

/// Pulls a remote browsed file from the phone's file server into local downloads.
pub fn pull_file_from_phone(
    ip: &str,
    file_port: u16,
    device_id: &str,
    secret: &[u8; 32],
    remote_id: &str,
    name: &str,
    size: u64,
    dest_dir: &Path,
) -> Result<String, String> {
    if size > MAX_FILE_BYTES {
        return Err("Remote file too large".into());
    }
    let hdr = TransferHeader {
        mode: "pull".into(),
        device_id: device_id.into(),
        remote_id: remote_id.into(),
        name: safe_filename(name),
        size,
        sha256_hex: String::new(),
        token: token_for(secret, "pull", name, size),
        auto_open: false,
    };
    let mut stream = TcpStream::connect((ip, file_port)).map_err(|e| format!("connect phone transfer: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let line = serde_json::to_string(&hdr).map_err(|e| e.to_string())?;
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    let dest = unique_dest(dest_dir, &hdr.name);
    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
    let mut remaining = size;
    let mut buf = [0u8; CHUNK];
    while remaining > 0 {
        let want = (remaining as usize).min(CHUNK);
        let n = stream.read(&mut buf[..want]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        remaining -= n as u64;
    }
    out.flush().map_err(|e| e.to_string())?;
    if size > 0 && remaining > 0 {
        let _ = fs::remove_file(&dest);
        return Err("Incomplete transfer from phone".into());
    }
    Ok(dest.to_string_lossy().into_owned())
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; CHUNK];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finish()))
}
