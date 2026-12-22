//! Left sidebar for the Island Notes tab: live search, folder filter pills, and scrollable note titles.

use super::panel::NoteAction;
use super::store::{NoteFilter, NotesStore};
use super::{FOLDERS, Note};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const LIST_W: f32 = 178.0;
const ROW_H: f32 = 30.0;
const ROW_GAP: f32 = 3.0;
const WHEEL_STEP: f32 = 33.0;

pub fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_sidebar(
    p: &mut Painter,
    r: RectF,
    store: &NotesStore,
    search: &Field,
    scroll: &mut f32,
    list_out: &mut RectF,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    // 1. "+ New note" + "Desktop" launcher split row.
    let new_w = (r.w - 36.0).max(80.0);
    let new_r = RectF { w: new_w, h: 28.0, ..r };
    let desk_r = RectF { x: r.x + new_w + 4.0, w: 32.0, h: 28.0, ..r };
    p.round_rect(new_r, 14.0, faint(theme.text, 0x1C));
    p.icon('\u{E710}', RectF { x: new_r.x + 9.0, w: 14.0, ..new_r }, 10.5, theme.accent);
    p.text(
        if store.is_full() { tr("No more fit") } else { tr("New note") },
        RectF { x: new_r.x + 28.0, w: new_r.w - 32.0, ..new_r },
        &TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() },
    );
    p.round_rect(desk_r, 14.0, faint(theme.accent, 0x26));
    p.icon('\u{E8B7}', desk_r, 12.5, theme.accent);
    hits.push(HitRegion { rect: new_r, action: Action::Note(NoteAction::New), drag: false });
    hits.push(HitRegion { rect: desk_r, action: Action::Note(NoteAction::OpenDesktop), drag: false });

    // 2. Live search box.
    let srch = RectF { y: r.y + 33.0, h: 24.0, ..r };
    p.round_rect(srch, 12.0, faint(theme.text, if search.active() { 0x24 } else { 0x14 }));
    p.icon('\u{E721}', RectF { x: srch.x + 8.0, w: 14.0, ..srch }, 10.0, theme.subtext);
    search.draw(p, RectF { x: srch.x + 25.0, w: srch.w - 31.0, ..srch }, tr("Filter notes…"), 11.0);
    hits.push(HitRegion { rect: srch, action: Action::Note(NoteAction::FocusSearch), drag: false });

    // 3. Compact folder filter strip (`All`, `Work`, `Code`, `Trash`).
    let filt_y = srch.y + 28.0;
    let chips: [(NoteFilter, String); 4] = [
        (NoteFilter::All, tr("All").into()),
        (NoteFilter::Folder(FOLDERS[1].into()), tr(FOLDERS[1]).into()),
        (NoteFilter::Folder(FOLDERS[2].into()), tr(FOLDERS[2]).into()),
        (NoteFilter::Trash, tr("Trash").into()),
    ];
    let mut cx = r.x;
    let cst = TextStyle { size: 10.0, weight: 600, align: Align::Center, ..TextStyle::default() };
    for (filt, label) in chips {
        let w = (p.text_width(&label, &cst).ceil() + 10.0).max(34.0);
        if cx + w > r.x + r.w { break; }
        let cr = RectF { x: cx, y: filt_y, w, h: 19.0 };
        let on = store.filter == filt;
        p.round_rect(cr, 9.5, faint(if on { theme.accent } else { theme.text }, if on { 0x38 } else { 0x10 }));
        p.text(&label, cr, &TextStyle { color: if on { theme.text } else { theme.subtext }, ..cst });
        hits.push(HitRegion { rect: cr, action: Action::Note(NoteAction::SetFilter(filt)), drag: false });
        cx += w + 3.0;
    }

    // 4. Filtered scrollable list.
    let list = RectF { y: filt_y + 24.0, h: (r.y + r.h - (filt_y + 24.0)).max(20.0), ..r };
    *list_out = list;
    let indices = store.filtered_indices(&search.text);
    let all = (indices.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP).max(0.0);
    *scroll = scroll.min(all - list.h).max(0.0);
    crate::ui::scroll::report(list, *scroll, all, false, WHEEL_STEP);

    p.push_clip(list);
    if indices.is_empty() {
        p.text(tr("No matching notes"), RectF { h: 24.0, ..list }, &TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    }
    for (slot, &i) in indices.iter().enumerate() {
        let n: &Note = &store.notes[i];
        let row = RectF { y: list.y + slot as f32 * (ROW_H + ROW_GAP) - *scroll, h: ROW_H, ..list };
        if row.y + row.h <= list.y || row.y >= list.y + list.h { continue; }
        let on = i == store.open;
        if on { p.round_rect(row, 9.0, faint(theme.text, 0x1C)); }
        let acc = n.color.accent(theme.accent);
        p.circle(row.x + 9.0, row.y + row.h * 0.5, 3.0, acc);
        let pin_w = if n.pinned { 16.0 } else { 0.0 };
        if n.pinned { p.icon('\u{E718}', RectF { x: row.x + row.w - 18.0, w: 14.0, ..row }, 9.5, theme.accent); }
        p.text(
            n.title(),
            RectF { x: row.x + 17.0, w: row.w - 22.0 - pin_w, ..row },
            &TextStyle { size: 12.0, weight: if on { 600 } else { 400 }, color: if on { theme.text } else { theme.subtext }, ellipsis: true, ..TextStyle::default() },
        );
        let top = row.y.max(list.y);
        let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
        hits.push(HitRegion { rect: seen, action: Action::Note(NoteAction::Open(i)), drag: false });
    }
    p.pop_clip();
}
