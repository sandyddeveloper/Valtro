//! Tests for taskbar pin parsing, merging, unpinning, and validation.

use super::*;
use crate::taskbar::tasks::{PinKeys, TaskWindow};

#[test]
fn a_pin_into_a_version_folder_that_is_gone_opens_the_newest_one() {
    let dirs = ["app-1.0.9100".to_string(), "app-1.0.10".to_string(), "packages".to_string(), "app-1.0.9213".to_string()];
    assert_eq!(newest_version(&dirs), Some("app-1.0.9213"));
    assert_eq!(newest_version(&["packages".to_string()]), None);
    let old = r"C:\L\Discord\app-1.0.9100\Discord.exe";
    assert_eq!(moved_to(old, &dirs), Some(r"C:\L\Discord\app-1.0.9213\Discord.exe".to_string()));
    // Not a version folder: nothing to look for.
    assert_eq!(moved_to(r"C:\Tools\Discord.exe", &dirs), None);
}

#[test]
fn unpinning_finds_windows_own_pin_of_the_same_app() {
    let windows = [Some("a.exe".to_string()), None, Some("B.EXE".to_string())];
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    assert_eq!(windows_pin_of(&windows, "b.exe", same), Some(2));
    assert_eq!(windows_pin_of(&windows, "c.exe", same), None, "not pinned in Windows: nothing to do");
    // Two shortcuts to one browser: only the exact one, never a guess.
    let profiles = [Some("p1.lnk".to_string()), Some("p2.lnk".to_string())];
    let browser = |_: &str, _: &str| true;
    assert_eq!(windows_pin_of(&profiles, "P2.lnk", browser), Some(1));
    assert_eq!(windows_pin_of(&profiles, "other.lnk", browser), None);
}

#[test]
fn favorites_blob_splits_into_item_lists_and_stops_at_the_end_mark() {
    let blob = [0u8, 2, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0xFF, 0, 9];
    assert_eq!(parse_favorites(&blob), vec![&[0u8, 0][..], &[1u8, 0, 0][..]]);
}

#[test]
fn truncated_favorites_blob_is_read_safely() {
    assert!(parse_favorites(&[0, 200, 0, 0, 0, 1, 2]).is_empty());
    assert!(parse_favorites(&[]).is_empty());
    assert!(parse_favorites(&[0, 1]).is_empty());
    // A marker that isn't 0x00 ends the list too.
    assert_eq!(parse_favorites(&[0, 1, 0, 0, 0, 7, 5, 1, 0, 0, 0, 8]), vec![&[7u8][..]]);
}

#[test]
fn apps_folder_items_become_shell_entries() {
    assert_eq!(
        apps_folder_entry("::{4234d49b-0245-4df3-b780-3893943456e1}\\Microsoft.WindowsStore_8wekyb3d8bbwe!App"),
        Some("shell:AppsFolder\\Microsoft.WindowsStore_8wekyb3d8bbwe!App".into())
    );
    assert_eq!(apps_folder_entry("C:\\x.lnk"), None);
}

#[test]
fn store_app_pins_named_by_their_bare_id_become_shell_entries() {
    let apps = Some("::{4234D49B-0245-4DF3-B780-3893943456E1}");
    assert_eq!(pin_entry("Pkg.Name_abc123!App", apps), "shell:AppsFolder\\Pkg.Name_abc123!App");
    assert_eq!(pin_entry("::{4234d49b-0245-4df3-b780-3893943456e1}\\Pkg!App", None), "shell:AppsFolder\\Pkg!App");
    assert_eq!(pin_entry("C:\\a\\b.lnk", Some("C:\\a")), "C:\\a\\b.lnk");
    assert_eq!(pin_entry("C:\\a\\b.exe", None), "C:\\a\\b.exe");
}

#[test]
fn known_folder_prefix_is_expanded() {
    let r = |g: &str| (g == "{6D809377-6AF0-444B-8957-A3773F02200E}").then(|| "C:\\Program Files".to_string());
    assert_eq!(
        expand_known_folder("{6D809377-6AF0-444B-8957-A3773F02200E}\\Steam\\steam.exe", r),
        "C:\\Program Files\\Steam\\steam.exe"
    );
    assert_eq!(expand_known_folder("D:\\a.exe", r), "D:\\a.exe");
    // An unknown folder is left as it was.
    assert_eq!(expand_known_folder("{00000000-0000-0000-0000-000000000000}\\a.exe", r), "{00000000-0000-0000-0000-000000000000}\\a.exe");
}

/// Live check on this PC (run with --ignored): counts only, never app
/// names or paths.
#[test]
#[ignore]
fn live_windows_pins_import_and_resolve() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let blob = read_favorites().unwrap_or_default();
    let lists = parse_favorites(&blob).len();
    let list = import_windows_pins();
    let apps = list.iter().filter(|e| matches!(pin_target(e), PinTarget::App(_))).count();
    let links = list.iter().filter(|e| e.to_lowercase().ends_with(".lnk")).count();
    let keys: Vec<PinKeys> = list.iter().map(|e| keys_for(e)).collect();
    let ids = keys.iter().filter(|k| k.aumid.is_some()).count();
    let exes = keys.iter().filter(|k| k.exe.as_deref().is_some_and(|e| std::path::Path::new(e).exists())).count();
    let none = keys.iter().filter(|k| k.aumid.is_none() && k.exe.is_none()).count();
    println!(
        "blob {} bytes, end mark {}, item lists {lists}, pins {} (apps {apps}, shortcuts {links}), keys: app id {ids}, existing program {exes}, nothing {none}",
        blob.len(),
        blob.last() == Some(&0xFF),
        list.len()
    );
    // An uninstalled app's pin can linger in Windows' list; it's skipped.
    assert!(list.len() <= lists);
    let opens = list.iter().filter(|e| crate::taskbar::icons::opens(e)).count();
    println!("pins that open something: {opens} of {}", list.len());
    assert_eq!(opens, list.len(), "every imported pin opens something");
    assert_eq!(none, 0);
}

#[test]
fn pinning_adds_once_and_unpinning_removes_by_slot() {
    let list = vec!["E:\\a.exe".to_string(), "shell:AppsFolder\\Pkg!App".to_string()];
    assert_eq!(pinned_with(&list, "E:\\c.exe"), vec!["E:\\a.exe", "shell:AppsFolder\\Pkg!App", "E:\\c.exe"]);
    assert_eq!(pinned_with(&list, "SHELL:APPSFOLDER\\pkg!app"), list);
    assert_eq!(pinned_with(&list, ""), list);
    assert_eq!(pinned_without(&list, 0), vec!["shell:AppsFolder\\Pkg!App"]);
    assert_eq!(pinned_without(&list, 5), list);
}

#[test]
fn app_ids_from_windows_are_checked_before_use() {
    assert!(valid_app_id("Microsoft.WindowsStore_8wekyb3d8bbwe!App"));
    assert!(valid_app_id("{6D809377-6AF0-444B-8957-A3773F02200E}\\Steam\\steam.exe"));
    assert!(valid_app_id("Chrome"));
    assert!(!valid_app_id(""));
    assert!(!valid_app_id("a!b\" /root,C:\\x"));
    assert!(!valid_app_id("a!b\nc"));
    assert!(!valid_app_id(&"a".repeat(600)));
    let w = |id: &str| TaskWindow { hwnd: 1, title: String::new(), aumid: Some(id.into()), exe: "C:\\p.exe".into() };
    assert_eq!(entry_for_window(&w("Pkg!App")), "shell:AppsFolder\\Pkg!App");
    assert_eq!(entry_for_window(&w("x\" /select,C:\\y")), "C:\\p.exe");
}

#[test]
fn pin_entries_name_an_app_or_a_path() {
    assert_eq!(pin_target("SHELL:AppsFolder\\Pkg!App"), PinTarget::App("Pkg!App".into()));
    assert_eq!(pin_target("E:\\x.exe"), PinTarget::Path("E:\\x.exe".into()));
}

fn list(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_pin_made_in_windows_since_last_time_joins_the_end_of_the_dock() {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let dock = list(&["a", "b"]);
    let merged = merge_new_pins(&dock, &list(&["a", "b", "c"]), &list(&["a", "b"]), same);
    assert_eq!(merged, list(&["a", "b", "c"]));
}

#[test]
fn a_pin_taken_off_the_dock_stays_off_while_windows_keeps_it() {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    // "b" was seen before and the person unpinned it from the dock.
    let merged = merge_new_pins(&list(&["a"]), &list(&["a", "b"]), &list(&["a", "b"]), same);
    assert_eq!(merged, list(&["a"]));
}

#[test]
fn an_app_already_on_the_dock_is_not_added_twice() {
    // Written differently, but the same app.
    let same = |a: &str, b: &str| a.trim_start_matches("x:").eq_ignore_ascii_case(b.trim_start_matches("x:"));
    let merged = merge_new_pins(&list(&["x:C"]), &list(&["c", "d"]), &list(&[]), same);
    assert_eq!(merged, list(&["x:C", "d"]));
}

#[test]
fn a_pin_unpinned_in_windows_comes_off_the_dock_too() {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    // "b" was on Windows' taskbar and was unpinned there, from Start say.
    let kept = drop_unpinned(&list(&["a", "b", "c"]), &list(&["a"]), &list(&["a", "b"]), same);
    // "c" was only ever on the dock: it stays.
    assert_eq!(kept, list(&["a", "c"]));
}

#[test]
fn written_differently_an_unpinned_app_still_comes_off() {
    let same = |a: &str, b: &str| a.trim_start_matches("x:").eq_ignore_ascii_case(b.trim_start_matches("x:"));
    let kept = drop_unpinned(&list(&["x:B", "a"]), &list(&["a"]), &list(&["a", "b"]), same);
    assert_eq!(kept, list(&["a"]));
}
