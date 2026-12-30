//! Fullscreen presence suppression, cursor dwell polling, visibility, tray menu, and update hooks.

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, KillTimer, PostMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SetTimer, ShowWindow};

use crate::config::{Dodge, FollowMode};
use crate::events::WM_APP_QUIT;
use crate::i18n::{tr, trf};
use crate::layout::SizeClass;
use crate::log;
use crate::popups::PopupKind;
use crate::presence::{Presence, opens_on_hover, presence};
use crate::setup::identity::Outcome;
use crate::taskbar;
use crate::update::{self, Status};
use crate::window::foreground;
use crate::window::tray::{self, TrayCommand};

use super::App;
use super::constants::{
    FADE_OUT_MS, GLYPH_BELL_OFF, GLYPH_UPDATE, POLL_MS, RECHECK_LOOKS, RECHECK_MS, SETTLE_MS,
    TIMER_COLLAPSE, TIMER_POLL, TIMER_POPUP, TIMER_RECHECK, TIMER_SETTLE,
};

impl App {
    pub(super) fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        taskbar::set_paused(paused);
        crate::sidebar::set_paused(paused);
        if paused { self.collapse(); }
        self.apply_visibility();
        self.sync_suite_sources();
        self.refresh_rest();
    }

    pub(super) fn apply_visibility(&mut self) {
        let show = !self.paused && !self.suspended && self.presence != Presence::Hidden;
        crate::popups::osd::set_always_suppress(show && (self.cfg.current.popups.volume || self.cfg.current.popups.brightness));
        self.sync_closed_input(!self.shrinking);
        self.update_volume_keys();
        let _ = self.visual.set_visible(show);
        unsafe { let _ = ShowWindow(self.hwnd(), if show { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        let follow = self.cfg.current.general.follow == FollowMode::Follow;
        self.set_polling(polls(show, self.paused || self.suspended, self.presence, follow, self.monitor_count));
        for p in self.panels.iter_mut().chain(self.suite.more_panels.iter_mut()) { p.on_visibility(show); }
        if show && self.dirty_redraw { self.dirty_redraw = false; self.redraw(); } else { self.update_tick(); }
    }

    fn set_polling(&mut self, on: bool) {
        if on == self.polling {
            return;
        }
        self.polling = on;
        unsafe {
            if on {
                SetTimer(Some(self.hwnd()), TIMER_POLL, POLL_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_POLL);
            }
        }
    }

    pub(super) fn update_foreground_watch(&self) {
        let i = &self.cfg.current.island;
        if i.hide_in_fullscreen || i.fullscreen_clock || i.dodge != Dodge::Off || taskbar::enabled() {
            foreground::start(self.hwnd());
        } else {
            foreground::stop();
        }
    }

    pub(super) fn compute_presence(&self) -> Presence {
        let cfg = &self.cfg.current.island;
        let screen = self.monitor.rect;
        let (fullscreen, maximized) = foreground::screen_state(&foreground::app_windows(screen), screen);
        let p = presence(fullscreen, maximized, cfg);
        if !self.paused && self.has_active_alarm() && p.blocks_island() { Presence::Normal } else { p }
    }

    pub(super) fn on_foreground_message(&mut self) -> Option<LRESULT> {
        self.recheck_looks = RECHECK_LOOKS;
        unsafe {
            SetTimer(Some(self.hwnd()), TIMER_SETTLE, SETTLE_MS, None);
            SetTimer(Some(self.hwnd()), TIMER_RECHECK, RECHECK_MS, None);
        }
        self.on_foreground();
        taskbar::on_foreground();
        crate::widgets::new_year::on_foreground();
        Some(LRESULT(0))
    }

    pub(super) fn on_foreground(&mut self) {
        let new = self.compute_presence();
        if new == self.presence {
            self.raise_above_cover();
            return;
        }
        let was_hidden = self.presence == Presence::Hidden;
        self.presence = new;
        if new == Presence::Hidden {
            self.collapse();
        } else if new == Presence::FullscreenClock {
            self.collapse();
            self.waiting.extend(self.popups.clear());
            unsafe {
                let _ = KillTimer(Some(self.hwnd()), TIMER_POPUP);
            }
            if let Err(e) = self.place(self.rest_size(), !was_hidden) {
                log::debug(&format!("presence place failed: {e}"));
            }
            self.redraw();
            let _ = self.visual.set_content_opacity(1.0);
        } else if self.size != SizeClass::Expanded {
            let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
            if let Err(e) = self.place(self.rest_size(), !was_hidden) {
                log::debug(&format!("presence place failed: {e}"));
            }
            if was_hidden {
                self.redraw();
                let _ = self.visual.set_content_opacity(1.0);
            }
        }
        let _ = self.visual.set_bars(None);
        self.apply_visibility();
        self.raise_above_cover();
    }

    pub(super) fn on_poll(&mut self) {
        self.try_auto_install();
        if taskbar::tuck::external_topmost_active() {
            self.raise_above_cover();
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        let now = unsafe { GetTickCount64() };
        crate::sidebar::on_cursor(pt.x, pt.y, now, self.presence.blocks_island() || self.paused);
        if self.presence.blocks_island() {
            self.follow_cursor();
            return;
        }
        if self.ptr.dragging.is_some()
            || self.scroll_ctl.bar_drag.is_some()
            || self.ptr.tab_drag.is_some()
            || self.ptr.pressed_in
            || self.picker.is_some()
        {
            return;
        }
        let inside = self.hot_zone().contains(pt.x, pt.y);
        let delay = self.cfg.current.island.hover_delay_ms;
        if self.size == SizeClass::Expanded {
            self.dwell.update(inside, now, delay);
            if inside {
                self.held_until = None;
            }
            if !inside && !self.collapse_pending && !held_open(self.held_until, now) && !self.active_panel().holds_open() {
                self.schedule_collapse();
            }
            return;
        }
        let hold_popup = self.size.is_popup() && super::popups_flow::popup_holds_buttons(self.popups.current(now));
        let hold_btn = self.closed_hit_under(pt.x, pt.y);
        if hold_btn {
            self.dwell = Default::default();
        }
        if !hold_popup && !hold_btn && opens_on_hover(self.cfg.current.island.open_on) && self.dwell.update(inside, now, delay) {
            self.open_from_closed();
            return;
        }
        if !self.waiting.is_empty() {
            self.show_waiting();
        }
        if !inside {
            self.follow_cursor();
        }
    }

    pub(super) fn schedule_collapse(&mut self) {
        self.collapse_pending = true;
        let delay = self.cfg.current.island.collapse_delay_ms;
        unsafe {
            SetTimer(Some(self.hwnd()), TIMER_COLLAPSE, delay, None);
        }
    }

    pub(super) fn open_settings(&self) {
        crate::settings::window::open(&self.dev);
        crate::wallpaper::colours::look(false, self.tx.clone());
    }

    pub(super) fn run_tray(&mut self, cmd: TrayCommand) {
        match cmd {
            TrayCommand::OpenSettings => self.open_settings(),
            TrayCommand::TogglePause => self.set_paused(!self.paused),
            TrayCommand::Restart => unsafe {
                let _ = CloseHandle(self.mutex);
                self.mutex = HANDLE::default();
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                self.quit();
            },
            TrayCommand::Quit => self.quit(),
            TrayCommand::Update => self.install_update(),
            TrayCommand::StopAlarm => self.stop_all_alarms(),
            TrayCommand::ToggleSidebar => crate::sidebar::toggle(),
            TrayCommand::ShowWindowsTaskbar => match crate::settings::edit::save_key("taskbar", "enabled", "false") {
                Ok(cfg) => taskbar::sync(&cfg, &self.dev, &self.tx),
                Err(e) => {
                    log::debug(&format!("taskbar off failed: {e}"));
                    self.push_popup(PopupKind::Error(e));
                }
            },
        }
    }

    pub(super) fn install_update(&mut self) {
        match update::install() {
            Ok(()) => self.quit(),
            Err(e) => self.push_popup(PopupKind::UpdateError(e)),
        }
    }

    pub(super) fn on_update(&mut self, s: Status) {
        let ready = match &s {
            Status::Ready(o) if !update::is_blocked(o) => Some(o.version.clone()),
            _ => None,
        };
        if update::note(s) && !self.try_auto_install()
            && let Some(version) = ready
        {
            self.note(GLYPH_UPDATE, tr("Update ready"), &trf("{}: open the island and click Update", &[&version]));
        }
        crate::settings::window::refresh();
        self.redraw();
    }

    /// Automatically starts `--update` when `[general].auto_update` is enabled and the user isn't mid-call or typing.
    pub(super) fn try_auto_install(&mut self) -> bool {
        if !self.cfg.current.general.auto_update || self.paused || self.size == SizeClass::Expanded || self.has_active_alarm() {
            return false;
        }
        let Status::Ready(offer) = update::status() else { return false };
        if !update::should_auto_install(&offer) {
            return false;
        }
        update::mark_auto_attempted(&offer.version);
        match update::install() {
            Ok(()) => self.quit(),
            Err(e) => crate::log::debug(&format!("auto-update skipped: {e}")),
        }
        true
    }

    pub(super) fn on_identity(&mut self, how: &Outcome) {
        match how {
            Outcome::Done => self.run_tray(TrayCommand::Restart),
            Outcome::Declined => self.note(GLYPH_BELL_OFF, tr("Not set up"), tr("Permission wasn't given")),
            Outcome::Failed(e) => self.push_popup(PopupKind::Error(trf("Notifications couldn't be set up: {}", &[e]))),
        }
    }

    fn quit(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd()), WM_APP_QUIT, WPARAM(0), LPARAM(0));
        }
    }

    pub(super) fn show_app_menu(&mut self) {
        if let Some(cmd) = self.tray.show_menu(
            self.paused,
            taskbar::enabled(),
            matches!(update::status(), Status::Ready(_)),
            self.has_active_alarm(),
            tray::wants_dark_menu(self.cfg.current.active_theme()),
        ) {
            self.run_tray(cmd);
        }
    }
}

pub(super) fn allows_island_action(paused: bool, presence: Presence) -> bool {
    !paused && !presence.blocks_island()
}

pub(super) fn polls(shown: bool, paused: bool, presence: Presence, follow: bool, monitors: usize) -> bool {
    shown || (!paused && presence == Presence::Hidden && follow && monitors > 1)
}

pub(super) fn held_open(until: Option<u64>, now: u64) -> bool {
    until.is_some_and(|t| now < t)
}
