use std::collections::{BTreeMap, HashSet};

use super::ddc::{DdcFailures, DdcMemory, MonitorKey, parse_ddc_failures, remember_ddc_result, should_skip_ddc};
use super::{LOOK_AGAIN_SECS, Screen, next_screen, screens, should_look_again};

#[test]
fn brightness_goes_through_the_screens_built_in_first() {
    let all = screens(true, 2);
    assert_eq!(all, [Screen::BuiltIn, Screen::External(0), Screen::External(1)]);
    assert_eq!(next_screen(&all, Some(Screen::BuiltIn)), Some(Screen::External(0)));
    assert_eq!(next_screen(&all, Some(Screen::External(1))), Some(Screen::BuiltIn), "round again");
    // A monitor that went away: back to the first.
    assert_eq!(next_screen(&screens(true, 0), Some(Screen::External(1))), Some(Screen::BuiltIn));
    assert_eq!(next_screen(&[], None), None);
    assert_eq!(screens(false, 1), [Screen::External(0)]);
}

#[test]
fn a_monitor_that_fails_ddc_is_skipped_until_disconnected() {
    let mut mem = DdcMemory::new();
    let (hdmi, vga) = (1, 2);
    let mut queried = Vec::new();
    let found = mem.probe(&[hdmi, vga], |&m| {
        queried.push(m);
        if m == hdmi { vec!["hdmi"] } else { vec![] }
    });
    assert_eq!(found, ["hdmi"]);
    assert_eq!(queried, [hdmi, vga]);

    // Reopening Quick Controls does not query the failing monitor again.
    queried.clear();
    let found = mem.probe(&[hdmi, vga], |&m| {
        queried.push(m);
        if m == hdmi { vec!["hdmi"] } else { vec![] }
    });
    assert_eq!(found, ["hdmi"]);
    assert_eq!(queried, [hdmi]);

    // Once disconnected, a later monitor on that slot is probed again.
    queried.clear();
    let _ = mem.probe(&[hdmi], |&m| {
        queried.push(m);
        vec!["hdmi"]
    });
    queried.clear();
    let found = mem.probe(&[hdmi, vga], |&m| {
        queried.push(m);
        vec![m]
    });
    assert_eq!(found, [hdmi, vga]);
    assert_eq!(queried, [hdmi, vga]);
}

#[test]
fn a_swapped_monitor_with_the_same_handle_is_probed_again() {
    let mut mem = DdcMemory::new();
    let old = MonitorKey { handle: 2, device: "MONITOR\\OLD".into() };
    let new = MonitorKey { handle: 2, device: "MONITOR\\NEW".into() };
    assert!(mem.probe(std::slice::from_ref(&old), |_| Vec::<&str>::new()).is_empty());
    let mut probed = false;
    let found = mem.probe(std::slice::from_ref(&new), |_| {
        probed = true;
        vec!["ddc"]
    });
    assert!(probed);
    assert_eq!(found, ["ddc"]);
}

#[test]
fn a_previously_working_monitor_is_not_permanently_skipped_after_a_miss() {
    let mut mem = DdcMemory::new();
    assert_eq!(mem.probe(&[1], |_| vec!["ok"]), ["ok"]);
    // A transient miss (for instance waking from sleep) still retries next time.
    assert!(mem.probe(&[1], |_| Vec::<&str>::new()).is_empty());
    let mut retried = false;
    let found = mem.probe(&[1], |_| {
        retried = true;
        vec!["back"]
    });
    assert!(retried);
    assert_eq!(found, ["back"]);
}

#[test]
fn ddc_failure_file_requires_valid_unique_entries() {
    let counts = parse_ddc_failures("1.0\r\n1\tMONITOR\\ONE\r\n2\tMONITOR\\TWO\n", "1.0").unwrap();
    assert_eq!(counts, BTreeMap::from([("MONITOR\\ONE".into(), 1), ("MONITOR\\TWO".into(), 2)]));
    assert_eq!(parse_ddc_failures("", "1.0"), Some(BTreeMap::new()));
    for bad in [
        "1.0\ngarbled",
        "1.0\n2\t",
        "1.0\n3\tMONITOR\\ONE",
        "1.0\n1\tMONITOR\\ONE\tbad",
        "1.0\n2\tA\n1\tA",
    ] {
        assert_eq!(parse_ddc_failures(bad, "1.0"), None);
    }
}

#[test]
fn ddc_update_gives_skipped_monitors_one_more_try() {
    let text = "1.0\n2\tMONITOR\\ONE\n1\tMONITOR\\TWO\n";
    let same = parse_ddc_failures(text, "1.0").unwrap();
    assert_eq!(same, BTreeMap::from([("MONITOR\\ONE".into(), 2), ("MONITOR\\TWO".into(), 1)]));
    let device = "MONITOR\\ONE";
    assert!(should_skip_ddc(&DdcFailures { counts: same, seen: HashSet::new() }, device));

    let newer = parse_ddc_failures(text, "1.1").unwrap();
    assert_eq!(newer, BTreeMap::from([("MONITOR\\ONE".into(), 1), ("MONITOR\\TWO".into(), 1)]));
    let mut run = DdcFailures { counts: newer, seen: HashSet::new() };
    assert!(!should_skip_ddc(&run, device));
    // One more failure after the update skips it again from the next start.
    assert!(remember_ddc_result(&mut run, device, false));
    assert!(should_skip_ddc(&DdcFailures { counts: run.counts, seen: HashSet::new() }, device));

    // A file from before versions were saved counts as an older version.
    assert_eq!(parse_ddc_failures("2\tMONITOR\\ONE\n", "1.0"), Some(BTreeMap::from([(device.into(), 1)])));
}

#[test]
fn ddc_skips_only_after_two_separate_failed_runs() {
    let device = "MONITOR\\TEST";
    let mut run = DdcFailures::default();
    assert!(!should_skip_ddc(&run, device));
    assert!(remember_ddc_result(&mut run, device, false));
    assert!(!remember_ddc_result(&mut run, device, false));
    assert_eq!(run.counts.get(device), Some(&1));

    let mut run = DdcFailures { counts: run.counts, seen: HashSet::new() };
    assert!(!should_skip_ddc(&run, device));
    assert!(remember_ddc_result(&mut run, device, false));
    assert!(!should_skip_ddc(&run, device));

    let run = DdcFailures { counts: run.counts, seen: HashSet::new() };
    assert!(should_skip_ddc(&run, device));
    assert!(!should_skip_ddc(&run, "MONITOR\\OTHER"));
    assert!(!should_skip_ddc(&run, ""));
}

#[test]
fn ddc_answers_clear_failures_and_empty_ids_are_ignored() {
    let device = "MONITOR\\TEST";
    let mut run = DdcFailures { counts: BTreeMap::from([(device.into(), 1)]), seen: HashSet::new() };
    assert!(remember_ddc_result(&mut run, device, false));
    assert!(remember_ddc_result(&mut run, device, true));
    assert!(!remember_ddc_result(&mut run, device, false));
    assert!(!remember_ddc_result(&mut run, "", false));
    assert!(run.counts.is_empty());
}

#[test]
fn look_again_waits_for_a_chosen_screen_and_its_cooldown() {
    let now = std::time::Instant::now();
    let old = now - std::time::Duration::from_secs(LOOK_AGAIN_SECS);
    let recent = now - std::time::Duration::from_secs(LOOK_AGAIN_SECS - 1);
    assert!(!should_look_again(None, None, now));
    assert!(!should_look_again(None, Some(old), now));
    assert!(should_look_again(Some(Screen::External(0)), None, now));
    assert!(!should_look_again(Some(Screen::External(0)), Some(recent), now));
    assert!(should_look_again(Some(Screen::External(0)), Some(old), now));
}
