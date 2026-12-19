//! Window activation, Start/Search toggling, close requests, and shell/cloak hooks.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, DeregisterShellHookWindow, EVENT_OBJECT_CLOAKED,
    EVENT_OBJECT_UNCLOAKED, GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsZoomed, MSGFLT_ALLOW, OBJID_WINDOW, PostMessageW,
    RegisterShellHookWindow, RegisterWindowMessageW, SC_CLOSE, SC_TASKLIST, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowPos, ShowWindow, SwitchToThisWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_CLOSE, WM_SYSCOMMAND,
};
use windows::core::w;

use super::is_parked;
use crate::events::WM_APP_TASKS;
use crate::layout::RectI;
use crate::task_manager::sys::exe_path;

thread_local! {
    /// The cloak hook and the window it reports to.
    static CLOAK_HOOK: Cell<isize> = const { Cell::new(0) };
    static TARGET: Cell<isize> = const { Cell::new(0) };
}

/// Start and Search, Windows' own panels that hold on to the foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellPanel {
    Start,
    Search,
}

/// The panel a program path belongs to.
pub(super) fn panel_of_exe(path: &str) -> Option<ShellPanel> {
    let name = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    match name.as_str() {
        "startmenuexperiencehost.exe" => Some(ShellPanel::Start),
        "searchhost.exe" => Some(ShellPanel::Search),
        _ => None,
    }
}

/// Brings a window forward, restoring it if minimised or left off-screen. The dock just took
/// the user's click, so Windows lets us set the foreground.
pub fn activate(h: isize) {
    let hwnd = HWND(h as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        // A window can leave the minimised state but stay parked (#131).
        if is_parked(hwnd) {
            let maximised = IsZoomed(hwnd).as_bool();
            let _ = ShowWindow(hwnd, SW_RESTORE);
            if maximised {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            }
        }
        if SetForegroundWindow(hwnd).as_bool() {
            if IsIconic(hwnd).as_bool() {
                SwitchToThisWindow(hwnd, true);
            }
            return;
        }
        // With Start or Search open Windows refuses to hand the foreground
        // over (nothing else gets past that), and SwitchToThisWindow then only
        // flashes the button. Closing the panel first lets the switch through.
        let Some(panel) = shell_panel_in_front() else {
            SwitchToThisWindow(hwnd, true);
            return;
        };
        let front = GetForegroundWindow();
        crate::controls::system::send_keys(&[VK_ESCAPE.0]);
        let closed = wait_until(|| GetForegroundWindow() != front);
        let done = SetForegroundWindow(hwnd).as_bool();
        crate::log::debug(&format!("taskbar: activate past {panel:?}; closed {closed}; done {done}"));
        if !done {
            SwitchToThisWindow(hwnd, true);
        }
    }
}

/// Start or Search, when one of them is the window in front.
pub fn shell_panel_in_front() -> Option<ShellPanel> {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
    panel_of_exe(&exe_path(pid)?)
}

/// Opens Windows' Search straight away, as Windows' own button does. Placed
/// for Windows' hidden taskbar it would cover the dock; the dock moves it
/// clear when it comes to the front (`lift_search`).
pub fn open_search() {
    crate::controls::system::send_keys(&[VK_LWIN.0, u16::from(b'S')]);
}

pub fn search_is_open() -> bool {
    shell_panel_in_front() == Some(ShellPanel::Search)
}

/// Closes Search, if the press on its button hasn't already (#132). Escape
/// goes to it alone: nothing else is in front.
pub fn close_search() {
    if search_is_open() {
        crate::controls::system::send_keys(&[VK_ESCAPE.0]);
    }
}

pub fn start_is_open() -> bool {
    shell_panel_in_front() == Some(ShellPanel::Start)
}

/// Closes Start, if the press on its button hasn't already.
pub fn close_start() {
    if start_is_open() {
        crate::controls::system::send_keys(&[VK_ESCAPE.0]);
    }
}

/// Opens Windows' Start menu via Explorer's taskbar window so the dock
/// never steals foreground from the active app and elevated or fullscreen
/// windows cannot drop or swallow a synthetic Win key.
pub fn open_start() {
    if let Some(tray) = super::super::explorer::explorer_main_tray() {
        unsafe {
            let _ = PostMessageW(Some(tray), WM_SYSCOMMAND, WPARAM(SC_TASKLIST as usize), LPARAM(0));
        }
    } else {
        crate::controls::system::send_keys(&[VK_LWIN.0]);
    }
}

/// Moves Search, when it is in front, to `spot` (its new top-left, physical
/// px). Windows keeps it there the next times it opens.
pub fn move_search(spot: impl FnOnce(RectI) -> Option<(i32, i32)>) {
    if shell_panel_in_front() != Some(ShellPanel::Search) {
        return;
    }
    unsafe {
        let front = GetForegroundWindow();
        let mut r = RECT::default();
        if GetWindowRect(front, &mut r).is_err() {
            return;
        }
        let Some((x, y)) = spot(RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom }) else { return };
        if let Err(e) = SetWindowPos(front, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) {
            crate::log::debug(&format!("taskbar: search stays where it is: {e}"));
        }
    }
}

/// Polls `done` for a short while; true once it holds.
fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    const STEP: std::time::Duration = std::time::Duration::from_millis(15);
    const TRIES: u32 = 40;
    for _ in 0..TRIES {
        if done() {
            return true;
        }
        std::thread::sleep(STEP);
    }
    done()
}

pub fn minimize(h: isize) {
    unsafe {
        let _ = ShowWindow(HWND(h as *mut _), SW_MINIMIZE);
    }
}

/// Use the caption button's command. A custom frame can handle it before
/// DefWindowProc translates it to WM_CLOSE. Never terminate the process.
pub fn request_close(h: isize) -> windows::core::Result<()> {
    let hwnd = HWND(h as *mut _);
    if hwnd.is_invalid() {
        return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG));
    }
    unsafe {
        PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0))
            .or_else(|_| PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)))
    }
}

/// Asks a window to close, as its own close button would.
pub fn close(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// The foreground window, as a raw handle.
pub fn foreground() -> Option<isize> {
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then_some(h.0 as isize)
}

unsafe extern "system" fn on_cloak(_hook: HWINEVENTHOOK, _event: u32, hwnd: HWND, id_object: i32, id_child: i32, _thread: u32, _time: u32) {
    // Top-level windows only.
    if id_object != OBJID_WINDOW.0 || id_child != 0 || hwnd.is_invalid() || unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
        return;
    }
    let target = TARGET.get();
    if target != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_APP_TASKS, WPARAM(hwnd.0 as usize), LPARAM(0));
        }
    }
}

/// Starts watching windows for `hwnd`: shell hook messages, and
/// `WM_APP_TASKS` (wParam = the window) when a window is cloaked or
/// uncloaked. Returns the shell hook's message id.
pub fn start(hwnd: HWND) -> u32 {
    TARGET.set(hwnd.0 as isize);
    unsafe {
        let _ = RegisterShellHookWindow(hwnd);
        if CLOAK_HOOK.get() == 0 {
            let h = SetWinEventHook(
                EVENT_OBJECT_CLOAKED,
                EVENT_OBJECT_UNCLOAKED,
                None,
                Some(on_cloak),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            CLOAK_HOOK.set(h.0 as isize);
        }
        let msg = RegisterWindowMessageW(w!("SHELLHOOK"));
        if msg != 0 {
            // Let elevated windows (UAC, programs run as administrator) post shell
            // hook messages past UIPI.
            let _ = ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, None);
        }
        msg
    }
}

pub fn stop(hwnd: HWND) {
    unsafe {
        let _ = DeregisterShellHookWindow(hwnd);
        let h = CLOAK_HOOK.replace(0);
        if h != 0 {
            let _ = UnhookWinEvent(HWINEVENTHOOK(h as *mut _));
        }
    }
    TARGET.set(0);
}
