//! Drawing and layout math helpers for the Quick Look preview window.

use super::content::{Body, Item, Loaded};
use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const RADIUS: f32 = 18.0;
pub const HEAD: f32 = 52.0;
pub const PAD: f32 = 12.0;
pub const BUTTON: f32 = 36.0;
pub const SHARE: f32 = 0.78;
pub const LEAST: (f32, f32) = (400.0, 180.0);
const TEXT_PAGE: (f32, f32) = (780.0, 620.0);
const ICON_PAGE: (f32, f32) = (400.0, 190.0);
const FOLDER_PAGE: (f32, f32) = (480.0, 520.0);
const DOC_PAGE: (f32, f32) = (960.0, 720.0);
pub const ICON: f32 = 128.0;
pub const LINE_H: f32 = 18.0;
pub const ROW_H: f32 = 24.0;
pub const TEXT: f32 = 13.0;
const DENSE: u8 = 0xF6;
const TAB: &str = "    ";

const GLYPH_OPEN: char = '\u{E8A7}';
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_FOLDER: char = '\u{E8B7}';
const GLYPH_FILE: char = '\u{E7C3}';

pub fn body_size(body: &Body, screen: (f32, f32), scale: f32) -> (f32, f32) {
    let most = (screen.0 * SHARE, screen.1 * SHARE - HEAD);
    match body {
        Body::Picture(p) => {
            let own = (p.size.0.max(1) as f32 / scale, p.size.1.max(1) as f32 / scale);
            let k = (most.0 / own.0).min(most.1 / own.1).min(1.0);
            ((own.0 * k).round(), (own.1 * k).round())
        }
        Body::Text(_) => (TEXT_PAGE.0.min(most.0), TEXT_PAGE.1.min(most.1)),
        Body::Icon(_) => ICON_PAGE,
        Body::Handler(..) => (DOC_PAGE.0.min(most.0), DOC_PAGE.1.min(most.1)),
        Body::Folder(_) => (FOLDER_PAGE.0.min(most.0), FOLDER_PAGE.1.min(most.1)),
    }
}

pub fn lines(text: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(8);
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.replace('\t', TAB);
        let chars: Vec<char> = line.chars().filter(|c| !c.is_control()).collect();
        if chars.is_empty() {
            out.push(String::new());
        }
        out.extend(chars.chunks(cols).map(|c| c.iter().collect::<String>()));
    }
    out
}

pub fn dense(theme: &Theme) -> Theme {
    let t = theme.tint;
    Theme { tint: Rgba(t.0, t.1, t.2, t.3.max(DENSE)), ..theme.clone() }
}

pub fn back_button() -> RectF {
    RectF { x: PAD - 4.0, y: (HEAD - BUTTON) / 2.0, w: BUTTON, h: BUTTON }
}

pub fn row_at(list: RectF, page: usize, x: f32, y: f32) -> Option<usize> {
    let row = ((y - list.y) / ROW_H) as usize;
    (list.contains(x, y) && row < page).then_some(row)
}

pub fn buttons(w: f32) -> [RectF; 2] {
    let y = (HEAD - BUTTON) / 2.0;
    let close = RectF { x: w - PAD - BUTTON + 4.0, y, w: BUTTON, h: BUTTON };
    [RectF { x: close.x - BUTTON, ..close }, close]
}

pub fn fitted(px: (u32, u32), r: RectF, scale: f32) -> RectF {
    let own = (px.0.max(1) as f32 / scale, px.1.max(1) as f32 / scale);
    let k = (r.w / own.0).min(r.h / own.1).min(1.0);
    let (w, h) = (own.0 * k, own.1 * k);
    RectF { x: r.x + (r.w - w) / 2.0, y: r.y + (r.h - h) / 2.0, w, h }
}

pub fn draw_folder<'a>(p: &mut Painter, body: RectF, on_view: impl Iterator<Item = &'a Item>, theme: &Theme) {
    p.round_rect(body, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0E));
    let list = body.inset(PAD);
    let name = TextStyle { size: TEXT, color: theme.text, ..TextStyle::default() };
    for (k, item) in on_view.enumerate() {
        let row = RectF { y: list.y + k as f32 * ROW_H, h: ROW_H, ..list };
        let (glyph, tint) = if item.folder { (GLYPH_FOLDER, theme.accent) } else { (GLYPH_FILE, theme.subtext) };
        p.icon(glyph, RectF { w: 20.0, ..row }, 14.0, tint);
        p.text(&item.name, RectF { x: row.x + 28.0, w: row.w - 28.0, ..row }, &name);
    }
}

pub fn draw_head(p: &mut Painter, w: f32, file: &Loaded, back: bool, theme: &Theme) {
    let [open, close] = buttons(w);
    if back {
        p.icon(GLYPH_BACK, back_button(), 14.0, theme.text);
    }
    let x = if back { PAD + BUTTON } else { PAD + 6.0 };
    let room = open.x - x - 8.0;
    p.text(&file.name, RectF { x, y: 8.0, w: room, h: 20.0 }, &TextStyle { size: 14.0, weight: 600, color: theme.text, ..TextStyle::default() });
    p.text(&file.facts, RectF { x, y: 27.0, w: room, h: 16.0 }, &TextStyle { size: 11.5, color: theme.subtext, align: Align::Left, ..TextStyle::default() });
    p.icon(GLYPH_OPEN, open, 14.0, theme.text);
    p.icon(GLYPH_CLOSE, close, 13.0, theme.text);
}
