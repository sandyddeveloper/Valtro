use std::collections::HashSet;
use std::time::Instant;

use super::store::{COLOURS, LONGEST_LINK, MOST_FEEDS, State, apply, drop_feed, free_colour, room_for, touches};
use super::sync::{due, fetch};
use super::*;

#[test]
#[ignore = "fetches Google's public holiday calendar"]
fn live_a_public_google_calendar_reads() {
    let link = normal_link("https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics").unwrap();
    let t = Instant::now();
    let (name, events) = fetch(&link).expect("read");
    println!(
        "name given: {}, events: {}, all day: {}, took {} ms",
        name.is_some(),
        events.len(),
        events.iter().filter(|e| e.all_day).count(),
        t.elapsed().as_millis()
    );
    assert!(!events.is_empty() && events.iter().all(|e| e.all_day && e.end > e.start));
    assert!(matches!(fetch("https://calendar.google.com/"), Err(Check::NotCalendar | Check::NoAnswer)));
}

#[test]
fn only_web_links_are_taken_and_webcal_is_https() {
    assert_eq!(normal_link("  webcal://p01.calendar.example.com/a.ics "), Some("https://p01.calendar.example.com/a.ics".into()));
    assert_eq!(
        normal_link("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").as_deref(),
        Some("https://calendar.google.com/calendar/ical/x/private-y/basic.ics")
    );
    assert_eq!(normal_link("HTTPS://Example.com/x").as_deref(), Some("https://Example.com/x"));
    for bad in ["", "http://example.com/a.ics", "file:///C:/x.ics", "https://", "https:///x", "call mum at 6", "https://a b.com", "javascript:alert(1)"] {
        assert_eq!(normal_link(bad), None, "{bad}");
    }
    assert_eq!(normal_link(&format!("https://e.com/{}", "a".repeat(LONGEST_LINK))), None);
}

#[test]
fn a_calendar_without_a_name_is_named_after_where_it_comes_from() {
    assert_eq!(name_from_link("https://calendar.google.com/calendar/ical/x/basic.ics"), "Google Calendar");
    assert_eq!(name_from_link("https://outlook.live.com/owa/calendar/x/calendar.ics"), "Outlook");
    assert_eq!(name_from_link("https://outlook.office365.com/owa/calendar/x/calendar.ics"), "Outlook");
    assert_eq!(name_from_link("https://ext.todoist.com/export/ical/todoist?user_id=1"), "Todoist");
    assert_eq!(name_from_link("https://example.org/cal.ics"), "Calendar");
}

fn ev(start: i64, all_day: bool) -> Event {
    Event { title: format!("e{start}").into(), start, end: start + 30, all_day }
}

#[test]
fn the_note_comes_within_ten_minutes_of_the_start_and_only_once() {
    let events = [ev(1000, false), ev(1005, false), ev(1011, false), ev(990, false), ev(1003, true)];
    let mut noted = HashSet::new();
    let first: Vec<i64> = due(&events, 1000, &noted).iter().map(|e| e.start).collect();
    assert_eq!(first, [1005], "not one already begun, too far off or all day");
    noted.insert((1005, "e1005".into()));
    assert!(due(&events, 1000, &noted).is_empty(), "noted once");
    let later: Vec<i64> = due(&events, 1001, &noted).iter().map(|e| e.start).collect();
    assert_eq!(later, [1011], "now 10 minutes away");
}

#[test]
fn an_event_is_on_every_day_it_touches() {
    use crate::calendar::words::DAY_MIN;
    let d = Day { year: 2026, month: 12, day: 10 };
    let midnight = d.number() * DAY_MIN;
    assert!(touches(midnight + 600, midnight + 660, d));
    assert!(!touches(midnight + DAY_MIN, midnight + DAY_MIN + 60, d), "the next day's");
    assert!(!touches(midnight - DAY_MIN, midnight, d), "yesterday's all-day event ends at midnight");
    assert!(touches(midnight - 60, midnight + 60, d), "over midnight");
    assert!(touches(midnight, midnight, d), "no length at all");
}

fn followed(id: u64, link: &str) -> Feed {
    Feed { id, name: format!("f{id}"), link: link.into(), colour: COLOURS[id as usize % COLOURS.len()], colour_index: id as usize, count: None }
}

fn three() -> State {
    State {
        loaded: true,
        feeds: vec![followed(1, "https://a.com/1"), followed(2, "https://a.com/2"), followed(3, "https://a.com/3")],
        events: Vec::new(),
        check: Check::Idle,
    }
}

fn ids_of(s: &State) -> Vec<(u64, i64)> {
    s.events.iter().map(|(id, e)| (*id, e.start)).collect()
}

#[test]
fn a_calendar_removed_while_fetching_takes_no_one_elses_events() {
    let mut s = three();
    let fetched = vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))];
    drop_feed(&mut s, 1);
    apply(&mut s, fetched);
    assert_eq!(ids_of(&s), [(1, 10), (3, 30)]);
    assert_eq!(s.feeds.iter().map(|f| f.count).collect::<Vec<_>>(), [Some(1), Some(1)]);
}

#[test]
fn a_calendar_that_cant_be_read_keeps_its_last_events() {
    let mut s = three();
    apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false), ev(21, false)]))]);
    apply(&mut s, vec![(1, Err(Check::NoAnswer)), (2, Ok(vec![ev(22, false)]))]);
    assert_eq!(ids_of(&s), [(1, 10), (2, 22)]);
    assert_eq!(s.feeds[0].count, Some(1), "still the last count");
}

#[test]
fn removing_a_calendar_leaves_the_others_events() {
    let mut s = three();
    apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))]);
    drop_feed(&mut s, 0);
    assert_eq!(ids_of(&s), [(2, 20), (3, 30)]);
    drop_feed(&mut s, 9);
    assert_eq!(s.feeds.len(), 2, "no such calendar: nothing happens");
}

#[test]
fn the_same_link_twice_or_one_too_many_is_refused() {
    let s = three();
    assert_eq!(room_for(&s.feeds, "https://a.com/2"), Err(Check::Already));
    assert_eq!(room_for(&s.feeds, "https://a.com/4"), Ok(()));
    let full: Vec<Feed> = (0..MOST_FEEDS as u64).map(|i| followed(i, &format!("https://b.com/{i}"))).collect();
    assert_eq!(room_for(&full, "https://a.com/4"), Err(Check::TooMany));
}

#[test]
fn a_calendars_secret_link_is_never_printed() {
    let f = followed(1, "https://calendar.google.com/private-secret123/basic.ics");
    let shown = format!("{f:?}");
    assert!(!shown.contains("secret123") && shown.contains("f1"), "{shown}");
}

#[test]
fn each_calendar_gets_a_colour_of_its_own() {
    let feed = |c: usize| Feed { id: c as u64, name: String::new(), link: String::new(), colour: COLOURS[c], colour_index: c, count: None };
    assert_eq!(free_colour(&[]), 0);
    assert_eq!(free_colour(&[feed(0), feed(2)]), 1);
    let all: Vec<Feed> = (0..COLOURS.len()).map(feed).collect();
    assert_eq!(free_colour(&all), 0);
}
