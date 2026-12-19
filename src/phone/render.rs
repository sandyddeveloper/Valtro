//! Direct2D glass renderer for the expanded `Phone` Dynamic Island tab.

use super::paired_devices;
use super::panel::{PhoneAction, PhonePanel, PhoneView};
use super::protocol::{BrowseScope, CallActionCmd, CallPhase, DeviceCmd};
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
    if let Some((name, done, total, _sending)) = &state.transfer {
        let pct = if *total > 0 { (*done * 100 / *total).min(100) } else { 0 };
        let frac = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
        let info = format!("{name} · {pct}% ({} / {})", human_bytes(*done), human_bytes(*total));
        let bar_r = RectF { x: area.x + 2.0, y: area.y + area.h - 6.0, w: (area.w * 0.42).max(120.0), h: 4.0 };
        p.progress(bar_r, frac, p.theme.accent);
        let st = TextStyle { size: 10.5, color: p.theme.accent, align: Align::Right, ..TextStyle::default() };
        p.text(&info, RectF { x: area.x + area.w * 0.44, y: area.y + area.h - 14.0, w: area.w * 0.56 - 4.0, h: 14.0 }, &st);
    } else if let Some(msg) = &state.status {
        let st = TextStyle { size: 10.5, color: p.theme.accent, align: Align::Right, ..TextStyle::default() };
        p.text(msg, RectF { x: area.x + area.w * 0.45, y: area.y + area.h - 14.0, w: area.w * 0.55 - 4.0, h: 14.0 }, &st);
    }
}

fn draw_header(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let title = match (&state.device, state.battery) {
        (Some(d), Some((b, chg))) => format!("{} ({}) · {b}%{}", d.name, d.os.label(), if chg { " +" } else { "" }),
        (Some(d), None) => format!("{} ({})", d.name, d.os.label()),
        (None, _) => tr("No phone connected").into(),
    };
    let dot_c = if state.device.is_some() { Rgba(0x34, 0xD3, 0x99, 0xFF) } else { theme.subtext };
    p.circle(r.x + 8.0, r.y + r.h / 2.0, 4.0, dot_c);
    let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
    p.text(&title, RectF { x: r.x + 18.0, y: r.y + 7.0, w: (r.w - 250.0).max(80.0), h: 20.0 }, &st);

    let tabs = [(PhoneView::Live, k!("Live")), (PhoneView::Files, k!("Files")), (PhoneView::Pair, k!("Pair"))];
    let mut x = r.x + r.w - 186.0;
    for (view, key) in tabs {
        let chip = RectF { x, y: r.y + 4.0, w: 58.0, h: 24.0 };
        let active = state.view == view;
        let bg = if active { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x42) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12) };
        p.round_rect(chip, 8.0, bg);
        let ts = TextStyle { size: 11.5, weight: if active { 600 } else { 400 }, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(tr(key), chip, &ts);
        hits.push(HitRegion { rect: chip, action: Action::Phone(PhoneAction::View(view)), drag: false });
        x += 62.0;
    }
}

fn draw_live(p: &mut Painter, r: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let left_w = (r.w * 0.43).floor();
    let left = RectF { w: left_w, ..r };
    let right = RectF { x: r.x + left_w + GAP, w: (r.w - left_w - GAP).max(0.0), ..r };
    draw_controls_col(p, left, state, hits);
    draw_notif_col(p, right, state, hits);
}

fn draw_controls_col(p: &mut Painter, r: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let call_active = !matches!(state.call.phase, CallPhase::Idle | CallPhase::Ended);
    let top_h = if call_active { 78.0 } else { 60.0 };
    let card = RectF { h: top_h, ..r };
    p.round_rect(card, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));

    if call_active {
        let who = if state.call.caller.is_empty() { &state.call.number } else { &state.call.caller };
        p.text(who, RectF { x: card.x + 10.0, y: card.y + 8.0, w: card.w - 20.0, h: 18.0 }, &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() });
        let hfp = if state.bt.connected && state.bt.hfp_audio { tr("Bluetooth voice ready") } else { tr("Tap BT for call audio") };
        p.text(hfp, RectF { x: card.x + 10.0, y: card.y + 26.0, w: card.w - 20.0, h: 14.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });
        let btns = [
            (tr("Answer"), Rgba(0x22, 0xC5, 0x5E, 0x80), PhoneAction::Call(CallActionCmd::Answer)),
            (tr("Decline"), Rgba(0xEF, 0x44, 0x44, 0x80), PhoneAction::Call(CallActionCmd::Decline)),
            (tr("BT"), Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x40), PhoneAction::BluetoothAudio),
        ];
        draw_mini_row(p, RectF { x: card.x + 10.0, y: card.y + 46.0, w: card.w - 20.0, h: 24.0 }, &btns, hits);
    } else {
        let box_r = RectF { x: card.x + 8.0, y: card.y + 7.0, w: card.w - 16.0, h: 22.0 };
        p.round_rect(box_r, 6.0, Rgba(0, 0, 0, 0x38));
        state.input.draw(p, RectF { x: box_r.x + 6.0, w: box_r.w - 12.0, ..box_r }, tr("Reply, number, or URL…"), 11.5);
        hits.push(HitRegion { rect: box_r, action: Action::Phone(PhoneAction::FocusInput), drag: false });
        let row = [
            (tr("Dial"), Rgba(0x22, 0xC5, 0x5E, 0x45), PhoneAction::DialText),
            (tr("URL"), Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45), PhoneAction::OpenUrlText),
            (tr("Clip"), Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1E), PhoneAction::PushClipboard),
        ];
        draw_mini_row(p, RectF { x: card.x + 8.0, y: card.y + 33.0, w: card.w - 16.0, h: 22.0 }, &row, hits);
    }

    let grid_y = card.y + card.h + 6.0;
    let cmds = [
        ('\u{EA8F}', k!("Ring"), PhoneAction::Cmd(DeviceCmd::FindPhone)),
        ('\u{E768}', k!("Media"), PhoneAction::Cmd(DeviceCmd::PlayPause)),
        ('\u{E893}', k!("Next"), PhoneAction::Cmd(DeviceCmd::Next)),
        ('\u{E995}', k!("Vol+"), PhoneAction::Cmd(DeviceCmd::VolUp)),
        ('\u{E993}', k!("Vol-"), PhoneAction::Cmd(DeviceCmd::VolDown)),
        ('\u{E708}', k!("DND"), PhoneAction::Cmd(DeviceCmd::ToggleDnd)),
        ('\u{E7B8}', k!("Shelf"), PhoneAction::PushShelf),
        ('\u{E702}', k!("Audio"), PhoneAction::BluetoothAudio),
    ];
    let cols = 4;
    let tile_w = (r.w - 3.0 * 5.0) / cols as f32;
    let tile_h = ((r.h - top_h - 14.0) / 2.0).clamp(32.0, 44.0);
    for (idx, (glyph, key, act)) in cmds.into_iter().enumerate() {
        let (cx, cy) = (idx % cols, idx / cols);
        let tile = RectF { x: r.x + cx as f32 * (tile_w + 5.0), y: grid_y + cy as f32 * (tile_h + 5.0), w: tile_w, h: tile_h };
        p.round_rect(tile, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
        p.icon(glyph, RectF { h: tile.h * 0.56, ..tile }, 13.0, theme.text);
        p.text(tr(key), RectF { y: tile.y + tile.h * 0.50, h: tile.h * 0.45, ..tile }, &TextStyle { size: 9.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: tile, action: Action::Phone(act), drag: false });
    }
}

fn draw_mini_row(p: &mut Painter, area: RectF, items: &[(&str, Rgba, PhoneAction)], hits: &mut Vec<HitRegion>) {
    let w = (area.w - (items.len().saturating_sub(1)) as f32 * 5.0) / items.len().max(1) as f32;
    for (i, (label, bg, act)) in items.iter().enumerate() {
        let b = RectF { x: area.x + i as f32 * (w + 5.0), y: area.y, w, h: area.h };
        p.round_rect(b, 7.0, *bg);
        p.text(label, b, &TextStyle { size: 10.5, weight: 600, color: p.theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: b, action: Action::Phone(act.clone()), drag: false });
    }
}

fn draw_notif_col(p: &mut Painter, r: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0C));
    if state.notifs.is_empty() {
        let sub = if state.device.is_some() { tr("Phone notifications appear here in real time") } else { tr("Open Pair to link your Android or iPhone on same Wi-Fi") };
        p.text(sub, RectF { x: r.x + 12.0, y: r.y + r.h * 0.40, w: r.w - 24.0, h: 20.0 }, &TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        return;
    }
    p.push_clip(r);
    let reply_bar_h = if state.reply_to.is_some() { 32.0 } else { 0.0 };
    let mut y = r.y + 6.0 - state.scroll;
    let item_h = 46.0;
    for n in &state.notifs {
        if y + item_h >= r.y && y <= r.y + r.h - reply_bar_h {
            let card = RectF { x: r.x + 6.0, y, w: r.w - 12.0, h: item_h };
            p.round_rect(card, 9.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
            p.text(&format!("{} · {}", n.app, n.title), RectF { x: card.x + 8.0, y: card.y + 4.0, w: card.w - 56.0, h: 16.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.text, ..TextStyle::default() });
            p.text(&n.body, RectF { x: card.x + 8.0, y: card.y + 22.0, w: card.w - 56.0, h: 18.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });
            if n.can_reply {
                let rep = RectF { x: card.x + card.w - 48.0, y: card.y + 11.0, w: 22.0, h: 22.0 };
                p.icon('\u{E97A}', rep, 12.0, theme.accent);
                hits.push(HitRegion { rect: rep, action: Action::Phone(PhoneAction::StartReply(n.id.clone())), drag: false });
            }
            let dis = RectF { x: card.x + card.w - 24.0, y: card.y + 11.0, w: 20.0, h: 22.0 };
            p.icon('\u{E711}', dis, 10.0, theme.subtext);
            hits.push(HitRegion { rect: dis, action: Action::Phone(PhoneAction::DismissNotif(n.id.clone())), drag: false });
        }
        y += item_h + 5.0;
    }
    if state.reply_to.is_some() {
        let bar = RectF { x: r.x + 6.0, y: r.y + r.h - 28.0, w: r.w - 12.0, h: 24.0 };
        p.round_rect(bar, 8.0, Rgba(0, 0, 0, 0xB8));
        state.input.draw(p, RectF { x: bar.x + 8.0, w: bar.w - 60.0, ..bar }, tr("Type reply…"), 11.0);
        let send = RectF { x: bar.x + bar.w - 46.0, y: bar.y + 2.0, w: 42.0, h: 20.0 };
        p.round_rect(send, 6.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x60));
        p.text(tr("Send"), send, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: send, action: Action::Phone(PhoneAction::SendReply), drag: false });
    }
    p.pop_clip();
}

fn draw_files(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let scopes = [(BrowseScope::Recent, k!("Recent")), (BrowseScope::Downloads, k!("Downloads")), (BrowseScope::Photos, k!("Photos")), (BrowseScope::Documents, k!("Docs"))];
    let mut x = r.x;
    for (sc, label) in scopes {
        let b = RectF { x, y: r.y, w: 84.0, h: 24.0 };
        let bg = if state.scope == sc { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x42) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12) };
        p.round_rect(b, 8.0, bg);
        p.text(tr(label), b, &TextStyle { size: 11.0, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: b, action: Action::Phone(PhoneAction::Browse(sc)), drag: false });
        x += 88.0;
    }
    let shelf_btn = RectF { x: r.x + r.w - 110.0, y: r.y, w: 110.0, h: 24.0 };
    p.round_rect(shelf_btn, 8.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x38));
    p.text(tr("Push Shelf"), shelf_btn, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(HitRegion { rect: shelf_btn, action: Action::Phone(PhoneAction::PushShelf), drag: false });

    let list_r = RectF { y: r.y + 30.0, h: (r.h - 42.0).max(0.0), ..r };
    p.push_clip(list_r);
    if state.entries.is_empty() {
        p.text(tr("No phone files listed yet"), list_r, &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    } else {
        let mut y = list_r.y - state.scroll;
        for e in &state.entries {
            if y + 28.0 >= list_r.y && y <= list_r.y + list_r.h {
                let row = RectF { x: list_r.x, y, w: list_r.w, h: 26.0 };
                p.round_rect(row, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0E));
                p.text(&e.name, RectF { x: row.x + 8.0, y: row.y + 4.0, w: row.w - 130.0, h: 18.0 }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
                p.text(&human_bytes(e.size), RectF { x: row.x + row.w - 122.0, y: row.y + 4.0, w: 62.0, h: 18.0 }, &TextStyle { size: 10.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() });
                let open_r = RectF { x: row.x + row.w - 54.0, y: row.y + 3.0, w: 48.0, h: 20.0 };
                p.round_rect(open_r, 6.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45));
                p.text(tr("Open"), open_r, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                hits.push(HitRegion { rect: open_r, action: Action::Phone(PhoneAction::PullOpen { id: e.id.clone(), name: e.name.clone(), size: e.size }), drag: false });
            }
            y += 30.0;
        }
    }
    p.pop_clip();
}

fn draw_pair(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let qr_side = r.h.min(156.0);
    let qr_r = RectF { x: r.x + 4.0, y: r.y + (r.h - qr_side) / 2.0, w: qr_side, h: qr_side };
    let qr_opt = if state.web_qr {
        state.web_share.as_ref().and_then(|(_, _, _, q)| q.as_ref())
    } else {
        state.pair.as_ref().and_then(|ps| ps.qr.as_ref())
    };
    if let Some(qr) = qr_opt {
        qr.draw(p, qr_r, Rgba(0x11, 0x11, 0x11, 0xFF), Rgba(0xFF, 0xFF, 0xFF, 0xFA));
    }
    let rx = qr_r.x + qr_side + 14.0;
    let rw = (r.x + r.w - rx).max(80.0);
    let heading = if state.web_qr { tr("Scan with Google Lens / Camera") } else { tr("Scan with Valtro Mobile") };
    p.text(heading, RectF { x: rx, y: r.y + 4.0, w: rw, h: 20.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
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
    p.text(&info, RectF { x: rx, y: r.y + 26.0, w: rw, h: 24.0 }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
    let mode_label = if state.web_qr { tr("App QR") } else { tr("Browser QR") };
    let row = [
        (tr("New QR"), Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45), PhoneAction::RefreshPair),
        (tr("Copy Link"), Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16), PhoneAction::CopyPairUri),
        (mode_label, Rgba(0x06, 0xB6, 0xD4, 0x40), PhoneAction::ToggleQrMode),
    ];
    draw_mini_row(p, RectF { x: rx, y: r.y + 58.0, w: rw.min(280.0), h: 24.0 }, &row, hits);
    let mut y = r.y + 92.0;
    for d in paired_devices().into_iter().take(2) {
        let chip = RectF { x: rx, y, w: rw.min(280.0), h: 22.0 };
        p.round_rect(chip, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
        p.text(&format!("{} ({})", d.name, d.os.label()), RectF { x: chip.x + 8.0, y: chip.y + 3.0, w: chip.w - 60.0, h: 16.0 }, &TextStyle { size: 11.0, color: theme.text, ..TextStyle::default() });
        let rem = RectF { x: chip.x + chip.w - 50.0, y: chip.y + 2.0, w: 46.0, h: 18.0 };
        p.text(tr("Remove"), rem, &TextStyle { size: 10.5, color: Rgba(0xEF, 0x44, 0x44, 0xFF), align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: rem, action: Action::Phone(PhoneAction::Unpair(d.id)), drag: false });
        y += 26.0;
    }
}

fn human_bytes(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1 << 20) as f64)
    } else if b >= 1 << 10 {
        format!("{} KB", b >> 10)
    } else {
        format!("{b} B")
    }
}
