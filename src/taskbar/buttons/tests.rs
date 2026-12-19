use super::MenuCmd;
use super::icons_resolve::{icon_order, is_own_group, uses_window_icon, window_launch};
use super::menu_lines::{DockLine, TaskLine, dock_lines, task_lines, to_end};
use crate::taskbar::tasks::{PinKeys, TaskWindow};

#[test]
fn a_web_app_opens_as_itself_and_not_its_browser() {
    let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    let win = |aumid: Option<&str>| TaskWindow { hwnd: 1, title: String::new(), aumid: aumid.map(String::from), exe: chrome.into() };
    assert_eq!(window_launch(&win(Some("Chrome._crx_abcdefghijklmnop"))), Some(r"shell:AppsFolder\Chrome._crx_abcdefghijklmnop".to_string()));
    assert_eq!(window_launch(&win(Some("Chrome"))), Some(chrome.to_string()));
    assert_eq!(window_launch(&win(None)), Some(chrome.to_string()));
}

#[test]
fn our_own_windows_take_the_icon_from_our_program() {
    let own = r"E:\app\pixelperch.exe";
    let pkg = r"shell:AppsFolder\PixelPerch!App".to_string();
    // Someone else's app: pin, then its app id, then its program.
    assert_eq!(
        icon_order(Some("pin".into()), Some(pkg.clone()), r"C:\x.exe", own, None, None),
        ["pin".to_string(), pkg.clone(), r"C:\x.exe".to_string()]
    );
    // Ours (any letter case): the program first.
    assert_eq!(icon_order(None, Some(pkg), r"e:\APP\PixelPerch.exe", own, None, None)[0], r"e:\APP\PixelPerch.exe");
}

#[test]
fn a_window_icon_is_used_when_the_program_has_none_or_the_app_picked_its_own() {
    // (program has an icon, app names itself with an id, window's icon differs)
    assert!(uses_window_icon(false, false, false), "Avalonia apps (#49)");
    assert!(uses_window_icon(true, false, true), "a custom or web app icon (#63)");
    assert!(!uses_window_icon(true, false, false), "the program's own is sharper");
    assert!(!uses_window_icon(true, true, true), "packaged apps and browsers keep their id's icon");
}

#[test]
fn a_custom_window_icon_comes_after_the_pin_and_before_the_program() {
    // As Windows' taskbar: a pinned app keeps its pin's icon (#63).
    let own = r"E:\app\pixelperch.exe";
    let v = icon_order(Some("pin".into()), Some("entry".into()), r"C:\files.exe", own, None, Some("window:7:9".into()));
    assert_eq!(v, ["pin", "window:7:9", "entry", r"C:\files.exe"]);
    let v = icon_order(None, Some("entry".into()), r"C:\files.exe", own, None, Some("window:7:9".into()));
    assert_eq!(v[0], "window:7:9");
}

#[test]
fn an_app_whose_program_has_no_icon_shows_its_windows_own() {
    // Avalonia apps set their icon on the window only (#49).
    let own = r"E:\app\pixelperch.exe";
    let v = icon_order(Some("pin".into()), Some("entry".into()), r"C:\game.exe", own, Some("window:7".into()), None);
    assert_eq!(v, ["window:7", "pin", "entry", r"C:\game.exe"]);
}

#[test]
fn an_apps_menu_offers_pinning_and_closing_what_is_open() {
    assert_eq!(task_lines(false, 0, false), [TaskLine::Pin]);
    assert_eq!(task_lines(true, 1, false), [TaskLine::Unpin, TaskLine::CloseOne]);
    assert_eq!(task_lines(false, 3, false), [TaskLine::Pin, TaskLine::CloseAll]);
    assert_eq!((TaskLine::Unpin.label(), TaskLine::CloseAll.label()), ("Unpin from taskbar", "Close all windows"));
}

#[test]
fn end_task_is_offered_only_when_windows_offers_it_and_something_runs() {
    assert_eq!(task_lines(false, 1, true), [TaskLine::Pin, TaskLine::CloseOne, TaskLine::EndTask]);
    assert_eq!(task_lines(true, 0, true), [TaskLine::Unpin], "nothing running to end");
    assert_eq!(TaskLine::EndTask.label(), "End task");
}

#[test]
fn the_dock_menu_opens_windows_task_manager_like_windows_taskbar_does() {
    let lines = dock_lines(false, true, true, false);
    assert_eq!(lines[0], DockLine::TaskManager);
    assert_eq!(DockLine::TaskManager.label(), "Task Manager");
    assert!(matches!(DockLine::TaskManager.cmd(), MenuCmd::Start(ref e) if e == "taskmgr.exe"));
    // A ready update still comes first.
    assert_eq!(dock_lines(false, true, true, true)[..2], [DockLine::Update, DockLine::TaskManager]);
}

#[test]
fn the_dock_menu_keeps_pixelperchs_commands_for_a_hidden_tray_icon() {
    // No update ready, notch showing, auto-hide on, our bar replacing Windows'.
    assert_eq!(
        dock_lines(false, true, true, false),
        [
            DockLine::TaskManager,
            DockLine::Settings,
            DockLine::Pause(false),
            DockLine::Autohide(false),
            DockLine::WindowsTaskbar,
            DockLine::Restart,
            DockLine::Quit
        ]
    );
    // A ready update goes first; a paused notch offers to show again.
    let lines = dock_lines(true, false, false, true);
    assert_eq!(lines[0], DockLine::Update);
    assert!(lines.contains(&DockLine::Pause(true)));
    assert!(lines.contains(&DockLine::Autohide(true)));
    // Windows' taskbar is offered only while ours replaces it.
    assert!(!lines.contains(&DockLine::WindowsTaskbar));
    assert_eq!((DockLine::Pause(true).label(), DockLine::Pause(false).label()), ("Show notch", "Pause notch"));
    // Settings, Restart and Quit are always there, Restart and Quit last.
    assert_eq!(lines[lines.len() - 2..], [DockLine::Restart, DockLine::Quit]);
}

#[test]
fn end_task_never_ends_pixelperch_or_explorer_and_ends_each_program_once() {
    let running = [(10, "C:\\A\\app.exe"), (10, "C:\\A\\app.exe"), (11, "C:\\A\\app.exe"), (7, "C:\\Windows\\Explorer.EXE"), (5, "E:\\pp\\pixelperch.exe")];
    assert_eq!(to_end(&running, 5), [10, 11]);
}

#[test]
fn pixelperchs_own_pin_or_window_is_recognised() {
    let own_exe = r"C:\Users\me\AppData\Local\Programs\PixelPerch\pixelperch.exe";
    let store_id = "Rover1218.PixelPerch_abc!PixelPerch";
    let exe_pin = PinKeys { aumid: None, exe: Some(own_exe.to_ascii_uppercase()) };
    let store_pin = PinKeys { aumid: Some(store_id.into()), exe: None };
    let other_pin = PinKeys { aumid: None, exe: Some(r"C:\Windows\notepad.exe".into()) };

    assert!(is_own_group(Some(&exe_pin), None, own_exe, None));
    assert!(is_own_group(Some(&store_pin), None, own_exe, Some(store_id)));
    assert!(!is_own_group(Some(&other_pin), None, own_exe, Some(store_id)));

    let own_win = TaskWindow { hwnd: 1, title: "PixelPerch Settings".into(), aumid: None, exe: own_exe.into() };
    let other_win = TaskWindow { hwnd: 2, title: "Notepad".into(), aumid: None, exe: r"C:\Windows\notepad.exe".into() };
    assert!(is_own_group(None, Some(&own_win), own_exe, None));
    assert!(!is_own_group(None, Some(&other_win), own_exe, None));
}
