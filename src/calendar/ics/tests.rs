use super::*;
use crate::calendar::dates::Day;

const DAY: i64 = 24 * 60;

fn utc_is_local(t: DateTime<Utc>) -> NaiveDateTime {
    t.naive_utc()
}

fn day(y: i32, m: u8, d: u8) -> i64 {
    Day { year: y, month: m, day: d }.number() * DAY
}

fn cal(events: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n{events}END:VCALENDAR\r\n")
}

fn all(text: &str) -> Vec<Event> {
    read(text, day(2026, 1, 1), day(2027, 12, 31), &utc_is_local).expect("a calendar")
}

#[test]
fn a_web_page_is_no_calendar() {
    assert_eq!(read("<!DOCTYPE html><html>Sign in</html>", 0, DAY, &utc_is_local), None);
    assert_eq!(read("", 0, DAY, &utc_is_local), None);
    assert_eq!(read(&cal(""), 0, DAY, &utc_is_local), Some(vec![]));
}

#[test]
fn the_calendar_says_its_name() {
    assert_eq!(name(&cal("X-WR-CALNAME:Work\r\n")).as_deref(), Some("Work"));
    assert_eq!(name(&cal("X-WR-CALNAME: \r\n")), None);
    assert_eq!(name(&cal("")), None);
}

#[test]
fn a_meeting_comes_out_in_local_time() {
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Stand-up\r\nDTSTART:20261210T093000Z\r\nDTEND:20261210T100000Z\r\nEND:VEVENT\r\n"));
    assert_eq!(
        e,
        vec![Event { title: "Stand-up".into(), start: day(2026, 12, 10) + 9 * 60 + 30, end: day(2026, 12, 10) + 10 * 60, all_day: false }]
    );
    // In India it is five and a half hours later.
    let ist = |t: DateTime<Utc>| t.naive_utc() + chrono::Duration::minutes(330);
    let e = read(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART:20261210T093000Z\r\nEND:VEVENT\r\n"), 0, day(2030, 1, 1), &ist).unwrap();
    assert_eq!(e[0].start, day(2026, 12, 10) + 15 * 60);
}

#[test]
fn a_zoned_time_is_turned_into_local_time() {
    // 9:00 in New York in winter is 14:00 UTC.
    let e = all(&cal(
        "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART;TZID=America/New_York:20261210T090000\r\nDTEND;TZID=America/New_York:20261210T093000\r\nEND:VEVENT\r\n",
    ));
    assert_eq!((e[0].start, e[0].end), (day(2026, 12, 10) + 14 * 60, day(2026, 12, 10) + 14 * 60 + 30));
}

#[test]
fn outlooks_windows_zone_names_are_understood() {
    // 9:00 in India is 3:30 UTC.
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART;TZID=India Standard Time:20261210T090000\r\nEND:VEVENT\r\n"));
    assert_eq!(e[0].start, day(2026, 12, 10) + 3 * 60 + 30);
}

#[test]
fn a_time_without_a_zone_and_an_unknown_zone_stay_as_written() {
    let e = all(&cal(
        "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART:20261210T090000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSUMMARY:y\r\nDTSTART;TZID=Nowhere Standard Time:20261211T090000\r\nEND:VEVENT\r\n",
    ));
    assert_eq!((e[0].start, e[1].start), (day(2026, 12, 10) + 9 * 60, day(2026, 12, 11) + 9 * 60));
}

#[test]
fn an_all_day_event_takes_its_day() {
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261225\r\nEND:VEVENT\r\n"));
    assert_eq!(e, vec![Event { title: "Holiday".into(), start: day(2026, 12, 25), end: day(2026, 12, 26), all_day: true }]);
    let two = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Trip\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261226\r\nEND:VEVENT\r\n"));
    assert_eq!((two[0].start, two[0].end), (day(2026, 12, 24), day(2026, 12, 26)));
}

#[test]
fn a_weekly_event_repeats_without_its_skipped_week() {
    let e = all(&cal(
        "BEGIN:VEVENT\r\nUID:w\r\nSUMMARY:Gym\r\nDTSTART:20261201T180000Z\r\nDTEND:20261201T190000Z\r\nRRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE:20261208T180000Z\r\nEND:VEVENT\r\n",
    ));
    let starts: Vec<i64> = e.iter().map(|e| e.start).collect();
    assert_eq!(starts, [1, 15, 22].map(|d| day(2026, 12, d) + 18 * 60));
    assert!(e.iter().all(|e| e.end - e.start == 60 && e.title.as_ref() == "Gym"));
}

#[test]
fn a_repeating_all_day_event_and_one_without_end_stay_in_the_window() {
    let birthday = all(&cal("BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Birthday\r\nDTSTART;VALUE=DATE:20200310\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\n"));
    assert_eq!(birthday.iter().map(|e| e.start).collect::<Vec<_>>(), [day(2026, 3, 10), day(2027, 3, 10)]);
    assert!(birthday.iter().all(|e| e.all_day));
    let daily = all(&cal("BEGIN:VEVENT\r\nUID:d\r\nSUMMARY:x\r\nDTSTART:20261230T080000Z\r\nRRULE:FREQ=DAILY;UNTIL=20270102T080000Z\r\nEND:VEVENT\r\n"));
    assert_eq!(daily.len(), 4);
}

#[test]
fn a_moved_time_of_a_repeating_event_replaces_the_planned_one() {
    let e = all(&cal(
        "BEGIN:VEVENT\r\nUID:m\r\nSUMMARY:Sync\r\nDTSTART:20261201T100000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:m\r\nRECURRENCE-ID:20261202T100000Z\r\nSUMMARY:Sync (moved)\r\nDTSTART:20261202T150000Z\r\nEND:VEVENT\r\n",
    ));
    let got: Vec<(i64, &str)> = e.iter().map(|e| (e.start, e.title.as_ref())).collect();
    assert_eq!(got, [(day(2026, 12, 1) + 600, "Sync"), (day(2026, 12, 2) + 900, "Sync (moved)"), (day(2026, 12, 3) + 600, "Sync")]);
}

#[test]
fn cancelled_events_are_left_out_and_text_is_unescaped_and_unfolded() {
    let e = all(&cal(
        "BEGIN:VEVENT\r\nUID:c\r\nSTATUS:CANCELLED\r\nSUMMARY:Gone\r\nDTSTART:20261210T090000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:t\r\nSUMMARY:Lunch\\, with Sam\\; then a ve\r\n ry long walk\r\nDTSTART:20261210T120000Z\r\nEND:VEVENT\r\n",
    ));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].title.as_ref(), "Lunch, with Sam; then a very long walk");
}

#[test]
fn a_long_title_is_kept_whole() {
    let long = "Quarterly planning, ".repeat(20);
    let e = all(&cal(&format!("BEGIN:VEVENT\r\nUID:l\r\nSUMMARY:{}\r\nDTSTART:20261210T120000Z\r\nEND:VEVENT\r\n", long.replace(',', "\\,"))));
    assert!(long.chars().count() > 200);
    assert_eq!(e[0].title.as_ref(), long);
}

#[test]
fn a_duration_gives_the_end_and_a_nameless_event_has_a_title() {
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261210T090000Z\r\nDURATION:PT1H30M\r\nEND:VEVENT\r\n"));
    assert_eq!((e[0].end - e[0].start, e[0].title.as_ref()), (90, "Busy"));
}

#[test]
fn far_off_dates_and_huge_numbers_are_left_out_without_harm() {
    let ist = |t: DateTime<Utc>| t.naive_utc() + chrono::Duration::minutes(330);
    let odd = cal(
        "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:never ends\r\nDTSTART:99991231T235959Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:ancient\r\nDTSTART:00010101T000000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:long\r\nDTSTART:20261210T090000Z\r\nDURATION:P99999999999999999W\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:d\r\nRECURRENCE-ID:99991231T235959Z\r\nSUMMARY:x\r\nDTSTART:20261211T090000Z\r\nEND:VEVENT\r\n",
    );
    let e = read(&odd, 0, day(2030, 1, 1), &ist).unwrap();
    let titles: Vec<&str> = e.iter().map(|e| e.title.as_ref()).collect();
    assert_eq!(titles, ["long", "x"]);
}

#[test]
fn rules_more_often_than_daily_show_the_event_once() {
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART:20200101T090000Z\r\nRRULE:FREQ=MINUTELY\r\nEND:VEVENT\r\n"));
    assert!(e.is_empty(), "its one time was in 2020");
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART:20261210T090000Z\r\nRRULE:FREQ=HOURLY;COUNT=5\r\nEND:VEVENT\r\n"));
    assert_eq!(e.len(), 1);
}

#[test]
fn events_without_an_id_are_not_taken_for_moved_ones() {
    let e = all(&cal(
        "BEGIN:VEVENT\r\nSUMMARY:mine\r\nDTSTART:20261210T090000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nRECURRENCE-ID:20261210T090000Z\r\nSUMMARY:moved\r\nDTSTART:20261210T150000Z\r\nEND:VEVENT\r\n",
    ));
    assert_eq!(e.len(), 2);
}

#[test]
fn a_time_the_clock_skips_and_a_mozilla_zone_still_show() {
    // New York skipped 2:30 on 8 March 2026: it is 3:30 then, 7:30 UTC.
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART;TZID=America/New_York:20260308T023000\r\nEND:VEVENT\r\n"));
    assert_eq!(e[0].start, day(2026, 3, 8) + 7 * 60 + 30);
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART;TZID=/mozilla.org/20050126_1/America/New_York:20261210T090000\r\nEND:VEVENT\r\n"));
    assert_eq!(e[0].start, day(2026, 12, 10) + 14 * 60);
}

#[test]
fn the_event_count_is_bounded_and_full_titles_are_kept() {
    let many: String = (0..MOST_EVENTS + 50)
        .map(|i| format!("BEGIN:VEVENT\r\nUID:{i}\r\nSUMMARY:x\r\nDTSTART:20261210T{:02}{:02}00Z\r\nEND:VEVENT\r\n", (i / 60) % 24, i % 60))
        .collect();
    assert_eq!(all(&cal(&many)).len(), MOST_EVENTS);
    // Thousands of daily repeats are cut short too.
    let daily: String = (0..30)
        .map(|i| format!("BEGIN:VEVENT\r\nUID:{i}\r\nSUMMARY:x\r\nDTSTART:20260101T0900{:02}Z\r\nRRULE:FREQ=MINUTELY\r\nEND:VEVENT\r\n", i))
        .collect();
    assert!(all(&cal(&daily)).len() <= MOST_EVENTS);
    let long = all(&cal(&format!("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:{}\r\nDTSTART:20261210T090000Z\r\nEND:VEVENT\r\n", "y".repeat(5000))));
    assert_eq!(long[0].title.chars().count(), 5000);
}

#[test]
fn a_broken_rule_still_shows_the_event_once() {
    let e = all(&cal("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:x\r\nDTSTART:20261210T090000Z\r\nRRULE:FREQ=SOMETIMES\r\nEND:VEVENT\r\n"));
    assert_eq!(e.len(), 1);
}
