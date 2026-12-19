use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_NEXT, VK_RIGHT, VK_UP};

use super::launch::find_running_window;
use super::render::{FIELD_GAP, FIELD_H, RECENT_HEAD, moved, moved_across, recent_fit, scroll_to_show, whole_rows};
use super::*;
use crate::search::Target;
use crate::taskbar::tasks;

#[test]
fn recent_fits_five_rows_at_the_default_height_and_fills_the_list() {
    let room = 260.0 - 40.0 - 6.0 - 16.0 - FIELD_H - FIELD_GAP - RECENT_HEAD;
    let (rows, h) = recent_fit(room);
    assert_eq!(rows, 5);
    assert!((rows as f32 * h - room).abs() < 0.01, "no gap under the last row");
    assert_eq!(recent_fit(10.0).0, 1, "always one row");
}

#[test]
fn the_selected_row_is_always_on_view() {
    assert_eq!(scroll_to_show(0.0, 0, 90.0), 0.0);
    assert_eq!(scroll_to_show(0.0, 2, 90.0), 0.0);
    assert_eq!(scroll_to_show(0.0, 5, 90.0), 90.0);
    assert_eq!(scroll_to_show(120.0, 1, 90.0), 30.0);
    assert_eq!(scroll_to_show(30.0, 2, 90.0), 30.0);
    assert_eq!(whole_rows(0.0, 90.0), (0, 2));
    assert_eq!(whole_rows(45.0, 90.0), (2, 3));
}

#[test]
fn keys_move_the_selection_and_stop_at_the_ends() {
    assert_eq!(moved(0, VK_DOWN, 5, 3), Some(1));
    assert_eq!(moved(2, VK_DOWN, 5, 3), Some(2));
    assert_eq!(moved(0, VK_UP, 5, 3), Some(0));
    assert_eq!(moved(1, VK_NEXT, 5, 12), Some(6));
    assert_eq!(moved(0, VK_DOWN, 5, 0), None);
    assert_eq!(moved(0, VIRTUAL_KEY(0x41), 5, 3), None);
}

#[test]
fn left_and_right_go_to_the_other_column_if_there_is_a_row() {
    assert_eq!(moved_across(1, VK_RIGHT, 5, 10), Some(6));
    assert_eq!(moved_across(6, VK_LEFT, 5, 10), Some(1));
    assert_eq!(moved_across(3, VK_RIGHT, 5, 7), Some(3));
    assert_eq!(moved_across(1, VK_LEFT, 5, 7), Some(1));
    assert_eq!(moved_across(4, VK_DOWN, 5, 7), Some(5));
}

fn opened(names: &[&str]) -> SearchPanel {
    let mut s = SearchPanel::new();
    for n in names.iter().rev() {
        s.recent.add(&Found { name: n.to_string(), detail: String::new(), target: Target::File(format!("D:\\{n}")) });
    }
    s.refresh();
    s
}

#[test]
fn what_was_opened_shows_until_something_is_typed() {
    let mut s = opened(&["b.txt", "a.txt"]);
    assert_eq!(s.found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["b.txt", "a.txt"]);
    s.field.text = "bluetooth".into();
    s.look();
    assert!(s.found.iter().all(|f| f.name != "b.txt"));
    s.field.text.clear();
    s.look();
    assert_eq!(s.found.len(), 2);
}

#[test]
fn ten_fit_and_each_can_be_opened_or_taken_off() {
    let names = [
        "Holiday plan.docx",
        "A file with quite a long name that has to be cut somewhere.pdf",
        "Budget.xlsx",
        "Photos",
        "Song.mp3",
        "Notes.txt",
        "Invoice.pdf",
        "Report.docx",
        "Slides.pptx",
        "Plan.png",
    ];
    let mut s = opened(&names);
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("search-recent", 528, 198, |p| s.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 198.0 }, &mut hits));
    let has = |a: SearchAction| hits.iter().any(|h| matches!(&h.action, Action::Search(b) if *b == a));
    assert!(has(SearchAction::Open(9)) && has(SearchAction::Forget(9)) && has(SearchAction::ForgetAll));
    assert!(hits.iter().all(|h| h.rect.y + h.rect.h <= 198.0));
}

#[test]
fn the_web_row_is_only_meant_when_gone_to() {
    let mut s = SearchPanel::new();
    s.field.text = "my salary".into();
    s.look();
    assert!(s.found.len() == 1 && s.waits_for_word());
    s.web_meant = true;
    assert!(!s.waits_for_word());
    s.look();
    assert!(s.waits_for_word());
    s.files = vec!["D:\\my salary.xlsx".into()];
    s.refresh();
    assert!(!s.waits_for_word());
}

#[test]
fn typing_finds_at_once_and_late_answers_are_dropped() {
    let mut s = SearchPanel::new();
    s.apps = vec![AppItem { name: "Notepad".into(), id: "n".into() }];
    s.field.text = "note".into();
    s.look();
    assert_eq!(s.found[0].name, "Notepad");
    s.files = vec!["D:\\notes.txt".into(), "D:\\other.txt".into()];
    s.look();
    assert_eq!(s.files, ["D:\\notes.txt"]);
    assert_eq!(s.asked, 2);
}

#[test]
fn running_window_matches_by_aumid_or_exe_in_z_order() {
    let wins = vec![
        tasks::TaskWindow { hwnd: 10, title: "Top".into(), aumid: Some("App.One".into()), exe: r"C:\Apps\one.exe".into() },
        tasks::TaskWindow { hwnd: 20, title: "Older".into(), aumid: Some("App.One".into()), exe: r"C:\Apps\one.exe".into() },
        tasks::TaskWindow { hwnd: 30, title: "WeChat".into(), aumid: Some("WeChat.Runtime".into()), exe: r"C:\Program Files\Tencent\WeChat\WeChat.exe".into() },
        tasks::TaskWindow { hwnd: 40, title: "Edge".into(), aumid: Some("MSEdge".into()), exe: r"C:\Program Files\Edge\msedge.exe".into() },
        tasks::TaskWindow { hwnd: 50, title: "YouTube".into(), aumid: Some("MSEdge._crx_youtube".into()), exe: r"C:\Program Files\Edge\msedge.exe".into() },
        tasks::TaskWindow { hwnd: 60, title: "Host".into(), aumid: None, exe: r"C:\Windows\System32\python.exe".into() },
    ];
    let by_id = tasks::PinKeys { aumid: Some("app.one".into()), exe: None };
    assert_eq!(find_running_window(&wins, &by_id, ""), Some(10));
    let by_exe = tasks::PinKeys { aumid: Some("WeChat.Shortcut".into()), exe: Some(r"C:\Program Files\Tencent\WeChat\WeChat.exe".into()) };
    assert_eq!(find_running_window(&wins, &by_exe, ""), Some(30));
    let by_fname = tasks::PinKeys { aumid: Some("WeChat.Shortcut".into()), exe: Some(r"C:\Other\WeChat.exe".into()) };
    assert_eq!(find_running_window(&wins, &by_fname, ""), Some(30));
    let pwa = tasks::PinKeys { aumid: Some("MSEdge._crx_other".into()), exe: Some(r"C:\Program Files\Edge\msedge.exe".into()) };
    assert_eq!(find_running_window(&wins, &pwa, "Other"), None);
    let pwa_hit = tasks::PinKeys { aumid: Some("MSEdge._crx_youtube".into()), exe: Some(r"C:\Program Files\Edge\msedge.exe".into()) };
    assert_eq!(find_running_window(&wins, &pwa_hit, "YouTube"), Some(50));
    let generic = tasks::PinKeys { aumid: Some("Other.Python".into()), exe: Some(r"D:\Tools\python.exe".into()) };
    assert_eq!(find_running_window(&wins, &generic, "Tool"), None);
    let short_name = tasks::PinKeys { aumid: Some("Custom.App".into()), exe: None };
    assert_eq!(find_running_window(&wins, &short_name, "App"), None);
    let exact_title = tasks::PinKeys { aumid: Some("Custom.WeChat".into()), exe: None };
    assert_eq!(find_running_window(&wins, &exact_title, "WeChat"), Some(30));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_search() {
    let mut s = opened(&["Holiday plan.docx", "Budget.xlsx", "Photos", "Evening.mp3", "Notes.txt", "Invoice.pdf", "Report.docx", "Slides.pptx"]);
    crate::ui::painter::shot::tab(PanelId::Search, |p, area, hits| s.draw(p, area, hits));
}
