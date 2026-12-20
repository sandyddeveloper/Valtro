//! Background wallpaper feed syncing, image download, and thumbnail decoding.

use std::path::{Path, PathBuf};

use super::desk;
use super::sources::{self, Section, THUMB};
use super::store::{Kept, Listed, WallpaperStore};
use super::{JOB, News, OFFLINE, Pick, Pixels, screen_size, send};
use crate::calendar::dates::Day;
use crate::config::WallpaperQuality;
use crate::events::EventSender;
use crate::log;
use crate::net::{self, Net};
use crate::render::image::{decode_pixels, save_cut_max};

pub(super) fn fetched(net: &Net, id: &str, size: (u32, u32), small: bool) -> Result<Vec<u8>, String> {
    let url = sources::address(id, size, small).ok_or(OFFLINE)?;
    let got = net.bytes(&url).map_err(|e| {
        log::debug(&format!("wallpaper download failed: {:#010x}", e.code().0));
        OFFLINE.to_string()
    })?;
    got.filter(|b| sources::is_picture(b)).ok_or(OFFLINE.to_string())
}

/// The picture cut to the screen, as a file.
pub(super) fn full_file(net: &Net, id: &str, size: (u32, u32), max_out: Option<(u32, u32)>) -> Result<PathBuf, String> {
    let file = WallpaperStore::dir().join(sources::file_name_for(id, size, max_out));
    if file.exists() {
        return Ok(file);
    }
    let bytes = fetched(net, id, size, false)?;
    let part = file.with_extension("part");
    save_cut_max(&bytes, size, max_out, &part).map_err(|e| {
        log::debug(&format!("cutting a wallpaper failed: {:#010x}", e.code().0));
        k!("Couldn't save the picture").to_string()
    })?;
    std::fs::rename(&part, &file).map_err(|e| crate::i18n::trf("Couldn't save the picture: {}", &[&e]))?;
    Ok(file)
}

fn send_thumb(tx: &EventSender, pick: Pick, path: &Path) {
    let pixels = std::fs::read(path).ok().and_then(|b| decode_pixels(&b, THUMB.0).ok());
    if let Some((w, h, px)) = pixels {
        send(tx, News::Thumb(pick, Pixels { w, h, px }));
    }
}

/// Today's pictures of a section, asked for once a day per topic/quality (Bing's can change at any time).
pub(super) fn todays(
    net: &Net,
    section: Section,
    keyword: &str,
    quality: WallpaperQuality,
    size: (u32, u32),
) -> Result<Listed, String> {
    let day = Day::today().number();
    let target_key = super::keyword::cache_key(section.name(), keyword, quality);
    if section == Section::Keyword && super::keyword::clean_keyword(keyword).is_empty() {
        return Ok(Listed { day, query: target_key, pictures: Vec::new() });
    }
    let known: Listed = WallpaperStore::read_json(&WallpaperStore::list_file(section));
    if known.day == day && known.query == target_key && !known.pictures.is_empty() && !section.changes_any_time() {
        return Ok(known);
    }
    let got = sources::fetch_for(net, section, keyword, quality, day, size).map_err(|e| {
        log::debug(&format!("wallpaper list failed: {:#010x}", e.code().0));
        OFFLINE
    })?;
    if got.is_empty() {
        return Err(if section == Section::Keyword { k!("No wallpapers matched this topic") } else { OFFLINE }.into());
    }
    let new = Listed { day, query: target_key, pictures: got };
    if let Err(e) = WallpaperStore::write_json(&WallpaperStore::list_file(section), &new) {
        log::debug(&format!("wallpaper list not saved: {e}"));
    }
    Ok(new)
}

fn look_for_new(
    tx: &EventSender,
    section: Section,
    keyword: &str,
    quality: WallpaperQuality,
    known: &Listed,
    cached_shown: bool,
) -> Result<(), String> {
    if section == Section::Keyword && super::keyword::clean_keyword(keyword).is_empty() {
        return Ok(());
    }
    let net = Net::new().map_err(|_| OFFLINE)?;
    let new = todays(&net, section, keyword, quality, screen_size())?;
    if !cached_shown || new.pictures != known.pictures || new.query != known.query {
        send(tx, News::Pictures(section, new.pictures.clone()));
    }
    for p in &new.pictures {
        let small = WallpaperStore::small_file(&p.id);
        if small.exists() {
            if !cached_shown || !known.pictures.contains(p) {
                send_thumb(tx, Pick::Picture(p.id.clone()), &small);
            }
            continue;
        }
        let got = fetched(&net, &p.id, THUMB, true).and_then(|b| WallpaperStore::write_whole(&small, &b).map_err(|e| e.to_string()));
        match got {
            Ok(()) => send_thumb(tx, Pick::Picture(p.id.clone()), &small),
            Err(e) => log::debug(&e),
        }
    }
    // Not while a picture is being put up.
    let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
    WallpaperStore::tidy(&desk::now().unwrap_or_default());
    Ok(())
}

/// Fills a section: what is kept at once, then (with `refresh`) what is new.
pub(super) fn look(tx: EventSender, section: Section, keyword: String, quality: WallpaperQuality, refresh: bool) {
    net::spawn("wallpapers", move || {
        let known: Listed = WallpaperStore::read_json(&WallpaperStore::list_file(section));
        let target_key = super::keyword::cache_key(section.name(), &keyword, quality);
        let matches = known.query.is_empty() || known.query == target_key;
        let shown_now = if matches { known.pictures.clone() } else { Vec::new() };
        send(&tx, News::Pictures(section, shown_now.clone()));
        let kept: Kept = WallpaperStore::read_json("kept.json");
        let slots = desk::now().unwrap_or_default();
        let now = WallpaperStore::current(&slots, &WallpaperStore::dir());
        // The user's own: on the desktop, or the copy kept of it.
        let copy = kept.yours.iter().find(|(_, f)| !f.is_empty()).map(|(_, f)| WallpaperStore::dir().join(f));
        let own = match now {
            Pick::Yours => slots.iter().find(|s| !s.path.is_empty()).map(|s| PathBuf::from(&s.path)).or(copy),
            Pick::Picture(_) => copy,
        };
        send(&tx, News::Current(now));
        if let Some(path) = own {
            send_thumb(&tx, Pick::Yours, &path);
        }
        for p in &shown_now {
            send_thumb(&tx, Pick::Picture(p.id.clone()), &WallpaperStore::small_file(&p.id));
        }
        if refresh {
            send(&tx, News::Looked(section, look_for_new(&tx, section, &keyword, quality, &known, matches)));
        }
    });
}
