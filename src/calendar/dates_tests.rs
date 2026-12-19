use super::*;

fn d(year: i32, month: u8, day: u8) -> Day {
    Day { year, month, day }
}

#[test]
fn days_count_there_and_back_over_centuries() {
    assert_eq!(d(1970, 1, 1).number(), 0);
    assert_eq!(d(2026, 12, 7).number(), 20_794);
    let (from, to) = (d(1799, 12, 25).number(), d(2101, 1, 5).number());
    let mut before = Day::from_number(from - 1);
    for n in from..to {
        let day = Day::from_number(n);
        assert_eq!(day.number(), n);
        assert!(day > before, "{before:?} then {day:?}");
        before = day;
    }
}

#[test]
fn weekdays_and_weeks_match_known_dates() {
    assert_eq!(d(2026, 12, 7).weekday(), 0); // a Monday
    assert_eq!(d(2000, 2, 29).weekday(), 1); // a Tuesday
    assert_eq!(d(2026, 12, 7).week(), 50);
    // The first days of a year can belong to the old year's last week.
    assert_eq!(d(2027, 1, 1).week(), 53);
    assert_eq!(d(2024, 12, 30).week(), 1);
}

#[test]
fn the_grid_holds_the_whole_month_from_the_right_weekday() {
    let dec = Month { year: 2026, month: 12 };
    let monday = dec.grid(0);
    assert_eq!((monday[0], monday[1]), (d(2026, 11, 30), d(2026, 12, 1)));
    assert_eq!(dec.grid(6)[0], d(2026, 11, 29));
    for start in 0..7 {
        for m in 0..240 {
            let month = Month { year: 2020, month: 1 }.moved(m);
            let g = month.grid(start);
            assert_eq!(g[0].weekday(), start);
            assert!(g[..7].contains(&month.first()) && g.contains(&Day::from_number(month.moved(1).first().number() - 1)));
        }
    }
}

#[test]
fn months_roll_over_the_year_and_stop_at_the_ends() {
    assert_eq!(Month { year: 2026, month: 12 }.moved(1), Month { year: 2027, month: 1 });
    assert_eq!(Month { year: 2026, month: 1 }.moved(-1), Month { year: 2025, month: 12 });
    let last = Month { year: 2500, month: 12 };
    assert_eq!(last.moved(1), last);
}

#[test]
fn distances_read_naturally() {
    let t = d(2026, 12, 7);
    assert_eq!(distance(t, t), "Today");
    assert_eq!(distance(d(2026, 12, 8), t), "Tomorrow");
    assert_eq!(distance(d(2026, 12, 6), t), "Yesterday");
    assert_eq!(distance(d(2026, 12, 25), t), "In 18 days");
    assert_eq!(distance(d(2026, 11, 7), t), "30 days ago");
}
