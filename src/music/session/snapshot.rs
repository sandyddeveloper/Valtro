//! Snapshot extraction, timeline tick conversion, and album art caching.

use std::sync::Arc;

use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProperties,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};

use super::super::{MediaSnapshot, RepeatMode};
use super::super::timeline::{ART_RETRIES, art_retry_due, choose_art};

/// Largest thumbnail we read (bytes); art is small, this guards odd sources.
const MAX_ART_BYTES: u32 = 4 * 1024 * 1024;
pub(super) const TICKS_PER_MS: i64 = 10_000;

/// Apple Music for Windows puts "Artist — Album" in the artist and leaves
/// the album empty, which hides the song from the lyrics search. Only spaced
/// em or en dashes split it, so a name like "AC-DC" stays whole.
const APPLE_MUSIC_ID: &str = "applemusic";
const APPLE_SEPARATORS: [&str; 2] = [" \u{2014} ", " \u{2013} "];

pub(super) struct Tracked {
    pub(super) session: Session,
    pub(super) id: String,
    pub(super) playing: bool,
    pub(super) last_active_ms: u64,
    pub(super) tokens: [i64; 3],
}

impl Tracked {
    pub(super) fn unsubscribe(&self) {
        let [a, b, c] = self.tokens;
        let _ = self.session.RemoveMediaPropertiesChanged(a);
        let _ = self.session.RemovePlaybackInfoChanged(b);
        let _ = self.session.RemoveTimelinePropertiesChanged(c);
    }
}

#[derive(Default)]
pub(in crate::music) struct State {
    pub(super) manager: Option<Manager>,
    pub(super) sessions: Vec<Tracked>,
    /// The track the picture is for.
    art_key: Option<(String, String)>,
    art: Option<Arc<Vec<u8>>>,
    /// The last track's picture: a browser gives it a little longer.
    art_before: Option<Arc<Vec<u8>>>,
    /// Late-art lookups made for this track, and whether one is on its way.
    art_tries: u8,
    pub(super) art_pending: bool,
    pub(super) last_sent: Option<Option<MediaSnapshot>>,
}

impl State {
    /// Counts a late-art lookup for the shown track, one at a time.
    pub(super) fn wants_art_retry(&mut self) -> bool {
        let due = !self.art_pending && art_retry_due(self.art_tries);
        if due {
            self.art_tries += 1;
            self.art_pending = true;
        }
        due
    }

    pub(super) fn snapshot(&mut self, i: usize) -> Option<(MediaSnapshot, i64)> {
        let t = &self.sessions[i];
        let props = t.session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
        let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
        let album = props.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();
        let (artist, album) = artist_and_album(&t.id, &artist, &album);
        let info = t.session.GetPlaybackInfo().ok();
        let raw_rate = info.as_ref().and_then(|p| p.PlaybackRate().ok()).and_then(|r| r.Value().ok()).unwrap_or(1.0);
        let rate = if raw_rate.is_finite() && raw_rate > 0.0 { raw_rate } else { 1.0 };
        let shuffle = info.as_ref().and_then(|p| p.IsShuffleActive().ok()).and_then(|r| r.Value().ok()).unwrap_or(false);
        let repeat = info
            .as_ref()
            .and_then(|p| p.AutoRepeatMode().ok())
            .and_then(|r| r.Value().ok())
            .map(|m| match m {
                MediaPlaybackAutoRepeatMode::List => RepeatMode::All,
                MediaPlaybackAutoRepeatMode::Track => RepeatMode::One,
                _ => RepeatMode::Off,
            })
            .unwrap_or(RepeatMode::Off);
        let controls = info.as_ref().and_then(|p| p.Controls().ok());
        let can_shuffle = controls.as_ref().and_then(|c| c.IsShuffleEnabled().ok()).unwrap_or(false);
        let can_repeat = controls.as_ref().and_then(|c| c.IsRepeatEnabled().ok()).unwrap_or(false);
        let (position_ms, duration_ms, start_ticks, updated_at_ms) = match t.session.GetTimelineProperties() {
            Ok(tl) => {
                let start = tl.StartTime().map(|d| d.duration).unwrap_or(0);
                let end = tl.EndTime().map(|d| d.duration).unwrap_or(0);
                let min_seek = tl.MinSeekTime().map(|d| d.duration).unwrap_or(0);
                let max_seek = tl.MaxSeekTime().map(|d| d.duration).unwrap_or(0);
                let pos = tl.Position().map(|d| d.duration).unwrap_or(0);
                let upd = tl.LastUpdatedTime().map(|d| d.universal_time).unwrap_or(0);
                let (pos_ms, dur_ms, origin) = parse_timeline(start, end, min_seek, max_seek, pos);
                (pos_ms, dur_ms, origin, datetime_to_tick_ms(upd))
            }
            Err(_) => (0, 0, 0, now_ms()),
        };
        let playing = t.playing;
        let app_id = t.id.clone();

        let key = (title.clone(), artist.clone());
        if self.art_key.as_ref() != Some(&key) {
            self.art_before = self.art.take().or(self.art_before.take());
            self.art_key = Some(key);
            self.art_tries = 0;
        }
        // Apps often send the title first and the thumbnail a moment later, so
        // it is read again until the last late look.
        if self.art_tries <= ART_RETRIES {
            let settled = self.art_tries == ART_RETRIES && !self.art_pending;
            let read = read_thumbnail(&props).map(Arc::new);
            self.art = choose_art(read, self.art.take(), self.art_before.as_ref(), settled);
            if settled {
                self.art_tries += 1;
            }
        }
        Some((
            MediaSnapshot {
                app_id,
                title,
                artist,
                album,
                playing,
                shuffle,
                repeat,
                can_shuffle,
                can_repeat,
                position_ms,
                duration_ms,
                updated_at_ms,
                rate,
                art: self.art.clone(),
            },
            start_ticks,
        ))
    }
}

pub(super) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Converts a WinRT DateTime (100 ns since 1601, same as FILETIME) to tick ms.
fn datetime_to_tick_ms(universal: i64) -> u64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    let now_ft = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
    let now = now_ms();
    if universal <= 0 || universal > now_ft {
        return now;
    }
    now.saturating_sub(((now_ft - universal) / TICKS_PER_MS) as u64)
}

/// The artist and album, told apart when the app ran them together.
pub(super) fn artist_and_album(app_id: &str, artist: &str, album: &str) -> (String, String) {
    let whole = (artist.to_string(), album.to_string());
    if !album.is_empty() || !app_id.to_ascii_lowercase().contains(APPLE_MUSIC_ID) {
        return whole;
    }
    APPLE_SEPARATORS
        .iter()
        .find_map(|sep| artist.split_once(sep))
        .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
        .filter(|(a, _)| !a.is_empty())
        .unwrap_or(whole)
}

/// Extracts (position_ms, duration_ms, start_ticks) from GSMTC timeline ticks,
/// falling back to MinSeekTime/MaxSeekTime when a player leaves EndTime at 0.
pub(super) fn parse_timeline(start: i64, end: i64, min_seek: i64, max_seek: i64, pos: i64) -> (u64, u64, i64) {
    let (origin, finish) = if end > start {
        (start, end)
    } else if max_seek > min_seek {
        (min_seek, max_seek)
    } else if max_seek > 0 {
        (0, max_seek)
    } else {
        (start, end)
    };
    let pos_ms = ((pos - origin).max(0) / TICKS_PER_MS) as u64;
    let dur_ms = ((finish - origin).max(0) / TICKS_PER_MS) as u64;
    (pos_ms, dur_ms, origin)
}

fn read_thumbnail(props: &MediaProperties) -> Option<Vec<u8>> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ART_BYTES as u64 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}
