//! System tray icon lifecycle and themed Win32 context menu.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, MF_SEPARATOR, MF_STRING,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, w};

use crate::events::WM_APP_TRAY;
use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayCommand {
    OpenSettings,
    TogglePause,
    Restart,
    Quit,
    ShowWindowsTaskbar,
    ToggleSidebar,
    Update,
    StopAlarm,
}

const ID_SETTINGS: u32 = 1;
const ID_PAUSE: u32 = 2;
const ID_RESTART: u32 = 3;
const ID_QUIT: u32 = 4;
const ID_SHOW_TASKBAR: u32 = 5;
const ID_UPDATE: u32 = 6;
const ID_STOP_ALARM: u32 = 7;
const ID_SIDEBAR: u32 = 8;
const SEPARATOR: u32 = 0;

pub fn menu_items(paused: bool, taskbar: bool, update: bool, alarm: bool) -> Vec<(u32, &'static str)> {
    let mut items = if alarm { vec![(ID_STOP_ALARM, tr("Turn off alarm")), (SEPARATOR, "")] } else { Vec::new() };
    if update {
        items.extend([(ID_UPDATE, tr("Install update")), (SEPARATOR, "")]);
    }
    items.extend([
        (ID_SETTINGS, tr("Settings")),
        (ID_SIDEBAR, tr("Toggle sidebar")),
        (ID_PAUSE, if paused { tr("Show notch") } else { tr("Pause notch") }),
    ]);
    if taskbar {
        items.push((ID_SHOW_TASKBAR, tr("Show Windows taskbar")));
    }
    items.extend([(SEPARATOR, ""), (ID_RESTART, tr("Restart")), (ID_QUIT, tr("Quit"))]);
    items
}

/// Manages Valtro's Windows notification area icon and menu.
pub struct Tray {
    hwnd: HWND,
    shown: bool,
}

impl Tray {
    pub fn add(hwnd: HWND, show: bool) -> Tray {
        let mut tray = Tray { hwnd, shown: false };
        tray.set_visible(show);
        tray
    }

    pub fn set_visible(&mut self, show: bool) {
        if show == self.shown {
            return;
        }
        self.shown = show;
        if show { self.add_icon() } else { self.remove_icon() }
    }

    pub fn readd(&self) {
        if self.shown {
            self.add_icon();
        }
    }

    fn add_icon(&self) {
        unsafe {
            let mut nid = self.data();
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            if let Ok(inst) = GetModuleHandleW(None) {
                nid.hIcon = LoadIconW(Some(inst.into()), PCWSTR(1 as _)).unwrap_or_default();
            }
            let tip: Vec<u16> = "Valtro".encode_utf16().collect();
            nid.szTip[..tip.len()].copy_from_slice(&tip);
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn remove_icon(&self) {
        unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &self.data()); }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }
    }

    pub fn show_menu(&self, paused: bool, taskbar: bool, update: bool, alarm: bool, dark: bool) -> Option<TrayCommand> {
        theme_menus(dark);
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (id, label) in menu_items(paused, taskbar, update, alarm) {
                if id == SEPARATOR {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                } else {
                    let _ = AppendMenuW(menu, MF_STRING, id as usize, &HSTRING::from(label));
                }
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, None, self.hwnd, None);
            let _ = DestroyMenu(menu);
            match cmd.0 as u32 {
                ID_SETTINGS => Some(TrayCommand::OpenSettings),
                ID_SIDEBAR => Some(TrayCommand::ToggleSidebar),
                ID_PAUSE => Some(TrayCommand::TogglePause),
                ID_RESTART => Some(TrayCommand::Restart),
                ID_QUIT => Some(TrayCommand::Quit),
                ID_SHOW_TASKBAR => Some(TrayCommand::ShowWindowsTaskbar),
                ID_UPDATE => Some(TrayCommand::Update),
                ID_STOP_ALARM => Some(TrayCommand::StopAlarm),
                _ => None,
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove_icon();
    }
}

pub fn wants_dark_menu(theme: &crate::config::Theme) -> bool {
    let crate::config::Rgba(r, g, b, _) = theme.text;
    0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32 > 128.0
}

fn theme_menus(dark: bool) {
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    unsafe {
        let Ok(ux) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let (Some(set), Some(flush)) = (GetProcAddress(ux, PCSTR(135 as *const u8)), GetProcAddress(ux, PCSTR(136 as *const u8))) else { return };
        let set: SetPreferredAppMode = std::mem::transmute(set);
        let flush: FlushMenuThemes = std::mem::transmute(flush);
        set(if dark { 2 } else { 3 });
        flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_dark_when_the_theme_has_light_words() {
        use crate::config::{Rgba, Theme};
        assert!(wants_dark_menu(&Theme::default()));
        let light = Theme { text: Rgba(0x10, 0x10, 0x12, 0xFF), ..Theme::default() };
        assert!(!wants_dark_menu(&light));
    }

    #[test]
    fn app_menu_offers_show_windows_taskbar_only_with_the_bar_on() {
        assert!(menu_items(false, true, false, false).iter().any(|(_, s)| *s == "Show Windows taskbar"));
        assert!(!menu_items(false, false, false, false).iter().any(|(_, s)| *s == "Show Windows taskbar"));
        assert!(menu_items(true, false, false, false).iter().any(|(_, s)| *s == "Show notch"));
        let has = |update| menu_items(false, false, update, false).iter().any(|(_, s)| *s == "Install update");
        assert!(has(true) && !has(false));
        assert!(menu_items(false, false, false, true).iter().any(|(_, s)| *s == "Turn off alarm"));
    }
}
