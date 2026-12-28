//! Settings window frame, sidebar, page layout, island preview, and aurora backdrop.

use std::ops::Range;

use super::super::model::{Control, Page, Row, visible_rows};
use super::super::widgets::{self, Look, R_CONTROL, WHITE, faint};
use super::{
    BOTTOM_ROOM, CARD_GAP, CONTENT_MAX_W, Hit, NAV_BAR_H, NAV_BAR_W, NAV_H, NAV_ICON, NAV_STEP,
    NAV_TOP, NAV_X, PAD, PREVIEW_H, SIDEBAR_W, SOLID, SUBTITLE_Y, SUPPORT_FOOT, SUPPORT_PINK,
    TITLE_Y, TOP, View,
};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

impl View {
    /// The whole window; `backdrop` when Windows paints no glass behind it.
    pub(super) fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        self.draw_sidebar(p, h, hits);
        self.draw_page(p, RectF { x: SIDEBAR_W, y: 0.0, w: w - SIDEBAR_W, h }, hits);
    }

    fn draw_sidebar(&self, p: &mut Painter, h: f32, hits: &mut Vec<(RectF, Hit)>) {
        draw_brand(p);
        self.draw_search_bar(p, hits);
        let searching = !self.search.trim().is_empty();
        for (i, page) in self.pages.iter().enumerate() {
            let r = RectF { x: NAV_X, y: NAV_TOP + i as f32 * NAV_STEP, w: SIDEBAR_W - 2.0 * NAV_X, h: NAV_H };
            self.draw_nav(p, r, page, !searching && i == self.page);
            hits.push((r, Hit::Nav(i)));
        }
        if let Some(r) = support_spot(h, self.pages.len()) {
            self.draw_support(p, r);
            hits.push((r, Hit::Support));
        }
    }

    fn draw_search_bar(&self, p: &mut Painter, hits: &mut Vec<(RectF, Hit)>) {
        let bar = RectF { x: NAV_X + 2.0, y: 62.0, w: SIDEBAR_W - 2.0 * NAV_X - 4.0, h: 28.0 };
        p.round_rect(bar, R_CONTROL, faint(if self.search_focused { 0x1E } else { 0x12 }));
        if self.search_focused { p.round_rect_stroke(bar, R_CONTROL, 1.2, p.theme.accent); }
        p.icon('\u{E721}', RectF { x: bar.x + 6.0, w: 20.0, ..bar }, 12.0, faint(0xB0));
        let empty = self.search.is_empty();
        let text = if empty { tr("Search settings…") } else { &self.search };
        let st = TextStyle { size: 12.5, color: if empty { faint(0x90) } else { WHITE }, ..TextStyle::default() };
        p.text(text, RectF { x: bar.x + 30.0, w: bar.w - if empty { 36.0 } else { 58.0 }, ..bar }, &st);
        hits.push((bar, Hit::FocusSearch));
        if !empty {
            let clr = RectF { x: bar.x + bar.w - 26.0, y: bar.y + 2.0, w: 22.0, h: 24.0 };
            p.icon('\u{E711}', clr, 10.0, faint(0xC0));
            hits.push((clr, Hit::ClearSearch));
        }
    }

    /// The sidebar's Support link: a heart and its words, lit on hover.
    fn draw_support(&self, p: &mut Painter, r: RectF) {
        nav_item(p, r, self.ptr.look(r), false, SUPPORT_PINK, '\u{EB52}', tr("Support Valtro"));
    }

    /// One page in the sidebar: its icon in its colour and its name, on a
    /// lighter layer with the accent's bar beside it when chosen.
    fn draw_nav(&self, p: &mut Painter, r: RectF, page: &Page, on: bool) {
        nav_item(p, r, self.ptr.look(r), on, page.colour, page.glyph, tr(page.title));
    }

    /// How wide the page's cards are.
    fn content_w(&self) -> f32 {
        (self.size.0 - SIDEBAR_W - 2.0 * PAD).min(CONTENT_MAX_W)
    }

    /// The preview's height and the gap under it, on the page that has one
    /// (the one with the themes).
    fn preview_room(page: &Page) -> f32 {
        if page.rows.iter().any(|r| matches!(r.control, Control::Themes)) { PREVIEW_H + CARD_GAP } else { 0.0 }
    }

    fn active_rows(&self) -> Vec<(usize, usize, &Row)> {
        visible_rows(&self.pages, self.page, &self.search, self.cfg.general.show_advanced)
    }

    /// How tall each row of the active view is.
    fn row_heights(&self) -> Vec<f32> {
        self.active_rows().into_iter().map(|(_, _, r)| self.row_height(r)).collect()
    }

    /// Keeps the page's scroll within its content.
    pub(super) fn clamp_scroll(&mut self) {
        let searching = !self.search.trim().is_empty();
        let raw = self.active_rows();
        let groups = if searching {
            (0..raw.len()).map(|i| i..i + 1).collect()
        } else {
            let mut out: Vec<Range<usize>> = Vec::new();
            for (i, (_, _, r)) in raw.iter().enumerate() {
                let joins = i > 0 && {
                    let prev = raw[i - 1].2;
                    let tab = |c: &Control| matches!(c, Control::Panel(_));
                    !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
                };
                match out.last_mut() { Some(c) if joins => c.end = i + 1, _ => out.push(i..i + 1) }
            }
            out
        };
        let (_, total_rows) = stack(&self.row_heights(), &groups);
        let preview = if searching { 0.0 } else { Self::preview_room(&self.pages[self.page]) };
        let view_h = self.size.1 - TOP;
        self.scroll = self.scroll.clamp(0.0, (preview + total_rows - view_h + BOTTOM_ROOM).max(0.0));
    }

    fn draw_page(&self, p: &mut Painter, area: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let searching = !self.search.trim().is_empty();
        let list = self.active_rows();
        let page = &self.pages[self.page];
        let (x, w) = (area.x + PAD, self.content_w());
        if searching {
            let title = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
            p.text(tr("Search results"), RectF { x, y: TITLE_Y, w, h: 38.0 }, &title);
            let sub_txt = crate::i18n::trf("{} matching setting(s)", &[&list.len()]);
            p.text(&sub_txt, RectF { x, y: SUBTITLE_Y, w, h: 20.0 }, &TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() });
        } else {
            draw_head(p, page, x, w);
        }
        let view = RectF { x: area.x, y: TOP, w: area.w, h: area.h - TOP };
        if self.scroll > 0.0 {
            widgets::hairline(p, area.x, TOP - 1.0, area.w);
        }
        p.push_clip(view);
        let mut y = TOP - self.scroll;
        if !searching && Self::preview_room(page) > 0.0 {
            self.draw_preview(p, RectF { x, y, w, h: PREVIEW_H });
            y += Self::preview_room(page);
        }
        let heights: Vec<f32> = list.iter().map(|(_, _, r)| self.row_height(r)).collect();
        let groups: Vec<Range<usize>> = if searching {
            (0..list.len()).map(|i| i..i + 1).collect()
        } else {
            let mut out: Vec<Range<usize>> = Vec::new();
            for (i, (_, _, r)) in list.iter().enumerate() {
                let joins = i > 0 && {
                    let prev = list[i - 1].2;
                    let tab = |c: &Control| matches!(c, Control::Panel(_));
                    !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
                };
                match out.last_mut() { Some(c) if joins => c.end = i + 1, _ => out.push(i..i + 1) }
            }
            out
        };
        let (ys, _) = stack(&heights, &groups);
        let shows = |r: RectF| r.y + r.h > view.y && r.y < view.y + view.h;
        for g in groups {
            let last = g.end - 1;
            for i in g.clone() {
                let (_, orig_i, row_ref) = list[i];
                let r = RectF { x, y: y + ys[i], w, h: heights[i] };
                if !shows(r) { continue; }
                let c = super::rows::row_card(r, i == g.start, i == last);
                widgets::card(p, c);
                if row_ref.control.flips() && row_ref.disabled_by(&self.cfg).is_none() { widgets::card_lit(p, c, self.ptr.look(r)); }
                self.draw_row(p, r, orig_i, row_ref, hits);
            }
        }
        if searching && list.is_empty() {
            p.text(tr("No matching settings found"), RectF { x, y: y + 18.0, w, h: 24.0 }, &TextStyle { size: 13.5, color: faint(0xA8), ..TextStyle::default() });
        }
        p.pop_clip();
        hits.retain(|(r, h)| matches!(h, Hit::Nav(_) | Hit::FocusSearch | Hit::ClearSearch | Hit::Support) || shows(*r));
    }

    /// The island as it will look: closed and open, in the current theme.
    fn draw_preview(&self, p: &mut Painter, r: RectF) {
        widgets::card(p, r);
        let theme = self.cfg.active_theme();
        let isl = &self.cfg.island;
        let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xC0));
        let cw = isl.collapsed_w.min(r.w / 2.0 - 40.0);
        let closed = RectF { x: r.x + r.w * 0.25 - cw / 2.0, y: r.y + r.h / 2.0 - isl.collapsed_h / 2.0, w: cw, h: isl.collapsed_h };
        p.round_rect(closed, isl.radius_collapsed.min(closed.h / 2.0), fill);
        p.circle(closed.x + closed.w - 18.0, closed.y + closed.h / 2.0, 3.5, theme.accent);
        let k = (r.h - 24.0) / isl.expanded_h;
        let open = RectF { w: isl.expanded_w * k, h: isl.expanded_h * k, x: r.x + r.w * 0.72 - isl.expanded_w * k / 2.0, y: r.y + 12.0 };
        p.round_rect(open, isl.radius_expanded * k, fill);
        let st = TextStyle { size: 11.0, align: Align::Center, ..TextStyle::default() };
        p.text(&format!("{} · {} · {}", tr("Music"), tr("Tasks"), tr("Clipboard")), RectF { y: open.y + 8.0, h: 16.0, ..open }, &TextStyle { color: theme.text, ..st });
        p.progress(RectF { x: open.x + 16.0, y: open.y + open.h - 22.0, w: open.w - 32.0, h: 4.0 }, 0.4, theme.accent);
    }

    /// How far on the switch for `table`.`key` is drawn, from 0 to 1: `on`,
    /// unless it was just flipped there and is still sliding.
    pub(super) fn slid(&self, table: &str, key: &str, on: bool) -> f32 {
        let settled = if on { 1.0 } else { 0.0 };
        match self.flip {
            Some((t, k, to, at)) if t == table && k == key && to == on => {
                let s = widgets::slide(at.elapsed().as_millis() as u64);
                if on { s } else { 1.0 - s }
            }
            _ => settled,
        }
    }

    pub(super) fn slider_of(&self, i: usize) -> Option<(&'static str, &'static str, f32, f32, f32)> {
        match self.pages[self.page].rows.get(i)?.control {
            Control::Slider { table, key, min, max, step, .. } => Some((table, key, min, max, step)),
            _ => None,
        }
    }

    pub(super) fn row_height(&self, r: &Row) -> f32 {
        super::rows::row_height(r, self.content_w(), &self.cfg)
    }
}

/// Where the Support link sits: at the sidebar's foot, when that is
/// clear of the pages above it; otherwise only the About card has it.
pub(super) fn support_spot(h: f32, pages: usize) -> Option<RectF> {
    let y = h - SUPPORT_FOOT - NAV_H;
    let below_pages = NAV_TOP + pages as f32 * NAV_STEP;
    (y >= below_pages).then_some(RectF { x: NAV_X, y, w: SIDEBAR_W - 2.0 * NAV_X, h: NAV_H })
}

/// A sidebar line, as Windows' navigation draws it: lit under the pointer;
/// when chosen, on a lighter layer with a short accent bar at its start.
fn nav_item(p: &mut Painter, r: RectF, look: Look, on: bool, colour: Rgba, glyph: char, name: &str) {
    let fill = match (on, look) {
        (true, Look::Pressed) | (false, Look::Hover) => 0x0A,
        (true, _) => 0x0F,
        (false, Look::Pressed) => 0x06,
        (false, Look::Idle) => 0x00,
    };
    if fill > 0 {
        p.round_rect(r, R_CONTROL, faint(fill));
    }
    if on {
        let bar = RectF { x: r.x, y: r.y + (r.h - NAV_BAR_H) / 2.0, w: NAV_BAR_W, h: NAV_BAR_H };
        p.round_rect(bar, NAV_BAR_W / 2.0, p.theme.accent);
    }
    p.icon(glyph, RectF { x: r.x + 14.0, w: NAV_ICON, ..r }, NAV_ICON, colour);
    let st = TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() };
    p.text(name, RectF { x: r.x + 44.0, w: r.w - 50.0, ..r }, &st);
}

/// The app's name over "Settings", beside its Valtro emblem badge.
fn draw_brand(p: &mut Painter) {
    crate::ui::valtro::draw_badge(p, RectF { x: 18.0, y: 22.0, w: 32.0, h: 32.0 });
    let title = TextStyle { size: 15.0, weight: 700, color: WHITE, ..TextStyle::default() };
    p.text("Valtro", RectF { x: 58.0, y: 20.0, w: 160.0, h: 20.0 }, &title);
    let sub = TextStyle { size: 11.5, color: faint(0xA8), ..TextStyle::default() };
    p.text(tr("Settings"), RectF { x: 58.0, y: 40.0, w: 160.0, h: 16.0 }, &sub);
}

/// The page's title, large as Windows' Settings has it, with its one line under it.
fn draw_head(p: &mut Painter, page: &Page, x: f32, w: f32) {
    let title = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(tr(page.title), RectF { x, y: TITLE_Y, w, h: 38.0 }, &title);
    let sub = TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() };
    p.text(tr(page.subtitle), RectF { x, y: SUBTITLE_Y, w, h: 20.0 }, &sub);
}

/// Where each row starts below the top of the page's content, and how tall
/// it all is: the rows of a card touch, and cards stand `CARD_GAP` apart.
pub(super) fn stack(heights: &[f32], cards: &[Range<usize>]) -> (Vec<f32>, f32) {
    let mut ys = vec![0.0; heights.len()];
    let mut y = 0.0;
    for (k, card) in cards.iter().enumerate() {
        if k > 0 {
            y += CARD_GAP;
        }
        for i in card.clone() {
            ys[i] = y;
            y += heights[i];
        }
    }
    (ys, y)
}

/// With Windows' transparency off there is no acrylic: paint a deep
/// background with soft colour glows so the frosted cards still read as glass.
pub fn aurora(p: &mut Painter, w: f32, h: f32) {
    p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, Rgba(0x0E, 0x0E, 0x14, 0xFF));
    let a = p.theme.accent;
    for (cx, cy, r, c) in [
        (w * 0.85, h * 0.10, h * 0.70, Rgba(a.0, a.1, a.2, 0x40)),
        (w * 0.30, h * 1.00, h * 0.80, Rgba(0x8A, 0x3F, 0xFC, 0x55)),
        (w * 0.02, h * 0.15, h * 0.45, Rgba(0xFF, 0x3D, 0x9A, 0x38)),
    ] {
        p.glow(cx, cy, r, c);
    }
}
