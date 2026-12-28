//! The Wallpapers tab: sections of pictures that change every day, cut to
//! the screen's size; a click puts one on the desktop. The user's own
//! wallpaper is copied first and stays one click away. Everything is kept in
//! `data\wallpapers`.

pub mod colours;
pub mod desk;
pub mod lockscreen;
pub mod panel;
mod panel_actions;
pub mod sources;

mod apply;
mod catalog;
pub(crate) mod keyword;
mod render;
mod state;
mod store;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
#[allow(unused_imports)]
use sources::*;
#[cfg(test)]
mod sources_tests;
#[cfg(test)]
mod tests;

use std::sync::Mutex;

use crate::config::WallpaperQuality;
use crate::events::{AppEvent, EventSender};
use crate::monitors;
use sources::{Picture, Section};

/// One job at a time changes the desktop or deletes files.
pub(super) static JOB: Mutex<()> = Mutex::new(());

// What went wrong, in English: the tab translates them where it shows them.
pub(super) const OFFLINE: &str = k!("The picture service didn't answer");
pub(super) const NOT_SET: &str = k!("Windows didn't take the picture");
pub(super) const NOT_KEPT: &str = k!("Couldn't keep a copy of your own wallpaper, so nothing was changed");

/// A wallpaper in the tab.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pick {
    /// The user's own, from before ours.
    Yours,
    Picture(String),
}

/// Small pixels of a card, ready to upload (premultiplied BGRA).
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Pixels({}x{})", self.w, self.h)
    }
}

/// What the background jobs tell the tab.
#[derive(Debug)]
pub enum News {
    Pictures(Section, Vec<Picture>),
    /// What the desktop shows.
    Current(Pick),
    Thumb(Pick, Pixels),
    /// The section's list is up to date, or why not.
    Looked(Section, Result<(), String>),
    /// A change is done, or why not.
    Changed(Result<(), String>),
    /// The picture of the day is up, or why not.
    Daily(Result<(), String>),
}

pub(super) fn send(tx: &EventSender, n: News) {
    tx.send(AppEvent::Wallpaper(n));
}

/// The largest screen's size, which the pictures are cut to.
pub fn screen_size() -> (u32, u32) {
    let sizes = monitors::enumerate().into_iter().map(|m| (m.rect.width().max(1) as u32, m.rect.height().max(1) as u32));
    sizes.max_by_key(|(w, h)| u64::from(*w) * u64::from(*h)).unwrap_or((1920, 1080))
}

/// Fills a section: what is kept at once, then (with `refresh`) what is new.
pub fn look(tx: EventSender, section: Section, keyword: String, quality: WallpaperQuality, refresh: bool) {
    catalog::look(tx, section, keyword, quality, refresh);
}

/// Changes the wallpaper, as clicked.
pub fn choose(tx: EventSender, pick: Pick, size: (u32, u32), max_out: Option<(u32, u32)>) {
    apply::choose(tx, pick, size, max_out);
}

/// Puts the section's picture of the day up if it hasn't been yet.
pub fn daily(tx: EventSender, section: Section, keyword: String, quality: WallpaperQuality, size: (u32, u32)) {
    apply::daily(tx, section, keyword, quality, size);
}
