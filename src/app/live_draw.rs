//! Pure helper functions for drawing idle strip indicators, live media titles,
//! and island tint/backdrop computation.

use crate::config::{Backdrop, Rgba, Theme};
use crate::layout::{RectF, SizeClass};
use crate::panels::{Live, StripIndicator};
use crate::presence::Presence;
use crate::taskbar::clock;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::constants::{IDLE_GAP, IDLE_MIN_SCALE, IDLE_PAD, IDLE_TEXT, LIVE_ART, LIVE_BARS_W, LIVE_PAD, STRIP_BADGE_H, STRIP_BADGE_INK, STRIP_BADGE_TEXT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveMiddle {
    Title,
    Clock,
    Empty,
}

pub(super) fn needs_redraw(size: SizeClass, changed: bool, before: Option<Rgba>, after: Option<Rgba>) -> bool {
    changed && (size != SizeClass::Slim || before != after)
}

pub(super) fn live_middle(size: SizeClass, clock: bool) -> LiveMiddle {
    match (size, clock) {
        (SizeClass::Music, _) => LiveMiddle::Title,
        (_, true) => LiveMiddle::Clock,
        (_, false) => LiveMiddle::Empty,
    }
}

pub(super) fn live_title_area(full: RectF) -> RectF {
    const GAP: f32 = 9.0;
    let x = full.x + LIVE_PAD + LIVE_ART + GAP;
    let end = full.x + full.w - LIVE_PAD - 4.0 - LIVE_BARS_W - GAP;
    RectF { x, w: (end - x).max(0.0), ..full }
}

pub(super) fn live_subtitle(l: &Live) -> &str {
    l.lyric.as_deref().filter(|s| !s.is_empty()).unwrap_or(&l.artist)
}

pub(super) fn closed_lyric_delay(size: SizeClass, paused: bool, presence: Presence, live: Option<&Live>) -> Option<u32> {
    if size != SizeClass::Music || paused || presence == Presence::Hidden {
        return None;
    }
    live.filter(|l| l.playing)?.next_lyric_ms
}

pub(super) fn live_title_styles(theme: &Theme) -> (TextStyle, TextStyle) {
    (
        TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() },
        TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() },
    )
}

pub(super) fn live_title_need(measure: impl Fn(&str, &TextStyle) -> f32, l: &Live, theme: &Theme) -> f32 {
    let (title, artist) = live_title_styles(theme);
    let sub = live_subtitle(l);
    measure(&l.title, &title).ceil().max(measure(sub, &artist).ceil())
}

pub(super) fn draw_live_title(p: &mut Painter, area: RectF, l: &Live, theme: &Theme) {
    let mid = area.y + area.h / 2.0;
    let (title, artist) = live_title_styles(theme);
    let sub = live_subtitle(l);
    if sub.is_empty() {
        p.text(&l.title, RectF { y: mid - 8.0, h: 16.0, ..area }, &title);
        return;
    }
    p.text(&l.title, RectF { y: mid - 15.0, h: 15.0, ..area }, &title);
    p.text(sub, RectF { y: mid, h: 14.0, ..area }, &artist);
}

pub(super) fn strip_badge_rect(x: f32, mid: f32, text_w: f32) -> RectF {
    let w = (text_w + 6.0).max(STRIP_BADGE_H);
    RectF { x, y: mid - STRIP_BADGE_H / 2.0, w, h: STRIP_BADGE_H }
}

fn strip_badge_style() -> TextStyle {
    TextStyle { size: STRIP_BADGE_TEXT, weight: 700, color: STRIP_BADGE_INK, align: Align::Center, ..TextStyle::default() }
}

pub(super) fn strip_indicator_w(measure: impl Fn(&str, &TextStyle) -> f32, ind: &StripIndicator, glyph_w: f32) -> f32 {
    match &ind.badge {
        Some(n) => strip_badge_rect(0.0, 0.0, measure(n, &strip_badge_style()).ceil()).w,
        None => glyph_w,
    }
}

pub(super) fn indicator_width(p: &mut Painter, ind: &StripIndicator, glyph_w: f32) -> f32 {
    strip_indicator_w(|s, st| p.text_width(s, st), ind, glyph_w)
}

pub(super) fn draw_indicator(p: &mut Painter, ind: &StripIndicator, slot: RectF, size: f32, accent: Rgba) {
    match &ind.badge {
        Some(n) => {
            let st = strip_badge_style();
            let r = strip_badge_rect(slot.x, slot.y + slot.h / 2.0, p.text_width(n, &st).ceil());
            p.round_rect(r, STRIP_BADGE_H / 2.0, accent);
            p.text(n, r, &st);
        }
        None => p.icon(ind.glyph, slot, size, ind.color),
    }
}

pub(super) fn idle_styles(theme: &Theme, custom_soft: bool, scale: f32) -> (TextStyle, TextStyle) {
    let base = IDLE_TEXT * scale;
    let soft_c = if custom_soft { theme.accent } else { theme.subtext };
    (TextStyle { size: base, weight: 600, color: theme.text, ..TextStyle::default() }, TextStyle { size: base, color: soft_c, ..TextStyle::default() })
}

pub(super) fn idle_content_w(measure: impl Fn(&str, &TextStyle) -> f32, theme: &Theme, dot: Option<&StripIndicator>, label: Option<&str>, scale: f32) -> f32 {
    let (time, day) = (clock::clock_text().0, label.map(str::to_owned).unwrap_or_else(clock::day_text));
    let (bold, soft) = idle_styles(theme, label.is_some(), scale);
    let mark = dot.map_or(0.0, |d| strip_indicator_w(&measure, d, 12.0 * scale) + 2.0);
    2.0 * IDLE_PAD * scale + (measure(&time, &bold).ceil() + 1.0) + IDLE_GAP * scale + (measure(&day, &soft).ceil() + 1.0) + mark + 2.0
}

pub(super) fn draw_idle(p: &mut Painter, area: RectF, theme: &Theme, dot: Option<StripIndicator>, countdown: Option<String>, scale: f32) {
    let time = clock::clock_text().0;
    let (bold, soft) = idle_styles(theme, countdown.is_some(), scale);
    let day = countdown.unwrap_or_else(clock::day_text);
    let (base_text, base_gap, base_pad) = (IDLE_TEXT * scale, IDLE_GAP * scale, IDLE_PAD * scale);
    let mark = match &dot {
        Some(d) => indicator_width(p, d, 12.0 * scale) + 2.0,
        None => 0.0,
    };
    let width = |p: &mut Painter, s: &str, st: &TextStyle| p.text_width(s, st).ceil() + 1.0;
    let (tw, dw) = (width(p, &time, &bold), width(p, &day, &soft));
    let (k, show_day) = idle_fit_scaled(area.w, tw, dw, mark, base_gap, base_pad);
    let (bold, soft) = (TextStyle { size: base_text * k, ..bold }, TextStyle { size: base_text * k, ..soft });
    let tw = width(p, &time, &bold);
    let (gap, dw) = if show_day { (base_gap * k, width(p, &day, &soft)) } else { (0.0, 0.0) };
    let x = area.x + ((area.w - tw - gap - dw - mark) / 2.0).max(base_pad);
    p.text(&time, RectF { x, y: area.y, w: tw, h: area.h }, &bold);
    if show_day {
        p.text(&day, RectF { x: x + tw + gap, y: area.y, w: dw, h: area.h }, &soft);
    }
    if let Some(d) = dot {
        draw_indicator(p, &d, RectF { x: x + tw + gap + dw + 2.0, y: area.y, w: mark - 2.0, h: area.h }, 9.0 * scale, theme.accent);
    }
}

pub(super) fn idle_fit(w: f32, tw: f32, dw: f32, mark: f32) -> (f32, bool) {
    idle_fit_scaled(w, tw, dw, mark, IDLE_GAP, IDLE_PAD)
}

pub(super) fn idle_fit_scaled(w: f32, tw: f32, dw: f32, mark: f32, gap: f32, pad: f32) -> (f32, bool) {
    let room = w - 2.0 * pad;
    let all = tw + gap + dw + mark;
    if all <= room {
        return (1.0, true);
    }
    let k = room / all;
    if k >= IDLE_MIN_SCALE {
        return (k, true);
    }
    ((room / (tw + mark)).min(1.0), false)
}

pub(super) fn solid_closed(on: bool, size: SizeClass) -> bool {
    on && size != SizeClass::Expanded
}

pub(super) fn solid_of(theme: Theme) -> Theme {
    let Rgba(r, g, b, _) = theme.tint;
    Theme { backdrop: Backdrop::Solid, tint: Rgba(r, g, b, 0xFF), ..theme }
}

pub(super) fn slim_glow(music: Option<Rgba>, on: bool) -> Option<Rgba> {
    music.filter(|_| on).map(|c| Rgba(c.0, c.1, c.2, 0xCC))
}

pub(super) fn music_colour(live: Option<Rgba>, on: bool, size: SizeClass) -> Option<Rgba> {
    live.filter(|_| on && size != SizeClass::Expanded)
}
