//! Direct2D rendering for the Centered Desktop Notes Folder Modal (Folder icons, saved note cards, and editor).
//! Uses Segoe MDL2 / Fluent icons only (zero emojis).

use super::store::{NoteFilter, NotesStore};
use super::{FOLDERS, Note, NoteColor};
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, relative_time, tick_ms};
use crate::config::{Backdrop, BarStyleSpec, Rgba, Theme};
use crate::i18n::{tr, trf};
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
    CopyOpen,
    ExportOpen,
}

#[derive(Clone, Debug)]
pub struct DeskHit {
    pub rect: RectF,
    pub action: DeskAction,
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
) -> (Vec<DeskHit>, RectF, f32) {
    let mut hits = Vec::new();
    let dark = theme.text.0 > 128;
    let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, if theme.backdrop == Backdrop::Solid { 0xFF } else { theme.tint.3.max(0xCE) });
    if cfg!(test) { p.round_rect(full, rad, fill); }
    p.sheen(full, rad, if dark { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { theme.text }, spec.sheen_alpha.max(20));
    p.round_rect_stroke(full, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x26 } else { 0x55 })));

    // Header bar.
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
        return (hits, body, 0.0);
    }

    // Folder Icon Grid Strip.
    let counts = store.folder_counts();
    let cols = counts.len().max(1) as f32;
    let gap = 8.0;
    let fw = (body.w - gap * (cols - 1.0)) / cols;
    let f_h = 68.0;
    for (idx, (fname, count)) in counts.iter().enumerate() {
        let fr = RectF { x: body.x + idx as f32 * (fw + gap), y: body.y, w: fw, h: f_h };
        let active = match (&store.filter, fname.as_str()) {
            (NoteFilter::All, "All") | (NoteFilter::Trash, "Trash") => true,
            (NoteFilter::Folder(cur), name) => cur.eq_ignore_ascii_case(name),
            _ => false,
        };
        let acc = folder_accent(fname, theme.accent);
        p.round_rect(fr, 12.0, faint(if active { acc } else { theme.text }, if active { 0x30 } else { 0x12 }));
        if active { p.round_rect_stroke(fr, 12.0, 1.2, acc); }
        let glyph = if fname == "Trash" { '\u{E74D}' } else { '\u{E8B7}' };
        p.icon(glyph, RectF { x: fr.x + 10.0, y: fr.y + 10.0, w: 22.0, h: 22.0 }, 17.5, acc);
        p.text(&count.to_string(), RectF { x: fr.x + fw - 36.0, y: fr.y + 11.0, w: 26.0, h: 18.0 }, &TextStyle { size: 12.0, weight: 700, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() });
        p.text(tr(fname), RectF { x: fr.x + 10.0, y: fr.y + 39.0, w: fw - 20.0, h: 20.0 }, &TextStyle { size: 12.0, weight: 700, color: theme.text, ..TextStyle::default() });
        hits.push(DeskHit { rect: fr, action: DeskAction::SelectFolder(fname.clone()) });
    }

    // Saved Notes Card Grid below Folders.
    let grid = RectF { y: body.y + f_h + 12.0, h: body.h - f_h - 12.0, ..body };
    let mut indices = store.filtered_indices(&search.text);
    indices.retain(|&i| !store.notes[i].is_blank());
    if indices.is_empty() {
        p.text(tr("No saved notes in this folder"), RectF { h: 32.0, ..grid }, &TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        return (hits, grid, 0.0);
    }

    let (cw, ch, cg) = ((grid.w - 10.0) * 0.5, 96.0, 10.0);
    let total_rows = indices.len().div_ceil(2);
    let content_h = (total_rows as f32 * (ch + cg) - cg).max(0.0);
    let now = now_unix_ms();
    p.push_clip(grid);
    for (slot, &idx) in indices.iter().enumerate() {
        let n: &Note = &store.notes[idx];
        let (col, row_i) = (slot % 2, slot / 2);
        let cr = RectF { x: grid.x + col as f32 * (cw + 10.0), y: grid.y + row_i as f32 * (ch + cg) - scroll, w: cw, h: ch };
        if cr.y + cr.h <= grid.y || cr.y >= grid.y + grid.h { continue; }
        let acc = n.color.accent(theme.accent);
        p.round_rect(cr, 12.0, faint(theme.text, 0x12));
        p.round_rect(RectF { x: cr.x + 8.0, y: cr.y + 12.0, w: 3.5, h: cr.h - 24.0 }, 1.8, acc);
        p.text(n.title(), RectF { x: cr.x + 18.0, y: cr.y + 10.0, w: cr.w - 108.0, h: 20.0 }, &TextStyle { size: 13.0, weight: 700, color: theme.text, ellipsis: true, ..TextStyle::default() });
        p.text(n.preview(), RectF { x: cr.x + 18.0, y: cr.y + 32.0, w: cr.w - 28.0, h: 32.0 }, &TextStyle { size: 11.5, color: theme.subtext, ellipsis: true, ..TextStyle::default() });
        let meta = format!("{} · {}", tr(n.folder_name()), relative_time(now, n.at_ms));
        p.text(&meta, RectF { x: cr.x + 18.0, y: cr.y + 68.0, w: cr.w - 110.0, h: 18.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });

        // Top-right card action buttons: Pin/Restore, Edit, Delete.
        let clip_btn = |r: RectF| {
            let t = r.y.max(grid.y);
            let b = (r.y + r.h).min(grid.y + grid.h);
            RectF { y: t, h: (b - t).max(0.0), ..r }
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
    (hits, grid, content_h)
}

#[allow(clippy::too_many_arguments)]
fn draw_editor_view(
    p: &mut Painter,
    r: RectF,
    theme: &Theme,
    store: &NotesStore,
    note: &Note,
    editor: &mut TextBox,
    copied_until: u64,
    exported_until: u64,
    hits: &mut Vec<DeskHit>,
) {
    let top = RectF { h: 28.0, ..r };
    let back = RectF { w: 96.0, ..top };
    p.round_rect(back, 14.0, faint(theme.text, 0x16));
    p.icon('\u{E72B}', RectF { x: back.x + 8.0, w: 14.0, ..back }, 11.0, theme.text);
    p.text(tr("Folders"), RectF { x: back.x + 26.0, w: back.w - 32.0, ..back }, &TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() });
    hits.push(DeskHit { rect: back, action: DeskAction::BackToFolders });

    let mut fx = back.x + back.w + 8.0;
    for f in FOLDERS {
        let on = note.folder_name().eq_ignore_ascii_case(f);
        let fr = RectF { x: fx, w: 58.0, ..top };
        p.round_rect(fr, 14.0, faint(if on { theme.accent } else { theme.text }, if on { 0x34 } else { 0x10 }));
        p.text(tr(f), fr, &TextStyle { size: 10.5, weight: 600, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
        hits.push(DeskHit { rect: fr, action: DeskAction::SetFolder(f.into()) });
        fx += 62.0;
    }

    for (ci, col) in NoteColor::ALL.iter().enumerate() {
        let cr = RectF { x: fx + 4.0 + ci as f32 * 18.0, y: top.y + 5.0, w: 16.0, h: 16.0 };
        let c = col.accent(theme.accent);
        p.circle(cr.x + 8.0, cr.y + 8.0, if note.color == *col { 6.5 } else { 4.5 }, c);
        hits.push(DeskHit { rect: cr, action: DeskAction::SetColor(*col) });
    }

    let mut rx = top.x + top.w;
    let act_btn = |x: f32| RectF { x, w: 28.0, ..top };
    let del_r = act_btn(rx - 28.0);
    if clear_confirmed(store.delete_armed, tick_ms()) {
        let b = RectF { x: rx - 76.0, w: 76.0, ..top };
        p.round_rect(b, 14.0, faint(DANGER, 0x33));
        p.text(tr("Confirm?"), b, &TextStyle { size: 10.5, weight: 700, color: DANGER, align: Align::Center, ..TextStyle::default() });
        hits.push(DeskHit { rect: b, action: DeskAction::DeleteCard(note.id) });
        rx -= 80.0;
    } else {
        p.icon('\u{E74D}', del_r, 12.0, DANGER);
        hits.push(DeskHit { rect: del_r, action: DeskAction::DeleteCard(note.id) });
        rx -= 30.0;
    }
    if note.is_trashed() {
        let rst = RectF { x: rx - 62.0, w: 58.0, ..top };
        p.round_rect(rst, 14.0, faint(MINT, 0x2E));
        p.text(tr("Restore"), rst, &TextStyle { size: 10.5, weight: 600, color: MINT, align: Align::Center, ..TextStyle::default() });
        hits.push(DeskHit { rect: rst, action: DeskAction::RestoreCard(note.id) });
        rx -= 66.0;
    } else {
        let pin_r = act_btn(rx - 28.0);
        p.icon('\u{E718}', pin_r, 12.0, if note.pinned { theme.accent } else { theme.subtext });
        hits.push(DeskHit { rect: pin_r, action: DeskAction::PinCard(note.id) });
        rx -= 30.0;
    }
    let exp_r = act_btn(rx - 28.0);
    p.icon('\u{E78C}', exp_r, 12.0, if tick_ms() < exported_until { MINT } else { theme.subtext });
    hits.push(DeskHit { rect: exp_r, action: DeskAction::ExportOpen });
    let cpy_r = act_btn(exp_r.x - 30.0);
    p.icon('\u{E8C8}', cpy_r, 12.0, if tick_ms() < copied_until { MINT } else { theme.subtext });
    hits.push(DeskHit { rect: cpy_r, action: DeskAction::CopyOpen });
    let chk_r = act_btn(cpy_r.x - 30.0);
    p.icon('\u{E73A}', chk_r, 12.0, theme.subtext);
    hits.push(DeskHit { rect: chk_r, action: DeskAction::InsertCheck });

    let ed_box = RectF { y: r.y + 38.0, h: r.h - 62.0, ..r };
    p.round_rect(ed_box, 12.0, faint(theme.text, 0x14));
    editor.draw(p, ed_box.inset(12.0), tr("Write something down…"), 13.5);
    p.text(&trf("{} words · {} lines", &[&note.word_count(), &note.line_count()]), RectF { y: r.y + r.h - 18.0, h: 18.0, ..r }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
}
