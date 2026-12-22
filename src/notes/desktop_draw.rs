//! Direct2D rendering for the Centered Desktop Notes Folder Modal grid & folder targets.
//! Uses Segoe MDL2 / Fluent icons only (zero emojis).

use super::desktop_editor::{draw_dashed_rect, draw_drag_ghost, draw_editor_view};
use super::store::{NoteFilter, NotesStore};
use super::{Note, NoteColor};
use crate::clipboard::panel::{now_unix_ms, relative_time};
use crate::config::{Backdrop, BarStyleSpec, Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::TextBox;

pub const MODAL_W: f32 = 740.0;
pub const MODAL_H: f32 = 472.0;

const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const MINT: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum DeskAction {
    Close,
    FocusSearch,
    NewNote,
    SelectFolder(String),
    BackToFolders,
    EditCard(u64),
    DeleteCard(u64),
    RestoreCard(u64),
    PinCard(u64),
    SetFolder(String),
    SetColor(NoteColor),
    InsertCheck,
    ToggleCheck(usize),
    CopyOpen,
    ExportOpen,
}

#[derive(Clone, Debug)]
pub struct DeskHit {
    pub rect: RectF,
    pub action: DeskAction,
}

#[derive(Clone, Copy, Debug)]
pub struct DragVisual<'a> {
    pub note_id: u64,
    pub title: &'a str,
    pub cursor: (f32, f32),
    pub hover_folder: Option<&'a str>,
    pub accent: Rgba,
}

pub struct DrawOut {
    pub hits: Vec<DeskHit>,
    pub grid: RectF,
    pub content_h: f32,
    pub folder_drops: Vec<(RectF, String)>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn folder_accent(name: &str, fallback: Rgba) -> Rgba {
    match name {
        "Work" => Rgba(0x38, 0xBD, 0xF8, 0xFF),
        "Code" => Rgba(0x34, 0xD3, 0x99, 0xFF),
        "Ideas" => Rgba(0xF5, 0x9E, 0x0B, 0xFF),
        "Trash" => DANGER,
        _ => fallback,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_modal(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    spec: BarStyleSpec,
    rad: f32,
    store: &NotesStore,
    search: &Field,
    editing: Option<u64>,
    editor: &mut TextBox,
    scroll: f32,
    copied_until: u64,
    exported_until: u64,
    drag: Option<DragVisual<'_>>,
) -> DrawOut {
    let mut hits = Vec::new();
    let mut folder_drops = Vec::new();
    let dark = theme.text.0 > 128;
    let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, if theme.backdrop == Backdrop::Solid { 0xFF } else { theme.tint.3.max(0xCE) });
    if cfg!(test) { p.round_rect(full, rad, fill); }
    p.sheen(full, rad, if dark { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { theme.text }, spec.sheen_alpha.max(20));
    p.round_rect_stroke(full, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x26 } else { 0x55 })));

    let head = RectF { x: full.x + 18.0, y: full.y + 14.0, w: full.w - 36.0, h: 32.0 };
    p.icon('\u{E8B7}', RectF { w: 22.0, ..head }, 17.0, theme.accent);
    p.text(tr("Notes & Folders"), RectF { x: head.x + 28.0, w: 170.0, ..head }, &TextStyle { size: 15.0, weight: 700, color: theme.text, ..TextStyle::default() });

    let cls = RectF { x: head.x + head.w - 32.0, w: 32.0, ..head };
    p.round_rect(cls, 16.0, faint(theme.text, 0x16));
    p.icon('\u{E711}', cls, 12.0, theme.text);
    hits.push(DeskHit { rect: cls, action: DeskAction::Close });

    let new_r = RectF { x: cls.x - 104.0, w: 96.0, ..head };
    p.round_rect(new_r, 16.0, faint(theme.accent, 0x38));
    p.icon('\u{E710}', RectF { x: new_r.x + 10.0, w: 14.0, ..new_r }, 11.0, theme.text);
    p.text(tr("New"), RectF { x: new_r.x + 26.0, w: new_r.w - 32.0, ..new_r }, &TextStyle { size: 12.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(DeskHit { rect: new_r, action: DeskAction::NewNote });

    let srch = RectF { x: head.x + 206.0, w: (new_r.x - head.x - 216.0).max(120.0), ..head };
    p.round_rect(srch, 16.0, faint(theme.text, if search.active() { 0x24 } else { 0x14 }));
    p.icon('\u{E721}', RectF { x: srch.x + 10.0, w: 16.0, ..srch }, 11.5, theme.subtext);
    search.draw(p, RectF { x: srch.x + 30.0, w: srch.w - 38.0, ..srch }, tr("Search saved notes…"), 12.0);
    hits.push(DeskHit { rect: srch, action: DeskAction::FocusSearch });

    let body = RectF { x: full.x + 18.0, y: head.y + 44.0, w: full.w - 36.0, h: full.h - 70.0 };
    if let Some(id) = editing && let Some(note) = store.notes.iter().find(|n| n.id == id) {
        draw_editor_view(p, body, theme, store, note, editor, copied_until, exported_until, &mut hits);
        return DrawOut { hits, grid: body, content_h: 0.0, folder_drops };
    }

    let counts = store.folder_counts();
    let (cols, gap, f_h) = (counts.len().max(1) as f32, 8.0, 68.0);
    let fw = (body.w - gap * (cols - 1.0)) / cols;
    for (idx, (fname, count)) in counts.iter().enumerate() {
        let fr = RectF { x: body.x + idx as f32 * (fw + gap), y: body.y, w: fw, h: f_h };
        let active = match (&store.filter, fname.as_str()) {
            (NoteFilter::All, "All") | (NoteFilter::Trash, "Trash") => true,
            (NoteFilter::Folder(cur), name) => cur.eq_ignore_ascii_case(name),
            _ => false,
        };
        let is_target = fname != "All";
        let hovered = drag.is_some_and(|d| d.hover_folder == Some(fname.as_str())) && is_target;
        let acc = folder_accent(fname, theme.accent);
        p.round_rect(fr, 12.0, faint(if active || hovered { acc } else { theme.text }, if hovered { 0x42 } else if active { 0x30 } else { 0x12 }));
        if hovered {
            p.round_rect_stroke(fr, 12.0, 1.5, acc);
            draw_dashed_rect(p, fr.inset(3.0), 1.2, acc);
        } else if drag.is_some() && is_target {
            draw_dashed_rect(p, fr, 1.0, faint(acc, 0x60));
        } else if active {
            p.round_rect_stroke(fr, 12.0, 1.2, acc);
        }
        p.icon(if fname == "Trash" { '\u{E74D}' } else { '\u{E8B7}' }, RectF { x: fr.x + 10.0, y: fr.y + 10.0, w: 22.0, h: 22.0 }, 17.5, acc);
        p.text(&count.to_string(), RectF { x: fr.x + fw - 36.0, y: fr.y + 11.0, w: 26.0, h: 18.0 }, &TextStyle { size: 12.0, weight: 700, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() });
        let lbl = if hovered { tr("Drop to move") } else { tr(fname) };
        p.text(lbl, RectF { x: fr.x + 8.0, y: fr.y + 39.0, w: fw - 16.0, h: 20.0 }, &TextStyle { size: if hovered { 10.5 } else { 12.0 }, weight: 700, color: if hovered { acc } else { theme.text }, ellipsis: true, ..TextStyle::default() });
        hits.push(DeskHit { rect: fr, action: DeskAction::SelectFolder(fname.clone()) });
        if is_target { folder_drops.push((fr, fname.clone())); }
    }

    let grid = RectF { y: body.y + f_h + 12.0, h: body.h - f_h - 12.0, ..body };
    let mut indices = store.filtered_indices(&search.text);
    indices.retain(|&i| !store.notes[i].is_blank());
    if indices.is_empty() {
        p.text(tr("No saved notes in this folder"), RectF { h: 32.0, ..grid }, &TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        if let Some(d) = drag { draw_drag_ghost(p, theme, full, d); }
        return DrawOut { hits, grid, content_h: 0.0, folder_drops };
    }

    let (cw, ch, cg) = ((grid.w - 10.0) * 0.5, 96.0, 10.0);
    let content_h = (indices.len().div_ceil(2) as f32 * (ch + cg) - cg).max(0.0);
    let now = now_unix_ms();
    p.push_clip(grid);
    for (slot, &idx) in indices.iter().enumerate() {
        let n: &Note = &store.notes[idx];
        let (col, row_i) = (slot % 2, slot / 2);
        let cr = RectF { x: grid.x + col as f32 * (cw + 10.0), y: grid.y + row_i as f32 * (ch + cg) - scroll, w: cw, h: ch };
        if cr.y + cr.h <= grid.y || cr.y >= grid.y + grid.h { continue; }
        let dragging = drag.is_some_and(|d| d.note_id == n.id);
        let acc = n.color.accent(theme.accent);
        p.round_rect(cr, 12.0, faint(theme.text, if dragging { 0x0A } else { 0x12 }));
        if dragging { draw_dashed_rect(p, cr, 1.0, faint(acc, 0x70)); }
        p.round_rect(RectF { x: cr.x + 8.0, y: cr.y + 12.0, w: 3.5, h: cr.h - 24.0 }, 1.8, faint(acc, if dragging { 0x55 } else { 0xFF }));
        p.text(n.title(), RectF { x: cr.x + 18.0, y: cr.y + 10.0, w: cr.w - 108.0, h: 20.0 }, &TextStyle { size: 13.0, weight: 700, color: faint(theme.text, if dragging { 0x77 } else { 0xFF }), ellipsis: true, ..TextStyle::default() });
        p.text(n.preview(), RectF { x: cr.x + 18.0, y: cr.y + 32.0, w: cr.w - 28.0, h: 32.0 }, &TextStyle { size: 11.5, color: faint(theme.subtext, if dragging { 0x66 } else { 0xFF }), ellipsis: true, ..TextStyle::default() });
        let meta = format!("{} · {}", tr(n.folder_name()), relative_time(now, n.at_ms));
        p.text(&meta, RectF { x: cr.x + 18.0, y: cr.y + 68.0, w: cr.w - 110.0, h: 18.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });

        let clip_btn = |r: RectF| {
            let t = r.y.max(grid.y);
            RectF { y: t, h: ((r.y + r.h).min(grid.y + grid.h) - t).max(0.0), ..r }
        };
        let b_del = RectF { x: cr.x + cr.w - 30.0, y: cr.y + 8.0, w: 24.0, h: 24.0 };
        let b_edit = RectF { x: b_del.x - 26.0, y: cr.y + 8.0, w: 24.0, h: 24.0 };
        let b_aux = RectF { x: b_edit.x - 26.0, y: cr.y + 8.0, w: 24.0, h: 24.0 };
        if n.is_trashed() {
            p.icon('\u{E777}', b_aux, 11.5, MINT);
            hits.push(DeskHit { rect: clip_btn(b_aux), action: DeskAction::RestoreCard(n.id) });
        } else {
            p.icon('\u{E718}', b_aux, 11.0, if n.pinned { theme.accent } else { theme.subtext });
            hits.push(DeskHit { rect: clip_btn(b_aux), action: DeskAction::PinCard(n.id) });
        }
        p.icon('\u{E70F}', b_edit, 11.0, theme.text);
        p.icon('\u{E74D}', b_del, 11.0, DANGER);
        hits.push(DeskHit { rect: clip_btn(RectF { w: b_aux.x - cr.x, ..cr }), action: DeskAction::EditCard(n.id) });
        hits.push(DeskHit { rect: clip_btn(b_edit), action: DeskAction::EditCard(n.id) });
        hits.push(DeskHit { rect: clip_btn(b_del), action: DeskAction::DeleteCard(n.id) });
    }
    p.pop_clip();
    if let Some(d) = drag { draw_drag_ghost(p, theme, full, d); }
    DrawOut { hits, grid, content_h, folder_drops }
}
