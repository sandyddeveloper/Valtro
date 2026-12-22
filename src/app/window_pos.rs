//! Window placement, shape springs, closed-pill click-through region, and monitor targeting.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
use windows::core::Result;

use crate::config::{Config, FollowMode, IslandCfg, Shape};
use crate::layout::{RectI, SizeClass, corner_radius, frame_rect, island_rect_for, island_size_dip, shoulder_dip};
use crate::log;
use crate::monitors::{self, MonitorInfo};
use crate::presence::{Presence, catch_zone, closed_click_through, hover_zone};
use crate::render::shoulder::Edge;
use crate::taskbar;
use crate::window::overlay;

use super::App;
use super::constants::{BAR_CATCH_DIP, BAR_CLEAR_DIP, FADE_IN_MS};
use super::popups_flow::popup_clickable;
use super::presence_loop::allows_island_action;

impl App {
    /// The content surface is always expanded-size; the island clip reveals part of it.
    pub(super) fn resize_content(&mut self) -> Result<()> {
        let (w, h) = island_size_dip(&self.cfg.current.island, SizeClass::Expanded);
        let s = self.monitor.scale;
        self.visual.resize_content(&self.dev, (w * s).ceil(), (h * s).ceil())
    }

    /// Moves/resizes the island to `size` on the current monitor.
    pub fn place(&mut self, size: SizeClass, animate: bool) -> Result<()> {
        let seen = self.rest_is_seen(size);
        let prev_size = self.size;
        let (w_dip, h_dip) = self.fitted_size_dip(size);
        let scale = self.monitor.scale;
        let area = self.island_area();
        let island = &self.cfg.current.island;
        let target = island_rect_for(area, scale, island, size, w_dip, h_dip);
        let (radius, hang, shoulder) = shape_of(island, size, scale);
        let tsize = Vector2 { x: target.width() as f32, y: target.height() as f32 };
        let frame = frame_rect(area, scale, island);
        let moved = self.window_rect != frame;
        if moved {
            self.move_window(frame)?;
        } else if comes_to_front(size, monitors::game_holds_screen()) || self.presence == Presence::FullscreenClock {
            self.come_to_front();
        }
        let offset = Vector2 { x: (target.left - frame.left) as f32, y: (target.top - frame.top) as f32 };
        let animate = animate && !moved;
        if prev_size == size && size != SizeClass::Expanded && target.width() < self.target_rect.width() {
            self.visual.snap_content_next_shape();
        }
        self.visual.set_shape(tsize, offset, radius, hang, shoulder, animate)?;
        if animate {
            self.shape_animations += 1;
        }
        self.visual.set_seen(seen, animate)?;
        // Clipping to the smaller target would cut the spring short (except minor same-class auto-fit).
        self.shrinking = animate
            && size != SizeClass::Expanded
            && (self.shrinking || ((prev_size == SizeClass::Expanded || prev_size.is_popup()) && (target.width() < self.target_rect.width() || target.height() < self.target_rect.height())));
        self.size = size;
        self.target_rect = target;
        crate::sidebar::set_pill_rect(target);
        self.area = area;
        self.sync_closed_input(!self.shrinking);
        self.raise_above_cover();
        self.keep_room();
        self.update_volume_keys();
        Ok(())
    }

    /// The screen less any bar along its top (#18).
    pub(super) fn island_area(&self) -> RectI {
        let screen = self.monitor.rect;
        let clear = (BAR_CLEAR_DIP * self.monitor.scale).round() as i32;
        crate::layout::island_space(screen, monitors::work_area(screen), clear, self.cfg.current.island.reserve)
    }

    /// Has Windows keep the strip above the closed island free, or stop (#28).
    fn keep_room(&mut self) {
        let island = &self.cfg.current.island;
        let want = island.reserve.then(|| crate::layout::reserved_strip(self.monitor.rect, self.monitor.scale, island));
        self.reserved = taskbar::appbar::apply(self.hwnd(), taskbar::geometry::Side::Top, self.reserved, want);
        if want.is_some() && self.reserved.is_none() {
            log::debug("island: Windows wouldn't keep room for it");
        }
    }

    /// A bar came, went or moved: the island goes below it, or back up.
    pub(super) fn follow_work_area(&mut self) {
        let frame = frame_rect(self.island_area(), self.monitor.scale, &self.cfg.current.island);
        if frame != self.window_rect
            && let Err(e) = self.place(self.size, false)
        {
            log::debug(&format!("place after work area change failed: {e}"));
        }
    }

    fn come_to_front(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Re-raises a visible island above external covering windows without activating it.
    pub(super) fn raise_above_cover(&self) {
        if should_raise_island(self.paused, self.presence, self.idle_hidden(), monitors::game_holds_screen()) {
            let _ = taskbar::tuck::raise_hwnd_above_cover(self.hwnd(), self.target_rect, self.monitor.rect);
        }
    }

    fn move_window(&mut self, r: RectI) -> Result<()> {
        unsafe {
            SetWindowPos(self.hwnd(), Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE)?;
        }
        self.window_rect = r;
        Ok(())
    }

    pub(super) fn idle_hidden(&self) -> bool {
        !allows_island_action(self.paused, self.presence) || !self.rest_is_seen(self.size)
    }

    /// The window has room for the open island. Only the pill should catch clicks when closed.
    pub(super) fn sync_closed_input(&mut self, allow_region: bool) {
        let hwnd = self.hwnd();
        let through = if self.size == SizeClass::Expanded {
            false
        } else if !allow_region {
            true
        } else if self.size.is_popup() {
            !popup_clickable(self.popups.current(Self::now_ms()))
        } else {
            closed_click_through(self.cfg.current.island.open_on, self.has_closed_controls(), self.idle_hidden())
        };
        let mut region = (!through && self.size != SizeClass::Expanded).then(|| island_region(self.target_rect, self.window_rect));
        let island = &self.cfg.current.island;
        if let Some(r) = region.as_mut()
            && island.snow
            && island.shape == Shape::Floating
            && island.top_offset >= 4.0
            && island.effect != crate::config::AmbientEffect::Embers
        {
            let pad = (island.top_offset * self.monitor.scale).ceil() as i32;
            r.top = (r.top - pad).max(0);
        }
        overlay::set_click_through(hwnd, through);
        overlay::set_region(hwnd, region);
    }

    /// A shape animation finished: fade the closed island's content back in.
    pub(super) fn finish_shrink(&mut self) {
        self.shape_animations = self.shape_animations.saturating_sub(1);
        if self.shape_animations != 0 {
            return;
        }
        self.shrinking = false;
        self.sync_closed_input(true);
        if let Err(e) = self.visual.settle_content() {
            log::debug(&format!("content settle failed: {e}"));
        }
        if self.size != SizeClass::Expanded {
            self.redraw();
            let _ = self.visual.fade_content(1.0, FADE_IN_MS, 0);
        }
        self.update_bars();
    }

    pub(super) fn refresh_monitor(&mut self) {
        self.monitor_count = monitors::enumerate().len();
        if let Some(m) = choose_monitor(&self.cfg.current) {
            self.monitor = m;
        }
        if let Err(e) = self.resize_content().and_then(|_| self.place(self.size, false)) {
            log::debug(&format!("place failed: {e}"));
        }
        self.redraw();
    }

    /// Moves the island to the cursor's monitor when it follows the cursor.
    pub(super) fn follow_cursor(&mut self) {
        let follow = self.cfg.current.general.follow == FollowMode::Follow;
        if follow && self.monitor_count > 1 {
            if let Some(m) = monitors::cursor_monitor() {
                if m.id != self.monitor.id {
                    self.refresh_monitor();
                    self.on_foreground();
                }
            }
        }
    }

    /// The area that counts as "on the island" right now.
    pub(super) fn hot_zone(&self) -> RectI {
        if self.size == SizeClass::Expanded {
            hover_zone(self.target_rect, self.area.top)
        } else {
            let px = |d: f32| (d * self.monitor.scale).round() as i32;
            catch_zone(self.target_rect, self.area.top, self.monitor.rect.top, px(BAR_CLEAR_DIP), px(BAR_CATCH_DIP))
        }
    }

    pub(super) fn cursor_inside(&self) -> bool {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt).is_ok() && self.hot_zone().contains(pt.x, pt.y) }
    }

    pub(super) fn closed_hit_under(&self, pt_x: i32, pt_y: i32) -> bool {
        if self.size == SizeClass::Expanded || self.size == SizeClass::Slim || self.size.is_popup() {
            return false;
        }
        let s = self.monitor.scale;
        if s <= 0.0 || !self.target_rect.contains(pt_x, pt_y) {
            return false;
        }
        let (x, y) = ((pt_x - self.target_rect.left) as f32 / s, (pt_y - self.target_rect.top) as f32 / s);
        crate::ui::hit::hit_test(&self.hits, x, y).is_some()
    }
}

pub(super) fn shape_of(island: &IslandCfg, size: SizeClass, scale: f32) -> (f32, Option<Edge>, f32) {
    let hang = island.shape == Shape::Hanging || size == SizeClass::Slim;
    let edge = hang.then_some(Edge::Top);
    (corner_radius(island, size, scale), edge, shoulder_dip(island, size) * scale)
}

pub(super) fn comes_to_front(size: SizeClass, game_holds_screen: bool) -> bool {
    !game_holds_screen && (size == SizeClass::Expanded || size.is_popup())
}

pub(super) fn should_raise_island(paused: bool, presence: Presence, idle_hidden: bool, game_holds: bool) -> bool {
    !paused && presence != Presence::Hidden && (!idle_hidden || presence == Presence::FullscreenClock) && !game_holds
}

pub(super) fn choose_monitor(cfg: &Config) -> Option<MonitorInfo> {
    let list = monitors::enumerate();
    let cursor = monitors::cursor_monitor().map(|m| m.id);
    monitors::pick_monitor(cfg.general.follow, cfg.general.fixed_monitor.as_deref(), cursor.as_deref(), &list).cloned()
}

pub(super) fn island_region(target: RectI, window: RectI) -> RectI {
    RectI { left: target.left - window.left, top: target.top - window.top, right: target.right - window.left, bottom: target.bottom - window.top }
}
