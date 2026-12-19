//! Countdown timer tile rendering and layout geometry for `WidgetsPanel`.

use std::f32::consts::TAU;

use windows::Foundation::Numerics::Vector2;

use super::panel::{BUTTON_ALPHA, GAP, WidgetAction, centered_style, draw_tile_surface, faint};
use super::timer::{State, Timer, left_text, now_ms};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};

/// Never narrower than this, so its list and ring still fit.
pub(super) const TIMER_MIN_W: f32 = 96.0;
/// The timer's name above its list of minutes.
pub(super) const TIMER_HEAD: f32 = 28.0;
/// A minute button is never shorter than this to click; a short island
/// gets them two by two instead of in a list.
pub(super) const MINUTE_MIN_H: f32 = 22.0;
const MINUTE_GAP: f32 = 4.0;
/// The pause and stop buttons under the ring, and their distance from its middle.
pub(super) const TIMER_BUTTON: f32 = 32.0;
const BUTTON_SPREAD: f32 = 19.0;
/// The countdown ring at most; a narrow tile gets a smaller one.
pub(super) const RING: f32 = 104.0;
const RING_W: f32 = 6.0;
pub(super) const MINUTES: [u32; 4] = [5, 15, 25, 60];

const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_STOP: char = '\u{E711}';
const GLYPH_DONE: char = '\u{E73E}';

/// Points round a circle from the top, clockwise, for `part` (0..=1) of it.
pub(super) fn arc(cx: f32, cy: f32, r: f32, part: f32) -> Vec<Vector2> {
    const STEPS: f32 = 96.0;
    let n = (STEPS * part.clamp(0.0, 1.0)).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let (sin, cos) = (TAU * part.clamp(0.0, 1.0) * i as f32 / n as f32).sin_cos();
            Vector2 { x: cx + r * sin, y: cy - r * cos }
        })
        .collect()
}

/// One column of minutes when each is tall enough to click, else two.
pub(super) fn minute_columns(inner: RectF) -> usize {
    let n = MINUTES.len() as f32;
    let one = (inner.h - TIMER_HEAD - (n - 1.0) * MINUTE_GAP) / n;
    if one >= MINUTE_MIN_H { 1 } else { 2 }
}

/// The timer's minutes below its name: a list, or two by two on a short island.
pub(super) fn minute_rows(inner: RectF) -> Vec<RectF> {
    let cols = minute_columns(inner);
    let rows = MINUTES.len().div_ceil(cols) as f32;
    let top = inner.y + TIMER_HEAD;
    let w = (inner.w - (cols - 1) as f32 * MINUTE_GAP) / cols as f32;
    let h = ((inner.h - TIMER_HEAD - (rows - 1.0) * MINUTE_GAP) / rows).max(0.0);
    (0..MINUTES.len())
        .map(|i| RectF { x: inner.x + (i % cols) as f32 * (w + MINUTE_GAP), y: top + (i / cols) as f32 * (h + MINUTE_GAP), w, h })
        .collect()
}

/// The countdown ring: as big as it may be, with room below for its buttons.
pub(super) fn ring_size(inner: RectF) -> f32 {
    RING.min(inner.w).min(inner.h - TIMER_BUTTON - GAP).max(0.0)
}

fn action_button(p: &mut Painter, r: RectF, glyph: char, icon_size: f32, a: WidgetAction, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, r.h.min(r.w) / 2.0, faint(theme.text, BUTTON_ALPHA));
    p.icon(glyph, r, icon_size, theme.text);
    hits.push(HitRegion { rect: r, action: Action::Widget(a), drag: false });
}

/// Renders either preset duration buttons or the active countdown ring.
pub(super) struct TimerCard;

impl TimerCard {
    pub(super) fn draw(p: &mut Painter, r: RectF, timer: Timer, hits: &mut Vec<HitRegion>) {
        let inner = draw_tile_surface(p, r);
        if timer.state == State::Idle {
            Self::draw_minutes(p, inner, hits);
        } else {
            Self::draw_countdown(p, inner, timer, hits);
        }
    }

    fn draw_countdown(p: &mut Painter, inner: RectF, timer: Timer, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let now = now_ms();
        let done = timer.state == State::Done;
        let ring = ring_size(inner);
        let (cx, cy) = (inner.x + inner.w / 2.0, inner.y + ring / 2.0 + 2.0);
        let radius = (ring - RING_W) / 2.0;
        p.stroke(&arc(cx, cy, radius, 1.0), RING_W, faint(theme.accent, if done { 0xFF } else { 0x30 }));
        if !done && timer.fraction(now) > 0.0 {
            p.stroke(&arc(cx, cy, radius, timer.fraction(now)), RING_W, theme.accent);
        }
        let face = RectF { x: cx - ring / 2.0, y: cy - 16.0, w: ring, h: 32.0 };
        // A smaller ring takes smaller numbers.
        let k = ring / RING;
        if done {
            p.text(tr("Time's up"), face, &centered_style(14.0 * k.max(0.85), 600, theme.text));
        } else {
            let left = timer.left(now).unwrap_or(0);
            let size = if left > 3_600_000 { 16.0 } else { 20.0 } * k.max(0.75);
            p.text(&left_text(left), face, &TextStyle { mono: true, ..centered_style(size, 600, theme.text) });
        }
        let y = inner.y + inner.h - TIMER_BUTTON;
        let b = |x: f32| RectF { x: x - TIMER_BUTTON / 2.0, y, w: TIMER_BUTTON, h: TIMER_BUTTON };
        if done {
            action_button(p, b(cx), GLYPH_DONE, 13.0, WidgetAction::Stop, hits);
        } else {
            let glyph = if timer.is_running() { GLYPH_PAUSE } else { GLYPH_PLAY };
            action_button(p, b(cx - BUTTON_SPREAD), glyph, 13.0, WidgetAction::PauseOrGoOn, hits);
            action_button(p, b(cx + BUTTON_SPREAD), GLYPH_STOP, 12.0, WidgetAction::Stop, hits);
        }
    }

    /// No timer running: its name, and the minutes to start one, in a list.
    fn draw_minutes(p: &mut Painter, inner: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.text(tr("Timer"), RectF { h: 18.0, ..inner }, &centered_style(13.0, 600, theme.text));
        let list = minute_columns(inner) == 1;
        for (m, b) in MINUTES.into_iter().zip(minute_rows(inner)) {
            p.round_rect(b, (b.h / 2.0).min(14.0), faint(theme.text, BUTTON_ALPHA));
            if list {
                p.text(&format!("{m} {}", tr("min")), b, &centered_style(13.0, 600, theme.text));
            } else {
                // Too narrow for "5 min" on one line: the number over the word.
                p.text(&m.to_string(), RectF { y: b.y + b.h / 2.0 - 17.0, h: 20.0, ..b }, &centered_style(15.0, 600, theme.text));
                p.text(tr("min"), RectF { y: b.y + b.h / 2.0 + 2.0, h: 14.0, ..b }, &centered_style(10.0, 400, theme.subtext));
            }
            hits.push(HitRegion { rect: b, action: Action::Widget(WidgetAction::Start(m)), drag: false });
        }
    }
}
