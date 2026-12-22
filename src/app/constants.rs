//! Shared timing, layout, and Win32 message constants for `App`.

/// How strong the highlight under the pointer is (alpha of the text colour).
pub const HOVER_ALPHA: u8 = 0x1C;

pub const TIMER_COLLAPSE: usize = 1;
pub const TIMER_POLL: usize = 2;
pub const TIMER_POPUP: usize = 3;
/// Twice a second while the open panel shows something that moves (seek bar, lyrics).
pub const TIMER_TICK: usize = 4;
/// Waits after a clipboard change before reading it, so the copying app
/// can finish writing (reading at once makes its write fail).
pub const TIMER_CLIP: usize = 5;
pub const CLIP_SETTLE_MS: u32 = 150;
/// Windows' volume popup can come a little after ours.
pub const OSD_AWAY_MS: u64 = 2500;
/// The idle island's clock moves on.
pub const TIMER_IDLE: usize = 6;
/// Now and then, with "Change every day" on: is there a new wallpaper?
pub const TIMER_DAILY: usize = 7;
/// The file preview follows the selection.
pub const TIMER_PREVIEW: usize = 8;
/// The island closes before a screenshot asked for in it.
pub const TIMER_SHOT: usize = 9;
pub const SHOT_WAIT_MS: u32 = 450;
pub const GLYPH_UPDATE: char = '\u{E896}';
pub const GLYPH_BELL_OFF: char = '\u{E7ED}';
/// Asks again for keys another program had.
pub const TIMER_KEYS: usize = 10;
/// Windows have settled after another one came to the front.
pub const TIMER_SETTLE: usize = 11;
pub const SETTLE_MS: u32 = 400;
/// A browser can finish going fullscreen late: look again a few times after
/// each window event, then rest.
pub const TIMER_RECHECK: usize = 12;
pub const RECHECK_MS: u32 = 500;
pub const RECHECK_LOOKS: u32 = 6;
/// A second look at the work area: Windows can finish moving it a little later.
pub const TIMER_AREA: usize = 13;
/// Windows has changed its colours: a look at the accent once they have settled.
pub const TIMER_ACCENT: usize = 15;
pub const ACCENT_WAIT_MS: u32 = 300;
/// One-shot timer for the next synced lyric line on the closed island.
pub const TIMER_LYRIC: usize = 16;
/// Repeating 30fps timer for the island snowfall animation.
pub const TIMER_SNOW: usize = 17;
pub const SNOW_MS: u32 = 33;
pub const TIMER_EYECARE: usize = 18;
pub const TIMER_SUITE: usize = 19;
pub const TIMER_MEETING: usize = 20;

/// The pointer moving over a scrolling tab wakes its bar this often at most (ms).
pub const BAR_WAKE_MS: u64 = 500;
pub const AREA_AGAIN_MS: u32 = 400;
/// Room between a bar along the top and the island below it (DIP): more
/// than a dock grows under the pointer.
pub const BAR_CLEAR_DIP: f32 = 6.0;
/// How far below such a bar the closed island catches the pointer (DIP).
pub const BAR_CATCH_DIP: f32 = 30.0;
pub const DAILY_MS: u32 = 30 * 60_000;
/// The idle island while a timer runs.
pub const COUNTDOWN_MS: u32 = 1000;
/// The idle island's text (DIP), and the gap between time and day.
pub const IDLE_TEXT: f32 = 12.5;
pub const IDLE_GAP: f32 = 8.0;
/// Room kept at each end of the closed clock.
pub const IDLE_PAD: f32 = 8.0;
/// The clock gets this much smaller at most before the day is left out.
pub const IDLE_MIN_SCALE: f32 = 0.82;
/// Pointer travel (DIP) with the button down that turns a click into a drag.
pub const DRAG_START_DIP: f32 = 6.0;

/// Live activity on the closed island: art at the left, bars at the right (DIP).
pub const LIVE_ART: f32 = 22.0;
pub const LIVE_BARS_W: f32 = 19.5;
pub const LIVE_BARS_H: f32 = 14.0;
pub const LIVE_PAD: f32 = 7.0;

pub const WM_INPUT: u32 = 0x00FF;
pub const WM_POWERBROADCAST: u32 = 0x0218;
/// Cursor poll while the island is visible: hover dwell and monitor follow.
pub const POLL_MS: u32 = 100;
/// From Win32_UI_Controls; defined here to avoid pulling in that whole feature.
pub const WM_MOUSELEAVE: u32 = 0x02A3;
/// One wheel notch: a finger's swipe turns the tabs by this much.
pub const WHEEL_NOTCH: i32 = 120;
/// Content fades: out fast when closing, in once the shape has mostly grown.
pub const FADE_OUT_MS: i64 = 90;
pub const FADE_IN_MS: i64 = 160;
pub const FADE_IN_DELAY_MS: i64 = 90;

/// How long the notch, opened from elsewhere, waits for the pointer.
pub const DOCK_HOLD_MS: u64 = 5_000;

/// The unread count on the closed island (#73): small, in the accent colour.
pub const STRIP_BADGE_H: f32 = 13.0;
pub const STRIP_BADGE_TEXT: f32 = 8.5;
/// Dark text on the accent, as on the island's accent buttons.
pub const STRIP_BADGE_INK: crate::config::Rgba = crate::config::Rgba(0x10, 0x10, 0x12, 0xFF);
