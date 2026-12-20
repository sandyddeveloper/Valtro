//! Weather tile state, input handling, and rendering for `WidgetsPanel`.

use windows::Win32::Foundation::HWND;

use super::panel::{BUTTON_ALPHA, WidgetAction, centered_style, draw_tile_surface, faint, text_style};
use super::sky::{self, Sky};
use super::timer::now_ms;
use super::weather::{self, DAYS, DayAhead, Report, Trouble, degrees, degrees_unit};
use crate::config::{TempUnit, Theme, WidgetsCfg};
use crate::events::EventSender;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::settings::edit::{save_key, save_keys, toml_string};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};

pub(super) const FRESH_MS: u64 = 30 * 60_000;
/// After a failure, opening the tab again tries once more.
pub(super) const RETRY_MS: u64 = 20_000;
const GLYPH_EDIT: char = '\u{E70F}';
const GLYPH_LOC: char = '\u{E81D}';

/// Whether to ask for the weather again on opening the tab.
pub(super) fn stale(asked: Option<u64>, failed: bool, now: u64) -> bool {
    let keep = if failed { RETRY_MS } else { FRESH_MS };
    asked.is_none_or(|t| now.saturating_sub(t) >= keep)
}

/// Encapsulates the weather tile's place editing, auto-location, refresh scheduling, and drawing.
pub(super) struct WeatherCard {
    /// The place from the settings, as typed.
    pub(super) place: String,
    pub(super) auto_location: bool,
    units: TempUnit,
    field: Field,
    editing: bool,
    pub(super) report: Option<Report>,
    trouble: Option<Trouble>,
    /// When the weather was last asked for, and whether an answer is due.
    asked: Option<u64>,
    waiting: bool,
}

impl Default for WeatherCard {
    fn default() -> Self {
        Self {
            place: String::new(),
            auto_location: true,
            units: TempUnit::default(),
            field: Field::default(),
            editing: false,
            report: None,
            trouble: None,
            asked: None,
            waiting: false,
        }
    }
}

impl WeatherCard {
    /// Effective weather lookup key: `""` when auto-locating, else the chosen town.
    pub(super) fn query_key(&self) -> &str {
        if self.auto_location { "" } else { self.place.as_str() }
    }

    /// Follows the settings; changing auto/manual mode or place clears any stale report.
    pub(super) fn follow(&mut self, cfg: &WidgetsCfg) {
        self.units = cfg.units;
        let next = cfg.place.trim();
        let prev_key = self.query_key().to_string();
        self.auto_location = cfg.auto_location;
        self.place = next.to_string();
        if prev_key != self.query_key() {
            self.report = None;
            self.trouble = None;
            self.asked = None;
        }
    }

    pub(super) fn ask(&mut self, tx: &EventSender) {
        let key = self.query_key().to_string();
        if (!self.auto_location && key.is_empty()) || !stale(self.asked, self.trouble.is_some(), now_ms()) {
            return;
        }
        self.asked = Some(now_ms());
        self.waiting = true;
        weather::fetch(key, tx.clone());
    }

    pub(super) fn edit(&mut self, hwnd: HWND) {
        if !self.editing {
            self.editing = true;
            self.field.text.clear();
        }
        self.field.focus(hwnd);
    }

    pub(super) fn stop_editing(&mut self) {
        self.editing = false;
        self.field.release();
    }

    pub(super) fn switch_unit(&mut self) {
        let country = self.report.as_ref().map_or("", |r| r.country.as_str());
        let to = if weather::fahrenheit(self.units, country) { TempUnit::Celsius } else { TempUnit::Fahrenheit };
        match save_key("widgets", "units", &toml_string(to.name())) {
            Ok(_) => self.units = to,
            Err(e) => log::debug(&e),
        }
    }

    pub(super) fn on_weather(&mut self, place: &str, answer: &Result<Report, Trouble>) -> bool {
        if place != self.query_key() {
            return false;
        }
        self.waiting = false;
        match answer {
            Ok(r) => {
                self.report = Some(r.clone());
                self.trouble = None;
            }
            Err(t) => self.trouble = Some(*t),
        }
        true
    }

    pub(super) fn use_current_location(&mut self, tx: &EventSender) {
        self.stop_editing();
        match save_keys("widgets", &[("auto_location", "true"), ("place", "\"\"")]) {
            Ok(_) => {
                self.auto_location = true;
                self.place.clear();
                self.report = None;
                self.trouble = None;
                self.asked = None;
                self.ask(tx);
            }
            Err(e) => log::debug(&e),
        }
    }

    pub(super) fn on_char(&mut self, c: char, tx: &EventSender) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => {
                let text = self.field.text.trim().to_string();
                self.stop_editing();
                if text.is_empty() {
                    self.use_current_location(tx);
                } else {
                    self.save_place(text, tx);
                }
            }
            '\u{1b}' => self.stop_editing(),
            c => self.field.type_char(c),
        }
        true
    }

    fn save_place(&mut self, place: String, tx: &EventSender) {
        match save_keys("widgets", &[("place", &toml_string(&place)), ("auto_location", "false")]) {
            Ok(_) => {
                self.place = place;
                self.auto_location = false;
                self.report = None;
                self.trouble = None;
                self.asked = None;
                self.ask(tx);
            }
            Err(e) => log::debug(&e),
        }
    }

    pub(super) fn draw(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = draw_tile_surface(p, r);
        match &self.report {
            Some(w) if !self.editing => self.draw_report(p, inner, w, &theme, hits),
            _ => self.draw_ask(p, inner, &theme, hits),
        }
    }

    fn draw_report(&self, p: &mut Painter, r: RectF, w: &Report, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let head = RectF { h: 18.0, w: r.w - 44.0, ..r };
        p.text(&w.place, head, &text_style(12.5, 600, theme.text));
        let loc = RectF { x: r.x + r.w - 42.0, y: r.y - 2.0, w: 22.0, h: 22.0 };
        p.icon(GLYPH_LOC, loc, 11.0, if self.auto_location { theme.accent } else { theme.subtext });
        hits.push(HitRegion { rect: loc, action: Action::Widget(WidgetAction::UseCurrentLocation), drag: false });
        let edit = RectF { x: r.x + r.w - 20.0, y: r.y - 2.0, w: 22.0, h: 22.0 };
        p.icon(GLYPH_EDIT, edit, 11.0, theme.subtext);
        hits.push(HitRegion { rect: edit, action: Action::Widget(WidgetAction::EditPlace), drag: false });

        let f = weather::fahrenheit(self.units, &w.country);
        let temp = RectF { y: r.y + 19.0, w: r.w - 62.0, h: 50.0, ..r };
        p.text(&degrees_unit(w.now, f), temp, &text_style(38.0, 600, theme.text));
        hits.push(HitRegion { rect: temp, action: Action::Widget(WidgetAction::SwitchUnit), drag: false });
        sky::draw(p, RectF { x: r.x + r.w - 58.0, y: r.y + 18.0, w: 58.0, h: 58.0 }, w.sky, w.is_day);
        let words = trf("{}, feels like {}", &[&tr(w.words), &degrees(w.feels, f)]);
        p.text(&words, RectF { y: r.y + 70.0, h: 16.0, ..r }, &text_style(11.5, 400, theme.text));
        let span = |d: &DayAhead| format!("{} – {}", degrees(d.low, f), degrees(d.high, f));
        if let Some(today) = w.days.first() {
            p.text(&trf("Today {} to {}", &[&degrees(today.low, f), &degrees(today.high, f)]), RectF { y: r.y + 86.0, h: 16.0, ..r }, &text_style(11.5, 400, theme.subtext));
        }

        let cw = r.w / DAYS as f32;
        let small = centered_style(11.0, 600, theme.subtext);
        for (i, d) in w.days.iter().skip(1).take(DAYS).enumerate() {
            let c = RectF { x: r.x + i as f32 * cw, y: r.y + 109.0, w: cw, h: r.h - 109.0 };
            p.text(&d.day.text("ddd"), RectF { h: 16.0, ..c }, &small);
            sky::draw(p, RectF { y: c.y + 18.0, h: 26.0, ..c }, d.sky, true);
            p.text(&span(d), RectF { y: c.y + 47.0, h: 16.0, ..c }, &TextStyle { color: theme.text, ..small });
        }
    }

    /// No weather yet: ask for a place, or say what is going on.
    fn draw_ask(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        sky::draw(p, RectF { y: r.y + 4.0, h: 56.0, ..r }, Sky::Partly, true);
        p.text(tr("Weather"), RectF { y: r.y + 66.0, h: 20.0, ..r }, &centered_style(14.0, 600, theme.text));
        let loading = self.waiting && !self.editing;
        let note = match self.trouble {
            _ if loading => tr("Looking outside…"),
            _ if self.editing => tr("Press Enter to save"),
            Some(Trouble::NoSuchPlace) => tr("No place by that name"),
            Some(Trouble::Offline) => tr("The weather service didn't answer"),
            None => tr("Type your town to see it here"),
        };
        p.text(note, RectF { y: r.y + 86.0, h: 18.0, ..r }, &centered_style(11.5, 400, theme.subtext));
        if loading {
            return;
        }
        let f = RectF { y: r.y + 120.0, w: (r.w - 36.0).max(40.0), h: 30.0, ..r };
        p.round_rect(f, f.h / 2.0, faint(theme.text, if self.field.active() { 0x2C } else { BUTTON_ALPHA }));
        let hint = if self.place.is_empty() { tr("Town or city") } else { self.place.as_str() };
        self.field.draw(p, RectF { x: f.x + 14.0, w: (f.w - 28.0).max(12.0), ..f }, hint, 12.5);
        hits.push(HitRegion { rect: f, action: Action::Widget(WidgetAction::EditPlace), drag: false });
        let loc = RectF { x: r.x + r.w - 30.0, y: f.y, w: 30.0, h: 30.0 };
        p.round_rect(loc, loc.h / 2.0, faint(theme.text, BUTTON_ALPHA));
        p.icon(GLYPH_LOC, loc, 12.5, if self.auto_location { theme.accent } else { theme.text });
        hits.push(HitRegion { rect: loc, action: Action::Widget(WidgetAction::UseCurrentLocation), drag: false });
    }
}
