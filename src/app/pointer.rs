//! Mouse and touch pointer state transitions for `App`.

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP,
};

use crate::layout::SizeClass;
use crate::panels::PanelId;
use crate::popups::{PopupClick, hit_popup};
use crate::presence::opens_on_hover;
use crate::ui::hit::{Action, hit_test};
use crate::ui::tabs::TAB_ROW_HEIGHT;
use crate::ui::touch::{self, Lift, TouchDrag};

use super::App;
use super::constants::{DRAG_START_DIP, TIMER_COLLAPSE, WHEEL_NOTCH, WM_MOUSELEAVE};

impl App {
    pub(super) fn handle_pointer_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_LBUTTONDOWN if self.size == SizeClass::Expanded && self.grab_bar(lparam) => Some(LRESULT(0)),
            WM_LBUTTONDOWN => {
                self.on_left_down(lparam);
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => self.on_mouse_move(lparam),
            WM_CAPTURECHANGED => {
                self.on_capture_changed();
                None
            }
            WM_MOUSELEAVE => {
                self.ptr.tracking_leave = false;
                self.hover_x = None;
                self.ptr.hover.set_pointer(None);
                self.apply_hover();
                self.schedule_collapse();
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.scroll_ctl.bar_drag.is_some() => {
                self.scroll_ctl.bar_drag = None;
                unsafe { let _ = ReleaseCapture(); }
                if !self.cursor_inside() {
                    self.schedule_collapse();
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.size.is_popup() => {
                self.on_popup_click(lparam);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.size != SizeClass::Expanded => {
                if !self.idle_hidden() && !self.shrinking && self.handle_closed_click(lparam) {
                    return Some(LRESULT(0));
                }
                let (x, y) = self.island_px(lparam);
                if !opens_on_hover(self.cfg.current.island.open_on)
                    && !self.idle_hidden()
                    && !self.shrinking
                    && (0..self.target_rect.width()).contains(&x)
                    && (0..self.target_rect.height()).contains(&y)
                {
                    self.open_from_closed();
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.on_left_up_expanded(lparam);
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                self.show_app_menu();
                Some(LRESULT(0))
            }
            WM_MOUSEHWHEEL if self.size == SizeClass::Expanded => {
                self.turn_tabs(((wparam.0 >> 16) & 0xFFFF) as i16 as i32);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL if self.size == SizeClass::Expanded => {
                self.on_mouse_wheel(wparam, lparam);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn on_left_down(&mut self, lparam: LPARAM) {
        let (x, y) = self.dip_from_lparam(lparam);
        if self.size == SizeClass::Expanded && y < TAB_ROW_HEIGHT && !touch::from_finger() {
            if let Some(Action::SelectTab(id)) = hit_test(&self.hits, x, y).map(|h| h.action.clone()) {
                self.ptr.tab_drag = Some((id, x, false));
                self.ptr.press = None;
                self.ptr.touch = None;
                unsafe { SetCapture(self.hwnd()); }
                return;
            }
        }
        if let Some(h) = hit_test(&self.hits, x, y).filter(|h| h.drag).cloned() {
            unsafe { SetCapture(self.hwnd()); }
            self.ptr.dragging = Some((h.rect, h.action.clone()));
            self.drag_to(x, false);
        }
        self.ptr.press = hit_test(&self.hits, x, y).and_then(|h| crate::ui::hit::drag_out(&h.action)).map(|a| (x, y, a));
        if self.ptr.dragging.is_none() && self.size == SizeClass::Expanded && self.with_active(|p, ctx| p.on_press(x, y, ctx)) {
            unsafe { SetCapture(self.hwnd()); }
            self.ptr.pressed_in = true;
            self.redraw();
        }
        self.ptr.touch = None;
        if self.size == SizeClass::Expanded && self.ptr.dragging.is_none() && !self.ptr.pressed_in && touch::from_finger() {
            self.ptr.press = None;
            self.ptr.touch = Some(TouchDrag::new(x, y, y < TAB_ROW_HEIGHT));
            unsafe { SetCapture(self.hwnd()); }
        }
    }

    fn on_mouse_move(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        if self.scroll_ctl.bar_drag.is_some() {
            let (x, y) = self.dip_from_lparam(lparam);
            self.drag_bar(x, y);
            return Some(LRESULT(0));
        }
        if self.ptr.touch.is_some() {
            self.collapse_pending = false;
            unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_COLLAPSE); }
            let (x, y) = self.dip_from_lparam(lparam);
            let notches = self.ptr.touch.as_mut().map_or(0, |t| t.move_to(x, y));
            if notches != 0 && y >= TAB_ROW_HEIGHT {
                self.panels[self.active].on_hover(x, y);
                if self.panels[self.active].on_wheel(notches) {
                    self.redraw();
                }
            }
            return Some(LRESULT(0));
        }
        if self.ptr.press.is_some() {
            let (x, y) = self.dip_from_lparam(lparam);
            if let Some((_, _, a)) = self.ptr.press.take_if(|(px, py, _)| (x - *px).hypot(y - *py) >= DRAG_START_DIP) {
                self.panel_action(&a);
            }
            return Some(LRESULT(0));
        }
        if self.ptr.tab_drag.is_some() {
            let (x, _) = self.dip_from_lparam(lparam);
            self.drag_tab(x);
            return Some(LRESULT(0));
        }
        if self.ptr.pressed_in {
            let (x, y) = self.dip_from_lparam(lparam);
            self.panels[self.active].on_press_move(x, y);
            self.redraw();
            return Some(LRESULT(0));
        }
        if self.ptr.dragging.is_some() {
            let (x, _) = self.dip_from_lparam(lparam);
            self.drag_to(x, false);
            return Some(LRESULT(0));
        }
        self.collapse_pending = false;
        unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_COLLAPSE); }
        self.track_leave();
        if !touch::from_finger() {
            let (x, y) = self.dip_from_lparam(lparam);
            self.hover_x = Some(x);
            if self.size == SizeClass::Expanded {
                self.ptr.hover.set_pointer(Some((x, y)));
                self.apply_hover();
                self.wake_scrollbar_if_due(x, y);
            }
        }
        Some(LRESULT(0))
    }

    fn on_capture_changed(&mut self) {
        self.end_tab_drag();
        if std::mem::take(&mut self.ptr.pressed_in) && self.with_active(|p, ctx| p.on_press_end(false, ctx)) {
            self.redraw();
        }
        self.ptr.dragging = None;
        self.scroll_ctl.bar_drag = None;
        self.ptr.press = None;
        if self.ptr.touch.take().is_some() && !self.cursor_inside() {
            self.schedule_collapse();
        }
    }

    fn on_popup_click(&mut self, lparam: LPARAM) {
        let (x, y) = self.dip_from_lparam(lparam);
        let sh = crate::layout::shoulder_dip(&self.cfg.current.island, self.size);
        let (cw, ch) = crate::layout::island_size_dip(&self.cfg.current.island, self.size);
        let area = crate::layout::RectF { x: sh, y: 0.0, w: cw - 2.0 * sh, h: ch };
        let Some(click) = self.popups.current(Self::now_ms()).and_then(|k| hit_popup(area, k, x, y)) else {
            return;
        };
        let mut close_now = true;
        match click {
            PopupClick::OpenApp(id) => { crate::taskbar::pins::launch_app(&id); }
            PopupClick::OpenPhone => {
                self.select_tab(PanelId::Phone);
                self.expand();
                close_now = false;
            }
            PopupClick::OpenFile(path) => crate::phone::bt_bridge::open_local_file(&path),
            PopupClick::AnswerCall => {
                crate::phone::call_cmd(crate::phone::protocol::CallActionCmd::Answer, None);
            }
            PopupClick::DeclineCall => {
                crate::phone::call_cmd(crate::phone::protocol::CallActionCmd::Decline, None);
            }
        }
        self.waiting.extend(self.popups.clear());
        unsafe { let _ = KillTimer(Some(self.hwnd()), super::constants::TIMER_POPUP); }
        self.dwell.block_until_leave();
        if close_now {
            self.close_popup();
        }
    }

    fn on_left_up_expanded(&mut self, lparam: LPARAM) {
        if self.ptr.tab_drag.is_some() {
            let moved = self.end_tab_drag();
            unsafe { let _ = ReleaseCapture(); }
            if !moved {
                let (x, y) = self.island_px(lparam);
                self.on_click(x, y);
            } else if !self.cursor_inside() {
                self.schedule_collapse();
            }
            return;
        }
        if let Some(t) = self.ptr.touch.take() {
            unsafe { let _ = ReleaseCapture(); }
            let (x, y) = self.dip_from_lparam(lparam);
            let lift = t.lift(x, y);
            match lift {
                Lift::Tap | Lift::Nothing => {}
                Lift::NextTab => self.turn_tabs(WHEEL_NOTCH),
                Lift::PreviousTab => self.turn_tabs(-WHEEL_NOTCH),
                Lift::Close => self.collapse(),
            }
            if !matches!(lift, Lift::Close) && !self.cursor_inside() {
                self.schedule_collapse();
            }
            if t.moved() {
                self.ptr.press = None;
                return;
            }
        }
        if self.ptr.dragging.is_some() {
            let (x, _) = self.dip_from_lparam(lparam);
            self.drag_to(x, true);
            self.ptr.dragging = None;
            unsafe { let _ = ReleaseCapture(); }
            return;
        }
        self.ptr.press = None;
        if std::mem::take(&mut self.ptr.pressed_in) {
            let redraw = self.with_active(|p, ctx| p.on_press_end(true, ctx));
            unsafe { let _ = ReleaseCapture(); }
            if redraw {
                self.redraw();
            }
            return;
        }
        let (x, y) = self.island_px(lparam);
        self.on_click(x, y);
    }

    fn track_leave(&mut self) {
        if self.ptr.tracking_leave {
            return;
        }
        let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd(), dwHoverTime: 0 };
        self.ptr.tracking_leave = unsafe { TrackMouseEvent(&mut tme).is_ok() };
    }
}
