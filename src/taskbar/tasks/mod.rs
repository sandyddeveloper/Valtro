//! Which windows get a taskbar button, and how they group (pure).
//!
//! The rules are Alt+Tab's (and Windows' own taskbar's): a visible window
//! that is not cloaked (another virtual desktop, a suspended app) and is
//! either flagged as an app window or is an unowned, activatable,
//! non-tool window. Windows group by app: their AppUserModelID, else
//! their program; a window that matches a pin joins that pin's group.

mod list;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_matching;

pub use list::TaskList;

use std::time::Duration;

/// How long an app keeps its place on the dock after its last window goes:
/// a window hidden for a moment comes back where it was.
pub const KEEP_PLACE: Duration = Duration::from_secs(5);

/// Classes that never get a button: Windows' shell and our own windows.
pub const IGNORED_CLASSES: [&str; 10] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    // Start, Search and Windows' other panels (Store apps' windows are
    // ApplicationFrameWindow).
    "Windows.UI.Core.CoreWindow",
    "PixelPerchBar",
    "PixelPerchFlyout",
    "PixelPerchTip",
    "PixelPerchPeek",
    "PixelPerchOverlay",
];

/// What the taskbar rules need to know about a window.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WinFacts {
    pub visible: bool,
    pub cloaked: bool,
    pub owned: bool,
    pub tool: bool,
    pub app_window: bool,
    pub no_activate: bool,
    /// The window asked to be left off taskbars (`ITaskList_Deleted`).
    pub deleted: bool,
    pub class: String,
}

pub fn counts_as_task(f: &WinFacts) -> bool {
    f.visible
        && !f.cloaked
        && !f.deleted
        && !IGNORED_CLASSES.contains(&f.class.as_str())
        && (f.app_window || (!f.owned && !f.tool && !f.no_activate))
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskWindow {
    pub hwnd: isize,
    pub title: String,
    pub aumid: Option<String>,
    /// Full path of its program; empty when unknown.
    pub exe: String,
}

/// What identifies a pinned app's windows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PinKeys {
    pub aumid: Option<String>,
    pub exe: Option<String>,
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}

/// The pin a window goes under: the one with its own app id, else the first
/// of its program.
pub(super) fn pin_of(w: &TaskWindow, pins: &[PinKeys]) -> Option<usize> {
    let by_id = |p: &PinKeys| matches!((p.aumid.as_deref(), w.aumid.as_deref()), (Some(a), Some(b)) if same(a, b));
    pins.iter().position(by_id).or_else(|| pins.iter().position(|p| matches_pin(w, p)))
}

pub fn matches_pin(w: &TaskWindow, p: &PinKeys) -> bool {
    let named = |id: &Option<String>| id.clone().filter(|s| !s.is_empty());
    match (named(&p.aumid), named(&w.aumid)) {
        // Both name an app: as on Windows, that alone decides. A browser's
        // profiles each name their own, so each has its own button (#173).
        (Some(pin), Some(win)) => same(&pin, &win),
        // A browser's installed web app runs from the browser's program but
        // is an app of its own (#54): only its id joins it to a pin.
        (None, Some(win)) if is_web_app(&win) => false,
        _ => p.exe.as_deref().is_some_and(|e| same_program(e, &w.exe)),
    }
}

/// A website installed as an app from Chrome, Edge or another Chromium
/// browser: its id is the browser's with `_crx_` and the app's own id.
pub fn is_web_app(aumid: &str) -> bool {
    aumid.contains("_crx_")
}

/// `<root>\app-<version>\<name>`, lowercased: an app that updates itself
/// into version folders, with its updater in `<root>` (Discord, Slack...).
/// Some name the folders after their program: `Zalo-<version>\Zalo.exe`.
/// Its windows name no app id of their own, so the program is all there is.
fn versioned(exe: &str) -> Option<(String, String)> {
    let lower = exe.to_lowercase();
    let mut parts = lower.rsplitn(3, '\\');
    let (name, dir, root) = (parts.next()?, parts.next()?, parts.next()?);
    let own = || dir.strip_prefix(name.strip_suffix(".exe")?)?.strip_prefix('-');
    let version = dir.strip_prefix("app-").or_else(own)?;
    (version.starts_with(|c: char| c.is_ascii_digit()) && !root.is_empty()).then(|| (root.to_string(), name.to_string()))
}

/// Whether `win` draws the windows of `pin`: `steamwebhelper.exe`, somewhere
/// in the folder of `steam.exe` (#143). The whole name counts: the games
/// in that folder are apps of their own.
fn is_web_helper(pin: &str, win: &str) -> bool {
    let (pin, win) = (pin.to_lowercase(), win.to_lowercase());
    let Some((root, name)) = pin.rsplit_once('\\').and_then(|(root, file)| Some((root, file.strip_suffix(".exe")?))) else { return false };
    let inside = win.strip_prefix(root).is_some_and(|rest| rest.starts_with('\\'));
    inside && win.rsplit('\\').next().and_then(|f| f.strip_suffix("webhelper.exe")).is_some_and(|f| f == name)
}

/// Whether a pin's program `pin` is the window's program `win`: the same
/// file, or the one that draws its windows, or the same self-updating app in
/// another version folder, or what its shortcuts start beside those folders:
/// its updater, or a launcher with the program's own name.
pub(super) fn same_program(pin: &str, win: &str) -> bool {
    if same(pin, win) || is_web_helper(pin, win) {
        return true;
    }
    let Some((root, name)) = versioned(win) else { return false };
    match versioned(pin) {
        Some((r, n)) => r == root && n == name,
        None => pin.to_lowercase().rsplit_once('\\').is_some_and(|(r, file)| (file == "update.exe" || file == name) && r == root),
    }
}

/// The group an unpinned window joins.
pub fn window_key(w: &TaskWindow) -> String {
    match (w.aumid.as_deref(), w.exe.as_str()) {
        (Some(id), _) if !id.is_empty() => id.to_lowercase(),
        (_, exe) if !exe.is_empty() => exe.to_lowercase(),
        _ => format!("hwnd:{}", w.hwnd),
    }
}

pub(super) fn pin_key(i: usize, p: &PinKeys) -> String {
    match (p.aumid.as_deref(), p.exe.as_deref()) {
        (Some(id), _) if !id.is_empty() => id.to_lowercase(),
        (_, Some(exe)) if !exe.is_empty() => exe.to_lowercase(),
        _ => format!("pin:{i}"),
    }
}

/// One button on the dock: a pinned app, or an app with open windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    /// Its index in the pins.
    pub pin: Option<usize>,
    /// Its windows, in the order they arrived.
    pub windows: Vec<isize>,
    /// One of its windows asks for attention.
    pub flashing: bool,
}

/// `groups` as the dock of one screen shows them: only windows `here`, and
/// only apps pinned or with such a window.
pub fn on_screen(groups: &[Group], here: impl Fn(isize) -> bool) -> Vec<Group> {
    groups
        .iter()
        .map(|g| Group { windows: g.windows.iter().copied().filter(|w| here(*w)).collect(), ..g.clone() })
        .filter(|g| g.pin.is_some() || !g.windows.is_empty())
        .collect()
}

/// What Win and a digit does with an app already running: the next of its
/// windows after the one in front, or minimises its only one.
pub fn number_action(g: &Group, active: Option<isize>) -> TaskClick {
    let front = active.and_then(|a| g.windows.iter().position(|w| *w == a));
    match (front, g.windows.len()) {
        (_, 0) => TaskClick::Launch,
        (Some(_), 1) => TaskClick::Minimize(g.windows[0]),
        (Some(i), n) => TaskClick::Activate(g.windows[(i + 1) % n]),
        (None, _) => TaskClick::Activate(g.windows[0]),
    }
}

/// What a left click on an app's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskClick {
    /// No windows: open the app.
    Launch,
    Activate(isize),
    /// Its only window is in front: minimise it.
    Minimize(isize),
    /// Several windows: let the user pick one.
    Choose,
}

/// `minimised` asks Windows: a window can still be marked active after it
/// minimised itself (a fullscreen game losing focus does), and must then come
/// back rather than be minimised again.
pub fn click_action(g: &Group, active: Option<isize>, minimised: impl Fn(isize) -> bool) -> TaskClick {
    match g.windows.as_slice() {
        [] => TaskClick::Launch,
        [only] if Some(*only) == active && !minimised(*only) => TaskClick::Minimize(*only),
        [only] => TaskClick::Activate(*only),
        _ => TaskClick::Choose,
    }
}

/// What a shell hook message means for the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    Created(isize),
    Destroyed(isize),
    /// The new foreground window; `None` when it is not a task window.
    Activated(Option<isize>),
    /// Its title or icon changed.
    Redraw(isize),
    Flash(isize),
    /// The keyboard language changed.
    Language,
}

/// Maps a shell hook code (`HSHELL_*`) and its lParam.
pub fn shell_event(code: usize, lparam: isize) -> Option<ShellEvent> {
    const CREATED: usize = 1;
    const DESTROYED: usize = 2;
    const ACTIVATED: usize = 4;
    const REDRAW: usize = 6;
    const LANGUAGE: usize = 8;
    const HIGH_BIT: usize = 0x8000;
    match code {
        CREATED => Some(ShellEvent::Created(lparam)),
        DESTROYED => Some(ShellEvent::Destroyed(lparam)),
        ACTIVATED | 0x8004 => Some(ShellEvent::Activated((lparam != 0).then_some(lparam))),
        REDRAW => Some(ShellEvent::Redraw(lparam)),
        LANGUAGE => Some(ShellEvent::Language),
        c if c == REDRAW | HIGH_BIT => Some(ShellEvent::Flash(lparam)),
        _ => None,
    }
}
