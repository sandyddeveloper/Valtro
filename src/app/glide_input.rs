//! Scrollbar dragging, smooth wheel glide animation, sliders, and click dispatch for `App`.

use std::time::Instant;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::SetCapture;

use crate::events::WM_APP_FRAME;
use crate::layout::SizeClass;
use crate::panels::PanelId;
use crate::search::panel::SearchAction;
use crate::ui::glide::{self, Request};
use crate::ui::hit::{Action, drag_action, hit_test};
use crate::ui::tabs::TAB_ROW_HEIGHT;

use super::App;
use super::window_pos::island_region;

impl App {
    pub(super) fn on_mouse_wheel(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
        let (sx, sy) = ((lparam.0 & 0xFFFF) as i16 as i32, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
        let s = self.monitor.scale;
        let (x, y) = ((sx - self.target_rect.left) as f32 / s, (sy - self.target_rect.top) as f32 / s);
        if y < TAB_ROW_HEIGHT {
            self.turn_tabs(-delta);
            return;
        }
        self.active_panel_mut().on_hover(x, y);
        if let Some(info) = self.scroll_ctl.info.filter(|i| i.over(x, y)).filter(|_| self.active_panel().smooth_wheel() && crate::ui::hover::animations_on()) {
            if !self.scroll_ctl.glide.moving() {
                self.scroll_ctl.glide.jump(info.offset);
            }
            if info.bar {
                self.scroll_ctl.glide.wheel(delta, info.step * glide::BOOST, info.max());
            } else {
                self.scroll_ctl.glide.wheel_pages(delta, info.step, info.max(), glide::now_ms());
            }
            self.scroll_ctl.start_glide(self.hwnd(), WM_APP_FRAME);
            return;
        }
        if self.active_panel_mut().on_wheel(delta) {
            self.redraw();
        }
    }

    pub(super) fn glide_frame(&mut self) {
        let now = Instant::now();
        let dt = self.scroll_ctl.last_frame.map_or(0.016, |t| now.duration_since(t).as_secs_f32());
        self.scroll_ctl.last_frame = Some(now);
        if self.size != SizeClass::Expanded || !self.scroll_ctl.glide.moving() {
            self.scroll_ctl.glide = Default::default();
            return self.scroll_ctl.stop_glide();
        }
        let at = self.scroll_ctl.glide.step(dt);
        if self.scroll_ctl.glide.moving() && (at - self.scroll_ctl.glide_drawn).abs() * self.monitor.scale < 0.5 {
            if let Some(f) = &self.scroll_ctl.frames {
                f.done();
            }
            return;
        }
        self.scroll_ctl.glide_drawn = at;
        self.active_panel_mut().set_scroll(at);
        self.redraw();
        match &self.scroll_ctl.frames {
            Some(f) if self.scroll_ctl.glide.moving() => f.done(),
            _ => self.scroll_ctl.stop_glide(),
        }
    }

    pub(super) fn grab_bar(&mut self, lparam: LPARAM) -> bool {
        let (x, y) = self.dip_from_lparam(lparam);
        let Some(info) = self.scroll_ctl.info.filter(|i| i.grabs(x, y)) else { return false };
        self.scroll_ctl.bar_drag = Some(info.along(x, y) - info.thumb_start());
        self.ptr.press = None;
        self.ptr.touch = None;
        unsafe { SetCapture(self.hwnd()); }
        true
    }

    pub(super) fn drag_bar(&mut self, x: f32, y: f32) {
        let (Some(info), Some(into)) = (self.scroll_ctl.info, self.scroll_ctl.bar_drag) else { return };
        let to = info.offset_for(info.along(x, y) - into);
        self.active_panel_mut().set_scroll(to);
        self.scroll_ctl.glide.jump(to);
        self.redraw();
    }

    pub(super) fn island_px(&self, lparam: LPARAM) -> (i32, i32) {
        let r = island_region(self.target_rect, self.window_rect);
        ((lparam.0 & 0xFFFF) as i16 as i32 - r.left, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 - r.top)
    }

    pub(super) fn dip_from_lparam(&self, lparam: LPARAM) -> (f32, f32) {
        let (x, y) = self.island_px(lparam);
        (x as f32 / self.monitor.scale, y as f32 / self.monitor.scale)
    }

    pub(super) fn drag_to(&mut self, x: f32, done: bool) {
        let Some((r, base)) = &self.ptr.dragging else { return };
        let f = ((x - r.x) / r.w).clamp(0.0, 1.0);
        let a = drag_action(base, f, done);
        self.panel_action(&a);
    }

    pub(super) fn panel_action(&mut self, a: &Action) {
        if self.with_active(|p, ctx| p.on_action(a, ctx)) {
            self.redraw();
        }
        self.glide_request();
    }

    fn glide_request(&mut self) {
        match self.active_panel_mut().glide_request() {
            Some(Request::By(by)) => {
                let Some(info) = self.scroll_ctl.info else { return };
                if !self.scroll_ctl.glide.moving() {
                    self.scroll_ctl.glide.jump(info.offset);
                }
                self.scroll_ctl.glide.shift(by, info.max());
                self.scroll_ctl.start_glide(self.hwnd(), WM_APP_FRAME);
            }
            Some(Request::Stop) => self.scroll_ctl.glide = Default::default(),
            None => {}
        }
    }

    pub(super) fn on_click(&mut self, x_px: i32, y_px: i32) {
        let s = self.monitor.scale;
        let Some(hit) = hit_test(&self.hits, x_px as f32 / s, y_px as f32 / s).cloned() else { return };
        let redraw = match &hit.action {
            Action::SelectTab(PanelId::Notes) => {
                self.open_notes_modal();
                false
            }
            Action::SelectTab(id) => {
                self.select_tab(*id);
                *id == PanelId::Search && self.with_active(|p, ctx| p.on_action(&Action::Search(SearchAction::Focus), ctx))
            }
            Action::ToggleMore => {
                self.toggle_more();
                false
            }
            Action::SelectMore(id) => {
                self.select_more(*id);
                false
            }
            Action::Update => {
                self.install_update();
                false
            }
            Action::StopAlarm => {
                self.stop_all_alarms();
                false
            }
            #[allow(unreachable_patterns)]
            a => {
                let changed = self.with_active(|p, ctx| p.on_action(a, ctx));
                if matches!(a, Action::Widget(crate::widgets::panel::WidgetAction::Stop)) {
                    self.on_widget_stop();
                }
                changed
            }
        };
        if redraw {
            self.redraw();
        }
        self.glide_request();
    }

    /// Never opens Notes inside the pill: collapses the pill and unfolds the Desktop Notes Folder Modal.
    pub(super) fn open_notes_modal(&mut self) {
        self.collapse();
        crate::notes::desktop_modal::sync(&self.cfg.current, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
        crate::notes::desktop_modal::open();
    }
}
