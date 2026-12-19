use super::*;

/// A Monday, 14:05.
const TODAY: Day = Day { year: 2026, month: 12, day: 7 };

fn now() -> i64 {
    TODAY.number() * DAY_MIN + 14 * 60 + 5
}

/// What, days from today, and the time.
fn got(text: &str) -> (String, i64, String) {
    on(text, TODAY)
}

fn on(text: &str, picked: Day) -> (String, i64, String) {
    let (what, at) = read(text, picked, now()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    let m = at.rem_euclid(DAY_MIN);
    (what, at.div_euclid(DAY_MIN) - TODAY.number(), format!("{}:{:02}", m / 60, m % 60))
}

fn is(what: &str, days: i64, time: &str) -> (String, i64, String) {
    (what.into(), days, time.into())
}

#[test]
fn a_time_anywhere_in_the_words() {
    assert_eq!(got("call mum 6pm"), is("Call mum", 0, "18:00"));
    assert_eq!(got("6:30 pm call mum"), is("Call mum", 0, "18:30"));
    assert_eq!(got("remind me to call Mum at 18:30"), is("Call Mum", 0, "18:30"));
    assert_eq!(got("Take the cake out @5"), is("Take the cake out", 0, "17:00"));
    assert_eq!(got("lunch 12pm"), is("Lunch", 1, "12:00"));
    assert_eq!(got("new year midnight"), is("New year", 1, "0:00"));
    assert_eq!(got("pills, 8.15 p.m."), is("Pills", 0, "20:15"));
    assert_eq!(got("6pm"), is("Reminder", 0, "18:00"));
}

#[test]
fn a_time_that_is_over_means_tomorrow_unless_today_was_said() {
    assert_eq!(got("stretch 9am"), is("Stretch", 1, "9:00"));
    assert_eq!(read("stretch today 9am", TODAY, now()), Err(Why::Past));
}

#[test]
fn without_am_or_pm_the_next_one_is_meant() {
    assert_eq!(got("tea at 3"), is("Tea", 0, "15:00"));
    assert_eq!(got("tea at 1"), is("Tea", 1, "13:00"));
    assert_eq!(got("tea at 2:30"), is("Tea", 0, "14:30"));
    assert_eq!(got("run tomorrow at 8"), is("Run", 1, "8:00"));
    assert_eq!(got("dinner tomorrow at 6"), is("Dinner", 1, "18:00"));
    assert_eq!(got("run tomorrow 06:30"), is("Run", 1, "6:30"));
    assert_eq!(got("film tonight at 9"), is("Film", 0, "21:00"));
}

#[test]
fn days_by_name_and_by_date() {
    assert_eq!(got("dentist tomorrow 10am"), is("Dentist", 1, "10:00"));
    assert_eq!(got("dentist on friday at 10"), is("Dentist", 4, "10:00"));
    assert_eq!(got("meeting fri 3pm"), is("Meeting", 4, "15:00"));
    assert_eq!(got("3pm wed meeting"), is("Meeting", 2, "15:00"));
    assert_eq!(got("bins next monday"), is("Bins", 7, "9:00"));
    assert_eq!(got("Mira's birthday 12 dec"), is("Mira's birthday", 5, "9:00"));
    assert_eq!(got("Mira's birthday Jan 3rd 8pm"), is("Mira's birthday", 27, "20:00"));
    assert_eq!(got("feed the cat tonight"), is("Feed the cat", 0, "20:00"));
    assert_eq!(read("taxes feb 31 9am", TODAY, now()).map(|r| r.1.div_euclid(DAY_MIN) - TODAY.number()), Ok(1));
}

#[test]
fn so_long_from_now() {
    assert_eq!(got("tea in 10 minutes"), is("Tea", 0, "14:15"));
    assert_eq!(got("in 2h call back"), is("Call back", 0, "16:05"));
    assert_eq!(got("walk in half an hour"), is("Walk", 0, "14:35"));
    assert_eq!(got("walk in an hour"), is("Walk", 0, "15:05"));
    assert_eq!(got("renew in 3 days at 5pm"), is("Renew", 3, "17:00"));
    assert_eq!(got("look in the attic 5pm"), is("Look in the attic", 0, "17:00"));
}

#[test]
fn the_picked_day_counts_when_none_is_named() {
    let friday = Day { day: 11, ..TODAY };
    assert_eq!(on("call mum 6pm", friday), is("Call mum", 4, "18:00"));
    assert_eq!(on("call mum", friday), is("Call mum", 4, "9:00"));
    assert_eq!(on("call mum tomorrow 6pm", friday), is("Call mum", 1, "18:00"));
    // A day that is over is no day for a reminder.
    assert_eq!(on("call mum 6pm", Day { day: 1, ..TODAY }), is("Call mum", 0, "18:00"));
}

#[test]
fn ordinary_words_and_numbers_stay_words() {
    assert_eq!(got("buy sun cream 6pm"), is("Buy sun cream", 0, "18:00"));
    assert_eq!(got("pay 6.30 for 2 tickets at 5pm"), is("Pay 6.30 for 2 tickets", 0, "17:00"));
    assert_eq!(got("meet at 5 Park Street 6pm"), is("Meet at 5 Park Street", 0, "18:00"));
    assert_eq!(got("মাকে ফোন 6pm"), is("মাকে ফোন", 0, "18:00"));
}

#[test]
fn without_a_time_there_is_none() {
    for t in ["", "call mum", "call mum today", "call 12 people", "at", "in", "25:00", "13pm", "in 0 minutes", "ß 6", "@"] {
        assert_eq!(read(t, TODAY, now()), Err(Why::NoTime), "{t}");
    }
}
