//! Async thumbnail cache backed by `data/toast_cache/` for toast hero/logo images.
//! Never blocks the UI thread; caps file sizes (4 MB) and disk cache entry count.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::config::data_dir;
use crate::log;
use crate::net::{Net, spawn};
use crate::render::device::RenderDevice;
use crate::render::image::{decode_pixels, upload_pbgra};

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_CACHE_FILES: usize = 64;
const MAX_DECODE_PX: u32 = 512;
const MAX_MEM_ENTRIES: usize = 32;

type DecodedPayload = (String, Option<(u32, u32, Vec<u8>)>);

struct ImageCache {
    bitmaps: HashMap<String, Option<ID2D1Bitmap1>>,
    order: Vec<String>,
    req_tx: Option<Sender<String>>,
    res_rx: Option<Receiver<DecodedPayload>>,
}

impl ImageCache {
    fn new() -> Self {
        Self { bitmaps: HashMap::new(), order: Vec::new(), req_tx: None, res_rx: None }
    }

    fn ensure_worker(&mut self) {
        if self.req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = channel::<String>();
        let (res_tx, res_rx) = channel::<DecodedPayload>();
        let cache_dir = data_dir().join("toast_cache");
        spawn("toast-images", move || {
            let net = Net::new().ok();
            while let Ok(uri) = req_rx.recv() {
                let decoded = fetch_and_decode(&uri, &cache_dir, net.as_ref());
                if res_tx.send((uri, decoded)).is_err() {
                    break;
                }
            }
        });
        self.req_tx = Some(req_tx);
        self.res_rx = Some(res_rx);
    }

    fn touch(&mut self, uri: &str) {
        self.order.retain(|k| k != uri);
        self.order.push(uri.to_string());
    }

    fn evict_if_full(&mut self) {
        while self.order.len() > MAX_MEM_ENTRIES {
            let oldest = self.order.remove(0);
            self.bitmaps.remove(&oldest);
        }
    }

    fn poll_ready(&mut self, dev: &RenderDevice) -> bool {
        let mut ready = Vec::new();
        if let Some(rx) = &self.res_rx {
            while let Ok(msg) = rx.try_recv() {
                ready.push(msg);
            }
        }
        let mut updated = false;
        for (uri, payload) in ready {
            let bmp = payload.and_then(|(w, h, px)| {
                upload_pbgra(dev, w, h, &px)
                    .map_err(|e| log::debug(&format!("toast image upload failed: {e}")))
                    .ok()
            });
            if bmp.is_some() {
                updated = true;
            }
            self.bitmaps.insert(uri.clone(), bmp);
            self.touch(&uri);
            self.evict_if_full();
        }
        updated
    }
}

thread_local! {
    static CACHE: RefCell<ImageCache> = RefCell::new(ImageCache::new());
}

/// Uploads any finished background-decoded toast images; true if at least one bitmap became ready.
pub fn poll_ready(dev: &RenderDevice) -> bool {
    CACHE.with(|c| c.borrow_mut().poll_ready(dev))
}

/// Releases decoded GPU bitmaps and stops the idle worker thread (disk cache stays intact).
pub fn release_idle() {
    CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.bitmaps.clear();
        cache.order.clear();
        cache.req_tx = None;
        cache.res_rx = None;
    });
}

/// Returns a cached D2D bitmap for `uri` immediately, or queues a background fetch/decode.
pub fn get_bitmap(uri: &str, dev: &RenderDevice) -> Option<ID2D1Bitmap1> {
    let uri = uri.trim();
    if uri.is_empty() {
        return None;
    }
    CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.poll_ready(dev);
        if let Some(found) = cache.bitmaps.get(uri).cloned() {
            cache.touch(uri);
            return found;
        }
        cache.bitmaps.insert(uri.to_string(), None);
        cache.touch(uri);
        cache.evict_if_full();
        cache.ensure_worker();
        if let Some(tx) = &cache.req_tx {
            let _ = tx.send(uri.to_string());
        }
        None
    })
}

/// Parses a `file:///` URI or Windows drive path into a local `PathBuf`.
pub fn local_path_from_uri(uri: &str) -> Option<PathBuf> {
    let s = uri.trim();
    let lower = s.to_ascii_lowercase();
    let raw = if lower.starts_with("file:///") {
        &s[8..]
    } else if lower.starts_with("file://localhost/") {
        &s[17..]
    } else {
        let b = s.as_bytes();
        if b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
            s
        } else {
            return None;
        }
    };
    let decoded = percent_decode(raw).replace('/', "\\");
    (!decoded.is_empty()).then(|| PathBuf::from(decoded))
}

/// Computes a deterministic cache filename hash (FNV-1a 64-bit) for `uri`.
pub fn cache_key(uri: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in uri.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}.img")
}

fn fetch_and_decode(uri: &str, cache_dir: &Path, net: Option<&Net>) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = if let Some(path) = local_path_from_uri(uri) {
        read_capped_file(&path)?
    } else {
        let lower = uri.to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return None;
        }
        let cached = cache_dir.join(cache_key(uri));
        if let Some(hit) = read_capped_file(&cached) {
            hit
        } else {
            let fetched = net?.bytes_up_to(uri, MAX_FILE_BYTES as u32).ok()??;
            if fetched.len() as u64 > MAX_FILE_BYTES {
                return None;
            }
            store_cached_file(cache_dir, &cached, &fetched);
            fetched
        }
    };
    decode_pixels(&bytes, MAX_DECODE_PX).ok()
}

fn read_capped_file(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

fn store_cached_file(dir: &Path, target: &Path, bytes: &[u8]) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = target.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, target);
    }
    prune_cache_dir(dir, MAX_CACHE_FILES);
}

/// Keeps at most `max_files` `.img` files in `dir`, deleting the oldest modified entries first.
pub fn prune_cache_dir(dir: &Path, max_files: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "img"))
        .filter_map(|p| {
            let t = std::fs::metadata(&p).ok()?.modified().ok()?;
            Some((p, t))
        })
        .collect();
    if files.len() <= max_files {
        return;
    }
    files.sort_by_key(|(_, t)| *t);
    let drop_n = files.len() - max_files;
    for (p, _) in files.into_iter().take(drop_n) {
        let _ = std::fs::remove_file(p);
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_uris_and_drive_paths() {
        assert_eq!(local_path_from_uri("file:///C:/Users/Test/a%20b.png"), Some(PathBuf::from(r"C:\Users\Test\a b.png")));
        assert_eq!(local_path_from_uri("file://localhost/D:/img.jpg"), Some(PathBuf::from(r"D:\img.jpg")));
        assert_eq!(local_path_from_uri(r"C:\Temp\hero.png"), Some(PathBuf::from(r"C:\Temp\hero.png")));
        assert_eq!(local_path_from_uri("https://example.com/a.png"), None);
    }

    #[test]
    fn cache_key_is_stable_and_prunes_oldest() {
        assert_eq!(cache_key("https://example.com/a.png"), cache_key("https://example.com/a.png"));
        assert_ne!(cache_key("https://example.com/a.png"), cache_key("https://example.com/b.png"));
        let dir = std::env::temp_dir().join(format!("valtro-toast-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            std::fs::write(dir.join(format!("{i}.img")), [i as u8]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        prune_cache_dir(&dir, 3);
        let remaining = std::fs::read_dir(&dir).unwrap().count();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(remaining, 3);
    }
}
