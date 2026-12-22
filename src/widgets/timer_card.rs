//! Countdown timer tile rendering and layout geometry for `WidgetsPanel`.

use std::f32::consts::TAU;

use windows::Foundation::Numerics::Vector2;

use super::focus::FocusState;
use super::panel::{BUTTON_ALPHA, GAP, WidgetAction, centered_style, draw_tile_surface, faint};
use super::timer::{State, Timer, left_text, now_ms};
use crate::config::Rgba;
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
const GLYPH_SHIELD_ON: char = '\u{EA18}';
const GLYPH_SHIELD_OFF: char = '\u{E83D}';
const GLYPH_SOUND: char = '\u{E7F6}';
const BREAK_COLOR: Rgba = Rgba(0x34, 0xC7, 0x59, 0xFF);
const ALARM_COLOR: Rgba = Rgba(0xEF, 0x44, 0x44, 0xFF);

/// Points round a circle from the top, clockwise, for `part` (0..=1) of it.
pub(crate) fn arc(cx: f32, cy: f32, r: f32, part: f32) -> Vec<Vector2> {
    const STEPS: f32 = 96.0;
    let n = (STEPS * part.clamp(0.0, 1.0)).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let (sin, cos) = (TAU * part.clamp(0.0, 1.0) * i as f32 / n as f32).sin_cos();
            Vector2 { x: cx + r * sin, y: cy - r * cos }
        })
        .collect()
}

/// Effective header height above minute buttons: 1 row when wide, 2 balanced rows when narrow.
fn header_h(inner: RectF) -> f32 {
    if inner.w >= 100.0 { TIMER_HEAD } else { 50.0 }
}

/// One column of minutes when each is tall enough to click, else two.
pub(super) fn minute_columns(inner: RectF) -> usize {
    let n = MINUTES.len() as f32;
    let one = (inner.h - header_h(inner) - (n - 1.0) * MINUTE_GAP) / n;
    if one >= MINUTE_MIN_H { 1 } else { 2 }
}

/// The timer's minutes below its name: a list, or two by two on a short island.
pub(super) fn minute_rows(inner: RectF) -> Vec<RectF> {
    let cols = minute_columns(inner);
    let rows = MINUTES.len().div_ceil(cols) as f32;
    let head = header_h(inner);
    let top = inner.y + head;
    let w = (inner.w - (cols - 1) as f32 * MINUTE_GAP) / cols as f32;
    let h = ((inner.h - head - (rows - 1.0) * MINUTE_GAP) / rows).max(0.0);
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
    pub(super) fn draw(p: &mut Painter, r: RectF, timer: Timer, focus: FocusState, show_ambient: bool, hits: &mut Vec<HitRegion>) {
        let inner = draw_tile_surface(p, r);
        if timer.state == State::Idle {
            Self::draw_minutes(p, inner, focus, show_ambient, hits);
        } else {
            Self::draw_countdown(p, inner, timer, focus, hits);
        }
    }

    fn draw_countdown(p: &mut Painter, inner: RectF, timer: Timer, focus: FocusState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let now = now_ms();
        let done = timer.state == State::Done;
        let ring = ring_size(inner);
        let (cx, cy) = (inner.x + inner.w / 2.0, inner.y + ring / 2.0 + 2.0);
        let radius = (ring - RING_W) / 2.0;
        let ring_color = if done { ALARM_COLOR } else if focus.is_break() { BREAK_COLOR } else { theme.accent };
        let pulse = if done && (now / 450).is_multiple_of(2) { 0xFF } else if done { 0x7A } else { 0x30 };
        p.stroke(&arc(cx, cy, radius, 1.0), RING_W, faint(ring_color, pulse));
        if !done && timer.fraction(now) > 0.0 {
            p.stroke(&arc(cx, cy, radius, timer.fraction(now)), RING_W, ring_color);
        }
        let face = RectF { x: cx - ring / 2.0, y: cy - 16.0, w: ring, h: 32.0 };
        // A smaller ring takes smaller numbers.
        let k = ring / RING;
        if done {
            p.text(tr("Time's up"), face, &centered_style(14.0 * k.max(0.85), 700, theme.text));
        } else {
            let left = timer.left(now).unwrap_or(0);
            let size = if left > 3_600_000 { 16.0 } else { 20.0 } * k.max(0.75);
            if focus.is_active() && ring >= 72.0 {
                let tag = RectF { x: cx - ring / 2.0, y: cy - 26.0, w: ring, h: 12.0 };
                p.text(focus.label(), tag, &centered_style(9.5, 700, ring_color));
            }
            p.text(&left_text(left), face, &TextStyle { mono: true, ..centered_style(size, 600, theme.text) });
        }
        let y = inner.y + inner.h - TIMER_BUTTON;
        let b = |x: f32| RectF { x: x - TIMER_BUTTON / 2.0, y, w: TIMER_BUTTON, h: TIMER_BUTTON };
        if done {
            let off_r = RectF { x: inner.x, y, w: inner.w, h: TIMER_BUTTON };
            p.round_rect(off_r, TIMER_BUTTON / 2.0, faint(ALARM_COLOR, 0xDF));
            p.text(tr("Turn off"), off_r, &centered_style(12.5, 700, Rgba(0xFF, 0xFF, 0xFF, 0xFF)));
            hits.push(HitRegion { rect: off_r, action: Action::Widget(WidgetAction::Stop), drag: false });
        } else {
            let glyph = if timer.is_running() { GLYPH_PAUSE } else { GLYPH_PLAY };
            action_button(p, b(cx - BUTTON_SPREAD), glyph, 13.0, WidgetAction::PauseOrGoOn, hits);
            action_button(p, b(cx + BUTTON_SPREAD), GLYPH_STOP, 12.0, WidgetAction::Stop, hits);
        }
    }

    /// No timer running: Focus launcher + Shield & Soundscape toggles, and quick minute buttons.
    fn draw_minutes(p: &mut Painter, inner: RectF, focus: FocusState, show_ambient: bool, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let (focus_btn, snd_r, sh_r) = if inner.w >= 100.0 {
            let gap = 4.0;
            let btn_w = 22.0;
            let focus_w = (inner.w - (btn_w + gap) * 2.0).max(40.0);
            (
                RectF { x: inner.x, y: inner.y, w: focus_w, h: 20.0 },
                RectF { x: inner.x + inner.w - btn_w * 2.0 - gap, y: inner.y, w: btn_w, h: 20.0 },
                RectF { x: inner.x + inner.w - btn_w, y: inner.y, w: btn_w, h: 20.0 },
            )
        } else {
            let gap = 4.0;
            let half = ((inner.w - gap) * 0.5).max(16.0);
            (
                RectF { x: inner.x, y: inner.y, w: inner.w, h: 20.0 },
                RectF { x: inner.x, y: inner.y + 24.0, w: half, h: 20.0 },
                RectF { x: inner.x + half + gap, y: inner.y + 24.0, w: inner.w - half - gap, h: 20.0 },
            )
        };
        p.round_rect(focus_btn, 10.0, faint(theme.accent, 0x32));
        let focus_lbl = if focus_btn.w >= 76.0 { tr("Focus 25/5") } else { tr("Focus") };
        p.text(focus_lbl, focus_btn, &centered_style(11.0, 700, theme.accent));
        hits.push(HitRegion { rect: focus_btn, action: Action::Widget(WidgetAction::StartFocus(25, 5)), drag: false });

        p.round_rect(snd_r, 10.0, faint(if show_ambient { theme.accent } else { theme.text }, if show_ambient { 0x32 } else { 0x1E }));
        p.icon(GLYPH_SOUND, snd_r, 10.5, if show_ambient { theme.accent } else { theme.subtext });
        hits.push(HitRegion { rect: snd_r, action: Action::Widget(WidgetAction::ToggleAmbient), drag: false });

        let sh_col = if focus.shield { theme.accent } else { faint(theme.subtext, 0x80) };
        p.round_rect(sh_r, 10.0, faint(if focus.shield { theme.accent } else { theme.text }, 0x1E));
        p.icon(if focus.shield { GLYPH_SHIELD_ON } else { GLYPH_SHIELD_OFF }, sh_r, 11.0, sh_col);
        hits.push(HitRegion { rect: sh_r, action: Action::Widget(WidgetAction::ToggleShield), drag: false });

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
