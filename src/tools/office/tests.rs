use super::com::{ours, processes, shows_a_window};
use super::{Program, can};
use crate::tools::convert::Kind;

#[test]
fn only_an_office_started_for_us_is_ours() {
    let p = |id, parent, name: &str| (id, parent, name.to_string());
    let now = [
        p(1, 0, "svchost.exe"),
        p(2, 0, "explorer.exe"),
        p(10, 1, "WINWORD.EXE"),
        p(11, 2, "winword.exe"),
        p(12, 1, "WinWord.exe"),
    ];
    // 10 was there before; 11 was opened by the user meanwhile.
    assert_eq!(ours("WINWORD.EXE", &[10], &now), Some(12));
    assert_eq!(ours("WINWORD.EXE", &[10, 12], &now), None);
    assert_eq!(ours("EXCEL.EXE", &[], &now), None);
}

#[test]
fn this_test_is_among_the_running_programs() {
    let me = std::process::id();
    assert!(processes().iter().any(|p| p.0 == me));
    assert!(!shows_a_window(me));
}

#[test]
fn pictures_sound_and_video_need_no_office() {
    assert!(Program::of(Kind::Picture).is_none() && !can(Kind::Video));
    assert_eq!(Program::of(Kind::Pdf), Some(Program::Word));
}
