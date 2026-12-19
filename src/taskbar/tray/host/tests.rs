//! Tests for `TrayHost` icon rect answering and live Explorer integration.

use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW};
use windows::core::w;

use super::bridge::adopt_from;
use super::*;

#[test]
fn an_icon_rect_is_answered_as_corner_then_size() {
    let r = RectI { left: -40, top: 1000, right: -10, bottom: 1032 };
    assert_eq!(rect_answer(QUERY_POS, Some(r)), ((-40i32 as u16 as u32) | (1000 << 16)) as isize);
    assert_eq!(rect_answer(QUERY_SIZE, Some(r)), (30 | (32 << 16)) as isize);
    assert_eq!(rect_answer(QUERY_POS, None), 0);
    assert_eq!(rect_answer(7, Some(r)), 0);
}

/// Live check (run with --ignored): running apps re-add their icons to
/// us when asked, as when Explorer restarts. Counts only.
#[test]
#[ignore]
fn live_running_apps_add_their_icons() {
    use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, RegisterWindowMessageW};
    let (tx, _rx) = EventSender::new(HWND::default());
    let host = TrayHost::start(tx).expect("tray host");
    host.ensure_first();
    unsafe {
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = PostMessageW(Some(HWND_BROADCAST), created, WPARAM(0), LPARAM(0));
    }
    std::thread::sleep(std::time::Duration::from_secs(3));
    let icons = host.snapshot();
    host.stop();
    let settings = super::super::settings::read_settings();
    let count = |f: &dyn Fn(&Icon) -> bool| icons.iter().filter(|i| f(i)).count();
    println!(
        "icons {}, with picture {}, with tip {}, with program {}, with callback {}, hidden {}, guid {}, promoted {}",
        icons.len(),
        count(&|i| i.icon.is_some()),
        count(&|i| !i.tip.is_empty()),
        count(&|i| !i.exe.is_empty()),
        count(&|i| i.callback != 0),
        count(&|i| i.hidden),
        count(&|i| matches!(i.id, TrayId::Guid(_))),
        count(&|i| super::super::settings::is_promoted(&settings, match i.id { TrayId::Guid(g) => Some(g), _ => None }, i.uid, &i.exe)),
    );
    assert!(!icons.is_empty());
}

/// Live check (run with --ignored): at sign-in apps may add their icons
/// while Windows' taskbar is in front, so we only take them over, with no
/// way to click them. Asked again, their apps tell us. Counts only.
#[test]
#[ignore]
fn live_icons_we_only_took_over_can_be_clicked_after_asking() {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetShellWindow};
    let (tx, _rx) = EventSender::new(HWND::default());
    let host = TrayHost::start(tx).expect("tray host");
    // Explorer's own, also while the app runs with its dock.
    let pid_of = |h: HWND| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    let shell = pid_of(unsafe { GetShellWindow() });
    let mut tray = None;
    while let Ok(h) = unsafe { FindWindowExW(None, tray, w!("Shell_TrayWnd"), None) } {
        tray = Some(h);
        if pid_of(h) == shell {
            break;
        }
    }
    adopt_from(&host.shared, tray.expect("Windows' taskbar"));
    let (all, before) = (host.snapshot().len(), lock(&host.shared.store).silent().len());
    host.ask_silent();
    std::thread::sleep(Duration::from_secs(3));
    let after = lock(&host.shared.store).silent().len();
    host.stop();
    println!("icons {all}, not clickable: {before} before asking, {after} after");
    assert!(before > 0 && after < before);
}

/// Live check (run with --ignored): an app asking where its icon is
/// (Shell_NotifyIconGetRect) reaches our window and gets our rect back.
/// Everything else in that moment is passed on to Windows' taskbar.
#[test]
#[ignore]
fn live_icon_rect_query_reaches_us() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
    let (tx, _rx) = EventSender::new(HWND::default());
    let host = TrayHost::start(tx).expect("tray host");
    let me = host.hwnd();
    let r = RectI { left: 11, top: 22, right: 43, bottom: 54 };
    host.set_rects(vec![(TrayId::Window(me.0 as isize as u32, 7), r)]);
    host.ensure_first();
    let nii = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: me, uID: 7, ..Default::default() };
    let got = unsafe { Shell_NotifyIconGetRect(&nii) };
    host.stop();
    assert_eq!(got.ok(), Some(RECT { left: 11, top: 22, right: 43, bottom: 54 }));
}
