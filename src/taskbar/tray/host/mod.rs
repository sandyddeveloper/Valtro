//! Our `Shell_TrayWnd`: receives the icons apps add and passes every
//! message on to Windows' taskbar.
//!
//! Apps send their icons to the first window of that class. Ours is made
//! topmost so it comes first. It runs on its own thread, so a slow app or a
//! busy Explorer never holds up the bar.

mod bridge;
mod messages;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IsWindow, PostMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WM_CLOSE};

use super::parse::TrayId;
use super::store::{TrayIcon, TrayStore};
use super::wide_handle;
use crate::events::EventSender;
use crate::layout::RectI;
use crate::log;

/// An icon's picture: our own copy, destroyed with the last reference.
#[derive(Debug)]
pub struct OwnedIcon(isize);

impl OwnedIcon {
    /// Takes over `h`, which must be ours to destroy.
    pub fn new(h: HICON) -> OwnedIcon {
        OwnedIcon(h.0 as isize)
    }

    pub fn handle(&self) -> HICON {
        HICON(self.0 as *mut _)
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.handle());
        }
    }
}

/// An icon as the bar sees it.
pub type Icon = TrayIcon<Arc<OwnedIcon>>;

/// What the tray thread and the bar share.
pub(super) struct Shared {
    pub(super) store: Mutex<TrayStore<Arc<OwnedIcon>>>,
    /// Where each shown icon is on screen, for apps that ask.
    pub(super) rects: Mutex<Vec<(TrayId, RectI)>>,
    /// Set by `stop`; any other `WM_CLOSE` is not ours to act on.
    pub(super) stopping: AtomicBool,
    pub(super) tx: EventSender,
}

thread_local! {
    /// The tray thread's view of `Shared` (its window procedure has no
    /// other way in).
    pub(super) static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

/// Running apps get this long to add their icons again before the rest are
/// taken from Windows' taskbar, and then to answer when asked again. Several
/// times: at sign-in everything starts at once, and slowly.
const ADOPT_AFTER: [Duration; 4] = [Duration::from_secs(3), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(40)];
/// After that, how often the icons only Windows' taskbar is told about are
/// checked: Explorer adds and removes its own (Bluetooth's) without us.
const FOLLOW_EVERY: Duration = Duration::from_secs(5);
/// `COPYDATASTRUCT::dwData` of "where is my icon?".
pub(super) const DATA_ICON_RECT: usize = 3;
/// What "where is my icon?" asks: its top-left corner, or its size.
const QUERY_POS: u32 = 1;
pub(super) const QUERY_SIZE: u32 = 2;
/// Registered messages (broadcasts such as TaskbarCreated) start here.
pub(super) const FIRST_REGISTERED: u32 = 0xC000;

/// The running receiver. Dropping it (or `stop`) takes the window down.
pub struct TrayHost {
    hwnd: isize,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl TrayHost {
    /// Starts the tray thread and its window; returns once apps can reach it.
    pub fn start(tx: EventSender) -> Result<TrayHost, String> {
        let shared = Arc::new(Shared {
            store: Mutex::new(TrayStore::default()),
            rects: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
            tx,
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, String>>();
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || bridge::run(theirs, ready_tx))
            .map_err(|e| format!("tray thread: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(hwnd)) => Ok(TrayHost { hwnd, shared, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("tray thread ended before it was ready".into())
            }
        }
    }

    /// Takes the window down and ends the thread.
    pub fn stop(self) {
        drop(self);
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    /// Once running apps have had time to add their icons again, takes the
    /// ones only Windows' taskbar has (see `held`), and asks their apps where
    /// the clicks go.
    pub fn adopt_missing_later(&self) {
        let (shared, hwnd) = (self.shared.clone(), self.hwnd);
        let spawned = std::thread::Builder::new().name("tray-held".into()).spawn(move || {
            for wait in ADOPT_AFTER {
                std::thread::sleep(wait);
                if shared.stopping.load(Ordering::SeqCst) {
                    return;
                }
                bridge::adopt_missing(&shared);
                bridge::ask_silent(&shared, HWND(hwnd as *mut _));
            }
            while !shared.stopping.load(Ordering::SeqCst) {
                std::thread::sleep(FOLLOW_EVERY);
                if !shared.stopping.load(Ordering::SeqCst) {
                    bridge::follow_explorer(&shared, HWND(hwnd as *mut _));
                }
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("tray: held icons skipped: {e}"));
        }
    }

    /// Asks the apps of icons that can't be clicked yet once more.
    pub fn ask_silent(&self) {
        bridge::ask_silent(&self.shared, self.hwnd());
    }

    /// Whether clicks on this icon have nowhere to go: it was taken from
    /// Windows' taskbar and its app hasn't answered.
    pub fn is_silent(&self, id: TrayId) -> bool {
        lock(&self.shared.store).silent().contains(&id)
    }

    /// Every icon, in the order apps added them.
    pub fn snapshot(&self) -> Vec<Icon> {
        lock(&self.shared.store).icons().to_vec()
    }

    /// Where the icons are on screen now (only those shown).
    pub fn set_rects(&self, rects: Vec<(TrayId, RectI)>) {
        *lock(&self.shared.rects) = rects;
    }

    /// Our window takes the bar's place (apps read it to find the taskbar);
    /// it is never shown.
    pub fn set_frame(&self, r: RectI) {
        unsafe {
            let _ = SetWindowPos(self.hwnd(), None, r.left, r.top, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Puts ours back in front if Windows' taskbar came above it.
    pub fn ensure_first(&self) {
        bridge::link_band(self.hwnd());
        bridge::come_first(self.hwnd());
    }

    /// Drops the icons of a window that is gone; whether there were any.
    pub fn remove_window(&self, hwnd: u32) -> bool {
        lock(&self.shared.store).remove_window(hwnd)
    }

    /// Drops the icons of apps that ended without saying so (Windows'
    /// own taskbar waits for the pointer to find them); whether any went.
    pub fn remove_dead(&self) -> bool {
        lock(&self.shared.store).remove_dead(|h| unsafe { IsWindow(Some(HWND(wide_handle(h) as *mut _))) }.as_bool())
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        unsafe {
            let _ = PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A lock that survives a panic elsewhere (the data stays usable).
pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The answer to "where is my icon?": its corner or its size packed as two
/// 16-bit halves, 0 when we don't show it.
pub fn rect_answer(what: u32, rect: Option<RectI>) -> isize {
    let pack = |lo: i32, hi: i32| ((lo as u16 as u32) | ((hi as u16 as u32) << 16)) as isize;
    match (what, rect) {
        (QUERY_POS, Some(r)) => pack(r.left, r.top),
        (QUERY_SIZE, Some(r)) => pack(r.width(), r.height()),
        _ => 0,
    }
}
