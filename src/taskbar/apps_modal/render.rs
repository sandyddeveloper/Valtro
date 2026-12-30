//! Layout and Direct2D glass rendering for the Desktop Apps & Folders modal and vertical drawer.

use std::collections::HashMap;
use std::path::PathBuf;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::items::DesktopEntry;
use super::open_with::OpenWithMenu;
use super::open_with_ui::paint_open_with;
use super::quick_look::{QuickLook, paint_quick_look};
use crate::config::{AppsLayout, Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const MODAL_SIZE: (f32, f32) = (560.0, 412.0);
pub const VERTICAL_SIZE: (f32, f32) = (340.0, 472.0);
pub const RADIUS: f32 = 16.0;
const PAD: f32 = 14.0;
const HEADER_H: f32 = 30.0;
const SEARCH_Y: f32 = 50.0;
const SEARCH_H: f32 = 30.0;
const BODY_Y: f32 = 88.0;
const GAP: f32 = 8.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModalHit {
    Back,
    OpenCurrent,
    SearchBox,
    ClearSearch,
    ToggleLayout,
    ToggleClean,
    Close,
    Entry(usize),
    OpenWithItem(usize), OpenWithClose, OpenWithSheet, OpenWithDismiss,
    QuickLookOpen, QuickLookOpenWith, QuickLookClose, QuickLookSheet, QuickLookDismiss,
}

pub fn window_size(layout: AppsLayout) -> (f32, f32) {
    match layout {
        AppsLayout::Modal => MODAL_SIZE,
        AppsLayout::Vertical => VERTICAL_SIZE,
    }
}

pub struct ModalView<'a> {
    pub title: &'a str,
    pub in_subfolder: bool,
    pub layout: AppsLayout,
    pub clean_desktop: bool,
    pub query: &'a Field,
    pub entries: &'a [&'a DesktopEntry],
    pub icons: &'a HashMap<PathBuf, Option<ID2D1Bitmap1>>,
    pub hover: Option<&'a ModalHit>,
    pub open_with: Option<&'a OpenWithMenu>,
    pub quick_look: Option<&'a QuickLook>,
    pub scroll: f32,
}

pub struct ModalFrame {
    pub hits: Vec<(RectF, ModalHit)>,
    pub max_scroll: f32,
    pub hover_rect: Option<RectF>,
}

struct ItemSlot {
    idx: usize,
    is_dir: bool,
    rect: RectF,
}

struct Plan {
    search_rect: RectF,
    clear_rect: Option<RectF>,
    back_rect: Option<RectF>,
    open_rect: RectF,
    title_rect: RectF,
    layout_rect: RectF,
    clean_rect: RectF,
    close_rect: RectF,
    body: RectF,
    folders_label_y: Option<f32>,
    files_label_y: Option<f32>,
    slots: Vec<ItemSlot>,
    max_scroll: f32,
}

fn plan_frame(size: (f32, f32), layout: AppsLayout, in_subfolder: bool, has_query: bool, entries: &[&DesktopEntry], scroll: f32) -> Plan {
    let w = size.0;
    let body = RectF { x: PAD, y: BODY_Y, w: w - 2.0 * PAD, h: size.1 - BODY_Y - PAD };
    let close_rect = RectF { x: w - PAD - 28.0, y: PAD + 1.0, w: 28.0, h: 28.0 };
    let clean_w = 88.0;
    let clean_rect = RectF { x: close_rect.x - 6.0 - clean_w, y: PAD + 1.0, w: clean_w, h: 28.0 };
    let layout_w = 72.0;
    let layout_rect = RectF { x: clean_rect.x - 6.0 - layout_w, y: PAD + 1.0, w: layout_w, h: 28.0 };
    let open_rect = RectF { x: layout_rect.x - 6.0 - 28.0, y: PAD + 1.0, w: 28.0, h: 28.0 };

    let mut title_x = PAD;
    let back_rect = if in_subfolder {
        let r = RectF { x: PAD, y: PAD + 1.0, w: 28.0, h: 28.0 };
        title_x = r.x + r.w + 8.0;
        Some(r)
    } else {
        None
    };
    let title_rect = RectF { x: title_x, y: PAD, w: (open_rect.x - 6.0 - title_x).max(40.0), h: HEADER_H };
    let search_rect = RectF { x: PAD, y: SEARCH_Y, w: w - 2.0 * PAD, h: SEARCH_H };
    let clear_rect = has_query.then_some(RectF { x: search_rect.x + search_rect.w - 26.0, y: SEARCH_Y + 3.0, w: 24.0, h: 24.0 });

    let folders: Vec<(usize, &DesktopEntry)> = entries.iter().enumerate().filter(|(_, e)| e.is_dir).map(|(i, e)| (i, *e)).collect();
    let files: Vec<(usize, &DesktopEntry)> = entries.iter().enumerate().filter(|(_, e)| !e.is_dir).map(|(i, e)| (i, *e)).collect();

    let mut y = body.y - scroll;
    let mut slots = Vec::with_capacity(entries.len());
    let mut folders_label_y = None;
    let mut files_label_y = None;

    if !folders.is_empty() {
        folders_label_y = Some(y);
        y += 20.0;
        let (cols, row_h) = if layout == AppsLayout::Modal { (3, 38.0) } else { (1, 36.0) };
        let col_w = (body.w - (cols as f32 - 1.0) * GAP) / cols as f32;
        for (pos, (idx, _)) in folders.iter().enumerate() {
            let (col, row) = (pos % cols, pos / cols);
            let rect = RectF { x: body.x + col as f32 * (col_w + GAP), y: y + row as f32 * (row_h + 6.0), w: col_w, h: row_h };
            slots.push(ItemSlot { idx: *idx, is_dir: true, rect });
        }
        let rows = folders.len().div_ceil(cols);
        y += rows as f32 * (row_h + 6.0) + 8.0;
    }

    if !files.is_empty() {
        files_label_y = Some(y);
        y += 20.0;
        match layout {
            AppsLayout::Modal => {
                let (cols, tile_h) = (5, 84.0);
                let col_w = (body.w - (cols as f32 - 1.0) * GAP) / cols as f32;
                for (pos, (idx, _)) in files.iter().enumerate() {
                    let (col, row) = (pos % cols, pos / cols);
                    let rect = RectF { x: body.x + col as f32 * (col_w + GAP), y: y + row as f32 * (tile_h + GAP), w: col_w, h: tile_h };
                    slots.push(ItemSlot { idx: *idx, is_dir: false, rect });
                }
                let rows = files.len().div_ceil(cols);
                y += rows as f32 * (tile_h + GAP);
            }
            AppsLayout::Vertical => {
                let row_h = 38.0;
                for (pos, (idx, _)) in files.iter().enumerate() {
                    let rect = RectF { x: body.x, y: y + pos as f32 * (row_h + 5.0), w: body.w, h: row_h };
                    slots.push(ItemSlot { idx: *idx, is_dir: false, rect });
                }
                y += files.len() as f32 * (row_h + 5.0);
            }
        }
    }

    let content_h = (y + scroll - body.y).max(0.0);
    let max_scroll = (content_h - body.h).max(0.0);
    Plan { search_rect, clear_rect, back_rect, open_rect, title_rect, layout_rect, clean_rect, close_rect, body, folders_label_y, files_label_y, slots, max_scroll }
}

pub fn build_hits(size: (f32, f32), layout: AppsLayout, in_subfolder: bool, has_query: bool, entries: &[&DesktopEntry], scroll: f32) -> (Vec<(RectF, ModalHit)>, f32) {
    let p = plan_frame(size, layout, in_subfolder, has_query, entries, scroll);
    let mut hits = Vec::with_capacity(p.slots.len() + 7);
    if let Some(r) = p.back_rect { hits.push((r, ModalHit::Back)); }
    if let Some(r) = p.clear_rect { hits.push((r, ModalHit::ClearSearch)); }
    hits.push((p.open_rect, ModalHit::OpenCurrent));
    hits.push((p.layout_rect, ModalHit::ToggleLayout));
    hits.push((p.clean_rect, ModalHit::ToggleClean));
    hits.push((p.close_rect, ModalHit::Close));
    hits.push((p.search_rect, ModalHit::SearchBox));
    for slot in p.slots {
        if slot.rect.y + slot.rect.h >= p.body.y && slot.rect.y <= p.body.y + p.body.h {
            let clipped = RectF {
                x: slot.rect.x,
                y: slot.rect.y.max(p.body.y),
                w: slot.rect.w,
                h: (slot.rect.y + slot.rect.h).min(p.body.y + p.body.h) - slot.rect.y.max(p.body.y),
            };
            if clipped.h > 4.0 {
                hits.push((clipped, ModalHit::Entry(slot.idx)));
            }
        }
    }
    (hits, p.max_scroll)
}

pub fn paint_modal(p: &mut Painter, theme: &Theme, view: &ModalView<'_>) -> ModalFrame {
    let size = window_size(view.layout);
    let plan = plan_frame(size, view.layout, view.in_subfolder, !view.query.text.is_empty(), view.entries, view.scroll);
    let surface = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12);
    let border = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1F);

    if let Some(r) = plan.back_rect {
        p.round_rect(r, 8.0, surface);
        p.icon('\u{E72B}', r, 13.0, theme.text);
    }
    let title_st = TextStyle { size: 14.5, weight: 600, color: theme.text, ..TextStyle::default() };
    p.text(view.title, plan.title_rect, &title_st);

    p.round_rect(plan.open_rect, 8.0, surface);
    p.icon('\u{E8DA}', plan.open_rect, 13.5, theme.subtext);
    p.round_rect(plan.layout_rect, 8.0, surface);
    p.round_rect_stroke(plan.layout_rect, 8.0, 1.0, border);
    let (ly_glyph, ly_label) = match view.layout {
        AppsLayout::Modal => ('\u{F0E2}', tr("Grid")),
        AppsLayout::Vertical => ('\u{E8FD}', tr("List")),
    };
    p.icon(ly_glyph, RectF { w: 26.0, ..plan.layout_rect }, 12.0, theme.accent);
    p.text(ly_label, RectF { x: plan.layout_rect.x + 24.0, w: plan.layout_rect.w - 28.0, ..plan.layout_rect }, &TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() });

    let clean_fill = if view.clean_desktop { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x26) } else { surface };
    p.round_rect(plan.clean_rect, 8.0, clean_fill);
    p.round_rect_stroke(plan.clean_rect, 8.0, 1.0, if view.clean_desktop { theme.accent } else { border });
    p.icon('\u{E7F4}', RectF { w: 26.0, ..plan.clean_rect }, 12.0, if view.clean_desktop { theme.accent } else { theme.subtext });
    let clean_label = if view.clean_desktop { tr("Clean") } else { tr("Desktop") };
    p.text(clean_label, RectF { x: plan.clean_rect.x + 24.0, w: plan.clean_rect.w - 28.0, ..plan.clean_rect }, &TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() });
    p.round_rect(plan.close_rect, 8.0, surface);
    p.icon('\u{E711}', plan.close_rect, 11.5, theme.subtext);

    p.round_rect(plan.search_rect, 9.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0E));
    p.round_rect_stroke(plan.search_rect, 9.0, 1.0, border);
    p.icon('\u{E721}', RectF { x: plan.search_rect.x + 4.0, w: 24.0, ..plan.search_rect }, 12.5, theme.subtext);
    let field_r = RectF { x: plan.search_rect.x + 28.0, y: plan.search_rect.y + 2.0, w: plan.search_rect.w - 56.0, h: plan.search_rect.h - 4.0 };
    view.query.draw(p, field_r, tr("Search Desktop apps & folders"), 12.5);
    if let Some(cr) = plan.clear_rect {
        p.icon('\u{E711}', cr, 10.0, theme.subtext);
    }

    p.push_clip(plan.body);
    let sec_st = TextStyle { size: 11.0, weight: 600, color: theme.subtext, ..TextStyle::default() };
    if let Some(y) = plan.folders_label_y {
        p.text(tr("Folders"), RectF { x: plan.body.x, y, w: plan.body.w, h: 16.0 }, &sec_st);
    }
    if let Some(y) = plan.files_label_y {
        p.text(tr("Desktop apps & files"), RectF { x: plan.body.x, y, w: plan.body.w, h: 16.0 }, &sec_st);
    }
    for slot in &plan.slots {
        if slot.rect.y + slot.rect.h < plan.body.y || slot.rect.y > plan.body.y + plan.body.h {
            continue;
        }
        let entry = view.entries[slot.idx];
        paint_entry(p, theme, entry, slot, view.layout, view.icons.get(&entry.path).and_then(|o| o.as_ref()));
    }
    if view.entries.is_empty() {
        let msg = if view.query.text.is_empty() { tr("Desktop is empty") } else { tr("No matching Desktop items") };
        p.text(msg, plan.body, &TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    }
    if plan.max_scroll > 0.0 {
        let ratio = (plan.body.h / (plan.body.h + plan.max_scroll)).clamp(0.15, 1.0);
        let th = (plan.body.h * ratio).max(24.0);
        let ty = plan.body.y + (view.scroll / plan.max_scroll).clamp(0.0, 1.0) * (plan.body.h - th);
        p.round_rect(RectF { x: size.0 - 7.0, y: ty, w: 3.0, h: th }, 1.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x38));
    }
    p.pop_clip();

    let (mut hits, max_scroll) = build_hits(size, view.layout, view.in_subfolder, !view.query.text.is_empty(), view.entries, view.scroll);
    if let Some(menu) = view.open_with {
        paint_open_with(p, theme, size, menu, view.hover, &mut hits);
    } else if let Some(ql) = view.quick_look {
        paint_quick_look(p, theme, size, ql, view.hover, &mut hits);
    }
    let hover_rect = if view.open_with.is_some() || view.quick_look.is_some() { None } else { view.hover.and_then(|h| hits.iter().rev().find(|(_, hit)| hit == h)).map(|(r, _)| *r) };
    ModalFrame { hits, max_scroll, hover_rect }
}

fn paint_entry(p: &mut Painter, theme: &Theme, entry: &DesktopEntry, slot: &ItemSlot, layout: AppsLayout, bmp: Option<&ID2D1Bitmap1>) {
    let card_fill = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0C);
    let card_stroke = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14);
    p.round_rect(slot.rect, 10.0, card_fill);
    p.round_rect_stroke(slot.rect, 10.0, 1.0, card_stroke);

    if !slot.is_dir && layout == AppsLayout::Modal {
        let icon_r = RectF { x: slot.rect.x + (slot.rect.w - 32.0) / 2.0, y: slot.rect.y + 12.0, w: 32.0, h: 32.0 };
        match bmp {
            Some(b) => p.scaled_image(b, icon_r),
            None => p.icon('\u{E7C3}', icon_r, 24.0, theme.subtext),
        }
        let text_r = RectF { x: slot.rect.x + 6.0, y: slot.rect.y + 48.0, w: slot.rect.w - 12.0, h: 30.0 };
        let st = TextStyle { size: 11.2, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(&entry.name, text_r, &st);
        return;
    }

    let icon_r = RectF { x: slot.rect.x + 10.0, y: slot.rect.y + (slot.rect.h - 20.0) / 2.0, w: 20.0, h: 20.0 };
    match bmp {
        Some(b) => p.scaled_image(b, icon_r),
        None => p.icon(if slot.is_dir { '\u{E8B7}' } else { '\u{E7C3}' }, icon_r, 16.0, if slot.is_dir { theme.accent } else { theme.subtext }),
    }
    let right_pad = if slot.is_dir { 22.0 } else { 10.0 };
    let text_r = RectF { x: icon_r.x + 28.0, y: slot.rect.y, w: (slot.rect.w - 38.0 - right_pad).max(20.0), h: slot.rect.h };
    p.text(&entry.name, text_r, &TextStyle { size: 12.0, color: theme.text, ..TextStyle::default() });
    if slot.is_dir {
        p.icon('\u{E76C}', RectF { x: slot.rect.x + slot.rect.w - 22.0, y: slot.rect.y, w: 16.0, h: slot.rect.h }, 10.0, theme.subtext);
    }
}
