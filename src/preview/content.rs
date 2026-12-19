//! What a preview shows of a file, loaded away from the UI.

use std::fs::{File, Metadata};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_SYSTEM,
};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::HSTRING;

use crate::calendar::dates::Day;
use crate::i18n::{tr, trf};
use crate::log;
use crate::render::picture;
use crate::search::split_path;
use crate::taskbar::icons::{icon_pixels, thumbnail_pixels};

const PICTURE_PX: u32 = 2048;
const THUMB_PX: i32 = 1024;
const ICON_PX: i32 = 256;
const TEXT_BYTES: u64 = 256 * 1024;
const FOLDER_COUNT: usize = 10_000;
const FOLDER_ROWS: usize = 1_000;

pub struct Pixels {
    pub size: (u32, u32),
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixels {:?}", self.size)
    }
}

#[derive(Debug)]
pub enum Body {
    Picture(Pixels),
    Text(String),
    Icon(Option<Pixels>),
    Handler(windows::core::GUID, Option<Pixels>),
    Folder(Vec<Item>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
}

#[derive(Debug)]
pub struct Loaded {
    pub path: String,
    pub name: String,
    pub facts: String,
    pub body: Body,
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return trf("{} bytes", &[&bytes]);
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1000.0 && unit + 1 < UNITS.len() {
        v /= 1024.0;
        unit += 1;
    }
    if v < 10.0 { format!("{v:.1} {}", UNITS[unit]) } else { format!("{v:.0} {}", UNITS[unit]) }
}

pub(super) fn as_text(bytes: &[u8], cut: bool) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.contains(&0) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s.to_string()),
        Err(e) if cut && e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok().map(String::from),
        Err(_) => None,
    }
}

pub(super) fn elsewhere(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE).0 != 0
}

fn ending(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn picture_body(path: &str) -> Option<(Body, (u32, u32))> {
    let read = || -> windows::core::Result<_> {
        let wic = picture::factory()?;
        let p = picture::open(&wic, Path::new(path))?;
        let full = picture::size(&p)?;
        let (w, h, data) = picture::pixels(&wic, &p, PICTURE_PX)?;
        Ok((Body::Picture(Pixels { size: (w, h), data }), full))
    };
    read().inspect_err(|e| log::debug(&format!("preview: a picture can't be read: {e}"))).ok()
}

fn text_body(path: &str, len: u64) -> Option<Body> {
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(TEXT_BYTES).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        return None;
    }
    as_text(&bytes, len > TEXT_BYTES).map(Body::Text)
}

fn other_body(path: &str) -> Body {
    if let Ok((w, h, data)) = thumbnail_pixels(path, THUMB_PX) {
        return Body::Picture(Pixels { size: (w, h), data });
    }
    icon_body(path)
}

fn handled(path: &str) -> Option<Body> {
    let clsid = super::handler::handler_for(path)?;
    let under = match other_body(path) {
        Body::Picture(p) | Body::Icon(Some(p)) => Some(p),
        _ => None,
    };
    Some(Body::Handler(clsid, under))
}

fn icon_body(path: &str) -> Body {
    let icon = icon_pixels(path, ICON_PX).map(|(w, h, data)| Pixels { size: (w, h), data });
    Body::Icon(icon.ok())
}

fn changed(m: &Metadata) -> Option<String> {
    Day::of_file_time(m.last_write_time()).map(|d| d.text("d MMM yyyy"))
}

fn folder_fact(count: Option<usize>) -> String {
    match count {
        Some(1) => tr("Folder with 1 item").into(),
        Some(FOLDER_COUNT) => tr("Folder with 10,000 items or more").into(),
        Some(n) => trf("Folder with {} items", &[&n]),
        None => tr("Folder").into(),
    }
}

pub(super) fn hidden(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 != 0
}

pub(super) fn sort_items(items: &mut [Item]) {
    items.sort_by(|a, b| {
        let named = || unsafe { StrCmpLogicalW(&HSTRING::from(&a.name), &HSTRING::from(&b.name)) }.cmp(&0);
        b.folder.cmp(&a.folder).then_with(named)
    });
}

fn folder_items(path: &str) -> Option<(Vec<Item>, usize)> {
    let mut items: Vec<Item> = std::fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            (!hidden(m.file_attributes())).then(|| Item { name: e.file_name().to_string_lossy().into_owned(), folder: m.is_dir() })
        })
        .take(FOLDER_COUNT)
        .collect();
    let count = items.len();
    sort_items(&mut items);
    items.truncate(FOLDER_ROWS);
    Some((items, count))
}

pub fn load(path: &str) -> Loaded {
    let name = Some(split_path(path.trim_end_matches('\\')).0).filter(|n| !n.is_empty()).unwrap_or(path).to_string();
    let Ok(m) = std::fs::metadata(path) else {
        return Loaded { path: path.into(), name, facts: tr("Can't be read").into(), body: other_body(path) };
    };
    let mut facts = Vec::new();
    let body = if m.is_dir() {
        let read = folder_items(path);
        facts.push(folder_fact(read.as_ref().map(|r| r.1)));
        match read {
            Some((items, _)) if !items.is_empty() => Body::Folder(items),
            _ => other_body(path),
        }
    } else if elsewhere(m.file_attributes()) {
        facts.push(size_text(m.len()));
        facts.push(tr("not on this PC yet").into());
        icon_body(path)
    } else {
        let kind = ending(path);
        let seen = picture::ENDINGS.contains(&kind.as_str()).then(|| picture_body(path)).flatten();
        let body = match seen {
            Some((b, (w, h))) => {
                facts.push(format!("{w} × {h}"));
                Some(b)
            }
            None if kind == "pdf" => None,
            None => text_body(path, m.len()),
        };
        facts.push(size_text(m.len()));
        body.unwrap_or_else(|| handled(path).unwrap_or_else(|| other_body(path)))
    };
    facts.extend(changed(&m));
    Loaded { path: path.into(), name, facts: facts.join("  ·  "), body }
}
