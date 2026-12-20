//! Applying desktop wallpaper selections, restoring user originals, and daily rotation.

use std::path::Path;
use std::time::{Duration, Instant};

use super::catalog::{full_file, todays};
use super::desk::{self, Slot};
use super::sources::Section;
use super::store::{Kept, WallpaperStore};
use super::{JOB, NOT_KEPT, NOT_SET, News, OFFLINE, Pick, send};
use crate::calendar::dates::Day;
use crate::config::WallpaperQuality;
use crate::events::EventSender;
use crate::log;
use crate::net::{self, Net};

/// Windows takes a moment to put a picture up (about 0.3 s here).
const SETTLE: Duration = Duration::from_secs(10);
const SETTLE_STEP: Duration = Duration::from_millis(50);

/// Waits until `done` says so of the desktop. Windows answers "set" at once
/// and goes on showing (and reporting) the old picture for a while; whoever
/// deletes a file before that has passed leaves the desktop black.
pub(super) fn settled(done: impl Fn(&[Slot]) -> bool, now: impl Fn() -> Vec<Slot>, limit: Duration) -> bool {
    let start = Instant::now();
    loop {
        if done(&now()) {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(SETTLE_STEP);
    }
}

pub(super) fn all_show(slots: &[Slot], file: &Path) -> bool {
    !slots.is_empty() && slots.iter().all(|s| WallpaperStore::same_path(Path::new(&s.path), file))
}

fn desk_now() -> Vec<Slot> {
    desk::now().unwrap_or_default()
}

/// Puts picture `id` on every screen, keeping the user's own first.
fn put_up(net: &Net, id: &str, size: (u32, u32), max_out: Option<(u32, u32)>) -> Result<Kept, String> {
    let file = full_file(net, id, size, max_out)?;
    let slots = desk::now().map_err(|_| NOT_SET)?;
    let kept = WallpaperStore::keep_yours(&slots, &WallpaperStore::read_kept()?).map_err(|e| {
        log::debug(&format!("keeping the old wallpaper failed: {e}"));
        NOT_KEPT
    })?;
    desk::set_all(&file.to_string_lossy()).map_err(|e| {
        log::debug(&format!("setting the wallpaper failed: {:#010x}", e.code().0));
        NOT_SET
    })?;
    settled(|s| all_show(s, &file), desk_now, SETTLE).then_some(kept).ok_or(NOT_SET.into())
}

/// The user's own wallpaper again, from the copies.
fn put_back() -> Result<(), String> {
    let kept = WallpaperStore::read_kept()?;
    if kept.yours.is_empty() {
        return Err(k!("There is no wallpaper of your own to go back to").into());
    }
    let folder = WallpaperStore::dir();
    let slots = WallpaperStore::own_slots(&kept, &desk_now(), &folder);
    desk::set_each(&slots).map_err(|_| NOT_SET.to_string())?;
    let shows = |now: &[Slot], s: &Slot| now.iter().any(|n| n.screen == s.screen && WallpaperStore::same_path(Path::new(&n.path), Path::new(&s.path)));
    let done = |now: &[Slot]| {
        let mut own = slots.iter().filter(|s| !s.path.is_empty()).peekable();
        !now.is_empty() && if own.peek().is_some() { own.all(|s| shows(now, s)) } else { WallpaperStore::current(now, &folder) == Pick::Yours }
    };
    settled(done, desk_now, SETTLE).then_some(()).ok_or(NOT_SET.into())
}

/// Only once the change has settled.
fn after_change(tx: &EventSender) {
    let slots = desk_now();
    if !slots.is_empty() {
        send(tx, News::Current(WallpaperStore::current(&slots, &WallpaperStore::dir())));
        WallpaperStore::tidy(&slots);
    }
}

fn put_up_todays(section: Section, keyword: &str, quality: WallpaperQuality, size: (u32, u32)) -> Result<bool, String> {
    if section == Section::Keyword && super::keyword::clean_keyword(keyword).is_empty() {
        return Ok(false);
    }
    let day = Day::today().number();
    let target_key = super::keyword::cache_key(section.name(), keyword, quality);
    let prev = WallpaperStore::read_kept()?;
    if prev.daily_day == day && prev.daily_key == target_key && !prev.daily.is_empty() {
        return Ok(false);
    }
    let net = Net::new().map_err(|_| OFFLINE)?;
    let listed = todays(&net, section, keyword, quality, size)?;
    let mut skip = prev.recent.clone();
    let mut last_err: Result<(), String> = Err(OFFLINE.to_string());
    for _ in 0..3 {
        let Some(chosen) = super::keyword::pick_daily(&listed.pictures, &skip, &prev.daily, day, &target_key) else {
            break;
        };
        match put_up(&net, &chosen.id, size, quality.max_save()) {
            Ok(kept) => {
                let recent = super::keyword::push_recent(&kept.recent, &chosen.id);
                WallpaperStore::write_json(
                    "kept.json",
                    &Kept { daily: chosen.id.clone(), daily_day: day, daily_key: target_key, recent, ..kept },
                )
                .map_err(|e| e.to_string())?;
                return Ok(true);
            }
            Err(e) => {
                last_err = Err(e);
                skip.push(chosen.id.clone());
            }
        }
    }
    last_err.map(|_| false)
}

/// Changes the wallpaper, as clicked.
pub(super) fn choose(tx: EventSender, pick: Pick, size: (u32, u32), max_out: Option<(u32, u32)>) {
    net::spawn("wallpaper", move || {
        let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
        let done = match &pick {
            Pick::Yours => put_back(),
            Pick::Picture(id) => Net::new().map_err(|_| OFFLINE.to_string()).and_then(|net| put_up(&net, id, size, max_out).map(|_| ())),
        };
        if done.is_ok() {
            after_change(&tx);
        }
        send(&tx, News::Changed(done));
    });
}

/// Puts the section's picture of the day up if it hasn't been yet.
pub(super) fn daily(tx: EventSender, section: Section, keyword: String, quality: WallpaperQuality, size: (u32, u32)) {
    net::spawn("wallpaper", move || {
        let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
        let done = put_up_todays(section, &keyword, quality, size).inspect_err(|e| log::debug(e));
        if done == Ok(true) {
            after_change(&tx);
        }
        send(&tx, News::Daily(done.map(|_| ())));
    });
}
