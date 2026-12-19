use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::index::{look, path_of, question, words, worth_showing};

#[test]
fn what_is_typed_cannot_change_the_question() {
    let q = question("a' OR 1=1 --\"*").unwrap_or_default();
    assert!(q.is_empty() || !q.contains("1=1"));
    let q = question("o'neil \"x\" report%").unwrap();
    assert!(q.contains("CONTAINS(System.FileName,'\"o*\" AND \"neil*\" AND \"x*\" AND \"report*\"')"));
}

#[test]
fn joined_letters_stay_one_word() {
    assert_eq!(words("ক্যালেন্ডার হিন্দী"), ["ক্যালেন্ডার", "হিন্দী"]);
    assert_eq!(words("हिन्दी.txt"), ["हिन्दी", "txt"]);
    assert_eq!(words("cafe\u{301} menu"), ["cafe\u{301}", "menu"]);
}

#[test]
fn one_letter_is_too_little_to_ask_for() {
    assert_eq!(question("a"), None);
    assert_eq!(question("  '' "), None);
    assert!(question("re").is_some());
}

#[test]
fn the_index_is_asked_for_real_paths_not_shown_names() {
    let q = question("report").unwrap();
    assert!(q.contains("SELECT TOP 800 System.ItemUrl FROM"), "{q}");
    assert!(!q.contains("ItemPathDisplay"));
}

#[test]
fn a_file_url_becomes_the_path_to_open() {
    assert_eq!(path_of("file:C:/Users/Public/Desktop/Brave.lnk").as_deref(), Some("C:\\Users\\Public\\Desktop\\Brave.lnk"));
    assert_eq!(path_of("FILE:D:/a b/#1 100% ü.txt").as_deref(), Some("D:\\a b\\#1 100% ü.txt"));
    for no in ["file://server/share/a.txt", "mapi://x", "file:", "file:C:", "C:/a.txt", "fıle:C:/a.txt", ""] {
        assert_eq!(path_of(no), None, "{no:?}");
    }
}

#[test]
fn files_programs_keep_for_themselves_are_left_out() {
    assert!(worth_showing("D:\\work\\report.docx"));
    assert!(!worth_showing("D:\\x\\node_modules\\a\\readme.md"));
    assert!(!worth_showing("C:\\Users\\me\\AppData\\Local\\a.txt"));
    assert!(!worth_showing("D:\\x\\.git\\config"));
    assert!(!worth_showing("D:\\x\\~$report.docx"));
    assert!(!worth_showing("mail item"));
}

#[test]
#[ignore]
fn index_answers_on_this_pc() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut index = None;
    for q in ["re", "read", "pic"] {
        let t = std::time::Instant::now();
        let found = look(&mut index, &question(q).unwrap()).expect("index");
        println!("{q}: {} files in {} ms", found.len(), t.elapsed().as_millis());
    }
}
