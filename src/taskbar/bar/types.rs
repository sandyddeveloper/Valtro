//! Shared scene data types, hit variants, and visual constants for `Bar`.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::config::{Rgba, StartLogo};
use crate::layout::RectF;
use crate::taskbar::geometry::Side;

/// The dock's corner radius (DIP).
pub(super) const DOCK_RADIUS: f32 = 14.0;
/// A notch dock's curved shoulders where it meets the screen edge (DIP).
pub(super) const SHOULDER: f32 = 10.0;
/// How much of a tucked dock's window stays on the screen's edge (px).
pub(super) const STRIP_PX: i32 = 2;

/// `dip` moved to the nearest whole number of pixels at `scale`: two glass
/// pieces that meet there share no half-covered row (a dark seam).
pub(super) fn whole_px_dip(dip: f32, scale: f32) -> f32 {
    (dip * scale).round() / scale
}

/// The magnifier on the search button (DIP).
pub(super) const SEARCH_ICON: f32 = 19.0;
/// The Windows logo on the Start button (DIP).
pub(super) const LOGO: f32 = 16.0;
pub(super) const LOGO_GAP: f32 = 1.5;
/// The square behind an icon (DIP): its size, the least room left on each
/// side across the dock, and the least gap to the next one.
pub(super) const HIGHLIGHT: f32 = 28.0;
pub(super) const HIGHLIGHT_EDGE: f32 = 4.0;
pub(super) const HIGHLIGHT_APART: f32 = 4.0;
pub(super) const HIGHLIGHT_RADIUS: f32 = 7.0;
/// The battery's and clock's highlight: this far inside their cell (DIP).
pub(super) const WIDE_INSET: f32 = 3.0;
pub(super) const HOVER_ALPHA: u8 = 0x1A;
/// The glass's lit rim, on the side facing the middle of the screen.
pub(super) const RIM: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x1A);
pub(super) const LINE_H: f32 = 16.0;
pub(super) const TEXT_SIZE: f32 = 12.0;
/// The network's speed, always showing: two short lines.
pub(super) const SPEED_TEXT: f32 = 11.0;
/// The widest the speed gets, "↓ 99.9M", at SPEED_TEXT.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) const SPEED_TEXT_MAX: f32 = 40.0;
/// Between the network icon and its speed.
pub(super) const SPEED_GAP: f32 = 5.0;
pub(super) const BATTERY_ICON: f32 = 16.0;
/// Between the battery's icon and its percentage.
pub(super) const BATTERY_GAP: f32 = 3.0;
/// App icons (DIP).
pub const ICON: f32 = 20.0;
/// Space between a larger icon and the edge of its highlight, together.
pub(super) const ICON_ROOM: f32 = 6.0;
/// A tray icon (Windows' small icon size) and the "^" arrow.
pub const TRAY_ICON: f32 = 16.0;
pub(super) const CHEVRON: f32 = 12.0;
/// The running pill (DIP): thickness, and its length for a running app and
/// for the one in front.
pub(super) const PILL_THICK: f32 = 3.0;
pub(super) const PILL_RUNNING: f32 = 6.0;
pub(super) const PILL_ACTIVE: f32 = 16.0;
/// Behind the app in front, and behind one asking for attention.
pub(super) const ACTIVE_ALPHA: u8 = 0x1E;
pub(super) const FLASH_ALPHA: u8 = 0x60;
/// An unread badge (DIP): its height, its text, and how far it hangs over
/// the icon's corner.
pub(super) const BADGE_H: f32 = 13.0;
pub(super) const BADGE_TEXT: f32 = 9.0;
pub(super) const BADGE_OVER: f32 = 5.0;
pub(super) const BADGE_COLOR: Rgba = Rgba(0xE5, 0x39, 0x4B, 0xFF);
/// An icon grown less than this is drawn as it is.
pub(super) const ZOOM_MIN: f32 = 1.02;
/// Segoe Fluent Icons: "more" and a plain app, for one without an icon.
pub(super) const GLYPH_MIC: char = '\u{E720}';
pub(super) const GLYPH_MIC_OFF: char = '\u{EC54}';
pub(super) const MIC_ICON: f32 = 15.0;
pub(super) const GLYPH_WIFI: char = '\u{E701}';
pub(super) const GLYPH_WIFI_1: char = '\u{E871}';
pub(super) const GLYPH_WIFI_2: char = '\u{E872}';
pub(super) const GLYPH_WIFI_3: char = '\u{E873}';
pub(super) const GLYPH_WIRED: char = '\u{E839}';
/// The speaker with no, one, two and three waves.
pub(super) const GLYPH_SOUND: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
pub(super) const GLYPH_SOUND_MUTED: char = '\u{E74F}';
/// Quick settings: sliders.
pub(super) const GLYPH_QUICK: char = '\u{E9E9}';
pub(super) const MUTED: Rgba = Rgba(0xFF, 0x6B, 0x6B, 0xFF);
pub(super) const GLYPH_MORE: char = '\u{E712}';
pub(super) const GLYPH_SEARCH: char = '\u{E721}';
pub(super) const GLYPH_APP: char = '\u{ECAA}';

/// Destination overlay shown while dragging files onto a non-app region of the dock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockDropHint {
    Shelf,
    Phone,
}

/// What a point on the dock is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarHit {
    Start,
    Search,
    Apps,
    Workspaces,
    Task(usize),
    More,
    Tray(usize),
    Chevron,
    Mic,
    /// The keyboard language.
    Lang,
    /// The network; a click shows its speed.
    Net,
    /// The speaker; a click opens the volume, the wheel turns it.
    Sound,
    /// Quick settings, on a PC without a battery.
    Quick,
    Battery,
    Clock,
    /// The strip that shows the desktop.
    Desktop,
}

/// The microphone, as its button shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mic {
    pub muted: bool,
    /// An app is listening.
    pub in_use: bool,
}

/// The network, as its button shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Net {
    /// Wi-Fi, with its signal bars (0..=4) when Windows knows them.
    Wifi(Option<u8>),
    Wired,
    Offline,
}

/// The speaker, as its button shows it: only what its glyph can tell
/// apart, so the dock redraws when that changes and not on every step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sound {
    pub muted: bool,
    /// 0 (silent) to 3.
    pub waves: u8,
}

impl Sound {
    pub fn of(level: f32, muted: bool) -> Sound {
        let waves = match level {
            l if l < 0.01 => 0,
            l if l < 0.34 => 1,
            l if l < 0.67 => 2,
            _ => 3,
        };
        Sound { muted, waves }
    }

    pub(super) fn glyph(self) -> char {
        if self.muted { GLYPH_SOUND_MUTED } else { GLYPH_SOUND[usize::from(self.waves.min(3))] }
    }
}

/// Everything a dock shows, built by the host for each draw.
pub struct BarScene {
    /// (time, date), when the dock has a clock.
    pub clock: Option<(String, String)>,
    pub accent: Rgba,
    pub hover: Option<BarHit>,
    /// With the button for Windows' search.
    pub search: bool,
    /// Left-side Desktop Apps & Folders button.
    pub apps: bool,
    /// Left-side Workspaces & Snap Presets button: `(current_1based, total)`.
    pub workspaces: Option<(usize, usize)>,
    /// `None` on a PC without one, or when its button is off.
    pub mic: Option<Mic>,
    /// The keyboard language, with more than one to switch between.
    pub lang: Option<crate::taskbar::lang::LangLabel>,
    /// The Start button's colours.
    pub start_logo: StartLogo,
    /// With the Start button (#40).
    pub start: bool,
    /// (percent, charging); `None` on a PC without a battery.
    pub battery: Option<(u8, bool)>,
    /// `None` when its button is off.
    pub net: Option<Net>,
    /// The speed each way (bytes a second), when it always shows.
    pub net_rates: Option<(f64, f64)>,
    /// `None` without a speaker, or when its button is off.
    pub sound: Option<Sound>,
    /// The quick settings button, in the battery's place on a PC.
    pub quick: bool,
    /// Every app, pinned ones first. Those that don't fit go under "more".
    pub tasks: Vec<TaskCell>,
    /// The tray icons kept on the dock (a missing picture leaves a gap).
    pub tray: Vec<Option<ID2D1Bitmap1>>,
    /// The "^" button when icons are kept off the dock: whether its
    /// flyout is open.
    pub chevron: Option<bool>,
    /// With the "Show desktop" strip at the end.
    pub desktop: bool,
    /// Its short line; without it the strip shows only under the pointer.
    pub desktop_line: bool,
}

impl BarScene {
    /// The clock is independent of the system tray. Remove controls before
    /// layout so they leave neither empty slots nor invisible click targets.
    pub(in crate::taskbar) fn with_tray(mut self, show: bool) -> Self {
        if !show {
            self.tray.clear();
            self.chevron = None;
            self.mic = None;
            self.lang = None;
            self.battery = None;
            self.net = None;
            self.net_rates = None;
            self.sound = None;
            self.quick = false;
            self.desktop = false;
            self.desktop_line = false;
        }
        self
    }
}

/// One app's button.
pub struct TaskCell {
    pub icon: Option<ID2D1Bitmap1>,
    /// A larger one, for when it grows under the pointer.
    pub large: Option<ID2D1Bitmap1>,
    /// Unread notifications, as its badge says it.
    pub badge: Option<String>,
    pub running: bool,
    /// One of its windows is in front.
    pub active: bool,
    /// One of its windows asks for attention.
    pub flashing: bool,
}

/// A `size` square in the middle of `cell`.
pub fn centred(cell: RectF, size: f32) -> RectF {
    RectF { x: cell.x + (cell.w - size) / 2.0, y: cell.y + (cell.h - size) / 2.0, w: size, h: size }
}

/// The "^" arrow: pointing into the screen, back toward the dock while
/// its flyout is open.
pub fn chevron_glyph(side: Side, open: bool) -> char {
    const UP: char = '\u{E96D}';
    const DOWN: char = '\u{E96E}';
    const LEFT: char = '\u{E96F}';
    const RIGHT: char = '\u{E970}';
    let (into, back) = match side {
        Side::Bottom => (UP, DOWN),
        Side::Top => (DOWN, UP),
        Side::Left => (RIGHT, LEFT),
        Side::Right => (LEFT, RIGHT),
    };
    if open { back } else { into }
}

/// The gap to the screen's edge and the corners' radius (DIP). Full width,
/// the dock lies flat on the edge with square corners, like Windows' own
/// taskbar (#37).
pub(super) fn flat(full: bool, gap: f32) -> (f32, f32) {
    flat_style(full, gap, crate::config::BarStyle::Win11)
}

pub(super) fn flat_style(full: bool, gap: f32, style: crate::config::BarStyle) -> (f32, f32) {
    if full { (0.0, 0.0) } else { (gap, style.spec().radius) }
}
