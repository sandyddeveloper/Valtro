//! Direct2D glass renderer for the expanded `Phone` Dynamic Island tab.

use super::files_view::draw_files;
use super::live_view::draw_live;
use super::paired_devices;
use super::panel::{PhoneAction, PhonePanel, PhoneView};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 34.0;
const GAP: f32 = 8.0;

pub(super) fn draw_panel(p: &mut Painter, area: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let head = RectF { h: HEAD_H, ..area };
    let body = RectF { y: area.y + HEAD_H + GAP, h: (area.h - HEAD_H - GAP).max(0.0), ..area };
    draw_header(p, head, state, hits);
    match state.view {
        PhoneView::Live => draw_live(p, body, state, hits),
        PhoneView::Files => draw_files(p, body, state, hits),
        PhoneView::Pair => draw_pair(p, body, state, hits),
    }
    if let Some(trv) = &state.transfer {
        let pct = if trv.total > 0 { (trv.done * 100 / trv.total).min(100) } else { 0 };
        let frac = if trv.total > 0 { trv.done as f32 / trv.total as f32 } else { 0.0 };
        let q = if trv.count > 1 { format!("{}/{} · ", trv.index, trv.count) } else { String::new() };
        let spd = super::format_bps(trv.bps);
        let tail = if spd.is_empty() { String::new() } else { format!(" · {spd}") };
        let info = format!("{q}{} · {pct}%{tail}", trv.name);
        let cancel_w = 54.0;
        let bar_r = RectF { x: area.x + 2.0, y: area.y + area.h - 6.0, w: (area.w * 0.38).max(110.0), h: 4.0 };
        p.progress(bar_r, frac, p.theme.accent);
        let st = TextStyle { size: 10.5, color: p.theme.accent, align: Align::Right, ..TextStyle::default() };
        p.text(&info, RectF { x: bar_r.x + bar_r.w + 6.0, y: area.y + area.h - 14.0, w: (area.w - bar_r.w - cancel_w - 16.0).max(40.0), h: 14.0 }, &st);
        let cancel_r = RectF { x: area.x + area.w - cancel_w, y: area.y + area.h - 16.0, w: cancel_w, h: 16.0 };
        p.round_rect(cancel_r, 4.0, Rgba(0xEF, 0x44, 0x44, 0x3A));
        p.text(tr("Cancel"), cancel_r, &TextStyle { size: 9.5, weight: 600, color: Rgba(0xFF, 0x9E, 0x9E, 0xFF), align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: cancel_r, action: Action::Phone(PhoneAction::CancelTransfer), drag: false });
    } else if let Some(msg) = &state.status {
        let st = TextStyle { size: 10.5, color: p.theme.accent, align: Align::Right, ..TextStyle::default() };
        p.text(msg, RectF { x: area.x + area.w * 0.45, y: area.y + area.h - 14.0, w: area.w * 0.55 - 4.0, h: 14.0 }, &st);
    }
}

fn draw_header(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let linked = state.device.is_some();
    let dot_c = if linked { Rgba(0x34, 0xD3, 0x99, 0xFF) } else { theme.subtext };
    p.circle(r.x + 8.0, r.y + r.h / 2.0, 4.5, dot_c);

    let title = match &state.device {
        Some(d) => format!("{} · {}", d.name, d.os.label()),
        None => tr("Phone Link").into(),
    };
    let title_st = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
    let bat_w = if state.battery.is_some() { 54.0 } else { 0.0 };
    let seg_w = 192.0;
    let title_w = (r.w - seg_w - bat_w - 30.0).max(60.0);
    let tw = p.text_width(&title, &title_st).ceil().min(title_w);
    p.text(&title, RectF { x: r.x + 18.0, y: r.y + 7.0, w: title_w, h: 20.0 }, &title_st);

    if let Some((b, chg)) = state.battery {
        let pill = RectF { x: r.x + 24.0 + tw, y: r.y + 6.0, w: 48.0, h: 20.0 };
        let fg = if b <= 20 && !chg { Rgba(0xEF, 0x44, 0x44, 0xFF) } else { Rgba(0x34, 0xD3, 0x99, 0xFF) };
        let bg = if b <= 20 && !chg { Rgba(0xEF, 0x44, 0x44, 0x26) } else { Rgba(0x34, 0xD3, 0x99, 0x26) };
        p.round_rect(pill, 10.0, bg);
        let lbl = if chg { format!("+{b}%") } else { format!("{b}%") };
        p.text(&lbl, pill, &TextStyle { size: 10.5, weight: 700, color: fg, align: Align::Center, ..TextStyle::default() });
    }

    let seg_bg = RectF { x: r.x + r.w - seg_w, y: r.y + 3.0, w: seg_w, h: 28.0 };
    p.round_rect(seg_bg, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
    let tabs = [(PhoneView::Live, k!("Live")), (PhoneView::Files, k!("Files")), (PhoneView::Pair, k!("Pair"))];
    let cell_w = (seg_w - 8.0) / 3.0;
    for (i, (view, key)) in tabs.into_iter().enumerate() {
        let chip = RectF { x: seg_bg.x + 4.0 + i as f32 * cell_w, y: seg_bg.y + 3.0, w: cell_w, h: 22.0 };
        let active = state.view == view;
        if active {
            p.round_rect(chip, 7.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x48));
        }
        let ts = TextStyle { size: 11.5, weight: if active { 600 } else { 400 }, color: if active { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() };
        p.text(tr(key), chip, &ts);
        hits.push(HitRegion { rect: chip, action: Action::Phone(PhoneAction::View(view)), drag: false });
    }
}

pub(super) fn draw_mini_row(p: &mut Painter, area: RectF, items: &[(&str, Rgba, PhoneAction)], hits: &mut Vec<HitRegion>) {
    let w = (area.w - (items.len().saturating_sub(1)) as f32 * 5.0) / items.len().max(1) as f32;
    for (i, (label, bg, act)) in items.iter().enumerate() {
        let b = RectF { x: area.x + i as f32 * (w + 5.0), y: area.y, w, h: area.h };
        p.round_rect(b, 7.0, *bg);
        p.text(label, b, &TextStyle { size: 10.5, weight: 600, color: p.theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: b, action: Action::Phone(act.clone()), drag: false });
    }
}

fn draw_pair(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let qr_wrap_side = r.h.min(156.0);
    let qr_wrap = RectF { x: r.x + 2.0, y: r.y + (r.h - qr_wrap_side) / 2.0, w: qr_wrap_side, h: qr_wrap_side };
    p.round_rect(qr_wrap, 12.0, Rgba(0xFF, 0xFF, 0xFF, 0xFA));
    p.round_rect_stroke(qr_wrap, 12.0, 1.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45));

    let qr_r = qr_wrap.inset(7.0);
    let qr_opt = if state.web_qr {
        state.web_share.as_ref().and_then(|(_, _, _, q)| q.as_ref())
    } else {
        state.pair.as_ref().and_then(|ps| ps.qr.as_ref())
    };
    if let Some(qr) = qr_opt {
        qr.draw(p, qr_r, Rgba(0x0D, 0x11, 0x1C, 0xFF), Rgba(0xFF, 0xFF, 0xFF, 0xFF));
    }

    let rx = qr_wrap.x + qr_wrap_side + 16.0;
    let rw = (r.x + r.w - rx).max(80.0);
    let card = RectF { x: rx - 4.0, y: r.y, w: rw + 4.0, h: r.h };
    p.round_rect(card, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0C));

    let heading = if state.web_qr { tr("Scan with Google Lens / Camera") } else { tr("Scan with Valtro Mobile") };
    p.text(heading, RectF { x: rx + 8.0, y: r.y + 8.0, w: rw - 16.0, h: 20.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
    let info = if state.web_qr {
        match &state.web_share {
            Some((_, ip, port, _)) => trf("Browser Share: {}:{} · No app needed", &[ip, port]),
            None => tr("Turn on Phone Companion in Settings first").into(),
        }
    } else {
        match &state.pair {
            Some(ps) => trf("Same Wi-Fi: {}:{} · Open Settings if needed", &[&ps.ip, &ps.port]),
            None => tr("Already linked — generate a fresh QR to pair another phone").into(),
        }
    };
    p.text(&info, RectF { x: rx + 8.0, y: r.y + 30.0, w: rw - 16.0, h: 20.0 }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
    let mode_label = if state.web_qr { tr("App QR") } else { tr("Browser QR") };
    let row = [
        (tr("New QR"), Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x48), PhoneAction::RefreshPair),
        (tr("Copy Link"), Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18), PhoneAction::CopyPairUri),
        (mode_label, Rgba(0x06, 0xB6, 0xD4, 0x44), PhoneAction::ToggleQrMode),
    ];
    draw_mini_row(p, RectF { x: rx + 8.0, y: r.y + 56.0, w: (rw - 16.0).min(290.0), h: 24.0 }, &row, hits);
    let mut y = r.y + 88.0;
    for d in paired_devices().into_iter().take(2) {
        let chip = RectF { x: rx + 8.0, y, w: (rw - 16.0).min(290.0), h: 22.0 };
        p.round_rect(chip, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
        p.text(&format!("{} ({})", d.name, d.os.label()), RectF { x: chip.x + 8.0, y: chip.y + 3.0, w: chip.w - 60.0, h: 16.0 }, &TextStyle { size: 11.0, color: theme.text, ..TextStyle::default() });
        let rem = RectF { x: chip.x + chip.w - 50.0, y: chip.y + 2.0, w: 46.0, h: 18.0 };
        p.text(tr("Remove"), rem, &TextStyle { size: 10.5, color: Rgba(0xEF, 0x44, 0x44, 0xFF), align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: rem, action: Action::Phone(PhoneAction::Unpair(d.id)), drag: false });
        y += 26.0;
    }
}

pub(super) fn human_bytes(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1 << 20) as f64)
    } else if b >= 1 << 10 {
        format!("{} KB", b >> 10)
    } else {
        format!("{b} B")
    }
}
