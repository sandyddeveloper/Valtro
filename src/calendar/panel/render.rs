//! Calendar panel rendering: picked day header, reminders/events list, reminder box, and month grid.

use super::super::custom_days;
use super::super::dates::{Day, Month, distance};
use super::super::feeds;
use super::super::holidays;
use super::super::lunar::{self, MoonPhase};
use super::super::panchangam;
use super::super::remind::{self, when_text};
use super::super::special;
use super::super::words::{self, Why};
use super::extras::{HOLIDAY_RED, MOON_FULL, MOON_NEW, SPECIAL_GOLD, TITHI_TEAL, day_badges, draw_badges};
use super::rows::{Item, ROW_H, Row, draw_event, fitting, on_accent};
use super::{CalAction, CalendarPanel, FIRST_MONTH, LAST_MONTH, month_from, month_number};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::taskbar::clock::clock_text;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const NAMES_H: f32 = 18.0;
const BUTTON: f32 = 26.0;
/// The round mark on today and on the picked day.
const MARK: f32 = 24.0;
const MORE_H: f32 = 15.0;
/// The most dots under a day: reminder, special/custom, tithi, calendar feeds.
const MOST_DOTS: usize = 4;
const DOT_GAP: f32 = 4.2;

const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_ADD: char = '\u{E710}';
const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_ON: char = '\u{E76C}';

impl CalendarPanel {
    pub(super) fn draw_day(&self, p: &mut Painter, r: RectF, today: Day) {
        let theme = p.theme.clone();
        let d = self.picked;
        let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
        let is_sun = self.show_holidays && d.weekday() == 6;
        let num_col = if is_sun { HOLIDAY_RED } else { theme.text };
        let number = line(50.0, 600, num_col);
        let nw = p.text_width(&d.day.to_string(), &number).ceil() + 2.0;
        p.text(&d.day.to_string(), RectF { y: r.y - 4.0, w: nw, ..r }, &number);
        let side = RectF { x: r.x + nw + 10.0, w: r.w - nw - 10.0, ..r };
        let day_col = if is_sun { HOLIDAY_RED } else { theme.accent };
        p.text(&d.text("dddd"), RectF { h: 20.0, ..side }, &line(14.5, 600, day_col));
        p.text(&format!("{}  ·  {}", distance(d, today), trf("W{}", &[&d.week()])), RectF { y: r.y + 19.0, h: 17.0, ..side }, &line(12.0, 400, theme.subtext));
        p.text(&clock_text().0, RectF { y: r.y + 35.0, h: 19.0, ..side }, &line(13.5, 600, theme.text));
    }

    pub(super) fn draw_reminders(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let badges = day_badges(self, self.picked);
        let y_top = draw_badges(p, r, &badges, hits);
        let r = RectF { y: y_top, h: (r.h - (y_top - r.y)).max(0.0), ..r };
        let of_day = self.reminders.on(self.picked);
        let events = feeds::on(self.picked);
        if of_day.is_empty() && events.is_empty() {
            if !badges.is_empty() {
                if let Some((when, what)) = self.reminders.next().next().map(|n| (when_text(n.at, remind::now()), n.what.clone())) && r.h >= 34.0 {
                    let st = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
                    p.text(&trf("Next: {}", &[&when]), RectF { y: r.y + 2.0, h: 16.0, ..r }, &TextStyle { weight: 600, ..st });
                    p.text(&what, RectF { y: r.y + 18.0, h: 16.0, ..r }, &TextStyle { color: theme.text, ..st });
                }
                return;
            }
            let st = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
            let next = self.reminders.next().next().map(|n| (when_text(n.at, remind::now()), n.what.clone()));
            p.text(tr("Nothing on this day"), RectF { h: 20.0, ..r }, &st);
            if let Some((when, what)) = next {
                p.text(&trf("Next: {}", &[&when]), RectF { y: r.y + 28.0, h: 17.0, ..r }, &TextStyle { weight: 600, ..st });
                p.text(&what, RectF { y: r.y + 45.0, h: 18.0, ..r }, &TextStyle { color: theme.text, ..st });
            }
            return;
        }
        let mut items: Vec<Item> = events.into_iter().map(|(c, e)| Item::Event(c, e)).chain(of_day.iter().map(|one| Item::Mine(one))).collect();
        items.sort_by_key(Item::order);
        let rows: Vec<Row> = items.iter().map(|i| i.row(p, r.w, self.picked)).collect();
        let heights: Vec<f32> = rows.iter().map(|w| w.h).collect();
        let (first, shown) = fitting(&heights, self.first, r.h, MORE_H);
        self.first = first;
        let mut y = r.y;
        for ((item, row), h) in items.iter().zip(&rows).zip(&heights).skip(first).take(shown) {
            let at = RectF { y, h: *h, ..r };
            match item {
                Item::Mine(one) => {
                    row.draw(p, at, one);
                    let x = RectF { x: r.x + r.w - 22.0, w: 22.0, h: ROW_H, ..at };
                    p.icon(GLYPH_REMOVE, x, 9.0, theme.subtext);
                    hits.push(HitRegion { rect: x, action: Action::Cal(CalAction::Remove(one.at, one.what.clone())), drag: false });
                }
                Item::Event(colour, e) => draw_event(p, at, *colour, e, self.picked, row),
            }
            y += h;
        }
        let hidden = items.len() - shown;
        if hidden > 0 {
            let st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(&trf("{} more, scroll here", &[&hidden]), RectF { x: r.x + 20.0, y, w: r.w - 20.0, h: MORE_H }, &st);
        }
    }

    /// The box for a new reminder or yearly festival/birthday, and above it what is understood so far.
    pub(super) fn draw_write(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let icon_col = if self.add_mode.custom_kind().is_some() { SPECIAL_GOLD } else { theme.accent };
        p.round_rect(r, r.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: r.x + 10.0, w: 14.0, ..r }, 10.0, icon_col);
        self.field.draw(p, RectF { x: r.x + 31.0, w: r.w - 43.0, ..r }, self.add_mode.placeholder(), 12.0);
        hits.push(HitRegion { rect: r, action: Action::Cal(CalAction::Write), drag: false });
    }

    pub(super) fn understood(&self, now: i64) -> Option<(String, bool)> {
        if !self.field.active() || self.field.text.trim().is_empty() {
            return None;
        }
        if self.add_mode.custom_kind().is_some() {
            return Some((trf("Yearly on {}  ·  Enter", &[&self.picked.text("d MMM")]), true));
        }
        Some(match words::read(&self.field.text, self.picked, now) {
            Ok((_, at)) => (format!("{}  ·  Enter", when_text(at, now)), true),
            Err(Why::NoTime) => (tr("Add a time, like 6pm or tomorrow").into(), false),
            Err(Why::Past) => (tr("That time is over").into(), false),
        })
    }

    pub(super) fn draw_head(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let title = TextStyle { size: 14.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let month_s = self.month.first().text("MMMM yyyy");
        let mw = p.text_width(&month_s, &title).ceil();
        p.text(&month_s, RectF { x: r.x + 12.0, w: (mw + 4.0).min(r.w - 150.0), ..r }, &title);
        if self.show_holidays && !self.country.is_empty() {
            let badge = RectF { x: r.x + 12.0 + mw + 10.0, y: r.y + 4.0, w: 26.0, h: r.h - 8.0 };
            if badge.x + badge.w < r.x + r.w - 118.0 {
                p.round_rect(badge, badge.h * 0.5, Rgba(HOLIDAY_RED.0, HOLIDAY_RED.1, HOLIDAY_RED.2, 0x28));
                p.text(&self.country, badge, &TextStyle { size: 9.5, weight: 700, color: HOLIDAY_RED, align: Align::Center, ..TextStyle::default() });
            }
        }
        let on = RectF { x: r.x + r.w - BUTTON, w: BUTTON, ..r };
        let back = RectF { x: on.x - BUTTON, ..on };
        for (cell, glyph, by) in [(back, GLYPH_BACK, -1), (on, GLYPH_ON, 1)] {
            p.icon(glyph, cell, 11.0, theme.text);
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Move(by)), drag: false });
        }
        if self.month != Month::of(today) || self.picked != today {
            let st = TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
            // As wide as its word needs, at least as before.
            let w = (p.text_width(tr("Today"), &st).ceil() + 20.0).max(54.0);
            let b = RectF { x: back.x - 4.0 - w, y: r.y + 2.0, w, h: r.h - 4.0 };
            p.round_rect(b, b.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1F));
            p.text(tr("Today"), b, &st);
            hits.push(HitRegion { rect: b, action: Action::Cal(CalAction::Today), drag: false });
        }
    }

    pub(super) fn draw_month(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let cw = r.w / 7.0;
        let name = TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        for (i, d) in self.month.grid(self.week_starts)[..7].iter().enumerate() {
            let col = if self.show_holidays && d.weekday() == 6 { HOLIDAY_RED } else { theme.subtext };
            p.text(&d.text("ddd"), RectF { x: r.x + i as f32 * cw, y: r.y, w: cw, h: NAMES_H }, &TextStyle { color: col, ..name });
        }
        // The months lie one under the other; the wheel glides along them and
        // the one that is nearest is the one the title names.
        let grid = RectF { y: r.y + NAMES_H, h: r.h - NAMES_H, ..r };
        let at = self.month_pos.unwrap_or(month_number(self.month) as f32);
        if (FIRST_MONTH..=LAST_MONTH).contains(&(at.round() as i32)) {
            let months = (LAST_MONTH - FIRST_MONTH + 1) as f32;
            crate::ui::scroll::report_paged(grid, (at - FIRST_MONTH as f32) * grid.h, months * grid.h, grid.h);
        }
        let first_hit = hits.len();
        p.push_clip(grid);
        let base = at.floor() as i32;
        for n in base..=base + 1 {
            let dy = (n as f32 - at) * grid.h;
            if dy.abs() < grid.h {
                self.draw_grid(p, grid, month_from(n), dy, today, hits);
            }
        }
        p.pop_clip();
        // Days scrolled out of view must not take clicks.
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        let (top, bottom) = (grid.y, grid.y + grid.h);
        hits.extend(tail.into_iter().filter_map(|h| {
            let (y0, y1) = (h.rect.y.max(top), (h.rect.y + h.rect.h).min(bottom));
            (y1 - y0 > 1.0).then_some(HitRegion { rect: RectF { y: y0, h: y1 - y0, ..h.rect }, ..h })
        }));
    }

    /// The six weeks of `month`, `dy` lower than `grid`'s top.
    fn draw_grid(&self, p: &mut Painter, grid: RectF, month: Month, dy: f32, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let days = month.grid(self.week_starts);
        let (cw, ch) = (grid.w / 7.0, grid.h / 6.0);
        for (i, d) in days.iter().enumerate() {
            let cell = RectF { x: grid.x + (i % 7) as f32 * cw, y: grid.y + dy + (i / 7) as f32 * ch, w: cw, h: ch };
            let mark = RectF { x: cell.x + (cw - MARK) / 2.0, y: cell.y + (ch - MARK) / 2.0, w: MARK, h: MARK };
            p.light_as(mark, MARK / 2.0);
            let ours = Month::of(*d) == month;
            let is_sun = self.show_holidays && d.weekday() == 6;
            let is_gov = self.show_holidays && ours && !holidays::on(*d).is_empty();
            let is_special = self.show_special_days && ours && !special::special_days(*d, &self.country).is_empty();
            let has_custom = ours && !custom_days::on(*d).is_empty();
            let has_tithi = self.show_moon_phases && ours && !panchangam::vratams_on(*d).is_empty();
            let color = if *d == today {
                p.round_rect(mark, MARK / 2.0, theme.accent);
                on_accent(theme.accent)
            } else {
                if *d == self.picked {
                    p.round_rect(mark, MARK / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x2E));
                } else if is_gov {
                    p.round_rect(mark, MARK / 2.0, Rgba(HOLIDAY_RED.0, HOLIDAY_RED.1, HOLIDAY_RED.2, 0x24));
                }
                let dim = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, theme.subtext.3 / 2);
                if !ours {
                    if is_sun { Rgba(HOLIDAY_RED.0, HOLIDAY_RED.1, HOLIDAY_RED.2, 0x6E) } else { dim }
                } else if is_sun || is_gov {
                    HOLIDAY_RED
                } else {
                    theme.text
                }
            };
            let weight = if *d == today || *d == self.picked || is_gov { 700 } else { 400 };
            if self.show_moon_phases && ours && let Some(mp) = lunar::phase_on(*d) {
                let mr = RectF { x: mark.x + MARK - 4.0, y: mark.y - 1.5, w: 6.0, h: 6.0 };
                if mp == MoonPhase::Pournami {
                    p.circle(mr.x + 3.0, mr.y + 3.0, 3.0, MOON_FULL);
                } else {
                    p.round_rect_stroke(mr, 3.0, 1.1, MOON_NEW);
                }
            }
            let mine = self.reminders.on(*d).iter().any(|r| !r.said).then_some(theme.accent);
            let spec = (is_special || has_custom).then_some(SPECIAL_GOLD);
            let tithi = has_tithi.then_some(TITHI_TEAL);
            let dots: Vec<Rgba> = mine.into_iter().chain(spec).chain(tithi).chain(feeds::colours_on(*d)).take(MOST_DOTS).collect();
            let dots: Vec<Rgba> = if *d == today { dots.iter().map(|_| on_accent(theme.accent)).collect() } else { dots };
            for (k, c) in dots.iter().enumerate() {
                let x = cell.x + cw / 2.0 + (k as f32 - (dots.len() as f32 - 1.0) / 2.0) * DOT_GAP;
                p.circle(x, mark.y + MARK - 3.5, 1.8, *c);
            }
            p.text(&d.day.to_string(), cell, &TextStyle { size: 12.0, weight, color, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Pick(*d)), drag: false });
        }
    }
}
