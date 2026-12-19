//! Quick Controls sub-pages: headers, empty states, and drawing rows.

use super::super::service::{ControlsState, DetailKind};
use super::cards::{DANGER, FOOT_H, GLYPH_BACK, GLYPH_CHECK, ON_ICON, WHEEL_STEP, fade};
use super::detail_rows::{DetailRow, RowControl, detail_rows};
use super::{ControlsPanel, CtlAction, TileId};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 30.0;
const DETAIL_ROW_H: f32 = 42.0;
const HELP_W: f32 = 120.0;
const HELP_H: f32 = 28.0;
const GLYPH_REFRESH: char = '\u{E72C}';
const TROUBLESHOOT: &str = "ms-settings:troubleshoot";

fn detail_title(kind: DetailKind) -> &'static str {
    match kind {
        DetailKind::Wifi => tr("Wi-Fi"),
        DetailKind::Bluetooth => tr("Bluetooth"),
        DetailKind::Accessibility => tr("Accessibility"),
        DetailKind::Project => tr("Project"),
        DetailKind::Cast => tr("Cast"),
    }
}

/// (link text, Windows page) for the page's footer.
pub(super) fn detail_link(kind: DetailKind) -> (&'static str, &'static str) {
    match kind {
        DetailKind::Wifi => (tr("More Wi-Fi settings"), "ms-settings:network-wifi"),
        DetailKind::Bluetooth => (tr("More Bluetooth settings"), "ms-settings:bluetooth"),
        DetailKind::Accessibility => (tr("More accessibility settings"), "ms-settings:easeofaccess"),
        DetailKind::Project | DetailKind::Cast => (tr("More display settings"), "ms-settings:display"),
    }
}

/// What the page says when it has no rows.
pub(super) fn detail_empty(kind: DetailKind, st: &ControlsState) -> &'static str {
    match kind {
        DetailKind::Bluetooth if !st.list_ready && st.list_slow => {
            tr("Windows hasn't found your Bluetooth devices. If its own Bluetooth page keeps searching too, Windows can look for the problem.")
        }
        DetailKind::Wifi if !st.list_ready => tr("Looking… Windows may ask for your location first"),
        _ if !st.list_ready => tr("Looking…"),
        DetailKind::Wifi if st.wifi == Some(false) => tr("Wi-Fi is off"),
        DetailKind::Wifi => tr("No networks found"),
        DetailKind::Bluetooth if st.bluetooth == Some(false) => tr("Bluetooth is off"),
        DetailKind::Bluetooth => tr("No paired devices"),
        DetailKind::Cast => tr("No wireless displays found"),
        DetailKind::Accessibility | DetailKind::Project => tr("Not available"),
    }
}

/// A button under the empty page's text: (label, Windows page).
pub(super) fn detail_help(kind: DetailKind, st: &ControlsState) -> Option<(&'static str, &'static str)> {
    (kind == DetailKind::Bluetooth && !st.list_ready && st.list_slow).then_some((tr("Troubleshoot"), TROUBLESHOOT))
}

impl ControlsPanel {
    pub(super) fn draw_detail(&mut self, p: &mut Painter, area: RectF, kind: DetailKind, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { h: HEAD_H, ..area };
        let back = RectF { w: 30.0, ..head };
        p.round_rect(back, 10.0, fade(theme.text, 0x10));
        p.icon(GLYPH_BACK, back, 11.0, theme.text);
        hits.push(HitRegion { rect: back, action: Action::Ctl(CtlAction::Back), drag: false });
        let t = TextStyle { size: 13.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(detail_title(kind), RectF { x: head.x + 40.0, w: 200.0, ..head }, &t);
        let radio = match kind {
            DetailKind::Wifi => Some((TileId::Wifi, st.wifi)),
            DetailKind::Bluetooth => Some((TileId::Bluetooth, st.bluetooth)),
            _ => None,
        };
        if let Some((id, Some(on))) = radio {
            let sw = RectF { x: head.x + head.w - 44.0, y: head.y + 5.0, w: 40.0, h: 20.0 };
            draw_switch(p, sw, on);
            hits.push(HitRegion { rect: sw, action: Action::Ctl(CtlAction::Toggle(id)), drag: false });
        }

        let foot = RectF { y: area.y + area.h - FOOT_H, h: FOOT_H, ..area };
        let (link, _) = detail_link(kind);
        let lt = TextStyle { size: 12.0, color: theme.text, ..TextStyle::default() };
        let lr = RectF { x: foot.x + 4.0, w: (p.text_width(link, &lt).ceil() + 4.0).min(foot.w * 0.6), ..foot };
        p.text(link, lr, &lt);
        hits.push(HitRegion { rect: lr, action: Action::Ctl(CtlAction::MoreSettings), drag: false });
        if let Some(e) = &st.error {
            let et = TextStyle { size: 11.0, color: DANGER, align: Align::Right, ..TextStyle::default() };
            let x = lr.x + lr.w + 12.0;
            p.text(tr(e), RectF { x, w: foot.x + foot.w - 36.0 - x, ..foot }, &et);
        }
        if matches!(kind, DetailKind::Wifi | DetailKind::Bluetooth | DetailKind::Cast) {
            let rr = RectF { x: foot.x + foot.w - 26.0, w: 26.0, ..foot };
            p.icon(GLYPH_REFRESH, rr, 12.0, theme.subtext);
            hits.push(HitRegion { rect: rr, action: Action::Ctl(CtlAction::Rescan), drag: false });
        }

        let list = RectF { y: head.y + head.h + 8.0, h: foot.y - head.y - head.h - 14.0, ..area };
        let rows = detail_rows(kind, st, self.pending.as_deref());
        if rows.is_empty() {
            return draw_detail_empty(p, list, kind, st, hits);
        }
        let total = rows.len() as f32 * (DETAIL_ROW_H + 4.0);
        self.detail_scroll = self.detail_scroll.clamp(0.0, (total - list.h).max(0.0));
        crate::ui::scroll::report(list, self.detail_scroll, total, false, WHEEL_STEP);
        let first_hit = hits.len();
        p.push_clip(list);
        let mut y = list.y - self.detail_scroll;
        for r in &rows {
            let rr = RectF { x: list.x, y, w: list.w, h: DETAIL_ROW_H };
            if rr.y + rr.h >= list.y && rr.y <= list.y + list.h {
                draw_row(p, rr, r, hits);
            }
            y += DETAIL_ROW_H + 4.0;
        }
        p.pop_clip();
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        hits.extend(tail.into_iter().filter(|h| h.rect.y + h.rect.h > list.y && h.rect.y < list.y + list.h));
    }
}

fn draw_detail_empty(p: &mut Painter, list: RectF, kind: DetailKind, st: &ControlsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let et = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() };
    let Some((label, _)) = detail_help(kind, st) else { return p.text(detail_empty(kind, st), list, &et) };
    let words = RectF { x: list.x + 24.0, w: list.w - 48.0, h: list.h - HELP_H - 8.0, ..list };
    p.text(detail_empty(kind, st), words, &et);
    let help = TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let w = (p.text_width(label, &help).ceil() + 32.0).clamp(HELP_W, list.w);
    let b = RectF { x: list.x + (list.w - w) / 2.0, y: words.y + words.h, w, h: HELP_H };
    p.round_rect(b, HELP_H / 2.0, fade(theme.text, 0x18));
    p.text(label, b, &help);
    hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::Help), drag: false });
}

fn draw_switch(p: &mut Painter, r: RectF, on: bool) {
    let theme = p.theme.clone();
    let knob_r = r.h / 2.0 - 4.0;
    if on {
        p.round_rect(r, r.h / 2.0, theme.accent);
        p.circle(r.x + r.w - r.h / 2.0, r.y + r.h / 2.0, knob_r, ON_ICON);
    } else {
        p.round_rect(r, r.h / 2.0, fade(theme.text, 0x30));
        p.circle(r.x + r.h / 2.0, r.y + r.h / 2.0, knob_r, theme.text);
    }
}

fn draw_row(p: &mut Painter, r: RectF, row: &DetailRow, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, 10.0, if row.selected { fade(theme.text, 0x18) } else { fade(theme.text, 0x0C) });
    if row.selected {
        p.round_rect(RectF { x: r.x + 2.0, y: r.y + 8.0, w: 3.0, h: r.h - 16.0 }, 1.5, theme.accent);
    }
    p.icon(row.glyph, RectF { x: r.x + 8.0, w: 30.0, ..r }, 14.0, theme.text);
    let right_w = match row.control {
        RowControl::None => 0.0,
        RowControl::Switch(_) => 52.0,
        RowControl::Button(label) => button_w(p, label, r) + 8.0,
    };
    let (text_x, text_w) = (r.x + 44.0, r.w - 44.0 - right_w - 8.0);
    let title = TextStyle { size: 12.5, weight: if row.selected { 700 } else { 600 }, color: theme.text, ..TextStyle::default() };
    match &row.sub {
        Some(sub) => {
            p.text(&row.title, RectF { x: text_x, y: r.y + 4.0, w: text_w, h: 18.0 }, &title);
            let st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(sub, RectF { x: text_x, y: r.y + 21.0, w: text_w, h: 16.0 }, &st);
        }
        None => p.text(&row.title, RectF { x: text_x, w: text_w, ..r }, &title),
    }
    if row.selected && row.control == RowControl::None {
        p.icon(GLYPH_CHECK, RectF { x: r.x + r.w - 30.0, w: 24.0, ..r }, 11.0, theme.accent);
    }
    let Some(action) = &row.action else { return };
    let hit = match row.control {
        RowControl::None => r,
        RowControl::Switch(on) => {
            draw_switch(p, RectF { x: r.x + r.w - 50.0, y: r.y + r.h / 2.0 - 10.0, w: 40.0, h: 20.0 }, on);
            r
        }
        RowControl::Button(label) => {
            let w = button_w(p, label, r);
            let b = RectF { x: r.x + r.w - w - 8.0, y: r.y + r.h / 2.0 - 13.0, w, h: 26.0 };
            p.round_rect(b, 8.0, fade(theme.text, 0x1C));
            p.text(label, b, &button_style(theme.text));
            b
        }
    };
    hits.push(HitRegion { rect: hit, action: Action::Ctl(action.clone()), drag: false });
}

fn button_style(c: Rgba) -> TextStyle {
    TextStyle { size: 11.5, weight: 600, color: c, align: Align::Center, ..TextStyle::default() }
}

fn button_w(p: &Painter, label: &str, r: RectF) -> f32 {
    (p.text_width(label, &button_style(p.theme.text)).ceil() + 24.0).clamp(88.0, (r.w * 0.4).max(88.0))
}
