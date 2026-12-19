//! Tests for taskbar file drop quoting, validation, and pin filtering.

use super::*;

#[test]
fn a_path_stays_one_argument() {
    assert_eq!(quoted(r"C:\my files\a.txt"), r#""C:\my files\a.txt""#);
    // A trailing backslash would swallow the closing quote.
    assert_eq!(quoted(r"D:\"), r#""D:\\""#);
}

#[test]
fn only_whole_paths_are_passed_to_programs() {
    assert!(sound(r"C:\a.txt") && sound(r"\\server\share\a.txt"));
    assert!(!sound("-switch") && !sound(r"a.txt") && !sound("C:\\a\" /evil") && !sound("C:\\a\nb"));
}

#[test]
fn only_programs_and_shortcuts_can_be_pinned() {
    let files = [r"C:\a.EXE".to_string(), r"C:\b.txt".into(), r"C:\c.lnk".into()];
    assert_eq!(pinnable(&files).collect::<Vec<_>>(), [&files[0], &files[2]]);
}
