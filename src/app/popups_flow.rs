//! Popup queue presentation, hotkey toggles, screenshot picker, and Tools/Shelf drop coordination.

use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::i18n::tr;
use crate::layout::SizeClass;
use crate::log;
use crate::panels::PanelId;
use crate::popups::{self as popup, PopupKind};
use crate::presence::{Presence, ToggleDecision, opens_on_hover, toggle_action};
use crate::search::panel::SearchAction;
use crate::tools::{self, News, capture, picker::{self, Picked, Picker}};
use crate::ui::hit::Action;

use super::App;
use super::constants::{DOCK_HOLD_MS, FADE_IN_DELAY_MS, FADE_IN_MS, FADE_OUT_MS, OSD_AWAY_MS, TIMER_POPUP};
use super::presence_loop::allows_island_action;

impl App {
    pub(super) fn toggle_island(&mut self) {
        match toggle_action(self.size == SizeClass::Expanded, self.paused) {
            ToggleDecision::Collapse => self.collapse(),
            ToggleDecision::Expand if self.presence != Presence::Hidden => {
                self.open_from_closed();
                if self.size == SizeClass::Expanded {
                    self.held_until = Some(Self::now_ms() + DOCK_HOLD_MS);
                }
            }
            ToggleDecision::Expand | ToggleDecision::Ignore => {}
        }
    }

    pub(super) fn toggle_search(&mut self) {
        let Some(idx) = self.panels.iter().position(|p| p.id() == PanelId::Search) else { return };
        if self.size == SizeClass::Expanded && !self.showing_more_top() && self.active == idx && self.panels[idx].holds_open() {
            self.collapse();
            return;
        }
        if self.show_tab(PanelId::Search) {
            self.panel_action(&Action::Search(SearchAction::Focus));
        }
    }

    pub(super) fn take_shot(&mut self, whole: bool) {
        if self.picker.take().is_some() {
            return;
        }
        let at = if whole { self.monitor.rect } else { capture::whole() };
        let grabbed = capture::grab(at).and_then(|shot| {
            if whole {
                capture::save(shot, self.tx.clone());
            } else {
                self.picker = Some(Picker::open(shot, self.hwnd(), &self.dev, &self.text, self.cfg.current.active_theme())?);
            }
            Ok(())
        });
        if let Err(e) = grabbed {
            log::debug(&format!("screenshot failed: {e}"));
            self.note(tools::panel::GLYPH_TROUBLE, tr("No screenshot"), tr("Windows didn't allow it just now"));
        }
    }

    pub(super) fn on_picker(&mut self, s: picker::Signal, lparam: LPARAM) {
        let Some(p) = &mut self.picker else { return };
        let Some(end) = p.on_signal(s, lparam, &self.dev, &self.text, self.cfg.current.active_theme()) else { return };
        self.picker = None;
        if let Picked::Part(shot) = end {
            capture::save(shot, self.tx.clone());
        }
    }

    pub(super) fn note(&mut self, glyph: char, title: &str, detail: &str) {
        self.push_popup(PopupKind::Note { glyph, title: title.into(), detail: detail.into() });
    }

    pub(super) fn on_tool(&mut self, n: &News) {
        match n {
            News::DragIn => {
                self.select_tab(PanelId::Tools);
            }
            News::Files(_) => {
                if self.show_tab(PanelId::Tools) {
                    self.held_until = Some(Self::now_ms() + DOCK_HOLD_MS);
                }
            }
            News::Shot(Ok(s)) => {
                use crate::clipboard::watch::{Payload, write};
                let copied = self.cfg.current.screenshots.copy
                    && write(self.hwnd(), Payload::Image { png: &s.png, dib: &s.dib })
                        .inspect_err(|e| log::debug(&format!("screenshot copy failed: {e}")))
                        .is_ok();
                let detail = if copied { tr("Copied, and kept in the Tools tab") } else { tr("Kept in the Tools tab") };
                self.note(tools::panel::GLYPH_SHOT, tr("Screenshot taken"), detail);
            }
            News::Shot(Err(e)) => {
                log::debug(&format!("screenshot not kept: {e}"));
                self.note(tools::panel::GLYPH_TROUBLE, tr("No screenshot"), tr("It couldn't be saved"));
            }
            News::Shots(_) | News::Progress { .. } | News::Converted { .. } => {}
        }
    }

    pub(super) fn on_shelf(&mut self, n: &crate::shelf::News) {
        use crate::shelf::News;
        let (News::Over { x, y, .. } | News::Dropped { x, y, .. }) = n else { return };
        if !self.show_tab(PanelId::Shelf) {
            return;
        }
        if matches!(n, News::Dropped { .. }) {
            self.held_until = Some(Self::now_ms() + DOCK_HOLD_MS);
        }
        let s = self.monitor.scale;
        let (x, y) = ((x - self.target_rect.left) as f32 / s, (y - self.target_rect.top) as f32 / s);
        self.with_active(|p, _| p.on_hover(x, y));
    }

    pub(super) fn on_dock_drop(&mut self, files: Vec<String>, phone: bool) {
        if files.is_empty() {
            return;
        }
        let shelf_path = crate::config::data_dir().join("shelf.json");
        let cur: crate::shelf::Shelf = crate::kept::load(&shelf_path);
        let (next_items, _) = crate::shelf::with(&cur.items, &files);
        let _ = crate::kept::save(&shelf_path, &crate::shelf::Shelf { items: next_items, moves: cur.moves });
        self.route_to_panels(&crate::events::AppEvent::Shelf(crate::shelf::News::Dropped {
            files: files.clone(),
            x: 0,
            y: 0,
            convert: false,
        }));
        if phone {
            let paths: Vec<std::path::PathBuf> = files.iter().map(std::path::PathBuf::from).filter(|p| p.exists()).collect();
            if !paths.is_empty() {
                let n = paths.len();
                crate::phone::send_files(paths, self.cfg.current.phone.auto_open_files, self.tx.clone());
                self.note('\u{E8EA}', tr("Sending to Phone"), &crate::i18n::trf("{} file(s)", &[&n]));
                return;
            }
        }
        let n = files.len();
        self.note('\u{E7B8}', tr("Saved to File Shelf"), &crate::i18n::trf("{} file(s)", &[&n]));
    }

    pub(super) fn push_popup(&mut self, k: PopupKind) {
        self.track_alarm_popup(&k);
        if self.panels.iter().any(|p| p.blocks_distractions()) && k.is_distraction() {
            return;
        }
        if is_alarm_popup(&k) && !self.paused && self.presence.blocks_island() {
            self.on_foreground();
        }
        if !allows_island_action(self.paused, self.presence) || self.size == SizeClass::Expanded {
            if k.can_wait() || is_alarm_popup(&k) {
                self.waiting.push(k);
            }
            return;
        }
        let dur = self.cfg.current.popups.duration_ms as u64;
        if k.doubles_windows() {
            popup::osd::keep_away(dur.max(OSD_AWAY_MS));
        }
        self.popups.push(k, Self::now_ms(), dur);
        self.show_current_popup();
    }

    pub(super) fn show_waiting(&mut self) {
        for k in std::mem::take(&mut self.waiting) {
            self.push_popup(k);
        }
    }

    pub(super) fn show_current_popup(&mut self) {
        let now = Self::now_ms();
        if self.popups.current(now).is_none()
            && self.cfg.current.sounds.repeat_until_off
            && let Some(next) = self.next_ringing_popup()
        {
            self.popups.push(next, now, self.cfg.current.popups.duration_ms as u64);
        }
        let showing = self.popups.current(now).map(PopupKind::size);
        let Some(size) = showing else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd()), TIMER_POPUP);
            }
            if self.size.is_popup() {
                if opens_on_hover(self.cfg.current.island.open_on) && self.cursor_inside() {
                    self.expand();
                } else {
                    self.close_popup();
                }
            }
            return;
        };
        if self.size != size {
            let _ = self.visual.set_content_opacity(0.0);
            let _ = self.visual.set_bars(None);
            self.visual.snap_content_next_shape();
            if let Err(e) = self.place(size, true) {
                log::debug(&format!("popup place failed: {e}"));
                return;
            }
            self.redraw();
            let _ = self.visual.fade_content(1.0, FADE_IN_MS, FADE_IN_DELAY_MS);
        } else {
            self.sync_closed_input(!self.shrinking);
            self.redraw();
        }
        if let Some(deadline) = self.popups.deadline() {
            let wait = deadline.saturating_sub(now).max(1) as u32;
            unsafe {
                SetTimer(Some(self.hwnd()), TIMER_POPUP, wait, None);
            }
        }
    }

    pub(super) fn close_popup(&mut self) {
        let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
        if let Err(e) = self.place(self.rest_size(), true) {
            log::debug(&format!("popup close failed: {e}"));
        }
    }
}

pub(super) fn tab_on_open(popup: Option<&PopupKind>, ids: &[PanelId], active: usize) -> usize {
    match popup {
        Some(PopupKind::Notification { .. }) => ids.iter().position(|i| *i == PanelId::Notifications).unwrap_or(active),
        Some(PopupKind::MobileCall { .. } | PopupKind::MobileNotif { .. }) => ids.iter().position(|i| *i == PanelId::Phone).unwrap_or(active),
        Some(PopupKind::Timer { .. }) => ids.iter().position(|i| *i == PanelId::Widgets).unwrap_or(active),
        Some(PopupKind::Reminder { .. }) => ids.iter().position(|i| *i == PanelId::Calendar).unwrap_or(active),
        _ => active,
    }
}

pub(super) fn app_of_popup(popup: Option<&PopupKind>) -> Option<&str> {
    match popup {
        Some(PopupKind::Notification { aumid, .. }) if !aumid.is_empty() => Some(aumid),
        _ => None,
    }
}

pub(super) fn is_alarm_popup(popup: &PopupKind) -> bool {
    matches!(popup, PopupKind::Timer { .. } | PopupKind::Reminder { .. })
}

pub(super) fn popup_clickable(popup: Option<&PopupKind>) -> bool {
    app_of_popup(popup).is_some()
        || matches!(
            popup,
            Some(PopupKind::Timer { .. } | PopupKind::Reminder { .. } | PopupKind::MobileCall { .. } | PopupKind::MobileNotif { .. } | PopupKind::MobileFile { .. } | PopupKind::ChargeLimit { .. })
        )
}

pub(super) fn popup_holds_buttons(popup: Option<&PopupKind>) -> bool {
    matches!(popup, Some(PopupKind::Timer { .. } | PopupKind::Reminder { .. } | PopupKind::MobileCall { .. }))
}
