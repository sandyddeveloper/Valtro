//! Individual Desktop Sticky Paper HWND host (`StickyCardHost`) lifecycle, animation, and drawing.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetTimer, SetWindowPos,
    ShowWindow,
};

use super::Todo;
use super::sticky::{CELEBRATE_MS, Phase, TIMER_CELEBRATE, TIMER_FOLD_DONE};
use super::sticky_draw::{CardAction, PAPER_W, card_dimensions, draw_sticky_card};
use super::sticky_layout::{StickyLayout, resolve_card_rect, work_rect_for};
use crate::calendar::remind;
use crate::config::Config;
use crate::events::EventSender;
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::sidebar::fold::{compute_fold_plan, effective_pill_rect};
use crate::sound;
use crate::ui::hover::animations_on;
use crate::ui::painter::{TextCache, draw_on};
use crate::window::overlay;

const ANIM_FRAME_MS: u32 = 20;

pub(super) struct StickyCardHost {
    pub hwnd: HWND,
    pub todo_id: u64,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub tx: EventSender,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub todo: Todo,
    pub phase: Phase,
    pub celebrate_title: String,
    pub celebrate_start_ms: u64,
    pub paper_rect: RectI,
    pub hwnd_rect: RectI,
    pub surface_size: (f32, f32),
    pub drag: Option<((i32, i32), POINT, bool)>,
    pub dragging_now: bool,
    pub hits: Vec<(RectF, CardAction)>,
}

impl StickyCardHost {
    pub(super) fn work_rect(&self) -> RectI {
        work_rect_for(&self.monitor)
    }

    pub(super) fn sync_hwnd(&mut self, rect: RectI, sw: f32, sh: f32) {
        let _ = self.visual.set_backdrop_visible(false);
        if self.surface_size != (sw, sh) || self.hwnd_rect == RectI::default() {
            let _ = self.visual.resize_content(&self.dev, sw, sh);
            self.surface_size = (sw, sh);
            self.visual.snap_content_next_shape();
            let _ = self.visual.set_shape(Vector2 { x: sw, y: sh }, Vector2::default(), 0.0, None, 0.0, false);
        }
        if self.hwnd_rect != rect {
            self.hwnd_rect = rect;
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE);
            }
        }
    }

    pub(super) fn redraw(&mut self, card_idx: usize, total_cards: usize, opacity: u8) {
        if self.phase == Phase::Hidden { return; }
        let (theme, s) = (self.cfg.active_theme().clone(), self.monitor.scale.max(1.0));
        let full = RectF { x: 0.0, y: 0.0, w: self.paper_rect.width() as f32 / s, h: self.paper_rect.height() as f32 / s };
        let now = remind::now();
        let cel = (self.phase == Phase::Trophy).then(|| {
            let elapsed = unsafe { GetTickCount64() }.saturating_sub(self.celebrate_start_ms) as f32 / CELEBRATE_MS as f32;
            (self.celebrate_title.as_str(), elapsed.clamp(0.0, 1.0))
        });
        let (todo, dragging) = (&self.todo, self.dragging_now);
        let mut ui_hits = Vec::new();
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            ui_hits = draw_sticky_card(p, full, todo, card_idx, total_cards, opacity, now, cel, dragging);
        });
        self.hits = ui_hits;
    }

    pub(super) fn place_for(&mut self, layout: &StickyLayout, stack_pos: (f32, f32)) {
        let (w_dip, h_dip) = card_dimensions(&self.todo, self.phase == Phase::Trophy);
        let saved = layout.positions.get(&self.todo_id);
        self.paper_rect = resolve_card_rect(self.work_rect(), self.monitor.scale, w_dip, h_dip, saved, stack_pos);
        self.sync_hwnd(self.paper_rect, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
    }

    pub(super) fn open_from_pill(&mut self, card_idx: usize, total_cards: usize, layout: &StickyLayout, stack_pos: (f32, f32)) {
        overlay::set_click_through(self.hwnd, false);
        let _ = self.visual.reset_root_transform();
        self.phase = Phase::Open;
        self.place_for(layout, stack_pos);
        self.redraw(card_idx, total_cards, layout.clamped_opacity());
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
        self.dragging_now = false;
        if animations_on() && self.paper_rect.width() > 0 {
            self.phase = Phase::Folding;
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.paper_rect, pill, (PAPER_W * 0.5, 42.0), s);
            self.sync_hwnd(plan.union, self.paper_rect.width() as f32, self.paper_rect.height() as f32);
            let _ = self.visual.fold_into_pill(plan.hub_px, plan.start_off, plan.end_off, plan.pill_scale, 195);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 260, None); }
        } else {
            self.phase = Phase::Hidden;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_CELEBRATE);
                let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub(super) fn start_trophy(&mut self, title: String, opacity: u8) {
        self.celebrate_title = title;
        self.celebrate_start_ms = unsafe { GetTickCount64() };
        self.phase = Phase::Trophy;
        let (w_dip, h_dip) = card_dimensions(&self.todo, true);
        let s = self.monitor.scale.max(1.0);
        let (w, h) = ((w_dip * s).round() as i32, (h_dip * s).round() as i32);
        let work = self.work_rect();
        let left = self.paper_rect.left.clamp(work.left, (work.right - w).max(work.left));
        let top = self.paper_rect.top.clamp(work.top, (work.bottom - h).max(work.top));
        self.paper_rect = RectI { left, top, right: left + w, bottom: top + h };
        let _ = self.visual.reset_root_transform();
        self.sync_hwnd(self.paper_rect, w as f32, h as f32);
        self.redraw(0, 1, opacity);
        let snd = &self.cfg.sounds;
        sound::play_once(&snd.timer_tone, &snd.timer_custom, snd.volume);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(self.hwnd), TIMER_CELEBRATE, ANIM_FRAME_MS, None);
        }
    }

    pub(super) fn dip_at(&self, lp: LPARAM) -> (f32, f32) {
        let (s, cx, cy) = (self.monitor.scale.max(1.0), (lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16) as i16 as i32);
        ((self.hwnd_rect.left + cx - self.paper_rect.left) as f32 / s, (self.hwnd_rect.top + cy - self.paper_rect.top) as f32 / s)
    }
}
