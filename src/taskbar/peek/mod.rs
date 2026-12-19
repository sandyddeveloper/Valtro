//! Previews of an app's windows beside its button: live pictures Windows
//! itself draws (DWM thumbnails) on our glass, each with its title and a
//! close button. The popup never takes focus; the host opens it when the
//! pointer rests on a button and closes it once the pointer has left both.

#[cfg(test)]
mod tests;
mod window;

use crate::layout::RectF;
use crate::monitors::MonitorInfo;

use super::geometry::Side;

pub(super) const PAD: f32 = 6.0;
pub(super) const CARD_PAD: f32 = 8.0;
pub(super) const TITLE_H: f32 = 28.0;
pub(super) const PIC_W: f32 = 200.0;
pub(super) const PIC_H: f32 = 112.0;
pub(super) const GAP: f32 = 2.0;
pub(super) const DOCK_GAP: f32 = 8.0;
pub(super) const RADIUS: f32 = 12.0;
pub(super) const CARD_RADIUS: f32 = 8.0;
pub(super) const CLOSE: f32 = 24.0;
pub(super) const CLOSE_GLYPH: char = '\u{E8BB}';
pub(super) const APP_GLYPH: char = '\u{ECAA}';
pub(super) const TITLE: f32 = 12.0;
pub(super) const HOVER_ALPHA: u8 = 0x24;

pub(super) const CARD_W: f32 = PIC_W + 2.0 * CARD_PAD;
pub(super) const CARD_H: f32 = TITLE_H + PIC_H + CARD_PAD;

pub use window::Peek;

/// One window's card (DIP, from the popup's corner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub rect: RectF,
    pub title: RectF,
    pub close: RectF,
    /// The box its picture is fitted into.
    pub picture: RectF,
}

/// `n` cards along the dock, and the popup's size.
pub fn cards(n: usize, vertical: bool) -> (Vec<Card>, (f32, f32)) {
    let card = |i: usize| {
        let at = i as f32;
        let (x, y) = if vertical { (PAD, PAD + at * (CARD_H + GAP)) } else { (PAD + at * (CARD_W + GAP), PAD) };
        let close = RectF { x: x + CARD_W - CLOSE - 4.0, y: y + (TITLE_H - CLOSE) / 2.0, w: CLOSE, h: CLOSE };
        Card {
            rect: RectF { x, y, w: CARD_W, h: CARD_H },
            title: RectF { x: x + CARD_PAD, y, w: close.x - x - CARD_PAD - 4.0, h: TITLE_H },
            close,
            picture: RectF { x: x + CARD_PAD, y: y + TITLE_H, w: PIC_W, h: PIC_H },
        }
    };
    let long = |size: f32| 2.0 * PAD + n as f32 * size + n.saturating_sub(1) as f32 * GAP;
    let size = if vertical { (2.0 * PAD + CARD_W, long(CARD_H)) } else { (long(CARD_W), 2.0 * PAD + CARD_H) };
    ((0..n).map(card).collect(), size)
}

/// Whether `n` previews fit on a screen `room` DIP long (along the dock).
pub fn fits(n: usize, vertical: bool, room: f32) -> bool {
    let (_, (w, h)) = cards(n, vertical);
    n > 0 && (if vertical { h } else { w }) + 2.0 * DOCK_GAP <= room
}

/// A picture `src` large, whole, in the middle of `area`; never enlarged.
pub fn fitted(src: (f32, f32), area: RectF) -> RectF {
    let k = (area.w / src.0.max(1.0)).min(area.h / src.1.max(1.0)).min(1.0);
    let (w, h) = (src.0 * k, src.1 * k);
    RectF { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekHit {
    Open(usize),
    Close(usize),
}

pub fn hit(cards: &[Card], x: f32, y: f32) -> Option<PeekHit> {
    let i = cards.iter().position(|c| c.rect.contains(x, y))?;
    Some(if cards[i].close.contains(x, y) { PeekHit::Close(i) } else { PeekHit::Open(i) })
}

/// What to show and where.
pub struct PeekOf<'a> {
    pub key: &'a str,
    pub bar: usize,
    pub anchor: crate::layout::RectI,
    pub monitor: &'a MonitorInfo,
    pub side: Side,
    pub windows: Vec<isize>,
}
