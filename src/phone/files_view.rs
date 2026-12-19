//! `Phone -> Files` view: scope chips, folder drill-down breadcrumbs, filter input, and batch pull.

use super::panel::{PhoneAction, PhonePanel};
use super::protocol::BrowseScope;
use super::render::human_bytes;
use crate::config::Rgba;
use crate::i18n::{k, tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) fn draw_files(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let scopes = [
        (BrowseScope::Recent, k!("Recent")),
        (BrowseScope::Downloads, k!("Downloads")),
        (BrowseScope::Photos, k!("Photos")),
        (BrowseScope::Documents, k!("Docs")),
    ];
    let mut x = r.x;
    for (sc, label) in scopes {
        let b = RectF { x, y: r.y, w: 80.0, h: 24.0 };
        let bg = if state.scope == sc { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x42) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12) };
        p.round_rect(b, 8.0, bg);
        p.text(tr(label), b, &TextStyle { size: 11.0, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: b, action: Action::Phone(PhoneAction::Browse(sc)), drag: false });
        x += 84.0;
    }
    let shelf_btn = RectF { x: r.x + r.w - 106.0, y: r.y, w: 106.0, h: 24.0 };
    p.round_rect(shelf_btn, 8.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x38));
    p.text(tr("Push Shelf"), shelf_btn, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(HitRegion { rect: shelf_btn, action: Action::Phone(PhoneAction::PushShelf), drag: false });

    let sub_y = r.y + 28.0;
    let mut sx = r.x;
    if !state.folder_stack.is_empty() {
        let back = RectF { x: sx, y: sub_y, w: 68.0, h: 22.0 };
        p.round_rect(back, 6.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
        p.text(tr("Up"), back, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: back, action: Action::Phone(PhoneAction::FolderUp), drag: false });
        sx += 74.0;
    }
    let act_w = 104.0;
    let filt_w = (r.x + r.w - sx - act_w - 8.0).max(90.0);
    let filt_r = RectF { x: sx, y: sub_y, w: filt_w, h: 22.0 };
    let hint = if state.folder_label.is_empty() { tr("Filter files…").into() } else { trf("Filter {}…", &[&state.folder_label]) };
    state.filter.draw_bar(p, filt_r, &hint, None);
    hits.push(HitRegion { rect: filt_r, action: Action::Phone(PhoneAction::FocusFilter), drag: false });

    let act_r = RectF { x: r.x + r.w - act_w, y: sub_y, w: act_w, h: 22.0 };
    let n_sel = state.selected.len();
    if n_sel > 0 {
        p.round_rect(act_r, 6.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x52));
        p.text(&trf("Pull ({})", &[&n_sel]), act_r, &TextStyle { size: 10.5, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: act_r, action: Action::Phone(PhoneAction::PullSelected), drag: false });
    } else {
        p.round_rect(act_r, 6.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
        p.text(tr("Select all"), act_r, &TextStyle { size: 10.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: act_r, action: Action::Phone(PhoneAction::SelectAllFiles), drag: false });
    }

    let q = state.filter.text.trim().to_lowercase();
    let list_r = RectF { y: sub_y + 26.0, h: (r.h - 68.0).max(0.0), ..r };
    p.push_clip(list_r);
    let shown: Vec<_> = state.entries.iter().filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q)).collect();
    if shown.is_empty() {
        p.text(tr("No phone files listed yet"), list_r, &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    } else {
        let mut y = list_r.y - state.scroll;
        for e in shown {
            if y + 28.0 >= list_r.y && y <= list_r.y + list_r.h {
                let row = RectF { x: list_r.x, y, w: list_r.w, h: 26.0 };
                p.round_rect(row, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0E));
                if e.is_dir {
                    p.icon('\u{E8B7}', RectF { x: row.x + 6.0, y: row.y + 4.0, w: 18.0, h: 18.0 }, 13.0, theme.accent);
                    p.text(&e.name, RectF { x: row.x + 28.0, y: row.y + 4.0, w: row.w - 94.0, h: 18.0 }, &TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() });
                    let open_r = RectF { x: row.x + row.w - 58.0, y: row.y + 3.0, w: 52.0, h: 20.0 };
                    p.round_rect(open_r, 6.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1A));
                    p.text(tr("Open"), open_r, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                    hits.push(HitRegion { rect: row, action: Action::Phone(PhoneAction::OpenFolder { id: e.id.clone(), name: e.name.clone() }), drag: false });
                } else {
                    let chk_r = RectF { x: row.x + 6.0, y: row.y + 4.0, w: 18.0, h: 18.0 };
                    let sel = state.selected.contains(&e.id);
                    p.round_rect(chk_r, 4.0, if sel { theme.accent } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18) });
                    if sel {
                        p.icon('\u{E73E}', chk_r, 11.0, Rgba(0x0B, 0x10, 0x20, 0xFF));
                    }
                    hits.push(HitRegion { rect: RectF { x: row.x, y: row.y, w: 28.0, h: row.h }, action: Action::Phone(PhoneAction::ToggleSelect(e.id.clone())), drag: false });
                    p.text(&e.name, RectF { x: row.x + 28.0, y: row.y + 4.0, w: row.w - 150.0, h: 18.0 }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
                    p.text(&human_bytes(e.size), RectF { x: row.x + row.w - 118.0, y: row.y + 4.0, w: 58.0, h: 18.0 }, &TextStyle { size: 10.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() });
                    let open_r = RectF { x: row.x + row.w - 54.0, y: row.y + 3.0, w: 48.0, h: 20.0 };
                    p.round_rect(open_r, 6.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45));
                    p.text(tr("Open"), open_r, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                    hits.push(HitRegion { rect: open_r, action: Action::Phone(PhoneAction::PullOpen { id: e.id.clone(), name: e.name.clone(), size: e.size }), drag: false });
                }
            }
            y += 30.0;
        }
    }
    p.pop_clip();
}
