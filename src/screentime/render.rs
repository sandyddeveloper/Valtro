//! Rendering helpers for `TimePanel`.

use super::panel::{Shown, TimeAction, TimePanel};
use super::{DAYS, MINUTE, Used, time_text, week};
use crate::calendar::dates::{Day, distance};
use crate::clipboard::panel::{clear_confirmed, tick_ms};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const LEFT_W: f32 = 206.0;
pub const GAP: f32 = 18.0;
pub const PILL_H: f32 = 26.0;
pub const ROW_H: f32 = 36.0;
const ICON: f32 = 20.0;
const LABEL_H: f32 = 16.0;
const BEHIND_W: f32 = 138.0;
const BAR_W: f32 = 18.0;
pub const MOST: usize = 30;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

const GLYPH_APP: char = '\u{E7AC}';
const GLYPH_DELETE: char = '\u{E74D}';
const GLYPH_TIME: char = '\u{E823}';

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

impl TimePanel {
    pub(super) fn draw_head(&self, p: &mut Painter, r: RectF, today: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut x = r.x;
        let pills = [
            (tr("Today"), TimeAction::Today, self.shown == Shown::Today || self.shown == Shown::Day(today)),
            (tr("7 days"), TimeAction::Week, self.shown == Shown::Week),
        ];
        for (label, action, on) in pills {
            let st = TextStyle { size: 12.0, weight: 600, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() };
            let b = RectF { x, w: p.text_width(label, &st).ceil() + 24.0, h: PILL_H, ..r };
            if on {
                p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1F));
            }
            p.text(label, b, &st);
            hits.push(HitRegion { rect: b, action: Action::Time(action), drag: false });
            x += b.w + 4.0;
        }
        let end = r.x + r.w;
        let bin = if clear_confirmed(self.clear_armed, tick_ms()) {
            let st = TextStyle { size: 12.0, weight: 600, color: DANGER, align: Align::Center, ..TextStyle::default() };
            let w = (p.text_width(tr("Clear?"), &st).ceil() + 20.0).max(66.0);
            let b = RectF { x: end - w, w, h: PILL_H, ..r };
            p.round_rect(b, b.h / 2.0, faint(DANGER, 0x33));
            p.text(tr("Clear?"), b, &st);
            b
        } else {
            let b = RectF { x: end - 26.0, w: 26.0, h: PILL_H, ..r };
            p.icon(GLYPH_DELETE, b, 12.0, theme.subtext);
            b
        };
        hits.push(HitRegion { rect: bin, action: Action::Time(TimeAction::Clear), drag: false });
    }

    pub(super) fn draw_total(&self, p: &mut Painter, r: RectF, today: i64) {
        let theme = p.theme.clone();
        let total = self.log.total(self.days(today));
        p.text(&time_text(total), RectF { h: 34.0, ..r }, &TextStyle { size: 25.0, weight: 600, color: theme.text, ..TextStyle::default() });
        let about = match self.shown {
            Shown::Week => trf("{} a day", &[&time_text(total / self.log.used_days(week(today)).max(1) as u64)]),
            Shown::Today => Day::from_number(today).text("dddd d MMMM"),
            Shown::Day(d) => format!("{}, {}", Day::from_number(d).text("dddd"), distance(Day::from_number(d), Day::from_number(today)).to_lowercase()),
        };
        p.text(&about, RectF { y: r.y + 33.0, h: 18.0, ..r }, &TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() });
        let focus_ms = self.log.focus_total(self.days(today));
        if focus_ms > 0 {
            let lbl = trf("Focus: {}", &[&time_text(focus_ms)]);
            let st = TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() };
            let pw = (p.text_width(&lbl, &st).ceil() + 16.0).min(r.w);
            let pill = RectF { y: r.y + 53.0, w: pw, h: 19.0, ..r };
            p.round_rect(pill, 9.5, faint(theme.accent, 0x26));
            p.text(&lbl, pill, &st);
        }
    }

    pub(super) fn draw_days(&self, p: &mut Painter, r: RectF, today: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let days: Vec<(i64, u64)> = week(today).map(|d| (d, self.log.total(d..=d))).collect();
        let most = days.iter().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
        let w = r.w / DAYS as f32;
        let room = r.h - LABEL_H - 4.0;
        for (i, (d, ms)) in days.into_iter().enumerate() {
            let cell = RectF { x: r.x + i as f32 * w, w, ..r };
            let on = self.days(today).contains(&d);
            let h = (ms as f32 / most * room).max(3.0);
            let bar = RectF { x: cell.x + (w - BAR_W) / 2.0, y: r.y + room - h, w: BAR_W, h };
            let color = if ms == 0 { faint(theme.text, 0x1C) } else if on { theme.accent } else { faint(theme.text, 0x40) };
            p.round_rect(bar, (BAR_W / 3.0).min(h / 2.0), color);
            let st = TextStyle { size: 11.0, weight: if on { 600 } else { 400 }, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() };
            p.text(&Day::from_number(d).text("ddd"), RectF { y: r.y + r.h - LABEL_H, h: LABEL_H, ..cell }, &st);
            hits.push(HitRegion { rect: cell, action: Action::Time(TimeAction::Day(d)), drag: false });
        }
    }

    pub(super) fn draw_apps(&mut self, p: &mut Painter, r: RectF, today: i64) {
        let theme = p.theme.clone();
        let apps = self.log.apps(self.days(today));
        let Some(most) = apps.first().map(|a| a.front.max(1) as f32) else {
            let mid = r.y + r.h / 2.0;
            let st = TextStyle { size: 13.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
            p.icon(GLYPH_TIME, RectF { y: mid - 44.0, h: 30.0, ..r }, 24.0, theme.subtext);
            p.text(tr("Nothing counted here yet"), RectF { y: mid - 6.0, h: 20.0, ..r }, &st);
            p.text(tr("It stays on your PC. Off in Settings, Tabs."), RectF { y: mid + 14.0, h: 18.0, ..r }, &TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st });
            return;
        };
        let shown = apps.len().min(MOST);
        let any_behind = apps.iter().any(|a| a.behind >= MINUTE);
        self.scroll = self.scroll.min(shown as f32 * ROW_H - r.h).max(0.0);
        crate::ui::scroll::report(r, self.scroll, shown as f32 * ROW_H, false, ROW_H);
        p.push_clip(r);
        for (i, Used { name, front, behind }) in apps.iter().take(shown).enumerate() {
            let row = RectF { y: r.y + i as f32 * ROW_H - self.scroll, h: ROW_H, ..r };
            if row.y + row.h <= r.y || row.y >= r.y + r.h {
                continue;
            }
            let icon = RectF { x: row.x, y: row.y + (ROW_H - ICON) / 2.0 - 1.0, w: ICON, h: ICON };
            match self.icons.get(name).and_then(Option::as_ref) {
                Some(b) => p.scaled_image(b, icon),
                None => p.icon(GLYPH_APP, icon, 16.0, theme.subtext),
            }
            let st = TextStyle { size: 12.5, color: theme.text, ..TextStyle::default() };
            let (x, words) = (row.x + ICON + 10.0, time_text(*front));
            let soft = TextStyle { size: 12.0, color: theme.subtext, align: Align::Right, ..st };
            let tw = p.text_width(&words, &soft).ceil() + 2.0;
            let line = RectF { x, y: row.y + 3.0, w: row.x + row.w - x, h: 18.0 };
            p.text(name, RectF { w: line.w - tw - 8.0, ..line }, &st);
            p.text(&words, RectF { x: line.x + line.w - tw, w: tw, ..line }, &soft);
            if *behind >= MINUTE {
                let st = TextStyle { size: 11.0, ..soft };
                p.text(&trf("+{} background", &[&time_text(*behind)]), RectF { x: line.x + line.w - BEHIND_W, y: row.y + 18.0, w: BEHIND_W, h: 15.0 }, &st);
            }
            let w = if any_behind { line.w - BEHIND_W - 8.0 } else { line.w };
            p.progress(RectF { x, y: row.y + 24.0, w, h: 3.0 }, *front as f32 / most, theme.accent);
        }
        p.pop_clip();
    }
}
