use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::capture::{Shot, keep, newest};
use crate::layout::RectI;
use crate::render::picture;

fn numbered(at: RectI) -> Shot {
    let px = (0..at.width() * at.height()).flat_map(|i| [i as u8, 0, 0, 0xFF]).collect();
    Shot { at, px }
}

#[test]
fn cutting_takes_the_right_pixels_on_a_screen_left_of_the_main_one() {
    let s = numbered(RectI { left: -4, top: 0, right: 0, bottom: 3 });
    let c = s.cut(RectI { left: -3, top: 1, right: -1, bottom: 3 }).unwrap();
    let firsts: Vec<u8> = c.px.chunks_exact(4).map(|p| p[0]).collect();
    assert_eq!(firsts, [5, 6, 9, 10]);
    assert_eq!(s.cut(RectI { left: -2, top: 2, right: 9, bottom: 9 }).unwrap().at, RectI { left: -2, top: 2, right: 0, bottom: 3 });
    assert!(s.cut(RectI { left: 5, top: 0, right: 9, bottom: 3 }).is_none());
}

#[test]
fn the_newest_pictures_come_first() {
    let t = |s| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
    let files = vec![("a.png".into(), t(1)), ("notes.txt".into(), t(9)), ("b.PNG".into(), t(5))];
    assert_eq!(newest(files), [PathBuf::from("b.PNG"), PathBuf::from("a.png")]);
}

#[test]
fn a_screenshot_is_kept_as_a_png_of_its_size() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let dir = std::env::temp_dir().join(format!("np-shot-{}", std::process::id()));
    let s = keep(&numbered(RectI { left: 0, top: 0, right: 5, bottom: 3 }), &dir).unwrap();
    let wic = picture::factory().unwrap();
    assert_eq!(picture::size(&picture::open(&wic, &s.file).unwrap()).unwrap(), (5, 3));
    assert!(s.file.file_name().unwrap().to_string_lossy().starts_with("Screenshot 2"));
    let _ = std::fs::remove_dir_all(&dir);
}
