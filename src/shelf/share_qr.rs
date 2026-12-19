//! Instant LAN browser QR generator & card overlay for Shelf items.

use std::path::PathBuf;
use std::time::Instant;

use super::Item;
use super::panel::{ShelfAction, ShelfPanel};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::phone::{PhoneNews, TransferView, qr::QrMatrix};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) fn on_phone_event(panel: &mut ShelfPanel, pn: &PhoneNews) -> bool {
    match pn {
        PhoneNews::TransferProgress { name, done, total, sending: true, bps, index, count } => {
            panel.trouble = None;
            panel.phone_note = None;
            panel.note_at = None;
            panel.transfer = Some(TransferView { name: name.clone(), done: *done, total: *total, sending: true, bps: *bps, index: *index, count: *count });
            true
        }
        PhoneNews::FileSent { count, trouble } => {
            panel.transfer = None;
            panel.trouble = None;
            panel.phone_note = Some(trouble.clone().unwrap_or_else(|| trf("Sent {} file(s) to phone", &[count])));
            panel.note_at = Some(Instant::now());
            true
        }
        PhoneNews::TransferTrouble(msg) => {
            panel.transfer = None;
            panel.trouble = None;
            panel.phone_note = Some(msg.clone());
            panel.note_at = Some(Instant::now());
            true
        }
        _ => false,
    }
}

#[derive(Clone)]
pub(super) struct ShareQr {
    pub url: String,
    pub qr: QrMatrix,
}

impl ShareQr {
    pub fn from_items(items: &[Item]) -> Option<Self> {
        let paths: Vec<PathBuf> = items.iter().map(|i| PathBuf::from(&i.path)).filter(|p| p.exists()).collect();
        if paths.is_empty() {
            return None;
        }
        crate::phone::set_shelf_share(paths);
        let (url, _, _) = crate::phone::shelf_share_url()?;
        let qr = QrMatrix::encode(url.as_bytes());
        Some(Self { url, qr })
    }

    pub fn draw(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let faint = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16);
        p.round_rect(area, 10.0, Rgba(0x0D, 0x12, 0x24, 0xEC));
        p.round_rect_stroke(area, 10.0, 1.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x55));

        let side = (area.h - 24.0).clamp(72.0, 132.0);
        let qr_box = RectF { x: area.x + 14.0, y: area.y + (area.h - side) / 2.0, w: side, h: side };
        p.round_rect(qr_box, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
        let quiet = 6.0;
        let step = (side - 2.0 * quiet) / self.qr.size.max(1) as f32;
        for row in 0..self.qr.size {
            for col in 0..self.qr.size {
                if self.qr.get(col, row) {
                    p.fill_rect(
                        RectF { x: qr_box.x + quiet + col as f32 * step, y: qr_box.y + quiet + row as f32 * step, w: step + 0.15, h: step + 0.15 },
                        Rgba(0x0B, 0x10, 0x20, 0xFF),
                    );
                }
            }
        }

        let tx = qr_box.x + side + 16.0;
        let tw = (area.x + area.w - tx - 14.0).max(60.0);
        p.text(tr("Scan with phone camera"), RectF { x: tx, y: qr_box.y + 4.0, w: tw, h: 18.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
        p.text(tr("Works in Safari or Chrome on same Wi-Fi"), RectF { x: tx, y: qr_box.y + 24.0, w: tw, h: 16.0 }, &TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() });
        p.text(&self.url, RectF { x: tx, y: qr_box.y + 44.0, w: tw, h: 16.0 }, &TextStyle { size: 10.5, mono: true, color: theme.accent, ..TextStyle::default() });

        let copy_r = RectF { x: tx, y: qr_box.y + side - 26.0, w: 92.0, h: 26.0 };
        p.round_rect(copy_r, 6.0, faint);
        p.text(tr("Copy link"), copy_r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: copy_r, action: Action::Shelf(ShelfAction::CopyQr), drag: false });

        let close_r = RectF { x: copy_r.x + copy_r.w + 8.0, y: copy_r.y, w: 72.0, h: 26.0 };
        p.round_rect(close_r, 6.0, faint);
        p.text(tr("Close"), close_r, &TextStyle { size: 11.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: close_r, action: Action::Shelf(ShelfAction::ToggleQr), drag: false });
    }
}
