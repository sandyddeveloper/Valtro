//! Music: the media session (any app that publishes to Windows' media
//! controls — browsers, Spotify, media players), its timeline, and the panel.

pub mod empty;
pub mod lyrics;
pub mod panel;
pub mod session;
pub mod timeline;

/// Playback loop / repeat mode reported by the media session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }
}

/// What the music panel needs to know about the session being shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// When `position_ms` was true, in `GetTickCount64` milliseconds.
    pub updated_at_ms: u64,
    pub rate: f64,
    /// Encoded thumbnail (PNG/JPEG), present when the track has art.
    pub art: Option<std::sync::Arc<Vec<u8>>>,
}

impl MediaSnapshot {
    /// Returns the `(title, artist)` cache key for this track.
    pub(crate) fn track_key(&self) -> (String, String) {
        (self.title.clone(), self.artist.clone())
    }
}

/// Things the music panel can ask the session to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MusicAction {
    PlayPause,
    Next,
    Prev,
    ToggleShuffle,
    CycleRepeat,
    ToggleSearch,
    CloseSearch,
    /// Seek to a fraction (0..=1) of the track.
    Seek(f32),
}
