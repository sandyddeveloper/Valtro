//! The Settings window's controls in Windows 11's own style (WinUI 3):
//! settings cards, toggle switches, segmented choices, sliders, buttons and
//! the sidebar's icon tiles. Each one lights up under the pointer and dims a
//! little while pressed.

mod controls;
#[cfg(test)]
mod tests;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

pub use controls::{button, chip, cross, own_chip, segments, segments_width, slider};

pub const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);

/// White at `a`: on dark glass, the higher the brighter.
pub fn faint(a: u8) -> Rgba {
    Rgba(0xFF, 0xFF, 0xFF, a)
}

/// How a control looks: as it is, under the pointer, or pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look {
    #[default]
    Idle,
    Hover,
    Pressed,
}

/// Where the mouse is, and whether its button is down.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pointer {
    pub at: Option<(f32, f32)>,
    pub down: bool,
}

impl Pointer {
    /// How something at `r` looks with the pointer where it is.
    pub fn look(&self, r: RectF) -> Look {
        match self.at {
            Some((x, y)) if x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h => {
                if self.down { Look::Pressed } else { Look::Hover }
            }
            _ => Look::Idle,
        }
    }
}

/// Corners: cards, the controls in them, and the parts of those controls
/// (Windows' own: 4 px for controls, a little more for cards).
pub const R_CARD: f32 = 6.0;
pub const R_CONTROL: f32 = 4.0;
pub const R_INNER: f32 = 3.0;
/// From a card's edge to what is in it.
pub const INSET: f32 = 18.0;

/// A card's layer over the window, and its fine darker edge.
const CARD_FILL: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x0D);
const CARD_EDGE: Rgba = Rgba(0, 0, 0, 0x38);
/// The knob of a switch that is on: text on the accent colour.
const INK: Rgba = Rgba(0, 0, 0, 0xFF);

/// White at `a`, brighter under the pointer and a little less so while pressed.
pub fn lit(a: u8, look: Look) -> Rgba {
    faint(match look {
        Look::Idle => a,
        Look::Hover => a.saturating_add(0x0A),
        Look::Pressed => a.saturating_add(0x04),
    })
}

/// A settings card: a lighter layer over the window with a fine darker edge.
pub fn card(p: &mut Painter, r: RectF) {
    p.round_rect(r, R_CARD, CARD_FILL);
    p.round_rect_stroke(r, R_CARD, 1.0, CARD_EDGE);
}

/// A card under the pointer, over its usual layer.
pub fn card_lit(p: &mut Painter, r: RectF, look: Look) {
    if look != Look::Idle {
        p.round_rect(r, R_CARD, faint(0x06));
    }
}

/// A thin line between the rows of a card.
pub fn hairline(p: &mut Painter, x: f32, y: f32, w: f32) {
    p.round_rect(RectF { x, y, w, h: 1.0 }, 0.0, faint(0x10));
}

/// A page's icon: its glyph in white on its own colour.
pub fn tile(p: &mut Painter, r: RectF, colour: Rgba, glyph: char) {
    let radius = r.h * 0.3;
    p.round_rect(r, radius, colour);
    p.sheen(r, radius, WHITE, 0x40);
    p.icon(glyph, r, r.h * 0.54, WHITE);
}

pub const SWITCH_W: f32 = 40.0;
const SWITCH_H: f32 = 20.0;

/// An on/off switch with its right edge at `right`; returns its rect.
pub fn switch(p: &mut Painter, right: f32, cy: f32, on: bool) -> RectF {
    switch_as(p, right, cy, on, Look::Idle)
}

/// How long a flipped switch takes to slide across.
pub const SWITCH_MS: u64 = 180;

/// How far a switch flipped `ms` ago has slid toward its new side, from 0
/// to 1: fast at first, easing into place.
pub fn slide(ms: u64) -> f32 {
    let t = (ms as f32 / SWITCH_MS as f32).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// `a` to `b`, `t` of the way.
fn mid(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `a` to `b`, `t` of the way, channel by channel.
fn blend(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let c = |x: u8, y: u8| mid(x as f32, y as f32, t).round() as u8;
    Rgba(c(a.0, b.0), c(a.1, b.1), c(a.2, b.2), c(a.3, b.3))
}

/// `c` with its alpha scaled by `t`.
fn fade(c: Rgba, t: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (c.3 as f32 * t).round() as u8)
}

/// The same, looking as `look` says.
pub fn switch_as(p: &mut Painter, right: f32, cy: f32, on: bool, look: Look) -> RectF {
    switch_at(p, right, cy, if on { 1.0 } else { 0.0 }, look)
}

/// A switch `on` of the way from off (0) to on (1), for the slide between:
/// Windows' toggle switch, an outlined track that fills with the accent.
pub fn switch_at(p: &mut Painter, right: f32, cy: f32, on: f32, look: Look) -> RectF {
    let on = on.clamp(0.0, 1.0);
    let t = RectF { x: right - SWITCH_W, y: cy - SWITCH_H / 2.0, w: SWITCH_W, h: SWITCH_H };
    let r = SWITCH_H / 2.0;
    if on < 1.0 {
        let fill = match look {
            Look::Idle => 0x06,
            Look::Hover => 0x0F,
            Look::Pressed => 0x0A,
        };
        p.round_rect(t, r, fade(faint(fill), 1.0 - on));
        p.round_rect_stroke(t, r, 1.0, fade(faint(if look == Look::Idle { 0x9E } else { 0xC5 }), 1.0 - on));
    }
    if on > 0.0 {
        let accent = p.theme.accent;
        let fill = match look {
            Look::Idle => accent,
            Look::Hover => blend(accent, WHITE, 0.1),
            Look::Pressed => blend(accent, Rgba(0, 0, 0, 0xFF), 0.2),
        };
        p.round_rect(t, r, fade(fill, on));
    }
    let (k, kr) = knob(t, on, look);
    let off = faint(if look == Look::Idle { 0xC5 } else { 0xE6 });
    p.round_rect(k, kr, blend(off, INK, on));
    t
}

/// The words beside a switch, "On" or "Off", as Windows' Settings shows them.
pub fn switch_words(p: &mut Painter, right: f32, cy: f32, words: &str) {
    let st = TextStyle { size: 14.0, color: WHITE, align: Align::Right, ..TextStyle::default() };
    let w = p.text_width(words, &st).ceil() + 1.0;
    p.text(words, RectF { x: right - SWITCH_W - SWITCH_WORDS_GAP - w, y: cy - 10.0, w, h: 20.0 }, &st);
}

/// Between a switch and its words.
pub const SWITCH_WORDS_GAP: f32 = 12.0;

/// A switch's knob on `track`, `on` of the way across, and its radius.
pub(super) fn knob(track: RectF, on: f32, look: Look) -> (RectF, f32) {
    let r = track.h / 2.0;
    let kr = if look == Look::Idle { 6.0 } else { 7.0 };
    let stretch = if look == Look::Pressed { 3.0 } else { 0.0 };
    let left = track.x + r - kr;
    let right = track.x + track.w - r - kr - stretch;
    let cy = track.y + r;
    (RectF { x: mid(left, right, on), y: cy - kr, w: 2.0 * kr + stretch, h: 2.0 * kr }, kr)
}
