//! Island expansion, collapse, tab switching/reordering, and panel event routing.

use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::KillTimer;

use crate::config;
use crate::events::AppEvent;
use crate::layout::SizeClass;
use crate::log;
use crate::panels::{self, Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::presence::{rest_size, unseen};
use crate::ui::hit::Action;
use crate::ui::tabs::{TabSlide, step_tab};

use super::App;
use super::constants::{DOCK_HOLD_MS, FADE_IN_DELAY_MS, FADE_IN_MS, FADE_OUT_MS, TIMER_POPUP, TIMER_TICK};
use super::popups_flow::tab_on_open;
use super::presence_loop::allows_island_action;
use super::render_sync::needs_redraw;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ControlsAction {
    Notch,
    WindowsQuickSettings,
}

impl App {
    pub(super) fn is_live(&self) -> bool {
        self.panels.iter().any(|p| p.live().is_some())
    }

    pub(super) fn rest_size(&self) -> SizeClass {
        let island = &self.cfg.current.island;
        let wide_music = island.music_title || (self.cfg.current.music.lyrics && self.cfg.current.music.closed_lyrics);
        app_rest_size(self.presence, self.is_live(), island.idle, island.music_line, wide_music, self.privacy_active() || self.focus_active() || self.has_active_alarm())
    }

    pub(super) fn rest_is_seen(&self, size: SizeClass) -> bool {
        let active = self.privacy_active() || self.focus_active() || self.has_active_alarm();
        app_rest_seen(self.presence, size, self.is_live(), self.cfg.current.island.idle, active)
    }

    pub(super) fn rest_changed(&self) -> bool {
        let closed = self.size != SizeClass::Expanded && !self.size.is_popup();
        let rest = self.rest_size();
        let seen = self.rest_is_seen(rest);
        closed && !self.paused && self.presence != crate::presence::Presence::Hidden && (self.size != rest || self.visual.is_seen() != seen)
    }

    pub(super) fn refresh_rest(&mut self) {
        if !self.rest_changed() {
            return;
        }
        let was_seen = self.visual.is_seen();
        let before_anims = self.shape_animations;
        if was_seen {
            let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
        }
        let _ = self.visual.set_bars(None);
        if let Err(e) = self.place(self.rest_size(), true) {
            log::debug(&format!("rest size failed: {e}"));
            return;
        }
        if !was_seen || self.shape_animations == before_anims {
            self.redraw();
            let _ = self.visual.fade_content(1.0, FADE_IN_MS, 0);
        }
    }

    /// Gives an event to every panel; redraws if any of them changed.
    pub(super) fn route_to_panels(&mut self, e: &AppEvent) {
        let hwnd = self.tx.hwnd();
        let before = self.panels.iter().find_map(|p| p.live()).map(|l| l.color);
        let mut changed = false;
        for p in self.panels.iter_mut().chain(self.suite.more_panels.iter_mut()) {
            let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
            changed |= p.on_event(e, &mut ctx);
        }
        let after = self.panels.iter().find_map(|p| p.live()).map(|l| l.color);
        if !self.rest_changed() {
            if needs_redraw(self.size, changed, before, after) {
                self.redraw();
            }
            self.update_bars();
        }
        self.refresh_rest();
        let popups: Vec<PopupKind> = self.panels.iter_mut().chain(self.suite.more_panels.iter_mut()).flat_map(|p| p.take_popups()).collect();
        for k in popups {
            self.push_popup(k);
        }
    }

    pub(super) fn open_from_closed(&mut self) {
        self.pick_first_tab();
        let ids: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        self.active = tab_on_open(self.popups.current(Self::now_ms()), &ids, self.active);
        if self.panels.get(self.active).is_some_and(|p| p.id() == PanelId::Notes)
            && let Some(idx) = self.panels.iter().position(|p| p.id() != PanelId::Notes) { self.active = idx; }
        self.expand();
    }

    pub(super) fn expand(&mut self) {
        if !allows_island_action(self.paused, self.presence) || self.size == SizeClass::Expanded {
            return;
        }
        self.ptr.tab_slide = TabSlide::default();
        self.waiting.extend(self.popups.clear());
        unsafe {
            let _ = KillTimer(Some(self.hwnd()), TIMER_POPUP);
        }
        let _ = self.visual.set_content_opacity(0.0);
        let _ = self.visual.set_bars(None);
        if let Err(e) = self.place(SizeClass::Expanded, true) {
            log::debug(&format!("expand failed: {e}"));
            return;
        }
        self.with_active(|p, ctx| p.on_open(ctx));
        self.redraw();
        self.look_at_wallpaper(false);
        let _ = self.visual.fade_content(1.0, FADE_IN_MS, FADE_IN_DELAY_MS);
    }

    pub(super) fn collapse(&mut self) {
        self.collapse_pending = false;
        self.held_until = None;
        if self.size != SizeClass::Expanded { return; }
        self.dwell.block_until_leave();
        self.end_tab_drag();
        self.ptr.reset_on_collapse();
        self.scroll_ctl.reset_on_collapse();
        unsafe {
            if GetCapture() == self.hwnd() { let _ = ReleaseCapture(); }
            let _ = KillTimer(Some(self.hwnd()), TIMER_TICK);
        }
        let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
        self.with_active(|p, ctx| p.on_close(ctx));
        self.suite.more_open = false;
        if let Err(e) = self.place(self.rest_size(), true) { log::debug(&format!("collapse failed: {e}")); }
    }

    pub(super) fn with_active<R>(&mut self, f: impl FnOnce(&mut dyn Panel, &mut Ctx) -> R) -> R {
        let hwnd = self.tx.hwnd();
        let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
        if self.suite.more_open && !self.suite.more_panels.is_empty() {
            f(self.suite.more_panels[self.suite.more_active].as_mut(), &mut ctx)
        } else {
            f(self.panels[self.active].as_mut(), &mut ctx)
        }
    }

    pub(super) fn open_controls(&mut self) {
        let tab = self.panels.iter().position(|p| p.id() == PanelId::Controls);
        let can = tab.is_some() && allows_island_action(self.paused, self.presence);
        let open = self.size == SizeClass::Expanded;
        match (controls_action(can), tab) {
            (ControlsAction::Notch, Some(idx)) if open && !self.showing_more_top() && self.active == idx => self.collapse(),
            (ControlsAction::Notch, Some(_)) if open => self.select_tab(PanelId::Controls),
            (ControlsAction::Notch, Some(idx)) => {
                (self.suite.more_open, self.active) = (false, idx);
                self.expand();
                if self.size == SizeClass::Expanded { self.held_until = Some(unsafe { GetTickCount64() } + DOCK_HOLD_MS); }
            }
            _ => crate::controls::system::send_keys(&[VK_LWIN.0, u16::from(b'A')]),
        }
    }

    fn pick_first_tab(&mut self) {
        let (at, playing) = (|id| self.panels.iter().position(|p| p.id() == id), self.panels.iter().any(|p| p.live().is_some()));
        (self.active, self.stood_in) = first_tab(self.active, at(PanelId::Music), at(PanelId::Calendar), playing, self.stood_in);
    }

    pub(super) fn turn_tabs(&mut self, delta: i32) {
        let (step, len) = (self.ptr.tab_wheel.turn(delta), self.panels.len());
        let mut to = step_tab(self.active, len, step);
        if step != 0 && self.panels.get(to).is_some_and(|p| p.id() == PanelId::Notes) {
            let next = step_tab(to, len, step.signum());
            if next != self.active { to = next; } else { return; }
        }
        if to != self.active && self.panels.get(to).is_some_and(|p| p.id() != PanelId::Notes) { self.select_tab(self.panels[to].id()); }
    }

    pub(super) fn select_tab(&mut self, id: PanelId) {
        if id == PanelId::Notes { self.open_notes_modal(); return; }
        self.stood_in = false;
        let Some(idx) = self.panels.iter().position(|p| p.id() == id) else { return };
        if idx == self.active && !self.showing_more_top() { return; }
        self.with_active(|p, ctx| p.on_close(ctx));
        self.suite.more_open = false;
        self.scroll_ctl.reset_on_tab_change();
        if !matches!(self.ptr.tab_drag, Some((_, _, true))) { self.ptr.tab_slide.start(self.active, idx, Self::now_ms()); }
        self.active = idx;
        self.with_active(|p, ctx| p.on_open(ctx));
        self.redraw();
    }

    pub(super) fn drag_tab(&mut self, x: f32) {
        let Some((id, start, moved)) = self.ptr.tab_drag else { return };
        if !moved && (x - start).abs() < 6.0 { return; }
        self.ptr.tab_drag = Some((id, start, true));
        self.ptr.tab_slide = TabSlide::default();
        if !moved && id != PanelId::Notes { self.select_tab(id); }
        let under = self.hits.iter().find_map(|h| match h.action { Action::SelectTab(t) if x >= h.rect.x && x < h.rect.x + h.rect.w => Some(t), _ => None });
        let at = |t| self.panels.iter().position(|p| p.id() == t);
        let (Some(from), Some(to)) = (at(id), under.and_then(at)) else { return };
        if from == to { return; }
        let active = self.panels[self.active].id();
        let panel = self.panels.remove(from);
        self.panels.insert(to, panel);
        self.active = self.panels.iter().position(|p| p.id() == active).unwrap_or(0);
        self.redraw();
    }

    pub(super) fn end_tab_drag(&mut self) -> bool {
        let Some((_, _, moved)) = self.ptr.tab_drag.take() else { return false };
        if moved {
            let shown: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
            let list = panels::reordered(&self.cfg.current.panels, &shown);
            let toml = crate::settings::edit::toml_array(&list);
            let version = config::PANELS_VERSION.to_string();
            match crate::settings::edit::save_keys("", &[("panels", &toml), ("panels_version", &version)]) {
                Ok(_) => {
                    self.cfg.current.panels = list;
                    crate::settings::window::reread();
                }
                Err(e) => log::debug(&e),
            }
        }
        moved
    }

    pub(super) fn show_tab(&mut self, id: PanelId) -> bool {
        if id == PanelId::Notes { self.open_notes_modal(); return true; }
        if self.panels.iter().any(|p| p.id() == id) {
            if self.size == SizeClass::Expanded { self.select_tab(id); } else if let Some(idx) = self.panels.iter().position(|p| p.id() == id) {
                (self.suite.more_open, self.active, self.stood_in) = (false, idx, false);
                self.expand();
            }
            return self.size == SizeClass::Expanded && !self.showing_more_top() && self.panels[self.active].id() == id;
        }
        let idx = self.suite.more_panels.iter().position(|p| p.id() == id).unwrap_or_else(|| {
            self.suite.more_panels.push(super::config_sync::make_panel(id, &self.tx));
            self.suite.more_panels.len() - 1
        });
        self.with_active(|p, ctx| p.on_close(ctx));
        self.scroll_ctl.reset_on_tab_change();
        (self.suite.more_active, self.suite.more_open, self.stood_in) = (idx, true, false);
        if self.size == SizeClass::Expanded { self.with_active(|p, ctx| p.on_open(ctx)); self.redraw(); } else { self.expand(); }
        self.size == SizeClass::Expanded && self.showing_more_top()
    }
}

pub(super) fn first_tab(active: usize, music: Option<usize>, calendar: Option<usize>, playing: bool, stood_in: bool) -> (usize, bool) {
    match (music, calendar) {
        (Some(m), Some(c)) if active == m && !playing => (c, true),
        (Some(m), Some(c)) if active == c && playing && stood_in => (m, false),
        _ => (active, stood_in),
    }
}

pub(super) fn controls_action(notch_can: bool) -> ControlsAction {
    if notch_can { ControlsAction::Notch } else { ControlsAction::WindowsQuickSettings }
}

/// Resolves the closed pill size, waking slim/line/hidden pills while a sensor or focus timer is active.
pub(super) fn app_rest_size(presence: crate::presence::Presence, live: bool, idle: config::Idle, music_line: bool, wide_music: bool, active: bool) -> SizeClass {
    let base = rest_size(presence, live, idle, music_line, wide_music);
    if active && presence != crate::presence::Presence::Hidden {
        return if !live { SizeClass::Idle } else if base == SizeClass::Slim { SizeClass::Collapsed } else { base };
    }
    base
}

/// Resolves closed-pill visibility so active privacy/focus indicators override `Idle::Hidden`.
pub(super) fn app_rest_seen(presence: crate::presence::Presence, rest: SizeClass, live: bool, idle: config::Idle, active: bool) -> bool {
    (active && presence != crate::presence::Presence::Hidden && rest != SizeClass::Slim) || !unseen(rest, live, idle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presence::Presence;

    #[test]
    fn privacy_or_focus_wakes_slim_line_and_hidden_idle_pills() {
        for idle in [config::Idle::Clock, config::Idle::Line, config::Idle::Hidden] {
            assert_eq!(app_rest_size(Presence::Slim, false, idle, true, false, true), SizeClass::Idle);
            assert_eq!(app_rest_size(Presence::Slim, true, idle, true, false, true), SizeClass::Collapsed);
            assert!(app_rest_seen(Presence::Slim, SizeClass::Idle, false, idle, true));
        }
        assert_eq!(app_rest_size(Presence::Slim, false, config::Idle::Clock, false, false, false), SizeClass::Slim);
        let h = rest_size(Presence::Hidden, false, config::Idle::Clock, false, false);
        assert_eq!(app_rest_size(Presence::Hidden, false, config::Idle::Clock, false, false, true), h);
        assert!(!app_rest_seen(Presence::Slim, SizeClass::Slim, false, config::Idle::Hidden, false));
        assert_eq!(app_rest_seen(Presence::Hidden, h, false, config::Idle::Hidden, true), !unseen(h, false, config::Idle::Hidden));
    }
}
