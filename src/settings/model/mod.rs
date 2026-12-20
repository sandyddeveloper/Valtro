//! What the Settings window shows: pages of rows, each bound to one config
//! key. Pure data plus the small maths the window needs.

mod pages_island;
mod pages_panels;
mod pages_taskbar;

#[cfg(test)]
mod tests;

use std::ops::Range;

use crate::config::{Backdrop, Config, Rgba, with_panel};
use crate::i18n::Lang;

pub enum Control {
    Toggle { table: &'static str, key: &'static str, get: fn(&Config) -> bool },
    Choice { table: &'static str, key: &'static str, options: &'static [(&'static str, &'static str)], get: fn(&Config) -> &'static str },
    Slider { table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32 },
    /// One tab on or off (the top-level `panels` list).
    Panel(&'static str),
    /// Visual style preset cards for the bottom glass dock.
    DockStyles,
    /// Quick Bluetooth audio, received folder, and pairing bridge buttons.
    PhoneBridge,
    /// Theme cards with colour swatches (top-level `theme`).
    Themes,
    /// Apps whose copies the clipboard skips, as chips; × keeps them again.
    Skipped,
    /// Muted apps as chips; × unmutes.
    Muted,
    /// Data folder path and buttons.
    DataFolder,
    /// The version, whether there is a newer one, and a button.
    Updates,
    /// Calendars followed by their link, and how to add one.
    Calendars,
    /// The AI tab's assistants, each shown or hidden; the user's own with × (#27).
    AiAssistants,
    /// Assistants found on this PC, and Paste link.
    AiAdd,
    /// The music player the island follows.
    Player,
    /// Timer or reminder tone & custom audio picker.
    Sound(super::sounds::SoundTarget),
    /// The languages as chips (`general.language`).
    Language,
}

pub struct Row {
    pub label: &'static str,
    pub desc: &'static str,
    pub control: Control,
    /// Starts a new card, apart from the rows above.
    pub apart: bool,
}

impl Row {
    /// The same row, at the top of a card of its own.
    pub(super) fn apart(self) -> Row {
        Row { apart: true, ..self }
    }
}

impl Control {
    /// A switch: pressing anywhere on its row flips it.
    pub fn flips(&self) -> bool {
        matches!(self, Control::Toggle { .. } | Control::Panel(_))
    }

    /// Shows more than one line of things, so it has a card to itself.
    pub fn is_block(&self) -> bool {
        matches!(
            self,
            Control::DockStyles
                | Control::PhoneBridge
                | Control::Themes
                | Control::Muted
                | Control::Skipped
                | Control::DataFolder
                | Control::Updates
                | Control::Calendars
                | Control::Language
                | Control::AiAssistants
                | Control::AiAdd
                | Control::Player
                | Control::Sound(_)
        )
    }
}

pub struct Page {
    pub title: &'static str,
    pub glyph: char,
    /// One line under the page's title.
    pub subtitle: &'static str,
    /// Behind the page's icon in the sidebar.
    pub colour: Rgba,
    pub rows: Vec<Row>,
}

pub(super) fn row(label: &'static str, desc: &'static str, control: Control) -> Row {
    Row { label, desc, control, apart: false }
}

pub(super) fn toggle(table: &'static str, key: &'static str, get: fn(&Config) -> bool) -> Control {
    Control::Toggle { table, key, get }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn slider(table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32) -> Control {
    Control::Slider { table, key, min, max, step, unit, get }
}

/// Builds the 4 seasonal/weather controls shared by the Island and Taskbar pages.
pub(super) fn ambient_rows(
    table: &'static str,
    desc: &'static str,
    get_snow: fn(&Config) -> bool,
    get_eff: fn(&Config) -> &'static str,
    get_wind: fn(&Config) -> f32,
    get_dens: fn(&Config) -> f32,
) -> [Row; 4] {
    [
        row(k!("Snowfall"), desc, toggle(table, "snow", get_snow)),
        row(
            k!("Weather effect"),
            k!("Snow, blizzard, rain, frost, embers, blossoms, or live weather sync"),
            Control::Choice {
                table,
                key: "effect",
                options: &[
                    ("snowfall", k!("Snowfall")),
                    ("blizzard", k!("Blizzard")),
                    ("rain", k!("Rain")),
                    ("frost_only", k!("Frost")),
                    ("embers", k!("Embers")),
                    ("blossoms", k!("Blossoms")),
                    ("auto", k!("Weather")),
                ],
                get: get_eff,
            },
        ),
        row(k!("Effect wind"), k!("Horizontal drift velocity for falling particles"), slider(table, "snow_wind", -1.0, 1.0, 0.2, "", get_wind)),
        row(k!("Effect density"), k!("Particle amount and outer snow ridge thickness"), slider(table, "snow_density", 0.4, 2.0, 0.2, "×", get_dens)),
    ]
}

/// Which rows share a card: a block control has one to itself, the tabs
/// switched on and off share one, and a row marked apart starts a new one.
pub fn cards(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let joins = i > 0 && {
            let prev = &rows[i - 1];
            let tab = |c: &Control| matches!(c, Control::Panel(_));
            !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
        };
        match out.last_mut() {
            Some(card) if joins => card.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// All settings pages shown in the Settings sidebar, in display order.
pub fn pages() -> Vec<Page> {
    let mut all = pages_island::island_pages();
    all.push(pages_taskbar::taskbar_page());
    all.extend(pages_panels::panel_pages());
    all
}

/// The `panels` list after switching `name` on or off; switched-on tabs go
/// back to their usual place relative to the others.
pub fn toggle_panel(current: &[String], name: &str, on: bool) -> Vec<String> {
    if on { with_panel(current, name) } else { current.iter().filter(|p| p.as_str() != name).cloned().collect() }
}

/// The slider value under `frac` (0..=1 along the track), snapped to `step`.
pub fn slider_value(frac: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + frac.clamp(0.0, 1.0) * (max - min);
    ((v - min) / step).round() * step + min
}

/// A slider value as TOML: whole numbers without a decimal point where the
/// config field is an integer.
pub fn slider_toml(v: f32, step: f32) -> String {
    if step >= 1.0 && v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

/// The choices of `general.language`: its value and what the chip says,
/// following Windows first. Each language's name is in its own words.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once((crate::i18n::SYSTEM, k!("Same as Windows"))).chain(Lang::ALL.into_iter().map(|l| (l.code(), l.native_name()))).collect()
}

/// Which of `languages` is chosen: an unknown value follows Windows.
pub fn chosen_language(value: &str) -> &'static str {
    Lang::from_code(value).map_or(crate::i18n::SYSTEM, Lang::code)
}

/// Is this theme a glass (see-through) one, for its preview card.
pub fn is_glass(b: Backdrop) -> bool {
    b == Backdrop::Glass
}
