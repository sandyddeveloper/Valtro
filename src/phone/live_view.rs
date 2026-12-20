//! Redesigned `Phone -> Live` view: clean hero pairing state, spacious remote controls, and Transfer Hub.

use super::cached_entries;
use super::panel::{PhoneAction, PhonePanel, PhoneView};
use super::protocol::{CallActionCmd, CallPhase, DeviceCmd};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 8.0;

pub(super) fn draw_live(p: &mut Painter, r: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let call_active = !matches!(state.call.phase, CallPhase::Idle | CallPhase::Ended);
    if state.device.is_none() && state.notifs.is_empty() && !call_active {
        draw_unpaired_hero(p, r, state, hits);
        return;
    }
    let left_w = (r.w * 0.45).floor();
    let left = RectF { w: left_w, ..r };
    let right = RectF { x: r.x + left_w + GAP, w: (r.w - left_w - GAP).max(0.0), ..r };
    draw_remote_card(p, left, state, call_active, hits);
    draw_right_card(p, right, state, hits);
}

fn draw_unpaired_hero(p: &mut Painter, r: RectF, state: &PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let left_w = (r.w * 0.46).floor();
    let left = RectF { w: left_w, ..r };
    let right = RectF { x: r.x + left_w + GAP, w: (r.w - left_w - GAP).max(0.0), ..r };

    p.round_rect(left, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
    p.round_rect_stroke(left, 12.0, 1.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x35));
    let badge = RectF { x: left.x + 12.0, y: left.y + 12.0, w: 32.0, h: 32.0 };
    p.round_rect(badge, 9.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x30));
    p.icon('\u{E8EA}', badge, 15.0, theme.accent);

    p.text(tr("Connect your phone"), RectF { x: left.x + 52.0, y: left.y + 11.0, w: left.w - 64.0, h: 18.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
    p.text(tr("Link on Wi-Fi or share via browser"), RectF { x: left.x + 52.0, y: left.y + 30.0, w: left.w - 64.0, h: 16.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });

    let mid_r = RectF { x: left.x + 12.0, y: left.y + 52.0, w: left.w - 24.0, h: 24.0 };
    p.round_rect(mid_r, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0A));
    let mid_txt = super::paired_devices()
        .into_iter()
        .next()
        .map_or_else(|| tr("Open Valtro Mobile to scan QR").into(), |d| trf("Waiting for {} on Wi-Fi…", &[&d.name]));
    p.text(&mid_txt, RectF { x: mid_r.x + 9.0, w: mid_r.w - 18.0, ..mid_r }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });

    let btn_y = left.y + left.h - 38.0;
    let half_w = ((left.w - 30.0) / 2.0).max(70.0);
    let pair_r = RectF { x: left.x + 12.0, y: btn_y, w: half_w, h: 26.0 };
    p.round_rect(pair_r, 8.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x55));
    p.text(tr("Pair App QR"), pair_r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(HitRegion { rect: pair_r, action: Action::Phone(PhoneAction::View(PhoneView::Pair)), drag: false });

    let web_r = RectF { x: pair_r.x + half_w + 6.0, y: btn_y, w: half_w, h: 26.0 };
    p.round_rect(web_r, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18));
    p.text(tr("Browser QR"), web_r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(HitRegion { rect: web_r, action: Action::Phone(PhoneAction::OpenBrowserQr), drag: false });

    p.round_rect(right, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0C));
    p.text(tr("Wireless Phone Hub"), RectF { x: right.x + 12.0, y: right.y + 10.0, w: right.w - 24.0, h: 18.0 }, &TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() });

    let bt_sub = if state.bt.connected && state.bt.hfp_audio { k!("Connected") } else { k!("Windows BT settings") };
    let features = [
        ('\u{E7B8}', k!("Send Shelf"), k!("Push staged files"), Some(PhoneAction::OpenBrowserQr)),
        ('\u{E8B7}', k!("Browse Files"), k!("Phone Shared Folder"), Some(PhoneAction::View(PhoneView::Files))),
        ('\u{EA8F}', k!("Remote & Ring"), k!("Media, Vol & Ring"), Some(PhoneAction::View(PhoneView::Pair))),
        ('\u{E702}', k!("Bluetooth Audio"), bt_sub, Some(PhoneAction::BluetoothAudio)),
    ];
    let cw = (right.w - 30.0) / 2.0;
    let ch = ((right.h - 42.0) / 2.0).clamp(32.0, 44.0);
    for (idx, (glyph, title, desc, act)) in features.into_iter().enumerate() {
        let (cx, cy) = (idx % 2, idx / 2);
        let tile = RectF { x: right.x + 12.0 + cx as f32 * (cw + 6.0), y: right.y + 34.0 + cy as f32 * (ch + 6.0), w: cw, h: ch };
        p.round_rect(tile, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
        p.icon(glyph, RectF { x: tile.x + 8.0, y: tile.y + (tile.h - 16.0) / 2.0, w: 16.0, h: 16.0 }, 13.0, theme.accent);
        p.text(tr(title), RectF { x: tile.x + 28.0, y: tile.y + 4.0, w: tile.w - 34.0, h: 15.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.text, ..TextStyle::default() });
        p.text(tr(desc), RectF { x: tile.x + 28.0, y: tile.y + 18.0, w: tile.w - 34.0, h: 13.0 }, &TextStyle { size: 9.0, color: theme.subtext, ..TextStyle::default() });
        if let Some(a) = act {
            hits.push(HitRegion { rect: tile, action: Action::Phone(a), drag: false });
        }
    }
}

fn draw_remote_card(p: &mut Painter, r: RectF, state: &PhonePanel, call_active: bool, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let top_h = if call_active { 74.0 } else { 30.0 };
    let head = RectF { h: top_h, ..r };

    if call_active {
        p.round_rect(head, 12.0, Rgba(0x22, 0xC5, 0x5E, 0x22));
        p.round_rect_stroke(head, 12.0, 1.0, Rgba(0x34, 0xD3, 0x99, 0x55));
        let who = if state.call.caller.is_empty() { &state.call.number } else { &state.call.caller };
        p.text(who, RectF { x: head.x + 10.0, y: head.y + 7.0, w: head.w - 20.0, h: 18.0 }, &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() });
        let hfp = if state.bt.connected && state.bt.hfp_audio { tr("Bluetooth voice ready") } else { tr("Tap BT for call audio") };
        p.text(hfp, RectF { x: head.x + 10.0, y: head.y + 25.0, w: head.w - 20.0, h: 14.0 }, &TextStyle { size: 10.0, color: theme.subtext, ..TextStyle::default() });
        let btns = [
            (tr("Answer"), Rgba(0x22, 0xC5, 0x5E, 0x80), PhoneAction::Call(CallActionCmd::Answer)),
            (tr("Decline"), Rgba(0xEF, 0x44, 0x44, 0x80), PhoneAction::Call(CallActionCmd::Decline)),
            (tr("BT"), Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x40), PhoneAction::BluetoothAudio),
        ];
        super::render::draw_mini_row(p, RectF { x: head.x + 10.0, y: head.y + 44.0, w: head.w - 20.0, h: 22.0 }, &btns, hits);
    } else {
        p.round_rect(head, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
        let net_txt = if state.wifi_name.is_empty() { tr("Same Wi-Fi") } else { state.wifi_name.as_str() };
        p.icon('\u{E701}', RectF { x: head.x + 8.0, y: head.y + 6.0, w: 16.0, h: 18.0 }, 11.5, theme.accent);
        p.text(net_txt, RectF { x: head.x + 28.0, y: head.y + 7.0, w: head.w - 118.0, h: 16.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.text, ..TextStyle::default() });
        let bt_ok = state.bt.connected && state.bt.hfp_audio;
        let bt_r = RectF { x: head.x + head.w - 86.0, y: head.y + 4.0, w: 80.0, h: 22.0 };
        p.round_rect(bt_r, 7.0, if bt_ok { Rgba(0x22, 0xC5, 0x5E, 0x35) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16) });
        p.text(if bt_ok { tr("BT Audio") } else { tr("Connect BT") }, bt_r, &TextStyle { size: 10.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: bt_r, action: Action::Phone(PhoneAction::BluetoothAudio), drag: false });
    }

    let grid_y = head.y + head.h + 6.0;
    let cmds = [
        ('\u{E768}', k!("Media"), PhoneAction::Cmd(DeviceCmd::PlayPause)),
        ('\u{E893}', k!("Next"), PhoneAction::Cmd(DeviceCmd::Next)),
        ('\u{E993}', k!("Vol-"), PhoneAction::Cmd(DeviceCmd::VolDown)),
        ('\u{E995}', k!("Vol+"), PhoneAction::Cmd(DeviceCmd::VolUp)),
        ('\u{EA8F}', k!("Ring"), PhoneAction::Cmd(DeviceCmd::FindPhone)),
        ('\u{E708}', k!("DND"), PhoneAction::Cmd(DeviceCmd::ToggleDnd)),
        ('\u{E7B8}', k!("Shelf"), PhoneAction::PushShelf),
        ('\u{E8B7}', k!("Files"), PhoneAction::View(PhoneView::Files)),
    ];
    let cols = 4;
    let tile_w = (r.w - 3.0 * 5.0) / cols as f32;
    let tile_h = ((r.h - top_h - 14.0) / 2.0).clamp(32.0, 50.0);
    for (idx, (glyph, key, act)) in cmds.into_iter().enumerate() {
        let (cx, cy) = (idx % cols, idx / cols);
        let tile = RectF { x: r.x + cx as f32 * (tile_w + 5.0), y: grid_y + cy as f32 * (tile_h + 5.0), w: tile_w, h: tile_h };
        p.round_rect(tile, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
        p.round_rect_stroke(tile, 10.0, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
        p.icon(glyph, RectF { h: tile.h * 0.56, ..tile }, 14.0, theme.text);
        p.text(tr(key), RectF { y: tile.y + tile.h * 0.52, h: tile.h * 0.44, ..tile }, &TextStyle { size: 10.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: tile, action: Action::Phone(act), drag: false });
    }
}

fn draw_right_card(p: &mut Painter, r: RectF, state: &mut PhonePanel, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0C));
    if state.notifs.is_empty() {
        draw_transfer_hub(p, r, hits);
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

fn draw_transfer_hub(p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.text(tr("Transfer & Files"), RectF { x: r.x + 12.0, y: r.y + 10.0, w: r.w - 90.0, h: 18.0 }, &TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() });
    let open_f = RectF { x: r.x + r.w - 78.0, y: r.y + 8.0, w: 66.0, h: 20.0 };
    p.round_rect(open_f, 7.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x35));
    p.text(tr("Files"), open_f, &TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push(HitRegion { rect: open_f, action: Action::Phone(PhoneAction::View(PhoneView::Files)), drag: false });

    let n_cached = cached_entries().iter().filter(|e| !e.is_dir).count();
    let files_sub = if n_cached > 0 {
        trf("{} indexed in Search & Files", &[&n_cached])
    } else {
        tr("Pull photos, docs & downloads from phone").into()
    };
    let rows = [
        ('\u{E7B8}', tr("Send Shelf to phone"), tr("Push staged files or drag onto Dock").to_string(), PhoneAction::PushShelf),
        ('\u{E8B7}', tr("Browse Shared Folder"), files_sub, PhoneAction::View(PhoneView::Files)),
        ('\u{ED14}', tr("Share via Browser QR"), tr("Instant Safari / Chrome Wi-Fi link").to_string(), PhoneAction::OpenBrowserQr),
    ];
    let row_h = ((r.h - 46.0) / 3.0).clamp(26.0, 36.0);
    for (idx, (glyph, title, sub, act)) in rows.into_iter().enumerate() {
        let row = RectF { x: r.x + 10.0, y: r.y + 34.0 + idx as f32 * (row_h + 5.0), w: r.w - 20.0, h: row_h };
        p.round_rect(row, 9.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x10));
        p.icon(glyph, RectF { x: row.x + 8.0, y: row.y + (row.h - 16.0) / 2.0, w: 16.0, h: 16.0 }, 13.0, theme.accent);
        p.text(title, RectF { x: row.x + 30.0, y: row.y + 3.0, w: row.w - 48.0, h: 15.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.text, ..TextStyle::default() });
        p.text(&sub, RectF { x: row.x + 30.0, y: row.y + 17.0, w: row.w - 48.0, h: 13.0 }, &TextStyle { size: 9.5, color: theme.subtext, ..TextStyle::default() });
        hits.push(HitRegion { rect: row, action: Action::Phone(act), drag: false });
    }
}
