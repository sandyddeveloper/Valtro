//! The Calendar tab: the picked day and its reminders at the left, its month
//! at the right.

mod extras;
mod render;
mod rows;
#[cfg(test)]
mod tests;

pub use extras::{AddMode, CalAction};
use super::custom_days;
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
use crate::ui::painter::Painter;
use rows::GLYPH_BELL;

/// The day's column, and the space between it and the month (DIP).
pub(super) const DAY_W: f32 = 196.0;
pub(super) const GAP: f32 = 18.0;
pub(super) const HEAD_H: f32 = 26.0;
/// The mark on the closed island for one that was missed.
const MISSED: Rgba = Rgba(0xFF, 0xC4, 0x4D, 0xFF);
const WHEEL_NOTCH: i32 = 120;
/// The months the wheel glides through, counted from year 0.
pub(super) const FIRST_MONTH: i32 = 1990 * 12;
pub(super) const LAST_MONTH: i32 = 2060 * 12 + 11;
/// How often the time is looked at.
const TICK_MS: u32 = 1000;
/// The day itself and the box to write a reminder in.
pub(super) const DAY_H: f32 = 64.0;
pub(super) const WRITE_H: f32 = 30.0;

pub(super) fn month_number(m: Month) -> i32 {
    m.year * 12 + i32::from(m.month) - 1
}

pub(super) fn month_from(n: i32) -> Month {
    Month { year: n.div_euclid(12), month: n.rem_euclid(12) as u8 + 1 }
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
    pub(super) add_mode: AddMode,
    /// Rows of the day's reminders scrolled past, and whether the wheel is
    /// over them.
    first: usize,
    over_day: bool,
    /// The day's column as drawn last.
    pub(super) day_area: RectF,
    pub(super) show_holidays: bool,
    pub(super) show_moon_phases: bool,
    pub(super) show_special_days: bool,
    pub(super) country: String,
    popups: Vec<PopupKind>,
}

impl CalendarPanel {
    /// Without reminders.
    pub(super) fn bare() -> Self {
        let today = Day::today();
        CalendarPanel {
            month: Month::of(today), picked: today, week_starts: 0, wheel: 0, month_pos: None, grid_h: 0.0,
            request: None, reminders: Reminders::default(), field: Field::default(), add_mode: AddMode::default(),
            first: 0, over_day: false, day_area: RectF::default(), show_holidays: true, show_moon_phases: true,
            show_special_days: true, country: super::holidays::resolve_country(""), popups: Vec::new(),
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
        if let Some(kind) = self.add_mode.custom_kind() {
            if custom_days::add(self.picked.month, self.picked.day, &self.field.text, kind).is_some() {
                self.field.text.clear();
                self.add_mode = AddMode::Reminder;
            }
            return;
        }
        let Ok((what, at)) = words::read(&self.field.text, self.picked, now) else { return };
        if self.reminders.add(&what, at) {
            self.field.text.clear();
            let day = Day::from_number(at.div_euclid(DAY_MIN));
            self.go_to(day);
            self.first = self.reminders.on(day).iter().position(|r| r.at == at && r.what == what).unwrap_or(0);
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

    pub(super) fn sync_calendar_cfg(&mut self, ctx: &Ctx) {
        let c = &ctx.cfg.calendar;
        self.show_holidays = c.show_holidays;
        self.show_moon_phases = c.show_moon_phases;
        self.show_special_days = c.show_special_days;
        self.country = super::holidays::resolve_country(&c.holiday_country);
        if c.show_holidays {
            super::holidays::ensure_loaded(&c.holiday_country, ctx.tx);
        }
    }
}

impl Panel for CalendarPanel {
    fn id(&self) -> PanelId {
        PanelId::Calendar
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.sync_calendar_cfg(ctx);
        self.week_starts = week_start();
        self.wheel = 0;
        self.go_to(Day::today());
        self.reminders.see();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.add_mode = AddMode::Reminder;
        self.reminders.see();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        extras::draw_panel(self, p, area, hits);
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
            CalAction::ToggleAddMode(m) => {
                self.add_mode = if self.add_mode == *m { AddMode::Reminder } else { *m };
                self.field.focus(ctx.hwnd);
            }
            CalAction::Remove(at, what) => self.reminders.remove(*at, what),
            CalAction::RemoveCustom(id) => { custom_days::remove(*id); }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::ConfigChanged => { self.sync_calendar_cfg(ctx); true }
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
            '\u{1b}' if self.field.text.is_empty() => {
                self.add_mode = AddMode::Reminder;
                self.field.release();
            }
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
