//! Shell hook event handling, window lifecycle updates, icon zoom lens timers,
//! and hover tracking.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_HOVER, TME_LEAVE, TRACKMOUSEEVENT, TRACKMOUSEEVENT_FLAGS, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::bar::BarHit;
use super::hide::Place;
use super::tasks::{self, ShellEvent, TaskList};
use super::{Host, LANG_MS, LOOK_MS, TIMER_LANG, TIMER_LENS, TIMER_LOOK, lens, winwatch};
use crate::log;

/// Asks Windows for `WM_MOUSELEAVE` (and `WM_MOUSEHOVER` with `TME_HOVER`)
/// on dock window `hwnd`.
pub(super) fn track_leave(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

impl Host {
    /// The pointer is at `at` (px along dock `i`), or has left it: the icons
    /// grow or shrink.
    pub(super) fn move_lens(&mut self, i: usize, at: Option<i32>) {
        let b = &mut self.bars[i];
        if b.hiding.place() != Place::Out {
            return;
        }
        let next = match at {
            Some(px) if self.cfg.zoom => lens::Lens { at: px as f32 / b.monitor.scale, on: true, ..b.lens },
            _ => lens::Lens { on: false, ..b.lens },
        };
        if next == b.lens {
            return;
        }
        let turned = next.on != b.lens.on;
        b.lens = next;
        if turned {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_LENS, lens::FRAME_MS, None);
            }
            if next.on {
                track_leave(b.hwnd, TME_LEAVE);
            }
        } else if next.step(self.cfg.speed.pace()).is_none() {
            self.bars[i].repaint(&self.dev, &self.text, &self.theme);
        }
    }

    pub(super) fn on_lens_timer(&mut self, i: usize) {
        let out = self.bars[i].hiding.place() == Place::Out;
        match self.bars[i].lens.step(self.cfg.speed.pace()).filter(|_| out) {
            Some(l) => {
                self.bars[i].lens = l;
                self.bars[i].draw_lens(&self.dev, &self.text, &self.theme);
            }
            None => unsafe {
                let _ = KillTimer(Some(self.bars[i].hwnd), TIMER_LENS);
            },
        }
    }

    /// Runs `f` on the task list and redraws when a button changed.
    fn update_tasks(&mut self, f: impl FnOnce(&mut TaskList) -> bool) {
        let (groups, active) = (self.tasks.groups().to_vec(), self.tasks.active());
        if f(&mut self.tasks) && (self.tasks.groups() != groups.as_slice() || self.tasks.active() != active) {
            log::debug(&format!("taskbar: {} buttons", self.tasks.groups().len()));
            self.redraw_all();
            self.refresh_flyout();
            self.refresh_peek();
            self.refresh_hiding();
        }
    }

    pub(super) fn on_shell(&mut self, code: usize, lp: isize) {
        match tasks::shell_event(code, lp) {
            Some(ShellEvent::Created(w)) => {
                self.on_window(w);
                self.look_again();
            }
            Some(ShellEvent::Redraw(w)) => self.on_window(w),
            Some(ShellEvent::Destroyed(w)) => self.update_tasks(|t| t.remove(w)),
            Some(ShellEvent::Activated(Some(h))) if self.is_ours(h) => {}
            Some(ShellEvent::Activated(w)) => {
                if let Some(h) = w
                    && self.tasks.window(h).is_none()
                {
                    self.on_window(h);
                }
                self.update_tasks(|t| t.set_active(w));
                self.saw_active();
                self.redraw_all();
                self.look_again();
            }
            Some(ShellEvent::Flash(w)) => self.update_tasks(|t| t.flash(w)),
            Some(ShellEvent::Language) => {
                self.refresh_lang();
                if let Some(b) = self.bars.first() {
                    unsafe {
                        SetTimer(Some(b.hwnd), TIMER_LANG, LANG_MS, None);
                    }
                }
            }
            None => {}
        }
    }

    /// Re-reads one window: it gains, keeps or loses its button.
    pub(super) fn on_window(&mut self, w: isize) {
        let task = winwatch::task(HWND(w as *mut _));
        self.update_tasks(|t| match task {
            Some(tw) => t.upsert(tw),
            None => t.remove(w),
        });
    }

    /// Some apps show a window first and ask for its button a moment later.
    pub(super) fn look_again(&self) {
        if let Some(b) = self.bars.first() {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_LOOK, LOOK_MS, None);
            }
        }
    }

    pub(super) fn on_look_timer(&mut self, hwnd: HWND) {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_LOOK);
        }
        let (come, gone) = self.tasks.differences(&winwatch::task_handles());
        for w in come.into_iter().chain(gone) {
            self.on_window(w);
        }
    }

    /// The window follows a dock that finished shrinking.
    pub(super) fn on_anim_done(&mut self, key: isize) {
        let Some(i) = self.bars.iter().position(|b| b.hwnd.0 as isize == key) else { return };
        match self.bars[i].finish_shrink() {
            Ok(true) => self.redraw(i),
            Ok(false) => {}
            Err(e) => log::debug(&format!("taskbar resize failed: {e}")),
        }
    }

    /// A flyout asked to close (while the host was busy).
    pub(super) fn on_close(&mut self, w: isize) {
        if self.flyout.as_ref().is_some_and(|f| f.flyout.hwnd.0 as isize == w) {
            self.on_flyout_left();
        }
        if self.apps_modal.as_ref().is_some_and(|m| m.hwnd.0 as isize == w) {
            self.close_apps_modal();
        }
    }

    pub(super) fn set_hover(&mut self, i: usize, part: Option<BarHit>) {
        let key = self.bars[i].hwnd.0 as isize;
        let new = part.map(|p| (key, p));
        if new == self.hover {
            return;
        }
        self.hover = new;
        self.tip.hide();
        if new.is_some() {
            track_leave(self.bars[i].hwnd, TME_HOVER | TME_LEAVE);
        }
        self.bars[i].show_hover(part, &self.theme);
        self.peek_follows(i, part);
    }
}
