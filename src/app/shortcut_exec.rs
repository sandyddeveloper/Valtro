//! Executes user-defined global `ShortcutAction` commands on `App`.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
};

use super::App;
use crate::controls::audio::Audio;
use crate::panels::PanelId;
use crate::ui::hit::Action;
use crate::widgets::panel::WidgetAction;
use crate::window::custom_hotkeys::ShortcutAction;

fn send_media_vk(vk: VIRTUAL_KEY) {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, ..Default::default() } },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, dwFlags: KEYEVENTF_KEYUP, ..Default::default() },
        },
    };
    unsafe {
        let _ = SendInput(&[down, up], size_of::<INPUT>() as i32);
    }
}

impl App {
    pub(super) fn execute_shortcut(&mut self, action: ShortcutAction) {
        match action {
            ShortcutAction::MusicPlayPause => send_media_vk(VK_MEDIA_PLAY_PAUSE),
            ShortcutAction::MusicNext => send_media_vk(VK_MEDIA_NEXT_TRACK),
            ShortcutAction::MusicPrev => send_media_vk(VK_MEDIA_PREV_TRACK),
            ShortcutAction::MusicStop => send_media_vk(VK_MEDIA_STOP),
            ShortcutAction::OpenNotes => self.open_notes_modal(),
            ShortcutAction::OpenTodo => {
                let _ = self.show_tab(PanelId::Todo);
            }
            ShortcutAction::OpenCalendar => {
                let _ = self.show_tab(PanelId::Calendar);
            }
            ShortcutAction::OpenClipboard => {
                let _ = self.show_tab(PanelId::Clipboard);
            }
            ShortcutAction::OpenControls => self.open_controls(),
            ShortcutAction::OpenVitals => {
                if !self.show_tab(PanelId::Vitals) {
                    crate::sidebar::toggle();
                }
            }
            ShortcutAction::ToggleMic => {
                if let Ok(ep) = Audio::new() {
                    let muted = ep.mic_muted().unwrap_or(false);
                    let _ = ep.set_mic_mute(!muted);
                }
            }
            ShortcutAction::ToggleFocus => {
                let active_focus = self.panels.iter().any(|p| p.countdown_view().is_some_and(|cv| cv.focus && !cv.done));
                if self.show_tab(PanelId::Widgets) {
                    let act = if active_focus {
                        WidgetAction::PauseOrGoOn
                    } else {
                        WidgetAction::StartFocus(25, 5)
                    };
                    self.panel_action(&Action::Widget(act));
                }
            }
            ShortcutAction::ToggleIsland => self.toggle_island(),
            ShortcutAction::ToggleWheel => crate::sidebar::toggle(),
            ShortcutAction::OpenSearch => self.toggle_search(),
            ShortcutAction::Screenshot => self.take_shot(false),
        }
    }
}
