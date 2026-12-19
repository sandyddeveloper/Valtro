//! Tests for Explorer taskbar marker handling and window class filtering.

use super::*;

#[test]
fn marker_round_trips() {
    for v in [true, false] {
        assert_eq!(Marker::parse(&Marker { autohide_was: v }.to_text()), Some(Marker { autohide_was: v }));
    }
}

#[test]
fn only_windows_taskbars_are_kept_hidden() {
    assert!(is_tray_class("Shell_TrayWnd") && is_tray_class("Shell_SecondaryTrayWnd"));
    // The desktop, File Explorer, Start's and Alt+Tab's window.
    for other in ["Progman", "WorkerW", "CabinetWClass", "XamlExplorerHostIslandWindow", ""] {
        assert!(!is_tray_class(other), "{other}");
    }
}

#[test]
fn unreadable_marker_still_restores_with_autohide_off() {
    assert_eq!(marker_from_file(None), None);
    assert_eq!(marker_from_file(Some("garbage")), Some(Marker { autohide_was: false }));
    assert_eq!(marker_from_file(Some("autohide_was=1\n")), Some(Marker { autohide_was: true }));
}
