//! Tests for window enumeration, parked recovery, and shell panel identification.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsIconic, IsZoomed, SW_MAXIMIZE, SW_MINIMIZE, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER};
use windows::core::{BOOL, w};

use super::control::panel_of_exe;
use super::*;
use crate::taskbar::tasks::TaskList;

#[test]
fn only_a_window_where_minimised_ones_go_is_parked() {
    assert!(parked_at(-32000, -32000));
    // Maximised on this screen, and on ones left of and above it.
    assert!(!parked_at(-8, -8) && !parked_at(-1928, -56) && !parked_at(-32000, 0));
}

/// A maximised window of ours put off-screen comes back maximised.
#[test]
#[ignore = "opens a window for a moment"]
fn live_a_parked_window_comes_back() {
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW, WS_VISIBLE};
    unsafe {
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("PixelPerch test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE, 100, 100, 400, 300, None, None, None, None).unwrap();
        let _ = ShowWindow(h, SW_MAXIMIZE);
        let _ = SetWindowPos(h, None, PARKED_AT, PARKED_AT, 160, 28, SWP_NOZORDER | SWP_NOACTIVATE);
        assert!(is_parked(h) && IsZoomed(h).as_bool(), "set up as reported");
        activate(h.0 as isize);
        let (parked, zoomed) = (is_parked(h), IsZoomed(h).as_bool());
        let _ = DestroyWindow(h);
        assert!(!parked && zoomed, "parked {parked}, maximised {zoomed}");
    }
}

#[test]
#[ignore = "opens a window for a moment"]
fn live_one_click_recovers_a_window_parked_during_restore() {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, SIZE_MAXIMIZED, WINDOW_EX_STYLE, WM_SIZE, WS_OVERLAPPEDWINDOW};

    thread_local! { static PARKED: Cell<bool> = const { Cell::new(false) }; }

    // Reproduce #131 on the first restore, leaving the next one free to work.
    unsafe extern "system" fn park_once(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
        unsafe {
            if msg == WM_SIZE && wp.0 == SIZE_MAXIMIZED as usize && RemoveWindowSubclass(h, Some(park_once), id).as_bool() {
                let _ = SetWindowPos(h, None, PARKED_AT, PARKED_AT, 160, 28, SWP_NOZORDER | SWP_NOACTIVATE);
                PARKED.set(is_parked(h) && IsZoomed(h).as_bool());
            }
            DefSubclassProc(h, msg, wp, lp)
        }
    }

    unsafe {
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("PixelPerch test"), WS_OVERLAPPEDWINDOW, 100, 100, 400, 300, None, None, None, None).unwrap();
        let _ = ShowWindow(h, SW_MAXIMIZE);
        let _ = ShowWindow(h, SW_MINIMIZE);
        assert!(IsIconic(h).as_bool());
        assert!(SetWindowSubclass(h, Some(park_once), 1, 0).as_bool());
        activate(h.0 as isize);
        let recovered = !is_parked(h) && IsZoomed(h).as_bool();
        let _ = DestroyWindow(h);
        assert!(PARKED.get(), "the first restore must leave the window parked");
        assert!(recovered, "one activation should bring it back maximised");
    }
}

/// Live check on this PC (run with --ignored): counts only, never titles
/// or program names.
#[test]
#[ignore]
fn live_windows_group_into_buttons() {
    let all = enum_tasks();
    let mut t = TaskList::new();
    for w in all.clone() {
        t.upsert(w);
    }
    let with_id = all.iter().filter(|w| w.aumid.is_some()).count();
    let with_exe = all.iter().filter(|w| !w.exe.is_empty()).count();
    println!("windows {} (app id {with_id}, program {with_exe}), buttons {}", all.len(), t.groups().len());
    assert!(!all.is_empty());

    // Windows' own packaged shell processes always run: their windows
    // must report an app id through the process lookup.
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: lp is the &mut usize passed below, alive for the call.
        let n = unsafe { &mut *(lp.0 as *mut usize) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if process_aumid(pid).is_some() {
            *n += 1;
        }
        BOOL(1)
    }
    let mut packaged = 0usize;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut packaged as *mut usize as isize));
    }
    println!("top-level windows of packaged apps: {packaged}");
    assert!(packaged > 0);
}

#[test]
fn a_process_that_cannot_be_opened_has_no_app_id() {
    // PixelPerch itself has a package identity on the owner's PC (for
    // notifications), so only processes that can't be opened are
    // certain to have none.
    assert_eq!(process_aumid(0), None);
    assert_eq!(process_aumid(u32::MAX), None);
}

#[test]
fn start_and_search_are_told_apart_by_their_program() {
    assert_eq!(panel_of_exe(r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"), Some(ShellPanel::Start));
    assert_eq!(panel_of_exe(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"), Some(ShellPanel::Search));
    assert_eq!(panel_of_exe(r"C:\Windows\explorer.exe"), None);
}
