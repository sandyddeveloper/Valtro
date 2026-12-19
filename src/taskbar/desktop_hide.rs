//! Safely hides Windows desktop icons for Clean Desktop mode and restores
//! the user's original Explorer setting automatically on exit or crash.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsWindowVisible, SW_HIDE, SW_SHOWNA, SendMessageW, ShowWindow, WM_COMMAND,
};
use windows::core::{PCWSTR, w};

use crate::config::data_dir;
use crate::controls::registry::{read_number, write_number};
use crate::log;

const ADV_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
const HIDE_ICONS: PCWSTR = w!("HideIcons");
/// Explorer's `SHELLDLL_DefView` command ID for View -> Show desktop icons.
const TOGGLE_ICONS_CMD: usize = 0x7402;
const MARKER_FILE: &str = "desktop-hidden.txt";

/// Original Explorer `HideIcons` state captured before Valtro hid the desktop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DesktopMarker {
    pub hide_was: bool,
}

impl DesktopMarker {
    pub fn to_text(self) -> String {
        format!("hide_was={}\n", u8::from(self.hide_was))
    }

    pub fn parse(s: &str) -> Option<Self> {
        let val = s
            .lines()
            .find_map(|l| l.strip_prefix("hide_was="))
            .unwrap_or(s.trim())
            .trim();
        match val {
            "1" | "true" => Some(Self { hide_was: true }),
            "0" | "false" => Some(Self { hide_was: false }),
            _ => None,
        }
    }
}

/// Parses marker file contents: `None` means no marker file was present.
pub fn marker_from_file(text: Option<&str>) -> Option<DesktopMarker> {
    text.map(|t| DesktopMarker::parse(t).unwrap_or(DesktopMarker { hide_was: false }))
}

pub fn marker_path() -> PathBuf {
    data_dir().join(MARKER_FILE)
}

fn write_marker(m: DesktopMarker) -> std::io::Result<()> {
    let path = marker_path();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, m.to_text())?;
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

pub fn read_marker() -> Option<DesktopMarker> {
    let text = std::fs::read_to_string(marker_path()).ok();
    marker_from_file(text.as_deref())
}

fn clear_marker() {
    let path = marker_path();
    if let Err(err) = std::fs::remove_file(path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        log::debug(&format!("desktop marker not removed: {err}"));
    }
}

/// Synchronizes Windows desktop icon visibility with `[taskbar] clean_desktop`.
pub fn sync(want_hide: bool) {
    if want_hide {
        hide();
    } else {
        restore_if_marked();
    }
}

/// Re-applies hidden state if `clean_desktop` is active (e.g. after Explorer restart).
pub fn resync_if_active(clean_desktop: bool) {
    if clean_desktop {
        apply_explorer(true);
    }
}

/// Hides desktop icons while preserving the pre-Valtro `HideIcons` setting in a marker.
pub fn hide() {
    if read_marker().is_none() {
        let hide_was = read_number(ADV_KEY, HIDE_ICONS) == Some(1);
        if let Err(err) = write_marker(DesktopMarker { hide_was }) {
            log::debug(&format!("desktop_hide: can't write marker: {err}"));
        }
    }
    apply_explorer(true);
}

/// Restores desktop icons to their pre-Valtro state when our marker file exists.
pub fn restore_if_marked() {
    let Some(m) = read_marker() else { return };
    apply_explorer(m.hide_was);
    clear_marker();
}

/// Returns whether the live desktop icons view is currently visible.
pub fn icons_visible_live() -> Option<bool> {
    find_desktop_views()
        .first()
        .map(|&(_defview, list)| unsafe { IsWindowVisible(list).as_bool() })
}

fn apply_explorer(want_hide: bool) {
    for (defview, list) in find_desktop_views() {
        let currently_visible = unsafe { IsWindowVisible(list).as_bool() };
        if currently_visible == want_hide {
            unsafe {
                let _ = SendMessageW(defview, WM_COMMAND, Some(WPARAM(TOGGLE_ICONS_CMD)), Some(LPARAM(0)));
            }
            let after_cmd_visible = unsafe { IsWindowVisible(list).as_bool() };
            if after_cmd_visible == want_hide {
                unsafe {
                    let _ = ShowWindow(list, if want_hide { SW_HIDE } else { SW_SHOWNA });
                    let _ = InvalidateRect(Some(defview), None, true);
                }
            }
        }
    }
    if let Err(err) = write_number(ADV_KEY, HIDE_ICONS, u32::from(want_hide)) {
        log::debug(&format!("desktop_hide: registry write failed: {err}"));
    }
}

/// Finds `(SHELLDLL_DefView, SysListView32)` across `Progman` and `WorkerW` topologies.
fn find_desktop_views() -> Vec<(HWND, HWND)> {
    let mut views = Vec::new();
    let mut push_from = |parent: HWND| {
        let Ok(defview) = (unsafe { FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), None) }) else {
            return;
        };
        let Ok(list) = (unsafe { FindWindowExW(Some(defview), None, w!("SysListView32"), None) }) else {
            return;
        };
        if !views.iter().any(|&(d, _)| d == defview) {
            views.push((defview, list));
        }
    };

    if let Ok(progman) = unsafe { FindWindowExW(None, None, w!("Progman"), None) } {
        push_from(progman);
        let mut child_after = None;
        while let Ok(worker) = unsafe { FindWindowExW(Some(progman), child_after, w!("WorkerW"), None) } {
            push_from(worker);
            child_after = Some(worker);
        }
    }

    let mut after = None;
    while let Ok(worker) = unsafe { FindWindowExW(None, after, w!("WorkerW"), None) } {
        push_from(worker);
        after = Some(worker);
    }
    views
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_marker_round_trips_and_handles_corrupt_text() {
        for v in [false, true] {
            let txt = DesktopMarker { hide_was: v }.to_text();
            assert_eq!(DesktopMarker::parse(&txt), Some(DesktopMarker { hide_was: v }));
        }
        assert_eq!(marker_from_file(None), None);
        assert_eq!(marker_from_file(Some("corrupt")), Some(DesktopMarker { hide_was: false }));
        assert_eq!(marker_from_file(Some("1")), Some(DesktopMarker { hide_was: true }));
        assert_eq!(marker_from_file(Some("hide_was=1\n")), Some(DesktopMarker { hide_was: true }));
    }
}
