//! Action dispatch helpers for `PhonePanel`.

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};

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
            panel.filter.release();
            if *v == PhoneView::Pair && panel.pair.is_none() {
                panel.pair = begin_pairing();
            } else if *v == PhoneView::Files && panel.entries.is_empty() {
                request_browse(panel.scope, panel.current_folder.clone());
            }
        }
        PhoneAction::FocusInput => {
            panel.filter.release();
            panel.input.focus(ctx.hwnd);
        }
        PhoneAction::FocusFilter => {
            panel.input.release();
            panel.filter.focus(ctx.hwnd);
        }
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
            panel.folder_stack.clear();
            panel.current_folder = None;
            panel.folder_label.clear();
            panel.selected.clear();
            panel.scroll = 0.0;
            request_browse(*scope, None);
        }
        PhoneAction::OpenFolder { id, name } => {
            panel.folder_stack.push((panel.current_folder.take(), std::mem::take(&mut panel.folder_label)));
            panel.current_folder = Some(id.clone());
            panel.folder_label = name.clone();
            panel.selected.clear();
            panel.scroll = 0.0;
            request_browse(panel.scope, Some(id.clone()));
        }
        PhoneAction::FolderUp => {
            let (prev_id, prev_label) = panel.folder_stack.pop().unwrap_or((None, String::new()));
            panel.current_folder = prev_id.clone();
            panel.folder_label = prev_label;
            panel.selected.clear();
            panel.scroll = 0.0;
            request_browse(panel.scope, prev_id);
        }
        PhoneAction::ToggleSelect(id) => {
            if !panel.selected.remove(id) {
                panel.selected.insert(id.clone());
            }
        }
        PhoneAction::SelectAllFiles => {
            let q = panel.filter.text.trim().to_lowercase();
            let matching: Vec<String> = panel.entries.iter()
                .filter(|e| !e.is_dir && (q.is_empty() || e.name.to_lowercase().contains(&q)))
                .map(|e| e.id.clone())
                .collect();
            if !matching.is_empty() && matching.iter().all(|id| panel.selected.contains(id)) {
                for id in matching { panel.selected.remove(&id); }
            } else {
                panel.selected.extend(matching);
            }
        }
        PhoneAction::PullSelected => {
            let items: Vec<(String, String, u64)> = panel.entries.iter()
                .filter(|e| !e.is_dir && panel.selected.contains(&e.id))
                .map(|e| (e.id.clone(), e.name.clone(), e.size))
                .collect();
            if !items.is_empty() {
                let n = items.len();
                super::pull_files(items, false, ctx.cfg.phone.download_dir.clone(), ctx.tx.clone());
                panel.selected.clear();
                panel.set_status(trf("Downloading {} file(s)…", &[&n]));
            }
        }
        PhoneAction::CancelTransfer => {
            super::cancel_transfer();
        }
        PhoneAction::PullOpen { id, name, size } => {
            pull_file(id.clone(), name.clone(), *size, true, ctx.cfg.phone.download_dir.clone(), ctx.tx.clone());
            panel.set_status(trf("Opening {}…", &[name]));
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

pub(super) fn on_char(panel: &mut PhonePanel, c: char) -> bool {
    if panel.filter.active() {
        panel.filter.type_char(c);
        panel.scroll = 0.0;
        return true;
    }
    if !panel.input.active() {
        return false;
    }
    panel.input.type_char(c);
    true
}

pub(super) fn on_key(panel: &mut PhonePanel, key: VIRTUAL_KEY) -> bool {
    if panel.filter.active() {
        if key == VK_ESCAPE {
            panel.filter.text.clear();
            panel.filter.release();
            return true;
        }
        if key == VK_RETURN {
            panel.filter.release();
            return true;
        }
        return false;
    }
    if !panel.input.active() {
        return false;
    }
    if key == VK_ESCAPE {
        panel.reply_to = None;
        panel.input.text.clear();
        panel.input.release();
        return true;
    }
    if key == VK_RETURN && let Some(id) = panel.reply_to.take() {
        let text = panel.input.text.trim().to_string();
        if !text.is_empty() {
            reply_notif(&id, &text);
        }
        panel.input.text.clear();
        return true;
    }
    false
}
