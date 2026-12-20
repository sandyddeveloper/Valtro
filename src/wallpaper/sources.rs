//! Wallpaper source catalog: curated sections, Bing daily, Wallhaven, and Picsum.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::net::{Net, url_encode};

const BING: &str = "https://www.bing.com";
const BING_PAGES: [&str; 2] = ["idx=0&n=8", "idx=7&n=8"];
const WALLHAVEN: &str = "https://wallhaven.cc/api/v1/search";
const PICSUM: &str = "https://picsum.photos";
const PHOTOS: i64 = 24;
const DAYS: i64 = 30;
pub const THUMB: (u32, u32) = (320, 180);
const ENOUGH: (u32, u32) = (3840, 2160);

/// Curated wallpaper categories shown as chips in the Wallpapers tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    #[default]
    Calm,
    Anime,
    Ghibli,
    Nature,
    Space,
    City,
    Minimal,
    Today,
    Photos,
    Keyword,
}

/// Ordered list of `(Section, config_key, display_label_key)` entries.
pub const SECTIONS: [(Section, &str, &str); 10] = [
    (Section::Calm, "calm", k!("Calm")),
    (Section::Anime, "anime", k!("Anime")),
    (Section::Ghibli, "ghibli", k!("Ghibli")),
    (Section::Nature, "nature", k!("Nature")),
    (Section::Space, "space", k!("Space")),
    (Section::City, "city", k!("City")),
    (Section::Minimal, "minimal", k!("Minimal")),
    (Section::Today, "today", k!("Today")),
    (Section::Photos, "photos", k!("Photos")),
    (Section::Keyword, "keyword", k!("Topic")),
];

impl Section {
    fn entry(self) -> (Section, &'static str, &'static str) {
        SECTIONS.into_iter().find(|s| s.0 == self).unwrap_or(SECTIONS[0])
    }

    /// Config identifier for this section.
    pub fn name(self) -> &'static str {
        self.entry().1
    }

    pub(crate) fn search(self) -> Option<(&'static str, &'static str)> {
        match self {
            Section::Calm => Some(("010", "landscape -women")),
            Section::Anime => Some(("010", "anime -women")),
            Section::Ghibli => Some(("010", "studio ghibli")),
            Section::Nature => Some(("100", "nature landscape -women")),
            Section::Space => Some(("100", "space -women")),
            Section::City => Some(("100", "cityscape -women")),
            Section::Minimal => Some(("100", "minimalism -women")),
            Section::Today | Section::Photos | Section::Keyword => None,
        }
    }

    /// Returns true if this section's list updates throughout the day.
    pub fn changes_any_time(self) -> bool {
        self == Section::Today
    }
}

/// Metadata for one selectable remote wallpaper.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub id: String,
    pub title: String,
    /// Native width and height in pixels (`(0, 0)` when unknown).
    pub res: (u32, u32),
    /// Popularity score used to rank non-poster high-resolution results.
    pub favs: u32,
}

/// Encapsulates wallpaper feed parsing, safe-ID validation, and network retrieval.
pub struct WallpaperSourceClient;

impl WallpaperSourceClient {
    /// Fetches day-indexed pictures for `section` sized to at least `size`.
    pub fn fetch(net: &Net, section: Section, day: i64, size: (u32, u32)) -> windows::core::Result<Vec<Picture>> {
        Self::fetch_for(net, section, "", crate::config::WallpaperQuality::Best8K, day, size)
    }

    /// Fetches pictures for `section`, using custom keyword + 8K->4K tiers for `Section::Keyword`.
    pub fn fetch_for(
        net: &Net,
        section: Section,
        keyword: &str,
        quality: crate::config::WallpaperQuality,
        day: i64,
        size: (u32, u32),
    ) -> windows::core::Result<Vec<Picture>> {
        if section == Section::Keyword {
            return super::keyword::fetch_keyword(net, keyword, quality, size);
        }
        if let Some((kind, query)) = section.search() {
            let min = if quality == crate::config::WallpaperQuality::Best8K {
                (size.0.max(3840), size.1.max(2160))
            } else {
                size
            };
            let ask = |page| Ok::<_, windows::core::Error>(net.json(&wallhaven_search(kind, query, page, min))?.as_ref().map(parse_wallhaven));
            let (page, mut round) = page_of(day, DAYS);
            let Some((mut pictures, pages)) = ask(page)? else { return Ok(Vec::new()) };
            if pages < DAYS {
                let (right, r) = page_of(day, pages);
                round = r;
                if right != page {
                    pictures = ask(right)?.map(|(p, _)| p).unwrap_or_default();
                }
            }
            let n = pictures.len().max(1);
            pictures.rotate_left(round % n);
            return Ok(once_each(pictures));
        }
        if section == Section::Photos {
            let url = format!("{PICSUM}/v2/list?page={}&limit={PHOTOS}", page_of(day, DAYS).0);
            return Ok(net.json(&url)?.as_ref().map(parse_picsum).unwrap_or_default());
        }
        let mut all = Vec::new();
        for page in BING_PAGES {
            let url = format!("{BING}/HPImageArchive.aspx?format=js&{page}&mkt=en-US");
            all.extend(net.json(&url)?.as_ref().map(parse_bing).unwrap_or_default());
        }
        Ok(once_each(all))
    }

    /// Resolves a validated wallpaper `id` to its full or thumbnail download URL.
    pub fn address(id: &str, (w, h): (u32, u32), small: bool) -> Option<String> {
        if !safe_id(id) {
            return None;
        }
        let (w, h) = if small { THUMB } else { (w, h) };
        if let Some(rest) = id.strip_prefix("wh-") {
            let (name, ext) = rest.split_once('-')?;
            let folder = name.get(..2)?;
            return Some(match small {
                true => format!("https://th.wallhaven.cc/lg/{folder}/{name}.jpg"),
                false => format!("https://w.wallhaven.cc/full/{folder}/wallhaven-{name}.{ext}"),
            });
        }
        if let Some(n) = id.strip_prefix("ps-") {
            return Some(format!("{PICSUM}/id/{n}/{w}/{h}.jpg"));
        }
        Some(format!("{BING}/th?id={id}_UHD.jpg&w={w}&h={h}&rs=1&c=4"))
    }
}

pub(crate) fn safe_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let known = ["OHR.", "wh-", "ps-"].iter().any(|p| id.starts_with(p));
    known && id.len() <= 120 && id.chars().all(plain) && !id.contains("..")
}

fn picture(id: String, title: &str) -> Option<Picture> {
    safe_id(&id).then(|| Picture { id, title: title.trim().to_string(), res: (0, 0), favs: 0 })
}

fn picture_meta(id: String, title: &str, res: (u32, u32), favs: u32) -> Option<Picture> {
    safe_id(&id).then(|| Picture { id, title: title.trim().to_string(), res, favs })
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn parse_bing(v: &Value) -> Vec<Picture> {
    list(v, "images")
        .filter_map(|i| picture(text(i, "urlbase").strip_prefix("/th?id=")?.to_string(), text(i, "title")))
        .collect()
}

pub(crate) fn parse_wallhaven(v: &Value) -> (Vec<Picture>, i64) {
    let one = |i: &Value| {
        let ext = match text(i, "file_type") {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => return None,
        };
        let id = text(i, "id");
        let w = i.get("dimension_x").and_then(Value::as_u64).unwrap_or(0) as u32;
        let h = i.get("dimension_y").and_then(Value::as_u64).unwrap_or(0) as u32;
        if !super::keyword::is_landscape((w, h)) {
            return None;
        }
        let favs = i.get("favorites").and_then(Value::as_u64).unwrap_or(0) as u32;
        let plain = id.len() >= 4 && id.chars().all(|c| c.is_ascii_alphanumeric());
        (plain && text(i, "purity") == "sfw").then(|| picture_meta(format!("wh-{id}-{ext}"), "", (w, h), favs))?
    };
    let pages = v.pointer("/meta/last_page").and_then(Value::as_i64).unwrap_or(1);
    (list(v, "data").filter_map(one).collect(), pages.clamp(1, DAYS))
}

pub(crate) fn parse_picsum(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let wide = i.get("width")?.as_u64()? > i.get("height")?.as_u64()?;
        let id: u32 = text(i, "id").parse().ok()?;
        wide.then(|| picture(format!("ps-{id}"), &format!("Photo by {}", text(i, "author"))))?
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}

fn once_each(all: Vec<Picture>) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    for pic in all {
        if !out.iter().any(|existing| existing.id == pic.id) {
            out.push(pic);
        }
    }
    out
}

pub(crate) fn page_of(day: i64, pages: i64) -> (i64, usize) {
    (1 + day.rem_euclid(pages), day.div_euclid(pages).max(0) as usize)
}

pub(crate) fn ratio((w, h): (u32, u32)) -> &'static str {
    match w as f32 / h.max(1) as f32 {
        r if r < 1.0 => "9x16",
        r if r > 2.0 => "21x9",
        _ => "16x9",
    }
}

pub(crate) fn wallhaven_search(kind: &str, query: &str, page: i64, size: (u32, u32)) -> String {
    let (w, h) = (size.0.min(ENOUGH.0), size.1.min(ENOUGH.1));
    wallhaven_query(kind, query, page, (w, h), ratio(size))
}

pub(super) fn wallhaven_query(kind: &str, query: &str, page: i64, (w, h): (u32, u32), shape: &str) -> String {
    let q = url_encode(query);
    format!("{WALLHAVEN}?q={q}&categories={kind}&purity=100&sorting=favorites&atleast={w}x{h}&ratios={shape}&page={page}")
}

pub fn fetch(net: &Net, section: Section, day: i64, size: (u32, u32)) -> windows::core::Result<Vec<Picture>> {
    WallpaperSourceClient::fetch(net, section, day, size)
}

pub fn fetch_for(
    net: &Net,
    section: Section,
    keyword: &str,
    quality: crate::config::WallpaperQuality,
    day: i64,
    size: (u32, u32),
) -> windows::core::Result<Vec<Picture>> {
    WallpaperSourceClient::fetch_for(net, section, keyword, quality, day, size)
}

pub fn address(id: &str, (w, h): (u32, u32), small: bool) -> Option<String> {
    WallpaperSourceClient::address(id, (w, h), small)
}

pub fn is_picture(bytes: &[u8]) -> bool {
    bytes.len() > 1024 && (bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
}

pub fn file_name_for(id: &str, (w, h): (u32, u32), max_out: Option<(u32, u32)>) -> String {
    match max_out {
        Some((mw, _)) => format!("{id}_{w}x{h}q{mw}.jpg"),
        None => format!("{id}_{w}x{h}.jpg"),
    }
}

pub fn file_name(id: &str, size: (u32, u32)) -> String {
    file_name_for(id, size, None)
}

pub fn id_of_file(name: &str) -> Option<&str> {
    let id = name.strip_suffix(".jpg")?.rsplit_once('_')?.0;
    safe_id(id).then_some(id)
}
