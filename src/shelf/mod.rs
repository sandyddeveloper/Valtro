//! The File shelf: files dropped on the island wait here until dragged out again.

pub mod drop;
pub mod panel;
#[cfg(test)]
mod panel_tests;
mod render;
mod share_qr;

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::taskbar::icons::{icon_pixels, thumbnail_pixels};

pub const MOST: usize = 60;
const PICTURE_PX: i32 = 112;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub path: String,
    #[serde(default)]
    pub out: bool,
}

impl Item {
    pub fn name(&self) -> String {
        Path::new(&self.path).file_name().map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub items: Vec<Item>,
    pub moves: bool,
}

#[derive(Debug)]
pub enum News {
    Over { x: i32, y: i32, convert: bool },
    Left,
    Dropped { files: Vec<String>, x: i32, y: i32, convert: bool },
    Looked(Vec<(String, bool)>),
    Picture { of: String, size: (u32, u32), pixels: Vec<u8> },
}

pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn with(list: &[Item], files: &[String]) -> (Vec<Item>, bool) {
    let mut out = list.to_vec();
    for f in files {
        if let Some(i) = out.iter_mut().find(|i| same(&i.path, f)) {
            i.out = false;
        } else if out.len() < MOST {
            out.push(Item { path: f.clone(), out: false });
        } else {
            return (out, false);
        }
    }
    (out, true)
}

pub fn without_moved(list: &[Item], looked: &[(String, bool)]) -> Vec<Item> {
    let gone = |i: &Item| looked.iter().any(|(p, there)| !there && same(p, &i.path));
    list.iter().filter(|i| !(i.out && gone(i))).cloned().collect()
}

fn is_there(path: &str) -> bool {
    !matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound)
}

fn look(all: Vec<String>, bare: Vec<String>, wait: Duration, tx: EventSender) {
    let spawned = std::thread::Builder::new().name("shelf".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        std::thread::sleep(wait);
        let looked = all.into_iter().map(|p| (is_there(&p), p)).map(|(there, p)| (p, there)).collect();
        tx.send(AppEvent::Shelf(News::Looked(looked)));
        for of in bare {
            match thumbnail_pixels(&of, PICTURE_PX).or_else(|_| icon_pixels(&of, PICTURE_PX)) {
                Ok((w, h, pixels)) => tx.send(AppEvent::Shelf(News::Picture { of, size: (w, h), pixels })),
                Err(e) => log::debug(&format!("shelf: no picture: {e}")),
            }
        }
    });
    if let Err(e) = spawned {
        log::debug(&format!("shelf thread failed: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn paths(l: &[Item]) -> Vec<&str> {
        l.iter().map(|i| i.path.as_str()).collect()
    }

    #[test]
    fn files_are_there_once_and_not_more_than_fit() {
        let (a, all) = with(&[], &s(&["D:/a.txt", "D:/b.txt", "d:/A.TXT"]));
        assert_eq!((paths(&a), all), (vec!["D:/a.txt", "D:/b.txt"], true));
        let many: Vec<String> = (0..MOST + 1).map(|i| format!("{i}")).collect();
        let (b, all) = with(&[], &many);
        assert_eq!((b.len(), all), (MOST, false));
        assert!(with(&b, &s(&["3"])).1);
    }

    #[test]
    fn only_those_dragged_out_leave_when_they_are_gone() {
        let item = |p: &str, out| Item { path: p.into(), out };
        let list = [item("moved", true), item("copied", true), item("on a stick", false)];
        let looked = [("moved".to_string(), false), ("copied".into(), true), ("on a stick".into(), false)];
        assert_eq!(paths(&without_moved(&list, &looked)), ["copied", "on a stick"]);
        let (again, _) = with(&list, &s(&["moved"]));
        assert_eq!(without_moved(&again, &looked).len(), 3);
    }

    #[test]
    fn files_are_found_or_not() {
        assert!(is_there(&std::env::temp_dir().to_string_lossy()));
        assert!(!is_there(&kept_name()));
    }

    fn kept_name() -> String {
        crate::kept::test_file("shelf-none").to_string_lossy().into_owned()
    }

    #[test]
    fn names_are_the_last_part() {
        let name = |p: &str| Item { path: p.into(), out: false }.name();
        assert_eq!((name("D:/x/holiday.png").as_str(), name("D:/").as_str()), ("holiday.png", "D:/"));
    }
}
