//! Fixed-drive usage tile rendering for `WidgetsPanel`.

use super::drives::{self, Drive, LINE_H};
use super::panel::{BUTTON_ALPHA, WidgetAction, draw_tile_surface, faint, text_style};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

/// A drive's card: its corners, and the room beside its words.
const CARD_RADIUS: f32 = 9.0;
const CARD_SIDE: f32 = 10.0;
const CARD_SIDE_NARROW: f32 = 4.0;
const DRIVES_HEAD: f32 = 22.0;

/// Renders the fixed-drives tile and registers click targets to open each drive.
pub(super) struct DrivesCard;

impl DrivesCard {
    pub(super) fn draw(p: &mut Painter, r: RectF, drives: &[Drive], hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = draw_tile_surface(p, r);
        let head = RectF { h: 18.0, ..inner };
        let right = TextStyle { align: Align::Right, ..text_style(11.0, 400, theme.subtext) };
        p.text(tr("Drives"), head, &text_style(12.5, 600, theme.text));
        let inner = RectF { y: inner.y + DRIVES_HEAD, h: inner.h - DRIVES_HEAD, ..inner };
        let cells = drives::cells(drives.len(), inner);
        let left_out = drives.len() - cells.len();
        if left_out > 0 {
            p.text(&trf("+{} more", &[&left_out]), head, &right);
        }
        for (d, cell) in drives.iter().zip(&cells) {
            let wide = cell.w == inner.w;
            let card = drives::card(*cell);
            p.round_rect(card, CARD_RADIUS, faint(theme.text, BUTTON_ALPHA));
            hits.push(HitRegion { rect: card, action: Action::Widget(WidgetAction::OpenDrive(d.letter)), drag: false });
            let side = if wide { CARD_SIDE } else { CARD_SIDE_NARROW };
            let top = card.y + (card.h - LINE_H) / 2.0;
            let line = RectF { x: card.x + side, y: top, w: card.w - 2.0 * side, h: 16.0 };
            let name = if wide { trf("Drive {}", &[&d.letter]) } else { d.letter.to_string() };
            let free = if wide { trf("{} free", &[&d.free]) } else { d.free.clone() };
            p.text(&name, line, &text_style(11.5, 400, theme.text));
            p.text(&free, line, &right);
            p.progress(RectF { y: top + LINE_H - 6.0, h: 4.0, ..line }, d.value, theme.accent);
        }
    }
}
