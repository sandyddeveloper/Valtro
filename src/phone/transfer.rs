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

static CANCEL_TRANSFER: AtomicBool = AtomicBool::new(false);

pub fn request_cancel() { CANCEL_TRANSFER.store(true, Ordering::SeqCst); }
pub fn reset_cancel() { CANCEL_TRANSFER.store(false, Ordering::SeqCst); }
pub fn is_cancelled() -> bool { CANCEL_TRANSFER.load(Ordering::Relaxed) }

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
        PathBuf::from(profile).join("Downloads").join("Valtro")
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
                let started = std::time::Instant::now();
                let mut last = started;
                let mut on_prog = |name: &str, done: u64, total: u64| {
                    if done == total || last.elapsed() >= Duration::from_millis(50) {
                        last = std::time::Instant::now();
                        let bps = done.saturating_mul(1000) / started.elapsed().as_millis().max(1) as u64;
                        tx.send(AppEvent::Phone(PhoneNews::TransferProgress {
                            name: name.to_string(),
                            done,
                            total,
                            sending: false,
                            bps,
                            index: 1,
                            count: 1,
                        }));
                    }
                };
                if let Some((path, name, open)) = handle_incoming(stream, &secret_for, &dest_dir, &auto_open_cfg, &mut on_prog) {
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
    on_progress: &mut dyn FnMut(&str, u64, u64),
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
    let done = copy_bounded(&mut reader, &mut file, hdr.size, Some(&mut hasher), |d| on_progress(&name, d, hdr.size)).ok()?;
    if done != hdr.size {
        drop(file);
        let _ = fs::remove_file(&dest);
        return None;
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

pub fn push_file_to_phone(ip: &str, file_port: u16, device_id: &str, secret: &[u8; 32], path: &Path, auto_open: bool) -> Result<String, String> {
    push_file_with_progress(ip, file_port, device_id, secret, path, auto_open, |_, _, _| {})
}

pub fn push_file_with_progress(
    ip: &str, file_port: u16, device_id: &str, secret: &[u8; 32], path: &Path, auto_open: bool, mut on_progress: impl FnMut(&str, u64, u64),
) -> Result<String, String> {
    let total = fs::metadata(path).map_err(|e| format!("read file metadata: {e}"))?.len();
    if total > MAX_FILE_BYTES {
        return Err("File exceeds 512 MiB LAN limit".into());
    }
    let name = safe_filename(&path.file_name().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned()));
    let hdr = TransferHeader {
        mode: "push".into(), device_id: device_id.into(), remote_id: String::new(), name: name.clone(), size: total,
        sha256_hex: file_sha256(path)?, token: token_for(secret, "push", &name, total), auto_open,
    };
    let mut stream = connect_and_send(ip, file_port, &hdr)?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    copy_bounded(&mut file, &mut stream, total, None, |d| on_progress(&name, d, total))?;
    stream.flush().map_err(|e| e.to_string())?;
    let mut ack = [0u8; 8];
    let _ = stream.read(&mut ack);
    Ok(name)
}

#[allow(clippy::too_many_arguments)]
pub fn pull_file_from_phone(ip: &str, file_port: u16, device_id: &str, secret: &[u8; 32], remote_id: &str, name: &str, size: u64, dest_dir: &Path) -> Result<String, String> {
    pull_file_with_progress(ip, file_port, device_id, secret, remote_id, name, size, dest_dir, |_, _, _| {})
}

#[allow(clippy::too_many_arguments)]
pub fn pull_file_with_progress(
    ip: &str, file_port: u16, device_id: &str, secret: &[u8; 32],
    remote_id: &str, name: &str, size: u64, dest_dir: &Path,
    mut on_progress: impl FnMut(&str, u64, u64),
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
    let mut stream = connect_and_send(ip, file_port, &hdr)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let dest = unique_dest(dest_dir, &hdr.name);
    let mut out = File::create(&dest).map_err(|e| e.to_string())?;
    let done = copy_bounded(&mut stream, &mut out, size, None, |d| on_progress(&hdr.name, d, size))?;
    out.flush().map_err(|e| e.to_string())?;
    if done < size {
        let _ = fs::remove_file(&dest);
        return Err("Incomplete transfer from phone".into());
    }
    Ok(dest.to_string_lossy().into_owned())
}

fn connect_and_send(ip: &str, file_port: u16, hdr: &TransferHeader) -> Result<TcpStream, String> {
    let mut stream = TcpStream::connect((ip, file_port)).map_err(|e| format!("connect phone transfer: {e}"))?;
    let line = serde_json::to_string(hdr).map_err(|e| e.to_string())?;
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    Ok(stream)
}

fn copy_bounded(
    src: &mut dyn Read,
    dst: &mut dyn Write,
    total: u64,
    mut hasher: Option<&mut Sha256>,
    mut on_bytes: impl FnMut(u64),
) -> Result<u64, String> {
    let mut buf = [0u8; CHUNK];
    let mut done = 0u64;
    on_bytes(0);
    while done < total {
        if is_cancelled() {
            return Err("Transfer cancelled".into());
        }
        let want = ((total - done) as usize).min(CHUNK);
        let n = src.read(&mut buf[..want]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        if let Some(h) = hasher.as_deref_mut() {
            h.update(&buf[..n]);
        }
        done += n as u64;
        on_bytes(done);
    }
    Ok(done)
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
