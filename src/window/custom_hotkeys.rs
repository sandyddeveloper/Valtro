//! Dynamic user-defined global keyboard shortcuts (`data/shortcuts.json`)
//! registered via Win32 `RegisterHotKey` with live conflict detection.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};

use super::hotkeys::Hotkey;
use crate::kept;

pub const CUSTOM_HOTKEY_BASE_ID: usize = 100;

/// Actions users can bind to any custom global shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutAction {
    MusicPlayPause,
    MusicNext,
    MusicPrev,
    MusicStop,
    OpenNotes,
    OpenTodo,
    OpenCalendar,
    OpenClipboard,
    OpenControls,
    OpenVitals,
    ToggleMic,
    ToggleFocus,
    ToggleIsland,
    ToggleWheel,
    OpenSearch,
    Screenshot,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 16] = [
        Self::MusicPlayPause,
        Self::MusicNext,
        Self::MusicPrev,
        Self::MusicStop,
        Self::OpenNotes,
        Self::OpenTodo,
        Self::OpenCalendar,
        Self::OpenClipboard,
        Self::OpenControls,
        Self::OpenVitals,
        Self::ToggleMic,
        Self::ToggleFocus,
        Self::ToggleIsland,
        Self::ToggleWheel,
        Self::OpenSearch,
        Self::Screenshot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MusicPlayPause => k!("Music: Play / Pause"),
            Self::MusicNext => k!("Music: Next track"),
            Self::MusicPrev => k!("Music: Previous track"),
            Self::MusicStop => k!("Music: Stop"),
            Self::OpenNotes => k!("Open Notes"),
            Self::OpenTodo => k!("Open Todo"),
            Self::OpenCalendar => k!("Open Calendar"),
            Self::OpenClipboard => k!("Open Clipboard"),
            Self::OpenControls => k!("Open Controls"),
            Self::OpenVitals => k!("Open System Vitals"),
            Self::ToggleMic => k!("Mute / Unmute mic"),
            Self::ToggleFocus => k!("Start / Pause Focus"),
            Self::ToggleIsland => k!("Toggle Island"),
            Self::ToggleWheel => k!("Toggle Widget Wheel"),
            Self::OpenSearch => k!("Open Search"),
            Self::Screenshot => k!("Take Screenshot"),
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// One persisted user-created global shortcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserShortcut {
    pub id: u32,
    pub action: ShortcutAction,
    pub keys: String,
    pub enabled: bool,
}

impl Default for UserShortcut {
    fn default() -> Self {
        Self { id: 1, action: ShortcutAction::MusicPlayPause, keys: String::new(), enabled: true }
    }
}

fn path() -> PathBuf {
    crate::config::data_dir().join("shortcuts.json")
}

pub fn load() -> Vec<UserShortcut> {
    kept::load(&path())
}

pub fn save(items: &[UserShortcut]) {
    let _ = kept::save(&path(), &items.to_vec());
}

pub fn add_shortcut(items: &mut Vec<UserShortcut>, action: ShortcutAction, keys: String) -> u32 {
    let next_id = items.iter().map(|s| s.id).max().unwrap_or(0).saturating_add(1);
    items.push(UserShortcut { id: next_id, action, keys, enabled: true });
    next_id
}

/// Tracks active Win32 dynamic hotkey registrations (`CUSTOM_HOTKEY_BASE_ID + idx`).
#[derive(Default)]
pub struct CustomHotkeys {
    active: Vec<(i32, ShortcutAction, String)>,
    last_items: Vec<UserShortcut>,
    pub conflicts: Vec<u32>,
}

impl CustomHotkeys {
    pub fn unregister_all(&mut self, hwnd: HWND) {
        for (win_id, _, _) in self.active.drain(..) {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), win_id);
            }
        }
        self.last_items.clear();
        self.conflicts.clear();
    }

    /// Re-syncs Windows hotkey registrations to match `items`; returns conflicting shortcut IDs.
    pub fn sync(&mut self, hwnd: HWND, items: &[UserShortcut]) -> &[u32] {
        if self.last_items == items {
            return &self.conflicts;
        }
        self.unregister_all(hwnd);
        self.last_items = items.to_vec();
        for (idx, item) in items.iter().enumerate() {
            if !item.enabled {
                continue;
            }
            let Some(hk) = Hotkey::parse(&item.keys) else { continue };
            let Some((mods, vk)) = hk.raw() else { continue };
            let win_id = (CUSTOM_HOTKEY_BASE_ID + idx) as i32;
            let ok = unsafe {
                RegisterHotKey(Some(hwnd), win_id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, u32::from(vk)).is_ok()
            };
            if ok {
                self.active.push((win_id, item.action, item.keys.clone()));
            } else {
                self.conflicts.push(item.id);
            }
        }
        &self.conflicts
    }

    pub fn action_for(&self, id: usize) -> Option<ShortcutAction> {
        let win_id = i32::try_from(id).ok()?;
        self.active.iter().find(|(k, _, _)| *k == win_id).map(|(_, a, _)| *a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, VK_RIGHT};

    #[test]
    fn from_vk_and_parse_round_trip_arrows_and_letters() {
        let hk = Hotkey::from_vk(MOD_CONTROL.0 | MOD_ALT.0, VK_RIGHT.0).unwrap();
        assert_eq!(hk.to_string(), "Ctrl+Alt+Right");
        assert_eq!(Hotkey::parse(&hk.to_string()), Some(hk));
    }

    #[test]
    fn add_and_serialize_user_shortcuts_cleanly() {
        let mut list = Vec::new();
        let id1 = add_shortcut(&mut list, ShortcutAction::MusicStop, "Ctrl+Alt+S".into());
        let id2 = add_shortcut(&mut list, ShortcutAction::OpenNotes, "Alt+N".into());
        assert_eq!((id1, id2), (1, 2));
        let json = serde_json::to_string(&list).unwrap();
        let back: Vec<UserShortcut> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, list);
    }

    #[test]
    fn action_cycle_wraps_cleanly() {
        let first = ShortcutAction::ALL[0];
        let last = *ShortcutAction::ALL.last().unwrap();
        assert_eq!(last.next(), first);
        assert_eq!(first.prev(), last);
    }
}
