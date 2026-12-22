//! Direct2D rendering helpers for the Notes Desktop Modal editor view, dashed drop outlines,
//! and cursor-following drag ghost badge (Segoe MDL2 / Fluent icons only, zero emojis).

use windows::Foundation::Numerics::Vector2;

use super::desktop_check::{draw_checklist_strip, parse_tasks, strip_height};
use super::desktop_draw::{DeskAction, DeskHit, DragVisual};
use super::store::NotesStore;
use super::{FOLDERS, Note, NoteColor};
use crate::clipboard::panel::{clear_confirmed, tick_ms};
use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::TextBox;

const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const MINT: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub(super) fn draw_dashed_rect(p: &mut Painter, r: RectF, width: f32, c: Rgba) {
    let (dash, gap) = (6.0, 4.0);
    let (x0, y0, x1, y1) = (r.x + 2.0, r.y + 2.0, r.x + r.w - 2.0, r.y + r.h - 2.0);
    let mut x = x0;
    while x < x1 {
        let nx = (x + dash).min(x1);
        p.line(Vector2 { x, y: y0 }, Vector2 { x: nx, y: y0 }, width, c);
        p.line(Vector2 { x, y: y1 }, Vector2 { x: nx, y: y1 }, width, c);
        x += dash + gap;
    }
    let mut y = y0;
    while y < y1 {
        let ny = (y + dash).min(y1);
        p.line(Vector2 { x: x0, y }, Vector2 { x: x0, y: ny }, width, c);
        p.line(Vector2 { x: x1, y }, Vector2 { x: x1, y: ny }, width, c);
        y += dash + gap;
    }
}

pub(super) fn draw_drag_ghost(p: &mut Painter, theme: &Theme, full: RectF, drag: DragVisual<'_>) {
    let (w, h) = (186.0, 32.0);
    let x = (drag.cursor.0 + 12.0).clamp(full.x + 8.0, (full.x + full.w - w - 8.0).max(full.x + 8.0));
    let y = (drag.cursor.1 - 14.0).clamp(full.y + 8.0, (full.y + full.h - h - 8.0).max(full.y + 8.0));
    let r = RectF { x, y, w, h };
    let over_trash = drag.hover_folder == Some("Trash");
    let acc = if over_trash { DANGER } else { drag.accent };
    p.round_rect(r, 10.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xEE));
    p.round_rect_stroke(r, 10.0, 1.3, acc);
    p.icon(if over_trash { '\u{E74D}' } else { '\u{E8B7}' }, RectF { x: r.x + 6.0, w: 20.0, ..r }, 12.0, acc);
    p.text(
        drag.title,
        RectF { x: r.x + 28.0, w: r.w - 36.0, ..r },
        &TextStyle { size: 11.5, weight: 700, color: theme.text, ellipsis: true, ..TextStyle::default() },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_editor_view(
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
        p.circle(cr.x + 8.0, cr.y + 8.0, if note.color == *col { 6.5 } else { 4.5 }, col.accent(theme.accent));
        hits.push(DeskHit { rect: cr, action: DeskAction::SetColor(*col) });
    }

    let mut rx = top.x + top.w;
    let act_btn = |x: f32| RectF { x, w: 28.0, ..top };
    if clear_confirmed(store.delete_armed, tick_ms()) {
        let b = RectF { x: rx - 76.0, w: 76.0, ..top };
        p.round_rect(b, 14.0, faint(DANGER, 0x33));
        p.text(tr("Confirm?"), b, &TextStyle { size: 10.5, weight: 700, color: DANGER, align: Align::Center, ..TextStyle::default() });
        hits.push(DeskHit { rect: b, action: DeskAction::DeleteCard(note.id) });
        rx -= 80.0;
    } else {
        let del_r = act_btn(rx - 28.0);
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

    let summary = parse_tasks(editor.text());
    let strip_h = strip_height(&summary);
    let strip_gap = if strip_h > 0.0 { 8.0 } else { 0.0 };
    let ed_box = RectF { y: r.y + 38.0, h: (r.h - 62.0 - strip_h - strip_gap).max(96.0), ..r };
    p.round_rect(ed_box, 12.0, faint(theme.text, 0x14));
    editor.draw(p, ed_box.inset(12.0), tr("Write something down…"), 13.5);
    if strip_h > 0.0 {
        draw_checklist_strip(p, RectF { y: ed_box.y + ed_box.h + strip_gap, h: strip_h, ..r }, theme, &summary, hits);
    }
    p.text(&trf("{} words · {} lines", &[&note.word_count(), &note.line_count()]), RectF { y: r.y + r.h - 18.0, h: 18.0, ..r }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
}
