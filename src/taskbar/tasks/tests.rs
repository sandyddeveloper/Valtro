//! Tests for taskbar task grouping, click/number actions, and shell hook events.

use super::*;

fn w(h: isize, exe: &str, aumid: Option<&str>) -> TaskWindow {
    TaskWindow { hwnd: h, title: format!("w{h}"), aumid: aumid.map(String::from), exe: exe.into() }
}

fn pin_exe(exe: &str) -> PinKeys {
    PinKeys { aumid: None, exe: Some(exe.into()) }
}

#[test]
fn alt_tab_rules_decide_which_windows_are_tasks() {
    let base = WinFacts { visible: true, class: "X".into(), ..WinFacts::default() };
    assert!(counts_as_task(&base));
    assert!(!counts_as_task(&WinFacts { tool: true, ..base.clone() }));
    assert!(counts_as_task(&WinFacts { tool: true, app_window: true, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { owned: true, ..base.clone() }));
    assert!(counts_as_task(&WinFacts { owned: true, app_window: true, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { cloaked: true, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { visible: false, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { no_activate: true, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { deleted: true, app_window: true, ..base.clone() }));
    assert!(!counts_as_task(&WinFacts { class: "Progman".into(), ..base }));
}

#[test]
fn start_and_search_never_get_a_button() {
    // Both uncloak a plain top-level window while Start is open.
    let start = WinFacts { visible: true, class: "Windows.UI.Core.CoreWindow".into(), ..WinFacts::default() };
    assert!(!counts_as_task(&start));
    // Store apps live in this frame, and keep their button.
    assert!(counts_as_task(&WinFacts { class: "ApplicationFrameWindow".into(), ..start }));
}

#[test]
fn windows_of_one_app_share_a_group_and_pins_come_first_in_pin_order() {
    let mut t = TaskList::new();
    t.set_pins(vec![pin_exe("c:\\b.exe"), PinKeys { aumid: Some("App.A".into()), exe: None }]);
    t.upsert(w(1, "C:\\Z.exe", None));
    t.upsert(w(2, "C:\\a.exe", Some("app.a")));
    t.upsert(w(3, "c:\\z.exe", None));
    let keys: Vec<_> = t.groups().iter().map(|g| (g.pin, g.windows.clone())).collect();
    assert_eq!(keys, vec![(Some(0), vec![]), (Some(1), vec![2]), (None, vec![1, 3])]);
}

#[test]
fn unpinned_apps_keep_the_order_they_are_dragged_into() {
    let mut t = TaskList::new();
    t.set_pins(vec![pin_exe(r"C:\p.exe")]);
    for (h, exe) in [(1, r"c:\a.exe"), (2, r"c:\b.exe"), (3, r"c:\c.exe")] {
        t.upsert(w(h, exe, None));
    }
    t.move_group(r"c:\c.exe", r"c:\a.exe");
    // A new app comes last, and pins stay in front.
    t.upsert(w(4, r"c:\d.exe", None));
    let order: Vec<_> = t.groups().iter().map(|g| g.windows.clone()).collect();
    assert_eq!(order, vec![vec![], vec![3], vec![1], vec![2], vec![4]]);
}

#[test]
fn a_screens_dock_shows_its_own_windows_and_every_pin() {
    let g = |key: &str, pin, windows: &[isize]| Group { key: key.into(), pin, windows: windows.to_vec(), flashing: false };
    let all = [g("p", Some(0), &[1]), g("a", None, &[2, 3]), g("b", None, &[4])];
    let here = on_screen(&all, |w| w == 3);
    assert_eq!(here, vec![g("p", Some(0), &[]), g("a", None, &[3])]);
}

#[test]
fn win_and_a_digit_opens_cycles_and_minimises() {
    let g = |windows: &[isize]| Group { key: "a".into(), pin: None, windows: windows.to_vec(), flashing: false };
    assert_eq!(number_action(&g(&[]), None), TaskClick::Launch);
    assert_eq!(number_action(&g(&[1]), Some(9)), TaskClick::Activate(1));
    assert_eq!(number_action(&g(&[1]), Some(1)), TaskClick::Minimize(1));
    assert_eq!(number_action(&g(&[1, 2]), Some(2)), TaskClick::Activate(1));
}

#[test]
fn a_pinned_app_keeps_its_slot_when_its_last_window_closes() {
    let mut t = TaskList::new();
    t.set_pins(vec![pin_exe("C:\\a.exe")]);
    assert!(t.upsert(w(1, "c:\\A.exe", None)));
    assert!(t.remove(1));
    assert_eq!(t.groups().len(), 1);
    assert_eq!((t.groups()[0].pin, t.groups()[0].windows.len()), (Some(0), 0));
}

#[test]
fn an_unpinned_app_disappears_with_its_last_window() {
    let mut t = TaskList::new();
    t.upsert(w(1, "C:\\a.exe", None));
    assert!(t.remove(1));
    assert!(t.groups().is_empty());
    assert!(!t.remove(1));
}

#[test]
fn a_window_that_changes_app_moves_group_and_a_repeat_changes_nothing() {
    let mut t = TaskList::new();
    assert!(t.upsert(w(1, "C:\\a.exe", None)));
    assert!(!t.upsert(w(1, "C:\\a.exe", None)));
    assert!(t.upsert(w(1, "C:\\b.exe", None)));
    assert_eq!(t.groups().len(), 1);
    assert_eq!(t.groups()[0].key, "c:\\b.exe");
}

#[test]
fn a_second_look_finds_what_was_never_reported() {
    let mut t = TaskList::new();
    t.upsert(w(1, r"C:\a.exe", None));
    t.upsert(w(2, r"C:\b.exe", None));
    assert_eq!(t.differences(&[2, 1]), (vec![], vec![]));
    assert_eq!(t.differences(&[3, 2]), (vec![3], vec![1]));
}

#[test]
fn flashing_stops_when_the_window_is_activated() {
    let mut t = TaskList::new();
    t.upsert(w(1, "C:\\a.exe", None));
    assert!(t.flash(1));
    assert!(t.groups()[0].flashing);
    assert!(t.set_active(Some(1)));
    assert!(!t.groups()[0].flashing);
    assert_eq!(t.active(), Some(1));
    assert!(!t.flash(42));
}

#[test]
fn group_key_falls_back_to_the_window_when_the_exe_is_unknown() {
    assert_eq!(window_key(&w(77, "", None)), "hwnd:77");
    assert_eq!(window_key(&w(5, "C:\\X.exe", Some("Pkg!App"))), "pkg!app");
    assert_eq!(window_key(&w(5, "C:\\X.exe", None)), "c:\\x.exe");
}

#[test]
fn pins_match_by_app_id_or_program_ignoring_case() {
    assert!(matches_pin(&w(1, "C:\\X.exe", None), &pin_exe("c:\\x.EXE")));
    assert!(matches_pin(&w(1, "", Some("Pkg!App")), &PinKeys { aumid: Some("pkg!app".into()), exe: None }));
    assert!(!matches_pin(&w(1, "C:\\X.exe", None), &PinKeys::default()));
    assert!(!matches_pin(&w(1, "", None), &PinKeys { aumid: None, exe: Some(String::new()) }));
}

#[test]
fn shell_hook_codes_map_to_events() {
    assert_eq!(shell_event(1, 9), Some(ShellEvent::Created(9)));
    assert_eq!(shell_event(2, 9), Some(ShellEvent::Destroyed(9)));
    assert_eq!(shell_event(4, 9), Some(ShellEvent::Activated(Some(9))));
    assert_eq!(shell_event(0x8004, 0), Some(ShellEvent::Activated(None)));
    assert_eq!(shell_event(6, 9), Some(ShellEvent::Redraw(9)));
    assert_eq!(shell_event(0x8006, 9), Some(ShellEvent::Flash(9)));
    assert_eq!(shell_event(12, 9), None);
    // HSHELL_LANGUAGE: the keyboard language changed.
    assert_eq!(shell_event(8, 9), Some(ShellEvent::Language));
}

#[test]
fn clicking_a_group_launches_activates_minimises_or_offers_a_choice() {
    let g = |w: Vec<isize>| Group { key: "k".into(), pin: Some(0), windows: w, flashing: false };
    let up = |_: isize| false;
    assert_eq!(click_action(&g(vec![]), None, up), TaskClick::Launch);
    assert_eq!(click_action(&g(vec![5]), Some(9), up), TaskClick::Activate(5));
    assert_eq!(click_action(&g(vec![5]), Some(5), up), TaskClick::Minimize(5));
    assert_eq!(click_action(&g(vec![5, 6]), Some(5), up), TaskClick::Choose);
}

#[test]
fn a_minimised_window_still_marked_active_is_restored_not_minimised() {
    // A fullscreen game minimises itself when it loses focus, and the
    // foreground may not move to another task window, so it stays marked
    // active. Clicking its button must bring it back.
    let g = Group { key: "k".into(), pin: None, windows: vec![5], flashing: false };
    assert_eq!(click_action(&g, Some(5), |h| h == 5), TaskClick::Activate(5));
}

#[test]
fn a_window_is_found_in_its_group() {
    let mut t = TaskList::new();
    t.upsert(w(1, "c:\\a.exe", None));
    t.upsert(w(2, "c:\\b.exe", None));
    t.upsert(w(3, "c:\\a.exe", None));
    assert_eq!((t.group_of(3), t.group_of(2), t.group_of(9)), (Some(0), Some(1), None));
}
