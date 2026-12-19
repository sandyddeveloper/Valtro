use super::super::ics::Event;
use super::rows::{Item, ROW_H, event_time, fitting, on_accent};
use super::*;
use crate::taskbar::clock::time_of;

#[test]
fn an_event_says_when_it_is_on_the_day_shown() {
    let d = Day { year: 2026, month: 12, day: 10 };
    let midnight = d.number() * DAY_MIN;
    let ev = |start: i64, end: i64, all_day| Event { title: "".into(), start, end, all_day };
    assert_eq!(event_time(&ev(midnight, midnight + DAY_MIN, true), d), "All day");
    assert_eq!(event_time(&ev(midnight + 570, midnight + 600, false), d), time_of(570));
    assert_eq!(event_time(&ev(midnight - 60, midnight + 90, false), d), format!("Until {}", time_of(90)));
}

#[test]
fn a_long_event_title_goes_on_below_its_time() {
    let e = |title: &str| Item::Event(Rgba(0, 0, 0, 0xFF), Event { title: title.into(), start: 600, end: 660, all_day: false });
    let mut heights = Vec::new();
    crate::ui::painter::shot::take("event-rows", 196, 60, |p| {
        heights = ["Stand-up", "Assignment 2: compare two sorting algorithms"]
            .map(|t| e(t).row(p, DAY_W, Day::from_number(0)).h)
            .to_vec();
    });
    assert_eq!(heights[0], ROW_H);
    assert!(heights[1] > ROW_H + 20.0, "{heights:?}");
}

#[test]
fn the_wheel_moves_whole_months_and_collects_small_steps() {
    let mut c = CalendarPanel::bare();
    c.month = Month { year: 2026, month: 12 };
    assert!(c.on_wheel(-120));
    assert_eq!(c.month, Month { year: 2027, month: 1 });
    assert!(!c.on_wheel(60));
    assert!(c.on_wheel(60));
    assert_eq!(c.month, Month { year: 2026, month: 12 });
}

#[test]
fn months_are_counted_and_named_back() {
    for (y, m) in [(1990, 1), (2026, 12), (2060, 12)] {
        let month = Month { year: y, month: m };
        assert_eq!(month_from(month_number(month)), month);
    }
    assert_eq!(month_number(Month { year: 2027, month: 1 }), month_number(Month { year: 2026, month: 12 }) + 1);
}

#[test]
fn a_month_that_glides_is_named_by_the_nearest() {
    let mut c = CalendarPanel::bare();
    c.grid_h = 100.0;
    c.set_scroll((month_number(Month { year: 2026, month: 12 }) - FIRST_MONTH) as f32 * 100.0 + 60.0);
    assert_eq!(month_from(c.month_pos.unwrap().round() as i32), Month { year: 2027, month: 1 });
}

#[test]
fn picking_a_neighbouring_months_day_goes_there() {
    let mut c = CalendarPanel::bare();
    c.go_to(Day { year: 2027, month: 1, day: 2 });
    assert_eq!((c.month, c.picked.day), (Month { year: 2027, month: 1 }, 2));
}

#[test]
fn a_reminder_goes_to_its_day_and_words_without_a_time_stay() {
    let now = 20_794 * DAY_MIN + 14 * 60;
    let mut c = CalendarPanel::bare();
    c.picked = Day::from_number(20_794);
    c.field.text = "call mum".into();
    c.set_reminder(now);
    assert_eq!(c.field.text, "call mum");
    c.field.text = "call mum tomorrow 6pm".into();
    c.set_reminder(now);
    assert_eq!((c.field.text.as_str(), c.picked.number()), ("", 20_795));
    assert_eq!(c.reminders.on(c.picked).len(), 1);
}

#[test]
fn a_full_day_scrolls_to_its_last_reminder_and_no_further() {
    assert_eq!(fitting(&[25.0, 25.0], 5, 100.0, 15.0), (0, 2));
    let many = [25.0; 7];
    assert_eq!(fitting(&many, 0, 100.0, 15.0), (0, 3));
    assert_eq!(fitting(&many, 2, 100.0, 15.0), (2, 3));
    assert_eq!(fitting(&many, 99, 100.0, 15.0), (4, 3));
    // Long ones: at least one always shows.
    assert_eq!(fitting(&[25.0, 89.0, 25.0], 1, 80.0, 15.0), (1, 1));
}

#[test]
fn numbers_stay_readable_on_any_accent() {
    assert_eq!(on_accent(Rgba(0x2B, 0xE4, 0xEA, 0xFF)).0, 0x10);
    assert_eq!(on_accent(Rgba(0x10, 0x20, 0x90, 0xFF)).0, 0xFF);
}

/// Its other looks: typing with a full day, and an empty day.
#[test]
#[ignore = "pictures to look at"]
fn look_calendar() {
    let small = std::env::var("NP_WIDTH").is_ok_and(|w| w == "520");
    let mut c = CalendarPanel::bare();
    let today = Day::today().number() * DAY_MIN;
    c.reminders.add("Ask the landlord about the broken window in the kitchen", today + 2 * DAY_MIN + 600);
    if small {
        c.picked = Day::from_number(Day::today().number() + 2);
        c.field = Field::typed("");
    } else {
        for (i, what) in ["Stretch", "Ask the landlord about the broken window", "Water the plants", "Call Mum", "Read", "Sleep"]
            .iter()
            .enumerate()
        {
            c.reminders.add(what, today + i as i64 * 60);
        }
        c.reminders.take_due(today + 100);
        c.field = Field::typed("ask about the broken window in the kitchen tomorrow at 18:30");
    }
    crate::ui::painter::shot::tab(PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
}

#[test]
#[ignore = "pictures to look at"]
fn look_calendar_with_events() {
    let mut c = CalendarPanel::bare();
    let today = Day::today().number() * DAY_MIN;
    c.reminders.add("Call Mum", today + 18 * 60);
    let ev = |title: &str, start: i64, len: i64, all_day| Event { title: title.into(), start, end: start + len, all_day };
    feeds::pretend(
        &["Work", "Todoist"],
        vec![
            (0, ev("Stand-up", today + 9 * 60 + 30, 15, false)),
            (0, ev("Design review with the whole team", today + 14 * 60, 60, false)),
            (1, ev("Pay rent", today, DAY_MIN, true)),
            (0, ev("Sync", today + 3 * DAY_MIN + 600, 30, false)),
            (1, ev("Groceries", today + 3 * DAY_MIN, DAY_MIN, true)),
        ],
    );
    crate::ui::painter::shot::tab_as("tab-calendar-events", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
}

/// A reminder being typed, letter by letter, and then set.
#[test]
#[ignore = "for scripts/film.py"]
fn film_calendar() {
    use crate::ui::painter::shot;
    let text = "call mum tomorrow 6pm";
    let mut c = CalendarPanel::bare();
    for i in 0..=text.len() {
        c.field = Field::typed(&text[..i]);
        shot::tab_as(&format!("film-calendar-{i:03}"), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }
    c.set_reminder(remind::now());
    shot::tab_as(&format!("film-calendar-{:03}", text.len() + 1), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_calendar() {
    let mut c = CalendarPanel::bare();
    let today = Day::today().number() * DAY_MIN;
    for (what, day, hour) in
        [("Water the plants", 0, 19), ("Call Mum", 0, 21), ("Dentist", 3, 10), ("Hand in the report", 8, 9), ("Film night", 12, 20)]
    {
        c.reminders.add(what, today + day * DAY_MIN + hour * 60);
    }
    crate::ui::painter::shot::tab(PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
}
