//! The Settings window: a normal app window with Windows 11 acrylic glass,
//! a sidebar of pages with coloured icons, and rows of switches, choices
//! and sliders grouped into glass cards. Every change is
//! written straight into config.toml, which the island already watches, so
//! it applies live.

mod actions;
mod cards;
mod dock_styles;
mod draw;
mod host;
mod rows;
mod shortcuts;
#[cfg(test)]
mod tests;
mod wheel_order;
mod win;

use std::time::Instant;

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, SpriteVisual};
use windows::Win32::Foundation::HWND;
use windows::core::{PCWSTR, w};

pub use draw::aurora;
pub use host::{glass, open, raise, refresh, reread};
pub(super) use host::{read_config, shell_open};

use super::apps::AppsHit;
use super::calendars::CalHit;
use super::model::Page;
use super::sounds::SoundHit;
use super::widgets::Pointer;
use crate::config::{Config, Rgba};
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::ui::painter::TextCache;

pub(super) const CLASS: PCWSTR = w!("ValtroSettings");
pub(super) const START_W: f32 = 940.0;
pub(super) const START_H: f32 = 680.0;
pub(super) const MIN_W: f32 = 780.0;
pub(super) const MIN_H: f32 = 520.0;
pub(super) const SIDEBAR_W: f32 = 236.0;
pub(super) const PAD: f32 = 32.0;
/// Where the page's title and the line under it sit.
pub(super) const TITLE_Y: f32 = 26.0;
pub(super) const SUBTITLE_Y: f32 = 64.0;
/// Where the page's cards start to show (they scroll under the title).
pub(super) const TOP: f32 = 104.0;
/// Pages get no wider than this, however wide the window.
pub(super) const CONTENT_MAX_W: f32 = 1400.0;
/// Between two cards.
pub(super) const CARD_GAP: f32 = 18.0;
/// Room left under the last card when scrolled to the end.
pub(super) const BOTTOM_ROOM: f32 = 28.0;
pub(super) const WHEEL_STEP: f32 = 60.0;
/// The sidebar's pages: where the first is, how far apart, how tall.
pub(super) const NAV_TOP: f32 = 98.0;
pub(super) const NAV_STEP: f32 = 29.0;
pub(super) const NAV_H: f32 = 27.0;
/// From the window's side to a sidebar line.
pub(super) const NAV_X: f32 = 8.0;
/// A sidebar line's icon, and the accent bar of the chosen one.
pub(super) const NAV_ICON: f32 = 16.0;
pub(super) const NAV_BAR_W: f32 = 3.0;
pub(super) const NAV_BAR_H: f32 = 16.0;
/// The Support link's gap from the sidebar's foot, and its heart's colour.
pub(super) const SUPPORT_FOOT: f32 = 16.0;
pub(super) const SUPPORT_PINK: Rgba = Rgba(0xE0, 0x4F, 0x8A, 0xFF);
/// The island preview at the top of Appearance.
pub(super) const PREVIEW_H: f32 = 122.0;
/// Windows' message when the pointer leaves the window.
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
/// Set in a mouse message's wparam while the left button is down.
pub(super) const MK_LBUTTON: usize = 0x0001;

/// Looks again while a calendar link is being checked.
pub(super) const TIMER_CHECK: usize = 1;
/// Looks again while the apps on this PC are being read.
pub(super) const TIMER_APPS: usize = 2;
pub(super) const CHECK_MS: u32 = 250;
/// Redraws a switch while it slides.
pub(super) const TIMER_SLIDE: usize = 3;
pub(super) const SLIDE_FRAME_MS: u32 = 15;
/// Refreshes the Test / Stop preview button while an alert preview plays.
pub(super) const TIMER_SOUND: usize = 4;

/// The window's colour where Windows shows no Mica (transparency off).
pub(super) const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);

#[derive(Clone, Debug)]
pub(super) enum Hit {
    Nav(usize),
    Toggle(&'static str, &'static str, bool),
    Choice(&'static str, &'static str, &'static str),
    Language(&'static str),
    Slider(usize, RectF),
    Panel(&'static str, bool),
    DockStyle(&'static str),
    Theme(String),
    Unmute(String),
    /// Keep the clipboard copies of this app again.
    Unskip(String),
    OpenData,
    OpenConfig,
    BluetoothAudio,
    OpenPhoneDownloads,
    WheelToggle(String),
    WheelMove(String, i32),
    ShortcutDraftStep(i32),
    ShortcutAdd,
    ShortcutRecord(u32),
    ShortcutCycle(u32),
    ShortcutToggle(u32),
    ShortcutDelete(u32),
    ShortcutSearchFocus,
    ShortcutSearchClear,
    OpenSetupGuide,
    FocusSearch,
    ClearSearch,
    Project,
    Support,
    WhatsNew,
    CheckUpdate,
    InstallUpdate,
    Cal(CalHit),
    Apps(AppsHit),
    Sound(SoundHit),
}

pub(super) struct Win {
    pub(super) hwnd: HWND,
    pub(super) dev: RenderDevice,
    pub(super) _target: DesktopWindowTarget,
    pub(super) content: SpriteVisual,
    pub(super) surface: CompositionDrawingSurface,
    pub(super) text: TextCache,
    pub(super) view: View,
    pub(super) hits: Vec<(RectF, Hit)>,
    /// A finger down: where, its last height, and whether it has dragged.
    pub(super) finger: Option<((f32, f32), f32, bool)>,
    /// Windows will say when the mouse leaves.
    pub(super) tracking: bool,
    pub(super) scale: f32,
}

/// What the window shows, and everything needed to draw it.
pub(super) struct View {
    pub(super) pages: Vec<Page>,
    pub(super) page: usize,
    pub(super) cfg: Config,
    pub(super) scroll: f32,
    pub(super) search: String,
    pub(super) search_focused: bool,
    pub(super) recording_shortcut: Option<u32>,
    pub(super) draft_action: crate::window::custom_hotkeys::ShortcutAction,
    pub(super) shortcut_err: Option<String>,
    pub(super) shortcut_query: String,
    pub(super) shortcut_search_focused: bool,
    /// Slider being dragged: (row index, track, value shown).
    pub(super) drag: Option<(usize, RectF, f32)>,
    /// Whose steps "Your calendars" shows.
    pub(super) provider: usize,
    /// What the last Paste link found wrong.
    pub(super) apps_said: Option<&'static str>,
    /// The mouse, for what lights up under it.
    pub(super) ptr: Pointer,
    /// The client area in DIPs.
    pub(super) size: (f32, f32),
    /// The switch flipped last: its table, key, the side it went to, and when.
    pub(super) flip: Option<(&'static str, &'static str, bool, Instant)>,
}
