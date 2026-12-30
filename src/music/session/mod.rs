//! Media sessions from Windows' media controls (GSMTC): every app that shows
//! up in the Windows volume flyout — browser tabs, Spotify, media players.
//!
//! All WinRT work happens on threadpool/MTA threads; the UI thread only gets
//! `AppEvent::Media` snapshots and calls `act` for buttons (non-blocking).

mod playback;
mod snapshot;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, Weak};

use windows::Foundation::TypedEventHandler;
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result;

use self::snapshot::{State, TICKS_PER_MS};
use super::MusicAction;
use crate::events::EventSender;
use crate::log;

/// The player the island follows (`music.player`, #27); "" = the usual rule.
static PLAYER: Mutex<String> = Mutex::new(String::new());
/// Every player that had a session since Valtro started, for Settings.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The running service, so a new choice shows at once.
static LIVE: Mutex<Option<Weak<Shared>>> = Mutex::new(None);

/// Follows `player` from now on ("" = the one playing).
pub fn set_player(player: &str) {
    let changed = PLAYER.lock().is_ok_and(|mut p| {
        let changed = *p != player;
        *p = player.to_string();
        changed
    });
    let live = LIVE.lock().ok().and_then(|l| l.clone());
    if let (true, Some(weak)) = (changed, live) {
        let spawned = std::thread::Builder::new().name("music-pick".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            playback::refresh(&weak);
        });
        if let Err(e) = spawned {
            log::debug(&format!("music: {e}"));
        }
    }
}

/// The players seen with music since Valtro started, oldest first.
pub fn players_seen() -> Vec<String> {
    SEEN.lock().map(|s| s.clone()).unwrap_or_default()
}

/// The session buttons act on, kept apart so the UI never waits on `State`.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) session: Option<Session>,
    pub(super) start_ticks: i64,
    pub(super) duration_ms: u64,
}

pub(super) struct Shared {
    pub(super) tx: EventSender,
    pub(super) state: Mutex<State>,
    pub(super) shown: Mutex<Shown>,
}

/// Background Windows GSMTC session watcher and non-blocking transport controller.
pub struct MusicService {
    shared: Arc<Shared>,
}

impl MusicService {
    pub fn start(tx: EventSender) -> Self {
        let shared = Arc::new(Shared {
            tx,
            state: Mutex::new(State::default()),
            shown: Mutex::new(Shown::default()),
        });
        let weak = Arc::downgrade(&shared);
        if let Ok(mut live) = LIVE.lock() {
            *live = Some(weak.clone());
        }
        let spawned = std::thread::Builder::new().name("music".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Err(e) = init(&weak) {
                log::debug(&format!("media sessions unavailable: {e}"));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("music thread failed: {e}"));
        }
        MusicService { shared }
    }

    /// Sends a button press to the shown session. Never blocks the caller.
    pub fn act(&self, a: MusicAction) {
        let Ok(shown) = self.shared.shown.lock() else { return };
        let Some(s) = &shown.session else { return };
        let r = match a {
            MusicAction::PlayPause => s.TryTogglePlayPauseAsync().map(drop),
            MusicAction::Next => s.TrySkipNextAsync().map(drop),
            MusicAction::Prev => s.TrySkipPreviousAsync().map(drop),
            MusicAction::ToggleShuffle => {
                let cur = s.GetPlaybackInfo().ok().and_then(|p| p.IsShuffleActive().ok()).and_then(|v| v.Value().ok()).unwrap_or(false);
                s.TryChangeShuffleActiveAsync(!cur).map(drop)
            }
            MusicAction::CycleRepeat => {
                let cur = s.GetPlaybackInfo().ok().and_then(|p| p.AutoRepeatMode().ok()).and_then(|v| v.Value().ok()).unwrap_or(MediaPlaybackAutoRepeatMode::None);
                let next = match cur {
                    MediaPlaybackAutoRepeatMode::None => MediaPlaybackAutoRepeatMode::List,
                    MediaPlaybackAutoRepeatMode::List => MediaPlaybackAutoRepeatMode::Track,
                    _ => MediaPlaybackAutoRepeatMode::None,
                };
                s.TryChangeAutoRepeatModeAsync(next).map(drop)
            }
            MusicAction::ToggleSearch | MusicAction::CloseSearch => return,
            MusicAction::Seek(f) => {
                let ms = (f.clamp(0.0, 1.0) as f64 * shown.duration_ms as f64) as i64;
                s.TryChangePlaybackPositionAsync(shown.start_ticks + ms * TICKS_PER_MS).map(drop)
            }
        };
        if let Err(e) = r {
            log::debug(&format!("media action failed: {e}"));
        }
    }
}

impl Drop for MusicService {
    fn drop(&mut self) {
        if let Ok(mut st) = self.shared.state.lock() {
            for t in st.sessions.drain(..) {
                t.unsubscribe();
            }
            if let Some(m) = st.manager.take() {
                drop(m);
            }
        }
    }
}

fn init(weak: &Weak<Shared>) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let w = weak.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        playback::refresh(&w);
        Ok(())
    }))?;
    let w = weak.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        playback::refresh(&w);
        Ok(())
    }))?;
    if let Some(shared) = weak.upgrade()
        && let Ok(mut st) = shared.state.lock()
    {
        st.manager = Some(manager);
    }
    playback::refresh(weak);
    Ok(())
}
