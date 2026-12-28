//! Frosted-glass "Open with" sheet rendering and hover states for `AppsModal`.

use super::open_with::{OpenWithChoice, OpenWithMenu};
use super::render::{ModalHit, RADIUS};
use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Painter, TextStyle};

pub fn paint_open_with(p: &mut Painter, theme: &Theme, size: (f32, f32), menu: &OpenWithMenu, hover: Option<&ModalHit>, hits: &mut Vec<(RectF, ModalHit)>) {
    let _ = menu.anchor;
    p.round_rect(RectF { x: 0.0, y: 0.0, w: size.0, h: size.1 }, RADIUS, Rgba(0x06, 0x07, 0x0B, 0xCC));
    hits.push((RectF { x: 0.0, y: 0.0, w: size.0, h: size.1 }, ModalHit::OpenWithDismiss));

    let grid_items: Vec<(usize, &OpenWithChoice)> = menu.choices.iter().enumerate().filter(|(_, c)| !matches!(c, OpenWithChoice::MoreApps)).collect();
    let more_item = menu.choices.iter().enumerate().find(|(_, c)| matches!(c, OpenWithChoice::MoreApps));
    let cols = if size.0 >= 420.0 && grid_items.len() > 1 { 2 } else { 1 };
    let pad = 16.0;
    let w = (size.0 - 44.0).clamp(280.0, 444.0);
    let rows = grid_items.len().div_ceil(cols).max(1);
    let (cell_h, gap, hdr_h) = (46.0, 8.0, 48.0);
    let footer_h = if more_item.is_some() { 48.0 } else { 0.0 };
    let h = hdr_h + 12.0 + rows as f32 * cell_h + rows.saturating_sub(1) as f32 * gap + footer_h + pad;
    let x = (size.0 - w) * 0.5;
    let y = ((size.1 - h) * 0.5).max(42.0);
    let box_r = RectF { x, y, w, h };

    p.round_rect(box_r, 14.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xFA));
    p.round_rect_stroke(box_r, 14.0, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x26));
    p.sheen(box_r, 14.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF), 0x10);
    hits.push((box_r, ModalHit::OpenWithSheet));

    // Header
    let kind_glyph = if menu.target.is_dir() { '\u{E8B7}' } else { '\u{E8A5}' };
    p.icon(kind_glyph, RectF { x: x + pad, y: y + 13.0, w: 20.0, h: 22.0 }, 14.5, theme.accent);
    let target_name = menu.target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| menu.target.to_string_lossy().into_owned());
    let title = format!("{}  ·  {target_name}", tr("Open with"));
    p.text(&title, RectF { x: x + pad + 26.0, y: y + 13.0, w: w - pad * 2.0 - 58.0, h: 22.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
    let close_r = RectF { x: x + w - pad - 26.0, y: y + 11.0, w: 26.0, h: 26.0 };
    let close_hov = matches!(hover, Some(ModalHit::OpenWithClose));
    p.round_rect(close_r, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, if close_hov { 0x24 } else { 0x10 }));
    if close_hov {
        p.round_rect_stroke(close_r, 7.0, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x38));
    }
    p.icon('\u{E711}', close_r, 10.0, if close_hov { theme.text } else { theme.subtext });
    hits.push((close_r, ModalHit::OpenWithClose));
    p.round_rect(RectF { x: x + pad, y: y + hdr_h, w: w - 2.0 * pad, h: 1.0 }, 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));

    // App grid
    let inner_w = w - 2.0 * pad;
    let col_w = (inner_w - (cols - 1) as f32 * gap) / cols as f32;
    let y0 = y + hdr_h + 12.0;
    for (pos, (idx, ch)) in grid_items.iter().enumerate() {
        let (r_idx, c_idx) = (pos / cols, pos % cols);
        let rr = RectF { x: x + pad + c_idx as f32 * (col_w + gap), y: y0 + r_idx as f32 * (cell_h + gap), w: col_w, h: cell_h };
        let hov = matches!(hover, Some(ModalHit::OpenWithItem(i)) if *i == *idx);
        let fill = if hov { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x24) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0B) };
        let stroke = if hov { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0xAA) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18) };
        p.round_rect(rr, 10.0, fill);
        p.round_rect_stroke(rr, 10.0, if hov { 1.4 } else { 1.0 }, stroke);
        let badge = RectF { x: rr.x + 9.0, y: rr.y + 9.0, w: 28.0, h: 28.0 };
        p.round_rect(badge, 7.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, if hov { 0x38 } else { 0x1A }));
        p.icon(ch.glyph(), badge, 13.5, theme.accent);
        p.text(ch.label(), RectF { x: rr.x + 45.0, y: rr.y + 7.0, w: rr.w - 66.0, h: 17.0 }, &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() });
        p.text(ch.subtitle(), RectF { x: rr.x + 45.0, y: rr.y + 23.0, w: rr.w - 66.0, h: 14.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });
        p.icon('\u{E76C}', RectF { x: rr.x + rr.w - 22.0, y: rr.y, w: 14.0, h: rr.h }, 9.5, if hov { theme.accent } else { Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, 0x60) });
        hits.push((rr, ModalHit::OpenWithItem(*idx)));
    }

    // Full-width footer button for "More apps..."
    if let Some((more_idx, ch)) = more_item {
        let fy = y0 + rows as f32 * cell_h + rows.saturating_sub(1) as f32 * gap + 10.0;
        p.round_rect(RectF { x: x + pad, y: fy, w: inner_w, h: 1.0 }, 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
        let fr = RectF { x: x + pad, y: fy + 10.0, w: inner_w, h: 34.0 };
        let hov = matches!(hover, Some(ModalHit::OpenWithItem(i)) if *i == more_idx);
        p.round_rect(fr, 9.0, if hov { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x20) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0A) });
        p.round_rect_stroke(fr, 9.0, if hov { 1.3 } else { 1.0 }, if hov { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x99) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16) });
        p.icon(ch.glyph(), RectF { x: fr.x + 12.0, y: fr.y, w: 16.0, h: fr.h }, 13.0, if hov { theme.accent } else { theme.subtext });
        p.text(tr("Choose another app…"), RectF { x: fr.x + 36.0, y: fr.y, w: fr.w - 60.0, h: fr.h }, &TextStyle { size: 12.0, weight: 600, color: if hov { theme.text } else { theme.subtext }, ..TextStyle::default() });
        p.icon('\u{E76C}', RectF { x: fr.x + fr.w - 22.0, y: fr.y, w: 14.0, h: fr.h }, 9.5, if hov { theme.accent } else { theme.subtext });
        hits.push((fr, ModalHit::OpenWithItem(more_idx)));
    }
}
