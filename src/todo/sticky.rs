//! Multi-card Desktop Sticky Paper overlay manager & public lifecycle API.
//! Spawns up to 4 lightweight HWNDs (one per pinned incomplete todo); 0 pinned = 0 HWNDs.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

use super::sticky_draw::{CardAction, PAPER_W, card_dimensions};
use super::sticky_host::StickyCardHost;
use super::sticky_layout::{
    MAX_CARDS, StickyLayout, default_stack_pos, opacity_from_ratio, work_rect_for,
};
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
use crate::ui::painter::TextCache;

pub(super) const TIMER_CELEBRATE: usize = 111;
pub(super) const TIMER_FOLD_DONE: usize = 112;
pub(super) const CELEBRATE_MS: u64 = 2300;
const OPACITY_STEP: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase { Hidden, Unfolding, Open, Trophy, Folding }

#[derive(Default)]
pub(super) struct StickyManager {
    pub cards: Vec<StickyCardHost>,
    pub layout: StickyLayout,
    pub layout_loaded: bool,
    pub opacity_drag: Option<(HWND, RectF)>,
}

thread_local! {
    pub(super) static MANAGER: RefCell<StickyManager> = RefCell::new(StickyManager::default());
}

impl StickyManager {
    pub(super) fn ensure_layout(&mut self) {
        if !self.layout_loaded {
            self.layout = StickyLayout::load();
            self.layout_loaded = true;
        }
    }

    pub(super) fn redraw_all(&mut self) {
        let op = self.layout.clamped_opacity();
        let open_total = self.cards.iter().filter(|c| !matches!(c.phase, Phase::Trophy | Phase::Folding | Phase::Hidden)).count().max(1);
        let mut idx = 0usize;
        for c in &mut self.cards {
            if matches!(c.phase, Phase::Trophy | Phase::Folding | Phase::Hidden) {
                c.redraw(0, 1, op);
            } else {
                c.redraw(idx, open_total, op);
                idx += 1;
            }
        }
    }

    pub(super) fn set_opacity_from_x(&mut self, track: RectF, x: f32) {
        let t = (x - track.x) / track.w.max(1.0);
        self.layout.set_opacity(opacity_from_ratio(t));
        self.redraw_all();
    }

    pub(super) fn remove_hidden_hwnds(&mut self) -> Vec<HWND> {
        let mut to_destroy = Vec::new();
        let mut tx_notify = None;
        self.cards.retain(|c| {
            if c.phase == Phase::Hidden {
                to_destroy.push(c.hwnd);
                tx_notify = Some(c.tx.clone());
                false
            } else {
                true
            }
        });
        if self.cards.is_empty() && let Some(tx) = tx_notify {
            tx.send(AppEvent::SidebarMerged);
        }
        to_destroy
    }

    pub(super) fn handle_click(&mut self, hwnd: HWND, lp: LPARAM) {
        let Some(pos) = self.cards.iter().position(|c| c.hwnd == hwnd) else { return };
        let (x, y) = self.cards[pos].dip_at(lp);
        let Some((_, act)) = self.cards[pos].hits.iter().rev().find(|(r, _)| r.contains(x, y)).cloned() else { return };
        match act {
            CardAction::Close => self.cards[pos].begin_fold_into_pill(),
            CardAction::OpacityMinus => {
                self.layout.set_opacity(self.layout.clamped_opacity().saturating_sub(OPACITY_STEP));
                self.layout.save();
                self.redraw_all();
            }
            CardAction::OpacityPlus => {
                self.layout.set_opacity(self.layout.clamped_opacity().saturating_add(OPACITY_STEP));
                self.layout.save();
                self.redraw_all();
            }
            CardAction::OpacitySlider(track) => {
                self.set_opacity_from_x(track, x);
                self.layout.save();
            }
            CardAction::ToggleDone(id) => {
                let mut st = TodoStore::default();
                st.load(data_dir().join("todos.json"));
                let title = st.items.iter().find(|t| t.id == id).map(|t| t.text.clone()).unwrap_or_default();
                if st.toggle_by_id(id, remind::now()) == Some(true) {
                    let tx = self.cards[pos].tx.clone();
                    let op = self.layout.clamped_opacity();
                    self.cards[pos].start_trophy(title, op);
                    tx.send(AppEvent::TodoChanged);
                }
            }
            CardAction::ToggleSub(id, sub) => {
                let mut st = TodoStore::default();
                st.load(data_dir().join("todos.json"));
                st.toggle_subtask(id, sub);
                if let Some(updated) = st.items.into_iter().find(|t| t.id == id) {
                    self.cards[pos].todo = updated;
                    let tx = self.cards[pos].tx.clone();
                    self.redraw_all();
                    tx.send(AppEvent::TodoChanged);
                }
            }
        }
    }
}

pub(super) fn destroy_all(hwnds: Vec<HWND>) {
    for h in hwnds { unsafe { let _ = DestroyWindow(h); } }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo, pill_rect: RectI) {
    let items = kept::load::<Vec<Todo>>(&data_dir().join("todos.json"));
    let pinned: Vec<Todo> = items.iter().filter(|t| !t.done && t.pinned_paper).take(MAX_CARDS).cloned().collect();
    let valid_ids: Vec<u64> = items.iter().filter(|t| !t.done).map(|t| t.id).collect();
    let to_destroy = MANAGER.with(|cell| {
        let mut mgr = cell.borrow_mut();
        mgr.ensure_layout();
        mgr.layout.prune_missing(&valid_ids);
        let heights: Vec<f32> = pinned.iter().map(|t| card_dimensions(t, false).1).collect();
        let (work, s) = (work_rect_for(&monitor), monitor.scale.max(1.0));
        let (ww, wh) = (work.width() as f32 / s, work.height() as f32 / s);
        for c in &mut mgr.cards {
            if !pinned.iter().any(|t| t.id == c.todo_id) && !matches!(c.phase, Phase::Trophy | Phase::Folding) {
                c.begin_fold_into_pill();
            }
        }
        let total = pinned.len();
        for (idx, todo) in pinned.into_iter().enumerate() {
            let stack_pos = default_stack_pos(idx, &heights, PAPER_W, ww, wh);
            let layout_snap = mgr.layout.clone();
            if let Some(c) = mgr.cards.iter_mut().find(|c| c.todo_id == todo.id && !matches!(c.phase, Phase::Trophy | Phase::Folding)) {
                (c.cfg, c.monitor, c.pill_rect, c.todo) = (cfg.clone(), monitor.clone(), pill_rect, todo);
                let _ = c.visual.set_theme(cfg.active_theme());
                if c.phase == Phase::Open { c.place_for(&layout_snap, stack_pos); }
            } else if let Ok(hwnd) = create_hwnd() && let Ok(mut visual) = IslandVisual::new(dev, hwnd) {
                visual.content_from_island();
                let _ = visual.set_theme(cfg.active_theme());
                let mut host = StickyCardHost {
                    hwnd, todo_id: todo.id, visual, dev: dev.clone(), text: TextCache::default(),
                    tx: tx.clone(), cfg: cfg.clone(), monitor: monitor.clone(), pill_rect, todo,
                    phase: Phase::Hidden, celebrate_title: String::new(), celebrate_start_ms: 0,
                    paper_rect: RectI::default(), hwnd_rect: RectI::default(), surface_size: (0.0, 0.0),
                    drag: None, dragging_now: false, hits: Vec::new(),
                };
                host.open_from_pill(idx, total, &mgr.layout, stack_pos);
                mgr.cards.push(host);
            }
        }
        if !mgr.cards.is_empty() { mgr.redraw_all(); }
        mgr.remove_hidden_hwnds()
    });
    destroy_all(to_destroy);
}

pub fn celebrate_completion(title: String) {
    MANAGER.with(|cell| {
        if let Ok(mut mgr) = cell.try_borrow_mut() {
            let items = kept::load::<Vec<Todo>>(&data_dir().join("todos.json"));
            let pinned_ids: Vec<u64> = items.iter().filter(|t| !t.done && t.pinned_paper).map(|t| t.id).collect();
            let op = mgr.layout.clamped_opacity();
            if let Some(c) = mgr.cards.iter_mut().find(|c| !pinned_ids.contains(&c.todo_id) && c.phase == Phase::Open) {
                c.start_trophy(title, op);
            } else if pinned_ids.is_empty() && let Some(c) = mgr.cards.first_mut() {
                c.start_trophy(title, op);
            }
        }
    });
}

pub fn shutdown() {
    let to_destroy = MANAGER.with(|cell| cell.borrow_mut().cards.drain(..).map(|c| c.hwnd).collect());
    destroy_all(to_destroy);
}
