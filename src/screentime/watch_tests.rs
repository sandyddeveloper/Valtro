use std::collections::{BTreeMap, BTreeSet};

use super::super::{App, Log};
use super::{AWAY_MS, Counter, Finder, file_of, idle_ms, is_app, is_windows_own, locked, playing, present};
use crate::calendar::dates::Day;
use crate::kept;

#[test]
fn away_means_no_input_and_nothing_playing() {
    assert!(present(0, false) && present(AWAY_MS - 1, false));
    assert!(!present(AWAY_MS, false) && present(AWAY_MS, true));
}

#[test]
fn windows_own_surfaces_are_no_apps() {
    assert!(is_app("C:\\Windows\\explorer.exe", "CabinetWClass"));
    assert!(!is_app("C:\\Windows\\explorer.exe", "Progman"));
    assert!(!is_app("C:\\Windows\\SystemApps\\x\\LockApp.exe", "Windows.UI.Core.CoreWindow"));
    assert!(is_app("D:\\game.exe", "Game") && is_app("game.exe", "Game") && !is_app("", "Game"));
}

#[test]
fn only_known_apps_that_run_are_behind() {
    let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let mut f = Finder::default();
    let me = f.name(&exe);
    let known = |exe: &str| BTreeMap::from([(me.clone(), exe.to_string()), ("gone".into(), "C:/gone/none.exe".into())]);
    assert_eq!(f.running(&known(&exe)), BTreeSet::from([me.clone()]));
    assert_eq!(f.running(&known(&format!("C:\\old\\{}", file_of(&exe)))), BTreeSet::from([me.clone()]));
    assert!(f.running(&BTreeMap::new()).is_empty());
    assert!(is_windows_own("C:\\Windows\\explorer.exe") && !is_windows_own(&exe));
}

#[test]
fn what_was_counted_is_kept_when_it_is_switched_off() {
    let file = kept::test_file("screentime");
    let c = Counter::start(file.clone());
    let today = Day::today().number();
    {
        let mut s = locked(&c.state);
        s.log.add(today, &App { name: "a".into(), exe: "a.exe".into() }, 90_000);
        s.dirty = true;
    }
    let state = c.state.clone();
    drop(c);
    assert!(locked(&state).off);
    let c = Counter::start(file.clone());
    assert_eq!(c.log().total(today..=today), 90_000);
    c.clear();
    drop(c);
    assert_eq!(kept::load::<Log>(&file), Log::default());
    std::fs::remove_file(file).unwrap();
}

#[test]
#[ignore]
fn live_screen_time_calls_work() {
    let app = Finder::default().in_front();
    println!("app found {}, idle {} s, playing {}", app.is_some_and(|a| !a.name.is_empty()), idle_ms() / 1000, playing());
}
