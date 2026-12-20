//! Pure layout of one dock: Start and the app icons, a divider, then the
//! status items in the chosen order and the Show desktop strip.
//!
//! A dock lays out along its length: left to right on a bottom or top
//! dock, top to bottom on a left or right one. Below, "along" sizes are
//! measured that way; every cell spans the dock's full thickness, and
//! positions are relative to the dock's own corner.

mod capsules;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_status;

pub use capsules::LayoutMetrics;

use crate::config::{DEFAULT_STATUS_ORDER, StatusItem};
use crate::layout::RectF;

/// Space before the first cell and after the last.
pub const DOCK_PAD: f32 = 6.0;
pub const BUTTON_W: f32 = 36.0;
/// The slot holding the thin line between the apps and the rest.
pub const DIVIDER: f32 = 13.0;
pub const CHEVRON_W: f32 = 26.0;
pub const TRAY_W: f32 = 30.0;
/// Battery icon and percentage, side by side (stacked on a vertical dock).
pub const BATTERY_LEN: f32 = 62.0;
pub const BATTERY_LEN_V: f32 = 40.0;
/// Time over date (the short two-line clock on a vertical dock).
pub const CLOCK_LEN: f32 = 74.0;
pub const CLOCK_LEN_V: f32 = 40.0;
/// The keyboard language: three letters over two (one line down a side).
pub const LANG_LEN: f32 = 48.0;
pub const LANG_LEN_V: f32 = 36.0;
/// The network's speed beside its icon (under it down a side), when it
/// always shows.
pub const SPEED_LEN: f32 = 46.0;
pub const SPEED_LEN_V: f32 = 34.0;
/// The speed on its own, with the network icon turned off.
pub const SPEED_ALONE_LEN: f32 = 52.0;
/// The strip that shows the desktop, at the very end.
pub const DESKTOP_W: f32 = 22.0;

/// Where everything on one dock goes (DIPs, from the dock's corner).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DockParts {
    /// The dock's length.
    pub len: f32,
    pub start: RectF,
    /// None when it's switched off.
    pub search: Option<RectF>,
    pub apps: Option<RectF>,
    pub workspaces: Option<RectF>,
    pub tasks: Vec<RectF>,
    /// Shown when not every app fits; lists the rest.
    pub more: Option<RectF>,
    pub divider: RectF,
    /// The "^" button for tray icons kept off the dock.
    pub chevron: Option<RectF>,
    pub tray: Vec<RectF>,
    /// None on a PC without a microphone, or when it's switched off.
    pub mic: Option<RectF>,
    /// Only with more than one keyboard language.
    pub lang: Option<RectF>,
    /// The network: its speed on a click.
    pub net: Option<RectF>,
    /// The speaker: its level, the volume on a click (#37).
    pub sound: Option<RectF>,
    /// Quick settings, on a PC without a battery.
    pub quick: Option<RectF>,
    /// None on a PC without a battery.
    pub battery: Option<RectF>,
    /// Only when it's switched on (the notch shows the time too).
    pub clock: Option<RectF>,
    /// The "Show desktop" strip, when it's switched on.
    pub desktop: Option<RectF>,
}

/// What a dock holds besides Start.
#[derive(Clone, Copy, Debug)]
pub struct Contents {
    /// Start's button switched off: it takes no room (#40).
    pub no_start: bool,
    pub search: bool,
    pub apps: bool,
    pub workspaces: bool,
    pub tasks: usize,
    pub tray: usize,
    pub chevron: bool,
    pub mic: bool,
    pub lang: bool,
    /// The network's icon.
    pub net: bool,
    /// The network's speed always shows: beside its icon, or alone.
    pub net_speed: bool,
    pub sound: bool,
    pub quick: bool,
    pub battery: bool,
    pub clock: bool,
    pub desktop: bool,
    pub status_order: [StatusItem; 8],
}

impl Contents {
    pub(super) const EMPTY: Self = Self {
        no_start: false,
        search: false,
        apps: false,
        workspaces: false,
        tasks: 0,
        tray: 0,
        chevron: false,
        mic: false,
        lang: false,
        net: false,
        net_speed: false,
        sound: false,
        quick: false,
        battery: false,
        clock: false,
        desktop: false,
        status_order: DEFAULT_STATUS_ORDER,
    };
}

impl Default for Contents {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Lays out a dock `thick` DIPs thick that may be at most `max_len` long,
/// with Start's and the apps' buttons `button` long.
pub fn layout_dock(thick: f32, max_len: f32, vertical: bool, contents: Contents, button: f32) -> DockParts {
    layout_dock_with(thick, max_len, vertical, contents, LayoutMetrics { button, ..LayoutMetrics::DEFAULT })
}

/// Lays out a dock using explicit [`LayoutMetrics`] from the active style preset.
pub fn layout_dock_with(thick: f32, max_len: f32, vertical: bool, contents: Contents, metrics: LayoutMetrics) -> DockParts {
    let button = metrics.button;
    let pad = metrics.pad;
    let Contents { no_start, search, apps, workspaces, tasks, tray, chevron, mic, lang, net, net_speed, sound, quick, battery, clock, desktop, status_order } = contents;
    let cell = |at: f32, size: f32| {
        if vertical { RectF { x: 0.0, y: at, w: thick, h: size } } else { RectF { x: at, y: 0.0, w: size, h: thick } }
    };
    let (battery_len, clock_len) = if vertical { (BATTERY_LEN_V, CLOCK_LEN_V) } else { (BATTERY_LEN, CLOCK_LEN) };
    let battery_len = if battery { battery_len } else { 0.0 };
    let clock_len = if clock { clock_len } else { 0.0 };
    let has_status = tray > 0 || chevron || mic || lang || net || sound || quick || battery;
    let status_gap = if has_status && clock { metrics.status_gap } else { 0.0 };
    // With nothing after it, there is nothing to divide.
    let divider_len = if has_status || clock || desktop { DIVIDER } else { 0.0 };
    let desktop_len = if desktop { DESKTOP_W } else { 0.0 };
    let mic_len = if mic { TRAY_W } else { 0.0 };
    let net_len = match (net, net_speed, vertical) {
        (_, false, _) => TRAY_W,
        (true, true, false) => TRAY_W + SPEED_LEN,
        (true, true, true) => TRAY_W + SPEED_LEN_V,
        (false, true, false) => SPEED_ALONE_LEN,
        (false, true, true) => SPEED_LEN_V,
    };
    let net = net || net_speed;
    let icons_len = if net { net_len } else { 0.0 } + TRAY_W * (usize::from(sound) + usize::from(quick)) as f32;
    let lang_len = match (lang, vertical) {
        (false, _) => 0.0,
        (true, false) => LANG_LEN,
        (true, true) => LANG_LEN_V,
    };
    let tail = divider_len + status_gap + if chevron { CHEVRON_W } else { 0.0 } + TRAY_W * tray as f32 + mic_len + lang_len + icons_len + battery_len + clock_len + desktop_len;
    let search_len = if search { button } else { 0.0 };
    let apps_len = if apps { button } else { 0.0 };
    let ws_len = if workspaces { button } else { 0.0 };
    let start_len = if no_start { 0.0 } else { button };
    let fixed = pad + start_len + search_len + apps_len + ws_len + tail + pad;

    // When the apps don't fit, keep a slot for "more".
    let (shown, more) = if fixed + button * tasks as f32 <= max_len {
        (tasks, false)
    } else {
        ((((max_len - fixed - button) / button).floor().max(0.0) as usize).min(tasks), true)
    };

    let mut at = pad;
    let mut take = |size: f32| {
        let r = cell(at, size);
        at += size;
        r
    };
    let start = take(start_len);
    let search = search.then(|| take(search_len));
    let apps = apps.then(|| take(apps_len));
    let workspaces = workspaces.then(|| take(ws_len));
    let task_cells = (0..shown).map(|_| take(button)).collect();
    let more = more.then(|| take(button));
    let divider = take(divider_len);
    let mut parts = DockParts { start, search, apps, workspaces, tasks: task_cells, more, divider, ..DockParts::default() };
    let mut took_status = false;
    for item in status_order {
        match item {
            StatusItem::Tray => {
                if chevron {
                    parts.chevron = Some(take(CHEVRON_W));
                    took_status = true;
                }
                if tray > 0 {
                    parts.tray = (0..tray).map(|_| take(TRAY_W)).collect();
                    took_status = true;
                }
            }
            StatusItem::Mic if mic => { parts.mic = Some(take(mic_len)); took_status = true; }
            StatusItem::Language if lang => { parts.lang = Some(take(lang_len)); took_status = true; }
            StatusItem::Network if net => { parts.net = Some(take(net_len)); took_status = true; }
            StatusItem::Sound if sound => { parts.sound = Some(take(TRAY_W)); took_status = true; }
            StatusItem::Quick if quick => { parts.quick = Some(take(TRAY_W)); took_status = true; }
            StatusItem::Battery if battery => { parts.battery = Some(take(battery_len)); took_status = true; }
            StatusItem::Clock if clock => {
                if status_gap > 0.0 && took_status {
                    let _ = take(status_gap);
                }
                parts.clock = Some(take(clock_len));
                if status_gap > 0.0 && !took_status {
                    let _ = take(status_gap);
                }
            }
            _ => {}
        }
    }
    parts.desktop = desktop.then(|| take(desktop_len));
    parts.len = at + pad;
    parts
}

/// The same dock stretched to `span` (DIP): Start and the apps
/// centred on it, and from the divider on at its far end, as Windows'
/// taskbar has them. Apps that can't be centred stop before the divider.
/// Down a side dock with `top`, Start and the apps stay at the top instead,
/// and new apps are added below the last one, so no gap opens above them.
pub fn stretch(parts: &DockParts, span: f32, vertical: bool, top: bool) -> DockParts {
    let room = span - parts.len;
    if room <= 0.0 {
        return parts.clone();
    }
    let along = |r: &RectF| if vertical { (r.y, r.h) } else { (r.x, r.w) };
    let last = parts.more.or(parts.tasks.last().copied()).or(parts.workspaces).or(parts.apps).or(parts.search).unwrap_or(parts.start);
    let (from, _) = along(&parts.start);
    let (at, len) = along(&last);
    let head = if vertical && top { 0.0 } else { ((span - from - (at + len)) / 2.0).clamp(0.0, room) };
    let shift = |by: f32| move |r: RectF| if vertical { RectF { y: r.y + by, ..r } } else { RectF { x: r.x + by, ..r } };
    let (h, t) = (shift(head), shift(room));
    DockParts {
        len: span, start: h(parts.start), search: parts.search.map(h), apps: parts.apps.map(h), workspaces: parts.workspaces.map(h),
        tasks: parts.tasks.iter().copied().map(h).collect(), more: parts.more.map(h), divider: t(parts.divider),
        chevron: parts.chevron.map(t), tray: parts.tray.iter().copied().map(t).collect(), mic: parts.mic.map(t),
        lang: parts.lang.map(t), net: parts.net.map(t), sound: parts.sound.map(t), quick: parts.quick.map(t),
        battery: parts.battery.map(t), clock: parts.clock.map(t), desktop: parts.desktop.map(t),
    }
}

impl DockParts {
    /// Moves every cell by `(dx, dy)` into outer window coordinates.
    pub fn moved(&self, dx: f32, dy: f32) -> DockParts {
        let m = |r: RectF| RectF { x: r.x + dx, y: r.y + dy, ..r };
        DockParts {
            len: self.len, start: m(self.start), search: self.search.map(m), apps: self.apps.map(m), workspaces: self.workspaces.map(m),
            tasks: self.tasks.iter().copied().map(m).collect(), more: self.more.map(m), divider: m(self.divider),
            chevron: self.chevron.map(m), tray: self.tray.iter().copied().map(m).collect(), mic: self.mic.map(m),
            lang: self.lang.map(m), net: self.net.map(m), sound: self.sound.map(m), quick: self.quick.map(m),
            battery: self.battery.map(m), clock: self.clock.map(m), desktop: self.desktop.map(m),
        }
    }
}
