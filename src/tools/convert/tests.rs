use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::HSTRING;

use super::files::{UNREADABLE, Unfinished, place, until_free};
use super::*;
use crate::tools::office::Made;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn files_are_told_apart_by_their_endings() {
    assert_eq!(kind_of("D:\\a.JPG"), Some(Kind::Picture));
    assert_eq!(kind_of("D:\\a.flac"), Some(Kind::Sound));
    assert_eq!(kind_of("D:\\a.mkv"), Some(Kind::Video));
    assert_eq!(kind_of("D:\\a.DOCX"), Some(Kind::Document));
    assert_eq!(kind_of("D:\\a.pdf"), Some(Kind::Pdf));
    assert_eq!(kind_of("D:\\a.csv"), Some(Kind::Sheet));
    assert_eq!(kind_of("D:\\a.ppt"), Some(Kind::Slides));
    assert_eq!(kind_of("D:\\a.exe"), None);
    assert!(endings().all(|e| kind_of(&format!("a.{e}")).is_some()));
    assert_eq!(kind_of("D:\\folder"), None);
}

#[test]
fn a_mixed_lot_goes_by_the_first_that_can_be_converted() {
    let (k, f) = together(&s(&["x.zip", "a.png", "b.mp3", "c.jpg"])).unwrap();
    assert_eq!((k, f), (Kind::Picture, s(&["a.png", "c.jpg"])));
    assert!(together(&s(&["x.zip"])).is_none());
}

#[test]
fn the_format_it_already_has_is_not_offered() {
    let offers = |k, f: &[&str]| offers(k, &s(f), Some(Engine::Office));
    assert!(!offers(Kind::Picture, &["a.jpeg"]).contains(&To::Jpg));
    assert!(offers(Kind::Picture, &["a.jpeg", "b.png"]).contains(&To::Jpg));
    assert_eq!(offers(Kind::Document, &["a.docx"]), [To::Pdf, To::Txt, To::Rtf, To::Jpg, To::Png]);
    assert!(offers(Kind::Document, &["a.doc"]).contains(&To::Docx));
    let film = offers(Kind::Video, &["a.mp4"]);
    assert!(!film.contains(&To::Mp4) && film.contains(&To::Mp4Small) && film.contains(&To::Mp3));
}

#[test]
fn without_an_office_only_what_windows_can_do_is_offered() {
    assert_eq!(offers(Kind::Pdf, &s(&["a.pdf"]), None), [To::Jpg, To::Png]);
    assert!(offers(Kind::Document, &s(&["a.docx"]), None).is_empty());
    assert!(!offers(Kind::Picture, &s(&["a.webp"]), None).is_empty());
    assert!(offers(Kind::Pdf, &s(&["a.pdf"]), Some(Engine::Libre)).contains(&To::Docx));
}

#[test]
fn several_results_get_a_folder_of_their_own() {
    let dir = std::env::temp_dir().join(format!("np-place-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("in")).unwrap();
    let go = AtomicBool::new(false);
    let made = |names: &[&str]| -> Vec<Made> {
        let file = |(i, n): (usize, &&str)| {
            let p = dir.join("in").join(format!("{i}"));
            std::fs::write(&p, [i as u8]).unwrap();
            (p, n.to_string())
        };
        names.iter().enumerate().map(file).collect()
    };
    assert_eq!(place(&made(&["Only"]), &dir, "a", "csv", &go).unwrap(), dir.join("a.csv"));
    let pages = place(&made(&[""; 10]), &dir, "a", "png", &go).unwrap();
    assert!(pages == dir.join("a") && pages.join("a 01.png").exists() && pages.join("a 10.png").exists());
    // Names files can't have, and two that end up the same.
    let sheets = place(&made(&["In|Out", "In\"Out"]), &dir, "a", "csv", &go).unwrap();
    assert_eq!(sheets, dir.join("a (2)"));
    assert!(sheets.join("a - In_Out.csv").exists() && sheets.join("a - In_Out (2).csv").exists());
    // Stopped: no half-filled folder stays.
    go.store(true, Ordering::Relaxed);
    assert!(place(&made(&["", ""]), &dir, "b", "png", &go).is_err());
    assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with('b')));
    assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().contains(".part")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_is_ever_written_over() {
    let d = Path::new("D:\\x");
    assert_eq!(free_name(d, "a", "png", |_| false), d.join("a.png"));
    let taken = [d.join("a.png"), d.join("a (2).png")];
    assert_eq!(free_name(d, "a", "png", |p| taken.contains(&p.to_path_buf())), d.join("a (3).png"));
}

#[test]
fn a_name_taken_meanwhile_is_left_alone() {
    let dir = std::env::temp_dir().join(format!("np-taken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let part = Unfinished::begin(&dir, "a.png").unwrap();
    std::fs::write(&part.0, b"new").unwrap();
    // Someone else saves under the name while it is being made.
    let taken = dir.join("a.png");
    let raced = std::cell::Cell::new(false);
    let (path, ()) = until_free(&dir, "a", "png", |p| {
        if !raced.replace(true) {
            std::fs::write(&taken, b"theirs").unwrap();
        }
        unsafe { MoveFileExW(&HSTRING::from(part.0.as_path()), &HSTRING::from(p), MOVE_FILE_FLAGS(0)) }
            .map_err(io::Error::from)
    })
    .unwrap();
    assert_eq!((std::fs::read(&taken).unwrap(), std::fs::read(&path).unwrap()), (b"theirs".to_vec(), b"new".to_vec()));
    let again = Unfinished::begin(&dir, "a.png").unwrap().finish(&dir, "a", "png").unwrap();
    assert!(again.ends_with("a (3).png"));
    // Never finished: gone.
    let p = Unfinished::begin(&dir, "b.png").unwrap();
    let name = p.0.clone();
    drop(p);
    assert!(!name.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pictures_are_converted_beside_the_originals() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let dir = std::env::temp_dir().join(format!("np-convert-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wic = picture::factory().unwrap();
    let files: Vec<String> = ["a.png", "b.png"]
        .map(|n| {
            let p = dir.join(n);
            std::fs::write(&p, picture::encode(&wic, 2, 1, &[9, 9, 9, 255, 0, 0, 0, 0], picture::Format::Png).unwrap())
                .unwrap();
            p.to_string_lossy().into_owned()
        })
        .to_vec();
    let go = AtomicBool::new(false);
    let made = convert(&files, Kind::Picture, To::Jpg, &go, &|_| {}).made;
    assert_eq!(made.len(), 2);
    assert!(std::fs::read(&made[0]).unwrap().starts_with(&[0xFF, 0xD8]));
    let one = convert(&files, Kind::Picture, To::Pdf, &go, &|_| {}).made;
    assert_eq!(one.len(), 1);
    assert!(std::fs::read(&one[0]).unwrap().windows(8).any(|w| w == b"/Count 2"));
    // Stopped: nothing new, and no message.
    // A bad one in the middle: the others are made, and it is named.
    let bad = dir.join("bad.png");
    std::fs::write(&bad, b"no picture").unwrap();
    let mixed = [files[0].clone(), bad.to_string_lossy().into_owned(), files[1].clone()];
    let o = convert(&mixed, Kind::Picture, To::Bmp, &go, &|_| {});
    assert_eq!((o.made.len(), o.failed.as_slice(), o.why.as_str()), (2, &mixed[1..2], UNREADABLE));
    let o = convert(&mixed, Kind::Picture, To::Pdf, &go, &|_| {});
    assert!(o.made.is_empty() && o.why.ends_with("bad.png"));
    go.store(true, Ordering::Relaxed);
    assert_eq!(convert(&files, Kind::Picture, To::Jpg, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
    assert!(files.iter().all(|f| Path::new(f).exists()));
    let left = std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "part"));
    assert!(!left, "an unfinished file stayed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Needs Microsoft Office; NP_DOCS is a folder with a.docx, a.pdf, b.xlsx,
/// c.pptx, lockeda.docx, locked.xlsx and lockedc.pptx.
#[test]
#[ignore]
fn office_converts_documents() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let dir = PathBuf::from(std::env::var("NP_DOCS").expect("NP_DOCS"));
    std::fs::write(dir.join("n.csv"), "চা,10\nকফি,20\n").unwrap();
    std::fs::write(dir.join("n.txt"), "চা and coffee\n").unwrap();
    let go = AtomicBool::new(false);
    let run = |file: &str, to: To| {
        let since = Instant::now();
        let path = dir.join(file).to_string_lossy().into_owned();
        let before = std::fs::read(&path).unwrap();
        let kind = kind_of(&path).unwrap();
        let o = convert(&[path.clone()], kind, to, &go, &|_| {});
        assert_eq!(std::fs::read(&path).unwrap(), before, "{file} was changed");
        let name = |p: &String| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
        println!(
            "{file} -> {}: {:?} {} ({} ms)",
            to.label(),
            o.made.iter().map(name).collect::<Vec<_>>(),
            o.why,
            since.elapsed().as_millis()
        );
        o
    };
    let pairs = [
        ("a.docx", To::Pdf),
        ("a.docx", To::Txt),
        ("a.docx", To::Rtf),
        ("a.docx", To::Jpg),
        ("n.txt", To::Docx),
        ("a.pdf", To::Docx),
        ("a.pdf", To::Txt),
        ("a.pdf", To::Png),
        ("b.xlsx", To::Pdf),
        ("b.xlsx", To::Csv),
        ("n.csv", To::Xlsx),
        ("c.pptx", To::Pdf),
        ("c.pptx", To::Png),
        ("b.pdf", To::Jpg),
    ];
    for (file, to) in pairs {
        assert_eq!(run(file, to).made.len(), 1, "{file}");
    }
    for file in ["lockeda.docx", "locked.xlsx", "lockedc.pptx"] {
        assert_eq!(run(file, To::Pdf).why, super::super::pages::LOCKED);
    }
    // Stopped while Word is at it.
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(700));
            go.store(true, Ordering::Relaxed);
        });
        let o = run("a.pdf", To::Docx);
        assert!(o.stopped && o.made.is_empty());
    });
}
