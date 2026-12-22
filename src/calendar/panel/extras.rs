//! Moon & Panchangam extras for the Calendar panel: sunrise/sunset strip,
//! compact grid legend, day badge assembly, and inline +Festival/+Birthday toggle.

use super::super::custom_days::{self, CustomDay, CustomKind};
use super::super::dates::Day;
use super::super::holidays;
use super::super::lunar::{self, MoonPhase};
use super::super::panchangam;
use super::super::special;
use super::render::NAMES_H;
use super::{CalendarPanel, DAY_H, DAY_W, GAP, HEAD_H, WRITE_H, month_from};
use super::super::remind;
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const SUN_H: f32 = 18.0;
pub(super) const MODE_H: f32 = 22.0;
pub(super) const LEGEND_H: f32 = 18.0;

pub(super) const HOLIDAY_RED: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
pub(super) const SPECIAL_GOLD: Rgba = Rgba(0xF5, 0x9E, 0x0B, 0xFF);
pub(super) const TITHI_TEAL: Rgba = Rgba(0x2D, 0xD4, 0xBF, 0xFF);
pub(super) const MOON_FULL: Rgba = Rgba(0xF1, 0xF5, 0xF9, 0xFF);
pub(super) const MOON_NEW: Rgba = Rgba(0x94, 0xA3, 0xB8, 0xFF);

const GLYPH_SUN: char = '\u{E706}';
const GLYPH_MOON: char = '\u{E708}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_ADD: char = '\u{E710}';

/// Actions dispatched by hit regions in the Calendar panel.
#[derive(Clone, Debug, PartialEq)]
pub enum CalAction {
    /// Months forward (or back).
    Move(i32),
    Pick(Day),
    Today,
    /// Into the box for a new reminder or yearly custom day.
    Write,
    /// Toggle `+ Festival` / `+ Birthday` inline entry mode.
    ToggleAddMode(AddMode),
    /// The reminder at this time, with these words.
    Remove(i64, String),
    /// Remove a yearly repeating custom day by id.
    RemoveCustom(u64),
}

/// Active entry mode for the calendar's bottom input box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddMode {
    #[default]
    Reminder,
    Festival,
    Birthday,
}

impl AddMode {
    pub(super) fn custom_kind(self) -> Option<CustomKind> {
        match self {
            AddMode::Reminder => None,
            AddMode::Festival => Some(CustomKind::Festival),
            AddMode::Birthday => Some(CustomKind::Birthday),
        }
    }

    pub(super) fn placeholder(self) -> &'static str {
        match self {
            AddMode::Reminder => tr("Add a reminder, e.g. Meeting 15:30"),
            AddMode::Festival => tr("Add yearly festival name"),
            AddMode::Birthday => tr("Add yearly birthday name"),
        }
    }
}

/// Visual marker shape for a badge in the picked day's header list.
#[derive(Clone, Copy)]
pub(super) enum BadgeMark {
    Bar,
    Dot,
    Ring,
}

pub(super) struct DayBadge {
    pub color: Rgba,
    pub mark: BadgeMark,
    pub label: String,
    pub custom_id: Option<u64>,
}

/// Collects holidays, moon phases, panchangam vratams, special days, and custom days.
pub(super) fn day_badges(panel: &CalendarPanel, d: Day) -> Vec<DayBadge> {
    let mut out = Vec::new();
    if panel.show_holidays {
        let hols = holidays::on(d);
        if d.weekday() == 6 && hols.is_empty() {
            out.push(DayBadge { color: HOLIDAY_RED, mark: BadgeMark::Bar, label: tr("Sunday · Holiday").into(), custom_id: None });
        }
        for h in hols {
            out.push(DayBadge { color: HOLIDAY_RED, mark: BadgeMark::Bar, label: h, custom_id: None });
        }
    }
    if panel.show_moon_phases {
        if let Some(mp) = lunar::phase_on(d) {
            let (color, mark) = if mp == MoonPhase::Pournami { (MOON_FULL, BadgeMark::Dot) } else { (MOON_NEW, BadgeMark::Ring) };
            out.push(DayBadge { color, mark, label: tr(mp.label()).into(), custom_id: None });
        }
        for v in panchangam::vratams_on(d) {
            out.push(DayBadge { color: TITHI_TEAL, mark: BadgeMark::Dot, label: tr(v.label()).into(), custom_id: None });
        }
    }
    if panel.show_special_days {
        for s in special::special_days(d, &panel.country) {
            if !out.iter().any(|b| b.label.eq_ignore_ascii_case(s)) {
                out.push(DayBadge { color: SPECIAL_GOLD, mark: BadgeMark::Bar, label: s.into(), custom_id: None });
            }
        }
    }
    for CustomDay { id, label, kind, .. } in custom_days::on(d) {
        let full = match kind {
            CustomKind::Festival => label,
            CustomKind::Birthday => trf("{}'s Birthday", &[&label]),
        };
        out.push(DayBadge { color: SPECIAL_GOLD, mark: BadgeMark::Dot, label: full, custom_id: Some(id) });
    }
    out
}

/// Renders the picked day's badges (with `X` remove hits for custom days) and returns the new `y`.
pub(super) fn draw_badges(p: &mut Painter, r: RectF, badges: &[DayBadge], hits: &mut Vec<HitRegion>) -> f32 {
    let subtext = p.theme.subtext;
    let mut y = r.y;
    for b in badges.iter().take(4) {
        let br = RectF { x: r.x, y, w: r.w, h: 18.0 };
        match b.mark {
            BadgeMark::Bar => p.round_rect(RectF { x: br.x + 4.0, y: br.y + 3.0, w: 3.0, h: 12.0 }, 1.5, b.color),
            BadgeMark::Dot => p.circle(br.x + 6.0, br.y + 9.0, 3.6, b.color),
            BadgeMark::Ring => p.round_rect_stroke(RectF { x: br.x + 2.0, y: br.y + 5.0, w: 8.0, h: 8.0 }, 4.0, 1.3, b.color),
        }
        let tail = if b.custom_id.is_some() { 22.0 } else { 0.0 };
        p.text(
            &b.label,
            RectF { x: br.x + 15.0, y: br.y, w: (br.w - 15.0 - tail).max(0.0), h: 18.0 },
            &TextStyle { size: 11.0, weight: 600, color: b.color, ellipsis: true, ..TextStyle::default() },
        );
        if let Some(id) = b.custom_id {
            let x = RectF { x: br.x + br.w - 20.0, y: br.y, w: 20.0, h: 18.0 };
            p.icon(GLYPH_REMOVE, x, 8.5, subtext);
            hits.push(HitRegion { rect: x, action: Action::Cal(CalAction::RemoveCustom(id)), drag: false });
        }
        y += 18.5;
    }
    if !badges.is_empty() { y + 4.0 } else { y }
}

/// Renders the compact offline sunrise/sunset strip beneath the picked day header.
pub(super) fn draw_sun_strip(p: &mut Painter, r: RectF, day: Day) {
    let (lat, lon, off) = panchangam::resolve_coords();
    let Some((sr, ss)) = panchangam::sunrise_sunset_text(day, lat, lon, off) else { return };
    let st = TextStyle { size: 11.0, weight: 500, color: p.theme.subtext, ..TextStyle::default() };
    let sr_w = p.text_width(&sr, &st).ceil() + 2.0;
    p.icon(GLYPH_SUN, RectF { x: r.x + 1.0, y: r.y, w: 13.0, h: r.h }, 10.5, SPECIAL_GOLD);
    p.text(&sr, RectF { x: r.x + 16.0, y: r.y, w: sr_w, h: r.h }, &st);
    let x2 = r.x + 16.0 + sr_w + 14.0;
    let ss_w = p.text_width(&ss, &st).ceil() + 2.0;
    if x2 + 15.0 + ss_w <= r.x + r.w {
        p.icon(GLYPH_MOON, RectF { x: x2, y: r.y, w: 13.0, h: r.h }, 10.0, MOON_NEW);
        p.text(&ss, RectF { x: x2 + 15.0, y: r.y, w: ss_w, h: r.h }, &st);
    }
}

/// Renders inline `+ Festival` and `+ Birthday` toggle chips above the input box.
pub(super) fn draw_mode_bar(p: &mut Painter, r: RectF, mode: AddMode, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let mut x = r.x;
    for (target, label) in [(AddMode::Festival, tr("Festival")), (AddMode::Birthday, tr("Birthday"))] {
        let active = mode == target;
        let st = TextStyle {
            size: 10.5,
            weight: 600,
            color: if active { SPECIAL_GOLD } else { theme.subtext },
            align: Align::Left,
            ..TextStyle::default()
        };
        let tw = p.text_width(label, &st).ceil();
        let w = (tw + 26.0).min((r.x + r.w - x).max(0.0));
        if w < 30.0 {
            break;
        }
        let pill = RectF { x, y: r.y + 1.0, w, h: r.h - 2.0 };
        let bg = if active {
            Rgba(SPECIAL_GOLD.0, SPECIAL_GOLD.1, SPECIAL_GOLD.2, 0x30)
        } else {
            Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12)
        };
        p.round_rect(pill, pill.h / 2.0, bg);
        p.icon(GLYPH_ADD, RectF { x: pill.x + 6.0, y: pill.y, w: 10.0, h: pill.h }, 8.0, st.color);
        p.text(label, RectF { x: pill.x + 18.0, y: pill.y, w: pill.w - 22.0, h: pill.h }, &st);
        hits.push(HitRegion { rect: pill, action: Action::Cal(CalAction::ToggleAddMode(target)), drag: false });
        x += w + 6.0;
    }
}

/// Renders the compact legend bar beneath the month grid.
pub(super) fn draw_legend(p: &mut Painter, r: RectF) {
    let st = TextStyle { size: 9.8, weight: 500, color: p.theme.subtext, ..TextStyle::default() };
    let items = [
        (HOLIDAY_RED, BadgeMark::Bar, tr("Holiday")),
        (MOON_FULL, BadgeMark::Dot, tr("Pournami")),
        (MOON_NEW, BadgeMark::Ring, tr("Amavasai")),
        (SPECIAL_GOLD, BadgeMark::Dot, tr("Special")),
        (TITHI_TEAL, BadgeMark::Dot, tr("Tithi")),
    ];
    let widths: Vec<f32> = items.iter().map(|(_, _, t)| 9.0 + p.text_width(t, &st).ceil()).collect();
    let total_w: f32 = widths.iter().sum();
    let gap = if items.len() > 1 { ((r.w - total_w - 8.0) / (items.len() - 1) as f32).clamp(5.0, 14.0) } else { 0.0 };
    let span = total_w + gap * (items.len() - 1) as f32;
    let mut x = r.x + ((r.w - span) * 0.5).max(0.0);
    let cy = r.y + r.h * 0.5;
    for ((col, mark, label), w) in items.into_iter().zip(widths) {
        if x + w > r.x + r.w + 1.0 {
            break;
        }
        match mark {
            BadgeMark::Bar => p.round_rect(RectF { x: x + 1.5, y: cy - 4.0, w: 2.6, h: 8.0 }, 1.3, col),
            BadgeMark::Dot => p.circle(x + 3.0, cy, 2.5, col),
            BadgeMark::Ring => p.round_rect_stroke(RectF { x, y: cy - 3.0, w: 6.0, h: 6.0 }, 3.0, 1.1, col),
        }
        p.text(label, RectF { x: x + 9.0, y: r.y, w: w - 9.0, h: r.h }, &st);
        x += w + gap;
    }
}

/// Top-level layout orchestrator for the Calendar panel (left day column + right month grid).
pub(super) fn draw_panel(panel: &mut CalendarPanel, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
    let today = Day::today();
    let left = RectF { w: DAY_W, ..area };
    panel.day_area = left;
    panel.draw_day(p, RectF { h: DAY_H, ..left }, today);
    draw_sun_strip(p, RectF { y: left.y + DAY_H, h: SUN_H, ..left }, panel.picked);
    let write = RectF { y: left.y + left.h - WRITE_H, h: WRITE_H, ..left };
    let mode_bar = RectF { y: write.y - MODE_H - 4.0, h: MODE_H, ..left };
    let list_y = left.y + DAY_H + SUN_H + 2.0;
    let list = RectF { y: list_y, h: (mode_bar.y - list_y - 3.0).max(0.0), ..left };
    match panel.understood(remind::now()) {
        Some((words, good)) => {
            let h = 16.0;
            panel.draw_reminders(p, RectF { h: (list.h - h).max(0.0), ..list }, hits);
            let color = if good { p.theme.accent } else { p.theme.subtext };
            p.text(&words, RectF { x: list.x + 4.0, y: mode_bar.y - h - 2.0, w: list.w - 4.0, h }, &TextStyle { size: 11.0, weight: 600, color, ..TextStyle::default() });
        }
        None => panel.draw_reminders(p, list, hits),
    }
    draw_mode_bar(p, mode_bar, panel.add_mode, hits);
    panel.draw_write(p, write, hits);
    let right = RectF { x: area.x + DAY_W + GAP, w: area.w - DAY_W - GAP, ..area };
    let month_h = (right.h - HEAD_H - 2.0 - LEGEND_H).max(1.0);
    panel.grid_h = (month_h - NAMES_H).max(1.0);
    if let Some(at) = panel.month_pos {
        panel.month = month_from(at.round() as i32);
    }
    panel.draw_head(p, RectF { h: HEAD_H, ..right }, today, hits);
    panel.draw_month(p, RectF { y: right.y + HEAD_H + 2.0, h: month_h, ..right }, today, hits);
    draw_legend(p, RectF { y: right.y + right.h - LEGEND_H, h: LEGEND_H, ..right });
}
