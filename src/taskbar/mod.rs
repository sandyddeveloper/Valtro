//! Our own taskbar, replacing Windows' (see CLAUDE.md, "The dock").
//!
//! A thread-local `Host` on the UI thread owns the bars. `App` calls in
//! with `sync`/`on_event`/`on_foreground`/`on_displays_changed`/`shutdown`;
//! every taskbar window procedure calls `route`.
//!
//! Re-entrancy: Win32 calls the host makes (moving or destroying a window,
//! app-bar messages) can send messages straight back into a bar's window
//! procedure. While the host is busy those go to `DefWindowProc`, and work
//! that must not be lost (a sync, the clock tick) is queued and run once
//! the outer call returns.

pub mod appbar;
pub mod badges;
pub mod bar;
mod buttons;
pub mod clock;
mod desktops;
mod drag;
pub mod drop;
mod drop_launch;
pub mod explorer;
pub mod flyout;
pub mod geometry;
mod handle;
pub mod hide;
mod host;
pub mod icons;
mod input;
pub mod jumplist;
pub mod lang;
pub mod layout;
pub mod lens;
#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
mod net;
pub mod numkeys;
pub mod peek;
mod peekbar;
pub mod pins;
mod quick;
mod relaunch;
mod runtime;
pub mod snap;
mod snap_flyout;
mod space;
mod state;
mod sync_env;
pub mod tasks;
mod tip;
pub mod tray;
mod traybar;
pub(crate) mod tuck;
pub mod watchdog;
mod windows_events;
pub mod winwatch;
pub mod workarea;

use windows::Win32::Foundation::LPARAM;

use crate::config::{Config, TaskbarCfg};
use crate::events::EventSender;
use crate::notifications::store::NotifItem;
use crate::render::device::RenderDevice;

use host::Host;
pub(in crate::taskbar) use runtime::{BUSY, enter, pace, paused, run};
pub use runtime::{enabled, on_displays_changed, on_event, on_foreground, route, set_paused, shutdown, sync};

/// Between the dock's strip and Windows' Search moved clear of it.
pub(super) const SEARCH_GAP_DIP: f32 = 8.0;
/// Redraws the clock at the top of each minute (on the first bar).
pub(super) const TIMER_CLOCK: usize = 1;
/// Drops flyouts once their closing fade is over.
pub(super) const TIMER_FADE: usize = 2;
/// After Explorer came back: hides its taskbar again as it finishes starting.
pub(super) const TIMER_EXPLORER: usize = 5;
/// The next frame of the icons growing or shrinking.
pub(super) const TIMER_LENS: usize = 7;
/// A second look at the windows; see `look_again`.
pub(super) const TIMER_LOOK: usize = 8;
/// A work area change the guard held back, tried again (issue #9).
pub(super) const TIMER_SPACE: usize = 9;
/// Looks for tray icons of an ended app (peekbar has 6 and 10).
pub(super) const TIMER_DEAD: usize = 11;
/// A look at the keyboard language after switching it from the dock.
pub(super) const TIMER_LANG: usize = 12;
/// The network button's speed, read again each second while it shows.
pub(super) const TIMER_NET: usize = 14;
/// A look at the keyboard language each second: Win+Space changes it
/// without a reliable word from Windows (#37).
pub(super) const TIMER_LANG_WATCH: usize = 15;
pub(super) const LANG_WATCH_MS: u32 = 300;
pub(super) const NET_MS: u32 = 1000;
/// Each second, the network's speed that always shows.
pub(super) const TIMER_NET_LIVE: usize = 16;
/// On the "^" flyout: looks whether an icon's menu is still open.
pub(super) const TIMER_TRAY_MENU: usize = 17;
/// Repeating 30fps timer for the taskbar snowfall animation.
pub(super) const TIMER_SNOW: usize = 18;
pub(super) const SNOW_MS: u32 = 33;
pub(super) const LANG_MS: u32 = 300;
pub(super) const DEAD_MS: u32 = 1000;
pub(super) mod apps_modal;
pub mod desktop_hide;

/// How many looks: a big app can take a few seconds to end.
pub(super) const DEAD_LOOKS: u32 = 4;
pub(super) const LOOK_MS: u32 = 500;
pub(super) const EXPLORER_MS: u32 = 500;
pub(super) const EXPLORER_LOOKS: u32 = 20;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const WM_MOUSEHOVER: u32 = 0x02A1;

/// How the taskbar runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    /// Replaces Windows' taskbar (hides it, reserves screen space).
    Real,
    /// Drawn over Windows' taskbar for a look; changes nothing in Windows.
    Preview,
}

/// `preview` wins over `enabled`, so a look never hides Windows' bar.
/// Whether the dock will take Windows' taskbar's place: then a taskbar left
/// hidden by the last run stays hidden for it, instead of blinking back first.
pub fn takes_over(t: &TaskbarCfg) -> bool {
    mode_of(t) == Some(Mode::Real)
}

pub(super) fn mode_of(t: &TaskbarCfg) -> Option<Mode> {
    if t.preview {
        Some(Mode::Preview)
    } else if t.enabled {
        Some(Mode::Real)
    } else {
        None
    }
}

/// Whether a config change needs the bars re-created (rather than redrawn).
pub(super) fn same_bars(a: &TaskbarCfg, b: &TaskbarCfg) -> bool {
    a.monitors == b.monitors
        && a.style == b.style
        && a.shape == b.shape
        && a.edge == b.edge
        && a.vertical_align == b.vertical_align
        && a.height_dip() == b.height_dip()
        && a.gap_dip() == b.gap_dip()
        && a.icon_scale() == b.icon_scale()
}

/// Work queued while the host was busy.
pub(super) enum Deferred {
    Sync(Box<Config>, RenderDevice, EventSender),
    Foreground,
    Displays,
    Shutdown,
    Clock,
    Snow,
    /// A dock's resize animation ended (its raw HWND).
    AnimDone(isize),
    /// Windows reported a battery or power source change.
    Battery,
    /// The microphone was muted or unmuted, or is another one now.
    Mic,
    /// The volume changed (level, muted), or the speaker may be another one.
    Sound(Option<(f32, bool)>),
    /// Windows' own taskbar pins changed.
    Pins,
    /// The network connection changed.
    Net,
    /// A shell hook message (code, lParam).
    Shell(usize, isize),
    /// A window was cloaked or uncloaked.
    Window(isize),
    PeekClick(isize, u32, isize),
    /// A flyout asked to close (its raw HWND).
    Close(isize),
    /// An app added, changed or removed a tray icon.
    Tray,
    /// Explorer made a taskbar (it restarted), or changed the work area.
    Explorer,
    /// Every notification Windows holds.
    Notifications(Vec<NotifItem>),
    /// Win and a digit (the app, and whether for a new window).
    Number(usize, bool),
    /// Re-evaluates dock timers when pause state changes.
    RefreshTimers,
}

/// Client point from a mouse message's lParam (signed 16-bit halves).
pub(super) fn point(lp: LPARAM) -> (i32, i32) {
    (i32::from(lp.0 as u16 as i16), i32::from((lp.0 >> 16) as u16 as i16))
}
