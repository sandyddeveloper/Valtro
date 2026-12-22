//! Event-driven browser Download watcher (`FOLDERID_Downloads`) + Windows Explorer
//! copy/move progress reader (`OperationStatusWindow` via UI Automation). Zero idle CPU.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants, UIA_NamePropertyId,
};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible, SW_SHOWNORMAL};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::core::{HSTRING, PCWSTR, w};

use crate::events::{AppEvent, EventSender};

const PARTIAL_EXTS: [&str; 4] = ["crdownload", "part", "opdownload", "tmp"];

/// Compact live download or file-copy status for the auto-resizing closed pill or Sidebar.
#[derive(Clone, Debug, PartialEq)]
pub enum TransferHud {
    Active { name: String, done_bytes: u64, pct: Option<u8>, bps: u64, explorer: bool },
    Ready { name: String, path: String, bytes: u64 },
}

pub fn is_partial_download(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    if name.starts_with('.') || name.starts_with("~$") || name.starts_with('$') {
        return false;
    }
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| PARTIAL_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn clean_download_name(path: &Path) -> String {
    let raw = path.file_name().and_then(|n| n.to_str()).unwrap_or("Download");
    for ext in PARTIAL_EXTS {
        let dot = format!(".{ext}");
        if let Some(stem) = raw.strip_suffix(&dot).or_else(|| raw.to_ascii_lowercase().ends_with(&dot).then(|| &raw[..raw.len() - dot.len()])) {
            if !stem.is_empty() {
                return stem.to_string();
            }
        }
    }
    raw.to_string()
}

pub fn format_rate(bps: u64) -> String {
    if bps >= 1_048_576 {
        format!("{:.1} MB/s", bps as f64 / 1_048_576.0)
    } else if bps >= 1024 {
        format!("{} KB/s", bps / 1024)
    } else {
        "Starting…".into()
    }
}

pub fn downloads_dir() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from).filter(|d| d.is_dir())
    }
}

pub fn open_file(path: &str) {
    if !path.is_empty() {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL); }
    }
}

/// Parses Explorer `OperationStatusWindow` accessible text strings for `%` and `MB/s` rate.
pub fn parse_explorer_progress(texts: &[String]) -> Option<(String, u8, u64)> {
    let joined = texts.join(" · ");
    let pct = texts.iter().find_map(|s| {
        let i = s.find('%')?;
        let head = s[..i].trim_end();
        let start = head.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |j| j + 1);
        head[start..].parse::<u8>().ok().filter(|&p| p <= 100)
    })?;
    let bps = texts.iter().find_map(|s| {
        let lower = s.to_ascii_lowercase();
        let (unit, mul) = if let Some(i) = lower.find("gb/s") {
            (i, 1_073_741_824.0)
        } else if let Some(i) = lower.find("mb/s") {
            (i, 1_048_576.0)
        } else if let Some(i) = lower.find("kb/s") {
            (i, 1024.0)
        } else {
            return None;
        };
        let num_str = lower[..unit].trim_end();
        let start = num_str.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |j| j + 1);
        num_str[start..].parse::<f64>().ok().map(|v| (v * mul) as u64)
    }).unwrap_or(0);
    let label = if joined.to_ascii_lowercase().contains("mov") { "Moving" } else { "Copying" };
    Some((label.into(), pct, bps))
}

pub fn read_explorer_copy() -> Option<TransferHud> {
    let hwnd = unsafe { FindWindowW(w!("OperationStatusWindow"), PCWSTR::null()) }.ok()?;
    if hwnd.is_invalid() || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root: IUIAutomationElement = uia.ElementFromHandle(hwnd).ok()?;
        let cond = uia.CreateTrueCondition().ok()?;
        let arr = root.FindAll(TreeScope_Descendants, &cond).ok()?;
        let n = arr.Length().unwrap_or(0).min(48);
        let mut texts = Vec::new();
        for i in 0..n {
            if let Ok(el) = arr.GetElement(i)
                && let Ok(name) = el.GetCurrentPropertyValue(UIA_NamePropertyId)
            {
                let s = name.to_string();
                if !s.is_empty() && s.len() < 120 {
                    texts.push(s);
                }
            }
        }
        let (name, pct, bps) = parse_explorer_progress(&texts)?;
        Some(TransferHud::Active { name, done_bytes: 0, pct: Some(pct), bps, explorer: true })
    }
}

/// Checks if an Explorer file copy/move window is open (cheap single `FindWindowW` when idle).
pub fn has_explorer_window() -> bool {
    unsafe { FindWindowW(w!("OperationStatusWindow"), PCWSTR::null()) }.is_ok_and(|h| !h.is_invalid() && unsafe { IsWindowVisible(h).as_bool() })
}

pub struct DownloadWatch {
    stop: Arc<AtomicBool>,
    wake_raw: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl DownloadWatch {
    pub fn start(dir: PathBuf, tx: EventSender) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let wake_h = unsafe { CreateEventW(None, true, false, None).unwrap_or_default() };
        let wake_raw = wake_h.0 as isize;
        let thread = std::thread::Builder::new().name("dl-watch".into()).spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wake_h = HANDLE(wake_raw as *mut _);
            let Ok(h) = FindFirstChangeNotificationW(
                &HSTRING::from(dir.as_os_str()),
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE,
            ) else {
                return;
            };
            let mut prev: HashMap<PathBuf, (u64, Instant, u64)> = HashMap::new();
            let mut ready_until: Option<(Instant, TransferHud)> = None;
            loop {
                if stop2.load(Ordering::Relaxed) {
                    break;
                }
                let active = scan_partials(&dir, &mut prev);
                if let Some(a) = &active {
                    ready_until = None;
                    tx.send(AppEvent::DownloadHud(Some(a.clone())));
                } else if !prev.is_empty() {
                    if let Some(finished) = find_recent_final(&dir, &prev) {
                        ready_until = Some((Instant::now() + Duration::from_secs(12), finished.clone()));
                        tx.send(AppEvent::DownloadHud(Some(finished)));
                    } else if ready_until.is_none() {
                        tx.send(AppEvent::DownloadHud(read_explorer_copy()));
                    }
                    prev.clear();
                } else if let Some((until, ref item)) = ready_until {
                    if Instant::now() >= until {
                        ready_until = None;
                        tx.send(AppEvent::DownloadHud(read_explorer_copy()));
                    } else {
                        tx.send(AppEvent::DownloadHud(Some(item.clone())));
                    }
                } else {
                    tx.send(AppEvent::DownloadHud(read_explorer_copy()));
                }
                let timeout = if active.is_some() || ready_until.is_some() { 650 } else { INFINITE };
                let handles = [h, wake_h];
                let waited = WaitForMultipleObjects(&handles, false, timeout);
                if stop2.load(Ordering::Relaxed) || waited.0 == WAIT_OBJECT_0.0 + 1 {
                    break;
                }
                if waited == WAIT_OBJECT_0 {
                    let _ = FindNextChangeNotification(h);
                }
            }
            let _ = FindCloseChangeNotification(h);
        }).ok();
        Self { stop, wake_raw, thread }
    }
}

impl Drop for DownloadWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let h = HANDLE(self.wake_raw as *mut _);
        if !h.is_invalid() {
            unsafe { let _ = SetEvent(h); }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if !h.is_invalid() {
            unsafe { let _ = CloseHandle(h); }
        }
    }
}

fn scan_partials(dir: &Path, prev: &mut HashMap<PathBuf, (u64, Instant, u64)>) -> Option<TransferHud> {
    let mut best: Option<(u64, TransferHud)> = None;
    let Ok(rd) = std::fs::read_dir(dir) else { return None };
    let now = Instant::now();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || !is_partial_download(&p) {
            continue;
        }
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let bps = match prev.get(&p) {
            Some(&(old_b, old_t, old_bps)) => {
                let dt = now.duration_since(old_t).as_secs_f64();
                if dt >= 0.2 {
                    let inst = (bytes.saturating_sub(old_b) as f64 / dt) as u64;
                    if old_bps == 0 { inst } else { (old_bps * 3 + inst) / 4 }
                } else {
                    old_bps
                }
            }
            None => 0,
        };
        prev.insert(p.clone(), (bytes, now, bps));
        if best.as_ref().is_none_or(|(b, _)| bytes >= *b) {
            best = Some((bytes, TransferHud::Active { name: clean_download_name(&p), done_bytes: bytes, pct: None, bps, explorer: false }));
        }
    }
    best.map(|(_, hud)| hud)
}

fn find_recent_final(dir: &Path, prev: &HashMap<PathBuf, (u64, Instant, u64)>) -> Option<TransferHud> {
    let wanted: Vec<String> = prev.keys().map(|p| clean_download_name(p).to_ascii_lowercase()).collect();
    let rd = std::fs::read_dir(dir).ok()?;
    let mut newest: Option<(std::time::SystemTime, TransferHud)> = None;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || is_partial_download(&p) {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(mod_t) = meta.modified() else { continue };
        let fresh = mod_t.elapsed().is_ok_and(|d| d <= Duration::from_secs(6));
        if !fresh && !wanted.contains(&name.to_ascii_lowercase()) {
            continue;
        }
        if newest.as_ref().is_none_or(|(t, _)| mod_t > *t) {
            newest = Some((mod_t, TransferHud::Ready { name, path: p.to_string_lossy().into_owned(), bytes: meta.len() }));
        }
    }
    newest.map(|(_, h)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_extensions_and_rates_parse_cleanly() {
        assert!(is_partial_download(Path::new("C:\\Users\\a\\Downloads\\installer.exe.crdownload")));
        assert!(is_partial_download(Path::new("movie.mkv.part")));
        assert!(!is_partial_download(Path::new(".hidden.tmp")));
        assert!(!is_partial_download(Path::new("document.pdf")));
        assert_eq!(clean_download_name(Path::new("valtro-1.3.4.zip.crdownload")), "valtro-1.3.4.zip");
        assert_eq!(format_rate(5_242_880), "5.0 MB/s");
        assert_eq!(format_rate(512_000), "500 KB/s");
        assert_eq!(parse_explorer_progress(&["Copying 12 items".into(), "45% complete".into(), "185.0 MB/s".into()]), Some(("Copying".into(), 45, 193_986_560)));
    }
}
