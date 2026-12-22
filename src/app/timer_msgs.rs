//! Timer message dispatch for `App`.

use windows::Win32::Foundation::{LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::KillTimer;

use crate::events::AppEvent;
use crate::layout::SizeClass;
use crate::presence::Presence;
use crate::taskbar;

use super::App;
use super::constants::{
    TIMER_ACCENT, TIMER_AREA, TIMER_CLIP, TIMER_COLLAPSE, TIMER_DAILY, TIMER_EYECARE, TIMER_IDLE, TIMER_KEYS, TIMER_LYRIC, TIMER_POLL, TIMER_POPUP, TIMER_PREVIEW,
    TIMER_RECHECK, TIMER_SETTLE, TIMER_SHOT, TIMER_SNOW, TIMER_SUITE, TIMER_MEETING, TIMER_TICK,
};
use super::presence_loop::held_open;

impl App {
    pub(super) fn handle_timer_message(&mut self, wparam: WPARAM) -> Option<LRESULT> {
        match wparam.0 {
            TIMER_ACCENT => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_ACCENT); }
                self.follow_windows_accent();
                Some(LRESULT(0))
            }
            TIMER_AREA => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_AREA); }
                self.follow_work_area();
                None
            }
            TIMER_IDLE => {
                self.sync_ambient_weather();
                self.redraw();
                Some(LRESULT(0))
            }
            TIMER_LYRIC => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_LYRIC); }
                if self.size == SizeClass::Music && !self.paused && self.presence != Presence::Hidden {
                    self.redraw();
                }
                Some(LRESULT(0))
            }
            TIMER_RECHECK => {
                self.recheck_looks = self.recheck_looks.saturating_sub(1);
                if self.recheck_looks == 0 {
                    unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_RECHECK); }
                }
                self.on_foreground();
                Some(LRESULT(0))
            }
            TIMER_SETTLE => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_SETTLE); }
                self.on_foreground();
                taskbar::on_foreground();
                Some(LRESULT(0))
            }
            TIMER_DAILY => {
                self.route_to_panels(&AppEvent::DailyWallpaper);
                Some(LRESULT(0))
            }
            TIMER_EYECARE => {
                self.on_eyecare_timer();
                Some(LRESULT(0))
            }
            TIMER_SUITE => {
                self.on_suite_timer();
                Some(LRESULT(0))
            }
            TIMER_MEETING => {
                self.on_meeting_timer();
                Some(LRESULT(0))
            }
            TIMER_CLIP => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_CLIP); }
                self.route_to_panels(&AppEvent::ClipboardChanged);
                Some(LRESULT(0))
            }
            TIMER_KEYS => {
                self.update_hotkeys();
                Some(LRESULT(0))
            }
            TIMER_SHOT => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_SHOT); }
                self.take_shot(self.shot_whole);
                Some(LRESULT(0))
            }
            TIMER_PREVIEW => {
                if let Some(p) = &mut self.preview {
                    p.on_timer();
                }
                Some(LRESULT(0))
            }
            TIMER_COLLAPSE => {
                unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_COLLAPSE); }
                self.collapse_pending = false;
                if self.ptr.tab_drag.is_none()
                    && self.scroll_ctl.bar_drag.is_none()
                    && !self.cursor_inside()
                    && !held_open(self.held_until, Self::now_ms())
                    && !self.active_panel().holds_open()
                {
                    self.collapse();
                }
                Some(LRESULT(0))
            }
            TIMER_POLL => {
                self.on_poll();
                Some(LRESULT(0))
            }
            TIMER_POPUP => {
                self.show_current_popup();
                Some(LRESULT(0))
            }
            TIMER_TICK => {
                if self.size == SizeClass::Expanded {
                    self.redraw();
                }
                Some(LRESULT(0))
            }
            TIMER_SNOW => {
                self.redraw_snow();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}
