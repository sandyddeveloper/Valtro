use std::path::Path;
use std::time::Duration;

use super::apply::{all_show, settled};
use super::catalog::fetched;
use super::desk::Slot;
use super::sources::{self, SECTIONS, THUMB};
use super::store::{Kept, WallpaperStore};
use super::{Pick, screen_size};
use crate::calendar::dates::Day;
use crate::net::Net;
use crate::render::image::{decode_pixels, save_cut};

const FOLDER: &str = r"E:\App\data\wallpapers";

fn slot(path: &str) -> Slot {
    Slot { screen: "A".into(), path: path.into() }
}

#[test]
fn our_pictures_on_the_desktop_are_recognised() {
    let folder = Path::new(FOLDER);
    let ours_path = r"e:\app\DATA\wallpapers\OHR.OldTown_EN-US123_1920x1080.jpg";
    assert_eq!(WallpaperStore::current(&[slot(ours_path)], folder), Pick::Picture("OHR.OldTown_EN-US123".into()));
    // The same file elsewhere, another of the folder's files, no picture.
    for other in [r"D:\OHR.OldTown_EN-US123_1920x1080.jpg", r"E:\App\data\wallpapers\yours-1-0.jpg", ""] {
        assert_eq!(WallpaperStore::current(&[slot(other)], folder), Pick::Yours, "{other}");
    }
    assert_eq!(WallpaperStore::current(&[], folder), Pick::Yours);
}

#[test]
fn copies_keep_a_picture_extension() {
    assert_eq!(WallpaperStore::copy_ext(Path::new(r"C:\a\Holiday.PNG")), "png");
    assert_eq!(WallpaperStore::copy_ext(Path::new(r"C:\a\TranscodedWallpaper")), "jpg");
    assert_eq!(WallpaperStore::copy_ext(Path::new(r"C:\a\odd.jp g")), "jpg");
}

#[test]
fn kept_state_reads_back_and_an_old_file_still_reads() {
    let k = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into())], daily: "OHR.X_1".into(), ..Kept::default() };
    assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&k).unwrap()).unwrap(), k);
    assert_eq!(serde_json::from_str::<Kept>("{}").unwrap(), Kept::default());
}

#[test]
fn pictures_on_the_desktop_and_the_users_own_are_never_deleted() {
    let folder = Path::new(FOLDER);
    let shown = [slot(r"E:\App\data\wallpapers\wh-ly9qzq-jpg_1920x1080.jpg")];
    assert!(!WallpaperStore::can_go("wh-ly9qzq-jpg_1920x1080.jpg", &shown, &[], folder));
    assert!(WallpaperStore::can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &[], folder));
    // Another virtual desktop still shows it.
    let elsewhere = [r"e:\app\data\wallpapers\OHR.Old_EN-US1_1920x1080.jpg".to_string()];
    assert!(!WallpaperStore::can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &elsewhere, folder));
    for name in ["yours-1-0.jpg", "yours-1-0.png", "kept.json", "list-calm.json", "holiday.jpg"] {
        assert!(!WallpaperStore::can_go(name, &shown, &[], folder), "{name}");
    }
}

#[test]
fn nothing_is_deleted_while_windows_does_not_say_what_it_shows() {
    // What happened: "no picture" was taken for "this one isn't needed".
    for slots in [vec![], vec![slot("")], vec![slot(r"D:\a.jpg"), slot("")]] {
        assert!(!WallpaperStore::can_go("wh-ly9qzq-jpg_1920x1080.jpg", &slots, &[], Path::new(FOLDER)));
    }
}

#[test]
fn an_empty_desktop_never_replaces_the_picture_kept() {
    let folder = Path::new(FOLDER);
    let kept = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into())], ..Kept::default() };
    assert!(!WallpaperStore::is_new_own(&slot(""), &kept, folder));
    // A plain-colour desktop is remembered when nothing was kept yet.
    assert!(WallpaperStore::is_new_own(&slot(""), &Kept::default(), folder));
    // The user put up another of their own since: that one is kept now.
    assert!(WallpaperStore::is_new_own(&slot(r"D:\new.jpg"), &kept, folder));
    for already in [r"E:\App\data\wallpapers\yours-1-0.jpg", r"E:\App\data\wallpapers\ps-7_1920x1080.jpg", r"D:\Old\data\wallpapers\ps-7_1920x1080.jpg"] {
        assert!(!WallpaperStore::is_new_own(&slot(already), &kept, folder), "{already}");
    }
}

#[test]
fn each_screen_keeps_its_own_picture() {
    let folder = Path::new(FOLDER);
    let kept = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into()), ("B".into(), "yours-1-1.jpg".into())], daily: "d".into(), ..Kept::default() };
    // The other screen's copy stays when one gets a new picture.
    let next = WallpaperStore::with_own(&kept, "B", "yours-2-0.png".into());
    assert_eq!(next, Kept { yours: vec![("A".into(), "yours-1-0.jpg".into()), ("B".into(), "yours-2-0.png".into())], daily: "d".into(), ..Kept::default() });
    // Going back: A its own, B gone, C (new) the first there is.
    let on = |screen: &str| Slot { screen: screen.into(), path: "x".into() };
    let back = WallpaperStore::own_slots(&next, &[on("A"), on("C")], folder);
    assert_eq!(back.iter().map(|s| s.screen.as_str()).collect::<Vec<_>>(), ["A", "C"]);
    assert!(back.iter().all(|s| s.path.ends_with("yours-1-0.jpg")));
}

#[test]
fn a_change_counts_only_once_windows_shows_it() {
    // As measured: the old path for a while, then the new one.
    let asked = std::cell::Cell::new(0);
    let slow = || {
        asked.set(asked.get() + 1);
        vec![slot(if asked.get() < 4 { r"D:\old.jpg" } else { r"D:\NEW.jpg" })]
    };
    let new = Path::new(r"D:\new.jpg");
    assert!(settled(|s| all_show(s, new), slow, Duration::from_secs(5)));
    assert_eq!(asked.get(), 4);
    assert!(!settled(|s| all_show(s, new), || vec![slot("")], Duration::from_millis(60)));
    assert!(!all_show(&[], new));
}

/// By hand: `cargo test every_section_gives_pictures -- --ignored --nocapture`.
/// Asks the services only; the wallpaper stays as it is.
#[test]
#[ignore]
fn every_section_gives_pictures() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let net = Net::new().unwrap();
    let (day, size) = (Day::today().number(), screen_size());
    for (s, name, _) in SECTIONS {
        let kw = if s == super::Section::Keyword { "avengers" } else { "" };
        let got = sources::fetch_for(&net, s, kw, crate::config::WallpaperQuality::Best8K, day, size).unwrap();
        let tomorrow = sources::fetch_for(&net, s, kw, crate::config::WallpaperQuality::Best8K, day + 1, size).unwrap();
        assert!(got.len() >= 8, "{name}: {}", got.len());
        let first = &got[0].id;
        fetched(&net, first, THUMB, true).unwrap_or_else(|e| panic!("{name} card: {e}"));
        let full = fetched(&net, first, size, false).unwrap_or_else(|e| panic!("{name}: {e}"));
        let file = std::env::temp_dir().join("valtro-section.jpg");
        save_cut(&full, size, &file).unwrap();
        let cut = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let (w, h, _) = decode_pixels(&cut, 10_000).unwrap();
        assert_eq!((w, h), size);
        println!("{name}: {} pictures, {} KB -> {} KB, new tomorrow: {}", got.len(), full.len() / 1024, cut.len() / 1024, tomorrow[0] != got[0]);
    }
}
