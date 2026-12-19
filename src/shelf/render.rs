//! Drawing routines and drop-zone geometry helpers for `ShelfPanel`.

use super::panel::{ShelfAction, ShelfPanel};
use super::Item;
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::tools::panel::fitted;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const HEAD: f32 = 26.0;
pub const PROGRESS_H: f32 = 26.0;
pub const TILE_H: f32 = 81.0;
pub const TILE_MIN: f32 = 80.0;
pub const GAP: f32 = 6.0;
const PICTURE: f32 = 44.0;
const SWITCH_W: f32 = 112.0;
pub const RADIUS: f32 = 14.0;
const KEEP_PART: f32 = 0.6;

pub const GLYPH_SHELF: char = '\u{E7B8}';
const GLYPH_CONVERT: char = '\u{E90F}';
const GLYPH_FILE: char = '\u{E7C3}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_ALL: char = '\u{E7C2}';

pub fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn zones(area: RectF, convert: bool) -> (RectF, Option<RectF>) {
    if !convert {
        return (area, None);
    }
    let w = (area.w - GAP) * KEEP_PART;
    (RectF { w, ..area }, Some(RectF { x: area.x + w + GAP, w: area.w - w - GAP, ..area }))
}

fn switch_w(p: &Painter) -> f32 {
    let st = TextStyle { size: 12.0, weight: 600, ..TextStyle::default() };
    let words = [tr("Copy"), tr("Move")].map(|w| p.text_width(w, &st).ceil() + 16.0);
    (2.0 * words[0].max(words[1])).max(SWITCH_W)
}

pub fn sign(p: &mut Painter, r: RectF, glyph: char, color: Rgba, title: &str, detail: &str) {
    let theme = p.theme.clone();
    let mid = r.y + r.h / 2.0;
    p.icon(glyph, RectF { y: mid - 45.0, h: 33.0, ..r }, 27.0, color);
    let st = TextStyle { size: 14.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    p.text(title, RectF { y: mid - 4.0, h: 20.0, ..r }, &st);
    p.text(detail, RectF { y: mid + 17.0, h: 18.0, ..r }, &TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st });
}

impl ShelfPanel {
    pub(super) fn draw_zones(&self, p: &mut Painter, area: RectF, convert: bool) {
        let theme = p.theme.clone();
        let (keep, to_tools) = zones(area, convert);
        let for_tools = self.for_tools(convert);
        let mut zone = |r: RectF, glyph, title: &str, detail: &str, on: bool| {
            p.round_rect(r, RADIUS, if on { faint(theme.accent, 0x3A) } else { faint(theme.text, 0x12) });
            sign(p, r, glyph, if on { theme.accent } else { theme.subtext }, title, detail);
        };
        zone(keep, GLYPH_SHELF, tr("Keep on the shelf"), tr("To drag out again anywhere"), !for_tools);
        if let Some(r) = to_tools {
            zone(r, GLYPH_CONVERT, tr("Convert"), tr("Into another format"), for_tools);
        }
    }

    pub(super) fn draw_head(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let mut right = r.x + r.w;
        let mut pill = |p: &mut Painter, glyph: Option<char>, label: &str, a: ShelfAction| {
            let mid = TextStyle { size: 12.0, align: Align::Center, ..st };
            let icon = if glyph.is_some() { 20.0 } else { 0.0 };
            let tw = p.text_width(label, &mid).ceil() + 1.0;
            let b = RectF { x: right - tw - icon - 24.0, w: tw + icon + 24.0, ..r };
            p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1C));
            if let Some(g) = glyph {
                p.icon(g, RectF { x: b.x + 12.0, w: 14.0, ..b }, 12.0, theme.accent);
            }
            p.text(label, RectF { x: b.x + 12.0 + icon, w: tw, ..b }, &mid);
            hits.push(HitRegion { rect: b, action: Action::Shelf(a), drag: false });
            right = b.x - GAP;
        };
        pill(p, None, tr("Clear"), ShelfAction::Clear);
        if !self.items.is_empty() && crate::phone::shelf_share_url().is_some() {
            pill(p, Some('\u{ED14}'), tr("Share QR"), ShelfAction::ToggleQr);
        }
        if crate::phone::connected_device().is_some() && !self.items.is_empty() {
            pill(p, Some('\u{E8EA}'), tr("Phone"), ShelfAction::SendPhone);
        }
        if self.items.len() > 1 {
            pill(p, Some(GLYPH_ALL), tr("Drag all"), ShelfAction::All);
        }
        self.draw_switch(p, RectF { w: right - r.x, ..r }, hits);
        right -= switch_w(p) + GAP;
        let words = trf("{} on the shelf", &[&self.items.len()]);
        p.text(self.trouble.map_or(words.as_str(), tr), RectF { x: r.x + 2.0, w: right - r.x - 4.0, ..r }, &st);
    }

    pub(super) fn draw_switch(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let sw = switch_w(p);
        let whole = RectF { x: r.x + r.w - sw, w: sw, ..r };
        p.round_rect(whole, whole.h / 2.0, faint(theme.text, 0x12));
        let w = sw / 2.0;
        for (i, (label, moves)) in [(tr("Copy"), false), (tr("Move"), true)].into_iter().enumerate() {
            let half = RectF { x: whole.x + i as f32 * w, w, ..whole };
            let on = self.moves == moves;
            let (mark, radius) = (half.inset(2.0), half.h / 2.0 - 2.0);
            if on {
                p.round_rect(mark, radius, faint(theme.accent, 0x40));
            }
            p.light_as(mark, radius);
            let color = if on { theme.text } else { theme.subtext };
            p.text(label, half, &TextStyle { size: 12.0, weight: 600, color, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: half, action: Action::Shelf(ShelfAction::Moves(moves)), drag: false });
        }
    }

    fn draw_tile(&self, p: &mut Painter, r: RectF, i: &Item, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let gone = self.gone.contains(&i.path);
        p.round_rect(r, 10.0, faint(theme.text, if gone { 0x08 } else { 0x12 }));
        let place = RectF { x: r.x + (r.w - PICTURE) / 2.0, y: r.y + 9.0, w: PICTURE, h: PICTURE };
        match self.pictures.get(&i.path).filter(|_| !gone) {
            Some(b) => {
                let px = unsafe { b.GetPixelSize() };
                p.image(b, fitted((px.width, px.height), place), 4.0);
            }
            None => p.icon(GLYPH_FILE, place, 26.0, theme.subtext),
        }
        let st = TextStyle { size: 11.0, color: if gone { theme.subtext } else { theme.text }, align: Align::Center, ..TextStyle::default() };
        let words = if gone { tr("Not there now").into() } else { i.name() };
        p.text(&words, RectF { x: r.x + 6.0, y: r.y + r.h - 24.0, w: r.w - 12.0, h: 18.0 }, &st);
        hits.push(HitRegion { rect: r, action: Action::Shelf(ShelfAction::Show(i.path.clone())), drag: false });
        let x = RectF { x: r.x + r.w - 21.0, y: r.y + 1.0, w: 20.0, h: 20.0 };
        p.icon(GLYPH_REMOVE, x, 8.0, theme.subtext);
        hits.push(HitRegion { rect: x, action: Action::Shelf(ShelfAction::Remove(i.path.clone())), drag: false });
    }

    pub(super) fn draw_transfer(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, 8.0, faint(theme.text, 0x10));
        if let Some(trv) = &self.transfer {
            let pct = if trv.total > 0 { (trv.done * 100 / trv.total).min(100) } else { 0 };
            let frac = if trv.total > 0 { trv.done as f32 / trv.total as f32 } else { 0.0 };
            let q = if trv.count > 1 { format!("{}/{} · ", trv.index, trv.count) } else { String::new() };
            let spd = crate::phone::format_bps(trv.bps);
            let tail = if spd.is_empty() { String::new() } else { format!(" · {spd}") };
            let label = format!("{q}{} · {pct}%{tail}", trv.name);
            let cancel_w = 56.0;
            let bar_w = (r.w - 28.0 - cancel_w).max(60.0);
            p.text(&label, RectF { x: r.x + 10.0, y: r.y + 2.0, w: bar_w, h: 14.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.text, ..TextStyle::default() });
            p.progress(RectF { x: r.x + 10.0, y: r.y + 18.0, w: bar_w, h: 4.0 }, frac, theme.accent);
            let cancel_r = RectF { x: r.x + r.w - cancel_w - 8.0, y: r.y + 3.0, w: cancel_w, h: 18.0 };
            p.round_rect(cancel_r, 5.0, Rgba(0xEF, 0x44, 0x44, 0x38));
            p.text(tr("Cancel"), cancel_r, &TextStyle { size: 10.0, weight: 600, color: Rgba(0xFF, 0x9E, 0x9E, 0xFF), align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: cancel_r, action: Action::Shelf(ShelfAction::CancelPhone), drag: false });
        } else if let Some(note) = &self.phone_note {
            p.text(note, RectF { x: r.x + 10.0, y: r.y + 5.0, w: r.w - 20.0, h: 16.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.accent, ..TextStyle::default() });
        }
    }

    pub(super) fn draw_tiles(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let across = (((r.w + GAP) / (TILE_MIN + GAP)) as usize).max(1);
        let w = (r.w + GAP) / across as f32 - GAP;
        let rows = self.items.len().div_ceil(across) as f32;
        self.scroll = self.scroll.min(rows * (TILE_H + GAP) - GAP - r.h).max(0.0);
        crate::ui::scroll::report(r, self.scroll, rows * (TILE_H + GAP) - GAP, false, TILE_H + GAP);
        p.push_clip(r);
        let mut mine = Vec::new();
        for (n, i) in self.items.iter().enumerate() {
            let (col, row) = ((n % across) as f32, (n / across) as f32);
            let t = RectF { x: r.x + col * (w + GAP), y: r.y + row * (TILE_H + GAP) - self.scroll, w, h: TILE_H };
            if t.y + t.h > r.y && t.y < r.y + r.h {
                self.draw_tile(p, t, i, &mut mine);
            }
        }
        p.pop_clip();
        hits.extend(mine.into_iter().filter_map(|h| {
            let top = h.rect.y.max(r.y);
            let low = (h.rect.y + h.rect.h).min(r.y + r.h);
            (low > top).then_some(HitRegion { rect: RectF { y: top, h: low - top, ..h.rect }, ..h })
        }));
    }
}
