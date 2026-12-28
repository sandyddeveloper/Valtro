//! Lazy centered desktop "What's New" Release Catalog modal (`0` HWNDs / GPU surfaces when closed).

use std::cell::RefCell;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow,
};

use super::changelog::{self, ReleaseEntry};
use super::whats_new_draw::{Filter, Hit, MODAL_H, MODAL_W, WhatsNewAction, draw_modal};
use super::whats_new_wnd::{self, create_hwnd};
use crate::config::Config;
use crate::events::{AppEvent, EventSender};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::sidebar::fold::{compute_fold_plan, effective_pill_rect};
use crate::ui::hover::animations_on;
use crate::ui::painter::{TextCache, draw_on};
use crate::window::overlay;

pub(super) const TIMER_FOLD_DONE: usize = 151;
pub(super) const TIMER_EXT_WATCH: usize = 152;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase { Hidden, Opening, Open, Closing }

pub(super) struct WhatsNewHost {
    pub hwnd: HWND,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub tx: EventSender,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub releases: Vec<ReleaseEntry>,
    pub selected: usize,
    pub upgraded_from: Option<String>,
    pub filter: Filter,
    pub scroll: f32,
    pub content_h: f32,
    pub list_rect: RectF,
    pub hits: Vec<Hit>,
    pub phase: Phase,
    pub opened_ms: u64,
    pub was_ext_down: bool,
    pub modal_rect: RectI,
    pub hwnd_rect: RectI,
}

thread_local! {
    pub(super) static HOST: RefCell<Option<WhatsNewHost>> = const { RefCell::new(None) };
}

impl WhatsNewHost {
    pub(super) fn centered_rect(&self) -> RectI {
        let (s, m) = (self.monitor.scale.max(1.0), self.monitor.rect);
        let (w, h) = ((MODAL_W * s).round() as i32, (MODAL_H * s).round() as i32);
        let (left, top) = (m.left + (m.width() - w) / 2, m.top + (m.height() - h) / 2);
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub(super) fn sync_hwnd(&mut self, rect: RectI, sw: f32, sh: f32) {
        let _ = self.visual.set_backdrop_visible(true);
        if self.modal_rect.width() as f32 != sw || self.modal_rect.height() as f32 != sh || self.hwnd_rect == RectI::default() {
            let _ = self.visual.resize_content(&self.dev, sw, sh);
            self.visual.snap_content_next_shape();
            let _ = self.visual.set_shape(Vector2 { x: sw, y: sh }, Vector2::default(), self.cfg.island.radius_expanded * self.monitor.scale.max(1.0), None, 0.0, false);
        }
        if self.hwnd_rect != rect {
            self.hwnd_rect = rect;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE); }
        }
    }

    pub(super) fn redraw(&mut self) {
        if self.phase == Phase::Hidden { return; }
        let (theme, s) = (self.cfg.active_theme().clone(), self.monitor.scale.max(1.0));
        let full = RectF { x: 0.0, y: 0.0, w: self.modal_rect.width() as f32 / s, h: self.modal_rect.height() as f32 / s };
        let spec = self.cfg.taskbar.style.spec();
        let rad = self.cfg.island.radius_expanded.clamp(14.0, 28.0);
        let (rels, sel, from, filt, scr) = (&self.releases, self.selected, self.upgraded_from.as_deref(), self.filter, self.scroll);
        let mut out = None;
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            out = Some(draw_modal(p, full, &theme, spec, rad, rels, sel, from, filt, scr));
        });
        if let Some(o) = out {
            (self.hits, self.list_rect, self.content_h) = (o.hits, o.list_rect, o.content_h);
            self.scroll = self.scroll.min((o.content_h - o.list_rect.h).max(0.0)).max(0.0);
        }
    }

    fn open_modal(&mut self, upgraded_from: Option<String>) {
        let all = changelog::load_embedded();
        self.releases = if upgraded_from.is_some() {
            changelog::entries_for_upgrade(&all, upgraded_from.as_deref(), env!("CARGO_PKG_VERSION"))
        } else {
            all
        };
        (self.selected, self.upgraded_from, self.filter, self.scroll) = (0, upgraded_from, Filter::All, 0.0);
        self.opened_ms = unsafe { GetTickCount64() };
        self.was_ext_down = unsafe { ((GetAsyncKeyState(i32::from(VK_LBUTTON.0)) | GetAsyncKeyState(i32::from(VK_RBUTTON.0))) as u16 & 0x8000) != 0 };
        overlay::set_click_through(self.hwnd, false);
        let _ = self.visual.reset_root_transform();
        self.modal_rect = self.centered_rect();
        self.sync_hwnd(self.modal_rect, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
        self.phase = Phase::Open;
        self.redraw();
        if animations_on() {
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.modal_rect, pill, (MODAL_W * 0.5, MODAL_H * 0.25), s);
            self.phase = Phase::Opening;
            self.sync_hwnd(plan.union, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
            let _ = self.visual.unfold_from_pill(plan.hub_px, plan.end_off, plan.start_off, plan.pill_scale, 175);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 240, None); }
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            SetTimer(Some(self.hwnd), TIMER_EXT_WATCH, 25, None);
        }
    }

    pub(super) fn close_modal(&mut self) {
        if matches!(self.phase, Phase::Hidden | Phase::Closing) { return; }
        overlay::set_click_through(self.hwnd, true);
        unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_EXT_WATCH); }
        if animations_on() && self.modal_rect.width() > 0 {
            self.phase = Phase::Closing;
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.modal_rect, pill, (MODAL_W * 0.5, MODAL_H * 0.25), s);
            self.sync_hwnd(plan.union, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
            let _ = self.visual.fold_into_pill(plan.hub_px, plan.start_off, plan.end_off, plan.pill_scale, 185);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 250, None); }
        } else {
            self.finish_hide();
        }
    }

    pub(super) fn finish_hide(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
            let _ = KillTimer(Some(self.hwnd), TIMER_EXT_WATCH);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.phase = Phase::Hidden;
        let _ = self.visual.reset_root_transform();
        overlay::set_click_through(self.hwnd, false);
        self.hwnd_rect = RectI::default();
        self.tx.send(AppEvent::SidebarMerged);
    }

    pub(super) fn handle_click(&mut self, lp: LPARAM) {
        let (s, cx, cy) = (self.monitor.scale.max(1.0), (lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16) as i16 as i32);
        let (x, y) = ((self.hwnd_rect.left + cx - self.modal_rect.left) as f32 / s, (self.hwnd_rect.top + cy - self.modal_rect.top) as f32 / s);
        let Some(hit) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned() else { return };
        match hit.action {
            WhatsNewAction::Close => self.close_modal(),
            WhatsNewAction::SetFilter(f) => { self.filter = f; self.scroll = 0.0; self.redraw(); }
            WhatsNewAction::PickVersion(i) if i < self.releases.len() => { self.selected = i; self.filter = Filter::All; self.scroll = 0.0; self.redraw(); }
            WhatsNewAction::OpenGitHub => crate::controls::system::open(&format!("{}/releases", super::PAGE)),
            WhatsNewAction::OpenTarget(t) => {
                if let Some(pid) = crate::panels::PanelId::from_config_name(&t) {
                    if pid == crate::panels::PanelId::Notes { crate::notes::desktop_modal::open(); }
                    else { self.tx.send(AppEvent::OpenTab(pid)); }
                }
                self.close_modal();
            }
            _ => {}
        }
    }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo, pill_rect: RectI) {
    whats_new_wnd::set_env(cfg, dev, tx, &monitor, pill_rect);
    HOST.with(|cell| {
        if let Some(h) = cell.borrow_mut().as_mut() {
            (h.cfg, h.monitor, h.pill_rect) = (cfg.clone(), monitor, pill_rect);
            let _ = h.visual.set_theme(cfg.active_theme());
        }
    });
}

pub fn open(upgraded_from: Option<String>) {
    let Some((cfg, dev, tx, monitor, pill_rect)) = whats_new_wnd::get_env() else { return };
    HOST.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        if b.is_none() && let Ok(hwnd) = create_hwnd() && let Ok(mut visual) = IslandVisual::new(&dev, hwnd) {
            visual.content_from_island();
            let _ = visual.set_theme(cfg.active_theme());
            *b = Some(WhatsNewHost {
                hwnd, visual, dev, text: TextCache::default(), tx, cfg, monitor, pill_rect,
                releases: Vec::new(), selected: 0, upgraded_from: None, filter: Filter::All,
                scroll: 0.0, content_h: 0.0, list_rect: RectF::default(), hits: Vec::new(),
                phase: Phase::Hidden, opened_ms: 0, was_ext_down: false,
                modal_rect: RectI::default(), hwnd_rect: RectI::default(),
            });
        }
        if let Some(h) = b.as_mut() { h.open_modal(upgraded_from); }
    });
}

pub fn on_remote_release(entry: ReleaseEntry) {
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() {
            if !h.releases.iter().any(|r| r.version == entry.version) {
                h.releases.insert(0, entry);
                h.selected = 0;
                h.redraw();
            }
        }
    });
}

pub fn shutdown() {
    whats_new_wnd::clear_env();
    let hwnd = HOST.with(|cell| cell.borrow_mut().take().map(|h| h.hwnd));
    if let Some(hwnd) = hwnd { unsafe { let _ = DestroyWindow(hwnd); } }
}
