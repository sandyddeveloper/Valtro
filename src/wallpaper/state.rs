//! Per-section shelf state, queued click transitions, and refresh timers for `WallPanel`.

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::Pick;
use super::sources::{Picture, Section};

/// The list is looked up again after this long, and sooner after a failure.
pub(super) const FRESH_MS: u64 = 2 * 60 * 60_000;
pub(super) const RETRY_MS: u64 = 20_000;

/// What the tab knows of one section.
#[derive(Default)]
pub(super) struct Shelf {
    pub(super) pictures: Vec<Picture>,
    pub(super) looking: bool,
    /// When (and on which day) it was last looked up, and whether that worked.
    pub(super) looked: Option<(u64, i64, bool)>,
    pub(super) scroll: f32,
}

impl Shelf {
    pub(super) fn clamp_scroll(&mut self, max: f32) -> f32 {
        self.scroll = self.scroll.clamp(0.0, max);
        self.scroll
    }
}

/// One change at a time; of the clicks made meanwhile the last one counts.
#[derive(Default)]
pub(super) struct Changes {
    /// Being put up now.
    pub(super) running: Option<Pick>,
    next: Option<Pick>,
}

impl Changes {
    /// The picture to start with now, if none is being put up.
    pub(super) fn click(&mut self, pick: &Pick) -> Option<Pick> {
        if self.running.is_none() {
            self.running = Some(pick.clone());
            return self.running.clone();
        }
        self.next = (self.running.as_ref() != Some(pick)).then(|| pick.clone());
        None
    }

    /// The running one is done; the one to go on with.
    pub(super) fn done(&mut self) -> Option<Pick> {
        self.running = self.next.take();
        self.running.clone()
    }

    /// The card to mark: the one that will be on the desktop in the end.
    pub(super) fn marked(&self) -> Option<&Pick> {
        self.next.as_ref().or(self.running.as_ref())
    }
}

pub(super) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub(super) fn stale(last: Option<(u64, i64, bool)>, now: u64, today: i64) -> bool {
    last.is_none_or(|(at, day, ok)| day != today || now.saturating_sub(at) >= if ok { FRESH_MS } else { RETRY_MS })
}

pub(super) fn daily_due(
    last: Option<&(u64, i64, Section, String, crate::config::WallpaperQuality)>,
    now: u64,
    today: i64,
    section: Section,
    keyword: &str,
    quality: crate::config::WallpaperQuality,
) -> bool {
    last.is_none_or(|(at, day, s, kw, q)| {
        *day != today || *s != section || kw != keyword || *q != quality || now.saturating_sub(*at) >= FRESH_MS
    })
}

/// The cards in order: today's picture, the user's own under it, the rest.
pub(super) fn cards(pictures: &[Picture]) -> Vec<Pick> {
    let mut out: Vec<Pick> = pictures.iter().map(|p| Pick::Picture(p.id.clone())).collect();
    out.insert(out.len().min(1), Pick::Yours);
    out
}
