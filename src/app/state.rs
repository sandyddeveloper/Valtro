//! Encapsulated sub-state controllers owned by `App`.

use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Power::HPOWERNOTIFY;

use crate::controls::privacy::PrivacyWatch;
use crate::events::EventSender;
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::popups::sources::{AudioWatch, BluetoothWatch, ChargeAlertWatch, WifiWatch};
use crate::popups::volume_keys::VolumeKeys;
use crate::ui::glide::{Frames, Glide};
use crate::ui::hit::Action;
use crate::ui::hover::Hover;
use crate::ui::scroll::ScrollInfo;
use crate::ui::tabs::{TabSlide, TabWheel};
use crate::ui::touch::TouchDrag;
use crate::window::custom_hotkeys::CustomHotkeys;
use crate::window::hotkeys::{Hotkeys, Refused};

/// Owns smooth-scroll physics and scrollbar chrome state for the open tab.
#[derive(Default)]
pub(super) struct ScrollController {
    pub glide: Glide,
    pub frames: Option<Frames>,
    pub last_frame: Option<Instant>,
    pub glide_drawn: f32,
    pub info: Option<ScrollInfo>,
    pub bar_drag: Option<f32>,
    pub bar_shown: Option<RectF>,
    pub bar_woke: u64,
}

impl ScrollController {
    pub fn start_glide(&mut self, hwnd: HWND, msg: u32) {
        if self.frames.is_none() {
            self.glide_drawn = self.glide.pos();
            self.last_frame = Some(Instant::now());
            self.frames = Some(Frames::start(hwnd.0 as isize, msg));
        }
    }

    pub fn stop_glide(&mut self) {
        self.frames = None;
        self.last_frame = None;
    }

    pub fn reset_on_tab_change(&mut self) {
        self.glide = Glide::default();
        self.stop_glide();
    }

    pub fn reset_on_collapse(&mut self) {
        self.bar_drag = None;
        self.glide = Glide::default();
        self.stop_glide();
    }
}

/// Owns pointer, drag, swipe, hover, and IME composition state for the open island.
#[derive(Default)]
pub(super) struct PointerController {
    pub tracking_leave: bool,
    pub hover: Hover,
    pub dragging: Option<(RectF, Action)>,
    pub tab_drag: Option<(PanelId, f32, bool)>,
    pub press: Option<(f32, f32, Action)>,
    pub tab_wheel: TabWheel,
    pub tab_slide: TabSlide,
    pub touch: Option<TouchDrag>,
    pub pressed_in: bool,
    pub half_char: Option<u16>,
    pub ime_typed: String,
}

impl PointerController {
    pub fn reset_on_collapse(&mut self) {
        self.dragging = None;
        self.press = None;
        self.pressed_in = false;
        self.touch = None;
    }
}

/// Owns system-event watchers (audio, Bluetooth, Wi-Fi, brightness, hotkeys).
#[derive(Default)]
pub(super) struct SourceWatchers {
    pub audio: Option<AudioWatch>,
    pub privacy: Option<PrivacyWatch>,
    pub bluetooth: Option<BluetoothWatch>,
    pub wifi: Option<WifiWatch>,
    pub charge_alert: ChargeAlertWatch,
    pub volume_keys: Option<VolumeKeys>,
    pub brightness: Option<HPOWERNOTIFY>,
    pub brightness_primed: bool,
    pub caps_registered: bool,
    pub hotkeys: Hotkeys,
    pub custom_hotkeys: CustomHotkeys,
    pub refused: Refused,
    /// Active `(section, cleaned keyword, quality)` daily wallpaper watcher key.
    pub daily_from: Option<(crate::wallpaper::sources::Section, String, crate::config::WallpaperQuality)>,
}

impl SourceWatchers {
    pub fn rebind_audio(&mut self) {
        if let Some(a) = &mut self.audio {
            a.rebind();
        }
    }

    pub fn unregister_brightness_on_drop(&mut self) {
        if let Some(h) = self.brightness.take() {
            crate::popups::sources::unregister_brightness(h);
        }
    }

    pub fn stop_caps_lock(&mut self) {
        if self.caps_registered {
            crate::popups::sources::unregister_caps_lock();
            self.caps_registered = false;
        }
    }

    pub fn ensure_audio(&mut self, want: bool, tx: &EventSender) {
        if want {
            if self.audio.is_none() {
                self.audio = AudioWatch::new(tx.clone())
                    .inspect_err(|e| crate::log::debug(&format!("audio watch failed: {e}")))
                    .ok();
            }
        } else {
            self.audio = None;
        }
    }

    pub fn ensure_privacy(&mut self, want: bool, tx: &EventSender) {
        if want {
            if self.privacy.is_none() {
                self.privacy = Some(PrivacyWatch::start(tx.clone()));
            }
        } else {
            self.privacy = None;
        }
    }
}
