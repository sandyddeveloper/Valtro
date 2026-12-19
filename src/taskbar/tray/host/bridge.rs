//! TrayHost thread loop, window creation, z-order maintenance, and Explorer adoption.

use std::sync::{Arc, mpsc};

use windows::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetPropW,
    HWND_TOPMOST, MSG, RegisterClassExW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetPropW,
    SetWindowPos, TranslateMessage, WINDOW_EX_STYLE, WNDCLASSEXW, WNDPROC, WS_CHILD,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::super::{held, settings};
use super::super::parse::TrayId;
use super::messages::tray_proc;
use super::{SHARED, Shared, lock};
use crate::events::AppEvent;
use crate::log;
use crate::taskbar::explorer;

/// Where Windows looks for the part of the taskbar that holds the buttons.
pub(super) const BAND: PCWSTR = w!("TaskbandHWND");

pub(super) fn come_first(hwnd: HWND) {
    let first = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok();
    if first != Some(hwnd) {
        bring_to_front(hwnd);
    }
}

fn bring_to_front(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Apps take their windows off the taskbar and put them back through the
/// first `Shell_TrayWnd`. Ours leads them on to Windows' taskbar: without it
/// every such call fails, and a window once taken off never comes back.
pub(super) fn link_band(hwnd: HWND) {
    let Some(theirs) = explorer::explorer_main_tray() else { return };
    unsafe {
        let band = GetPropW(theirs, BAND);
        if !band.is_invalid()
            && GetPropW(hwnd, BAND) != band
            && let Err(e) = SetPropW(hwnd, BAND, Some(band))
        {
            log::debug(&format!("tray: the taskbar's buttons can't be linked: {e}"));
        }
    }
}

/// The answers go to the first `Shell_TrayWnd`, so ours is put there first.
pub(super) fn ask_silent(shared: &Shared, hwnd: HWND) {
    let owners: Vec<u32> = {
        let store = lock(&shared.store);
        let silent = store.silent();
        store.icons().iter().filter(|i| silent.contains(&i.id)).map(|i| i.hwnd).collect()
    };
    if !owners.is_empty() {
        log::debug(&format!("tray: asking about {} icon(s) that can't be clicked", owners.len()));
        come_first(hwnd);
        held::ask_again(&owners);
    }
}

/// Drops the taken icons Explorer let go of and takes any new ones.
pub(super) fn follow_explorer(shared: &Shared, hwnd: HWND) {
    let Some(explorer) = explorer::explorer_main_tray() else { return };
    // Asked outside the lock: Explorer may be slow.
    let adopted = lock(&shared.store).adopted();
    let gone: Vec<TrayId> = adopted.into_iter().filter(|&(_, hwnd, uid)| held::still_holds(explorer, hwnd, uid) == Some(false)).map(|(id, ..)| id).collect();
    if !gone.is_empty() && lock(&shared.store).drop_adopted(&gone) {
        log::debug(&format!("tray: {} icon(s) Windows' taskbar let go of", gone.len()));
        shared.tx.send(AppEvent::TrayChanged);
    }
    if adopt_from(shared, explorer) > 0 {
        ask_silent(shared, hwnd);
    }
}

pub(super) fn adopt_missing(shared: &Shared) {
    if let Some(tray) = explorer::explorer_main_tray() {
        adopt_from(shared, tray);
    }
}

/// Takes the icons only Explorer holds; how many.
pub(super) fn adopt_from(shared: &Shared, explorer: HWND) -> usize {
    // Not under the lock: Explorer may be slow, and apps may be adding.
    let known: Vec<TrayId> = lock(&shared.store).icons().iter().map(|i| i.id).collect();
    let found = held::missing_icons(&settings::read_settings(), explorer, &known);
    let added = found.into_iter().filter(|i| lock(&shared.store).adopt(i.clone())).count();
    if added > 0 {
        log::debug(&format!("tray: {added} icon(s) taken from Windows' taskbar"));
        shared.tx.send(AppEvent::TrayChanged);
    }
    added
}

/// The tray thread: our windows, then their messages until `stop`.
pub(super) fn run(shared: Arc<Shared>, ready: mpsc::Sender<Result<isize, String>>) {
    SHARED.with_borrow_mut(|s| *s = Some(shared));
    let hwnd = match create_windows() {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    link_band(hwnd);
    bring_to_front(hwnd);
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    SHARED.with_borrow_mut(|s| *s = None);
}

fn register(class: PCWSTR, proc: WNDPROC) -> Result<(), String> {
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc,
        hInstance: instance.into(),
        lpszClassName: class,
        ..Default::default()
    };
    // A second start in the same run finds the class already there.
    if unsafe { RegisterClassExW(&wc) } == 0 {
        let e = unsafe { GetLastError() };
        if e != ERROR_CLASS_ALREADY_EXISTS {
            return Err(format!("tray class: {e:?}"));
        }
    }
    Ok(())
}

/// `Shell_TrayWnd` (a never-shown topmost tool window) and the
/// `TrayNotifyWnd` child some apps look for inside it.
fn create_windows() -> Result<HWND, String> {
    register(w!("Shell_TrayWnd"), Some(tray_proc))?;
    register(w!("TrayNotifyWnd"), Some(plain_proc))?;
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let hwnd = unsafe { CreateWindowExW(ex, w!("Shell_TrayWnd"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None) }
        .map_err(|e| format!("tray window: {e}"))?;
    let child = unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("TrayNotifyWnd"), w!(""), WS_CHILD, 0, 0, 0, 0, Some(hwnd), None, Some(instance.into()), None)
    };
    if let Err(e) = child {
        log::debug(&format!("tray: TrayNotifyWnd failed: {e}"));
    }
    Ok(hwnd)
}

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
