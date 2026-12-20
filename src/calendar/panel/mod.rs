//! The Calendar tab: the picked day and its reminders at the left, its month
//! at the right.

mod render;
mod rows;
#[cfg(test)]
mod tests;

use super::dates::{Day, Month, week_start};
use super::feeds;
use super::remind::{self, Reminders, when_text};
use super::words::{self, DAY_MIN};
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::ui::field::Field;
use crate::ui::glide::Request;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};
use render::NAMES_H;
use rows::GLYPH_BELL;

/// The day's column, and the space between it and the month (DIP).
pub(super) const DAY_W: f32 = 196.0;
const GAP: f32 = 18.0;
const HEAD_H: f32 = 26.0;
/// The mark on the closed island for one that was missed.
const MISSED: Rgba = Rgba(0xFF, 0xC4, 0x4D, 0xFF);
const WHEEL_NOTCH: i32 = 120;
/// The months the wheel glides through, counted from year 0.
pub(super) const FIRST_MONTH: i32 = 1990 * 12;
pub(super) const LAST_MONTH: i32 = 2060 * 12 + 11;
/// How often the time is looked at.
const TICK_MS: u32 = 1000;
/// The day itself and the box to write a reminder in.
const DAY_H: f32 = 64.0;
const WRITE_H: f32 = 30.0;

pub(super) fn month_number(m: Month) -> i32 {
    m.year * 12 + i32::from(m.month) - 1
}

pub(super) fn month_from(n: i32) -> Month {
    Month { year: n.div_euclid(12), month: n.rem_euclid(12) as u8 + 1 }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CalAction {
    /// Months forward (or back).
    Move(i32),
    Pick(Day),
    Today,
    /// Into the box for a new reminder.
    Write,
    /// The one at this time, with these words.
    Remove(i64, String),
}

pub struct CalendarPanel {
    pub(super) month: Month,
    pub(super) picked: Day,
    week_starts: u8,
    /// Wheel movement not yet worth a month.
    wheel: i32,
    /// Where the months are scrolled to while they glide (a month number with
    /// a fraction), the height of one month as drawn, and what a click asks
    /// of the glide.
    pub(super) month_pos: Option<f32>,
    pub(super) grid_h: f32,
    request: Option<Request>,
    pub(super) reminders: Reminders,
    pub(super) field: Field,
    /// Rows of the day's reminders scrolled past, and whether the wheel is
    /// over them.
    first: usize,
    over_day: bool,
    /// The day's column as drawn last.
    day_area: RectF,
    popups: Vec<PopupKind>,
}

impl CalendarPanel {
    /// Without reminders.
    pub(super) fn bare() -> Self {
        let today = Day::today();
        CalendarPanel {
            month: Month::of(today),
            picked: today,
            week_starts: 0,
            wheel: 0,
            month_pos: None,
            grid_h: 0.0,
            request: None,
            reminders: Reminders::default(),
            field: Field::default(),
            first: 0,
            over_day: false,
            day_area: RectF::default(),
            popups: Vec::new(),
        }
    }

    /// They are waited for from the start, whether the tab is opened or not.
    pub fn new(tx: &EventSender) -> Self {
        feeds::start(tx.clone());
        CalendarPanel { reminders: Reminders::load(data_dir().join("reminders.json"), Some(tx.clone())), ..Self::bare() }
    }

    /// Enter: the reminder is set, and its day shown. Otherwise the words
    /// stay, with what is missing below them.
    pub(super) fn set_reminder(&mut self, now: i64) {
        let Ok((what, at)) = words::read(&self.field.text, self.picked, now) else { return };
        if self.reminders.add(&what, at) {
            self.field.text.clear();
            let day = Day::from_number(at.div_euclid(DAY_MIN));
            self.go_to(day);
            let mine = self.reminders.on(day).iter().position(|r| r.at == at && r.what == what).unwrap_or(0);
            self.first = mine;
        }
    }

    fn say_due(&mut self, now: i64, sounds: &crate::config::SoundsCfg) -> bool {
        let due = self.reminders.take_due(now);
        if due.is_empty() {
            return false;
        }
        self.popups.extend(due.iter().map(|r| PopupKind::Reminder { what: r.what.clone(), when: when_text(r.at, now) }));
        crate::sound::start_alarm(crate::sound::AlertSource::Reminder, sounds);
        true
    }

    pub(super) fn go_to(&mut self, d: Day) {
        self.picked = d;
        self.month = Month::of(d);
        self.month_pos = None;
        self.request = Some(Request::Stop);
        // Those still to come are what matters (events come first).
        let events = feeds::on(d).len();
        self.first = if events > 0 { 0 } else { self.reminders.on(d).iter().position(|r| !r.said).unwrap_or(0) };
    }
}

impl Panel for CalendarPanel {
    fn id(&self) -> PanelId {
        PanelId::Calendar
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.week_starts = week_start();
        self.wheel = 0;
        self.go_to(Day::today());
        self.reminders.see();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.reminders.see();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let today = Day::today();
        let left = RectF { w: DAY_W, ..area };
        self.day_area = left;
        self.draw_day(p, RectF { h: DAY_H, ..left }, today);
        let write = RectF { y: left.y + left.h - WRITE_H, h: WRITE_H, ..left };
        let list = RectF { y: left.y + DAY_H, h: left.h - DAY_H - WRITE_H - 6.0, ..left };
        match self.understood(remind::now()) {
            Some((words, good)) => {
                let h = 18.0;
                self.draw_reminders(p, RectF { h: list.h - h, ..list }, hits);
                let color = if good { p.theme.accent } else { p.theme.subtext };
                p.text(
                    &words,
                    RectF { x: list.x + 4.0, y: write.y - h - 3.0, w: list.w - 4.0, h },
                    &TextStyle { size: 11.5, weight: 600, color, ..TextStyle::default() },
                );
            }
            None => self.draw_reminders(p, list, hits),
        }
        self.draw_write(p, write, hits);
        let right = RectF { x: area.x + DAY_W + GAP, w: area.w - DAY_W - GAP, ..area };
        self.grid_h = (right.h - HEAD_H - 2.0 - NAMES_H).max(1.0);
        if let Some(at) = self.month_pos {
            self.month = month_from(at.round() as i32);
        }
        self.draw_head(p, RectF { h: HEAD_H, ..right }, today, hits);
        self.draw_month(p, RectF { y: right.y + HEAD_H + 2.0, h: right.h - HEAD_H - 2.0, ..right }, today, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Cal(a) = a else { return false };
        match a {
            CalAction::Move(by) => {
                let slides = (FIRST_MONTH..=LAST_MONTH).contains(&month_number(self.month.moved(*by)));
                if slides && self.grid_h > 1.0 && crate::ui::hover::animations_on() {
                    // Glides there; a second press goes on from where the first is going.
                    self.request = Some(Request::By(*by as f32 * self.grid_h));
                } else {
                    self.month = self.month.moved(*by);
                    self.month_pos = None;
                    self.request = Some(Request::Stop);
                }
            }
            CalAction::Pick(d) => self.go_to(*d),
            CalAction::Today => self.go_to(Day::today()),
            CalAction::Write => self.field.focus(ctx.hwnd),
            CalAction::Remove(at, what) => self.reminders.remove(*at, what),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::ReminderDue => self.say_due(remind::now(), &ctx.cfg.sounds),
            AppEvent::SnoozeReminder { what, minutes } => self.reminders.add(what, remind::now() + i64::from(*minutes)),
            AppEvent::CalendarsChanged => true,
            AppEvent::EventSoon { what, at } => {
                if ctx.cfg.sounds.calendar_events {
                    crate::sound::play_once(&ctx.cfg.sounds.reminder_tone, &ctx.cfg.sounds.reminder_custom, ctx.cfg.sounds.volume);
                }
                self.popups.push(PopupKind::Reminder { what: what.clone(), when: when_text(*at, remind::now()) });
                true
            }
            _ => false,
        }
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => self.set_reminder(remind::now()),
            '\u{1b}' if self.field.text.is_empty() => self.field.release(),
            c => self.field.type_char(c),
        }
        true
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    /// One was said that the user may have missed.
    fn strip_indicator(&self) -> Option<StripIndicator> {
        self.reminders.unseen().then_some(StripIndicator { glyph: GLYPH_BELL, color: MISSED, badge: None })
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_day = self.day_area.contains(x, y);
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(TICK_MS)
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        if self.grid_h > 0.0 {
            self.month_pos = Some(FIRST_MONTH as f32 + offset / self.grid_h);
        }
    }

    fn glide_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// One notch, one month; touchpads send notches in small pieces. (Over the
    /// months the wheel glides instead, unless animations are off.)
    fn on_wheel(&mut self, delta: i32) -> bool {
        self.wheel += delta;
        let notches = self.wheel / WHEEL_NOTCH;
        self.wheel -= notches * WHEEL_NOTCH;
        if self.over_day {
            self.first = self.first.saturating_add_signed(-notches as isize);
            return notches != 0;
        }
        self.month = self.month.moved(-notches);
        self.month_pos = None;
        notches != 0
    }
}
