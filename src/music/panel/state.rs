//! Media snapshot state transitions, artwork decoding, and optimistic updates.

use std::sync::Arc;

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::lyrics_view::live_lyric;
use super::{ART_DECODE_PX, MusicPanel};
use crate::config::Rgba;
use crate::log;
use crate::music::timeline::estimate_position;
use crate::music::{MediaSnapshot, MusicAction, empty};
use crate::panels::{Ctx, Live};
use crate::render::image::decode_art;

pub(in crate::music) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Optimistic local change after a button press, so the panel reacts
/// before the app reports back; the next snapshot replaces it.
pub(in crate::music) fn local_update(s: &mut MediaSnapshot, a: MusicAction, now: u64) {
    match a {
        MusicAction::PlayPause => {
            s.position_ms = estimate_position(s, now);
            s.updated_at_ms = now;
            s.playing = !s.playing;
        }
        MusicAction::Seek(f) => {
            s.position_ms = (f.clamp(0.0, 1.0) as f64 * s.duration_ms as f64) as u64;
            s.updated_at_ms = now;
        }
        MusicAction::Next | MusicAction::Prev => {
            s.position_ms = 0;
            s.updated_at_ms = now;
        }
        MusicAction::ToggleShuffle => s.shuffle = !s.shuffle,
        MusicAction::CycleRepeat => s.repeat = s.repeat.next(),
        MusicAction::ToggleSearch | MusicAction::CloseSearch => {}
    }
}

impl MusicPanel {
    pub(super) fn accent(&self, theme_accent: Rgba) -> Rgba {
        self.art_accent.unwrap_or(theme_accent)
    }

    pub(super) fn refresh_places(&mut self, ctx: &Ctx) {
        let pinned = ctx.cfg.taskbar.pinned.as_deref().unwrap_or_default();
        self.places = empty::places(ctx.dev, &ctx.cfg.music.player, pinned, ctx.cfg.music.icons_only);
    }

    pub(super) fn on_media_snapshot(&mut self, snap: &Option<MediaSnapshot>, ctx: &Ctx) {
        let before = std::mem::replace(&mut self.snap, snap.clone());
        if !snap.as_ref().is_some_and(|s| super::draw::is_spotify(&s.app_id)) && self.search.active() {
            self.search.release();
            self.search.text.clear();
        }
        if let (Some(s), None) = (before, snap) {
            self.last = Some(empty::Last { title: s.title, artist: s.artist, art: self.art.clone() });
            self.refresh_places(ctx);
        }
        self.update_art(ctx);
        self.maybe_fetch_lyrics(ctx);
        self.refresh_volume();
    }

    fn update_art(&mut self, ctx: &Ctx) {
        let src = self.snap.as_ref().and_then(|s| s.art.clone());
        let same = match (&src, &self.art_src) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.art = None;
        self.art_accent = None;
        if let Some(bytes) = &src {
            match decode_art(ctx.dev, bytes, ART_DECODE_PX) {
                Ok(a) => {
                    self.art = Some(a.bitmap);
                    self.art_accent = a.accent;
                }
                Err(e) => log::debug(&format!("album art decode failed: {e}")),
            }
        }
        self.art_src = src;
    }

    /// Optimistic local update so buttons feel instant; the next snapshot
    /// from the session replaces it.
    pub(super) fn apply_local(&mut self, a: MusicAction) {
        let now = now_ms();
        if !matches!(a, MusicAction::Seek(_)) {
            self.pressed = Some((a, now));
        }
        if let Some(s) = &mut self.snap {
            local_update(s, a, now);
        }
        // A seek or track change is a real jump: don't hold the old time.
        self.shown_pos = None;
    }

    pub(super) fn live_snapshot(&self) -> Option<Live> {
        let s = self.snap.as_ref()?;
        if !s.playing {
            return None;
        }
        let (lyric, next_lyric_ms) = if self.lyrics_on && self.closed_lyrics_on {
            let pos = estimate_position(s, now_ms());
            self.lines_for(&s.track_key()).map(|lines| live_lyric(lines, pos)).unwrap_or((None, None))
        } else {
            (None, None)
        };
        Some(Live {
            art: self.art.clone(),
            color: self.art_accent.unwrap_or(Rgba(0xFF, 0xFF, 0xFF, 0xFF)),
            playing: true,
            title: s.title.clone(),
            artist: s.artist.clone(),
            lyric,
            next_lyric_ms,
        })
    }
}
