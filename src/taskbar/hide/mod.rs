//! Tucking the dock away: into its edge while a maximised window (or one
//! snapped under it) has the screen, and altogether for a fullscreen app.
//! Pushing the pointer against the edge brings a tucked dock back; it goes
//! again once the pointer has left it.
//!
//! Window events drive it. The only timer runs while a dock is out over a
//! window, to notice the pointer leaving.

#[cfg(test)]
mod tests;

use crate::config::BarHide;
use crate::layout::RectI;
use crate::monitors::{is_desktop, is_fullscreen};

use super::geometry::Side;

/// What has a dock's screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cover {
    /// Nothing that minds the dock.
    #[default]
    Clear,
    /// A window wants the dock's space.
    Window,
    /// A fullscreen app or game.
    Fullscreen,
}

/// Where the dock is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    #[default]
    Out,
    /// Inside its edge, listening for the pointer there.
    Tucked,
    /// Not on screen at all.
    Gone,
}

/// A window on the dock's screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub rect: RectI,
    pub maximised: bool,
    /// Snapped to a side or corner.
    pub snapped: bool,
    /// Has a resizable border or a title bar, even one it draws itself.
    pub framed: bool,
    pub class: String,
}

/// What covers a screen showing `windows` (front one first) whose dock
/// lies on `dock`; `game` when Windows says a Direct3D game holds the
/// screen exclusively.
pub fn cover_of(windows: &[Seen], screen: RectI, dock: RectI, mode: BarHide, game: bool) -> Cover {
    // A maximised window only wants room, even one that is exactly the
    // screen (apps drawing their own title bar are, over a tucked dock);
    // one with no frame at all that is exactly the screen is a borderless
    // game, and so is any that covers it while Windows says a game has it.
    let fills = |w: &Seen| is_fullscreen(w.rect, screen, &w.class) && (!w.maximised || (!w.framed && w.rect == screen) || game);
    // What is behind the desktop can't be seen.
    let windows = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    if windows.first().is_some_and(fills) {
        return Cover::Fullscreen;
    }
    let touches = |r: RectI| r.left < dock.right && r.right > dock.left && r.top < dock.bottom && r.bottom > dock.top;
    let wants_room = |w: &Seen| w.maximised || fills(w) || (w.snapped && touches(w.rect));
    match mode {
        BarHide::Always => Cover::Window,
        BarHide::Apps if !windows.is_empty() => Cover::Window,
        BarHide::Maximized if windows.iter().any(wants_room) => Cover::Window,
        BarHide::Apps | BarHide::Maximized | BarHide::Off => Cover::Clear,
    }
}

/// Whether any non-minimised application window is visible in front of the desktop.
pub fn has_apps(windows: &[Seen]) -> bool {
    !windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default().is_empty()
}

/// How many looks in a row must find the pointer away before the dock goes.
const AWAY_LOOKS: u32 = 2;

/// One dock's hiding.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Hiding {
    cover: Cover,
    /// Brought out over the window by the pointer.
    called: bool,
    away: u32,
    /// Start or Search is open: the dock is out with it, as Windows' own
    /// taskbar is, even over a game.
    panel: bool,
    /// Opened explicitly via the right-side taskbar handle; stays out until closed.
    pinned: bool,
}

impl Hiding {
    pub fn place(&self) -> Place {
        if self.panel {
            return Place::Out;
        }
        match self.cover {
            Cover::Clear => Place::Out,
            Cover::Window if self.called || self.pinned => Place::Out,
            Cover::Window => Place::Tucked,
            Cover::Fullscreen => Place::Gone,
        }
    }

    /// Whether the dock is out over a window, and so must notice the
    /// pointer leaving.
    pub fn watching(&self) -> bool {
        self.cover == Cover::Window && self.called && !self.panel && !self.pinned
    }

    /// Opened or closed explicitly via the right-side vertical taskbar handle.
    pub fn set_pinned(self, open: bool) -> Hiding {
        Hiding { pinned: open, away: 0, ..self }
    }

    /// The windows changed. A dock in use (`busy`: the pointer is on it, or
    /// a menu of it is open) isn't pulled away from under the pointer.
    pub fn set_cover(self, cover: Cover, busy: bool) -> Hiding {
        if cover == self.cover {
            return self;
        }
        Hiding { cover, called: cover == Cover::Window && busy, away: 0, ..self }
    }

    /// Start or Search opened or closed. Closing it with the pointer on the
    /// dock (`busy`) leaves the dock out over a window until the pointer goes.
    pub fn set_panel(self, open: bool, busy: bool) -> Hiding {
        if open == self.panel {
            return self;
        }
        let called = if open { self.called } else { self.cover == Cover::Window && busy };
        Hiding { panel: open, called, away: 0, ..self }
    }

    /// The pointer pushed against the edge.
    pub fn call(self) -> Hiding {
        Hiding { called: self.cover == Cover::Window, away: 0, ..self }
    }

    /// A look at the pointer while the dock is out over a window.
    pub fn look(self, busy: bool) -> Hiding {
        let away = if busy { 0 } else { self.away + 1 };
        Hiding { away, called: self.called && away < AWAY_LOOKS, ..self }
    }
}

/// Once open, keep the dock out across the entire gap to its calling
/// edge. Use actual screen pixels, including rounding at fractional DPI.
/// This strip is only for pointer checks, never a window or a click target.
pub fn keep_open_strip(dock: RectI, screen: RectI, minimum: i32, side: Side) -> RectI {
    let gap = match side {
        Side::Bottom => screen.bottom - dock.bottom,
        Side::Top => dock.top - screen.top,
        Side::Left => dock.left - screen.left,
        Side::Right => screen.right - dock.right,
    };
    strip_rect(dock, screen, minimum.max(gap), side)
}

/// The strip of a tucked dock's window (physical px): `t` thick, against the
/// screen's edge. At the bottom it is the whole edge, as with Windows' own
/// taskbar; at the others it is only as long as the dock, as windows have
/// their close button and tabs in the corners there.
pub fn strip_rect(dock: RectI, screen: RectI, t: i32, side: Side) -> RectI {
    match side {
        Side::Left => RectI { left: screen.left, right: screen.left + t, ..dock },
        Side::Right => RectI { left: screen.right - t, right: screen.right, ..dock },
        Side::Top => RectI { top: screen.top, bottom: screen.top + t, ..dock },
        Side::Bottom => RectI { top: screen.bottom - t, ..screen },
    }
}
