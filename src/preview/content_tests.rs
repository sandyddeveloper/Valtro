use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_SYSTEM};

use super::content::*;

#[test]
fn sizes_read_as_in_explorer() {
    assert_eq!(size_text(512), "512 bytes");
    assert_eq!(size_text(2_516_582), "2.4 MB");
    assert_eq!(size_text(50 * 1024 * 1024), "50 MB");
    assert_eq!(size_text(1_000 * 1024), "1.0 MB");
}

#[test]
fn text_is_told_from_everything_else() {
    assert_eq!(as_text("héllo".as_bytes(), false).as_deref(), Some("héllo"));
    assert_eq!(as_text(b"\xEF\xBB\xBFhi", false).as_deref(), Some("hi"));
    assert_eq!(as_text(b"\xFF\xFEh\0i\0", false).as_deref(), Some("hi"));
    assert_eq!(as_text(b"PK\x03\x04\0\0", false), None);
    assert_eq!(as_text(b"\x89\xFF\xFE", false), None);
}

#[test]
fn a_text_cut_inside_a_letter_is_still_text() {
    let b = "abcé".as_bytes();
    assert_eq!(as_text(&b[..4], true).as_deref(), Some("abc"));
    assert_eq!(as_text(&b[..4], false), None);
}

#[test]
fn a_folder_lists_its_folders_first_in_explorers_order() {
    let item = |n: &str, folder: bool| Item { name: n.into(), folder };
    let mut v = vec![item("b 10.txt", false), item("Zeta", true), item("b 2.txt", false), item("alpha", true), item("A.txt", false)];
    sort_items(&mut v);
    let names: Vec<&str> = v.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["alpha", "Zeta", "A.txt", "b 2.txt", "b 10.txt"]);
    assert!(hidden(FILE_ATTRIBUTE_HIDDEN.0 | 0x20) && hidden(FILE_ATTRIBUTE_SYSTEM.0) && !hidden(0x20));
}

#[test]
fn files_only_in_the_cloud_are_not_read() {
    assert!(elsewhere(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | 0x20));
    assert!(!elsewhere(0x20));
}

#[test]
fn a_text_file_and_its_folder_load() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let dir = std::env::temp_dir().join(format!("np-preview-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    std::fs::write(&file, "one\ntwo").unwrap();
    let l = load(&file.to_string_lossy());
    assert_eq!(l.name, "note.txt");
    assert!(l.facts.starts_with("7 bytes  ·  "), "{}", l.facts);
    assert!(matches!(&l.body, Body::Text(t) if t == "one\ntwo"));
    let folder = load(&dir.to_string_lossy());
    assert!(folder.facts.starts_with("Folder with 1 item"));
    assert!(matches!(&folder.body, Body::Folder(items) if items == &[Item { name: "note.txt".into(), folder: false }]));
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir(&dir);
}
