//! Host integration for taskbar hiding, edge calling, and full-width resizing.

use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LRESULT};
use windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, KillTimer, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowPos, WM_LBUTTONUP, WM_MOUSEMOVE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::taskbar::Host;
use crate::taskbar::geometry::Side;
use crate::taskbar::handle::EdgeHandle;
use crate::taskbar::hide::{Cover, Hiding, Place, Seen, cover_of, has_apps};
use crate::taskbar::windows_events::track_leave;
use super::{AWAY_MS, EDGE_MS, TIMER_AWAY, TIMER_EDGE, in_front_order, menu_against, panel_here, pointer_in, see, wants_full};
use crate::{log, monitors};

impl Host {
    /// The windows changed: docks go or come back as `hide` says.
    pub(crate) fn refresh_hiding(&mut self) {
        let wanted: HashSet<isize> = self.tasks.handles().collect();
        let seen: Vec<(isize, String, Seen)> = in_front_order(&wanted).into_iter().filter_map(|h| see(h).map(|(id, s)| (h.0 as isize, id, s))).collect();
        self.note_screens(seen.iter().filter(|(_, _, s)| !monitors::is_desktop(&s.class)).map(|(h, id, _)| (*h, id.clone())).collect());
        let windows: Vec<(String, Seen)> = seen.into_iter().map(|(_, id, s)| (id, s)).collect();
        let game = monitors::game_holds_screen();
        let mut reshaped = false;
        let mut want_handles: Vec<(monitors::MonitorInfo, Option<i32>, bool)> = Vec::new();
        for i in 0..self.bars.len() {
            let Some(dock) = self.bars[i].dock() else { continue };
            let screen = self.bars[i].monitor.clone();
            // The desktop is one window over all screens.
            let here: Vec<Seen> = windows.iter().filter(|(id, s)| *id == screen.id || monitors::is_desktop(&s.class)).map(|(_, s)| s.clone()).collect();
            let apps_open = has_apps(&here);
            let mut cover = cover_of(&here, screen.rect, dock, self.cfg.hiding(), game);
            if self.bars[i].right_open && (!apps_open || !self.cfg.right_handle || cover == Cover::Fullscreen) {
                self.bars[i].right_open = false;
                if let Err(e) = self.bars[i].set_side(&self.dev, self.side) {
                    log::debug(&format!("taskbar: restoring bar side failed: {e}"));
                }
                reshaped = true;
                self.redraw(i);
                if let Some(d) = self.bars[i].dock() {
                    cover = cover_of(&here, screen.rect, d, self.cfg.hiding(), game);
                }
            }
            let busy = self.in_use(i);
            let next = self.bars[i].hiding.set_cover(cover, busy).set_panel(panel_here(&screen.id), busy).set_pinned(self.bars[i].right_open);
            self.apply_hiding(i, next);
            if self.cfg.right_handle && apps_open && cover != Cover::Fullscreen {
                let dock_left = if self.bars[i].right_open && self.bars[i].side == Side::Right {
                    self.bars[i].dock().map(|d| d.left)
                } else {
                    None
                };
                want_handles.push((screen.clone(), dock_left, self.bars[i].right_open));
            }
            let full = wants_full(self.cfg.width, here.iter().any(|s| s.maximised));
            if self.bars[i].full != full {
                self.bars[i].full = full;
                // Flat on the edge it keeps a thinner strip (#37).
                if let Err(e) = self.bars[i].place(&self.dev) {
                    crate::log::debug(&format!("taskbar: re-placing a dock failed: {e}"));
                }
                reshaped = true;
                self.redraw(i);
            }
        }
        self.raise_open_bars();
        self.sync_handles(want_handles);
        self.sync_topmost_watch();
        if reshaped {
            self.keep_space();
        }
    }

    fn raise_open_bars(&self) -> bool {
        let mut raised = false;
        for b in &self.bars {
            raised |= b.raise_above_cover();
        }
        if raised {
            for hwnd in [
                self.flyout.as_ref().map(|f| f.flyout.hwnd),
                self.apps_modal.as_ref().map(|m| m.hwnd),
                self.snap_modal.as_ref().map(|m| m.hwnd),
            ]
            .into_iter()
            .flatten()
            {
                unsafe {
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        raised
    }

    fn sync_topmost_watch(&mut self) {
        let active_bar = self.bars.iter().any(|b| b.hiding.place() != Place::Gone);
        let want = (!self.bars.is_empty() && active_bar && !monitors::game_holds_screen() && super::external_topmost_active())
            .then(|| self.bars[0].hwnd.0 as isize);
        if want == self.topmost_watch {
            return;
        }
        if let Some(old) = self.topmost_watch.take() {
            unsafe {
                let _ = KillTimer(Some(HWND(old as *mut _)), super::TIMER_TOPMOST);
            }
        }
        if let Some(new) = want
            && unsafe { SetTimer(Some(HWND(new as *mut _)), super::TIMER_TOPMOST, super::TOPMOST_MS, None) } != 0
        {
            self.topmost_watch = Some(new);
        }
    }

    pub(crate) fn on_topmost_timer(&mut self, _hwnd: HWND) {
        if !super::external_topmost_active() || monitors::game_holds_screen() || !self.bars.iter().any(|b| b.hiding.place() != Place::Gone) {
            self.sync_topmost_watch();
            return;
        }
        let raised_bar = self.raise_open_bars();
        for h in &self.handles {
            let screen = self.bars.iter().find(|b| b.monitor.id == h.monitor_id).map_or(h.rect, |b| b.monitor.rect);
            if raised_bar || super::highest_covering_window(h.hwnd, h.rect, screen).is_some() {
                h.raise();
            }
        }
    }

    fn sync_handles(&mut self, want: Vec<(monitors::MonitorInfo, Option<i32>, bool)>) {
        self.handles.retain(|h| want.iter().any(|(m, _, _)| m.id == h.monitor_id));
        for (mon, dock_left, open) in want {
            if let Some(h) = self.handles.iter_mut().find(|h| h.monitor_id == mon.id) {
                if let Err(e) = h.sync(&self.dev, &self.text, &self.theme, &mon, dock_left, open) {
                    log::debug(&format!("taskbar handle sync failed: {e}"));
                }
                h.raise();
            } else {
                match EdgeHandle::new(&self.dev, &self.text, &self.theme, &mon, dock_left, open) {
                    Ok(h) => self.handles.push(h),
                    Err(e) => log::debug(&format!("taskbar handle create failed: {e}")),
                }
            }
        }
    }

    /// Handles pointer hover and clicks on a floating right-edge taskbar icon.
    pub(crate) fn on_handle_message(&mut self, hwnd: HWND, msg: u32) -> Option<LRESULT> {
        let idx = self.handles.iter().position(|h| h.hwnd == hwnd)?;
        match msg {
            WM_MOUSEMOVE => {
                track_leave(hwnd, TME_LEAVE);
                let _ = self.handles[idx].set_hovered(&self.dev, &self.text, &self.theme, true);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                let _ = self.handles[idx].set_hovered(&self.dev, &self.text, &self.theme, false);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.toggle_right_dock(hwnd);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn toggle_right_dock(&mut self, handle_hwnd: HWND) {
        let Some(mon_id) = self.handles.iter().find(|h| h.hwnd == handle_hwnd).map(|h| h.monitor_id.clone()) else {
            return;
        };
        let Some(i) = self.bars.iter().position(|b| b.monitor.id == mon_id) else {
            return;
        };
        let open = !self.bars[i].right_open;
        self.bars[i].right_open = open;
        let target_side = if open { Side::Right } else { self.side };
        if let Err(e) = self.bars[i].set_side(&self.dev, target_side) {
            log::debug(&format!("taskbar: side switch failed: {e}"));
        }
        let next = self.bars[i].hiding.set_pinned(open);
        self.apply_hiding(i, next);
        self.redraw(i);
        self.refresh_hiding();
    }

    /// Where the windows on screen are now. Minimised ones stay with the
    /// screen they were last on.
    fn note_screens(&mut self, now: Vec<(isize, String)>) {
        let mut next = self.screens.clone();
        next.extend(now);
        next.retain(|h, _| self.tasks.window(*h).is_some());
        if next != self.screens {
            self.screens = next;
            if self.apart() {
                self.redraw_all();
            }
        }
    }

    /// The pointer is on dock `i` or still at the edge that called it, or a
    /// menu of it is open (its own, or a tray icon's).
    fn in_use(&self, i: usize) -> bool {
        let b = &self.bars[i];
        let out = b.hiding.place() == Place::Out;
        (out && pointer_in(b.rect))
            || (out && pointer_in(b.keep_open_strip()))
            || self.flyout.as_ref().is_some_and(|f| f.bar == i)
            || self.peek.as_ref().is_some_and(|p| p.bar == i)
            || (out && menu_against(b.rect, b.monitor.rect))
    }

    fn apply_hiding(&mut self, i: usize, next: Hiding) {
        let was = std::mem::replace(&mut self.bars[i].hiding, next);
        if was.watching() != next.watching() {
            let hwnd = Some(self.bars[i].hwnd);
            unsafe {
                if next.watching() {
                    SetTimer(hwnd, TIMER_AWAY, AWAY_MS, None);
                } else {
                    let _ = KillTimer(hwnd, TIMER_AWAY);
                }
            }
        }
        if was.place() == next.place() {
            return;
        }
        self.sync_snow_timer();
        self.arm_live_speed();
        let done = if next.place() == Place::Out {
            // Drawn before it slides in: it may be out of date.
            let ready = self.bars[i].open_up();
            self.redraw(i);
            ready.and_then(|_| self.bars[i].slide_in())
        } else {
            self.tip.hide();
            self.close_peek();
            self.set_hover(i, None);
            if self.flyout.as_ref().is_some_and(|f| f.bar == i) {
                self.close_flyout();
            }
            self.bars[i].put_away(was.place())
        };
        if let Err(e) = done {
            log::debug(&format!("taskbar hide failed: {e}"));
        }
    }

    /// The pointer touched the window of a tucked dock. The time runs from
    /// the first touch: a hand is never quite still, and starting again with
    /// every move would keep the dock away for as long as it pushes.
    pub(crate) fn on_edge_touch(&mut self, i: usize) {
        let b = &mut self.bars[i];
        if !b.edge_touched && b.hiding.place() == Place::Tucked && pointer_in(b.strip()) {
            b.edge_touched = unsafe { SetTimer(Some(b.hwnd), TIMER_EDGE, EDGE_MS, None) } != 0;
        }
    }

    /// Still pushing after a moment: the dock comes.
    pub(crate) fn on_edge_timer(&mut self, i: usize) {
        unsafe {
            let _ = KillTimer(Some(self.bars[i].hwnd), TIMER_EDGE);
        }
        self.bars[i].edge_touched = false;
        if pointer_in(self.bars[i].strip()) {
            self.call_out(i);
        }
    }

    /// Brings a tucked dock out over the window.
    pub(crate) fn call_out(&mut self, i: usize) {
        let next = self.bars[i].hiding.call();
        self.apply_hiding(i, next);
    }

    pub(crate) fn on_away_timer(&mut self, i: usize) {
        let next = self.bars[i].hiding.look(self.in_use(i));
        self.apply_hiding(i, next);
    }
}
