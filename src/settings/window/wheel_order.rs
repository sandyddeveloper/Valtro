//! Compact Settings block renderer for toggling and reordering the 6 radial wheel widgets.

use super::super::widgets::{self, INSET, Pointer, R_CONTROL, WHITE, faint};
use super::Hit;
use crate::config::Config;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const WHEEL_ORDER_H: f32 = 258.0;

pub(super) fn draw_wheel_order(p: &mut Painter, ptr: &Pointer, r: RectF, cfg: &Config, hits: &mut Vec<(RectF, Hit)>) {
    let order = cfg.sidebar.resolved_order();
    let row_h = 30.0;
    let gap = 4.0;
    let mut y = r.y + 52.0;
    let total = order.len();
    for (idx, name) in order.iter().enumerate() {
        let row = RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: row_h };
        let on = cfg.sidebar.place_of(name).shows_sidebar();
        p.round_rect(row, R_CONTROL, faint(if on { 0x18 } else { 0x0C }));
        let (glyph, title) = PanelId::from_config_name(name).map_or(('\u{E8F9}', name.as_str()), |id| (id.glyph(), tr(id.title())));
        p.icon(glyph, RectF { x: row.x + 8.0, w: 18.0, ..row }, 13.0, if on { p.theme.accent } else { faint(0x70) });
        let st = TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: if on { WHITE } else { faint(0x88) }, ..TextStyle::default() };
        p.text(&format!("{}. {title}", idx + 1), RectF { x: row.x + 32.0, w: row.w - 160.0, ..row }, &st);

        // On / Off toggle chip.
        let tog_r = RectF { x: row.x + row.w - 122.0, y: row.y + 4.0, w: 54.0, h: 22.0 };
        let look = ptr.look(tog_r);
        p.round_rect(tog_r, 11.0, if on { p.theme.accent } else { faint(if look != widgets::Look::Idle { 0x26 } else { 0x16 }) });
        let tst = TextStyle { size: 11.0, weight: 600, color: if on { crate::config::theme::INK } else { WHITE }, align: Align::Center, ..TextStyle::default() };
        p.text(tr(if on { "On" } else { "Off" }), tog_r, &tst);
        hits.push((tog_r, Hit::WheelToggle(name.clone())));

        // Up / Down arrows.
        let up_r = RectF { x: row.x + row.w - 60.0, y: row.y + 4.0, w: 26.0, h: 22.0 };
        p.round_rect(up_r, 6.0, faint(if idx > 0 { 0x16 } else { 0x08 }));
        p.icon('\u{E70E}', up_r, 10.0, faint(if idx > 0 { 0xFF } else { 0x55 }));
        if idx > 0 { hits.push((up_r, Hit::WheelMove(name.clone(), -1))); }

        let dn_r = RectF { x: row.x + row.w - 30.0, y: row.y + 4.0, w: 26.0, h: 22.0 };
        p.round_rect(dn_r, 6.0, faint(if idx + 1 < total { 0x16 } else { 0x08 }));
        p.icon('\u{E70D}', dn_r, 10.0, faint(if idx + 1 < total { 0xFF } else { 0x55 }));
        if idx + 1 < total { hits.push((dn_r, Hit::WheelMove(name.clone(), 1))); }

        y += row_h + gap;
    }
}
