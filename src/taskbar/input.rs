//! Bar window message dispatch, mouse clicks, right-click menus, and mouse
//! wheel volume adjustment.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{
    HSHELL_GETMINRECT, KillTimer, PBT_POWERSETTINGCHANGE, WM_CAPTURECHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_RBUTTONUP, WM_TIMER,
};

use super::bar::BarHit;
use super::hide::Place;
use super::runtime::{SHELL_MSG, is_explorer_news};
use super::windows_events::track_leave;
use super::{
    Host, TIMER_CLOCK, TIMER_DEAD, TIMER_EXPLORER, TIMER_FADE, TIMER_LANG, TIMER_LANG_WATCH, TIMER_LENS, TIMER_LOOK, TIMER_NET, TIMER_NET_LIVE,
    TIMER_SNOW, TIMER_SPACE, WM_MOUSEHOVER, WM_MOUSELEAVE, peekbar, point, quick, tray, tuck, winwatch,
};
use crate::config::BatteryOpens;
use crate::controls::system::send_keys;
use crate::events::{AppEvent, EventSender, WM_APP_ANIM_DONE, WM_APP_NET, WM_APP_NUMBER, WM_APP_PINS, WM_APP_TASKS};
use crate::log;

/// Win+X: Windows' quick link menu, what its own Start gives on a right-click.
pub(super) const WIN_X: [u16; 2] = [VK_LWIN.0, b'X' as u16];

/// What a right-click on the dock opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RightMenu {
    WinX,
    Task(usize),
    Tray(usize),
    Nothing,
    Dock,
}

pub(super) fn right_menu(hit: Option<BarHit>) -> RightMenu {
    match hit {
        Some(BarHit::Start) => RightMenu::WinX,
        Some(BarHit::Task(g)) => RightMenu::Task(g),
        Some(BarHit::Tray(k)) => RightMenu::Tray(k),
        Some(BarHit::More) => RightMenu::Nothing,
        _ => RightMenu::Dock,
    }
}

/// How much one notch of the wheel turns the volume, as on Windows' own icon.
const VOLUME_PER_NOTCH: f32 = 0.02;
const WHEEL_NOTCH: f32 = 120.0;

/// The speaker level after the wheel turned by `delta`.
pub(super) fn volume_after_wheel(level: f32, delta: i16) -> f32 {
    (level + f32::from(delta) / WHEEL_NOTCH * VOLUME_PER_NOTCH).clamp(0.0, 1.0)
}

/// The wheel turned over the dock; the island shows the new level.
fn turn_volume(delta: i16) {
    let Ok(audio) = crate::controls::audio::Audio::new() else { return };
    let Some((level, _)) = audio.volume() else { return };
    if let Err(e) = audio.set_volume(volume_after_wheel(level, delta)) {
        log::debug(&format!("taskbar: volume from the wheel failed: {e}"));
    }
}

fn click(h: BarHit, tx: &EventSender, battery: BatteryOpens, quick_was_open: bool) {
    let win = VK_LWIN.0;
    match h {
        BarHit::Start => winwatch::open_start(),
        BarHit::Search => winwatch::open_search(),
        BarHit::Clock => send_keys(&[win, u16::from(b'N')]),
        BarHit::Desktop => send_keys(&[win, u16::from(b'D')]),
        BarHit::Mic => crate::controls::system::open(tray::MIC_SETTINGS),
        BarHit::Battery | BarHit::Quick | BarHit::Sound => match battery {
            BatteryOpens::Island => tx.send(AppEvent::OpenControls),
            BatteryOpens::Windows => quick::toggle(quick_was_open),
        },
        BarHit::Task(_) | BarHit::Apps | BarHit::Workspaces | BarHit::More | BarHit::Tray(_) | BarHit::Chevron | BarHit::Lang | BarHit::Net => {}
    }
}

impl Host {
    pub(super) fn on_message(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if self.flyout.as_ref().is_some_and(|f| f.flyout.hwnd == hwnd) {
            return self.on_flyout(msg, wp, lp);
        }
        if self.peek.as_ref().is_some_and(|p| p.hwnd == hwnd) {
            return self.on_peek(msg, lp);
        }
        if self.apps_modal.as_ref().is_some_and(|m| m.hwnd == hwnd) {
            return self.on_apps_modal(msg, wp, lp);
        }
        if self.snap_modal.as_ref().is_some_and(|m| m.hwnd == hwnd) {
            return self.on_snap_modal(msg, lp);
        }
        if let Some(res) = self.on_handle_message(hwnd, msg) {
            return Some(res);
        }
        let i = self.bar_index(hwnd)?;
        if msg != 0 && msg == SHELL_MSG.get() {
            if wp.0 as u32 == HSHELL_GETMINRECT {
                return Some(self.min_rect(lp.0));
            }
            self.on_shell(wp.0, lp.0);
            return Some(LRESULT(0));
        }
        if is_explorer_news(msg, wp) {
            self.check_explorer();
            return Some(LRESULT(0));
        }
        if matches!(msg, WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP) {
            self.close_peek();
        }
        match msg {
            WM_TIMER if wp.0 == peekbar::TIMER_PEEK => self.on_peek_timer(i),
            WM_TIMER if wp.0 == peekbar::TIMER_AIM => self.on_aim_timer(i),
            WM_TIMER if wp.0 == TIMER_LENS => self.on_lens_timer(i),
            WM_APP_NUMBER => self.on_number(wp.0, lp.0 != 0),
            WM_APP_PINS => self.on_windows_pins(),
            WM_APP_NET => self.on_net_changed(),
            WM_TIMER if wp.0 == TIMER_NET => self.on_speed_timer(),
            WM_TIMER if wp.0 == TIMER_NET_LIVE => self.on_live_timer(),
            WM_LBUTTONUP if self.end_press() => {}
            WM_CAPTURECHANGED => { self.end_press(); }
            WM_TIMER if wp.0 == TIMER_LOOK => self.on_look_timer(hwnd),
            WM_TIMER if wp.0 == TIMER_EXPLORER => self.on_explorer_timer(hwnd),
            WM_TIMER if wp.0 == TIMER_DEAD => self.on_dead_timer(hwnd),
            WM_TIMER if wp.0 == TIMER_LANG_WATCH => self.refresh_lang(),
            WM_TIMER if wp.0 == TIMER_LANG => {
                unsafe { let _ = KillTimer(Some(hwnd), TIMER_LANG); }
                self.refresh_lang();
            }
            WM_TIMER if wp.0 == TIMER_SPACE => {
                unsafe { let _ = KillTimer(Some(hwnd), TIMER_SPACE); }
                self.keep_space();
            }
            WM_TIMER if wp.0 == tuck::TIMER_EDGE => self.on_edge_timer(i),
            WM_TIMER if wp.0 == tuck::TIMER_AWAY => self.on_away_timer(i),
            WM_TIMER if wp.0 == tuck::TIMER_TOPMOST => self.on_topmost_timer(hwnd),
            WM_MOUSEMOVE if self.bars[i].hiding.place() != Place::Out => self.on_edge_touch(i),
            WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MBUTTONUP | WM_RBUTTONUP if self.bars[i].hiding.place() != Place::Out => {}
            WM_LBUTTONDOWN => {
                let (x, y) = point(lp);
                let hit = self.bars[i].hit(x, y);
                self.quick_was_open = matches!(hit, Some(BarHit::Battery | BarHit::Quick | BarHit::Sound)) && quick::is_open();
                self.start_was_open = hit == Some(BarHit::Start) && winwatch::start_is_open();
                self.search_was_open = hit == Some(BarHit::Search) && winwatch::search_is_open();
                self.on_press(i, x, y);
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lp);
                track_leave(self.bars[i].hwnd, TME_LEAVE);
                self.bars[i].set_snow_hover(Some(x));
                self.move_lens(i, Some(if self.bars[i].side.is_vertical() { y } else { x }));
                if wp.0 & MK_LBUTTON.0 as usize == 0 {
                    self.press = None;
                } else if self.on_drag(i, x, y) {
                    return Some(LRESULT(0));
                }
                self.set_hover(i, self.bars[i].hit(x, y));
            }
            WM_MOUSELEAVE => self.on_bar_left(i),
            WM_MOUSEHOVER => self.on_bar_hover(i),
            WM_LBUTTONDBLCLK => {
                let (x, y) = point(lp);
                if let Some(BarHit::Tray(k)) = self.bars[i].hit(x, y) {
                    self.click_tray(i, k, msg);
                }
            }
            WM_LBUTTONUP => self.on_left_up(i, msg, lp),
            WM_MBUTTONUP => {
                let (x, y) = point(lp);
                if let Some(BarHit::Task(g)) = self.bars[i].hit(x, y)
                    && let Some(group) = self.bar_groups(i).get(g).cloned()
                {
                    self.launch_group(&group);
                }
            }
            WM_MOUSEWHEEL
                if self.cfg.wheel_volume
                    || self.hover.is_some_and(|(_, p)| matches!(p, BarHit::Sound | BarHit::Battery | BarHit::Quick)) =>
            {
                turn_volume((wp.0 >> 16) as u16 as i16);
            }
            WM_RBUTTONUP => {
                self.tip.hide();
                let (x, y) = point(lp);
                match right_menu(self.bars[i].hit(x, y)) {
                    RightMenu::WinX => send_keys(&WIN_X),
                    RightMenu::Task(g) => self.task_menu(i, g),
                    RightMenu::Tray(k) => self.click_tray(i, k, msg),
                    RightMenu::Nothing => {}
                    RightMenu::Dock => self.dock_menu(i, x, y),
                }
            }
            WM_TIMER if wp.0 == TIMER_CLOCK => self.tick(),
            WM_TIMER if wp.0 == TIMER_SNOW => self.tick_snow(),
            WM_TIMER if wp.0 == TIMER_FADE => self.drop_faded(),
            WM_APP_ANIM_DONE => self.on_anim_done(hwnd.0 as isize),
            WM_APP_TASKS => self.on_window(wp.0 as isize),
            WM_POWERBROADCAST if wp.0 as u32 == PBT_POWERSETTINGCHANGE => self.refresh_battery(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn on_left_up(&mut self, i: usize, msg: u32, lp: LPARAM) {
        self.tip.hide();
        let (x, y) = point(lp);
        match self.bars[i].hit(x, y) {
            Some(BarHit::Tray(k)) => self.click_tray(i, k, msg),
            Some(BarHit::Chevron) => self.toggle_overflow(i),
            Some(h @ BarHit::Task(g)) => {
                let anchor = self.bars[i].part_on_screen(h);
                self.click_task(i, g, anchor);
            }
            Some(BarHit::Apps) => self.toggle_apps_modal(i),
            Some(BarHit::Workspaces) => self.toggle_snap_modal(i),
            Some(BarHit::More) => self.more_menu(i),
            Some(BarHit::Lang) => self.lang_menu(i),
            Some(BarHit::Net) => self.toggle_speed(i),
            Some(BarHit::Start) if self.start_was_open => winwatch::close_start(),
            Some(BarHit::Search) if self.search_was_open => winwatch::close_search(),
            Some(h) => click(h, &self.tx, self.cfg.battery, self.quick_was_open),
            None => {}
        }
    }
}
