//! Right-column quick-settings tile grid and page indicator dots.

use super::super::service::ControlsState;
use super::cards::{GAP, GLYPH_CHEVRON, ON_ICON, fade};
use super::model::{TILES_PER_PAGE, TileKind, TileSpec, TileState, pages, present_first, tiles};
use super::{ControlsPanel, CtlAction};
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const TILE_RADIUS: f32 = 10.0;
pub(super) const LABEL_H: f32 = 20.0;
/// A quick tile's button is never taller than this, so a big island keeps
/// short, wide buttons like Windows' quick settings (#57).
pub(super) const TILE_BTN_MAX_H: f32 = 48.0;
/// Between the two rows of tiles (the label sits under each button).
const TILE_ROW_GAP: f32 = 6.0;
pub(super) const DOTS_W: f32 = 14.0;

impl ControlsPanel {
    pub(super) fn draw_tiles(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let all = present_first(tiles(st));
        let n_pages = pages(all.len());
        let grid = RectF { w: r.w - DOTS_W, ..r };
        let pos = self.page_scroll.unwrap_or(self.page.min(n_pages - 1) as f32 * r.h).clamp(0.0, (n_pages - 1) as f32 * r.h);
        let page = ((pos / r.h).round() as usize).min(n_pages - 1);
        self.page = page;
        let list_scrolls = (self.outputs_open || self.apps_open) && self.over_left;
        if n_pages > 1 && !list_scrolls {
            crate::ui::scroll::report_paged(grid, pos, n_pages as f32 * r.h, r.h);
        }
        let cells = tile_cells(r);
        let first_hit = hits.len();
        p.push_clip(grid);
        for k in 0..n_pages {
            let dy = k as f32 * r.h - pos;
            if dy.abs() >= r.h {
                continue;
            }
            for (t, cell) in all.iter().skip(k * TILES_PER_PAGE).take(TILES_PER_PAGE).zip(cells.iter()) {
                draw_tile(p, RectF { y: cell.y + dy, ..*cell }, t, hits);
            }
        }
        p.pop_clip();
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        hits.extend(tail.into_iter().filter(|h| h.rect.y + h.rect.h > grid.y && h.rect.y < grid.y + grid.h));
        if n_pages > 1 {
            let theme = p.theme.clone();
            let cx = r.x + r.w - DOTS_W / 2.0 + 2.0;
            let top = r.y + r.h / 2.0 - (n_pages as f32 * 14.0) / 2.0;
            for i in 0..n_pages {
                let cy = top + i as f32 * 14.0 + 7.0;
                let c = if i == page { theme.text } else { fade(theme.subtext, 0x66) };
                p.circle(cx, cy, if i == page { 3.5 } else { 3.0 }, c);
                let hit = RectF { x: cx - 7.0, y: cy - 7.0, w: 14.0, h: 14.0 };
                hits.push(HitRegion { rect: hit, action: Action::Ctl(CtlAction::Page(i)), drag: false });
            }
        }
    }
}

/// Where a page's six tiles go in `r`: three across, two down, centred top
/// to bottom, each a button with its label under it.
pub(super) fn tile_cells(r: RectF) -> Vec<RectF> {
    let gw = r.w - DOTS_W;
    let w = (gw - 2.0 * GAP) / 3.0;
    let btn = ((r.h - TILE_ROW_GAP) / 2.0 - LABEL_H).min(TILE_BTN_MAX_H);
    let h = btn + LABEL_H;
    let top = r.y + (r.h - 2.0 * h - TILE_ROW_GAP) / 2.0;
    (0..TILES_PER_PAGE)
        .map(|i| RectF { x: r.x + (i % 3) as f32 * (w + GAP), y: top + (i / 3) as f32 * (h + TILE_ROW_GAP), w, h })
        .collect()
}

/// A Windows-style tile: a rounded button (split for Wi-Fi and Bluetooth)
/// with its label underneath.
fn draw_tile(p: &mut Painter, cell: RectF, t: &TileSpec, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let btn = RectF { h: cell.h - LABEL_H, ..cell };
    let (bg, fg) = match t.state {
        TileState::On => (theme.accent, ON_ICON),
        TileState::Off => (fade(theme.text, 0x16), theme.text),
        TileState::Missing => (fade(theme.text, 0x08), fade(theme.subtext, 0x70)),
    };
    p.round_rect(btn, TILE_RADIUS, bg);
    let live = t.state != TileState::Missing;
    match t.kind {
        TileKind::Split => {
            let split_x = btn.x + (btn.w * 0.58).round();
            let left = RectF { w: split_x - btn.x, ..btn };
            let right = RectF { x: split_x, w: btn.x + btn.w - split_x, ..btn };
            p.icon(t.glyph, left, 14.0, fg);
            p.round_rect(RectF { x: split_x, y: btn.y + 8.0, w: 1.0, h: btn.h - 16.0 }, 0.5, fade(fg, 0x40));
            p.icon(GLYPH_CHEVRON, right, 11.0, fg);
            if live {
                hits.push(HitRegion { rect: left, action: Action::Ctl(CtlAction::Toggle(t.id)), drag: false });
                hits.push(HitRegion { rect: right, action: Action::Ctl(CtlAction::More(t.id)), drag: false });
            }
        }
        TileKind::Open(chevron) => {
            if chevron {
                p.icon(t.glyph, RectF { x: btn.x - 9.0, ..btn }, 14.0, fg);
                p.icon(GLYPH_CHEVRON, RectF { x: btn.x + 13.0, ..btn }, 10.0, fg);
            } else {
                p.icon(t.glyph, btn, 14.0, fg);
            }
            hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::More(t.id)), drag: false });
        }
        TileKind::Switch => {
            p.icon(t.glyph, btn, 14.0, fg);
            if live {
                hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::Toggle(t.id)), drag: false });
            }
        }
    }
    let label = TextStyle {
        size: 11.5,
        color: if live { theme.text } else { fade(theme.subtext, 0x90) },
        align: Align::Center,
        ..TextStyle::default()
    };
    p.text(&t.label, RectF { y: btn.y + btn.h + 2.0, h: LABEL_H - 2.0, ..cell }, &label);
}

/// Renders a live camera/microphone badge with quick mute hit inside the footer bar.
pub(super) fn draw_privacy_chip(
    p: &mut Painter,
    r: RectF,
    summary: &str,
    snap: &super::super::privacy::PrivacySnapshot,
    hits: &mut Vec<HitRegion>,
) {
    if r.w < 44.0 {
        return;
    }
    let theme = p.theme.clone();
    p.round_rect(r, r.h / 2.0, fade(theme.text, 0x16));
    let (mut cx, cy) = (r.x + 9.0, r.y + r.h / 2.0);
    if snap.cam_active() {
        p.circle(cx, cy, 3.2, Rgba(0x30, 0xD1, 0x58, 0xFF));
        cx += 9.0;
    }
    if snap.mic_active() {
        let col = if snap.mic_muted { Rgba(0xFF, 0x45, 0x3A, 0xFF) } else { Rgba(0xFF, 0x9F, 0x0A, 0xFF) };
        p.circle(cx, cy, 3.2, col);
        cx += 9.0;
    }
    let tx = cx - 2.0;
    let tw = (r.x + r.w - tx - 6.0).max(0.0);
    p.text(summary, RectF { x: tx, y: r.y, w: tw, h: r.h }, &TextStyle { size: 10.5, weight: 600, color: theme.text, ..TextStyle::default() });
    hits.push(HitRegion { rect: r, action: Action::Ctl(CtlAction::Toggle(super::TileId::Mic)), drag: false });
}
