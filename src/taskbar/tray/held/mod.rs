//! Icons Windows' taskbar already holds that their apps never sent us.
//!
//! When our bar starts it asks running apps to add their icons again, but
//! Windows keeps that request from apps running as administrator, a few apps
//! ignore it, and at sign-in others answer while Windows' taskbar is in front
//! of ours. Explorer still has their icons, and Windows' settings keep each
//! one's picture and tip, so we take them from there. Where their clicks go
//! isn't kept anywhere: `ask_again` has their apps say it.

mod decode;
#[cfg(test)]
mod tests;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetShellWindow, GetWindowThreadProcessId, HWND_MESSAGE, PostMessageW,
    RegisterWindowMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA, WM_MOUSEMOVE,
    WM_USER,
};
use windows::core::w;

use super::click::VERSION_3;
use super::host::{DATA_ICON_RECT, FIRST_REGISTERED, Icon, QUERY_SIZE};
use super::parse::{TrayId, icon_query};
use super::settings::{IconSetting, read_look};
use super::wide_handle;
use crate::events::WM_APP_TRAY;
use crate::task_manager::sys;

/// How long Explorer gets to answer each question.
const ASK_MS: u32 = 500;

/// A window and the file name of its program.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub hwnd: u32,
    pub pid: u32,
    pub image: String,
}

/// The windows that may own the icon of `s`: those of its program. Icons
/// known by GUID only can't be asked about this way.
pub fn candidates<'a>(s: &IconSetting, windows: &'a [Owner]) -> Vec<&'a Owner> {
    let file = s.exe.rsplit(['\\', '/']).next().unwrap_or_default();
    if s.uid.is_none() || file.is_empty() {
        return Vec::new();
    }
    windows.iter().filter(|w| w.image.eq_ignore_ascii_case(file)).collect()
}

/// The message an icon's app takes its clicks as, given which messages
/// Windows lets through to it: the icon's own is the only one opened.
pub fn click_message(lets_in: &mut dyn FnMut(u32) -> bool) -> Option<u32> {
    let mut open = (WM_USER..FIRST_REGISTERED).filter(|&m| lets_in(m));
    let first = open.next()?;
    open.next().is_none().then_some(first)
}

/// Every icon Explorer holds that isn't among `known`. Runs on a thread of
/// its own (it waits for Explorer, and sets up COM for the pictures).
pub fn missing_icons(settings: &[IconSetting], explorer: HWND, known: &[TrayId]) -> Vec<Icon> {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let icons = find_missing(settings, explorer, known);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    icons
}

fn find_missing(settings: &[IconSetting], explorer: HWND, known: &[TrayId]) -> Vec<Icon> {
    let windows = all_windows();
    let mut out: Vec<Icon> = Vec::new();
    for s in settings {
        let Some(uid) = s.uid else { continue };
        for w in candidates(s, &windows) {
            let id = TrayId::Window(w.hwnd, uid);
            if known.contains(&id) || out.iter().any(|i| i.id == id) || !holds(explorer, w.hwnd, uid) {
                continue;
            }
            out.push(held_icon(s, w, uid));
        }
    }
    out
}

/// Asks the apps of these windows to add their icons again, as Windows does
/// after Explorer restarts. The window that listens is often another one of
/// the same app, so all its windows are asked.
pub fn ask_again(hwnds: &[u32]) {
    let pid_of = |h: HWND| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    // Explorer is what would have restarted: it isn't asked.
    let shell = pid_of(unsafe { GetShellWindow() });
    let pids: Vec<u32> = hwnds.iter().map(|&h| pid_of(HWND(wide_handle(h) as *mut _))).filter(|&p| p != 0 && p != shell).collect();
    if pids.is_empty() {
        return;
    }
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, None, None) } {
        if pids.contains(&pid_of(h)) {
            // Refused by most administrator apps.
            let _ = unsafe { PostMessageW(Some(h), created, WPARAM(0), LPARAM(0)) };
        }
        after = Some(h);
    }
}

fn held_icon(s: &IconSetting, w: &Owner, uid: u32) -> Icon {
    let (tip, png) = read_look(&s.key);
    let hwnd = HWND(wide_handle(w.hwnd) as *mut _);
    // Any message reaches an ordinary app, so only an admin app's can be told.
    let callback = if w.pid == std::process::id() {
        Some(WM_APP_TRAY)
    } else if sys::needs_admin(w.pid) {
        // A pointer passing over the icon: what Windows itself sends.
        click_message(&mut |m| unsafe { PostMessageW(Some(hwnd), m, WPARAM(uid as usize), LPARAM(WM_MOUSEMOVE as isize)) }.is_ok())
    } else {
        None
    };
    Icon {
        id: TrayId::Window(w.hwnd, uid),
        hwnd: w.hwnd,
        uid,
        callback: callback.unwrap_or(0),
        icon: png.and_then(|b| decode::icon_from_png(&b)),
        tip,
        hidden: false,
        // Not kept either: with this one the app gets every message it may be
        // waiting for.
        version: VERSION_3,
        exe: s.exe.clone(),
    }
}

/// Whether Explorer has an icon `uid` of window `hwnd`.
pub(super) fn holds(explorer: HWND, hwnd: u32, uid: u32) -> bool {
    still_holds(explorer, hwnd, uid) == Some(true)
}

/// The same; None when Explorer didn't answer.
pub fn still_holds(explorer: HWND, hwnd: u32, uid: u32) -> Option<bool> {
    let q = icon_query(QUERY_SIZE, hwnd, uid);
    let cds = COPYDATASTRUCT { dwData: DATA_ICON_RECT, cbData: q.len() as u32, lpData: q.as_ptr() as *mut _ };
    let mut answer = 0usize;
    let (wp, lp) = (WPARAM(wide_handle(hwnd) as usize), LPARAM(&cds as *const COPYDATASTRUCT as isize));
    let sent = unsafe { SendMessageTimeoutW(explorer, WM_COPYDATA, wp, lp, SMTO_ABORTIFHUNG, ASK_MS, Some(&mut answer)) };
    (sent.0 != 0).then_some(answer != 0)
}

/// Every top-level and message-only window, with its program's file name
/// (admin apps' paths can't be read, their names can).
pub(super) fn all_windows() -> Vec<Owner> {
    let names: std::collections::HashMap<u32, String> =
        sys::ProcReader::default().read().into_iter().map(|p| (p.id.pid, p.image)).collect();
    let mut out = Vec::new();
    for parent in [None, Some(HWND_MESSAGE)] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(parent, after, None, None) } {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if let Some(image) = names.get(&pid) {
                out.push(Owner { hwnd: h.0 as isize as u32, pid, image: image.clone() });
            }
            after = Some(h);
        }
    }
    out
}
