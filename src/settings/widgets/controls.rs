//! WinUI 3 style segmented controls, sliders, buttons, selection chips, and dismiss buttons.

use super::{Look, Pointer, R_CONTROL, R_INNER, WHITE, faint, lit};
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

const SEG_H: f32 = 34.0;
const SEG_PAD: f32 = 3.0;
const SEG_ROOM: f32 = 14.0;
/// The accent bar under a chosen segment.
const SEG_BAR_W: f32 = 16.0;
const SEG_BAR_H: f32 = 3.0;
/// How far a segment's words sit above its middle.
const SEG_LIFT: f32 = 2.0;

/// A slider's thumb.
const THUMB: Rgba = Rgba(0x45, 0x45, 0x45, 0xFF);
/// Radius of a slider's thumb, and of the dot in it.
const THUMB_R: f32 = 10.0;

const BUTTON_H: f32 = 30.0;
/// Room on each side of a button's words.
const BUTTON_ROOM: f32 = 16.0;

/// The colour of the user's own entries, so they stand apart from the
/// built-in ones in the accent colour.
pub const OWN: Rgba = Rgba(0x8A, 0x6C, 0xF0, 0xFF);

fn seg_style(on: bool) -> TextStyle {
    TextStyle {
        size: 13.0,
        weight: if on { 600 } else { 400 },
        color: if on { WHITE } else { faint(0xC8) },
        align: Align::Center,
        ..TextStyle::default()
    }
}

fn segment_widths(p: &Painter, labels: &[&str]) -> Vec<f32> {
    // Measured in bold, so a segment doesn't change size when chosen.
    labels.iter().map(|l| p.text_width(l, &seg_style(true)).ceil() + 2.0 * SEG_ROOM).collect()
}

/// How wide `segments` draws these.
pub fn segments_width(p: &Painter, labels: &[&str]) -> f32 {
    segment_widths(p, labels).iter().sum::<f32>() + 2.0 * SEG_PAD
}

/// A segmented control from `x`, centred on `cy`, with `chosen` raised;
/// returns where each segment is.
pub fn segments(p: &mut Painter, ptr: &Pointer, x: f32, cy: f32, labels: &[&str], chosen: Option<usize>) -> Vec<RectF> {
    let widths = segment_widths(p, labels);
    let bg = RectF { x, y: cy - SEG_H / 2.0, w: widths.iter().sum::<f32>() + 2.0 * SEG_PAD, h: SEG_H };
    p.round_rect(bg, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(bg, R_CONTROL, 1.0, faint(0x12));
    let mut sx = bg.x + SEG_PAD;
    let mut out = Vec::with_capacity(labels.len());
    for (i, (label, w)) in labels.iter().zip(widths).enumerate() {
        let s = RectF { x: sx, y: bg.y + SEG_PAD, w, h: SEG_H - 2.0 * SEG_PAD };
        let on = chosen == Some(i);
        let look = ptr.look(s);
        if on {
            raised(p, s, look);
        } else if look != Look::Idle {
            p.round_rect(s, R_INNER, lit(0x00, look));
        }
        // A little above the middle, so the chosen one's bar clears its words.
        p.text(label, RectF { y: s.y - SEG_LIFT, ..s }, &seg_style(on));
        out.push(s);
        sx += w;
    }
    out
}

/// A chosen segment: a lighter layer with a short accent bar under its
/// words, like Windows' selector bar.
fn raised(p: &mut Painter, s: RectF, look: Look) {
    let fill = match look {
        Look::Idle => 0x12,
        Look::Hover => 0x18,
        Look::Pressed => 0x0C,
    };
    p.round_rect(s, R_INNER, faint(fill));
    let bar = RectF { x: s.x + (s.w - SEG_BAR_W) / 2.0, y: s.y + s.h - SEG_BAR_H - 1.0, w: SEG_BAR_W, h: SEG_BAR_H };
    p.round_rect(bar, SEG_BAR_H / 2.0, p.theme.accent);
}

/// A slider along `track` at `frac` (0..=1).
pub fn slider(p: &mut Painter, track: RectF, frac: f32, look: Look) {
    let accent = p.theme.accent;
    let cy = track.y + track.h / 2.0;
    let bar = RectF { x: track.x, y: cy - 2.0, w: track.w, h: 4.0 };
    p.round_rect(bar, 2.0, faint(0x60));
    let x = track.x + track.w * frac.clamp(0.0, 1.0);
    p.round_rect(RectF { w: (x - track.x).max(4.0), ..bar }, 2.0, accent);
    p.circle(x, cy, THUMB_R, THUMB);
    let ring = RectF { x: x - THUMB_R, y: cy - THUMB_R, w: 2.0 * THUMB_R, h: 2.0 * THUMB_R };
    p.round_rect_stroke(ring, THUMB_R, 1.0, faint(0x14));
    let dot = match look {
        Look::Idle => 5.0,
        Look::Hover => 6.0,
        Look::Pressed => 4.0,
    };
    p.circle(x, cy, dot, accent);
}

/// A button at (`x`, `y`); returns where it is.
pub fn button(p: &mut Painter, ptr: &Pointer, x: f32, y: f32, label: &str) -> RectF {
    let st = TextStyle { size: 13.0, color: WHITE, align: Align::Center, ..TextStyle::default() };
    let b = RectF { x, y, w: p.text_width(label, &st).ceil() + 2.0 * BUTTON_ROOM, h: BUTTON_H };
    let look = ptr.look(b);
    let fill = match look {
        Look::Idle => 0x0F,
        Look::Hover => 0x15,
        Look::Pressed => 0x08,
    };
    p.round_rect(b, R_CONTROL, faint(fill));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x12));
    let words = if look == Look::Pressed { TextStyle { color: faint(0xC8), ..st } } else { st };
    p.text(label, b, &words);
    b
}

/// A choice among many, as a chip of a grid: `name`, and under it `sub`
/// if any; the chosen one is in the accent colour with a check mark.
pub fn chip(p: &mut Painter, ptr: &Pointer, r: RectF, name: &str, sub: Option<&str>, on: bool) {
    chip_as(p, ptr, r, name, sub, on.then_some(p.theme.accent), on)
}

/// The user's own entry: marked in its own colour, without a check mark
/// (the × beside it takes it away).
pub fn own_chip(p: &mut Painter, ptr: &Pointer, r: RectF, name: &str, sub: Option<&str>) {
    chip_as(p, ptr, r, name, sub, Some(OWN), false)
}

fn chip_as(p: &mut Painter, ptr: &Pointer, r: RectF, name: &str, sub: Option<&str>, tone: Option<Rgba>, tick: bool) {
    let look = ptr.look(r);
    let marked = tone.is_some();
    match tone {
        Some(t) => {
            p.round_rect(r, R_CONTROL, Rgba(t.0, t.1, t.2, if look == Look::Pressed { 0x20 } else { 0x2C }));
            p.round_rect_stroke(r, R_CONTROL, 1.5, t);
        }
        None => {
            p.round_rect(r, R_CONTROL, lit(0x0B, look));
            p.round_rect_stroke(r, R_CONTROL, 1.0, faint(if look == Look::Idle { 0x10 } else { 0x20 }));
        }
    }
    let check = if tick { 22.0 } else { 0.0 };
    let words = RectF { x: r.x + 12.0, w: r.w - 24.0, ..r };
    let short = RectF { w: words.w - check, ..words };
    let st = TextStyle {
        size: 12.5,
        weight: if marked { 600 } else { 400 },
        color: if marked { WHITE } else { faint(0xDC) },
        ..TextStyle::default()
    };
    match sub {
        Some(sub) => {
            p.text(name, RectF { y: r.y + r.h / 2.0 - 16.0, h: 17.0, ..short }, &st);
            let small = TextStyle { size: 11.0, color: faint(0x96), ..TextStyle::default() };
            let line = RectF { y: r.y + r.h / 2.0 + 1.0, h: 15.0, ..short };
            p.text(sub, line, &small);
        }
        None => p.text(name, short, &st),
    }
    if tick
        && let Some(t) = tone
    {
        p.icon('\u{E73E}', tick_cell(r), 12.0, t);
    }
}

/// Where a chosen card's check mark goes: at its end, halfway down.
pub(super) fn tick_cell(r: RectF) -> RectF {
    RectF { x: r.x + r.w - 30.0, w: 22.0, ..r }
}

/// A small round × in `r` that lights up under the pointer.
pub fn cross(p: &mut Painter, ptr: &Pointer, r: RectF, size: f32) {
    let look = ptr.look(r);
    if look != Look::Idle {
        p.circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.h.min(r.w) / 2.0 - 3.0, lit(0x10, look));
    }
    p.icon('\u{E711}', r, size, faint(if look == Look::Idle { 0xA8 } else { 0xFF }));
}
