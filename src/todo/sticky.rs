//! Floating Desktop Sticky Paper overlay lifecycle & trophy celebration controller.

use std::cell::RefCell;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetTimer,
    SetWindowPos, ShowWindow,
};

use super::panel::TodoAction;
use super::sticky_draw::{PAPER_W, draw_sticky_paper, sticky_dimensions};
use super::sticky_wnd::create_hwnd;
use super::{Todo, store::TodoStore};
use crate::calendar::remind;
use crate::config::{Config, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::kept;
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::sidebar::fold::{compute_fold_plan, effective_pill_rect};
use crate::sound;
use crate::ui::hit::Action;
use crate::ui::hover::animations_on;
use crate::ui::painter::{TextCache, draw_on};
use crate::window::overlay;

pub(super) const TIMER_CELEBRATE: usize = 111;
pub(super) const TIMER_FOLD_DONE: usize = 112;
pub(super) const CELEBRATE_MS: u64 = 2300;
const ANIM_FRAME_MS: u32 = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase { Hidden, Unfolding, Open, Trophy, Folding }

pub(super) struct StickyHost {
    pub hwnd: HWND,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub tx: EventSender,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub items: Vec<Todo>,
    pub phase: Phase,
    pub celebrate_title: String,
    pub celebrate_start_ms: u64,
    pub paper_rect: RectI,
    pub hwnd_rect: RectI,
    pub custom_pos: Option<(f32, f32)>,
    pub drag: Option<((i32, i32), POINT, bool)>,
    pub hits: Vec<(RectF, Action)>,
}

thread_local! {
    pub(super) static HOST: RefCell<Option<StickyHost>> = const { RefCell::new(None) };
}

impl StickyHost {
    pub(super) fn target_rect(&self) -> RectI {
        let (s, m) = (self.monitor.scale.max(1.0), self.monitor.rect);
        let (w_dip, h_dip) = sticky_dimensions(&self.items, self.phase == Phase::Trophy);
        let (w, h) = ((w_dip * s).round() as i32, (h_dip * s).round() as i32);
        let (left, top) = match self.custom_pos {
            Some((dx, dy)) => (
                (m.left + (dx * s).round() as i32).clamp(m.left + 8, (m.right - w - 8).max(m.left + 8)),
                (m.top + (dy * s).round() as i32).clamp(m.top + 8, (m.bottom - h - 8).max(m.top + 8)),
            ),
            None => ((m.right - w - (28.0 * s).round() as i32).max(m.left + 8), m.top + (68.0 * s).round() as i32),
        };
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub(super) fn sync_hwnd(&mut self, rect: RectI, sw: f32, sh: f32) {
        let _ = self.visual.set_backdrop_visible(false);
        if self.paper_rect.width() as f32 != sw || self.paper_rect.height() as f32 != sh || self.hwnd_rect == RectI::default() {
            let _ = self.visual.resize_content(&self.dev, sw, sh);
            self.visual.snap_content_next_shape();
            let _ = self.visual.set_shape(Vector2 { x: sw, y: sh }, Vector2::default(), 0.0, None, 0.0, false);
        }
        if self.hwnd_rect != rect {
            self.hwnd_rect = rect;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE); }
        }
    }

    pub(super) fn redraw(&mut self) {
        if self.phase == Phase::Hidden { return; }
        let (theme, s) = (self.cfg.active_theme().clone(), self.monitor.scale.max(1.0));
        let full = RectF { x: 0.0, y: 0.0, w: self.paper_rect.width() as f32 / s, h: self.paper_rect.height() as f32 / s };
        let now = remind::now();
        let cel = (self.phase == Phase::Trophy).then(|| {
            let elapsed = unsafe { GetTickCount64() }.saturating_sub(self.celebrate_start_ms) as f32 / CELEBRATE_MS as f32;
            (self.celebrate_title.as_str(), elapsed.clamp(0.0, 1.0))
        });
        let (items, mut out_hits, mut ui_hits) = (&self.items, Vec::new(), Vec::new());
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            ui_hits = draw_sticky_paper(p, full, items, now, cel, &mut out_hits);
        });
        self.hits = ui_hits;
    }

    fn open_from_pill(&mut self) {
        self.paper_rect = self.target_rect();
        overlay::set_click_through(self.hwnd, false);
        let _ = self.visual.reset_root_transform();
        self.sync_hwnd(self.paper_rect, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
        self.phase = Phase::Open;
        self.redraw();
        if animations_on() {
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.paper_rect, pill, (PAPER_W * 0.5, 42.0), s);
            self.phase = Phase::Unfolding;
            self.sync_hwnd(plan.union, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
            let _ = self.visual.unfold_from_pill(plan.hub_px, plan.end_off, plan.start_off, plan.pill_scale, 185);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 250, None); }
        }
        unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
    }

    pub(super) fn begin_fold_into_pill(&mut self) {
        if matches!(self.phase, Phase::Hidden | Phase::Folding) { return; }
        unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_CELEBRATE); }
        overlay::set_click_through(self.hwnd, true);
        self.drag = None;
        if animations_on() && self.paper_rect.width() > 0 {
            self.phase = Phase::Folding;
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.paper_rect, pill, (PAPER_W * 0.5, 42.0), s);
            self.sync_hwnd(plan.union, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
            let _ = self.visual.fold_into_pill(plan.hub_px, plan.start_off, plan.end_off, plan.pill_scale, 195);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 260, None); }
        } else {
            self.finish_hide();
        }
    }

    fn start_trophy(&mut self, title: String) {
        self.celebrate_title = title;
        self.celebrate_start_ms = unsafe { GetTickCount64() };
        self.phase = Phase::Trophy;
        self.paper_rect = self.target_rect();
        let _ = self.visual.reset_root_transform();
        self.sync_hwnd(self.paper_rect, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
        self.redraw();
        let s = &self.cfg.sounds;
        sound::play_once(&s.timer_tone, &s.timer_custom, s.volume);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(self.hwnd), TIMER_CELEBRATE, ANIM_FRAME_MS, None);
        }
    }

    pub(super) fn finish_hide(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_CELEBRATE);
            let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.phase = Phase::Hidden;
        let _ = self.visual.reset_root_transform();
        overlay::set_click_through(self.hwnd, false);
        self.hwnd_rect = RectI::default();
        self.tx.send(AppEvent::SidebarMerged);
    }

    pub(super) fn dip_at(&self, lp: LPARAM) -> (f32, f32) {
        let (s, cx, cy) = (self.monitor.scale.max(1.0), (lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16) as i16 as i32);
        ((self.hwnd_rect.left + cx - self.paper_rect.left) as f32 / s, (self.hwnd_rect.top + cy - self.paper_rect.top) as f32 / s)
    }

    pub(super) fn on_click(&mut self, lp: LPARAM) {
        let (x, y) = self.dip_at(lp);
        let Some((_, act)) = self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).cloned() else { return };
        let Action::Todo(a) = act else { return };
        let mut st = TodoStore::default();
        st.load(data_dir().join("todos.json"));
        match a {
            TodoAction::CloseSticky => self.begin_fold_into_pill(),
            TodoAction::ToggleId(id) => {
                let title = st.items.iter().find(|t| t.id == id).map(|t| t.text.clone()).unwrap_or_default();
                if st.toggle_by_id(id, remind::now()) == Some(true) {
                    self.items = st.items;
                    self.tx.send(AppEvent::TodoChanged);
                    if !self.items.iter().any(|t| !t.done && t.pinned_paper) {
                        self.start_trophy(title);
                        return;
                    }
                    self.paper_rect = self.target_rect();
                    self.sync_hwnd(self.paper_rect, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
                    self.redraw();
                }
            }
            TodoAction::ToggleSub(id, sub) => {
                st.toggle_subtask(id, sub);
                self.items = st.items;
                self.tx.send(AppEvent::TodoChanged);
                self.redraw();
            }
            _ => {}
        }
    }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo, pill_rect: RectI) {
    let items = kept::load::<Vec<Todo>>(&data_dir().join("todos.json"));
    let has_pinned = items.iter().any(|t| !t.done && t.pinned_paper);
    HOST.with(|cell| {
        let mut b = cell.borrow_mut();
        if b.is_none() && has_pinned
            && let Ok(hwnd) = create_hwnd()
            && let Ok(mut visual) = IslandVisual::new(dev, hwnd)
        {
            visual.content_from_island();
            let _ = visual.set_theme(cfg.active_theme());
            *b = Some(StickyHost {
                hwnd, visual, dev: dev.clone(), text: TextCache::default(), tx: tx.clone(),
                cfg: cfg.clone(), monitor: monitor.clone(), pill_rect, items: items.clone(),
                phase: Phase::Hidden, celebrate_title: String::new(), celebrate_start_ms: 0,
                paper_rect: RectI::default(), hwnd_rect: RectI::default(), custom_pos: None,
                drag: None, hits: Vec::new(),
            });
        }
        let Some(h) = b.as_mut() else { return };
        (h.cfg, h.monitor, h.pill_rect, h.items) = (cfg.clone(), monitor, pill_rect, items);
        let _ = h.visual.set_theme(cfg.active_theme());
        if has_pinned && h.phase == Phase::Hidden {
            h.open_from_pill();
        } else if has_pinned && matches!(h.phase, Phase::Open | Phase::Trophy) {
            h.phase = Phase::Open;
            h.paper_rect = h.target_rect();
            h.sync_hwnd(h.paper_rect, h.paper_rect.width() as f32, h.paper_rect.height() as f32);
            h.redraw();
        } else if !has_pinned && h.phase == Phase::Open {
            h.begin_fold_into_pill();
        }
    });
}

pub fn celebrate_completion(title: String) {
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() {
            h.items = kept::load::<Vec<Todo>>(&data_dir().join("todos.json"));
            if !h.items.iter().any(|t| !t.done && t.pinned_paper) {
                h.start_trophy(title);
            } else if h.phase == Phase::Open {
                h.redraw();
            }
        }
    });
}

pub fn close_to_pill() {
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() { h.begin_fold_into_pill(); }
    });
}

pub fn shutdown() {
    HOST.with(|cell| {
        if let Some(h) = cell.borrow_mut().take() { unsafe { let _ = DestroyWindow(h.hwnd); } }
    });
}
