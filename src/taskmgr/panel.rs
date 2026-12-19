//! The task manager panel: machine totals with sparklines, the top apps,
//! and End task (polite close first, force only when offered).

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetTickCount64;

use super::calc::{AppRow, ProcId};
use super::endtask::{self, EndEvent, EndState, FORCE_AFTER_MS, end_step};
use super::metrics::Histories;
use super::render::WHEEL_STEP;
use super::sampler::{Sampler, SystemSample};
use crate::config::SortBy;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::exe_icon;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

/// User interactions emitted by the Task Manager panel.
#[derive(Clone, Debug, PartialEq)]
pub enum TaskAction {
    SortBy(SortBy),
    End(String),
    ConfirmEnd,
    ForceEnd,
    Cancel,
    OpenTaskManager,
    /// The search box was clicked.
    Find,
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Dynamic Island panel displaying live machine metrics and process rows.
pub struct TaskPanel {
    sampler: Option<Sampler>,
    pub(super) sample: Option<SystemSample>,
    pub(super) hist: Histories,
    pub(super) sort: Option<SortBy>,
    pub(super) icons: HashMap<String, Option<ID2D1Bitmap1>>,
    pub(super) end: EndState,
    end_procs: Vec<ProcId>,
    /// How far the list is scrolled (DIP): the wheel scrolls it when it is
    /// longer than the island.
    pub(super) scroll: f32,
    /// Typed to find an app among all of them, not only the top ones (#22).
    pub(super) find: Field,
}

impl Default for TaskPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskPanel {
    pub fn new() -> TaskPanel {
        TaskPanel {
            sampler: None,
            sample: None,
            hist: Histories::default(),
            sort: None,
            icons: HashMap::new(),
            end: EndState::Idle,
            end_procs: Vec::new(),
            scroll: 0.0,
            find: Field::default(),
        }
    }

    fn take_sample(&mut self, s: &SystemSample, ctx: &Ctx) {
        self.hist.record(s);
        for path in s.apps.iter().filter_map(|r| r.exe_path.as_ref()) {
            if !self.icons.contains_key(path) {
                self.icons.insert(path.clone(), exe_icon(ctx.dev, path).ok());
            }
        }
        self.sample = Some(s.clone());
        self.advance_end();
    }

    /// Moves End task along once per sample: finished, or time to offer force.
    fn advance_end(&mut self) {
        let ev = match &self.end {
            EndState::Closing { .. } | EndState::OfferForce { .. } if !endtask::any_alive(&self.end_procs) => {
                EndEvent::AllExited
            }
            _ => EndEvent::Tick,
        };
        self.end = end_step(&self.end, ev, now_ms());
    }

    fn row(&self, key: &str) -> Option<&AppRow> {
        self.sample.as_ref()?.apps.iter().find(|r| r.key == key)
    }

    fn act(&mut self, a: &TaskAction) {
        let now = now_ms();
        match a {
            TaskAction::SortBy(s) => {
                self.sort = Some(*s);
                if let Some(smp) = &self.sampler {
                    smp.set_sort(*s);
                }
            }
            TaskAction::End(key) => {
                self.end_procs = self.row(key).map(|r| r.procs.clone()).unwrap_or_default();
                self.end = end_step(&self.end, EndEvent::Request(key.clone()), now);
            }
            TaskAction::ConfirmEnd => {
                self.end = end_step(&self.end, EndEvent::Confirm, now);
                if endtask::polite_close(&self.end_procs) == 0 {
                    // No window to ask: offer Force end straight away.
                    self.end = end_step(&self.end, EndEvent::Tick, now + FORCE_AFTER_MS);
                }
            }
            TaskAction::ForceEnd => {
                endtask::force_end(&self.end_procs);
                self.end = end_step(&self.end, EndEvent::Force, now);
            }
            TaskAction::Cancel => self.end = end_step(&self.end, EndEvent::Cancel, now),
            TaskAction::OpenTaskManager => endtask::open_task_manager(),
            TaskAction::Find => {}
        }
    }

    /// The search changed: the sampler looks again.
    fn search(&mut self) {
        self.scroll = 0.0;
        if let Some(s) = &self.sampler {
            s.find(&self.find.text);
        }
    }
}

impl Panel for TaskPanel {
    fn id(&self) -> PanelId {
        PanelId::TaskMgr
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let cfg = &ctx.cfg.taskmgr;
        let sort = *self.sort.get_or_insert(cfg.sort);
        if self.sampler.is_none() {
            self.sampler = Some(Sampler::start(ctx.tx.clone(), cfg.rows.max(1), sort));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.find.release();
        self.find.text.clear();
        if let Some(s) = self.sampler.take() {
            s.stop();
        }
        if !matches!(self.end, EndState::Closing { .. }) {
            self.end = EndState::Idle;
        }
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let Some(s) = self.sample.clone() else {
            return self.draw_measuring(p, area);
        };
        self.draw_loaded(p, area, &s, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        match a {
            Action::Task(TaskAction::Find) => {
                self.find.focus(ctx.hwnd);
                true
            }
            Action::Task(t) => {
                self.act(t);
                true
            }
            _ => false,
        }
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.find.active() {
            return false;
        }
        match c {
            // Esc empties the box, then lets go of it.
            '\u{1b}' if self.find.text.is_empty() => self.find.release(),
            '\u{1b}' => self.find.text.clear(),
            '\r' => {}
            c => self.find.type_char(c),
        }
        self.search();
        true
    }

    fn holds_open(&self) -> bool {
        self.find.has_keyboard()
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        self.scroll = offset;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        // `draw` keeps it inside the list.
        self.scroll = (self.scroll - delta as f32 / 120.0 * WHEEL_STEP).max(0.0);
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::TaskSample(s) if self.sampler.is_some() => {
                self.take_sample(s, ctx);
                true
            }
            _ => false,
        }
    }
}
