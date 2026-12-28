//! Lifecycle, auto-dismiss countdown (default 5s), pause/expand-on-hover, swipe-right
//! drag-to-dismiss, image pre-warming, and action dispatch for Valtro's Option B Toast Stack.

use std::cell::RefCell;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetTimer, SetWindowPos, ShowWindow,
};

use super::store::NotifItem;
use super::toast_draw::{
    CARD_W, MARGIN_EDGE, SWIPE_DISMISS_DIP, ToastAction, ToastAssets, ToastEntry, ToastHit, draw_stack, peek_for,
    stack_height,
};
use super::toast_wnd::{self, create_hwnd};
use crate::config::Config;
use crate::events::{AppEvent, EventSender};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::snow::WinterSnow;
use super::{toast_images, toast_xml};

use crate::ui::painter::{TextCache, draw_on};

pub(super) const TIMER_TICK: usize = 141;
const TICK_MS: u64 = 50;
const DRAG_THRESHOLD_DIP: f32 = 8.0;
const EXPAND_STEP: f32 = 0.25;

struct DragState { id: u32, start_x: f32, dragging: bool }

pub(super) struct ToastHost {
    pub hwnd: HWND, pub visual: IslandVisual, pub dev: RenderDevice, pub text: TextCache,
    pub tx: EventSender, pub cfg: Config, pub monitor: MonitorInfo, pub entries: Vec<ToastEntry>,
    pub hits: Vec<ToastHit>, pub visible: bool, pub hover_tracking: bool, pub win_rect: RectI,
    drag: Option<DragState>,
}

thread_local! {
    pub(super) static HOST: RefCell<Option<ToastHost>> = const { RefCell::new(None) };
}

impl ToastHost {
    fn sync_window(&mut self) {
        if self.entries.is_empty() {
            self.hide();
            return;
        }
        let s = self.monitor.scale.max(1.0);
        let sh_dip = stack_height(&self.entries, peek_for(&self.cfg.island));
        let (pw, ph) = ((CARD_W * s).round() as i32, (sh_dip * s).round().max(1.0) as i32);
        let work = crate::monitors::work_area(self.monitor.rect).unwrap_or(self.monitor.rect);
        let margin = (MARGIN_EDGE * s).round() as i32;
        let (left, top) = (work.right - pw - margin, work.bottom - ph - margin);
        let rect = RectI { left, top, right: left + pw, bottom: top + ph };
        let _ = self.visual.set_backdrop_visible(false);
        let _ = self.visual.resize_content(&self.dev, pw as f32, ph as f32);
        self.visual.snap_content_next_shape();
        let _ = self.visual.set_shape(Vector2 { x: pw as f32, y: ph as f32 }, Vector2::default(), 0.0, None, 0.0, false);
        if self.win_rect != rect {
            self.win_rect = rect;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, pw, ph, SWP_NOACTIVATE); }
        }
        if !self.visible {
            self.visible = true;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetTimer(Some(self.hwnd), TIMER_TICK, TICK_MS as u32, None);
            }
        }
        self.redraw();
    }

    fn hide(&mut self) {
        if !self.visible { return; }
        (self.visible, self.hover_tracking, self.drag, self.win_rect) = (false, false, None, RectI::default());
        self.hits.clear();
        unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_TICK); let _ = ShowWindow(self.hwnd, SW_HIDE); }
    }

    fn redraw(&mut self) {
        if !self.visible || self.entries.is_empty() { return; }
        let s = self.monitor.scale.max(1.0);
        let theme = self.cfg.active_theme().clone();
        let spec = self.cfg.taskbar.style.spec();
        let island = &self.cfg.island;
        let show_imgs = self.cfg.notifications.show_images;
        let now_ms = WinterSnow::now_ms();
        let full = RectF { x: 0.0, y: 0.0, w: self.win_rect.width() as f32 / s, h: self.win_rect.height() as f32 / s };
        let bmps: Vec<_> = self.entries.iter().map(|e| {
            let hero = if show_imgs { e.item.hero_uri.as_deref().and_then(|u| toast_images::get_bitmap(u, &self.dev)) } else { None };
            let logo = if show_imgs { e.item.logo_uri.as_deref().and_then(|u| toast_images::get_bitmap(u, &self.dev)) } else { None };
            (hero, logo)
        }).collect();
        let assets: Vec<ToastAssets<'_>> = bmps.iter().map(|(h, l)| ToastAssets { hero: h.as_ref(), logo: l.as_ref() }).collect();
        let entries = &self.entries;
        let mut hits = Vec::new();
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            hits = draw_stack(p, full, &theme, spec, island, now_ms, entries, &assets);
        });
        self.hits = hits;
    }

    fn coords(&self, lp: LPARAM) -> (f32, f32) {
        let s = self.monitor.scale.max(1.0);
        ((lp.0 & 0xFFFF) as i16 as f32 / s, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / s)
    }

    fn update_has_hero(&mut self) -> bool {
        let show = self.cfg.notifications.show_images;
        let mut changed = false;
        for e in &mut self.entries {
            let want = show && e.item.hero_uri.as_deref().and_then(|u| toast_images::get_bitmap(u, &self.dev)).is_some();
            if e.has_hero != want {
                e.has_hero = want;
                changed = true;
            }
        }
        changed
    }

    pub(super) fn push(&mut self, item: NotifItem) {
        let max_v = self.cfg.notifications.clamped_visible();
        let total = self.cfg.notifications.duration_ms();
        let show = self.cfg.notifications.show_images;
        let has_hero = show && item.hero_uri.as_deref().and_then(|u| toast_images::get_bitmap(u, &self.dev)).is_some();
        if show && let Some(u) = item.logo_uri.as_deref() { let _ = toast_images::get_bitmap(u, &self.dev); }
        self.entries.retain(|e| e.item.id != item.id);
        self.entries.push(ToastEntry {
            item, remaining_ms: total.unwrap_or(0), total_ms: total, hovered: false,
            hover_x: None, age_label: "now".into(), expand_t: 0.0, swipe_x: 0.0, has_hero,
        });
        while self.entries.len() > max_v { self.entries.remove(0); }
        self.sync_window();
    }

    pub(super) fn on_tick(&mut self) {
        let mut need_resize = toast_images::poll_ready(&self.dev) && self.update_has_hero();
        let mut expired = false;
        let holding = self.drag.is_some();
        for e in &mut self.entries {
            let target = if e.hovered { 1.0 } else { 0.0 };
            if (e.expand_t - target).abs() > 0.001 {
                e.expand_t = if e.expand_t < target { (e.expand_t + EXPAND_STEP).min(1.0) } else { (e.expand_t - EXPAND_STEP).max(0.0) };
                need_resize = true;
            }
            if !e.hovered && !holding && e.total_ms.is_some() {
                e.remaining_ms = e.remaining_ms.saturating_sub(TICK_MS);
                if e.remaining_ms == 0 { expired = true; }
            }
        }
        if expired {
            self.entries.retain(|e| e.total_ms.is_none() || e.remaining_ms > 0);
            self.sync_window();
        } else if need_resize {
            self.sync_window();
        } else {
            self.redraw();
        }
    }

    pub(super) fn on_move(&mut self, lp: LPARAM) {
        if !self.hover_tracking {
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            unsafe { let _ = TrackMouseEvent(&mut tme); }
            self.hover_tracking = true;
        }
        let (x, y) = self.coords(lp);
        if let Some(d) = self.drag.as_mut() {
            let dx = x - d.start_x;
            if dx >= DRAG_THRESHOLD_DIP { d.dragging = true; }
            if d.dragging {
                let id = d.id;
                for e in &mut self.entries { e.swipe_x = if e.item.id == id { dx.max(0.0) } else { 0.0 }; }
                self.redraw();
            }
            return;
        }
        let hovered_id = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action.id());
        let mut changed = false;
        for e in &mut self.entries {
            let want = hovered_id == Some(e.item.id);
            let want_x = want.then_some(x);
            if e.hovered != want || e.hover_x != want_x { (e.hovered, e.hover_x, changed) = (want, want_x, true); }
        }
        if changed { self.redraw(); }
    }

    pub(super) fn on_leave(&mut self) {
        self.hover_tracking = false;
        if self.drag.is_some() { return; }
        let mut changed = false;
        for e in &mut self.entries { if e.hovered { (e.hovered, e.hover_x, changed) = (false, None, true); } }
        if changed { self.redraw(); }
    }

    pub(super) fn on_down(&mut self, lp: LPARAM) {
        let (x, y) = self.coords(lp);
        if let Some(hit) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)) {
            self.drag = Some(DragState { id: hit.action.id(), start_x: x, dragging: false });
            unsafe { SetCapture(self.hwnd); }
        }
    }

    pub(super) fn on_up(&mut self, lp: LPARAM) {
        let (x, y) = self.coords(lp);
        let drag = self.drag.take();
        unsafe { let _ = ReleaseCapture(); }
        let Some(d) = drag else { return };
        if d.dragging {
            if x - d.start_x >= SWIPE_DISMISS_DIP { self.entries.retain(|e| e.item.id != d.id); self.sync_window(); }
            else { for e in &mut self.entries { e.swipe_x = 0.0; } self.redraw(); }
            return;
        }
        if let Some(hit) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned() { self.handle_action(hit.action); }
    }

    pub(super) fn on_capture_changed(&mut self) {
        if self.drag.take().is_some() { for e in &mut self.entries { e.swipe_x = 0.0; } self.redraw(); }
    }

    fn handle_action(&mut self, action: ToastAction) {
        let id = action.id();
        match action {
            ToastAction::Open(id) | ToastAction::Reply(id) => {
                if let Some(e) = self.entries.iter().find(|e| e.item.id == id) && !e.item.aumid.is_empty() {
                    crate::taskbar::pins::launch_app(&e.item.aumid);
                }
            }
            ToastAction::OpenUrl(_, url) => {
                if let Some(safe) = toast_xml::sanitize_open_url(&url) { crate::controls::system::open(&safe); }
            }
            ToastAction::Snooze(id) => {
                if let Some(e) = self.entries.iter().find(|e| e.item.id == id) {
                    self.tx.send(AppEvent::SnoozeReminder { what: format!("{}: {}", e.item.app, e.item.title), minutes: 5 });
                }
            }
            ToastAction::MarkRead(_) | ToastAction::Dismiss(_) => {}
            ToastAction::Mute(id) => {
                if let Some(app) = self.entries.iter().find(|e| e.item.id == id).map(|e| e.item.app.clone()) {
                    let list = super::store::muted_with(&self.cfg.notifications.muted_apps, &app);
                    let _ = crate::settings::edit::save_key("notifications", "muted_apps", &crate::settings::edit::toml_array(&list));
                    self.tx.send(AppEvent::ConfigChanged);
                }
            }
        }
        self.entries.retain(|e| e.item.id != id);
        self.sync_window();
    }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo) {
    toast_wnd::set_env(cfg, dev, tx, &monitor);
    let destroy = HOST.with(|cell| {
        let mut b = cell.borrow_mut();
        let Some(h) = b.as_mut() else { return false };
        (h.cfg, h.monitor) = (cfg.clone(), monitor);
        let _ = h.visual.set_theme(cfg.active_theme());
        if !cfg.notifications.enabled || !cfg.notifications.custom_toasts { h.entries.clear(); h.hide(); true }
        else if h.visible { h.update_has_hero(); h.sync_window(); !h.visible }
        else { true }
    });
    if destroy { toast_wnd::destroy_if_hidden(); }
}

pub fn push(item: NotifItem) {
    let Some((cfg, dev, tx, monitor)) = toast_wnd::get_env() else { return };
    if !cfg.notifications.enabled || !cfg.notifications.custom_toasts { return; }
    HOST.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        if b.is_none() && let Ok(hwnd) = create_hwnd() && let Ok(mut visual) = IslandVisual::new(&dev, hwnd) {
            visual.content_from_island();
            let _ = visual.set_theme(cfg.active_theme());
            *b = Some(ToastHost {
                hwnd, visual, dev, text: TextCache::default(), tx, cfg, monitor,
                entries: Vec::new(), hits: Vec::new(), visible: false,
                hover_tracking: false, win_rect: RectI::default(), drag: None,
            });
        }
        if let Some(h) = b.as_mut() { h.push(item); }
    });
}

pub fn shutdown() {
    toast_wnd::clear_env();
    let hwnd = HOST.with(|cell| cell.borrow_mut().take().map(|mut h| { h.hide(); h.hwnd }));
    toast_images::release_idle();
    if let Some(hwnd) = hwnd { unsafe { let _ = DestroyWindow(hwnd); } }
}
