//! Top tab strip rendering, sliding indicator marker, update pill, and wheel stepping.

use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const TAB_ROW_HEIGHT: f32 = 40.0;
const TAB_SIZE: f32 = 32.0;
const PANEL_INSET: f32 = 16.0;
const TAB_GAP: f32 = 4.0;
const TAB_LIGHT_R: f32 = 9.0;
const SIDE: f32 = 44.0;
const UPDATE_W: f32 = 64.0;
const ARROW_W: f32 = 24.0;
const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);
const SLIDE_MS: u64 = 180;
const NOTCH: i32 = 120;

fn row(full: RectF, tabs: usize) -> (f32, f32) {
    let n = tabs.max(1) as f32;
    let step = ((full.w - 2.0 * SIDE) / n).min(TAB_SIZE + TAB_GAP);
    (full.x + (full.w - n * step) / 2.0, step)
}

fn update_place(full: RectF, tabs: usize, word_w: f32) -> RectF {
    let free = row(full, tabs).0 - full.x - 14.0;
    let wide = word_w.max(UPDATE_W);
    let w = if free >= wide + 4.0 { wide } else { ARROW_W };
    RectF { x: full.x + full.w - 14.0 - w, y: full.y + 11.0, w, h: 24.0 }
}

/// Draws the top-right Update action button when a signed release is available.
pub fn draw_update(p: &mut Painter, full: RectF, tabs: usize, hits: &mut Vec<HitRegion>) {
    let st = TextStyle { size: 11.5, weight: 700, color: INK, align: Align::Center, ..TextStyle::default() };
    let word = tr("Update");
    let r = update_place(full, tabs, p.text_width(word, &st).ceil() + 20.0);
    let accent = p.theme.accent;
    p.round_rect(r, r.h / 2.0, accent);
    if r.w < UPDATE_W {
        p.icon('\u{E896}', r, 11.0, INK);
    } else {
        p.text(word, r, &st);
    }
    hits.push(HitRegion { rect: r, action: Action::Update, drag: false });
}

/// Draws a top-right Turn Off pill whenever a timer or reminder alarm is ringing.
pub fn draw_alarm_stop(p: &mut Painter, full: RectF, tabs: usize, hits: &mut Vec<HitRegion>) {
    let white = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
    let st = TextStyle { size: 11.5, weight: 700, color: white, align: Align::Center, ..TextStyle::default() };
    let word = tr("Turn off");
    let r = update_place(full, tabs, p.text_width(word, &st).ceil() + 18.0);
    p.round_rect(r, r.h / 2.0, Rgba(0xEF, 0x44, 0x44, 0xEC));
    if r.w < UPDATE_W {
        p.icon('\u{E711}', r, 11.0, white);
    } else {
        p.text(word, r, &st);
    }
    hits.push(HitRegion { rect: r, action: Action::StopAlarm, drag: false });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    slot: f32,
    stretch: f32,
}

impl Marker {
    fn resting(index: usize) -> Self {
        Self { slot: index as f32, stretch: 0.0 }
    }
}

/// Animates the active-tab indicator pill sliding and stretching between tab slots.
#[derive(Default)]
pub struct TabSlide {
    slide: Option<(Marker, usize, u64)>,
}

impl TabSlide {
    pub fn start(&mut self, old: usize, new: usize, now: u64) {
        let from = self.frame(now).unwrap_or_else(|| Marker::resting(old));
        self.slide = Some((from, new, now));
    }

    pub fn frame(&mut self, now: u64) -> Option<Marker> {
        let (from, to, start) = self.slide?;
        let elapsed = now.saturating_sub(start);
        if elapsed >= SLIDE_MS {
            self.slide = None;
            return None;
        }
        let t = elapsed as f32 / SLIDE_MS as f32;
        let ease = t * t * (3.0 - 2.0 * t);
        let slot = from.slot + (to as f32 - from.slot) * ease;
        let stretch = (4.0 * t * (1.0 - t)).max(from.stretch * (1.0 - ease));
        Some(Marker { slot, stretch })
    }

    pub fn running(&self) -> bool {
        self.slide.is_some()
    }
}

/// Draws the centered tab strip (and optional trailing `More` toggle) and returns the content area rectangle below it.
pub fn draw_tabs(p: &mut Painter, full: RectF, order: &[PanelId], active: PanelId, marker: Option<Marker>, more: Option<bool>, hits: &mut Vec<HitRegion>) -> RectF {
    let has_more = more.is_some();
    let more_lit = more.unwrap_or(false);
    let (mut x, step) = row(full, order.len() + usize::from(has_more));
    let y = full.y + (TAB_ROW_HEIGHT - TAB_SIZE) / 2.0 + 4.0;
    let theme = p.theme.clone();
    let left = x;
    for (index, &id) in order.iter().enumerate() {
        let r = RectF { x, y, w: step, h: TAB_SIZE };
        let color = if id == active && !more_lit { theme.text } else { theme.subtext };
        let icon = RectF { h: TAB_SIZE - 6.0, ..r };
        p.icon(id.glyph(), icon, 15.0, color);
        p.light_as(RectF { x: icon.x + 1.0, w: icon.w - 2.0, ..icon }, TAB_LIGHT_R);
        if id == active && !more_lit {
            let dot = marker.unwrap_or_else(|| Marker::resting(index));
            let center = left + (dot.slot + 0.5) * step;
            let w = 4.0 + 10.0 * dot.stretch;
            let rect = RectF { x: center - w / 2.0, y: r.y + TAB_SIZE - 6.0, w, h: 4.0 };
            p.round_rect(rect, 1.0 + dot.stretch, theme.text);
        }
        hits.push(HitRegion { rect: r, action: Action::SelectTab(id), drag: false });
        x += step;
    }
    if has_more {
        let div = RectF { x: x - 1.0, y: y + 6.0, w: 1.0, h: TAB_SIZE - 16.0 };
        p.round_rect(div, 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x26));
        let r = RectF { x, y, w: step, h: TAB_SIZE };
        let icon = RectF { h: TAB_SIZE - 6.0, ..r };
        let col = if more_lit { theme.accent } else { theme.subtext };
        p.icon('\u{E712}', icon, 15.0, col);
        p.light_as(RectF { x: icon.x + 1.0, w: icon.w - 2.0, ..icon }, TAB_LIGHT_R);
        if more_lit {
            p.round_rect(RectF { x: x + step / 2.0 - 5.0, y: r.y + TAB_SIZE - 6.0, w: 10.0, h: 4.0 }, 2.0, theme.accent);
        }
        hits.push(HitRegion { rect: r, action: Action::ToggleMore, drag: false });
    }
    RectF {
        x: full.x + PANEL_INSET,
        y: full.y + TAB_ROW_HEIGHT + 6.0,
        w: full.w - 2.0 * PANEL_INSET,
        h: full.h - TAB_ROW_HEIGHT - 6.0 - PANEL_INSET,
    }
}

/// Draws the compact Topbar Extra Widgets selector strip inside `area` and returns the body rectangle below it.
pub fn draw_more_bar(p: &mut Painter, area: RectF, ids: &[PanelId], active: PanelId, hits: &mut Vec<HitRegion>) -> RectF {
    let theme = p.theme.clone();
    let chip_h = 22.0;
    let gap = 6.0;
    let mut x = area.x;
    let max_x = area.x + area.w;
    for &id in ids {
        let on = id == active;
        let lbl = tr(id.title());
        let st = TextStyle { size: 10.5, weight: if on { 700 } else { 500 }, color: if on { INK } else { theme.text }, align: Align::Center, ..TextStyle::default() };
        let cw = (p.text_width(lbl, &st).ceil() + 26.0).min(118.0);
        if x + cw > max_x { break; }
        let r = RectF { x, y: area.y, w: cw, h: chip_h };
        let bg = if on { theme.accent } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18) };
        p.round_rect(r, chip_h / 2.0, bg);
        p.light_as(r, chip_h / 2.0);
        p.icon(id.glyph(), RectF { x: r.x + 6.0, y: r.y, w: 14.0, h: chip_h }, 10.5, if on { INK } else { theme.subtext });
        p.text(lbl, RectF { x: r.x + 20.0, y: r.y, w: cw - 24.0, h: chip_h }, &st);
        hits.push(HitRegion { rect: r, action: Action::SelectMore(id), drag: false });
        x += cw + gap;
    }
    RectF { x: area.x, y: area.y + chip_h + 8.0, w: area.w, h: (area.h - chip_h - 8.0).max(40.0) }
}

/// Accumulates scroll-wheel deltas into discrete tab steps.
#[derive(Default)]
pub struct TabWheel {
    acc: i32,
}

impl TabWheel {
    pub fn turn(&mut self, delta: i32) -> i32 {
        if delta.signum() == -self.acc.signum() {
            self.acc = 0;
        }
        self.acc += delta;
        let steps = self.acc / NOTCH;
        self.acc -= steps * NOTCH;
        steps
    }
}

pub fn step_tab(active: usize, count: usize, step: i32) -> usize {
    (active as i64 + step as i64).clamp(0, count.saturating_sub(1) as i64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_stretches_then_returns_to_rest() {
        let mut slide = TabSlide::default();
        slide.start(1, 5, 100);
        assert_eq!(slide.frame(100), Some(Marker::resting(1)));
        assert_eq!(slide.frame(100 + SLIDE_MS / 2), Some(Marker { slot: 3.0, stretch: 1.0 }));
        assert_eq!(slide.frame(100 + SLIDE_MS), None);
        assert!(!slide.running());
    }

    #[test]
    fn a_quick_reversal_starts_where_the_marker_is() {
        let mut slide = TabSlide::default();
        slide.start(0, 4, 0);
        let now = SLIDE_MS / 2;
        let before = slide.frame(now);
        slide.start(4, 0, now);
        assert_eq!(slide.frame(now), before);
        assert_eq!(slide.frame(now + SLIDE_MS / 2).unwrap().slot, 1.0);
    }

    #[test]
    fn the_update_button_stays_clear_of_the_tabs() {
        let full = |w| RectF { x: 0.0, y: 0.0, w, h: 260.0 };
        for (w, n) in [(560.0, 14), (520.0, 14), (800.0, 14), (520.0, 6), (520.0, 1)] {
            let (x, step) = row(full(w), n);
            let r = update_place(full(w), n, UPDATE_W);
            assert!(r.x >= x + n as f32 * step && r.x + r.w <= w, "{w} {n}");
        }
        assert_eq!(update_place(full(560.0), 6, UPDATE_W).w, UPDATE_W);
    }

    #[test]
    fn many_tabs_move_together_and_few_dont_spread() {
        let full = RectF { x: 10.0, y: 0.0, w: 520.0, h: 260.0 };
        let (x, step) = row(full, 14);
        assert!(step > 28.0 && step < TAB_SIZE && x >= 10.0 + SIDE);
        assert_eq!(row(full, 4).1, TAB_SIZE + TAB_GAP);
    }

    #[test]
    fn wheel_turns_step_tabs_clamped() {
        let mut w = TabWheel::default();
        assert_eq!(w.turn(120), 1);
        assert_eq!(step_tab(0, 5, 1), 1);
        assert_eq!(step_tab(4, 5, 1), 4);
        assert_eq!(step_tab(0, 5, -1), 0);
        assert_eq!(step_tab(3, 5, -1), 2);
        let moved: i32 = (0..30).map(|_| w.turn(-25)).sum();
        assert_eq!(moved, -6);
        let back: i32 = (0..10).map(|_| w.turn(25)).sum();
        assert_eq!(back, 2);
        let mut small = TabWheel::default();
        assert_eq!(small.turn(40) + small.turn(40), 0);
    }
}
