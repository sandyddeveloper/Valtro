//! Position estimation and choosing which media session to show.

#[cfg(test)]
mod tests;

use super::MediaSnapshot;

/// How far back a late position report may pull the shown time before it
/// counts as a real seek.
pub const BACK_JITTER_MS: u64 = 1_500;

/// How many times to look again for art that a player sends late.
pub const ART_RETRIES: u8 = 4;

/// One media session as seen by the picker.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionState {
    pub id: String,
    pub playing: bool,
    /// When it last started playing or changed track (tick ms).
    pub last_active_ms: u64,
}

impl SessionState {
    /// Creates a session state record for session selection.
    pub fn new(id: impl Into<String>, playing: bool, last_active_ms: u64) -> Self {
        Self { id: id.into(), playing, last_active_ms }
    }

    /// Returns true if this session belongs to `other_id` (case-insensitive).
    pub fn matches_id(&self, other_id: &str) -> bool {
        self.id.eq_ignore_ascii_case(other_id)
    }
}

/// Where playback is at `now_ms`: frozen while paused, advancing by
/// elapsed time x rate while playing, never past the end or before the
/// last reported position.
pub fn estimate_position(s: &MediaSnapshot, now_ms: u64) -> u64 {
    let mut pos = s.position_ms;
    if s.playing && s.rate.is_finite() && s.rate > 0.0 {
        let elapsed = now_ms.saturating_sub(s.updated_at_ms) as f64;
        pos = pos.saturating_add((elapsed * s.rate) as u64);
    }
    if s.duration_ms > 0 { pos.min(s.duration_ms) } else { pos }
}

/// The position to show: while playing, a small step back (a player's
/// report arriving late) is held until the estimate catches up, so the
/// time never ticks back and forth over a second; a real seek moves at once.
pub fn steady_position(last_shown: Option<u64>, estimate: u64, playing: bool) -> u64 {
    match last_shown {
        Some(p) if playing && estimate < p && p - estimate <= BACK_JITTER_MS => p,
        _ => estimate,
    }
}

/// Which session to show: a playing one (the most recently started), else
/// the one Windows calls current, else the most recently active.
pub fn pick_session(list: &[SessionState], current: Option<&str>) -> Option<usize> {
    let is_current = |s: &SessionState| current.is_some_and(|id| s.matches_id(id));
    // Windows decides between paused players. During playback it only breaks ties.
    list.iter()
        .enumerate()
        .max_by_key(|(_, s)| {
            let active = is_current(s);
            (s.playing, !s.playing && active, s.last_active_ms, active)
        })
        .map(|(i, _)| i)
}

/// The session of the player the user chose (#27), when it has one: among
/// several of its own (browser tabs), the playing one, else the latest.
pub fn prefer(list: &[SessionState], player: &str) -> Option<usize> {
    if player.is_empty() {
        return None;
    }
    list.iter()
        .enumerate()
        .filter(|(_, s)| s.matches_id(player))
        .max_by_key(|(_, s)| (s.playing, s.last_active_ms))
        .map(|(i, _)| i)
}

/// Whether to read the track again for album art: browsers often send the
/// title first and the thumbnail a moment later, without another event (and
/// until then still the last track's).
pub fn art_retry_due(tries: u8) -> bool {
    tries < ART_RETRIES
}

/// The picture to show once the thumbnail was `read` again: not the last
/// track's (`before`) until the last look (`settled`), and what is shown
/// (`current`) stays when nothing was read.
pub fn choose_art<T: PartialEq>(read: Option<T>, current: Option<T>, before: Option<&T>, settled: bool) -> Option<T> {
    match read {
        None => current,
        Some(a) if !settled && before == Some(&a) => current,
        Some(a) => Some(a),
    }
}
