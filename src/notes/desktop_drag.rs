//! Drag-and-drop note-card-to-folder pointer state and handlers for the Notes Desktop Modal.

use windows::Win32::Foundation::{LPARAM, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

use super::desktop_draw::DeskAction;
use super::desktop_modal::NotesDesktopHost;
use crate::clipboard::panel::now_unix_ms;
use crate::config::Rgba;

const DRAG_THRESHOLD_PX: i32 = 8;

pub(super) struct CardDrag {
    pub note_id: u64,
    pub title: String,
    pub accent: Rgba,
    pub start_px: POINT,
    pub cursor_dip: (f32, f32),
    pub active: bool,
    pub hover_folder: Option<String>,
}

impl NotesDesktopHost {
    pub(super) fn client_px(lp: LPARAM) -> POINT {
        POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16) as i16 as i32 }
    }

    pub(super) fn dip_at(&self, lp: LPARAM) -> (f32, f32) {
        let (s, pt) = (self.monitor.scale.max(1.0), Self::client_px(lp));
        ((self.hwnd_rect.left + pt.x - self.modal_rect.left) as f32 / s, (self.hwnd_rect.top + pt.y - self.modal_rect.top) as f32 / s)
    }

    pub(super) fn on_pointer_down(&mut self, lp: LPARAM) {
        let (x, y) = self.dip_at(lp);
        if self.editing_id.is_none()
            && let Some(hit) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned()
            && let DeskAction::EditCard(id) = hit.action
            && let Some(n) = self.store.notes.iter().find(|n| n.id == id)
        {
            let acc = n.color.accent(self.cfg.active_theme().accent);
            self.card_drag = Some(CardDrag {
                note_id: id, title: n.title().to_string(), accent: acc,
                start_px: Self::client_px(lp), cursor_dip: (x, y), active: false, hover_folder: None,
            });
            unsafe { SetCapture(self.hwnd); }
            return;
        }
        self.handle_click(lp);
    }

    pub(super) fn on_pointer_move(&mut self, lp: LPARAM) {
        let (pt, (x, y)) = (Self::client_px(lp), self.dip_at(lp));
        let hover = self.folder_drops.iter().find(|(r, _)| r.contains(x, y)).map(|(_, name)| name.clone());
        let mut need_redraw = false;
        if let Some(ref mut drag) = self.card_drag {
            if (pt.x - drag.start_px.x).abs() + (pt.y - drag.start_px.y).abs() >= DRAG_THRESHOLD_PX {
                drag.active = true;
            }
            drag.cursor_dip = (x, y);
            if drag.active {
                drag.hover_folder = hover;
                need_redraw = true;
            }
        }
        if need_redraw { self.redraw(); }
    }

    pub(super) fn on_pointer_up(&mut self, lp: LPARAM) {
        let Some(drag) = self.card_drag.take() else { return };
        unsafe { let _ = ReleaseCapture(); }
        if !drag.active {
            self.handle_click(lp);
            return;
        }
        if let Some(target) = drag.hover_folder
            && let Some(n) = self.store.notes.iter_mut().find(|n| n.id == drag.note_id)
            && (target == "Trash" || n.is_trashed() || !n.folder_name().eq_ignore_ascii_case(&target))
        {
            if target == "Trash" {
                n.trashed_at = Some(now_unix_ms());
                n.pinned = false;
            } else {
                n.folder = target;
                n.trashed_at = None;
            }
            n.at_ms = now_unix_ms();
            self.store.dirty = true;
            self.save_and_notify();
        }
        self.redraw();
    }
}
