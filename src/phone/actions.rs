//! Action dispatch helpers for `PhonePanel`.

use super::bt_bridge::connect_or_open_settings;
use super::panel::{PhoneAction, PhonePanel, PhoneView};
use super::qr::QrMatrix;
use super::{begin_pairing, call_cmd, dial, dismiss_notif, open_url, pull_file, push_clipboard, reply_notif, request_browse, send_cmd, unpair, web_share_url};
use crate::clipboard::watch::{self, Payload};
use crate::i18n::{tr, trf};
use crate::panels::Ctx;

pub(super) fn dispatch(panel: &mut PhonePanel, act: &PhoneAction, ctx: &mut Ctx) {
    match act {
        PhoneAction::View(v) => {
            panel.view = *v;
            panel.scroll = 0.0;
            if *v == PhoneView::Pair && panel.pair.is_none() {
                panel.pair = begin_pairing();
            } else if *v == PhoneView::Files && panel.entries.is_empty() {
                request_browse(panel.scope);
            }
        }
        PhoneAction::FocusInput => panel.input.focus(ctx.hwnd),
        PhoneAction::Cmd(cmd) => {
            if !send_cmd(*cmd) {
                panel.status = Some(tr("No phone connected on Wi-Fi").into());
            }
        }
        PhoneAction::Call(cmd) => {
            call_cmd(*cmd, None);
        }
        PhoneAction::DialText => {
            let text = panel.input.text.trim().to_string();
            if !text.is_empty() && dial(&text) {
                panel.status = Some(trf("Dialing {} on phone", &[&text]));
                panel.input.text.clear();
            }
        }
        PhoneAction::OpenUrlText => {
            let text = panel.input.text.trim().to_string();
            if !text.is_empty() && open_url(&text) {
                panel.status = Some(tr("Opened link on phone").into());
                panel.input.text.clear();
            }
        }
        PhoneAction::PushClipboard => {
            if let Some(text) = watch::read_text(ctx.hwnd).filter(|t| !t.trim().is_empty()) {
                if push_clipboard(&text) {
                    panel.status = Some(tr("Sent clipboard to phone").into());
                }
            } else {
                panel.status = Some(tr("Clipboard is empty").into());
            }
        }
        PhoneAction::PushShelf => panel.send_shelf(ctx),
        PhoneAction::StartReply(id) => {
            panel.reply_to = Some(id.clone());
            panel.input.text.clear();
            panel.input.focus(ctx.hwnd);
        }
        PhoneAction::SendReply => {
            if let Some(id) = panel.reply_to.take() {
                let msg = panel.input.text.trim().to_string();
                if !msg.is_empty() && reply_notif(&id, &msg) {
                    panel.status = Some(tr("Reply sent").into());
                }
                panel.input.text.clear();
            }
        }
        PhoneAction::DismissNotif(id) => {
            panel.notifs.retain(|n| n.id != *id);
            dismiss_notif(id);
        }
        PhoneAction::Browse(scope) => {
            panel.scope = *scope;
            request_browse(*scope);
        }
        PhoneAction::PullOpen { id, name, size } => {
            pull_file(id.clone(), name.clone(), *size, true, ctx.cfg.phone.download_dir.clone(), ctx.tx.clone());
            panel.status = Some(trf("Opening {}…", &[name]));
        }
        PhoneAction::RefreshPair => {
            if panel.web_qr {
                panel.web_share = web_share_url().map(|(u, ip, p)| {
                    let qr = QrMatrix::encode(u.as_bytes());
                    (u, ip, p, qr)
                });
            } else {
                panel.pair = begin_pairing();
            }
        }
        PhoneAction::ToggleQrMode => {
            panel.web_qr = !panel.web_qr;
            if panel.web_qr && panel.web_share.is_none() {
                panel.web_share = web_share_url().map(|(u, ip, p)| {
                    let qr = QrMatrix::encode(u.as_bytes());
                    (u, ip, p, qr)
                });
            }
        }
        PhoneAction::CopyPairUri => {
            if panel.web_qr {
                if let Some((u, _, _, _)) = &panel.web_share {
                    let _ = watch::write(ctx.hwnd, Payload::Text(u));
                    panel.status = Some(tr("Browser share link copied").into());
                }
            } else if let Some(ps) = &panel.pair {
                let _ = watch::write(ctx.hwnd, Payload::Text(&ps.uri()));
                panel.status = Some(tr("Pairing link copied").into());
            }
        }
        PhoneAction::Unpair(id) => {
            unpair(id);
            if panel.device.as_ref().is_some_and(|d| d.id == *id) {
                panel.device = None;
                panel.notifs.clear();
            }
            panel.pair = begin_pairing();
        }
        PhoneAction::BluetoothAudio => {
            connect_or_open_settings(panel.device.as_ref().map_or("", |d| d.name.as_str()));
        }
    }
}
