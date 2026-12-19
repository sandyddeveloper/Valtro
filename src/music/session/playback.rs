//! GSMTC session synchronization, event subscription, selection, and art retries.

use std::sync::{Arc, Weak};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::snapshot::{State, Tracked, now_ms};
use super::{PLAYER, SEEN, Shared, Shown};
use crate::events::AppEvent;
use crate::log;
use crate::music::timeline::{SessionState, pick_session, prefer};

/// Wait between looks for art that arrives after the title.
const ART_RETRY_MS: u64 = 700;

fn subscribe(session: &Session, weak: &Weak<Shared>) -> [i64; 3] {
    let mk = || {
        let w = weak.clone();
        move || refresh(&w)
    };
    let a = mk();
    let b = mk();
    let c = mk();
    [
        session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            a();
            Ok(())
        })),
        session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            b();
            Ok(())
        })),
        session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            c();
            Ok(())
        })),
    ]
    .map(|r| r.unwrap_or(0))
}

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false)
}

fn sync_sessions(st: &mut State, manager: &Manager, weak: &Weak<Shared>, now: u64) {
    let list: Vec<Session> = manager.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
    let mut kept = Vec::with_capacity(list.len());
    let mut old = std::mem::take(&mut st.sessions);
    for s in list {
        let t = match old.iter().position(|t| t.session == s) {
            Some(i) => old.swap_remove(i),
            None => Tracked {
                id: s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default(),
                tokens: subscribe(&s, weak),
                session: s,
                playing: false,
                last_active_ms: now,
            },
        };
        kept.push(t);
    }
    for gone in &old {
        gone.unsubscribe();
    }
    for t in &mut kept {
        let playing = is_playing(&t.session);
        if playing && !t.playing {
            t.last_active_ms = now;
        }
        t.playing = playing;
    }
    st.sessions = kept;
}

fn record_seen(sessions: &[Tracked]) {
    if let Ok(mut seen) = SEEN.lock() {
        for t in sessions {
            if !t.id.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(&t.id)) {
                seen.push(t.id.clone());
            }
        }
    }
}

fn pick_tracked(sessions: &[Tracked], manager: &Manager) -> Option<usize> {
    let current = manager.GetCurrentSession().ok().and_then(|s| sessions.iter().position(|t| t.session == s));
    let current_id = current.map(|i| sessions[i].id.clone());
    let states: Vec<SessionState> = sessions
        .iter()
        .map(|t| SessionState { id: t.id.clone(), playing: t.playing, last_active_ms: t.last_active_ms })
        .collect();
    // Prefer exactly Windows' current session object when ids repeat (browser tabs).
    let player = PLAYER.lock().map(|p| p.clone()).unwrap_or_default();
    prefer(&states, &player).or_else(|| {
        pick_session(&states, current_id.as_deref()).map(|i| if !states[i].playing && current.is_some() { current.unwrap_or(i) } else { i })
    })
}

fn spawn_art_retry(weak: &Weak<Shared>, shared: &Arc<Shared>) {
    let w = weak.clone();
    let spawned = std::thread::Builder::new().name("music-art".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ART_RETRY_MS));
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Some(shared) = w.upgrade()
            && let Ok(mut st) = shared.state.lock()
        {
            st.art_pending = false;
        }
        refresh(&w);
    });
    if let Err(e) = spawned {
        log::debug(&format!("art retry thread failed: {e}"));
        if let Ok(mut st) = shared.state.lock() {
            st.art_pending = false;
        }
    }
}

/// Re-reads all sessions, picks one, and sends a snapshot if anything changed.
pub(super) fn refresh(weak: &Weak<Shared>) {
    let Some(shared) = weak.upgrade() else { return };
    let Ok(mut st) = shared.state.lock() else { return };
    let Some(manager) = st.manager.clone() else { return };
    let now = now_ms();

    sync_sessions(&mut st, &manager, weak, now);
    record_seen(&st.sessions);

    let pick = pick_tracked(&st.sessions, &manager);
    let built = pick.and_then(|i| st.snapshot(i));
    if let Ok(mut shown) = shared.shown.lock() {
        *shown = match (&built, pick) {
            (Some((s, start_ticks)), Some(i)) => Shown {
                session: Some(st.sessions[i].session.clone()),
                start_ticks: *start_ticks,
                duration_ms: s.duration_ms,
            },
            _ => Shown::default(),
        };
    }
    let snap = built.map(|(s, _)| s);
    let retry = snap.is_some() && st.wants_art_retry();
    let changed = st.last_sent.as_ref() != Some(&snap);
    if changed {
        st.last_sent = Some(snap.clone());
    }
    drop(st);
    if changed {
        shared.tx.send(AppEvent::Media(snap));
    }
    if retry {
        spawn_art_retry(weak, &shared);
    }
}
