use super::*;

const NOW: i64 = 20_794 * DAY_MIN + 14 * 60;
const KEEP: i64 = 7 * DAY_MIN;

fn what(list: &[Reminder]) -> Vec<&str> {
    list.iter().map(|r| r.what.as_str()).collect()
}

#[test]
fn each_is_said_once_even_after_the_app_was_off() {
    let file = kept::test_file("remind-once");
    let mut r = Reminders::load(file.clone(), None);
    r.add("late", NOW + 90);
    r.add("soon", NOW + 10);
    r.add("same", NOW + 10);
    assert_eq!(what(&r.list), ["soon", "same", "late"]);
    assert!(r.take_due(NOW + 9).is_empty() && !r.unseen());
    drop(r);
    let mut r = Reminders::load(file.clone(), None);
    assert_eq!(what(&r.take_due(NOW + 60)), ["soon", "same"]);
    assert!(r.take_due(NOW + 60).is_empty() && r.unseen());
    r.see();
    assert!(!r.unseen());
    assert_eq!(r.next().map(|r| r.what.as_str()).collect::<Vec<_>>(), ["late"]);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn those_said_go_after_a_week_the_others_never() {
    let old = Reminder { what: "old".into(), at: NOW - KEEP - 1, said: true, seen: true };
    let missed = Reminder { said: false, what: "missed".into(), ..old.clone() };
    let last = Reminder { at: NOW - KEEP + 1, what: "last".into(), ..old.clone() };
    assert_eq!(what(&without_old(&[last, old, missed], NOW)), ["missed", "last"]);
}

#[test]
fn days_have_their_own() {
    let mut r = Reminders::default();
    r.add("a", NOW + DAY_MIN);
    r.add("b", NOW + 5);
    assert_eq!(r.on(Day::from_number(20_795)).iter().map(|r| r.what.as_str()).collect::<Vec<_>>(), ["a"]);
    r.remove(NOW + DAY_MIN, "a");
    r.remove(NOW + DAY_MIN, "b");
    assert_eq!(what(&r.list), ["b"]);
}

#[test]
fn near_days_are_called_so() {
    assert!(when_text(NOW + 60, NOW).starts_with("Today, "));
    assert!(when_text(NOW + DAY_MIN, NOW).starts_with("Tomorrow, "));
    assert!(when_text(NOW - DAY_MIN, NOW).starts_with("Yesterday, "));
    assert!(when_text(NOW + 4 * DAY_MIN, NOW).contains("11"));
}
