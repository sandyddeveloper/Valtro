//! Day-list row layout, event formatting, and vertical pagination helpers.

use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_METRICS, IDWriteTextLayout};

use super::super::dates::Day;
use super::super::ics::Event;
use super::super::remind::Reminder;
use super::super::words::DAY_MIN;
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::taskbar::clock::time_of;
use crate::ui::painter::{Painter, TextStyle};

pub(super) const ROW_H: f32 = 25.0;
pub(super) const REMOVE_W: f32 = 24.0;
const EVENT_SPARE: f32 = 2.0;
/// Four lines of a long one.
const WORDS_MOST: f32 = 64.0;

pub(super) const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_DONE: char = '\u{E73E}';

/// One line of the day's list.
pub(super) enum Item<'a> {
    /// An event of a followed calendar, in its colour.
    Event(Rgba, Event),
    Mine(&'a Reminder),
}

impl Item<'_> {
    /// All-day events first, then everything by time.
    pub(super) fn order(&self) -> (bool, i64) {
        match self {
            Item::Event(_, e) => (!e.all_day, e.start),
            Item::Mine(r) => (true, r.at),
        }
    }

    /// How it is laid out in a list `w` wide.
    pub(super) fn row(&self, p: &Painter, w: f32, day: Day) -> Row {
        match self {
            Item::Event(_, e) => Row::fit(p, &event_time(e, day), &e.title, w, EVENT_SPARE, &event_style(p)),
            Item::Mine(one) => Row::fit(p, &Row::time(one), &one.what, w, REMOVE_W, &Row::style(p, one)),
        }
    }
}

/// When an event is, as the day's list says it.
pub(super) fn event_time(e: &Event, day: Day) -> String {
    let midnight = day.number() * DAY_MIN;
    match () {
        _ if e.all_day => tr("All day").into(),
        _ if e.start < midnight => trf("Until {}", &[&time_of((e.end - midnight).clamp(0, DAY_MIN - 1) as u16)]),
        _ => time_of((e.start - midnight) as u16),
    }
}

fn event_style(p: &Painter) -> TextStyle {
    TextStyle { size: 12.0, weight: 600, color: p.theme.text, ..TextStyle::default() }
}

/// An event: its calendar's colour, when, and what; a long title goes below.
pub(super) fn draw_event(p: &mut Painter, r: RectF, colour: Rgba, e: &Event, day: Day, row: &Row) {
    let line = RectF { h: ROW_H, ..r };
    p.round_rect(RectF { x: r.x + 5.0, y: line.y + 6.0, w: 3.0, h: r.h - 12.0 }, 1.5, colour);
    let when = event_time(e, day);
    let bold = event_style(p);
    let tw = p.text_width(&when, &bold).ceil() + 1.0;
    p.text(&when, RectF { x: r.x + 20.0, w: tw, ..line }, &bold);
    if row.draw_words(p, r, bold.color) {
        return;
    }
    let x = r.x + 20.0 + tw + 7.0;
    p.text(&e.title, RectF { x, w: r.x + r.w - x, ..line }, &TextStyle { weight: 400, ellipsis: true, ..bold });
}

/// Which of the rows show from `first` on in `room`, as (first, how many).
/// When not all do, `more` is kept free for saying so.
pub(super) fn fitting(heights: &[f32], first: usize, room: f32, more: f32) -> (usize, usize) {
    if heights.iter().sum::<f32>() <= room {
        return (0, heights.len());
    }
    let fits = |h: &mut f32, row: &f32| {
        *h += row;
        (*h <= room - more).then_some(())
    };
    // The last page is full.
    let last = heights.iter().rev().scan(0.0, fits).count().max(1);
    let first = first.min(heights.len() - last);
    (first, heights[first..].iter().scan(0.0, fits).count().max(1))
}

/// A line of the day's list: on one line, or its words below the time.
pub(super) struct Row {
    pub(super) h: f32,
    lines: Option<IDWriteTextLayout>,
}

impl Row {
    fn time(one: &Reminder) -> String {
        time_of(one.at.rem_euclid(DAY_MIN) as u16)
    }

    fn style(p: &Painter, one: &Reminder) -> TextStyle {
        TextStyle { size: 12.0, weight: 600, color: if one.said { p.theme.subtext } else { p.theme.text }, ..TextStyle::default() }
    }

    /// `spare` is what is kept free at the end of the first line.
    fn fit(p: &Painter, when: &str, words: &str, w: f32, spare: f32, bold: &TextStyle) -> Row {
        let soft = TextStyle { weight: 400, ..*bold };
        let used = p.text_width(when, bold) + p.text_width(words, &soft);
        let lines = (used + 28.0 + spare > w).then(|| p.lines(words, w - 24.0, &soft)).flatten();
        let mut m = DWRITE_TEXT_METRICS::default();
        match lines {
            Some(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => Row { h: ROW_H + m.height.min(WORDS_MOST) + 1.0, lines: Some(l) },
            _ => Row { h: ROW_H, lines: None },
        }
    }

    pub(super) fn draw(&self, p: &mut Painter, r: RectF, one: &Reminder) {
        let theme = p.theme.clone();
        let line = RectF { h: ROW_H, ..r };
        let (glyph, color) = if one.said { (GLYPH_DONE, theme.subtext) } else { (GLYPH_BELL, theme.accent) };
        p.icon(glyph, RectF { w: 14.0, ..line }, 11.0, color);
        let (time, at) = (Self::style(p, one), Self::time(one));
        let tw = p.text_width(&at, &time).ceil() + 1.0;
        p.text(&at, RectF { x: r.x + 20.0, w: tw, ..line }, &time);
        if !self.draw_words(p, r, time.color) {
            let x = r.x + 20.0 + tw + 7.0;
            p.text(&one.what, RectF { x, w: r.x + r.w - REMOVE_W - x, ..line }, &TextStyle { weight: 400, ..time });
        }
    }

    /// The words below the time; false when they go beside it.
    fn draw_words(&self, p: &mut Painter, r: RectF, color: Rgba) -> bool {
        let Some(l) = &self.lines else { return false };
        p.push_clip(RectF { y: r.y + ROW_H - 4.0, h: r.h - ROW_H + 3.0, ..r });
        p.draw_lines(l, r.x + 20.0, r.y + ROW_H - 4.0, color);
        p.pop_clip();
        true
    }
}

/// Black or white, whichever reads better on the accent.
pub(super) fn on_accent(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if light > 140.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}
