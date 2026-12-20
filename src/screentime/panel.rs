//! The Screen time tab: the week at the left, its apps at the right.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::render::{GAP, LEFT_W, MOST, PILL_H, ROW_H};
use super::watch::Counter;
use super::{Log, Used, week};
use crate::calendar::dates::Day;
use crate::clipboard::panel::{clear_confirmed, tick_ms};
use crate::config::data_dir;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::exe_icon;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

const TICK_MS: u32 = 5000;

#[derive(Clone, Debug, PartialEq)]
pub enum TimeAction {
    Day(i64),
    Today,
    Week,
    Clear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Shown {
    #[default]
    Today,
    Day(i64),
    Week,
}

pub struct TimePanel {
    counter: Option<Counter>,
    pub(super) log: Log,
    pub(super) shown: Shown,
    pub(super) icons: HashMap<String, Option<ID2D1Bitmap1>>,
    pub(super) scroll: f32,
    pub(super) clear_armed: Option<u64>,
}

impl TimePanel {
    pub fn new() -> Self {
        TimePanel { counter: Some(Counter::start(data_dir().join("screentime.json"))), ..Self::bare() }
    }

    pub(super) fn bare() -> Self {
        TimePanel { counter: None, log: Log::default(), shown: Shown::Today, icons: HashMap::new(), scroll: 0.0, clear_armed: None }
    }

    pub(super) fn days(&self, today: i64) -> RangeInclusive<i64> {
        match self.shown {
            Shown::Today => today..=today,
            Shown::Day(d) => d..=d,
            Shown::Week => week(today),
        }
    }

    fn read(&mut self, ctx: &Ctx) {
        let Some(c) = &self.counter else { return };
        self.log = c.log();
        for Used { name, .. } in self.log.apps(week(Day::today().number())).iter().take(MOST) {
            if !self.icons.contains_key(name) {
                let icon = self.log.exe(name).and_then(|exe| exe_icon(ctx.dev, exe).ok());
                self.icons.insert(name.clone(), icon);
            }
        }
    }
}

impl Panel for TimePanel {
    fn id(&self) -> PanelId {
        PanelId::ScreenTime
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.read(ctx);
        self.shown = Shown::Today;
        self.scroll = 0.0;
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.clear_armed = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let today = Day::today().number();
        if let Some(c) = &self.counter {
            self.log = c.log();
        }
        self.clear_armed = self.clear_armed.filter(|t| clear_confirmed(Some(*t), tick_ms()));
        let left = RectF { w: LEFT_W, ..area };
        self.draw_head(p, left, today, hits);
        self.draw_total(p, RectF { x: left.x + 2.0, y: left.y + PILL_H + 8.0, w: left.w - 2.0, ..left }, today);
        let top = PILL_H + 8.0 + if self.log.focus_total(self.days(today)) > 0 { 76.0 } else { 58.0 };
        self.draw_days(p, RectF { y: left.y + top, h: left.h - top, ..left }, today, hits);
        let x = area.x + LEFT_W + GAP;
        self.draw_apps(p, RectF { x, w: area.x + area.w - x, ..area }, today);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Time(a) = a else { return false };
        self.scroll = 0.0;
        match a {
            TimeAction::Today => self.shown = Shown::Today,
            TimeAction::Week => self.shown = Shown::Week,
            TimeAction::Day(d) if *d == Day::today().number() => self.shown = Shown::Today,
            TimeAction::Day(d) => self.shown = Shown::Day(*d),
            TimeAction::Clear if !clear_confirmed(self.clear_armed, tick_ms()) => self.clear_armed = Some(tick_ms()),
            TimeAction::Clear => {
                self.clear_armed = None;
                self.counter.iter().for_each(Counter::clear);
            }
        }
        self.read(ctx);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if let AppEvent::FocusLogged { day, ms } = e
            && let Some(c) = &self.counter
        {
            c.add_focus(*day, *ms);
            self.log = c.log();
            return true;
        }
        false
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(if self.clear_armed.is_some() { 500 } else { TICK_MS })
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * ROW_H;
        true
    }
}
