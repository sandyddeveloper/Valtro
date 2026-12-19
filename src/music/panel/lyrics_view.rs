//! Synced lyrics caching, lookup scheduling, and display helpers for `MusicPanel`.

use super::{MusicPanel, TrackKey};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::music::MediaSnapshot;
use crate::music::lyrics::{LyricLine, TrackQuery, current_line, fetch};
use crate::panels::Ctx;
use crate::ui::painter::{Align, Painter, TextStyle};

/// Lyrics kept for this many recent tracks.
const LYRICS_CACHE: usize = 20;
pub(super) const LYRIC_H: f32 = 44.0;
pub(super) const NO_LYRICS: &str = k!("No lyrics for this track");
/// Shortest one-shot wait before the closed island redraws for the next lyric line.
pub(super) const MIN_LYRIC_DELAY_MS: u32 = 150;

/// Current non-empty synced lyric line and delay (ms) until the next line timestamp.
pub fn live_lyric(lines: &[LyricLine], pos_ms: u64) -> (Option<String>, Option<u32>) {
    if lines.is_empty() {
        return (None, None);
    }
    let (lyric, search_from) = match current_line(lines, pos_ms) {
        Some(i) => {
            let text = lines[i].text.trim();
            ((!text.is_empty()).then(|| text.to_string()), i + 1)
        }
        None => (None, 0),
    };
    let next_ms = lines[search_from..]
        .iter()
        .find(|l| u64::from(l.at_ms) > pos_ms)
        .map(|next| {
            u64::from(next.at_ms)
                .saturating_sub(pos_ms)
                .clamp(u64::from(MIN_LYRIC_DELAY_MS), u64::from(u32::MAX)) as u32
        });
    (lyric, next_ms)
}

/// The note shown in place of lyrics once a lookup found none.
pub(super) fn lyric_note(on: bool, lines: Option<&Vec<LyricLine>>) -> Option<&'static str> {
    (on && lines.is_some_and(|l| l.is_empty())).then_some(NO_LYRICS)
}

pub(super) fn draw_lyrics(p: &mut Painter, area: RectF, times_y: f32, lyric: Option<(String, String)>, note: Option<&'static str>) {
    let theme = p.theme.clone();
    if let Some((cur, next)) = lyric {
        let y = times_y + 24.0;
        let st = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(&cur, RectF { x: area.x, y, w: area.w, h: 20.0 }, &st);
        let nx = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st };
        p.text(&next, RectF { x: area.x, y: y + 20.0, w: area.w, h: 18.0 }, &nx);
    } else if let Some(n) = note {
        let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        p.text(tr(n), RectF { x: area.x, y: times_y + 32.0, w: area.w, h: 18.0 }, &st);
    }
}

impl MusicPanel {
    pub(super) fn lines_for(&self, key: &TrackKey) -> Option<&Vec<LyricLine>> {
        self.lyrics.iter().find(|(k, _)| k == key).map(|(_, l)| l)
    }

    /// Asks LRCLIB once per track, only when lyrics are turned on.
    pub(super) fn maybe_fetch_lyrics(&mut self, ctx: &Ctx) {
        self.lyrics_on = ctx.cfg.music.lyrics;
        self.closed_lyrics_on = ctx.cfg.music.closed_lyrics;
        let Some(s) = &self.snap else { return };
        if !self.lyrics_on || s.title.is_empty() {
            return;
        }
        let key = s.track_key();
        if self.lines_for(&key).is_some() || self.lyrics_pending.as_ref() == Some(&key) {
            return;
        }
        self.lyrics_pending = Some(key.clone());
        fetch(ctx.tx.clone(), TrackQuery { key, album: s.album.clone(), duration_ms: s.duration_ms });
    }

    /// The current and next lyric lines, when lyrics are on and known.
    pub(super) fn lyric_pair(&self, s: &MediaSnapshot, pos_ms: u64) -> Option<(String, String)> {
        if !self.lyrics_on {
            return None;
        }
        let lines = self.lines_for(&s.track_key())?;
        let i = current_line(lines, pos_ms)?;
        let next = lines.get(i + 1).map(|l| l.text.clone()).unwrap_or_default();
        Some((lines[i].text.clone(), next))
    }

    pub(super) fn store_lyrics(&mut self, key: &TrackKey, lines: &[LyricLine]) {
        if self.lyrics_pending.as_ref() == Some(key) {
            self.lyrics_pending = None;
        }
        if self.lyrics.len() >= LYRICS_CACHE {
            self.lyrics.pop_front();
        }
        self.lyrics.push_back((key.clone(), lines.to_vec()));
    }
}
