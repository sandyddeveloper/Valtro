use super::*;

fn at(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(9, 30, 0).unwrap()
}

/// What the `rrule` crate makes of it (for the tests only).
fn theirs(rule: &str, first: NaiveDateTime, from: NaiveDateTime, to: NaiveDateTime) -> Option<Vec<NaiveDateTime>> {
    let utc = |t: NaiveDateTime| t.and_utc().with_timezone(&rrule::Tz::UTC);
    let r: rrule::RRule<rrule::Unvalidated> = rule.parse().ok()?;
    let set = rrule::RRuleSet::new(utc(first)).rrule(r.validate(utc(first)).ok()?).after(utc(from)).before(utc(to));
    Some(set.all(1000).dates.into_iter().map(|d| d.naive_utc()).collect())
}

fn ours(rule: &str, first: NaiveDateTime, from: NaiveDateTime, to: NaiveDateTime) -> Vec<NaiveDateTime> {
    Rule::of(rule).unwrap_or_else(|| panic!("{rule}")).times(first, from, to, 1000, &Some)
}

#[test]
fn the_rules_calendars_write_give_the_right_days() {
    let (from, to) = (at(2026, 1, 1), at(2026, 12, 31));
    let days = |rule: &str, first| ours(rule, first, from, to).into_iter().map(|t| (t.month(), t.day())).collect::<Vec<_>>();
    assert_eq!(days("FREQ=WEEKLY;BYDAY=MO,WE;COUNT=4", at(2026, 12, 7)), [(12, 7), (12, 9), (12, 14), (12, 16)]);
    assert_eq!(days("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU", at(2026, 12, 1)), [(12, 1), (12, 15), (12, 29)]);
    assert_eq!(days("FREQ=MONTHLY;BYDAY=-1FR;UNTIL=20260430", at(2026, 1, 30)), [(1, 30), (2, 27), (3, 27), (4, 24)]);
    // No 31st in half of the months.
    assert_eq!(days("FREQ=MONTHLY", at(2026, 1, 31)).len(), 7);
    assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=2", at(2026, 2, 1)), [(2, 28), (3, 31)]);
    // The last working day of the month.
    assert_eq!(days("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=2", at(2026, 1, 1)), [(1, 30), (2, 27)]);
    assert_eq!(days("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", at(2020, 11, 26)), [(11, 26)]);
}

#[test]
fn wrong_rules_and_those_it_cannot_follow_are_none() {
    for rule in [
        "",
        "FREQ=SOMETIMES",
        "FREQ=HOURLY",
        "INTERVAL=2",
        "FREQ=DAILY;INTERVAL=0",
        "FREQ=WEEKLY;BYDAY=XX",
        "FREQ=WEEKLY;BYDAY=é",
        "FREQ=YEARLY;BYWEEKNO=3",
        "FREQ=DAILY;BYHOUR=3",
        "FREQ=MONTHLY;BYMONTHDAY=0",
        "FREQ=DAILY;COUNT=x",
        "FREQ",
    ] {
        assert!(Rule::of(rule).is_none(), "{rule}");
    }
}

/// Thousands of made-up rules: the same days as the `rrule` crate.
#[test]
fn every_rule_gives_what_the_rrule_crate_gives() {
    let mut seed = 0x2545_F491u32;
    let mut pick = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let mut compared = 0;
    for _ in 0..6000 {
        let first = at(2018 + pick(10) as i32, 1 + pick(12), 1 + pick(28)) + Duration::days(pick(4).into());
        let freq = ["DAILY", "WEEKLY", "MONTHLY", "YEARLY"][pick(4) as usize];
        let mut rule = format!("FREQ={freq};INTERVAL={}", 1 + pick(4));
        match pick(4) {
            0 => rule += &format!(";COUNT={}", 1 + pick(40)),
            1 => rule += &format!(";UNTIL={}Z", at(2026 + pick(3) as i32, 1 + pick(12), 1 + pick(28)).format("%Y%m%dT%H%M%S")),
            _ => {}
        }
        if pick(3) == 0 {
            rule += &format!(";BYMONTH={},{}", 1 + pick(6), 7 + pick(6));
        }
        let mut by = false;
        match pick(5) {
            0 | 1 => {
                let nth = matches!(freq, "MONTHLY" | "YEARLY") && pick(2) == 0;
                let n = if nth { ["1", "2", "-1", "-2", "4"][pick(5) as usize] } else { "" };
                let d = pick(6) as usize;
                rule += &format!(";BYDAY={n}{},{n}{}", DAYS[d], DAYS[d + 1]);
                by = true;
            }
            2 if freq != "WEEKLY" => {
                rule += &format!(";BYMONTHDAY={},{}", 1 + pick(31), -1 - pick(5) as i32);
                by = true;
            }
            3 if freq == "YEARLY" => {
                rule += &format!(";BYYEARDAY={},-1", 1 + pick(365));
                by = true;
            }
            _ => {}
        }
        if by && freq != "DAILY" && pick(3) == 0 {
            rule += &format!(";BYSETPOS={}", ["1", "-1", "2"][pick(3) as usize]);
        }
        if pick(3) == 0 {
            rule += ";WKST=SU";
        }
        let (from, to) = (at(2026, 1 + pick(12), 1), at(2028, 1 + pick(12), 28));
        let Some(want) = theirs(&rule, first, from, to) else { continue };
        assert_eq!(ours(&rule, first, from, to), want, "{rule} from {first}");
        compared += 1;
    }
    assert!(compared > 5000, "{compared}");
}
